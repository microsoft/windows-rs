#![windows_subsystem = "windows"]

//! A feed of messages of different lengths, written outside windows-ui: a virtualized layout that
//! builds only the rows that can be seen and keeps the height of each row it has measured across
//! views, so rows keep their places when a view declares the layout again. Everything here uses
//! the public API, as another crate would.
//!
//! Rows not yet measured are given an estimated height. Scrolling down from the top measures
//! rows as they come into view, so what is on screen does not move. Rows above the view that
//! are measured later, after jumping past them, move what is below them.

use std::ops::Range;
#[cfg(test)]
use std::time::Duration;
use windows_ui::*;

const COUNT: usize = 10_000;
/// The height given to a row that has not been measured.
const ESTIMATE: f32 = 80.0;
const STATUS_PADDING: f32 = 12.0;

const WORDS: [&str; 12] = [
    "layout", "measure", "arrange", "window", "frame", "row", "message", "height", "scroll",
    "view", "text", "update",
];

/// The text of a message: one to five sentences.
fn text(index: usize) -> String {
    let sentences = 1 + index * 7 % 5;
    let mut text = String::new();
    for sentence in 0..sentences {
        let words = 4 + (index + sentence) * 5 % 7;
        for word in 0..words {
            let word = WORDS[(index * 3 + sentence * 5 + word) % WORDS.len()];
            if !text.is_empty() {
                text.push(' ');
            }
            text.push_str(word);
        }
        text.push('.');
    }
    text
}

#[derive(Default)]
struct Messages {
    selected: Option<usize>,
}

#[derive(Clone)]
enum Message {
    Select(usize),
}

impl Component for Messages {
    type Message = Message;

    fn update(&mut self, message: Message, _: &mut Context<Self>) {
        match message {
            Message::Select(index) => self.selected = Some(index),
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let build = cx.builder(|messages: &Self, index: usize, cx| messages.row(index, cx));
        let feed = panel(Feed::new(COUNT, build))
            .role(Role::List)
            .name("Messages");
        let status = match self.selected {
            Some(index) => format!("Message {} of {COUNT}", index + 1),
            None => format!("{COUNT} messages"),
        };
        column()
            .child(scroll_view(feed).height(Length::Fill(1.0)))
            .child(
                row()
                    .padding(STATUS_PADDING)
                    .child(label(status).role(Role::Status)),
            )
            .into()
    }
}

impl Messages {
    fn row(&self, index: usize, cx: &ViewContext<Self>) -> Element {
        let selected = self.selected == Some(index);
        let mut row = column()
            .key(index)
            .padding(8.0)
            .spacing(2.0)
            .role(Role::ListItem)
            .name(format!("Message {}", index + 1))
            .selected(selected)
            .hover(Style::new().fill(Color::SubtleFillHover))
            .on_click(cx.message(Message::Select(index)))
            .child(label(format!("#{}", index + 1)).size(12.0))
            .child(label(text(index)).wrap());
        if selected {
            row = row.style(Style::new().fill(Color::SubtleFillSelected));
        }
        row.into()
    }
}

/// Stacks rows of different heights and builds only those that can be seen.
struct Feed {
    count: usize,
    build: Builder<usize>,
    /// The height of each row at `width`, once measured. Kept across views.
    heights: Vec<Option<f32>>,
    width: f32,
    /// The rows built since the view last declared the feed.
    built: Option<Range<usize>>,
}

impl Feed {
    fn new(count: usize, build: Builder<usize>) -> Self {
        Self {
            count,
            build,
            heights: vec![None; count],
            width: f32::NAN,
            built: None,
        }
    }

    fn height(&self, index: usize) -> f32 {
        self.heights[index].unwrap_or(ESTIMATE)
    }

    /// Measured heights are for one width; text wraps differently at another. A vertical scroll
    /// view measures and arranges the feed at one width, so the heights survive scrolling and
    /// views. A parent that measured it at several widths each frame would discard them each time.
    fn set_width(&mut self, width: f32) {
        if width != self.width {
            self.width = width;
            self.heights.fill(None);
        }
    }

    /// Records the height of each row built, measured at `width`, and returns whether any
    /// changed.
    fn record(&mut self, width: f32, mut measure: impl FnMut(usize, f32) -> f32) -> bool {
        let mut changed = false;
        for (child, index) in self.built.clone().unwrap_or_default().enumerate() {
            let height = Some(measure(child, width));
            changed |= self.heights[index] != height;
            self.heights[index] = height;
        }
        changed
    }
}

impl Layout for Feed {
    type Child = ();
    const BUILDS: bool = true;

