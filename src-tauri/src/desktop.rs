pub mod input;
pub mod proof;
pub mod window;
mod programs;
// Capture requires an attachment. Direct named commands can target a permitted active app.
use crate::core::{save_new, Action, Gate, Result};
use serde::{Deserialize, Serialize};
use std::{
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
};
use windows::{
    core::{BOOL, HSTRING, PCWSTR, PWSTR},
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        Storage::Xps::{PrintWindow, PRINT_WINDOW_FLAGS},
        System::{Com::*, SystemInformation::GetSystemDirectoryW, Threading::*},
        UI::{Accessibility::*, Shell::ShellExecuteW, WindowsAndMessaging::*},
    },
};

#[derive(Serialize, Deserialize, PartialEq, Clone, Debug)]
pub struct Target {
    pub id: isize,
    pub pid: u32,
    pub app: String,
    pub title: String,
}
fn identify(hwnd: HWND) -> Option<Target> {
    unsafe {
        let mut title = [0; 512];
        let len = GetWindowTextW(hwnd, &mut title);
        if len <= 0 || !IsWindowVisible(hwnd).as_bool() {
            return None;
        }
        let mut pid = 0;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut name = [0; 1024];
        let mut n = name.len() as u32;
        let ok = QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_WIN32,
            PWSTR(name.as_mut_ptr()),
            &mut n,
        );
        let _ = CloseHandle(handle);
        ok.ok()?;
        let path = String::from_utf16_lossy(&name[..n as usize]);
        let app = match Path::new(&path)
            .file_name()?
            .to_str()?
            .to_ascii_lowercase()
            .as_str()
        {
            "notepad.exe" => "Notepad",
            "calculatorapp.exe" | "calculator.exe" => "Calculator",
            "msedge.exe" => "Edge",
            "chrome.exe" => "Chrome",
            "brave.exe" => "Brave",
            "firefox.exe" => "Firefox",
            _ => return None,
        };
        Some(Target {
            id: hwnd.0 as isize,
            pid,
            app: app.into(),
            title: String::from_utf16_lossy(&title[..len as usize]),
        })
    }
}
pub fn list() -> Vec<Target> {
    unsafe extern "system" fn visit(h: HWND, data: LPARAM) -> BOOL {
        if let Some(t) = identify(h) {
            (*(data.0 as *mut Vec<Target>)).push(t)
        }
        BOOL(1)
    }
    let mut found = Vec::new();
    // EnumWindows calls visit synchronously on the caller thread.
    unsafe {
        let _ = EnumWindows(Some(visit), LPARAM(&mut found as *mut _ as isize));
    }
    found
}
impl Target {
    fn checked(&self) -> Result<HWND> {
        let h = HWND(self.id as _);
        if identify(h).as_ref() != Some(self) || unsafe { IsIconic(h) }.as_bool() {
            return Err("Window changed or minimized. Restore and reselect it.".into());
        }
        Ok(h)
    }
}
struct Apartment;
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { CoUninitialize() }
    }
}
fn automation() -> Result<(Apartment, IUIAutomation)> {
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED)
            .ok()
            .map_err(|e| e.to_string())?;
        let apartment = Apartment;
        let client = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)
            .map_err(|e| e.to_string())?;
        Ok((apartment, client))
    }
}
fn controls(
    ui: &IUIAutomation,
    h: HWND,
    gate: &Gate,
    id: u64,
) -> Result<Vec<(String, IUIAutomationElement)>> {
    scan(ui, h, gate, id, false)
}

fn scan(ui: &IUIAutomation, h: HWND, gate: &Gate, id: u64, fields: bool)
    -> Result<Vec<(String, IUIAutomationElement)>> {
    scan_scope(ui,h,gate,id,fields,false)
}
fn scan_scope(ui:&IUIAutomation,h:HWND,gate:&Gate,id:u64,fields:bool,chrome_only:bool)
    -> Result<Vec<(String,IUIAutomationElement)>> {
    unsafe {
        let walker = ui.ControlViewWalker().map_err(|e| e.to_string())?;
        // One provider roundtrip per element, with live revalidation before use.
        let cache = ui.CreateCacheRequest().map_err(|e| e.to_string())?;
        for property in [UIA_IsPasswordPropertyId, UIA_IsOffscreenPropertyId,
                         UIA_ControlTypePropertyId, UIA_NamePropertyId] {
            cache.AddProperty(property).map_err(|e| e.to_string())?;
        }
        let root = ui.ElementFromHandleBuildCache(h, &cache).map_err(|e| e.to_string())?;
        let started = std::time::Instant::now();
        let mut found = Vec::new();
        let mut stack = vec![(root, 0)];
        for _ in 0..320 {
            gate.check(id)?;
            if started.elapsed() > Duration::from_millis(1800) {
                return Err("This window is slow to respond. Try a direct command.".into());
            }
            let Some((node, depth)) = stack.pop() else {
                break;
            };
            if depth > 0 {
                if let Ok(next) = walker.GetNextSiblingElementBuildCache(&node, &cache) {
                    stack.push((next, depth))
                }
            }
            if !matches!(node.CachedIsPassword(), Ok(BOOL(0))) {
                continue;
            }
            // Address verification should not traverse a website's accessibility
            // tree. Ignore the document subtree, even on a large or slow site.
            if chrome_only && !node.CachedControlType().is_ok_and(|kind|kind!=UIA_DocumentControlTypeId) {
                continue;
            }
            if depth < 20 {
                if let Ok(child) = walker.GetFirstChildElementBuildCache(&node, &cache) {
                    stack.push((child, depth + 1))
                }
            }
            if depth == 0 || !matches!(node.CachedIsOffscreen(), Ok(BOOL(0))) {
                continue;
            }
            let Ok(kind) = node.CachedControlType() else {
                continue;
            };
            if fields && kind != UIA_EditControlTypeId { continue; }
            if !fields && ![
                UIA_ButtonControlTypeId,
                UIA_HyperlinkControlTypeId,
                UIA_MenuItemControlTypeId,
                UIA_TabItemControlTypeId,
                UIA_CheckBoxControlTypeId,
            ]
            .contains(&kind)
            {
                continue;
            }
            if let Ok(name) = node.CachedName() {
                let label = name.to_string();
                if !label.is_empty() && label.len() <= 180 {
                    found.push((label, node))
                }
            }
        }
        Ok(found)
    }
}
fn search_label(label: &str) -> bool {
    matches!(label.trim().to_ascii_lowercase().as_str(),
        "search" | "search bar" | "search box" | "search youtube" | "search github"
        | "search google" | "search query" | "search this site" | "تلاش")
}

