// A pointer gesture is indivisible at the command boundary. A requester
// cannot leave a button down across two IPC calls.
use super::*;
use crate::controller::{Frame,Gesture,Key,Modifier};
use std::sync::Mutex;
use windows::Win32::UI::Input::KeyboardAndMouse::*;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Button { Left, Key(VIRTUAL_KEY) }
impl Button {
    fn event(self, up:bool)->INPUT {
        match self {
            Self::Left=>mouse(if up {MOUSEEVENTF_LEFTUP} else {MOUSEEVENTF_LEFTDOWN},0),
            Self::Key(v)=>INPUT {r#type:INPUT_KEYBOARD,Anonymous:INPUT_0{
                ki: KEYBDINPUT {wVk:v,dwFlags:if up {KEYEVENTF_KEYUP} else {KEYBD_EVENT_FLAGS(0)},..Default::default()}
            }}
        }
    }
}
fn mouse(flags:MOUSE_EVENT_FLAGS,data:u32)->INPUT {
    INPUT {r#type:INPUT_MOUSE,Anonymous:INPUT_0{
        mi:MOUSEINPUT{dwFlags:flags,mouseData:data,..Default::default()}
    }}
}
fn send(list:&[INPUT])->usize {
    unsafe {SendInput(list,std::mem::size_of::<INPUT>() as i32) as usize}
}

