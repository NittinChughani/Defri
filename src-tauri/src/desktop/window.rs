//! Window management is deliberately separate from reading window content.
use super::*;
use crate::core::WindowOp;
use std::sync::Mutex;
use windows::Win32::UI::{
    Input::KeyboardAndMouse::*,
    Shell::{DefSubclassProc, SetWindowSubclass},
};

static PREVIOUS: Mutex<Option<(isize, u32)>> = Mutex::new(None);
static MINIMIZED: Mutex<Option<Target>> = Mutex::new(None);

fn identity(h: HWND) -> Option<(isize, u32)> {
    let mut pid = 0;
    unsafe {
        GetWindowThreadProcessId(h, Some(&mut pid));
    }
    (pid != 0 && pid != std::process::id()).then_some((h.0 as isize, pid))
}
fn remember(h: HWND) {
    if let Some(pair) = identity(h) {
        *PREVIOUS.lock().unwrap() = Some(pair);
    }
}
pub fn remember_foreground() {
    remember(unsafe { GetForegroundWindow() });
}
pub fn remember_activation(h: HWND) {
    // WM_ACTIVATE supplies the window losing focus when the bar is clicked.
    // Remember only the handle and PID. No polling, global hook or title history.
    unsafe extern "system" fn event(
        h: HWND,
        msg: u32,
        w: WPARAM,
        l: LPARAM,
        _: usize,
        _: usize,
    ) -> LRESULT {
        if msg == WM_MOUSEACTIVATE {
            // This precedes the WebView taking focus. WM_ACTIVATE alone may
            // carry a null previous HWND on transitions between input queues.
            remember_foreground();
        } else if msg == WM_ACTIVATE && w.0 & 0xffff != 0 {
            remember(HWND(l.0 as _));
        }
        DefSubclassProc(h, msg, w, l)
    }
    unsafe {
        let _ = SetWindowSubclass(h, Some(event), 77, 0);
    }
}
// Only compare the desktop session's most recent input timestamp. No
// keyboard content, mouse coordinates or input history are collected.
pub fn last_input() -> Result<u32> {
    let mut info = LASTINPUTINFO {
        cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32,
        ..Default::default()
    };
    unsafe { GetLastInputInfo(&mut info) }
        .ok()
        .map_err(|e| e.to_string())?;
    Ok(info.dwTime)
}
fn previous_window() -> Option<Target> {
    let pair = (*PREVIOUS.lock().ok()?)?;
    let h = HWND(pair.0 as _);
    if identity(h) != Some(pair) || unsafe {IsIconic(h)}.as_bool() {
        return None;
    }
    identify_window(h)
}

// Use the first eligible app behind the bar only when Defri itself owns focus.
// Never substitute some other window while an external app owns focus.
fn behind_bar() -> Option<Target> {
    unsafe extern "system" fn visit(h: HWND, data: LPARAM) -> BOOL {
        if IsIconic(h).as_bool() || GetWindowLongW(h, GWL_EXSTYLE) as u32
            & (WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0) != 0 {
            return BOOL(1);
        }
        if let Some(t) = identify_window(h) {
            *(data.0 as *mut Option<Target>) = Some(t);
            return BOOL(0);
        }
        BOOL(1)
    }
    let mut found: Option<Target> = None;
    unsafe { let _ = EnumWindows(Some(visit), LPARAM(&mut found as *mut _ as isize)); }
    found
}

