use super::*;

/// How far outside an element a focus ring's outer stroke is centered, and its width.
const RING_OFFSET: f32 = 2.0;
const RING_WIDTH: f32 = 2.0;

pub(crate) fn inflate(rect: Rect, amount: f32) -> Rect {
    Rect::new(
        rect.left - amount,
        rect.top - amount,
        rect.right + amount,
        rect.bottom + amount,
    )
}

/// Colors and state shared by every node painted in a frame.
pub(crate) struct Painter<'a> {
    pub surface: &'a Scene,
    /// What drawings draw the images they keep with.
    pub target: &'a Surface<'a>,
    pub palette: &'a ActivePalette,
    pub metrics: &'a Metrics,
    pub input: &'a Input,
    /// The root component, which a field's runs read. `None` once the application has ended.
    pub component: Option<&'a dyn Any>,
    /// Whether the caret is in the shown half of its blink.
    pub caret: bool,
    pub caret_bounds: Cell<Option<Rect>>,
    pub now: Instant,
    /// The window's count of painted frames, including this one.
    pub frame: u64,
    /// Device pixels per device-independent pixel.
    pub scale: f32,
    pub animate: bool,
    /// Earliest paint requested by a drawing or fade, `now` for the next display frame.
    pub repaint: Cell<Option<Instant>>,
}

impl Painter<'_> {
    /// Whether any of a rectangle is visible.
    fn sees(&self, rect: Rect) -> bool {
        !layout::is_empty(intersect(rect, self.surface.visible()))
    }
}

/// The visible area of a retained [`Drawing::viewport`], in local DIPs.
pub struct Viewport<'a> {
    pub(crate) draw: &'a Draw<'a>,
    pub(crate) size: Vector2,
    pub(crate) offset: Vector2,
    pub(crate) pixels: Vector2,
}

impl Viewport<'_> {
    /// Positions the image's top left relative to the element in DIPs. Non-finite offsets
    /// are zero. Moving the image does not resize it.
    pub fn set_offset(&mut self, x: f32, y: f32) {
        let finite = |v: f32| if v.is_finite() { v } else { 0.0 };
        self.offset = Vector2::new(finite(x), finite(y));
    }

    /// Sets the image size in DIPs, rounded to device pixels. Changing the pixel size
    /// redraws the image. Negative or non-finite sizes are zero.
    pub fn set_size(&mut self, width: f32, height: f32) {
        let pixels = |v| (extent(v) * self.scale()).round();
        self.pixels = Vector2::new(pixels(width), pixels(height));
    }

    /// The element's width in DIPs, independent of the image size.
    pub fn width(&self) -> f32 {
        self.size.x
    }

    /// The element's height in DIPs, independent of the image size.
    pub fn height(&self) -> f32 {
        self.size.y
    }

    /// The number of device pixels per DIP.
    pub fn scale(&self) -> f32 {
        self.draw.scale()
    }

    /// The largest image width or height in device pixels.
    pub fn maximum_bitmap_size(&self) -> u32 {
        self.draw.target.maximum_bitmap_size()
    }

    /// The host's time for this frame.
    pub fn now(&self) -> Instant {
        self.draw.now()
    }

    /// Whether the system allows animation, as in [`Draw::animate`].
    pub fn animate(&self) -> bool {
        self.draw.animate()
    }

    /// Requests placement on the next frame.
    pub fn request_frame(&self) {
        self.draw.request_frame();
    }

    /// Requests placement at `when` on the clock of [`Self::now`]. The earliest request wins.
    pub fn request_frame_at(&self, when: Instant) {
        self.draw.request_frame_at(when);
    }
}

/// Paints the content of a [`drawing`]. Coordinates are device-independent pixels from the
/// drawing's top-left corner, and everything drawn is clipped to the drawing's bounds. Lines are
/// centered on their points, so a one-pixel line on whole coordinates covers two half pixels;
/// offset it by half its width for a crisp line.
pub struct Draw<'a> {
    pub(crate) surface: &'a Scene,
    pub(crate) target: &'a Surface<'a>,
    pub(crate) palette: &'a ActivePalette,
    pub(crate) bounds: Rect,
    scale: f32,
    /// The resources the backend kept at the drawing's last paint, dropped unless taken.
    #[cfg_attr(not(windows), expect(dead_code))]
    pub(crate) kept: Cell<Option<Box<DrawingTarget>>>,
    #[cfg_attr(not(windows), expect(dead_code))]
    pub(crate) retained: &'a Retained,
    now: Instant,
    shown: Instant,
    animate: bool,
    pub(crate) repaint: Cell<Option<Instant>>,
}

