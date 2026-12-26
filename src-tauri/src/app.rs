use crate::{
    core::{quick, Action, Gate, Permissions, Result},
    desktop::{self, Target},
};
use crate::{model, packs, stream::Decoder};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

#[derive(Default)]
struct Session {
    gate: Gate,
    active: Mutex<Option<Target>>,
    decoder: Mutex<Option<Decoder>>,
    downloading: AtomicBool,
    cancel_download: AtomicBool,
    inference: Mutex<Option<tokio::task::AbortHandle>>,
    pending: Mutex<Option<(u64, Action, Option<Target>)>>,
    keys: Mutex<[bool; 2]>,
    overlay: Mutex<Option<tauri::WebviewWindow>>,
}
#[tauri::command]
fn stop(state: State<Session>) {
    begin(state, None);
}
#[tauri::command]
fn begin(state: State<Session>, window: Option<bool>) -> u64 {
    if let Some(h) = state.overlay.lock().unwrap().take() {
        let _ = h.hide();
    }
    let mut task = state.inference.lock().unwrap();
    let id = state.gate.start();
    *state.active.lock().unwrap() = if window == Some(true) {
        desktop::window::foreground()
    } else {
        None
    };
    if let Ok(mut lock) = state.decoder.try_lock() {
        if let Some(d) = lock.as_mut() {
            d.reset();
        }
    }
    if let Some(inference) = task.take() {
        inference.abort();
    }
    state.pending.lock().unwrap().take();
    id
}
#[tauri::command]
async fn position(win: tauri::WebviewWindow, mode: String) -> Result<()> {
    let monitor = win
        .current_monitor()
        .map_err(err)?
        .or(win.primary_monitor().map_err(err)?)
        .ok_or("No display")?;
    let area = monitor.work_area();
    let scale = monitor.scale_factor();
    let (width, height, top) = match mode.as_str() {
        "setup" => (520., 614., false),
        "settings" => (540., 650., false),
        "bar" => (328., 74., true),
        "listen" => (440., 126., true),
        "task" => (484., 330., true),
        "tools" => (490., 476., true),
        _ => return Err("Invalid view.".into()),
    };
    let w = ((width * scale) as u32).min(area.size.width);
    let h = ((height * scale) as u32).min(area.size.height);
    let x = area.position.x + ((area.size.width - w) / 2) as i32;
    let y = area.position.y
        + if top {
            (scale * 4.) as i32
        } else {
            ((area.size.height - h) / 2) as i32
        };
    win.set_always_on_top(top).map_err(err)?;
    win.set_size(tauri::PhysicalSize::new(w, h)).map_err(err)?;
    win.set_position(tauri::PhysicalPosition::new(x, y))
        .map_err(err)?;
    win.show().map_err(err)?;
    if mode == "task" || mode == "settings" {
        win.set_focus().map_err(err)?;
    }
    Ok(())
}
fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}
fn root(app: &AppHandle) -> Result<std::path::PathBuf> {
    Ok(app.path().resource_dir().map_err(err)?.join("runtime"))
}
#[tauri::command]
fn quit(app: AppHandle) {
    stop(app.state());
    app.exit(0)
}
#[tauri::command]
async fn speech(app: AppHandle, id: u64, text: String, rate: i32) -> Result<()> {
    tauri::async_runtime::spawn_blocking(move || {
        desktop::speak(
            &text.chars().take(900).collect::<String>(),
            rate,
            &app.state::<Session>().gate,
            id,
        )
    })
    .await
    .map_err(err)?
}
#[tauri::command]
async fn stream_audio(app: AppHandle, id: Option<u64>, audio: String, end: bool) -> Result<String> {
    if audio.len() > 12000 {
        return Err("Audio block too large.".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<Session>();
        let mut lock = state.decoder.lock().unwrap();
        if let Some(token) = id {
            state.gate.check(token)?;
        }
        if lock.is_none() {
            *lock = Some(Decoder::load(&root(&app)?)?);
        }
        let Some(token) = id else {
            return Ok(String::new());
        };
        state.gate.check(token)?;
        let data = STANDARD.decode(audio).map_err(err)?;
        let engine = lock.as_mut().unwrap();
        let result = engine.push(token, &data, end);
        if state.gate.check(token).is_err() || result.is_err() {
            engine.reset();
        }
        state.gate.check(token)?;
        result
    })
    .await
    .map_err(err)?
}
#[tauri::command]
fn pack_status(app: AppHandle) -> Result<[bool; 3]> {
    Ok(packs::installed(&root(&app)?))
}
#[tauri::command]
fn cancel_pack(state: State<Session>) {
    state.cancel_download.store(true, Ordering::Release);
}
#[tauri::command]
async fn install_pack(app: AppHandle, index: usize) -> Result<()> {
    tauri::async_runtime::spawn_blocking(move || {
        let path = root(&app)?;
        let s = app.state::<Session>();
        if s.downloading.swap(true, Ordering::AcqRel) {
            return Err("Download in progress.".into());
        }
        s.cancel_download.store(false, Ordering::Release);
        let result = packs::install(&app, &path, index, &s.cancel_download);
        s.downloading.store(false, Ordering::Release);
        result
    })
    .await
    .map_err(err)?
}
#[tauri::command]
async fn transcribe(app: AppHandle, id: u64, audio: String, language: String) -> Result<String> {
    if !pack_status(app.clone())?[0] {
        return Err("Add multilingual speech in Settings → Downloads, or select English.".into());
    }
    let state = app.state::<Session>();
    let task = {
        let mut current = state.inference.lock().unwrap();
        state.gate.check(id)?;
        if let Some(prev) = current.take() {
            prev.abort()
        }
        let task = tauri::async_runtime::spawn(model::transcribe(root(&app)?, audio, language));
        *current = Some(task.inner().abort_handle());
        task
    };
    let result = task.await.map_err(err)?;
    state.gate.check(id)?;
    result
}
#[tauri::command]
async fn sample(target: Target, area: desktop::Area) -> Result<String> {
    tauri::async_runtime::spawn_blocking(move || desktop::signature(&target, area))
        .await
        .map_err(err)?
}
async fn reticle(app: AppHandle, id: u64, target: Target, label: String) -> Result<String> {
    let state = app.state::<Session>();
    state.gate.check(id)?;
    let handle = app.clone();
    let r = tauri::async_runtime::spawn_blocking(move || {
        desktop::locate(&target, &label, &handle.state::<Session>().gate, id)
    })
    .await
    .map_err(err)??;
    let highlight = if let Some(window) = app.get_webview_window("highlight") {
        window
    } else {
        tauri::WebviewWindowBuilder::new(
            &app,
            "highlight",
            tauri::WebviewUrl::App("highlight.html".into()),
        )
        .visible(false)
        .decorations(false)
        .shadow(false)
        .transparent(true)
        .skip_taskbar(true)
        .always_on_top(true)
        .focusable(false)
        .focused(false)
        .build()
        .map_err(err)?
    };
    highlight.set_ignore_cursor_events(true).map_err(err)?;
    highlight
        .set_size(tauri::PhysicalSize::new(
            (r.right - r.left + 18) as u32,
            (r.bottom - r.top + 18) as u32,
        ))
        .map_err(err)?;
    highlight
        .set_position(tauri::PhysicalPosition::new(r.left - 9, r.top - 9))
        .map_err(err)?;
    state.gate.check(id)?;
    highlight.show().map_err(err)?;
    *state.overlay.lock().unwrap() = Some(highlight.clone());
    let owner = app.clone();
    tauri::async_runtime::spawn(async move {
        for _ in 0..45 {
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
            if owner.state::<Session>().gate.check(id).is_err() {
                return;
            }
        }
        let _ = highlight.hide();
    });
    Ok("Highlighted the control for a few seconds.".into())
}
#[tauri::command]
async fn hardware(state: State<'_, Session>) -> Result<Value> {
    let mut sys = sysinfo::System::new();
    sys.refresh_memory();
    sys.refresh_cpu_all();
    Ok(
        json!({"ram":sys.total_memory(),"available":sys.available_memory(),"cpu":sys.cpus().first().map(|c|c.brand()),"threads":sys.cpus().len(),"keys":*state.keys.lock().unwrap()}),
    )
}
#[tauri::command]
async fn windows() -> Vec<Target> {
    desktop::list()
}
#[tauri::command]
async fn plan(
    app: AppHandle,
    id: u64,
    prompt: String,
    allow: Permissions,
    mut target: Option<Target>,
    image: bool,
    area: desktop::Area,
    guide: bool,
) -> Result<Value> {
    let session = app.state::<Session>();
    session.gate.check(id)?;
    if target.is_some() && !allow.inspect {
        return Err("Window access is disabled in Permissions.".into());
    }
    if prompt.trim().is_empty() || prompt.len() > 6000 {
        return Err("Use a shorter instruction.".into());
    }
    let action = if let Some(a) = quick(&prompt).filter(|_| !guide) {
        a
    } else {
        let installed = pack_status(app.clone())?;
        if !installed[1] {
            return Err("I didn’t recognize a command. Try “minimize the window” or add Guidance in Settings → Downloads for questions.".into());
        }
        if image && !installed[2] {
            return Err("Add Vision in Settings → Downloads or turn off the snapshot.".into());
        }
        let (labels, pixels) = if let Some(t) = target.clone() {
            let handle = app.clone();
            tauri::async_runtime::spawn_blocking(move || {
                desktop::observe(&t, &handle.state::<Session>().gate, id, image, area)
            })
            .await
            .map_err(|e| e.to_string())??
        } else {
            (vec![], None)
        };
        let task = {
            let mut current = session.inference.lock().unwrap();
            session.gate.check(id)?;
            let handle =
                tauri::async_runtime::spawn(model::infer(root(&app)?, prompt, labels, pixels));
            *current = Some(handle.inner().abort_handle());
            handle
        };
        let response = task.await;
        let mut current = session.inference.lock().unwrap();
        session.gate.check(id)?;
        current.take();
        response.map_err(|e| e.to_string())??
    };
    action.validate()?;
    if matches!(action, Action::Window { .. } | Action::Switch { .. }) && !allow.window {
        return Err("Enable Window access in Settings → Access to control your active app.".into());
    }
    allow.check(&action)?;
    let mut response = serde_json::to_value(&action).map_err(err)?;
    if let Action::Switch { app: requested } = &action {
        let chosen = if let Some(t) = target {
            if t.app != *requested {
                return Err("Detach the current window before switching apps.".into());
            }
            t
        } else {
            let mut candidates = desktop::list().into_iter().filter(|t| t.app == *requested);
            let first = candidates
                .next()
                .ok_or("No matching open window. Launch the app first.")?;
            if candidates.next().is_some() {
                return Err("Several windows match. Attach the one you want.".into());
            }
            first
        };
        response["name"] = json!(chosen.title);
        response["instant"] = json!(true);
        target = Some(chosen);
    }
    if let Action::Window { op } = &action {
        let chosen = desktop::window::resolve(*op, target, session.active.lock().unwrap().clone())?;
        response["name"] = json!(chosen.title);
        response["instant"] = json!(op.instant());
        target = Some(chosen);
    }
    if matches!(
        action,
        Action::Inspect {} | Action::Focus { .. } | Action::Click { .. } | Action::Type { .. }
    ) && target.is_none()
    {
        return Err("Attach a supported app window first.".into());
    }
    let mut pending = session.pending.lock().unwrap();
    session.gate.check(id)?;
    if !matches!(action, Action::Answer { .. }) {
        *pending = Some((id, action.clone(), target))
    }
    Ok(response)
}
#[tauri::command]
async fn approve(app: AppHandle, id: u64, speed: u32) -> Result<String> {
    let state = app.state::<Session>();
    let (_, action, target) = {
        let mut pending = state.pending.lock().unwrap();
        state.gate.check(id)?;
        pending
            .take()
            .filter(|(token, _, _)| *token == id)
            .ok_or("This review expired.")?
    };
    if let Action::Focus { label } = action {
        return reticle(app, id, target.ok_or("Select a window first.")?, label).await;
    }
    tauri::async_runtime::spawn_blocking(move || {
        let session = app.state::<Session>();
        session.gate.check(id)?;
        let dir = if matches!(action, Action::Note { .. }) {
            Some(
                app.dialog()
                    .file()
                    .set_title("Save new note in this folder")
                    .blocking_pick_folder()
                    .ok_or("No folder selected.")?
                    .into_path()
                    .map_err(|e| e.to_string())?,
            )
        } else {
            None
        };
        desktop::execute(action, target, dir, speed, &session.gate, id)
    })
    .await
    .map_err(|e| e.to_string())?
}
pub fn run() {
    tauri::Builder::default()
        .manage(Session::default())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .on_window_event(|w, event| {
            if w.label() == "main" && matches!(event, tauri::WindowEvent::Destroyed) {
                w.app_handle().exit(0)
            }
        })
        .setup(|app| {
            if let Some(w) = app.get_webview_window("main") {
                desktop::window::remember_activation(::windows::Win32::Foundation::HWND(
                    w.hwnd()?.0,
                ));
            }
            let toggle = app
                .global_shortcut()
                .on_shortcut("Ctrl+Shift+Space", |app, _, e| {
                    if e.state == ShortcutState::Released {
                        let _ = app.emit("release", ());
                    }
                    if e.state == ShortcutState::Pressed {
                        if let Some(w) = app.get_webview_window("main") {
                            if w.is_minimized().unwrap_or(false) {
                                let _ = w.unminimize();
                            }
                            if !w.is_visible().unwrap_or(true) {
                                let _ = w.show();
                            }

                            let _ = w.emit("summon", ());
                        }
                    }
                })
                .is_ok();
            let halt = app
                .global_shortcut()
                .on_shortcut("Ctrl+Shift+F12", |app, _, e| {
                    if e.state == ShortcutState::Pressed {
                        stop(app.state());
                        let _ = app.emit("halt", ());
                    }
                })
                .is_ok();
            *app.state::<Session>().keys.lock().unwrap() = [toggle, halt];
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            begin,
            stop,
            position,
            hardware,
            windows,
            speech,
            transcribe,
            sample,
            plan,
            approve,
            stream_audio,
            pack_status,
            install_pack,
            cancel_pack,
            quit
        ])
        .run(tauri::generate_context!())
        .expect("Could not start Defri");
}