pub fn foreground() -> Option<Target> {
    unsafe {
        let h = GetForegroundWindow();
        let mut pid = 0;
        GetWindowThreadProcessId(h, Some(&mut pid));
        if pid == std::process::id() {
            return previous_window().or_else(behind_bar);
        }
        if h.0.is_null() {
            return previous_window();
        }
        if IsIconic(h).as_bool() {return None;}
        let t = identify_window(h)?;
        remember(h);
        Some(t)
    }
}
fn identify_window(h: HWND) -> Option<Target> {
    let (id, pid) = identity(h)?;
    unsafe {
        use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
        let mut cloaked = 0u32;
        let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED,
            &mut cloaked as *mut u32 as _, std::mem::size_of::<u32>() as u32);
        if cloaked != 0 || h == GetShellWindow()
            || h == GetDesktopWindow()
            || !IsWindowVisible(h).as_bool()
            || !IsWindowEnabled(h).as_bool()
            || GetWindowLongW(h, GWL_STYLE) as u32 & WS_SYSMENU.0 == 0
        {
            return None;
        }
        if let Some(t) = identify(h) {
            return Some(t);
        }
        let mut title = [0u16; 512];
        let n = GetWindowTextW(h, &mut title);
        if n <= 0 {
            return None;
        }
        Some(Target {
            id,
            pid,
            app: "Window".into(),
            title: String::from_utf16_lossy(&title[..n as usize]),
        })
    }
}
pub fn resolve(op: WindowOp, selected: Option<Target>, active: Option<Target>) -> Result<Target> {
    if let Some(t) = selected {
        return Ok(t);
    }
    if op == WindowOp::Restore {
        if let Some(t) = MINIMIZED.lock().unwrap().as_ref() {
            if unsafe { IsIconic(HWND(t.id as _)) }.as_bool() {
                return Ok(t.clone());
            }
        }
    }
    let t = active.ok_or("No visible app window found. Name the app you want to control.")?;
    if foreground().as_ref() != Some(&t) {
        return Err("The active window changed. Try again.".into());
    }
    Ok(t)
}
fn check(t: &Target) -> Result<HWND> {
    let h = HWND(t.id as _);
    if identify_window(h).as_ref() != Some(t) {
        return Err("Window changed. Repeat the request.".into());
    }
    Ok(h)
}