fn request_paint(repaint: &Cell<Option<Instant>>, when: Instant) {
    if repaint.get().is_none_or(|old| when < old) {
        repaint.set(Some(when));
    }
}

impl Draw<'_> {
    #[cfg(windows)]
    pub(crate) fn paint_local(
        &self,
        surface: &Surface,
        size: Vector2,
        image: Vector2,
        paint: &dyn Fn(&Draw),
    ) {
        let scene = Scene::new(Rect::from_xywh(0.0, 0.0, image.x, image.y), self.scale);
        let local = Draw {
            surface: &scene,
            target: surface,
            bounds: Rect::from_xywh(0., 0., size.x, size.y),
            kept: Cell::new(None),
            repaint: Cell::new(None),
            ..*self
        };
        paint(&local);
        self.repaint.set(local.repaint.get());
        scene.draw(None, surface, false);
    }

    /// The host's time for this frame.
    pub fn now(&self) -> Instant {
        self.now
    }

    /// The time since this drawing was first painted, for animations that start when it appears.
    pub fn elapsed(&self) -> Duration {
        self.now.saturating_duration_since(self.shown)
    }

    /// Whether the system allows animation. With animation off, draw a still image instead of
    /// moving content that only decorates; [`Draw::request_frame`] does not check this.
    pub fn animate(&self) -> bool {
        self.animate
    }

    /// The number of device pixels per device-independent pixel.
    pub fn scale(&self) -> f32 {
        self.scale
    }

    /// Requests another paint without rebuilding the view or layout. Call on each frame to
    /// keep drawing animated content. This is independent of the system's animation preference.
    /// Fully clipped drawings are not called. Hiding a window or sizing it to zero suspends
    /// these requests until it is shown with a nonzero size.
    /// On Windows, native window movement pauses these frames.
    pub fn request_frame(&self) {
        self.repaint.set(Some(self.now));
    }

    /// Like [`Self::request_frame`], but wakes an idle window at `when` on the clock of
    /// [`Self::now`]. A time at or before `now` requests the next frame.
    ///
    /// The earliest request in the window wins. Input and other animations can paint sooner.
    /// Renew the request whenever the drawing is called, even before the deadline.
    pub fn request_frame_at(&self, when: Instant) {
        request_paint(&self.repaint, when.max(self.now));
    }

    /// The width of the drawing.
    pub fn width(&self) -> f32 {
        self.bounds.width()
    }

    /// The height of the drawing.
    pub fn height(&self) -> f32 {
        self.bounds.height()
    }

    /// Fills a rectangle.
    pub fn fill(&self, x: f32, y: f32, width: f32, height: f32, color: Color) {
        let rect = self.rect(x, y, width, height);
        self.surface.fill(rect, 0.0, self.palette.resolve(color));
    }

    /// Fills an ellipse centered at `(x, y)`. Negative or non-finite radii are zero.
    pub fn fill_ellipse(&self, x: f32, y: f32, radius_x: f32, radius_y: f32, color: Color) {
        self.surface.ellipse(
            Vector2::new(self.bounds.left + x, self.bounds.top + y),
            Vector2::new(extent(radius_x), extent(radius_y)),
            self.palette.resolve(color),
        );
    }

    /// Strokes the outline of a rectangle with a line `line_width` wide centered on its edge.
    pub fn stroke(&self, x: f32, y: f32, width: f32, height: f32, line_width: f32, color: Color) {
        let rect = self.rect(x, y, width, height);
        let color = self.palette.resolve(color);
        self.surface.stroke(rect, 0.0, line_width, color);
    }

    /// Draws a straight line `width` wide from one point to another.
    pub fn line(&self, from: (f32, f32), to: (f32, f32), width: f32, color: Color) {
        self.polyline(&[from, to], width, color);
    }

    /// Draws connected straight lines `width` wide through `points`. Fewer than two points draw
    /// nothing.
    pub fn polyline(&self, points: &[(f32, f32)], width: f32, color: Color) {
        if points.len() >= 2 {
            self.surface
                .polyline(self.points(points), width, self.palette.resolve(color));
        }
    }

    /// Fills the polygon with corners at `points`, closing it from the last point to the first.
    /// Fewer than three points draw nothing.
    pub fn polygon(&self, points: &[(f32, f32)], color: Color) {
        if points.len() >= 3 {
            self.surface
                .polygon(self.points(points), self.palette.resolve(color));
        }
    }

    fn rect(&self, x: f32, y: f32, width: f32, height: f32) -> Rect {
        Rect::from_xywh(self.bounds.left + x, self.bounds.top + y, width, height)
    }

    fn points(&self, points: &[(f32, f32)]) -> impl ExactSizeIterator<Item = Vector2> {
        points
            .iter()
            .map(move |(x, y)| Vector2::new(self.bounds.left + x, self.bounds.top + y))
    }
}

