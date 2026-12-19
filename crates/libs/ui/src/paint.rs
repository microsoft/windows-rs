use super::*;

/// How far outside an element a focus ring's outer stroke is centered, and its width.
const RING_OFFSET: f32 = 2.0;
const RING_WIDTH: f32 = 2.0;
/// How far a focus ring reaches outside its element.
pub(crate) const RING_EXTENT: f32 = RING_OFFSET + RING_WIDTH / 2.0;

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
    pub surface: &'a dyn Surface,
    pub palette: &'a Palette,
    pub metrics: &'a Metrics,
    pub input: &'a Input,
    pub text_system: &'a TextSystem,
    /// The root component, which a field's runs read. `None` once the application has ended.
    pub component: Option<&'a dyn Any>,
    /// Whether the caret is in the shown half of its blink.
    pub caret: bool,
    pub now: Instant,
    /// The window's count of painted frames, including this one.
    pub frame: u64,
    /// Device pixels per device-independent pixel.
    pub scale: f32,
    pub animate: bool,
    /// Whether a style change is still in progress.
    pub fading: Cell<bool>,
    pub redraw: Cell<bool>,
    /// The region of the window that drawing is clipped to.
    pub clip: Cell<Rect>,
}

impl Painter<'_> {
    /// Clips everything drawn by `draw` to a rectangle, and records the visible region.
    fn clipped(&self, rect: Rect, draw: &mut dyn FnMut()) {
        let outer = self.clip.replace(intersect(self.clip.get(), rect));
        self.surface.clip(rect, draw);
        self.clip.set(outer);
    }
}

/// Paints the content of a [`drawing`]. Coordinates are device-independent pixels from the
/// drawing's top-left corner, and everything drawn is clipped to the drawing's bounds. Lines are
/// centered on their points, so a one-pixel line on whole coordinates covers two half pixels;
/// offset it by half its width for a crisp line.
pub struct Draw<'a> {
    pub(crate) surface: &'a dyn Surface,
    pub(crate) palette: &'a Palette,
    pub(crate) bounds: Rect,
    scale: f32,
    /// The resources the backend kept at the drawing's last paint, dropped unless taken.
    #[cfg_attr(not(windows), expect(dead_code))]
    pub(crate) kept: Cell<Option<Box<dyn Any>>>,
    #[cfg_attr(not(windows), expect(dead_code))]
    pub(crate) retained: &'a Retained,
    now: Instant,
    shown: Instant,
    animate: bool,
    redraw: &'a Cell<bool>,
}

impl Draw<'_> {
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
    /// Fully clipped drawings are not called; a zero-sized window suspends these requests.
    /// On Windows, native window movement pauses these frames.
    pub fn request_frame(&self) {
        self.redraw.set(true);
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
            let points = self.points(points);
            self.surface
                .polyline(&points, width, self.palette.resolve(color));
        }
    }

    /// Fills the polygon with corners at `points`, closing it from the last point to the first.
    /// Fewer than three points draw nothing.
    pub fn polygon(&self, points: &[(f32, f32)], color: Color) {
        if points.len() >= 3 {
            let points = self.points(points);
            self.surface.polygon(&points, self.palette.resolve(color));
        }
    }

    fn rect(&self, x: f32, y: f32, width: f32, height: f32) -> Rect {
        Rect::from_xywh(self.bounds.left + x, self.bounds.top + y, width, height)
    }

    fn points(&self, points: &[(f32, f32)]) -> Vec<Vector2> {
        points
            .iter()
            .map(|(x, y)| Vector2::new(self.bounds.left + x, self.bounds.top + y))
            .collect()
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
    /// Paints a frame and returns whether a style change is still in progress.
    pub fn paint(&self, root: &Node, tooltip: Option<&Node>) -> bool {
        self.surface.clear(self.palette.background);
        paint_node(self, root, ROOT);
        paint_popups(self, root);
        if let Some(tooltip) = tooltip {
            paint_node(self, tooltip, ROOT);
        }
        self.fading.get()
    }
}

