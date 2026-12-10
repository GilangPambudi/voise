# Voise on Linux (Arch / CachyOS)

Voise runs natively on Linux with PipeWire. No VB-Cable equivalent is needed: Voise creates its own virtual microphone node.

## How routing works

```
KiiP M9 (PipeWire source) -> Voise capture -> RNNoise / DF3 / EQ / gate -> "Voise Microphone" (PipeWire Audio/Source)
                                                                     \-> Hear Myself -> headphones (optional)
```

- **Voise Microphone** is a PipeWire source node (`node.name = voise_microphone`) that exists while Voise runs. Pick it as the input device in Discord, OBS, browsers or Sober.
- It has a low session priority, so your hardware mic stays the system default.
- Picking Voise Microphone as Voise's own input is blocked (feedback loop).

## Requirements

| Item | Why |
| --- | --- |
| PipeWire + WirePlumber | Audio graph and session manager (default on CachyOS). |
| User in the `input` group | Global shortcuts and Push-to-Talk read `/dev/input/event*` like Windows Raw Input: keys are never swallowed, key-down/up is exact. |
| AppIndicator extension (GNOME only) | GNOME has no tray by default. KDE works out of the box. |

### Enable global shortcuts (once)

```bash
sudo usermod -aG input $USER
```

Log out and back in. Without this, Voise still runs, but shortcuts are off and Push-to-Talk is forced off so the mic never stays muted. The reason is written to `voise.log`.

Trade-off: every program you run as your user can read the keyboard while you are in the `input` group.

## Install

### Option A: build with makepkg (recommended)

```bash
git clone https://github.com/GilangPambudi/voise.git
cd voise/packaging/arch
makepkg -si
```

This builds the release binary, runs the tests, and installs `/usr/bin/voise`, the desktop entry and the icon.

### Option B: CI artifact

GitHub Actions job `linux-arch` builds in an `archlinux:latest` container and uploads `voise-linux-x86_64-<sha>` (binary, desktop file, icon).

```bash
chmod +x voise
./voise
```

### Option C: local dev build

```bash
sudo pacman -S --needed base-devel clang pkgconf pipewire rustup
rustup default stable
cargo run --release --bin voise
```

## Files

| What | Where |
| --- | --- |
| Config | `~/.config/voise/config.toml` (via `directories`, `dev.pambudi.Voise`) |
| Logs and test recordings | `~/.local/share/voise/logs/` |
| Autostart entry | `~/.config/autostart/voise.desktop` (Settings > Launch at login) |
| Single-instance socket | `$XDG_RUNTIME_DIR/voise.instance.sock` |

## Checks

```bash
pw-cli ls Node | grep -A2 voise_microphone
pw-link -l | grep -A1 voise
groups | grep -w input
```

## Not on Linux

- **Bypass Windows audio effects** is hidden (Windows-only WASAPI raw mode).
- **Rename to Voise Microphone** is not needed; the node is already named.
