# Voicemod V3 pipeline inspection (read-only)

Method: text logs, settings.ini, registry, INF, printable strings of Voicemod.exe, loaded DLL names. No disassembly, no process attach. Voicemod was not running at the end of the session (laptop BSOD and reboot); process data below was captured before the crash. Tags: [CONFIRMED: evidence] or [INFERRED: reasoning].

## 1. Summary
1. Chain: KiiP M9 (WASAPI shared via PortAudio, 48k stereo) -> Voicemod "Input Correction" voice (Clean Mic) + selected voice in the "uSDK" node graph -> gain stages -> Voicemod VAD driver "Dummy Output (Voicemod)" -> "Microphone (Voicemod)" -> Discord.
2. Noise suppression is RNNoise: a built-in node VAudioNodeRnnoise exists, plus a global denoiser with an Aggressiveness parameter. [CONFIRMED: Voicemod.exe strings]
3. The graph also has AGC/AGC2, NoiseGate, Compressor, CompressorExpander, DeEsser, ParametricEQ, SmartEQ, BassEnhancer, Xover, Timbre. The log shows "automatic management of the AGC has been set to true" at every start. So an automatic gain stage is active. [CONFIRMED]
4. Input volume slider maps quadratically: gain = (slider/100)^2 (0.64 = 0.8^2, 0.49 = 0.7^2). Current value 0.64. [CONFIRMED: log]
5. Windows "Voice Clarity" (AI noise reduction APO) is registered on the KiiP M9 capture endpoint. Voicemod captures non-RAW (rawMode=0), so that APO applies before Voicemod. Whether Voise captures RAW is the first thing to compare. [CONFIRMED registry + log; effect really active: INFERRED]
6. Quality tier is "HighPerformance", output buffer preload 0 frames, device latency 3 ms. [CONFIRMED]
7. Exact Clean Mic parameters (EQ, gate, compressor values) could not be read: voice files in cache\ are encrypted/high-entropy binaries. Needs the recorder measurement (section 15).

