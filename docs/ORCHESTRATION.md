# Multi-Agent & Orchestration Playbook — Voise

- **Document Version:** 1.0
- **Last Updated:** 2026-12-09
- **Applies To:** Coordinator / Orchestrator + Parallel Worker Agents (Orca workers, subagents, or sequential sessions)

## 1. Purpose

This document defines how to run Voise development in **Orchestrator Mode** (1 Coordinator + up to 4 parallel workers) without merge conflicts, architectural drift, contract mismatches, or hallucinated APIs.

## 2. Core Orchestration Rule: Freeze Contracts Before Fan-Out

Parallel development ONLY starts **after Stage 1 (`voise-core` contract freeze)** compiles cleanly (`cargo check -p voise-core`). Workers NEVER edit `crates/voise-core` concurrently without Coordinator approval.

```text
Stage 0 (Sequential — Coordinator + Master)
  └─ Phase 0B: Create GitHub repo + initial push (CI `windows-latest` active); install VB-Cable locally before hardware testing

Stage 1 (Sequential — Coordinator)
  └─ Scaffold workspace Cargo.toml + crates/voise-core (frozen types, config, commands, shortcuts, telemetry)
  └─ Verify on GitHub Actions CI (`cargo check`, `clippy`, `test` on `windows-latest`)
  └─ Update CHECKPOINT.md ("voise-core FROZEN")

Stage 2 (Parallel Fan-Out — 3 Independent Workers)
  ├─ Worker A [DSP]:   owns `crates/voise-dsp/**`
  ├─ Worker B [AUDIO]: owns `crates/voise-audio/**`
  └─ Worker C [UI]:    owns `crates/voise-ui/**` + `apps/voise/assets/**`

Stage 3 (Integration — Coordinator or Worker D [APP])
  └─ Owns `apps/voise/src/**` (main, tray, startup, memory, wiring AudioEngine <-> VoiseApp)
  └─ Verify full workspace: `cargo check`, `cargo clippy --all-targets`, `cargo test`

Stage 4 (Hardware Verification & Polish — Coordinator + Master)
  └─ Live mic test (KiiP M9 -> VB-Cable -> RustCord/Discord), RAM/CPU benchmark, unplug recovery
```

## 3. Strict File Ownership Matrix

Each worker may ONLY create or edit files inside its owned paths. If a worker discovers a missing field in `voise-core`, it **MUST NOT** silently modify `voise-core` — it reports the requested contract delta to the Coordinator.

| Role | Owned Paths | Read-Only References | Forbidden Paths |
| --- | --- | --- | --- |
| **Coordinator** | `Cargo.toml`, `crates/voise-core/**`, `CHECKPOINT.md`, `docs/**` | All files | — |
| **Worker A (`dsp-worker`)** | `crates/voise-dsp/**` | `crates/voise-core/**`, `docs/AUDIO_ENGINE_SPEC.md`, `AGENTS.md` | `voise-audio`, `voise-ui`, `apps/voise`, `voise-core` |
| **Worker B (`audio-worker`)** | `crates/voise-audio/**` | `crates/voise-core/**`, `crates/voise-dsp/src/lib.rs`, `docs/AUDIO_ENGINE_SPEC.md`, `AGENTS.md` | `voise-dsp`, `voise-ui`, `apps/voise`, `voise-core` |
| **Worker C (`ui-worker`)** | `crates/voise-ui/**`, `apps/voise/assets/**` | `crates/voise-core/**`, `docs/DESIGN_SYSTEM.md`, `docs/mockups/voise-ui-mockup-v6.html`, `docs/mockups/voise-logo.svg`, `AGENTS.md` | `voise-dsp`, `voise-audio`, `apps/voise/src`, `voise-core` |
| **Worker D (`app-worker`)** | `apps/voise/src/**`, `apps/voise/Cargo.toml`, `apps/voise/build.rs` | All crates + `docs/ARCHITECTURE.md`, `docs/SRS.md` | Crate internals unless coordinated |

## 4. Mandatory Worker Brief Template

Before launching any worker batch, ask Master via `AskUserQuestion` which model and effort to use for workers, with `(Recommended)` defaulted to a model one tier smaller than the Coordinator (for example, Hydrogen at `high` effort) to save tokens, and pass `--model` / `--effort` explicitly to `worker-start`.

Every time the Coordinator launches a worker (via `invoke_subagent` or Orca worker), include this exact structure:

```markdown
Role: <dsp-worker | audio-worker | ui-worker | app-worker>
Owned Paths: <exact crate directory>
Required Reading First:
1. D:\Github\voise\AGENTS.md
2. D:\Github\voise\CHECKPOINT.md
3. <exact spec doc(s) for this role>

Task Scope (SRS IDs): <e.g., FR-DSP-001..FR-DSP-009>
Hard Rules:
- ZERO code comments in any Rust file.
- Do NOT edit files outside your Owned Paths.
- Do NOT run local `cargo build`; verification (`cargo check`, `clippy`, `test`) and `voise.exe` release builds run on GitHub Actions (`windows-latest`) per DEC-015 (if running on a machine with `cargo`, use `cargo check`/`clippy`/`test` only).
- If a contract change in `voise-core` is needed, stop and report the exact proposed struct/enum diff.
- Do NOT invent crate versions or APIs; verify against workspace `Cargo.toml` / `Cargo.lock` / docs.

Report Back:
1. Files created/modified
2. Verification command outputs (`check`, `clippy`, `test`)
3. Any contract change requests or verified gotchas to log in CHECKPOINT.md
```

## 5. Verification Gates (Coordinator Checklist Before Advancing Phase)

A stage CANNOT be marked `[DONE]` until every gate passes with real command output:

1. **Gate 1 — Core Freeze (`voise-core`):**
   - `cargo check -p voise-core` passes with 0 warnings.
   - `cargo test -p voise-core` passes (config round-trip serialization, corrupted TOML fallback, shortcut combo serialization/matching, atomic telemetry bit-packing).
2. **Gate 2 — DSP Quality (`voise-dsp`):**
   - `cargo clippy -p voise-dsp --all-targets -- -D warnings` passes.
   - `cargo test -p voise-dsp` passes:
     - RNNoise amplitude scaling sanity test (sine passes, white noise attenuated >= 10 dB).
     - DeepFilterNet3 (`DfTract`) 480-sample frame processing test.
     - Crossfade hot-swap continuity test (no step discontinuity > threshold).
     - Noise Gate hysteresis open/close/hold/release test.
     - 3-band EQ frequency response sanity test (flat at 50/50/50, mid boost at 79).
     - 2-bus Mixer isolation test (changing Monitor gain leaves Virtual output identical).
     - Soft limiter ceiling test (`<= 0.95` linear on hot input).
3. **Gate 3 — Audio Backend (`voise-audio`):**
   - `cargo check -p voise-audio` and `cargo clippy -p voise-audio --all-targets` pass.
   - Verified zero `Mutex` / heap allocation inside audio frame loops by code review.
   - Loop prevention unit test (`CABLE Output` blocked when `CABLE Input` is virtual sink).
4. **Gate 4 — Native UI (`voise-ui`):**
   - `cargo check -p voise-ui` and `cargo clippy -p voise-ui --all-targets` pass.
   - Zero hardcoded colors outside `theme.rs`; both Dark & Light themes compile and map all tokens.
   - All SRS `FR-UI-*` and `FR-KEY-001` / `FR-KEY-006` controls wired to `EngineCommand`, `ShortcutMap`, and `AtomicTelemetry`.
5. **Gate 5 — Full Integration & Real Hardware (`apps/voise`):**
   - Full workspace `cargo check`, `cargo clippy --workspace --all-targets`, `cargo test --workspace` pass.
   - Only when Master explicitly approves a build/run: measure real RAM (<100 MB), real CPU, real audio through KiiP M9 -> VB-Cable -> RustCord/Discord, global shortcuts & Push-to-Talk while another app is focused, hot-unplug recovery, and tray hide RAM drop.

## 6. Anti-Compaction & Handoff Protocol

Whenever a long session approaches compaction or hands off to another agent:
1. Update `CHECKPOINT.md`:
   - Current phase & exact next action
   - Newly verified crate versions & empirical findings in Section 3
   - Milestone table statuses with command evidence
   - Any new decisions approved by Master in Section 2
2. Never store critical architecture decisions only in chat history; persist them into `CHECKPOINT.md` or the relevant `docs/*.md` file immediately.
3. If two sessions ever touch `D:\Github\voise`, coordinate via explicit ownership — never run concurrent `cargo` commands on the same `target/` directory simultaneously (Cargo lock contention) or overwrite each other's uncommitted edits.
