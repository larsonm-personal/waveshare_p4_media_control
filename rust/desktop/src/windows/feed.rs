//! The launcher supplies a pipe. Never block the UI waiting for a partial
//! report or send an equipment request to a redirected file or console.
use puck_desktop::Pipe;
use std::ptr::null_mut;
use windows_sys::Win32::{
    Storage::FileSystem::*,
    System::{Console::*, Pipes::PeekNamedPipe},
};
pub struct Feed;
impl Pipe for Feed {
    fn read(&mut self, out: &mut [u8]) -> Option<usize> {
        // SAFETY: std handles remain owned by the process. The process
        // has one reader, and the requested length fits the output slice.
        unsafe {
            let pipe = GetStdHandle(STD_INPUT_HANDLE);
            let mut available = 0;
            if PeekNamedPipe(pipe, null_mut(), 0, null_mut(), &mut available, null_mut()) == 0 {
                return None;
            }
            let size = available.min(out.len() as u32);
            if size == 0 {
                return Some(0);
            }
            let mut count = 0;
            if ReadFile(pipe, out.as_mut_ptr(), size, &mut count, null_mut()) == 0 {
                return None;
            }
            Some(count as usize)
        }
    }
    fn write(&mut self, line: &str) -> bool {
        if line.is_empty() {
            return true;
        }
        let Ok(n) = u32::try_from(line.len()) else {
            return false;
        };
        // SAFETY: The UTF-8 buffer remains borrowed for this synchronous write.
        unsafe {
            let pipe = GetStdHandle(STD_OUTPUT_HANDLE);
            let mut sent = 0;
            GetFileType(pipe) == FILE_TYPE_PIPE
                && WriteFile(pipe, line.as_ptr(), n, &mut sent, null_mut()) != 0
                && sent == n
        }
    }
}
