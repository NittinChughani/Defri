<p align="center"><img src="public/touch.png" width="96" alt=""></p>
<h1 align="center">Defri</h1>
<p align="center">A desktop assistant for Windows. Ask for guidance or review a task before it runs.</p>

![Defri in dark mode with quick commands and the window attachment control](docs/home.png)

## Try the Windows build

Open the latest successful [Desktop workflow](https://github.com/NittinChughani/Defri/actions/workflows/desktop.yml) for the main branch. Sign in to GitHub, download **Defri Windows** under Artifacts, and extract it. Use the setup executable under `bundle/nsis` or launch `defri.exe` on a PC with the Microsoft Edge WebView2 runtime. These are unsigned development builds for Windows x64.

Start with **Create a note**. Replace the sample sentence, press Enter and check the filename and text. Choose a folder to create a new UTF-8 file. Defri reads it back to verify the contents and asks Notepad to open it. Existing files are left alone.

## What works without a model

In **Control**, use any of the following commands. You can edit each example before sending. Defri reviews one action at a time.

| Example | What happens after approval |
| --- | --- |
| `Open Calculator` | Starts Calculator. You can also open Notepad or Settings. |
| `Open https://example.org` | Asks your default browser to open an HTTPS address. |
| `Note Intro.txt: Hello from Defri` | Asks for a folder, creates the file and verifies its contents. |
| `Inspect window` | Lists visible control names exposed through Windows UI Automation. |
| `Click Back` | Invokes a single matching control in the attached window. |
| `Type Hello` | Enters text into a blank, focused Notepad editor and checks the result. |

For the last three tasks, choose **Attach window** first. Supported targets are Notepad, Calculator, Edge, Firefox and Chrome. Availability depends on the Windows version and the controls exposed by the application. Restore minimized windows before attaching. Inspect a window to find button names, then attach it again to request a click. A click can submit data or change settings, so check the window and label carefully.

## Local guidance

1. Install [Ollama for Windows](https://ollama.com/download/windows) separately. Download a local model in Ollama and leave it running. Choose a vision model for snapshots.
2. Open **Models** in Defri and choose **Refresh**. Check available memory and select an installed model.
3. Choose **Guide** to ask a question. Choose **Control** to request a supported action in natural language. Review all proposed text, links and controls before approving.

Defri sends model requests to `127.0.0.1:11434`, with proxies and redirects disabled. It filters out models marked as remote or cloud. Only use a trusted local service. The service has its own processing and retention settings. Website visits and actions in other applications can use the network.

## Privacy and shortcuts

- Window access is opt-in per task. A model request with a window attached includes visible control labels. **Include a snapshot** also sends one image of that window's client area. Review the whole window for sensitive details first. Some protected or accelerated windows may return blank images.
- Defri stores preferences on this device. The last 25 results stay in memory until you clear Sessions or exit. Defri does not save screen images to disk. Files you create remain in the chosen folder.
- **Ctrl + Shift + Space** brings up the floating window. **Ctrl + Shift + F12** stops pending work. Check **Settings → Keyboard shortcuts** if another app already uses either shortcut.
- **Enter** submits, **Shift + Enter** inserts a new line and **Esc** cancels a pending action inside Defri. Stopping cannot undo an action already sent. Check the destination before retrying interrupted input.

## Development

Phase 1 targets Windows x64. The desktop host uses Rust, Tauri 2, Windows UI Automation and Win32. The interface uses React, TypeScript and Vite. Voice, continuous screen guidance, multi-step workflows and macOS support are outside this build.

For a native build, install Node.js 24, stable Rust with the MSVC toolchain, Visual Studio C++ build tools, Windows SDK and WebView2. From the repository root, install dependencies with `npm ci`. Use `npm run tauri -- dev` during development or `npm run tauri -- build --bundles nsis` to package the application.

| Check | Scope |
| --- | --- |
| `npm run build` | Type checking and production assets |
| `npx playwright install chromium` followed by `npm test` | Browser preview and simulated desktop bridge |
| `cargo test --locked --manifest-path src-tauri/Cargo.toml` | Command validation, permissions, cancellation, file handling and a temporary local model service. Windows also checks native paths, capture and stale targets. |
| `tests/windows.ps1` | Windows workflow check of the packaged app's review and floating mode |

The standalone browser preview from `npm run dev` cannot control the desktop. Before distributing a build, check real editor focus, browser accessibility, hotkey conflicts and model performance on the target PC.

[License](LICENSE) · [Inter font license](docs/Inter-LICENSE.txt)
