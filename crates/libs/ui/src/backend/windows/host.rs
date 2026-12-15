use super::*;
use bindings::*;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::task::Wake;
use windows_canvas::{GpuDevice, SwapChain, is_device_lost};
use windows_core::{PCWSTR, w};

/// The only window the host creates so far.
const MAIN: WindowId = WindowId(0);

/// Posted by task wakers so the frame loop runs the tasks.
const WM_WAKE: i32 = WM_APP;

/// The timer that wakes the frame loop at the next task deadline.
const DEADLINE_TIMER: usize = 1;

/// Shows a window presenting `component` and runs the message loop until it is closed.
pub(crate) fn run<C: Component>(app: Application, component: C) -> Result<()> {
    let wake = Arc::new(WakeWindow(AtomicUsize::new(0)));
    let host = Rc::new(RefCell::new(Host {
        ui: Ui::new(
            TextSystem,
            component,
            Instant::now(),
            Arc::clone(&wake).into(),
        ),
        hwnd: core::ptr::null_mut(),
        wake,
        deadline: None,
        graphics: None,
        pixels: (0, 0),
        dpi: 96,
        high_surrogate: None,
        text_input: None,
        clicks: Clicks::default(),
        cursor: None,
        title: app.title.clone(),
        destroyed: false,
        access: uia::Access::default(),
    }));

    let hwnd = window::create(&app.title, host.clone())?;
    let result = start(&host, hwnd, &app).and_then(|()| {
        window::run(|| {
            // Tasks and timers run first, so focus they request is settled before drawing.
            host.borrow_mut().tick();
            settle(&host, hwnd);
            let more = host.borrow_mut().render(true);
            // Before the frame's accessibility events, so clients that see them see the title.
            sync_title(&host, hwnd, &app.title);
            raise_access(&host);
            Ok(if host.borrow().ui.exiting() {
                window::Next::Exit
            } else if more? {
                window::Next::Frame
            } else {
                window::Next::Wait
            })
        })
    });
    // A failure ends the loop with the window still open.
    if !host.borrow().destroyed {
        host.borrow_mut().destroyed = true;
        unsafe { DestroyWindow(hwnd).ok()? };
    }
    result
}

/// Sizes the window for the application's content, matches it to the system settings, and shows
/// it after drawing the first frame.
fn start<C: Component>(host: &RefCell<Host<C>>, hwnd: HWND, app: &Application) -> Result<()> {
    host.borrow_mut().hwnd = hwnd;
    host.borrow().wake.0.store(hwnd as usize, Ordering::Release);
    host.borrow_mut().ui.clipboard = Rc::new(SystemClipboard(hwnd));
    unsafe {
        // The IME is enabled only while a text field has focus.
        _ = ImmAssociateContextEx(hwnd, core::ptr::null_mut(), 0);
        let dpi = GetDpiForWindow(hwnd);
        host.borrow_mut().dpi = dpi;
        let mut outer = RECT::default();
        let mut inner = RECT::default();
        GetWindowRect(hwnd, &mut outer).ok()?;
        GetClientRect(hwnd, &mut inner).ok()?;
        if let Some(placement) = app.placement {
            let restore = WINDOWPLACEMENT {
                length: size_of::<WINDOWPLACEMENT>() as u32,
                showCmd: SW_HIDE as u32,
                rcNormalPosition: RECT {
                    left: placement.x,
                    top: placement.y,
                    right: placement.x.saturating_add(placement.width),
                    bottom: placement.y.saturating_add(placement.height),
                },
                ..Default::default()
            };
            // A move to a monitor with another DPI rescales the window in `WM_DPICHANGED`, but
            // the saved size is already in that monitor's pixels, so it is applied again there.
            SetWindowPlacement(hwnd, &restore).ok()?;
            SetWindowPlacement(hwnd, &restore).ok()?;
        } else {
            let scale = dpi as f32 / 96.0;
            let width = (app.width * scale).round() as i32 + (outer.right - outer.left)
                - (inner.right - inner.left);
            let height = (app.height * scale).round() as i32 + (outer.bottom - outer.top)
                - (inner.bottom - inner.top);
            SetWindowPos(
                hwnd,
                core::ptr::null_mut(),
                0,
                0,
                width,
                height,
                (SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE) as u32,
            )
            .ok()?;
        }
        host.borrow_mut().resize(client_size(hwnd));
        apply_theme(&mut host.borrow_mut().ui, hwnd);
        host.borrow_mut().ui.set_caret_blink(caret_blink());
        host.borrow_mut().ui.set_animate(client_animation());
        settle(host, hwnd);
        // Present the first frame before showing the window, so DWM never shows the
        // unpainted redirection surface.
        host.borrow_mut().render(true)?;
        sync_title(host, hwnd, &app.title);
        raise_access(host);
        if !host.borrow().ui.exiting() {
            let maximized = app.placement.is_some_and(|placement| placement.maximized);
            _ = ShowWindow(
                hwnd,
                if maximized {
                    SW_SHOWMAXIMIZED
                } else {
                    SW_SHOWNORMAL
                },
            );
        }
    }
    Ok(())
}

