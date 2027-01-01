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

/// Rounds layout values to whole device pixels, as the built-in layouts do. Returned by
/// [`Measure::rounding`] and [`Arrange::rounding`], so a [`Layout`] measures children against the
/// same widths it arranges them at.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rounding {
    scale: f32,
}

impl Rounding {
    /// Device pixels per device-independent pixel.
    pub fn scale(&self) -> f32 {
        self.scale
    }

    /// Rounds `value` to the nearest whole device pixel, for spacing, padding, and centering
    /// offsets.
    pub fn round(&self, value: f32) -> f32 {
        (value * self.scale).round() / self.scale
    }

    /// Rounds `value` up to a whole device pixel, never below zero, for sizes that must keep
    /// their content.
    pub fn ceil(&self, value: f32) -> f32 {
        // The tolerance keeps float noise from adding a pixel to an exact size.
        ((value * self.scale - 1e-3).ceil() / self.scale).max(0.0)
    }

    /// Divides `remaining` into whole device pixels in proportion to weights that add up to
    /// `weights`, by rounding the running total, so the shares add up exactly. Call the returned
    /// function with each weight in order.
    pub fn shares(self, remaining: f32, weights: f32) -> impl FnMut(f32) -> f32 {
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
}

impl Fit<'_> {
    pub fn rounding(&self) -> Rounding {
        Rounding { scale: self.scale }
    }

    pub fn ceil(&self, value: f32) -> f32 {
        self.rounding().ceil(value)
    }

    pub fn round(&self, value: f32) -> f32 {
        self.rounding().round(value)
    }

    pub(crate) fn snap(&self, rect: Rect) -> Rect {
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
    pub(crate) fn exceeds(&self, content: f32, room: f32) -> bool {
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

    /// Divide the space in flow order. Only a child that falls below its minimum needs
    /// storage: keep its minimum and divide the rest again among the other children.
    fn fill_shares(
        &self,
        axis: Axis,
        children: &[Node],
        remaining: f32,
    ) -> (f32, impl FnMut(f32) -> f32 + use<>) {
        let fills = || {
            children
                .iter()
                .filter_map(|child| {
                    if let Length::Fill(weight) = length(axis, child)
                        && child.in_flow()
                    {
                        let min = main_of(axis, Vector2::new(child.min_width, child.min_height));
                        Some((weight, min))
                    } else {
                        None
                    }
                })
                .enumerate()
        };
        let mut kept = Vec::<Option<f32>>::new();
        let mut total = 0.0;
        let mut share = loop {
            let (mut weights, mut free) = (0.0, remaining);
            let mut constrained = false;
            for (index, (weight, min)) in fills() {
                if let Some(Some(length)) = kept.get(index) {
                    free -= length;
                } else {
                    weights += weight.max(0.0);
                    constrained |= min > 0.0;
                }
            }
            if kept.is_empty() {
                total = weights;
            }
            let mut share = self.rounding().shares(free.max(0.0), weights);
            let mut changed = false;
            if constrained {
                for (index, (weight, min)) in fills() {
                    let min = self.ceil(min);
                    if !matches!(kept.get(index), Some(Some(_))) && share(weight) < min {
                        kept.resize(children.len(), None);
                        kept[index] = Some(min);
                        changed = true;
                    }
                }
            }
            if !changed {
                break self.rounding().shares(free.max(0.0), weights);
            }
        };
        let mut fixed = kept.into_iter();
        (total, move |weight| {
            fixed.next().flatten().unwrap_or_else(|| share(weight))
        })
    }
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
                    let (_, mut share) =
                        fit.fill_shares(axis, &node.children, (inner - used).max(0.0));
                    for child in &mut node.children {
                        if let Length::Fill(weight) = child.width
                            && child.in_flow()
                        {
                            add(measure(child, share(weight), fit));
                        }
                    }
                }
            }
            vector(axis, main + gaps, cross)
                + Vector2::new(padding.left + padding.right, padding.top + padding.bottom)
        }
        NodeKind::Panel(layout) => layout.measure(available, &mut node.children, fit),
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
        // Rows are measured when they are realized during arrange.
        NodeKind::List(_) => Vector2::zero(),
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
    if node.fit_group() == Some(group) {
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

/// Filling a placed subtree can build and place new nodes.
pub(crate) struct Realize<'a> {
    pub placement: Placement<'a>,
    pub component: &'a dyn Any,
    pub ids: &'a mut Ids,
    pub metrics: &'a Metrics,
    pub changes: ContentChanges,
    /// Layouts and gliding viewports that requested a frame, with the area each could see.
    pub frames: Vec<FrameRequest>,
    /// Popup content starts at the window clip, not the clip of its anchor.
    pub window: Rect,
    pub popup_area: PopupArea,
}

