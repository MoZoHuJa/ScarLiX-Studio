// Prevents an additional console window on Windows in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Some(code) = scarlix_studio_lib::cli::run_cli(&args) {
        std::process::exit(code);
    }
    scarlix_studio_lib::run()
}