/// State a node takes from its ancestors.
#[derive(Clone, Copy)]
struct Inherited {
    interaction: Interaction,
    /// The state a change of style is from, and the progress toward `interaction`.
    from: Interaction,
    progress: f32,
    /// The text color before and after the change.
    foreground: (Color, Color),
}

impl Inherited {
    /// Enters a disabled subtree, whose text is dimmed unless a disabled style says otherwise.
    fn disable(&mut self) {
        if self.interaction != Interaction::Disabled {
            self.interaction = Interaction::Disabled;
            self.from = Interaction::Disabled;
            self.progress = 1.0;
            self.foreground = (Color::TextDisabled, Color::TextDisabled);
        }
    }
}

const ROOT: Inherited = Inherited {
    interaction: Interaction::Rest,
    from: Interaction::Rest,
    progress: 1.0,
    foreground: (Color::Text, Color::Text),
};

impl Painter<'_> {
    /// Paints a frame, then `overlays`, such as the tooltip, over everything else.
    pub fn paint<'n>(
        &self,
        root: &Node,
        overlays: impl Iterator<Item = &'n Node>,
    ) -> Option<Instant> {
        self.surface.clear(self.palette.background);
        paint_node(self, root, ROOT);
        paint_popups(self, root);
        for overlay in overlays {
            paint_node(self, overlay, ROOT);
        }
        self.repaint.get()
    }
}

/// Paints the content of open popups over everything else.
fn paint_popups(painter: &Painter, node: &Node) {
    node.visit_popups(&mut |popup, content| {
        if popup.is_modal() && painter.palette.smoke != Rgba::TRANSPARENT {
            // Popups paint outside every node's clip, so the clip here is the window.
            painter
                .surface
                .fill(painter.surface.visible(), 0.0, painter.palette.smoke);
        }
        // The shadow falls outside the popup, which clips its content.
        paint_shadow(painter, content);
        let bounds = content.bounds;
        painter
            .surface
            .clip(bounds, &mut || paint_within(painter, content, ROOT, false));
    });
}

fn paint_node(painter: &Painter, node: &Node, inherited: Inherited) {
    paint_within(painter, node, inherited, true);
}

/// Paints a node, and its shadow if `shadow`, within the slot it is clipped to.
fn paint_within(painter: &Painter, node: &Node, inherited: Inherited, shadow: bool) {
    let mut paint = || {
        if shadow {
            paint_shadow(painter, node);
        }
        paint_contents(painter, node, inherited);
    };
    match node.clip {
        Some(slot) => painter.surface.clip(slot, &mut paint),
        None => paint(),
    }
}

/// How far a shadow reaches: a blur reaches three deviations beyond the rectangle it blurs.
pub(crate) fn shadows_reach(deviation: f32) -> f32 {
    3.0 * deviation
}

/// The ambient and key shadows of a stack raised to `elevation`, as the rectangle each casts and
/// the deviation of its blur, from Fluent 2's shadow tokens: an ambient shadow around the stack,
/// sharper below an elevation of 28, and a key shadow offset down by half the elevation and
/// blurred by half of it (a CSS blur of the elevation).
fn shadows(bounds: Rect, elevation: f32) -> [(Rect, f32); 2] {
    let ambient = if elevation < 28.0 { 1.0 } else { 4.0 };
    let half = elevation / 2.0;
    [(bounds, ambient), (bounds.offset(0.0, half), half)]
}

