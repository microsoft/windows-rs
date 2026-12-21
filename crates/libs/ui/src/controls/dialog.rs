use super::*;

/// A modal dialog with a title, content, and buttons, shown over the window while it is declared.
/// Created with [`dialog`].
///
/// The dialog is a [`modal`](crate::modal) overlay: it closes when the view stops declaring it,
/// so its button handlers usually raise messages that do. The close button and Escape invoke
/// [`on_close`](Self::on_close). Focus starts on the first focusable element in the content, or
/// on the first button. Left and Right move between the buttons, stopping at either end, and Up
/// and Down do not move focus, as in WinUI's `ContentDialog`. Frame properties such as the key
/// and size apply to the dialog.
///
/// The dialog is a card between 320 and 548 DIPs wide at elevation 64, with its buttons in
/// WinUI `ContentDialog` order: primary, secondary, close. A window narrower than 320 clips it.
/// Assistive technology sees a pane marked as a dialog, as browsers expose dialogs.
///
/// ```no_run
/// # use windows_ui::*;
/// # let confirm = Callback::new(|()| {});
/// # let cancel = Callback::new(|()| {});
/// let confirm = dialog("Delete file?", label("This cannot be undone.").wrap())
///     .primary_button("Delete", confirm)
///     .close_button("Cancel")
///     .on_close(cancel);
/// ```
pub struct Dialog {
    frame: Frame,
    title: String,
    content: Element,
    primary: Option<(String, Callback<()>)>,
    secondary: Option<(String, Callback<()>)>,
    close: String,
    on_close: Option<Callback<()>>,
}

/// Creates a dialog showing `content` below `title`, with a close button.
pub fn dialog(title: impl Into<String>, content: impl Into<Element>) -> Dialog {
    Dialog {
        frame: Frame::default(),
        title: title.into(),
        content: content.into(),
        primary: None,
        secondary: None,
        close: "Close".into(),
        on_close: None,
    }
}

impl Framed for Dialog {
    fn frame(&mut self) -> &mut Frame {
        &mut self.frame
    }
}

impl Dialog {
    /// Adds an accent button before the close button, invoking `callback` when clicked.
    pub fn primary_button(mut self, text: impl Into<String>, callback: Callback<()>) -> Self {
        self.primary = Some((text.into(), callback));
        self
    }

    /// Adds a button between the primary and close buttons, invoking `callback` when clicked,
    /// such as "Don't save" between "Save" and "Cancel".
    pub fn secondary_button(mut self, text: impl Into<String>, callback: Callback<()>) -> Self {
        self.secondary = Some((text.into(), callback));
        self
    }

    /// Sets the text of the close button. The default is "Close".
    pub fn close_button(mut self, text: impl Into<String>) -> Self {
        self.close = text.into();
        self
    }

    /// Sets the handler invoked when the close button is clicked or Escape is pressed.
    pub fn on_close(mut self, callback: Callback<()>) -> Self {
        self.on_close = Some(callback);
        self
    }
}

impl From<Dialog> for Element {
    fn from(value: Dialog) -> Self {
        let mut buttons = row().spacing(8.0);
        if let Some((text, callback)) = value.primary {
            let primary = raised(row().justify(Align::Center))
                .width(Length::Fill(1.0))
                .child(label(text));
            buttons = buttons.child(primary_colors(pressable(primary, Some(callback))));
        }
        if let Some((text, callback)) = value.secondary {
            let secondary = raised(row().justify(Align::Center))
                .width(Length::Fill(1.0))
                .child(label(text));
            buttons = buttons.child(pressable(secondary, Some(callback)));
        }
        let close = raised(row().justify(Align::Center))
            .width(Length::Fill(1.0))
            .child(label(value.close));
        buttons = buttons.child(pressable(close, value.on_close.clone()));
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
                VirtualKey::Left => child.checked_sub(1),
                VirtualKey::Right => Some(child + 1).filter(|&next| next < routed.child_count()),
                _ => return false,
            };
            if let Some(next) = next {
                routed.focus_child(next);
            }
            true
        });
        let card = surface(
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
                .child(
                    label("")
                        .size(Metric::SubtitleFontSize)
                        .span(span(&value.title).bold())
                        .wrap(),
                )
                .child(value.content),
        )
        .child(buttons)
        .role(Role::Dialog)
        .name(value.title);
        let mut modal = modal(card);
        if let Some(callback) = value.on_close {
            modal = modal.on_dismiss(callback);
        }
        *modal.frame() = value.frame;
        modal.into()
    }
}

/// Accent colors for a dialog's primary button.
fn primary_colors(stack: Stack) -> Stack {
    stack
        .style(
            Style::new()
                .fill(Color::Accent)
                .stroke(Color::Accent)
                .bottom_stroke(Color::Accent)
                .foreground(Color::TextOnAccent),
        )
        .hover(
            Style::new()
                .fill(Color::AccentHover)
                .stroke(Color::AccentHover)
                .bottom_stroke(Color::AccentHover),
        )
        .pressed(
            Style::new()
                .fill(Color::AccentPressed)
                .stroke(Color::AccentPressed)
                .bottom_stroke(Color::AccentPressed),
        )
        .disabled(
            Style::new()
                .fill(Color::AccentDisabled)
                .stroke(Color::AccentDisabled)
                .bottom_stroke(Color::AccentDisabled),
        )
}