impl<C: Component> window::Handler for RefCell<Host<C>> {
    fn message(&self, hwnd: HWND, message: u32, wparam: usize, lparam: isize) -> Option<isize> {
        message_handler(self, hwnd, message, wparam, lparam)
    }
}

struct Graphics {
    _device: GpuDevice,
    chain: SwapChain,
    images: Images,
}

/// Wakes the frame loop from any thread by posting to the window, while it exists.
struct WakeWindow(AtomicUsize);

impl Wake for WakeWindow {
    fn wake(self: Arc<Self>) {
        self.wake_by_ref();
    }

    fn wake_by_ref(self: &Arc<Self>) {
        let hwnd = self.0.load(Ordering::Acquire);
        if hwnd != 0 {
            // Failure means the window is being destroyed, which ends the tasks anyway.
            _ = unsafe { PostMessageW(hwnd as HWND, WM_WAKE as u32, 0, 0) };
        }
    }
}

/// Counts presses in quick succession at about the same place. Without `CS_DBLCLKS`, Windows
/// reports each press as `WM_LBUTTONDOWN`, so the host counts them as the system counts double
/// clicks, which also gives triple clicks.
#[derive(Default)]
pub(crate) struct Clicks {
    /// The time, position, and count of the last press.
    last: Option<(u32, (i32, i32), u32)>,
}

impl Clicks {
    /// Records a press at a message time in milliseconds and a position in pixels, given the
    /// double-click time and the size of the rectangle around the last press that continues the
    /// sequence. Returns the press's count in the sequence.
    pub fn press(&mut self, time: u32, point: (i32, i32), interval: u32, size: (i32, i32)) -> u32 {
        let count = match self.last {
            Some((last, at, count))
                if time.wrapping_sub(last) <= interval
                    && (point.0 - at.0).abs() <= size.0 / 2
                    && (point.1 - at.1).abs() <= size.1 / 2 =>
            {
                count + 1
            }
            _ => 1,
        };
        self.last = Some((time, point, count));
        count
    }
}

struct Host<C: Component> {
    ui: Ui<C>,
    hwnd: HWND,
    wake: Arc<WakeWindow>,
    /// The deadline the timer is set for.
    deadline: Option<Instant>,
    graphics: Option<Graphics>,
    pixels: (u32, u32),
    dpi: u32,
    /// The first half of a surrogate pair delivered by `WM_CHAR`.
    high_surrogate: Option<u16>,
    /// The focused text field, caret, and scale last given to the IME. The scale is kept since
    /// the same caret is at another place in pixels after a DPI change.
    text_input: Option<(NodeId, Rect, f32)>,
    clicks: Clicks,
    /// The cursor last set over the client area, or `None` once the pointer is elsewhere.
    cursor: Option<Cursor>,
    /// The title last given to the window.
    title: String,
    /// The window is destroyed, and the loop calls `render` once more before it sees the quit.
    destroyed: bool,
    /// The connection to assistive technology.
    access: uia::Access,
}

impl<C: Component> Host<C> {
    fn scale(&self) -> f32 {
        self.dpi as f32 / 96.0
    }

    fn resize(&mut self, pixels: (u32, u32)) {
        self.pixels = pixels;
        let scale = self.scale();
        self.ui.set_scale(MAIN, scale);
        self.ui.resize(
            MAIN,
            Vector2::new(pixels.0 as f32 / scale, pixels.1 as f32 / scale),
        );
    }

    fn point(&self, lparam: isize) -> Vector2 {
        let point = lparam_point(lparam);
        self.dips(point)
    }

    fn dips(&self, point: POINT) -> Vector2 {
        let scale = self.scale();
        Vector2::new(point.x as f32 / scale, point.y as f32 / scale)
    }

