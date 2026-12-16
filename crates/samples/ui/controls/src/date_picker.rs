//! A calendar date picker: a button showing the chosen date that opens a calendar flyout, as in
//! WinUI. The flyout is a controlled popup, so changing months keeps it open and choosing a day
//! closes it. The calendar is one Tab stop: only the focused day takes focus, and the arrow keys
//! and Page Up and Page Down move that day and focus with it.

use crate::date::*;
use crate::style::*;
use windows_ui::*;

pub struct DatePicker {
    pub date: Option<Date>,
    header: String,
    today: Date,
    open: bool,
    /// The day that holds the calendar's focus; its month is the one shown.
    focus: Date,
    day: FocusHandle,
}

#[derive(Clone)]
pub enum DatePickerMessage {
    Open(bool),
    Pick(Date),
    /// Moves the focused day by this many days.
    Move(i64),
    /// Moves the focused day by this many months, keeping focus where it is unless `focus`.
    Month(i32, bool),
}

impl DatePicker {
    pub fn new(header: impl Into<String>) -> Self {
        let today = Date::today();
        Self {
            date: None,
            header: header.into(),
            today,
            open: false,
            focus: today,
            day: FocusHandle::new(),
        }
    }
}

impl Component for DatePicker {
    type Message = DatePickerMessage;

    fn update(&mut self, message: DatePickerMessage, cx: &mut Context<Self>) {
        match message {
            DatePickerMessage::Open(open) => {
                self.open = open;
                if open {
                    self.focus = self.date.unwrap_or(self.today);
                    cx.focus(&self.day);
                }
            }
            DatePickerMessage::Pick(date) => {
                self.date = Some(date);
                self.open = false;
            }
            DatePickerMessage::Move(days) => {
                self.focus = self.focus.add_days(days);
                cx.focus(&self.day);
            }
            DatePickerMessage::Month(months, focus) => {
                self.focus = self.focus.add_months(months);
                if focus {
                    cx.focus(&self.day);
                }
            }
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let text = self.date.map(Date::short);
        let shown = match &text {
            Some(text) => label(text.clone()),
            None => label("Pick a date").color(Color::TextSecondary),
        };
        let anchor = raised(row().spacing(8.0))
            .min_width(140.0)
            .on_click(Callback::new(|()| {}))
            .child(shown.width(Length::Fill(1.0)))
            .child(icon('\u{E787}').size(14.0));
        let calendar = Calendar {
            focus: self.focus,
            today: self.today,
            selected: self.date,
            day: self.day.clone(),
            pick: cx.callback(DatePickerMessage::Pick),
            step: cx.callback(DatePickerMessage::Move),
            month: cx.callback(|(months, focus)| DatePickerMessage::Month(months, focus)),
        };
        let picker = popup_with(anchor, move || calendar.view())
            .open(self.open, cx.callback(DatePickerMessage::Open))
            .role(Role::ComboBox)
            .name(self.header.clone())
            .value(text.unwrap_or_default());
        column()
            .spacing(4.0)
            .child(label(self.header.clone()))
            .child(picker)
            .into()
    }
}

/// What the open flyout needs, captured so it is built only while open.
struct Calendar {
    focus: Date,
    today: Date,
    selected: Option<Date>,
    day: FocusHandle,
    pick: Callback<Date>,
    step: Callback<i64>,
    month: Callback<(i32, bool)>,
}

impl Calendar {
    fn view(self) -> Element {
        let first = Date::new(self.focus.year, self.focus.month, 1);
        let start = first.add_days(-(first.weekday() as i64));
        let month = |months: i32, glyph: char, name: &str| {
            let callback = self.month.clone();
            subtle(row())
                .width(Length::Fixed(32.0))
                .height(Length::Fixed(32.0))
                .name(name.to_string())
                .on_click(Callback::new(move |()| callback.call((months, false))))
                .child(icon(glyph).size(12.0))
        };
        let header = row()
            .align(Align::Center)
            .child(
                label(format!(
                    "{} {}",
                    MONTHS[self.focus.month as usize - 1],
                    self.focus.year
                ))
                .width(Length::Fill(1.0)),
            )
            .child(month(-1, '\u{E70E}', "Previous month"))
            .child(month(1, '\u{E70D}', "Next month"));

        let mut days = grid().columns([Length::Fixed(40.0); 7]).rows(
            [Length::Fixed(32.0)]
                .into_iter()
                .chain([Length::Fixed(40.0); 6]),
        );
        for (column, name) in WEEKDAYS.iter().enumerate() {
            days = days.cell(
                0,
                column,
                row()
                    .justify(Align::Center)
                    .align(Align::Center)
                    .child(label(&name[..2]).size(12.0).color(Color::TextSecondary)),
            );
        }
        for cell in 0..42 {
            let date = start.add_days(cell);
            days = days.cell(cell as usize / 7 + 1, cell as usize % 7, self.day(date));
        }
        let (step, month) = (self.step.clone(), self.month.clone());
        let by = move |days: i64| {
            let step = step.clone();
            Callback::new(move |()| step.call(days))
        };
        let page = move |months: i32| {
            let month = month.clone();
            Callback::new(move |()| month.call((months, true)))
        };
        let days = days
            .on_key(VirtualKey::Left, by(-1))
            .on_key(VirtualKey::Right, by(1))
            .on_key(VirtualKey::Up, by(-7))
            .on_key(VirtualKey::Down, by(7))
            .on_key(VirtualKey::PageUp, page(-1))
            .on_key(VirtualKey::PageDown, page(1));
        surface(column().spacing(4.0))
            .child(header)
            .child(days)
            .into()
    }

    fn day(&self, date: Date) -> Stack {
        let focused = date == self.focus;
        let mut day = subtle(row())
            .width(Length::Fill(1.0))
            .height(Length::Fill(1.0))
            .corner_radius(20.0)
            .name(date.long())
            .focusable(focused)
            .on_click({
                let pick = self.pick.clone();
                Callback::new(move |()| pick.call(date))
            });
        if focused {
            day = day.focus_handle(&self.day);
        }
        let mut text = label(date.day.to_string());
        if date.month != self.focus.month {
            text = text.color(Color::TextSecondary);
        }
        if date == self.today {
            day = day
                .style(
                    Style::new()
                        .fill(Color::Accent)
                        .foreground(Color::TextOnAccent),
                )
                .hover(Style::new().fill(Color::AccentHover))
                .pressed(Style::new().fill(Color::AccentPressed));
            text = text.color(Color::TextOnAccent);
        } else if Some(date) == self.selected {
            day = day.style(
                Style::new()
                    .fill(Color::SubtleFillPressed)
                    .stroke(Color::Accent),
            );
        }
        day.child(text)
    }
}