#[derive(Clone, Copy)]
pub(crate) struct FrameRequest {
    id: NodeId,
    visible: Rect,
    row: Option<Rect>,
}

/// Placement has no component to call builders on or ids to create nodes with.
pub(crate) struct Placement<'a> {
    pub fit: Fit<'a>,
    pub focused: Option<NodeId>,
    /// Widths before the first and after the last placement of the focused wrapping text area.
    pub wrap_widths: Option<(f32, f32)>,
    /// The window's clock, for layouts that animate.
    pub now: Instant,
    /// Whether this arrangement draws a frame, so the clock is current. Layout between frames
    /// reads the clock of the last one.
    pub frame: bool,
    /// Whether the system allows animation.
    pub animate: bool,
}

pub(crate) fn place_and_fill(node: &mut Node, bounds: Rect, realize: &mut Realize) {
    arrange(node, bounds, &mut realize.placement);
    fill(node, realize.window, None, None, realize);
}

/// Places measured content without calling builders.
pub(crate) fn arrange(node: &mut Node, mut bounds: Rect, realize: &mut Placement) {
    let widest = node.max_width.max(node.min_width);
    if bounds.width() > widest {
        bounds.right = bounds.left + widest;
    }
    let bounds = realize.fit.snap(bounds);
    if realize.focused == Some(node.id)
        && let NodeKind::TextField(field) = &node.kind
        && field.multiline
        && field.wraps
    {
        let widths = realize
            .wrap_widths
            .get_or_insert((node.bounds.width(), bounds.width()));
        widths.1 = bounds.width();
    }
    node.bounds = bounds;
    node.clip = None;
    glide(node, realize);
    arrange_kind(node, bounds, realize);
}

/// Moves a viewport's glides to their offsets at the window's clock.
/// A glide starts at the first frame after the wheel, so an idle gap before it is not
/// skipped. With animation off, glides end at once.
fn glide(node: &mut Node, realize: &Placement) {
    for axis in [Axis::Horizontal, Axis::Vertical] {
        let Some((offset, glide, _)) = node.scroller_mut(axis) else {
            return;
        };
        let Some(state) = glide else {
            continue;
        };
        let (next, done) = if !realize.animate {
            (state.to, true)
        } else if state.start.is_none() && !realize.frame {
            (*offset, false)
        } else {
            state.step(realize.now)
        };
        *offset = next;
        if done {
            *glide = None;
        }
    }
}

/// Arranges the target again within its clip. A panel can refine its scroll extent without
/// changing the layout of the rest of the window.
pub(crate) fn rearrange(node: &mut Node, target: FrameRequest, realize: &mut Realize) {
    rearrange_in(node, target, None, realize);
}

fn rearrange_in(
    node: &mut Node,
    target: FrameRequest,
    parent: Option<&mut ScrollViewState>,
    realize: &mut Realize,
) -> bool {
    if node.id == target.id {
        let clip = node.clip;
        arrange(node, node.bounds, &mut realize.placement);
        node.clip = clip;
        fill(node, target.visible, target.row, parent, realize);
        return true;
    }
    if let NodeKind::Scroll(view) = &mut node.kind {
        return rearrange_in(&mut node.children[0], target, Some(view), realize);
    }
    (node.children.iter_mut()).any(|child| rearrange_in(child, target, None, realize))
}

pub(crate) fn is_empty(rect: Rect) -> bool {
    rect.width() <= 0.0 || rect.height() <= 0.0
}

