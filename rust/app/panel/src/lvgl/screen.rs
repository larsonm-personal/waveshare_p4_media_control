//! LVGL host surfaces. Keep the framebuffer and the input feeder outside
//! the measured dial model. Band mode uses LVGL's own stride and clipping.
use super::sdk::*;
use std::{
    cell::{Cell, RefCell},
    marker::PhantomData,
    ptr,
    rc::Rc,
    sync::{Mutex, MutexGuard},
    time::Instant,
};

static GRAPHICS: Mutex<()> = Mutex::new(());
thread_local! {
    static READY:Cell<bool>=const{Cell::new(false)};
}
pub struct Runtime(MutexGuard<'static, ()>);
impl Runtime {
    pub fn init() -> Self {
        assert!(!READY.get(), "one LVGL session per thread");
        let lock = GRAPHICS.lock().unwrap_or_else(|e| e.into_inner());
        // SAFETY: this guard owns the process-wide LVGL state.
        unsafe {
            lv_init();
        }
        READY.set(true);
        Self(lock)
    }
    pub fn tick(&self, ms: u32) -> u32 {
        // SAFETY: the session is owned by this thread.
        unsafe {
            lv_tick_inc(ms);
            lv_timer_handler()
        }
    }
}
impl Drop for Runtime {
    fn drop(&mut self) {
        let _ = &self.0;
        // SAFETY: Screen borrows Runtime. All objects have been destroyed.
        unsafe {
            lv_deinit();
        }
        READY.set(false);
    }
}
#[derive(Default, Copy, Clone)]
pub struct Stats {
    pub first: Option<Instant>,
    pub last: Option<Instant>,
    pub bands: u32,
    pub submitted: u32,
    pub invalidated: u32,
    pub requests: u32,
}
struct State {
    stride: usize,
    bpp: usize,
    pixels: Vec<u8>,
    event: Stats,
    tracing: bool,
    capture: bool,
}
pub(super) unsafe fn flush(
    owner: Handle,
    source: *const u8,
    x1: i32,
    y1: i32,
    x2: i32,
    y2: i32,
    stride: u32,
) {
    // SAFETY: the display has a pinned State for its entire lifetime.
    let mut s = unsafe { &*owner.cast::<RefCell<State>>() }.borrow_mut();
    let area = ((x2 - x1 + 1) * (y2 - y1 + 1)) as u32;
    if source.is_null() {
        if stride == 0 {
            s.event.invalidated += area;
        } else {
            s.event.requests += 1;
        }
        return;
    }
    if s.event.bands == 0 && s.tracing {
        s.event.first = Some(Instant::now());
    }
    s.event.bands += 1;
    s.event.submitted += area;
    if !s.capture {
        return;
    }
    let bytes = (x2 - x1 + 1) as usize * s.bpp;
    assert!(stride as usize >= bytes && x1 >= 0 && y1 >= 0);
    for y in y1..=y2 {
        let pos = y as usize * s.stride + x1 as usize * s.bpp;
        // SAFETY: the synchronous flush pins a full band and LVGL supplied
        // its pixel stride. The destination slice is checked separately.
        let row = unsafe {
            std::slice::from_raw_parts(source.add((y - y1) as usize * stride as usize), bytes)
        };
        s.pixels[pos..pos + bytes].copy_from_slice(row);
    }
    if s.tracing {
        s.event.last = Some(Instant::now());
    }
}
pub struct Screen<'a> {
    display: Handle,
    pointer: Handle,
    state: Box<RefCell<State>>,
    _buf: Vec<u32>,
    _session: PhantomData<(&'a Runtime, Rc<()>)>,
}
impl<'a> Screen<'a> {
    pub fn new(runtime: &'a Runtime, w: i32, h: i32, depth: u32, lines: i32) -> Self {
        Self::allocate(runtime, w, h, depth, lines, None)
    }
    /// Borrow one aligned RGB565 frame for the display's entire lifetime.
    /// LVGL renders directly into it, so there is no separate capture buffer.
    pub fn with_frame(runtime: &'a Runtime, frame: &'a mut [u32]) -> Self {
        assert_eq!(frame.len() * 4, 466 * 466 * 2);
        Self::allocate(runtime, 466, 466, 16, 466, Some(frame))
    }
    fn allocate(
        _runtime: &'a Runtime,
        w: i32,
        h: i32,
        depth: u32,
        lines: i32,
        external: Option<&'a mut [u32]>,
    ) -> Self {
        assert!(w > 0 && h > 0 && matches!(depth, 16 | 32) && (1..=h).contains(&lines));
        let bpp = depth as usize / 8;
        let stride = w as usize * bpp;
        let capture = external.is_none();
        let mut buf = Vec::new();
        let draw = match external {
            Some(slice) => slice,
            None => {
                buf.resize(stride.div_ceil(4) * lines as usize, 0u32);
                buf.as_mut_slice()
            }
        };
        let pixels = if capture {
            vec![0; stride * h as usize]
        } else {
            Vec::new()
        };
        let state = Box::new(RefCell::new(State {
            stride,
            bpp,
            pixels,
            event: Stats::default(),
            tracing: false,
            capture,
        }));
        let owner = ptr::from_ref(state.as_ref()).cast_mut().cast();
        // SAFETY: both allocations survive until the display is deleted.
        let display = unsafe {
            media_lv_display(
                owner,
                w,
                h,
                depth,
                draw.as_mut_ptr().cast(),
                std::mem::size_of_val(draw) as u32,
                lines == h,
            )
        };
        assert!(!display.is_null());
        // SAFETY: the pointer is deleted before the display.
        let pointer = unsafe { media_lv_pointer(display, ptr::null_mut()) };
        let view = Self {
            display,
            pointer,
            state,
            _buf: buf,
            _session: PhantomData,
        };
        view.select();
        view
    }
    pub fn panel(runtime: &'a Runtime, lines: i32) -> Self {
        Self::new(runtime, 466, 466, 16, lines)
    }
    pub fn select(&self) {
        unsafe {
            lv_display_set_default(self.display);
        }
    }
    pub fn root(&self) -> Handle {
        unsafe { lv_display_get_screen_active(self.display) }
    }
    pub fn send(&self, x: i32, y: i32, down: bool) {
        unsafe {
            media_lv_send(self.pointer, x, y, down);
        }
    }
    pub fn refresh(&self) {
        unsafe {
            lv_refr_now(self.display);
        }
    }
    pub fn reset(&self, tracing: bool) {
        let mut s = self.state.borrow_mut();
        s.tracing = tracing;
        s.event = Default::default();
    }
    pub fn stats(&self) -> Stats {
        self.state.borrow().event
    }
    /// Benchmarks validate pixels before timing, then count flushes without
    /// including the host capture copy in the render time.
    pub fn capture(&self, enabled: bool) {
        self.state.borrow_mut().capture = enabled;
    }
    pub fn pixels(&self) -> std::cell::Ref<'_, [u8]> {
        std::cell::Ref::map(self.state.borrow(), |s| &s.pixels[..])
    }
}
impl Drop for Screen<'_> {
    fn drop(&mut self) {
        // SAFETY: the callback state and buffer remain live until both calls finish.
        unsafe {
            lv_indev_delete(self.pointer);
            lv_display_delete(self.display);
        }
    }
}
