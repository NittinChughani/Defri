# Desktop verification

The baseline is Defri 0.6 at `3904da69f7f45b04485f8e309ccb82916cb2380d`. Run the original Desktop jobs before enabling the new controller. Compare identical synthetic inputs and distinguish end of audio, routing and observed completion.

## Release criteria

* Zero actions from an incomplete turn, stopped task, expired approval or changed reviewed target.
* Every held input has a matching release on success, cancellation and error. A task cannot silently resume.
* A successful process launch or posted input alone is insufficient evidence of task completion.
* Never use a private recording or screenshot in CI. The synthetic tests measure only the listed phrases. For microphone trials, use the local review mode with consent, then clear session history.

## Baseline and evidence

[Baseline run](https://github.com/NittinChughani/Defri/actions/runs/52829326600) used the same app and tests as the pinned commit. There were 39 native tests and 19 interface tests. Final routing on the Windows runner took 9.2 ms for Calculator, 35.8 ms for minimize, 31.8 ms for Recycle Bin and 27.3 ms for the YouTube search. Secondary speech took 2,392 ms for Calculator and 2,326 ms for Instagram. These are different utterances and do not establish a warm-start speedup. They exclude microphone and endpoint latency.

Use the Windows installation job log for current synthetic timings. The browser tests use fake media and a mocked bridge. The Windows job exercises the real bundled runtimes and an isolated editor. On the hosted runner an additional drag test presses the left mouse button on a disposable window, interrupts a real glide, then checks that Windows and the internal input registry both report the button released. It must never write into an existing user document. A failed focus check, changed target, unsupported control or uncertain outcome stops dependent actions.

## Speech checks in 0.8

The previous live caption timings measure only English caption processing. The new Windows test also times a separate complete recording through the same offline worker used by the bar. It checks a first Calculator turn, then Instagram in Brave, YouTube, minimize, maximize, Recycle Bin, a search, a negative instruction and silence. The installer test loads the installed worker and model. Only generated audio is used.

## Local microphone evaluation

1. In Settings → Voice choose Calibrate and compare the displayed words with your recording. No command can run in this test. Turn on Preview only. Pick the microphone and processing preference in Voice. Close competing assistants for a reference run. Do not include private content.
2. Try “Open YouTube”, “Open Calculator”, “Open Instagram in Brave”, “Open Recycle Bin”, “Search YouTube for computer architecture”, “Minimize the window”, “Do not close this window”, a paused sentence and silence. Repeat cold and warm, with different speakers only with consent. Compare the displayed words and proposed action separately.
3. Compare matched trials with processing off, with background noise and with another microphone. For a multilingual comparison repeat in Automatic mode. Review Local performance under Display. Clear measurements between groups. Keep only aggregate counts and timings. Defri does not provide a saved audio corpus.
4. Report exact command matches divided by total spoken commands, substitutions plus insertions plus deletions divided by reference words, truncated commands, timeouts, wrong actions and unverified outcomes separately. For each device aim for at least 95 correct intents in 100 clear trials, no unsafe actions, under 1% clipped turns, p95 finalization under 500 ms and p95 interruption under 150 ms. These are targets, not measured guarantees.
5. For physical display trials, use disposable controls on two displays at 100% and 150%, including a negative monitor origin. Move or cover the control during review. Interrupt a drag, wait and typing separately. Check the target, text and key states before proceeding. The automated geometry checks do not substitute for this hardware test.

## Offline components

The English model is [Vosk small English US 0.15](https://alphacephei.com/vosk/models) under Apache 2.0. The multilingual pack is a [CTranslate2 conversion](https://huggingface.co/mukowaty/faster-whisper-int8) of [Whisper large-v3-turbo](https://huggingface.co/openai/whisper-large-v3-turbo) under MIT. The [guidance model and projection weights](https://huggingface.co/unsloth/Qwen3.5-0.8B-GGUF) are listed under Apache 2.0. The local [speech](https://github.com/SYSTRAN/faster-whisper) and [inference](https://github.com/ggml-org/llama.cpp) runtimes use MIT licenses. See the bundled notices for redistributable components. Pinned hashes and source revisions are in the build script and manifest. No GPU or paid service is required. The full installer includes the runtime files. WebView2 installation, optional repairs and website navigation can require a network connection.
