# Voise signal pipeline: mic to Discord (code at HEAD 158972d)

Tags: [CONFIRMED: file:line] refers to `git show HEAD:<path>` (line numbers as in that blob). Crate sources are from D:\Rust\cargo\registry\src\*\. Registry values are under HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\MMDevices\Audio. [INFERRED: ...] is reasoning, not verified.

## 1. Summary

1. Single mono 48 kHz f32 chain on one thread ("voise-dsp"): stereo average -> input gain -> denoiser (DF3 or RNNoise, 100% wet) -> noise gate (disabled) -> 3-band EQ -> voice volume -> mixer -> tanh soft limiter -> sinc sink resampler -> VB-Cable (mono duplicated to every channel).
2. Net linear gain at the user's settings is exactly 0 dB (all sliders at 100 map to 1.0), plus the EQ mid bump (+7.2 dB peak at 1.8 kHz only). There is no makeup gain, no AGC, no compressor.
3. Quiet cause candidates: stereo average `0.5*(L+R)` (-6 dB if the KiiP fills one channel), quadratic slider curve (no boost at 100), denoiser attenuation of the speech itself, Windows "Voice Clarity" APO on the KiiP endpoint (default mode, since RAW is off).
4. Thin cause candidates: no low-shelf boost (bass slider 50 = 0 dB), only a +7.2 dB presence peak, DF3 only runs deep filtering below 4.8 kHz (ERB gains only above), RNNoise/DF3 side effects.
5. Robotic/crackly candidates: DF3 100% wet with no attenuation limit and no post-filter, hard zero-mask when local SNR < -10 dB, 7.2 dB EQ boost placed AFTER the denoiser (amplifies its artifacts), render underruns (2 ms fade-out, silence, 5 ms fade-in), clock drift between USB mic and VB-Cable corrected by a +-0.5% PI loop.
6. Noise let through: gate disabled by default and in config; DF3 has no cap but also no post-filter; the denoiser sits before a +7.2 dB presence boost.
7. Post-reboot: config `virtual_device_id` ({33e78826...}) no longer exists; Voise falls back to `detect_virtual_sink()`, which still matches "CABLE Input (VB-Audio Virtual Cable)" but also treats "CABLE In 16ch (VB-Audio Virtual Cable)" as a normal 2-ch cable (the 16-channel filter looks for "16 ch" with a space). See section 10.
8. No xrun/fallback evidence exists in voise.log: xruns are only a telemetry counter and DenoiserFallback is not logged (section 14).

## 2. Devices and formats

Voise capture device: config.toml has NO `input_device_id`, so `resolve_capture(None)` = default physical capture (not a virtual/third-party name) [CONFIRMED: voise-core/src/devices.rs:98-112,134-139; config.toml].

Registry (after reboot), decoded PROPVARIANT blobs (WAVEFORMATEXTENSIBLE starts at byte 8):

| Endpoint | Id | `{f19f064d-...},0` (Default Format, Sound panel) | `{e4870e26-...},0` |
|---|---|---|---|
| KiiP M9 capture | {c6d75677-fcb1-41a9-abdb-fa50cd1a1d2c} | 2ch 48000 Hz 16-bit PCM, mask 0x3 | 2ch 48000 Hz 32-bit float, mask 0x3 |
| CABLE Output (capture, VB) | {486ff0b3-818b-42ee-b235-a15c62021407} | 2ch 48000 24-bit PCM | 2ch 48000 32-bit float |
| CABLE Input (render, VB) | {01cfc436-c7bc-4536-a0f0-b2af6174c2f9} | 2ch 48000 24-bit PCM | 2ch 48000 32-bit float |
| CABLE In 16ch (render, VB) | {a598a640-3aea-433e-8b84-b54592d5d43c} | 2ch 48000 24-bit PCM | 2ch 48000 32-bit float |
| Voicemod Microphone | {e95382c7-c42d-4d3a-bad7-5e9ee74d0f7c} | 2ch 48000 16-bit | 2ch 48000 float |

[CONFIRMED: registry values above] The KiiP is a 16-bit USB audio device (USB\VID_0BDA&PID_4809, wdma_usb.inf) [CONFIRMED: registry Properties `{b3f8fa53...},2`, `{a8b865dd...},5`]. Shared-mode engine mix format therefore expected 48 kHz 2ch float [INFERRED: Windows shared-mode behaviour; Voise reads GetMixFormat at capture.rs:69-71 so it uses whatever the engine reports].

Before the reboot config pointed at {33e78826-...} (registry name "CABLE In 16 Ch", also 2ch 48k) while "Speakers (VB-Audio Virtual Cable)" {ab8640ea...} was also active [CONFIRMED: registry, pre-reboot scan; config.toml `virtual_device_id`]. Both ids are gone after the reboot; config.toml was not rewritten [CONFIRMED: config.toml read after reboot].

