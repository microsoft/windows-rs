//! A frame as a list of drawing commands. Painting records one, and [`Scene::draw`] draws only what
//! differs from the last frame, so nothing else reports what it changed.

use super::*;
use layout::is_empty;
use paint::{inflate, shadows_reach};
use std::sync::Arc;

#[cfg(test)]
thread_local! {
    pub(crate) static VISITS: Cell<usize> = const { Cell::new(0) };
    pub(crate) static COMPARES: Cell<usize> = const { Cell::new(0) };
}

/// Disjoint rectangles in device pixels, empty to keep the current pixels, `None` for a full draw.
pub(crate) type Damage = Option<Vec<[i32; 4]>>;

/// A frame's commands. Text and drawings are released once drawn, leaving what identifies them.
#[derive(Default)]
pub(crate) struct Scene {
    commands: RefCell<Vec<Command>>,
    clip: Cell<Rect>,
    /// Device pixels per device-independent pixel.
    scale: f32,
}

struct Command {
    draw: Draws,
    /// The clip in effect, including a clip command's own.
    clip: Rect,
    /// The whole pixels where the command can draw.
    ink: Rect,
    /// The next command, past all children for a clip.
    end: usize,
}

type Ranges = Vec<(Range<usize>, Rgba)>;

enum Draws {
    Clear(Rgba),
    Fill(Rect, f32, Rgba),
    Ellipse(Vector2, Vector2, Rgba),
    Shadow(Rect, f32, f32, Rgba),
    Stroke(Rect, f32, f32, Rgba),
    Clip(Rect),
    Text(Vector2, LineId, Rgba, Ranges, Option<Rc<TextLine>>),
    Image(ImageSource, Rect),
    Polyline(Vec<Vector2>, f32, Rgba),
    Polygon(Vec<Vector2>, Rgba),
    /// An image a drawing kept, with what identifies its content.
    Kept(Rect, u64, Option<Box<dyn Fn(&Surface)>>),
}

impl PartialEq for Command {
    fn eq(&self, other: &Self) -> bool {
        #[cfg(test)]
        COMPARES.set(COMPARES.get() + 1);
        use Draws::*;
        self.clip == other.clip
            && match (&self.draw, &other.draw) {
                (Clear(a), Clear(b)) => a == b,
                (Fill(a, b, c), Fill(d, e, f)) => (a, b, c) == (d, e, f),
                (Ellipse(a, b, c), Ellipse(d, e, f)) => (a, b, c) == (d, e, f),
                (Shadow(a, b, c, d), Shadow(e, f, g, h)) => (a, b, c, d) == (e, f, g, h),
                (Stroke(a, b, c, d), Stroke(e, f, g, h)) => (a, b, c, d) == (e, f, g, h),
                (Clip(a), Clip(b)) => a == b,
                (Text(a, b, c, d, _), Text(e, f, g, h, _)) => (a, b, c, d) == (e, f, g, h),
                (Image(a, b), Image(c, d)) => Arc::ptr_eq(&a.0, &c.0) && b == d,
                (Polyline(a, b, c), Polyline(d, e, f)) => (a, b, c) == (d, e, f),
                (Polygon(a, b), Polygon(c, d)) => (a, b) == (c, d),
                (Kept(a, b, _), Kept(c, d, _)) => (a, b) == (c, d),
                _ => false,
            }
    }
}

