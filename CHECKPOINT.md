# CHECKPOINT.md — Voise AI Continuity & Anti-Hallucination State

> **MANDATORY:** Read this file first on every session start, worker dispatch, or post-compaction resume. Update this file after completing any milestone, changing a contract, or verifying a new fact.

## 1. Current State Snapshot

- **Project:** Voise (*Voice Without Noise*)
- **Workspace Root:** `D:\Github\voise`
- **Git Branch:** `main` (`origin` = `https://github.com/GilangPambudi/voise`, public)
- **Current Phase:** **Phase 1 — Workspace Scaffold & `voise-core` Contract Freeze (ready for CI commit/push)**
- **Last Updated:** 2026-12-09
- **Design & CI Sync Note (2026-12-09):** `docs/DESIGN_SYSTEM.md` (v2.0) is synced to Blue `#5B8CFF`/`#2F5FE0`, Pixel V (`docs/mockups/voise-logo.svg`), active `General` tab, and active `Shortcuts` tab (`DEC-014`). Canonical visual reference is `docs/mockups/voise-ui-mockup-v6.html`. Initial push (`22fdbe0`) passed GitHub Actions run `48328964478`. Stage 1 workspace (`Cargo.toml`, full `crates/voise-core`, and crate stubs for `voise-dsp`, `voise-audio`, `voise-ui`) is written locally and awaiting commit + push to verify all crate versions & unit tests on `windows-latest` CI.
- **Active Blockers:**
  1. Stage 1 commit/push needed to verify `voise-core` + workspace crate resolution on GitHub Actions `windows-latest` before releasing Stage 2 parallel workers.
  2. VB-Cable virtual audio driver is NOT installed on this Windows machine yet (`[VERIFIED]` 2026-12-09) — only needed before live hardware testing of `voise.exe` (does NOT block Phase 1–3 coding or CI builds!).
- **Exact Next Action:**
  1. Commit and push Stage 1 (`Cargo.toml`, `crates/voise-core`, crate stubs, CI `has_bin` guard) with Master's confirmation and watch GitHub Actions `windows-latest` turn green.
  2. Once CI is green, mark `voise-core` **FROZEN** and launch **Stage 2 Parallel Orchestration** (3 parallel Orca workers: `dsp-worker`, `audio-worker`, `ui-worker`).
  3. Integrate in `apps/voise` (Stage 3) to produce the first downloadable `voise.exe` CI artifact, then install VB-Cable locally to test live.

## 2. Locked Decisions Register (Do Not Drift)

