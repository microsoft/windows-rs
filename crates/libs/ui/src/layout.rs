//! Measure and arrange for stacks, grids, and the built-in leaves.
//!
//! Layout is height-for-width: `measure` passes each node the width its parent can offer.
//! Vertical stacks offer their inner width; rows give non-`Fill` children what is left in order,
//! then split the rest among `Fill` children as arrange does.
//!
//! Rounding follows WinUI's `UseLayoutRounding`. Padding, spacing, `Fill` shares (cumulative
//! rounding), and centering offsets are whole device pixels in both measure and arrange, desired
//! sizes round up, and edges snap, so arranged widths equal measured widths and text is not
//! wrapped again narrower. `Fixed` and minimum sizes are kept when the parent has less room and
//! clipped to the parent's slot (`Node::clip`, which paint, hit targets, and UIA visible bounds
//! follow). A `Fill` child whose share is below its minimum keeps the minimum and the others share
//! the rest (`Fit::fill_shares`), as WinUI star sizing does. Content within half a device pixel of
//! its viewport fits (`Fit::exceeds`), so float error in snapped edges does not give a menu a
//! scrollbar and a UIA range.
//!
//! A label keeps the layout it measured unless it is arranged narrower, and clips its text only
//! when that layout is larger than the label, as WinUI does, so glyph ink that overhangs a layout
//! that fits (italics) is drawn.

use super::*;

fn main_of(axis: Axis, v: Vector2) -> f32 {
    match axis {
        Axis::Horizontal => v.x,
        Axis::Vertical => v.y,
    }
}

fn cross_of(axis: Axis, v: Vector2) -> f32 {
    match axis {
        Axis::Horizontal => v.y,
        Axis::Vertical => v.x,
    }
}

fn vector(axis: Axis, main: f32, cross: f32) -> Vector2 {
    match axis {
        Axis::Horizontal => Vector2::new(main, cross),
        Axis::Vertical => Vector2::new(cross, main),
    }
}

fn length(axis: Axis, node: &Node) -> Length {
    match axis {
        Axis::Horizontal => node.width,
        Axis::Vertical => node.height,
    }
}

/// What layout needs beyond the tree.
#[derive(Clone, Copy)]
pub(crate) struct Fit<'a> {
    pub text_system: &'a TextSystem,
    /// The width popup content is measured against.
    pub window: f32,
    /// Device pixels per layout unit. Desired sizes round up and bounds round to whole pixels,
    /// so edges stay sharp and content keeps at least the size it measured.
    pub scale: f32,
}

impl Fit<'_> {
    fn ceil(&self, value: f32) -> f32 {
        // The tolerance keeps float noise from adding a pixel to an exact size.
        ((value * self.scale - 1e-3).ceil() / self.scale).max(0.0)
    }

    fn round(&self, value: f32) -> f32 {
        (value * self.scale).round() / self.scale
    }

    fn snap(&self, rect: Rect) -> Rect {
        Rect::new(
            self.round(rect.left),
            self.round(rect.top),
            self.round(rect.right),
            self.round(rect.bottom),
        )
    }

    /// Whether `content` is larger than `room` by at least half a device pixel. Sizes and
    /// snapped edges are whole device pixels, so a smaller difference is float error, such as a
    /// snapped height that comes out a float step below the same size measured.
    fn exceeds(&self, content: f32, room: f32) -> bool {
        (content - room) * self.scale >= 0.5
    }

    /// Padding and spacing in whole pixels, so children are measured against the same widths
    /// they are arranged at.
    fn stack(&self, props: &StackProps) -> (f32, Insets) {
        (self.round(props.spacing), self.insets(props.padding))
    }

    fn insets(&self, padding: Insets) -> Insets {
        Insets {
            left: self.round(padding.left),
            top: self.round(padding.top),
            right: self.round(padding.right),
            bottom: self.round(padding.bottom),
        }
    }

    /// Divides `remaining` among `Fill` children in whole pixels by rounding the running total
    /// of their weights, so the shares are the same in measure and arrange and add up exactly.
    fn shares(&self, remaining: f32, weights: f32) -> impl FnMut(f32) -> f32 {
        let mut before = 0.0;
        move |weight: f32| {
            if weights <= 0.0 {
                return 0.0;
            }
            let after = before + weight.max(0.0);
            let share =
                self.round(remaining * after / weights) - self.round(remaining * before / weights);
            before = after;
            share
        }
    }

    /// Divides `remaining` among `Fill` children, given as their weights and minimum lengths, as
    /// `shares` does, except that a child whose share would be less than its minimum keeps the
    /// minimum and the others share the rest, until every share meets its minimum.
    fn fill_shares(&self, remaining: f32, fills: &[(f32, f32)]) -> Vec<f32> {
        let mut kept = vec![false; fills.len()];
        loop {
            let (mut weights, mut free) = (0.0, remaining);
            for (&(weight, min), &kept) in fills.iter().zip(&kept) {
                if kept {
                    free -= min;
                } else {
                    weights += weight.max(0.0);
                }
            }
            let mut share = self.shares(free.max(0.0), weights);
            let lengths: Vec<f32> = fills
                .iter()
                .zip(&kept)
                .map(|(&(weight, min), &kept)| if kept { min } else { share(weight) })
                .collect();
            let mut changed = false;
            for ((length, &(_, min)), kept) in lengths.iter().zip(fills).zip(&mut kept) {
                if !*kept && *length < min {
                    *kept = true;
                    changed = true;
                }
            }
            if !changed {
                return lengths;
            }
        }
    }
}