Windows effects on the KiiP endpoint: `FxProperties` contains `{9e6136e0-57ab-4949-b57a-3627be142855},100 = SWD\DRIVERENUM\{96bedf2c-...}#VocaEffectPack&1&9275f9c&0`, and that PnP object is "Voice Clarity", Manufacturer Microsoft Corporation, Class AudioProcessingObject, Status OK [CONFIRMED: registry + Get-PnpDevice]. No `Disable_SysFx` value is present on the endpoint (so enhancements are not disabled at endpoint level) [CONFIRMED: Properties value names scanned; INFERRED that absence means enabled]. An "ElevocAPO" APO device also exists in the system [CONFIRMED: Enum\SWD\DRIVERENUM name], whether it is attached to the KiiP: not seen in FxProperties.

Windows endpoint input level of the KiiP: NOT READ. A COM probe (IAudioEndpointVolume) was blocked by the permission classifier, so the level is unknown; the recorder should capture it or the user should read it from Settings > Sound.

## 3. Capture

1. Device lookup: DeviceEnumerator.get_device(id); `get_iaudioclient()`; `get_mixformat()`; format requested = 32-bit float, mix-format sample rate and channel count, default channel mask `(1<<ch)-1` = 0x3 [CONFIRMED: capture.rs:66-82; wasapi-0.28.0 waveformat.rs:244-254].
2. Mode: `StreamMode::EventsShared { autoconvert: true, buffer_duration_hns: 0 }` = shared, event-driven [CONFIRMED: capture.rs:84-87]. wasapi maps this to flags `AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | SRC_DEFAULT_QUALITY | EVENTCALLBACK`, period 0, duration 0 [CONFIRMED: wasapi-0.28.0 api.rs:1485-1503]. The engine picks the period (typically 10 ms) [INFERRED: Windows default shared period; the crate docs say "The audio engine decides the period"].
3. RAW/communications: only when `bypass_windows_fx` is true: `IAudioClient2::SetClientProperties` with `AudioCategory_Communications` + `AUDCLNT_STREAMOPTIONS_RAW`, falling back to plain shared if the initialize fails [CONFIRMED: capture.rs:89-105,245-258]. User config has `bypass_windows_fx = false` [CONFIRMED: config.toml], so no SetClientProperties call: default category, windows effects (e.g. Voice Clarity APO) are NOT bypassed [CONFIRMED for the Voise side; INFERRED that Voice Clarity applies to a default-category stream, which depends on which processing modes the APO registers; needs measurement].
4. Thread: "voise-capture", COM MTA, MMCSS task "Pro Audio" [CONFIRMED: capture.rs:53-57; windows/mod.rs:52-59]. Wait on event 200 ms; watchdog 1000 ms [CONFIRMED: capture.rs:146-152; mod.rs:24].
5. Read: GetNextPacketSize loop; the flags field is only checked for SILENT (zero fill); DATA_DISCONTINUITY / TIMESTAMP_ERROR are ignored (glitches are not detected) [CONFIRMED: capture.rs:157-211]. Samples are copied into an rtrb ring of 19200 f32 (4800*4); if the ring is full, excess samples are silently dropped [CONFIRMED: runner.rs:220; capture.rs:190-209]. Spec says 4800; code is 19200.

## 4. Channel handling and resampling

1. Downmix: stereo `0.5*(L+R)`; mono passthrough; N channels average [CONFIRMED: resampler.rs:119-132, line 124]. If the KiiP fills only one channel the result is -6.02 dB; if L and R are partially out of phase there is comb/cancellation; if identical, 0 dB [INFERRED: arithmetic; actual KiiP channel content unknown, recorder should compare L/R].
2. At 48 kHz source rate the InputResampler is a pure copy (`source_rate == INTERNAL_SAMPLE_RATE` returns before any filtering) [CONFIRMED: resampler.rs:134-137]. No drift correction on the input side; the capture side has none, all drift correction is on the render side [CONFIRMED: runner.rs:871-880].
3. Frame assembly: samples pushed into a VecDeque; 480-sample frames popped, max 8 frames per loop iteration; if the FIFO exceeds 4800 samples (480*10) it is cut to the newest 1440 (3 frames) [CONFIRMED: runner.rs:223-225,751-763]. Before that `clamp_capture_overrun` drops the oldest samples when more than 2400 frames sit in the capture ring [CONFIRMED: runner.rs:56-75,721-726].
4. Sink resampler (render side, section 10) is a 16-tap Blackman sinc, 512 phases, linear row interpolation, cutoff `0.92` at ratio 1.0 [CONFIRMED: resampler.rs:5-10,31-47,171-188]. I computed its response (script, not run in the app): 0.00 dB at 1-12 kHz, -0.08 dB at 16 kHz, about -2.2 to -2.4 dB at 20 kHz. So it is essentially transparent in the voice band and not a thinness cause [INFERRED: offline calculation of the table kernel].
5. The sink "bit-exact" bypass requires `drift_ratio` within 1e-7 of 1.0 and an untouched buffer; the PI controller output is almost never exactly 1.0, so the sinc path runs continuously in practice [CONFIRMED: resampler.rs:206-217; runner.rs:44-49; INFERRED for the continuous part].

