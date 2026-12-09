# Audio Engine & DSP Technical Specification — Voise

- **Document Version:** 1.0
- **Last Updated:** 2026-12-09
- **Applies To:** `crates/voise-dsp`, `crates/voise-audio`

## 1. Signal Flow Overview

All audio processing runs on a canonical internal format: **48,000 Hz, mono, 32-bit float (`f32`)**, processed in fixed **480-sample (10.0 ms)** frames.

```text
Physical Mic (KiiP M9, WASAPI Shared / Optional Raw)
  │  [Any native rate: 44.1k / 48k / 96k, 1ch or 2ch]
  ▼
Capture RingBuffer (rtrb, lock-free)
  │
  ▼
Input Adaptation (Stereo->Mono sum*0.5, Resample -> 48,000 Hz)
  │
  ▼
Frame Accumulator (Fixed 480 samples = 10 ms)
  │
  ▼
[1] Input Gain (0..150%, smoothed)  ──► Input RMS / Peak Meter (pre-mute)
  │
  ▼  (if Engine Power == ON)
[2] Dual Denoiser (Crossfaded hot-swap)
    ├─ Off (bypass)
    ├─ RNNoise (nnnoiseless, 480 samples, +-32768 scale)
    └─ DeepFilterNet3 (deep_filter_rt::tract::DfTract, 480 samples, +-1.0 scale)
  │
  ▼
[3] Noise Gate (if enabled: -80..-10 dB, hysteresis 4 dB, 5/80/120 ms envelope)
  │
  ▼
[4] 3-Band Vocal EQ (Biquad: Low-Shelf 120 Hz, Peak 1.8 kHz, High-Shelf 8 kHz)
  │
  ▼
[5] Voice Volume (0..150%, smoothed) + Soft Limiter (-0.5 dBFS ceiling)
  │
  ▼
[6] Mute Ramp (5 ms click-free fade to 0.0 when muted)
  │
  ▼
[7] 2-Bus Mixer (+ reserved SFX Soundboard Bus)
    ├─► Virtual Mic Bus (voice_virtual * master_virtual)
    │     └─► Adaptive Drift Resampler (48k -> VB-Cable native rate) -> Mono->Stereo -> Virtual Render rtrb -> VB-Cable Input
    │
    └─► Monitor Bus (voice_monitor * master_monitor, active only if Hear Myself ON)
          └─► Adaptive Drift Resampler (48k -> Headphones native rate) -> Mono->Stereo -> Monitor Render rtrb -> Headphones
```

## 2. WASAPI Capture & Render Specification (`voise-audio`)

### 2.1 Initialization & Thread Priority
1. Initialize COM per audio thread with `CoInitializeEx(None, COINIT_MULTITHREADED)`.
2. Elevate Capture, DSP Worker, and Render threads via MMCSS: `AvSetMmThreadCharacteristicsW("Pro Audio")` so Windows scheduler prioritizes audio packets even under heavy gaming/CPU load.
3. Use **WASAPI Shared Mode (`AUDCLNT_SHAREMODE_SHARED`)** with **Event-Driven Buffering (`AUDCLNT_STREAMFLAGS_EVENTCALLBACK`)** and minimum default device period (typically 10 ms on Windows, or 3 ms low-latency where supported via `IAudioClient3::InitializeSharedAudioStream` if available, falling back cleanly to `IAudioClient::Initialize`).

### 2.2 Bypass System Audio Processing (WASAPI Raw Mode)
- When `bypass_windows_fx == true`:
  1. Query `IAudioClient2` from the underlying `IAudioClient` COM interface (via `wasapi::AudioClient::as_iaudioclient()`).
  2. Call `IAudioClient2::SetClientProperties` with `AudioClientProperties { cbSize, bIsOffload: false, eCategory: AudioCategory_Communications, Options: AUDCLNT_STREAMOPTIONS_RAW }` **before** calling `Initialize`.
  3. If `SetClientProperties` or subsequent `Initialize` returns `AUDCLNT_E_RAW_MODE_UNSUPPORTED` (or any error), automatically retry initialization without `AUDCLNT_STREAMOPTIONS_RAW` and emit `EngineEvent::RawModeFallbackNotice`.
- Never allow raw-mode incompatibility to prevent microphone capture from starting.

### 2.3 Virtual Cable Auto-Detection & Loop Prevention
1. **Auto-detect Virtual Sink:** Scan WASAPI render endpoints for case-insensitive friendly names containing `CABLE Input` (VB-Audio Virtual Cable). If found and user has no saved custom virtual device, select it automatically.
2. **Feedback Loop Guard:** Determine if an input device name contains `CABLE Output` (or shares the same virtual driver device instance as the chosen virtual sink). Mark it as loopback-unsafe and exclude it from auto-selection; if manually chosen, block activation and surface a clear warning.

