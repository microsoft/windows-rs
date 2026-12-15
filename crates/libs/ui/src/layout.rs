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

    /// Padding and spacing in whole pixels, so children are measured against the same widths
    /// they are arranged at.
    fn stack(&self, props: &StackProps) -> (f32, Insets) {
        let padding = props.padding;
        let padding = Insets {
            left: self.round(padding.left),
            top: self.round(padding.top),
            right: self.round(padding.right),
            bottom: self.round(padding.bottom),
        };
        (self.round(props.spacing), padding)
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
                    let mut weights = 0.0;
                    for child in &mut node.children {
                        if !child.in_flow() {
                            measure(child, inner, fit);
                        } else if let Length::Fill(weight) = child.width {
                            weights += weight.max(0.0);
                        } else {
                            let size = measure(child, (inner - used).max(0.0), fit);
                            used += size.x;
                            add(size);
                        }
                    }
                    let mut share = fit.shares((inner - used).max(0.0), weights);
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
            let inner = width - 2.0 * theme::FIELD_PADDING_X;
            Vector2::new(width, field.height(inner, text_system))
        }
        NodeKind::TextField(_) => Vector2::new(theme::FIELD_WIDTH, theme::FIELD_HEIGHT),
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

/// State needed to build list rows during layout.
pub(crate) struct Realize<'a> {
    pub component: &'a dyn Any,
    pub ids: &'a mut Ids,
    pub fit: Fit<'a>,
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

    if let NodeKind::List(list) = &mut node.kind {
        arrange_list(list, &mut node.children, bounds, node.enabled, realize);
        return;
    }

    if let NodeKind::Scroll(scroll) = &mut node.kind {
        let child = &mut node.children[0];
        let width = match child.width {
            Length::Fixed(_) => child.desired.x,
            _ => bounds.width().max(realize.fit.ceil(child.min_width)),
        };
        scroll.extent = child.desired.y.max(bounds.height());
        scroll.offset = scroll.offset.clamp(0.0, scroll.max_offset(bounds.height()));
        let top = bounds.top - scroll.offset as f32;
        arrange(
            child,
            Rect::from_xywh(bounds.left, top, width, scroll.extent),
            realize,
        );
        return;
    }

    if let NodeKind::Popup(_) = &node.kind {
        arrange(&mut node.children[0], bounds, realize);
        return;
    }

    if let NodeKind::TextField(field) = &mut node.kind {
        let inner = bounds.width() - 2.0 * theme::FIELD_PADDING_X;
        if field.multiline {
            field.set_wrap(inner);
        } else {
            field.reveal(inner, realize.fit.text_system);
        }
        return;
    }

    if let NodeKind::Label { text, .. } = &mut node.kind {
        text.fit(realize.fit.text_system, bounds.width());
        return;
    }

    if let NodeKind::Image {
        source,
        stretch,
        drawn,
    } = &mut node.kind
    {
        *drawn = realize.fit.snap(stretch.place(bounds, source.size()));
        return;
    }

    let NodeKind::Stack(props, _) = &node.kind else {
        return;
    };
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

    let gaps = flowing(&node.children).saturating_sub(1) as f32 * spacing;
    let mut fixed = 0.0;
    let mut weights = 0.0;
    for child in node.children.iter().filter(|child| child.in_flow()) {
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
    let mut share = fit.shares(remaining, weights);
    for child in &mut node.children {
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

/// Places the content of open popups, in tree order, after the rest of the layout so anchors are
/// in their final positions.
pub(crate) fn arrange_popups(node: &mut Node, window: Rect, realize: &mut Realize) {
    if let (NodeKind::Popup(state), [anchor, content]) = (&node.kind, &mut node.children[..]) {
        arrange_popups(anchor, window, realize);
        let bounds = if state.modal {
            center(content, window, realize.fit)
        } else {
            place(anchor.bounds, content, window)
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
/// above, limited to the window.
pub(crate) fn place(anchor: Rect, content: &Node, window: Rect) -> Rect {
    let desired = content.desired;
    let width = match content.width {
        Length::Fill(_) => desired.x.max(anchor.width()),
        _ => desired.x,
    }
    .min(window.width());
    let below = (window.bottom - anchor.bottom - theme::POPUP_GAP).max(0.0);
    let above = (anchor.top - window.top - theme::POPUP_GAP).max(0.0);
    let (top, height) = if desired.y <= below || below >= above {
        (anchor.bottom + theme::POPUP_GAP, desired.y.min(below))
    } else {
        let height = desired.y.min(above);
        (anchor.top - theme::POPUP_GAP - height, height)
    };
    let left = anchor.left.min(window.right - width).max(window.left);
    Rect::from_xywh(left, top, width, height)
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
    let viewport = bounds.height();
    list.offset = list.offset.clamp(0.0, list.max_offset(viewport));
    let visible = list.visible(viewport);

    if list.realized.as_ref() != Some(&visible) {
        let rows = Rc::clone(&list.rows);
        let elements = visible
            .clone()
            .map(|index| {
                let mut element = rows(realize.component, index);
                element.key.get_or_insert(Key(index as u64));
                element
            })
            .collect();
        *children = reconcile_children(std::mem::take(children), elements, realize.ids, enabled);
        list.realized = Some(visible.clone());
    }

    for (index, child) in visible.zip(children.iter_mut()) {
        measure(child, bounds.width(), &realize.fit);
        let top = bounds.top + list.row_top(index);
        arrange(
            child,
            Rect::new(bounds.left, top, bounds.right, top + list.row_height),
            realize,
        );
    }
}