/// Paints the shadow of a raised stack beneath it.
fn paint_shadow(painter: &Painter, node: &Node) {
    let NodeKind::Stack(props, _) = &node.kind else {
        return;
    };
    let elevation = props.elevation;
    if elevation <= 0.0 {
        return;
    }
    let Painter {
        surface, palette, ..
    } = *painter;
    let radius = props.styles.corner_radius;
    let colors = [palette.shadow_ambient, palette.shadow_key];
    for ((rect, deviation), color) in shadows(node.bounds, elevation).into_iter().zip(colors) {
        if color.a > 0.0 {
            surface.shadow(rect, radius, deviation, color);
        }
    }
}

fn paint_contents(painter: &Painter, node: &Node, mut inherited: Inherited) {
    let Painter { surface, .. } = *painter;
    let bounds = node.bounds;
    let mut ring = None;
    // A disabled subtree dims its text. A stack dims its own, since its styles can say otherwise.
    if !node.enabled && !matches!(node.kind, NodeKind::Stack(..)) {
        inherited.disable();
    }
    match &node.kind {
        NodeKind::Stack(..) => ring = paint_stack(painter, node, &mut inherited),
        NodeKind::Panel(_) => {}
        // These call the application, which draws only what is visible.
        NodeKind::TextField(_) | NodeKind::Drawing(_) if !painter.sees(bounds) => {}
        NodeKind::TextField(field) => paint_field(painter, node, field),
        NodeKind::List(list) => {
            paint_list(painter, node.id, list, bounds, &node.children, inherited);
            return;
        }
        NodeKind::Scroll(view) => {
            let scroll = &view.scroll;
            painter.surface.clip(bounds, &mut || {
                // Content under a horizontal scrollbar is not drawn.
                if scroll.viewport == bounds {
                    paint_node(painter, &node.children[0], inherited);
                } else {
                    painter.surface.clip(scroll.viewport, &mut || {
                        paint_node(painter, &node.children[0], inherited);
                    });
                }
                for scrollbar in [scroll.scrollbar(view.extent as f64), scroll.scrollbar_x()]
                    .into_iter()
                    .flatten()
                {
                    paint_scrollbar(painter, &scrollbar);
                }
            });
            return;
        }
        NodeKind::Popup(_) => {
            paint_node(painter, &node.children[0], inherited);
            return;
        }
        NodeKind::Image { source, drawn, .. } => {
            let drawn = *drawn;
            let inside = drawn.left >= bounds.left
                && drawn.top >= bounds.top
                && drawn.right <= bounds.right
                && drawn.bottom <= bounds.bottom;
            if inside {
                surface.image(source, drawn);
            } else {
                surface.clip(bounds, &mut || surface.image(source, drawn));
            }
        }
        NodeKind::Drawing(state) => paint_drawing(painter, state, bounds),
        NodeKind::Label { .. } => paint_label(painter, node, inherited),
    }

    for child in &node.children {
        paint_node(painter, child, inherited);
    }

    if let Some(radius) = ring {
        focus_ring(painter, bounds, radius);
    }
}

