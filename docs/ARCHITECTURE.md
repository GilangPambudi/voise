# System Architecture — Voise

- **Document Version:** 1.0
- **Last Updated:** 2026-12-09
- **Status:** Architectural Blueprint (Frozen Contracts for Phase 1–4)

## 1. Architectural Principles

1. **Real-Time Safety First:** Audio capture, DSP, and render threads never block on locks, never allocate heap memory inside callbacks, never touch disk, and never wait on UI frames.
2. **Strict Separation of Concerns:** Platform audio I/O (`voise-audio`), pure math & neural DSP (`voise-dsp`), shared state/contracts (`voise-core`), and native GUI (`voise-ui`) live in separate workspace crates so workers can build and unit-test each crate independently.
3. **Zero Web Runtime Overhead:** 100% native Rust (`eframe` + `egui` + `mimalloc`), keeping active RAM well under 100 MB and idle tray RAM under 35 MB.
4. **Build for Tomorrow, Ship for Today:** MVP ships clean noise suppression + Clean Mic EQ + Basic/Mixer Mode + Tray, while the 2-bus mixer, `DspNode` chain, and `EngineCommand` bus already accommodate Phase 5 Soundboard and Global Shortcuts without refactoring core audio threads.

## 2. Cargo Workspace Layout

```text
D:\Github\voise\
├── Cargo.toml                         # Workspace manifest + release/dev profiles
├── crates/
│   ├── voise-core/                    # Pure domain types, frozen contracts, config.toml, telemetry atomics (#![forbid(unsafe_code)])
│   │   ├── Cargo.toml
│   │   └── src/
│   │       ├── lib.rs
│   │       ├── config.rs              # Persistent VoiseConfig (serde + toml)
│   │       ├── commands.rs            # EngineCommand & EngineEvent enums
│   │       ├── devices.rs             # AudioDeviceInfo, DeviceKind, RouteStatus
│   │       ├── dsp_params.rs          # DenoiserEngine, NoiseGateParams, EqParams, PresetId, MixerGains
│   │       ├── shortcuts.rs           # KeyCombo, KeyCode, ModifierMask (L/R aware), ShortcutAction, ShortcutMap
│   │       └── telemetry.rs           # Lock-free AtomicTelemetry (RMS, peak, frame_us, xruns, active_engine)
│   │
│   ├── voise-dsp/                     # Pure Rust DSP + Dual Denoiser + 2-Bus Mixer (#![forbid(unsafe_code)])
│   │   ├── Cargo.toml
│   │   └── src/
│   │       ├── lib.rs
│   │       ├── pipeline.rs            # VoicePipeline (48 kHz / 480-sample frame processor)
│   │       ├── denoiser/
│   │       │   ├── mod.rs             # Denoiser trait + DualDenoiser (hot-swap + 15 ms crossfade)
│   │       │   ├── rnnoise.rs         # nnnoiseless adapter (480 samples, +-32768 scaling)
│   │       │   └── deepfilter.rs      # deep_filter_rt (DfTract) adapter (480 samples, +-1.0)
│   │       ├── noise_gate.rs          # Hysteresis gate (attack/hold/release)
│   │       ├── eq.rs                  # 3-band Biquad EQ (Bass 120 Hz, Mid 1.8 kHz, Treble 8 kHz)
│   │       ├── limiter.rs             # Gentle soft-knee limiter (-0.5 dBFS ceiling)
│   │       ├── resampler.rs           # Rubato wrapper + drift-compensated fractional rate trim
│   │       └── mixer.rs               # 2-bus MixerGraph (Voice + SFX slot -> Virtual Mic & Monitor)
│   │
│   ├── voise-audio/                   # OS Audio I/O backend (WASAPI isolated under src/windows/)
│   │   ├── Cargo.toml
│   │   └── src/
│   │       ├── lib.rs                 # AudioEngine coordinator + AudioBackend trait
│   │       ├── runner.rs              # Dedicated high-priority DSP worker thread + lifecycle state machine
│   │       └── windows/
│   │           ├── mod.rs             # Device enumeration, COM init (COINIT_MULTITHREADED), MMCSS Pro Audio
│   │           ├── capture.rs         # Event-driven WASAPI capture + AUDCLNT_STREAMOPTIONS_RAW fallback
│   │           ├── render.rs          # Event-driven WASAPI render (Virtual Mic sink + on-demand Monitor sink)
│   │           ├── hotplug.rs         # IMMNotificationClient device add/remove/default-change watcher
│   │           └── sessions.rs        # IAudioSessionManager2 consumer process detector ("Connected to ...")
│   │
│   └── voise-ui/                      # Native egui UI components & theme system (#![forbid(unsafe_code)])
│       ├── Cargo.toml
│       └── src/
│           ├── lib.rs                 # VoiseApp (eframe::App)
│           ├── theme.rs               # Dark & Light token tables + egui::Visuals builder + font loader
│           ├── icons.rs               # Vector/SVG icon primitives (Lucide-inspired clean strokes)
│           ├── widgets/
│           │   ├── mod.rs
│           │   ├── toggle.rs          # Pill switch widget
│   │   │   │   ├── meter.rs           # 28-segment RMS/peak horizontal & vertical level meter
│   │   │   │   ├── slider.rs          # Horizontal slider + monospace value chip & vertical mixer fader
│   │   │   │   └── cards.rs           # Section cards, segmented tabs, engine cards
│   │       └── views/
│   │           ├── mod.rs
│   │           ├── titlebar.rs        # Brand, live metric pill, Dark/Light toggle
│   │           ├── sidebar.rs         # Left nav (Audio, Soundboard Soon, Voice Lab Soon, Shortcuts Soon)
│   │           ├── basic_mode.rs      # Input/Output cards, Dual Denoiser card, Noise Gate + Raw card
│   │           ├── mixer_mode.rs      # Input, Voices & Sounds (Mon/Virt), Master Buses vertical faders
│   │           ├── general_tab.rs     # Startup, Close-to-tray, Virtual Mic override, Diagnostics
│   │           ├── shortcuts_tab.rs   # System shortcuts 2-col editor, live key recorder, My shortcuts (Phase 5)
│   │           ├── right_panel.rs     # Active Preset hero card, Clean Mic / Flat switcher, 3-band EQ
│   │           └── bottom_dock.rs     # Floating Power / Mute / Hear Myself dock + active status
│   │
└── apps/
    └── voise/                         # Thin desktop binary entrypoint
        ├── Cargo.toml
        ├── build.rs                   # Windows app icon + manifest embedding
        ├── assets/
        │   ├── fonts/                 # Bundled Figtree (Regular/Medium/SemiBold/Bold) & JetBrains Mono
        │   └── icons/                 # App & tray icons (normal, muted, bypassed)
        └── src/
            ├── main.rs                # mimalloc global allocator, single-instance mutex, logging, launch
            ├── tray.rs                # Win32 tray icon + context menu bridged to EngineCommand
            ├── hotkeys.rs             # Windows Raw Input (RIDEV_INPUTSINK) global shortcuts & Push-to-Talk
            ├── startup.rs             # HKCU Run registry helper for Launch at Startup
            └── memory.rs              # Working set telemetry reader + idle mimalloc collect trigger
```

