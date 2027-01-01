<p align="center"><img src="public/touch.png" alt="" width="85"></p>
<h1 align="center">Defri</h1>
<p align="center">A Voice assistant for Windows that stays at the top of your screen.</p>
<p align="center"><img src="docs/home.png" alt="Defri at rest"><br><img src="docs/listening.png" alt="The listening indicator and waveform"></p>

## Current version · 0.8.0

Every spoken command now gets a complete reading from the bundled multilingual speech model. English live captions remain provisional. A conflicting action or lost negation stops the request, and uncertain readings need review. The selected input stays fixed during capture.

**Settings → Voice → Calibrate** runs a private microphone test. Stay quiet for one second, then speak when prompted. Compare the transcript with what you said. The test cannot run commands. It keeps only the noise level for that input and processing choice in memory after a usable test. Closing the test clears its transcript.

The bar now shows **Listening** once it receives audio. Wait for that signal before speaking. For longer pauses, enable **Hold shortcut to talk**. Releasing the shortcut collects the last audio samples before recognition begins.

### Desktop controls

Defri checks the window, display and named controls again when a review is approved. It checks supported destinations and editor contents after dispatch. An eye on the receipt means that the result needs checking. The bar keeps the result under **Activity**.

| Request | Expected behavior |
| --- | --- |
| Open YouTube | Open the site directly. With Window access, look for the exact address in a supported foreground browser. |
| Open Notepad and type Hello | Open the editor, check the window and ask for a separate text review. Only an empty, focused editor can receive the text. |
| Move the pointer to Back | Review a visible, uniquely named control before moving the pointer. |
| Drag Home to Favorites | Review a drag between two unique controls in the same visible window. A changed or covered target can stop the gesture. |
| Press Shift Tab | Move keyboard focus back one field after review. |
| Hold Shift for 300 ms | Release the key automatically, including when interrupted. |
| Wait 1 second | Wait while checking for changes to focus, display or user input. |

**Preview only** in Settings → Access → Individual permissions shows a proposed action without creating an executable approval. Disable **Instant actions** to review routine commands. Direct controls still require Window access. Physical gestures always need review. The Input permission for pointer gestures and navigation keys shares the Click control switch. No free-form scripts or coordinates can be suggested by a model.

**Queue** saves an editable request in Activity. **Pause** stops the current turn and saves a progress note. Choose the entry to edit the remaining work before resubmitting. Nothing auto-resumes. Up to 12 queued or paused requests are stored in memory separately from the last 25 results. Clear either list in Activity. Stop and Escape do not undo actions already sent.

**Microphone options** in Settings → Voice lets you choose the recording device and request or disable voice processing. If live captions fail, the complete recording still reaches the local recognizer. A recovered English action requires review. The 28-second recording limit ends the turn without dispatching truncated words.

<details>
<summary>Previous updates</summary>

- **0.7** added target checks, interruptible pointer controls, verified editor input, role-specific permissions, a task queue and model integrity checks.
- **0.6** added Windows folders, browser searches, worker deadlines, local timing summaries and a fallback speech process.
- **0.5** added direct launches, focus recovery and checks for conflicting speech readings.

</details>

## Install

