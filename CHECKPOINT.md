# CHECKPOINT.md — Voise AI Continuity & Anti-Hallucination State

> **MANDATORY:** Read this file first on every session start, worker dispatch, or post-compaction resume. Update this file after completing any milestone, changing a contract, or verifying a new fact.
>
> **MANDATORY (Master, 2026-12-10):** Every checkpoint update must also append to **Section 6 — Mistakes & Fixes Log**: what went wrong (code, CI, UI, or process), the root cause, the fix commit, and the lesson. Never report something as done, "persis mockup", or "rapi" before verifying it (CI green for code, a screenshot for UI).

## 1. Current State Snapshot

- **Project:** Voise (*Voice Without Noise*)
- **Workspace Root:** `D:\Github\voise`
- **Git Branch:** `main` (`origin` = `https://github.com/GilangPambudi/voise`, public)
- **Current Phase:** **Phase 4 — Ready for Live Windows Hardware Testing (`voise.exe` built & downloaded)**
- **Last Updated:** 2026-12-10
- **Exe Identity Fix (2026-12-10):** Task Manager showed `voise.exe` with the generic exe icon and no name. Commit `578f00c` adds `apps/voise/build.rs` that renders the Pixel V into a multi-size `.ico` (16–256 px) at build time from the shared `src/pixel_v.rs` and embeds it plus `VERSIONINFO` (`FileDescription = "Voise"`) via `winresource`. CI run `48358730949` failed on one clippy lint (`M-14`), fixed in `8a4b92e`; CI run `48359132160` green (check, clippy, test, release). Downloaded `dist/voise.exe` verified: `VersionInfo.FileDescription = "Voise"`, embedded Pixel V icon extracted OK, process `Description = Voise`. Master's Task Manager reading on build `7304f65`: **92.7 MB** memory.
- **Stage 3 & UI Polish Milestone (2026-12-09):** Full workspace passed `check`, `clippy -- -D warnings`, `test`, and release build on GitHub Actions `windows-latest` run `48356147763` (commit `7304f65`). Rounded `16px` inset layout shell (TMS GEU style) + `14px` cards + smooth `160ms` sliding animations (top tabs, segmented controls, sidebar active indicator) + non-clipping `118px` inline bottom dock + physical mic auto-selection (`KiiP M9` preferred over Voicemod virtual mic) + `RNNoise` lightweight default & `mi_collect` trim. Artifact downloaded to `D:\Github\voise\dist\voise.exe`.
- **Active Blockers:**
  1. VB-Cable virtual audio driver is NOT installed on this Windows machine yet (`[VERIFIED]` 2026-12-09) — required for Phase 4 system-wide virtual mic routing tests (`CABLE Input` -> `CABLE Output`). Note: `voise.exe` UI, mic meter, and settings can already launch and be inspected even before installing VB-Cable (will show the amber "Virtual cable missing" banner until VB-Cable is installed).
- **Exact Next Action:**
  1. Master launches `D:\Github\voise\dist\voise.exe` to inspect the native UI, RAM usage in Task Manager, Dark/Light theme, and mic level meter.
  2. Master installs VB-Cable (`docs/SETUP_WINDOWS.md`) and tests live audio routing: `KiiP M9` -> `Voise` -> `CABLE Input` -> `CABLE Output` -> RustCord / Discord, plus `RNNoise` vs `DeepFilterNet3` switching, `Hear Myself`, and Global Shortcuts (`Alt + Q`, `Q` Push-to-Talk, `LAlt + F`).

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
| `DEC-015a` | 2026-12-10 | **Amends `DEC-015`: local `cargo check` / `cargo clippy -- -D warnings` / `cargo test` before every push.** Rust stable **GNU** toolchain (`x86_64-pc-windows-gnu`, bundled linker, no MSVC/Visual Studio) installed with `RUSTUP_HOME=D:\Rust\rustup`, `CARGO_HOME=D:\Rust\cargo` (user env vars, `D:\Rust\cargo\bin` on PATH). Release `voise.exe` still comes only from GitHub Actions. Never run local `cargo build`. Master chose full parallelism over a jobs cap (speed first); cargo runs at BelowNormal priority and Claudia announces each local run. | Master, 2026-12-10: push → CI error → fix loops were too slow. `C:` untouched. |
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
| Workspace compiling & unit tests passing on GitHub Actions `windows-latest` | `[VERIFIED]` | Run `48330480052` (`94229e7`): `check`, `clippy -- -D warnings`, `test`, Cargo cache all `success` (2026-12-09) |