impl Draws {
    /// Where this can draw within `clip`.
    fn ink(&self, clip: Rect, scale: f32) -> Rect {
        let around = |points: &[Vector2], reach: f32| {
            let mut rect = Rect::new(f32::MAX, f32::MAX, f32::MIN, f32::MIN);
            for p in points {
                rect = Rect::new(
                    rect.left.min(p.x),
                    rect.top.min(p.y),
                    rect.right.max(p.x),
                    rect.bottom.max(p.y),
                );
            }
            inflate(rect, reach)
        };
        // Drawings can give a rectangle a negative size.
        let within = |rect: &Rect, reach: f32| {
            let corners = [
                Vector2::new(rect.left, rect.top),
                Vector2::new(rect.right, rect.bottom),
            ];
            around(&corners, reach)
        };
        let ink = match self {
            Self::Clear(_) | Self::Clip(_) => clip,
            Self::Fill(rect, ..) => within(rect, 0.0),
            Self::Image(_, rect) | Self::Kept(rect, ..) => *rect,
            Self::Ellipse(center, radii, _) => Rect::new(
                center.x - radii.x,
                center.y - radii.y,
                center.x + radii.x,
                center.y + radii.y,
            ),
            Self::Shadow(rect, _, deviation, _) => inflate(*rect, shadows_reach(*deviation)),
            Self::Stroke(rect, _, width, _) => within(rect, width / 2.0),
            // Hinting and ClearType can reach a pixel beyond the outlines.
            Self::Text(origin, .., line) => match line.as_ref().unwrap().ink() {
                Some(ink) => inflate(ink.offset(origin.x, origin.y), 1.0 / scale),
                None => Rect::default(),
            },
            // A miter join is cut five widths from its corner, where it is a width across.
            Self::Polyline(points, width, _) => around(points, width * 5.05),
            Self::Polygon(points, _) => around(points, 0.0),
        };
        // Clips keep the whole of a pixel their edge rounds to, so compare whole pixels.
        let pixels = |rect: Rect| {
            Rect::new(
                (rect.left * scale).floor() / scale,
                (rect.top * scale).floor() / scale,
                (rect.right * scale).ceil() / scale,
                (rect.bottom * scale).ceil() / scale,
            )
        };
        if is_empty(ink) {
            return Rect::default();
        }
        intersect(pixels(ink), pixels(clip))
    }
}

/// How far to look for where two lists agree again.
const RESYNC: usize = 64;

impl Scene {
    pub fn new(window: Rect, scale: f32) -> Self {
        Self {
            commands: RefCell::default(),
            clip: Cell::new(window),
            scale,
        }
    }

    /// Where each text can draw.
    #[cfg(test)]
    pub fn text_inks(&self) -> Vec<Rect> {
        let commands = self.commands.borrow();
        let texts = commands
            .iter()
            .filter(|c| matches!(c.draw, Draws::Text(..)));
        texts.map(|c| c.ink).collect()
    }

    /// The part of the window that drawing is clipped to.
    pub fn visible(&self) -> Rect {
        self.clip.get()
    }

    /// Records a command unless none of it is visible.
    fn push(&self, draw: Draws) {
        let clip = self.clip.get();
        let ink = draw.ink(clip, self.scale);
        if !is_empty(ink) {
            let mut commands = self.commands.borrow_mut();
            let end = commands.len() + 1;
            commands.push(Command {
                draw,
                clip,
                ink,
                end,
            });
        }
    }

    pub fn text(
        &self,
        origin: Vector2,
        line: &Rc<TextLine>,
        color: Rgba,
        ranges: &[(Range<usize>, Rgba)],
    ) {
        let (id, line) = (line.id(), Some(Rc::clone(line)));
        self.push(Draws::Text(origin, id, color, ranges.to_vec(), line));
    }

    pub fn kept(&self, rect: Rect, id: u64, draw: impl Fn(&Surface) + 'static) {
        self.push(Draws::Kept(rect, id, Some(Box::new(draw))));
    }

    pub fn clear(&self, color: Rgba) {
        self.push(Draws::Clear(color));
    }

    pub fn fill(&self, rect: Rect, radius: f32, color: Rgba) {
        self.push(Draws::Fill(rect, radius, color));
    }

    pub fn ellipse(&self, center: Vector2, radii: Vector2, color: Rgba) {
        self.push(Draws::Ellipse(center, radii, color));
    }

    pub fn shadow(&self, rect: Rect, radius: f32, deviation: f32, color: Rgba) {
        self.push(Draws::Shadow(rect, radius, deviation, color));
    }

    pub fn stroke(&self, rect: Rect, radius: f32, width: f32, color: Rgba) {
        self.push(Draws::Stroke(rect, radius, width, color));
    }

    /// Clips what `draw` draws to a rectangle. Does not call it if none of that is visible.
    pub fn clip(&self, rect: Rect, draw: &mut dyn FnMut()) {
        let visible = intersect(self.clip.get(), rect);
        if is_empty(visible) {
            return;
        }
        let outer = self.clip.replace(visible);
        let start = self.commands.borrow().len();
        self.push(Draws::Clip(rect));
        draw();
        let mut commands = self.commands.borrow_mut();
        let end = commands.len();
        commands[start].end = end;
        self.clip.set(outer);
    }

