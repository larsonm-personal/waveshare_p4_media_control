pub mod controls;
pub mod discovery;
pub mod flash;
pub mod heap;
pub mod random;
pub(crate) mod sdk;
pub mod store;
pub mod task;
pub fn micros() -> u64 {
    // SAFETY: ESP-IDF makes the monotonic timer available before app_main.
    unsafe { sdk::esp_timer_get_time() as u64 }
}

pub(crate) fn console(args: std::fmt::Arguments<'_>) {
    use std::ffi::c_char;
    unsafe extern "C" {
        fn printf(format: *const c_char, ...) -> i32;
    }
    fn line(text: &str) {
        // SAFETY: on the 32-bit target a str fits in a signed C precision.
        // The constant format bounds the read without requiring a trailing NUL.
        unsafe {
            printf(c"%.*s\n".as_ptr(), text.len() as i32, text.as_ptr());
        }
    }
    if let Some(text) = args.as_str() {
        line(text);
    } else {
        line(&args.to_string());
    }
}
#[cfg(any(feature = "demo", feature = "board"))]
pub mod station;
#[cfg(not(any(feature = "ram-room", feature = "ram-receiver")))]
pub(crate) fn startup_failed(reason: &str) {
    println!("Startup failed. {reason}");
    #[cfg(any(feature = "board", feature = "ota"))]
    {
        use crate::device::update::Esp;
        use puck_update::Target;
        // A pending image which cannot start the display cannot ever be
        // confirmed. Return to the bootloader so it can roll back now.
        if Esp::default().pending() {
            std::process::abort();
        }
    }
}
pub mod console;