## 2. Devices and formats
1. Physical input "Microphone (KiiP M9)", USB VID_0BDA PID_4809, driver Microsoft usbaudio (wdma_usb.inf 10.0.26100.9974). Device format 2ch, 48000 Hz, 16-bit PCM; engine mix format 2ch 48000 float32; default device period 100000 (x100 ns = 10 ms). [CONFIRMED: HKLM MMDevices Capture {c6d75677-...} {f19f064d...},0 / {e4870e26...},0,1]
2. Voicemod virtual device: driver voicemodvad.inf (oem19.inf), provider Voicemod S.L., version 2025.10.8.0, KMDF 1.15, WHCP attested, hardware ID ROOT\voicemodvad, service voicemodvad, file voicemodvad.sys 93 KB. Endpoints: render "Dummy Output (Voicemod)" (never default, NeverSetAsDefaultEndpoint) and capture "Microphone (Voicemod)". Both endpoints: 2ch 48000 Hz 16-bit PCM, mix format float32 48k, period 10 ms. [CONFIRMED: INF, pnputil, registry]
3. What Discord sees: "Microphone (Voicemod)" 48k stereo 16-bit. [INFERRED from endpoint format; Discord not inspected]
4. Voicemod talks to the driver through a custom IOCTL/"VADIPC" channel (CreateFile/DeviceIoControl, xrun counters). [CONFIRMED: strings "VADIPC", "IOCTLComm::getVADXruns", log "VADIPC client has been started"]
5. VB-Cable (Voise's output) before the BSOD: capture "Voise Microphone" 2ch 48k 24-bit PCM, render "CABLE In 16 Ch" 24-bit. After reboot the coordinator says names are "CABLE Input/Output"; not re-verified. [CONFIRMED pre-crash registry]
6. Voicemod install actually run: C:\Users\lenovo\AppData\Local\VoicemodV3\app\last\Voicemod.exe (core 3.17.68, frontend 23.203.0, Chromium 140). The D:\Tools\Voicemod V3 folder is a launcher (attestation). [CONFIRMED: log, Get-Process path]

## 3. Capture
1. Audio library: PortAudio (strings "pa_win_wasapi.c", "Windows WASAPI", "Windows WDM-KS", PaStream), host API WASAPI. Loaded modules include AVRT.dll, MMDevAPI, AudioSes, RTWorkQ, ResampleDmo, wdmaud, dsound. [CONFIRMED: strings, Get-Process -Module]
2. Mode: shared (no exclusive requested; "rawMode=0"). settings.ini audioRawModeEnabled=false. Earlier sessions (Sep) showed rawMode=3 on 5 starts, then 0 for the rest. [CONFIRMED: log, settings.ini] Whether the stream uses the communications category is unknown (no string evidence).
3. Streams: two PortAudio streams are started per session, a main full-duplex stream (input + VAD output) and a "follower" stream for the monitor device. Log context: input latency=3ms, vad latency=3ms, monitor latency=3ms, main_stream_sr=48000, follower_stream_sr=48000, enable_follower_resampling=false, useMonitorDeviceInFullDuplexStream=true. [CONFIRMED: log "Trying to start audio streaming with context"]
4. Latency numbers advertised per device: lowLatencyInSeconds 0.003, highLatencyInSeconds 0.01 (also 0.0106667). [CONFIRMED: log device JSON] Actual frames per buffer: not logged ("Buffer Size configured: {}" string exists for desktop capture only).
5. Topology: kPlaybackMode vs kCaptureMode switches (AudioTopology) depending on Hear Myself, voice changer, recording, vumeter. Voice Changer on + Hear Myself off = kCaptureMode in the 2026-12-10 session. [CONFIRMED: log]
6. A watchdog restarts hung streams; 10 restarts after kInternalError seen in the log. [CONFIRMED]
7. Threads: process had 90 threads, working set about 405 MB (Chromium/QtWebEngine UI included, so not DSP-only). Thread priority/MMCSS task name: AVRT.dll is loaded, task name unknown ("Pro Audio" string exists in PortAudio code). [CONFIRMED counts; priority INFERRED]

## 4. Channel handling and resampling
1. Input and output are 2ch. Voicemod's input device JSON lists inputChannels 2 for the KiiP. Whether it downmixes to mono inside the graph is unknown. [CONFIRMED channels; downmix unknown]
2. Resampler: libsamplerate (VResamplerLibsamplerate, strings "Unknown quality", "Error when setting ratio"). Used only when sample rates differ: log shows "Enable half duplex resampling inputSampleRate=48000 outputSampleRate=44100" when the monitor was Bluetooth 44.1k; all current devices are 48k so no resampling in the main path. [CONFIRMED]
3. Internal processing rate: unknown; no evidence of internal rate other than 48k.

## 5. Gain staging
1. Gain nodes logged (SetVolumeGainHandler): kInput, kMonitor, kStreaming, kMonitorVoiceChangerPreMix, kStreamingVoiceChangerPreMix, kMonitorSoundboardPreMix, kStreamingSoundboardPreMix. [CONFIRMED: log]
2. Mapping is slider^2 as linear amplitude: kInput 0.64 (slider 80), 0.49 (70), 0.5625 (75), 0.7225 (85), 1.0 (100); soundboard 0.2025 (45), 0.2116 (46). That is an attenuating curve: -3.9 dB at 80, -6.2 dB at 70, 0 dB only at 100. kStreaming = 1 (0 dB), voice-changer premix = 1. [CONFIRMED values; slider reading INFERRED from perfect squares]
3. So Voicemod's mic volume can only attenuate before the graph. Any loudness gain comes from nodes inside the voice (AGC, compressor makeup, EQ) or from post-voice "ApplyOutputLoudness" / "DefaultPostVcRevertLoudnessAdapt" (strings). [CONFIRMED strings exist; behaviour INFERRED]
4. Voicemod also measures loudness (EBU R128 loudness and true peak: vcmdLoudnessEbur128, vcmdTruePeakEbur128, vcmdBackgroundNoiseInDB, "extractAudioQualityMetrics => loudness, peak, gain, noise"). [CONFIRMED strings]
5. Clean Mic parameter values (Bass/Mid/Treble 0-100, default Mid 79, Voice Volume): the UI strings "Bass Up/Down, Treble Up" exist but the value-to-dB mapping is inside the encrypted voice definition. [Unknown]

## 6. Noise suppression
1. Engine: RNNoise (VAudioNodeRnnoise, "failed to create a built-in RNNoise model"; Opus/CELT assertions "postfilter_period" are from the RNNoise-style code). No Krisp, NVIDIA Maxine, WebRTC or Speex strings (Krisp 0, Maxine 0, WebRTC 0, Speex 0; "NVIDIA" appears only as GPU detection for ML). [CONFIRMED: grep counts]
2. Parameters exposed per input-correction voice: _ReduceBackgroundNoise, _GlobalDenoiserEnabled, _GlobalDenoiserAggressiveness, _EnableNoiseGate, _AGCEnabled (min/max/type in the voice parameter query). [CONFIRMED strings] Values: not readable.
3. "Aggressiveness" suggests a blend or post-gain on RNNoise output; mechanism unknown. [INFERRED]
4. Frame size: RNNoise native is 480 samples at 48 kHz (10 ms). [INFERRED from the library; not confirmed in Voicemod]
5. Separate ML path: voice conversion models run with ONNX Runtime (execution providers CPU/Windows ML GPU/NPU/QNN). Log: "Quality level UltraQNN/UltraWindowsMLGPU/UltraWindowsMLNPU/WindowsMLPerformance not supported by voice model" for Clean Mic-type voices; selected tier HighPerformance (CPU). gpuHWEnabled=false, npuHWEnabled=false. Clean Mic is not an ML voice-converter. [CONFIRMED log/settings; "not ML" INFERRED]
5. Windows Voice Clarity APO also reduces noise using AI on the KiiP endpoint (see section 14).

## 7. Gate / expander
1. Nodes: VAudioNodeNoiseGate, VAudioNodeNoiseGateRatio, FAudioNodeNoiseGateLevel, VAudioNodeCompressorExpander; _EnableNoiseGate param. [CONFIRMED strings] Thresholds, attack and release: unknown.

## 8. EQ / tone shaping
1. Nodes: VAudioNodeParametricEQ, SmartEQ, Biquad, BassEnhancer, Xover, Timbre, DeEsser. Plus convolution mic IRs in the cache (IR_Mics_Convolution_Mic_06/09.dat) used by other mic-simulation voices; whether Clean Mic uses an IR is unknown. [CONFIRMED existence; Clean Mic usage unknown]
2. Filter frequencies, Q, dB ranges: not readable. Measure it (section 15).

## 9. Dynamics
1. Nodes: AGC, AGC2, Compressor, CompressorExpander, CompressorSideChain, DeEsser, "limiter" strings (12). Log: "The voice_id={} requires the AGC={} at the quality={}"; "automatic management of the AGC has been set to true" every start; config key useExternalAgc. [CONFIRMED strings/log]
2. This automatic gain plus compression is the likely source of "bigger, louder" vs Voise. [INFERRED]
3. Limiter ceiling, ratios, makeup: unknown.

## 10. Output to the virtual device
1. Output goes through the full-duplex stream's output side to the Voicemod render endpoint, via PortAudio WASAPI shared, 48k, latency 3 ms; the VAD driver loops it into "Microphone (Voicemod)". Output buffer preload set to 0 frames ("Output buffer preload in frames has been set to 0" in every start). [CONFIRMED log]
2. Clock/drift: since input and output are in one full-duplex stream there is one clock for the main chain; no drift resampler is needed. The follower (monitor) stream uses a resampler only if rates differ. VAD xrun counters are read via IOCTL. [CONFIRMED strings; "one clock" INFERRED from "FullDuplex" naming]
3. Output format seen by clients: 16-bit PCM (driver endpoint format), so Voicemod's float output is quantised to 16 bit by the Windows engine. Dither: unknown.

## 11. Monitoring
1. Hear Myself uses the monitor device in the same full-duplex stream ("useMonitorDeviceInFullDuplexStream=true") or a follower stream, device Headphones (Realtek) at 48k, 3 ms. Gains kMonitor, kMonitorVoiceChangerPreMix. Toggled 120 times active / 231 inactive in the log. [CONFIRMED log]

## 12. Latency budget
1. Advertised per-device: 3 ms low-latency per stream (input, VAD, monitor) plus 10 ms default shared period. Output preload 0. Algorithmic: RNNoise adds about 10 ms (INFERRED); other nodes unknown. Total not measured. Cross-correlation of the recorder WAVs will give it.

## 13. Threads, CPU, RAM
1. Process: 90 threads, about 405 MB working set (includes Qt WebEngine). Native DSP runs in an "AudioAgent" component inside the same process (log tag AudioAgent). CPU not measured. [CONFIRMED threads/RAM; CPU unknown]

## 14. Anything else that affects sound
1. Windows effects on the KiiP M9 capture endpoint: FxProperties holds an effect pack "Voice Clarity" (APO class AudioProcessingObject, Microsoft, version 1.0.4.55794, driver oem139.inf) with description "Reduces background noise to help your voice stand out more clearly by using AI"; Default flag 0xFFFFFFFF, User key empty (not overridden). [CONFIRMED registry] That it is actually enabled is INFERRED (default on, no user override). Non-RAW shared capture means APOs apply to both Voicemod and Voise unless Voise uses RAW/bypass.
2. Voicemod itself reads Windows audio effects via IAudioEffectsManager (names include DEEP_NOISE_SUPPRESSION, DYNAMIC_RANGE_COMPRESSION, BASS_MANAGEMENT) and watches audio sessions. It may toggle them; evidence of changing them is absent. [CONFIRMED strings; behaviour unknown]
3. Render endpoint Headphones (KiiP M9, unused) has Home Theater effects. Irrelevant.
4. The Voicemod VAD endpoints show no FxProperties (no APO). [CONFIRMED]
5. Voicemod also tracks per-app audio sessions (AudioSessionSessionSubsystem), likely for the overlay/voice-activity; no ducking strings. [CONFIRMED]

## 15. Open questions and measurements
1. Is Voice Clarity audibly active on the KiiP in non-RAW mode: record raw KiiP via WASAPI shared vs RAW (or toggle Enhancements off in Windows sound settings, user action) and compare noise floor and spectrum.
2. Clean Mic EQ curve: record the same speech/pink noise at the same time through KiiP raw, Voicemod virtual mic and Voise; spectrum difference (Welch, 1/6 octave) between Voicemod and raw = EQ plus APO.
3. Gain/loudness: compare integrated LUFS, RMS and peak of the three recordings with slider at 80 (0.64 gain) and 100; level difference reveals AGC/makeup.
4. Dynamics: crest factor and short-term loudness range, plus input-output level curve over stepped-level speech; attack/release from a step tone burst.
5. Noise suppression depth: noise floor (RMS) in pauses of Voicemod vs raw, vs Voise; check musical-noise artifacts; test with toggled _ReduceBackgroundNoise.
6. Gate behaviour: level and timing of attenuation at speech start/stop in quiet pauses.
7. Latency: cross-correlation of the raw KiiP track vs Voicemod and Voise tracks.
8. Bit depth/dither: check LSB noise of Voicemod output vs a 24-bit Voise path.
9. RNNoise strength: compare against stock RNNoise output on the same recording to see whether Aggressiveness is a wet/dry or post-gain.

## 16. Evidence index
1. C:\Users\lenovo\AppData\Local\VoicemodV3\logs\voicemod-desktop.log (device contexts, gains, usdk lines, topology, HW acceleration).
2. C:\Users\lenovo\AppData\Local\VoicemodV3\settings.ini (selected devices, audioRawModeEnabled, npu/gpuHWEnabled, defaultVoiceId).
3. Voicemod.exe strings (extracted with D:\Rust\mingw\bin\strings.exe) saved at C:\Users\lenovo\AppData\Local\Temp\claude\s\821451780685\scratchpad\vm\vm_ascii.txt and vm_wide.txt.
4. C:\Windows\System32\DriverStore\FileRepository\voicemodvad.inf_amd64_b1314f88d7831d1d\voicemodvad.inf and pnputil /enum-drivers.
5. Registry HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\MMDevices\Audio\Capture and Render (KiiP {c6d75677-...}, Voicemod {e95382c7-...} and {21b82389-...}, VB-Cable).
6. Get-PnpDevice / Get-PnpDeviceProperty for ROOT\MEDIA\0001, USB KiiP, VocaEffectPack (Voice Clarity).
7. Get-Process Voicemod -Module (names only), thread count and working set.
8. Directory listings of C:\Users\lenovo\AppData\Local\VoicemodV3\app\last, cache, userCache, Roaming\Voicemod, ProgramData\Voicemod (no audio DLLs other than Intel math runtimes; no model files outside encrypted cache blobs).
