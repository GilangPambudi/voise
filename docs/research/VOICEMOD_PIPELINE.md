# Voicemod V3 audio pipeline: interoperability notes

## Purpose and good-faith statement

1. These notes exist so Voise can be compared against a tool its users already know, and so Voise can work alongside it on the same PC. They describe observable behaviour only: what any user can see in their own logs, settings, Windows audio settings and device list.
2. No Voicemod code, binaries, voice files, models, presets, artwork or other assets were copied into Voise, and none are included in this repository. Voise's audio engine is written from scratch and uses open source components (RNNoise via `nnnoiseless`, DeepFilterNet).
3. No disassembly, decompilation, debugging, process attach, network interception, encryption bypass or licence circumvention was done. Encrypted files were left encrypted and are described only as unreadable.
4. Voise is an independent open source project. It is not affiliated with, endorsed by or sponsored by Voicemod S.L. "Voicemod" is a trademark of its owner and is named here only to identify the product being compared.
5. If you represent Voicemod S.L. and believe anything here should not be public, open an issue on this repository and it will be reviewed and corrected or removed promptly.

## Method

Observations came from a normal end-user installation of Voicemod V3 (core 3.17) on Windows 11, using only:

1. Voicemod's own plain-text log and settings files.
2. Windows audio device properties as shown by the registry, Device Manager and `pnputil`.
3. Names of the Windows system DLLs the process loads, as listed by `Get-Process`.
4. Readable text labels (library and component names) in the program file, as listed by a strings utility.

Each finding is tagged [CONFIRMED: source] or [INFERRED: reasoning]. Anything that could not be observed this way is marked unknown.

## 1. Summary

1. Chain: physical microphone (WASAPI shared via PortAudio, 48 kHz stereo) -> "Input Correction" voice (Clean Mic) plus the selected voice -> gain stages -> Voicemod virtual audio device -> "Microphone (Voicemod)" -> chat app. [CONFIRMED: log]
2. Noise suppression appears to be RNNoise-based, with a global denoiser that has an Aggressiveness setting. [CONFIRMED: component names]
3. Component names indicate AGC, noise gate, compressor/expander, de-esser, parametric EQ, bass enhancer and crossover stages. The log reports that automatic AGC management is enabled at every start. [CONFIRMED: log and component names]
4. The input volume slider maps quadratically: gain = (slider/100)^2 (0.64 at 80, 0.49 at 70). [CONFIRMED: log values]
5. Windows "Voice Clarity" (Microsoft's AI noise reduction effect) can be registered on a microphone endpoint. Shared, non-RAW capture means that effect applies before any app, Voicemod and Voise alike. [CONFIRMED: Windows device properties; whether it is active on a given PC: INFERRED]
6. Clean Mic's exact EQ, gate and compressor values are not observable: voice definitions are encrypted. Comparison is done by measuring audio output instead (section 9).

## 2. Devices and formats

1. Microphone endpoint used in the test: USB microphone, 2 ch, 48 kHz, 16-bit, Windows engine mix format float32, 10 ms default period. [CONFIRMED: Windows device properties]
2. Voicemod installs its own virtual audio driver (a signed kernel driver) with a render endpoint "Dummy Output (Voicemod)" and a capture endpoint "Microphone (Voicemod)", both 2 ch 48 kHz 16-bit. Voise does not use, call or ship this driver; it uses a separately installed virtual cable (VB-CABLE). [CONFIRMED: Device Manager, pnputil]
3. Chat apps see "Microphone (Voicemod)" at 48 kHz stereo 16-bit. [INFERRED from endpoint format]

## 3. Capture

1. Audio I/O library: PortAudio with the WASAPI host API, shared mode, non-RAW by default (a RAW mode setting exists and is off by default). [CONFIRMED: component names, settings file]
2. Two streams per session: a full-duplex main stream (microphone in, virtual device out) and an optional follower stream for the monitor device. Advertised device latency is 3 ms per stream. [CONFIRMED: log]
3. A watchdog restarts streams that stop responding. [CONFIRMED: log]
4. The process runs a Chromium-based UI and uses about 400 MB of RAM in total, so the figure does not reflect DSP cost alone. [CONFIRMED: Task Manager figures]

## 4. Channels and resampling

1. Input and output are stereo. Whether the voice graph downmixes to mono internally is unknown.
2. A resampler (libsamplerate) is used only when device rates differ, for example a 44.1 kHz Bluetooth monitor; with all devices at 48 kHz there is no resampling in the main path. [CONFIRMED: log]

## 5. Gain staging

1. Separate gains exist for input, monitor, streaming, and voice-changer and soundboard pre-mixes. [CONFIRMED: log]
2. Slider values map as slider^2 linear amplitude, so the input slider can only attenuate (about -3.9 dB at 80, 0 dB at 100). Any loudness increase must come from stages inside the voice (AGC, compressor makeup, EQ) or a post-voice loudness stage. [CONFIRMED values; behaviour INFERRED]
3. Component names show loudness measurement (EBU R128 loudness and true peak). [CONFIRMED: component names]

## 6. Noise suppression, gate, EQ and dynamics

1. Noise suppression: RNNoise-style; no Krisp, NVIDIA Maxine, WebRTC or Speex names were found. Per-voice toggles exist for background noise reduction, the global denoiser and its aggressiveness, the noise gate and AGC. Values are not observable. [CONFIRMED: component names]
2. Voice conversion voices use ONNX Runtime on CPU, GPU or NPU; Clean Mic is not reported as a model-based voice. [CONFIRMED: log; "not model-based" INFERRED]
3. Gate, EQ and dynamics stages exist by name. Thresholds, frequencies, ratios and limiter ceiling are unknown.
4. The automatic gain and compression stages are the most likely reason Voicemod's Clean Mic sounds louder and fuller than an unprocessed microphone. [INFERRED]

## 7. Output and monitoring

1. Output goes through the full-duplex stream to the virtual device, so input and output share one clock and need no drift correction. Output is 16-bit at the endpoint. [CONFIRMED: log; "one clock" INFERRED]
2. Hear Myself uses the monitor device inside the same full-duplex stream or the follower stream. [CONFIRMED: log]

## 8. Windows audio effects

1. Microphone endpoints can carry Windows effect packs such as "Voice Clarity". These apply to every app capturing in shared non-RAW mode unless the app requests RAW capture. [CONFIRMED: Windows device properties]
2. The Voicemod virtual endpoints carry no Windows audio effects. [CONFIRMED]

## 9. Open questions, answered by measurement only

All further comparison is done by recording the same speech through a raw microphone, through Voicemod and through Voise, and comparing the recordings:

1. Whether Voice Clarity is audibly active (noise floor and spectrum, shared vs RAW capture).
2. Clean Mic EQ curve (spectrum difference against the raw recording).
3. Loudness and gain (integrated LUFS, RMS, peak).
4. Dynamics (crest factor, loudness range, level curve, attack and release).
5. Noise suppression depth and artefacts.
6. Gate timing at speech start and stop.
7. Latency (cross-correlation against the raw track).
