// Look up an exact local Start menu display name, never an executable path
// or an argument supplied by speech or by the planner.
use super::{Apartment, Gate, Result};
use std::{
    collections::BTreeSet,
    os::windows::{ffi::OsStrExt, fs::MetadataExt},
    path::{Path, PathBuf},
    process::Command,
};
use windows::{
    core::{Interface, GUID, PCWSTR},
    Win32::{
        Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT,
        System::Com::*,
        UI::Shell::*,
    },
};

fn folder(id: &GUID) -> Option<PathBuf> {
    unsafe {
        let raw = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok()?;
        let path = raw.to_string();
        CoTaskMemFree(Some(raw.0.cast()));
        let path = PathBuf::from(path.ok()?);
        if !local(&path) { return None; }
        Some(path)
    }
}

fn local(path: &Path) -> bool {
    matches!(path.components().next(), Some(std::path::Component::Prefix(prefix))
        if matches!(prefix.kind(), std::path::Prefix::Disk(_))) && path.is_absolute()
}

fn shortcut(path: &Path) -> Option<PathBuf> {
    let name: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        let persist: IPersistFile = link.cast().ok()?;
        persist.Load(PCWSTR(name.as_ptr()), STGM_READ).ok()?;
        let mut args = vec![0u16; 32768];
        link.GetArguments(&mut args).ok()?;
        if args[0] != 0 { return None; }
        let mut file = vec![0u16; 32768];
        link.GetPath(&mut file, std::ptr::null_mut(), 0).ok()?;
        let end = file.iter().position(|c| *c == 0)?;
        let target = PathBuf::from(String::from_utf16(&file[..end]).ok()?);
        if !local(&target) { return None; }
        target.canonicalize().ok()
    }
}

fn eligible(path: &Path, roots: &[PathBuf]) -> bool {
    let name = path.file_name().unwrap_or_default().to_string_lossy().to_ascii_lowercase();
    name.ends_with(".exe") && roots.iter().any(|root| path.starts_with(root))
        && !["unins", "install", "update", "setup", "repair", "remove", "helper", "cleanup"]
            .iter().any(|word| name.contains(word))
}

type Index = std::collections::BTreeMap<String, Vec<PathBuf>>;
static INDEX: std::sync::Mutex<Option<(std::time::Instant, Index)>> = std::sync::Mutex::new(None);

fn index(gate: &Gate, id: u64) -> Result<Index> {
    let mut dirs: Vec<_> = [FOLDERID_CommonPrograms, FOLDERID_Programs].iter()
        .filter_map(folder).map(|path| (path, 0)).collect();
    let mut index = Index::new();
    let mut budget = 5000usize;
    while let Some((dir, depth)) = dirs.pop() {
        gate.check(id)?;
        let Ok(entries) = dir.read_dir() else { continue };
        for entry in entries.flatten() {
            budget = budget.checked_sub(1).ok_or("Start menu too large to confirm a unique app.")?;
            let Ok(info) = entry.metadata() else { continue };
            if info.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0 { continue; }
            let path = entry.path();
            if info.is_dir() && depth < 4 {
                dirs.push((path, depth+1));
            } else if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("lnk"))
            {
                if let Some(name) = path.file_stem().and_then(|v| v.to_str()) {
                    index.entry(name.to_lowercase()).or_default().push(path);
                }
            }
        }
    }
    Ok(index)
}

pub fn launch(name: &str, gate: &Gate, id: u64) -> Result<String> {
    unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).ok().map_err(|e| e.to_string())?; }
    let _apartment = Apartment;
    let roots: Vec<_> = [FOLDERID_ProgramFiles, FOLDERID_ProgramFilesX86, FOLDERID_UserProgramFiles]
        .iter().filter_map(folder).filter_map(|p| p.canonicalize().ok()).collect();
    // Cache display names only. Reopen and validate every shortcut at use.
    let key = name.to_lowercase();
    let paths = {
        let mut cache = INDEX.lock().unwrap();
        let cached = cache.as_ref().filter(|(at, _)| at.elapsed().as_secs() < 60)
            .and_then(|(_, entries)| entries.get(&key)).cloned();
        if let Some(hit) = cached { hit } else {
            let entries = index(gate, id)?;
            let found = entries.get(&key).cloned().unwrap_or_default();
            *cache = Some((std::time::Instant::now(), entries));
            found
        }
    };
    let mut matched = BTreeSet::new();
    for path in paths {
        gate.check(id)?;
        if !path.symlink_metadata().is_ok_and(|m| m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT.0 == 0) { continue; }
        if let Some(exe) = shortcut(&path).filter(|p| eligible(p, &roots) && p.is_file()) {
            matched.insert(exe);
        }
    }
    if matched.len() > 1 { return Err(format!("Multiple installed apps match “{name}”.")); }
    let exe = matched.pop_first().ok_or_else(|| format!("I couldn’t find “{name}”. Try its exact app name or a website."))?;
    gate.check(id)?;
    Command::new(exe).spawn().map_err(|e| e.to_string())?;
    Ok(format!("Started {name}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn read_a_real_shortcut_without_running_it() {
        use windows::core::HSTRING;
        let file = std::env::temp_dir().join(format!("defri-shortcut-{}.lnk", std::process::id()));
        let exe = std::env::current_exe().unwrap();
        unsafe {
            CoInitializeEx(None, COINIT_MULTITHREADED).ok().unwrap();
            let _apt = Apartment;
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).unwrap();
            link.SetPath(&HSTRING::from(exe.as_os_str())).unwrap();
            let persist: IPersistFile = link.cast().unwrap();
            let path = HSTRING::from(file.as_os_str());
            persist.Save(&path, true).unwrap();
            assert_eq!(shortcut(&file), Some(exe.canonicalize().unwrap()));
            link.SetArguments(&HSTRING::from("--example")).unwrap();
            persist.Save(&path, true).unwrap();
            assert!(shortcut(&file).is_none());
        }
        std::fs::remove_file(file).unwrap();
    }

    #[test]
    fn restrict_start_menu_targets() {
        let roots = [PathBuf::from(r"C:\Program Files")];
        assert!(eligible(Path::new(r"C:\Program Files\Example\Editor.exe"), &roots));
        for path in [r"C:\Downloads\Editor.exe", r"C:\Program Files\Example\unins001.exe",
                     r"C:\Program Files\Example\Editor.cmd", r"C:\Program FilesAlt\Editor.exe"] {
            assert!(!eligible(Path::new(path), &roots));
        }
        assert!(!local(Path::new(r"\\example\share\Editor.exe")));
    }
}