| ID | Date | Decision | Rationale |
| --- | --- | --- | --- |
| `DEC-001` | 2026-12-09 | App name is **Voise** (*Voice Without Noise*), repo at `D:\Github\voise`. | Chosen by Master. |
| `DEC-002` | 2026-12-09 | **100% Native Rust UI (`eframe`/`egui`)** — no Tauri, Electron, WebView2, or QtWebEngine. | Inspired by RustCord (~50 MB RAM); guarantees <100 MB target. |
| `DEC-003` | 2026-12-09 | **Dual live-switchable Denoiser**: RNNoise Lite (`nnnoiseless`) + DeepFilterNet3 Deep (`deep_filter_rt::tract::DfTract`), both pure Rust on 48 kHz / 480-sample (10 ms) frames. | Master explicitly wants both selectable engines. |
| `DEC-004` | 2026-12-09 | **System-wide Windows routing via VB-Cable** (no custom `.sys` kernel driver). | Custom Windows 11 kernel driver requires EV Code Signing + Microsoft Attestation; Test Signing breaks anti-cheat (Roblox). Personal use first; disclaimer if ever shared. |
| `DEC-005` | 2026-12-09 | **Voicemod-inspired layout from v1:** Left sidebar + Top tabs + Basic/Mixer Mode + Bottom Dock + Right Preset Panel (`Clean Mic` / `Flat / Raw`). | Directly ready for Phase 5 Soundboard & Shortcuts without layout rewrite. |
| `DEC-006` | 2026-12-09 | **Visual theme (synced 2026-12-09):** Zinc dark + **Blue accent `#5B8CFF`** **PLUS Light Mode** (`#EEF0F3` + `#2F5FE0`), bundled **Figtree** + **JetBrains Mono**, zero `backdrop-blur`. Canonical visual reference is `docs/mockups/voise-ui-mockup-v6.html` (building on approved `v5` + Shortcuts tab). The earlier cyan `#14D8E8` / `#0891B2` is permanently dropped. | Master approved v5 blue aesthetic and added Shortcuts to MVP. |
| `DEC-013` | 2026-12-09 | **Logo:** "Pixel V" (5×6 cell grid, lit cells form a V, the rest faint at 22% opacity), white on the blue accent tile. Source: `docs/mockups/voise-logo.svg`. | Chosen by Master (draft M1). |
| `DEC-014` | 2026-12-09 | **Global Shortcuts + Push-to-Talk promoted into MVP (v1.0):** 2-column `System shortcuts` editor (`Swap preset`, `Processing on/off/toggle`, `Hear myself on/off/toggle`, `Noise reduction toggle`, `Switch denoiser`, `Mute mic on/off`, `Push to talk`, `Bring to front`) + `My shortcuts` reserved for Phase 5 Soundboard. Implemented via Windows **Raw Input (`RIDEV_INPUTSINK`)** instead of `RegisterHotKey` so Push-to-Talk (`Q`) & `LAlt + F` work globally with key-down/key-up and never swallow keys in games. | Master uses `Alt + Q` (Mute), `Q` (Push-to-Talk), and `LAlt + F` (Swap voice) daily in Voicemod. |
| `DEC-015` | 2026-12-09 | **GitHub Actions CI-First (`windows-latest`):** All `cargo check`, `cargo clippy`, `cargo test`, and release `voise.exe` builds run on GitHub Actions (`.github/workflows/ci.yml`), mirroring Master's Rivy workflow. Master's Windows laptop does NOT install Rust or MSVC Build Tools (~6 GB saved on `C:`); it only needs **VB-Cable** for testing downloaded `voise.exe` artifacts. | `C:` has only 33.85 GB free, MSVC is not installed, and Ryzen 3 5300U + 9.8 GB RAM stays fast and clean. |
| `DEC-007` | 2026-12-09 | **MVP v1 Scope (Full Daily Replacement):** Dual Denoiser, Noise Gate, Bypass Windows Audio FX (WASAPI Raw), Clean Mic 3-band EQ (default Mid 79), Basic & Mixer Mode (2-bus), Hear Myself, Mute, Global Shortcuts & Push-to-Talk, System Tray, Config persistence. | Replaces 100% of Master's daily Voicemod usage immediately. |
| `DEC-008` | 2026-12-09 | **UI Language:** English (`Audio`, `Input`, `Output`, `Noise Reduction`, `Hear Myself`, etc.). | Chosen by Master. |
| `DEC-009` | 2026-12-09 | **Windows Audio Backend:** Direct `wasapi` + `windows` COM interop (isolated in `voise-audio/src/windows/`) rather than plain `cpal`. | Needed for `AUDCLNT_STREAMOPTIONS_RAW`, exact IMMDevice IDs, `IMMNotificationClient` hot-plug, and `IAudioSessionManager2` consumer detection. |
| `DEC-010` | 2026-12-09 | **2-Bus Mixer + SFX Slot from Day 1:** Virtual Mic Bus & Monitor Headphones Bus with reserved `SFX` channel hooks. | Enables zero-refactor Phase 5 Soundboard integration. |
| `DEC-011` | 2026-12-09 | **RAM Target:** <100 MB hard ceiling (target 18–45 MB) via `mimalloc` + 0 FPS tray hide. | Master's core requirement (<100 MB, max <250 MB). |
| `DEC-012` | 2026-12-09 | **No code comments** in source files; no unrequested `cargo build`; verify via `cargo check` / `clippy` / `test`. | Master's global engineering rules. |

## 3. Verified Facts Ledger

| Fact | Status | Evidence / Date |
| --- | --- | --- |
| Laptop hardware: Lenovo V14 G2 ALC, Ryzen 3 5300U (AVX2), ~9.8 GB usable RAM, `C:` low space | `[VERIFIED]` | `windows-laptop-hardware.md` + Voicemod log `System is AVX2 compatible` (2026-12-09) |
| Master's active mic: `Microphone (KiiP M9)` (48 kHz, 2ch); monitor: `Headphones (Realtek(R) Audio)` (48 kHz, 2ch) | `[VERIFIED]` | Voicemod `settings.ini` + `voicemod-desktop.log` (2026-12-09) |
| Voicemod V3 baseline RAM: ~530–867 MB (`Voicemod.exe` ~411 MB + 3x `QtWebEngineProcess` ~407 MB); uses built-in `VAudioNodeRnnoise` | `[VERIFIED]` | PowerShell `Get-Process` + binary inspection of `Voicemod.exe` (2026-12-09) |
| RustCord local reference at `D:\Github\RustCord` runs at ~50 MB RAM using `eframe`/`egui` + `mimalloc` + `rtrb` + `nnnoiseless = "=0.5.2"` | `[VERIFIED]` | Task Manager screenshot + `D:\Github\RustCord\Cargo.toml` & `crates/voice/Cargo.toml` (2026-12-09) |
| `deep_filter_rt` `0.2.0` exists on crates.io (`tract::DfTract`, pure Rust DeepFilterNet3, 48 kHz, 480-sample hop, 30 ms delay, embedded model) | `[VERIFIED]` | crates.io / docs.rs search (2026-12-09) — exact Windows compile test pending Phase 1 |
| `wasapi` crate exposes `as_iaudioclient()` for COM `IAudioClient2::SetClientProperties` (`AUDCLNT_STREAMOPTIONS_RAW`) | `[VERIFIED]` | docs.rs search (2026-12-09) — exact crate version pin & compile check pending Phase 1 |
| `rustc` / `cargo` installed on this laptop | `[VERIFIED: FALSE]` | `rustc --version` absent; NOT required per `DEC-015` (GitHub Actions builds instead) (2026-12-09) |
| Visual Studio C++ Build Tools (MSVC linker `link.exe`) installed locally | `[VERIFIED: FALSE]` | `vswhere.exe` not found; `C:` has 33.85 GB free, `D:` has 112.6 GB free; NOT required per `DEC-015` (2026-12-09) |
| GitHub repo `https://github.com/GilangPambudi/voise` created (public) & initial CI run `48328964478` succeeded | `[VERIFIED]` | `gh repo create` + `gh run view 48328964478` -> `success` (2026-12-09) |
| Verified crates.io versions & transitive pins: `deep-filter-rt` `0.2.0` (Cargo package uses hyphens; Rust import is `deep_filter_rt`, uses `ndarray ^0.17`), `wasapi 0.28.0` (`windows ^0.62.2`, `windows-core ^0.62.2`), `eframe/egui 0.38.0` (`glow`), `rubato 5.1.0`, `nnnoiseless 0.5.2`, `rtrb 0.4.1`, `tray-icon 0.28.0` (`default-features = false`) | `[VERIFIED]` | crates.io API + CI run `48330007566` (2026-12-09) — Windows MSVC compile check pending re-run |
| VB-Cable installed on this laptop | `[VERIFIED: FALSE]` | `Win32_SoundDevice` query (2026-12-09) — needed before live `voise.exe` testing |
| Workspace compiling & unit tests passing on GitHub Actions `windows-latest` | `[UNVERIFIED]` | Pending Stage 1 push & CI run |

