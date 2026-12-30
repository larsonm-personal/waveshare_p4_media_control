//! All firmware callers draw bytes from the running SDK. The board
//! enables the hardware source and the emulator installs its boot seed.
use super::sdk::esp_fill_random;
use std::fmt::Write;

pub fn fill(bytes: &mut [u8]) {
    // SAFETY: IDF fills this exclusive slice synchronously.
    unsafe { esp_fill_random(bytes.as_mut_ptr(), bytes.len()) };
}

pub fn bytes<const N: usize>() -> [u8; N] {
    let mut data = [0; N];
    fill(&mut data);
    data
}

pub fn ticket<const N: usize>() -> String {
    let mut value = String::with_capacity(2 * N);
    for byte in bytes::<N>() {
        write!(&mut value, "{byte:02x}").unwrap();
    }
    value
}