/// The weight and minimum length along `axis` of each `Fill` child in the flow, in order.
fn fills(axis: Axis, children: &[Node], fit: &Fit) -> Vec<(f32, f32)> {
    children
        .iter()
        .filter(|child| child.in_flow())
        .filter_map(|child| match length(axis, child) {
            Length::Fill(weight) => Some((
                weight,
                fit.ceil(main_of(
                    axis,
                    Vector2::new(child.min_width, child.min_height),
                )),
            )),
            _ => None,
        })
        .collect()
}

/// Computes each node's desired size bottom-up, given the width its parent can offer, so text
/// can wrap. `available` may be infinite. `Fill` lengths contribute their content size.
pub(crate) fn measure(node: &mut Node, available: f32, fit: &Fit) -> Vector2 {
    let (text_system, window) = (fit.text_system, fit.window);
    let available = match node.width {
        Length::Fixed(width) => width,
        _ => available,
    }
    .min(node.max_width)
    .max(node.min_width);

    let content = match &mut node.kind {
        NodeKind::Label { text, .. } => text.measure(text_system, available),
        NodeKind::Stack(props, _) => {
            let axis = props.axis;
            let (spacing, padding) = fit.stack(props);
            let inner = (available - padding.left - padding.right).max(0.0);
            let gaps = flowing(&node.children).saturating_sub(1) as f32 * spacing;
            let mut main = 0.0f32;
            let mut cross = 0.0f32;
            let mut add = |size: Vector2| {
                main += main_of(axis, size);
                cross = cross.max(cross_of(axis, size));
            };
            match axis {
                Axis::Vertical => {
                    for child in &mut node.children {
                        let size = measure(child, inner, fit);
                        if child.in_flow() {
                            add(size);
                        }
                    }
                }
                // Children other than `Fill` take the width they need in order, then `Fill`
                // children share what remains, as in arrange.
                Axis::Horizontal => {
                    let mut used = gaps;
                    for child in &mut node.children {
                        if !child.in_flow() {
                            measure(child, inner, fit);
                        } else if !matches!(child.width, Length::Fill(_)) {
                            let size = measure(child, (inner - used).max(0.0), fit);
                            used += size.x;
                            add(size);
                        }
                    }
                    let fills = fills(axis, &node.children, fit);
                    let mut shares = fit.fill_shares((inner - used).max(0.0), &fills).into_iter();
                    for child in &mut node.children {
                        if matches!(child.width, Length::Fill(_)) && child.in_flow() {
                            add(measure(child, shares.next().unwrap(), fit));
                        }
                    }
                }
            }
            vector(axis, main + gaps, cross)
                + Vector2::new(padding.left + padding.right, padding.top + padding.bottom)
        }
        NodeKind::Grid(grid) => {
            let padding = fit.insets(grid.props.padding);
            let inner = (available - padding.left - padding.right).max(0.0);
            grid_columns(grid, &mut node.children, inner, fit);
            let heights = grid_rows(grid, &node.children, fit);
            let (column_spacing, row_spacing) = grid_spacing(grid, fit);
            Vector2::new(
                total(&grid.widths, column_spacing) + padding.left + padding.right,
                total(&heights, row_spacing) + padding.top + padding.bottom,
            )
        }
        NodeKind::Panel(layout) => measure_panel(&**layout, &mut node.children, available, fit),
        // Content that scrolls horizontally is measured without a width limit, and the view
        // asks for no more than it has, plus room for the scrollbar arrange puts under content
        // wider than that.
        NodeKind::Scroll(scroll) if scroll.horizontal => {
            let content = measure(&mut node.children[0], f32::INFINITY, fit);
            let bar = if fit.exceeds(content.x, available) {
                theme::SCROLLBAR_WIDTH
            } else {
                0.0
            };
            Vector2::new(content.x.min(available), content.y + bar)
        }
        NodeKind::Scroll(_) => measure(&mut node.children[0], available, fit),
        // The content is measured for placement but takes no space in the layout.
        NodeKind::Popup(_) => {
            for child in &mut node.children[1..] {
                measure(child, window, fit);
            }
            measure(&mut node.children[0], available, fit)
        }
        // Rows are measured when they are realized during arrange, and responsive content when
        // it is built for the size it is given.
        NodeKind::List(_) | NodeKind::Responsive(_) => Vector2::zero(),
        NodeKind::TextField(field) if field.multiline => {
            let width = if available.is_finite() {
                available
            } else {
                theme::FIELD_WIDTH
            };
            let padding = 2.0 * field.padding().x;
            let height = field.height(width - padding, text_system);
            // A field that does not wrap is as wide as its longest line.
            let width = if field.wraps {
                width
            } else {
                width.max(fit.ceil(field.content_width(text_system) + padding))
            };
            Vector2::new(width, height)
        }
        NodeKind::TextField(field) => {
            Vector2::new(theme::FIELD_WIDTH, field.height(0.0, text_system))
        }
        NodeKind::Image { source, .. } => {
            measure_image(node.width, node.height, source.size(), available)
        }
        NodeKind::Drawing(_) => Vector2::zero(),
    };

    let resolve = |length, content: f32| match length {
        Length::Fixed(value) => value,
        _ => content,
    };

    node.desired = Vector2::new(
        fit.ceil(
            resolve(node.width, content.x)
                .min(node.max_width)
                .max(node.min_width),
        ),
        fit.ceil(resolve(node.height, content.y).max(node.min_height)),
    );
    node.desired
}

