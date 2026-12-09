# Software Requirements Specification (SRS) — Voise

- **Document Version:** 1.0
- **Derived From:** [PRD.md](PRD.md)
- **Last Updated:** 2026-12-09

## 1. Purpose & Scope

This specification defines the exact functional requirements (`FR-*`), non-functional requirements (`NFR-*`), external interfaces, and acceptance criteria for **Voise v1.0 (MVP)** and its reserved extensibility hooks for Phase 5+. Every implementation task and verification gate traces back to requirement IDs in this document.

## 2. System Context & External Interfaces

### 2.1 Audio Interfaces (Windows)
- **Capture Input:** Any Windows WASAPI capture endpoint (e.g., `Microphone (KiiP M9)`), identified by persistent IMMDevice ID (`{0.0.1.00000000}.{guid}`) with fallback to friendly name match and Windows default capture device.
- **Virtual Mic Output:** Any Windows WASAPI render endpoint acting as the virtual loopback sink (default auto-detect: endpoint whose friendly name contains `CABLE Input` / `VB-Audio`, overridable in Settings).
- **Monitor Output:** Any Windows WASAPI render endpoint (e.g., `Headphones (Realtek(R) Audio)`), enabled only when **Hear Myself** is ON (or when Soundboard Monitor playback is active in Phase 5).

### 2.2 Operating System Interfaces
- **Windows Audio Session API (WASAPI):** Shared-mode event-driven capture/render, optional `AUDCLNT_STREAMOPTIONS_RAW` (`IAudioClient2::SetClientProperties`), `IMMNotificationClient` hot-plug events, `IAudioSessionManager2` active consumer detection, `AvSetMmThreadCharacteristicsW("Pro Audio")` thread priority elevation.
- **System Tray:** Native Win32 tray icon + context menu (`tray-icon` / `muda`).
- **Global Keyboard Input (Shortcuts & Push-to-Talk):** Windows Raw Input API (`RegisterRawInputDevices` with `RIDEV_INPUTSINK`) on a message-only Win32 window so global key-down and key-up events work in background/games without swallowing keystrokes and with Left/Right modifier distinction (`LAlt` vs `RAlt`, `LCtrl` vs `RCtrl`, `LShift` vs `RShift`).
- **Startup Registration:** Optional per-user Registry key (`HKCU\Software\Microsoft\Windows\CurrentVersion\Run\Voise`) for Launch at Startup.
- **Local Config Storage:** `%APPDATA%\Voise\config.toml` (auto-created, atomic temp-file + rename save).
- **Diagnostics Log:** `%LOCALAPPDATA%\Voise\logs\voise.log` (rolling file log, capped size).

## 3. Functional Requirements

### 3.1 Device Management & Routing (`FR-DEV`)

| ID | Requirement | Acceptance Criteria |
| --- | --- | --- |
| `FR-DEV-001` | Enumerate all active Windows WASAPI capture and render devices with persistent device ID, friendly name, sample rate, and channel count. | Dropdowns list all active mics and outputs; refresh button updates list without restarting app. |
| `FR-DEV-002` | Auto-detect VB-Cable render endpoint (`CABLE Input`) as default Virtual Mic sink on first launch; allow manual selection if renamed or alternative cable is used. | If VB-Cable is installed, Voise auto-selects it on first run; if missing, shows clear non-blocking banner with setup guidance. |
| `FR-DEV-003` | Prevent feedback loops by disallowing selection of `CABLE Output` (VB-Cable capture end) as the physical input microphone when `CABLE Input` is the virtual sink. | Selecting the loopback capture end is either filtered out or shows a clear loop warning and refuses to route into itself. |
| `FR-DEV-004` | Recover automatically when the selected physical microphone or output device is unplugged, replugged, disabled, or changes sample rate. | Unplugging/replugging KiiP M9 resumes clean audio within <= 2 s without crashing UI or audio threads. |
| `FR-DEV-005` | Support live switching of Input Microphone, Monitor Output, or Virtual Sink without restarting the application. | Switching device smoothly tears down old stream and starts new stream cleanly with zero panics. |

### 3.2 Real-Time Audio Processing & Dual Denoiser (`FR-DSP`)

