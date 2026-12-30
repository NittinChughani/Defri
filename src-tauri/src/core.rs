// The model can propose data only. Only these variants reach the executor.
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, OpenOptions},
    io::Write,
    path::Path,
    sync::atomic::{AtomicU64, Ordering},
};

pub type Result<T> = std::result::Result<T, String>;
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "lowercase", deny_unknown_fields)]
pub enum Action {
    Input { version: u8, gesture: crate::controller::Gesture },
    Launch { app: String },
    Installed { app: String },
    Window { op: WindowOp },
    Switch { app: String },
    Browse { url: String },
    Browser { app: String, url: String },
    Note { name: String, text: String },
    Inspect {},
    SearchField { submit: bool },
    Click { label: String },
    Focus { label: String },
    Type { text: String },
    Answer { text: String },
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum WindowOp {
    Minimize,
    Maximize,
    Restore,
    Close,
    Left,
    Right,
    Center,
    Up,
    Down,
    NextTab,
    PreviousTab,
    NewTab,
    Back,
    Forward,
    ZoomIn,
    ZoomOut,
    ZoomReset,
    Top,
    Bottom,
    Reload,
    Reopen,
    Shrink,
    AddressBar,
    Find,
}
impl WindowOp {
    pub fn instant(self) -> bool {
        !matches!(
            self,
            Self::Close | Self::Back | Self::Forward | Self::Reload | Self::Reopen
        )
    }
    pub fn navigation(self) -> bool {
        matches!(
            self,
            Self::Up
                | Self::Down
                | Self::NextTab
                | Self::PreviousTab
                | Self::NewTab
                | Self::Back
                | Self::Forward
                | Self::ZoomIn
                | Self::ZoomOut
                | Self::ZoomReset
                | Self::Top
                | Self::Bottom
                | Self::Reload
                | Self::Reopen
                | Self::AddressBar
                | Self::Find
        )
    }
}
#[derive(Debug, Deserialize, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Permissions {
    pub inspect: bool,
    #[serde(default)]
    pub window: bool,
    launch: bool,
    browse: bool,
    note: bool,
    click: bool,
    r#type: bool,
}
impl Permissions {
    pub fn check(&self, action: &Action) -> Result<()> {
        let allowed = match action {
            Action::Input { .. } => self.window && self.inspect && self.click,
            Action::Answer { .. } => true,
            Action::Window { .. } | Action::Switch { .. } => self.window,
            Action::Launch { .. } | Action::Installed { .. } => self.launch,
            Action::Browse { .. } => self.browse,
            Action::Browser { .. } => self.browse && self.launch,
            Action::Note { .. } => self.note,
            Action::Inspect {} | Action::Focus { .. } => self.inspect,
            Action::Click { .. } => self.inspect && self.click,
            Action::SearchField { submit } => self.window && self.inspect && self.click && (!*submit || self.browse),
            Action::Type { .. } => self.inspect && self.r#type,
        };
        allowed
            .then_some(())
            .ok_or("This action is disabled in Permissions.".into())
    }
}
impl Action {
    pub fn validate(&self) -> Result<()> {
        let plain = |s: &str, n: usize| {
            !s.trim().is_empty()
                && s.len() <= n
                && !s.chars().any(|c| {
                    c.is_control() && !matches!(c, '\r' | '\n' | '\t')
                        || matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')
                })
        };
        let valid = match self {
            Self::Input {version,gesture} => *version == 1 && gesture.valid(),
            Self::Switch { app } => matches!(
                app.as_str(),
                "Chrome" | "Edge" | "Firefox" | "Brave" | "Notepad" | "Calculator"
            ),
            Self::Launch { app } => matches!(app.as_str(),
                "Notepad" | "Calculator" | "Settings" | "Paint" | "File Explorer" |
                "Chrome" | "Brave" | "Edge" | "Firefox" | "VS Code" | "Word" |
                "Excel" | "PowerPoint" | "Spotify" | "Task Manager" | "Snipping Tool") || crate::places::address(app).is_some(),
            Self::Installed { app } => program_name(app),
            Self::Browse { url } => safe_site(url),
            Self::Browser { app, url } => {
                matches!(app.as_str(), "Browser" | "Chrome" | "Edge" | "Firefox" | "Brave")
                    && safe_site(url)
            }
            Self::Note { name, text } => safe_name(name) && plain(text, 16000),
            Self::Inspect {} | Self::SearchField {..} | Self::Window { .. } => true,
            Self::Click { label } | Self::Focus { label } => {
                plain(label, 180) && !label.chars().any(char::is_control)
            }
            Self::Type { text } => plain(text, 4000),
            Self::Answer { text } => plain(text, 24000),
        };
        valid.then_some(()).ok_or(
            "Unsupported action or unsafe input. Check the file name, website or text.".into(),
        )
    }
}
pub fn program_name(name: &str) -> bool {
    (2..=90).contains(&name.len()) && name.chars().all(|c|
        c.is_alphanumeric() || matches!(c, ' ' | '+' | '-' | '(' | ')'))
        && !name.to_ascii_lowercase().split_whitespace().any(|word| matches!(word,
            "in" | "using" | "on" | "with" | "and" | "then" | "via" | "install" |
            "remove" | "uninstall" | "setup" | "repair" | "delete" | "update"))
}