    /// Draws and presents a frame if one is needed. Graphics are created only when `create` is
    /// set, since the modal size loop draws before the frame loop has created them. Returns `true`
    /// if another frame is needed immediately.
    fn render(&mut self, create: bool) -> Result<bool> {
        let (width, height) = self.pixels;
        if self.destroyed || self.ui.exiting() {
            return Ok(false);
        }

        self.tick();
        if width == 0 || height == 0 {
            return Ok(false);
        }

        self.ui.prepare();
        if !self.ui.needs_frame(MAIN) && self.graphics.is_some() {
            return Ok(false);
        }

        if self.graphics.is_none() {
            if !create {
                return Ok(false);
            }
            let device = GpuDevice::new()?;
            // SAFETY: the graphics are dropped at `WM_DESTROY`, while the window still exists.
            let mut chain =
                unsafe { device.create_swap_chain_for_hwnd(self.hwnd.cast(), width, height)? };
            let dpi = self.dpi as f32;
            chain.set_dpi(dpi, dpi);
            self.graphics = Some(Graphics {
                _device: device,
                chain,
                images: Images::default(),
            });
        }

        let Graphics { chain, images, .. } = self.graphics.as_mut().unwrap();
        let result = if chain.width() != width || chain.height() != height {
            chain.resize(width, height)
        } else {
            Ok(())
        };

        let result = result.and_then(|()| {
            let session = chain.begin_draw()?;
            let painted =
                Direct2D::new(&session, images).map(|surface| self.ui.paint(MAIN, &surface));
            drop(session);
            painted?;
            chain.present()
        });

        match result {
            Ok(true) => {
                let submitted = self.ui.submitted(MAIN);
                self.access.publish(submitted, self.dpi);
                // A frame can move content under a stationary pointer.
                self.update_cursor();
            }
            Ok(false) => self.device_lost(),
            Err(error) if is_device_lost(error.code()) => self.device_lost(),
            Err(error) => return Err(error),
        }

        // Presenting waits for the display, which paces animation frames.
        Ok(self.ui.needs_frame(MAIN) || self.ui.animating())
    }

    /// Advances the clock, running tasks and timers that are due.
    fn tick(&mut self) {
        if !self.destroyed {
            self.ui.tick(Instant::now());
            self.schedule();
        }
    }

    /// Sets the timer for the next task deadline, rounding up so it does not fire early.
    fn schedule(&mut self) {
        let deadline = self.ui.deadline();
        if deadline == self.deadline || self.hwnd.is_null() {
            return;
        }
        self.deadline = deadline;
        unsafe {
            match deadline {
                Some(deadline) => {
                    let wait = deadline.saturating_duration_since(Instant::now());
                    let ms = wait.as_micros().div_ceil(1000).clamp(1, u32::MAX as u128) as u32;
                    // A repeating timer: if it fires before the deadline is reached, it fires
                    // again rather than leaving the deadline unserviced.
                    let id = SetTimer(self.hwnd, DEADLINE_TIMER, ms, None);
                    assert_ne!(id, 0, "{}", windows_core::Error::from_thread());
                }
                None => _ = KillTimer(self.hwnd, DEADLINE_TIMER),
            }
        }
    }

    /// Sets the cursor if what is under the pointer changed. `WM_SETCURSOR` arrives before the
    /// pointer move it belongs to and not at all during capture, so input and frames call this.
    fn update_cursor(&mut self) {
        if let Some(cursor) = self.ui.cursor(MAIN)
            && self.cursor != Some(cursor)
        {
            set_cursor(cursor);
            self.cursor = Some(cursor);
        }
    }

    fn device_lost(&mut self) {
        self.graphics = None;
        self.ui.discard(MAIN);
    }
}

fn set_cursor(cursor: Cursor) {
    let name = match cursor {
        Cursor::Arrow => IDC_ARROW,
        Cursor::IBeam => IDC_IBEAM,
        Cursor::Hand => IDC_HAND,
    };
    unsafe { SetCursor(LoadCursorW(core::ptr::null_mut(), name)) };
}

fn client_size(hwnd: HWND) -> (u32, u32) {
    let mut rect = RECT::default();
    unsafe { GetClientRect(hwnd, &mut rect).ok().unwrap() };
    (
        (rect.right - rect.left).max(0) as u32,
        (rect.bottom - rect.top).max(0) as u32,
    )
}

fn lparam_point(lparam: isize) -> POINT {
    POINT {
        x: (lparam & 0xffff) as i16 as i32,
        y: ((lparam >> 16) & 0xffff) as i16 as i32,
    }
}