fn navigate(
    op: WindowOp,
    t: &Target,
    h: HWND,
    gate: &Gate,
    id: u64,
    speed: u32,
    background: bool,
) -> Result<String> {
    use WindowOp::*;
    unsafe {
        if !matches!(op, Up | Down) && !matches!(t.app.as_str(), "Chrome" | "Edge" | "Firefox" | "Brave") {
            return Err("Tab and history controls need a supported browser.".into());
        }
        if background && !matches!(op, Up | Down) {
            return Err("This shortcut needs foreground control.".into());
        }
        if !background && GetForegroundWindow() != h {
            let _ = SetForegroundWindow(h);
        }
        if (!background && GetForegroundWindow() != h)
            || [VK_CONTROL, VK_SHIFT, VK_MENU, VK_LWIN, VK_RWIN, VK_ESCAPE]
                .iter()
                .any(|key| GetAsyncKeyState(key.0 as i32) < 0)
        {
            return Err("Focus the window and release the shortcut first.".into());
        }
        gate.check(id)?;
        if matches!(op, Up | Down) {
            let mut rect = RECT::default();
            GetClientRect(h, &mut rect).map_err(|e| e.to_string())?;
            let mut pt = POINT {
                x: rect.right / 2,
                y: rect.bottom / 2,
            };
            ClientToScreen(h, &mut pt).ok().map_err(|e| e.to_string())?;
            let child = WindowFromPoint(pt);
            if GetAncestor(child, GA_ROOT) != h {
                return Err("Window is covered.".into());
            }
            if !background && speed > 0 {
                glide(h, pt, speed, gate, id)?;
                if check(t)? != h || WindowFromPoint(pt) != child {
                    return Err("Scroll target changed.".into());
                }
            }
            gate.check(id)?;
            let delta = if op == Up { 360i32 } else { -360 };
            PostMessageW(
                Some(child),
                WM_MOUSEWHEEL,
                WPARAM((delta as u16 as usize) << 16),
                LPARAM(((pt.y as u16 as isize) << 16) | pt.x as u16 as isize),
            )
            .map_err(|e| e.to_string())?;
            return Ok("Scroll sent".into());
        }
        let chord: &[VIRTUAL_KEY] = match op {
            NextTab => &[VK_CONTROL, VK_TAB],
            PreviousTab => &[VK_CONTROL, VK_SHIFT, VK_TAB],
            NewTab => &[VK_CONTROL, VK_T],
            AddressBar => &[VK_CONTROL, VK_L],
            Find => &[VK_CONTROL, VK_F],
            Back => &[VK_MENU, VK_LEFT],
            Forward => &[VK_MENU, VK_RIGHT],
            ZoomIn => &[VK_CONTROL, VK_OEM_PLUS],
            ZoomOut => &[VK_CONTROL, VK_OEM_MINUS],
            ZoomReset => &[VK_CONTROL, VK_0],
            Top => &[VK_CONTROL, VK_HOME],
            Bottom => &[VK_CONTROL, VK_END],
            Reopen => &[VK_CONTROL, VK_SHIFT, VK_T],
            Reload => &[VK_CONTROL, VK_R],
            _ => return Err("Unsupported navigation.".into()),
        };
        let key = |v, flags| INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: v,
                    dwFlags: flags,
                    ..Default::default()
                },
            },
        };
        let inputs: Vec<_> = chord
            .iter()
            .map(|&v| key(v, KEYBD_EVENT_FLAGS(0)))
            .chain(chord.iter().rev().map(|&v| key(v, KEYEVENTF_KEYUP)))
            .collect();
        gate.check(id)?;
        if check(t)? != GetForegroundWindow()
            || SendInput(&inputs, std::mem::size_of::<INPUT>() as i32) != inputs.len() as u32
        {
            return Err("Browser shortcut interrupted.".into());
        }
        Ok("Browser shortcut sent".into())
    }
}
// Only travel to a caption button that Windows can identify and hit-test.
// Custom title bars still use the native command, never a guessed click.
fn caption(h: HWND, op: WindowOp) -> Option<POINT> {
    unsafe {
        if GetForegroundWindow() != h || IsIconic(h).as_bool() {
            return None;
        }
        let (index, code) = match op {
            WindowOp::Minimize => (2, HTMINBUTTON),
            WindowOp::Maximize if !IsZoomed(h).as_bool() => (3, HTMAXBUTTON),
            WindowOp::Restore if IsZoomed(h).as_bool() => (3, HTMAXBUTTON),
            WindowOp::Close => (5, HTCLOSE),
            _ => return None,
        };
        let mut bar = TITLEBARINFOEX {
            cbSize: std::mem::size_of::<TITLEBARINFOEX>() as u32,
            ..Default::default()
        };
        if SendMessageTimeoutW(
            h,
            WM_GETTITLEBARINFOEX,
            WPARAM(0),
            LPARAM(&mut bar as *mut _ as isize),
            SMTO_ABORTIFHUNG,
            50,
            None,
        )
        .0 == 0
        {
            return None;
        }
        let r = bar.rgrect[index];
        if r.right <= r.left || r.bottom <= r.top {
            return None;
        }
        let pt = POINT {
            x: r.left.midpoint(r.right),
            y: r.top.midpoint(r.bottom),
        };
        if GetAncestor(WindowFromPoint(pt), GA_ROOT) != h {
            return None;
        }
        let mut result = 0;
        let packed = LPARAM(((pt.y as u16 as isize) << 16) | pt.x as u16 as isize);
        if SendMessageTimeoutW(
            h,
            WM_NCHITTEST,
            WPARAM(0),
            packed,
            SMTO_ABORTIFHUNG,
            50,
            Some(&mut result),
        )
        .0 == 0
            || result != code as usize
        {
            return None;
        }
        Some(pt)
    }
}
pub fn execute_window(op: WindowOp, t: Target, speed: u32, gate: &Gate, id: u64) -> Result<String> {
    control(op, t, speed, gate, id, false)
}
pub fn control(
    op: WindowOp,
    t: Target,
    speed: u32,
    gate: &Gate,
    id: u64,
    background: bool,
) -> Result<String> {
    use WindowOp::*;
    let h = check(&t)?;
    gate.check(id)?;
    unsafe {
        let was_minimized = IsIconic(h).as_bool();
        if was_minimized && op != Restore {
            return Err("Window already minimized.".into());
        }
        if op.navigation() {
            return navigate(op, &t, h, gate, id, speed, background);
        }
        if background {
            let supported = match op {
                Minimize => true,
                Restore => was_minimized,
                Left | Right | Shrink | Center => !IsZoomed(h).as_bool(),
                _ => false,
            };
            if !supported {
                return Err("This operation needs foreground control. Nothing was changed.".into());
            }
        } else if speed > 0 && !was_minimized {
            if GetForegroundWindow() != h && foreground().as_ref() == Some(&t) {
                let _ = SetForegroundWindow(h);
            }
            if let Some(pt) = caption(h, op) {
                glide(h, pt, speed, gate, id)?;
                if check(&t)? != h || caption(h, op) != Some(pt) {
                    return Err("Window moved. Action cancelled.".into());
                }
            }
        }
        gate.check(id)?;
        if op == Close {
            PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0)).map_err(|e| e.to_string())?;
            return Ok("Close requested. Check the app for unsaved work.".into());
        }
        let style = GetWindowLongW(h, GWL_STYLE) as u32;
        let required = match op {
            Minimize => WS_MINIMIZEBOX,
            Maximize => WS_MAXIMIZEBOX,
            Left | Right | Shrink => WS_THICKFRAME,
            _ => WINDOW_STYLE(0),
        };
        if style & required.0 != required.0 {
            return Err("This window does not support that change.".into());
        }
        let show = match op {
            Minimize if background => SW_SHOWMINNOACTIVE,
            Restore if background => SW_SHOWNOACTIVATE,
            Minimize => SW_MINIMIZE,
            Maximize => SW_MAXIMIZE,
            _ => SW_RESTORE,
        };
        if (!background || matches!(op, Minimize | Restore)) && !ShowWindowAsync(h, show).as_bool()
        {
            return Err("Windows declined the request.".into());
        }
        for _ in 0..60 {
            gate.check(id)?;
            if identity(h) != Some((t.id, t.pid)) {
                return Err("Window closed.".into());
            }
            let minimized = IsIconic(h).as_bool();
            let maximized = IsZoomed(h).as_bool();
            if op == Minimize && minimized {
                *MINIMIZED.lock().unwrap() = Some(t);
                return Ok("Window minimized".into());
            }
            if op == Maximize && maximized {
                return Ok("Window maximized".into());
            }
            if op == Restore && !minimized && (!maximized || was_minimized) {
                *MINIMIZED.lock().unwrap() = None;
                return Ok("Window restored".into());
            }
            if !minimized && !maximized {
                if matches!(op, Left | Right | Center | Shrink) {
                    let mut info = MONITORINFO {
                        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                        ..Default::default()
                    };
                    GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut info)
                        .ok()
                        .map_err(|e| e.to_string())?;
                    let r = info.rcWork;
                    let mut current = RECT::default();
                    GetWindowRect(h, &mut current).map_err(|e| e.to_string())?;
                    let (w, hgt) = (r.right - r.left, r.bottom - r.top);
                    let (x, y, width, height) = match op {
                        Shrink => {
                            let cw = ((current.right - current.left) * 4 / 5).max(200).min(w);
                            let ch = ((current.bottom - current.top) * 4 / 5).max(120).min(hgt);
                            (
                                (current.left + (current.right - current.left - cw) / 2)
                                    .clamp(r.left, r.right - cw),
                                (current.top + (current.bottom - current.top - ch) / 2)
                                    .clamp(r.top, r.bottom - ch),
                                cw,
                                ch,
                            )
                        }
                        Left => (r.left, r.top, w / 2, hgt),
                        Right => (r.left + w / 2, r.top, w - w / 2, hgt),
                        _ => {
                            let cw = current.right - current.left;
                            let ch = current.bottom - current.top;
                            (r.left + (w - cw) / 2, r.top + (hgt - ch) / 2, cw, ch)
                        }
                    };
                    gate.check(id)?;
                    SetWindowPos(
                        check(&t)?,
                        None,
                        x,
                        y,
                        width,
                        height,
                        SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS,
                    )
                    .map_err(|e| e.to_string())?;
                    for _ in 0..30 {
                        gate.check(id)?;
                        GetWindowRect(h, &mut current).map_err(|e| e.to_string())?;
                        if (current.left - x).abs() <= 2
                            && (current.top - y).abs() <= 2
                            && (current.right - x - width).abs() <= 2
                            && (current.bottom - y - height).abs() <= 2
                        {
                            return Ok("Window positioned".into());
                        }
                        std::thread::sleep(Duration::from_millis(12));
                    }
                    return Err("The app limited its size or position.".into());
                }
            }
            std::thread::sleep(Duration::from_millis(12));
        }
        Err("Couldn’t verify the window change.".into())
    }
}

