Fifth stable build of Voise for Windows: a real installer.

## What's new since Stable 4.0.0

1. **Installer.** `VoiseSetup-5.0.0.exe` installs Voise for your user account without admin rights, into `AppData\Local\Programs\Voise` or any folder you pick. It adds Voise to the Start Menu and Windows Search, an optional Desktop shortcut and an entry in Settings, Apps so you can uninstall it like any other app.
2. **VB-CABLE step.** If VB-CABLE is not installed yet, setup offers to download it from vb-audio.com and runs VB-Audio's own installer. VB-CABLE is donationware by VB-Audio Software; support them at [vb-audio.com/Cable](https://vb-audio.com/Cable/) if you find it useful.
3. **Upgrades in place.** Running a newer setup closes Voise, updates it and keeps your settings. Uninstalling keeps your settings too unless you tick "Also delete Voise settings".
4. **Interoperability notes rewritten.** The Voicemod comparison notes now state plainly that they cover observable behaviour only, with no Voicemod code or assets, and that Voise is not affiliated with Voicemod.

## Install

1. Download `VoiseSetup-5.0.0.exe` below and run it. Tick the VB-CABLE option if you don't have it yet; a restart may be needed after VB-CABLE installs.
2. Set `CABLE Input` and `CABLE Output` to 48 kHz in Windows sound settings.
3. In Discord, Zoom, OBS or a game, choose `CABLE Output (VB-Audio Virtual Cable)` (or `Voise Microphone` if you renamed it) as the input device and turn off that app's own noise suppression.

Prefer no installer? `voise.exe` below is the portable build and still works on its own. `VoiseSetup-5.0.0.exe.sha256` holds the installer's checksum.

## Known gaps

1. Pitch voices (Deep, Chipmunk, Robot, Alien, Radio) add about 17 ms of latency and can sound slightly warbly; Alien adds 8 ms more.
2. "Formant" is a tone tilt, not true formant shifting.
3. The installer and exe are not code-signed, so Windows SmartScreen may ask for confirmation on first run.

Built and published by GitHub Actions with the full release profile.