fn search_control(t: &Target, action: &Action, proof: &[String], speed: u32, gate: &Gate, id: u64) -> Result<String> {
    use windows::Win32::UI::Input::KeyboardAndMouse::*;
    if !matches!(t.app.as_str(), "Brave" | "Chrome" | "Edge" | "Firefox") {
        return Err("Use a supported browser with a visible search field.".into());
    }
    let h = t.checked()?;
    let (_apt, ui) = automation()?;
    unsafe {
        let _ = SetForegroundWindow(h);
        std::thread::sleep(Duration::from_millis(48));
        let mut edits = scan(&ui, h, gate, id, true)?.into_iter()
            .filter(|(label,_)| search_label(label));
        let (name, node) = edits.next().ok_or("No visible search field. Say “search for” and your query instead.")?;
        if edits.next().is_some() { return Err("More than one search field is visible.".into()); }
        let bounds = node.CurrentBoundingRectangle().map_err(|e| e.to_string())?;
        let point = POINT { x: (bounds.left + bounds.right)/2, y: (bounds.top + bounds.bottom)/2 };
        let verify = |focused: bool| -> Result<()> {
            gate.check(id)?;
            if proof.first()!=Some(&proof::fingerprint(&node)?) || GetForegroundWindow() != t.checked()? || bounds.right <= bounds.left || bounds.bottom <= bounds.top
                || GetAncestor(WindowFromPoint(point), GA_ROOT) != h
                || !node.CurrentBoundingRectangle().is_ok_and(|r| r == bounds)
                || !node.CurrentName().is_ok_and(|n| n.to_string() == name)
                || !node.CurrentControlType().is_ok_and(|kind| kind == UIA_EditControlTypeId)
                || !matches!(node.CurrentIsPassword(), Ok(BOOL(0)))
                || !matches!(node.CurrentIsOffscreen(), Ok(BOOL(0)))
                || !node.CurrentIsEnabled().is_ok_and(|v| v.as_bool())
                || (focused && !node.CurrentHasKeyboardFocus().is_ok_and(|v| v.as_bool())) {
                return Err("The search field is covered or focus changed.".into());
            }
            gate.check(id)
        };
        verify(false)?;
        if matches!(action, Action::SearchField { submit: false }) {
            window::glide(h, point, speed, gate, id)?;
            verify(false)?;
            let under=ui.ElementFromPoint(point).map_err(|_|"Search field is covered.")?;
            if !ui.CompareElements(&node,&under).is_ok_and(|b|b.as_bool()) {
                return Err("The pointer is over a different control.".into());
            }
            input::click(h,point,gate,id)?;
            std::thread::sleep(Duration::from_millis(65));
            verify(true)?;
            return Ok("Focused the search field".into());
        }
        verify(true)?;
        let value = node.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId)
            .map_err(|_| "This search field doesn’t support verified input.")?;
        let current = value.CurrentValue().map_err(|e| e.to_string())?.to_string();
        match action {
            Action::Type { text } if current.is_empty() && text.len() <= 500 && !text.chars().any(char::is_control) => {
                verify(true)?;
                value.SetValue(&windows::core::BSTR::from(text.as_str())).map_err(|e| e.to_string())?;
                if value.CurrentValue().is_ok_and(|v| v.to_string() == *text) {
                    Ok("Filled search field without submitting".into())
                } else { Err("Text could not be verified. Check the field.".into()) }
            }
            Action::SearchField { submit: true } if !current.trim().is_empty() => {
                if proof.get(1)!=Some(&current) {return Err("The search changed after review.".into());}
                verify(true)?;
                input::chord(h,&[VK_RETURN],gate,id)?;
                Ok("Sent Enter to the search field".into())
            }
            _ => Err("Type into an empty search field first. Use one short line.".into()),
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Area {
    Whole,
    Top,
    Bottom,
    Left,
    Right,
}
impl Area {
    fn bounds(self, width: i32, height: i32) -> (i32, i32, i32, i32) {
        let (x, y) = (width / 2, height / 2);
        match self {
            Self::Whole => (0, 0, width, height),
            Self::Top => (0, 0, width, y),
            Self::Bottom => (0, y, width, height - y),
            Self::Left => (0, 0, x, height),
            Self::Right => (x, 0, width - x, height),
        }
    }
}
pub fn observe(
    t: &Target,
    gate: &Gate,
    id: u64,
    image: bool,
    area: Area,
) -> Result<(Vec<String>, Option<Vec<u8>>)> {
    let h = t.checked()?;
    // A crop also excludes labels outside it. Only cropped OCR is supplied.
    let (_apt, ui) = automation()?;
    let mut names: Vec<String> = if image && area != Area::Whole {
        vec![]
    } else {
        controls(&ui, h, gate, id)?
            .into_iter()
            .map(|(n, _)| n)
            .take(70)
            .collect()
    };
    gate.check(id)?;
    t.checked()?;
    let original=input::frame(t)?;
    let pixels = if image { Some(capture(h, area)?) } else { None };
    if input::frame(t)?!=original {return Err("Window moved during capture. Try again.".into());}
    t.checked()?;
    gate.check(id)?;
    if let Some(data) = pixels.as_ref() {
        if let Ok(text) = read_pixels(data) {
            names.push(format!(
                "Visible text: {}",
                text.chars().take(1800).collect::<String>()
            ))
        }
    }
    Ok((names, pixels))
}
fn capture(h: HWND, area: Area) -> Result<Vec<u8>> {
    // Request only the selected client area. Never substitute a screen grab.
    let mut rect = RECT::default();
    unsafe { GetClientRect(h, &mut rect) }.map_err(|e| e.to_string())?;
    let (w, hgt) = (rect.right, rect.bottom);
    if w < 1 || hgt < 1 || w > 7680 || hgt > 4320 {
        return Err("Resize the window to capture it.".into());
    }
    let mut bytes = vec![0u8; (w * hgt * 4) as usize];
    let lines = unsafe {
        let source = GetDC(Some(h));
        if source.is_invalid() {
            return Err("Capture unavailable".into());
        }
        let dc = CreateCompatibleDC(Some(source));
        let bmp = CreateCompatibleBitmap(source, w, hgt);
        let _ = ReleaseDC(Some(h), source);
        let mut count = 0;
        if !dc.is_invalid() && !bmp.is_invalid() {
            let prev = SelectObject(dc, bmp.into());
            let ok = PrintWindow(h, dc, PRINT_WINDOW_FLAGS(3)).as_bool();
            SelectObject(dc, prev);
            if ok {
                let mut info = BITMAPINFO::default();
                info.bmiHeader = BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w,
                    biHeight: -hgt,
                    biPlanes: 1,
                    biBitCount: 32,
                    ..Default::default()
                };
                count = GetDIBits(
                    dc,
                    bmp,
                    0,
                    hgt as u32,
                    Some(bytes.as_mut_ptr().cast()),
                    &mut info,
                    DIB_RGB_COLORS,
                );
            }
        }
        if !bmp.is_invalid() {
            let _ = DeleteObject(bmp.into());
        }
        if !dc.is_invalid() {
            let _ = DeleteDC(dc);
        }
        count
    };
    if lines != hgt || bytes.iter().all(|&v| v == 0) {
        return Err(
            "This window cannot be captured. Switch off image access to use control labels.".into(),
        );
    }
    let stride = w as usize * 4;
    let (x, y, w, hgt) = area.bounds(w, hgt);
    if w < 1 || hgt < 1 {
        return Err("Selected region is empty.".into());
    }
    // An explicitly selected crop gets a fresh, higher-detail pass.
    let limit=if area==Area::Whole {1280}else{1600};
    let step = ((w.max(hgt) + limit-1) / limit) as usize;
    let mut rgb = Vec::new();
    for row in bytes
        .chunks_exact(stride)
        .skip(y as usize)
        .take(hgt as usize)
        .step_by(step)
    {
        for px in row
            .chunks_exact(4)
            .skip(x as usize)
            .take(w as usize)
            .step_by(step)
        {
            rgb.extend([px[2], px[1], px[0]])
        }
    }
    let mut data = Vec::new();
    let mut encoder = png::Encoder::new(
        &mut data,
        (w as u32).div_ceil(step as u32),
        (hgt as u32).div_ceil(step as u32),
    );
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    encoder
        .write_header()
        .and_then(|mut out| out.write_image_data(&rgb))
        .map_err(|e| e.to_string())?;
    Ok(data)
}
pub fn system(name: &str) -> Result<Command> {
    let mut buf = [0u16; 512];
    let n = unsafe { GetSystemDirectoryW(Some(&mut buf)) } as usize;
    if n == 0 || n >= buf.len() {
        return Err("System directory unavailable.".into());
    }
    Ok(Command::new(
        PathBuf::from(String::from_utf16_lossy(&buf[..n])).join(name),
    ))
}
fn open(uri: &str) -> Result<String> {
    let code = unsafe {
        ShellExecuteW(
            None,
            PCWSTR::null(),
            &HSTRING::from(uri),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    if code.0 as isize <= 32 {
        return Err("Windows could not open this address.".into());
    }
    Ok("Windows accepted the request. Check the destination in the opened app.".into())
}
fn start_program(app: &str, url: Option<&str>, gate: &Gate, id: u64) -> Result<String> {
    use windows::Win32::UI::Shell::*;
    let relative = match app {
        "Browser" => {
            let url = url.ok_or("Missing website.")?;
            open(url)?;
            return Ok(format!("Sent {} to your browser", url[8..].split('/').next().unwrap_or("site")));
        }
        "Brave" => "BraveSoftware/Brave-Browser/Application/brave.exe",
        "VS Code" => "Microsoft VS Code/Code.exe",
        "Word" => "Microsoft Office/root/Office16/WINWORD.EXE",
        "Excel" => "Microsoft Office/root/Office16/EXCEL.EXE",
        "PowerPoint" => "Microsoft Office/root/Office16/POWERPNT.EXE",
        "Spotify" => "Spotify/Spotify.exe",
        "Chrome" => "Google/Chrome/Application/chrome.exe",
        "Edge" => "Microsoft/Edge/Application/msedge.exe",
        "Firefox" => "Mozilla Firefox/firefox.exe",
        _ => return Err("Unsupported browser.".into()),
    };
    for folder in [
        FOLDERID_ProgramFiles,
        FOLDERID_ProgramFilesX86,
        FOLDERID_LocalAppData,
        FOLDERID_RoamingAppData,
    ] {
        let directory = unsafe {
            let Ok(raw) = SHGetKnownFolderPath(&folder, KF_FLAG_DEFAULT, None) else {
                continue;
            };
            let path = raw.to_string();
            CoTaskMemFree(Some(raw.0.cast()));
            path.map_err(|e| e.to_string())?
        };
        let mut exe = PathBuf::from(&directory).join(relative);
        if app == "VS Code" && folder == FOLDERID_LocalAppData {
            exe = PathBuf::from(&directory).join("Programs").join(relative);
        }
        if !exe.is_file() {
            continue;
        }
        gate.check(id)?;
        let mut command = Command::new(exe);
        if let Some(address) = url { command.arg(address); }
        command.spawn().map_err(|e| e.to_string())?;
        return Ok(if let Some(address) = url {
            format!("Sent {} to {app}", address[8..].split('/').next().unwrap_or("site"))
        } else {
            format!("Started {app}")
        });
    }
    Err(format!("Couldn’t find {app} in the standard install locations."))
}
fn launch(app: &str, gate: &Gate, id: u64) -> Result<String> {
    gate.check(id)?;
    if let Some(uri) = crate::places::address(app) {
        open(uri).map_err(|_| format!("Windows couldn’t open {app}. Check that it’s available."))?;
        return Ok(format!("Asked Windows to open {app}"));
    }
    let name = match app {
        "Settings" => return open("ms-settings:"),
        "File Explorer" => return open("shell:MyComputerFolder"),
        "Calculator" => "calc.exe",
        "Notepad" => "notepad.exe",
        "Paint" => "mspaint.exe",
        "Snipping Tool" => "SnippingTool.exe",
        "Task Manager" => "Taskmgr.exe",
        _ => return start_program(app,None,gate,id),
    };
    let mut cmd = system(name)?;
    gate.check(id)?;
    cmd.spawn().map_err(|e| e.to_string())?;
    Ok(format!("Started {app}"))
}
// Wait for a control to appear after a user-approved click. Do not
// reuse a UIA element or screen coordinate across steps or reviews.
pub fn wait_control(t: &Target, label: &str, gate: &Gate, id: u64) -> Result<()> {
    let (_apt, ui) = automation()?;
    let start = std::time::Instant::now();
    loop {
        gate.check(id)?;
        let items = controls(&ui, t.checked()?, gate, id)?;
        let mut found = items
            .iter()
            .filter(|(name, _)| name.eq_ignore_ascii_case(label));
        if let Some((_, node)) = found.next() {
            if found.next().is_some() {
                return Err("Several controls match. Stopped before the next click.".into());
            }
            unsafe {
                if node.CurrentIsEnabled().is_ok_and(|b| b.as_bool())
                    && node
                        .GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId)
                        .is_ok()
                {
                    t.checked()?;
                    return gate.check(id);
                }
            }
        }
        if start.elapsed() >= Duration::from_millis(1600) {
            return Err(format!("Could not verify “{label}” in this window."));
        }
        std::thread::sleep(Duration::from_millis(70));
    }
}

pub fn execute(
    proof:&crate::controller::Evidence,
    batch:usize,
    background: bool,
    action: Action,
    target: Option<Target>,
    dir: Option<PathBuf>,
    speed: u32,
    gate: &Gate,
    id: u64,
) -> Result<String> {
    gate.check(id)?;
    action.validate()?;
    match action {
        Action::Input {gesture,..} => input::run(&target.ok_or("Choose a window.")?,&gesture,proof,speed,gate,id),
        Action::Answer { text } => Ok(text),
        Action::Switch { app } => {
            let t = target.ok_or("No target window.")?;
            let h = HWND(t.id as _);
            if t.app != app || identify(h).as_ref() != Some(&t) {
                return Err("The target changed.".into());
            }
            if unsafe { IsIconic(h) }.as_bool() {
                window::execute_window(crate::core::WindowOp::Restore, t.clone(), 0, gate, id)?;
            }
            gate.check(id)?;
            unsafe {
                let _ = SetForegroundWindow(t.checked()?);
                if GetForegroundWindow() != h {
                    return Err("Windows blocked the switch.".into());
                }
            }
            Ok(format!("Switched to {app}"))
        }
        Action::Window { op } => window::control(
            op,
            target.ok_or("No active window.")?,
            speed,
            gate,
            id,
            background,
        ),
        Action::Launch { app } => launch(&app,gate,id),
        Action::Installed { app } => programs::launch(&app,gate,id),
        Action::Browse { url } => {
            open(&url)?;
            Ok(format!("Sent {} to your browser", url[8..].split('/').next().unwrap_or("site")))
        }
        Action::Browser { app, url } => start_program(&app, Some(&url), gate, id),
        Action::Note { name, text } => {
            let dir = dir.ok_or("Choose a destination first.")?;
            let path = save_new(&dir, &name, &text)?;
            if gate.check(id).is_err() {
                return Ok(format!(
                    "Saved and verified {}. Stopped before opening.",
                    path.display()
                ));
            }
            Ok(format!("Saved and verified {}", path.display()))
        }
        other => {
            let t = target.ok_or("Choose a window.")?;
            if matches!(other, Action::SearchField { .. } | Action::Type { .. }) && t.app != "Notepad" {
                return search_control(&t, &other, &proof.controls, speed, gate, id);
            }
            let h = t.checked()?;
            let (_apt, ui) = automation()?;
            let items = if matches!(other, Action::Type { .. }) {
                vec![]
            } else {
                controls(&ui, h, gate, id)?
            };
            gate.check(id)?;
            t.checked()?;
            match other {
                Action::Inspect {} => Ok(if items.is_empty() {
                    "No visible controls exposed by this window.".into()
                } else {
                    items
                        .into_iter()
                        .map(|(s, _)| s)
                        .collect::<Vec<_>>()
                        .join(" · ")
                }),
                Action::Click { label } => unsafe {
                    let mut matches = items.iter().filter(|(s, _)| s.eq_ignore_ascii_case(&label));
                    let (_, node) = matches
                        .next()
                        .ok_or("No matching visible control. Inspect the window first.")?;
                    if matches.next().is_some() {
                        return Err("Several controls match. Select a unique label.".into());
                    }
                    if proof.controls.first()!=Some(&proof::fingerprint(node)?) {return Err("Control changed.".into());}
                    if background {
                        let pat = node.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId)
                            .map_err(|_| "This control doesn’t support background clicks.")?;
                        gate.check(id)?;
                        t.checked()?;
                        if !node
                            .CurrentName()
                            .is_ok_and(|s| s.to_string().eq_ignore_ascii_case(&label))
                            || !node.CurrentIsEnabled().is_ok_and(|v| v.as_bool())
                            || !node.CurrentIsPassword().is_ok_and(|v| !v.as_bool())
                        {
                            return Err("Control changed. Background click cancelled.".into());
                        }
                        pat.Invoke().map_err(|e| e.to_string())?;
                        return Ok(format!("Invoked “{label}” with Windows accessibility."));
                    }
                    let _ = SetForegroundWindow(h);
                    std::thread::sleep(Duration::from_millis(48));
                    t.checked()?;
                    gate.check(id)?;
                    if GetForegroundWindow() != h
                        || node
                            .CurrentName()
                            .map(|s| s.to_string())
                            .unwrap_or_default()
                            .to_lowercase()
                            != label.to_lowercase()
                    {
                        return Err("Target changed. Click cancelled.".into());
                    }
                    {
                        let rect = node
                            .CurrentBoundingRectangle()
                            .map_err(|_| "Control position unavailable.")?;
                        if rect.right <= rect.left || rect.bottom <= rect.top {
                            return Err("Control is no longer visible.".into());
                        }
                        let point = POINT {
                            x: (rect.left + rect.right) / 2,
                            y: (rect.top + rect.bottom) / 2,
                        };
                        if GetAncestor(WindowFromPoint(point), GA_ROOT) != h {
                            return Err("Control is covered.".into());
                        }
                        window::glide(h, point, speed, gate, id)?;
                        t.checked()?;
                        let current = node
                            .CurrentBoundingRectangle()
                            .map_err(|_| "Control moved.")?;
                        if current != rect
                            || GetForegroundWindow() != h
                            || GetAncestor(WindowFromPoint(point), GA_ROOT) != h
                            || !node
                                .CurrentName()
                                .is_ok_and(|s| s.to_string().eq_ignore_ascii_case(&label))
                            || !node.CurrentIsEnabled().is_ok_and(|v| v.as_bool())
                        {
                            return Err("Control changed. Click cancelled.".into());
                        }
                        let under=ui.ElementFromPoint(point).map_err(|_|"Control is covered.")?;
                        if !ui.CompareElements(node,&under).is_ok_and(|b|b.as_bool()) ||
                            proof.controls.first()!=Some(&proof::fingerprint(node)?) || input::frame(&t)?!=proof.frame {
                            return Err("The target under the pointer changed.".into());
                        }
                        input::click(h,point,gate,id)?;
                    }
                    Ok(format!("Clicked “{label}”. Check the result in {}.", t.app))
                },
                Action::Type { text } if t.app == "Notepad" => unsafe {
                    let _ = SetForegroundWindow(h);
                    std::thread::sleep(Duration::from_millis(120));
                    let edit = ui.GetFocusedElement().map_err(|e| e.to_string())?;
                    let child = edit
                        .CurrentNativeWindowHandle()
                        .map_err(|e| e.to_string())?;
                    let mut class = [0u16; 80];
                    let len = GetClassNameW(child, &mut class);
                    let typ = String::from_utf16_lossy(&class[..len as usize]).to_ascii_lowercase();
                    let mut length = 0usize;
                    if SendMessageTimeoutW(
                        child,
                        WM_GETTEXTLENGTH,
                        WPARAM(0),
                        LPARAM(0),
                        SMTO_ABORTIFHUNG,
                        300,
                        Some(&mut length),
                    )
                    .0 == 0
                        || length != 0
                        || !matches!(typ.as_str(), "edit" | "richeditd2dpt" | "richedit50w")
                        || GetAncestor(child, GA_ROOT) != h
                        || !matches!(edit.CurrentIsPassword(), Ok(BOOL(0)))
                        || (typ == "edit" && GetParent(child).ok() != Some(h))
                    {
                        return Err("Focus a blank Notepad document first.".into());
                    }
                    t.checked()?;
                    let literal=normalized(&text).replace('\n', if typ=="edit" {"\r\n"} else {"\r"});
                    let parts=literal_chunks(&literal,batch.clamp(16,512));
                    let initial=window::last_input()?;
                    let focused=|| {
                        GetForegroundWindow()==h && GetAncestor(child,GA_ROOT)==h
                            && window::last_input()==Ok(initial)
                            && matches!(edit.CurrentIsPassword(),Ok(BOOL(0)))
                            && edit.CurrentHasKeyboardFocus().is_ok_and(|v|v.as_bool())
                    };
                    let mut sent=0;
                    let mut expected=String::with_capacity(literal.len());
                    let mut buffer=vec![0u16;text.len()*2+3];
                    for part in parts {
                        gate.check(id).map_err(|_|format!("Stopped after {sent} characters. Check the editor."))?;
                        if !focused() {return Err(format!("Typing paused after {sent} characters. Check the editor."));}
                        let data:Vec<_>=part.encode_utf16().chain(Some(0)).collect();
                        gate.check(id)?;
                        // A timeout can occur after the editor accepted text.
                        // Never send a chunk twice. Only retry the read.
                        let acknowledged=SendMessageTimeoutW(child,0x00c2,WPARAM(1),LPARAM(data.as_ptr() as isize),
                            SMTO_ABORTIFHUNG,300,None).0!=0;
                        expected.push_str(part);
                        let deadline=std::time::Instant::now()+Duration::from_millis(1200);
                        loop {
                            gate.check(id)?;
                            if !focused() {return Err(format!("Verified {sent} characters before focus or input changed. Check the last insertion."));}
                            let mut n=0usize;
                            let read=SendMessageTimeoutW(child,WM_GETTEXT,WPARAM(buffer.len()),
                                LPARAM(buffer.as_mut_ptr() as isize),SMTO_ABORTIFHUNG,100,Some(&mut n)).0!=0;
                            if read {
                                if prefix_matches(&expected,&buffer,n) {break;}
                                if acknowledged {return Err(format!("Text changed after {sent} verified characters. Check the document."));}
                            }
                            if std::time::Instant::now()>=deadline {
                                return Err(format!("Verified {sent} characters. The editor stopped responding. Check the last insertion."));
                            }
                            std::thread::sleep(Duration::from_millis(15));
                        }
                        sent+=normalized(part).chars().count();
                    }
                    gate.check(id)?;
                    if !focused() || normalized(&expected)!=normalized(&text) {
                        return Err("Check the editor before continuing.".into());
                    }
                    Ok("Verified the text in Notepad. Review before saving.".into())
                },
                _ => Err("Typing is limited to a blank Notepad document.".into()),
            }
        }
    }
}

fn prefix_matches(expected:&str,buf:&[u16],n:usize)->bool {
    // Reserve space beyond the longest possible expected value. A truncated
    // reply, a replacement character from invalid UTF-16 or extra text fails.
    n<buf.len().saturating_sub(1) && String::from_utf16(&buf[..n]).is_ok_and(|s|normalized(&s)==normalized(expected))
}
fn literal_chunks(mut s:&str,limit:usize)->Vec<&str>{
    let mut pieces=Vec::new();
    while !s.is_empty() {
        let mut end=s.char_indices().nth(limit.max(2)).map_or(s.len(),|(i,_)|i);
        if s[..end].ends_with('\r') && s[end..].starts_with('\n') {end-=1;}
        pieces.push(&s[..end]);
        s=&s[end..];
    }
    pieces
}
fn normalized(s: &str) -> String {
    s.replace("\r\n", "\n").replace('\r', "\n")
}

#[cfg(test)]
pub(crate) static DESKTOP_TEST:std::sync::Mutex<()>=std::sync::Mutex::new(());
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn incomplete_duplicate_or_invalid_text_blocks_continuation() {
        let expected="Line one\rسلام 😊";
        for (value,ok) in [("Line one\r\nسلام 😊",true), ("Line one",false),
            ("Line one\rسلام 😊😊",false),("Line one\rسلام 😃",false)] {
            let mut buf=value.encode_utf16().collect::<Vec<_>>();
            let n=buf.len();
            buf.extend([0,0]);
            assert_eq!(prefix_matches(expected,&buf,n),ok);
            assert!(!prefix_matches(expected,&buf[..n+1],n));
        }
        assert!(!prefix_matches("�",&[0xd800,0,0],1));
    }
    #[test]
    fn unicode_chunks_preserve_line_breaks_and_literals() {
        let text="آپ 😊\r\nC++\t& ‘quoted’\n".repeat(90);
        for size in [2,16,64,512] {
            let chunks=literal_chunks(&text,size);
            assert_eq!(chunks.concat(),text);
            assert!(!chunks.iter().any(|s|s.ends_with('\r')));
        }
    }
    #[test]
    fn search_labels_exclude_passwords_and_address_bars() {
        assert!(search_label("Search YouTube"));
        for label in ["Password", "Address and search bar", "Search and send", "Search password", ""] {
            assert!(!search_label(label));
        }
    }
    #[test]
    fn disposable_editor_receives_only_reviewed_unicode() {
        if std::env::var_os("DEFRI_TEST_WAV").is_none() || std::env::var_os("GITHUB_ACTIONS").is_none() {return;}
        let _desktop=DESKTOP_TEST.lock().unwrap_or_else(|e|e.into_inner());
        // Only the newly spawned process is eligible. Never use an existing
        // document, another foreground app or a fallback from the window list.
        let mut editor=system("notepad.exe").unwrap().spawn().unwrap();
        let pid=editor.id();
        let check=(||->Result<String>{
            let t=(0..100).find_map(|_|{
                std::thread::sleep(Duration::from_millis(50));
                list().into_iter().find(|t|t.pid==pid && t.app=="Notepad")
            }).ok_or("Disposable Notepad did not open in its own process.")?;
            let gate=Gate::default();
            let id=gate.start();
            let literal="Line one 😊\nسلام. Do not submit.\n".repeat(32);
            let steps=crate::route::Request::new(&format!("Open Notepad and type {literal}")).direct()?.unwrap();
            let mut task=crate::controller::Task::new(id,Default::default());
            task.authorize(&gate,0,Default::default())?;
            let observed=proof::verify(&steps[0],None,"Editor launched".into(),true,&gate,id)?;
            if observed.target.as_ref()!=Some(&t){return Err("Unexpected editor target.".into());}
            let evidence=proof::evidence(&steps[1],Some(&t),&gate,id)?;
            task.advance(observed.status,evidence.clone())?;
            task.authorize(&gate,1,evidence)?;
            let start=std::time::Instant::now();
            let message=execute(&task.evidence,64,false,steps[1].clone(),Some(t.clone()),None,100,&gate,id)?;
            if !message.starts_with("Verified") {return Err("No readback.".into());}
            let elapsed=start.elapsed().as_millis();
            gate.start();
            assert!(execute(&task.evidence,64,false,steps[1].clone(),Some(t),None,100,&gate,id).is_err());
            Ok(format!("Verified {} characters in a disposable Notepad window in {elapsed} ms",literal.chars().count()))
        })();
        let _=editor.kill();
        let _=editor.wait();
        let path=std::path::PathBuf::from(std::env::var_os("DEFRI_TEST_WAV").unwrap());
        std::fs::write(path.with_extension("editor.txt"),check.unwrap()).unwrap();
    }
    #[test]
    fn captures_only_a_test_window() {
        let _desktop=DESKTOP_TEST.lock().unwrap_or_else(|e|e.into_inner());
        use windows::core::w;
        // Standard Windows control in this process, with no access to other windows.
        unsafe {
            let window = CreateWindowExW(
                WS_EX_NOACTIVATE,
                w!("BUTTON"),
                w!("Defri capture test"),
                WS_POPUP | WS_VISIBLE,
                0,
                0,
                240,
                90,
                None,
                None,
                None,
                None,
            )
            .unwrap();
            let result = capture(window, Area::Whole);
            let half = capture(window, Area::Right).unwrap();
            let half = png::Decoder::new(std::io::Cursor::new(half))
                .read_info()
                .unwrap();
            assert_eq!((half.info().width, half.info().height), (120, 90));
            DestroyWindow(window).unwrap();
            let bytes = result.unwrap();
            let decoder = png::Decoder::new(std::io::Cursor::new(bytes))
                .read_info()
                .unwrap();
            assert_eq!((decoder.info().width, decoder.info().height), (240, 90));
        }
    }
    #[test]
    fn rejects_stale_window() {
        let stale = Target {
            id: 0,
            pid: 0,
            app: "Notepad".into(),
            title: "Missing".into(),
        };
        assert!(stale.checked().is_err());
    }
    #[test]
    fn win32_paths_and_line_endings() {
        let executable = system("notepad.exe").unwrap();
        assert!(Path::new(executable.get_program()).is_absolute());
        assert_eq!(normalized("a\r\nb\rc"), "a\nb\nc");
    }
}