## 3. Dependency Policy & Verified Crates

Exact semver pins are resolved against crates.io during Phase 1 `Cargo.toml` creation and recorded in `CHECKPOINT.md`. Every crate below has been verified for purpose and pure-Rust compatibility:

| Layer | Crate | Role | Notes |
| --- | --- | --- | --- |
| UI | `eframe` / `egui` | Native GPU-accelerated UI | Same proven pattern as RustCord (~50 MB RAM) |
| Allocator | `mimalloc` + `libmimalloc-sys` (`extended`) | Low fragmentation + `mi_collect` when minimized to tray | Prevents RSS retention after closing UI |
| Denoiser (Lite) | `nnnoiseless` (`default-features = false`) | Pure-Rust RNNoise port (48 kHz / 480 samples) | Zero C build; disables CLI bin feature |
| Denoiser (Deep) | `deep_filter_rt` (`tract::DfTract`) | Pure-Rust DeepFilterNet3 (48 kHz / 480 samples) | Runs on CPU via `tract`; embedded model; requires `opt-level >= 2` even in dev |
| Audio I/O (Win) | `wasapi` + `windows` | Event-driven WASAPI shared capture/render, raw mode COM, hot-plug, session detection | Exact IMMDevice IDs + `AUDCLNT_STREAMOPTIONS_RAW` |
| Lock-Free Ringbuf | `rtrb` | Single-producer single-consumer real-time ring buffers | Zero allocation, wait-free push/pop |
| Resampling | `rubato` | High-quality sample-rate conversion + drift compensation | Converts 44.1/96 kHz <-> 48 kHz cleanly |
| Channels | `crossbeam-channel` | Non-RT control/event queues (UI/Tray <-> Audio Coordinator) | Bounded channels; audio worker uses `try_recv()` |
| Config | `serde` + `toml` + `directories` | `%APPDATA%\Voise\config.toml` | Atomic write-and-rename persistence |
| Tray | `tray-icon` + `muda` | Native Windows system tray + menu | Lightweight Win32 integration |
| Global Shortcuts | `windows` (`Win32_UI_Input`, `Win32_UI_Input_KeyboardAndMouse`) | Raw Input (`RIDEV_INPUTSINK`) global key-down/key-up | Non-blocking (never swallows game keys), supports Push-to-Talk & `LAlt`/`RAlt` distinction; avoids `RegisterHotKey` limitations |
| Logging | `log` + `simplelog` (or `fern`) | File diagnostics in `%LOCALAPPDATA%\Voise\logs\voise.log` | Never called inside RT audio callbacks |

