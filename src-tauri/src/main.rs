#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#[cfg(windows)]
mod app;
mod core;
#[cfg(windows)]
mod desktop;
#[cfg(any(windows, test))]
mod model;
#[cfg(windows)]
fn main() {
    app::run()
}
#[cfg(not(windows))]
fn main() {
    eprintln!("The desktop build requires Windows.")
}