/// Converts wheel rotation with the user's scroll setting, which is read for each message so
/// changes apply without restarting.
fn wheel(wparam: usize) -> Wheel {
    let notches = ((wparam >> 16) & 0xffff) as i16 as f32 / WHEEL_DELTA as f32;
    let mut lines = 3u32;
    unsafe {
        SystemParametersInfoW(
            SPI_GETWHEELSCROLLLINES as u32,
            0,
            (&mut lines as *mut u32).cast(),
            0,
        )
        .ok()
        .unwrap();
    }
    if lines == WHEEL_PAGESCROLL {
        Wheel::Pages(notches)
    } else {
        Wheel::Lines(notches * lines as f32)
    }
}

fn virtual_key(wparam: usize) -> VirtualKey {
    match wparam as i32 {
        VK_TAB => VirtualKey::Tab,
        VK_RETURN => VirtualKey::Enter,
        VK_SPACE => VirtualKey::Space,
        VK_UP => VirtualKey::Up,
        VK_DOWN => VirtualKey::Down,
        VK_PRIOR => VirtualKey::PageUp,
        VK_NEXT => VirtualKey::PageDown,
        VK_HOME => VirtualKey::Home,
        VK_END => VirtualKey::End,
        VK_LEFT => VirtualKey::Left,
        VK_RIGHT => VirtualKey::Right,
        VK_BACK => VirtualKey::Backspace,
        VK_DELETE => VirtualKey::Delete,
        VK_ESCAPE => VirtualKey::Escape,
        key @ 0x30..=0x39 => VirtualKey::Digit(key as u8),
        key @ 0x41..=0x5a => VirtualKey::Letter(key as u8),
        // VK_F1 through VK_F24.
        key @ 0x70..=0x87 => VirtualKey::Function((key - 0x6f) as u8),
        _ => VirtualKey::Other,
    }
}

/// Applies an event, then runs its effects without holding the host borrow: click handlers are
/// application code, and capture changes can send messages.
fn dispatch<C: Component>(host: &RefCell<Host<C>>, hwnd: HWND, event: Event) {
    let effects = host.borrow_mut().ui.event(MAIN, event);

    for call in effects.calls {
        call();
    }

    unsafe {
        match effects.capture {
            Some(true) => _ = SetCapture(hwnd),
            Some(false) => _ = ReleaseCapture(),
            None => {}
        }

        if effects.track_leave {
            let mut track = TRACKMOUSEEVENT {
                cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE as u32,
                hwndTrack: hwnd,
                dwHoverTime: 0,
            };
            TrackMouseEvent(&mut track).ok().unwrap();
        }
    }

    host.borrow_mut().ui.update();
    host.borrow_mut().update_cursor();
    sync_ime(host, hwnd, effects.cancel_composition);
    settle(host, hwnd);
}

/// Reports accessibility changes from submitted frames. UI Automation can call back into the
/// providers while raising events, so the host is not borrowed.
fn raise_access<C: Component>(host: &RefCell<Host<C>>) {
    let pending = host.borrow_mut().access.pending();
    pending.raise();
}

/// Shows the title the view declares, or the application's title.
fn sync_title<C: Component>(host: &RefCell<Host<C>>, hwnd: HWND, default: &str) {
    let title = {
        let mut host = host.borrow_mut();
        let title = host.ui.title(MAIN).unwrap_or(default);
        if host.title == title {
            return;
        }
        let title = title.to_string();
        host.title.clone_from(&title);
        title
    };
    let title: Vec<u16> = title.encode_utf16().chain(Some(0)).collect();
    // Sends `WM_SETTEXT`, so the host is not borrowed.
    unsafe { SetWindowTextW(hwnd, PCWSTR(title.as_ptr())).ok().unwrap() };
}

/// Delivers a request to close the window to the application, if it handles them, with the
/// window's placement. Returns whether it was delivered.
fn request_close<C: Component>(host: &RefCell<Host<C>>, hwnd: HWND) -> bool {
    let Some(callback) = host.borrow().ui.on_close(MAIN) else {
        return false;
    };
    let mut current = WINDOWPLACEMENT {
        length: size_of::<WINDOWPLACEMENT>() as u32,
        ..Default::default()
    };
    unsafe { GetWindowPlacement(hwnd, &mut current).ok().unwrap() };
    let normal = current.rcNormalPosition;
    let maximized = current.showCmd == SW_SHOWMAXIMIZED as u32
        || (current.showCmd == SW_SHOWMINIMIZED as u32
            && current.flags & WPF_RESTORETOMAXIMIZED as u32 != 0);
    callback.call(Placement {
        x: normal.left,
        y: normal.top,
        width: normal.right - normal.left,
        height: normal.bottom - normal.top,
        maximized,
    });
    host.borrow_mut().ui.update();
    true
}

