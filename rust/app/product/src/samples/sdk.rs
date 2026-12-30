//! The application lends one external framebuffer to LVGL until reset.
//! ESP-EMU reads that same address after each UART marker.
use super::*;
use crate::platform::heap::Heap;
const BYTES: usize = 466 * 466 * 2;
unsafe extern "C" {
    fn media_test_frame(words: usize, total: *mut usize) -> *mut u32;
}
impl<'a, D: Dial> Trace<'a, D> {
    pub(super) fn on_device(runtime: &'a Runtime, dial: D) -> Self {
        let mut total = 0;
        // SAFETY: this single startup allocation is word aligned, zeroed and
        // verified as external RAM. Only Screen owns access to its contents.
        let ptr = unsafe { media_test_frame(BYTES / 4, &mut total) };
        assert!(!ptr.is_null(), "Dial needs a PSRAM framebuffer");
        // SAFETY: media_test_frame returned the requested word count. The screen
        // receives the only mutable slice until reset.
        let frame = unsafe { std::slice::from_raw_parts_mut(ptr, BYTES / 4) };
        println!("FRAME psram={total} bytes={BYTES}");
        Self::new(dial, Screen::with_frame(runtime, frame), ptr as usize)
    }
    pub(super) fn report(&self, state: &str) {
        let stats = Heap::Internal.snapshot();
        println!(
            "RAM free={} low={} largest={}",
            stats.free, stats.minimum, stats.largest
        );
        println!("DIAL {:#x} {BYTES} {state}", self.frames);
    }
}
#[unsafe(no_mangle)]
pub extern "C" fn app_main() {
    let runtime = Runtime::init();
    #[cfg(feature = "ram-room")]
    room::run(&runtime);
    #[cfg(feature = "ram-receiver")]
    monitor::run(&runtime);
}
