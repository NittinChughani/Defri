#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#[cfg(windows)]
mod app;
mod core;
#[cfg(windows)]
mod desktop;
#[cfg(any(windows, test))]
mod model;
#[cfg(windows)]
mod packs;
#[cfg(windows)]
mod stream;
#[cfg(windows)]
fn main() {
    let args: Vec<_> = std::env::args_os().collect();
    if args.get(1).is_some_and(|a| a == "--speech-check") {
        let result = (|| {
            let root = args
                .get(2)
                .map(std::path::PathBuf::from)
                .ok_or("Missing runtime directory.")?;
            let wav = args
                .get(3)
                .map(std::path::PathBuf::from)
                .ok_or("Missing test audio.")?;
            stream::check_installed(&root, &wav)
        })();
        std::process::exit(if result.is_ok() { 0 } else { 1 });
    }
    if std::env::args().any(|a| a == "--speech-worker") {
        stream::worker();
        return;
    }
    app::run()
}
#[cfg(not(windows))]
fn main() {
    eprintln!("The desktop build requires Windows.")
}
