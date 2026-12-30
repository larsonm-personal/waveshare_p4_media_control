//! The native window borrows its application and LVGL runtime. The
//! callback may run during CreateWindowExW, before the message loop.
use super::*;

struct Native<'ui, 'graphics> {
    hwnd: HWND,
    state: &'ui Window<'graphics>,
}

impl<'ui, 'graphics> Native<'ui, 'graphics> {
    fn create(state: &'ui Window<'graphics>, title: &str) -> Result<Self> {
        // SAFETY: the procedure and class name have static storage. The
        // module and standard cursor belong to the process.
        let class = unsafe {
            WNDCLASSW {
                hInstance: GetModuleHandleW(null()),
                lpfnWndProc: Some(procedure),
                hCursor: LoadCursorW(null_mut(), IDC_ARROW),
                lpszClassName: w!("PuckSimulator"),
                ..Default::default()
            }
        };
        // SAFETY: the initialized class describes this UI thread's window.
        if unsafe { RegisterClassW(&class) } == 0 {
            return Err("Cannot register the simulator window.".into());
        }
        let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX | WS_CLIPCHILDREN;
        let mut rect = RECT {
            right: WIDTH,
            bottom: HEIGHT + state.extra,
            ..Default::default()
        };
        // SAFETY: Win32 updates this local rectangle before returning.
        if unsafe { AdjustWindowRect(&mut rect, style, 0) } == 0 {
            return Err("Cannot size the simulator window.".into());
        }
        let title = wide(title);
        // SAFETY: Win32 copies the title. On success the Native borrow
        // prevents the callback's state from moving until teardown.
        let hwnd = unsafe {
            CreateWindowExW(
                0,
                class.lpszClassName,
                title.as_ptr(),
                style,
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                rect.right - rect.left,
                rect.bottom - rect.top,
                null_mut(),
                null_mut(),
                class.hInstance,
                ptr::from_ref(state).cast(),
            )
        };
        if hwnd.is_null() {
            return Err("Unable to create simulator window.".into());
        }
        Ok(Self { hwnd, state })
    }

    fn show(&self, interval: u32) -> Result<()> {
        // SAFETY: the new window receives WM_TIMER on its own thread.
        if unsafe { SetTimer(self.hwnd, 1, interval, None) } == 0 {
            return Err("Cannot start the desktop timer.".into());
        }
        self.state
            .log
            .update(&mut self.state.content.borrow_mut().app);
        // SAFETY: release the content borrow before ShowWindow can paint.
        unsafe { ShowWindow(self.hwnd, SW_SHOW) };
        Ok(())
    }
}

impl Drop for Native<'_, '_> {
    fn drop(&mut self) {
        // SAFETY: normal WM_NCDESTROY already cleared this slot. During
        // startup errors or early quit, destroy only our own live window
        // while the borrowed state and its child controls still exist.
        unsafe {
            if GetWindowLongPtrW(self.hwnd, GWLP_USERDATA) == ptr::from_ref(self.state) as isize
                && DestroyWindow(self.hwnd) == 0
            {
                SetWindowLongPtrW(self.hwnd, GWLP_USERDATA, 0);
            }
        }
    }
}

unsafe extern "system" fn procedure(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if msg == WM_NCCREATE {
        // SAFETY: Windows supplies CREATESTRUCTW for the synchronous first
        // message. lpCreateParams is the state borrowed by Native::create.
        unsafe {
            let info = &*(l as *const CREATESTRUCTW);
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, info.lpCreateParams as isize);
        }
    }
    // SAFETY: the slot holds the original pointer until final teardown.
    let state = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *const Window<'_>;
    if state.is_null() {
        if msg == WM_NCCREATE {
            return 0;
        }
        return default_message(hwnd, msg, w, l);
    }
    if msg == WM_NCDESTROY {
        // SAFETY: detach before the default handler can send further messages.
        unsafe { SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0) };
    }
    // SAFETY: the owner remains borrowed on this thread through destruction.
    unsafe { (*state).handle(hwnd, msg, w, l) }
}

pub(super) fn default_message(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    // SAFETY: forward the current message with its original arguments.
    unsafe { DefWindowProcW(hwnd, msg, w, l) }
}

pub(super) fn run(state: &Window<'_>, title: &str, interval: u32) -> Result<()> {
    let window = Native::create(state, title)?;
    window.show(interval)?;
    let mut msg = MSG::default();
    loop {
        // SAFETY: receive one complete message on the owning thread.
        match unsafe { GetMessageW(&mut msg, null_mut(), 0, 0) } {
            0 => return Ok(()),
            -1 => return Err("Desktop message loop failed.".into()),
            // SAFETY: dispatch the message while the Native guard is live.
            _ => unsafe {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            },
        }
    }
}
