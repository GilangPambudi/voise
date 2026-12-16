<p align="center">
  <img src="docs/mockups/voise-logo.svg" width="96" alt="Voise logo">
</p>

<h1 align="center">Voise</h1>

<p align="center">
  <b>Voice without noise.</b> A native Rust microphone cleaner and virtual-mic router for Windows and Linux.
</p>

<p align="center">
  <a href="https://github.com/GilangPambudi/voise/actions/workflows/ci.yml"><img src="https://github.com/GilangPambudi/voise/actions/workflows/ci.yml/badge.svg?branch=main" alt="CI"></a>
  <img src="https://img.shields.io/badge/Rust-2024_edition-orange" alt="Rust 2024">
  <img src="https://img.shields.io/badge/platform-Windows%20%7C%20Linux-blue" alt="Windows | Linux">
  <img src="https://img.shields.io/badge/license-MIT-green" alt="MIT">
  <a href="https://github.com/GilangPambudi/voise/releases/latest"><img src="https://img.shields.io/github/v/release/GilangPambudi/voise?include_prereleases&label=release" alt="Latest release"></a>
</p>

Voise sits between your microphone and every app that listens to it. It removes fan hum, room noise, keyboard and mouse clicks, shapes your voice with a vocal chain, and sends the result to a virtual cable, so Discord, Zoom, OBS, games and browsers all hear the cleaned voice.

It started as a personal replacement for Voicemod's daily "Clean Mic" workflow, built to be lighter, faster and fully understandable. The processing was then tuned against Voicemod with a measurement tool that feeds both apps the exact same input (see [Measured against Voicemod](#measured-against-voicemod)).

## Highlights