/// Paints a stack's box for its interaction state and passes the state and text color to its
/// subtree. Returns the corner radius of its focus ring when it shows focus.
fn paint_stack(painter: &Painter, node: &Node, inherited: &mut Inherited) -> Option<f32> {
    let (id, enabled, bounds) = (node.id, node.enabled, node.bounds);
    let NodeKind::Stack(props, fade) = &node.kind else {
        return None;
    };
    let input = painter.input;
    if node.is_interactive() {
        let interaction = if !enabled {
            Interaction::Disabled
        } else if input.is_pressed(id) {
            Interaction::Pressed
        } else if input.hovered == Some(id) {
            Interaction::Hover
        } else {
            Interaction::Rest
        };
        // Out of view, the stack shows its end state rather than fading.
        let (from, progress) = if painter.sees(bounds) {
            let mut step = fade.get();
            let faded = step.step(interaction, painter.now, painter.animate, painter.frame);
            fade.set(step);
            faded
        } else {
            (interaction, 1.0)
        };
        if progress < 1.0 {
            painter.repaint.set(Some(painter.now));
        }
        inherited.interaction = interaction;
        inherited.from = from;
        inherited.progress = progress;
    } else if !enabled {
        inherited.disable();
    }
    // Text in a disabled subtree is dimmed unless a disabled style says otherwise.
    if inherited.from == Interaction::Disabled {
        inherited.foreground.0 = Color::TextDisabled;
    }
    if inherited.interaction == Interaction::Disabled {
        inherited.foreground.1 = Color::TextDisabled;
    }
    let from = props.styles.resolve(inherited.from);
    let to = props.styles.resolve(inherited.interaction);
    let radius = props.styles.corner_radius;
    paint_box(
        painter,
        (&from, &to),
        inherited.progress,
        bounds,
        radius,
        1.0,
        props.inner_fill,
    );
    let (old, new) = inherited.foreground;
    inherited.foreground = (from.foreground.unwrap_or(old), to.foreground.unwrap_or(new));
    input.shows_focus(id).then_some(props.styles.corner_radius)
}

/// Calls a drawing's callback, handing it the resources it kept. Paint reaches a drawing only
/// while some of it is visible.
fn paint_drawing(painter: &Painter, state: &DrawingState, bounds: Rect) {
    let Painter {
        surface, palette, ..
    } = *painter;
    let mut kept = state.retained.resources.take();
    let shown = *state.retained.shown.get().get_or_insert(painter.now);
    state.retained.shown.set(Some(shown));
    painter.surface.clip(bounds, &mut || {
        let draw = Draw {
            surface,
            target: painter.target,
            palette,
            bounds,
            scale: painter.scale,
            kept: Cell::new(kept.take()),
            retained: &state.retained,
            now: painter.now,
            shown,
            animate: painter.animate,
            repaint: Cell::new(None),
        };
        (state.draw.paint)(&draw, state.draw.place.as_deref());
        if let Some(when) = draw.repaint.get() {
            request_paint(&painter.repaint, when);
        }
    });
}

/// Paints a label's text in its color, with link colors and the focused link's ring.
fn paint_label(painter: &Painter, node: &Node, inherited: Inherited) {
    let (id, enabled, bounds) = (node.id, node.enabled, node.bounds);
    let NodeKind::Label { text, color, links } = &node.kind else {
        return;
    };
    let Painter {
        surface,
        palette,
        input,
        ..
    } = *painter;
    let (from, to) = inherited.foreground;
    let color = match color {
        Some(color) => palette.resolve(*color),
        None => palette
            .blend(Some(from), Some(to), inherited.progress)
            .unwrap(),
    };
    let mut ranges: Vec<_> = text
        .runs
        .iter()
        .filter_map(|run| Some((run.range.clone(), palette.resolve(run.color?))))
        .collect();
    for (index, link) in links.iter().enumerate().filter(|(_, link)| !link.colored) {
        let role = if !enabled {
            Color::TextDisabled
        } else if input.is_link_pressed(id, index) {
            Color::AccentTextPressed
        } else if input.hovered_link == Some((id, index)) {
            Color::AccentTextHover
        } else {
            Color::AccentText
        };
        ranges.push((link.range.clone(), palette.resolve(role)));
    }
    let line = text.built().unwrap();
    let origin = Text::origin(bounds, line);
    if overflows(line, bounds) {
        surface.clip(bounds, &mut || surface.text(origin, line, color, &ranges));
    } else {
        surface.text(origin, line, color, &ranges);
    }
    if let Some(link) = links
        .get(input.focused_link())
        .filter(|_| input.shows_link_focus(id))
    {
        for rect in line.range_bounds(link.range.clone()) {
            focus_ring(painter, rect.offset(origin.x, origin.y), 2.0);
        }
    }
}

