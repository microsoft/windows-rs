//! The Windows host: native windows, the frame loop, and the translation of window messages.
//!
//! The backend owns its window class, window procedure, and frame loop rather than using
//! windows-window. The host receives each window's messages from `WM_NCCREATE`, and the loop
//! renders after every message. The turn order shared with tests is in `driver`; this module
//! supplies its native side. Tasks and swap chains wake the loop by posting `WM_APP` to a
//! hidden window that also owns the clipboard. Wakes between turns post one message.
//! A task deadline sets a high-resolution waitable timer the loop waits on with the message
//! queue, since window timers round to the 15.6 ms system tick and can fire early. Once it
//! fires, the host sets it again even for the same deadline. The system's move, size, and menu
//! loops take over dispatch, so a window timer runs turns at the minimum period during those
//! loops, checking the deadline without waiting. Messages a handler causes, such as `WM_SIZE`
//! from `SetWindowPos`, get default processing rather than reentering the host. The loop ends
//! when the application exits, and `run` then destroys the remaining windows.
//!
//! The host keeps a `Native` per [`WindowId`]. The driver can create a window during input to
//! lay it out for a request. The frame loop draws its first frame before `ShowWindow`. A saved
//! placement is applied twice before the window is shown, so a size saved on a monitor with
//! another DPI is not rescaled by `WM_DPICHANGED`. A busy swap chain defers only that window's
//! drawing. Titles are set before UIA events. The pointer shape applies on `WM_SETCURSOR`
//! (client area only) and after input and frames, since `WM_SETCURSOR` precedes the move it
//! belongs to and stops during capture.

use super::*;
use crate::driver::Input;
use bindings::*;
use std::cell::{Cell, RefCell};
use std::os::windows::io::{IntoRawHandle, OwnedHandle};
use std::ptr::NonNull;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::task::Wake;
use windows_canvas::{AlphaMode, GpuDevice, SwapChain, is_device_lost};
use windows_core::{PCWSTR, w};
use windows_threading::Wait;

/// Posted by task wakers so the frame loop runs the tasks.
const WM_WAKE: i32 = WM_APP;

/// The window timer that runs turns while a system modal loop has the thread.
const MODAL_TIMER: usize = 1;

/// Shows the windows `component` declares and runs the message loop until the application ends.
pub(crate) fn run<C: Component>(app: Application, component: C) -> Result<()> {
    let timer = DeadlineTimer::new()?;
    let listener = app.keep_alive.then(|| {
        Rc::new(Listener {
            shell: OnceCell::new(),
            settings: Cell::new(false),
        })
    });
    let messages = if let Some(listener) = &listener {
        window::create("", 0, 0, core::ptr::null_mut(), listener.clone())?.as_ptr()
    } else {
        window::create_message_only()?
    };
    let platform = Win32 {
        wake: Arc::new(WakeWindow::new(messages)),
        timer,
        natives: Vec::new(),
        calls: Vec::new(),
    };
    let mut ui = Ui::new(
        TextSystem,
        component,
        app.keep_alive,
        Instant::now(),
        Arc::clone(&platform.wake).into(),
        platform.motion(),
    );
    ui.clipboard = Rc::new(SystemClipboard(messages));
    let timer = platform.timer.handle;
    let shell = Rc::new(Shell::new(ui, platform, app));
    if let Some(listener) = &listener {
        listener.shell.set(Rc::downgrade(&shell)).unwrap();
    }
    shell.step(Driver::appearance);

    window::run(timer, |fired| match &listener {
        Some(listener) => listener.turn(&shell, fired),
        None => turn(&shell, fired),
    });

    // The loop ends with windows open when the application exits.
    shell.close_all();
    shell
        .driver
        .borrow()
        .platform
        .wake
        .hwnd
        .store(0, Ordering::Release);
    unsafe { DestroyWindow(messages).ok().unwrap() };
    Ok(())
}

/// A message-only window misses broadcasts. Keep the wake window on the desktop when the
/// application can outlive its last visible window.
struct Listener<C: Component> {
    shell: OnceCell<std::rc::Weak<Shell<C, Win32>>>,
    settings: Cell<bool>,
}

impl<C: Component> Listener<C> {
    fn turn(&self, shell: &Rc<Shell<C, Win32>>, fired: bool) -> Next {
        if self.settings.take() {
            shell.step(Driver::appearance);
            shell.step(Driver::motion);
        }
        // A nested message loop can deliver a broadcast during the update.
        match turn(shell, fired) {
            Next::Wait if self.settings.get() => Next::Frame,
            next => next,
        }
    }
}

impl<C: Component> window::Handler for Listener<C> {
    fn message(&self, _: HWND, message: u32, wparam: usize, _: isize) -> Option<isize> {
        match message as i32 {
            WM_CLOSE => return Some(0),
            WM_SETTINGCHANGE | WM_SYSCOLORCHANGE => self.settings.set(true),
            WM_ENDSESSION if wparam != 0 => end_session(self.shell.get()?.upgrade()?.as_ref()),
            _ => {}
        }
        None
    }
}

// Windows may terminate the process on return. Deliver the close requests and drop the root
// now, but never reenter an update or queue the work behind a nested loop.
fn end_session<C: Component>(shell: &Shell<C, Win32>) {
    if let Ok(mut driver) = shell.driver.try_borrow_mut() {
        let Driver { ui, platform, .. } = &mut *driver;
        drop(ui.end_session(|id| platform.placement(id)));
    }
}

/// One turn of the frame loop, with whether the deadline timer fired. Wakes are rearmed before
/// the frame runs the tasks, so a wake raised while they run posts again.
fn turn<C: Component>(shell: &Rc<Shell<C, Win32>>, fired: bool) -> Next {
    {
        let mut driver = shell.driver.borrow_mut();
        if fired {
            driver.platform.timer.fired();
        }
        // Acquire readiness published by a callback that coalesced its wake with another.
        driver.platform.wake.posted.swap(false, Ordering::AcqRel);
    }
    let next = shell.frame();
    if next == Next::Wait {
        return shell.driver.borrow().platform.wake.before_wait();
    }
    next
}

/// A turn from the timer a system modal loop dispatches, checking the deadline timer that the
/// frame loop would wait on. The application exiting ends the modal loop and then the frame loop.
fn modal_turn<C: Component>(shell: &Rc<Shell<C, Win32>>) {
    let timer = shell.driver.borrow().platform.timer.handle;
    let fired = unsafe { WaitForSingleObject(timer, 0) } == WAIT_OBJECT_0.0 as u32;
    if turn(shell, fired) == Next::Exit {
        unsafe { PostQuitMessage(0) };
    }
}

/// The Win32 platform: native windows, their graphics, the IME, and UI Automation.
struct Win32 {
    wake: Arc<WakeWindow>,
    timer: DeadlineTimer,
    /// The windows created for the declared windows, until the view stops declaring them.
    natives: Vec<Native>,
    calls: Vec<Call>,
}

/// A native window presenting a declared window.
struct Native {
    id: WindowId,
    shared: Rc<WindowShared>,
    graphics: Option<Graphics>,
    text_input: Option<TextInput>,
    /// The cursor last set over the client area, or `None` once the pointer is elsewhere.
    cursor: Option<Cursor>,
    /// The title last given to the window.
    title: String,
    /// Whether the title bar is dark, and its color, once set.
    theme: Option<(bool, Option<Rgba>)>,
    /// The file dialog the window owns while one is open.
    dialog: Option<files::Shown>,
}

/// What a window procedure reads when a message is received, shared with the window's `Native`.
struct WindowShared {
    /// Before first show the window needs its full client area for the initial frame.
    visible: Cell<Option<bool>>,
    /// Cleared synchronously on destruction, even while the driver is borrowed.
    hwnd: Cell<Option<NonNull<HWND__>>>,
    /// The focused editor's private input context, detached before destruction.
    ime: Cell<HIMC>,
    /// Disconnect in WM_DESTROY, without waiting for the driver.
    access: RefCell<uia::Access>,
    /// The style last applied to the window.
    style: Cell<WindowStyle>,
    /// The window's DPI, which converts pointer positions and sizes to DIPs.
    dpi: Cell<u32>,
    icons: RefCell<Option<window::Icons>>,
    clicks: Cell<Clicks>,
    /// The first half of a surrogate pair delivered by `WM_CHAR`.
    high_surrogate: Cell<Option<u16>>,
}

struct Graphics {
    wait: FrameWait,
    device: GpuDevice,
    chain: SwapChain,
    images: Images,
    /// The DPI the swap chain draws at.
    dpi: f32,
}

impl Graphics {
    fn new(
        device: GpuDevice,
        wake: Arc<WakeWindow>,
        native: &Native,
        hwnd: HWND,
        width: u32,
        height: u32,
    ) -> Result<Self> {
        // Only a title bar with content needs transparency for the system buttons.
        let alpha = if native.shared.style.get().title_bar {
            AlphaMode::Premultiplied
        } else {
            AlphaMode::Ignore
        };
        // SAFETY: the window is live here. If paint destroys it, we end the drawing
        // session without presenting and retire the chain with Native.
        let (chain, handle) = unsafe {
            device.create_waitable_composition_swap_chain_for_hwnd(
                hwnd.cast(),
                width,
                height,
                alpha,
            )?
        };
        Ok(Self {
            wait: FrameWait::new(handle, wake),
            device,
            chain,
            images: Images::default(),
            dpi: 0.0,
        })
    }
}