impl Painter<'_> {
    /// Paints the tip of each access key among `targets`, the topmost layer of the frame, over
    /// everything else and within the window.
    pub fn paint_key_tips(&self, targets: &[Target]) {
        let window = self.clip.get();
        let snap = |value: f32| (value * self.scale).round() / self.scale;
        let size = self.metrics.font_size(Metric::CaptionFontSize);
        let shape = Shape::line(self.metrics.font_family, size);
        for target in targets {
            let TargetKind::AccessKey { key, placement } = target.kind else {
                continue;
            };
            let line = self.text_system.shape(&key.to_string(), &shape, &[]);
            let text = line.size();
            let height = text.y + 4.0;
            let width = (text.x + 10.0).max(height);
            let bounds = target.bounds;
            let (center_x, center_y) = (
                (bounds.left + bounds.right) / 2.0,
                (bounds.top + bounds.bottom) / 2.0,
            );
            let (left, top) = match placement {
                KeyTipPlacement::Bottom => (center_x - width / 2.0, bounds.bottom),
                KeyTipPlacement::Top => (center_x - width / 2.0, bounds.top - height),
                KeyTipPlacement::Left => (bounds.left - width, center_y - height / 2.0),
                KeyTipPlacement::Right => (bounds.right, center_y - height / 2.0),
                KeyTipPlacement::Center => (center_x - width / 2.0, center_y - height / 2.0),
            };
            let left = snap(left.min(window.right - width).max(window.left));
            let top = snap(top.min(window.bottom - height).max(window.top));
            let tip = Rect::from_xywh(left, top, width, height);
            let palette = self.palette;
            self.surface.fill(tip, 4.0, palette.resolve(Color::Surface));
            let outline = inflate(tip, -0.5);
            let stroke = palette.resolve(Color::SurfaceStroke);
            self.surface.stroke(outline, 3.5, 1.0, stroke);
            let origin = Vector2::new(
                snap(left + (width - text.x) / 2.0),
                snap(top + (height - text.y) / 2.0),
            );
            self.surface
                .text(origin, &line, palette.resolve(Color::Text), &[]);
        }
    }
}

/// Paints the content of open popups over everything else, in tree order.
fn paint_popups(painter: &Painter, node: &Node) {
    if let (NodeKind::Popup(state), [anchor, content]) = (&node.kind, &node.children[..]) {
        paint_popups(painter, anchor);
        if state.modal && painter.palette.smoke != Rgba::TRANSPARENT {
            // Popups paint outside every node's clip, so the clip here is the window.
            painter
                .surface
                .fill(painter.clip.get(), 0.0, painter.palette.smoke);
        }
        // The shadow falls outside the popup, which clips its content.
        paint_shadow(painter, content);
        let bounds = content.bounds;
        let outer = painter.clip.replace(bounds);
        painter.clipped(bounds, &mut || paint_within(painter, content, ROOT, false));
        painter.clip.set(outer);
        paint_popups(painter, content);
        return;
    }
    for child in &node.children {
        paint_popups(painter, child);
    }
}

fn paint_node(painter: &Painter, node: &Node, inherited: Inherited) {
    paint_within(painter, node, inherited, true);
}

/// Paints a node, and its shadow if `shadow`, within the slot it is clipped to. A node whose ink
/// is out of view is not painted.
fn paint_within(painter: &Painter, node: &Node, inherited: Inherited, shadow: bool) {
    let clip = node.clip;
    let mut visible = intersect(node.ink, painter.clip.get());
    if let Some(slot) = clip {
        visible = intersect(visible, slot);
    }
    if visible.width() <= 0.0 || visible.height() <= 0.0 {
        return;
    }
    let mut paint = || {
        if shadow {
            paint_shadow(painter, node);
        }
        paint_contents(painter, node, inherited);
    };
    match clip {
        Some(slot) => painter.clipped(slot, &mut paint),
        None => paint(),
    }
}

