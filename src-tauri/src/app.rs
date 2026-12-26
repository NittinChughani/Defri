use crate::model;
use crate::{
    core::{quick, Action, Gate, Permissions, Result},
    desktop::{self, Target},
};
use serde_json::{json, Value};
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, LogicalSize, Manager, State};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

#[derive(Default)]
struct Session {
    gate: Gate,
    inference: Mutex<Option<tokio::task::AbortHandle>>,
    pending: Mutex<Option<(u64, Action, Option<Target>)>>,
    keys: Mutex<[bool; 2]>,
    bounds: Mutex<Option<(tauri::PhysicalSize<u32>, tauri::PhysicalPosition<i32>, bool)>>,
}
#[tauri::command]
fn stop(state: State<Session>) {
    begin(state);
}
#[tauri::command]
fn begin(state: State<Session>) -> u64 {
    let mut task = state.inference.lock().unwrap();
    let id = state.gate.start();
    if let Some(inference) = task.take() {
        inference.abort();
    }
    state.pending.lock().unwrap().take();
    id
}
#[tauri::command]
async fn compact(
    win: tauri::WebviewWindow,
    state: State<'_, Session>,
    enable: bool,
) -> tauri::Result<()> {
    let mut bounds = state.bounds.lock().unwrap();
    if enable && bounds.is_none() {
        *bounds = Some((
            win.inner_size()?,
            win.outer_position()?,
            win.is_maximized()?,
        ));
        win.unmaximize()?;
        win.set_min_size(Some(LogicalSize::new(380., 245.)))?;
        win.set_size(LogicalSize::new(508., 340.))?;
        win.set_always_on_top(true)?;
        win.center()?;
    } else if !enable {
        if let Some((size, pos, max)) = bounds.take() {
            win.set_always_on_top(false)?;
            win.set_min_size(Some(LogicalSize::new(730., 565.)))?;
            win.set_size(size)?;
            win.set_position(pos)?;
            if max {
                win.maximize()?
            }
        }
    }
    Ok(())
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
async fn models() -> Result<Vec<String>> {
    model::models().await
}
#[tauri::command]
async fn plan(
    app: AppHandle,
    id: u64,
    prompt: String,
    allow: Permissions,
    model: String,
    target: Option<Target>,
    image: bool,
    guide: bool,
) -> Result<Action> {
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
        if model.is_empty() {
            return Err(
                "Select a local model for free-form requests, or try a quick command.".into(),
            );
        }
        let (labels, pixels) = if let Some(t) = target.clone() {
            let handle = app.clone();
            tauri::async_runtime::spawn_blocking(move || {
                desktop::observe(&t, &handle.state::<Session>().gate, id, image)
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
                tauri::async_runtime::spawn(model::infer(prompt, model, labels, pixels, guide));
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
    allow.check(&action)?;
    if matches!(
        action,
        Action::Inspect {} | Action::Click { .. } | Action::Type { .. }
    ) && target.is_none()
    {
        return Err("Attach a supported app window first.".into());
    }
    let mut pending = session.pending.lock().unwrap();
    session.gate.check(id)?;
    if !matches!(action, Action::Answer { .. }) {
        *pending = Some((id, action.clone(), target))
    }
    Ok(action)
}
#[tauri::command]
async fn approve(app: AppHandle, id: u64) -> Result<String> {
    let state = app.state::<Session>();
    let (_, action, target) = {
        let mut pending = state.pending.lock().unwrap();
        state.gate.check(id)?;
        pending
            .take()
            .filter(|(token, _, _)| *token == id)
            .ok_or("This review expired.")?
    };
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
        desktop::execute(action, target, dir, &session.gate, id)
    })
    .await
    .map_err(|e| e.to_string())?
}
pub fn run() {
    tauri::Builder::default()
        .manage(Session::default())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .setup(|app| {
            let toggle = app
                .global_shortcut()
                .on_shortcut("Ctrl+Shift+Space", |app, _, e| {
                    if e.state == ShortcutState::Pressed {
                        if let Some(w) = app.get_webview_window("main") {
                            let _ = w.unminimize();
                            let _ = w.show();
                            let _ = w.set_focus();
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
            begin, stop, compact, hardware, windows, models, plan, approve
        ])
        .run(tauri::generate_context!())
        .expect("Could not start Defri");
}
