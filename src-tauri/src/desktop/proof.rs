use super::*;
use crate::controller::{Evidence, Gesture, Status};
use std::time::Instant;

pub fn fingerprint(node:&IUIAutomationElement)->Result<String>{
    unsafe {
        if !matches!(node.CurrentIsPassword(),Ok(BOOL(0))) ||
            !matches!(node.CurrentIsOffscreen(),Ok(BOOL(0))) ||
            !node.CurrentIsEnabled().is_ok_and(|v|v.as_bool()) {
            return Err("The reviewed control is private, disabled or hidden.".into());
        }
        let r=node.CurrentBoundingRectangle().map_err(|e|e.to_string())?;
        let name=node.CurrentName().map_err(|e|e.to_string())?.to_string();
        let aid=node.CurrentAutomationId().map_err(|e|e.to_string())?.to_string();
        let kind=node.CurrentControlType().map_err(|e|e.to_string())?.0;
        Ok(format!("{name:?}/{aid:?}/{kind}/{},{},{},{}",r.left,r.top,r.right,r.bottom))
    }
}

pub fn evidence(action:&Action,t:Option<&Target>,gate:&Gate,id:u64)->Result<Evidence>{
    gate.check(id)?;
    let mut proof=Evidence::default();
    if crate::route::independent(action) || matches!(action,Action::Note{..}|Action::Installed{..}|Action::Answer{..}) {
        return Ok(proof);
    }
    let t=t.ok_or("Choose a visible window.")?;
    proof.frame=input::frame(t)?;
    let labels:Vec<&str>=match action {
        Action::Click {label}|Action::Focus{label}|Action::Input{gesture:Gesture::Move{label},..}=>vec![label],
        Action::Input{gesture:Gesture::Drag{from,to},..}=>vec![from,to],
        _=>vec![],
    };
    let field=matches!(action,Action::SearchField{..}|Action::Type{..}) && t.app!="Notepad";
    if !labels.is_empty() || field {
        let (_apt,ui)=automation()?;
        let found=scan(&ui,t.checked()?,gate,id,field)?;
        let capture=|name:Option<&str>|->Result<Vec<String>>{
            let mut items=found.iter().filter(|(n,_)|name.map_or_else(||search_label(n),|s|s.eq_ignore_ascii_case(n)));
            let (_,node)=items.next().ok_or("Which visible control did you mean? Try Inspect window.")?;
            if items.next().is_some(){return Err("Several controls match. Which one did you mean?".into());}
            let mut fields=vec![fingerprint(node)?];
            if matches!(action,Action::SearchField{submit:true}) {
                let value=unsafe {node.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId)
                    .and_then(|v|v.CurrentValue())}.map_err(|_|"Can’t verify the search text.")?.to_string();
                if value.trim().is_empty() || value.len()>500 || value.chars().any(char::is_control) {
                    return Err("Check the search text first.".into());
                }
                fields.push(value);
            }
            Ok(fields)
        };
        if field { proof.controls=capture(None)?; }
        for label in labels {proof.controls.extend(capture(Some(label))?);}
    }
    gate.check(id)?;
    Ok(proof)
}

fn destination_matches(actual:&str,expected:&str)->bool {
    let a=actual.trim().strip_prefix("https://").unwrap_or(actual.trim()).trim_end_matches('/');
    let b=expected.strip_prefix("https://").unwrap_or(expected).trim_end_matches('/');
    let a=a.strip_prefix("www.").unwrap_or(a);
    let b=b.strip_prefix("www.").unwrap_or(b);
    a==b
}