/// The ambient and key shadows of a stack raised to `elevation`, as the rectangle each casts and
/// the deviation of its blur, from Fluent 2's shadow tokens: an ambient shadow around the stack,
/// sharper below an elevation of 28, and a key shadow offset down by half the elevation and
/// blurred by half of it (a CSS blur of the elevation).
pub(crate) fn shadows(bounds: Rect, elevation: f32) -> [(Rect, f32); 2] {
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
        NodeKind::TextField(field) => paint_field(painter, node, field),
        NodeKind::List(list) => {
            paint_list(painter, node.id, list, bounds, &node.children, inherited);
            return;
        }
        NodeKind::Scroll(scroll) => {
            painter.clipped(bounds, &mut || {
                // Content under a horizontal scrollbar is not drawn.
                if scroll.viewport == bounds {
                    paint_node(painter, &node.children[0], inherited);
                } else {
                    painter.clipped(scroll.viewport, &mut || {
                        paint_node(painter, &node.children[0], inherited);
                    });
                }
                for scrollbar in [scroll.scrollbar(), scroll.scrollbar_x()]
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
        let mut step = fade.get();
        let (from, progress) = step.step(interaction, painter.now, painter.animate, painter.frame);
        fade.set(step);
        painter.fading.set(painter.fading.get() || progress < 1.0);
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
    paint_box(painter, &from, &to, inherited.progress, bounds, radius, 1.0);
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
    painter.clipped(bounds, &mut || {
        (state.draw)(&Draw {
            surface,
            palette,
            bounds,
            scale: painter.scale,
            kept: Cell::new(kept.take()),
            retained: &state.retained,
            now: painter.now,
            shown,
            animate: painter.animate,
            redraw: &painter.redraw,
        });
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
    from: &Style,
    to: &Style,
    t: f32,
    bounds: Rect,
    radius: f32,
    bottom: f32,
) {
    let Painter {
        surface, palette, ..
    } = *painter;
    if let Some(fill) = palette.blend(from.fill, to.fill, t) {
        surface.fill(bounds, radius, fill);
    }
    let outline = inflate(bounds, -0.5);
    let outline_radius = (radius - 0.5).max(0.0);
    if let Some(stroke) = palette.blend(from.stroke, to.stroke, t) {
        surface.stroke(outline, outline_radius, 1.0, stroke);
    }
    if let Some(color) = palette.blend(from.bottom_stroke, to.bottom_stroke, t) {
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
pub(crate) fn overflows(line: &TextLine, bounds: Rect) -> bool {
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
    let realized = list.realized.clone().unwrap_or_default();
    let (header, rows) = list.split(children);

    if let Some(header) = header {
        let band = Rect::new(bounds.left, bounds.top, bounds.right, list.viewport.top);
        painter.clipped(band, &mut || paint_node(painter, header, inherited));
    }
    painter.clipped(list.viewport, &mut || {
        for (index, row) in realized.clone().zip(rows) {
            let selected = list.selected == Some(index);
            let fill = match (selected, hovered == Some(index)) {
                (true, true) => Some(palette.subtle_fill_selected_hover),
                (true, false) => Some(palette.subtle_fill_selected),
                (false, true) => Some(palette.subtle_fill_hover),
                (false, false) => None,
            };
            let area = inflate(row.bounds, -2.0);
            if let Some(fill) = fill {
                surface.fill(area, painter.metrics.corner_radius, fill);
            }
            if selected {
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
                    palette.accent,
                );
            }
            paint_node(painter, row, ROOT);
        }

        if let Some(scrollbar) = list.scrollbar() {
            paint_scrollbar(painter, &scrollbar);
        }
    });
    if let Some(scrollbar) = list.scrollbar_x() {
        painter.clipped(bounds, &mut || paint_scrollbar(painter, &scrollbar));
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
    painter.fading.set(painter.fading.get() || t < 1.0);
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
    paint_box(painter, &from.1, &to.1, t, bounds, radius, thickness);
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
    let origin = field.origin(bounds, document);
    // Text stays inside the outline when the field has one.
    let inset = if to.1.stroke.is_some() { 1.0 } else { 0.0 };
    let inner = Rect::new(
        bounds.left + inset,
        bounds.top,
        bounds.right - inset,
        bounds.bottom,
    );
    // Only the paragraphs in the visible part of the field are drawn.
    let visible = intersect(inner, painter.clip.get());
    let paragraphs: Vec<_> = document
        .visible(visible.top - origin.y, visible.bottom - origin.y)
        .map(|index| (document.paragraph(index), document.layout(index)))
        .collect();
    let runs = field_runs(painter, field, &paragraphs);

    surface.clip(inner, &mut || {
        if field.text.is_empty() && field.composition.is_none() {
            let placeholder_origin = Vector2::new(origin.x + field.scroll, origin.y);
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

        let selection = field.projection().show_range(field.selection());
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

        if active && painter.caret && (selection.is_empty() || field.composition.is_some()) {
            let caret = field.caret_in(document).offset(origin.x, origin.y);
            surface.fill(
                Rect::new(caret.left, caret.top, caret.left + 1.0, caret.bottom),
                0.0,
                palette.text,
            );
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
    let len = field.text.len();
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