// Poll first: an idle window normally has a frame available, so it need not schedule a callback.
struct FrameWait {
    wait: Wait,
    ready: Arc<AtomicBool>,
    state: WaitState,
}

enum WaitState {
    Idle,
    Armed,
    Acquired,
}

impl FrameWait {
    fn new(handle: OwnedHandle, wake: Arc<WakeWindow>) -> Self {
        let ready = Arc::new(AtomicBool::new(false));
        let signal = ready.clone();
        // SAFETY: DXGI returns an owned waitable handle. Only the wait closes it.
        let wait = unsafe {
            Wait::from_raw_handle(handle.into_raw_handle(), move || {
                signal.store(true, Ordering::Release);
                wake.wake_by_ref();
            })
        };
        Self {
            wait,
            ready,
            state: WaitState::Idle,
        }
    }

    fn acquire(&mut self) -> bool {
        match self.state {
            WaitState::Acquired => return true,
            WaitState::Armed if !self.ready.swap(false, Ordering::AcqRel) => return false,
            WaitState::Idle if !self.wait.try_wait() => {
                self.state = WaitState::Armed;
                self.wait.arm();
                return false;
            }
            _ => {}
        }
        // DXGI signals once per presentation, not once per attempt to draw.
        self.state = WaitState::Acquired;
        true
    }

    fn submitted(&mut self) {
        self.state = WaitState::Idle;
    }
}

/// Native calls that can send messages, made with the driver free.
enum Call {
    Create(
        WindowId,
        Option<WindowId>,
        String,
        WindowStyle,
        Option<WINDOWPLACEMENT>,
    ),
    Close(Box<Native>),
    Window(WindowId, WindowCall),
}

/// Resolve the handle and style when the call runs. An earlier call can destroy
/// the window or change its style in a nested resize.
enum WindowCall {
    Place(WINDOWPLACEMENT),
    Size(Vector2),
    Show(bool),
    Title(Vec<u16>),
    Frame,
    Style,
    FrameChanged,
    Topmost,
    Limits,
    Theme(bool, Option<Rgba>),
    Restore,
    Activate,
    Capture(bool),
    TrackLeave,
    CancelComposition,
    AssociateIme(bool),
    PositionIme(Rect, f32),
    /// UI Automation can call back into the providers while raising events.
    Raise(uia::Pending),
}

impl Win32 {
    fn lost(&mut self) -> Drawn {
        for native in &mut self.natives {
            native.graphics = None;
        }
        Drawn::Lost
    }

    fn native(&self, id: WindowId) -> Option<(HWND, &Native)> {
        let native = self.natives.iter().find(|native| native.id == id)?;
        Some((native.shared.hwnd.get()?.as_ptr(), native))
    }

    fn native_mut(&mut self, id: WindowId) -> Option<(HWND, &mut Native)> {
        let native = self.natives.iter_mut().find(|native| native.id == id)?;
        Some((native.shared.hwnd.get()?.as_ptr(), native))
    }

    fn call(&mut self, id: WindowId, call: WindowCall) {
        self.calls.push(Call::Window(id, call));
    }
}

impl Platform for Win32 {
    type Call = Call;

    fn perform<C: Component>(shell: &Rc<Shell<C, Self>>, call: Call) {
        let (id, hwnd, shared, call) = match call {
            Call::Create(id, owner, title, style, initial) => {
                return create(shell, id, owner, title, style, initial).unwrap();
            }
            Call::Close(native) => return close(*native),
            Call::Window(id, call) => {
                let driver = shell.driver.borrow();
                let Some((hwnd, native)) = driver.platform.native(id) else {
                    return;
                };
                (id, hwnd, Rc::clone(&native.shared), call)
            }
        };
        let style = shared.style.get();
        match call {
            WindowCall::Place(placement) => unsafe {
                SetWindowPlacement(hwnd, &placement).ok().unwrap();
            },
            WindowCall::Size(size) => size_client(hwnd, size).unwrap(),
            WindowCall::Show(maximized) => {
                shared.set_icons(hwnd, shared.dpi.get());
                if shared.hwnd.get().is_none() {
                    return;
                }
                let show = if maximized {
                    SW_SHOWMAXIMIZED
                } else {
                    SW_SHOWNORMAL
                };
                // ShowWindow can synchronously hide or resize the window before it returns.
                shared.visible.set(Some(true));
                unsafe { _ = ShowWindow(hwnd, show) };
                // Startup settings can suppress the first show without a visibility change.
                if shared.visibility_changed() {
                    shell.deliver(id, Input::Visibility);
                }
            }
            WindowCall::Title(title) => unsafe {
                SetWindowTextW(hwnd, PCWSTR(title.as_ptr())).ok().unwrap();
            },
            WindowCall::Frame => unsafe { extend_frame(hwnd, style.title_bar) },
            WindowCall::Style => unsafe {
                let (styles, _) = window_styles(style);
                let kept =
                    GetWindowLongPtrW(hwnd, GWL_STYLE) as u32 & !(WS_OVERLAPPEDWINDOW as u32);
                SetWindowLongPtrW(hwnd, GWL_STYLE, (kept | styles) as _);
            },
            WindowCall::FrameChanged => unsafe { frame_changed(hwnd) },
            WindowCall::Topmost => unsafe {
                let after = if style.always_on_top {
                    HWND_TOPMOST
                } else {
                    HWND_NOTOPMOST
                };
                let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
                SetWindowPos(hwnd, after, 0, 0, 0, 0, flags as u32)
                    .ok()
                    .unwrap();
            },
            WindowCall::Limits => apply_limits(hwnd),
            WindowCall::Theme(dark, caption) => set_theme(hwnd, dark, caption),
            WindowCall::Restore => unsafe {
                if IsIconic(hwnd).as_bool() {
                    _ = ShowWindow(hwnd, SW_RESTORE);
                }
            },
            WindowCall::Activate => unsafe {
                if !shared.hidden() {
                    _ = SetForegroundWindow(hwnd);
                }
            },
            WindowCall::Capture(capture) => unsafe {
                if capture {
                    _ = SetCapture(hwnd);
                } else if GetCapture() == hwnd {
                    _ = ReleaseCapture();
                }
            },
            WindowCall::TrackLeave => unsafe {
                let mut track = TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE as u32,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                TrackMouseEvent(&mut track).ok().unwrap();
            },
            WindowCall::CancelComposition => unsafe {
                let context = ImmGetContext(hwnd);
                if !context.is_null() {
                    _ = ImmNotifyIME(context, NI_COMPOSITIONSTR as u32, CPS_CANCEL as u32, 0);
                    _ = ImmReleaseContext(hwnd, context);
                }
            },
            WindowCall::AssociateIme(enable) => {
                shared.associate_ime(hwnd, enable);
                // Detaching the previous context can itself send composition messages.
                shell.discard_composition(id);
            }
            WindowCall::PositionIme(caret, scale) => position_ime(hwnd, caret, scale),
            WindowCall::Raise(pending) => pending.raise(),
        }
    }

    fn take_calls(&mut self) -> Vec<Call> {
        std::mem::take(&mut self.calls)
    }

    fn now(&self) -> Instant {
        Instant::now()
    }

    fn set_deadline(&mut self, deadline: Option<Instant>) {
        self.timer.set(deadline);
    }

    fn appearance(&self) -> (bool, Option<theme::SystemColors>) {
        (system_dark(), high_contrast())
    }

    fn motion(&self) -> (Option<Duration>, Option<Duration>, bool) {
        (caret_blink(), caret_timeout(), client_animation())
    }

    fn create(&mut self, id: WindowId, spec: WindowSpec) {
        let restore = spec.placement.map(|p| WINDOWPLACEMENT {
            length: size_of::<WINDOWPLACEMENT>() as u32,
            showCmd: SW_HIDE as u32,
            rcNormalPosition: RECT {
                left: p.x,
                top: p.y,
                right: p.x.saturating_add(p.width),
                bottom: p.y.saturating_add(p.height),
            },
            ..Default::default()
        });
        let maximized = spec.placement.is_some_and(|p| p.maximized);
        self.calls.push(Call::Create(
            id,
            spec.owner,
            spec.title,
            spec.style,
            restore.filter(|_| maximized),
        ));
        // The IME is enabled only while a text field has focus.
        self.call(id, WindowCall::AssociateIme(false));
        if spec.style.title_bar {
            self.call(id, WindowCall::Frame);
        }
        if let Some(restore) = restore {
            // Maximizing during creation replaces the restore bounds. A normal window can
            // move to another DPI on placement, so apply its saved pixel size again there.
            if !maximized {
                self.call(id, WindowCall::Place(restore));
            }
            self.call(id, WindowCall::Place(restore));
        } else {
            self.call(id, WindowCall::Size(spec.size));
        }
    }

