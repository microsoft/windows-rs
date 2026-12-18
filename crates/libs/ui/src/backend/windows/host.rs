use super::*;
use bindings::*;
use std::cell::Cell;
use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::task::Wake;
use windows_canvas::{GpuDevice, SwapChain, is_device_lost};
use windows_core::{PCWSTR, w};

/// Posted by task wakers so the frame loop runs the tasks.
const WM_WAKE: i32 = WM_APP;

/// Shows the windows `component` declares and runs the message loop until the application ends.
pub(crate) fn run<C: Component>(app: Application, component: C) -> Result<()> {
    let wake = Arc::new(WakeWindow(AtomicUsize::new(0)));
    let messages = window::create_message_only()?;
    wake.0.store(messages as usize, Ordering::Release);
    let mut ui = Ui::new(
        TextSystem,
        component,
        Instant::now(),
        Arc::clone(&wake).into(),
    );
    ui.clipboard = Rc::new(SystemClipboard(messages));
    ui.set_caret_blink(caret_blink());
    ui.set_animate(client_animation());
    let host = Rc::new(HostCell {
        host: RefCell::new(Host {
            ui,
            app,
            wake,
            timer: DeadlineTimer::new()?,
            natives: Vec::new(),
            waiting: Vec::new(),
            started: false,
            dark: false,
            failed: None,
        }),
        running: Cell::new(0),
        deferred: RefCell::default(),
    });
    apply_theme(&host);

    let timer = host.borrow().timer.handle;
    let result = window::run(timer, |fired| frame(&host, fired));

    // The loop ends with windows open when the application exits or fails.
    let natives = std::mem::take(&mut host.borrow_mut().natives);
    for native in natives {
        close(native);
    }
    host.borrow().wake.0.store(0, Ordering::Release);
    unsafe { DestroyWindow(messages).ok()? };
    result
}

/// Runs tasks, follows the declared windows, and draws each window that needs a frame.
fn frame<C: Component>(host: &Rc<HostCell<C>>, fired: bool) -> Result<window::Next> {
    if fired {
        host.borrow_mut().timer.fired();
    }
    if let Some(error) = host.borrow_mut().failed.take() {
        return Err(error);
    }
    // Input received during a nested modal loop is applied before the tasks it can affect.
    replay(host);
    // Tasks and timers run first, so focus they request is settled before drawing.
    host.borrow_mut().tick();
    settle(host);
    sync_windows(host)?;
    sync_dark(host);
    activate(host);
    show_dialogs(host);
    host.borrow_mut().sync_blink();
    let mut more = false;
    let ids = host.borrow().ids();
    for id in ids {
        sync_style(host, id);
        more |= host.borrow_mut().render(id, true)?;
        // Before the frame's accessibility events, so clients that see them see the title.
        sync_title(host, id);
        raise_access(host, id);
    }
    // Work left for another turn runs after pending input is handled and the frame is drawn, as
    // does input received during a nested modal loop in this frame's application code.
    more |= host.borrow().ui.busy() || !host.deferred.borrow().is_empty();
    Ok(if host.borrow().ui.exiting() {
        window::Next::Exit
    } else if more {
        window::Next::Frame
    } else {
        window::Next::Wait
    })
}

/// Destroys the windows the view no longer declares and creates the ones it newly declares.
fn sync_windows<C: Component>(host: &Rc<HostCell<C>>) -> Result<()> {
    loop {
        let removed: Vec<Native> = {
            let mut host = host.borrow_mut();
            let host = &mut *host;
            let (kept, removed) = std::mem::take(&mut host.natives)
                .into_iter()
                .partition(|native| host.ui.declares(native.id));
            host.natives = kept;
            removed
        };
        // Destroying a window can activate another, whose messages need the host.
        for native in removed {
            close(native);
        }
        let added = {
            let host = host.borrow();
            let ids = host.ids();
            (!host.ui.exiting())
                .then(|| host.ui.windows().find(|id| !ids.contains(id)))
                .flatten()
        };
        // Creating a window runs the application's handlers, which can change the windows.
        match added {
            Some(id) => open(host, id)?,
            None => return Ok(()),
        }
    }
}

/// Brings the window a `Context::activate` request asks for to the foreground, restoring it if it
/// is minimized. Called after the windows are created and without the host borrowed, since
/// activation sends messages to the windows involved.
fn activate<C: Component>(host: &HostCell<C>) {
    let hwnd = {
        let mut host = host.borrow_mut();
        let Some(id) = host.ui.take_activation() else {
            return;
        };
        let Some(native) = host.native(id) else {
            return;
        };
        native.hwnd
    };
    unsafe {
        if IsIconic(hwnd).as_bool() {
            _ = ShowWindow(hwnd, SW_RESTORE);
        }
        _ = SetForegroundWindow(hwnd);
    }
}

/// Shows the file dialogs the application asked for, each owned by a window that has no other
/// dialog open. Requests for a window with a dialog open wait, in order, for it to close.
fn show_dialogs<C: Component>(host: &HostCell<C>) {
    let mut host = host.borrow_mut();
    let host = &mut *host;
    for native in &mut host.natives {
        if native.dialog.as_ref().is_some_and(files::Shown::finished) {
            native.dialog = None;
        }
    }
    for request in host.ui.take_file_requests() {
        let active = unsafe { GetActiveWindow() };
        let owner = request
            .dialog
            .owner
            .and_then(|key| host.ui.window_with_key(key))
            .or_else(|| host.natives.iter().find(|n| n.hwnd == active).map(|n| n.id))
            .or_else(|| host.natives.first().map(|native| native.id));
        match owner {
            Some(owner) => host.waiting.push((owner, request)),
            None => FileState::complete(&request.state, Ok(None)),
        }
    }
    for (owner, request) in std::mem::take(&mut host.waiting) {
        if request.state.lock().unwrap().cancelled {
            continue;
        }
        let Some(native) = host.natives.iter_mut().find(|native| native.id == owner) else {
            // The owner was removed before its dialog was shown.
            FileState::cancel(&request.state);
            FileState::complete(&request.state, Ok(None));
            continue;
        };
        if native.dialog.is_some() {
            host.waiting.push((owner, request));
            continue;
        }
        // Wakes the frame loop to show a request waiting for this window.
        let wake = Arc::clone(&host.wake);
        native.dialog = Some(files::show(request, native.hwnd, move || {
            wake.wake_by_ref();
        }));
    }
}

