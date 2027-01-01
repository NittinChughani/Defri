#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#[cfg(windows)]
mod app;
mod core;
mod controller;
#[cfg(windows)]
mod desktop;
#[cfg(any(windows, test))]
mod model;
mod places;
mod route;
#[cfg(windows)]
fn main() {
    app::run()
}
#[cfg(not(windows))]
fn main() {
    eprintln!("The desktop build requires Windows.")
}
