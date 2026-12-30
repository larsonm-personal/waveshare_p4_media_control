use super::*;
use std::{cell::Cell, collections::VecDeque};
use windows_sys::Win32::{
    System::SystemServices::SS_CENTERIMAGE,
    UI::Controls::{
        EM_GETFIRSTVISIBLELINE, EM_GETSEL, EM_LINEFROMCHAR, EM_LINEINDEX, EM_LINESCROLL,
        EM_SETMARGINS, EM_SETSEL,
    },
};

pub(super) const CLEAR: usize = 401;
const CAPACITY: usize = 200;
const BACKGROUND: u32 = 0x1b140a; // COLORREF is BGR.

pub(super) struct Log {
    title: Cell<HWND>,
    text: Cell<HWND>,
    font: HFONT,
    brush: HBRUSH,
    lines: RefCell<VecDeque<Vec<u16>>>,
}
impl Log {
    pub fn new() -> Self {
        // SAFETY: The UI owns both GDI objects until its child windows are gone.
        unsafe {
            let font = CreateFontW(
                -16,
                0,
                0,
                0,
                FW_NORMAL as i32,
                0,
                0,
                0,
                DEFAULT_CHARSET as u32,
                0,
                0,
                CLEARTYPE_QUALITY as u32,
                FIXED_PITCH as u32,
                w!("Consolas"),
            );
            Self {
                title: Cell::new(null_mut()),
                text: Cell::new(null_mut()),
                font,
                brush: CreateSolidBrush(BACKGROUND),
                lines: RefCell::default(),
            }
        }
    }
    pub fn attach(&self, parent: HWND, height: i32) {
        // SAFETY: Called during WM_CREATE with the live parent on its UI thread.
        unsafe {
            let instance = GetModuleHandleW(null());
            let style = WS_CHILD | WS_VISIBLE;
            let title = CreateWindowExW(
                0,
                w!("STATIC"),
                w!("   OUTPUT LOG     /     Most recent 200 events"),
                style | SS_CENTERIMAGE | WS_CLIPSIBLINGS,
                0,
                HEIGHT,
                WIDTH,
                32,
                parent,
                null_mut(),
                instance,
                null(),
            );
            self.title.set(title);
            let clear = CreateWindowExW(
                0,
                w!("BUTTON"),
                w!("Clear"),
                style | BS_FLAT as u32,
                WIDTH - 88,
                HEIGHT + 3,
                76,
                26,
                parent,
                CLEAR as HMENU,
                instance,
                null(),
            );
            SetWindowPos(
                clear,
                HWND_TOP,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
            let text = CreateWindowExW(
                0,
                w!("EDIT"),
                w!(""),
                style | WS_VSCROLL | (ES_MULTILINE | ES_READONLY | ES_AUTOVSCROLL) as u32,
                0,
                HEIGHT + 32,
                WIDTH,
                height - 32,
                parent,
                null_mut(),
                instance,
                null(),
            );
            self.text.set(text);
            for window in [title, clear, text] {
                SendMessageW(window, WM_SETFONT, self.font as usize, 0);
            }
            SendMessageW(
                text,
                EM_SETMARGINS,
                (EC_LEFTMARGIN | EC_RIGHTMARGIN) as usize,
                24 | (12 << 16),
            );
        }
    }
    pub fn colors(&self, dc: HDC, control: HWND) -> isize {
        // SAFETY: The system passes a live DC for this paint message.
        unsafe {
            SetBkColor(dc, BACKGROUND);
            SetTextColor(
                dc,
                if control == self.title.get() {
                    0xcef277
                } else {
                    0xede4d3
                },
            );
        }
        self.brush as isize
    }
    pub fn contains(&self, x: i32, y: i32) -> bool {
        let mut bounds = RECT::default();
        let text = self.text.get();
        // SAFETY: GetWindowRect uses screen coordinates, as does WM_MOUSEWHEEL.
        !text.is_null()
            && unsafe {
                GetWindowRect(text, &mut bounds) != 0 && PtInRect(&bounds, POINT { x, y }) != 0
            }
    }
    pub fn clear(&self) {
        self.lines.borrow_mut().clear();
        // SAFETY: text is a child control of the window sending this command.
        unsafe {
            SetWindowTextW(self.text.get(), w!(""));
        }
    }
    pub fn update(&self, app: &mut App<Feed>) {
        let mut removed = 0;
        let mut changed = false;
        {
            let mut lines = self.lines.borrow_mut();
            app.output(|line| {
                changed = true;
                if lines.len() == CAPACITY
                    && let Some(head) = lines.pop_front()
                {
                    removed += head.len() + 2;
                }
                lines.push_back(line.encode_utf16().collect());
            });
        }
        if !changed || self.text.get().is_null() {
            return;
        }
        let mut body = Vec::new();
        for line in self.lines.borrow().iter() {
            if !body.is_empty() {
                body.extend([13, 10]);
            }
            body.extend_from_slice(line);
        }
        let end = body.len();
        body.push(0);
        let text = self.text.get();
        let mut scroll = SCROLLINFO {
            cbSize: size_of::<SCROLLINFO>() as u32,
            fMask: SIF_ALL,
            ..Default::default()
        };
        let (mut from, mut to) = (0u32, 0u32);
        // SAFETY: EDIT reads or writes only the supplied local buffers during
        // these synchronous calls. Preserve a selection or scrolled position.
        unsafe {
            GetScrollInfo(text, SB_VERT, &mut scroll);
            SendMessageW(
                text,
                EM_GETSEL,
                (&raw mut from) as usize,
                (&raw mut to) as isize,
            );
            let follow = from == to && scroll.nPos + scroll.nPage as i32 > scroll.nMax;
            let first = SendMessageW(text, EM_GETFIRSTVISIBLELINE, 0, 0);
            let start = SendMessageW(text, EM_LINEINDEX, first as usize, 0).max(0) as usize;
            SendMessageW(text, WM_SETREDRAW, 0, 0);
            SetWindowTextW(text, body.as_ptr());
            if follow || scroll.nPage == 0 {
                SendMessageW(text, EM_SETSEL, end, end as isize);
                SendMessageW(text, WM_VSCROLL, SB_BOTTOM as usize, 0);
            } else {
                SendMessageW(
                    text,
                    EM_SETSEL,
                    (from as usize).saturating_sub(removed),
                    (to as usize).saturating_sub(removed) as isize,
                );
                let row = SendMessageW(text, EM_LINEFROMCHAR, start.saturating_sub(removed), 0);
                SendMessageW(
                    text,
                    EM_LINESCROLL,
                    0,
                    row - SendMessageW(text, EM_GETFIRSTVISIBLELINE, 0, 0),
                );
            }
            SendMessageW(text, WM_SETREDRAW, 1, 0);
            InvalidateRect(text, null(), 1);
        }
    }
}
impl Drop for Log {
    fn drop(&mut self) {
        // SAFETY: children holding the font are destroyed before the event loop returns.
        unsafe {
            DeleteObject(self.font);
            DeleteObject(self.brush);
        }
    }
}
