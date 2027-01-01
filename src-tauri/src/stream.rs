//! One offline English model per process. Only incremental 16 kHz PCM enters a turn.
use crate::core::Result;
use libloading::os::windows::{
    Library, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR, LOAD_LIBRARY_SEARCH_SYSTEM32,
};
use std::{
    ffi::{c_char, c_void, CStr, CString},
    path::Path,
    ptr::null_mut,
};

type Handle = *mut c_void;
type Free = unsafe extern "C" fn(Handle);
type Read = unsafe extern "C" fn(Handle) -> *const c_char;
type Create = unsafe extern "C" fn(Handle, f32) -> Handle;
type Feed = unsafe extern "C" fn(Handle, *const c_char, i32) -> i32;

pub struct Decoder {
    model: Handle,
    recognizer: Handle,
    turn: u64,
    bytes: usize,
    prefix: String,
    create: Create,
    words: unsafe extern "C" fn(Handle,i32),
    uncertain: bool,
    feed: Feed,
    partial: Read,
    segment: Read,
    finish: Read,
    free: Free,
    release: Free,
    _library: Library,
}
// Vosk allows sequential access across threads. The only shared owner is a
// Mutex, all operations need &mut self, and borrowed result pointers never escape.
unsafe impl Send for Decoder {}
impl Drop for Decoder {
    fn drop(&mut self) {
        self.reset();
        if !self.model.is_null() {
            unsafe {
                (self.release)(self.model);
            }
        }
    }
}
impl Decoder {
    pub fn load(root: &Path) -> Result<Self> {
        Self::load_at(root, false)
    }
    fn load_at(root: &Path, relative: bool) -> Result<Self> {
        let dir = root.join("english");
        // Vosk opens model files through a narrow C API on Windows. The
        // worker starts in the English directory so this path is ASCII even
        // when the installation folder contains Unicode characters.
        let model_path = if relative {
            std::path::PathBuf::from("model")
        } else {
            dir.join("model")
        };
        let path = CString::new(model_path.to_str().ok_or("Invalid model path.")?)
            .map_err(|e| e.to_string())?;
        let bad = "English speech files unavailable. Repair Defri.";
        // ABI from vosk_api.h in the pinned 0.3.45 Windows wheel. Resolve
        // everything before allocating the model and keep the library alive.
        unsafe {
            let dll = Library::load_with_flags(
                dir.join("libvosk.dll"),
                LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32,
            )
            .map_err(|e| format!("{bad} {e}"))?;
            macro_rules! symbol {
                ($name:literal,$ty:ty) => {
                    *dll.get::<$ty>($name)
                        .map_err(|_| format!("{bad} Missing speech engine entry point."))?
                };
            }
            let load = symbol!(
                "vosk_model_new",
                unsafe extern "C" fn(*const c_char) -> Handle
            );
            let log = symbol!("vosk_set_log_level", unsafe extern "C" fn(i32));
            log(-1);
            let mut decoder = Self {
                create: symbol!("vosk_recognizer_new", Create),
                words: symbol!("vosk_recognizer_set_words", unsafe extern "C" fn(Handle,i32)),
                uncertain: false,
                feed: symbol!("vosk_recognizer_accept_waveform", Feed),
                partial: symbol!("vosk_recognizer_partial_result", Read),
                segment: symbol!("vosk_recognizer_result", Read),
                finish: symbol!("vosk_recognizer_final_result", Read),
                free: symbol!("vosk_recognizer_free", Free),
                release: symbol!("vosk_model_free", Free),
                model: null_mut(),
                recognizer: null_mut(),
                turn: 0,
                bytes: 0,
                prefix: String::new(),
                _library: dll,
            };
            decoder.model = load(path.as_ptr());
            if decoder.model.is_null() {
                return Err(format!("{bad} The speech model could not be opened."));
            }
            Ok(decoder)
        }
    }
    pub fn reset(&mut self) {
        if !self.recognizer.is_null() {
            unsafe {
                (self.free)(self.recognizer);
            }
            self.recognizer = null_mut();
        }
        self.bytes = 0;
        self.prefix.clear();
    }
    pub fn push(&mut self, id: u64, pcm: &[u8], end: bool) -> Result<String> {
        if pcm.len() > 8192 || pcm.len() % 2 != 0 || (pcm.is_empty() && !end) {
            return Err("Invalid audio block.".into());
        }
        if self.turn != id || self.recognizer.is_null() {
            self.reset();
            self.turn = id;
            self.recognizer = unsafe { (self.create)(self.model, 16000.) };
            if self.recognizer.is_null() {
                return Err("Could not start listening.".into());
            }
            self.uncertain = false;
            unsafe { (self.words)(self.recognizer,1); }
        }
        self.bytes += pcm.len();
        if self.bytes > 960000 {
            self.reset();
            return Err("Speak for up to 30 seconds.".into());
        }
        let status = if pcm.is_empty() {
            0
        } else {
            unsafe { (self.feed)(self.recognizer, pcm.as_ptr().cast(), pcm.len() as i32) }
        };
        if status < 0 {
            self.reset();
            return Err("Speech interrupted. Please repeat.".into());
        }
        let (read, key) = if end {
            (self.finish, "text")
        } else if status == 1 {
            (self.segment, "text")
        } else {
            (self.partial, "partial")
        };
        let raw = unsafe { read(self.recognizer) };
        if raw.is_null() {
            return Err("No speech result.".into());
        }
        let data: serde_json::Value =
            serde_json::from_slice(unsafe { CStr::from_ptr(raw) }.to_bytes())
                .map_err(|e| e.to_string())?;
        if let Some(words) = data["result"].as_array() {
            self.uncertain |= words.iter().any(|word| word["conf"].as_f64().is_some_and(|v| v < 0.70));
        }
        let text = format!("{} {}", self.prefix, data[key].as_str().unwrap_or_default())
            .trim()
            .to_owned();
        if end {
            self.reset();
            if text.is_empty() {
                return Err("I didn’t catch that. Please repeat.".into());
            }
        } else if status == 1 {
            self.prefix = text.clone();
        }
        Ok(text)
    }
}
// Keep the native recognizer in a dedicated process. Its working directory
// is private, and Vosk always sees an ASCII relative model path.
use serde::{Deserialize, Serialize};
use std::{
    io::{BufRead, BufReader, Write},
    os::windows::process::CommandExt,
    process::{Child, Command, Stdio},
    sync::mpsc::{sync_channel, Receiver, RecvTimeoutError, SyncSender},
    time::{Duration, Instant},
};