1. **Native and fast.** Pure Rust with an `egui` UI. No Electron, no WebView, no Chromium.
2. **Two real-time denoisers.** Switch live between [RNNoise](https://github.com/xiph/rnnoise) (through `nnnoiseless`, very light) and [DeepFilterNet3](https://github.com/Rikorose/DeepFilterNet) (through `deep_filter_rt`, cleaner on hard noise).
3. **Low latency.** About 30 ms from mic to virtual cable, against 83 to 121 ms measured for Voicemod on the same machine.
4. **Clean Mic vocal chain.** High-pass, 3-band EQ, "air" shelf, speech-aware downward expander, level gain, compressor and soft limiter. The expander and gain follow the denoiser's own speech probability, so clicks between words are pushed down instead of being amplified.
5. **System-wide virtual mic.** On Windows it routes to VB-Cable (`CABLE Input` to `CABLE Output`). On Linux it creates its own PipeWire source, `Voise Microphone`, with no extra driver. Any app can then use Voise as its microphone.
6. **Daily-driver features.** Basic and Mixer modes, global shortcuts with push-to-talk (optionally talking through mute while the key is held), Hear Myself, mute, noise gate, Windows audio effects bypass (WASAPI raw mode), device hot-plug recovery, system tray, dark and light themes, and a built-in 10 second diagnostic recorder.
7. **Soundboard and voice changer.** Play sounds into the virtual mic and your headphones, switch between DSP voices (Deep, Chipmunk, Robot, Alien, Radio, Telephone, Cave, Echo), and give every sound and voice its own global shortcut, set straight from its button with a right-click.
8. **Status overlay (Windows).** An optional, click-through pill on top of your games that shows whether the mic is muted, which voice is active and when a sound is playing. Pick one of 8 screen positions and nudge it in pixels. It is a native layered window that only redraws when something changes, and it stays out of Alt+Tab and the taskbar. It shows over borderless and windowed games; a game in exclusive fullscreen can cover it.
9. **Built to stay real-time safe.** No allocation, locks, logging or I/O on the audio path; lock-free ring buffers between threads; MMCSS scheduling; watchdogs and back-off against device flapping.

## Measured against Voicemod

Comparisons by ear or by speaking twice into a mic are unreliable, so Voise ships with `voise-bench`, a tool that:

1. generates a deterministic test signal (real speech at five levels, speech over fan noise at 20, 10 and 0 dB SNR, real mouse and keyboard clicks alone and between words, gate bursts, sync markers),
2. plays it into `CABLE Input` while recording Voicemod's virtual mic,
3. runs the same file through the real Voise pipeline offline,
4. aligns both outputs and reports the difference section by section,
5. searches the Voise tuning that minimises that difference.

Result for the shipped Clean Mic defaults (RNNoise, Voicemod Clean Mic with matching sliders, identical input):

| Measure | Voise | Voicemod | Gap |
| --- | --- | --- | --- |
| Speech level | -20.5 dBFS | -20.5 dBFS | 0.1 dB |
| Speech tone, octave bands 63 Hz to 24 kHz | | | within 1.6 dB |
| Loudness curve, speech at -45 to -15 dBFS | | | within 1 dB |
| Gate opening on speech onset | 17 ms | 14 ms | 3 ms |
| Gate chatter during speech | 1.7 /s | 1.7 /s | none |
| Clicks in silence, change vs input | -20.9 dB | -29.3 dB | 8.4 dB |
| Clicks between words, change vs input | -6.7 dB | -15.7 dB | 9.0 dB |
| Very quiet speech (-55 dBFS) | not lifted | +4.5 dB | 5 dB |
| Latency, mic to virtual cable | ~30 ms | 83 to 121 ms | Voise faster |

Tone, level and gate behaviour now match. Click suppression and very quiet speech are the open gaps, and they need new processing rather than different settings. Voicemod's internal settings are encrypted, so this is black-box matching by measurement, not a copy.

## How it works

```
Microphone (WASAPI capture, shared or raw)
  -> 48 kHz mono, 10 ms frames (480 samples)
  -> high-pass 100 Hz
  -> denoiser: RNNoise or DeepFilterNet3 (also yields a per-frame speech probability)
  -> noise gate (optional)
  -> Clean Mic EQ: bass / mid / treble + air shelf
  -> downward expander, level gain, compressor (driven by the speech probability)
  -> voice volume, mixer, soft limiter
  -> VB-Cable "CABLE Input" (WASAPI render)  ->  apps read "CABLE Output"
```

The audio runs on dedicated threads (capture, DSP, render) connected by lock-free ring buffers. The UI only exchanges parameters and meters with the engine through channels and atomics.

## Workspace

| Crate | Role |
| --- | --- |
| `crates/voise-core` | Config, device model, DSP parameters, shared types |
| `crates/voise-dsp` | Denoisers, EQ, gate, voice dynamics, limiter, pipeline |
| `crates/voise-audio` | WASAPI (Windows) and PipeWire (Linux) capture/render, engine runner, hot-plug, diagnostics |
| `crates/voise-ui` | `egui` interface, design tokens, widgets, views |
| `apps/voise` | The desktop app: window, tray, global hotkeys |
| `apps/voise-setup` | Windows installer, uninstaller and the packer that builds `VoiseSetup-<version>.exe` |
| `tools/voise-bench` | Identical-input comparison and auto-tuning tool (playback/record part is Windows only) |
| `packaging/arch` | `PKGBUILD` for Arch Linux and CachyOS |

The Voicemod measurements above were made on Windows. Linux support is newer and has had less real-world use.

## Getting started

1. Download `VoiseSetup-<version>.exe` from the [latest release](https://github.com/GilangPambudi/voise/releases/latest) and run it. It installs for your Windows account only (no administrator rights), into `%LOCALAPPDATA%\Programs\Voise` unless you pick another folder, with a Start menu shortcut, an optional desktop shortcut and an entry in Windows Settings under Installed apps. A folder that needs administrator rights, such as Program Files, makes setup ask Windows for permission and install for all users. The `.sha256` file next to it lets you check the download. Updating is the same: run a newer setup over the old one. Uninstalling keeps your Voise settings unless you tick the box to delete them.
2. Voise needs a virtual audio device so Discord and games can hear it. If [VB-CABLE](https://vb-audio.com/Cable/) is not on the PC, setup offers to install it (ticked by default, and you can untick it). VB-CABLE is donationware by VB-Audio Software: setup downloads it from vb-audio.com and runs VB-Audio's own setup in its own window, and nothing of it is bundled with Voise. If you find it useful, support VB-Audio at [vb-audio.com/Cable](https://vb-audio.com/Cable/). A restart may be needed afterwards. Then set `CABLE Input` and `CABLE Output` to 48 kHz in the Windows sound settings.
3. Prefer no installer? Download the portable `voise.exe` from the same release and install VB-CABLE yourself. Newer development builds are attached to each successful [CI run](https://github.com/GilangPambudi/voise/actions/workflows/ci.yml) (artifact `voise-windows-x64-<commit>`, GitHub login needed).
4. Start Voise, pick your microphone, and keep the Clean mic preset.
5. In Discord, Zoom, OBS or a game, choose `CABLE Output (VB-Audio Virtual Cable)` as the input device and turn off that app's own noise suppression.

More detail: [docs/SETUP_WINDOWS.md](docs/SETUP_WINDOWS.md).

On Linux (Arch or CachyOS with PipeWire), build the package from `packaging/arch` with `makepkg`, start Voise, and pick `Voise Microphone` as the input in your apps. Shortcuts need your user in the `input` group. More detail: [docs/SETUP_LINUX.md](docs/SETUP_LINUX.md).

## Building

Builds, clippy (`-D warnings`) and tests run on GitHub Actions: a `windows-latest` job, and a Linux job in an `archlinux:latest` container. To build locally on Windows you need Rust stable with the MSVC toolchain:

```
cargo build --release --bin voise
cargo test --workspace
```

## Documentation

| Document | Contents |
| --- | --- |
| [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) | Crate layout, threading model, lock-free buffers, config persistence |
| [docs/AUDIO_ENGINE_SPEC.md](docs/AUDIO_ENGINE_SPEC.md) | DSP math, WASAPI capture and render, denoiser contract, drift and hot-plug handling |
| [docs/research/VOICEMOD_PIPELINE.md](docs/research/VOICEMOD_PIPELINE.md) | End-to-end inspection of how Voicemod processes a microphone |
| [docs/research/VOISE_PIPELINE.md](docs/research/VOISE_PIPELINE.md) | The same inspection for Voise |
| [docs/SETUP_WINDOWS.md](docs/SETUP_WINDOWS.md), [docs/SETUP_LINUX.md](docs/SETUP_LINUX.md) | Platform setup |
| [docs/DESIGN_SYSTEM.md](docs/DESIGN_SYSTEM.md) | Visual tokens, typography and layout rules |
| [docs/PRD.md](docs/PRD.md), [docs/SRS.md](docs/SRS.md) | Product requirements and software requirements |
| [docs/ROADMAP.md](docs/ROADMAP.md) | Phased plan, including soundboard and voice effects |

## Roadmap

1. Close the remaining click gap with a dedicated transient suppressor.
2. Lift very quiet speech like Voicemod does.
3. Code-signed releases.
4. Status overlay on Linux.
5. Run the Voicemod-style measurements on Linux as well.

## Credits

1. [RNNoise](https://github.com/xiph/rnnoise) by Jean-Marc Valin, through the Rust port [nnnoiseless](https://github.com/jneem/nnnoiseless).
2. [DeepFilterNet](https://github.com/Rikorose/DeepFilterNet) by Hendrik Schröter et al.
3. [egui / eframe](https://github.com/emilk/egui), [wasapi-rs](https://github.com/HEnquist/wasapi-rs), [windows-rs](https://github.com/microsoft/windows-rs).
4. [VB-Audio Virtual Cable](https://vb-audio.com/Cable/) for the virtual microphone.

Voise is an independent project and is not affiliated with or endorsed by Voicemod. Voicemod is a trademark of its owner and is named here only to describe the comparison.

## License

MIT. See [LICENSE](LICENSE).