/// Paints a stack's or a field's box partway from one style to another, with a bottom stroke
/// `bottom` pixels thick.
fn paint_box(
    painter: &Painter,
    (from, to): (&Style, &Style),
    t: f32,
    bounds: Rect,
    radius: f32,
    bottom: f32,
    inner_fill: bool,
) {
    let Painter {
        surface, palette, ..
    } = *painter;
    if let Some(fill) = palette.blend(from.fill, to.fill, t) {
        if !inner_fill {
            surface.fill(bounds, radius, fill);
        } else if bounds.width() > 2.0 && bounds.height() > 2.0 {
            surface.fill(inflate(bounds, -1.0), (radius - 1.0).max(0.0), fill);
        }
    }
    let outline = inflate(bounds, -0.5);
    let outline_radius = (radius - 0.5).max(0.0);
    if let Some(stroke) = palette.blend(from.stroke, to.stroke, t)
        && stroke.a > 0.0
    {
        surface.stroke(outline, outline_radius, 1.0, stroke);
    }
    if let Some(color) = palette.blend(from.bottom_stroke, to.bottom_stroke, t)
        && color.a > 0.0
    {
        let edge = Rect::new(
            bounds.left,
            bounds.bottom - bottom,
            bounds.right,
            bounds.bottom,
        );
        let outline = inflate(bounds, -bottom / 2.0);
        let outline_radius = (radius - bottom / 2.0).max(0.0);
        surface.clip(edge, &mut || {
            surface.stroke(outline, outline_radius, bottom, color);
        });
    }
}

/// Whether a label's layout is larger than the label. As in WinUI, text is clipped only then, so
/// glyph ink that overhangs a layout that fits is drawn.
fn overflows(line: &TextLine, bounds: Rect) -> bool {
    let size = line.size();
    size.x > bounds.width() || size.y > bounds.height()
}

fn focus_ring(painter: &Painter, bounds: Rect, radius: f32) {
    let Painter {
        surface, palette, ..
    } = *painter;
    surface.stroke(
        inflate(bounds, RING_OFFSET),
        radius + RING_OFFSET,
        RING_WIDTH,
        palette.focus_stroke_outer,
    );
    surface.stroke(
        inflate(bounds, 0.5),
        radius + 0.5,
        1.0,
        palette.focus_stroke_inner,
    );
}

fn paint_list(
    painter: &Painter,
    id: NodeId,
    list: &ListState,
    bounds: Rect,
    children: &[Node],
    inherited: Inherited,
) {
    let Painter {
        surface,
        palette,
        input,
        ..
    } = *painter;
    let hovered = input
        .hovered_row
        .and_then(|(row_list, row)| (row_list == id).then_some(row));
    let (header, _) = list.split(children);

    if let Some(header) = header {
        let band = list.header_band(bounds);
        painter
            .surface
            .clip(band, &mut || paint_node(painter, header, inherited));
    }
    painter.surface.clip(list.scroll.viewport, &mut || {
        let styles = &list.source.styles;
        for (entry, row) in list.entries().zip(list.split(children).1) {
            if entry.part == ListPart::Header {
                paint_node(painter, row, inherited);
                continue;
            }
            let index = entry.index;
            let selected = list.selected == Some(index);
            let interaction = if hovered == Some(index) {
                Interaction::Hover
            } else {
                Interaction::Rest
            };
            let style = if selected {
                styles.selected
            } else {
                styles.row
            }
            .resolve(interaction);
            let area = inflate(row.bounds, -2.0);
            let radius = painter.metrics.corner_radius;
            paint_box(painter, (&style, &style), 1.0, area, radius, 1.0, false);
            if let Some(color) = styles.indicator.filter(|_| selected) {
                let middle = (area.top + area.bottom) / 2.0;
                let height = theme::SELECTION_PILL_HEIGHT.min(area.height());
                surface.fill(
                    Rect::new(
                        area.left,
                        middle - height / 2.0,
                        area.left + theme::SELECTION_PILL_WIDTH,
                        middle + height / 2.0,
                    ),
                    theme::SELECTION_PILL_WIDTH / 2.0,
                    palette.resolve(color),
                );
            }
            let foreground = style.foreground.unwrap_or(Color::Text);
            let inherited = Inherited {
                foreground: (foreground, foreground),
                ..ROOT
            };
            paint_node(painter, row, inherited);
        }

        if let Some(scrollbar) = list.scroll.scrollbar(list.extent()) {
            paint_scrollbar(painter, &scrollbar);
        }
    });
    if let Some(scrollbar) = list.scroll.scrollbar_x() {
        painter
            .surface
            .clip(bounds, &mut || paint_scrollbar(painter, &scrollbar));
    }

    if input.shows_focus(id) {
        focus_ring(painter, bounds, painter.metrics.corner_radius);
    }
}