fn arrange_kind(node: &mut Node, bounds: Rect, realize: &mut Placement) {
    match &mut node.kind {
        NodeKind::List(list) => arrange_list(list, &mut node.children, bounds, realize),
        NodeKind::Scroll(scroll) => arrange_scroll(scroll, &mut node.children[0], bounds, realize),
        NodeKind::Popup(_) => arrange(&mut node.children[0], bounds, realize),
        NodeKind::TextField(field) => {
            if field.multiline {
                field.set_wrap(bounds.width() - 2.0 * field.padding().x);
            } else {
                field.reveal(bounds, realize.fit.text_system);
            }
            field.shape(realize.fit.text_system);
        }
        NodeKind::Label { text, .. } => text.fit(realize.fit.text_system, bounds.width()),
        NodeKind::Image {
            source,
            stretch,
            drawn,
        } => *drawn = realize.fit.snap(stretch.place(bounds, source.size())),
        // Any custom layout can call Arrange::build, even with declared children.
        NodeKind::Panel(_) => {}
        NodeKind::Stack(props, _) => arrange_stack(props, &mut node.children, bounds, realize),
        NodeKind::Drawing(_) => {}
    }
}

impl ScrollState {
    /// Translate from the child's last arrangement to the current horizontal offset.
    pub fn place_x(&self, child: Rect, rect: Rect) -> Rect {
        let dx = self.content_left() - child.left;
        let rounding = Rounding { scale: self.scale };
        Rect {
            left: rounding.round(rect.left + dx),
            right: rounding.round(rect.right + dx),
            ..rect
        }
    }

    /// Translate a row or scroll view's content to the current vertical offset.
    pub fn place_y(&self, child: Rect, row: f64, rect: Rect) -> Rect {
        let dy = self.content_top(row) - child.top;
        let rounding = Rounding { scale: self.scale };
        Rect {
            top: rounding.round(rect.top + dy),
            bottom: rounding.round(rect.bottom + dy),
            ..rect
        }
    }

    /// Snap positions and offsets in content space. Moving the viewport must not change
    /// the result, and scrolling to a boundary must cancel that boundary exactly.
    pub fn content_pixels(&self, distance: f64) -> f64 {
        (distance * self.scale as f64).round_ties_even()
    }

    pub fn content_left(&self) -> f32 {
        self.viewport.left - (self.content_pixels(self.offset_x) / self.scale as f64) as f32
    }

    pub fn content_top(&self, row: f64) -> f32 {
        self.viewport.top + (row - self.content_pixels(self.offset) / self.scale as f64) as f32
    }

    /// The viewport and horizontal extent. Reserve space for the bar only if it scrolls.
    fn fit_width(mut bounds: Rect, width: f32, fit: &Fit) -> (Rect, f32) {
        if fit.exceeds(width, bounds.width()) {
            bounds.bottom = (bounds.bottom - theme::SCROLLBAR_WIDTH).max(bounds.top);
            (bounds, width)
        } else {
            (bounds, bounds.width())
        }
    }

    fn arrange(&mut self, viewport: Rect, width: f32, fit: &Fit) {
        self.viewport = viewport;
        self.extent_x = width;
        self.scale = fit.scale;
        self.offset_x = self.offset_x.clamp(0.0, self.max_offset_x());
    }

    fn clamp_y(&mut self, extent: f64) {
        self.offset = self.offset.clamp(0.0, self.max_offset(extent));
    }
}

impl ScrollViewState {
    /// The same anchor applies when measuring the content and when a virtual panel refines
    /// that measurement. A wheel glide targets the end or moves with the row being read.
    pub(crate) fn set_height(&mut self, height: f32, previous_end: f64, shift: f64, fit: &Fit) {
        let scroll = &mut self.scroll;
        let viewport = scroll.viewport.height();
        self.extent = if fit.exceeds(height, viewport) {
            height
        } else {
            viewport
        };
        let end = scroll.max_offset(self.extent as f64);
        let anchor = self.anchor.get_or_insert_with(|| ScrollAnchor {
            offset: scroll.offset,
            following: self.follow_end
                && scroll.glide.map_or(scroll.offset, |glide| glide.to) == previous_end,
        });
        anchor.offset += shift;
        scroll.offset = anchor.offset;
        if let Some(glide) = &mut scroll.glide {
            glide.from += shift;
            glide.to = if anchor.following {
                end
            } else {
                glide.to + shift
            };
        } else if anchor.following {
            scroll.offset = end;
        }
        scroll.clamp_y(self.extent as f64);
    }
}