    fn refresh(&mut self, id: WindowId) -> (Vector2, f32) {
        let (hwnd, native) = self.native(id).unwrap();
        // The placement can move the window to a monitor with another DPI.
        let dpi = unsafe { GetDpiForWindow(hwnd) };
        native.shared.dpi.set(dpi);
        let (width, height) = if native.shared.hidden() {
            (0, 0)
        } else {
            client_size(hwnd)
        };
        (Vector2::new(width as f32, height as f32), dpi as f32 / 96.0)
    }

    fn show(&mut self, id: WindowId, maximized: bool) {
        self.call(id, WindowCall::Show(maximized));
    }

    fn live(&self, id: WindowId) -> bool {
        self.native(id).is_some()
    }

    fn destroy(&mut self, id: WindowId) {
        if let Some(index) = self.natives.iter().position(|native| native.id == id) {
            self.calls
                .push(Call::Close(Box::new(self.natives.remove(index))));
        }
    }

    fn set_title(&mut self, id: WindowId, title: &str) {
        let Some((_, native)) = self.native_mut(id) else {
            return;
        };
        if native.title == title {
            return;
        }
        native.title = title.to_string();
        // Sends `WM_SETTEXT`.
        let title = title.encode_utf16().chain(Some(0)).collect();
        self.call(id, WindowCall::Title(title));
    }

    fn set_style(&mut self, id: WindowId, style: WindowStyle) -> bool {
        let Some((_, native)) = self.native_mut(id) else {
            return false;
        };
        let old = native.shared.style.replace(style);
        // Each frame change can send WM_SIZE and destroy the window before the next call.
        if old.title_bar != style.title_bar {
            // The next frame's surface has the transparency the title bar needs.
            native.graphics = None;
            self.call(id, WindowCall::Frame);
        }
        if window_styles(old).0 != window_styles(style).0 {
            self.call(id, WindowCall::Style);
            self.call(id, WindowCall::FrameChanged);
        }
        if old.always_on_top != style.always_on_top {
            self.call(id, WindowCall::Topmost);
        }
        if old.min != style.min || old.max != style.max || old.title_bar != style.title_bar {
            self.call(id, WindowCall::Limits);
        }
        old != style
    }

    fn set_theme(&mut self, id: WindowId, dark: bool, caption: Option<Rgba>) {
        let Some((_, native)) = self.native_mut(id) else {
            return;
        };
        if native.theme.replace((dark, caption)) != Some((dark, caption)) {
            self.call(id, WindowCall::Theme(dark, caption));
        }
    }

    fn caption(&self, id: WindowId) -> Caption {
        self.native(id)
            .map_or_else(Caption::default, |(hwnd, native)| {
                let buttons = caption_buttons(hwnd);
                let scale = native.shared.dpi.get() as f32 / 96.0;
                let hidden = if unsafe { IsZoomed(hwnd) }.as_bool() {
                    unsafe { frame_border(hwnd) }
                } else {
                    0
                };
                Caption {
                    top: hidden as f32 / scale,
                    bottom: buttons.bottom as f32 / scale,
                    width: (buttons.right - buttons.left) as f32 / scale,
                }
            })
    }

    fn activate(&mut self, id: WindowId, owner: Option<WindowId>) {
        if let Some(owner) = owner {
            self.call(owner, WindowCall::Restore);
        }
        self.call(id, WindowCall::Restore);
        self.call(id, WindowCall::Activate);
    }

    fn active(&self) -> Option<WindowId> {
        let active = NonNull::new(unsafe { GetActiveWindow() })?;
        let native = self
            .natives
            .iter()
            .find(|native| native.shared.hwnd.get() == Some(active))?;
        Some(native.id)
    }

    fn capture(&mut self, id: WindowId, capture: Option<bool>, track_leave: bool) {
        if let Some(capture) = capture {
            self.call(id, WindowCall::Capture(capture));
        }
        if track_leave {
            self.call(id, WindowCall::TrackLeave);
        }
    }

    fn text_input(&mut self, id: WindowId, input: Option<TextInput>, cancel: bool) {
        let Some((_, native)) = self.native_mut(id) else {
            return;
        };
        let previous = std::mem::replace(&mut native.text_input, input);
        let changed = previous.map(|i| i.editor) != input.map(|i| i.editor);
        if cancel || previous.is_some() && changed {
            self.call(id, WindowCall::CancelComposition);
        }
        if changed {
            self.call(id, WindowCall::AssociateIme(input.is_some()));
        }
        if previous != input
            && let Some(TextInput { caret, scale, .. }) = input
        {
            self.call(id, WindowCall::PositionIme(caret, scale));
        }
    }

    fn cursor(&mut self, id: WindowId, cursor: Option<Cursor>) {
        // `WM_SETCURSOR` arrives before the pointer move it belongs to and not at all during
        // capture, so input and frames set the cursor too.
        if let Some(cursor) = cursor
            && let Some((_, native)) = self.native_mut(id)
            && native.cursor != Some(cursor)
        {
            set_cursor(cursor);
            native.cursor = Some(cursor);
        }
    }

    fn placement(&self, id: WindowId) -> Option<Placement> {
        self.native(id).map(|(hwnd, _)| placement(hwnd))
    }

    fn dialog_open(&mut self, owner: WindowId) -> bool {
        let Some((_, native)) = self.native_mut(owner) else {
            return false;
        };
        if native.dialog.as_ref().is_some_and(files::Shown::finished) {
            native.dialog = None;
        }
        native.dialog.is_some()
    }

    fn show_dialog(&mut self, owner: WindowId, request: FileRequest) {
        // Wakes the frame loop to show a request waiting for this window.
        let wake = Arc::clone(&self.wake);
        let Some((hwnd, native)) = self.native_mut(owner) else {
            return;
        };
        native.dialog = Some(files::show(request, hwnd, move || {
            wake.wake_by_ref();
        }));
    }

    fn has_surface(&self, id: WindowId) -> bool {
        self.native(id)
            .is_some_and(|(_, native)| native.graphics.is_some())
    }

    fn draw(
        &mut self,
        id: WindowId,
        size: Vector2,
        scale: f32,
        create: bool,
        paint: &mut dyn FnMut(&Surface, bool) -> Damage,
    ) -> Drawn {
        let Some(index) = self.natives.iter().position(|n| n.id == id) else {
            return Drawn::Skipped;
        };
        let native = &self.natives[index];
        // A resize queued before the hide can still have a nonzero size.
        if native.shared.hidden() {
            return Drawn::Skipped;
        }
        let Some(hwnd) = native.shared.hwnd.get() else {
            return Drawn::Skipped;
        };
        let hwnd = hwnd.as_ptr();
        let width = (size.x * scale).round() as u32;
        let height = (size.y * scale).round() as u32;
        let dpi = (scale * 96.0).round();
        if native.graphics.is_none() {
            if !create {
                return Drawn::Skipped;
            }
            let device = match self.natives.iter().find_map(|n| n.graphics.as_ref()) {
                Some(other) => Ok(other.device.clone()),
                None => GpuDevice::new(),
            };
            match device.and_then(|device| {
                Graphics::new(device, self.wake.clone(), native, hwnd, width, height)
            }) {
                Ok(graphics) => self.natives[index].graphics = Some(graphics),
                Err(error) if is_device_lost(error.code()) => return self.lost(),
                Err(error) => panic!("{error:?}"),
            }
        }

        let native = &mut self.natives[index];
        let graphics = native.graphics.as_mut().unwrap();
        if !graphics.wait.acquire() {
            return Drawn::Pending;
        }
        let retained = graphics.dpi == dpi
            && graphics.chain.width() == width
            && graphics.chain.height() == height;
        if graphics.dpi != dpi {
            graphics.chain.set_dpi(dpi, dpi);
            graphics.dpi = dpi;
        }
        let Graphics {
            device,
            chain,
            images,
            ..
        } = graphics;
        let resized = chain.width() != width || chain.height() != height;
        let result = if resized {
            chain.resize(width, height)
        } else {
            Ok(())
        };

        let result = result.and_then(|()| {
            let session = chain.begin_draw()?;
            if resized {
                // The full draw covers pending damage. Validate before calling application
                // code so any new invalidation still requests a paint. Device loss dirties
                // the frame independently of WM_PAINT.
                unsafe { ValidateRect(hwnd, core::ptr::null()).ok()? };
            }
            let mut damage = None;
            let painted = Direct2D::draw(&session, device, images, |surface| {
                damage = paint(surface, retained);
            });
            drop(session);
            // Device loss reported by the window's end of drawing takes precedence over a paint
            // error, which may be a symptom of it, as with `RenderTarget::draw`.
            if chain.is_device_lost() {
                return Ok(Drawn::Lost);
            }
            painted?;
            if native.shared.hwnd.get().is_none() {
                chain.end_draw_result()?;
                return Ok(Drawn::Skipped);
            }
            if damage.as_ref().is_some_and(Vec::is_empty) {
                chain.end_draw_result()?;
                return Ok(Drawn::Retained);
            }
            let presented = match damage {
                Some(rects) => chain.present_rects_pixels(&rects),
                None => chain.present(),
            }?;
            Ok(if presented {
                graphics.wait.submitted();
                Drawn::Presented
            } else {
                Drawn::Lost
            })
        });

        // Drawing errors, including the application's canvas errors, are failures that should not
        // happen, unlike device loss, which recreates the graphics on the next frame.
        match result {
            Err(error) if !is_device_lost(error.code()) => panic!("{error:?}"),
            Ok(Drawn::Lost) | Err(_) => self.lost(),
            Ok(drawn) => drawn,
        }
    }