    /// Takes the rows and builder of the new view and keeps the heights measured, since rows
    /// keep their text. The rows are built again, since what they show can change.
    fn update(&mut self, new: Self) {
        self.count = new.count;
        self.build = new.build;
        self.heights.resize(new.count, None);
        self.built = None;
    }

    fn measure(&mut self, width: f32, children: &mut Measure) -> Vector2 {
        self.set_width(width);
        if self
            .built
            .as_ref()
            .is_some_and(|built| built.len() == children.len())
        {
            self.record(width, |child, width| children.measure(child, width).y);
        }
        let total = (0..self.count).map(|index| self.height(index)).sum();
        Vector2::new(width, total)
    }

    fn arrange(&mut self, size: Vector2, children: &mut Arrange) {
        self.set_width(size.x);
        let visible = children.visible();
        let (mut first, mut top) = (self.count, 0.0);
        let mut last = self.count;
        let mut y = 0.0;
        for index in 0..self.count {
            let bottom = y + self.height(index);
            if first == self.count && bottom > visible.top {
                (first, top) = (index, y);
            }
            if y >= visible.bottom {
                last = index;
                break;
            }
            y = bottom;
        }
        let range = if visible.height() > 0.0 {
            first.min(last)..last
        } else {
            0..0
        };
        if self.built.as_ref() != Some(&range) {
            let rows: Vec<_> = range
                .clone()
                .map(|index| children.build(&self.build, index))
                .collect();
            children.rebuild(rows);
            self.built = Some(range.clone());
        }
        // Rows measured here for the first time can move the rows below them and change which
        // rows can be seen, so the feed is laid out again until every row in view is measured.
        if self.record(size.x, |child, width| children.measure(child, width).y) {
            children.request_frame();
        }
        for (child, index) in range.enumerate() {
            let height = self.height(index);
            children.place(child, Rect::from_xywh(0.0, top, size.x, height));
            top += height;
        }
    }
}

fn main() -> Result<()> {
    Application::new("Feed")
        .size(600.0, 700.0)
        .run(Messages::default())
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_ui::testing::*;

    fn feed() -> Harness<Messages> {
        Harness::new(Messages::default()).size(480.0, 440.0)
    }

    fn message(index: usize) -> Query {
        Query::name(&format!("Message {}", index + 1))
    }

    fn rows(harness: &Harness<Messages>) -> Vec<Found> {
        harness.find_all(&Query::role(Role::ListItem))
    }

    /// The rows built reach the bottom of the view.
    fn assert_filled(harness: &Harness<Messages>) {
        let rows = rows(harness);
        let bottom = harness.find(Query::role(Role::Status)).bounds().top - STATUS_PADDING;
        assert!(
            rows.last().unwrap().bounds().bottom >= bottom,
            "{bottom} {rows:?}"
        );
    }

    #[test]
    fn only_the_rows_in_view_are_built_and_they_do_not_overlap() {
        let harness = feed();
        let rows = rows(&harness);
        assert!((3..=20).contains(&rows.len()), "{} rows built", rows.len());
        assert!(harness.try_find(message(COUNT - 1)).is_none());
        assert_filled(&harness);
        for pair in rows.windows(2) {
            assert_eq!(pair[0].bounds().bottom, pair[1].bounds().top, "{pair:?}");
        }
        let heights: Vec<_> = rows.iter().map(|row| row.bounds().height()).collect();
        assert!(
            heights.iter().any(|&height| height != heights[0]),
            "{heights:?}"
        );
    }

    #[test]
    fn rows_keep_their_places_when_the_view_is_declared_again() {
        let mut harness = feed();
        for _ in 0..12 {
            harness.wheel(Query::name("Messages"), -5.0);
            harness.advance(Duration::from_millis(500));
            assert_filled(&harness);
        }
        let rows = rows(&harness);
        let row = rows.iter().find(|row| row.is_visible()).unwrap();
        let (name, bounds) = (row.name().to_string(), row.bounds());
        assert!(harness.try_find(message(0)).is_none());
        harness.click(Query::name(&name));
        assert_eq!(harness.find(Query::name(&name)).bounds(), bounds);
        assert_eq!(harness.find(Query::name(&name)).selected(), Some(true));
    }
}