/// The widest natural width among the stacks in `group` within `node`, including `node`: the
/// width each takes when measured without its own width, minimum, or a limit from its parent.
/// Nested lists keep their own groups.
pub(crate) fn widest_in_group(node: &mut Node, group: usize, fit: &Fit) -> f32 {
    if let NodeKind::Stack(props, _) = &node.kind
        && props.fit_group == Some(group)
    {
        let (width, min_width) = (node.width, node.min_width);
        (node.width, node.min_width) = (Length::Auto, 0.0);
        let natural = measure(node, f32::INFINITY, fit).x;
        (node.width, node.min_width) = (width, min_width);
        return natural;
    }
    node.children
        .iter_mut()
        .filter(|child| !matches!(child.kind, NodeKind::List(_)))
        .map(|child| widest_in_group(child, group, fit))
        .fold(0.0, f32::max)
}

/// State needed to build list rows during layout.
pub(crate) struct Realize<'a> {
    pub component: &'a dyn Any,
    pub ids: &'a mut Ids,
    pub metrics: &'a Metrics,
    pub fit: Fit<'a>,
    /// Whether content was built, whose declarations the window then follows.
    pub built: bool,
    /// The window's clock, for layouts that animate.
    pub now: Instant,
    /// Whether the system allows animation.
    pub animate: bool,
    /// Whether a layout asked to be arranged again at the next tick.
    pub relayout: bool,
}

/// Places a measured node and its descendants within `bounds`.
pub(crate) fn arrange(node: &mut Node, mut bounds: Rect, realize: &mut Realize) {
    let widest = node.max_width.max(node.min_width);
    if bounds.width() > widest {
        bounds.right = bounds.left + widest;
    }
    let bounds = realize.fit.snap(bounds);
    node.bounds = bounds;
    node.clip = None;
    arrange_kind(node, bounds, realize);
    node.ink = ink(node, &realize.fit);
}

/// Where an arranged node and its subtree can draw: its own ink rounded out to device pixels, and
/// each child's ink within the child's clip. Children that paint clips to the node's bounds, and
/// popup content, which paints as its own layer, are not included.
fn ink(node: &mut Node, fit: &Fit) -> Rect {
    use crate::paint::{RING_EXTENT, inflate, overflows, shadows};
    let bounds = node.bounds;
    let (own, children) = match &mut node.kind {
        NodeKind::Scroll(_)
        | NodeKind::TextField(_)
        | NodeKind::Image { .. }
        | NodeKind::Drawing(_) => (bounds, &node.children[..0]),
        NodeKind::List(_) => (inflate(bounds, RING_EXTENT), &node.children[..0]),
        NodeKind::Popup(_) => (Rect::default(), &node.children[..1]),
        NodeKind::Grid(_) | NodeKind::Panel(_) | NodeKind::Responsive(_) => {
            (Rect::default(), &node.children[..])
        }
        NodeKind::Stack(props, _) => {
            let mut own = bounds;
            if props.takes_focus() {
                own = inflate(bounds, RING_EXTENT);
            }
            if props.elevation > 0.0 {
                // A blur reaches three deviations beyond the rectangle it blurs.
                for (rect, deviation) in shadows(bounds, props.elevation) {
                    own = union(own, inflate(rect, 3.0 * deviation));
                }
            }
            (own, &node.children[..])
        }
        NodeKind::Label { text, links, .. } => {
            let mut own = Rect::default();
            if let Some(glyphs) = text.ink() {
                let line = text.built().unwrap();
                let origin = Text::origin(bounds, line);
                // Hinting and ClearType can reach a pixel beyond the outlines.
                own = inflate(glyphs.offset(origin.x, origin.y), 1.0 / fit.scale);
                if overflows(line, bounds) {
                    own = intersect(own, bounds);
                }
                for link in links.iter() {
                    for rect in line.range_bounds(link.range.clone()) {
                        let ring = inflate(rect.offset(origin.x, origin.y), RING_EXTENT);
                        own = union(own, ring);
                    }
                }
            }
            (own, &node.children[..])
        }
    };
    let mut ink = if is_empty(own) {
        own
    } else {
        Rect::new(
            (own.left * fit.scale).floor() / fit.scale,
            (own.top * fit.scale).floor() / fit.scale,
            (own.right * fit.scale).ceil() / fit.scale,
            (own.bottom * fit.scale).ceil() / fit.scale,
        )
    };
    for child in children {
        let child_ink = match child.clip {
            Some(clip) => intersect(child.ink, clip),
            None => child.ink,
        };
        ink = union(ink, child_ink);
    }
    ink
}