/// Creates a window, sizes and places it as declared, and shows it after drawing its first frame.
/// The first window takes the application's size and placement unless it declares its own.
fn open<C: Component>(host: &Rc<HostCell<C>>, id: WindowId) -> Result<()> {
    let (title, size, placement, style) = {
        let mut host = host.borrow_mut();
        let first = !std::mem::replace(&mut host.started, true);
        let (size, placement) = host.ui.window(id).created;
        let style = host.ui.window_style(id).unwrap();
        let title = host.ui.title(id).unwrap_or(&host.app.title).to_string();
        let size = size.unwrap_or(Vector2::new(host.app.width, host.app.height));
        let placement = placement.or(host.app.placement.filter(|_| first));
        (title, size, placement, style)
    };
    let style = Rc::new(Cell::new(style));
    let port = Rc::new(Port {
        host: Rc::clone(host),
        id,
        handling: Cell::new(false),
        style: Rc::clone(&style),
    });
    let (styles, ex_styles) = window_styles(style.get());
    // Sizing the window below sends `WM_GETMINMAXINFO`, so it keeps to the declared limits.
    let hwnd = window::create(&title, styles, ex_styles, port)?;
    let dpi = unsafe { GetDpiForWindow(hwnd) };
    host.borrow_mut().natives.push(Native {
        id,
        hwnd,
        graphics: None,
        pixels: (0, 0),
        dpi,
        high_surrogate: None,
        text_input: None,
        clicks: Clicks::default(),
        cursor: None,
        title,
        style,
        access: uia::Access::default(),
        dialog: None,
    });
    unsafe {
        // The IME is enabled only while a text field has focus.
        _ = ImmAssociateContextEx(hwnd, core::ptr::null_mut(), 0);
        let mut outer = RECT::default();
        let mut inner = RECT::default();
        GetWindowRect(hwnd, &mut outer).ok()?;
        GetClientRect(hwnd, &mut inner).ok()?;
        if let Some(placement) = placement {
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
            let width = (size.x * scale).round() as i32 + (outer.right - outer.left)
                - (inner.right - inner.left);
            let height = (size.y * scale).round() as i32 + (outer.bottom - outer.top)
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
    }
    {
        let mut host = host.borrow_mut();
        // The placement can move the window to a monitor with another DPI.
        let dpi = unsafe { GetDpiForWindow(hwnd) };
        if let Some(native) = host.native_mut(id) {
            native.dpi = dpi;
        }
        host.resize(id, client_size(hwnd));
    }
    let dark = host.borrow().ui.dark();
    set_dark(hwnd, dark);
    settle(host);
    // Present the first frame before showing the window, so DWM never shows the unpainted
    // redirection surface.
    host.borrow_mut().render(id, true)?;
    sync_title(host, id);
    raise_access(host, id);
    let shown = {
        let mut host = host.borrow_mut();
        !host.ui.exiting() && host.ui.declares(id)
    };
    if shown {
        let maximized = placement.is_some_and(|placement| placement.maximized);
        let show = if maximized {
            SW_SHOWMAXIMIZED
        } else {
            SW_SHOWNORMAL
        };
        unsafe { _ = ShowWindow(hwnd, show) };
    }
    Ok(())
}

/// Disconnects assistive technology and destroys a window the host no longer tracks.
fn close(native: Native) {
    let Native {
        hwnd,
        graphics,
        mut access,
        dialog,
        ..
    } = native;
    // Closes the dialog the window owns. Destroying the window would leave it open, unowned.
    if let Some(dialog) = dialog {
        dialog.cancel();
    }
    drop(graphics);
    access.close().release(hwnd);
    unsafe { DestroyWindow(hwnd).ok().unwrap() };
}

/// Routes a window's messages to the host with the window's id.
struct Port<C: Component> {
    host: Rc<HostCell<C>>,
    id: WindowId,
    /// The window is handling a message while the host is not busy.
    handling: Cell<bool>,
    /// The style last applied to the window, shared with its `Native`.
    style: Rc<Cell<WindowStyle>>,
}

impl<C: Component> window::Handler for Port<C> {
    fn message(&self, hwnd: HWND, message: u32, wparam: usize, lparam: isize) -> Option<isize> {
        if message == WM_GETMINMAXINFO as u32 {
            // Answered from the style alone, since sizing the window while the host is busy or
            // handling another message, such as `WM_DPICHANGED`, must keep to the limits too.
            let info = unsafe { &mut *(lparam as *mut MINMAXINFO) };
            limit_tracking(hwnd, self.style.get(), info);
            return Some(0);
        }
        let host = &*self.host;
        if host.busy() {
            // A nested modal loop in application code: the input waits for the host.
            return receive(host, self.id, hwnd, message, wparam, lparam);
        }
        if self.handling.get() {
            // Messages the host causes, such as `WM_SIZE` from `SetWindowPos`, get default
            // processing rather than reentering the handler that caused them.
            return None;
        }
        self.handling.set(true);
        let result = receive(host, self.id, hwnd, message, wparam, lparam);
        self.handling.set(false);
        result
    }
}

/// The host and the input waiting for it.
struct HostCell<C: Component> {
    host: RefCell<Host<C>>,
    /// Application code is running without the host borrowed.
    running: Cell<usize>,
    /// Input received while the host was busy, applied in order once it is not.
    deferred: RefCell<VecDeque<(WindowId, HWND, Input)>>,
}

impl<C: Component> core::ops::Deref for HostCell<C> {
    type Target = RefCell<Host<C>>;

    fn deref(&self) -> &Self::Target {
        &self.host
    }
}

impl<C: Component> HostCell<C> {
    /// Runs application code that is not called with the host borrowed.
    fn application<R>(&self, f: impl FnOnce() -> R) -> R {
        struct Running<'a>(&'a Cell<usize>);
        impl Drop for Running<'_> {
            fn drop(&mut self) {
                self.0.set(self.0.get() - 1);
            }
        }
        self.running.set(self.running.get() + 1);
        let _running = Running(&self.running);
        f()
    }

    /// Whether application code is running, with or without the host borrowed. The host sends
    /// messages only while it is not borrowed, so a message while it is busy comes from a nested
    /// modal loop in that code, such as a message box.
    fn busy(&self) -> bool {
        self.running.get() != 0 || self.host.try_borrow_mut().is_err()
    }
}

/// Applies input now, or after the input already waiting, unless the host is busy.
fn deliver<C: Component>(host: &HostCell<C>, id: WindowId, hwnd: HWND, input: Input) {
    if !host.busy() && host.deferred.borrow().is_empty() {
        apply(host, id, hwnd, input);
    } else {
        host.deferred.borrow_mut().push_back((id, hwnd, input));
        replay(host);
    }
}