## 5. Gain staging

Chain order [CONFIRMED: pipeline.rs:226-300]: input gain (per-sample 7 ms smoothing) -> denoiser -> noise gate -> EQ -> voice volume -> mixer (voice_virtual, mute ramp, master_virtual, SFX bus None) -> limiter.

Slider mapping: `slider_to_linear(p)`: p<=100: (p/100)^2; p>100: p/100 (max 150 -> 1.5) [CONFIRMED: dsp_params.rs:210-220]. EQ slider to dB: `(s-50)/50*12` [CONFIRMED: dsp_params.rs:146-149].

| Stage | Mapping | Value at user settings | dB |
|---|---|---|---|
| Stereo average | 0.5*(L+R) | identical L/R assumed | 0 (or -6.02 if one channel empty) |
| Input gain (mic_input=100) | (100/100)^2 | 1.0 | 0.00 |
| (for reference mic_input=80, the HEAD default) | 0.8^2 | 0.64 | -3.88 |
| Denoiser (DF3, 100% wet) | model dependent | speech attenuation unknown | unknown, measure |
| Noise gate | disabled: envelope pinned to 1.0 | 1.0 | 0.00 |
| EQ bass (50) | low shelf 120 Hz | 0 dB | 0.00 |
| EQ mid (80) | peak 1800 Hz, Q 0.9 | (80-50)/50*12 = +7.2 dB | +7.20 at 1.8 kHz only |
| EQ treble (50) | high shelf 8 kHz | 0 dB | 0.00 |
| EQ bypass | bypassed only if all three within 0.05 of 50 | active (mid=80) | n/a |
| Voice volume (100) | (100/100)^2 | 1.0 | 0.00 |
| Mixer voice_virtual (100) | (1.0)^2 | 1.0 | 0.00 |
| Mixer master_virtual (100) | (1.0)^2 | 1.0 | 0.00 |
| SFX bus | None passed, 0 | 0 | n/a |
| Limiter | linear below -3 dBFS | transparent below 0.708 | 0.00 below threshold |
| Sink resampler | unity normalised | 1.0 | 0.00 (-2.3 dB at 20 kHz) |
| Mono -> N channels duplicate | same sample in every channel | 1.0 | 0.00 |
| **Total linear (broadband)** | | | **0 dB + denoiser loss + EQ peak** |

[CONFIRMED: pipeline.rs:228,259-261; mixer.rs:150-157; eq.rs; dsp_params.rs; config.toml values]. Note the current config's mid is 80 while HEAD's `clean_mic()` default and the unit test say 79 (+6.96 dB) [CONFIRMED: dsp_params.rs:119-126,235].

Level-losing points: (1) stereo average, (2) quadratic curve means max useful gain at the slider top is unity and 100 is not a boost (Voicemod slider semantics unknown), (3) the denoiser acts as a multiplicative mask, no make-up, (4) engine_power=false skips EQ/voice volume and the denoiser entirely [CONFIRMED: pipeline.rs:246-297]. RNNoise scaling is symmetric (x32768 in, /32768 out) and loses nothing [CONFIRMED: rnnoise.rs:5,35-37,41-47]. DF3 input is clamped to [-1,1] and output clamped, no normalisation [CONFIRMED: deepfilter.rs:41,51].

## 6. Noise suppression