// A minimum-jerk trajectory starts and ends at rest. Yield immediately if
// Windows reports any intervening input, displacement or focus change.
pub fn glide(h: HWND, point: POINT, speed: u32, gate: &Gate, id: u64) -> Result<()> {
    unsafe {
        let mut previous = POINT::default();
        GetCursorPos(&mut previous).map_err(|e| e.to_string())?;
        if speed == 0 {
            gate.check(id)?;
            if GetForegroundWindow() != h {
                return Err("Window changed.".into());
            }
            return SetCursorPos(point.x, point.y).map_err(|e| e.to_string());
        }
        let start = previous;
        let last = last_input()?;
        let distance = ((point.x - start.x) as f64).hypot((point.y - start.y) as f64);
        let duration = (0.13 + distance / 5200.).min(0.47) * 100. / speed.clamp(50, 200) as f64;
        let clock = std::time::Instant::now();
        loop {
            gate.check(id)?;
            let mut actual = POINT::default();
            GetCursorPos(&mut actual).map_err(|e| e.to_string())?;
            if actual != previous
                || last_input()? != last
                || GetForegroundWindow() != h
                || GetAsyncKeyState(VK_ESCAPE.0 as i32) < 0
            {
                return Err("You took control. Action cancelled.".into());
            }
            if previous == point {
                return Ok(());
            }
            let u = (clock.elapsed().as_secs_f64() / duration).min(1.);
            let ease = u * u * u * (10. + u * (-15. + 6. * u));
            let step = |a: i32, b: i32| a + ((b - a) as f64 * ease).round() as i32;
            previous = POINT {
                x: step(start.x, point.x),
                y: step(start.y, point.y),
            };
            SetCursorPos(previous.x, previous.y).map_err(|e| e.to_string())?;
            std::thread::sleep(Duration::from_millis(9));
        }
    }
}

