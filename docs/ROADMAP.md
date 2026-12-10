# Implementation Roadmap — Voise

- **Document Version:** 1.0
- **Last Updated:** 2026-12-09
- **Tracks:** [SRS.md](SRS.md), [ARCHITECTURE.md](ARCHITECTURE.md), [ORCHESTRATION.md](ORCHESTRATION.md)

## Phase 0 — Environment & Repo Readiness

### 0A. Repository, Design & CI Baseline `[DONE]`
- [x] Initialize `D:\Github\voise` git repository (`main` branch).
- [x] Create `PRD.md`, `SRS.md`, `ARCHITECTURE.md`, `AUDIO_ENGINE_SPEC.md`, `DESIGN_SYSTEM.md` (v2.0 synced to Blue `#5B8CFF` + Pixel V + General/Shortcuts), `ORCHESTRATION.md`, `ROADMAP.md`, `SETUP_WINDOWS.md`.
- [x] Create `AGENTS.md`, `CLAUDE.md`, `CHECKPOINT.md`, `.github/workflows/ci.yml` (`windows-latest`), and interactive reference mockups (`v5` & `v6`).

### 0B. GitHub Remote & Local VB-Cable `[TODO]`
- [ ] Initial commit & create GitHub repo `GilangPambudi/voise` (with Master's approval) and verify `.github/workflows/ci.yml` runs cleanly.
- [ ] Install **VB-Cable** locally on Windows per `docs/SETUP_WINDOWS.md` and verify both `CABLE Input` and `CABLE Output` default to `48000 Hz` (needed before testing `voise.exe` artifacts; does not block Phase 1–3 coding).
- [ ] Update `CHECKPOINT.md` with GitHub repo URL and VB-Cable verification.

## Phase 1 — Workspace Scaffold & Contract Freeze (`voise-core`)

- [ ] Create root `Cargo.toml` workspace manifest with `[profile.dev.package."*"] opt-level = 2` and release profile (`lto = "thin"`, `strip = true`).
- [ ] Resolve and pin exact crates.io versions (`eframe`, `egui`, `wasapi`, `windows`, `nnnoiseless`, `deep_filter_rt`, `rtrb`, `rubato`, `crossbeam-channel`, `tray-icon`, `muda`, `mimalloc`, `serde`, `toml`, `directories`).
- [ ] Implement `crates/voise-core` (`#![forbid(unsafe_code)]`):
  - `VoiseConfig` (`config.toml` load/save/corrupt-file fallback)
  - `EngineCommand` & `EngineEvent`
  - `AudioDeviceInfo`, `DeviceInventory`, `RouteStatus`
  - `DenoiserEngine`, `PresetId`, `EqParams`, `NoiseGateParams`, `MixerGains`
  - `ShortcutAction`, `KeyCombo`, `ModifierMask`, `ShortcutMap`
  - `AtomicTelemetry`
- [ ] Pass Gate 1 (`cargo check -p voise-core`, `cargo clippy -p voise-core`, `cargo test -p voise-core`).
- [ ] Freeze `voise-core` in `CHECKPOINT.md` to unlock parallel Phase 2 & Phase 3 workers.

## Phase 2 — Audio Engine & Dual Denoiser (`voise-dsp` + `voise-audio`)

*(Can run in parallel: Worker A on `voise-dsp`, Worker B on `voise-audio`)*

### 2A. Pure Rust DSP & Dual Denoiser (`voise-dsp`)
- [ ] `Denoiser` trait + `RnnoiseDenoiser` (`nnnoiseless`, verified `+-32768.0` scaling).
- [ ] `DeepFilterDenoiser` (`deep_filter_rt::tract::DfTract`, normalized `+-1.0` scaling, background-constructible `Send`).
- [ ] `DualDenoiser` hot-swap manager with click-free 10 ms linear crossfade.
- [ ] `NoiseGate` (`-80..-10 dB`, 4 dB hysteresis, 5/80/120 ms envelope).
- [ ] `Eq3Band` (RBJ Biquad: Bass 120 Hz low-shelf, Mid 1.8 kHz peak, Treble 8 kHz high-shelf) + `Clean Mic` & `Flat / Raw` presets.
- [ ] `SoftLimiter` (`-0.5 dBFS` ceiling) + parameter smoothing.
- [ ] `MixerGraph` (2-bus: Virtual Mic & Monitor Headphones + reserved `SFX` channel slot).
- [ ] `DriftResampler` (`rubato` 48 kHz adaptation + PI drift controller within +-0.5%).
- [ ] Pass Gate 2 (all unit tests & clippy clean).

### 2B. Windows WASAPI Backend (`voise-audio`)
- [ ] WASAPI device enumerator (`IMMDeviceEnumerator`), persistent device IDs, VB-Cable auto-detect, loopback prevention guard.
- [ ] Event-driven WASAPI capture (`capture.rs`) with optional `AUDCLNT_STREAMOPTIONS_RAW` (`IAudioClient2::SetClientProperties`) and safe fallback.
- [ ] Event-driven WASAPI render (`render.rs`) for Virtual Mic sink + on-demand Monitor Headphones sink (stopped when `Hear Myself == false`).
- [ ] MMCSS `"Pro Audio"` thread priority + dedicated DSP runner thread + background `DfTract` lazy loader thread.
- [ ] Pass Gate 3 (`cargo check`, `cargo clippy`, RT-safety audit).

## Phase 3 — Native Rust UI & Desktop Shell (`voise-ui` + `apps/voise`)

*(Worker C on `voise-ui` can run in parallel with Phase 2 once `voise-core` is frozen)*

### 3A. Native `egui` Interface (`voise-ui`)
- [ ] Bundle **Figtree** and **JetBrains Mono** fonts into `apps/voise/assets/fonts/`.
- [ ] Implement `ThemeTokens` for **Dark Mode** and **Light Mode** (`theme.rs`) matching `DESIGN_SYSTEM.md`.
- [ ] Build custom polished widgets: `pill_switch`, `segmented_meter` (28 segments), `styled_slider` + monospace chip, `vertical_fader`, `engine_card`.
- [ ] Implement full layout shell: Titlebar (telemetry pill + Dark/Light switch), Left Sidebar, Top Tabs (`Audio`, `General`, `Shortcuts`), Basic Mode, Mixer Mode, `Shortcuts` tab (`System shortcuts` 2-col editor + live key recorder + `My shortcuts` Phase 5 placeholder), Right Preset Panel (`Clean Mic` / `Flat` + 3-band EQ), Bottom Floating Dock (`Power`, `Mute`, `Hear Myself`, Status).
- [ ] Inline non-blocking warning banner if VB-Cable is not detected.
- [ ] Pass Gate 4 (`cargo check`, `cargo clippy`).

### 3B. Desktop Binary Integration (`apps/voise`)
- [ ] Wire `mimalloc` global allocator + idle `mi_collect` when hidden to tray.
- [ ] Single-instance Windows Mutex + restore existing window on second launch.
- [ ] Native System Tray (`tray-icon` + `muda`) with Mute, Noise Reduction toggle, Engine switcher, Show/Hide, Quit.
- [ ] Global Shortcuts & Push-to-Talk (`apps/voise/src/hotkeys.rs`) via Windows Raw Input (`RIDEV_INPUTSINK`) supporting key-down/key-up PTT, `LAlt`/`RAlt` distinction, and zero game-key swallowing.
- [ ] Debounced `config.toml` persistence (including `[shortcuts]`) + `General` tab Launch-at-Startup (`HKCU\...\Run`) + Start Minimized.
- [ ] Live RAM telemetry reader (Win32 `GetProcessMemoryInfo` Working Set).

## Phase 4 — Real-World Stabilization & Verification

- [ ] `IMMNotificationClient` hot-plug & sample-rate-change auto-recovery (`hotplug.rs`).
- [ ] `IAudioSessionManager2` active consumer app detection (`Connected to rustcord.exe` in Bottom Dock).
- [ ] With Master's explicit build approval: compile release build, run real audio test (`KiiP M9 -> Voise -> VB-Cable -> RustCord/Discord/OBS`).
- [ ] Measure real RAM & CPU on Ryzen 3 5300U across RNNoise, DeepFilterNet3, UI open, and minimized to tray (verify **<100 MB** ceiling).
- [ ] Unplug/replug KiiP M9 mid-call soak test & multi-hour drift check.

## Phase 5+ — Post-MVP Expansion (Voicemod Parity Roadmap)

1. **Phase 5 — Soundboard & Custom Sound Shortcuts:**
   - Add `crates/voise-soundboard` (`symphonia` decoder -> `SFX` channel slot already wired in `MixerGraph`).
   - Add `StopAllSounds` and per-sound `PlaySound(id)` triggers into `My shortcuts` (reusing the Phase 3 Raw Input hotkey engine).
   - Enable `Soundboard` sidebar tab.
2. **Phase 6 — Voice Lab & Custom Presets:**
   - User-defined preset creation/saving/deleting.
   - Additional `DspNode` processors: Compressor, De-Esser, High-Pass Filter, Pitch/Formant Shifter, Reverb.
3. **Phase 7 — Linux Backend (branch `feat/linux-support`, 2026-12-10):**
   - Native PipeWire backend in `voise-audio/src/linux/` (pipewire-rs 0.10, not `cpal`): capture, built-in `Voise Microphone` source, Hear Myself, hotplug and consumer app watchers.
   - App: evdev global shortcuts/PTT, ksni tray, XDG autostart, single instance, `packaging/arch/PKGBUILD`, CI job in `archlinux:latest`.
   - Remaining: hardware test on the CachyOS laptop (GNOME Wayland, KiiP M9, Discord, Sober).