    pub fn image(&self, source: &ImageSource, rect: Rect) {
        self.push(Draws::Image(source.clone(), rect));
    }

    pub fn polyline(&self, points: impl Iterator<Item = Vector2>, width: f32, color: Rgba) {
        self.push(Draws::Polyline(points.collect(), width, color));
    }

    pub fn polygon(&self, points: impl Iterator<Item = Vector2>, color: Rgba) {
        self.push(Draws::Polygon(points.collect(), color));
    }

    /// Draws the frame. Given the frame on screen, draws only the pixels that differ from it and
    /// returns the rectangles holding them, or `None` if it drew everything.
    pub fn draw(&self, last: Option<&Self>, surface: &Surface, pace: bool) -> Damage {
        let mut damage = last.and_then(|last| self.damage(last));
        // An animation needs a submission to pace its next frame even if no pixel changed.
        if pace
            && let Some(rects) = &mut damage
            && rects.is_empty()
        {
            rects.push([0, 0, 1, 1]);
        }
        let mut commands = self.commands.borrow_mut();
        let mut blocks = Vec::new();
        if let Some(rects) = &damage
            && rects.len() > 4
        {
            blocks = index_blocks(&commands);
            // Scattered commands can give every block window-sized bounds. Limit the
            // candidate blocks to 16 passes before committing to any clipped draws.
            let mut budget = 16 * blocks.len();
            for &rect in rects {
                let clip = self.clip_rect(rect);
                let hits = blocks
                    .iter()
                    .filter(|(ink, _)| !is_empty(intersect(*ink, clip)))
                    .count();
                if hits > budget {
                    damage = None;
                    break;
                }
                budget -= hits;
            }
        }
        if let Some(rects) = &damage {
            for &rect in rects {
                let clip = self.clip_rect(rect);
                surface.clip(clip, &mut || {
                    play(&commands, 0..commands.len(), surface, Some(clip), &blocks);
                });
            }
        } else {
            play(&commands, 0..commands.len(), surface, None, &[]);
        }
        for command in commands.iter_mut() {
            match &mut command.draw {
                Draws::Text(.., line) => *line = None,
                Draws::Kept(.., draw) => *draw = None,
                _ => {}
            }
        }
        damage
    }

    fn clip_rect(&self, rect: [i32; 4]) -> Rect {
        let [l, t, r, b] = rect.map(|edge| edge as f32 / self.scale);
        Rect::new(l, t, r, b)
    }

    /// The pixels that differ from `last`, or `None` to draw them all. Commands in both lists in
    /// the same order draw the same pixels wherever no other command does.
    fn damage(&self, last: &Self) -> Damage {
        let (old, new) = (last.commands.borrow(), self.commands.borrow());
        let (window, scale) = (self.clip.get(), self.scale);
        if last.clip != self.clip || last.scale != scale {
            return None;
        }
        // Rounding ink out can include a pixel past the buffer at fractional DPI.
        let pixels = |rect: Rect| {
            [
                (rect.left * scale).round().max(0.0) as i32,
                (rect.top * scale).round().max(0.0) as i32,
                (rect.right.min(window.right) * scale).round() as i32,
                (rect.bottom.min(window.bottom) * scale).round() as i32,
            ]
        };
        let area = |[l, t, r, b]: [i32; 4]| i64::from(r - l) * i64::from(b - t);
        let limit = area(pixels(window)) / 2;
        let mut total = 0;
        let mut rects: Vec<[i32; 4]> = Vec::new();
        let (mut i, mut j) = (0, 0);
        while i < old.len() || j < new.len() {
            if let (Some(a), Some(b)) = (old.get(i), new.get(j))
                && a == b
            {
                (i, j) = (i + 1, j + 1);
                continue;
            }
            // Lists of one length usually differ by changed commands, not added ones.
            let (skip, add) = if old.len() - i == new.len() - j {
                (1, 1)
            } else {
                (1..RESYNC)
                    .find_map(|n| {
                        if j < new.len() && old.get(i + n) == Some(&new[j]) {
                            Some((n, 0))
                        } else if i < old.len() && new.get(j + n) == Some(&old[i]) {
                            Some((0, n))
                        } else {
                            None
                        }
                    })
                    .unwrap_or((1, 1))
            };
            let gone = &old[i..(i + skip).min(old.len())];
            let added = &new[j..(j + add).min(new.len())];
            for command in gone.iter().chain(added) {
                let [mut l, mut t, mut r, mut b] = pixels(command.ink);
                if l >= r || t >= b {
                    continue;
                }
                let mut index = 0;
                while index < rects.len() {
                    let [left, top, right, bottom] = rects[index];
                    if l >= right || t >= bottom || r <= left || b <= top {
                        index += 1;
                    } else {
                        // The larger rectangle can reach one we already passed.
                        total -= area(rects.swap_remove(index));
                        l = l.min(left);
                        t = t.min(top);
                        r = r.max(right);
                        b = b.max(bottom);
                        index = 0;
                    }
                }
                // Bound both the search above and the number of clipped replays.
                let rect = [l, t, r, b];
                total += area(rect);
                if rects.len() >= 256 || total > limit {
                    return None;
                }
                rects.push(rect);
            }
            i += gone.len();
            j += added.len();
        }
        Some(rects)
    }
}