/// Applies the input received while the host was busy, until it is busy again.
fn replay<C: Component>(host: &HostCell<C>) {
    while !host.busy() {
        let Some((id, hwnd, input)) = host.deferred.borrow_mut().pop_front() else {
            return;
        };
        apply(host, id, hwnd, input);
    }
}

struct Graphics {
    device: GpuDevice,
    chain: SwapChain,
    images: Images,
}

/// Wakes the frame loop from any thread by posting to the message-only window, while it exists.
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
    app: Application,
    wake: Arc<WakeWindow>,
    timer: DeadlineTimer,
    /// The windows created for the declared windows, until the view stops declaring them.
    natives: Vec<Native>,
    /// File dialogs waiting for their owner's open dialog to close.
    waiting: Vec<(WindowId, FileRequest)>,
    /// Whether a window was created, which takes the application's placement.
    started: bool,
    /// Whether the title bars of the existing windows are dark.
    dark: bool,
    /// A frame drawn in the modal size loop failed. The frame loop returns the error when it
    /// next runs, as it does for its own frames.
    failed: Option<Error>,
}

/// A native window presenting a declared window.
struct Native {
    id: WindowId,
    hwnd: HWND,
    graphics: Option<Graphics>,
    pixels: (u32, u32),
    dpi: u32,
    /// The first half of a surrogate pair delivered by `WM_CHAR`.
    high_surrogate: Option<u16>,
    /// The focused text field, caret, and scale last given to the IME. The scale is kept since
    /// the same caret is at another place in pixels after a DPI change.
    text_input: Option<((NodeId, u64), Rect, f32)>,
    clicks: Clicks,
    /// The cursor last set over the client area, or `None` once the pointer is elsewhere.
    cursor: Option<Cursor>,
    /// The title last given to the window.
    title: String,
    /// The style last applied to the window, shared with its window procedure.
    style: Rc<Cell<WindowStyle>>,
    /// The connection to assistive technology.
    access: uia::Access,
    /// The file dialog the window owns while one is open.
    dialog: Option<files::Shown>,
}

impl Native {
    fn scale(&self) -> f32 {
        self.dpi as f32 / 96.0
    }

    fn dips(&self, point: POINT) -> Vector2 {
        let scale = self.scale();
        Vector2::new(point.x as f32 / scale, point.y as f32 / scale)
    }

    /// Sets the cursor if what is under the pointer changed. `WM_SETCURSOR` arrives before the
    /// pointer move it belongs to and not at all during capture, so input and frames call this.
    fn update_cursor<C: Component>(&mut self, ui: &Ui<C>) {
        if let Some(cursor) = ui.cursor(self.id)
            && self.cursor != Some(cursor)
        {
            set_cursor(cursor);
            self.cursor = Some(cursor);
        }
    }

    fn device_lost<C: Component>(&mut self, ui: &mut Ui<C>) {
        self.graphics = None;
        ui.discard(self.id);
    }
}

impl<C: Component> Host<C> {
    fn ids(&self) -> Vec<WindowId> {
        self.natives.iter().map(|native| native.id).collect()
    }

    fn native(&self, id: WindowId) -> Option<&Native> {
        self.natives.iter().find(|native| native.id == id)
    }

    fn native_mut(&mut self, id: WindowId) -> Option<&mut Native> {
        self.natives.iter_mut().find(|native| native.id == id)
    }

    fn resize(&mut self, id: WindowId, pixels: (u32, u32)) {
        let Some(native) = self.native_mut(id) else {
            return;
        };
        native.pixels = pixels;
        let scale = native.scale();
        self.ui.set_scale(id, scale);
        self.ui.resize(
            id,
            Vector2::new(pixels.0 as f32 / scale, pixels.1 as f32 / scale),
        );
    }

    /// Draws and presents a window's frame if one is needed. Graphics are created only when
    /// `create` is set, since the modal size loop draws before the frame loop has created them.
    /// Returns `true` if another frame is needed immediately.
    fn render(&mut self, id: WindowId, create: bool) -> Result<bool> {
        if self.ui.exiting() {
            return Ok(false);
        }

        let Self { ui, natives, .. } = self;
        let Some(native) = natives.iter_mut().find(|native| native.id == id) else {
            return Ok(false);
        };
        let (width, height) = native.pixels;
        if width == 0 || height == 0 {
            return Ok(false);
        }

        ui.prepare();
        // The view can stop declaring the window, which is destroyed before the next frame.
        if !ui.declares(id) || !ui.needs_frame(id) && native.graphics.is_some() {
            return Ok(false);
        }

        if native.graphics.is_none() {
            if !create {
                return Ok(false);
            }
            let device = GpuDevice::new()?;
            // SAFETY: the graphics are dropped before the window is destroyed.
            let mut chain =
                unsafe { device.create_swap_chain_for_hwnd(native.hwnd.cast(), width, height)? };
            let dpi = native.dpi as f32;
            chain.set_dpi(dpi, dpi);
            native.graphics = Some(Graphics {
                device,
                chain,
                images: Images::default(),
            });
        }

        let Graphics {
            device,
            chain,
            images,
        } = native.graphics.as_mut().unwrap();
        let result = if chain.width() != width || chain.height() != height {
            chain.resize(width, height)
        } else {
            Ok(())
        };

        let result = result.and_then(|()| {
            let session = chain.begin_draw()?;
            let painted = Direct2D::draw(&session, device, images, |surface| ui.paint(id, surface));
            drop(session);
            painted?;
            chain.present()
        });

        match result {
            Ok(true) => {
                let submitted = ui.submitted(id);
                native.access.publish(submitted, native.dpi);
                // A frame can move content under a stationary pointer.
                native.update_cursor(ui);
            }
            Ok(false) => native.device_lost(ui),
            Err(error) if is_device_lost(error.code()) => native.device_lost(ui),
            Err(error) => return Err(error),
        }

        // Presenting waits for the display, which paces animation frames.
        Ok(ui.needs_frame(id) || ui.animating())
    }

    /// Advances the clock, running tasks and timers that are due.
    fn tick(&mut self) {
        self.ui.tick(Instant::now());
        self.timer.set(self.ui.deadline());
    }

    /// Restarts the caret blink where settled requests or new windows moved the caret, and waits
    /// for its deadline.
    fn sync_blink(&mut self) {
        self.ui.sync_blink();
        self.timer.set(self.ui.deadline());
    }
}

