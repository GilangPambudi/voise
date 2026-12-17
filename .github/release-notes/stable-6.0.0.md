Sixth stable build of Voise for Windows: a status overlay, voice shortcuts from the voice grid, and push to talk that works while muted.

## What's new since Stable 5.0.0

1. **Status overlay.** A small always-on-top pill shows whether your mic is live or muted, the active voice when a voice changer is on, and a sound icon while a soundboard sound plays. Turn it on in Settings, General, Overlay. Pick one of 8 spots (corners and edge centres) on the primary monitor and nudge it up to 300 px with the offset sliders. It never takes focus, never shows in Alt+Tab, lets clicks pass through, and only redraws when something changes.
2. **Voice shortcuts from the grid.** Right-click a voice in the Voices tab to add, change or remove its shortcut, the same way as the soundboard. Hovering a voice without a shortcut shows a small "+ key" badge you can click.
3. **Push to talk works while muted.** When you are muted and hold your push-to-talk key, your voice goes through while the key is held and you are muted again on release. No mute or unmute cue plays. The overlay, dock, mic meter, titlebar dot and tray icon all show "talking" while the key is held. Turn it off in Settings, General, Devices & cues, "Push to talk works while muted".

## Install

1. Download `VoiseSetup-6.0.0.exe` below and run it. It updates an existing install in place and keeps your settings.
2. New to Voise? Tick the VB-CABLE option if you don't have it yet, set `CABLE Input` and `CABLE Output` to 48 kHz in Windows sound settings, then choose `CABLE Output (VB-Audio Virtual Cable)` (or `Voise Microphone`) as the input in Discord, Zoom, OBS or your game.

Prefer no installer? `voise.exe` below is the portable build. `VoiseSetup-6.0.0.exe.sha256` holds the installer's checksum.

## Known gaps

1. The overlay shows over windowed and borderless games. Exclusive fullscreen can cover it, like most overlays.
2. The overlay is Windows only for now.
3. Pitch voices add about 17 ms of latency; Alien adds 8 ms more. "Formant" is a tone tilt, not true formant shifting.
4. The installer and exe are not code-signed, so Windows SmartScreen may ask for confirmation on first run.

Built and published by GitHub Actions with the full release profile.
