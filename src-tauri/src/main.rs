// Prevents an extra console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // Elevated helper modes: Raven re-runs itself as admin for these, then exits with a status code.
    let args: Vec<String> = std::env::args().collect();
    match args.get(1).map(String::as_str) {
        Some("--nv") => {
            let apis = args.get(2).and_then(|a| a.parse().ok()).unwrap_or(0);
            let latency = args.get(3).is_some_and(|a| a == "1");
            std::process::exit(raven_lib::nv::set(&raven_lib::core::latest_roblox(), apis, latency));
        }
        Some("--unlock") => std::process::exit(if raven_lib::gamma::unlock() { 0 } else { 1 }),
        _ => raven_lib::run(),
    }
}