    fn publish(
        &mut self,
        id: WindowId,
        submitted: Option<(Arc<AccessTree>, Vec<AccessEvent>)>,
        scale: f32,
    ) {
        if let Some((_, native)) = self.native(id) {
            native
                .shared
                .access
                .borrow_mut()
                .publish(submitted, (scale * 96.0).round() as u32);
        }
    }

    fn raise(&mut self, id: WindowId) {
        let Some((_, native)) = self.native(id) else {
            return;
        };
        let pending = native.shared.access.borrow_mut().pending();
        if !pending.is_empty() {
            self.call(id, WindowCall::Raise(pending));
        }
    }

    fn action(&mut self, id: WindowId) -> Option<(NodeId, Action)> {
        let (_, native) = self.native(id)?;
        native.shared.access.borrow().action()
    }
}

/// Creates a hidden window. Frame and placement calls follow once it is tracked.
fn create<C: Component>(
    shell: &Rc<Shell<C, Win32>>,
    id: WindowId,
    owner: Option<WindowId>,
    title: String,
    style: WindowStyle,
    initial: Option<WINDOWPLACEMENT>,
) -> Result<()> {
    let shared = Rc::new(WindowShared {
        visible: Cell::new(None),
        hwnd: Cell::new(None),
        ime: Cell::new(core::ptr::null_mut()),
        access: RefCell::default(),
        style: Cell::new(style),
        dpi: Cell::new(96),
        icons: RefCell::default(),
        clicks: Cell::default(),
        high_surrogate: Cell::new(None),
    });
    let (mut styles, ex_styles) = window_styles(style);
    if initial.is_some() {
        styles |= WS_MAXIMIZE as u32;
    }
    let port = Rc::new(Port {
        shell: Rc::clone(shell),
        id,
        initial_placement: Cell::new(initial),
        handling: Cell::new(false),
        shared: Rc::clone(&shared),
    });
    let owner = if let Some(owner) = owner {
        let driver = shell.driver.borrow();
        let Some((hwnd, _)) = driver.platform.native(owner) else {
            // External destruction has already queued exit.
            return Ok(());
        };
        hwnd
    } else {
        core::ptr::null_mut()
    };
    let hwnd = window::create(&title, styles, ex_styles, owner, port)?;
    let dpi = unsafe { GetDpiForWindow(hwnd.as_ptr()) };
    shared.dpi.set(dpi);
    shared.hwnd.set(Some(hwnd));
    shell.driver.borrow_mut().platform.natives.push(Native {
        id,
        shared,
        graphics: None,
        text_input: None,
        cursor: None,
        title,
        theme: None,
        dialog: None,
    });
    Ok(())
}