pub fn fixture(title: String) {
    use windows::core::w;
    unsafe {
        let h = CreateWindowExW(
            WS_EX_APPWINDOW,
            w!("STATIC"),
            &HSTRING::from(title),
            WS_OVERLAPPEDWINDOW | WS_VISIBLE,
            120,
            140,
            540,
            330,
            None,
            None,
            None,
            None,
        )
        .unwrap();
        let clock = std::time::Instant::now();
        while clock.elapsed() < Duration::from_secs(15) && IsWindow(Some(h)).as_bool() {
            let mut m = MSG::default();
            while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                DispatchMessageW(&m);
            }
            std::thread::sleep(Duration::from_millis(4));
        }
    }
}

// The recognition test can operate only on a fresh child owned by the test.
pub fn exercise_minimize(op: WindowOp) -> Result<()> {
    use windows::core::w;
    if op != WindowOp::Minimize {
        return Err("Incorrect voice action.".into());
    }
    let title = format!("Defri voice fixture {}", std::process::id());
    let mut child = Command::new(std::env::current_exe().map_err(|e| e.to_string())?)
        .arg("--voice-fixture")
        .arg(&title)
        .spawn()
        .map_err(|e| e.to_string())?;
    let pid = child.id();
    let result = (|| {
        let target = (0..150)
            .find_map(|_| {
                std::thread::sleep(Duration::from_millis(40));
                let h = unsafe { FindWindowW(w!("STATIC"), &HSTRING::from(&title)) }.ok()?;
                identify_window(h).filter(|t| t.pid == pid)
            })
            .ok_or("Missing voice test window.")?;
        let gate = Gate::default();
        let token = gate.start();
        let target = resolve(op, Some(target), None)?;
        execute_window(op, target.clone(), 100, &gate, token)?;
        if !unsafe { IsIconic(HWND(target.id as _)) }.as_bool() {
            return Err("Window did not minimize.".into());
        }
        Ok(())
    })();
    let _ = child.kill();
    let _ = child.wait();
    result
}
#[cfg(test)]
mod tests {
    use super::*;
    use windows::core::w;
    #[test]
    fn window_worker() {
        if let Ok(title) = std::env::var("DEFRI_WINDOW_TEST") {
            fixture(title);
        }
    }
    #[test]
    fn native_window_round_trip() {
        if std::env::var_os("DEFRI_TEST_WAV").is_none() {
            return;
        }
        let title = format!("Defri native window test {}", std::process::id());
        let mut child = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "desktop::window::tests::window_worker"])
            .env("DEFRI_WINDOW_TEST", &title)
            .spawn()
            .unwrap();
        let pid = child.id();
        let target = (0..150)
            .find_map(|_| {
                std::thread::sleep(Duration::from_millis(40));
                let h = unsafe { FindWindowW(w!("STATIC"), &HSTRING::from(&title)) }.ok()?;
                identify_window(h).filter(|t| t.pid == pid)
            })
            .expect("test window");
        let gate = Gate::default();
        let id = gate.start();
        // A missing WM_ACTIVATE handle must not erase the bar's captured app.
        unsafe {
            let bar = CreateWindowExW(WS_EX_TOOLWINDOW, w!("STATIC"), w!("Focus transfer test"),
                WS_POPUP, 0, 0, 100, 25, None, None, None, None).unwrap();
            remember_activation(bar);
            for previous in [target.id, 0] {
                SendMessageTimeoutW(bar, WM_ACTIVATE, WPARAM(1), LPARAM(previous),
                    SMTO_ABORTIFHUNG, 250, None);
            }
            assert_eq!(previous_window().as_ref(),Some(&target));
            DestroyWindow(bar).unwrap();
        }
        let cursor = || {
            let mut pt = POINT::default();
            unsafe { GetCursorPos(&mut pt).unwrap() };
            pt
        };
        let before = cursor();
        for op in [WindowOp::Center, WindowOp::Minimize, WindowOp::Restore] {
            control(op, target.clone(), 100, &gate, id, true).unwrap();
        }
        assert_eq!(cursor(), before);
        assert!(control(WindowOp::NextTab, target.clone(), 100, &gate, id, true).is_err());
        let mut wrong = target.clone();
        wrong.pid = 0;
        assert!(execute_window(WindowOp::Minimize, wrong, 0, &gate, id).is_err());
        for op in [
            WindowOp::Minimize,
            WindowOp::Restore,
            WindowOp::Maximize,
            WindowOp::Restore,
        ] {
            execute_window(op, target.clone(), 0, &gate, id).unwrap();
        }
        gate.start();
        assert!(execute_window(WindowOp::Close, target, 0, &gate, id).is_err());
        let _ = child.kill();
        let _ = child.wait();
    }
}