fn read_pixels(bytes: &[u8]) -> windows::core::Result<String> {
    use windows::{
        Graphics::Imaging::BitmapDecoder,
        Media::Ocr::OcrEngine,
        Storage::Streams::{DataWriter, InMemoryRandomAccessStream},
    };
    let stream = InMemoryRandomAccessStream::new()?;
    let writer = DataWriter::CreateDataWriter(&stream.GetOutputStreamAt(0)?)?;
    writer.WriteBytes(bytes)?;
    writer.StoreAsync()?.get()?;
    stream.Seek(0)?;
    let bitmap = BitmapDecoder::CreateAsync(&stream)?
        .get()?
        .GetSoftwareBitmapAsync()?
        .get()?;
    Ok(OcrEngine::TryCreateFromUserProfileLanguages()?
        .RecognizeAsync(&bitmap)?
        .get()?
        .Text()?
        .to_string())
}

pub fn locate(t: &Target, label: &str, gate: &Gate, id: u64) -> Result<RECT> {
    let h = t.checked()?;
    let (_apt, ui) = automation()?;
    let items = controls(&ui, h, gate, id)?;
    let mut matches = items.iter().filter(|(s, _)| s.eq_ignore_ascii_case(label));
    let (_, node) = matches
        .next()
        .ok_or("No matching control. Try Inspect window for available names.")?;
    if matches.next().is_some() {
        return Err("More than one control has that name.".into());
    }
    t.checked()?;
    let r = unsafe { node.CurrentBoundingRectangle() }.map_err(|e| e.to_string())?;
    if r.right <= r.left
        || r.bottom <= r.top
        || unsafe {
            GetAncestor(
                WindowFromPoint(POINT {
                    x: (r.left + r.right) / 2,
                    y: (r.top + r.bottom) / 2,
                }),
                GA_ROOT,
            )
        } != h
    {
        return Err("The control is covered. Bring the window into view.".into());
    }
    Ok(r)
}

