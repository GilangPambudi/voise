# Windows Setup Guide — Voise (CI-First Workflow)

Per `DEC-015`, Voise compiles, lints, tests, and builds `voise.exe` on **GitHub Actions (`windows-latest`)** via `.github/workflows/ci.yml` — mirroring Master's Rivy CI workflow. Master's Windows laptop does **NOT** need Rust or Visual Studio C++ Build Tools installed locally.

> **Note for AI Agents:** Never install local compilers or mutate system environment variables without Master's explicit request. Only **VB-Cable** is required locally to run and test `voise.exe`.

## 1. Required Local Component: VB-Cable (Virtual Microphone Driver)

Voise uses **VB-Cable** (free, signed Windows virtual audio driver by VB-Audio) as the virtual microphone bridge so every app on Windows (RustCord, Discord, Roblox, Zoom, OBS, Chrome) receives Voise's cleaned audio.

1. Download **VBCABLE Driver Pack** from the official site: `https://vb-audio.com/Cable/`
2. Extract the ZIP folder and run **`VBCABLE_Setup_x64.exe` as Administrator**, then click **Install Driver**.
3. Reboot Windows when prompted so the audio endpoints register cleanly.

### 1.1 Verify 48 kHz Sample Rate (Important)
Open `mmsys.cpl` (Win + R -> `mmsys.cpl`):
1. **Playback tab** -> double-click **`CABLE Input (VB-Audio Virtual Cable)`** -> **Advanced** tab -> set Default Format to **2 channel, 24 bit, 48000 Hz (Studio Quality)** (or 16 bit, 48000 Hz).
2. **Recording tab** -> double-click **`CABLE Output (VB-Audio Virtual Cable)`** -> **Advanced** tab -> set Default Format to **2 channel, 24 bit, 48000 Hz (Studio Quality)**.
3. *(Optional)* In the **Recording** tab -> **General** tab, rename `CABLE Output` to **`Voise Microphone`** and set it as Default Communication Device once Voise is running.
4. Keep **Headphones (Realtek(R) Audio)** as the Default Playback Device — do **NOT** set `CABLE Input` as Windows' default speakers.

### 1.2 Verify from PowerShell
```powershell
Get-CimInstance Win32_SoundDevice | Where-Object { $_.Name -match 'VB-Audio' } | Select-Object Name, Status
```

Expected: `VB-Audio Virtual Cable` with `Status = OK`.

## 2. Downloading & Testing `voise.exe` from GitHub Actions

Once a commit or PR finishes on GitHub Actions (`Voise Windows CI & Release Build`):
1. Download the `voise-windows-x64-<sha>` artifact from the GitHub Actions run page, or via `gh run download`.
2. Place `voise.exe` in a clean folder such as `D:\Tools\Voise\voise.exe`.
3. Run `voise.exe` — it auto-detects `KiiP M9`, `Headphones (Realtek(R) Audio)`, and `CABLE Input`.

## 3. Bundled Font Assets (Needed Before Phase 3 UI)

Commit official open-source TTF files (SIL OFL) into `D:\Github\voise\apps\voise\assets\fonts\` so GitHub Actions embeds them into `voise.exe`:
1. **Figtree:** `Figtree-Regular.ttf`, `Figtree-Medium.ttf`, `Figtree-SemiBold.ttf`, `Figtree-Bold.ttf`
2. **JetBrains Mono:** `JetBrainsMono-Regular.ttf`, `JetBrainsMono-Medium.ttf`

## 4. Optional Local Rust Setup (Only If Master Ever Wants Local Checks Later)

If Master ever chooses to install Rust locally on Windows later, always protect `C:` (~33.8 GB free) by setting `RUSTUP_HOME=D:\.rustup` and `CARGO_HOME=D:\.cargo` BEFORE installing `Rustlang.Rustup` + MSVC Build Tools on `D:\VSBuildTools`.
