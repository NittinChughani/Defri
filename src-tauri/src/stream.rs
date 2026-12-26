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
        let dir = root.join("english");
        let path = CString::new(dir.join("model").to_str().ok_or("Invalid model path.")?)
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
                    *dll.get::<$ty>($name).map_err(|_| bad)?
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
                return Err(bad.into());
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
#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::{quick, Action};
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
        std::fs::write(Path::new(&wav).with_extension("timings.txt"), timings).unwrap();
    }
}
