use super::*;

fn inflate(rect: Rect, amount: f32) -> Rect {
    Rect::new(
        rect.left - amount,
        rect.top - amount,
        rect.right + amount,
        rect.bottom + amount,
    )
}

/// Colors and state shared by every node painted in a frame.
struct Painter<'a> {
    surface: &'a dyn Surface,
    palette: &'a theme::Palette,
    input: &'a Input,
    text_system: &'a TextSystem,
}

/// State a node takes from its ancestors.
#[derive(Clone, Copy)]
struct Inherited {
    interaction: Interaction,
    foreground: Color,
}

const ROOT: Inherited = Inherited {
    interaction: Interaction::Rest,
    foreground: Color::Text,
};

pub(crate) fn paint(
    surface: &dyn Surface,
    root: &mut Node,
    input: &Input,
    palette: &theme::Palette,
    text_system: &TextSystem,
) {
    surface.clear(palette.background);
    let painter = Painter {
        surface,
        palette,
        input,
        text_system,
    };
    paint_node(&painter, root, ROOT);
    paint_popups(&painter, root);
}

/// Paints the content of open popups over everything else, in tree order.
fn paint_popups(painter: &Painter, node: &mut Node) {
    if let (NodeKind::Popup(_), [anchor, content]) = (&node.kind, &mut node.children[..]) {
        paint_popups(painter, anchor);
        let bounds = content.bounds;
        painter
            .surface
            .clip(bounds, &mut || paint_node(painter, content, ROOT));
        paint_popups(painter, content);
        return;
    }
    for child in &mut node.children {
        paint_popups(painter, child);
    }
}

fn paint_node(painter: &Painter, node: &mut Node, mut inherited: Inherited) {
    let Painter {
        surface,
        palette,
        input,
        text_system,
    } = *painter;
    let bounds = node.bounds;
    let mut ring = None;
    match &mut node.kind {
        NodeKind::Stack(props) => {
            if props.is_interactive() {
                inherited.interaction = if !props.enabled {
                    Interaction::Disabled
                } else if input.is_pressed(node.id) {
                    Interaction::Pressed
                } else if input.hovered == Some(node.id) {
                    Interaction::Hover
                } else {
                    Interaction::Rest
                };
                if input.shows_focus(node.id) {
                    ring = Some(props.styles.corner_radius);
                }
            }
            let style = props.styles.resolve(inherited.interaction);
            paint_box(painter, &style, bounds, props.styles.corner_radius);
            inherited.foreground = style.foreground.unwrap_or(inherited.foreground);
        }
        NodeKind::TextField(field) => {
            let focused = input.focused == Some(node.id);
            let hovered = input.hovered == Some(node.id);
            paint_field(painter, field, bounds, focused, hovered);
        }
        NodeKind::List(list) => {
            paint_list(painter, node.id, list, bounds, &mut node.children);
            return;
        }
        NodeKind::Scroll(scroll) => {
            surface.clip(bounds, &mut || {
                paint_node(painter, &mut node.children[0], inherited);
                if let Some(scrollbar) = scroll.scrollbar(bounds) {
                    paint_scrollbar(painter, &scrollbar);
                }
            });
            return;
        }
        NodeKind::Popup(_) => {
            paint_node(painter, &mut node.children[0], inherited);
            return;
        }
        NodeKind::Label { text, color } => {
            let color = palette.resolve(color.unwrap_or(inherited.foreground));
            let line = text.line(text_system);
            let origin = Vector2::new(
                bounds.left,
                bounds.top + (bounds.height() - line.size().y).max(0.0) / 2.0,
            );
            surface.clip(bounds, &mut || surface.text(origin, line, color));
        }
    }

    for child in &mut node.children {
        paint_node(painter, child, inherited);
    }

    if let Some(radius) = ring {
        focus_ring(painter, bounds, radius);
    }
}

fn paint_box(painter: &Painter, style: &Style, bounds: Rect, radius: f32) {
    let Painter {
        surface, palette, ..
    } = *painter;
    if let Some(fill) = style.fill {
        surface.fill(bounds, radius, palette.resolve(fill));
    }
    let outline = inflate(bounds, -0.5);
    let outline_radius = (radius - 0.5).max(0.0);
    if let Some(stroke) = style.stroke {
        surface.stroke(outline, outline_radius, 1.0, palette.resolve(stroke));
    }
    if let Some(stroke) = style.bottom_stroke {
        let color = palette.resolve(stroke);
        let edge = Rect::new(
            bounds.left,
            bounds.bottom - 1.0,
            bounds.right,
            bounds.bottom,
        );
        surface.clip(edge, &mut || {
            surface.stroke(outline, outline_radius, 1.0, color);
        });
    }
}

