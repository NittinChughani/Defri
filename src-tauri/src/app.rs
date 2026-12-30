use crate::{
    core::{Action, Gate, Permissions, Result, WindowOp},
    desktop::{self, Target},
};
use crate::{model, packs, stream::Worker, controller::{Task, Status, effect}};
use crate::desktop::proof;

use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

#[derive(Default)]
struct Timings(std::collections::VecDeque<serde_json::Value>);
impl Timings {
    fn record(&mut self, stage: &str, d: std::time::Duration, ok: bool) {
        if self.0.len() >= 64 {
            self.0.pop_front();
        }
        self.0
            .push_back(json!({"stage":stage,"ms":d.as_millis() as u64,"ok":ok}));
    }
}
struct RecentScroll {
    when: std::time::Instant,
    window: Target,
    direction: WindowOp,
}
struct Pending {
    task: Task,
    permissions: Permissions,
    preview: bool,
    step: usize,
    id: u64,
    steps: Vec<Action>,
    target: Option<Target>,
    background: bool,
}
#[derive(Default)]
struct Session {
    gate: Gate,
    busy: AtomicBool,
    timings: Mutex<Timings>,
    recent: Mutex<Option<RecentScroll>>,
    active: Mutex<Option<Target>>,
    decoder: Mutex<Option<Worker>>,
    downloading: AtomicBool,
    cancel_download: AtomicBool,
    inference: Mutex<Option<tokio::task::AbortHandle>>,
    pending: Mutex<Option<Pending>>,
    keys: Mutex<[bool; 2]>,
    overlay: Mutex<Option<tauri::WebviewWindow>>,
}
#[tauri::command]
fn stop(state: State<Session>) {
    state.busy.store(false, Ordering::Release);
    begin(state, None);
}
#[tauri::command]
fn begin(state: State<Session>, window: Option<bool>) -> u64 {
    if let Some(h) = state.overlay.lock().unwrap().take() {
        let _ = h.hide();
    }
    let mut task = state.inference.lock().unwrap();
    let id = state.gate.start();
    desktop::input::release_all();
    state.busy.store(window.is_some(), Ordering::Release);
    *state.active.lock().unwrap() = if window == Some(true) {
        desktop::window::foreground()
    } else {
        None
    };
    // Decoder resets on the next turn ID. Never block the UI on a pipe.
    if let Some(inference) = task.take() {
        if !inference.is_finished() {
            let start=std::time::Instant::now();
            inference.abort();
            state.timings.lock().unwrap().record("cancel",start.elapsed(),true);
        }
    }
    state.pending.lock().unwrap().take();
    id
}
#[tauri::command]
async fn position(win: tauri::WebviewWindow, mode: String) -> Result<()> {
    let cursor = if mode == "listen" { win.cursor_position().ok() } else { None };
    let monitor = cursor.and_then(|p| win.monitor_from_point(p.x, p.y).ok().flatten())
        .or(win.current_monitor().map_err(err)?)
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
async fn stream_audio(app: AppHandle, id: Option<u64>, audio: String, end: bool) -> Result<Value> {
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
            let start = std::time::Instant::now();
            let worker = Worker::start_checked(&root(&app)?,||id.map_or(Ok(()),|token|state.gate.check(token)));
            state.timings.lock().unwrap().record("startup", start.elapsed(), worker.is_ok());
            *lock = Some(worker?);
        }
        let Some(token) = id else {
            return Ok(Value::Null);
        };
        state.gate.check(token)?;

        let engine = lock.as_mut().unwrap();
        let start = std::time::Instant::now();
        let result = engine.push_checked(token, audio, end, || state.gate.check(token)).map(|text| {
            if end {
                let retry = crate::route::Request::new(&text).needs_second_pass(engine.uncertain);
                json!({"text":text,"retry":retry})
            } else {
                Value::String(text)
            }
        });
        if end || result.is_err() {
            state
                .timings
                .lock()
                .unwrap()
                .record("speech", start.elapsed(), result.is_ok());
        }
        if result.as_ref().is_err_and(|e| !e.contains("didn’t catch")) {
            lock.take();
        }
        state.gate.check(token)?;
        result
    })
    .await
    .map_err(err)?
}
#[tauri::command]
async fn pack_status(app: AppHandle) -> Result<[bool; 3]> {
    let path=root(&app)?;
    tauri::async_runtime::spawn_blocking(move || packs::installed(&path)).await.map_err(err)
}
async fn ready(app:&AppHandle,index:usize)->Result<()> {
    let path=root(app)?;
    let start=std::time::Instant::now();
    let result=tauri::async_runtime::spawn_blocking(move||packs::require(&path,index)).await.map_err(err)?;
    app.state::<Session>().timings.lock().unwrap().record("integrity",start.elapsed(),result.is_ok());
    result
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
async fn prepare_speech(app: AppHandle, id: u64, language: String) -> Result<()> {
    app.state::<Session>().gate.check(id)?;
    ready(&app,0).await?;
    let mut sys = sysinfo::System::new();
    sys.refresh_memory();
    if sys.available_memory() < 1536 * 1024 * 1024 { return Ok(()); }
    app.state::<Session>().gate.check(id)?;
    model::prepare(root(&app)?, language).await
}
#[tauri::command]
async fn transcribe(app: AppHandle, id: u64, audio: String, language: String, first: Option<String>) -> Result<String> {
    if audio.len()>1280000 {return Err("Recording too long.".into());}
    // A blocked WebView or a slow first startup can leave the decoder
    // healthy but missing blocks. Replay from sample zero on a distinct
    // turn, only for short English turns with no final reading.
    if language=="en" && first.is_none() && audio.len()<=256000 {
        let owner=app.clone();
        let pcm=audio.clone();
        let attempt=tauri::async_runtime::spawn_blocking(move||->Result<Option<String>>{
            use base64::{engine::general_purpose::STANDARD,Engine};
            let session=owner.state::<Session>();
            let gate=&session.gate;
            let start=std::time::Instant::now();
            let mut lock=session.decoder.lock().unwrap();
            let check=|| {
                gate.check(id)?;
                if start.elapsed().as_millis()>1500 {return Err("Replay expired.".into());}
                Ok(())
            };
            check()?;
            if lock.is_none() {
                let worker=Worker::start_checked(&root(&owner)?,check);
                session.timings.lock().unwrap().record("restart",start.elapsed(),worker.is_ok());
                *lock=Some(worker?);
            }
            let Some(worker)=lock.as_mut() else {return Ok(None)};
            let bytes=STANDARD.decode(pcm).map_err(err)?;
            if bytes.len()<6400 || bytes.len()%2!=0 {return Err("Incomplete speech.".into());}
            let replay=id | (1<<63);
            let result=(||->Result<Option<String>>{
                for chunk in bytes.chunks(8192) {
                    worker.push_checked(replay,STANDARD.encode(chunk),false,check)?;
                }
                let text=worker.push_checked(replay,String::new(),true,check)?;
                let request=crate::route::Request::new(&text);
                Ok((!request.needs_second_pass(worker.uncertain) && matches!(request.direct(),Ok(Some(_)))).then_some(text))
            })();
            if result.is_err() {lock.take();}
            session.timings.lock().unwrap().record("replay",start.elapsed(),matches!(&result,Ok(Some(_))));
            result
        });
        if let Ok(Ok(Ok(Some(text))))=tokio::time::timeout(std::time::Duration::from_millis(1550),attempt).await {
            app.state::<Session>().gate.check(id)?;
            return Ok(text);
        }
    }
    ready(&app,0).await?;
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
    let started = std::time::Instant::now();
    let result = task.await.map_err(err)?.and_then(|text| match first {
        Some(original) => crate::route::reconcile(&original, &text),
        None => Ok(text),
    });
    {
        let mut current=state.inference.lock().unwrap();
        state.gate.check(id)?;
        current.take();
    }
    state.timings.lock().unwrap().record("verification", started.elapsed(), result.is_ok());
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
    let source=target.clone();
    let text=label.clone();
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
    let mid=r.left.midpoint(r.right);
    let monitor=highlight.monitor_from_point(mid as f64,r.top.midpoint(r.bottom) as f64)
        .map_err(err)?.ok_or("Display unavailable.")?;
    let area=monitor.work_area();
    let scale=monitor.scale_factor();
    let width=(r.right-r.left+18).max((204.*scale) as i32).min(area.size.width as i32);
    let pad=(42.*scale) as i32;
    let left=(mid-width/2).clamp(area.position.x,area.position.x+area.size.width as i32-width);
    let top=(r.top-if r.top-area.position.y>pad {pad}else{8}).max(area.position.y);
    let bottom=(r.bottom+if r.top-top<pad{pad}else{9}).min(area.position.y+area.size.height as i32);
    if left>r.left || left+width<r.right || top>r.top || bottom<r.bottom {return Err("Control crosses a display boundary.".into());}
    highlight.set_size(tauri::PhysicalSize::new(width as u32,(bottom-top) as u32)).map_err(err)?;
    highlight.set_position(tauri::PhysicalPosition::new(left,top)).map_err(err)?;
    let mark=json!({"name":text,"insets":[r.left-left,r.top-top,left+width-r.right,bottom-r.bottom]});
    let draw=format!("window.defriMark={mark};window.dispatchEvent(new Event('mark'))");
    highlight.eval(&draw).map_err(err)?;
    state.gate.check(id)?;
    highlight.show().map_err(err)?;
    *state.overlay.lock().unwrap() = Some(highlight.clone());
    let owner = app.clone();
    tauri::async_runtime::spawn(async move {
        let since=std::time::Instant::now();
        let mut count=0;
        while since.elapsed().as_millis()<4500 {
            tokio::time::sleep(std::time::Duration::from_millis(175)).await;
            let session=owner.state::<Session>();
            if session.gate.check(id).is_err(){return;}
            if count==0 {let _=highlight.eval(&draw);}
            count+=1;
            if count%3==1 {
                let app=owner.clone();
                let t=source.clone();
                let name=text.clone();
                let observed=tauri::async_runtime::spawn_blocking(move||desktop::locate(&t,&name,&app.state::<Session>().gate,id)).await;
                if !matches!(observed,Ok(Ok(rect)) if rect==r){break;}
            }
        }
        if owner.state::<Session>().gate.check(id).is_err(){return;}
        let _ = highlight.hide();
    });
    Ok("Highlighted the control for a few seconds.".into())
}
#[tauri::command]
async fn hardware(state: State<'_, Session>, clear:Option<bool>) -> Result<Value> {
    let clear=clear.unwrap_or(false);
    let mut samples=model::stages(clear);
    {
        let mut data=state.timings.lock().unwrap();
        if clear {data.0.clear();}
        samples.extend(data.0.iter().cloned());
    }
    let mut sys = sysinfo::System::new();
    sys.refresh_memory();
    sys.refresh_cpu_all();
    Ok(
        json!({"timings":samples,"ram":sys.total_memory(),"available":sys.available_memory(),"cpu":sys.cpus().first().map(|c|c.brand()),"threads":sys.cpus().len(),"keys":*state.keys.lock().unwrap()}),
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
    preview:Option<bool>,
    win:tauri::WebviewWindow,
) -> Result<Value> {
    if win.label()!="main" {return Err("Use the main bar.".into());}
    let session = app.state::<Session>();
    session.gate.check(id)?;
    if target.is_some() && !allow.inspect {
        return Err("Window access is disabled in Permissions.".into());
    }
    if prompt.trim().is_empty() || prompt.len() > 6000 {
        return Err("Use a shorter instruction.".into());
    }
    let request = crate::route::Request::new(&prompt);
    let background = request.background;
    let preview=preview.unwrap_or(false);
    let active = session.active.lock().unwrap().clone();
    let recent = session.recent.lock().unwrap().take();
    let mut direct = if request.follow_up() && !guide {
        let previous = recent
            .filter(|r| {
                r.when.elapsed().as_secs() < 20
                    && target.as_ref().or(active.as_ref()) == Some(&r.window)
            })
            .ok_or("Say which direction to scroll in this window.")?;
        Some(vec![Action::Window {
            op: previous.direction,
        }])
    } else {
        request.direct()?
    };
    if guide && direct.is_some() {
        return Ok(
            json!({"kind":"answer","text":"Guide only is on. Say “turn off guide mode” or switch off Guide only in the bar menu, then repeat the command."}),
        );
    }
    let mut binding = None;
    // Resolve a descriptive click or highlight before displaying the review.
    // Cropped attachments never expose labels from outside the crop.
    if let (Some([action @ (Action::Click { .. } | Action::Focus { .. })]), Some(t)) =
        (direct.as_deref(), target.clone())
    {
        allow.check(action)?;
        action.validate()?;
        if !request.advisory()
            && (!image || area == desktop::Area::Whole)
            && ready(&app,1).await.is_ok()
        {
            let handle = app.clone();
            let (labels, _) = tauri::async_runtime::spawn_blocking(move || {
                desktop::observe(
                    &t,
                    &handle.state::<Session>().gate,
                    id,
                    false,
                    desktop::Area::Whole,
                )
            })
            .await
            .map_err(err)??;
            session.gate.check(id)?;
            binding = crate::route::Menu::for_control(&labels, action)?;
            if binding.is_some() {
                direct = None;
            }
        }
    }
    if let Some([Action::Switch {app: name}]) = direct.as_deref() {
        if !background && target.is_none() && allow.window &&
            !desktop::list().iter().any(|t| t.app == *name) {
            direct = Some(vec![Action::Launch {app:name.clone()}]);
        }
    }
    if let Some((_,name)) = request.named_window().filter(|_| !guide && allow.window) {
        if target.as_ref().is_some_and(|t| t.app != name) {
            return Err("The selected window belongs to a different app.".into());
        }
        if target.is_none() {
            target = Some(desktop::list().into_iter().find(|t| t.app == name)
                .ok_or_else(|| format!("No {name} window is open."))?);
        }
    }
    let planning = !guide && !request.advisory() && direct.is_none();
    let steps = if let Some(steps) = direct.filter(|_| !guide) {
        steps
    } else {
        ready(&app,1).await?;
        if image {ready(&app,2).await?;}
        session.gate.check(id)?;
        // Content is read only from a window attached by the user. Prefer
        // accessibility and never send OCR text as a clickable control.
        let (labels, pixels) = if binding.is_some() {
            (vec![], None)
        } else if let Some(t) = target.clone() {
            let handle = app.clone();
            tauri::async_runtime::spawn_blocking(move || {
                let gate = &handle.state::<Session>().gate;
                if planning && image && area == desktop::Area::Whole {
                    let local = desktop::observe(&t, gate, id, false, area)?;
                    if !local.0.is_empty() {
                        return Ok(local);
                    }
                }
                desktop::observe(&t, gate, id, image, area)
            })
            .await
            .map_err(err)??
        } else {
            (vec![], None)
        };
        let menu = binding.or_else(|| planning.then(|| crate::route::Menu::new(&labels)));
        let prompt = if planning { request.words } else { prompt };
        let task = {
            let mut current = session.inference.lock().unwrap();
            session.gate.check(id)?;
            let path = root(&app)?;
            let handle = tauri::async_runtime::spawn(async move {
                let answer = model::run(path, prompt, labels, pixels, menu.as_ref()).await?;
                match (&menu, &answer) {
                    (Some(options), Action::Answer { text }) => options.parse(text),
                    _ => Ok(vec![answer]),
                }
            });
            *current = Some(handle.inner().abort_handle());
            handle
        };
        let start = std::time::Instant::now();
        // Let the initiating keystroke or mouse button settle. Yield to new
        // input during foreground planning, never while reviewing a proposal.
        if planning && allow.window && !background {
            let mut last = None;
            while !task.inner().is_finished() {
                tokio::time::sleep(std::time::Duration::from_millis(40)).await;
                session.gate.check(id)?;
                if start.elapsed().as_millis() < 160 {
                    continue;
                }
                let input = desktop::window::last_input();
                if input.is_err()
                    || last.is_some_and(|previous| input.as_ref().ok() != Some(&previous))
                {
                    task.inner().abort();
                    return Err("You took control. Nothing was run.".into());
                }
                last = input.ok();
            }
        }
        let response = task.await;
        session.timings.lock().unwrap().record(
            "plan",
            start.elapsed(),
            matches!(&response, Ok(Ok(_))),
        );
        let mut current = session.inference.lock().unwrap();
        session.gate.check(id)?;
        current.take();
        response.map_err(err)??
    };
    crate::route::validate_sequence(&steps)?;
    for step in &steps {
        if matches!(step, Action::Window { .. } | Action::Switch { .. }) && !allow.window {
            return Err(
                "Enable Window access in Settings → Access to control your active app.".into(),
            );
        }
        allow.check(step)?;
        if background && !crate::route::background_supported(step) {
            return Err("This needs foreground control. No action was taken.".into());
        }
    }
    if matches!(steps.as_slice(),[Action::Launch{..},Action::Type{..}]) && (target.is_some() || !allow.window) {
        return Err("Enable Window access and detach the previous app before opening an editor.".into());
    }
    let action = steps[0].clone();
    let mut response = serde_json::to_value(&action).map_err(err)?;
    if !planning && steps.len() == 1 && crate::route::routine(&action) {
        response["instant"] = json!(true);
    }
    if let Action::Switch { app: requested } = &action {
        let chosen = if let Some(t) = target {
            if t.app != *requested {
                return Err("Detach the current window before switching apps.".into());
            }
            t
        } else {
            desktop::list().into_iter().find(|t| t.app == *requested)
                .ok_or("This app closed during the request.")?
        };
        response["name"] = json!(chosen.title);
        response["instant"] = json!(true);
        target = Some(chosen);
    }
    if let Action::Window { op } = &action {
        let chosen = desktop::window::resolve(*op, target, active.clone())?;
        response["name"] = json!(chosen.title);
        response["instant"] = json!(
            !planning
                && steps
                    .iter()
                    .all(|a| matches!(a,Action::Window{op} if op.instant()))
        );
        target = Some(chosen);
    }
    if matches!(
        action,
        Action::Input {..} | Action::Inspect {} | Action::Focus { .. } | Action::Click { .. } | Action::Type { .. } | Action::SearchField {..}
    ) {
        if target.is_none() && allow.window && !background && !planning {
            target = active
                .filter(|t| t.app != "Window" && desktop::window::foreground().as_ref() == Some(t));
        }
        let t = target
            .as_ref()
            .ok_or("Attach a supported app window first.")?;
        response["name"] = json!(t.title);
    }
    if let Action::SearchField {submit} = &action {
        response["text"] = json!(if *submit { "Press Enter in the focused search field" } else { "Focus the search field" });
    }
    if matches!(action, Action::Click { .. }) && steps.len() > 1 {
        response["text"] = json!(format!(
            "Step 1 of {}. Each click requires approval.",
            steps.len()
        ));
    } else if steps.len() > 1 {
        response["text"] = json!(steps
            .iter()
            .map(crate::route::description)
            .collect::<Vec<_>>()
            .join(" → "));
        response["op"] = Value::Null;
    }
    if background {
        response["text"] = json!(format!(
            "Background · {}",
            response["text"].as_str().unwrap_or("Keep pointer in place")
        ));
    }
    if matches!(action, Action::Answer {..}) {return Ok(response);}
    if preview {response["instant"]=json!(false);response["preview"]=json!(true);}
    if let Some(info)=effect(&action) {response["effect"]=json!(info);}
    let inspect=action.clone();
    let attached=target.clone();
    let owner=app.clone();
    let evidence=tauri::async_runtime::spawn_blocking(move || {
        proof::evidence(&inspect, attached.as_ref(), &owner.state::<Session>().gate,id)
    }).await.map_err(err)??;
    if matches!(action,Action::SearchField{submit:true}) {response["text"]=json!(evidence.controls.get(1));}
    let task=Task::new(id,evidence);
    let mut pending = session.pending.lock().unwrap();
    session.gate.check(id)?;
    let _=app.emit_to("main","task",task.event("observed",Status::Accepted));
    if !preview {
        *pending = Some(Pending {
            permissions:allow,preview,task,
            step: 0,
            id,
            steps,
            target,
            background,
        });
    }
    Ok(response)
}
#[tauri::command]
async fn approve(app: AppHandle, id: u64, speed: u32, step: Option<usize>, allow:Permissions, batch:usize, win:tauri::WebviewWindow) -> Result<Value> {
    if win.label()!="main" {return Err("Use the main bar.".into());}
    let state = app.state::<Session>();
    let Pending {
        mut task, permissions,preview,
        steps,
        mut target,
        background,
        step: index,
        ..
    } = {
        let mut pending = state.pending.lock().unwrap();
        state.gate.check(id)?;
        if !pending
            .as_ref()
            .is_some_and(|p| p.id == id && p.step == step.unwrap_or(0))
        {
            return Err("This review expired.".into());
        }
        pending.take().unwrap()
    };
    if preview || permissions!=allow {return Err("Permissions changed. Review again.".into());}
    task.check(&state.gate)?;
    if let Action::Focus { label } = steps[0].clone() {
        allow.check(&steps[0])?;
        let t=target.clone();
        let item=steps[0].clone();
        let owner=app.clone();
        let fresh=tauri::async_runtime::spawn_blocking(move||proof::evidence(&item,t.as_ref(),&owner.state::<Session>().gate,id)).await.map_err(err)??;
        task.authorize(&state.gate,0,fresh)?;
        return reticle(app, id, target.ok_or("Select a window first.")?, label)
            .await
            .map(Value::String);
    }
    tauri::async_runtime::spawn_blocking(move || {
        let session = app.state::<Session>();
        session.gate.check(id)?;
        let dir = if matches!(steps[0], Action::Note { .. }) {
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
        let mut results=Vec::new();
        let gate=&session.gate;
        let emit=|task:&Task,stage,status|{let _=app.emit_to("main","task",task.event(stage,status));};
        for (i,action) in steps.iter().enumerate().skip(index) {
            task.check(gate)?;
            allow.check(action)?;
            action.validate()?;
            let bound=matches!(action,Action::Type{..}|Action::Input{..}|Action::SearchField{..}|Action::Click{..});
            if bound && !background && desktop::window::foreground().as_ref()!=target.as_ref() {
                emit(&task,"focus_changed",Status::Rejected);
                return Err("The foreground window changed. Check the target again.".into());
            }
            let fresh=proof::evidence(action,target.as_ref(),gate,id)?;
            if let Err(e)=task.authorize(gate,i,fresh) {
                emit(&task,"stale",Status::Rejected);
                return Err(e);
            }
            // If a later control already exists, its mere presence is not
            // evidence that this click opened the requested view.
            let before_next=if let Some(next @ Action::Click{..})=steps.get(i+1) {
                proof::evidence(next,target.as_ref(),gate,id).ok()
            } else {None};
            task.check(gate)?;
            emit(&task,"acting",Status::Accepted);
            let start=std::time::Instant::now();
            let result=desktop::execute(&task.evidence,batch,background,action.clone(),target.clone(),dir.clone(),speed,gate,id);
            session.timings.lock().unwrap().record("execute",start.elapsed(),result.is_ok());
            let message=match result {
                Ok(v)=>v,
                Err(e)=>{
                    emit(&task,"stopped",if gate.check(id).is_err(){Status::Interrupted}else{Status::Rejected});
                    return Err(if i==0 {e} else {format!("{i} steps completed. {e}")});
                }
            };
            task.check(gate)?;
            emit(&task,"checking",Status::Accepted);
            let mut outcome=proof::verify(action,target.as_ref(),message,allow.inspect,gate,id)?;
            if let Some(observed)=outcome.target.as_ref().or(target.as_ref()) {
                if let Ok(frame)=desktop::input::frame(observed) {task.observed(frame);}
            }
            let next=steps.get(i+1);
            if let Some(Action::Click{label})=next {
                let t=target.as_ref().ok_or("Missing window.")?;
                desktop::wait_control(t,label,gate,id).map_err(|e|format!("Click sent. {e}"))?;
                let after=proof::evidence(&steps[i+1],Some(t),gate,id)?;
                if before_next.as_ref()==Some(&after) {
                    emit(&task,"unchanged",Status::Uncertain);
                    return Err("The next control was already visible. Check the previous click before continuing.".into());
                }
                outcome.status=Status::Completed;
            }
            task.check(gate)?;
            emit(&task,"observed",outcome.status);
            results.push(outcome.message);
            let Some(next)=next else {
                if outcome.status==Status::Uncertain {
                    return Ok(json!({"outcome":"uncertain","detail":results.join(" · "),"step":i,"task":id}));
                }
                break;
            };
            if outcome.status!=Status::Completed {
                return Err(format!("{} · Result unverified. Remaining steps paused.",results.join(" · ")));
            }
            if matches!(next, Action::Type{..}) {
                target=Some(outcome.target.filter(|t|t.app=="Notepad").ok_or("Couldn’t verify a focused editor.")?);
            }
            if !crate::route::independent(next) && !background && desktop::window::foreground().as_ref()!=target.as_ref() {
                return Err(format!("{} steps completed. Window changed.",i+1));
            }
            let fresh=proof::evidence(next,target.as_ref(),gate,id)?;
            task.advance(outcome.status,fresh)?;
            emit(&task,"observed",Status::Accepted);
            if matches!(next,Action::Click{..}|Action::Type{..}) {
                let mut review=serde_json::to_value(next).map_err(err)?;
                review["name"]=json!(target.as_ref().map(|t|&t.title));
                review["effect"]=json!(effect(next));
                review["step"]=json!(i+1);
                review["progress"]=json!(format!("{}Step {} of {}",if background{"Background · "}else{""},i+2,steps.len()));
                let mut pending=session.pending.lock().unwrap();
                gate.check(id)?;
                *pending=Some(Pending{task,permissions,preview,step:i+1,id,steps,target,background});
                return Ok(review);
            }
        }
        if let (
            Some(Action::Window {
                op: direction @ (WindowOp::Down | WindowOp::Up),
            }),
            Some(window),
        ) = (steps.last(), target)
        {
            let mut recent = session.recent.lock().unwrap();
            session.gate.check(id)?;
            *recent = Some(RecentScroll {
                when: std::time::Instant::now(),
                window,
                direction: *direction,
            });
        }
        Ok(Value::String(results.join(" · ")))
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
                stop(w.state());
                w.app_handle().exit(0)
            }
        })
        .setup(|app| {
            if let Some(w) = app.get_webview_window("main") {
                desktop::window::remember_activation(::windows::Win32::Foundation::HWND(
                    w.hwnd()?.0,
                ));
            }
            let owner = app.handle().clone();
            std::thread::spawn(move || {
                use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_ESCAPE};
                let mut pressed = false;
                loop {
                    std::thread::sleep(std::time::Duration::from_millis(40));
                    if !owner.state::<Session>().busy.load(Ordering::Acquire) {
                        pressed = false;
                        continue;
                    }
                    let down = unsafe { GetAsyncKeyState(VK_ESCAPE.0 as i32) < 0 };
                    if down && !pressed {
                        let session = owner.state::<Session>();
                        if session.busy.load(Ordering::Acquire) {
                            stop(owner.state());
                            let _ = owner.emit("halt", ());
                        }
                    }
                    pressed = down;
                }
            });
            let toggle = app
                .global_shortcut()
                .on_shortcut("Ctrl+Shift+Space", |app, _, e| {
                    if e.state == ShortcutState::Released {
                        let _ = app.emit("release", ());
                    }
                    if e.state == ShortcutState::Pressed {
                        desktop::window::remember_foreground();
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
        .invoke_handler({
            let dispatch:fn(tauri::ipc::Invoke<tauri::Wry>)->bool=tauri::generate_handler![
            begin,
            stop,
            position,
            hardware,
            windows,
            speech,
            prepare_speech,
            transcribe,
            sample,
            plan,
            approve,
            stream_audio,
            pack_status,
            install_pack,
            cancel_pack,
            quit
            ];
            move |request:tauri::ipc::Invoke<tauri::Wry>| {
                if request.message.webview().label()!="main" {return false;}
                dispatch(request)
            }
        })
        .run(tauri::generate_context!())
        .expect("Could not start Defri");
}