// Verify the browser chrome, never a page title or a page-provided success message.
fn address(t:&Target,url:&str,gate:&Gate,id:u64)->Result<bool> {
    let (_apt,ui)=automation()?;
    let h=t.checked()?;
    let mut matches=0;
    for (label,node) in scan_scope(&ui,h,gate,id,true,true)? {
        if !matches!(label.to_ascii_lowercase().as_str(),"address and search bar"|"address bar"|"search or enter address"|"search with google or enter address") {continue;}
        unsafe {
            let walker=ui.ControlViewWalker().map_err(|e|e.to_string())?;
            let mut ancestor=node.clone();
            let mut chrome=false;
            for _ in 0..24 {
                let Ok(parent)=walker.GetParentElement(&ancestor) else {break};
                if parent.CurrentControlType().is_err() || parent.CurrentControlType().is_ok_and(|kind|kind==UIA_DocumentControlTypeId) { break; }
                if parent.CurrentNativeWindowHandle().is_ok_and(|handle|handle==h) {chrome=true;break;}
                ancestor=parent;
            }
            if !chrome || !matches!(node.CurrentIsPassword(),Ok(BOOL(0))) ||
                !matches!(node.CurrentIsOffscreen(),Ok(BOOL(0))) ||
                !matches!(node.CurrentHasKeyboardFocus(),Ok(BOOL(0))) { continue; }
            let Ok(value)=node.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId).and_then(|v|v.CurrentValue()) else {continue};
            if !destination_matches(&value.to_string(),url) {return Ok(false);}
            matches+=1;
        }
    }
    Ok(matches==1 && t.checked()?==h && unsafe{GetForegroundWindow()}==h)
}

pub struct Outcome {pub status:Status,pub message:String,pub target:Option<Target>}
pub fn verify(action:&Action,t:Option<&Target>,message:String,inspect:bool,gate:&Gate,id:u64)->Result<Outcome>{
    gate.check(id)?;
    let done=|message:String, target:Option<Target>|Ok(Outcome{status:Status::Completed,message,target});
    let unknown=|message:String|Ok(Outcome{status:Status::Uncertain,message,target:None});
    let (app,url)=match action {
        Action::Browse{url}=>("Browser",Some(url.as_str())),
        Action::Browser{app,url}=>(app.as_str(),Some(url.as_str())),
        Action::Launch{app}=>(app.as_str(),None),
        Action::Installed{..}=>return unknown(message),
        Action::Window{op:crate::core::WindowOp::Close}=> {
            if t.is_some_and(|t|input::frame(t).is_err()) {return done("Window closed".into(),None);}
            return unknown(message);
        }
        Action::Window{op} if op.navigation()=>return unknown(message),
        Action::Click{..}|Action::SearchField{submit:true}|
        Action::Input{gesture:Gesture::Key{..}|Gesture::Drag{..},..}=>return unknown(message),
        _=>return done(message,None)
    };
    if !inspect || !matches!(app,"Notepad"|"Calculator"|"Chrome"|"Brave"|"Edge"|"Firefox"|"Browser") {
        return unknown(message);
    }
    let started=Instant::now();
    let mut reads=0;
    while started.elapsed()<Duration::from_millis(4000) {
        gate.check(id)?;
        if let Some(current)=window::foreground().filter(|v|v.app==app ||
            app=="Browser" && matches!(v.app.as_str(),"Chrome"|"Edge"|"Brave"|"Firefox")) {
            if current.checked().is_ok() {
                if let Some(url)=url {
                    if reads>=3 {break;}
                    reads+=1;
                    if address(&current,url,gate,id).unwrap_or(false) {
                        gate.check(id)?;
                        return done(format!("Verified {} in {}",url[8..].split('/').next().unwrap_or("site"),current.app),Some(current));
                    }
                } else {
                    return done(format!("{app} is open"),Some(current));
                }
            }
        }
        std::thread::sleep(Duration::from_millis(if reads==0{65}else{220}));
    }
    unknown(format!("{message}. Couldn’t verify the destination."))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_navigation_evidence() {
        let url="https://www.youtube.com/";
        assert!(destination_matches("youtube.com/",url));
        for wrong in ["https://youtube.com.invalid","https://example.org/youtube.com","youtube.com@x.com"] {
            assert!(!destination_matches(wrong,url));
        }
        assert!(!destination_matches("google.com/search?q=abc","https://www.google.com/search?q=b"));
    }
}
