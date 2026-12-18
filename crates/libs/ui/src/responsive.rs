use super::*;
use layout::*;

/// Content built for the size it is given. Created with [`ViewContext::responsive`].
///
/// The content depends on the size, so the size cannot depend on the content: the element asks
/// for no room of its own. Give it a size, such as [`Length::Fill`] in a stack or a cell of a
/// [`grid`], or a fixed width and height.
pub struct Responsive {
    frame: Frame,
    build: SizeBuilder,
}

impl Framed for Responsive {
    fn frame(&mut self) -> &mut Frame {
        &mut self.frame
    }
}

impl From<Responsive> for Element {
    fn from(value: Responsive) -> Self {
        value.frame.build(Kind::Responsive(value.build))
    }
}

impl<C: Component> ViewContext<C> {
    /// Creates content that `build` declares for the size the element is given, in
    /// device-independent pixels, such as a game board whose cards and text scale with the
    /// window.
    ///
    /// `build` is called during layout with the component, the size, and this context, as list
    /// rows are: once after each view, and again whenever the size changes. The content is an
    /// ordinary element, laid out within the same size, and reconciled by key, so focus and field
    /// state survive a resize.
    pub fn responsive<F>(&self, build: F) -> Responsive
    where
        F: Fn(&C, Vector2, &Self) -> Element + 'static,
    {
        Responsive {
            frame: Frame::default(),
            build: self.builder(build),
        }
    }
}

/// A responsive element's builder and the size it last built for.
pub(crate) struct ResponsiveState {
    pub build: SizeBuilder,
    /// `None` until built for the current declaration.
    pub built: Option<Vector2>,
}

/// Builds the content for `bounds` if the declaration or size changed, and arranges it there.
pub(crate) fn arrange_responsive(
    state: &mut ResponsiveState,
    children: &mut Vec<Node>,
    bounds: Rect,
    enabled: bool,
    realize: &mut Realize,
) {
    let size = Vector2::new(bounds.width(), bounds.height());
    if state.built != Some(size) {
        let element = (state.build)(realize.component, size);
        let mut old = std::mem::take(children);
        // As for list rows, the old content gives its sessions back before the new content
        // declares them.
        for child in &mut old {
            release_sessions(child, None);
        }
        *children = reconcile_children(
            old,
            vec![element],
            realize.ids,
            Scope {
                enabled,
                metrics: realize.metrics,
            },
        );
        state.built = Some(size);
        realize.built = true;
    }
    let child = &mut children[0];
    measure(child, size.x, &realize.fit);
    arrange(child, bounds, realize);
}
