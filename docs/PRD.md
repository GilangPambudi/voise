# Product Requirements Document (PRD) — Voise

- **Product Name:** Voise (*Voice Without Noise*)
- **Repository:** `D:\Github\voise`
- **Owner:** Master
- **Status:** Approved Baseline (v1.0)
- **Last Updated:** 2026-12-09

## 1. Executive Summary

Voise is a lightweight, native Rust real-time microphone audio processor and router for Windows. It replaces the heavy Voicemod V3 desktop application (~530–867 MB RAM across `Voicemod.exe` and multiple `QtWebEngineProcess.exe` Chromium instances) with a lean native app targeting **<100 MB RAM** (typical target **18–45 MB**) while delivering equal or superior microphone noise suppression, vocal clarity EQ, real-time monitoring, and a modular audio engine ready for future Soundboard and Voice FX expansion.

## 2. Problem Statement

On Master's personal Windows laptop (Lenovo V14 G2 ALC, Ryzen 3 5300U, ~9.8 GB usable RAM), running Voicemod V3 solely for microphone noise reduction and Clean Mic EQ consumes **~530–867 MB RAM** and noticeable idle CPU (~24% + 13% of 1 core across processes) because Voicemod bundles a full Chromium browser (`QtWebEngineCore`, Vue 3), game overlay hooks, soundboard services, telemetry, and ONNX AI voice-conversion engines into a single monolithic app.

Master needs system-wide clean microphone audio across **all Windows applications** (RustCord, Discord, Roblox, Zoom, OBS, Chrome, etc.) without sacrificing laptop memory or responsiveness.

## 3. Product Vision & Goals

1. **Primary Goal:** Deliver crystal-clear, real-time microphone audio system-wide on Windows with **<100 MB RAM** (stretch goal: 18–45 MB RAM) and minimal CPU load.
2. **Audio Quality Goal:** Match and surpass Voicemod V3's *Background Noise Reduction* (RNNoise) + *Clean Mic* EQ by offering a live-switchable **Dual Denoiser** (**RNNoise Lite** and **DeepFilterNet3 Deep**).
3. **UX Familiarity Goal:** Provide a clean, Voicemod-inspired desktop shell (Sidebar + Basic/Mixer Mode + Right Preset Panel + Bottom Dock) in both **Dark Mode** and **Light Mode**, using English UI copy.
4. **Extensibility Goal:** Architect the audio core from day one with a 2-bus mixer (Virtual Mic Bus + Headphones Monitor Bus) and extensible DSP/channel slots so future Voicemod features (Soundboard, Global Shortcuts, Voice Lab FX, Voice Presets) plug in cleanly without rewriting the engine.

## 4. Target User & Hardware Environment

- **Primary User:** Master (personal daily use first; optional public sharing later with a VB-Cable prerequisite disclaimer).
- **Primary Machine:** Windows 11 x64, AMD Ryzen 3 5300U (AVX2 supported), ~9.8 GB usable RAM, limited `C:` space (projects/tool caches belong on `D:`).
- **Primary Audio Gear:**
  - Input Mic: `Microphone (KiiP M9)` (USB, 48 kHz, 2ch)
  - Monitor Output: `Headphones (Realtek(R) Audio)` (48 kHz, 2ch)
  - Virtual Routing Cable: **VB-Cable** (`CABLE Input` -> `CABLE Output`, user-renamable to `Voise Microphone` in Windows Sound Settings)
- **Consumer Apps:** RustCord, Discord, Roblox, OBS Studio, Zoom, Chrome, and any standard Windows audio capture app.

## 5. Voicemod Feature Parity Map

| Voicemod V3 Feature | Voise Phase | Scope & Notes |
| --- | --- | --- |
| Input Mic Selection + Volume + Live Level Meter | **Phase 1–3 (MVP)** | Full parity; target green zone + clip amber zone |
| Output Headphones Selection + Volume | **Phase 1–3 (MVP)** | Monitor output for Hear Myself & future Soundboard |
| Virtual Microphone Routing (`voicemodvad.sys`) | **Phase 1 (MVP)** | Routed via installed signed **VB-Cable** (`CABLE Input`) |
| Background Noise Reduction (RNNoise) | **Phase 2 (MVP)** | **Upgraded:** Dual live-switchable **RNNoise** (`nnnoiseless`) + **DeepFilterNet3** (`deep_filter_rt`) |
| Noise Gate + dB Threshold Slider (`-80` to `-10 dB`) | **Phase 2 (MVP)** | Hysteresis open/close + attack/hold/release smoothing |
| Bypass System Audio Processing (WASAPI Raw) | **Phase 2 (MVP)** | `AUDCLNT_STREAMOPTIONS_RAW` via WASAPI COM interop |
| Clean Mic Preset (Voice Volume, Bass, Mid, Treble) | **Phase 2–3 (MVP)** | 3-band Biquad EQ + soft limiter + `Clean Mic` & `Flat / Raw` presets |
| Basic Mode & Mixer Mode (2-bus routing) | **Phase 3 (MVP)** | Input fader, Voices (Monitor/Virtual), SFX placeholder slot, Master Outputs |
| Bottom Dock (Engine Power, Mic Mute, Hear Myself) | **Phase 3 (MVP)** | Plus live active status pill & RAM/rate telemetry |
| Active App Detection ("Connected to rustcord") | **Phase 4 (MVP Polish)** | WASAPI `IAudioSessionManager2` capture session observer on Virtual Mic |
| System Tray + Close-to-Tray + Auto-Start | **Phase 3–4 (MVP)** | Tray menu (Show/Hide, Mute, Noise Reduction toggle, Quit) |
| Dark Mode + Light Mode | **Phase 3 (MVP)** | First-class token-driven Dark & Light themes |
| Global Shortcuts / Hotkeys (Mute, Push-to-Talk, Swap Preset, Hear Myself, Bring to Front) | **Phase 3 (MVP)** | System-wide via Windows Raw Input (`RIDEV_INPUTSINK`) so Push-to-Talk (`Q`) & `LAlt` combos work without swallowing game keys |
| Soundboard (MP3/OGG/WAV playback, overlap/stop, Stop-all shortcut) | **Phase 5 (Post-MVP)** | Mixer `SFX` channel already pre-wired in MVP engine; per-sound shortcuts join `My shortcuts` |
| Voice Lab / Custom DSP Effects (Pitch, Reverb, Compressor, DeEsser) | **Phase 6 (Post-MVP)** | Extensible `AudioProcessor` trait chain |
| Status Overlay (mute, active voice, playing sound; 8 anchors + X/Y offset, primary monitor) | **Post-MVP, Windows (2026-12-16)** | Master's call after an audit: native Win32 layered window, redraw on change only, no egui viewport, no game hooks; Linux later |
| Radial Wheel / Cloud Account / AI Voice Changer (ParamVC) | **Out of Scope** | Explicitly excluded to preserve <100 MB footprint and zero bloat |