// Watch the selected client area, never the whole desktop. Hash a sparse grid
// in place, retaining only a change token between samples.
pub fn signature(t: &Target, area: Area) -> Result<String> {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let h = t.checked()?;
    let mut hash = DefaultHasher::new();
    unsafe {
        let mut r = RECT::default();
        GetClientRect(h, &mut r).map_err(|e| e.to_string())?;
        let (x, y, width, height) = area.bounds(r.right, r.bottom);
        (r.right, r.bottom).hash(&mut hash);
        let src = GetDC(Some(h));
        if src.is_invalid() {
            return Err("Window unavailable.".into());
        }
        let dc = CreateCompatibleDC(Some(src));
        let bmp = CreateCompatibleBitmap(src, 40, 24);
        let mut ok = false;
        if !dc.is_invalid() && !bmp.is_invalid() {
            let prev = SelectObject(dc, bmp.into());
            SetStretchBltMode(dc, HALFTONE);
            ok = StretchBlt(dc, 0, 0, 40, 24, Some(src), x, y, width, height, SRCCOPY).as_bool();
            SelectObject(dc, prev);
            if ok {
                let mut pixels = [0u32; 40 * 24];
                let mut info = BITMAPINFO::default();
                info.bmiHeader = BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: 40,
                    biHeight: 24,
                    biPlanes: 1,
                    biBitCount: 32,
                    ..Default::default()
                };
                ok = GetDIBits(
                    dc,
                    bmp,
                    0,
                    24,
                    Some(pixels.as_mut_ptr().cast()),
                    &mut info,
                    DIB_RGB_COLORS,
                ) == 24;
                for pixel in pixels {
                    (pixel & 0xf0f0f0).hash(&mut hash);
                }
            }
        }
        if !bmp.is_invalid() {
            let _ = DeleteObject(bmp.into());
        }
        if !dc.is_invalid() {
            let _ = DeleteDC(dc);
        }
        let _ = ReleaseDC(Some(h), src);
        if !ok {
            return Err("Could not track changes.".into());
        }
    }
    t.checked()?;
    Ok(format!("{:x}", hash.finish()))
}

