// One observation, one authorized action, one outcome. All input vocabulary
// is closed. The model never gets an IPC handle or a pixel injection API.
use crate::core::{Action, Gate, Result};
use serde::{Deserialize, Serialize};
use std::time::{Instant, Duration};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag="kind", rename_all="snake_case", deny_unknown_fields)]
pub enum Gesture {
    Move { label: String },
    Drag { from: String, to: String },
    Key { key: Key },
    Hold { modifier: Modifier, ms: u32 },
    Wait { ms: u32 },
}
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all="snake_case")]
pub enum Key { Tab, PreviousField, Down, Up, Left, Right, PageDown, PageUp }
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all="snake_case")]
pub enum Modifier { Shift, Control }
impl Gesture {
    pub fn valid(&self) -> bool {
        let label = |s: &str| !s.trim().is_empty() && s.len() <= 160 &&
            !s.chars().any(|c| c.is_control() || matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'));
        match self {
            Self::Move {label: name} => label(name),
            Self::Drag {from,to} => label(from) && label(to) && !from.eq_ignore_ascii_case(to),
            Self::Wait {ms} => (50..=3000).contains(ms),
            Self::Hold {ms,..} => (50..=1000).contains(ms),
            Self::Key {..} => true,
        }
    }
    pub fn description(&self) -> String {
        match self {
            Self::Move {label} => format!("Move the pointer to {label}"),
            Self::Drag {from,to} => format!("Drag {from} to {to}. This may move content."),
            Self::Wait {ms} => format!("Wait {ms} ms"),
            Self::Hold {modifier,ms} => format!("Hold {modifier:?} for {ms} ms and release"),
            Self::Key {key} => format!("Press {key:?} in the selected window"),
        }
    }
}
pub fn gesture(s: &str) -> Option<Gesture> {
    let ms = |v: &str| -> Option<u32> {
        if let Some(n) = v.strip_suffix(" ms").or_else(|| v.strip_suffix(" milliseconds")) {
            return n.parse().ok();
        }
        v.strip_suffix(" seconds").or_else(||v.strip_suffix(" second"))?.parse::<u32>().ok()?.checked_mul(1000)
    };
    if let Some(name) = s.strip_prefix("move the pointer to ").or_else(||s.strip_prefix("move mouse to ")) {
        return Some(Gesture::Move {label:name.trim_start_matches("the ").into()});
    }
    if let Some(rest) = s.strip_prefix("drag ") {
        let (from,to) = rest.split_once(" to ")?;
        return Some(Gesture::Drag {from:from.into(),to:to.into()});
    }
    if let Some(rest) = s.strip_prefix("wait ").or_else(||s.strip_prefix("pause for ")) {
        return Some(Gesture::Wait {ms:ms(rest)?});
    }
    if let Some(rest) = s.strip_prefix("hold ") {
        let (name,duration) = rest.split_once(" for ")?;
        let modifier = match name { "control" | "ctrl" => Modifier::Control, "shift" => Modifier::Shift, _=>return None };
        return Some(Gesture::Hold {modifier,ms:ms(duration)?});
    }
    let key = match s.strip_prefix("press ")? {
        "tab"=>Key::Tab, "shift tab" | "shift+tab"=>Key::PreviousField,
        "down arrow"=>Key::Down, "up arrow"=>Key::Up,
        "left arrow"=>Key::Left, "right arrow"=>Key::Right,
        "page down"=>Key::PageDown, "page up"=>Key::PageUp, _=>return None
    };
    Some(Gesture::Key {key})
}

#[derive(Clone, Debug, PartialEq, Default, Serialize)]
pub struct Frame {
    pub display: isize, pub dpi:u32, pub x:i32, pub y:i32, pub w:i32, pub h:i32,
}
impl Frame {
    // Windows UIA and the capture are physical pixels. Scaling twice on a
    // 150% monitor would displace a click. Negative virtual origins are valid.
    pub fn point(&self, px:i32, py:i32, width:i32, height:i32) -> Result<(i32,i32)> {
        if self.dpi == 0 || self.display == 0 || self.w<=0 || self.h<=0 ||
            !(0..width).contains(&px) || !(0..height).contains(&py) {
            return Err("Target outside the observed window.".into());
        }
        let axis = |start:i32, at:i32, extent:i32, scale:i32| {
            i32::try_from(start as i64 + at as i64 * extent as i64 / scale as i64)
                .map_err(|_|"Invalid display position.".to_string())
        };
        Ok((axis(self.x,px,self.w,width)?,axis(self.y,py,self.h,height)?))
    }
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Evidence {
    pub frame: Frame,
    pub controls: Vec<String>,
}
#[derive(Clone, Copy, Debug, Serialize, PartialEq)]
#[serde(rename_all="lowercase")]
pub enum Status { Accepted, Completed, Interrupted, Rejected, Uncertain }
#[derive(Debug, Clone, Serialize)]
pub struct Event {
    pub task:u64, pub step:usize, pub observation:u64, pub elapsed_ms:u64,
    pub observed_ms:u64,
    pub stage:&'static str, pub status:Status, pub frame:Frame,
}
pub struct Task {
    pub id:u64, pub index:usize, pub evidence: Evidence,
    started:Instant, observed:Instant, counter:u64, executed:bool,
}
impl Task {
    pub fn new(id:u64, evidence:Evidence) -> Self {
        Self { id,index:0,evidence,started:Instant::now(),observed:Instant::now(),counter:1,executed:false }
    }
    pub fn event(&self, stage:&'static str, status:Status) -> Event {
        Event { task:self.id,step:self.index,observation:self.counter,
            observed_ms:self.observed.duration_since(self.started).as_millis() as u64,
            elapsed_ms:self.started.elapsed().as_millis() as u64,stage,status,frame:self.evidence.frame.clone() }
    }
    pub fn check(&self, gate:&Gate) -> Result<()> {
        gate.check(self.id)?;
        if self.started.elapsed()>Duration::from_secs(90) || self.index>=4 {
            return Err("Task expired. Check progress before restarting.".into());
        }
        Ok(())
    }
    pub fn authorize(&mut self, gate:&Gate, index:usize, fresh:Evidence) -> Result<()> {
        self.check(gate)?;
        if self.executed || self.index != index || self.observed.elapsed()>Duration::from_secs(45) {
            return Err("Review expired. Check the target again.".into());
        }
        if fresh != self.evidence { return Err("The reviewed target changed. Nothing more was sent.".into()); }
        self.observed=Instant::now();
        self.executed=true;
        self.counter+=1;
        Ok(())
    }
    pub fn observed(&mut self, frame:Frame) {
        self.counter+=1;
        self.observed=Instant::now();
        self.evidence.frame=frame;
    }
    pub fn advance(&mut self, status:Status, fresh:Evidence) -> Result<()> {
        if !self.executed || status!=Status::Completed || self.index>=3 {
            return Err("Couldn’t verify the last step. Check the result before continuing.".into());
        }
        self.index+=1;
        self.counter+=1;
        self.executed=false;
        self.observed=Instant::now();
        self.evidence=fresh;
        Ok(())
    }
}

pub fn effect(a: &Action) -> Option<String> {
    match a {
        Action::Click {label} => {
            let s=label.to_lowercase();
            let risk=if ["send","submit","post","publish","share","upload"].iter().any(|w|s.contains(w)) {
                "May send information outside this app."
            } else if ["delete","remove","empty","discard"].iter().any(|w|s.contains(w)) {
                "May remove data permanently."
            } else if ["purchase","buy","order","pay","subscribe"].iter().any(|w|s.contains(w)) {
                "May authorize a charge."
            } else { "Check this control and its effect before continuing." };
            Some(risk.into())
        }
        Action::Input {gesture,..} => Some(gesture.description()),
        Action::SearchField {submit:true} => Some("Send the current search to this website.".into()),
        Action::Type {..} => Some("Insert the exact text without submitting.".into()),
        _=>None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn changed_display_or_control_expires_authority() {
        let gate=Gate::default();
        let mut task=Task::new(gate.start(), Evidence::default());
        let mut moved=Evidence::default();
        moved.frame.dpi=144;
        assert!(task.authorize(&gate,0,moved).is_err());
        let mut changed=Evidence::default();
        changed.controls.push("Submit".into());
        assert!(task.authorize(&gate,0,changed).is_err());
        task.authorize(&gate,0,Evidence::default()).unwrap();
        assert!(task.authorize(&gate,0,Evidence::default()).is_err());
        assert!(task.advance(Status::Uncertain,Evidence::default()).is_err());
        gate.start();
        assert!(task.check(&gate).is_err());
    }
    #[test]
    fn mixed_scale_and_negative_origins() {
        let f=Frame {display:2,dpi:144,x:-1920,y:-200,w:1920,h:1080};
        assert_eq!(f.point(480,270,960,540).unwrap(),(-960,340));
        for (x,y) in [(-1,0),(960,0),(1,540)] {assert!(f.point(x,y,960,540).is_err());}
        assert!(f.point(0,0,0,0).is_err());
    }
    #[test]
    fn closed_input_vocabulary() {
        for s in ["drag save to save","hold shift for 2 seconds","wait 6 seconds"] {
            assert!(!gesture(s).unwrap().valid());
        }
        assert!(gesture("hold alt forever").is_none());
        assert!(gesture("press tab").unwrap().valid());
        for v in [
            r#"{"kind":"input","version":2,"gesture":{"kind":"key","key":"tab"}}"#,
            r#"{"kind":"input","version":1,"gesture":{"kind":"move","label":"OK","x":5}}"#,
            r#"{"kind":"input","version":1,"gesture":{"kind":"key","key":"run"}}"#
        ] { assert!(!serde_json::from_str::<Action>(v).is_ok_and(|a|a.validate().is_ok())); }
    }
}
