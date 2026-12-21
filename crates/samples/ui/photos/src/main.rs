#![windows_subsystem = "windows"]

//! A photo grid written outside windows-ui: a virtualized layout that builds only the tiles that
//! can be seen, single selection, and arrow, Page, Home, and End keys that move by rows and
//! columns, and a field that goes to a photo by number without taking focus from the field.
//! Everything here uses the public API, as another crate would.

use std::cell::Cell;
use std::ops::Range;
use std::rc::Rc;
use windows_ui::*;

const COUNT: usize = 10_000;
const TILE: f32 = 112.0;

struct Photos {
    count: usize,
    selected: Option<usize>,
    opened: Option<usize>,
    /// The text of the `Go to photo` field.
    go_to: String,
    /// The tile that holds keyboard focus: the selected one, or the first.
    tile: FocusHandle,
    /// What the layout found at its last arrangement, so keys can move by rows and pages.
    shape: Rc<Cell<Shape>>,
}

/// The grid's columns and the whole rows that can be seen.
#[derive(Clone, Copy)]
struct Shape {
    columns: usize,
    rows: usize,
}

impl Default for Shape {
    fn default() -> Self {
        Self {
            columns: 1,
            rows: 1,
        }
    }
}

#[derive(Clone, Copy)]
enum Step {
    Left,
    Right,
    Up,
    Down,
    PageUp,
    PageDown,
    Home,
    End,
}

#[derive(Clone)]
enum Message {
    Select(usize),
    Move(Step),
    Open,
    GoTo(String),
}

impl Photos {
    fn new(count: usize) -> Self {
        Self {
            count,
            selected: None,
            opened: None,
            go_to: String::new(),
            tile: FocusHandle::new(),
            shape: Rc::default(),
        }
    }

    /// The tile that takes focus: the selected one, or the first.
    fn current(&self) -> usize {
        self.selected.unwrap_or(0)
    }

    fn step(&self, step: Step) -> usize {
        let Shape { columns, rows } = self.shape.get();
        let (current, last) = (self.current(), self.count.saturating_sub(1));
        let page = columns * rows;
        let (column, row_start) = (current % columns, current - current % columns);
        match step {
            Step::Left if column > 0 => current - 1,
            Step::Right if column + 1 < columns => (current + 1).min(last),
            Step::Left | Step::Right => current,
            Step::Up => current.checked_sub(columns).unwrap_or(current),
            Step::Down if current + columns <= last => current + columns,
            // From the next to last row, go to the last tile, as Explorer does.
            Step::Down if row_start + columns <= last => last,
            Step::Down => current,
            Step::PageUp => current.checked_sub(page).unwrap_or(column),
            Step::PageDown => (current + page).min(last),
            Step::Home => 0,
            Step::End => last,
        }
    }
}

impl Component for Photos {
    type Message = Message;