/// The waitable timer that wakes the frame loop at the next task deadline. Window timers round to
/// the system timer tick, about 15.6 ms, and can fire before their due time.
struct DeadlineTimer {
    handle: HANDLE,
    /// The deadline the timer is set for, or `None` once it has fired or been canceled.
    armed: Option<Instant>,
}

impl DeadlineTimer {
    fn new() -> Result<Self> {
        let access = (TIMER_MODIFY_STATE | SYNCHRONIZE) as u32;
        let create = |flags: i32| unsafe {
            CreateWaitableTimerExW(core::ptr::null_mut(), PCWSTR::null(), flags as u32, access)
        };
        let mut handle = create(CREATE_WAITABLE_TIMER_HIGH_RESOLUTION);
        if handle.is_null() {
            // High resolution timers need Windows 10 1803.
            handle = create(0);
        }
        if handle.is_null() {
            return Err(Error::from_thread());
        }
        Ok(Self {
            handle,
            armed: None,
        })
    }

    /// Sets the timer for `deadline`. A timer that fired is set again even for the same
    /// deadline, since it may have fired before the clock reached it.
    fn set(&mut self, deadline: Option<Instant>) {
        if deadline == self.armed {
            return;
        }
        self.armed = deadline;
        unsafe {
            match deadline {
                Some(deadline) => {
                    let wait = deadline.saturating_duration_since(Instant::now());
                    // Negative due times are relative, in 100 ns units.
                    let ticks = wait.as_nanos().div_ceil(100).clamp(1, i64::MAX as u128) as i64;
                    let due = LARGE_INTEGER { QuadPart: -ticks };
                    SetWaitableTimer(
                        self.handle,
                        &due,
                        0,
                        None,
                        core::ptr::null_mut(),
                        false.into(),
                    )
                    .ok()
                    .unwrap();
                }
                None => CancelWaitableTimer(self.handle).ok().unwrap(),
            }
        }
    }

    /// Records that the timer fired.
    fn fired(&mut self) {
        self.armed = None;
    }
}

impl Drop for DeadlineTimer {
    fn drop(&mut self) {
        unsafe { _ = CloseHandle(self.handle) };
    }
}