/// Resolves focus requested by the application, running effects such as a committed composition's
/// change handler without the host borrowed. Those handlers can request focus again.
fn settle<C: Component>(host: &RefCell<Host<C>>, hwnd: HWND) {
    loop {
        let Some(effects) = host.borrow_mut().ui.resolve_focus() else {
            return;
        };
        for call in effects.calls {
            call();
        }
        host.borrow_mut().ui.update();
        sync_ime(host, hwnd, effects.cancel_composition);
    }
}

/// Enables the IME for a focused text field and positions its windows at the caret. Called
/// without the host borrowed, since IME calls can send messages.
fn sync_ime<C: Component>(host: &RefCell<Host<C>>, hwnd: HWND, cancel: bool) {
    let (previous, current, scale) = {
        let mut host = host.borrow_mut();
        let scale = host.scale();
        let current = host
            .ui
            .text_input(MAIN)
            .map(|(id, caret)| (id, caret, scale));
        let previous = std::mem::replace(&mut host.text_input, current);
        (previous, current, scale)
    };

    unsafe {
        if cancel || (previous.is_some() && previous.map(|p| p.0) != current.map(|c| c.0)) {
            let context = ImmGetContext(hwnd);
            if !context.is_null() {
                _ = ImmNotifyIME(context, NI_COMPOSITIONSTR as u32, CPS_CANCEL as u32, 0);
                _ = ImmReleaseContext(hwnd, context);
            }
        }

        if previous.is_some() != current.is_some() {
            let flags = if current.is_some() { IACE_DEFAULT } else { 0 };
            _ = ImmAssociateContextEx(hwnd, core::ptr::null_mut(), flags as u32);
        }

        let Some((_, caret, _)) = current else {
            return;
        };
        if previous == current {
            return;
        }
        let context = ImmGetContext(hwnd);
        if context.is_null() {
            return;
        }
        let pixels = |value: f32| (value * scale).round() as i32;
        let point = POINT {
            x: pixels(caret.left),
            y: pixels(caret.top),
        };
        let composition = COMPOSITIONFORM {
            dwStyle: CFS_POINT as u32,
            ptCurrentPos: point,
            rcArea: RECT::default(),
        };
        _ = ImmSetCompositionWindow(context, &composition as *const _ as *mut _);
        // Candidates appear beside the caret without covering the line being composed.
        let candidate = CANDIDATEFORM {
            dwIndex: 0,
            dwStyle: CFS_EXCLUDE as u32,
            ptCurrentPos: point,
            rcArea: RECT {
                left: pixels(caret.left),
                top: pixels(caret.top),
                right: pixels(caret.right) + 1,
                bottom: pixels(caret.bottom),
            },
        };
        _ = ImmSetCandidateWindow(context, &candidate as *const _ as *mut _);
        _ = ImmReleaseContext(hwnd, context);
    }
}

/// Reads one composition string from the IME as UTF-16.
unsafe fn composition_string(context: HIMC, index: i32) -> Vec<u16> {
    unsafe {
        let bytes = ImmGetCompositionStringW(context, index as u32, core::ptr::null_mut(), 0);
        if bytes <= 0 {
            return Vec::new();
        }
        let mut buffer = vec![0u16; bytes as usize / 2];
        ImmGetCompositionStringW(
            context,
            index as u32,
            buffer.as_mut_ptr().cast(),
            bytes as u32,
        );
        buffer
    }
}

fn composition<C: Component>(host: &RefCell<Host<C>>, hwnd: HWND, lparam: isize) {
    let flags = lparam as i32;
    let mut events = Vec::new();
    unsafe {
        let context = ImmGetContext(hwnd);
        if context.is_null() {
            return;
        }
        if flags & GCS_RESULTSTR != 0 {
            let text = String::from_utf16_lossy(&composition_string(context, GCS_RESULTSTR));
            events.push(Event::Commit(text));
        }
        if flags & GCS_COMPSTR != 0 {
            let units = composition_string(context, GCS_COMPSTR);
            let cursor = if flags & GCS_CURSORPOS != 0 {
                let position = ImmGetCompositionStringW(
                    context,
                    GCS_CURSORPOS as u32,
                    core::ptr::null_mut(),
                    0,
                );
                (position.max(0) as usize).min(units.len())
            } else {
                units.len()
            };
            // The IME reports the cursor in UTF-16 units.
            let cursor = String::from_utf16_lossy(&units[..cursor]).len();
            let text = String::from_utf16_lossy(&units);
            events.push(Event::Compose { text, cursor });
        } else if flags & GCS_RESULTSTR == 0 {
            events.push(Event::Compose {
                text: String::new(),
                cursor: 0,
            });
        }
        _ = ImmReleaseContext(hwnd, context);
    }
    for event in events {
        dispatch(host, hwnd, event);
    }
}