static HELD:Mutex<Vec<(u64,Button)>>=Mutex::new(Vec::new());
fn drain(list:&mut Vec<(u64,Button)>, owner:Option<u64>, mut lift:impl FnMut(Button)->bool) {
    for i in (0..list.len()).rev() {
        let (id,b)=list[i];
        if owner.is_none_or(|v|v==id) && lift(b) { list.remove(i); }
    }
}
pub fn release_all() {
    let mut list=HELD.lock().unwrap_or_else(|e|e.into_inner());
    drain(&mut list,None,|b|send(&[b.event(true)])==1);
}
struct Hold(u64);
impl Drop for Hold {
    fn drop(&mut self) {
        let mut list=HELD.lock().unwrap_or_else(|e|e.into_inner());
        drain(&mut list,Some(self.0),|b|send(&[b.event(true)])==1);
    }
}
fn free_input()->Result<()> {
    if [VK_CONTROL,VK_MENU,VK_SHIFT,VK_LWIN,VK_RWIN,VK_LBUTTON,VK_RBUTTON,VK_MBUTTON,VK_ESCAPE]
        .iter().any(|v|unsafe {GetAsyncKeyState(v.0 as i32)}<0) {
        Err("Release the mouse and shortcut keys first.".into())
    } else {Ok(())}
}
fn press(h:HWND, buttons:&[Button], gate:&Gate,id:u64, hold:bool)->Result<Hold> {
    let guard=Hold(id);
    let mut list=HELD.lock().unwrap_or_else(|e|e.into_inner());
    gate.check(id)?;
    free_input()?;
    if !list.is_empty() || unsafe{GetForegroundWindow()}!=h {return Err("Input or focus changed.".into());}
    let mut events=buttons.iter().map(|b|b.event(false)).collect::<Vec<_>>();
    if !hold {events.extend(buttons.iter().rev().map(|b|b.event(true)));}
    let n=send(&events);
    let held=n.min(buttons.len()).saturating_sub(n.saturating_sub(buttons.len()));
    list.extend(buttons.iter().take(held).map(|b|(id,*b)));
    drop(list);
    if n!=events.len() {return Err("Windows interrupted the input. Check the target.".into());}
    Ok(guard)
}
pub fn chord(h:HWND,keys:&[VIRTUAL_KEY],gate:&Gate,id:u64)->Result<()> {
    let buttons=keys.iter().copied().map(Button::Key).collect::<Vec<_>>();
    press(h,&buttons,gate,id,false)?;
    Ok(())
}
fn hit(h:HWND,p:POINT)->Result<()> {
    unsafe {
        let mut cursor=POINT::default();
        GetCursorPos(&mut cursor).map_err(|e|e.to_string())?;
        if cursor!=p || GetForegroundWindow()!=h || GetAncestor(WindowFromPoint(p),GA_ROOT)!=h {
            return Err("You moved the pointer or the control is covered.".into());
        }
    }
    Ok(())
}
pub fn click(h:HWND,p:POINT,gate:&Gate,id:u64)->Result<()> {
    hit(h,p)?;
    press(h,&[Button::Left],gate,id,false)?;
    Ok(())
}
pub fn wheel(h:HWND,p:POINT,delta:i32,gate:&Gate,id:u64)->Result<()> {
    hit(h,p)?;
    free_input()?;
    gate.check(id)?;
    if send(&[mouse(MOUSEEVENTF_WHEEL,delta as u32)])!=1 {return Err("Scroll interrupted.".into());}
    Ok(())
}
pub fn frame(t:&Target)->Result<Frame> {
    let h=HWND(t.id as _);
    unsafe {
        let mut pid=0;
        GetWindowThreadProcessId(h,Some(&mut pid));
        if pid!=t.pid || pid==0 || !IsWindowVisible(h).as_bool() {return Err("Window changed.".into());}
        let mut r=RECT::default();
        GetClientRect(h,&mut r).map_err(|e|e.to_string())?;
        let mut origin=POINT::default();
        ClientToScreen(h,&mut origin).ok().map_err(|e|e.to_string())?;
        let display=MonitorFromWindow(h,MONITOR_DEFAULTTONEAREST);
        let dpi=windows::Win32::UI::HiDpi::GetDpiForWindow(h);
        let frame=Frame{display:display.0 as isize,dpi,x:origin.x,y:origin.y,w:r.right,h:r.bottom};
        if dpi==0 || frame.display==0 {return Err("Display unavailable.".into());}
        Ok(frame)
    }
}
fn center(t:&Target,label:&str,gate:&Gate,id:u64)->Result<POINT>{
    let rect=locate(t,label,gate,id)?;
    let f=frame(t)?;
    let (x,y)=f.point(rect.left.midpoint(rect.right)-f.x,rect.top.midpoint(rect.bottom)-f.y,f.w,f.h)?;
    Ok(POINT{x,y})
}
fn stable_wait(t:&Target,gate:&Gate,id:u64,ms:u32)->Result<()> {
    let initial=window::last_input()?;
    let before=frame(t)?;
    let start=std::time::Instant::now();
    loop {
        gate.check(id)?;
        if window::last_input()?!=initial || unsafe{GetForegroundWindow()}!=t.checked()? || frame(t)?!=before {
            return Err("You took control or the target moved.".into());
        }
        if start.elapsed()>=Duration::from_millis(ms as u64){return Ok(());}
        std::thread::sleep(Duration::from_millis(10));
    }
}
fn check_under_pointer(p:POINT,review:&crate::controller::Evidence,index:usize)->Result<()> {
    let (_apt,ui)=automation()?;
    let under=unsafe{ui.ElementFromPoint(p)}.map_err(|_|"Control is covered.")?;
    if review.controls.get(index)!=Some(&proof::fingerprint(&under)?) {
        return Err("Another control is covering the reviewed target.".into());
    }
    Ok(())
}
pub fn run(t:&Target,g:&Gesture,review:&crate::controller::Evidence,speed:u32,gate:&Gate,id:u64)->Result<String>{
    let h=t.checked()?;
    gate.check(id)?;
    if window::foreground().as_ref()!=Some(t) {return Err("The target is no longer active.".into());}
    unsafe{let _=SetForegroundWindow(h);}
    if unsafe{GetForegroundWindow()}!=h {return Err("Couldn’t restore focus.".into());}
    match g {
        Gesture::Move{label}=>{
            let p=center(t,label,gate,id)?;
            window::glide(h,p,speed,gate,id)?;
            if center(t,label,gate,id)?!=p {return Err("Control moved.".into());}
            check_under_pointer(p,review,0)?;
            hit(h,p)?;
            Ok(format!("Pointer at {label}"))
        }
        Gesture::Drag{from,to}=>{
            let before=frame(t)?;
            let a=center(t,from,gate,id)?;
            let b=center(t,to,gate,id)?;
            if a==b {return Err("Choose two different controls.".into());}
            window::glide(h,a,speed,gate,id)?;
            if center(t,from,gate,id)?!=a || center(t,to,gate,id)?!=b || frame(t)?!=before {
                return Err("Drag target changed.".into());
            }
            check_under_pointer(b,review,1)?;
            check_under_pointer(a,review,0)?;
            hit(h,a)?;
            let down=press(h,&[Button::Left],gate,id,true)?;
            window::glide(h,b,speed.max(50),gate,id)?;
            hit(h,b)?;
            gate.check(id)?;
            if frame(t)?!=before || t.checked()?!=h {return Err("Window moved during drag.".into());}
            // Never hold a button while waiting on a UIA provider.
            drop(down);
            Ok("Drag released. Check the resulting position.".into())
        }
        Gesture::Key{key}=>{
            let keys:&[VIRTUAL_KEY]=match key {
                Key::Tab=>&[VK_TAB],Key::PreviousField=>&[VK_SHIFT,VK_TAB],
                Key::Down=>&[VK_DOWN],Key::Up=>&[VK_UP],Key::Left=>&[VK_LEFT],Key::Right=>&[VK_RIGHT],
                Key::PageUp=>&[VK_PRIOR],Key::PageDown=>&[VK_NEXT],
            };
            chord(h,keys,gate,id)?;
            Ok("Key sent. Check the selected control.".into())
        }
        Gesture::Hold{modifier,ms}=>{
            let key=match modifier {Modifier::Control=>VK_CONTROL,Modifier::Shift=>VK_SHIFT};
            let held=press(h,&[Button::Key(key)],gate,id,true)?;
            stable_wait(t,gate,id,*ms)?;
            drop(held);
            Ok("Modifier released".into())
        }
        Gesture::Wait{ms}=>{
            stable_wait(t,gate,id,*ms)?;
            Ok("Window stayed in focus".into())
        }
    }
}
// Exercise a real interrupted button-down only inside the hosted Windows
// runner and only over the verified, newly created test child.
#[cfg(test)]
pub fn interrupt_fixture_drag(t:&Target,child:u32)->Result<()> {
    if std::env::var("GITHUB_ACTIONS").as_deref()!=Ok("true") {return Ok(());}
    let h=HWND(t.id as _);
    let mut pid=0;
    unsafe {GetWindowThreadProcessId(h,Some(&mut pid));}
    if pid!=child || pid!=t.pid || child==0 || !t.title.starts_with("Defri native window test ") {
        return Err("Not a disposable child.".into());
    }
    let f=frame(t)?;
    let a=POINT{x:f.x+f.w/4,y:f.y+f.h/2};
    let b=POINT{x:f.x+3*f.w/4,y:a.y};
    let gate=Gate::default();
    let id=gate.start();
    unsafe { let _=SetForegroundWindow(h); }
    window::glide(h,a,150,&gate,id)?;
    hit(h,a)?;
    let guard=press(h,&[Button::Left],&gate,id,true)?;
    let down=||unsafe{GetAsyncKeyState(VK_LBUTTON.0 as i32)<0};
    for _ in 0..25 {
        if down(){break;}
        std::thread::sleep(Duration::from_millis(5));
    }
    if !down(){return Err("No button down observed.".into());}
    let interrupted=std::thread::scope(|scope|{
        let stop=scope.spawn(||{
            std::thread::sleep(Duration::from_millis(72));
            gate.start();
            release_all();
        });
        let result=window::glide(h,b,50,&gate,id);
        stop.join().unwrap();
        result
    });
    drop(guard);
    let mut current=POINT::default();
    unsafe {GetCursorPos(&mut current).map_err(|e|e.to_string())?;}
    if interrupted!=Err("Stopped".to_string()) || current==b || current==a {
        return Err(format!("Expected an interrupted drag. Result {interrupted:?}, x = {}",current.x));
    }
    for _ in 0..30 {
        if !down() && HELD.lock().unwrap().is_empty() {return Ok(());}
        std::thread::sleep(Duration::from_millis(5));
    }
    Err("Button did not release.".into())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fake_drag_and_modifier_release_on_takeover(){
        let mut held=vec![(1,Button::Key(VK_SHIFT)),(1,Button::Left),(2,Button::Key(VK_CONTROL))];
        let mut released=vec![];
        drain(&mut held,Some(1),|b|{released.push(b);true});
        assert_eq!(released,[Button::Left,Button::Key(VK_SHIFT)]);
        assert_eq!(held.len(),1);
        drain(&mut held,None,|_|false);
        assert_eq!(held.len(),1);
        drain(&mut held,None,|_|true);
        assert!(held.is_empty());
    }
}
