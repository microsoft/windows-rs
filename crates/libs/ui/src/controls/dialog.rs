use super::*;

/// A button in a [`Dialog`], in display order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DialogButton {
    Primary,
    Secondary,
    Close,
}

/// A modal dialog with a title, content, and buttons, shown over the window while it is declared.
/// Created with [`dialog`].
///
/// The dialog is a [`modal`](crate::modal) overlay: it closes when the view stops declaring it,
/// so its button handlers usually raise messages that do. The close button and Escape invoke
/// [`on_close`](Self::on_close). Focus starts on the first focusable element in the content, or
/// on the [default button](Self::default_button) if enabled, or the first enabled button.
/// Left and Right move between enabled buttons, stopping at either end. Up and Down do not
/// move focus, as in WinUI's `ContentDialog`. Frame properties such as the key and size
/// apply to the dialog.
///
/// The dialog is a card between 320 and 548 DIPs wide at elevation 64, with its buttons in
/// WinUI `ContentDialog` order: primary, secondary, close. A window narrower than 320 clips it.
/// In a window too short for the dialog, the content is cut off above the buttons, as in WinUI.
/// Put content that can be tall in a [`scroll_view`] with a `Fill` height.
/// Assistive technology sees a pane marked as a dialog, as browsers expose dialogs.
///
/// ```no_run
/// # use windows_ui::*;
/// # let confirm = Callback::new(|()| {});
/// # let cancel = Callback::new(|()| {});
/// let confirm = dialog("Delete file?", label("This cannot be undone.").wrap())
///     .primary_button("Delete", confirm)
///     .close_button("Cancel")
///     .default_button(DialogButton::Close)
///     .on_close(cancel);
/// ```
pub struct Dialog {
    frame: Frame,
    title: String,
    content: Element,
    primary: Option<(String, Callback<()>)>,
    secondary: Option<(String, Callback<()>)>,
    primary_enabled: bool,
    secondary_enabled: bool,
    close: String,
    on_close: Option<Callback<()>>,
    default: Option<DialogButton>,
}

/// Creates a dialog showing `content` below `title`, with a close button.
pub fn dialog(title: impl Into<String>, content: impl Into<Element>) -> Dialog {
    Dialog {
        frame: Frame::default(),
        title: title.into(),
        content: content.into(),
        primary: None,
        secondary: None,
        primary_enabled: true,
        secondary_enabled: true,
        close: "Close".into(),
        on_close: None,
        default: None,
    }
}

impl Framed for Dialog {
    fn frame(&mut self) -> &mut Frame {
        &mut self.frame
    }
}

impl Dialog {
    /// Adds a button before the other buttons, invoking `callback` when clicked.
    pub fn primary_button(mut self, text: impl Into<String>, callback: Callback<()>) -> Self {
        self.primary = Some((text.into(), callback));
        self
    }

    /// Sets whether the primary button is enabled. The default is `true`.
    pub fn primary_enabled(mut self, enabled: bool) -> Self {
        self.primary_enabled = enabled;
        self
    }

    /// Adds a button between the primary and close buttons, invoking `callback` when clicked,
    /// such as "Don't save" between "Save" and "Cancel".
    pub fn secondary_button(mut self, text: impl Into<String>, callback: Callback<()>) -> Self {
        self.secondary = Some((text.into(), callback));
        self
    }

    /// Sets whether the secondary button is enabled. The default is `true`.
    pub fn secondary_enabled(mut self, enabled: bool) -> Self {
        self.secondary_enabled = enabled;
        self
    }

    /// Sets the text of the close button. The default is "Close".
    pub fn close_button(mut self, text: impl Into<String>) -> Self {
        self.close = text.into();
        self
    }

    /// Accents this button. If enabled, it takes focus on opening unless the content takes
    /// focus, and Enter invokes it unless a control handles Enter first. Without a default,
    /// the primary button has the accent but does not take Enter from the content.
    pub fn default_button(mut self, button: DialogButton) -> Self {
        self.default = Some(button);
        self
    }