1. Engine selection: config `denoiser_engine = "deep_filter_net3"`, `noise_reduction_enabled = true` [CONFIRMED: config.toml]. DF3 model loads on a separate thread ("voise-df-loader") via `DfTract::default()`; until it is ready the denoiser silently uses RNNoise; once installed it switches (with a 10 ms crossfade, 480 samples) [CONFIRMED: runner.rs:345-372,501-505; deepfilter.rs:7-9; denoiser/mod.rs:54-72,157-194]. The log shows "Running with model type deepfilternet3 lookahead 2" on each start [CONFIRMED: voise.log].
2. DF3 parameters (all library defaults, nothing overridden): `RuntimeParams::default_with_ch(1)`: post_filter false (beta 0.02 unused), atten_lim_db 100 (= no attenuation limit), min_db_thresh -10, max_db_erb_thresh 30, max_db_df_thresh 20, reduce_mask MEAN [CONFIRMED: deep-filter-rt-0.2.0 src/tract.rs:117-141,178-183,232-241]. So: unlimited suppression, no post filter, no wet/dry blend in Voise (100% wet) [CONFIRMED: pipeline.rs:247-248, denoiser/mod.rs run_mode].
3. Model config: sr 48000, fft 960, hop 480, nb_erb 32, nb_df 96 (deep filtering only up to 96 bins x 50 Hz = 4.8 kHz), df_order 5, lookahead 2 [CONFIRMED: models/DeepFilterNet3/config.ini; INFERRED 4.8 kHz from 96*48000/960]. Above 4.8 kHz only the 32-band ERB gain mask is applied, so high-frequency detail (sibilance, air) is modelled coarsely.
4. Per-frame stages: lsnr < -10 dB -> zero mask on every ERB band (speech suppressed to silence-like); lsnr > 30 dB -> untouched; lsnr > 20 dB -> gains only; otherwise gains + deep filter [CONFIRMED: tract.rs:405-440,643-657]. If frame RMS < 1e-7 for more than 5 consecutive frames the output is forced to exact zeros [CONFIRMED: tract.rs:519-530]; 1e-7 mean-square = -70 dBFS RMS amplitude... i.e. a very quiet room/mic floor produces hard digital silence.
5. Delay: `delay() = fft_size - hop_size + lookahead*hop_size = 960-480+2*480 = 1440 samples = 30 ms` [CONFIRMED: tract.rs:316-318; deepfilter.rs:20]. Reset runs 4 zero frames [CONFIRMED: deepfilter.rs:61-67].
6. Overload: if DF3 averages > 7000 us per 10 ms frame over 150 frames, the engine permanently switches to RNNoise, emits DenoiserFallback, and the UI saves the new engine to config [CONFIRMED: runner.rs:11-12,781-804; voise-ui/src/state.rs:231-232]. Config currently says DF3, so no un-reverted fallback is persisted. Per-frame process time is a telemetry value only and is not logged [CONFIRMED: runner.rs:775-776; main.rs:208-211 log level INFO with deep_filter/df/tract targets limited to Error].
7. RNNoise (nnnoiseless 0.5.2): 480-sample frames, input clamped to [-1,1] then x32768, output /32768 and clamped; VAD probability ignored; algorithmic delay 480 samples [CONFIRMED: rnnoise.rs:5,35-47,60-62; nnnoiseless denoise.rs:94-115]. Inside the library: pitch comb filter, per-band gain with `g = max(g, 0.6*lastg)` smoothing (max fall about 4.4 dB per 10 ms), 22 bands [CONFIRMED: nnnoiseless denoise.rs:100-110].
8. Why fully wet DF3/RNNoise sound robotic [INFERRED, known behaviours]: spectral masking with 10 ms hops produces musical-noise and phase smearing; RNNoise's pitch comb filter adds a buzzy tonality; DF3 with a low local SNR estimate zero-masks entire bands and then reopens. Both worsen when speech level is low relative to the noise floor (low input level, see section 15).
9. The Voise denoiser sits upstream of the EQ, so the +7.2 dB peak at 1.8 kHz amplifies whatever artifacts DF3/RNNoise leave in 1.2-2.8 kHz [CONFIRMED: ordering pipeline.rs:247-250; INFERRED effect].

## 7. Gate / expander

Defaults and config: disabled, threshold -50 dB (range -80..-10), config `enabled = false` [CONFIRMED: dsp_params.rs:69-80; config.toml]. When disabled the per-sample envelope is smoothed toward 1.0 (starts at 1.0) so the stage is an identity [CONFIRMED: noise_gate.rs:49,83-90]. When enabled: hysteresis 4 dB, attack 5 ms, hold 80 ms, release 120 ms, RMS smoothing 5 ms, floor 0.0001 (-80 dB), hard-closed (closed state targets 0) rather than a ratio expander [CONFIRMED: noise_gate.rs:3-8,118-132]. No expander/downward ratio. Effect on the user's complaint: none while disabled.

## 8. EQ / tone shaping

Three RBJ biquads in series, f32, order low -> mid -> high [CONFIRMED: eq.rs:181-189]:

| Band | Type | Frequency | Q / slope | Gain | User value |
|---|---|---|---|---|---|
| Bass | low shelf | 120 Hz | slope 0.707 | (bass-50)/50*12 dB | 50 -> 0 dB |
| Mid | peaking | 1800 Hz | Q 0.9 (about 1.5 octaves wide) | (mid-50)/50*12 dB | 80 -> +7.2 dB |
| Treble | high shelf | 8000 Hz | slope 0.707 | (treble-50)/50*12 dB | 50 -> 0 dB |