### 2.4 Hot-Plug & Format Change Recovery
1. Register a Windows `IMMNotificationClient` COM listener on `IMMDeviceEnumerator`.
2. Listen for:
   - `OnDeviceStateChanged` (unplugged/disabled/re-enabled)
   - `OnDeviceAdded` / `OnDeviceRemoved`
   - `OnDefaultDeviceChanged`
   - `OnPropertyValueChanged` (e.g., user changes sample rate in Windows Sound Panel)
3. Debounce notifications by 250 ms, refresh `DeviceInventory`, emit `EngineEvent::DevicesUpdated`, and if an active device disappeared or changed format, cleanly tear down that stream, enter `RouteStatus::Reconnecting`, and automatically re-open once the preferred device returns (with periodic fallback retry every 1 s).

### 2.5 Connected App Detection (Phase 4)
1. Locate the capture endpoint corresponding to VB-Cable (`CABLE Output` or matching driver container ID).
2. Query `IAudioSessionManager2::GetSessionEnumerator` periodically (every 1.5 s on the background watcher thread, never on audio threads).
3. Collect process names for sessions in `AudioSessionStateActive` (filtering out Voise's own PID).
4. Emit `EngineEvent::ConnectedAppsChanged(apps)` so the Bottom Dock displays e.g. `Connected to rustcord.exe`.

## 3. Dual Denoiser Specification (`voise-dsp::denoiser`)

Both engines conform to one unified trait:

```rust
pub trait Denoiser: Send {
    fn process_frame(&mut self, input: &[f32; 480], output: &mut [f32; 480]);
    fn reset(&mut self);
    fn algorithmic_delay_samples(&self) -> usize;
}
```

### 3.1 RNNoise Adapter (`nnnoiseless`)
- **Frame size:** `DenoiseState::FRAME_SIZE` = 480 samples (10 ms @ 48 kHz).
- **CRITICAL AMPLITUDE SCALING INVARIANT:** `nnnoiseless` expects PCM float samples scaled to 16-bit range `[-32768.0, 32767.0]`, NOT `[-1.0, 1.0]`!
  - Pre-scale: `in_scaled[i] = input[i].clamp(-1.0, 1.0) * 32768.0`
  - Call: `state.process_frame(&mut out_scaled, &in_scaled)`
  - Post-scale: `output[i] = (out_scaled[i] / 32768.0).clamp(-1.0, 1.0)`
- **Algorithmic delay:** 480 samples (10 ms).
- **Unit test mandatory:** Verify a 1 kHz sine at `-12 dBFS` passes through near unity gain without silence or clipping, and stationary white noise at `-25 dBFS` is attenuated by >= 10 dB.

### 3.2 DeepFilterNet3 Adapter (`deep_filter_rt`)
- **Struct:** `deep_filter_rt::tract::DfTract` initialized via `DfTract::default()` on a background loader thread.
- **Amplitude range:** Standard normalized `[-1.0, 1.0]` `f32` in pre-allocated `ndarray::Array2<f32>` of shape `(1, 480)`.
- **Algorithmic delay:** `df.delay` (typically 1440 samples = 30 ms).
- **Graceful loading:** If user launches with DeepFilterNet3 selected, start audio immediately with RNNoise (or passthrough) while `DfTract` initializes on the background thread, then seamlessly hot-swap once `InstallDeepFilter` arrives.
- **Unit test mandatory:** Verify real-time frame processing completes without panics, preserves voice-band sine/speech test signal, and significantly attenuates broadband noise.

### 3.3 Click-Free Hot-Swap & Bypass Crossfade
- When toggling Noise Reduction ON/OFF or switching between RNNoise and DeepFilterNet3:
  - Run a **10 ms (480-sample) linear crossfade** from the outgoing frame buffer to the incoming frame buffer so there is zero audible pop/click.
  - Call `reset()` on the newly activated denoiser state before crossfading in.

## 4. Core DSP Stages (`voise-dsp`)

### 4.1 Parameter Smoothing (Anti-Zipper)
- All gain/volume parameters (`input_gain`, `voice_volume`, mixer gains, mute ramp) use one-pole exponential smoothing (`coeff` corresponding to ~5–10 ms time constant) applied per sample so dragging sliders never creates stepping artifacts.

### 4.2 Noise Gate (`noise_gate.rs`)
- **Detection:** Smoothed RMS/peak level in dBFS (`20.0 * log10(level.max(1e-7))`).
- **Thresholds:**
  - `open_threshold_db = threshold_db` (range `-80.0` to `-10.0`, default `-50.0`)
  - `close_threshold_db = threshold_db - 4.0` (4 dB hysteresis prevents rapid chattering near threshold)
- **Envelope timings:**
  - Attack: `5 ms` (fast open so initial consonants are never clipped)
  - Hold: `80 ms` (stays open across brief pauses between syllables)
  - Release: `120 ms` (smooth fade down instead of abrupt cut)
- **Floor:** `-80 dB` (near silence, or `0.0` when fully closed).

### 4.3 3-Band Vocal EQ (`eq.rs`)
Implemented as 3 cascaded Direct Form II Transposed Biquad filters (RBJ Audio EQ Cookbook formulas) at `fs = 48000.0`:

| Band | Filter Type | Frequency | Q / Slope | Slider `0..100` Mapping |
| --- | --- | --- | --- | --- |
| **Bass** | Low-Shelf | `120 Hz` | `S = 0.707` | `(val - 50.0) / 50.0 * 12.0` dB (`-12` to `+12 dB`) |
| **Mid** | Peaking EQ | `1800 Hz` | `Q = 0.9` | `(val - 50.0) / 50.0 * 12.0` dB (`-12` to `+12 dB`) |
| **Treble** | High-Shelf | `8000 Hz` | `S = 0.707` | `(val - 50.0) / 50.0 * 12.0` dB (`-12` to `+12 dB`) |

- **Clean Mic Preset:** `Voice Volume = 100`, `Bass = 50 (0 dB)`, `Mid = 79 (+6.96 dB vocal presence)`, `Treble = 50 (0 dB)` — mirrors Master's exact Voicemod Clean Mic configuration.
- **Flat / Raw Preset:** `Voice Volume = 100`, `Bass = 50`, `Mid = 50`, `Treble = 50` (filters bypassed when all gains == 0 dB).
- Recompute coefficients cleanly whenever slider changes; clamp filter state to prevent denormals / NaN propagation.

### 4.4 Soft Limiter (`limiter.rs`)
- Ceiling: `-0.5 dBFS` (~`0.944` linear).
- Soft-knee `tanh` saturation above `-3 dBFS` so raising Voice Volume to 150% or Mid to 100 never produces harsh digital clipping.

### 4.5 2-Bus Mixer (`mixer.rs`)
Per-frame mixing equations (at 48 kHz):
- `virtual_sample = (voice_sample * voice_virtual_gain + sfx_sample * sfx_virtual_gain) * master_virtual_gain`
- `monitor_sample = (voice_sample * voice_monitor_gain + sfx_sample * sfx_monitor_gain) * master_monitor_gain`
- Each gain slider `0..100` maps via perceptual taper (`(x / 100.0).powi(2)` or dB curve, with `0 -> 0.0` and `100 -> 1.0`, and `100..150` linear boost for input/voice volume).

## 5. Clock Drift & Buffering Strategy (`resampler.rs`)

Because physical USB mic (KiiP M9), VB-Cable, and Realtek Headphones run on independent clock domains:

1. **Buffer Sizing:**
   - Capture-to-DSP `rtrb` capacity: `4800` samples (100 ms @ 48 kHz); target fill: ~10–15 ms.
   - DSP-to-Render `rtrb` capacity: `4800` samples per sink; target fill: `960` samples (20 ms @ 48 kHz).
2. **Adaptive Rate Control (PI Controller):**
   - Each sink tracks smoothed ring-buffer fill level relative to `target_fill` (960 samples).
   - Adjust the sink resampler's fractional ratio (`rubato::FftFixedIn` or `SincFixedIn` with `set_resample_ratio_relative`) within a tiny inaudible bound of **`[0.995, 1.005]` (+-0.5%)**:
     - Buffer filling up (sink slightly slower than mic) -> nudge ratio slightly down (consume slightly faster).
     - Buffer draining (sink slightly faster than mic) -> nudge ratio slightly up.
3. **Underrun / Overrun Safety:**
   - **Underrun (empty render buffer):** Output graceful 2 ms fade-to-silence (never repeat stale garbage buffer), increment `xrun_count`.
   - **Overrun (capture spike / OS stall):** Drop oldest excess samples above `2400` samples (50 ms) with a 2 ms crossfade to reset latency back to target rather than letting latency accumulate permanently.

## 6. Latency Budget

| Component | RNNoise (Lite) | DeepFilterNet3 (Deep) |
| --- | --- | --- |
| WASAPI Capture period | ~10 ms | ~10 ms |
| Frame accumulation + Denoiser algorithmic delay | 10 ms | 30 ms |
| Render ring buffer target fill | ~10–15 ms | ~10–15 ms |
| **Estimated Total End-to-End** | **~25–35 ms** | **~45–55 ms** |

*(Note: With WASAPI low-latency 3 ms period on compatible endpoints, total latency drops further to ~18–25 ms RNNoise / ~38–45 ms DeepFilterNet3.)*