fn is_empty(rect: Rect) -> bool {
    rect.width() <= 0.0 || rect.height() <= 0.0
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

fn arrange_kind(node: &mut Node, bounds: Rect, realize: &mut Realize) {
    match &mut node.kind {
        NodeKind::List(list) => {
            arrange_list(list, &mut node.children, bounds, node.enabled, realize);
        }
        NodeKind::Responsive(state) => {
            arrange_responsive(state, &mut node.children, bounds, node.enabled, realize);
        }
        NodeKind::Scroll(scroll) => arrange_scroll(scroll, &mut node.children[0], bounds, realize),
        NodeKind::Popup(_) => arrange(&mut node.children[0], bounds, realize),
        NodeKind::TextField(field) => {
            let inner = bounds.width() - 2.0 * field.padding().x;
            if field.multiline {
                field.set_wrap(inner);
            } else {
                field.reveal(inner, realize.fit.text_system);
            }
            field.shape(realize.fit.text_system);
        }
        NodeKind::Label { text, .. } => text.fit(realize.fit.text_system, bounds.width()),
        NodeKind::Image {
            source,
            stretch,
            drawn,
        } => *drawn = realize.fit.snap(stretch.place(bounds, source.size())),
        NodeKind::Grid(grid) => arrange_grid(grid, &mut node.children, bounds, realize),
        NodeKind::Panel(layout) => {
            let layout = Rc::clone(layout);
            arrange_panel(&*layout, &mut node.children, bounds, realize);
        }
        NodeKind::Stack(props, _) => arrange_stack(props, &mut node.children, bounds, realize),
        NodeKind::Drawing(_) => {}
    }
}

/// Places a scroll view's content at its offsets, sized to the view or wider.
fn arrange_scroll(scroll: &mut ScrollState, child: &mut Node, bounds: Rect, realize: &mut Realize) {
    let mut viewport = bounds;
    let width = match child.width {
        Length::Fixed(_) => child.desired.x,
        _ if scroll.horizontal => bounds.width().max(child.desired.x),
        _ => bounds.width().max(realize.fit.ceil(child.min_width)),
    };
    // A horizontal scrollbar takes space under the content while it is wider than the view.
    let wider = scroll.horizontal && realize.fit.exceeds(width, bounds.width());
    if wider {
        viewport.bottom = (bounds.bottom - theme::SCROLLBAR_WIDTH).max(bounds.top);
    }
    scroll.viewport = viewport;
    // Content that fits gets the view's extent, so it has no scroll range. A view that does
    // not scroll horizontally clips content wider than it.
    scroll.extent_x = if wider { width } else { viewport.width() };
    scroll.offset_x = scroll.offset_x.clamp(0.0, scroll.max_offset_x());
    scroll.extent = if realize.fit.exceeds(child.desired.y, viewport.height()) {
        child.desired.y
    } else {
        viewport.height()
    };
    scroll.offset = scroll.offset.clamp(0.0, scroll.max_offset());
    let left = bounds.left - scroll.offset_x as f32;
    let top = bounds.top - scroll.offset as f32;
    let content = Rect::from_xywh(left, top, width, scroll.extent);
    arrange(child, content, realize);
}

/// Places a stack's children along its axis: fixed and auto children at their desired sizes,
/// `Fill` children sharing the rest, and each aligned across.
fn arrange_stack(props: &StackProps, children: &mut [Node], bounds: Rect, realize: &mut Realize) {
    let axis = props.axis;
    let (spacing, padding) = realize.fit.stack(props);
    let (align, justify) = (props.align, props.justify);

    let left = bounds.left + padding.left;
    let top = bounds.top + padding.top;
    let inner = Rect::new(
        left,
        top,
        (bounds.right - padding.right).max(left),
        (bounds.bottom - padding.bottom).max(top),
    );
    let inner_size = Vector2::new(inner.width(), inner.height());
    let available_main = main_of(axis, inner_size);
    let available_cross = cross_of(axis, inner_size);

    let gaps = flowing(children).saturating_sub(1) as f32 * spacing;
    let mut fixed = 0.0;
    let mut weights = 0.0;
    for child in children.iter().filter(|child| child.in_flow()) {
        match length(axis, child) {
            Length::Fill(weight) => weights += weight.max(0.0),
            _ => fixed += main_of(axis, child.desired),
        }
    }
    let remaining = (available_main - gaps - fixed).max(0.0);

    let mut position = if weights > 0.0 {
        0.0
    } else {
        match justify {
            Align::Start | Align::Stretch => 0.0,
            Align::Center => realize.fit.round(remaining / 2.0),
            Align::End => remaining,
        }
    };
    let fit = realize.fit;
    let mut shares = fit
        .fill_shares(remaining, &fills(axis, children, &fit))
        .into_iter();
    for child in children {
        if !child.in_flow() {
            arrange(
                child,
                Rect::from_xywh(inner.left, inner.top, 0.0, 0.0),
                realize,
            );
            continue;
        }
        let main = match length(axis, child) {
            Length::Fill(_) => shares.next().unwrap(),
            _ => main_of(axis, child.desired),
        };

        let cross_length = length(cross_axis(axis), child);
        let desired_cross = cross_of(axis, child.desired).min(available_cross);
        let stretch = match cross_length {
            Length::Fill(_) => true,
            Length::Auto => align == Align::Stretch,
            Length::Fixed(_) => false,
        };
        // Explicit and minimum sizes are kept when the stack is too small, and clipped to it.
        let least = match cross_length {
            Length::Fixed(_) => cross_of(axis, child.desired),
            _ => fit.ceil(cross_of(
                axis,
                Vector2::new(child.min_width, child.min_height),
            )),
        };
        let (cross_offset, cross) = if stretch {
            (0.0, available_cross)
        } else {
            let free = available_cross - desired_cross;
            let offset = match align {
                Align::Start | Align::Stretch => 0.0,
                Align::Center => realize.fit.round(free / 2.0),
                Align::End => free,
            };
            (offset, desired_cross)
        };
        let cross = cross.max(least);

        let origin = vector(axis, position, cross_offset);
        let size = vector(axis, main, cross);
        arrange(
            child,
            Rect::from_xywh(inner.left + origin.x, inner.top + origin.y, size.x, size.y),
            realize,
        );
        if cross > available_cross {
            let at = vector(axis, position, 0.0);
            let size = vector(axis, main, available_cross);
            child.clip = Some(Rect::from_xywh(
                inner.left + at.x,
                inner.top + at.y,
                size.x,
                size.y,
            ));
        }
        position += main + spacing;
    }
}

fn track(tracks: &[Length], index: usize) -> Length {
    tracks.get(index).copied().unwrap_or(Length::Auto)
}

/// The number of rows and columns: those declared, and any more the cells of children in flow
/// use. A modal overlay's cell adds no track, so declaring it does not move the content.
fn grid_counts(grid: &GridState, children: &[Node]) -> (usize, usize) {
    let mut rows = grid.props.rows.len();
    let mut columns = grid.props.columns.len();
    for (_, cell) in children
        .iter()
        .zip(&grid.cells)
        .filter(|(child, _)| child.in_flow())
    {
        rows = rows.max(cell.row.saturating_add(cell.rows));
        columns = columns.max(cell.column.saturating_add(cell.columns));
    }
    (rows, columns)
}

/// The children laid out in cells, with their cells, leaving out modal overlays.
fn in_cells<'a>(
    children: &'a mut [Node],
    cells: &'a [GridCell],
) -> impl Iterator<Item = (&'a mut Node, &'a GridCell)> {
    children
        .iter_mut()
        .zip(cells)
        .filter(|(child, _)| child.in_flow())
}

