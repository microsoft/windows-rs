use super::*;
use bindings::*;
use std::ptr::null_mut;
use windows_core::{PCWSTR, w};

pub fn control(app: &Monitor, cx: &ViewContext<Monitor>) -> Stack {
    let current = app.outline.as_ref().map(|outline| outline.target);
    let last = Rc::clone(&app.finder_point);
    let send = cx.callback(|message| message);
    row()
        .align(Align::Center)
        .spacing(6.0)
        .padding_xy(8.0, 5.0)
        .corner_radius(6.0)
        .hover(Style::new().fill(Color::SubtleFillHover))
        .pressed(Style::new().fill(Color::SubtleFillPressed))
        .name("Find window's process")
        .tooltip("Drag to a window to select its process. Press Esc to cancel.")
        .cursor(Cursor::Crosshair)
        .on_drag(Callback::new(move |event: Drag| {
            // Use the screen point of the input message, not the cursor's later position.
            if let Some(message) = drag(event.phase, unsafe { GetMessagePos() }, &last, current) {
                send.call(message);
            }
        }))
        .child(icon('\u{E81D}').size(16.0).color(Color::AccentText))
        .child(label("Find window"))
}

fn drag(
    phase: DragPhase,
    pos: u32,
    last: &Cell<Option<u32>>,
    current: Option<Target>,
) -> Option<Message> {
    match phase {
        DragPhase::Start | DragPhase::Cancel => {
            last.set(None);
            Some(Message::Aim(None))
        }
        DragPhase::Move => {
            // Windows sends a move when a window disappears under a stationary pointer.
            if last.replace(Some(pos)) == Some(pos) {
                return None;
            }
            let target = target_at(pos);
            (target != current).then_some(Message::Aim(target))
        }
        DragPhase::End => Some(match current {
            None => Message::Aim(None),
            Some(target) => target
                .process(target_at(pos))
                .map_or(Message::Unavailable, Message::Found),
        }),
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Target {
    hwnd: HWND,
    pub pid: u32,
}

fn target_at(pos: u32) -> Option<Target> {
    let point = POINT {
        x: pos as i16 as i32,
        y: (pos >> 16) as i16 as i32,
    };
    let hwnd = unsafe { WindowFromPoint(point) };
    if hwnd.is_null() || hwnd == unsafe { GetDesktopWindow() } {
        return None;
    }
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
    (pid != 0 && pid != std::process::id()).then_some(Target { hwnd, pid })
}

impl Target {
    fn process(self, under_pointer: Option<Self>) -> Option<model::ProcessId> {
        // Never select a window exposed behind a target that disappeared during capture.
        if under_pointer != Some(self) {
            return None;
        }
        let handle = inspect::open(self.pid).ok()?;
        let created = inspect::created(&handle).ok()?;
        let mut owner = 0;
        unsafe { GetWindowThreadProcessId(self.hwnd, &mut owner) };
        (owner == self.pid).then_some(model::ProcessId {
            pid: self.pid,
            created: Some(created),
            observation: 0,
        })
    }
}

// A click-through frame leaves the other application's pixels and activation alone.
pub struct Outline {
    pub target: Target,
    window: HWND,
}

impl Outline {
    pub fn new(target: Target) -> Option<Self> {
        const CLASS: PCWSTR = w!("Pulse.WindowFinder");
        static REGISTER: std::sync::Once = std::sync::Once::new();
        unsafe {
            let instance = GetModuleHandleW(PCWSTR::null());
            REGISTER.call_once(|| {
                let class = WNDCLASSW {
                    lpfnWndProc: Some(DefWindowProcW),
                    hInstance: instance,
                    hbrBackground: (COLOR_HIGHLIGHT + 1) as _,
                    lpszClassName: CLASS,
                    ..Default::default()
                };
                assert_ne!(RegisterClassW(&class), 0);
            });
            let mut rect = RECT::default();
            if DwmGetWindowAttribute(
                target.hwnd,
                DWMWA_EXTENDED_FRAME_BOUNDS as u32,
                (&raw mut rect).cast(),
                size_of::<RECT>() as u32,
            )
            .is_err()
                && !GetWindowRect(target.hwnd, &mut rect).as_bool()
            {
                return None;
            }
            let width = rect.right - rect.left;
            let height = rect.bottom - rect.top;
            let edge = (GetDpiForWindow(target.hwnd) as i32 / 32).max(2);
            let window = CreateWindowExW(
                (WS_EX_LAYERED
                    | WS_EX_TRANSPARENT
                    | WS_EX_NOACTIVATE
                    | WS_EX_TOOLWINDOW
                    | WS_EX_TOPMOST) as u32,
                CLASS,
                PCWSTR::null(),
                WS_POPUP,
                rect.left,
                rect.top,
                width,
                height,
                null_mut(),
                null_mut(),
                instance,
                null_mut(),
            );
            if window.is_null() {
                return None;
            }
            let outline = Self { target, window };
            let frame = CreateRectRgn(0, 0, width, height);
            let inner = CreateRectRgn(edge, edge, width - edge, height - edge);
            let ok = CombineRgn(frame, frame, inner, RGN_DIFF) != 0;
            _ = DeleteObject(inner.cast());
            // SetWindowRgn takes ownership only on success.
            if !ok || SetWindowRgn(window, frame, false.into()) == 0 {
                _ = DeleteObject(frame.cast());
                return None;
            }
            if !SetLayeredWindowAttributes(window, 0, 255, LWA_ALPHA as u32).as_bool() {
                return None;
            }
            _ = ShowWindow(window, SW_SHOWNOACTIVATE);
            Some(outline)
        }
    }
}

impl Drop for Outline {
    fn drop(&mut self) {
        unsafe { _ = DestroyWindow(self.window) };
    }
}

#[test]
fn release_requires_the_highlighted_window_even_when_the_owner_is_the_same() {
    let hwnd = unsafe {
        CreateWindowExW(
            0,
            w!("STATIC"),
            PCWSTR::null(),
            WS_POPUP,
            0,
            0,
            10,
            10,
            null_mut(),
            null_mut(),
            null_mut(),
            null_mut(),
        )
    };
    assert!(!hwnd.is_null());
    let target = Target {
        hwnd,
        pid: std::process::id(),
    };
    let other = Target {
        hwnd: unsafe { GetDesktopWindow() },
        ..target
    };
    let selected = target.process(Some(target));
    let changed = target.process(Some(other));
    unsafe { DestroyWindow(hwnd).ok().unwrap() };
    assert_eq!(selected.unwrap().pid, target.pid);
    assert!(changed.is_none());
    let last = Cell::new(Some(123));
    assert!(drag(DragPhase::Move, 123, &last, Some(target)).is_none());
    assert!(matches!(
        drag(DragPhase::End, 123, &last, Some(target)),
        Some(Message::Unavailable)
    ));
    assert!(target.process(Some(target)).is_none());
}