/// The smallest rectangle holding both, ignoring an empty one.
fn union(a: Rect, b: Rect) -> Rect {
    if is_empty(a) {
        return b;
    }
    if is_empty(b) {
        return a;
    }
    Rect::new(
        a.left.min(b.left),
        a.top.min(b.top),
        a.right.max(b.right),
        a.bottom.max(b.bottom),
    )
}

const BLOCK: usize = 32;

/// Index consecutive commands even inside a viewport. A missed clip bounds all its children,
/// so skip past its end rather than resuming inside it without the clip.
fn index_blocks(commands: &[Command]) -> Vec<(Rect, usize)> {
    commands
        .chunks(BLOCK)
        .map(|chunk| {
            let mut end = 0;
            let mut ink = Rect::default();
            for command in chunk {
                ink = union(ink, command.ink);
                end = end.max(command.end);
            }
            (ink, end)
        })
        .collect()
}

fn play(
    commands: &[Command],
    range: Range<usize>,
    surface: &Surface,
    damage: Option<Rect>,
    blocks: &[(Rect, usize)],
) {
    let mut index = range.start;
    while index < range.end {
        let mut stop = range.end;
        if let Some(clip) = damage
            && let Some(&(ink, end)) = blocks.get(index / BLOCK)
        {
            if is_empty(intersect(ink, clip)) {
                index = end;
                continue;
            }
            stop = stop.min((index / BLOCK + 1) * BLOCK);
        }
        while index < stop {
            #[cfg(test)]
            VISITS.set(VISITS.get() + 1);
            let command = &commands[index];
            let first_child = index + 1;
            index = command.end;
            if damage.is_some_and(|clip| is_empty(intersect(command.ink, clip))) {
                continue;
            }
            match &command.draw {
                Draws::Clear(color) => surface.clear(*color),
                Draws::Fill(rect, radius, color) => surface.fill(*rect, *radius, *color),
                Draws::Ellipse(center, radii, color) => surface.ellipse(*center, *radii, *color),
                Draws::Shadow(rect, radius, deviation, color) => {
                    surface.shadow(*rect, *radius, *deviation, *color);
                }
                Draws::Stroke(rect, radius, width, color) => {
                    surface.stroke(*rect, *radius, *width, *color);
                }
                Draws::Clip(rect) => surface.clip(*rect, &mut || {
                    play(commands, first_child..command.end, surface, damage, blocks);
                }),
                Draws::Text(origin, _, color, ranges, line) => {
                    surface.text(*origin, line.as_ref().unwrap(), *color, ranges);
                }
                Draws::Image(source, rect) => surface.image(source, *rect),
                Draws::Polyline(points, width, color) => {
                    surface.polyline(points.iter().copied(), *width, *color);
                }
                Draws::Polygon(points, color) => surface.polygon(points.iter().copied(), *color),
                Draws::Kept(.., draw) => draw.as_ref().unwrap()(surface),
            }
        }
    }
}