## 6. Release Scope

### 6.1 MVP (v1.0 — Daily Voicemod Replacement)

Must completely replace Master's current Voicemod workflow:
1. Real-time capture from physical mic -> 48 kHz internal processing -> VB-Cable Input (Virtual Mic Bus) + optional Headphones (Monitor Bus).
2. Live-switchable Background Noise Reduction: **RNNoise (Lite)** and **DeepFilterNet3 (Deep)**, plus bypass toggle.
3. Noise Gate with configurable threshold (`-80 dB` to `-10 dB`).
4. Bypass Windows Audio Processing toggle (WASAPI Raw mode).
5. Clean Mic vocal processor (Voice Volume, Bass, Mid, Treble sliders) + `Clean Mic` (default Mid 79) and `Flat / Raw` presets.
6. Native Rust `egui` UI with **Dark Mode + Light Mode**, **Basic Mode + Mixer Mode**, **Bottom Dock** (Power, Mute, Hear Myself, Status), and **Right Preset Panel**.
7. System Tray integration (minimize/close to tray while audio keeps running, quick mute/toggle, launch at Windows startup option).
8. **Global Shortcuts (System Shortcuts tab):** System-wide keybinds working in the background & while gaming (without blocking game keys), supporting **Mute Mic On/Off**, **Push-to-Talk** (key-down/key-up hold), **Swap Preset** (Clean Mic <-> Flat), **Processing Engine On/Off/Toggle**, **Hear Myself On/Off/Toggle**, **Noise Reduction On/Off/Toggle**, **Switch Denoiser (RNNoise <-> DeepFilterNet3)**, and **Bring to Front**, with left/right modifier distinction (`LAlt`, `RAlt`, `LCtrl`, `LShift`) and `My shortcuts` slot ready for Phase 5 Soundboard.
9. Persistent local configuration (`config.toml`) saved automatically on changes.
10. Automatic recovery from sample rate differences, inter-device clock drift, and USB mic disconnect/reconnect.

### 6.2 Post-MVP (v1.1+ — Planned Expansion)

1. **Soundboard:** Load local `.wav`/`.mp3`/`.ogg` clips, play into Virtual Mic + Monitor with independent volume faders, overlap/cut-off modes, plus `Stop all sounds` and per-sound shortcuts in `My shortcuts`.
2. **Custom Presets & Voice FX:** Save/load user EQ profiles, optional Compressor, De-Esser, Pitch/Formant nodes, and per-preset shortcuts.
3. **Optional Linux (PipeWire) Backend:** Portable `AudioBackend` trait for future use on Master's CachyOS office laptop.

## 7. Explicit Non-Goals (Guardrails Against Scope Creep)

1. **No custom kernel-mode Windows driver (`.sys`):** Kernel drivers on Windows 11 require paid EV Code Signing + Microsoft Attestation signing; Test Signing Mode breaks anti-cheat games (e.g., Roblox). Voise uses signed VB-Cable instead.
2. **No Chromium, Electron, QtWebEngine, or WebView2 UI:** UI must remain 100% native Rust.
3. **No cloud account, login, telemetry, analytics, or online store:** 100% local, offline-first.
4. **No heavy generative AI voice conversion (ParamVC / RVC / Diffusion):** Keeps CPU/RAM minimal and avoids GPU/ONNX bloat.

## 8. Success Metrics

| Metric | Target | Hard Ceiling |
| --- | --- | --- |
| Total Working Set RAM (RNNoise, UI open) | <= 30 MB | < 100 MB |
| Total Working Set RAM (DeepFilterNet3, UI open) | <= 60 MB | < 100 MB |
| Total Working Set RAM (Minimized to Tray) | <= 35 MB | < 80 MB |
| Steady-state CPU usage (Ryzen 3 5300U, RNNoise) | <= 2% total CPU | < 5% total CPU |
| Steady-state CPU usage (Ryzen 3 5300U, DeepFilterNet3) | <= 5% total CPU | < 10% total CPU |
| End-to-end audio latency (RNNoise) | <= 25 ms | <= 40 ms |
| End-to-end audio latency (DeepFilterNet3) | <= 45 ms | <= 60 ms |
| Continuous stability (no crackle/drift/underrun) | >= 4 hours | Zero crashes |
| Cold startup to active audio routing | <= 1.5 s | <= 3.0 s |