fn set_cursor(cursor: Cursor) {
    let name = match cursor {
        Cursor::Arrow => IDC_ARROW,
        Cursor::IBeam => IDC_IBEAM,
        Cursor::Hand => IDC_HAND,
        Cursor::ResizeHorizontal => IDC_SIZEWE,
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

/// Converts wheel rotation or tilt with the user's scroll setting, which is read for each
/// message so changes apply without restarting. `setting` is `SPI_GETWHEELSCROLLLINES` for
/// rotation or `SPI_GETWHEELSCROLLCHARS` for tilt. Also returns the notches.
fn wheel(wparam: usize, setting: u32) -> (WheelAmount, f32) {
    let notches = ((wparam >> 16) & 0xffff) as i16 as f32 / WHEEL_DELTA as f32;
    let mut lines = 3u32;
    unsafe {
        SystemParametersInfoW(setting, 0, (&mut lines as *mut u32).cast(), 0)
            .ok()
            .unwrap();
    }
    let amount = if lines == WHEEL_PAGESCROLL {
        WheelAmount::Pages(notches)
    } else {
        WheelAmount::Lines(notches * lines as f32)
    };
    (amount, notches)
}

/// Tilting the wheel right reports a positive delta, the opposite of rotation, which is positive
/// toward the start.
fn tilt((amount, notches): (WheelAmount, f32)) -> (WheelAmount, f32) {
    let amount = match amount {
        WheelAmount::Lines(lines) => WheelAmount::Lines(-lines),
        WheelAmount::Pages(pages) => WheelAmount::Pages(-pages),
    };
    (amount, -notches)
}

pub(crate) fn virtual_key(wparam: usize) -> VirtualKey {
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
        // VK_NUMPAD0 through VK_NUMPAD9, then the keypad operators.
        key @ 0x60..=0x69 => VirtualKey::NumberPad((key - 0x60) as u8),
        0x6a => VirtualKey::Multiply,
        0x6b => VirtualKey::Add,
        0x6d => VirtualKey::Subtract,
        0x6e => VirtualKey::Decimal,
        0x6f => VirtualKey::Divide,
        // VK_OEM_PLUS and VK_OEM_MINUS.
        0xbb => VirtualKey::Plus,
        0xbd => VirtualKey::Minus,
        // VK_F1 through VK_F24.
        key @ 0x70..=0x87 => VirtualKey::Function((key - 0x6f) as u8),
        // VK_LWIN, VK_RWIN, and VK_LSHIFT through VK_RMENU.
        VK_SHIFT | VK_CONTROL | VK_MENU | 0x5b | 0x5c | 0xa0..=0xa5 => VirtualKey::Modifier,
        _ => VirtualKey::Other,
    }
}

/// Applies an event, then runs its effects without holding the host borrow: click handlers are
/// application code, and capture changes can send messages.
fn dispatch<C: Component>(host: &HostCell<C>, id: WindowId, hwnd: HWND, event: Event) {
    let effects = host.borrow_mut().ui.event(id, event);

    host.application(|| {
        for call in effects.calls {
            call();
        }
    });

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

    {
        let mut host = host.borrow_mut();
        let host = &mut *host;
        host.ui.update();
        if let Some(native) = host.natives.iter_mut().find(|native| native.id == id) {
            native.update_cursor(&host.ui);
        }
    }
    sync_ime(host, id, effects.cancel_composition);
    settle(host);
}

/// Reports accessibility changes from submitted frames. UI Automation can call back into the
/// providers while raising events, so the host is not borrowed.
fn raise_access<C: Component>(host: &HostCell<C>, id: WindowId) {
    let pending = host.borrow_mut().native_mut(id).map(|n| n.access.pending());
    if let Some(pending) = pending {
        pending.raise();
    }
}

/// Shows the title the view declares, or the application's title.
fn sync_title<C: Component>(host: &HostCell<C>, id: WindowId) {
    let (hwnd, title) = {
        let mut host = host.borrow_mut();
        let host = &mut *host;
        let title = host.ui.title(id).unwrap_or(&host.app.title);
        let Some(native) = host.natives.iter_mut().find(|native| native.id == id) else {
            return;
        };
        if native.title == title {
            return;
        }
        native.title = title.to_string();
        (native.hwnd, native.title.clone())
    };
    let title: Vec<u16> = title.encode_utf16().chain(Some(0)).collect();
    // Sends `WM_SETTEXT`, so the host is not borrowed.
    unsafe { SetWindowTextW(hwnd, PCWSTR(title.as_ptr())).ok().unwrap() };
}

/// The window and extended window styles for a declared window style.
fn window_styles(style: WindowStyle) -> (u32, u32) {
    let mut styles = WS_OVERLAPPEDWINDOW as u32;
    if !style.minimizable {
        styles &= !(WS_MINIMIZEBOX as u32);
    }
    let ex_styles = if style.always_on_top {
        WS_EX_TOPMOST as u32
    } else {
        0
    };
    (styles, ex_styles)
}

/// Keeps the sizes the user can track a window to, and its maximized size, within the declared
/// client limits, converted to window sizes at the window's DPI. Limits the system sets, such as
/// the smallest size that fits the title bar, still apply.
fn limit_tracking(hwnd: HWND, style: WindowStyle, info: &mut MINMAXINFO) {
    let mut frame = RECT::default();
    unsafe {
        let dpi = GetDpiForWindow(hwnd);
        AdjustWindowRectExForDpi(
            &mut frame,
            GetWindowLongPtrW(hwnd, GWL_STYLE) as u32,
            false.into(),
            GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32,
            dpi,
        )
        .ok()
        .unwrap();
        let scale = dpi as f32 / 96.0;
        // Client pixels plus the frame, saturating for large limits.
        let outer =
            |client: f32, frame: i32| ((client * scale).round() as i32).saturating_add(frame);
        let frame = (frame.right - frame.left, frame.bottom - frame.top);
        let min = &mut info.ptMinTrackSize;
        min.x = min.x.max(outer(style.min.x, frame.0));
        min.y = min.y.max(outer(style.min.y, frame.1));
        let max = &mut info.ptMaxTrackSize;
        if style.max.x.is_finite() {
            max.x = max.x.min(outer(style.max.x, frame.0));
        }
        if style.max.y.is_finite() {
            max.y = max.y.min(outer(style.max.y, frame.1));
        }
        max.x = max.x.max(info.ptMinTrackSize.x);
        max.y = max.y.max(info.ptMinTrackSize.y);
    }
}

/// Applies a change to a window's declared style: its title bar buttons, whether it is always
/// on top, and its size limits. A window in its normal state is sized again to fit new limits;
/// a maximized or minimized one fits them when it is restored.
fn sync_style<C: Component>(host: &HostCell<C>, id: WindowId) {
    let (hwnd, old, new) = {
        let host = host.borrow();
        let (Some(new), Some(native)) = (host.ui.window_style(id), host.native(id)) else {
            return;
        };
        let old = native.style.replace(new);
        if old == new {
            return;
        }
        (native.hwnd, old, new)
    };
    // Each call sends messages the window procedure handles, so the host is not borrowed.
    unsafe {
        if old.minimizable != new.minimizable {
            let (styles, _) = window_styles(new);
            let kept = GetWindowLongPtrW(hwnd, GWL_STYLE) as u32 & !(WS_OVERLAPPEDWINDOW as u32);
            SetWindowLongPtrW(hwnd, GWL_STYLE, (kept | styles) as _);
            let flags = SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE;
            SetWindowPos(hwnd, core::ptr::null_mut(), 0, 0, 0, 0, flags as u32)
                .ok()
                .unwrap();
        }
        if old.always_on_top != new.always_on_top {
            let after = if new.always_on_top {
                HWND_TOPMOST
            } else {
                HWND_NOTOPMOST
            };
            let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
            SetWindowPos(hwnd, after, 0, 0, 0, 0, flags as u32)
                .ok()
                .unwrap();
        }
        if (old.min, old.max) != (new.min, new.max) {
            let mut placement = WINDOWPLACEMENT {
                length: size_of::<WINDOWPLACEMENT>() as u32,
                ..Default::default()
            };
            GetWindowPlacement(hwnd, &mut placement).ok().unwrap();
            if placement.showCmd == SW_SHOWNORMAL as u32 {
                let mut rect = RECT::default();
                GetWindowRect(hwnd, &mut rect).ok().unwrap();
                // Sizing sends `WM_GETMINMAXINFO`, which keeps the size within the new limits.
                let flags = SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE;
                let (width, height) = (rect.right - rect.left, rect.bottom - rect.top);
                SetWindowPos(
                    hwnd,
                    core::ptr::null_mut(),
                    0,
                    0,
                    width,
                    height,
                    flags as u32,
                )
                .ok()
                .unwrap();
            }
        }
    }
}

/// Delivers a request to close a window to the application, if it handles them, with the
/// window's placement. Returns whether it was delivered.
fn request_close<C: Component>(host: &HostCell<C>, id: WindowId) -> bool {
    let (callback, hwnd) = {
        let mut host = host.borrow_mut();
        let (Some(callback), Some(native)) = (host.ui.on_close(id), host.native(id)) else {
            return false;
        };
        (callback, native.hwnd)
    };
    host.application(|| callback.call(placement(hwnd)));
    host.borrow_mut().ui.update();
    true
}

/// The window's restore rectangle in physical pixels and whether it restores maximized.
fn placement(hwnd: HWND) -> Placement {
    let mut current = WINDOWPLACEMENT {
        length: size_of::<WINDOWPLACEMENT>() as u32,
        ..Default::default()
    };
    unsafe { GetWindowPlacement(hwnd, &mut current).ok().unwrap() };
    let normal = current.rcNormalPosition;
    let maximized = current.showCmd == SW_SHOWMAXIMIZED as u32
        || (current.showCmd == SW_SHOWMINIMIZED as u32
            && current.flags & WPF_RESTORETOMAXIMIZED as u32 != 0);
    Placement {
        x: normal.left,
        y: normal.top,
        width: normal.right - normal.left,
        height: normal.bottom - normal.top,
        maximized,
    }
}

/// Resolves focus and text requests from the application, running effects such as a committed
/// composition's change handler without the host borrowed. Those handlers can request focus again.
/// Focus moves within the window that has the requested field; that window is not activated.
fn settle<C: Component>(host: &HostCell<C>) {
    loop {
        let Some(requests) = host.borrow_mut().ui.resolve_requests() else {
            return;
        };
        host.application(|| {
            for call in requests.calls {
                call();
            }
        });
        host.borrow_mut().ui.update();
        // A request that edits a composing field commits the composition, which the IME must
        // discard. Focus moving off a field also cancels it, which `sync_ime` sees in the window
        // whose field changed.
        let ids = host.borrow().ids();
        for id in ids {
            sync_ime(host, id, requests.cancel.contains(&id));
        }
    }
}

/// Enables the IME for a focused text field and positions its windows at the caret. Called
/// without the host borrowed, since IME calls can send messages.
fn sync_ime<C: Component>(host: &HostCell<C>, id: WindowId, cancel: bool) {
    let (hwnd, previous, current, scale) = {
        let mut host = host.borrow_mut();
        let host = &mut *host;
        let current = host.ui.text_input(id);
        let Some(native) = host.natives.iter_mut().find(|native| native.id == id) else {
            return;
        };
        let scale = native.scale();
        let current = current.map(|(id, caret)| (id, caret, scale));
        let previous = std::mem::replace(&mut native.text_input, current);
        (native.hwnd, previous, current, scale)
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

/// Reads a composition's changes from the IME.
fn composition(hwnd: HWND, lparam: isize) -> Vec<Event> {
    let flags = lparam as i32;
    let mut events = Vec::new();
    unsafe {
        let context = ImmGetContext(hwnd);
        if context.is_null() {
            return events;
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
    events
}

/// The system clipboard. Failing to open it means another process holds it, which is expected
/// contention rather than a bug, so reads return nothing and writes report failure.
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

    fn set(&self, text: &str) -> bool {
        let mut set = false;
        unsafe {
            if !OpenClipboard(self.0).as_bool() {
                return false;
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
                    set = !SetClipboardData(CF_UNICODETEXT as u32, memory).is_null();
                    if !set {
                        GlobalFree(memory);
                    }
                }
            }
            _ = CloseClipboard();
        }
        set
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

/// Matches the palette and title bars to the system high contrast theme or app mode.
fn apply_theme<C: Component>(host: &HostCell<C>) {
    host.borrow_mut()
        .ui
        .set_appearance(system_dark(), high_contrast());
    sync_dark(host);
}

/// Matches the title bars to the theme's appearance after it or the system app mode changes.
fn sync_dark<C: Component>(host: &HostCell<C>) {
    let (dark, hwnds): (bool, Vec<HWND>) = {
        let mut host = host.borrow_mut();
        let dark = host.ui.dark();
        if host.dark == dark {
            return;
        }
        host.dark = dark;
        (
            dark,
            host.natives.iter().map(|native| native.hwnd).collect(),
        )
    };
    for hwnd in hwnds {
        set_dark(hwnd, dark);
    }
}

/// Sets the title bar's mode. Called without the host borrowed, since it can send messages.
fn set_dark(hwnd: HWND, dark: bool) {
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

/// Input from a window message. Everything the message reports that can change before the host
/// applies it, such as the key state, the message time, and the IME's strings, is read when it is
/// received.
enum Input {
    Resize(u32, u32),
    Dpi(u32),
    Paint,
    Settings,
    Colors,
    /// An event without a position.
    Event(Event),
    /// A position in client pixels.
    Move(POINT),
    Wheel(POINT, WheelAmount, f32, bool, Axis),
    Press {
        point: POINT,
        time: u32,
        shift: bool,
    },
    Release(POINT),
    ContextMenu(Option<POINT>),
    /// A UTF-16 unit, which can be half of a surrogate pair.
    Char(u16),
    StartComposition,
    Composition(Vec<Event>),
    Access,
    Close,
    Destroyed,
}

/// Handles what a message needs now and delivers its input to the host. While the host is busy,
/// messages that need it to answer get default processing.
fn receive<C: Component>(
    host: &HostCell<C>,
    id: WindowId,
    hwnd: HWND,
    message: u32,
    wparam: usize,
    lparam: isize,
) -> Option<isize> {
    let busy = host.busy();
    // Messages before the window is tracked, during creation, or after, while it is destroyed,
    // get default processing. Only the host creates and destroys tracked windows, and not while
    // it is busy.
    if !busy {
        host.borrow().native(id)?;
    }

    let (result, input) = match message as i32 {
        WM_SIZE => {
            let width = (lparam & 0xffff) as u32;
            let height = ((lparam >> 16) & 0xffff) as u32;
            (Some(0), Input::Resize(width, height))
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
            (Some(0), Input::Dpi(dpi))
        }
        // Default processing validates the window; the input draws it again.
        WM_PAINT => (None, Input::Paint),
        WM_ERASEBKGND => return Some(1),
        // The area names differ across Windows versions ("ImmersiveColorSet" on current builds)
        // and blink rate changes have none, so the settings are read for any change.
        WM_SETTINGCHANGE => (None, Input::Settings),
        WM_SYSCOLORCHANGE => (None, Input::Colors),
        WM_SETCURSOR if !busy => {
            let mut host = host.borrow_mut();
            let host = &mut *host;
            let native = host.natives.iter_mut().find(|native| native.id == id)?;
            if (lparam & 0xffff) as i16 as i32 != HTCLIENT {
                // The default procedure sets the cursor for the frame and borders.
                native.cursor = None;
                return None;
            }
            let cursor = host.ui.cursor(id).unwrap_or(Cursor::Arrow);
            set_cursor(cursor);
            native.cursor = Some(cursor);
            return Some(1);
        }
        WM_MOUSEMOVE => (Some(0), Input::Move(lparam_point(lparam))),
        WM_MOUSEWHEEL | WM_MOUSEHWHEEL => {
            let mut point = lparam_point(lparam);
            unsafe { ScreenToClient(hwnd, &mut point).ok().unwrap() };
            let ctrl = wparam & MK_CONTROL as usize != 0;
            let input = if message == WM_MOUSEHWHEEL as u32 {
                let (amount, notches) = tilt(wheel(wparam, SPI_GETWHEELSCROLLCHARS as u32));
                Input::Wheel(point, amount, notches, ctrl, Axis::Horizontal)
            } else {
                // Shift turns rotation into horizontal scrolling.
                let axis = if wparam & MK_SHIFT as usize != 0 {
                    Axis::Horizontal
                } else {
                    Axis::Vertical
                };
                let (amount, notches) = wheel(wparam, SPI_GETWHEELSCROLLLINES as u32);
                Input::Wheel(point, amount, notches, ctrl, axis)
            };
            (Some(0), input)
        }
        WM_MOUSELEAVE => (Some(0), Input::Event(Event::PointerLeave)),
        WM_LBUTTONDOWN => {
            let input = Input::Press {
                point: lparam_point(lparam),
                time: unsafe { GetMessageTime() } as u32,
                shift: wparam & MK_SHIFT as usize != 0,
            };
            (Some(0), input)
        }
        WM_LBUTTONUP => (Some(0), Input::Release(lparam_point(lparam))),
        // A press on the frame, such as on the title bar, ends an Alt tap and access key mode.
        WM_NCLBUTTONDOWN | WM_NCRBUTTONDOWN | WM_NCMBUTTONDOWN => {
            (None, Input::Event(Event::FramePress))
        }
        // Default processing would send `WM_CONTEXTMENU` for Shift+F10, but it also arms F10's
        // release to enter the system menu, which then takes the keys meant for the context menu.
        WM_SYSKEYDOWN if wparam == VK_F10 as usize && unsafe { GetKeyState(VK_SHIFT) } < 0 => {
            (Some(0), Input::ContextMenu(None))
        }
        // Default processing sends this for a secondary click and the Menu key.
        // Requests over the frame, such as the title bar, keep their system menu.
        WM_CONTEXTMENU => {
            // A key request has no position: both coordinates are -1.
            let mut point = lparam_point(lparam);
            let point = if (point.x, point.y) == (-1, -1) {
                None
            } else {
                unsafe { ScreenToClient(hwnd, &mut point).ok().unwrap() };
                let (width, height) = client_size(hwnd);
                if point.x < 0 || point.y < 0 || point.x >= width as i32 || point.y >= height as i32
                {
                    return None;
                }
                Some(point)
            };
            (Some(0), Input::ContextMenu(point))
        }
        WM_CAPTURECHANGED => {
            if lparam as HWND == hwnd {
                return Some(0);
            }
            (Some(0), Input::Event(Event::PointerCancel))
        }
        WM_KEYDOWN => {
            let shift = unsafe { GetKeyState(VK_SHIFT) } < 0;
            // AltGr reports Ctrl with Alt, and produces characters rather than shortcuts.
            let ctrl = unsafe { GetKeyState(VK_CONTROL) < 0 && GetKeyState(VK_MENU) >= 0 };
            let key = virtual_key(wparam);
            let alt = false;
            (
                Some(0),
                Input::Event(Event::KeyDown {
                    key,
                    shift,
                    ctrl,
                    alt,
                }),
            )
        }
        // Keys pressed with Alt, and F10. Default processing keeps Alt+F4 and the system menu.
        WM_SYSKEYDOWN => {
            let event = if wparam == VK_MENU as usize {
                // A repeat has the previous key state set.
                if lparam & 1 << 30 != 0 {
                    return None;
                }
                Event::Alt(true)
            } else {
                let shift = unsafe { GetKeyState(VK_SHIFT) } < 0;
                let ctrl = unsafe { GetKeyState(VK_CONTROL) } < 0;
                let alt = lparam & 1 << 29 != 0;
                let key = virtual_key(wparam);
                Event::KeyDown {
                    key,
                    shift,
                    ctrl: ctrl && !alt,
                    alt,
                }
            };
            (None, Input::Event(event))
        }
        // Default processing of a released Alt or F10 enters the system menu, which would take
        // the keys meant for access keys.
        WM_SYSKEYUP => {
            if wparam == VK_MENU as usize {
                (Some(0), Input::Event(Event::Alt(false)))
            } else {
                let key = virtual_key(wparam);
                let result = (wparam == VK_F10 as usize).then_some(0);
                (result, Input::Event(Event::KeyUp { key }))
            }
        }
        // Without a menu bar, default processing beeps for a character typed with Alt. Alt+Space
        // still opens the system menu.
        WM_SYSCHAR if wparam != ' ' as usize => return Some(0),
        WM_CHAR => (Some(0), Input::Char(wparam as u16)),
        WM_IME_SETCONTEXT => {
            // The field draws the composition inline, so hide the IME's composition window.
            let lparam = lparam & !(ISC_SHOWUICOMPOSITIONWINDOW as isize);
            return Some(unsafe { DefWindowProcW(hwnd, message, wparam, lparam) });
        }
        WM_IME_STARTCOMPOSITION => (Some(0), Input::StartComposition),
        WM_IME_COMPOSITION => (Some(0), Input::Composition(composition(hwnd, lparam))),
        WM_IME_ENDCOMPOSITION => {
            let text = String::new();
            (None, Input::Event(Event::Compose { text, cursor: 0 }))
        }
        // Default processing turns a released Menu key into `WM_CONTEXTMENU`.
        WM_KEYUP => {
            let key = virtual_key(wparam);
            (None, Input::Event(Event::KeyUp { key }))
        }
        WM_SETFOCUS => (Some(0), Input::Event(Event::FocusIn)),
        WM_KILLFOCUS => (Some(0), Input::Event(Event::FocusOut)),
        // Assistive technology that connects while the host is busy gets the default provider
        // until it asks again; providers already connected answer from their own snapshot.
        WM_GETOBJECT if !busy && uia::Access::is_request(lparam) => {
            let connection = {
                let mut host = host.borrow_mut();
                let host = &mut *host;
                let tree = host.ui.access(id)?;
                let native = host.natives.iter_mut().find(|native| native.id == id)?;
                let dpi = native.dpi;
                native.access.connect(hwnd, dpi, || tree)
            };
            return Some(connection.answer(hwnd, wparam, lparam));
        }
        uia::WM_ACCESS => (Some(0), Input::Access),
        // Without a handler, closing any window ends the application. A window the view no
        // longer declares is about to be destroyed, so closing it does nothing.
        WM_CLOSE => (Some(0), Input::Close),
        // Windows can end the process once this returns, so every window's request and its
        // messages run now and the app ends, dropping the component, whether or not it asked to
        // exit. Each window receives the message; once the app has ended, the others do nothing.
        // While the host is busy, the application cannot run, and the process ends without it.
        WM_ENDSESSION if !busy && wparam != 0 => {
            let component = {
                let mut host = host.borrow_mut();
                let hwnds: Vec<_> = host.natives.iter().map(|n| (n.id, n.hwnd)).collect();
                host.ui.end_session(|id| {
                    let (_, hwnd) = hwnds.iter().find(|(native, _)| *native == id)?;
                    Some(placement(*hwnd))
                })
            };
            host.application(|| drop(component));
            return Some(0);
        }
        // The host removes a window from its list before destroying it, so this is a window
        // destroyed by other code, which ends the application. Input waiting for it is dropped.
        WM_DESTROY => {
            host.deferred
                .borrow_mut()
                .retain(|(window, ..)| *window != id);
            (None, Input::Destroyed)
        }
        _ => return None,
    };
    deliver(host, id, hwnd, input);
    result
}

/// Applies input to the host, unless its window is gone.
fn apply<C: Component>(host: &HostCell<C>, id: WindowId, hwnd: HWND, input: Input) {
    if host.borrow().native(id).is_none() {
        return;
    }
    host.borrow_mut().ui.advance(Instant::now());
    let pointer = |point: POINT| host.borrow().native(id).unwrap().dips(point);

    match input {
        Input::Resize(width, height) => {
            host.borrow_mut().resize(id, (width, height));
            // The modal size loop does not return to the frame loop, so tick and draw here to
            // keep the content in step with the frame. Graphics are created by the frame loop.
            host.borrow_mut().tick();
            settle(host);
            host.borrow_mut().sync_blink();
            let rendered = host.borrow_mut().render(id, false);
            if let Err(error) = rendered {
                host.borrow_mut().failed.get_or_insert(error);
            }
            raise_access(host, id);
        }
        Input::Dpi(dpi) => {
            {
                let mut host = host.borrow_mut();
                let native = host.native_mut(id).unwrap();
                native.dpi = dpi;
                if let Some(graphics) = native.graphics.as_mut() {
                    graphics.chain.set_dpi(dpi as f32, dpi as f32);
                }
                // Messages sent by `SetWindowPos` while the DPI change was received bypass the
                // handler, so read the new size.
                host.resize(id, client_size(hwnd));
                host.ui.invalidate(id);
                host.ui.prepare();
            }
            // The caret is at another place in pixels, even where a composition is in progress.
            let cancel = false;
            sync_ime(host, id, cancel);
        }
        Input::Paint => host.borrow_mut().ui.invalidate(id),
        Input::Settings => {
            // Each top-level window receives the change, and applying it again changes nothing.
            apply_theme(host);
            let mut host = host.borrow_mut();
            host.ui.set_caret_blink(caret_blink());
            host.ui.set_animate(client_animation());
        }
        Input::Colors => apply_theme(host),
        Input::Event(event) => dispatch(host, id, hwnd, event),
        Input::Move(point) => dispatch(host, id, hwnd, Event::PointerMove(pointer(point))),
        Input::Wheel(point, amount, notches, ctrl, axis) => {
            let point = pointer(point);
            let event = Event::Wheel {
                point,
                amount,
                notches,
                axis,
                ctrl,
            };
            dispatch(host, id, hwnd, event);
        }
        Input::Press { point, time, shift } => {
            let clicks = unsafe {
                host.borrow_mut().native_mut(id).unwrap().clicks.press(
                    time,
                    (point.x, point.y),
                    GetDoubleClickTime(),
                    (
                        GetSystemMetrics(SM_CXDOUBLECLK),
                        GetSystemMetrics(SM_CYDOUBLECLK),
                    ),
                )
            };
            let point = pointer(point);
            // Metrics for 96 DPI are in DIPs.
            let drag_distance = unsafe {
                Vector2::new(
                    GetSystemMetricsForDpi(SM_CXDRAG, 96) as f32,
                    GetSystemMetricsForDpi(SM_CYDRAG, 96) as f32,
                )
            };
            dispatch(
                host,
                id,
                hwnd,
                Event::PointerDown {
                    point,
                    clicks,
                    shift,
                    drag_distance,
                },
            );
        }
        Input::Release(point) => dispatch(host, id, hwnd, Event::PointerUp(pointer(point))),
        Input::ContextMenu(point) => {
            let point = point.map(pointer);
            dispatch(host, id, hwnd, Event::ContextMenu(point));
        }
        Input::Char(unit) => {
            let ch = {
                let mut host = host.borrow_mut();
                let native = host.native_mut(id).unwrap();
                match unit {
                    0xd800..=0xdbff => {
                        native.high_surrogate = Some(unit);
                        None
                    }
                    0xdc00..=0xdfff => native.high_surrogate.take().and_then(|high| {
                        char::decode_utf16([high, unit])
                            .next()
                            .and_then(|ch| ch.ok())
                    }),
                    _ => {
                        native.high_surrogate = None;
                        char::from_u32(unit as u32)
                    }
                }
            };
            // Control characters arrive for keys such as Backspace and Ctrl+letters, which are
            // handled as key presses.
            if let Some(ch) = ch.filter(|ch| !ch.is_control()) {
                dispatch(host, id, hwnd, Event::Char(ch));
            }
        }
        Input::StartComposition => {
            let cancel = false;
            sync_ime(host, id, cancel);
        }
        Input::Composition(events) => {
            for event in events {
                dispatch(host, id, hwnd, event);
            }
        }
        Input::Access => {
            let action = host.borrow().native(id).unwrap().access.action();
            if let Some((node, action)) = action {
                dispatch(host, id, hwnd, Event::Action { id: node, action });
            }
        }
        Input::Close => {
            if host.borrow_mut().ui.declares(id) && !request_close(host, id) {
                host.borrow_mut().ui.exit();
            }
        }
        Input::Destroyed => {
            let native = {
                let mut host = host.borrow_mut();
                host.ui.exit();
                let index = host
                    .natives
                    .iter()
                    .position(|native| native.id == id)
                    .unwrap();
                host.natives.remove(index)
            };
            let Native {
                graphics,
                mut access,
                ..
            } = native;
            drop(graphics);
            access.close().release(hwnd);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wake_from_another_thread_posts_to_the_message_window() {
        let hwnd = window::create_message_only().unwrap();
        let wake = Arc::new(WakeWindow(AtomicUsize::new(hwnd as usize)));
        let posted = || {
            let mut message = MSG::default();
            let range = WM_WAKE as u32;
            unsafe { PeekMessageW(&mut message, hwnd, range, range, PM_REMOVE as u32).as_bool() }
        };
        let waker = Waker::from(wake.clone());
        std::thread::spawn(move || waker.wake()).join().unwrap();
        assert!(posted());
        assert!(!posted());

        // Once the window is gone, a wake posts nothing: not to the window, and not as a thread
        // message to the waking thread, which posting to a null window would do.
        wake.0.store(0, Ordering::Release);
        let waker = Waker::from(wake);
        let queued = std::thread::spawn(move || {
            waker.wake();
            let mut message = MSG::default();
            let range = WM_WAKE as u32;
            // -1 peeks only the thread's own messages, those posted without a window.
            let thread = -1isize as HWND;
            unsafe { PeekMessageW(&mut message, thread, range, range, PM_REMOVE as u32).as_bool() }
        });
        assert!(!queued.join().unwrap());
        assert!(!posted());
        unsafe { DestroyWindow(hwnd).ok().unwrap() };
    }
}
