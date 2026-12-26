<p align="center"><img src="public/touch.png" alt="" width="85"></p>
<h1 align="center">Defri</h1>
<p align="center">A voice assistant for Windows that stays at the top of your screen.</p>
<p align="center"><img src="docs/home.png" alt="Defri at rest"><br><img src="docs/listening.png" alt="The listening indicator and waveform"></p>

## Install

Download **Defri Windows** from a successful [Desktop build](https://github.com/NittinChughani/Defri/actions/workflows/desktop.yml), extract the ZIP and run the x64 setup program. These development builds are unsigned. GitHub requires sign-in for workflow downloads. The installer bundles the local speech, language and vision models. It can install the Microsoft WebView2 runtime if missing, which may need a network connection. No model manager, keys or account are needed to use Defri.

## First launch

Review the microphone, window access and spoken reply choices. Open the settings icon to configure recognition, shortcuts, permissions, appearance and motion before starting. **Allow** tests the microphone and immediately releases it. You can also continue with keyboard only. Later launches open the bar directly.

| Control | What it does |
| --- | --- |
| Waveform or Ctrl + Shift + Space | Start a voice turn. Pause to finish or press again. Hold mode listens until the shortcut is released. |
| Defri icon | Open examples, recent activity, Guide only or a hands-free session. |
| Monitor | Choose a window. Press again to disconnect. |
| Keyboard | Type or correct one request. |
| Settings | Change preferences, disable the microphone or quit. |
| Esc in Defri or Ctrl + Shift + F12 globally | Stop listening, speaking, processing and monitoring. Already sent actions cannot be undone. |

Try saying “Open Calculator”, “Take a note Call home tomorrow” or “How do I take a screenshot?” Review each proposed action before approving it. Use **Correct** to replace a proposal by voice. **Guide only** gives answers without executing actions. The assistant can make mistakes. Read the preview, especially for clicks and links.

Speech input supports English, Urdu and automatic detection. Accuracy varies with accents, background noise and hardware. Spoken output uses the default Windows voice. The bar shows partial captions for longer requests and stops at a pause or after 28 seconds. Hands-free listens again after an answer. Silence, an action review, an error or stopping the session ends the loop.

## Window guidance

With window access enabled, choose a supported visible Notepad, Calculator, Chrome, Edge or Firefox window. The default attachment includes accessible control names for one request. **Include a snapshot** allows a client-area image and available Windows OCR. Select a half-window crop to restrict the image and OCR input. Cropped requests omit the separate control list. Avoid sharing private information. Protected or accelerated windows may return incomplete images. Keep the target visible and reselect it if its title changes.

- **Inspect window** lists visible controls. **Highlight Back** marks a named control for a few seconds without clicking. **Click Back** invokes a matching, uncovered control after approval.
- **Watch for changes** samples a reduced copy of the selected client area every two seconds for up to 90 seconds. The monitor icon shows detected changes. Monitoring keeps the selection available for follow-ups. A new question requests fresh context. The model does not run on every frame.
- **Type Hello** targets an empty Notepad editor. **Note Intro.txt: Hello** creates and verifies a new file in a chosen folder before asking Notepad to open it. Existing files are preserved.

## Local processing

Defri pipes audio in memory to a bundled recognizer. Free-form requests launch a local inference process with a temporary authenticated loopback connection. Helpers terminate after the request or cancellation. Quick commands skip language model loading. Defri stores preferences locally and keeps up to 25 results in memory. It does not save audio or snapshots. Websites and external apps can use the network.

## Development

Windows x64 builds use a recent Python 3, Node 24, stable Rust MSVC, Visual Studio C++ build tools, Windows SDK and WebView2. Run `npm ci` and `python scripts/runtime.py` from the repository root. The script fetches pinned assets, verifies SHA-256 digests and stages app-local dependencies. Use `npm run tauri -- dev --config src-tauri/production.json` for development. Package with `npm run tauri -- build --bundles nsis --config src-tauri/production.json`.

The browser preview from `npm run dev` has no desktop access. Use `npm run build` for type checking, `npx playwright install chromium` and `npm test` for browser tests, and `cargo test --locked --manifest-path src-tauri/Cargo.toml` for Rust tests. The Windows workflow adds generated speech, live local model requests, installation checks and Windows UI Automation.

[MIT license](LICENSE) · [Runtime and model notices](docs/Runtime.txt) · [Inter](docs/Inter-LICENSE.txt)