## 4. Milestone Progress Board

| Phase | Scope | Status | Verification Evidence |
| --- | --- | --- | --- |
| **Phase 0A** | Repo init + Complete Docs (`PRD`, `SRS`, `ARCHITECTURE`, `AUDIO_ENGINE_SPEC`, `DESIGN_SYSTEM` v2.0, `ORCHESTRATION`, `ROADMAP`, `SETUP_WINDOWS`, `AGENTS`, `CHECKPOINT`, Mockups v5/v6, `.github/workflows/ci.yml`) | `[DONE]` | All files written under `D:\Github\voise` (2026-12-09) |
| **Phase 0B** | Create GitHub repo (`GilangPambudi/voise`) + initial push + verify CI | `[DONE]` | Public repo live; Actions run `48328964478` `success` (2026-12-09); local VB-Cable deferred until `voise.exe` test |
| **Phase 1** | Cargo workspace scaffold + `voise-core` frozen contracts + crate stubs + green GitHub Actions CI run (`windows-latest`) | `[IN_PROGRESS]` | Code written locally; awaiting commit/push & CI green |
| **Phase 2** | `voise-dsp`: Dual Denoiser (RNNoise + DeepFilterNet3), Noise Gate, 3-band EQ, Limiter, 2-Bus Mixer, Drift Resampler, WASAPI Raw | `[TODO]` | Pending DSP unit tests + audible A/B test |
| **Phase 3** | `voise-ui` + `apps/voise`: Native `egui` UI (Dark/Light, Basic/Mixer, Shortcuts tab, Right Panel, Bottom Dock), Bundled Fonts, Global Shortcuts & Push-to-Talk (Raw Input), System Tray, Config Persistence | `[TODO]` | Pending visual match against mockup + RAM check |
| **Phase 4** | Polish & Stability: Hot-plug recovery, Connected App Detection, Single Instance, Startup Toggle, 4h Soak & RAM/CPU Benchmark (<100 MB) | `[TODO]` | Pending benchmark + soak verification |
| **Phase 5+** | Post-MVP: Soundboard (`SFX` bus + `My shortcuts`), Custom Presets, Voice Lab FX | `[DEFERRED]` | Post-v1.0 |

## 5. Frozen Crate Contracts Status

- `crates/voise-core` — **Written locally (awaiting Stage 1 CI verification before FROZEN lock)**
- `crates/voise-dsp` — **Stub scaffolded (deps wired for CI cache warm-up; ready for Stage 2 `dsp-worker`)**
- `crates/voise-audio` — **Stub scaffolded (deps wired for CI cache warm-up; ready for Stage 2 `audio-worker`)**
- `crates/voise-ui` — **Stub scaffolded (deps wired for CI cache warm-up; ready for Stage 2 `ui-worker`)**
- `apps/voise` — **Not yet scaffolded (Stage 3 integration)**

## 6. Compaction & Resume Checklist

If your context was just compacted or you are starting a fresh session:
1. Confirm you have read `CHECKPOINT.md` and `AGENTS.md`.
2. Run `git -C D:\Github\voise status -sb` and `git -C D:\Github\voise log -n 5 --oneline` to confirm workspace state.
3. Never assume a `[TODO]` or `[UNVERIFIED]` item is done — check actual files on disk first.
4. Pick up strictly from **Section 1 -> Exact Next Action**.
