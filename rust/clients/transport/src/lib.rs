//! A single clock for device deadlines. Only request/response clients enable HTTP.
#![warn(clippy::undocumented_unsafe_blocks)]

#[cfg(feature = "http")]
pub mod http;

#[cfg(target_os = "espidf")]
unsafe extern "C" {
    safe fn esp_timer_get_time() -> i64;
    fn media_hash(bytes: *const u8, len: usize, out: *mut u8) -> bool;
}

/// Monotonic milliseconds since boot. Use only differences and deadlines.
#[cfg(target_os = "espidf")]
pub fn now() -> u64 {
    esp_timer_get_time() as u64 / 1000
}

/// Monotonic milliseconds since the first call in this process.
#[cfg(not(target_os = "espidf"))]
pub fn now() -> u64 {
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    START
        .get_or_init(std::time::Instant::now)
        .elapsed()
        .as_millis() as u64
}

/// The board adapter computes SHA-256 using the platform implementation.
#[cfg(target_os = "espidf")]
pub fn hash(bytes: &[u8]) -> Option<[u8; 32]> {
    let mut digest = [0; 32];
    // SAFETY: The adapter writes exactly one digest on success.
    unsafe { media_hash(bytes.as_ptr(), bytes.len(), digest.as_mut_ptr()) }.then_some(digest)
}