fn grid_spacing(grid: &GridState, fit: &Fit) -> (f32, f32) {
    (
        fit.round(grid.props.column_spacing),
        fit.round(grid.props.row_spacing),
    )
}

/// The size of a run of tracks and the gaps between them.
fn total(sizes: &[f32], spacing: f32) -> f32 {
    sizes.iter().sum::<f32>() + sizes.len().saturating_sub(1) as f32 * spacing
}

/// Computes the column widths for the width inside the padding, measuring each child against
/// the width it can have, as a row measures its children: `Fixed` columns first, then `Auto`
/// columns in order against what remains, then children spanning columns other than `Fill`,
/// which widen the last `Auto` column they span. `Fill` columns share the rest, and their
/// children are measured at that width. With no width limit, `Fill` columns are `Auto`.
fn grid_columns(grid: &mut GridState, children: &mut [Node], inner: f32, fit: &Fit) {
    let (_, count) = grid_counts(grid, children);
    let (spacing, _) = grid_spacing(grid, fit);
    let kinds: Vec<_> = (0..count)
        .map(|column| match track(&grid.props.columns, column) {
            Length::Fill(_) if !inner.is_finite() => Length::Auto,
            length => length,
        })
        .collect();
    let mut widths: Vec<_> = kinds
        .iter()
        .map(|kind| match kind {
            Length::Fixed(width) => fit.ceil(*width),
            _ => 0.0,
        })
        .collect();
    let mut used = total(&widths, spacing);
    let cells = &grid.cells;
    let fills = |cell: &GridCell| {
        kinds[cell.column..cell.column + cell.columns]
            .iter()
            .any(|kind| matches!(kind, Length::Fill(_)))
    };

    for child in children.iter_mut().filter(|child| !child.in_flow()) {
        measure(child, inner, fit);
    }

    for column in 0..count {
        if kinds[column] != Length::Auto {
            continue;
        }
        let room = (inner - used).max(0.0);
        let mut width = 0.0f32;
        for (child, _) in
            in_cells(children, cells).filter(|(_, cell)| cell.columns == 1 && cell.column == column)
        {
            width = width.max(measure(child, room, fit).x);
        }
        widths[column] = width;
        used += width;
    }

    for (child, cell) in in_cells(children, cells) {
        if fills(cell) || (cell.columns == 1 && kinds[cell.column] == Length::Auto) {
            continue;
        }
        let span = cell.column..cell.column + cell.columns;
        let spanned = total(&widths[span.clone()], spacing);
        match span.rev().find(|&column| kinds[column] == Length::Auto) {
            Some(last) => {
                let room = spanned + (inner - used).max(0.0);
                let excess = (measure(child, room, fit).x - spanned).max(0.0);
                widths[last] += excess;
                used += excess;
            }
            None => {
                measure(child, spanned, fit);
            }
        }
    }

    let weights: f32 = kinds
        .iter()
        .map(|kind| match kind {
            Length::Fill(weight) => *weight,
            _ => 0.0,
        })
        .sum();
    let mut share = fit.shares((inner - used).max(0.0), weights);
    for (width, kind) in widths.iter_mut().zip(&kinds) {
        if let Length::Fill(weight) = kind {
            *width = share(*weight);
        }
    }
    for (child, cell) in in_cells(children, cells).filter(|(_, cell)| fills(cell)) {
        let span = cell.column..cell.column + cell.columns;
        measure(child, total(&widths[span], spacing), fit);
    }

    grid.widths = widths;
    grid.inner = inner;
}