| ID | Requirement | Acceptance Criteria |
| --- | --- | --- |
| `FR-DSP-001` | Run the internal DSP pipeline at **48,000 Hz mono (f32)** in fixed **10 ms (480-sample)** frames. | Inputs at 44.1 kHz / 48 kHz / 96 kHz (mono or stereo) are cleanly downmixed/resampled to 48 kHz mono before DSP, then adapted to sink rate/channel layout. |
| `FR-DSP-002` | Provide a **Background Noise Reduction** master toggle (ON/OFF) and live-switchable **Denoiser Engine** selector: **RNNoise (Lite)** and **DeepFilterNet3 (Deep)**. | Switching engines or toggling ON/OFF takes effect smoothly (short crossfade <= 20 ms to prevent clicks/pops) without stopping streams. |
| `FR-DSP-003` | Implement **RNNoise (Lite)** using pure-Rust `nnnoiseless` on 480-sample frames (scaled properly for RNNoise's `[-32768.0, 32767.0]` expected input amplitude range). | Voice stays natural and background fan/room noise is visibly and audibly suppressed; no clipping or silent output from scale bugs. |
| `FR-DSP-004` | Implement **DeepFilterNet3 (Deep)** using pure-Rust `deep_filter_rt` (`tract::DfTract`) on 480-sample frames (`[-1.0, 1.0]` normalized f32). | Speech remains crisp while keyboard clicks, fan hum, and ambient chatter are suppressed; lazy-load model on first use or background thread so app launch never blocks UI. |
| `FR-DSP-005` | Provide an independent **Noise Gate** toggle and threshold slider from `-80 dB` to `-10 dB` (default `-50 dB`) with hysteresis (`open = thresh`, `close = thresh - 4 dB`) and smooth attack (5 ms) / hold (80 ms) / release (120 ms). | Signal below threshold attenuates smoothly without choppy word-clipping or clicks. |
| `FR-DSP-006` | Provide a **Clean Mic 3-Band Vocal EQ** (Bass low-shelf ~120 Hz, Mid peaking ~1.8 kHz, Treble high-shelf ~8 kHz), mapped from intuitive `0..100` sliders (`50` = `0 dB` flat, `0` = `-12 dB`, `100` = `+12 dB`), plus **Voice Volume** (`0..150%`) and a gentle **Soft Limiter** (`-0.5 dBFS` ceiling). | Moving sliders adjusts tone in real time without zipper noise (parameter smoothing); `Clean Mic` defaults to `Vol=100, Bass=50, Mid=79, Treble=50`; `Flat / Raw` defaults to `100/50/50/50`. |
| `FR-DSP-007` | Provide a **Bypass Windows Audio FX (WASAPI Raw)** toggle that initializes the capture client with `AUDCLNT_STREAMOPTIONS_RAW` where supported by the driver, with safe fallback to standard shared mode if the driver rejects raw mode. | Toggling reinitializes capture stream cleanly; if unsupported by hardware driver, logs warning and falls back gracefully without failing capture. |
| `FR-DSP-008` | Maintain a **2-Bus Audio Mixer**: **Virtual Mic Bus** and **Monitor Headphones Bus**, with independent channel gains for `Voice -> Virtual`, `Voice -> Monitor`, `SFX -> Virtual` (reserved), `SFX -> Monitor` (reserved), `Master Virtual`, and `Master Monitor`. | Changing Monitor volume never alters what friends hear on Virtual Mic, and vice versa. |
| `FR-DSP-009` | Compensate for inter-device clock drift between Capture and Render endpoints using lock-free ring buffers (`rtrb`) and adaptive sample-rate adjustment (fractional ratio trim within +-0.5%). | Running continuously for hours produces neither growing latency nor periodic drop/click artifacts. |

### 3.3 Core Controls & Telemetry (`FR-CTL`)

| ID | Requirement | Acceptance Criteria |
| --- | --- | --- |
| `FR-CTL-001` | **Processing Engine Power Toggle:** When OFF, bypasses denoiser/gate/EQ (direct clean passthrough of mic gain to Virtual Mic, honoring Mute). | Toggling lets user instantly A/B test raw mic vs processed Voise audio. |
| `FR-CTL-002` | **Mic Mute Toggle:** Silences Voice channel smoothly (5 ms ramp to zero) on both Virtual Mic and Monitor buses without tearing down streams. | Zero click on mute/unmute; clear red visual indicator on dock button and tray icon. |
| `FR-CTL-003` | **Hear Myself Toggle:** Enables/disables Monitor Headphones output stream on demand. | When OFF, Monitor output stream stays idle/stopped to save CPU and avoid unused audio sessions; when ON, user hears processed voice in headphones. |
| `FR-CTL-004` | **Live Input Level Meter:** Real-time RMS + peak meter (atomic lock-free readout at ~30–60 FPS) displayed in Basic Mode and Mixer Mode. | Smooth animated segmented bar with green nominal zone, cyan loud zone, amber peak zone; zero UI stutter. |
| `FR-CTL-005` | **Runtime Telemetry Pill:** Show live app RAM (MB), active sample rate (`48 kHz`), and active denoiser frame latency. | Refreshes once per second without allocating on audio threads. |
| `FR-CTL-006` | **Connected App Detection (Phase 4):** Observe active capture audio sessions on the Virtual Mic output endpoint (`CABLE Output`) to show e.g. `Connected to rustcord.exe` when an app is actively recording from it. | Displays active consumer process name(s) in bottom dock status when available; degrades cleanly to `Ready · Routing to CABLE Output` if none active. |

### 3.4 User Interface & System Tray (`FR-UI`)

| ID | Requirement | Acceptance Criteria |
| --- | --- | --- |
| `FR-UI-001` | Render a 100% native Rust desktop UI (`eframe` / `egui`) matching [DESIGN_SYSTEM.md](DESIGN_SYSTEM.md) and the approved mockup [voise-ui-mockup-v1.html](mockups/voise-ui-mockup-v1.html). | Layout contains Title/Top Bar, Left Navigation Sidebar, Main Audio Area (`Basic Mode` / `Mixer Mode`), Bottom Floating Dock, and Right Preset/EQ Panel. |
| `FR-UI-002` | Support instant **Dark Mode** and **Light Mode** switching (persisted in `config.toml`), using zinc neutrals and cyan/teal accents with Figtree + JetBrains Mono embedded fonts. | Both themes meet WCAG AA text contrast; switching applies instantaneously to every widget. |
| `FR-UI-003` | Keep all UI labels in English (`Audio`, `Basic Mode`, `Mixer Mode`, `Background Noise Reduction`, `Noise Gate`, `Bypass Windows Audio FX`, `Clean Mic`, `Hear Myself`, etc.). | Consistent English copy across all panels and tray menus. |
| `FR-UI-004` | Provide System Tray icon with left-click show/hide window and right-click menu: `Show / Hide Voise`, `Mute Mic`, `Noise Reduction (On/Off)`, `Engine: RNNoise / DeepFilterNet3`, `Quit`. | Closing the main window minimizes to tray (configurable); audio continues uninterrupted; exiting via tray `Quit` cleanly closes all WASAPI streams and flushes config. |
| `FR-UI-005` | Support **Launch at Startup** and **Start Minimized to Tray** options in the `General` tab. | Toggling Launch at Startup writes/removes the HKCU Run entry cleanly. |
| `FR-UI-006` | Persist all user settings (`config.toml`) automatically with debounce (300 ms) so slider drags do not thrash disk I/O. | Restarting Voise restores exact selected devices, theme, denoiser engine, EQ sliders, gate level, mixer gains, and shortcut bindings. |

### 3.5 Global Shortcuts & Push-to-Talk (`FR-KEY`)

| ID | Requirement | Acceptance Criteria |
| --- | --- | --- |
| `FR-KEY-001` | Provide a **Shortcuts** tab with **System shortcuts** (active in MVP, 2-column action list matching Voicemod's ergonomics) and **My shortcuts** (reserved for Phase 5 per-sound/per-preset bindings). | Users can click any action's `Add shortcut` / binding chip to record a new key combo, press `Esc` to cancel recording, or clear an existing binding. |
| `FR-KEY-002` | Capture global key-down and key-up events via Windows **Raw Input (`RIDEV_INPUTSINK`)** without swallowing/blocking keystrokes from focused games or apps. | Pressing `Q` (Push-to-Talk) or `Alt + Q` (Mute) works while Roblox, RustCord, or Chrome is focused and never blocks normal typing/gameplay unless explicitly desired. |
| `FR-KEY-003` | Distinguish Left vs Right modifier keys (`LAlt`, `RAlt`, `LCtrl`, `RCtrl`, `LShift`, `RShift`) as well as side-agnostic modifiers, plus single keys (`Q`, `End`, `Home`, function keys). | Binding `LAlt + F` triggers only on Left Alt + F (matching Voicemod behavior). |
| `FR-KEY-004` | Support MVP system shortcut actions: `Swap preset` (Clean Mic <-> Flat), `Processing on`, `Processing off`, `Processing on/off`, `Hear myself on`, `Hear myself off`, `Hear myself on/off`, `Noise reduction on/off`, `Switch denoiser`, `Mute mic on/off`, `Push to talk`, and `Bring to front`. | Each bound shortcut emits the corresponding `EngineCommand` (or focuses window for `Bring to front`) reliably even when Voise is minimized to tray. |
| `FR-KEY-005` | Implement **Push-to-Talk** with key-down unmute and key-up mute plus configurable short release delay (default `150 ms`) so trailing syllables are not clipped; play-safe interaction with `Mute mic` toggle. | Holding bound PTT key transmits voice cleanly; releasing mutes smoothly (5 ms ramp) after the release hold delay with zero audio pop. |
| `FR-KEY-006` | Detect duplicate shortcut conflicts in the Shortcuts UI and warn or replace cleanly when rebinding an already-assigned combo. | Binding an already-used combo clearly indicates the conflict instead of silently misfiring both actions. |
| `FR-KEY-007` | Persist all shortcut bindings in `config.toml` under `[shortcuts]` and pause shortcut execution while recording a new binding in the UI. | Restarting Voise preserves all bindings; pressing keys while recording does not accidentally trigger existing actions. |

### 3.6 Reserved Post-MVP Extension Points (`FR-EXT`)

| ID | Requirement | Design Obligation in MVP |
| --- | --- | --- |
| `FR-EXT-001` | **Soundboard Channel Slot:** Mixer must accept an auxiliary stereo/mono sample source mixed into `SFX -> Virtual` and `SFX -> Monitor`. | `MixerGraph` struct includes `sfx_monitor_gain` and `sfx_virtual_gain` + a lock-free `SfxBus` input trait/ringbuf hook from Phase 1. |
| `FR-EXT-002` | **Pluggable DSP Chain:** Voice chain must be composed of ordered `DspNode` stages so future Compressor, De-Esser, Pitch, or Reverb nodes append cleanly. | `VoicePipeline` iterates modular nodes (`InputGain -> Denoiser -> NoiseGate -> Eq3Band -> VoiceGain -> SoftLimiter`). |
| `FR-EXT-003` | **Soundboard & Preset Shortcuts (`My shortcuts`):** `ShortcutAction` enum and `My shortcuts` sub-tab must extend cleanly to `StopAllSounds`, `PlaySound(id)`, and `SelectPreset(id)` in Phase 5. | `ShortcutBinding` uses a tagged enum `ShortcutAction` in `voise-core` from Phase 1. |

## 4. Non-Functional Requirements (`NFR`)

| ID | Category | Requirement | Verification Method |
| --- | --- | --- | --- |
| `NFR-PERF-001` | Memory | Total Working Set RAM < **100 MB** in all modes (target: <= 30 MB RNNoise, <= 60 MB DeepFilterNet3, <= 35 MB in tray). Use `mimalloc` with idle `mi_collect` when minimized. | Measure via Windows Task Manager / `Get-Process` in release build across UI open, DeepFilterNet active, and minimized states. |
| `NFR-PERF-002` | CPU | Real-time audio worker thread must process each 10 ms frame in **< 3 ms** on Ryzen 3 5300U (RNNoise < 0.5 ms, DeepFilterNet3 < 3.0 ms). Zero heap allocations, zero mutex locks, zero file/log I/O inside WASAPI callbacks. | Unit benchmark + debug frame-time histogram + code audit of callback paths. |
| `NFR-PERF-003` | UI Efficiency | When window is minimized/hidden to tray, UI repaint rate drops to **0 FPS** (event-driven wake only). When visible, repaint capped cleanly (e.g., ~30 FPS for meters when idle, 60 FPS during active interaction). | Measure CPU while minimized to tray (< 0.2% UI thread CPU). |
| `NFR-PERF-004` | Latency | End-to-end algorithmic + buffering latency <= **25 ms** (RNNoise) and <= **45 ms** (DeepFilterNet3). | Sum known frame + hop + ring buffer target + WASAPI period; validate audibly with Hear Myself. |
| `NFR-REL-001` | Stability | Zero panics on malformed/missing devices, device hot-unplug, or corrupted `config.toml` (fall back to defaults and back up bad file). | Automated unit tests + manual unplug/replug soak test. |
| `NFR-REL-002` | Single Instance | Prevent launching duplicate Voise instances using a named Windows Mutex; second launch focuses the existing window. | Launch `voise.exe` twice and verify single process + window restore. |
| `NFR-PORT-001` | Backend Abstraction | Isolate Windows WASAPI COM calls exclusively inside `crates/voise-audio/src/windows/`. Core DSP (`voise-dsp`) and shared domain (`voise-core`) compile with zero Windows-specific dependencies. | `cargo test -p voise-core -p voise-dsp` runs purely platform-independent. |
| `NFR-MAINT-001` | Code Quality | Zero `unsafe` code in `voise-core`, `voise-dsp`, and `voise-ui` (`#![forbid(unsafe_code)]`). `unsafe` strictly isolated and documented in `voise-audio` Windows COM interop. Clean `cargo clippy --all-targets`. | Workspace lints + `cargo clippy` gate. |
| `NFR-MAINT-002` | Offline Privacy | Zero outbound network calls at runtime. All models (`nnnoiseless`, `deep_filter_rt` embedded weights) and fonts (`Figtree`, `JetBrains Mono`) are bundled locally. | Static dependency audit (no HTTP client crate in workspace). |
