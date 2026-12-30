use super::*;

/// How serious an [`info_bar`]'s message is, which sets its icon and colors.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Severity {
    Informational,
    Success,
    Warning,
    /// Read by assistive technology at once rather than after what it is reading.
    Error,
}

/// An inline message about the state of the application. Created with [`info_bar`].
pub struct InfoBar {
    frame: Frame,
    severity: Severity,
    title: String,
    message: String,
    action: Option<(String, Callback<()>)>,
    on_close: Option<Callback<()>>,
}

/// Creates an info bar, as in WinUI: an inline message with a severity, a title, and an optional
/// action and close button. It is shown while declared, so closing it means removing it.
/// Assistive technology reads it when it appears, at once for an error.
pub fn info_bar(
    severity: Severity,
    title: impl Into<String>,
    message: impl Into<String>,
) -> InfoBar {
    InfoBar {
        frame: Frame::default(),
        severity,
        title: title.into(),
        message: message.into(),
        action: None,
        on_close: None,
    }
}

impl InfoBar {
    /// Adds a button that runs `callback`, after the message.
    pub fn action(mut self, text: impl Into<String>, callback: Callback<()>) -> Self {
        self.action = Some((text.into(), callback));
        self
    }

    /// Adds a close button that runs `callback`, which should remove the info bar.
    pub fn on_close(mut self, callback: Callback<()>) -> Self {
        self.on_close = Some(callback);
        self
    }
}

impl Framed for InfoBar {
    fn frame(&mut self) -> &mut Frame {
        &mut self.frame
    }
}

impl From<InfoBar> for Element {
    fn from(value: InfoBar) -> Self {
        let (mark, background, glyph, live) = match value.severity {
            Severity::Informational => (
                Color::Attention,
                Color::AttentionBackground,
                '\u{E946}',
                Politeness::Polite,
            ),
            Severity::Success => (
                Color::Success,
                Color::SuccessBackground,
                '\u{E73E}',
                Politeness::Polite,
            ),
            Severity::Warning => (
                Color::Caution,
                Color::CautionBackground,
                '\u{E7BA}',
                Politeness::Polite,
            ),
            Severity::Error => (
                Color::Critical,
                Color::CriticalBackground,
                '\u{EA39}',
                Politeness::Assertive,
            ),
        };
        let text = label(String::new())
            .span(span(value.title.clone()).semibold())
            .span(span(format!("  {}", value.message)))
            .wrap()
            .width(Length::Fill(1.0));
        let mut bar = row()
            .spacing(12.0)
            .padding_xy(16.0, 6.0)
            .min_height(48.0)
            .align(Align::Center)
            .corner_radius(Metric::CornerRadius)
            .style(
                Style::new()
                    .fill(background)
                    .stroke(Color::SurfaceStroke)
                    .foreground(Color::Text),
            )
            .role(Role::Status)
            .name(format!("{}. {}", value.title, value.message))
            .live(live)
            .child(icon(glyph).size(16.0).color(mark))
            .child(text);
        if let Some((text, callback)) = value.action {
            bar = bar.child(raised(row()).on_click(callback).child(label(text)));
        }
        if let Some(callback) = value.on_close {
            bar = bar.child(
                subtle(row())
                    .align(Align::Center)
                    .justify(Align::Center)
                    .width(Length::Fixed(32.0))
                    .height(Length::Fixed(32.0))
                    .name("Close")
                    .tooltip("Close")
                    .on_click(callback)
                    .child(icon('\u{E711}').size(12.0)),
            );
        }
        value.frame.apply(bar)
    }
}
