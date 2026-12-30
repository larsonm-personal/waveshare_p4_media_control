use std::mem;

/// Read at most one byte from IDF's nonblocking console UART.
pub(crate) fn read_byte() -> Option<u8> {
    unsafe extern "C" {
        fn read(fd: i32, out: *mut u8, count: usize) -> isize;
    }
    let mut byte = 0;
    // SAFETY: fd 0 receives at most one byte into the local.
    let count = unsafe { read(0, &mut byte, 1) };
    (count == 1).then_some(byte)
}

#[derive(Default)]
pub struct Console {
    line: Vec<u8>,
    overflow: bool,
}
impl Console {
    // IDF's console UART is nonblocking. Preserve an incomplete command
    // across ticks, consume one complete line, discard overlong input.
    pub fn poll(&mut self) -> Option<String> {
        while let Some(byte) = read_byte() {
            if matches!(byte, b'\r' | b'\n') {
                if !self.line.is_empty() && !self.overflow {
                    return String::from_utf8(mem::take(&mut self.line)).ok();
                }
                self.overflow = false;
                self.line.clear();
            } else if self.line.len() < 39 {
                self.line.push(byte);
            } else {
                self.overflow = true;
            }
        }
        None
    }
}