fn focus_ring(painter: &Painter, bounds: Rect, radius: f32) {
    let Painter {
        surface, palette, ..
    } = *painter;
    surface.stroke(inflate(bounds, 2.0), radius + 2.0, 2.0, palette.focus_outer);
    surface.stroke(inflate(bounds, 0.5), radius + 0.5, 1.0, palette.focus_inner);
}

fn paint_list(painter: &Painter, id: NodeId, list: &ListState, bounds: Rect, rows: &mut [Node]) {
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

    surface.clip(bounds, &mut || {
        for (index, row) in realized.clone().zip(rows.iter_mut()) {
            let selected = list.selected == Some(index);
            let fill = match (selected, hovered == Some(index)) {
                (true, true) => Some(palette.row_fill_selected_hover),
                (true, false) => Some(palette.row_fill_selected),
                (false, true) => Some(palette.row_fill_hover),
                (false, false) => None,
            };
            let area = inflate(row.bounds, -2.0);
            if let Some(fill) = fill {
                surface.fill(area, theme::CORNER_RADIUS, fill);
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

        if let Some(scrollbar) = list.scrollbar(bounds) {
            paint_scrollbar(painter, &scrollbar);
        }
    });

    if input.shows_focus(id) {
        focus_ring(painter, bounds, theme::CORNER_RADIUS);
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

fn paint_field(
    painter: &Painter,
    field: &mut FieldState,
    bounds: Rect,
    focused: bool,
    hovered: bool,
) {
    let Painter {
        surface,
        palette,
        input,
        text_system,
    } = *painter;
    let active = focused && input.window_focused;
    let fill = if focused {
        palette.field_fill_focused
    } else if hovered {
        palette.field_fill_hover
    } else {
        palette.field_fill
    };
    surface.fill(bounds, theme::CORNER_RADIUS, fill);
    surface.stroke(
        inflate(bounds, -0.5),
        theme::CORNER_RADIUS - 0.5,
        1.0,
        palette.control_stroke,
    );

    let line = field.display(text_system);
    let origin = field_origin(bounds, field.scroll, &line);
    let inner = Rect::new(
        bounds.left + 1.0,
        bounds.top,
        bounds.right - 1.0,
        bounds.bottom,
    );

    surface.clip(inner, &mut || {
        if field.text.is_empty() && field.composition.is_none() {
            let placeholder_origin = Vector2::new(origin.x + field.scroll, origin.y);
            surface.text(
                placeholder_origin,
                field.placeholder.line(text_system),
                palette.text_secondary,
            );
        }

        surface.text(origin, &line, palette.text);

        let selection = field.selection();
        if active && field.composition.is_none() && !selection.is_empty() {
            for rect in line.range_bounds(selection.clone()) {
                let rect = rect.offset(origin.x, origin.y);
                surface.fill(rect, 0.0, palette.accent);
                surface.clip(rect, &mut || {
                    surface.text(origin, &line, palette.text_on_accent);
                });
            }
        }

        if active && (selection.is_empty() || field.composition.is_some()) {
            let caret = field.caret_bounds(text_system).offset(origin.x, origin.y);
            surface.fill(
                Rect::new(caret.left, caret.top, caret.left + 1.0, caret.bottom),
                0.0,
                palette.text,
            );
        }
    });

    // The bottom stroke thickens to the accent color while focused.
    let (color, thickness) = if focused {
        (palette.accent, 2.0)
    } else {
        (palette.control_strong_stroke, 1.0)
    };
    surface.clip(
        Rect::new(
            bounds.left,
            bounds.bottom - thickness,
            bounds.right,
            bounds.bottom,
        ),
        &mut || {
            surface.stroke(
                inflate(bounds, -thickness / 2.0),
                theme::CORNER_RADIUS - thickness / 2.0,
                thickness,
                color,
            );
        },
    );

    field.painted = Some(line);
}