    fn update(&mut self, message: Message, cx: &mut Context<Self>) {
        match message {
            Message::Select(index) => self.selected = Some(index),
            Message::Move(step) => self.selected = Some(self.step(step)),
            Message::Open => self.opened = Some(self.current()),
            Message::GoTo(text) => {
                let number = text.trim().parse::<usize>().ok();
                self.go_to = text;
                // Focus stays in the field, so typing can continue.
                if let Some(number) = number.filter(|number| (1..=self.count).contains(number)) {
                    self.selected = Some(number - 1);
                    cx.reveal(&self.tile);
                }
                return;
            }
        }
        if self.count > 0 {
            cx.focus(&self.tile);
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let build = cx.builder(|photos: &Self, index: usize, cx| photos.tile(index, cx));
        let grid = Grid {
            count: self.count,
            pinned: self.current(),
            build,
            shape: self.shape.clone(),
            built: None,
        };
        let key = |step| cx.message(Message::Move(step));
        let grid = panel(grid)
            .role(Role::List)
            .name("Photos")
            .on_key(VirtualKey::Left, key(Step::Left))
            .on_key(VirtualKey::Right, key(Step::Right))
            .on_key(VirtualKey::Up, key(Step::Up))
            .on_key(VirtualKey::Down, key(Step::Down))
            .on_key(VirtualKey::PageUp, key(Step::PageUp))
            .on_key(VirtualKey::PageDown, key(Step::PageDown))
            .on_key(VirtualKey::Home, key(Step::Home))
            .on_key(VirtualKey::End, key(Step::End))
            .on_key(VirtualKey::Enter, cx.message(Message::Open));
        let status = match (self.selected, self.opened) {
            (_, Some(opened)) => format!("Opened photo {}", opened + 1),
            (Some(selected), None) => format!("Photo {} of {}", selected + 1, self.count),
            (None, None) => format!("{} photos", self.count),
        };
        column()
            .child(scroll_view(grid).height(Length::Fill(1.0)))
            .child(
                row()
                    .padding(12.0)
                    .spacing(12.0)
                    .child(
                        text_field(self.go_to.clone())
                            .name("Go to photo")
                            .placeholder("Go to photo")
                            .width(Length::Fixed(120.0))
                            .on_change(cx.callback(Message::GoTo)),
                    )
                    .child(label(status).role(Role::Status)),
            )
            .into()
    }
}

impl Photos {
    fn tile(&self, index: usize, cx: &ViewContext<Self>) -> Element {
        let selected = self.selected == Some(index);
        let current = index == self.current();
        let swatch = column()
            .height(Length::Fill(1.0))
            .corner_radius(4.0)
            .style(Style::new().fill(hue(index)));
        let mut tile = column()
            .key(index)
            .padding(6.0)
            .spacing(4.0)
            .corner_radius(6.0)
            .role(Role::ListItem)
            .name(format!("Photo {}", index + 1))
            .selected(selected)
            .position_in_set(index, self.count)
            .focusable(current)
            .hover(Style::new().fill(Color::SubtleFillHover))
            .pressed(Style::new().fill(Color::SubtleFillPressed))
            .on_click(cx.message(Message::Select(index)))
            .child(swatch)
            .child(label(format!("{}", index + 1)).size(12.0));
        if selected {
            tile = tile.style(
                Style::new()
                    .fill(Color::SubtleFillSelected)
                    .stroke(Color::Accent),
            );
        }
        if current {
            tile = tile.focus_handle(&self.tile);
        }
        tile.into()
    }
}

/// A color per photo, so tiles can be told apart.
fn hue(index: usize) -> Color {
    let h = (index * 37 % 360) as f32 / 60.0;
    let x = 1.0 - (h % 2.0 - 1.0).abs();
    let (r, g, b) = match h as u32 {
        0 => (1.0, x, 0.0),
        1 => (x, 1.0, 0.0),
        2 => (0.0, 1.0, x),
        3 => (0.0, x, 1.0),
        4 => (x, 0.0, 1.0),
        _ => (1.0, 0.0, x),
    };
    let channel = |c: f32| (64.0 + c * 160.0) as u8;
    Color::rgb(channel(r), channel(g), channel(b))
}

/// Lays tiles out in rows as wide as the panel and builds only the rows that can be seen, plus
/// the tile that holds focus, so a focus request finds it wherever it is and scrolls it into view.
struct Grid {
    count: usize,
    pinned: usize,
    build: Builder<usize>,
    shape: Rc<Cell<Shape>>,
    /// The tiles built, in order, and the columns they were placed in.
    built: Option<(Vec<usize>, usize)>,
}

impl Grid {
    fn columns(width: f32) -> usize {
        ((width / TILE) as usize).max(1)
    }

    fn visible(&self, columns: usize, visible: Rect) -> Range<usize> {
        if visible.height() <= 0.0 {
            return 0..0;
        }
        let first = (visible.top / TILE) as usize * columns;
        let last = (visible.bottom / TILE).ceil() as usize * columns;
        first.min(self.count)..last.min(self.count)
    }
}

impl Layout for Grid {
    type Child = ();
    const BUILDS: bool = true;

    fn measure(&mut self, width: f32, _: &mut Measure) -> Vector2 {
        let columns = Self::columns(width);
        let rows = self.count.div_ceil(columns);
        Vector2::new(columns as f32 * TILE, rows as f32 * TILE)
    }