## 4. Milestone Progress Board

| Phase | Scope | Status | Verification Evidence |
| --- | --- | --- | --- |
| **Phase 0A** | Repo init + Complete Docs (`PRD`, `SRS`, `ARCHITECTURE`, `AUDIO_ENGINE_SPEC`, `DESIGN_SYSTEM` v2.0, `ORCHESTRATION`, `ROADMAP`, `SETUP_WINDOWS`, `AGENTS`, `CHECKPOINT`, Mockups v5/v6, `.github/workflows/ci.yml`) | `[DONE]` | All files written under `D:\Github\voise` (2026-12-09) |
| **Phase 0B** | Create GitHub repo (`GilangPambudi/voise`) + initial push + verify CI | `[DONE]` | Public repo live; Actions run `48328964478` `success` (2026-12-09); local VB-Cable deferred until `voise.exe` test |
| **Phase 1** | Cargo workspace scaffold + `voise-core` frozen contracts + crate stubs + green GitHub Actions CI run (`windows-latest`) | `[DONE]` | Run `48330480052` (`94229e7`) green (`check`, `clippy`, `test`, cache saved) (2026-12-09) |
| **Phase 2** | Stage 2 Parallel Orchestration: `voise-dsp` + `voise-audio` + `voise-ui` | `[DONE]` | Run `48342985104` (`6b853c8`) green (`check`, `clippy -- -D warnings`, `test` across all 4 crates) (2026-12-09) |
| **Phase 3** | `apps/voise` binary integration: Bundled Figtree/JetBrains Mono fonts, Raw Input Global Shortcuts & PTT, System Tray (Pixel V icons), `mimalloc` + Working Set telemetry, Single Instance, Startup Toggle, CI Release `voise.exe` | `[DONE]` | Run `48345164579` (`323b573`) green (`check`, `clippy -- -D warnings`, `test`, release build `43.66 MB` `voise.exe` downloaded to `dist/voise.exe`) (2026-12-09) |
| **Phase 4** | Polish & Stability: Live Windows test with VB-Cable + KiiP M9 + RustCord/Discord, Hot-plug recovery, Connected App Detection, Shortcuts/PTT live test, RAM/CPU Benchmark (<100 MB) | `[IN_PROGRESS]` | `dist/voise.exe` ready for Master's live test |
| **Phase 5+** | Post-MVP: Soundboard (`SFX` bus + `My shortcuts`), Custom Presets, Voice Lab FX | `[DEFERRED]` | Post-v1.0 |

## 5. Frozen Crate Contracts Status

- `crates/voise-core` — **FROZEN (verified green on CI run `48330480052`, commit `94229e7`)**
- `crates/voise-dsp` — **FROZEN (verified green on CI run `48342985104`, commit `6b853c8`)**
- `crates/voise-audio` — **FROZEN (verified green on CI run `48342985104`, commit `6b853c8`)**
- `crates/voise-ui` — **FROZEN (verified green on CI run `48345164579`, commit `323b573`)**
- `apps/voise` — **FROZEN MVP v1.0 (verified green on CI run `48345164579`, `dist/voise.exe` 43.66 MB)**

## 6. Mistakes & Fixes Log