#[derive(Serialize, Deserialize)]
struct Request {
    id: u64,
    audio: String,
    end: bool,

}
#[derive(Serialize, Deserialize)]
struct Reply {
    uncertain: bool,
    text: String,
    error: Option<String>,
}

fn reply(out: &mut impl Write, uncertain: bool, result: Result<String>) -> std::io::Result<()> {
    let message = match result {
        Ok(text) => Reply { uncertain, text, error: None },
        Err(error) => Reply {
            uncertain,
            text: String::new(),
            error: Some(error),
        },
    };
    serde_json::to_writer(&mut *out, &message)?;
    out.write_all(b"\n")?;
    out.flush()
}
pub fn worker() {
    use base64::{engine::general_purpose::STANDARD, Engine};
    let mut out = std::io::stdout().lock();
    let root = match std::env::current_dir() {
        Ok(dir) => dir.parent().map(Path::to_path_buf),
        Err(_) => None,
    };
    let mut decoder = match root
        .ok_or("Invalid speech directory.".into())
        .and_then(|root| Decoder::load_at(&root, true))
    {
        Ok(d) => {
            if reply(&mut out, false, Ok(String::new())).is_err() {
                return;
            }
            d
        }
        Err(e) => {
            let _ = reply(&mut out, false, Err(e));
            return;
        }
    };
    for line in std::io::stdin()
        .lock()
        .lines()
        .map_while(std::result::Result::ok)
    {
        if line.len() > 16000 {
            break;
        }
        let result = (|| -> Result<String> {
            let r: Request = serde_json::from_str(&line).map_err(|e| e.to_string())?;
            let bytes = STANDARD.decode(r.audio).map_err(|e| e.to_string())?;
            decoder.push(r.id, &bytes, r.end)
        })();
        if reply(&mut out, decoder.uncertain, result).is_err() {
            break;
        }
    }
}
pub struct Worker {
    pub uncertain: bool,
    child: Child,
    input: SyncSender<Request>,
    output: Receiver<Reply>,
}
impl Worker {
    pub fn start(root: &Path) -> Result<Self> {
        Self::start_checked(root,||Ok(()))
    }
    pub fn start_checked(root:&Path,check:impl Fn()->Result<()>) -> Result<Self> {
        check()?;
        let mut child = Command::new(std::env::current_exe().map_err(|e| e.to_string())?)
            .arg("--speech-worker")
            .current_dir(root.join("english"))
            .creation_flags(0x08000000)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("Could not start English speech: {e}"))?;
        let mut stdin = child.stdin.take().ok_or("Speech input unavailable.")?;
        let mut stdout = BufReader::new(child.stdout.take().ok_or("Speech output unavailable.")?);
        let (input, requests) = sync_channel::<Request>(1);
        let (replies, output) = sync_channel::<Reply>(1);
        let mut worker = Self { uncertain: false, child, input, output };
        // Both pipe ends can block. Only this thread touches them. Dropping
        // Worker kills the process and closes both handles even on a hung write.
        std::thread::Builder::new().name("defri-speech-io".into()).spawn(move || {
            let mut line = String::new();
            loop {
                line.clear();
                if !matches!(stdout.read_line(&mut line), Ok(n) if n > 0 && n <= 65536) { break; }
                let Ok(reply) = serde_json::from_str::<Reply>(&line) else { break };
                if replies.send(reply).is_err() { break; }
                let Ok(request) = requests.recv() else { break };
                if serde_json::to_writer(&mut stdin, &request).is_err()
                    || stdin.write_all(b"\n").and_then(|_| stdin.flush()).is_err() { break; }
            }
        }).map_err(|e| e.to_string())?;
        worker.receive(Duration::from_secs(8), check)?;
        Ok(worker)
    }
    fn receive(&mut self, budget: Duration, check: impl Fn() -> Result<()>) -> Result<String> {
        let reply = wait_for_reply(&self.output, budget, check)?;
        self.uncertain = reply.uncertain;
        match reply.error {
            Some(e) => Err(e),
            None => Ok(reply.text),
        }
    }
    pub fn push_checked(&mut self, id: u64, audio: String, end: bool, check: impl Fn() -> Result<()>) -> Result<String> {
        check()?;
        self.input.try_send(Request { id, audio, end })
            .map_err(|_| "English speech engine stopped. Try again.")?;
        self.receive(Duration::from_secs(2), check)
    }
    pub fn push(&mut self, id: u64, audio: String, end: bool) -> Result<String> {
        self.push_checked(id, audio, end, || Ok(()))
    }
}

