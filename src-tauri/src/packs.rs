//! Optional, fixed model assets. No user-provided URLs, arguments or paths.
use crate::{core::Result, desktop};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::Read,
    os::windows::process::CommandExt,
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
pub fn installed(root: &Path) -> [bool; 3] {
    manifest().map(|p| fs::metadata(root.join(p.name)).is_ok_and(|m| m.len() == p.size))
}
fn verify(path: &Path, pack: &Pack, stop: &AtomicBool) -> Result<()> {
    let mut input = fs::File::open(path).map_err(|e| e.to_string())?;
    let mut hash = Sha256::new();
    let mut buffer = vec![0; 131072];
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
    Ok(())
}
pub fn install(app: &tauri::AppHandle, root: &Path, index: usize, stop: &AtomicBool) -> Result<()> {
    let packs = manifest();
    let p = packs.get(index).ok_or("Unknown pack.")?;
    let path = root.join(&p.name);
    if path.exists() {
        return verify(&path, p, stop);
    }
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
        verify(&temp, p, stop)?;
        fs::rename(&temp, &path).map_err(|e| e.to_string())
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