/// The system clipboard. Failing to open it means another process holds it, which is expected
/// contention rather than a bug, so reads return nothing and writes are dropped.
struct SystemClipboard(HWND);

impl Clipboard for SystemClipboard {
    fn get(&self) -> Option<String> {
        unsafe {
            if !OpenClipboard(self.0).as_bool() {
                return None;
            }
            let mut text = None;
            if IsClipboardFormatAvailable(CF_UNICODETEXT as u32).as_bool() {
                let handle = GetClipboardData(CF_UNICODETEXT as u32);
                if !handle.is_null() {
                    let data = GlobalLock(handle) as *const u16;
                    if !data.is_null() {
                        let mut len = 0;
                        while *data.add(len) != 0 {
                            len += 1;
                        }
                        let units = core::slice::from_raw_parts(data, len);
                        text = Some(String::from_utf16_lossy(units));
                        _ = GlobalUnlock(handle);
                    }
                }
            }
            _ = CloseClipboard();
            text
        }
    }

    fn set(&self, text: &str) {
        unsafe {
            if !OpenClipboard(self.0).as_bool() {
                return;
            }
            _ = EmptyClipboard();
            let units: Vec<u16> = text.encode_utf16().chain(Some(0)).collect();
            let memory = GlobalAlloc(GMEM_MOVEABLE as u32, units.len() * 2);
            if !memory.is_null() {
                let data = GlobalLock(memory) as *mut u16;
                if data.is_null() {
                    GlobalFree(memory);
                } else {
                    core::ptr::copy_nonoverlapping(units.as_ptr(), data, units.len());
                    _ = GlobalUnlock(memory);
                    // The system owns the memory once it accepts it.
                    if SetClipboardData(CF_UNICODETEXT as u32, memory).is_null() {
                        GlobalFree(memory);
                    }
                }
            }
            _ = CloseClipboard();
        }
    }
}

/// The user's caret blink interval. `INFINITE` turns blinking off, and zero reports a failure,
/// which leaves the caret steady too.
fn caret_blink() -> Option<Duration> {
    match unsafe { GetCaretBlinkTime() } {
        0 | u32::MAX => None,
        ms => Some(Duration::from_millis(ms.into())),
    }
}

/// Whether the user allows animation in windows ("Animation effects" in Settings). A failed
/// query leaves animation on, the system default.
fn client_animation() -> bool {
    let mut enabled = 1i32;
    unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION as u32,
            0,
            (&mut enabled as *mut i32).cast(),
            0,
        )
        .ok()
        .is_err()
            || enabled != 0
    }
}

/// Whether the user chose the dark app mode. Missing or unreadable settings mean light.
fn system_dark() -> bool {
    let mut value = 1u32;
    let mut size = size_of::<u32>() as u32;
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            w!("AppsUseLightTheme"),
            RRF_RT_REG_DWORD as u32,
            core::ptr::null_mut(),
            (&raw mut value).cast(),
            &mut size,
        )
    };
    status == 0 && value == 0
}

/// The system colors while a high contrast theme is on.
fn high_contrast() -> Option<theme::SystemColors> {
    let mut contrast = HIGHCONTRASTW {
        cbSize: size_of::<HIGHCONTRASTW>() as u32,
        ..Default::default()
    };
    let on = unsafe {
        SystemParametersInfoW(
            SPI_GETHIGHCONTRAST as u32,
            contrast.cbSize,
            (&raw mut contrast).cast(),
            0,
        )
        .ok()
        .is_ok()
    } && contrast.dwFlags & HCF_HIGHCONTRASTON as u32 != 0;
    let color = |index| {
        let [r, g, b, _] = unsafe { GetSysColor(index) }.to_le_bytes();
        Rgba::from_rgb8(r, g, b)
    };
    on.then(|| theme::SystemColors {
        window: color(COLOR_WINDOW),
        window_text: color(COLOR_WINDOWTEXT),
        highlight: color(COLOR_HIGHLIGHT),
        highlight_text: color(COLOR_HIGHLIGHTTEXT),
        hotlight: color(COLOR_HOTLIGHT),
        gray_text: color(COLOR_GRAYTEXT),
    })
}