fn paint_scrollbar(painter: &Painter, scrollbar: &Scrollbar) {
    let Painter {
        surface, palette, ..
    } = *painter;
    let thumb = inflate(
        scrollbar.thumb,
        -(theme::SCROLLBAR_WIDTH - theme::SCROLLBAR_THUMB_WIDTH) / 2.0,
    );
    surface.fill(
        thumb,
        theme::SCROLLBAR_THUMB_WIDTH / 2.0,
        palette.scrollbar_thumb,
    );
}

/// Paints a field's box for its interaction state, then its text, placeholder, selection, and
/// caret.
fn paint_field(painter: &Painter, node: &Node, field: &FieldState) {
    let (id, enabled, bounds) = (node.id, node.enabled, node.bounds);
    let Painter {
        surface,
        palette,
        input,
        ..
    } = *painter;
    let focused = input.focused() == Some(id);
    let active = focused && input.window_focused;
    let interaction = if !enabled {
        Interaction::Disabled
    } else if focused {
        Interaction::Focused
    } else if input.hovered == Some(id) {
        Interaction::Hover
    } else {
        Interaction::Rest
    };
    let mut step = field.fade.get();
    let (from, t) = step.step(interaction, painter.now, painter.animate, painter.frame);
    field.fade.set(step);
    if t < 1.0 {
        painter.repaint.set(Some(painter.now));
    }
    let (from, to) = (
        (from, field.styles.resolve(from)),
        (interaction, field.styles.resolve(interaction)),
    );
    // The bottom stroke thickens while focused.
    let bottom = |(interaction, _): (Interaction, Style)| {
        if interaction == Interaction::Focused {
            2.0
        } else {
            1.0
        }
    };
    let thickness = bottom(from) + (bottom(to) - bottom(from)) * t;
    let radius = field.styles.styles.corner_radius;
    paint_box(
        painter,
        (&from.1, &to.1),
        t,
        bounds,
        radius,
        thickness,
        false,
    );
    // Text is the theme's text color, dimmed while disabled, unless a style sets it.
    let foreground = |(interaction, style): (Interaction, Style)| {
        style
            .foreground
            .unwrap_or(if interaction == Interaction::Disabled {
                Color::TextDisabled
            } else {
                Color::Text
            })
    };
    let color = palette
        .blend(Some(foreground(from)), Some(foreground(to)), t)
        .unwrap();

    let document = field.document().unwrap();
    let origin = field.origin(bounds, &document);
    // Text stays inside the outline when the field has one.
    let inset = if to.1.stroke.is_some() { 1.0 } else { 0.0 };
    let outline = Rect::new(
        bounds.left + inset,
        bounds.top,
        bounds.right - inset,
        bounds.bottom,
    );
    let inner = intersect(field.viewport(bounds), outline);
    // Only the paragraphs in the visible part of the field are drawn.
    let visible = intersect(inner, surface.visible());
    let paragraphs: Vec<_> = document
        .visible(visible.top - origin.y, visible.bottom - origin.y)
        .map(|index| (document.paragraph(index), document.layout(index)))
        .collect();
    let runs = field_runs(painter, field, &paragraphs);

    surface.clip(inner, &mut || {
        if field.editing().text.is_empty() && field.composition.is_none() {
            let placeholder_origin = Vector2::new(origin.x + field.editing().scroll, origin.y);
            surface.text(
                placeholder_origin,
                field.placeholder.built().unwrap(),
                palette.text_secondary,
                &[],
            );
        }

        for ((paragraph, layout), runs) in paragraphs.iter().zip(&runs) {
            let origin = Vector2::new(origin.x, origin.y + paragraph.top);
            for (range, fill) in &runs.fills {
                for rect in layout.range_bounds(range.clone()) {
                    surface.fill(rect.offset(origin.x, origin.y), 0.0, *fill);
                }
            }
            surface.text(origin, layout, color, &runs.colors);
        }

        let selection = field.projection().show_range(field.editing().selection());
        let selection = selection.start.get()..selection.end.get();
        // Without focus the selection stays visible in a muted color, as it does while another
        // element searches the field.
        let (fill, text) = if active {
            (palette.accent, palette.text_on_accent)
        } else {
            (palette.selection_inactive, palette.selection_inactive_text)
        };
        if field.composition.is_none() && !selection.is_empty() {
            for (paragraph, layout) in &paragraphs {
                let start = selection.start.max(paragraph.start);
                let end = selection.end.min(paragraph.start + layout.text().len());
                if start >= end {
                    continue;
                }
                let origin = Vector2::new(origin.x, origin.y + paragraph.top);
                let range = start - paragraph.start..end - paragraph.start;
                for rect in layout.range_bounds(range) {
                    let rect = rect.offset(origin.x, origin.y);
                    surface.fill(rect, 0.0, fill);
                    surface.clip(rect, &mut || {
                        surface.text(origin, layout, text, &[]);
                    });
                }
            }
        }

        if active && (selection.is_empty() || field.composition.is_some()) {
            let caret = field.caret_in(&document).offset(origin.x, origin.y);
            let rect = Rect::new(
                caret.left,
                caret.top,
                caret.left + FieldState::CARET_WIDTH,
                caret.bottom,
            );
            let clipped = intersect(rect, visible);
            if clipped.width() > 0.0 && clipped.height() > 0.0 {
                painter.caret_bounds.set(Some(clipped));
            }
            if painter.caret {
                surface.fill(rect, 0.0, palette.text);
            }
        }
    });
}