fn safe_site(s: &str) -> bool {
    let Some(rest) = s.strip_prefix("https://") else {
        return false;
    };
    let host = rest.split('/').next().unwrap_or("");
    host.contains('.')
        && host.len() <= 253
        && host.split('.').all(|l| {
            !l.is_empty()
                && l.len() <= 63
                && !l.starts_with('-')
                && !l.ends_with('-')
                && l.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
        && host
            .rsplit('.')
            .next()
            .is_some_and(|part| part.bytes().all(|b| b.is_ascii_alphabetic()))
        && s.len() < 2048
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-._~:/?#%=&+".contains(&b))
}
fn safe_name(s: &str) -> bool {
    let Some(stem) = s.strip_suffix(".txt") else {
        return false;
    };
    let upper = stem.to_ascii_uppercase();
    !stem.is_empty()
        && stem.trim() == stem
        && stem.len() <= 80
        && stem
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b" -_".contains(&b))
        && !matches!(upper.as_str(), "AUX" | "CON" | "PRN" | "NUL")
        && !(upper.len() == 4
            && (upper.starts_with("COM") || upper.starts_with("LPT"))
            && upper.as_bytes()[3].is_ascii_digit())
}
pub fn quick(prompt: &str) -> Option<Action> {
    let p = prompt.trim_start();
    if p.get(..5).is_some_and(|v|v.eq_ignore_ascii_case("type ")) {
        return Some(Action::Type {text:p[5..].into()});
    }
    let p = p.trim_end();
    let p = if p
        .get(..7)
        .is_some_and(|x| x.eq_ignore_ascii_case("please "))
    {
        &p[7..]
    } else {
        p
    };
    let spoken = p.trim_end_matches(['.', '?', '!', '۔']).trim();
    let lower = spoken.to_ascii_lowercase();
    // Exact, complete utterances only. Never match a substring of a
    // negation, dictation, question or a second instruction.
    let mut command = lower.trim_end_matches(" please").trim_end_matches(',');
    for prefix in ["could you ", "can you ", "would you ", "please "] {
        if let Some(rest) = command.strip_prefix(prefix) {
            command = rest;
        }
    }
    if let Some(name) = command.strip_prefix("switch to ") {
        let app = match name {
            "chrome" | "google chrome" => Some("Chrome"),
            "brave" | "brave browser" => Some("Brave"),
            "firefox" | "mozilla firefox" => Some("Firefox"),
            "edge" | "microsoft edge" => Some("Edge"),
            "note pad" | "notepad" => Some("Notepad"),
            "calculator" => Some("Calculator"),
            _ => None,
        };
        if let Some(app) = app {
            return Some(Action::Switch { app: app.into() });
        }
    }
    use WindowOp::*;
    let op = match command {
        "scroll up" | "scroll upwards" => Some(Up),
        "scroll down" | "scroll downwards" => Some(Down),
        "next tab" | "switch to the next tab" => Some(NextTab),
        "previous tab" | "switch to the previous tab" => Some(PreviousTab),
        "new tab" | "open a new tab" | "open new tab" => Some(NewTab),
        "go back" => Some(Back),
        "go forward" => Some(Forward),
        "snap left"
        | "move the window left"
        | "move this window to the left"
        | "snap window left" => Some(Left),
        "snap right"
        | "move the window right"
        | "move this window to the right"
        | "snap window right" => Some(Right),
        "minimize it" | "ونڈو منیمائز کرو" | "ونڈو کو منیمائز کرو" => {
            Some(Minimize)
        }
        "ونڈو میکسیمائز کرو" => Some(Maximize),
        "ونڈو بند کرو" => Some(Close),
        _ => {
            let (verb, object) = command.split_once(' ').unwrap_or((command, ""));
            if matches!(
                object,
                "" | "it"
                    | "this"
                    | "window"
                    | "this window"
                    | "the window"
                    | "current window"
                    | "the current window"
                    | "active window"
                    | "the active window"
                    | "this app"
                    | "the app"
                    | "this application"
                    | "the application"
            ) {
                match verb {
                    "minimize" | "minimise" => Some(Minimize),
                    "maximize" | "maximise" => Some(Maximize),
                    "restore" | "unminimize" => Some(Restore),
                    "center" | "centre" => Some(Center),
                    "close" if !object.is_empty() => Some(Close),
                    _ => None,
                }
            } else {
                None
            }
        }
    };
    if let Some(op) = op {
        return Some(Action::Window { op });
    }
    for start in ["highlight ", "show me ", "where is ", "find "] {
        if lower.starts_with(start) && !lower[start.len()..].contains(" on ") {
            let label = spoken[start.len()..]
                .trim()
                .trim_start_matches("the ")
                .trim_end_matches(" button");
            return Some(Action::Focus {
                label: label.to_owned(),
            });
        }
    }
    for start in [
        "take a note ",
        "create a note saying ",
        "make a note saying ",
        "write a note saying ",
    ] {
        if lower.starts_with(start) {
            let time = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs();
            return Some(Action::Note {
                name: format!("Note {time}.txt"),
                text: p[start.len()..].trim().into(),
            });
        }
    }
    if let Some(("launch" | "open" | "start", name)) = command.split_once(' ') {
        let app = match name.strip_prefix("the ").unwrap_or(name) {
            "notepad" | "note pad" => Some("Notepad"),
            "calculator" => Some("Calculator"),
            "settings" | "windows settings" => Some("Settings"),
            _ => None,
        };
        if let Some(app) = app {
            return Some(Action::Launch { app: app.into() });
        }
    }
    if lower.starts_with("open https://") {
        return Some(Action::Browse { url: p[5..].into() });
    }
    if lower.starts_with("click ") {
        return Some(Action::Click {
            label: spoken[6..].into(),
        });
    }
    if lower.starts_with("type ") {
        return Some(Action::Type {
            text: p[5..].into(),
        });
    }
    if lower == "inspect window" {
        return Some(Action::Inspect {});
    }
    if lower.starts_with("note ") {
        let (name, text) = p[5..].split_once(':')?;
        return Some(Action::Note {
            name: name.trim().into(),
            text: text.trim().into(),
        });
    }
    None
}
pub fn save_new(dir: &Path, name: &str, text: &str) -> Result<std::path::PathBuf> {
    if !safe_name(name) || !dir.is_absolute() || !dir.is_dir() {
        return Err("Choose a folder and a simple .txt file name.".into());
    }
    let path = dir.join(name);
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
        .map_err(|e| {
            format!("Could not create {name}. Existing files are never overwritten. {e}")
        })?;
    file.write_all(text.as_bytes())
        .and_then(|_| file.sync_all())
        .map_err(|e| format!("Write failed. Check for a partial file. {e}"))?;
    drop(file);
    if fs::read(&path).ok().as_deref() != Some(text.as_bytes()) {
        return Err("Could not verify the saved text.".into());
    }
    Ok(path)
}
#[derive(Default)]
pub struct Gate(AtomicU64);
impl Gate {
    pub fn start(&self) -> u64 {
        self.0.fetch_add(1, Ordering::SeqCst) + 1
    }
    pub fn check(&self, id: u64) -> Result<()> {
        if id == self.0.load(Ordering::SeqCst) {
            Ok(())
        } else {
            Err("Stopped".into())
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn permission_boundary() {
        let permissions:Permissions=serde_json::from_str(r#"{"launch":true,"note":true,"browse":false,"inspect":false,"type":true,"click":true}"#).unwrap();
        for cmd in [
            "Click Back",
            "Type text",
            "Inspect window",
            "Open https://example.org",
        ] {
            assert!(permissions.check(&quick(cmd).unwrap()).is_err());
        }
        assert!(permissions.check(&quick("Open Notepad").unwrap()).is_ok());
    }
    #[test]
    fn spoken() {
        assert_eq!(quick("Please open Calculator."), quick("open calculator"));
        assert_eq!(quick("Where is the Back button?"), quick("Highlight Back"));
        assert!(matches!(
            quick("Take a note Call home."),
            Some(Action::Note { .. })
        ));
        assert_eq!(quick("Click Back."), quick("Click Back"));
    }
    #[test]
    fn window_routing() {
        for prompt in [
            "minimize",
            "Minimize the window.",
            "Can you please minimise this window?",
            "minimize the active window please",
            "ونڈو بند کرو",
        ] {
            assert!(
                matches!(quick(prompt), Some(Action::Window { .. })),
                "{prompt}"
            );
        }
        for prompt in [
            "don't open notepad",
            "minimize and open notepad",
            "don't minimize it",
            "how do i open notepad",
            "open it",
            "minimize notepad",
            "please open calculator then close it",
        ] {
            assert_eq!(quick(prompt), None, "{prompt}");
        }
        assert_eq!(
            quick("Please open the calculator."),
            Some(Action::Launch {
                app: "Calculator".into()
            })
        );
        assert_eq!(
            quick("open note pad"),
            Some(Action::Launch {
                app: "Notepad".into()
            })
        );
        assert_eq!(
            quick("Switch to note pad"),
            Some(Action::Switch {
                app: "Notepad".into()
            })
        );
        assert!(!WindowOp::Close.instant());
        assert_ne!(quick("maximize it"), quick("minimize it"));
    }
    #[test]
    fn limits() {
        for name in [
            "../note.txt",
            "con.txt",
            "NUL.txt",
            "COM1.txt",
            "a:b.txt",
            "evil.exe",
            "a.b.txt",
            " .txt",
        ] {
            assert!(!safe_name(name))
        }
    }
    #[test]
    fn domains() {
        for url in [
            "javascript:hello",
            "https://user@abc.com",
            "https://127.0.0.1",
            "https://example.com/\n",
            "file:///x",
            "https://bad.org\\x",
            "https://example.com/ --run",
        ] {
            assert!(!safe_site(url))
        }
        assert!(safe_site("https://github.com/NittinChughani/Defri"))
    }
    #[test]
    fn reject_other_tools() {
        assert!(serde_json::from_str::<Action>(r#"{"kind":"exec","command":"foo"}"#).is_err());
        assert!(serde_json::from_str::<Action>(r#"{"kind":"inspect","extra":1}"#).is_err());
        assert!(Action::Launch {
            app: "Shell".into()
        }
        .validate()
        .is_err())
    }
    #[test]
    fn cancel() {
        let gate = Gate::default();
        let a = gate.start();
        let b = gate.start();
        assert!(gate.check(a).is_err());
        assert!(gate.check(b).is_ok())
    }
    #[test]
    fn round_trip() {
        let root = std::env::temp_dir().join(format!("defri-test-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let Action::Note { name, text } = quick("Note Intro.txt: Hello: Defri").unwrap() else {
            panic!()
        };
        let path = save_new(&root, &name, &text).unwrap();
        assert!(save_new(&root, &name, "replace").is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "Hello: Defri");
        fs::remove_file(path).unwrap();
        fs::remove_dir(root).unwrap();
    }
}
