Third stable build of Voise for Windows, now version 3.0.0.

## What's new since Stable 2

1. **Soundboard.** Add your own sounds (WAV, MP3, OGG, FLAC), give each one a picture, a hotkey and a play mode (click to play, click again to stop; overlap; or stop the others). Sounds go to the people you talk to and to your headphones, and your mic stays live while they play.
2. **Soundboard controls in the dock.** On the Soundboard tab, Add sound and Stop all slide out from behind the dock. The same buttons, with labels, sit next to the tab title.
3. **Settings tabs.** Settings now has an Audio tab (microphone, headphones, virtual mic and soundboard volume, each with its own slider) and a General tab (startup, tray, sound cues, diagnostics).
4. **Windows keeps your real speakers as the default output.** When you unplug a headset, Windows no longer falls back to VB-Cable; Voise picks headphones, then HDMI, then speakers. Can be switched off in Settings.
5. **Auto headphones follows what you have.** With no headset plugged in, Auto uses your speakers instead of a missing headphone. Hear Myself stays off on built-in speakers to avoid feedback, but soundboard sounds still play.
6. **Reset to default** now sets microphone and headphones back to Auto, and mic input defaults to 100.
7. **Lower memory use.** The file picker runs in its own short-lived process, sounds are stored at half size and loaded only when first played, with a 64 MB cap.

## Install

1. Install [VB-Audio Virtual Cable](https://vb-audio.com/Cable/) and set `CABLE Input` and `CABLE Output` to 48 kHz.
2. Download `voise.exe` below and run it. No installer is needed. Settings from earlier builds carry over.
3. Pick your microphone in Voise and keep the Clean mic preset.
4. In Discord, Zoom, OBS or a game, choose `CABLE Output (VB-Audio Virtual Cable)` (or `Voise Microphone` if you renamed it) as the input device and turn off that app's own noise suppression.

## Known gaps

1. A loud lone click in total silence can come through at about its original level.
2. M4A/AAC sounds are not supported yet.
3. The exe is not code-signed, so Windows SmartScreen may ask for confirmation on first run.

Built and published by GitHub Actions with the full release profile.