/// The height of each row from its children's measured heights. `Fill` rows take their
/// content's height here; arrange shares out the room. A child spanning rows heightens the last
/// `Auto` row it spans, or else the last `Fill` row.
fn grid_rows(grid: &GridState, children: &[Node], fit: &Fit) -> Vec<f32> {
    let (count, _) = grid_counts(grid, children);
    let (_, spacing) = grid_spacing(grid, fit);
    let kinds: Vec<_> = (0..count).map(|row| track(&grid.props.rows, row)).collect();
    let mut heights: Vec<_> = kinds
        .iter()
        .map(|kind| match kind {
            Length::Fixed(height) => fit.ceil(*height),
            _ => 0.0,
        })
        .collect();
    let flowing = || {
        children
            .iter()
            .zip(&grid.cells)
            .filter(|(child, _)| child.in_flow())
    };
    for (child, cell) in flowing().filter(|(_, cell)| cell.rows == 1) {
        if !matches!(kinds[cell.row], Length::Fixed(_)) {
            heights[cell.row] = heights[cell.row].max(child.desired.y);
        }
    }
    for (child, cell) in flowing().filter(|(_, cell)| cell.rows > 1) {
        let span = cell.row..cell.row + cell.rows;
        let excess = child.desired.y - total(&heights[span.clone()], spacing);
        let target = span
            .clone()
            .rev()
            .find(|&row| kinds[row] == Length::Auto)
            .or_else(|| {
                span.rev()
                    .find(|&row| matches!(kinds[row], Length::Fill(_)))
            });
        if let (Some(row), true) = (target, excess > 0.0) {
            heights[row] += excess;
        }
    }
    heights
}

/// Where a child goes within the room its cell gives in one direction, as a stack places its
/// children across its direction.
fn place_in_cell(
    length: Length,
    desired: f32,
    least: f32,
    room: f32,
    align: Align,
    fit: &Fit,
) -> (f32, f32) {
    let stretch = match length {
        Length::Fill(_) => true,
        Length::Auto => align == Align::Stretch,
        Length::Fixed(_) => false,
    };
    let (offset, size) = if stretch {
        (0.0, room)
    } else {
        let size = desired.min(room);
        let offset = match align {
            Align::Start | Align::Stretch => 0.0,
            Align::Center => fit.round((room - size) / 2.0),
            Align::End => room - size,
        };
        (offset, size)
    };
    (offset, size.max(least))
}

