//! The Win32 boundary. Policy, layout and input handling also run without
//! a desktop window in the headless regression suite.
mod feed;
mod log;
use feed::Feed;
use log::Log;
use puck_desktop::{
    App, Launch, Stroke,
    launch::config_path,
    panel::{self, Display, Drag, HEIGHT, WIDTH},
};
use puck_product::{lvgl::Runtime, prelude::*};
use std::{
    cell::RefCell,
    ptr::{self, null, null_mut},
};
use windows_sys::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::LibraryLoader::GetModuleHandleW,
        UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
    core::w,
};

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
pub fn error(message: &str) {
    // SAFETY: NUL-terminated UTF-16 strings survive until the dialog closes.
    unsafe {
        MessageBoxW(
            null_mut(),
            wide(message).as_ptr(),
            w!("Puck simulator"),
            MB_OK | MB_ICONERROR,
        );
    }
}

fn stroke(code: usize) -> Option<Stroke> {
    use Stroke::*;
    Some(match u16::try_from(code).ok()? {
        VK_UP => Up,
        VK_DOWN => Down,
        VK_LEFT => Left,
        VK_RIGHT => Right,
        VK_RETURN => Enter,
        VK_ESCAPE => Escape,
        VK_HOME => Home,
        VK_SPACE => Space,
        c if c < 128 && (c as u8).is_ascii_uppercase() => Letter(c as u8 as char),
        _ => return None,
    })
}
fn modified() -> bool {
    [VK_CONTROL, VK_SHIFT, VK_MENU, VK_LWIN, VK_RWIN]
        .into_iter()
        .any(|k| {
            // SAFETY: GetKeyState takes only a virtual key value.
            unsafe { GetKeyState(i32::from(k)) < 0 }
        })
}
fn log_height() -> i32 {
    let mut bounds = RECT::default();
    // SAFETY: SPI_GETWORKAREA expects one writable RECT.
    unsafe {
        SystemParametersInfoW(SPI_GETWORKAREA, 0, (&raw mut bounds).cast(), 0);
    }
    (bounds.bottom - bounds.top - HEIGHT - 50).clamp(72, 186)
}

enum Mouse {
    Idle,
    Touching,
    Dragging(Drag),
}
struct Content<'a> {
    app: App<Feed>,
    display: Display<'a>,
    mouse: Mouse,
}
impl Content<'_> {
    fn paint(&mut self, window: HWND) {
        let frame = self.app.snapshot(now());
        let image = self.display.render(frame.clone(), self.app.rotation());
        let bitmap = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: WIDTH,
                biHeight: -HEIGHT,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut paint = PAINTSTRUCT::default();
        // SAFETY: This is WM_PAINT, the buffer contains WIDTH*HEIGHT
        // top-down XRGB pixels, and the DC is released on the same path.
        unsafe {
            let dc = BeginPaint(window, &mut paint);
            let drawn = SetDIBitsToDevice(
                dc,
                0,
                0,
                WIDTH as u32,
                HEIGHT as u32,
                0,
                0,
                0,
                HEIGHT as u32,
                image.as_ptr().cast(),
                &bitmap,
                DIB_RGB_COLORS,
            );
            EndPaint(window, &paint);
            if drawn > 0 {
                self.app.presented(&frame);
            }
        }
    }
    fn input(&mut self, msg: u32, w: WPARAM, l: LPARAM, x: i32, y: i32) -> bool {
        let t = now();
        match msg {
            WM_TIMER => return self.app.tick(t),
            WM_LBUTTONDOWN => {
                if self.app.has_dial() && panel::on_rim(x, y) {
                    self.mouse = Mouse::Dragging(Drag::begin(x, y));
                } else {
                    self.mouse = Mouse::Touching;
                    self.app.tap(self.display.touch(x, y, true), t);
                }
            }
            WM_LBUTTONUP => {
                if matches!(self.mouse, Mouse::Touching) {
                    self.app.tap(self.display.touch(x, y, false), t);
                }
                self.mouse = Mouse::Idle;
            }
            WM_CAPTURECHANGED => {
                if matches!(self.mouse, Mouse::Touching) {
                    self.display.cancel();
                }
                self.mouse = Mouse::Idle;
                return false;
            }
            WM_MOUSEMOVE => match &mut self.mouse {
                Mouse::Touching => self.app.tap(self.display.touch(x, y, true), t),
                Mouse::Idle => return self.app.interactive() && self.display.hover(x, y),
                Mouse::Dragging(drag) => {
                    let steps = drag.update(x, y);
                    if steps == 0 {
                        return false;
                    }
                    self.app.turn(steps, t);
                }
            },
            WM_MOUSEWHEEL => self.app.wheel(i32::from((w >> 16) as i16), t),
            WM_KILLFOCUS => self.app.cancel(t),
            WM_KEYDOWN => {
                let Some(key) = stroke(w) else {
                    return false;
                };
                return self.app.key(key, l & (1 << 30) != 0, modified(), t);
            }
            _ => return false,
        }
        true
    }
}