    fn arrange(&mut self, size: Vector2, children: &mut Arrange) {
        let columns = Self::columns(size.x);
        let visible = children.visible();
        if visible.height() > 0.0 {
            let rows = ((visible.height() / TILE) as usize).max(1);
            self.shape.set(Shape { columns, rows });
        }
        let range = self.visible(columns, visible);
        let mut tiles: Vec<usize> = range.collect();
        if self.pinned < self.count && !tiles.contains(&self.pinned) {
            let at = tiles.partition_point(|&index| index < self.pinned);
            tiles.insert(at, self.pinned);
        }
        if self.built.as_ref() != Some(&(tiles.clone(), columns)) {
            let elements: Vec<_> = tiles
                .iter()
                .map(|&index| children.build(&self.build, index))
                .collect();
            children.rebuild(elements);
            self.built = Some((tiles, columns));
        }
        let (tiles, _) = self.built.as_ref().unwrap();
        for (child, &index) in tiles.iter().enumerate() {
            let (row, column) = (index / columns, index % columns);
            children.measure(child, TILE);
            let at = Rect::from_xywh(column as f32 * TILE, row as f32 * TILE, TILE, TILE);
            children.place(child, at);
        }
    }
}

fn main() -> Result<()> {
    Application::new("Photos")
        .size(800.0, 600.0)
        .run(Photos::new(COUNT))
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_ui::testing::*;

    fn photos() -> Harness<Photos> {
        // Four columns of 112 fit in 480 with room for a scroll bar; three rows in about 400.
        Harness::new(Photos::new(COUNT)).size(480.0, 440.0)
    }

    fn photo(index: usize) -> Query {
        Query::name(&format!("Photo {}", index + 1))
    }

    fn built(harness: &Harness<Photos>) -> usize {
        harness.find_all(&Query::role(Role::ListItem)).len()
    }

    fn focused(harness: &Harness<Photos>) -> String {
        harness.focused().unwrap().name().to_string()
    }

    #[test]
    fn only_the_tiles_in_view_are_built() {
        let harness = photos();
        let built = built(&harness);
        assert!((8..=24).contains(&built), "{built} tiles built");
        assert!(harness.try_find(photo(COUNT - 1)).is_none());
    }

    #[test]
    fn arrow_keys_move_by_columns_and_rows() {
        let mut harness = photos();
        assert_eq!(focused(&harness), "Photo 1");
        harness.key(VirtualKey::Right);
        assert_eq!(focused(&harness), "Photo 2");
        let columns = harness.component().shape.get().columns;
        harness.key(VirtualKey::Down);
        assert_eq!(harness.component().selected, Some(1 + columns));
        assert_eq!(focused(&harness), format!("Photo {}", 2 + columns));
        assert_eq!(harness.find(photo(1 + columns)).selected(), Some(true));
        assert_eq!(harness.find(photo(1)).selected(), Some(false));
        // Left stops at the start of a row.
        harness.key(VirtualKey::Home);
        harness.key(VirtualKey::Left);
        assert_eq!(harness.component().selected, Some(0));
    }

    #[test]
    fn keys_reveal_tiles_that_were_not_built() {
        let mut harness = photos();
        harness.key(VirtualKey::End);
        let last = harness.find(photo(COUNT - 1));
        assert!(last.is_focused() && last.is_visible(), "{last:?}");
        assert!(harness.try_find(photo(0)).is_none());
        let built = built(&harness);
        assert!(built <= 25, "{built} tiles built");

        harness.key(VirtualKey::PageUp);
        let selected = harness.component().selected.unwrap();
        assert!(selected < COUNT - 1);
        assert!(harness.find(photo(selected)).is_visible());
        harness.key(VirtualKey::Home);
        assert!(harness.find(photo(0)).is_visible());
    }

    #[test]
    fn the_selection_stays_built_when_scrolled_away() {
        let mut harness = photos();
        harness.click(photo(2));
        assert_eq!(focused(&harness), "Photo 3");
        for _ in 0..10 {
            harness.wheel(Query::name("Photos"), -5.0);
        }
        let kept = harness.find(photo(2));
        assert!(kept.is_focused() && !kept.is_visible(), "{kept:?}");
        harness.key(VirtualKey::Right);
        assert!(harness.find(photo(3)).is_visible());
    }

    #[test]
    fn enter_opens_and_assistive_technology_selects() {
        let mut harness = photos();
        harness.invoke(photo(5));
        assert_eq!(harness.component().selected, Some(5));
        harness.key(VirtualKey::Enter);
        harness.find(Query::name("Opened photo 6"));
    }

    #[test]
    fn tiles_report_their_position_among_all_photos() {
        let mut harness = photos();
        assert_eq!(harness.find(photo(0)).position(), Some((1, COUNT)));
        harness.key(VirtualKey::End);
        assert_eq!(
            harness.find(photo(COUNT - 1)).position(),
            Some((COUNT, COUNT))
        );
    }

    #[test]
    fn going_to_a_photo_reveals_it_and_keeps_focus_in_the_field() {
        let mut harness = photos();
        harness.click(Query::name("Go to photo"));
        harness.type_text("5000");
        assert_eq!(harness.component().selected, Some(4999));
        let photo = harness.find(photo(4999));
        assert!(photo.is_visible() && !photo.is_focused(), "{photo:?}");
        assert_eq!(focused(&harness), "Go to photo");
        // A number out of range leaves the selection alone.
        harness.type_text("0");
        assert_eq!(harness.component().selected, Some(4999));
    }
}