pub fn speak(text: &str, rate: i32, gate: &Gate, id: u64) -> Result<()> {
    use windows::Win32::Media::Speech::*;
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED)
            .ok()
            .map_err(|e| e.to_string())?;
        let _apt = Apartment;
        let voice: ISpVoice = CoCreateInstance(&SpVoice, None, CLSCTX_INPROC_SERVER)
            .map_err(|_| "Windows voice unavailable.")?;
        let _ = voice.SetRate(rate.clamp(-3, 4));
        gate.check(id)?;
        voice
            .Speak(
                &HSTRING::from(text),
                (SPF_ASYNC.0 | SPF_IS_NOT_XML.0) as u32,
                None,
            )
            .map_err(|_| "Check the Windows speech output device.")?;
        for _ in 0..1800 {
            std::thread::sleep(Duration::from_millis(45));
            let mut status = SPVOICESTATUS::default();
            voice
                .GetStatus(&mut status, std::ptr::null_mut())
                .map_err(|e| e.to_string())?;
            if status.dwRunningState == SPRS_DONE.0 as u32 {
                return Ok(());
            }
            if gate.check(id).is_err() {
                break;
            }
        }
        let _ = voice.Speak(PCWSTR::null(), SPF_PURGEBEFORESPEAK.0 as u32, None);
        Ok(())
    }
}