/// A paragraph's declared runs, in offsets into its displayed text.
#[derive(Default)]
struct ParagraphRuns {
    colors: Vec<(Range<usize>, Rgba)>,
    fills: Vec<(Range<usize>, Rgba)>,
}

/// Asks a field's [`runs`](TextField::runs) for the text of the visible paragraphs and splits
/// the answer among them. Each run maps to displayed text through the field's projection, so a
/// composition shifts it with the text, and is cut to whole characters of each paragraph.
fn field_runs(
    painter: &Painter,
    field: &FieldState,
    paragraphs: &[(Paragraph, Rc<TextLine>)],
) -> Vec<ParagraphRuns> {
    let mut split: Vec<ParagraphRuns> = paragraphs
        .iter()
        .map(|_| ParagraphRuns::default())
        .collect();
    let (Some(runs), Some(component), Some(first), Some(last)) = (
        &field.runs,
        painter.component,
        paragraphs.first(),
        paragraphs.last(),
    ) else {
        return split;
    };
    if field.password {
        return split;
    }
    let projection = field.projection();
    let shown = Shown::new(first.0.start)..Shown::new(last.0.start + last.1.text().len());
    let len = field.editing().text.len();
    let composed = projection.composed();
    for run in runs.build(component, projection.covering(shown)) {
        let range = run.range.start.min(len)..run.range.end.min(len);
        if range.is_empty() {
            continue;
        }
        let range = projection.show_range(range);
        let range = range.start.get()..range.end.get();
        // A run around the caret does not color the text being composed there.
        let parts = match composed.clone() {
            Some(composed) => [
                range.start..range.end.min(composed.start),
                range.start.max(composed.end)..range.end,
            ],
            None => [range, 0..0],
        };
        for range in parts.into_iter().filter(|range| !range.is_empty()) {
            for ((paragraph, layout), split) in paragraphs.iter().zip(&mut split) {
                let text = layout.text();
                let start = range.start.max(paragraph.start) - paragraph.start;
                let end = range.end.min(paragraph.start + text.len());
                if end <= paragraph.start + start {
                    continue;
                }
                let local = text.floor_char_boundary(start)
                    ..text.floor_char_boundary(end - paragraph.start);
                if local.is_empty() {
                    continue;
                }
                if let Some(color) = run.color {
                    split
                        .colors
                        .push((local.clone(), painter.palette.resolve(color)));
                }
                if let Some(fill) = run.background {
                    split.fills.push((local, painter.palette.resolve(fill)));
                }
            }
        }
    }
    split
}
