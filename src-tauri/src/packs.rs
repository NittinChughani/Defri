//! Optional, fixed model assets. No user-provided URLs, arguments or paths.
use crate::{core::Result, desktop};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::Read,
    os::windows::{process::CommandExt,fs::OpenOptionsExt},
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};
use tauri::Emitter;

#[derive(Deserialize)]
struct Pack {
    name: String,
    url: String,
    sha256: String,
    size: u64,
}
fn manifest() -> [Pack; 3] {
    serde_json::from_str(include_str!("../packs.json")).expect("pack manifest")
}
// Hold a Windows read lease with write and delete sharing disabled. This
// makes the cache valid for the lifetime of this process, even for same-size
// changes. The installer must update a closed app.
static READY:[std::sync::Mutex<Option<(std::path::PathBuf,fs::File)>>;3]=
    [const {std::sync::Mutex::new(None)};3];

pub fn require(root:&Path,index:usize)->Result<()> {
    let packs=manifest();
    let p=packs.get(index).ok_or("Unknown model.")?;
    let path=root.join(&p.name);
    let mut slot=READY[index].lock().map_err(|_|"Model cache unavailable.")?;
    if slot.as_ref().is_some_and(|(verified,_)|verified==&path) {return Ok(());}
    let file=verified_file(&path,p,&AtomicBool::new(false))?;
    *slot=Some((path,file));
    Ok(input)
}
fn verify(path:&Path,pack:&Pack,stop:&AtomicBool)->Result<()> {
    verified_file(path,pack,stop).map(drop)
}
fn publish(temp:&Path,path:&Path,pack:&Pack,stop:&AtomicBool)->Result<()> {
    verify(temp,pack,stop)?;
    if stop.load(Ordering::Acquire) {return Err("Download cancelled.".into());}
    fs::rename(temp,path).map_err(|e|e.to_string())
}
pub fn installed(root: &Path) -> [bool; 3] {
    std::array::from_fn(|index|require(root,index).is_ok())
}
fn verified_file(path: &Path, pack: &Pack, stop: &AtomicBool) -> Result<fs::File> {
    let mut input=fs::OpenOptions::new().read(true).share_mode(1).open(path)
        .map_err(|_|"Model unavailable. Check Settings → Downloads.")?;
    if input.metadata().map_err(|e|e.to_string())?.len()!=pack.size {
        return Err("Incomplete model. Repair it in Settings → Downloads.".into());
    }
    let mut hash = Sha256::new();
    let mut buffer = vec![0; 524288];
    loop {
        if stop.load(Ordering::Acquire) {
            return Err("Download cancelled.".into());
        }
        let n = input.read(&mut buffer).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        hash.update(&buffer[..n]);
    }
    if hash
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>()
        != pack.sha256
    {
        return Err("File verification failed. Retry the download.".into());
    }
    Ok(input)
}
fn verify(path:&Path,pack:&Pack,stop:&AtomicBool)->Result<()> {
    verified_file(path,pack,stop).map(drop)
}
fn publish(temp:&Path,path:&Path,pack:&Pack,stop:&AtomicBool)->Result<()> {
    verify(temp,pack,stop)?;
    if stop.load(Ordering::Acquire) {return Err("Download cancelled.".into());}
    fs::rename(temp,path).map_err(|e|e.to_string())
}
pub fn install(app: &tauri::AppHandle, root: &Path, index: usize, stop: &AtomicBool) -> Result<()> {
    let packs = manifest();
    let p = packs.get(index).ok_or("Unknown pack.")?;
    let path = root.join(&p.name);
    if path.exists() && require(root,index).is_ok() {return Ok(());}
    let temp = path.with_extension("part");
    let mut cmd = desktop::system("curl.exe")?;
    // Do not inherit a user curl configuration or follow insecure redirects.
    let mut child = cmd
        .creation_flags(0x08000000)
        .args([
            "-q",
            "--fail",
            "--silent",
            "--location",
            "--proto",
            "=https",
            "--proto-redir",
            "=https",
            "--retry",
            "2",
            "--max-time",
            "1200",
            "--output",
        ])
        .arg(&temp)
        .arg(&p.url)
        .spawn()
        .map_err(|_| "Windows download service unavailable.")?;
    let result = (|| -> Result<()> {
        loop {
            if stop.load(Ordering::Acquire) {
                return Err("Download cancelled.".into());
            }
            if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
                if !status.success() {
                    return Err("Download failed. Check the connection and free space.".into());
                }
                break;
            }
            let bytes = fs::metadata(&temp).map(|m| m.len()).unwrap_or(0);
            let _ = app.emit("download", (100 * bytes / p.size).min(99));
            std::thread::sleep(Duration::from_millis(250));
        }
        let _ = app.emit("download", 100);
        publish(&temp,&path,p,stop)?;
        require(root,index)
    })();
    if result.is_err() {
        let _ = child.kill();
        let _ = child.wait();
        let _ = fs::remove_file(temp);
    }
    result
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn corruption_cancel_and_failed_publication_never_replace_a_model(){
        let dir=std::env::temp_dir().join(format!("defri-pack-{}",std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let file=dir.join("test.bin");
        let part=dir.join("test.part");
        let pack=Pack{name:"test.bin".into(),url:String::new(),size:4,
            sha256:format!("{:x}",Sha256::digest(b"good"))};
        fs::write(&file,b"good").unwrap();
        fs::write(&part,b"bad!").unwrap();
        let stop=AtomicBool::new(false);
        assert!(publish(&part,&file,&pack,&stop).is_err());
        fs::write(&part,b"good").unwrap();
        assert!(publish(&part,&file,&pack,&AtomicBool::new(true)).is_err());
        let lease=verified_file(&file,&pack,&stop).unwrap();
        assert!(fs::write(&file,b"bad!").is_err());
        assert!(publish(&part,&file,&pack,&stop).is_err());
        drop(lease);
        assert_eq!(fs::read(&file).unwrap(),b"good");
        publish(&part,&file,&pack,&stop).unwrap();
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn optional_weights_match_manifest() {
        if std::env::var_os("DEFRI_TEST_WAV").is_none() {
            return;
        }
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("runtime");
        assert_eq!(installed(&root), [true; 3]);
        for p in manifest() {
            verify(&root.join(&p.name), &p, &AtomicBool::new(false)).unwrap();
        }
    }
}
