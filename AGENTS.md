# AGENTS.md — Voise Standing Rules & Anti-Hallucination Constitution

This file governs **every AI agent, coordinator, orchestrator, and worker** touching `D:\Github\voise`. Read this file **and** `CHECKPOINT.md` at the start of every session and immediately after any context compaction (`/compact`).

## 1. Mandatory Session Startup & Post-Compaction Read Order

1. `CHECKPOINT.md` — current phase, locked decisions, verified facts, exact next action, and open blockers.
2. `AGENTS.md` — this file (standing technical invariants and prohibitions).
3. Only the specific spec files relevant to your assigned crate/task:
   - Product scope / requirements: `docs/PRD.md`, `docs/SRS.md`
   - Workspace layout & frozen contracts: `docs/ARCHITECTURE.md`
   - Audio I/O & DSP math: `docs/AUDIO_ENGINE_SPEC.md`
   - UI theme, tokens, layout & mockup: `docs/DESIGN_SYSTEM.md`, `docs/mockups/voise-ui-mockup-v6.html`, `docs/mockups/voise-logo.svg`
   - Parallel multi-agent execution: `docs/ORCHESTRATION.md`
   - Phased milestones: `docs/ROADMAP.md`
   - Windows toolchain & VB-Cable setup: `docs/SETUP_WINDOWS.md`

## 2. Anti-Hallucination Rules (Non-Negotiable)

1. **Never invent crate names, feature flags, or API signatures.** Before adding any crate or calling an unfamiliar method, verify against the local `Cargo.lock`, installed crate docs, or `ctx7` CLI (`npx ctx7@latest library ...`).
2. **Distinguish verified facts from assumptions.** Every entry in `CHECKPOINT.md` is tagged `[VERIFIED]` or `[UNVERIFIED]`. Never promote an assumption to `[VERIFIED]` without running an actual command or reading the actual file.
3. **Never re-litigate Locked Decisions.** Decisions `DEC-001` through `DEC-012` in `CHECKPOINT.md` were explicitly approved by Master. Do not silently switch UI framework (e.g., to Tauri/Electron), drop Light Mode, remove Dual Denoiser, or alter the 2-bus mixer architecture without Master's explicit approval.
4. **Never claim completion without verification evidence.** A checklist item may only be marked `[x]` after running the required verification gate (`cargo check`, `cargo clippy`, `cargo test`, or real hardware verification) and recording the result in `CHECKPOINT.md`.
5. **Escalate ambiguity instead of guessing.** If a requirement, visual detail, or hardware behavior is unclear, stop and ask Master with concrete options rather than fabricating an answer.

## 3. Hard Technical Invariants

1. **100% Native Rust UI (`eframe`/`egui`):** Zero Chromium, Electron, WebView2, Python, or C++ runtime DLLs.
2. **Memory Budget:** Hard ceiling **< 100 MB RAM** (typical target: 18–45 MB). Use `mimalloc` global allocator and drop UI repaint to 0 FPS when hidden in the system tray.
3. **Real-Time Audio Safety (`voise-dsp`, `voise-audio`):**
   - ZERO heap allocations (`Vec::push` growing, `String`, `Box::new`) inside audio callbacks or per-frame DSP loops.
   - ZERO `Mutex::lock()` or blocking syscalls inside audio callbacks. Use `rtrb` ring buffers, `AtomicU32`/`AtomicBool`, and `crossbeam_channel::try_recv()`.
   - ZERO file I/O or logging inside audio callbacks.
   - ZERO ML model initialization on audio threads (`DfTract::default()` loads only on the background loader thread).
4. **Canonical Internal Audio Format:** `48,000 Hz`, mono, `f32`, `480 samples` (10 ms) per DSP frame.
5. **RNNoise Scaling Invariant:** `nnnoiseless` requires inputs scaled to `[-32768.0, 32767.0]` and outputs divided by `32768.0`. `deep_filter_rt` (`DfTract`) uses normalized `[-1.0, 1.0]`. Never mix the two scales.
6. **Unsafe Code Isolation:** `#![forbid(unsafe_code)]` in `voise-core`, `voise-dsp`, and `voise-ui`. `unsafe` is permitted ONLY inside `crates/voise-audio/src/windows/` for WASAPI COM interop and `apps/voise/src/{main,memory,hotkeys,overlay}.rs` for Win32/Raw Input/mimalloc/layered-window FFI, plus `apps/voise-setup/src/` (installer and uninstaller Win32 FFI).
7. **Cargo Optimization Profile:** Always keep `[profile.dev.package."*"] opt-level = 2` in workspace `Cargo.toml` so `tract`/`deep_filter_rt` and `egui` run at real-time speed even in dev checks.
8. **No Backdrop Blur:** Never add blur shaders or heavy glassmorphism effects in UI.
9. **Drive Space & CI Hygiene:** Master's Windows laptop has limited `C:` space (~33.8 GB free) and uses GitHub Actions (`windows-latest`) for compiling Rust (`DEC-015`). Never instruct or install Visual Studio Build Tools or Rust on `C:`; if Master ever opts into local builds later, point `RUSTUP_HOME` and `CARGO_HOME` to `D:`.

## 4. Code & Workflow Rules (Inherited from Master's Global Rules)

1. **No Code Comments:** Do NOT write code comments, docblocks, or test comments in `.rs` or `.html`/`.js`/`.css` files (including inside subagents/workers). Explain changes to Master in chat or in `CHECKPOINT.md` after completing work.
2. **Use Built-In File Tools:** Always use built-in file editing/writing tools (`write_file`, `edit_file`) — never shell/Python scripts to mutate source or doc files without Master's explicit approval.
3. **No Local Compile At All (Master, 2026-12-11, replaces the local lint gate `DEC-015a`):** Never run `cargo` (check, clippy, test, build) or `scripts/lint.ps1` on the laptop, however slow CI is. GitHub Actions runs clippy `-D warnings`, tests and the release build. Push unverified work to a `feat/**` or `fix/**` branch, wait for its CI, fix until green, and only then merge or push to `main`.
4. **Never Build Locally Unasked (CI-First Workflow — `DEC-015`):** The laptop has only the GNU lint toolchain (no MSVC). Release builds (`voise.exe` artifact) run on **GitHub Actions (`windows-latest`)** via `.github/workflows/ci.yml`; never run local `cargo build` unless Master explicitly asks. Cargo runs with default (full) parallelism at BelowNormal priority. Tell Master in one line whenever a local cargo run starts, since it uses the whole CPU.
5. **Git Discipline:**
   - Voise only (Master, 2026-12-10): commit and push directly without asking for confirmation. Write the message to a file and use `git commit -F`.
   - Never add `Co-Authored-By` or AI trailers to commit messages.
   - Release versions follow semver (Master, 2026-12-17): before every release, check what changed since the last stable tag. Breaking change (settings lost, behaviour removed, new requirement) = major; new features that keep everything working = minor; fixes only = patch. Tell Master which one and why.
   - Always check `git status -sb` before and after edits.
6. **Mandatory Checkpoint Update:** After finishing any milestone, contract change, or debugging discovery, update `CHECKPOINT.md` before finishing your turn.
7. **Checkpoint Immediately (Master, 2026-12-10):** Write every finding, measurement, decision, agent result and next step into `CHECKPOINT.md` (Session Handoff block) the moment it happens, not at the end of the turn, so nothing is lost on compaction, crash or BSOD.