struct Window<'a> {
    log: Log,
    extra: i32,
    content: RefCell<Content<'a>>,
}
impl Window<'_> {
    fn handle(&self, hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        let x = i32::from(l as i16);
        let y = i32::from((l >> 16) as i16);
        // SAFETY: The callback lives on the owning UI thread and hwnd
        // remains valid for this message. Calls that may change focus or
        // capture happen outside any mutable borrow of the contents.
        unsafe {
            match msg {
                WM_CREATE => {
                    if self.extra > 0 {
                        self.log.attach(hwnd, self.extra);
                    }
                }
                WM_CTLCOLORSTATIC => return self.log.colors(w as HDC, l as HWND),
                WM_COMMAND => {
                    if w & 0xffff == log::CLEAR && w >> 16 == BN_CLICKED as usize {
                        self.log.clear();
                        SetFocus(hwnd);
                    }
                }
                WM_DESTROY => PostQuitMessage(0),
                WM_PAINT => {
                    if let Ok(mut content) = self.content.try_borrow_mut() {
                        content.paint(hwnd);
                    } else {
                        return DefWindowProcW(hwnd, msg, w, l);
                    }
                }
                WM_TIMER | WM_KEYDOWN | WM_MOUSEWHEEL | WM_CAPTURECHANGED | WM_MOUSEMOVE
                | WM_LBUTTONDOWN | WM_LBUTTONUP | WM_KILLFOCUS => {
                    if msg == WM_LBUTTONDOWN {
                        SetFocus(hwnd);
                        SetCapture(hwnd);
                    }
                    if msg == WM_MOUSEWHEEL && self.log.contains(x, y) {
                        return 0;
                    }
                    if let Ok(mut content) = self.content.try_borrow_mut() {
                        let dirty = content.input(msg, w, l, x, y);
                        self.log.update(&mut content.app);
                        if dirty {
                            InvalidateRect(hwnd, null(), 0);
                        }
                    }
                    if msg == WM_LBUTTONUP && GetCapture() == hwnd {
                        ReleaseCapture();
                    }
                }
                _ => return DefWindowProcW(hwnd, msg, w, l),
            }
        }
        0
    }
}

// SAFETY: WM_NCCREATE carries a reference to the Window in run. It is
// used only by this thread. WM_NCDESTROY releases the pointer and run
// destroys any surviving window before the owner can go out of scope.
unsafe extern "system" fn procedure(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        if msg == WM_NCCREATE {
            let info = &*(l as *const CREATESTRUCTW);
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, info.lpCreateParams as isize);
        }
        let state = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const Window<'_>;
        if msg == WM_NCDESTROY {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
        }
        if state.is_null() {
            DefWindowProcW(hwnd, msg, w, l)
        } else {
            (*state).handle(hwnd, msg, w, l)
        }
    }
}

pub fn run() -> Result<()> {
    let args = std::env::args_os()
        .skip(1)
        .map(|s| s.into_string().map_err(|_| "Cannot read the arguments."))
        .collect::<std::result::Result<Vec<_>, _>>()?;
    let launch = Launch::parse(&args.iter().map(String::as_str).collect::<Vec<_>>())?;
    let path = config_path(&std::env::current_exe().map_err(|_| "Cannot locate the simulator.")?)?;
    let app = App::new(&launch, &path, Feed, now())?;
    let extra = if app.has_log() { log_height() } else { 0 };
    let runtime = Runtime::init();
    let content = RefCell::new(Content {
        app,
        display: Display::new(&runtime),
        mouse: Mouse::Idle,
    });
    let state = Window {
        log: Log::new(),
        extra,
        content,
    };
    let title = wide(&format!("Waveshare P4  |  {}", launch.title));
    // SAFETY: Window, the runtime, and all strings outlive the system
    // calls. Only this message loop uses the pointer passed at creation.
    unsafe {
        let class = WNDCLASSW {
            hInstance: GetModuleHandleW(null()),
            lpfnWndProc: Some(procedure),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            lpszClassName: w!("PuckSimulator"),
            ..Default::default()
        };
        if RegisterClassW(&class) == 0 {
            return Err("Cannot register the simulator window.".into());
        }
        let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX | WS_CLIPCHILDREN;
        let mut rect = RECT {
            right: WIDTH,
            bottom: HEIGHT + extra,
            ..Default::default()
        };
        AdjustWindowRect(&mut rect, style, 0);
        let hwnd = CreateWindowExW(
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
            ptr::from_ref(&state).cast(),
        );
        if hwnd.is_null() {
            return Err("Unable to create simulator window.".into());
        }
        if SetTimer(hwnd, 1, launch.interval, None) == 0 {
            DestroyWindow(hwnd);
            return Err("Cannot start the desktop timer.".into());
        }
        state.log.update(&mut state.content.borrow_mut().app);
        ShowWindow(hwnd, SW_SHOW);
        let mut msg = MSG::default();
        loop {
            match GetMessageW(&mut msg, null_mut(), 0, 0) {
                0 => break,
                -1 => {
                    DestroyWindow(hwnd);
                    return Err("Desktop message loop failed.".into());
                }
                _ => {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
        }
        if IsWindow(hwnd) != 0 {
            DestroyWindow(hwnd);
        }
    }
    Ok(())
}
