#![cfg_attr(windows, windows_subsystem = "windows")]
#[cfg(windows)]
#[path = "../windows/mod.rs"]
mod windows;
fn main() -> std::process::ExitCode {
    #[cfg(windows)]
    match windows::run() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(message) => {
            windows::error(&message);
            std::process::ExitCode::FAILURE
        }
    }
    #[cfg(not(windows))]
    {
        eprintln!("The interactive simulator requires Windows.");
        std::process::ExitCode::FAILURE
    }
}