    /// Sets the handler invoked when the close button is clicked or Escape is pressed.
    pub fn on_close(mut self, callback: Callback<()>) -> Self {
        self.on_close = Some(callback);
        self
    }
}

/// Fits a dialog's content to the room above the buttons. Unlike a stack, a panel clips a child
/// taller than its room.
struct Cut;

impl Layout for Cut {
    type Child = ();

    fn measure(&mut self, width: f32, children: &mut Measure<()>) -> Vector2 {
        children.measure(0, width)
    }

    fn arrange(&mut self, size: Vector2, children: &mut Arrange<()>) {
        let slot = Rect::from_xywh(0.0, 0.0, size.x, size.y);
        children.place_in(0, slot, Align::Stretch, Align::Stretch);
    }
}

impl From<Dialog> for Element {
    fn from(value: Dialog) -> Self {
        let mut buttons = row().spacing(8.0);
        let mut enter = None;
        let mut action = |kind, text: String, callback: Option<Callback<()>>| {
            let enabled = match kind {
                DialogButton::Primary => value.primary_enabled,
                DialogButton::Secondary => value.secondary_enabled,
                DialogButton::Close => true,
            };
            let accent = value.default.unwrap_or(DialogButton::Primary) == kind;
            let mut button = button_stack(accent)
                .enabled(enabled)
                .width(Length::Fill(1.0))
                .child(label(text));
            if enabled && value.default == Some(kind) {
                enter.clone_from(&callback);
            } else if value.default.is_some() {
                button = button.defer_modal_focus();
            }
            pressable(button, callback).key(kind as u64)
        };
        if let Some((text, callback)) = value.primary {
            buttons = buttons.child(action(DialogButton::Primary, text, Some(callback)));
        }
        if let Some((text, callback)) = value.secondary {
            buttons = buttons.child(action(DialogButton::Secondary, text, Some(callback)));
        }
        buttons = buttons.child(action(
            DialogButton::Close,
            value.close,
            value.on_close.clone(),
        ));
        // As in WinUI's `ContentDialog`, Left and Right move between the buttons and stop at
        // either end.
        let buttons = buttons.on_key_default(|routed| {
            let KeyPress {
                key,
                shift,
                ctrl,
                alt,
            } = *routed.event();
            let (Some(child), false, false, false) = (routed.target_child(), shift, ctrl, alt)
            else {
                return false;
            };
            let next = match key {
                VirtualKey::Left => (0..child).rev().find(|&i| routed.child_takes_focus(i)),
                VirtualKey::Right => {
                    (child + 1..routed.child_count()).find(|&i| routed.child_takes_focus(i))
                }
                _ => return false,
            };
            if let Some(next) = next {
                routed.focus_child(next);
            }
            true
        });
        let mut card = surface(
            column()
                .padding(24.0)
                .spacing(24.0)
                .min_width(320.0)
                .max_width(548.0)
                .elevation(64.0),
        )
        .child(
            column()
                .spacing(12.0)
                .height(Length::Fill(1.0))
                .child(
                    label("")
                        .size(Metric::SubtitleFontSize)
                        .span(span(&value.title).semibold())
                        .wrap(),
                )
                .child(panel(Cut).height(Length::Fill(1.0)).child(value.content)),
        )
        .child(buttons)
        .role(Role::Dialog)
        .name(value.title);
        if let Some(callback) = enter {
            card = card.on_key_default(move |routed| {
                let key = routed.event();
                if key.key != VirtualKey::Enter
                    || key.shift
                    || key.ctrl
                    || key.alt
                    || routed.nested_popups() != 0
                {
                    return false;
                }
                routed.call(&callback, ());
                true
            });
        }
        let mut modal = modal(card);
        if let Some(callback) = value.on_close {
            modal = modal.on_dismiss(callback);
        }
        *modal.frame() = value.frame;
        modal.into()
    }
}