/// Matches the palette and title bar to the system high contrast theme or app mode.
fn apply_theme<C: Component>(ui: &mut Ui<C>, hwnd: HWND) {
    let dark = system_dark();
    ui.set_palette(match high_contrast() {
        Some(colors) => theme::Palette::high_contrast(colors),
        None if dark => theme::DARK,
        None => theme::LIGHT,
    });
    let value = i32::from(dark);
    // Older builds without the attribute keep a light title bar.
    _ = unsafe {
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
            (&raw const value).cast(),
            size_of::<i32>() as u32,
        )
    };
}

fn message_handler<C: Component>(
    host: &RefCell<Host<C>>,
    hwnd: HWND,
    message: u32,
    wparam: usize,
    lparam: isize,
) -> Option<isize> {
    let pointer = |host: &RefCell<Host<C>>| host.borrow().point(lparam);

    match message as i32 {
        WM_SIZE => {
            let width = (lparam & 0xffff) as u32;
            let height = ((lparam >> 16) & 0xffff) as u32;
            host.borrow_mut().resize((width, height));
            // The modal size loop does not return to the frame loop, so draw here to keep the
            // content in step with the frame. Graphics are created by the frame loop.
            host.borrow_mut().render(false).unwrap();
            raise_access(host);
            Some(0)
        }
        WM_DPICHANGED => {
            let dpi = (wparam & 0xffff) as u32;
            let suggested = unsafe { *(lparam as *const RECT) };
            unsafe {
                SetWindowPos(
                    hwnd,
                    core::ptr::null_mut(),
                    suggested.left,
                    suggested.top,
                    suggested.right - suggested.left,
                    suggested.bottom - suggested.top,
                    (SWP_NOZORDER | SWP_NOACTIVATE) as u32,
                )
                .ok()
                .unwrap();
            }
            {
                let mut host = host.borrow_mut();
                host.dpi = dpi;
                if let Some(graphics) = host.graphics.as_mut() {
                    graphics.chain.set_dpi(dpi as f32, dpi as f32);
                }
                // Messages sent by SetWindowPos during this handler bypass it, so read the new
                // size.
                host.resize(client_size(hwnd));
                host.ui.invalidate(MAIN);
                host.ui.prepare();
            }
            // The caret is at another place in pixels, even where a composition is in progress.
            let cancel = false;
            sync_ime(host, hwnd, cancel);
            Some(0)
        }
        WM_PAINT => {
            host.borrow_mut().ui.invalidate(MAIN);
            None
        }
        WM_ERASEBKGND => Some(1),
        // The frame loop renders after each message, which runs the tasks.
        WM_WAKE | WM_TIMER => Some(0),
        WM_SETTINGCHANGE => {
            let mut host = host.borrow_mut();
            // The area names differ across Windows versions ("ImmersiveColorSet" on current
            // builds) and blink rate changes have none, so read the settings for any change.
            apply_theme(&mut host.ui, hwnd);
            host.ui.set_caret_blink(caret_blink());
            host.ui.set_animate(client_animation());
            None
        }
        WM_SYSCOLORCHANGE => {
            apply_theme(&mut host.borrow_mut().ui, hwnd);
            None
        }
        WM_SETCURSOR => {
            let mut host = host.borrow_mut();
            if (lparam & 0xffff) as i16 as i32 != HTCLIENT {
                // The default procedure sets the cursor for the frame and borders.
                host.cursor = None;
                return None;
            }
            let cursor = host.ui.cursor(MAIN).unwrap_or(Cursor::Arrow);
            set_cursor(cursor);
            host.cursor = Some(cursor);
            Some(1)
        }
        WM_MOUSEMOVE => {
            dispatch(host, hwnd, Event::PointerMove(pointer(host)));
            Some(0)
        }
        WM_MOUSEWHEEL => {
            let mut point = lparam_point(lparam);
            unsafe { ScreenToClient(hwnd, &mut point).ok().unwrap() };
            let point = host.borrow().dips(point);
            let amount = wheel(wparam);
            dispatch(host, hwnd, Event::Wheel { point, amount });
            Some(0)
        }
        WM_MOUSELEAVE => {
            dispatch(host, hwnd, Event::PointerLeave);
            Some(0)
        }
        WM_LBUTTONDOWN => {
            let position = lparam_point(lparam);
            let clicks = unsafe {
                host.borrow_mut().clicks.press(
                    GetMessageTime() as u32,
                    (position.x, position.y),
                    GetDoubleClickTime(),
                    (
                        GetSystemMetrics(SM_CXDOUBLECLK),
                        GetSystemMetrics(SM_CYDOUBLECLK),
                    ),
                )
            };
            let shift = wparam & MK_SHIFT as usize != 0;
            let point = pointer(host);
            dispatch(
                host,
                hwnd,
                Event::PointerDown {
                    point,
                    clicks,
                    shift,
                },
            );
            Some(0)
        }
        WM_LBUTTONUP => {
            dispatch(host, hwnd, Event::PointerUp(pointer(host)));
            Some(0)
        }
        WM_CAPTURECHANGED => {
            if lparam as HWND != hwnd {
                dispatch(host, hwnd, Event::PointerCancel);
            }
            Some(0)
        }
        WM_KEYDOWN => {
            let shift = unsafe { GetKeyState(VK_SHIFT) } < 0;
            // AltGr reports Ctrl with Alt, and produces characters rather than shortcuts.
            let ctrl = unsafe { GetKeyState(VK_CONTROL) < 0 && GetKeyState(VK_MENU) >= 0 };
            let key = virtual_key(wparam);
            dispatch(host, hwnd, Event::KeyDown { key, shift, ctrl });
            Some(0)
        }
        WM_CHAR => {
            let unit = wparam as u16;
            let ch = match unit {
                0xd800..=0xdbff => {
                    host.borrow_mut().high_surrogate = Some(unit);
                    None
                }
                0xdc00..=0xdfff => host.borrow_mut().high_surrogate.take().and_then(|high| {
                    char::decode_utf16([high, unit])
                        .next()
                        .and_then(|ch| ch.ok())
                }),
                _ => {
                    host.borrow_mut().high_surrogate = None;
                    char::from_u32(unit as u32)
                }
            };
            // Control characters arrive for keys such as Backspace and Ctrl+letters, which are
            // handled as key presses.
            if let Some(ch) = ch.filter(|ch| !ch.is_control()) {
                dispatch(host, hwnd, Event::Char(ch));
            }
            Some(0)
        }
        WM_IME_SETCONTEXT => {
            // The field draws the composition inline, so hide the IME's composition window.
            let lparam = lparam & !(ISC_SHOWUICOMPOSITIONWINDOW as isize);
            Some(unsafe { DefWindowProcW(hwnd, message, wparam, lparam) })
        }
        WM_IME_STARTCOMPOSITION => {
            let cancel = false;
            sync_ime(host, hwnd, cancel);
            Some(0)
        }
        WM_IME_COMPOSITION => {
            composition(host, hwnd, lparam);
            Some(0)
        }
        WM_IME_ENDCOMPOSITION => {
            let text = String::new();
            dispatch(host, hwnd, Event::Compose { text, cursor: 0 });
            None
        }
        WM_KEYUP => {
            dispatch(
                host,
                hwnd,
                Event::KeyUp {
                    key: virtual_key(wparam),
                },
            );
            Some(0)
        }
        WM_SETFOCUS => {
            dispatch(host, hwnd, Event::FocusIn);
            Some(0)
        }
        WM_KILLFOCUS => {
            dispatch(host, hwnd, Event::FocusOut);
            Some(0)
        }
        WM_GETOBJECT if uia::Access::is_request(lparam) => {
            let connection = {
                let mut host = host.borrow_mut();
                if host.destroyed {
                    return None;
                }
                let host = &mut *host;
                let dpi = host.dpi;
                host.access.connect(hwnd, dpi, || host.ui.access(MAIN))
            };
            Some(connection.answer(hwnd, wparam, lparam))
        }
        uia::WM_ACCESS => {
            let actions = host.borrow().access.actions();
            for (id, action) in actions {
                dispatch(host, hwnd, Event::Action { id, action });
            }
            Some(0)
        }
        WM_CLOSE => request_close(host, hwnd).then_some(0),
        // Windows can end the process once this returns, so the request's update runs now and
        // the app ends, dropping the component, whether or not it asked to exit.
        WM_ENDSESSION if wparam != 0 => {
            request_close(host, hwnd);
            let component = host.borrow_mut().ui.end();
            drop(component);
            Some(0)
        }
        WM_DESTROY => {
            let closed = {
                let mut host = host.borrow_mut();
                // `run` destroys the window itself only after the loop has ended.
                if !std::mem::replace(&mut host.destroyed, true) {
                    unsafe { PostQuitMessage(0) };
                }
                host.wake.0.store(0, Ordering::Release);
                host.graphics = None;
                host.access.close()
            };
            closed.release(hwnd);
            None
        }
        _ => None,
    }
}