[CONFIRMED: eq.rs:4-9,165-172; dsp_params.rs:146-161]. Mid=80 is a presence boost centred at 1.8 kHz with roughly 1.2-2.8 kHz affected, no low-end body and no air above 8 kHz. Whether this matches the "Clean Mic" intent: the spec says the preset mirrors Master's Voicemod Clean Mic config (Mid 79) [CONFIRMED: docs/AUDIO_ENGINE_SPEC.md:144 at HEAD], but the frequencies/Q of Voicemod's EQ are not documented here, so equality of curve with Voicemod is NOT confirmed (the "same slider values" does not imply "same filter shape/frequencies/dB per unit"). EQ filters at 48 kHz stay f32 (no oversampling); coefficients are recomputed only on slider change, states not smoothed [CONFIRMED: eq.rs:152-163].

## 9. Dynamics

1. No compressor, no AGC, no expander, no de-esser [CONFIRMED: pipeline.rs chain, no such module in crates/voise-dsp/src listing].
2. Limiter: stateless soft clip per sample. Threshold -3 dBFS (0.7079), ceiling -0.5 dBFS (0.9441), above threshold `thr + headroom*tanh(excess/headroom)` capped at the ceiling; applied to the virtual and the monitor output separately [CONFIRMED: limiter.rs:3-4,13-23,31-39; pipeline.rs:300-301].
3. Engagement frequency at normal speech: with unity gain and a mic peaking, say, -12..-6 dBFS, the limiter is inactive; with the +7.2 dB mid peak, loud vowels with energy at 1.8 kHz could rise by up to 7.2 dB and cross -3 dBFS, producing soft tanh distortion on peaks [INFERRED: depends on actual mic level; measure peak levels at the EQ output].
4. Consequence for the "not big and clear" complaint: no level normalisation means a quiet speaker stays quiet; a typical Voicemod chain may apply makeup/limiter differently (unknown here).

## 10. Output to the virtual device

1. Sink selection: configured `virtual_device_id` if it still exists, else `detect_virtual_sink()` [CONFIRMED: runner.rs:610-616]. Config id {33e78826...} is absent after the reboot [CONFIRMED: registry], so detection runs: render names containing "cable input" or "vb-audio virtual cable" are candidates; the first one whose name does not contain "16 ch" wins [CONFIRMED: devices.rs:30-51]. Current endpoints are "CABLE Input (VB-Audio Virtual Cable)" (matches "cable input") and "CABLE In 16ch (VB-Audio Virtual Cable)" (matches "vb-audio virtual cable" and is NOT treated as multichannel because "16ch" has no space). Which one is picked depends on enumeration order of `get_device_collection`, which I did not verify [CONFIRMED: names/logic; INFERRED: ordering risk]. Both endpoints report 2ch 48 kHz in the registry, so the practical effect is limited unless the 16ch endpoint actually exposes 16 channels in its mix format [INFERRED, mix format not read live].
2. Stream: shared, event-driven, `autoconvert: true`, buffer duration 0 (engine default period), requested format 32-bit float at the endpoint's mix sample rate and channel count [CONFIRMED: render.rs:60-85]. Initial buffer is filled with zeros before start [CONFIRMED: render.rs:100-110]. MMCSS Pro Audio [CONFIRMED: render.rs:51].
3. Per event: `available = buffer_size - padding` frames are written every event; the render thread pulls whatever the ring holds [CONFIRMED: render.rs:163-221]. Not primed until the ring holds 20 ms (960 frames x ch) [CONFIRMED: render.rs:142,189-192]. If ring content exceeds 150 ms for more than 1 s it is dropped down to the 20 ms target [CONFIRMED: render.rs:143,197-206].
4. Underrun: counts an xrun, fades the last frame out over 2 ms, writes silence for the rest, resets the 5 ms fade-in so the next samples ramp up [CONFIRMED: render.rs:140-141,237-254,223-231]. Each underrun is an audible dropout/crackle of up to ~7 ms ramps plus the gap.
5. Drift control: a PI controller measures ring fill in frames (target 960), kp 2.5e-6, ki 1.5e-7, integral clamp +-20000, ratio clamp 0.995-1.005, updated on every 10 ms frame and fed to the sinc resampler step `nominal_step/ratio` [CONFIRMED: runner.rs:16-54,871-887; resampler.rs:219]. Max pitch/speed deviation +-0.5% (about +-8.6 cents). Because the render thread drains whatever is available at each event, the ring typically holds only 1-2 frames; it is measured when the DSP thread pushes, so its reading oscillates between about 480 and 960 frames [INFERRED: from render.rs consumption pattern]. That makes the P term react to the 10 ms phase sawtooth rather than to true drift, producing small continuous ratio jitter (sub-0.1%) [INFERRED].
6. Format conversion: Voise writes f32. The VB-Cable endpoint device format is 24-bit PCM, engine mix is float [CONFIRMED: registry]; the Windows engine converts to the device format. No dither in Voise [CONFIRMED: no dither code in runner/render/resampler]. The mono signal is duplicated into every channel (`for _ in 0..target_channels`) [CONFIRMED: resampler.rs:226-228]. Discord gets "CABLE Output" (Voise Microphone alias) in 2ch 48 kHz 24-bit/float and applies its own processing (Krisp/echo/AGC if enabled) [INFERRED: Discord behaviour].
7. Crackle sources: render underruns (above), capture ring overflow drops (`clamp_capture_overrun`, FIFO cut to 1440 samples), watchdog rebuilds (1000 ms event timeout; whole-engine rebuild on 2 s audio stall or 5 s loop gap) and hotplug/format-change rebuilds [CONFIRMED: runner.rs:547-572; capture.rs:146-152], DF/RNNoise crossfades (10 ms linear crossfade between engines, happens on engine change only), PI ratio changes (smooth). Denoiser switch between engines is a 480-sample crossfade during which both engines run [CONFIRMED: denoiser/mod.rs:157-194].