/// Places a scroll view's content at its offsets, sized to the view or wider.
fn arrange_scroll(
    view: &mut ScrollViewState,
    child: &mut Node,
    bounds: Rect,
    realize: &mut Placement,
) {
    let scroll = &mut view.scroll;
    let width = match child.width {
        Length::Fixed(_) => child.desired.x,
        _ if view.horizontal => bounds.width().max(child.desired.x),
        _ => bounds.width().max(realize.fit.ceil(child.min_width)),
    };
    let (viewport, extent_x) = if view.horizontal {
        ScrollState::fit_width(bounds, width, &realize.fit)
    } else {
        (bounds, bounds.width())
    };
    let previous_end = scroll.max_offset(view.extent as f64);
    scroll.arrange(viewport, extent_x, &realize.fit);
    view.set_height(child.desired.y, previous_end, 0.0, &realize.fit);
    let scroll = &view.scroll;
    let content = Rect::from_xywh(
        scroll.content_left(),
        scroll.content_top(0.0),
        width,
        view.extent,
    );
    arrange(child, content, realize);
}

/// Places a stack's children along its axis: fixed and auto children at their desired sizes,
/// `Fill` children sharing the rest, and each aligned across.
fn arrange_stack(props: &StackProps, children: &mut [Node], bounds: Rect, realize: &mut Placement) {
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
    for child in children.iter().filter(|child| child.in_flow()) {
        if !matches!(length(axis, child), Length::Fill(_)) {
            fixed += main_of(axis, child.desired);
        }
    }
    let remaining = (available_main - gaps - fixed).max(0.0);
    let fit = realize.fit;
    let (weights, mut share) = fit.fill_shares(axis, children, remaining);

    let mut position = if weights > 0.0 {
        0.0
    } else {
        match justify {
            Align::Start | Align::Stretch => 0.0,
            Align::Center => realize.fit.round(remaining / 2.0),
            Align::End => remaining,
        }
    };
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
            Length::Fill(weight) => share(weight),
            _ => main_of(axis, child.desired),
        };

        let (cross_offset, cross) =
            place_in_cell(child, cross_axis(axis), available_cross, align, &fit);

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