fn arrange_grid(grid: &mut GridState, children: &mut [Node], bounds: Rect, realize: &mut Realize) {
    let fit = realize.fit;
    let padding = fit.insets(grid.props.padding);
    let left = bounds.left + padding.left;
    let top = bounds.top + padding.top;
    let inner = Rect::new(
        left,
        top,
        (bounds.right - padding.right).max(left),
        (bounds.bottom - padding.bottom).max(top),
    );
    // Measured at another width, as when the parent stretches the grid: the columns, and the
    // heights of children that wrap, change with it.
    if (inner.width() - grid.inner).abs() > 1e-3 {
        grid_columns(grid, children, inner.width(), &fit);
    }
    let mut heights = grid_rows(grid, children, &fit);
    let (column_spacing, row_spacing) = grid_spacing(grid, &fit);

    let mut fixed = total(&heights, row_spacing);
    let mut weights = 0.0;
    for (row, height) in heights.iter().enumerate() {
        if let Length::Fill(weight) = track(&grid.props.rows, row) {
            weights += weight;
            fixed -= height;
        }
    }
    if weights > 0.0 {
        let mut share = fit.shares((inner.height() - fixed).max(0.0), weights);
        for (row, height) in heights.iter_mut().enumerate() {
            if let Length::Fill(weight) = track(&grid.props.rows, row) {
                *height = share(weight);
            }
        }
    }

    let starts = |sizes: &[f32], origin: f32, spacing: f32| {
        let mut at = origin;
        sizes
            .iter()
            .map(|size| {
                let start = at;
                at += size + spacing;
                start
            })
            .collect::<Vec<_>>()
    };
    let lefts = starts(&grid.widths, inner.left, column_spacing);
    let tops = starts(&heights, inner.top, row_spacing);

    for (child, cell) in children.iter_mut().zip(&grid.cells) {
        if !child.in_flow() {
            arrange(
                child,
                Rect::from_xywh(inner.left, inner.top, 0.0, 0.0),
                realize,
            );
            continue;
        }
        let last_column = cell.column + cell.columns - 1;
        let last_row = cell.row + cell.rows - 1;
        let slot = Rect::new(
            lefts[cell.column],
            tops[cell.row],
            lefts[last_column] + grid.widths[last_column],
            tops[last_row] + heights[last_row],
        );
        let least = |length, desired, min: f32| match length {
            Length::Fixed(_) => desired,
            _ => fit.ceil(min),
        };
        let (x, width) = place_in_cell(
            child.width,
            child.desired.x,
            least(child.width, child.desired.x, child.min_width),
            slot.width(),
            grid.props.justify,
            &fit,
        );
        let (y, height) = place_in_cell(
            child.height,
            child.desired.y,
            least(child.height, child.desired.y, child.min_height),
            slot.height(),
            grid.props.align,
            &fit,
        );
        arrange(
            child,
            Rect::from_xywh(slot.left + x, slot.top + y, width, height),
            realize,
        );
        if width > slot.width() || height > slot.height() {
            child.clip = Some(slot);
        }
    }
}

/// Places the content of open popups, in tree order, after the rest of the layout so anchors are
/// in their final positions.
pub(crate) fn arrange_popups(node: &mut Node, window: Rect, realize: &mut Realize) {
    if let (NodeKind::Popup(state), [anchor, content]) = (&node.kind, &mut node.children[..]) {
        arrange_popups(anchor, window, realize);
        let bounds = if state.modal {
            center(content, window, realize.fit)
        } else if let Some(at) = state.at {
            place(at, content, window, 0.0)
        } else if state.side {
            beside(anchor.bounds, content, window, theme::POPUP_GAP)
        } else {
            place(anchor.bounds, content, window, theme::POPUP_GAP)
        };
        arrange(content, bounds, realize);
        arrange_popups(content, window, realize);
        return;
    }
    for child in &mut node.children {
        arrange_popups(child, window, realize);
    }
}

/// Below the anchor, or above it when the content does not fit below and there is more room
/// above, `gap` away from it and limited to the window.
pub(crate) fn place(anchor: Rect, content: &Node, window: Rect, gap: f32) -> Rect {
    let desired = content.desired;
    let width = match content.width {
        Length::Fill(_) => desired.x.max(anchor.width()),
        _ => desired.x,
    }
    .min(window.width());
    let below = (window.bottom - anchor.bottom - gap).max(0.0);
    let above = (anchor.top - window.top - gap).max(0.0);
    let (top, height) = if desired.y <= below || below >= above {
        (anchor.bottom + gap, desired.y.min(below))
    } else {
        let height = desired.y.min(above);
        (anchor.top - gap - height, height)
    };
    let left = anchor.left.min(window.right - width).max(window.left);
    Rect::from_xywh(left, top, width, height)
}