/// Sizing sends `WM_GETMINMAXINFO`, which keeps the window within the declared limits.
fn size_client(hwnd: HWND, size: Vector2) -> Result<()> {
    unsafe {
        let dpi = GetDpiForWindow(hwnd);
        let mut outer = RECT::default();
        let mut inner = RECT::default();
        GetWindowRect(hwnd, &mut outer).ok()?;
        GetClientRect(hwnd, &mut inner).ok()?;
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
    Ok(())
}

/// Releases the window's resources whether the host or other code destroys it.
fn close(native: Native) {
    // Closes the dialog the window owns. Destroying the window would leave it open, unowned.
    if let Some(dialog) = native.dialog {
        dialog.cancel();
    }
    drop(native.graphics);
    if let Some(hwnd) = native.shared.hwnd.take() {
        unsafe { DestroyWindow(hwnd.as_ptr()).ok().unwrap() };
    }
}

impl WindowShared {
    fn hidden(&self) -> bool {
        self.visible.get() == Some(false)
    }

    fn visibility_changed(&self) -> bool {
        let (Some(hwnd), Some(visible)) = (self.hwnd.get(), self.visible.get()) else {
            return false;
        };
        let current = unsafe { IsWindowVisible(hwnd.as_ptr()) }.as_bool();
        self.visible.set(Some(current));
        current != visible
    }

    fn set_icons(&self, hwnd: HWND, dpi: u32) {
        if let Some(icons) = window::Icons::load(dpi) {
            for (kind, icon) in [(ICON_BIG, icons.large), (ICON_SMALL, icons.small)] {
                if self.hwnd.get().is_none() {
                    return;
                }
                unsafe { SendMessageW(hwnd, WM_SETICON as u32, kind as usize, icon as isize) };
            }
            self.icons.replace(Some(icons));
        }
    }

    fn associate_ime(&self, hwnd: HWND, enable: bool) {
        // A partial commit can start the next clause after cancellation. Give each
        // editor its own context so that clause cannot follow focus to another editor.
        unsafe {
            let context = if enable {
                ImmCreateContext()
            } else {
                core::ptr::null_mut()
            };
            let previous = self.ime.replace(context);
            // Without IME support there is no context. Never fall back to the shared one.
            let associated = ImmAssociateContextEx(hwnd, context, 0);
            if !context.is_null() || !previous.is_null() {
                associated.ok().unwrap();
            }
            if !previous.is_null() {
                ImmDestroyContext(previous).ok().unwrap();
            }
        }
    }
}

/// Routes a window's messages to the driver with the window's id.
struct Port<C: Component> {
    shell: Rc<Shell<C, Win32>>,
    id: WindowId,
    initial_placement: Cell<Option<WINDOWPLACEMENT>>,
    /// The window is handling a message while the driver is not busy.
    handling: Cell<bool>,
    shared: Rc<WindowShared>,
}

impl<C: Component> window::Handler for Port<C> {
    fn message(&self, hwnd: HWND, message: u32, wparam: usize, lparam: isize) -> Option<isize> {
        // Destruction is not ordinary input. Reentry can end the lifetime of a window
        // while an update or a native call is still using the driver.
        if message == WM_DESTROY as u32 {
            let external = self.shared.hwnd.take().is_some();
            if !self.shared.ime.get().is_null() {
                self.shared.associate_ime(hwnd, false);
            }
            let closed = self.shared.access.borrow_mut().close();
            closed.release(hwnd);
            if external {
                self.shell.destroyed(self.id);
            }
            return None;
        }
        // A window hidden by its owner keeps its client size. Observe the completed
        // change even during another message, and leave WM_SIZE to DefWindowProc.
        if message == WM_WINDOWPOSCHANGED as u32 && self.shared.visibility_changed() {
            self.shell.deliver(self.id, Input::Visibility);
            return None;
        }
        // Place the window in WM_CREATE so WS_MAXIMIZE uses the saved monitor. After
        // creation, SetWindowPlacement changes the restore bounds but not the maximized frame.
        if message == WM_CREATE as u32
            && let Some(placement) = self.initial_placement.take()
            && !unsafe { SetWindowPlacement(hwnd, &placement) }.as_bool()
        {
            return Some(-1);
        }
        if message == WM_GETMINMAXINFO as u32 {
            // Answered from the style alone, since sizing the window while the driver is busy or
            // handling another message, such as `WM_DPICHANGED`, must keep to the limits too.
            let info = unsafe { &mut *(lparam as *mut MINMAXINFO) };
            limit_tracking(hwnd, self.shared.style.get(), info);
            return Some(0);
        }
        if self.shared.style.get().title_bar
            && let Some(result) = self.frame_message(hwnd, message, wparam, lparam)
        {
            return Some(result);
        }
        // The system's move and size loop (a title bar drag) and menu loop (the system menu)
        // dispatch messages until they end without returning to the frame loop, so a timer runs
        // its turns meanwhile, as WinUI's dispatcher keeps running in them. The turns run outside
        // `handling`, so the messages they cause are input, as in the frame loop.
        match message as i32 {
            WM_ENTERSIZEMOVE | WM_ENTERMENULOOP => {
                let set = unsafe { SetTimer(hwnd, MODAL_TIMER, USER_TIMER_MINIMUM as u32, None) };
                assert_ne!(set, 0, "{}", Error::from_thread());
                return None;
            }
            WM_EXITSIZEMOVE | WM_EXITMENULOOP => {
                unsafe { KillTimer(hwnd, MODAL_TIMER).ok().unwrap() };
                return None;
            }
            WM_TIMER if wparam == MODAL_TIMER => {
                if self.shell.can_process() && !self.handling.get() {
                    modal_turn(&self.shell);
                }
                return Some(0);
            }
            _ => {}
        }
        if self.shell.busy() {
            // A nested modal loop in application code: the input waits for the driver.
            return self.receive(message, wparam, lparam);
        }
        if self.handling.get() {
            // Messages the host causes, such as `WM_SIZE` from `SetWindowPos`, get default
            // processing rather than reentering the handler that caused them.
            return None;
        }
        self.handling.set(true);
        let result = self.receive(message, wparam, lparam);
        self.handling.set(false);
        result
    }
}

impl<C: Component> Port<C> {
    /// Handles the messages that make the client area cover the title bar. They have an answer
    /// even while the driver is busy or handling the message that caused them.
    fn frame_message(
        &self,
        hwnd: HWND,
        message: u32,
        wparam: usize,
        lparam: isize,
    ) -> Option<isize> {
        // The system's buttons, including Snap Layouts.
        let mut result = 0;
        if unsafe { DwmDefWindowProc(hwnd, message, wparam, lparam, &mut result) }.as_bool() {
            return Some(result);
        }
        match message as i32 {
            WM_NCCALCSIZE => unsafe {
                // With or without a `NCCALCSIZE_PARAMS`, the window's rectangle is first. Default
                // processing keeps the borders at the sides, which resize the window. The system
                // handles its buttons only while the client area starts at the window's top, so a
                // maximized window's extends above the monitor by the border.
                let rect = lparam as *mut RECT;
                let top = (*rect).top;
                let result = DefWindowProcW(hwnd, message, wparam, lparam);
                (*rect).top = top;
                Some(result)
            },
            WM_NCHITTEST => {
                let result = unsafe { DefWindowProcW(hwnd, message, wparam, lparam) };
                if result != HTCLIENT as isize {
                    return Some(result);
                }
                let mut point = lparam_point(lparam);
                unsafe { ScreenToClient(hwnd, &mut point).ok().unwrap() };
                let hit = if self.shared.style.get().resizable
                    && point.y < unsafe { frame_border(hwnd) }
                    && !unsafe { IsZoomed(hwnd) }.as_bool()
                {
                    HTTOP
                } else if (self.shell.driver.try_borrow())
                    .is_ok_and(|driver| driver.ui.drags_window(self.id, self.dips(point)))
                {
                    HTCAPTION
                } else {
                    HTCLIENT
                };
                Some(hit as isize)
            }
            // Default processing opens the system menu only over a title bar of its own.
            WM_NCRBUTTONUP if wparam == HTCAPTION as usize => {
                system_menu(hwnd, lparam_point(lparam));
                Some(0)
            }
            _ => None,
        }
    }

    /// The scale of the window's DPI.
    fn scale(&self) -> f32 {
        self.shared.dpi.get() as f32 / 96.0
    }

    /// Converts a position in client pixels to DIPs.
    fn dips(&self, point: POINT) -> Vector2 {
        let scale = self.scale();
        Vector2::new(point.x as f32 / scale, point.y as f32 / scale)
    }

    /// Handles what a message needs now and delivers its input to the driver. Everything the
    /// message reports that can change before the driver applies it, such as the key state, the
    /// message time, and the IME's strings, is read now. While the driver is busy, messages that
    /// need it to answer get default processing.
    fn receive(&self, message: u32, wparam: usize, lparam: isize) -> Option<isize> {
        let hwnd = self.shared.hwnd.get()?.as_ptr();
        let shell = &self.shell;
        let id = self.id;
        let busy = shell.busy();

        let (result, input) = match message as i32 {
            WM_SIZE if !self.shared.hidden() => {
                let width = (lparam & 0xffff) as f32;
                let height = ((lparam >> 16) & 0xffff) as f32;
                let scale = self.scale();
                let size = Vector2::new(width / scale, height / scale);
                (Some(0), Input::Resize { size, scale })
            }
            WM_DPICHANGED => {
                let dpi = (wparam & 0xffff) as u32;
                self.shared.dpi.set(dpi);
                let suggested = unsafe { *(lparam as *const RECT) };
                unsafe {
                    if self.shared.style.get().title_bar {
                        extend_frame(hwnd, true);
                    }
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
                let installed = self.shared.icons.borrow().as_ref().map(|icons| icons.dpi);
                if installed.is_some_and(|previous| previous != dpi) {
                    self.shared.set_icons(hwnd, dpi);
                }
                (Some(0), Input::Rescale(dpi as f32 / 96.0))
            }
            // Default processing validates the window; the input draws it again.
            WM_PAINT => (None, Input::Paint),
            WM_ERASEBKGND => return Some(1),
            // The area names differ across Windows versions ("ImmersiveColorSet" on current
            // builds) and blink rate changes have none, so the settings are read for any change.
            WM_SETTINGCHANGE => (None, Input::Settings),
            WM_SYSCOLORCHANGE => (None, Input::Colors),
            WM_SETCURSOR if !busy => {
                let mut driver = shell.driver.borrow_mut();
                let Driver { ui, platform, .. } = &mut *driver;
                let (_, native) = platform.native_mut(id)?;
                if (lparam & 0xffff) as i16 as i32 != HTCLIENT {
                    // The default procedure sets the cursor for the frame and borders.
                    native.cursor = None;
                    return None;
                }
                let cursor = ui.cursor(id).unwrap_or(Cursor::Arrow);
                set_cursor(cursor);
                native.cursor = Some(cursor);
                return Some(1);
            }
            WM_MOUSEMOVE => {
                let point = self.dips(lparam_point(lparam));
                (Some(0), Input::Event(Event::PointerMove(point)))
            }
            WM_MOUSEWHEEL | WM_MOUSEHWHEEL => {
                let mut point = lparam_point(lparam);
                unsafe { ScreenToClient(hwnd, &mut point).ok().unwrap() };
                let ctrl = wparam & MK_CONTROL as usize != 0;
                let (amount, notches, axis) = if message == WM_MOUSEHWHEEL as u32 {
                    let (amount, notches) = tilt(wheel(wparam, SPI_GETWHEELSCROLLCHARS as u32));
                    (amount, notches, Axis::Horizontal)
                } else {
                    // Shift turns rotation into horizontal scrolling.
                    let axis = if wparam & MK_SHIFT as usize != 0 {
                        Axis::Horizontal
                    } else {
                        Axis::Vertical
                    };
                    let (amount, notches) = wheel(wparam, SPI_GETWHEELSCROLLLINES as u32);
                    (amount, notches, axis)
                };
                let event = Event::Wheel {
                    point: self.dips(point),
                    amount,
                    notches,
                    axis,
                    ctrl,
                };
                (Some(0), Input::Event(event))
            }
            WM_MOUSELEAVE => (Some(0), Input::Event(Event::PointerLeave)),
            WM_LBUTTONDOWN => {
                let point = lparam_point(lparam);
                let mut clicks = self.shared.clicks.get();
                let count = unsafe {
                    clicks.press(
                        GetMessageTime() as u32,
                        (point.x, point.y),
                        GetDoubleClickTime(),
                        (
                            GetSystemMetrics(SM_CXDOUBLECLK),
                            GetSystemMetrics(SM_CYDOUBLECLK),
                        ),
                    )
                };
                self.shared.clicks.set(clicks);
                // Metrics for 96 DPI are in DIPs.
                let drag_distance = unsafe {
                    Vector2::new(
                        GetSystemMetricsForDpi(SM_CXDRAG, 96) as f32,
                        GetSystemMetricsForDpi(SM_CYDRAG, 96) as f32,
                    )
                };
                let event = Event::PointerDown {
                    point: self.dips(point),
                    clicks: count,
                    shift: wparam & MK_SHIFT as usize != 0,
                    drag_distance,
                };
                (Some(0), Input::Event(event))
            }
            WM_LBUTTONUP => {
                let point = self.dips(lparam_point(lparam));
                (Some(0), Input::Event(Event::PointerUp(point)))
            }
            // A press on the frame, such as on the title bar, ends an Alt tap and access key mode.
            WM_NCLBUTTONDOWN | WM_NCRBUTTONDOWN | WM_NCMBUTTONDOWN => {
                (None, Input::Event(Event::FramePress))
            }
            // Default processing would send `WM_CONTEXTMENU` for Shift+F10, but it also arms
            // F10's release to enter the system menu, which then takes the keys meant for the
            // context menu.
            WM_SYSKEYDOWN if wparam == VK_F10 as usize && unsafe { GetKeyState(VK_SHIFT) } < 0 => {
                (Some(0), Input::Event(Event::ContextMenu(None)))
            }
            // Default processing sends this for a secondary click and the Menu key.
            // Requests over the frame, such as the title bar, keep their system menu.
            WM_CONTEXTMENU => {
                // A key request has no position: both coordinates are -1.
                let mut point = lparam_point(lparam);
                let point = if (point.x, point.y) == (-1, -1) {
                    None
                } else {
                    if unsafe { SendMessageW(hwnd, WM_NCHITTEST as u32, 0, lparam) }
                        != HTCLIENT as isize
                    {
                        return None;
                    }
                    unsafe { ScreenToClient(hwnd, &mut point).ok().unwrap() };
                    Some(self.dips(point))
                };
                (Some(0), Input::Event(Event::ContextMenu(point)))
            }
            WM_CAPTURECHANGED => {
                if lparam as HWND == hwnd {
                    return Some(0);
                }
                (Some(0), Input::Event(Event::PointerCancel))
            }
            WM_KEYDOWN => {
                let shift = unsafe { GetKeyState(VK_SHIFT) } < 0;
                // Ctrl+Alt and AltGr arrive here rather than as system keys.
                let ctrl = unsafe { GetKeyState(VK_CONTROL) } < 0;
                let alt = unsafe { GetKeyState(VK_MENU) } < 0;
                let key = virtual_key(wparam);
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
            // Default processing of a released Alt or F10 enters the system menu, which would
            // take the keys meant for access keys.
            WM_SYSKEYUP => {
                if wparam == VK_MENU as usize {
                    (Some(0), Input::Event(Event::Alt(false)))
                } else {
                    let key = virtual_key(wparam);
                    let result = (wparam == VK_F10 as usize).then_some(0);
                    (result, Input::Event(Event::KeyUp { key }))
                }
            }
            // Without a menu bar, default processing beeps for a character typed with Alt.
            // Alt+Space still opens the system menu.
            WM_SYSCHAR if wparam != ' ' as usize => return Some(0),
            WM_CHAR => {
                let unit = wparam as u16;
                let surrogate = &self.shared.high_surrogate;
                let ch = match unit {
                    0xd800..=0xdbff => {
                        surrogate.set(Some(unit));
                        None
                    }
                    0xdc00..=0xdfff => surrogate.take().and_then(|high| {
                        char::decode_utf16([high, unit])
                            .next()
                            .and_then(|ch| ch.ok())
                    }),
                    _ => {
                        surrogate.set(None);
                        char::from_u32(unit as u32)
                    }
                };
                // Control characters arrive for keys such as Backspace and Ctrl+letters, which
                // are handled as key presses.
                let Some(ch) = ch.filter(|ch| !ch.is_control()) else {
                    return Some(0);
                };
                (Some(0), Input::Event(Event::Char(ch)))
            }
            WM_IME_SETCONTEXT => {
                // The field draws the composition inline, so hide the IME's composition window.
                let lparam = lparam & !(ISC_SHOWUICOMPOSITIONWINDOW as isize);
                return Some(unsafe { DefWindowProcW(hwnd, message, wparam, lparam) });
            }
            WM_IME_STARTCOMPOSITION => (Some(0), Input::Ime),
            WM_IME_COMPOSITION => {
                shell.composition(id, composition(hwnd, lparam));
                return Some(0);
            }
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
            // Assistive technology that connects while the driver is busy gets the default
            // provider until it asks again; providers already connected answer from their own
            // snapshot.
            WM_GETOBJECT if !busy && uia::Access::is_request(lparam) => {
                let connection = {
                    let tree = shell.driver.borrow_mut().ui.access(id);
                    // Preparing the snapshot can run the application view.
                    if self.shared.hwnd.get().is_none() {
                        return Some(0);
                    }
                    let tree = tree?;
                    let dpi = self.shared.dpi.get();
                    self.shared.access.borrow_mut().connect(hwnd, dpi, || tree)
                };
                return Some(connection.answer(hwnd, wparam, lparam));
            }
            uia::WM_ACCESS => (Some(0), Input::Access),
            // Without a handler, closing any window ends the application. A window the view no
            // longer declares is about to be destroyed, so closing it does nothing.
            WM_CLOSE => (Some(0), Input::Close),
            WM_ENDSESSION if wparam != 0 => {
                end_session(shell);
                return Some(0);
            }
            _ => return None,
        };
        shell.deliver(id, input);
        result
    }
}

/// A maximized or minimized window fits the new limits when restored.
fn apply_limits(hwnd: HWND) {
    unsafe {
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

/// Positions the IME's windows at the caret.
fn position_ime(hwnd: HWND, caret: Rect, scale: f32) {
    unsafe {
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

/// Wakes the frame loop from any thread by posting to the hidden window, while it exists.
/// One wake is posted per turn: a fast producer would otherwise fill the queue, whose posted
/// messages are retrieved before input.
struct WakeWindow {
    hwnd: AtomicUsize,
    /// A wake was posted since the last turn began.
    posted: AtomicBool,
}

impl WakeWindow {
    fn before_wait(&self) -> Next {
        // A nested message loop during this turn may have dispatched WM_WAKE already.
        if self.posted.load(Ordering::Acquire) {
            Next::Frame
        } else {
            Next::Wait
        }
    }

    fn new(hwnd: HWND) -> Self {
        Self {
            hwnd: AtomicUsize::new(hwnd as usize),
            posted: AtomicBool::new(false),
        }
    }
}

impl Wake for WakeWindow {
    fn wake(self: Arc<Self>) {
        self.wake_by_ref();
    }

    fn wake_by_ref(self: &Arc<Self>) {
        let hwnd = self.hwnd.load(Ordering::Acquire);
        if hwnd != 0 && !self.posted.swap(true, Ordering::AcqRel) {
            // Failure means the window is being destroyed, which ends the tasks anyway.
            _ = unsafe { PostMessageW(hwnd as HWND, WM_WAKE as u32, 0, 0) };
        }
    }
}

/// Counts presses in quick succession at about the same place. Without `CS_DBLCLKS`, Windows
/// reports each press as `WM_LBUTTONDOWN`, so the host counts them as the system counts double
/// clicks, which also gives triple clicks.
#[derive(Default, Clone, Copy)]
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
        Cursor::Crosshair => IDC_CROSS,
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
        // VK_OEM_PLUS, VK_OEM_MINUS, VK_OEM_PERIOD and VK_OEM_2.
        0xbb => VirtualKey::Plus,
        0xbd => VirtualKey::Minus,
        0xbe => VirtualKey::Period,
        0xbf => VirtualKey::Slash,
        // VK_F1 through VK_F24.
        key @ 0x70..=0x87 => VirtualKey::Function((key - 0x6f) as u8),
        // VK_LWIN, VK_RWIN, and VK_LSHIFT through VK_RMENU.
        VK_SHIFT | VK_CONTROL | VK_MENU | 0x5b | 0x5c | 0xa0..=0xa5 => VirtualKey::Modifier,
        _ => VirtualKey::Other,
    }
}

/// The window and extended window styles for a declared window style.
fn window_styles(style: WindowStyle) -> (u32, u32) {
    let mut styles = WS_OVERLAPPEDWINDOW as u32;
    if !style.minimizable {
        styles &= !(WS_MINIMIZEBOX as u32);
    }
    if !style.maximizable {
        styles &= !(WS_MAXIMIZEBOX as u32);
    }
    if !style.resizable {
        styles &= !(WS_THICKFRAME as u32);
    }
    // Composition shows the content, so the window needs no surface of its own.
    let mut ex_styles = WS_EX_NOREDIRECTIONBITMAP as u32;
    if style.always_on_top {
        ex_styles |= WS_EX_TOPMOST as u32;
    }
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
        if style.title_bar {
            // The client area covers the title bar.
            frame.top = 0;
        }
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

/// The thickness of the window's resize border in pixels.
unsafe fn frame_border(hwnd: HWND) -> i32 {
    unsafe {
        let dpi = GetDpiForWindow(hwnd);
        GetSystemMetricsForDpi(SM_CYSIZEFRAME, dpi) + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi)
    }
}

/// Extends the system's frame, with its buttons, beneath the client area's title bar, or restores
/// it, and has the window calculate its client area again.
unsafe fn extend_frame(hwnd: HWND, extend: bool) {
    unsafe {
        let top = if extend {
            frame_border(hwnd) + GetSystemMetricsForDpi(SM_CYCAPTION, GetDpiForWindow(hwnd))
        } else {
            0
        };
        let margins = MARGINS {
            cyTopHeight: top,
            ..Default::default()
        };
        DwmExtendFrameIntoClientArea(hwnd, &margins).ok().unwrap();
        frame_changed(hwnd);
    }
}

unsafe fn frame_changed(hwnd: HWND) {
    unsafe {
        let flags = SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE;
        SetWindowPos(hwnd, core::ptr::null_mut(), 0, 0, 0, 0, flags as u32)
            .ok()
            .unwrap();
    }
}

fn prepare_system_menu(hwnd: HWND) -> HMENU {
    unsafe {
        let menu = GetSystemMenu(hwnd, false.into());
        let style = GetWindowLongPtrW(hwnd, GWL_STYLE) as i32;
        let maximized = IsZoomed(hwnd).as_bool();
        for (command, enabled) in [
            (SC_RESTORE, maximized),
            (SC_MOVE, !maximized),
            (SC_SIZE, !maximized && style & WS_THICKFRAME != 0),
            (SC_MINIMIZE, style & WS_MINIMIZEBOX != 0),
            (SC_MAXIMIZE, !maximized && style & WS_MAXIMIZEBOX != 0),
        ] {
            let state = if enabled { MF_ENABLED } else { MF_GRAYED };
            _ = EnableMenuItem(menu, command as u32, (MF_BYCOMMAND | state) as u32);
        }
        menu
    }
}

/// Opens the system menu at a point on the screen and posts the chosen command.
fn system_menu(hwnd: HWND, point: POINT) {
    unsafe {
        let menu = prepare_system_menu(hwnd);
        let flags = (TPM_RETURNCMD | TPM_RIGHTBUTTON) as u32;
        let command = TrackPopupMenu(menu, flags, point.x, point.y, 0, hwnd, core::ptr::null());
        if command.0 != 0 {
            _ = PostMessageW(hwnd, WM_SYSCOMMAND as u32, command.0 as usize, 0);
        }
    }
}

/// The rectangle of the system buttons in client pixels, from the top to the right edge.
fn caption_buttons(hwnd: HWND) -> RECT {
    let mut bounds = RECT::default();
    let mut window = RECT::default();
    let mut origin = POINT::default();
    unsafe {
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_CAPTION_BUTTON_BOUNDS as u32,
            (&raw mut bounds).cast(),
            size_of::<RECT>() as u32,
        )
        .ok()
        .unwrap();
        GetWindowRect(hwnd, &mut window).ok().unwrap();
        ClientToScreen(hwnd, &mut origin).ok().unwrap();
    }
    let (width, _) = client_size(hwnd);
    RECT {
        left: bounds.left + window.left - origin.x,
        top: 0,
        right: width as i32,
        bottom: bounds.bottom + window.top - origin.y,
    }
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
                        // Another process can leave the text unterminated, so the scan stops at
                        // the end of the block.
                        let size = GlobalSize(handle) / 2;
                        let units = core::slice::from_raw_parts(data, size);
                        let len = units.iter().position(|unit| *unit == 0).unwrap_or(size);
                        let units = &units[..len];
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

/// Older systems without the timeout setting keep blinking.
fn caret_timeout() -> Option<Duration> {
    let mut ms = 0u32;
    let available = unsafe {
        SystemParametersInfoW(
            SPI_GETCARETTIMEOUT as u32,
            0,
            (&mut ms as *mut u32).cast(),
            0,
        )
        .as_bool()
    };
    (available && ms != u32::MAX).then(|| Duration::from_millis(ms.into()))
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

/// Sets the title bar's mode and color. Called without the host borrowed, since it can send
/// messages.
fn set_theme(hwnd: HWND, dark: bool, caption: Option<Rgba>) {
    let caption = caption.map_or(DWMWA_COLOR_DEFAULT, |color| {
        let [r, g, b] = [color.r, color.g, color.b].map(|c| (c * 255.0).round() as u32);
        r | g << 8 | b << 16
    });
    for (attribute, value) in [
        (DWMWA_USE_IMMERSIVE_DARK_MODE, u32::from(dark)),
        (DWMWA_CAPTION_COLOR, caption),
    ] {
        // Older builds without an attribute keep the system's title bar.
        _ = unsafe {
            DwmSetWindowAttribute(
                hwnd,
                attribute as u32,
                (&raw const value).cast(),
                size_of::<u32>() as u32,
            )
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hidden_window<C: Component>(
        component: C,
    ) -> (Rc<Shell<C, Win32>>, WindowId, std::vec::IntoIter<Call>) {
        let platform = Win32 {
            wake: Arc::new(WakeWindow::new(core::ptr::null_mut())),
            timer: DeadlineTimer::new().unwrap(),
            natives: Vec::new(),
            calls: Vec::new(),
        };
        let mut ui = Ui::new(
            TextSystem,
            component,
            false,
            Instant::now(),
            Waker::noop().clone(),
            Default::default(),
        );
        ui.prepare_view();
        let id = ui.windows().next().unwrap();
        let shell = Rc::new(Shell::new(ui, platform, Application::new("test")));
        let mut calls = {
            let mut driver = shell.driver.borrow_mut();
            driver.platform.create(
                id,
                WindowSpec {
                    owner: None,
                    title: String::new(),
                    size: Vector2::new(100.0, 100.0),
                    placement: None,
                    style: WindowStyle::default(),
                },
            );
            driver.platform.take_calls().into_iter()
        };
        Win32::perform(&shell, calls.next().unwrap());
        (shell, id, calls)
    }

    struct Page;

    impl Component for Page {
        type Message = ();

        fn update(&mut self, (): (), _: &Context<Self>) {}

        fn view(&self, _: &ViewContext<Self>) -> Element {
            label("Page").into()
        }
    }

    #[test]
    fn changing_resize_borders_keeps_a_fixed_client_size() {
        let (shell, id, _) = hidden_window(Page);
        let hwnd = shell.step(|driver| driver.platform.native(id).unwrap().0);
        let size = Vector2::new(400.0, 240.0);
        let scale = unsafe { GetDpiForWindow(hwnd) } as f32 / 96.0;
        let pixels = |dips: f32| (dips * scale).round() as u32;
        let expected = (pixels(size.x), pixels(size.y));
        for title_bar in [false, true] {
            let mut style = WindowStyle {
                title_bar,
                min: size,
                max: size,
                ..Default::default()
            };
            shell.step(|driver| driver.platform.set_style(id, style));
            size_client(hwnd, Vector2::zero()).unwrap();
            assert_eq!(client_size(hwnd), expected);
            for resizable in [false, true] {
                style.resizable = resizable;
                shell.step(|driver| driver.platform.set_style(id, style));
                assert_eq!(client_size(hwnd), expected, "{style:?}");
                size_client(hwnd, Vector2::new(800.0, 480.0)).unwrap();
                assert_eq!(client_size(hwnd), expected);
            }
        }
        shell.step(|driver| driver.platform.destroy(id));
    }

    #[test]
    fn the_custom_title_bar_menu_tracks_size_and_maximize_independently() {
        let (shell, id, _) = hidden_window(Page);
        let hwnd = shell.step(|driver| driver.platform.native(id).unwrap().0);
        for (resizable, maximizable) in [(false, true), (true, false), (true, true)] {
            shell.step(|driver| {
                driver.platform.set_style(
                    id,
                    WindowStyle {
                        title_bar: true,
                        resizable,
                        maximizable,
                        ..Default::default()
                    },
                );
            });
            let menu = prepare_system_menu(hwnd);
            let enabled = |command: i32| {
                let state = unsafe { GetMenuState(menu, command as u32, MF_BYCOMMAND as u32) };
                assert_ne!(state, u32::MAX);
                state & MF_GRAYED as u32 == 0
            };
            assert_eq!(enabled(SC_MAXIMIZE), maximizable);
            assert_eq!(enabled(SC_SIZE), resizable);
            assert!(enabled(SC_MINIMIZE));
        }
        shell.step(|driver| driver.platform.destroy(id));
    }

    #[test]
    fn replacing_a_text_session_retires_queued_composition_but_not_typing() {
        let (shell, id, calls) = hidden_window(Page);
        for call in calls {
            Win32::perform(&shell, call);
        }
        let field = |generation, scale| {
            Some(TextInput {
                editor: (NodeId(1), generation),
                caret: Rect::default(),
                scale,
            })
        };
        shell.step(|driver| driver.platform.text_input(id, field(0, 1.0), false));
        shell.step(|driver| {
            // A result and the next preedit arrive together while the driver is busy.
            shell.composition(
                id,
                vec![
                    Event::Commit("first".into()),
                    Event::Compose {
                        text: "next".into(),
                        cursor: 4,
                    },
                ],
            );
            shell.deliver(id, Input::Event(Event::Char('x')));
            driver.platform.text_input(id, field(0, 2.0), false);
        });
        assert_eq!(shell.inbox.borrow().len(), 3);
        shell.step(|driver| driver.platform.text_input(id, field(1, 2.0), false));
        let mut inbox = shell.inbox.borrow_mut();
        assert!(matches!(
            inbox.pop_front(),
            Some((_, Input::Event(Event::Char('x'))))
        ));
        assert!(inbox.is_empty());
        drop(inbox);
        shell.step(|driver| driver.platform.destroy(id));
    }

    fn paint_on_warp(paint: impl Fn(HWND, &Surface) -> Damage) -> Drawn {
        let (shell, id, _) = hidden_window(Page);
        let drawn = shell.step(|driver| {
            let wake = driver.platform.wake.clone();
            let (hwnd, native) = driver.platform.native_mut(id).unwrap();
            let device = GpuDevice::new_warp().unwrap();
            native.graphics = Some(Graphics::new(device, wake, native, hwnd, 100, 100).unwrap());
            driver.platform.draw(
                id,
                Vector2::new(100.0, 100.0),
                1.0,
                false,
                &mut |surface, _| paint(hwnd, surface),
            )
        });
        shell.step(|driver| driver.platform.destroy(id));
        drawn
    }

    fn destroy_during_paint(paint: impl Fn(&Surface)) -> Drawn {
        paint_on_warp(|hwnd, surface| {
            paint(surface);
            unsafe { DestroyWindow(hwnd).ok().unwrap() };
            // DXGI rejects a partial first frame if the host tries to submit it.
            Some(vec![[0, 0, 8, 8]])
        })
    }

    fn fail_end_draw(surface: &Surface) {
        // Drawing a bitmap into itself defers D2DERR_BITMAP_BOUND_AS_TARGET to EndDraw.
        let session = surface.session;
        let bitmap = session.create_bitmap_target_with_size(8, 8).unwrap();
        session.with_target(&bitmap, || session.draw_image(&bitmap));
    }

    #[test]
    fn a_second_window_shares_the_device_and_a_paint_loss_retires_both_chains() {
        let (shell, first, _) = hidden_window(Page);
        let second = WindowId(first.0 + 1);
        create(
            &shell,
            second,
            None,
            String::new(),
            WindowStyle::default(),
            None,
        )
        .unwrap();
        shell.step(|driver| {
            let platform = &mut driver.platform;
            let wake = platform.wake.clone();
            let (hwnd, native) = platform.native_mut(first).unwrap();
            let device = GpuDevice::new_warp().unwrap();
            native.graphics =
                Some(Graphics::new(device.clone(), wake, native, hwnd, 100, 100).unwrap());
            let drawn = platform.draw(
                second,
                Vector2::new(100.0, 100.0),
                1.0,
                true,
                &mut |surface, _| {
                    assert_eq!(surface.device.d3d_device(), device.d3d_device());
                    surface.fail(windows_canvas::device_lost_error());
                    None
                },
            );
            assert!(matches!(drawn, Drawn::Lost));
            assert!(!platform.has_surface(first));
            assert!(!platform.has_surface(second));
            platform.destroy(second);
            platform.destroy(first);
        });
    }

    #[test]
    fn empty_damage_does_not_submit() {
        assert!(matches!(
            paint_on_warp(|_, _| Some(Vec::new())),
            Drawn::Retained
        ));
    }

    #[test]
    #[should_panic(expected = "0x88990025")]
    fn empty_damage_does_not_hide_an_end_draw_error() {
        paint_on_warp(|_, surface| {
            fail_end_draw(surface);
            Some(Vec::new())
        });
    }

    #[test]
    fn destruction_during_paint_skips_presentation() {
        assert!(matches!(destroy_during_paint(|_| {}), Drawn::Skipped));
    }

    #[test]
    #[should_panic(expected = "0x88990025")]
    fn destruction_during_paint_does_not_hide_an_end_draw_error() {
        destroy_during_paint(fail_end_draw);
    }

    #[cfg(feature = "accessibility")]
    #[test]
    fn preparing_an_accessibility_snapshot_cannot_reconnect_a_destroyed_window() {
        struct Page {
            destroy: Option<HWND>,
            remove: bool,
        }

        impl Component for Page {
            type Message = HWND;

            fn update(&mut self, hwnd: HWND, _: &Context<Self>) {
                self.destroy = Some(hwnd);
            }

            fn view(&self, _: &ViewContext<Self>) -> Element {
                if let Some(hwnd) = self.destroy {
                    unsafe { DestroyWindow(hwnd).ok().unwrap() };
                    if self.remove {
                        return window(label("Replacement")).key(1u32).into();
                    }
                }
                label("Page").into()
            }
        }

        for remove in [false, true] {
            let (shell, id, calls) = hidden_window(Page {
                destroy: None,
                remove,
            });
            let (hwnd, shared) = shell.step(|driver| {
                let (hwnd, native) = driver.platform.native(id).unwrap();
                driver.ui.queue(hwnd);
                driver.ui.update();
                (hwnd, native.shared.clone())
            });
            // UiaRootObjectId asks the host to build the snapshot from the pending view.
            if remove {
                // Observe the handler's answer before the window procedure can substitute
                // default processing for a missing answer.
                let port = Port {
                    shell: shell.clone(),
                    id,
                    initial_placement: Cell::new(None),
                    handling: Cell::new(false),
                    shared: shared.clone(),
                };
                assert_eq!(port.receive(WM_GETOBJECT as u32, 0, -25), Some(0));
            } else {
                unsafe { SendMessageW(hwnd, WM_GETOBJECT as u32, 0, -25) };
            }
            assert!(shared.hwnd.get().is_none());
            assert!(!shared.access.borrow().connected());
            // Sizing was queued before the provider request destroyed the window.
            for call in calls {
                Win32::perform(&shell, call);
            }
        }
    }

    fn take_wake(hwnd: HWND) -> bool {
        let mut message = MSG::default();
        let range = WM_WAKE as u32;
        unsafe { PeekMessageW(&mut message, hwnd, range, range, PM_REMOVE as u32).as_bool() }
    }

    #[test]
    fn a_frame_wait_transfers_each_signal_once_and_can_be_retired_armed() {
        use std::os::windows::io::BorrowedHandle;
        let hwnd = window::create_message_only().unwrap();
        let wake = Arc::new(WakeWindow::new(hwnd));
        let mut timer = DeadlineTimer::new().unwrap();
        let handle = unsafe { BorrowedHandle::borrow_raw(timer.handle) };
        let mut wait = FrameWait::new(handle.try_clone_to_owned().unwrap(), wake.clone());
        for _ in 0..2 {
            assert!(!wait.acquire());
            assert!(!wait.acquire());
            timer.set(Some(Instant::now()));
            let until = Instant::now() + Duration::from_secs(5);
            while !take_wake(hwnd) {
                assert!(Instant::now() < until);
                unsafe {
                    MsgWaitForMultipleObjectsEx(0, core::ptr::null(), 5000, QS_ALLINPUT as u32, 0);
                }
            }
            // The nested loop consumed the only message before the frame loop went to sleep.
            assert_eq!(wake.before_wait(), Next::Frame);
            wake.posted.swap(false, Ordering::AcqRel);
            assert_eq!(wake.before_wait(), Next::Wait);
            assert!(wait.acquire());
            // No submission consumes the signal when the pixels are unchanged.
            assert!(wait.acquire());
            wait.submitted();
            timer.fired();
        }
        assert!(!wait.acquire());
        drop(wait);
        unsafe { DestroyWindow(hwnd).ok().unwrap() };
    }

    #[test]
    fn a_settings_broadcast_during_update_cannot_leave_the_root_asleep() {
        struct App;

        impl Component for App {
            type Message = Rc<Listener<Self>>;

            fn update(&mut self, listener: Self::Message, _: &Context<Self>) {
                use window::Handler;
                listener.message(core::ptr::null_mut(), WM_SETTINGCHANGE as u32, 0, 0);
            }

            fn view(&self, _: &ViewContext<Self>) -> Element {
                windows([])
            }
        }

        let listener = Rc::new(Listener {
            shell: OnceCell::new(),
            settings: Cell::new(false),
        });
        let platform = Win32 {
            wake: Arc::new(WakeWindow::new(core::ptr::null_mut())),
            timer: DeadlineTimer::new().unwrap(),
            natives: Vec::new(),
            calls: Vec::new(),
        };
        let ui = Ui::new(
            TextSystem,
            App,
            true,
            Instant::now(),
            Waker::noop().clone(),
            platform.motion(),
        );
        ui.queue(listener.clone());
        let shell = Rc::new(Shell::new(
            ui,
            platform,
            Application::new("test").keep_alive(true),
        ));
        assert_eq!(listener.turn(&shell, false), Next::Frame);
        assert_eq!(listener.turn(&shell, false), Next::Wait);
    }

    #[test]
    fn a_wake_from_another_thread_posts_to_the_message_window() {
        let hwnd = window::create_message_only().unwrap();
        let wake = Arc::new(WakeWindow::new(hwnd));
        let posted = || take_wake(hwnd);
        let waker = Waker::from(wake.clone());
        std::thread::spawn(move || {
            waker.wake_by_ref();
            waker.wake();
        })
        .join()
        .unwrap();
        // Wakes before the next turn post once.
        assert!(posted());
        assert!(!posted());

        // Run a real turn without opening a visible window. A wake during the turn must post
        // again, even if no unrelated message ever reaches the queue.
        struct Rearm;

        impl Component for Rearm {
            type Message = Waker;

            fn update(&mut self, wake: Waker, cx: &Context<Self>) {
                wake.wake();
                cx.exit();
            }

            fn view(&self, _: &ViewContext<Self>) -> Element {
                label("wake").into()
            }
        }

        let ui = Ui::new(
            TextSystem,
            Rearm,
            false,
            Instant::now(),
            wake.clone().into(),
            Default::default(),
        );
        ui.queue(wake.clone().into());
        let platform = Win32 {
            wake: wake.clone(),
            timer: DeadlineTimer::new().unwrap(),
            natives: Vec::new(),
            calls: Vec::new(),
        };
        let shell = Rc::new(Shell::new(ui, platform, Application::new("wake")));
        assert_eq!(turn(&shell, false), Next::Exit);
        assert!(posted());
        assert!(!posted());

        // Once the window is gone, a wake posts nothing: not to the window, and not as a thread
        // message to the waking thread, which posting to a null window would do.
        wake.hwnd.store(0, Ordering::Release);
        wake.posted.store(false, Ordering::Release);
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
