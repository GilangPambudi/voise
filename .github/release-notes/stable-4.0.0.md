Fourth stable build of Voise for Windows: the voice changer.

## What's new since Stable 3.0.0

1. **Voice changer.** A new Voices menu with nine voices: Clean Mic, Deep, Chipmunk, Robot, Alien, Radio, Telephone, Cave and Echo. Click one to use it straight away; switching is crossfaded so there is no click.
2. **Settings per voice.** The right panel shows the active voice's own settings (volume, pitch, metal, wobble, room size, echo delay and more), a shortcut button and a reset button. Every voice remembers its settings.
3. **Radio extras.** Optional static while you talk and a short "roger" beep when you stop.
4. **Swap button in the dock.** The centre dock button now shows the active voice. Click it to swap between your last voice and Clean Mic; hover to see where it will swap to.
5. **Mute moves to its shortcut.** The dock no longer has a mute button. Mute with your shortcut or the tray; a red badge on the voice button shows when you are muted.
6. **Voice shortcuts.** Bind a key to any voice, plus a "Swap voice" shortcut, in the voice panel or the Shortcuts page.

## Install

1. Install [VB-Audio Virtual Cable](https://vb-audio.com/Cable/) and set `CABLE Input` and `CABLE Output` to 48 kHz.
2. Download `voise.exe` below and run it. No installer is needed. Settings from earlier builds carry over.
3. In Discord, Zoom, OBS or a game, choose `CABLE Output (VB-Audio Virtual Cable)` (or `Voise Microphone` if you renamed it) as the input device and turn off that app's own noise suppression.

## Known gaps

1. Pitch voices (Deep, Chipmunk, Robot, Alien, Radio) add about 17 ms of latency and can sound slightly warbly; Alien adds 8 ms more.
2. "Formant" is a tone tilt, not true formant shifting.
3. The exe is not code-signed, so Windows SmartScreen may ask for confirmation on first run.

Built and published by GitHub Actions with the full release profile.
