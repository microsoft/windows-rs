use super::*;
use bindings::*;
use windows_canvas::{GpuDevice, SwapChain, is_device_lost};
use windows_core::{PCWSTR, w};
use windows_window::{Window, run_with};

/// Shows a window presenting `component` and runs the message loop until it is closed.
pub(crate) fn run<C: Component>(app: Application, component: C) -> Result<()> {
    let host = Rc::new(RefCell::new(Host {
        ui: Ui::new(TextSystem, component),
        graphics: None,
        pixels: (0, 0),
        dpi: 96,
        high_surrogate: None,
        text_input: None,
        destroyed: false,
    }));

    let handler = Rc::clone(&host);
    let window = Window::new(&app.title)
        .visible(false)
        .on_message(move |hwnd, message, wparam, lparam| {
            message_handler(&handler, hwnd.cast(), message, wparam, lparam)
        })
        .create()?;

    let hwnd: HWND = window.hwnd().cast();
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
        host.borrow_mut().resize(client_size(hwnd));
        apply_theme(&mut host.borrow_mut().ui, hwnd);
        // Present the first frame before showing the window, so DWM never shows the
        // unpainted redirection surface.
        host.borrow_mut().render(Some(&window))?;
        _ = ShowWindow(hwnd, SW_SHOWNORMAL);
    }

    run_with(|| host.borrow_mut().render(Some(&window)))
}

struct Graphics {
    _device: GpuDevice,
    chain: SwapChain,
}

struct Host<C: Component> {
    ui: Ui<C>,
    graphics: Option<Graphics>,
    pixels: (u32, u32),
    dpi: u32,
    /// The first half of a surrogate pair delivered by `WM_CHAR`.
    high_surrogate: Option<u16>,
    /// The focused text field and caret last given to the IME.
    text_input: Option<(NodeId, Rect)>,
    /// The window is destroyed, and the loop calls `render` once more before it sees the quit.
    destroyed: bool,
}

impl<C: Component> Host<C> {
    fn scale(&self) -> f32 {
        self.dpi as f32 / 96.0
    }

    fn resize(&mut self, pixels: (u32, u32)) {
        self.pixels = pixels;
        let scale = self.scale();
        self.ui.resize(Vector2::new(
            pixels.0 as f32 / scale,
            pixels.1 as f32 / scale,
        ));
    }

    fn point(&self, lparam: isize) -> Vector2 {
        let point = lparam_point(lparam);
        self.dips(point)
    }

    fn dips(&self, point: POINT) -> Vector2 {
        let scale = self.scale();
        Vector2::new(point.x as f32 / scale, point.y as f32 / scale)
    }

    /// Draws and presents a frame if one is needed. Graphics are created only when `window` is
    /// available. Returns `true` if another frame is needed immediately.
    fn render(&mut self, window: Option<&Window>) -> Result<bool> {
        let (width, height) = self.pixels;
        if self.destroyed || width == 0 || height == 0 {
            return Ok(false);
        }

        self.ui.prepare();
        if !self.ui.needs_frame() && self.graphics.is_some() {
            return Ok(false);
        }

        if self.graphics.is_none() {
            let Some(window) = window else {
                return Ok(false);
            };
            let device = GpuDevice::new()?;
            let mut chain = device.create_swap_chain_for_window(window, width, height)?;
            let dpi = self.dpi as f32;
            chain.set_dpi(dpi, dpi);
            self.graphics = Some(Graphics {
                _device: device,
                chain,
            });
        }

        let chain = &mut self.graphics.as_mut().unwrap().chain;
        let result = if chain.width() != width || chain.height() != height {
            chain.resize(width, height)
        } else {
            Ok(())
        };

        let result = result.and_then(|()| {
            let session = chain.begin_draw()?;
            let painted = Direct2D::new(&session).map(|surface| self.ui.paint(&surface));
            drop(session);
            painted?;
            chain.present()
        });

        match result {
            Ok(true) => self.ui.submitted(),
            Ok(false) => self.device_lost(),
            Err(error) if is_device_lost(error.code()) => self.device_lost(),
            Err(error) => return Err(error),
        }

        Ok(self.ui.needs_frame())
    }

    fn device_lost(&mut self) {
        self.graphics = None;
        self.ui.discard();
    }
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
        key @ 0x41..=0x5a => VirtualKey::Letter(key as u8),
        _ => VirtualKey::Other,
    }
}

/// Applies an event, then runs its effects without holding the host borrow: click handlers are
/// application code, and capture changes can send messages.
fn dispatch<C: Component>(host: &RefCell<Host<C>>, hwnd: HWND, event: Event) {
    let effects = host.borrow_mut().ui.event(event);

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
    sync_ime(host, hwnd, effects.cancel_composition);
}

/// Enables the IME for a focused text field and positions its windows at the caret. Called
/// without the host borrowed, since IME calls can send messages.
fn sync_ime<C: Component>(host: &RefCell<Host<C>>, hwnd: HWND, cancel: bool) {
    let (previous, current, scale) = {
        let mut host = host.borrow_mut();
        let current = host.ui.text_input();
        let previous = std::mem::replace(&mut host.text_input, current);
        (previous, current, host.scale())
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

        let Some((_, caret)) = current else {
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

/// Matches the palette and title bar to the system app mode.
fn apply_theme<C: Component>(ui: &mut Ui<C>, hwnd: HWND) {
    let dark = system_dark();
    ui.set_dark(dark);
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

/// Whether a `WM_SETTINGCHANGE` reports a change to the app color mode.
fn color_scheme_changed(lparam: isize) -> bool {
    if lparam == 0 {
        return false;
    }
    let area = PCWSTR(lparam as *const u16);
    unsafe { area.as_wide() == w!("ImmersiveColorScheme").as_wide() }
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
            let mut host = host.borrow_mut();
            host.resize((width, height));
            // The modal size loop does not return to the frame loop, so draw here to keep the
            // content in step with the frame. Graphics are created by the frame loop.
            host.render(None).unwrap();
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
            let mut host = host.borrow_mut();
            host.dpi = dpi;
            if let Some(graphics) = host.graphics.as_mut() {
                graphics.chain.set_dpi(dpi as f32, dpi as f32);
            }
            // Messages sent by SetWindowPos during this handler bypass it, so read the new size.
            host.resize(client_size(hwnd));
            host.ui.invalidate();
            Some(0)
        }
        WM_PAINT => {
            host.borrow_mut().ui.invalidate();
            None
        }
        WM_ERASEBKGND => Some(1),
        WM_SETTINGCHANGE => {
            if color_scheme_changed(lparam) {
                apply_theme(&mut host.borrow_mut().ui, hwnd);
            }
            None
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
            dispatch(host, hwnd, Event::PointerDown(pointer(host)));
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
        WM_DESTROY => {
            let mut host = host.borrow_mut();
            host.destroyed = true;
            host.graphics = None;
            None
        }
        _ => None,
    }
}