| # | Date | Area | Mistake | Root Cause | Fix | Lesson |
| --- | --- | --- | --- | --- | --- | --- |
| `M-01` | 2026-12-09 | Build | Workspace dep declared as `deep_filter_rt`, CI failed to resolve it. | crates.io package name uses hyphens (`deep-filter-rt`), only the Rust import uses underscores. | `94229e7` | Verify the exact package name on crates.io, not the import path. |
| `M-02` | 2026-12-09 | DSP/UI | Stage 2 failed `cargo check`: wrong `DfTract::delay()` usage and 6 errors from pre-0.38 egui panel API. | Workers wrote against assumed APIs instead of the pinned versions. | `1e2f110` | Check docs/source of the exact pinned version before writing calls. |
| `M-03` | 2026-12-09 | Audio | `wasapi 0.28` calls passed `SampleType`/`Direction` by reference. | Same as `M-02`, signature assumed. | `91c4220` | Same as `M-02`. |
| `M-04` | 2026-12-09 | Audio | `IAudioCaptureClient`/`IAudioRenderClient` moved across threads (`!Send`). | COM interfaces were created outside the MTA worker thread that uses them. | `6f988dd` | Create COM objects inside the thread that owns them. |
| `M-05` | 2026-12-09 | Lint | Several CI rounds failed on `clippy -- -D warnings` (rustc 1.100 lints, `dead_code`, `collapsible_if`). | No local `cargo clippy`, so each lint surfaced one CI run at a time. | `04eacdd`, `b4b1c91` | Review code against common clippy lints before pushing. |
| `M-06` | 2026-12-09 | Tests | 2 `voise-dsp` tests failed: RNNoise GRU / mute ramp convergence windows too short, white-noise test unrealistic. | Test assumptions not grounded in the model's actual warm-up behavior. | `b0a1417`, `6b853c8` | Use realistic signals and convergence windows; guard non-finite output. |
| `M-07` | 2026-12-09 | App | Stage 3 called non-existent methods `swapped()`/`toggled()`. | Method names guessed instead of read from `voise-core`. | `323b573` | Read frozen contracts before using them. |
| `M-08` | 2026-12-09 | Process | Felt like "error terus": ~10 red CI runs in a row. | `DEC-015` CI-only workflow; errors cascade (`check` -> `clippy` -> `test`) at ~1 min per round. | Ongoing | Batch-review before push; offer local `cargo check` setup on `D:` if Master wants faster loops. |
| `M-09` | 2026-12-09 | Process | Workers sat idle on permission prompts for `worker_done` after finishing. | Worker agents required approval to send the done message. | Manual audit + close | Check worker output on disk when a worker looks stuck. |
| `M-10` | 2026-12-09 | UI | First UI build was broken: dock stretched to the left and status text clipped, sidebar "Soon" labels overlapping icons, stray blue edge line, RAM pill dot order wrong, cramped cards, no rounded corners. Vio had reported it as ready without looking. | Layout written from the mockup without visual verification; claimed done on CI green alone. | `f690fea`, `9bcd6be`, `225cff6` | CI green is not UI done. Screenshot and compare to `voise-ui-mockup-v6.html` before reporting. |
| `M-11` | 2026-12-09 | App | Auto-detected input picked the Voicemod virtual mic instead of `KiiP M9`; default engine DeepFilterNet3 pushed RAM to ~135 MB. | Device auto-pick did not skip virtual devices; heavy engine as default. | `f690fea` | Prefer physical devices; keep the lightweight engine as default. |
| `M-12` | 2026-12-09 | UI | Second round: tab/segmented heights mismatched with the active pill, no transition animation, bottom dock clipped, still no rounded inset containers. Vio had claimed "persis v6". | `interact_size` stretched the outer box to 36 px vs a 24 px pill; dock lived in a clipping `Panel::bottom`. | `7304f65` | Same as `M-10`; never claim "persis" without a screenshot. |
| `M-13` | 2026-12-10 | App | Task Manager showed `voise.exe` with a generic icon and no friendly name. | Only the runtime window/tray icon was set; the exe had no embedded `ICON`/`VERSIONINFO` resource. | `578f00c` | Ship exe resources (icon + `FileDescription`) with any Windows binary from day one. |
| `M-14` | 2026-12-10 | Lint | CI `48358730949` failed clippy: new icon test used `chunks_exact(4)` (newer clippy wants `as_chunks`). | Same pattern as `M-05`, new test not checked against current clippy lints. | `8a4b92e` | Prefer plain iterator adapters (`skip`/`step_by`) in tests to dodge version-specific lints. |
| `M-15` | 2026-12-10 | UI | Tab/mode switches looked jittery in Master's screen recording: the whole content (mode bar, banner, cards) dropped then jumped back up. | The `M-12` "slide-in" used `ui.add_space(8 -> 0)`, which re-lays out the page every frame with fractional offsets; ~5 steps at the 33 ms repaint cadence read as a stutter. Frame analysis of the recording confirmed a 5 to 6 px vertical jump per switch. | `021868e` | Never animate by changing layout spacing. Animate paint-only properties (opacity, painter offsets) and request repaint while the animation runs. |
| `M-16` | 2026-12-10 | UI | Settings sat 2nd in the top tabs (`Audio`, `General`, `Shortcuts`) but its gear was at the very bottom of the sidebar, and the single sidebar pill slid across the whole sidebar height to reach it. | The v6 mockup put `General` in both places without matching the order; one shared pill was animated between groups that are far apart. | `c8ebd21` | Settings left the top tabs (Master chose this, 2026-12-10): the gear is its only entry point, the top bar shows a static `Settings` title there, the top pill slides only between `Audio` and `Shortcuts`, and the gear has its own fading highlight. Master checked build `961a8fe` on 2026-12-10: "Udah oke kok desainnya" (covers `M-16` and `M-17`). |
| `M-17` | 2026-12-10 | UI | Master: animations felt "patah", stats pill + `Dark` button narrower than the right card, odd card padding, disabled noise gate slider looked broken (hollow thumb, washed out). | egui `animate_value_with_time` is linear; content fade popped in from 0.35 opacity. Sliders multiplied a manual 0.40 alpha on top of egui's own disabled dimming, so the translucent thumb showed the track through it. Rows used `add_space(14)` on top of `item_spacing.y = 14` (28 px row gap vs 14 px column gap); slider tracks were inset 9 px from the combo box edge. | `c8ebd21` | New `voise-ui/src/anim.rs`: ease-out tweens (240 ms) for tabs, sidebar and segmented pills; content fade 0 to 1 in 220 ms. Theme toggle is now a circle reveal like `starter`/tms-geu (1 s, `cubic-bezier(0.4, 0, 0.2, 1)`, from the toggle) built from a `request_screenshot` snapshot of the old frame painted as an annulus mesh. Titlebar group width = right card width (258 px), theme button icon-only, pill click sends `RefreshStats` (trim + re-read RAM). Disabled sliders paint solid neutrals. Lesson: never stack manual alpha on egui's disabled dimming; check spacing math (item_spacing + add_space). |
| `M-18` | 2026-12-10 | Lint | CI `48364611672` failed clippy on `c8ebd21`: `Id::new` is deprecated in egui 0.38 (`-D deprecated`). | Verified the new APIs against the 0.38.0 tag but not the plain `Id::new` constructor, assumed from older egui. | `961a8fe` | Use `Id::unique` (global) or `ui.scope_id().with(..)`; check deprecations for every egui call, not just new ones. CI `48365032371` green, `dist/voise.exe` replaced with the `961a8fe` build. |
| `M-19` | 2026-12-10 | Tooling | Local GNU clippy failed twice on `windows-sys`: first `dlltool.exe` not found, then dlltool could not spawn `as.exe`. | Rust's `rust-mingw` ships `dlltool` only in an off-PATH `self-contained` folder and without an assembler; `windows-sys` 0.61 needs both for raw-dylib import libs. Claudia had promised GNU would "just work" without checking this. | `scripts/lint.ps1` | Portable WinLibs MinGW-w64 (gcc 16.2.0, UCRT, SHA256 verified, 924 MB) at `D:\Rust\mingw`, put on `PATH` only inside `scripts/lint.ps1`. First full clippy: clean in 3.4 min. Lesson: test a toolchain against the real dependency tree before promising it. |

## 7. Compaction & Resume Checklist

If your context was just compacted or you are starting a fresh session:
1. Confirm you have read `CHECKPOINT.md` and `AGENTS.md`.
2. Run `git -C D:\Github\voise status -sb` and `git -C D:\Github\voise log -n 5 --oneline` to confirm workspace state.
3. Never assume a `[TODO]` or `[UNVERIFIED]` item is done — check actual files on disk first.
4. Pick up strictly from **Section 1 -> Exact Next Action**.