/// To the right of the anchor, or to its left when the content does not fit on the right and
/// there is more room on the left, `gap` away from it. The tops are aligned, moved up as needed to
/// keep the content within the window.
pub(crate) fn beside(anchor: Rect, content: &Node, window: Rect, gap: f32) -> Rect {
    let width = content.desired.x.min(window.width());
    let height = content.desired.y.min(window.height());
    let right = (window.right - anchor.right - gap).max(0.0);
    let left = (anchor.left - window.left - gap).max(0.0);
    let x = if width <= right || right >= left {
        anchor.right + gap
    } else {
        anchor.left - gap - width
    };
    let x = x.min(window.right - width).max(window.left);
    let y = anchor.top.min(window.bottom - height).max(window.top);
    Rect::from_xywh(x, y, width, height)
}

/// The content of a modal overlay, centered in the window at its desired size, limited to the
/// window. A Fill length fills the window.
fn center(content: &Node, window: Rect, fit: Fit) -> Rect {
    let size = |length, desired: f32, room: f32| match length {
        Length::Fill(_) => room,
        _ => desired.min(room),
    };
    let width = size(content.width, content.desired.x, window.width());
    let height = size(content.height, content.desired.y, window.height());
    let left = window.left + fit.round((window.width() - width) / 2.0);
    let top = window.top + fit.round((window.height() - height) / 2.0);
    Rect::from_xywh(left, top, width, height)
}

/// The number of children a stack lays out in a line, leaving out modal overlays.
fn flowing(children: &[Node]) -> usize {
    children.iter().filter(|child| child.in_flow()).count()
}

fn cross_axis(axis: Axis) -> Axis {
    match axis {
        Axis::Horizontal => Axis::Vertical,
        Axis::Vertical => Axis::Horizontal,
    }
}

fn arrange_list(
    list: &mut ListState,
    children: &mut Vec<Node>,
    bounds: Rect,
    enabled: bool,
    realize: &mut Realize,
) {
    // The header decides the width of the content, and a horizontal scrollbar under the rows
    // takes space when the content is wider than the list.
    let (header, _) = list.split_mut(children);
    let (width, header_height) = match header {
        Some(header) => {
            let size = measure(header, bounds.width(), &realize.fit);
            (size.x.max(bounds.width()), size.y.min(bounds.height()))
        }
        None => (bounds.width(), 0.0),
    };
    let width = if realize.fit.exceeds(width, bounds.width()) {
        width
    } else {
        bounds.width()
    };
    list.extent_x = width;
    list.scale = realize.fit.scale;
    let bar = if width > bounds.width() {
        theme::SCROLLBAR_WIDTH
    } else {
        0.0
    };
    let top = bounds.top + header_height;
    list.viewport = realize.fit.snap(Rect::new(
        bounds.left,
        top,
        bounds.right,
        (bounds.bottom - bar).max(top),
    ));
    list.offset_x = list.offset_x.clamp(0.0, list.max_offset_x());
    list.offset = list.offset.clamp(0.0, list.max_offset());
    let left = bounds.left - list.offset_x as f32;
    if let (Some(header), _) = list.split_mut(children) {
        let height = header.desired.y;
        let place = Rect::from_xywh(left, bounds.top, width, height);
        arrange(header, place, realize);
    }

    let visible = list.visible();
    if list.realized.as_ref() != Some(&visible) {
        let rows = Rc::clone(&list.rows);
        let elements = visible
            .clone()
            .map(|index| {
                let mut element = rows(realize.component, (index, list.tree_item(index)));
                element.key.get_or_insert(Key(index as u64));
                element
            })
            .collect();
        let mut old = children.split_off(list.header as usize);
        // Rows that leave give their sessions back before the rows that stay or arrive are
        // declared, so each session goes to the first row declaring it.
        for row in &mut old {
            release_sessions(row, None);
        }
        children.extend(reconcile_children(
            old,
            elements,
            realize.ids,
            Scope {
                enabled,
                metrics: realize.metrics,
            },
        ));
        list.realized = Some(visible.clone());
        realize.built = true;
    }

    let (_, rows) = list.split_mut(children);
    match list.selected {
        None => list.selected_key = None,
        Some(selected) => {
            if let Some(row) = selected
                .checked_sub(visible.start)
                .and_then(|index| rows.get(index))
            {
                list.selected_key = row.key;
            }
        }
    }
    for (index, child) in visible.zip(rows.iter_mut()) {
        measure(child, width, &realize.fit);
        let top = list.viewport.top + list.row_top(index);
        let slot = Rect::from_xywh(left, top, width, list.row_height);
        arrange(child, slot, realize);
        // As in a grid cell, a row whose content overflows its slot is clipped to it.
        let fit = realize.fit;
        if fit.exceeds(child.desired.x, width) || fit.exceeds(child.desired.y, list.row_height) {
            child.clip = Some(slot);
        }
    }
}

pub(crate) fn intersect(a: Rect, b: Rect) -> Rect {
    let left = a.left.max(b.left);
    let top = a.top.max(b.top);
    Rect::new(
        left,
        top,
        a.right.min(b.right).max(left),
        a.bottom.min(b.bottom).max(top),
    )
}