## 11. Monitoring (Hear Myself)

Off by default; when on, a second render stream (default non-speaker, non-cable render device, or configured id) is opened with the same render code, fed by `out_monitor_480` through its own SinkResampler/PI controller [CONFIRMED: runner.rs:668-684,812-816; devices.rs:119-132]. Monitor bus = `(voice*voice_monitor + sfx*sfx_monitor)*master_monitor`, then the same limiter [CONFIRMED: mixer.rs:158; pipeline.rs:301]. Same denoiser/EQ before the split, so the monitor does not differ in tone from the virtual output; it only differs in gains (100 / 100 here) and the second device's clock/latency. It is not part of what Discord hears.

## 12. Latency budget (DF3 / RNNoise)

| Segment | DF3 | RNNoise | Basis |
|---|---|---|---|
| WASAPI capture period | ~10 ms | ~10 ms | [INFERRED: shared default period] |
| Frame assembly (480 samples) | 0-10 ms (avg ~5) | same | [CONFIRMED: frame size 480; INFERRED avg] |
| Denoiser delay | 30 ms | 10 ms | [CONFIRMED: tract.rs:316-318; rnnoise.rs:60-62] |
| DSP/EQ/limiter | <1 ms except DF3 compute (not measured) | <1 ms | [INFERRED] |
| Render ring | ~10-20 ms (target 20 ms before start, steady 10-20) | same | [CONFIRMED: render.rs:142; INFERRED steady state] |
| WASAPI render engine + device buffer | ~10-20 ms | same | [INFERRED] |
| VB-Cable internal + Discord capture | ~10+ ms | same | [INFERRED] |
| Total | roughly 75-110 ms | roughly 55-90 ms | [INFERRED] |

The in-app telemetry reports `algorithmic latency + 15 ms` only [CONFIRMED: runner.rs:777-779]. The spec table (45-55 ms DF3) is smaller than my estimate because it assumes a 10-15 ms ring and no render engine buffer [CONFIRMED: docs/AUDIO_ENGINE_SPEC.md:174-181].

## 13. Threads, CPU, RAM

Threads: "voise-capture" (WASAPI), "voise-render" x1 or x2 (virtual, monitor), "voise-dsp" (everything between rings; MMCSS Pro Audio), "voise-df-loader", "voise-dropper", hotplug watcher, session watcher, hotkey listener, UI (eframe) [CONFIRMED: capture.rs:54; render.rs:48; runner.rs:350,375,383; windows/hotplug.rs and sessions.rs by name only]. The DSP loop does `thread::sleep(2 ms)` when idle and `yield_now` on backlog [CONFIRMED: runner.rs:825-829]. DF3 inference runs tract on the DSP thread itself, one frame per 10 ms; there is no per-frame worker pool.

CPU: DF3 cost on the Ryzen 3 5300U (4C/8T, 15 W) is not measured here. Fallback to RNNoise triggers at >7 ms average per frame [CONFIRMED: runner.rs:11]. Release profile opt-level 3, thin LTO; dev profile builds dependencies at opt-level 2 [CONFIRMED: Cargo.toml profile sections]. If the user runs a debug build, Voise's own crates are opt-level 0 (only dependencies are optimized) [INFERRED]. RAM: working set is exposed by telemetry (`memory::working_set_mb`) but not logged [CONFIRMED: main.rs:371]. DF3 model weights embedded (enc/erb_dec/df_dec onnx) [CONFIRMED: deep-filter-rt models dir].