fn wait_for_reply(rx: &Receiver<Reply>, budget: Duration, check: impl Fn() -> Result<()>) -> Result<Reply> {
    let started = Instant::now();
    loop {
        check()?;
        let left = budget.saturating_sub(started.elapsed());
        if left.is_zero() { return Err("Speech stalled. The engine will restart on the next request.".into()); }
        match rx.recv_timeout(left.min(Duration::from_millis(40))) {
            Ok(reply) => return Ok(reply),
            Err(RecvTimeoutError::Timeout) => continue,
            Err(RecvTimeoutError::Disconnected) => return Err("English speech engine stopped. Try again.".into()),
        }
    }
}
impl Drop for Worker {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
// Exercise the same worker and pipe protocol used by the installed UI.
pub fn check_installed(root: &Path, wav: &Path) -> Result<()> {
    use base64::{engine::general_purpose::STANDARD, Engine};
    let mut worker = Worker::start(root)?;
    for (index, path) in [wav.to_path_buf(), wav.with_extension("window.wav")]
        .iter()
        .enumerate()
    {
        let data = std::fs::read(path).map_err(|e| e.to_string())?;
        let start = data
            .windows(4)
            .position(|v| v == b"data")
            .ok_or("Invalid test WAV.")?
            + 8;
        let pcm = data.get(start..).ok_or("Invalid test WAV.")?;
        for chunk in pcm.chunks(4096) {
            worker.push(index as u64, STANDARD.encode(chunk), false)?;
        }
        let text = worker.push(index as u64, String::new(), true)?;
        use crate::{core::Action, route::Request};
        let steps = Request::new(&text)
            .direct()?
            .ok_or("Speech did not route.")?;
        match (index, steps.as_slice()) {
            (0, [Action::Launch { app }]) if app == "Calculator" => {}
            (1, [Action::Window { op }]) => crate::desktop::window::exercise_minimize(*op)?,
            _ => return Err(format!("Unexpected speech result: {text}")),
        }
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::{quick, Action};
    #[test]
    fn stalled_or_cancelled_worker_is_bounded() {
        let (tx, rx) = sync_channel(1);
        assert!(wait_for_reply(&rx, Duration::from_millis(10), || Ok(())).err().unwrap().contains("stalled"));
        assert_eq!(wait_for_reply(&rx, Duration::from_secs(2), || Err("cancelled".into())).err().unwrap(), "cancelled");
        drop(tx);
        assert!(wait_for_reply(&rx, Duration::from_secs(2), || Ok(())).err().unwrap().contains("stopped"));
    }
    #[test]
    fn streamed_speech_routes_without_a_planner() {
        let Some(wav) = std::env::var_os("DEFRI_TEST_WAV") else {
            return;
        };
        let mut timings = String::new();
        let mut decoder =
            Decoder::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("runtime")).unwrap();
        for (i, path) in [
            std::path::PathBuf::from(&wav),
            Path::new(&wav).with_extension("window.wav"),
        ]
        .iter()
        .enumerate()
        {
            let audio = std::fs::read(path).unwrap();
            let start = audio.windows(4).position(|v| v == b"data").unwrap() + 8;
            let mut partial = false;
            let processing = std::time::Instant::now();
            for chunk in audio[start..].chunks(4096) {
                partial |= !decoder.push(i as u64, chunk, false).unwrap().is_empty();
            }
            let clock = std::time::Instant::now();
            let text = decoder.push(i as u64, &[], true).unwrap();
            let action = quick(&text);
            let flush = clock.elapsed();
            timings.push_str(&format!("Synthetic {text:?}, {} ms audio, {:.1} ms processing all blocks, {:.1} ms final flush and route\n",(audio.len()-start)/32,processing.elapsed().as_secs_f64()*1000.,flush.as_secs_f64()*1000.));
            assert!(partial);
            assert_eq!(
                action,
                quick(if i == 0 {
                    "open calculator"
                } else {
                    "minimize the window"
                }),
                "{text}"
            );
            assert!(!matches!(action,Some(Action::Launch{app}) if app=="Notepad"));
        }
        let _replay = crate::model::REPLAY.lock().unwrap_or_else(|e| e.into_inner());
        // Replay both reported failures through the bundled decoder, including
        // the real second reading when the first one is uncertain.
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("runtime");
        let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        use base64::{engine::general_purpose::STANDARD, Engine};
        use crate::route::{Request as Command, reconcile};
        for (i, (file, expected)) in [
            ("youtube.wav", "open youtube"),
            ("recycle.wav", "open recycle bin"),
            ("search.wav", "search you tube in the search bar"),
        ].iter().enumerate() {
            let audio = std::fs::read(Path::new(&wav).with_extension(file)).unwrap();
            let start = audio.windows(4).position(|v| v == b"data").unwrap() + 8;
            let pcm = &audio[start..];
            let id = 10 + i as u64;
            for chunk in pcm.chunks(4096) { decoder.push(id, chunk, false).unwrap(); }
            let clock = Instant::now();
            let first = decoder.push(id, &[], true).unwrap();
            let retry = Command::new(&first).needs_second_pass(decoder.uncertain);
            let text = if retry {
                let second = runtime.block_on(crate::model::transcribe(root.clone(), STANDARD.encode(pcm), "en".into())).unwrap();
                reconcile(&first, &second.text).unwrap_or_else(|e| panic!("{file}: {first} / {second:?}: {e}"))
            } else { first.clone() };
            let routes = Command::new(&text).direct();
            assert_eq!(routes, Command::new(expected).direct(), "{file}: {first} / {text}");
            timings.push_str(&format!("Synthetic {expected:?}, second pass {retry}, {:.1} ms final flush and route\n", clock.elapsed().as_secs_f64()*1000.));
        }
        std::fs::write(Path::new(&wav).with_extension("timings.txt"), timings).unwrap();
    }
}
