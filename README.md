# Voise — Voice Without Noise

Lightweight, native Rust real-time microphone noise suppression and audio routing app for Windows and Linux (Arch / CachyOS with PipeWire). Built as a fast, low-RAM (<100 MB) replacement for Voicemod's daily microphone workflow, with a modular audio engine designed to grow into Soundboard, Voice FX, and Shortcuts.

## Core Highlights

1. **100% Native Rust**: Native GPU-accelerated UI (`eframe`/`egui`) with no Chromium, Electron, or WebView overhead. Target RAM usage: 18–45 MB (hard ceiling <100 MB).
2. **Dual Real-Time Denoiser**: Switch live between **RNNoise** (`nnnoiseless`, ultra-light) and **DeepFilterNet3** (`deep_filter_rt`, cleaner speech enhancement) on a unified 48 kHz / 10 ms frame pipeline.
3. **Daily Mic Processing**: Clean Mic 3-band vocal EQ (Bass, Mid, Treble), Noise Gate with dB threshold, WASAPI Raw Mode (Bypass Windows Audio FX), and soft limiter.
4. **System-Wide Virtual Mic Routing**: Routes cleaned audio into VB-Cable (`CABLE Input` -> `CABLE Output`) so Discord, RustCord, Roblox, Zoom, OBS, and browsers all receive clean audio. On Linux, Voise creates its own PipeWire source `Voise Microphone`, no extra driver needed.
5. **Voicemod-Inspired Shell (Dark + Light Mode)**: Clean zinc + blue (`#5B8CFF` / `#2F5FE0`) design system (Figtree + JetBrains Mono, Pixel V logo), Basic Mode, 2-bus Mixer Mode, Global Shortcuts & Push-to-Talk, Hear Myself, Mute, and System Tray support.
6. **GitHub Actions CI Builds**: Checks, clippy, unit tests, and release `voise.exe` builds run on `windows-latest` via `.github/workflows/ci.yml` (no local Rust/MSVC installation needed). A second job builds and tests the Linux binary in an `archlinux:latest` container.

## Documentation Index

| Document | Purpose |
| --- | --- |
| [AGENTS.md](AGENTS.md) | Standing rules, technical invariants, and anti-hallucination protocol for AI agents and orchestrators |
| [CHECKPOINT.md](CHECKPOINT.md) | Live session state, locked decisions, verified facts, and exact resume instructions |
| [docs/PRD.md](docs/PRD.md) | Product Requirements Document (vision, scope, Voicemod parity map, phases) |
| [docs/SRS.md](docs/SRS.md) | Software Requirements Specification (FR/NFR IDs, performance budgets, acceptance criteria) |
| [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) | Workspace crate layout, real-time threading model, lock-free buffers, config persistence |
| [docs/AUDIO_ENGINE_SPEC.md](docs/AUDIO_ENGINE_SPEC.md) | DSP math, WASAPI capture/render, dual denoiser contract, drift compensation, hot-plug recovery |
| [docs/DESIGN_SYSTEM.md](docs/DESIGN_SYSTEM.md) | Visual tokens (Dark + Light), typography, layout specs, `egui` styling rules |
| [docs/ORCHESTRATION.md](docs/ORCHESTRATION.md) | Multi-agent / orchestrator workstreams, file ownership, interface freezes, verification gates |
| [docs/ROADMAP.md](docs/ROADMAP.md) | Phased build plan from Phase 0 (Windows setup) to Phase 5+ (Soundboard & FX) |
| [docs/SETUP_WINDOWS.md](docs/SETUP_WINDOWS.md) | Windows setup (VB-Cable 48 kHz + downloading `voise.exe` from GitHub Actions) |
| [docs/SETUP_LINUX.md](docs/SETUP_LINUX.md) | Linux setup (PipeWire virtual mic, `input` group for shortcuts, `makepkg` from `packaging/arch`) |
| [docs/mockups/voise-ui-mockup-v6.html](docs/mockups/voise-ui-mockup-v6.html) | Interactive HTML reference mockup (Dark/Light, Audio, General, Shortcuts) |
| [.github/workflows/ci.yml](.github/workflows/ci.yml) | GitHub Actions `windows-latest` check, clippy, test, and `voise.exe` build pipeline |

## Status

Currently in **Phase 0 (Architecture & Specification Complete)**. Ready for environment setup (`docs/SETUP_WINDOWS.md`) and Phase 1 implementation. See [CHECKPOINT.md](CHECKPOINT.md) for current progress.