## 14. Anything else that affects sound

1. Windows "Voice Clarity" APO is attached to the KiiP capture endpoint and RAW mode is off, so Voise may receive an already noise-suppressed/AGC'd stream, then run DF3 on top = double suppression (a classic robotic cause) [CONFIRMED: attachment; INFERRED: it is active for Voise's default-category stream]. Voicemod may use RAW/communications settings, unknown. Recorder item: capture the KiiP raw (RAW mode) versus the 48 kHz pipeline input.
2. Logging blind spots: log level INFO; xruns are only a telemetry counter, DenoiserFallback and RawModeFallbackNotice are UI events not written to the file; DF crate logs (including "Possible clipping") are suppressed below Error [CONFIRMED: main.rs:208-226; runner.rs:238; render.rs:238]. The log (63 lines, last entry "18:59:08 starting Voise") has no errors, warnings or device errors [CONFIRMED: voise.log]. Timestamps have no date.
3. The log entry "virtual mic renamed" (18:55:31) shows the cable capture endpoint was renamed to "Voise Microphone" by the app; after the reboot the capture endpoint is again "CABLE Output" [CONFIRMED: voise.log; registry]. Discord must be set to the VB-Cable capture endpoint, and Voise refuses to capture from it (loopback guard) [CONFIRMED: runner.rs:77-86].
4. Stale config: `virtual_device_id` points to a nonexistent id, so Voise relies on fallback detection and may rebuild each hotplug event [CONFIRMED: runner.rs:610-616].
5. Mute ramp 5 ms, parameter smoothing 7 ms; no effect on tone.
6. Mic bit depth: the KiiP delivers 16-bit; with low input level the quantisation noise is relatively larger before any gain; Voise cannot add resolution [INFERRED].
7. HEAD default `mic_input` is 80 (-3.88 dB) but the config uses 100 [CONFIRMED: dsp_params.rs:185; config.toml].

## 15. Suspected causes of each complaint

Measurement key: R0 = raw KiiP, R1 = 48 kHz pipeline input (post downmix), R2 = Voise final output, R3 = Voicemod virtual-mic output.

**Quieter**
1. Stereo average halving (if one KiiP channel is weak or out of phase). Evidence: resampler.rs:124. Confidence: medium (depends on L/R content). Confirm: compare RMS of L, R and (L+R)/2 in R0; R1 RMS vs R0.
2. No makeup gain after denoiser; DF3/RNNoise remove speech energy (mask < 1). Evidence: pipeline chain, tract.rs masks. Confidence: medium-high. Confirm: RMS(R2) vs RMS(R1) on a speech segment; compare with Voicemod RMS(R3)/R0.
3. Quadratic slider: mic_input 100 = 0 dB, so Voise cannot add gain while Voicemod might boost. Confidence: medium. Confirm: R3 vs R0 level difference (if Voicemod outputs > R0 it applies gain).
4. Windows Voice Clarity AGC/suppression in the Voise capture path reducing level. Confidence: low-medium. Confirm: R0 captured in RAW vs shared.

**Thinner / different tone**
1. No body: bass 0 dB and only a presence peak, so relative low-mid energy is lower than a chain that adds warmth. Confidence: medium. Confirm: spectrum difference R2 vs R3 (expect Voicemod having more 100-300 Hz or less 1.8 kHz relative).
2. DF3 deep filtering covers only below 4.8 kHz and ERB masks above (coarse), plus mask pumping; RNNoise band-gain flattening. Confidence: medium. Confirm: long-term spectrum R2 vs R1 above 4 kHz; modulation spectrum.
3. Possible double processing by Voice Clarity. Confidence: low-medium. Confirm: spectrum of R1 vs RAW R0.
4. Different EQ frequencies/Q than Voicemod's mid slider. Confidence: low-medium (unknown). Confirm: transfer function estimate R3/R0 (log-spectral ratio on speech or noise).