/// Aligns a child along one axis of a panel cell or across a stack. The parent clips any
/// fixed or minimum size that exceeds the available room.
pub(crate) fn place_in_cell(
    child: &Node,
    axis: Axis,
    room: f32,
    align: Align,
    fit: &Fit,
) -> (f32, f32) {
    let length = length(axis, child);
    let desired = main_of(axis, child.desired);
    let least = match length {
        Length::Fixed(_) => desired,
        _ => fit.ceil(main_of(
            axis,
            Vector2::new(child.min_width, child.min_height),
        )),
    };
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

/// Popups can use the title bar, but never put a control under the system buttons.
#[derive(Clone, Copy)]
pub(crate) struct PopupArea {
    pub visible: Rect,
    pub buttons: Rect,
}

impl PopupArea {
    pub fn place(self, place: impl Fn(Rect) -> Rect) -> Rect {
        let bounds = place(self.visible);
        if bounds.right > self.buttons.left && bounds.top < self.buttons.bottom {
            place(Rect {
                top: self.buttons.bottom.min(self.visible.bottom),
                ..self.visible
            })
        } else {
            bounds
        }
    }
}

/// Fill in rows, panel children or popup content. A virtual panel can refine a scroll view's
/// content extent without changing the viewport. Collect frame requests on the way back up.
fn fill(
    node: &mut Node,
    visible: Rect,
    mut row: Option<Rect>,
    mut parent: Option<&mut ScrollViewState>,
    realize: &mut Realize,
) {
    // A fixed-size ancestor can hide overflow from measure. Clip at the first crossing
    // of the row boundary so controls that fit can still draw their exterior focus rings.
    if let Some(slot) = row
        && (node.bounds.top < slot.top || node.bounds.bottom > slot.bottom)
    {
        node.clip = Some(node.clip.map_or(slot, |clip| intersect(clip, slot)));
        row = None;
    }
    // Whether a node that can ask for frames did.
    let mut requested = None;
    if let (NodeKind::Popup(state), [anchor, content]) = (&node.kind, &mut node.children[..]) {
        fill(anchor, visible, row, None, realize);
        let bounds = realize.popup_area.place(|window| {
            if state.modal {
                center(content, window, realize.placement.fit)
            } else if let Some(at) = state.at {
                place(at, content, window, 0.0)
            } else if state.side {
                beside(anchor.bounds, content, window, theme::POPUP_GAP)
            } else {
                place(anchor.bounds, content, window, theme::POPUP_GAP)
            }
        });
        place_and_fill(content, bounds, realize);
    } else {
        match &mut node.kind {
            NodeKind::List(list) => {
                fill_list(node.id, list, &mut node.children, node.enabled, realize);
                let scroll = &list.scroll;
                requested = Some(scroll.glide.is_some() || scroll.glide_x.is_some());
                let inner = intersect(visible, scroll.viewport);
                let mut children = node.children.iter_mut();
                if list.header {
                    fill(children.next().unwrap(), visible, row, None, realize);
                }
                for child in children {
                    let slot = child.clip.is_none().then_some(child.bounds);
                    fill(child, inner, slot, None, realize);
                }
            }
            NodeKind::Scroll(view) => {
                let inner = intersect(visible, view.scroll.viewport);
                fill(&mut node.children[0], inner, None, Some(view), realize);
                requested = Some(view.scroll.glide.is_some() || view.scroll.glide_x.is_some());
            }
            _ => {
                if let NodeKind::Panel(layout) = &mut node.kind {
                    let scroll = parent
                        .as_deref_mut()
                        .filter(|_| node.height == Length::Auto)
                        .map(|view| ScrollContent {
                            view,
                            desired: &mut node.desired.y,
                            minimum: node.min_height,
                        });
                    requested = Some(layout.arrange(
                        &mut node.children,
                        &mut node.bounds,
                        visible,
                        node.enabled,
                        scroll,
                        realize,
                    ));
                }
                for child in &mut node.children {
                    fill(child, visible, row, None, realize);
                }
            }
        }
    }
    if let Some(view) = parent {
        view.anchor = None;
    }
    // A frame can fill a node twice: for its own request, then within an ancestor that gives it
    // another viewport. Only the last says what to do next.
    if let Some(requested) = requested {
        realize.frames.retain(|frame| frame.id != node.id);
        if requested {
            realize.frames.push(FrameRequest {
                id: node.id,
                visible,
                row,
            });
        }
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
    let start = (anchor.bottom + gap).max(window.top);
    let below = (window.bottom - start).max(0.0);
    let end = (anchor.top - gap).min(window.bottom);
    let above = (end - window.top).max(0.0);
    let (top, height) = if desired.y <= below || below >= above {
        (start, desired.y.min(below))
    } else {
        let height = desired.y.min(above);
        (end - height, height)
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
    children: &mut [Node],
    bounds: Rect,
    realize: &mut Placement,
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
    let rows = Rect {
        top: bounds.top + header_height,
        ..bounds
    };
    let (viewport, width) = ScrollState::fit_width(rows, width, &realize.fit);
    let viewport = realize.fit.snap(viewport);
    list.scroll.arrange(viewport, width, &realize.fit);
    list.scroll.clamp_y(list.extent());
    let left = list.scroll.content_left();
    if let (Some(header), _) = list.split_mut(children) {
        let height = header.desired.y;
        let place = Rect::from_xywh(left, bounds.top, width, height);
        arrange(header, place, realize);
    }
}

impl ListState {
    fn row_slot(&self, entry: ListEntry) -> Rect {
        let left = self.scroll.content_left();
        let bounds = self.entry_bounds(entry);
        Rect::new(
            left,
            self.scroll.content_top(bounds.start),
            left + self.scroll.extent_x,
            self.scroll.content_top(bounds.end),
        )
    }
}

fn fill_list(
    id: NodeId,
    list: &mut ListState,
    children: &mut Vec<Node>,
    enabled: bool,
    realize: &mut Realize,
) {
    list.realize_rows(
        children,
        id,
        &mut realize.changes,
        realize.component,
        realize.ids,
        Scope {
            enabled,
            metrics: realize.metrics,
        },
    );
    let width = list.scroll.extent_x;
    let (_, rows) = list.split_mut(children);
    let fit = realize.placement.fit;
    for (entry, child) in list.entries().zip(rows.iter_mut()) {
        measure(child, width, &fit);
        let slot = list.row_slot(entry);
        arrange(child, slot, &mut realize.placement);
        // As in a grid cell, a row whose content overflows its slot is clipped to it.
        if fit.exceeds(child.desired.x, slot.width()) || fit.exceeds(child.desired.y, slot.height())
        {
            child.clip = Some(fit.snap(slot));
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
