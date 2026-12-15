// No console window in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod backend;
mod core;
mod crosshair;
mod gamma;
mod nv;
mod platform;
mod share;
mod toast;
mod ui;
mod updater;
mod win;

fn main() {
    // Elevated helper modes: Raven re-runs itself as admin for these, then exits with a status code.
    let args: Vec<String> = std::env::args().collect();
    match args.get(1).map(String::as_str) {
        Some("--nv") => {
            let apis = args.get(2).and_then(|a| a.parse().ok()).unwrap_or(0);
            let latency = args.get(3).is_some_and(|a| a == "1");
            std::process::exit(nv::set(&core::latest_roblox(), apis, latency));
        }
        Some("--unlock") => std::process::exit(if gamma::unlock() { 0 } else { 1 }),
        _ => {
            if !platform::first_instance() { return; }
            ui::run()
        }
    }
}