### Mandatory Cargo Profile Setting

Neural inference (`deep_filter_rt` / `tract`) and `egui` rendering crawl in unoptimized debug mode (`opt-level = 0`), causing audio underruns during development. The workspace `Cargo.toml` MUST include:

```toml
[profile.dev.package."*"]
opt-level = 2

[profile.release]
opt-level = 3
lto = "thin"
codegen-units = 1
strip = true
```

## 4. Threading & Lock-Free Dataflow Model

```text
                    +---------------------------------------------------+
                    |  Main Thread (UI + Win32 Event Loop + Tray)       |
                    |  - eframe/egui (0 FPS when hidden in tray)        |
                    |  - Sends EngineCommand via crossbeam Sender       |
                    |  - Reads AtomicTelemetry (lock-free Relaxed loads)|
                    +-------------------------+-------------------------+
                                              | EngineCommand (non-blocking)
                                              v
+----------------------+   rtrb (f32)   +-----------------------------+   rtrb (f32)   +-------------------------+
| WASAPI Capture Thread| -------------> | DSP Worker Thread           | -------------> | WASAPI Virtual Render   |
| (MMCSS "Pro Audio")  |                | (MMCSS "Pro Audio")         |                | (VB-Cable Input, ProAud)|
| - KiiP M9            |                | - try_recv(EngineCommand)   |                +-------------------------+
| - Event-driven       |                | - Downmix + Resample -> 48k |
| - Optional RAW mode  |                | - 480-sample framing        |   rtrb (f32)   +-------------------------+
+----------------------+                | - InputGain -> DualDenoiser | -------------> | WASAPI Monitor Render   |
                                        |   -> Gate -> 3-Band EQ      |  (only when    | (Headphones, on-demand) |
                                        |   -> Limiter -> 2-Bus Mixer |  Hear Myself   +-------------------------+
+----------------------+                | - Writes AtomicTelemetry    |  or SFX ON)
| Loader / Watcher Thr |                +-----------------------------+
| - Lazy DfTract load  | --- sends Box<DfTract> via EngineCommand --->
| - IMMNotification    | --- sends DeviceChanged / Reconnect -------->
| - Session Watcher    | --- updates active consumer list ----------->
| - Config Debouncer   | --- writes %APPDATA%\Voise\config.toml ----->
+----------------------+
```

### Critical Thread Invariants

1. **Audio threads never load ML models:** `DfTract::default()` initialization happens on the background loader thread (~150–400 ms once) and the ready `Box<DfTract>` is transferred into the DSP worker thread via `EngineCommand::InstallDeepFilter(Box<DfTract>)`. Until ready, Voise immediately processes audio with RNNoise (or shows "Loading DeepFilterNet3..." badge) so startup audio stays instant.
2. **Audio threads never take a `Mutex`:** All live slider adjustments (gains, EQ, gate threshold, mute, engine toggle) arrive either via `AtomicU32` (f32 bit-packed) or `crossbeam_channel::Receiver::try_recv()` drained once per 10 ms frame.
3. **Zero heap allocation per frame:** All frame scratch buffers (`[f32; 480]`, `ndarray::Array2` for `DfTract`, resampler buffers, output staging buffers) are pre-allocated once when initializing the pipeline.
4. **Drop-off-thread:** Replaced heavy objects (such as an old `Box<DfTract>` or torn-down resampler) are sent back to the background thread to be dropped so `free()` never runs on the real-time thread.

## 5. Frozen Interface Contracts (Between Crates)

Parallel workers MUST honor these core types defined in `voise-core`:

1. **`DenoiserEngine`**: `enum DenoiserEngine { Rnnoise, DeepFilterNet3 }`
2. **`PresetId`**: `enum PresetId { CleanMic, FlatRaw }`
3. **`EngineCommand`**:
   - `SetInputDevice(Option<String>)`
   - `SetVirtualOutputDevice(Option<String>)`
   - `SetMonitorOutputDevice(Option<String>)`
   - `SetEnginePower(bool)`
   - `SetMuted(bool)`
   - `SetPushToTalkActive(bool)` (and `SetPushToTalkMode { enabled: bool, release_delay_ms: u32 }`)
   - `SetHearMyself(bool)`
   - `SetNoiseReductionEnabled(bool)`
   - `SetDenoiserEngine(DenoiserEngine)`
   - `SetNoiseGate { enabled: bool, threshold_db: f32 }`
   - `SetBypassWindowsFx(bool)`
   - `SetPreset(PresetId)`
   - `SetEq(EqParams)` (`voice_volume: f32`, `bass: f32`, `mid: f32`, `treble: f32`)
   - `SetMixerGains(MixerGains)` (`mic_input`, `voice_monitor`, `voice_virtual`, `sfx_monitor`, `sfx_virtual`, `master_monitor`, `master_virtual`)
   - `RefreshDevices`
   - `Shutdown`
4. **`EngineEvent`** (Audio -> UI):
   - `DevicesUpdated(DeviceInventory)`
   - `RouteStatusChanged(RouteStatus)` (`Active`, `Reconnecting`, `VirtualCableMissing`, `DeviceError(String)`)
   - `DeepFilterLoadState(ModelLoadState)` (`Unloaded`, `Loading`, `Ready`, `Failed(String)`)
   - `ConnectedAppsChanged(Vec<String>)`
   - `RawModeFallbackNotice(String)`
5. **`ShortcutMap` & `ShortcutAction`** (in `voise-core::shortcuts`):
   - `ModifierMask` bitflags distinguishing `LAlt`, `RAlt`, `LCtrl`, `RCtrl`, `LShift`, `RShift` (plus side-agnostic `Alt`, `Ctrl`, `Shift`)
   - `KeyCombo { modifiers: ModifierMask, key: KeyCode }`
   - `ShortcutAction`: `SwapPreset`, `ProcessingOn`, `ProcessingOff`, `ProcessingToggle`, `HearMyselfOn`, `HearMyselfOff`, `HearMyselfToggle`, `NoiseReductionToggle`, `SwitchDenoiser`, `MuteToggle`, `PushToTalk`, `BringToFront` (plus Phase 5: `StopAllSounds`, `PlaySound(String)`)
6. **`AtomicTelemetry`** (Shared `Arc<AtomicTelemetry>`):
   - `input_rms_bits: AtomicU32`
   - `input_peak_bits: AtomicU32`
   - `output_rms_bits: AtomicU32`
   - `process_time_us: AtomicU32`
   - `xrun_count: AtomicU64`
   - `active_sample_rate: AtomicU32`
   - `active_latency_ms: AtomicU32`

## 6. Memory & Tray Lifecycle Strategy

1. **Startup:** Create single-instance Windows Mutex (`Local\VoiseSingleInstanceMutex`). If already held, signal existing window to restore and exit cleanly.
2. **Visible Mode:** `eframe` renders with `wgpu` or `glow` (OpenGL — check `glow` first as RustCord uses `glow` with ~50 MB total RAM; `wgpu` on Windows DX12 can reserve extra VRAM/working set!). Repaint interval adapts: 33 ms (~30 FPS) when audio is active for smooth meters, immediately on pointer/keyboard input.
3. **Minimized / Closed to Tray:** Hide window (`ViewportCommand::Visible(false)`), pause meter repaint requests (0 FPS UI), and trigger `mimalloc` memory collection (`mi_collect(true)`) + Windows `EmptyWorkingSet` hint if appropriate, dropping total RAM to the 15–35 MB floor while the DSP + WASAPI threads continue untouched.

## 7. Future Expansion Hooks (Phase 5+)

1. **Soundboard (`voise-soundboard` crate):** Decodes local `.wav`/`.mp3`/`.ogg` files with `symphonia` on a decoder thread, resamples to 48 kHz, and pushes chunks into a dedicated `rtrb` consumer already registered on `MixerGraph`'s `SFX` slot; adds `StopAllSounds` & `PlaySound(id)` actions to `My shortcuts`.
2. **Voice Lab (`voise-dsp` nodes):** Adds `CompressorNode`, `DeEsserNode`, `PitchShiftNode` implementing the same `DspNode` trait inside `VoicePipeline`.