Download **Defri Windows** from a successful [Desktop build](https://github.com/NittinChughani/Defri/actions/workflows/desktop.yml), extract the ZIP and run the x64 setup program. These development builds are unsigned. GitHub requires sign-in for workflow downloads. The full installer includes English streaming, multilingual speech, local planning and vision. Setup reuses the Microsoft WebView2 Runtime on your PC. If it is missing, setup needs internet access to download and run Microsoft’s bootstrapper silently. The WebView2 Runtime is separate from the bundled AI models. No model manager, keys or account are needed to use Defri.

## First launch

Review the microphone, window access and spoken reply choices. Open the settings icon to configure recognition, shortcuts, permissions, appearance and motion before starting. **Allow** tests the microphone and immediately releases it. You can also continue with keyboard only. Later launches open the bar directly. If you upgraded from 0.2, enable **Settings → Access → Window access** again. The new permission allows commands on the active app. Screenshots still require an explicit window selection.

## Control the active app

Enable **Window access**, switch to the app you want to control and press **Ctrl + Shift + Space**. Say “Minimize the window” and pause. Defri checks the target and shows the result briefly in the bar. To review every action first, disable **Instant actions**. Defri remembers the external window when its bar gets focus. If Windows supplies no previous window and Defri has focus, it checks the frontmost eligible window behind the bar. You can also name a supported app directly. If **Guide only** is on, say “turn off guide mode” and repeat the request. Changing modes never grants a permission.

| Say | Behavior |
| --- | --- |
| “Open Recycle Bin”, “Show me Downloads”, “Open Bluetooth settings” | Open a Windows destination directly. No foreground app is required. Defri cannot empty the bin. |
| “Search YouTube in the search bar” | Search Google for YouTube in the default browser. |
| “Search YouTube for computer architecture in Brave” | Open YouTube results directly in Brave. Google and GitHub searches also work. |
| “Click the search bar”, “Type Defri”, “Press Enter” | Focus a uniquely labelled search field in a supported browser. Review text entry into a blank field and submission separately. Use “focus the address bar” for the browser toolbar. |
| “Open Downloads and then open Calculator” | Review up to four independent known destinations together. |
| “Open Instagram in Brave” | Start Brave with the Instagram homepage, even if no window is active. |
| “Minimize Brave” | Target the frontmost matching Brave window. |
| “Minimize the window”, “Maximize this window” | Change and verify the window state. |
| “Restore the window” | Restore the last window minimized by Defri if still minimized, otherwise restore the active window. |
| “Snap left”, “Snap right”, “Center the window” | Position the window in the current monitor’s work area. |
| “Scroll down”, “Scroll up” | Send a wheel request to the visible center of the window. Some apps handle scrolling differently. |
| “Switch to Chrome” | Activate an existing Chrome, Brave, Firefox, Edge, Notepad or Calculator window by name. If several match, the topmost one wins. If none are open, launch the app with launch permission. |
| “New tab”, “Next tab”, “Previous tab” | Send a shortcut to Chrome, Brave, Edge or Firefox. |
| “Go back”, “Go forward”, “Close the window” | Review the destination before continuing. |
| “Make this window smaller”, “Put it on the left and scroll down” | Resize or run a short sequence in one window. |
| “A little more” | Repeat a scroll in the same window within 20 seconds. |
| “Open Chrome and search for weather in Islamabad” | Send a search to Google in Chrome. Searches use the network. |
| “Zoom in”, “Scroll to the bottom”, “Reopen the last tab” | Use browser shortcuts. Reopening a tab requires review. |

An explicitly attached window takes priority. Defri skips its own window, checks the app and title and stops if the target changes. By default the pointer glides to verified standard title buttons, scroll targets and named controls. Custom title bars use native window commands directly. Change pointer speed in **Settings → Display**. Move the mouse or press a key during pointer travel or foreground action planning to take over.

Say “scroll down in the background” or “in the background click Back” for one request without moving the pointer. Background operation supports minimizing windows, restoring minimized windows, visible scroll areas, positioning normal windows and invoking accessible controls in an attached window. An app may react by focusing itself. Defri rejects unsupported background actions instead of switching to foreground control.

| Control | What it does |
| --- | --- |
| Waveform or Ctrl + Shift + Space | Start a voice turn. Pause to finish or press again. Hold mode listens until the shortcut is released. |
| Defri icon | Open examples, recent activity, Guide only or a hands-free session. |
| Monitor | Choose a window. Press again to disconnect. |
| Keyboard | Type or correct one request. |
| Settings | Change preferences, disable the microphone or quit. |
| Esc during a task or Ctrl + Shift + F12 globally | Stop listening, speaking, processing and monitoring. Already sent actions cannot be undone. |

Direct launches, familiar homepages, Google, GitHub and YouTube searches, search field focus, inspection, highlighting and reversible window controls run immediately when permitted. Other addresses, multi-app launches, clicks, typing, file creation and proposed model actions require review. Unsupported launch requests stop before the window planner. Defri looks in standard installation folders for browsers, VS Code, Word, Excel, PowerPoint and Spotify. For other programs, Defri looks for one exact Start menu shortcut name pointing to an executable inside a standard Programs directory. It ignores shortcuts with arguments and never sends speech to a shell. Custom locations and some Store versions may be unavailable. A successful launch indicates dispatch, not that a website loaded. **Correct** replaces a proposal by voice. Common commands skip the model. Other instructions can use the local planner to propose a sequence of up to four window actions or a single named control from the attached window. The planner can only choose from a numbered list. It cannot supply commands, executable names, URLs, text to type or click coordinates. Check the proposal before approving. A small offline model can misinterpret a request.

For “click View then click Zoom”, approve the first click. Defri reads the controls again and looks for a unique, enabled Zoom control before offering the next review. Each click has its own approval. A new window, changed title, ambiguous match or missing control stops the sequence. Defri cannot roll back earlier steps. Browser keystrokes, scrolling and control invocation confirm dispatch, not the resulting page content.

## Speech and downloads

**Settings → Display → Local performance** shows local stage timings and attempt counts for capture, live captions, model verification, audio transfer and final recognition. These measurements contain no recordings or transcripts. Timing depends on your processor and available memory.

The full build includes a private Python runtime, faster-whisper, and a quantized Whisper large-v3-turbo model. No separate Python or model installation is required. The CPU worker starts loading while you speak on systems with at least 1.5 GiB available. Defri keeps one worker ready for 90 seconds after use. Cancelling a running decode discards the worker and its response. A timeout cannot fall back to running a partial caption.

English streams provisional captions in 128 ms blocks. Automatic finish normally waits for about 640 ms of quiet, or about 1.15 seconds after an incomplete phrase. The limit is 28 seconds. Urdu and Automatic use a full recording. Hands-free mode listens again after an answer or verified instant action. Silence, review, errors or cancellation end the loop.

| Included model | Approximate size | Use |
| --- | ---: | --- |
| Multilingual speech | 782 MiB | Final reading for English, Urdu and Automatic. Most desktop commands use English phrasing. |
| Guidance | 508 MiB | Plan actions and answer questions locally. |
| Vision | 196 MiB | Add selected images to Guidance. |

The build fetches the three models over HTTPS and verifies pinned SHA-256 digests. The desktop verifies the model files again, keeps a read-only Windows handle that prevents in-place changes during use, and rejects corrupt or incomplete files. Quit Defri before updating the installation. They add about 1,485 MiB before compression. Compact builds can add these models from Settings → Downloads. No recordings, prompts or images are sent to the model host. Windows provides the voice for spoken replies.

## Window guidance

With window access enabled, choose a supported visible Notepad, Calculator, Chrome, Brave, Edge or Firefox window. The default attachment includes accessible control names for one request. **Include a snapshot** allows a client-area image and available Windows OCR. Select a half-window crop to restrict the image and OCR input. Cropped requests omit the separate control list. Avoid sharing private information. Protected or accelerated windows may return incomplete images. Keep the target visible and reselect it if its title changes.

- **Inspect window** lists visible controls. **Highlight Back** marks a named control for a few seconds without clicking. **Click Back** uses a physical click after checking the control under the pointer. Explicit background requests use an accessibility invocation when supported. When a description does not match a label in an attached window, Defri can use the model to suggest an available label for the requested click or highlight. Check the proposed label before approving.
- **Watch for changes** samples a reduced copy of the selected client area twice per second for up to 90 seconds. The monitor icon shows detected changes. Monitoring keeps the selection available for follow-ups. A new question requests fresh context. The model does not run on every frame.
- **Type Hello** targets an empty Notepad editor. **Note Intro.txt: Hello** creates and verifies a new file in a chosen folder without opening a separate app. Existing files are preserved.

## Local processing

Defri keeps the English speech model in memory and resets recognition between turns. Free-form requests launch a local inference process with a temporary authenticated loopback connection. The planner stays warm for up to 90 seconds after a reply. Cancelling during inference terminates the running helper. Quick commands skip language model loading. Defri stores preferences locally and keeps up to 25 results in memory. It does not save audio or snapshots. Websites and external apps can use the network.

## Verification and limits

See [desktop checks](docs/Verification.md) and [runtime notices](docs/Runtime.txt). Defri uses bounded tasks on Windows x64. It cannot operate every application, prove a remote website accepted a form or automatically dismiss an unexpected dialog. An observed browser address confirms navigation, not page contents. Manual typing into arbitrary fields, cross-window drags and unrestricted model-directed input are unavailable.

## Development

Windows x64 builds use a recent Python 3, Node 24, stable Rust MSVC, Visual Studio C++ build tools, Windows SDK and WebView2. Run `npm ci` and `python scripts/runtime.py` from the repository root. The script fetches pinned assets, verifies SHA-256 digests and stages app-local dependencies. Use `npm run tauri -- dev --config src-tauri/production.json` for development. Package with `npm run tauri -- build --bundles nsis --config src-tauri/production.json`. For a smaller distribution that downloads the speech weights before first voice use use `src-tauri/compact.json` instead. The Windows workflow packages all models and tests the installed speech worker with generated audio and a disposable window.

The browser preview from `npm run dev` has no desktop access. Use `npm run build` for type checking, `npx playwright install chromium` and `npm test` for browser tests, and `cargo test --locked --manifest-path src-tauri/Cargo.toml` for Rust tests. The Windows workflow adds generated speech, live local model requests, installation checks and Windows UI Automation.

[MIT license](LICENSE) · [Runtime and model notices](docs/Runtime.txt) · [Inter](docs/Inter-LICENSE.txt)