**Robotic / crackly**
1. DF3 100% wet, no attenuation limit, no post filter, zero-mask at lsnr < -10 dB and hard zeros after 5 quiet frames. Confidence: high that DF3 contributes to a robotic timbre; medium that it is the main one. Confirm: spectrogram R2 vs R1 (look for harmonic smearing, band dropouts at ~10 ms periodicity); A/B with noise_reduction off.
2. +7.2 dB EQ after the denoiser amplifies artifacts. Confidence: medium. Confirm: R2 with mid=50.
3. Render underruns: 2 ms fade, silence gap, 5 ms fade-in; capture/PI jitter. Confidence: medium (no xrun log available). Confirm: look in R2 for sample runs of exact zeros and 2-7 ms amplitude dips; add xrun counter to the recorder; measure DF3 per-frame time (telemetry process time) against 10 ms.
4. Capture drops: ring/FIFO overrun trimming (runner.rs:56-75,751-755) and ignored discontinuity flags. Confidence: low-medium. Confirm: compare R0 vs R1 sample continuity.
5. Limiter soft clipping on EQ-boosted peaks. Confidence: low. Confirm: peak histogram of R2 above -3 dBFS.
6. Stale `virtual_device_id` and ambiguous sink fallback causing rebuilds. Confidence: low for sound quality, medium for intermittent glitches. Confirm: voise.log is silent here; add device-rebuild counters.

**Noise gets through**
1. Gate disabled (config) and no expander. Confidence: high. Confirm: noise floor RMS in silence R2 vs R3.
2. DF3 lacks the aggressive broadband attenuation of Voicemod's chain? Unknown (Voicemod internals not in this report). Confidence: low. Confirm: R2 vs R3 noise floor and residual spectrum.
3. Residual noise boosted around 1.8 kHz by the +7.2 dB peak. Confidence: medium. Confirm: noise spectrum R2 with mid 50 vs 80.
4. Low input level makes DF3's local SNR estimate worse so it keeps more noise or flutters. Confidence: low-medium. Confirm: R1 level vs a +10 dB louder test.

**Less "big and clear"**
Combination of: no body shelf, presence-only EQ, no compressor/makeup/limiter-driven density, denoiser thinning, possible double processing, and lower loudness. Confidence: medium. Confirm: loudness (LUFS/RMS) and crest factor R2 vs R3; spectral balance 100-300 Hz and 2-5 kHz.

## 16. Evidence index

| Item | Location |
|---|---|
| Capture setup | crates/voise-audio/src/windows/capture.rs:41-258 |
| Render setup, underrun handling | crates/voise-audio/src/windows/render.rs:35-286 |
| MMCSS/COM | crates/voise-audio/src/windows/mod.rs:24-68 |
| Engine loop, constants, PI controller, fallback | crates/voise-audio/src/runner.rs:11-54,220-230,719-829,871-899 |
| Downmix, resampler | crates/voise-dsp/src/resampler.rs:5-47,109-152,171-237 |
| Pipeline order | crates/voise-dsp/src/pipeline.rs:209-306 |
| Gain mapping, EQ mapping, defaults | crates/voise-core/src/dsp_params.rs:62-221 |
| EQ filters | crates/voise-dsp/src/eq.rs:4-9,43-94,165-189 |
| Limiter | crates/voise-dsp/src/limiter.rs:3-39 |
| Mixer | crates/voise-dsp/src/mixer.rs:135-160 |
| Noise gate | crates/voise-dsp/src/noise_gate.rs:3-8,71-134 |
| Denoiser switching | crates/voise-dsp/src/denoiser/mod.rs:54-194 |
| DF3 wrapper | crates/voise-dsp/src/denoiser/deepfilter.rs:7-72 |
| RNNoise wrapper | crates/voise-dsp/src/denoiser/rnnoise.rs:5-63 |
| Device selection | crates/voise-core/src/devices.rs:30-139 |
| Spec docs | docs/AUDIO_ENGINE_SPEC.md (HEAD) lines 9-183 |
| DF defaults, delay, stages | deep-filter-rt-0.2.0/src/tract.rs:117-141,232-241,316-318,519-530,643-657; models/DeepFilterNet3/config.ini |
| RNNoise internals | nnnoiseless-0.5.2/src/denoise.rs:94-115 |
| WASAPI flags | wasapi-0.28.0/src/api.rs:1485-1503; waveformat.rs:244-254 |
| Config | C:\Users\lenovo\AppData\Roaming\pambudi\Voise\config\config.toml |
| Log | C:\Users\lenovo\AppData\Local\pambudi\Voise\data\logs\voise.log |
| Registry formats and APO | HKLM\...\MMDevices\Audio\Capture\{c6d75677-fcb1-41a9-abdb-fa50cd1a1d2c} (Properties `{f19f064d-...},0`, `{e4870e26-...},0`, FxProperties `{9e6136e0-...},100`); Render\{01cfc436-...}, {a598a640-...}; Capture\{486ff0b3-...} |
| Voice Clarity APO | Get-PnpDevice VocaEffectPack: "Voice Clarity", Microsoft Corporation, AudioProcessingObject, Status OK |
| Not done | Windows endpoint input level (COM probe denied); live GetMixFormat of the new endpoints; DF3 per-frame CPU time on the 5300U; Voicemod internals |
