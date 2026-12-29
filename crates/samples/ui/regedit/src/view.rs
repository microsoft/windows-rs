use super::*;

fn command(name: &str, glyph: char) -> Stack {
    subtle(row())
        .width(Length::Fixed(32.0))
        .height(Length::Fixed(32.0))
        .align(Align::Center)
        .justify(Align::Center)
        .name(name)
        .tooltip(name)
        .child(icon(glyph).size(16.0))
}

pub fn browser(app: &Browser, cx: &ViewContext<Browser>) -> Element {
    let refresh = cx.callback(|()| Message::Refresh);
    let position = app.position;
    let toolbar = row()
        .align(Align::Center)
        .spacing(4.0)
        .child(
            command("Back", '\u{E72B}')
                .enabled(position > 0)
                .on_click(cx.callback(move |()| Message::History(position.saturating_sub(1)))),
        )
        .child(
            command("Forward", '\u{E72A}')
                .enabled(position + 1 < app.history.len())
                .on_click(cx.callback(move |()| Message::History(position + 1))),
        )
        .child(
            command("Up", '\u{E74A}')
                .enabled(app.current().depth > 0)
                .on_click(cx.callback(|()| Message::Up)),
        )
        .child(
            command("Refresh", '\u{E72C}')
                .tooltip("Refresh (F5)")
                .on_click(refresh.clone()),
        )
        .child(
            text_field(
                app.address
                    .clone()
                    .unwrap_or_else(|| app.current().path.to_string()),
            )
            .name("Key path")
            .id("address")
            .tooltip("Key path (Ctrl+L)")
            .on_change(cx.callback(Message::Address))
            .on_key(VirtualKey::Enter, cx.callback(|()| Message::Go))
            .on_key(VirtualKey::Escape, cx.callback(|()| Message::ResetAddress))
            .width(Length::Fill(1.0)),
        )
        .child(
            text_field(app.filter.clone())
                .id("filter")
                .name("Filter value names")
                .placeholder("Filter value names (Ctrl+F)")
                .width(Length::Fixed(240.0))
                .on_key(VirtualKey::Enter, cx.callback(|()| Message::Results))
                .on_key(VirtualKey::Down, cx.callback(|()| Message::Results))
                .on_key(
                    VirtualKey::Escape,
                    cx.callback(|()| Message::Filter(String::new())),
                )
                .on_change(cx.callback(Message::Filter)),
        );
    let comparing = app.watch.as_ref().filter(|watch| watch.comparing);
    let panes = row()
        .height(Length::Fill(1.0))
        .spacing(8.0)
        .child(keys(app, cx))
        .child(match comparing {
            Some(watch) => changes(watch, cx).into(),
            None => Element::from(values(app, cx)),
        });
    let status = if let Some(error) = &app.navigation_error {
        error.clone()
    } else if let Some((path, _)) = &app.destination {
        format!("Opening {path}...")
    } else if let Some(error) = &app.error {
        format!("Cannot read values: {error}")
    } else if let Some(error) = &app.watch_error {
        format!("Watch stopped: {error}")
    } else if app.read.is_some() {
        "Reading values...".into()
    } else if let Some(watch) = comparing {
        format!(
            "{} of {} changes since watch started",
            watch.visible.len(),
            watch.changes.len()
        )
    } else if app.filter.is_empty() {
        format!("{} values", app.values.len())
    } else {
        format!("{} of {} values", app.visible.len(), app.values.len())
    };
    let status_color =
        if app.error.is_some() || app.navigation_error.is_some() || app.watch_error.is_some() {
            Color::Critical
        } else if app.read.is_some() || app.destination.is_some() {
            Color::AccentText
        } else {
            Color::TextSecondary
        };
    let content = column()
        .padding(12.0)
        .spacing(12.0)
        .on_key(VirtualKey::Function(5), refresh)
        .on_key(
            Shortcut::new(VirtualKey::Letter(b'L')).ctrl(),
            cx.callback(|()| Message::Location),
        )
        .on_key(
            Shortcut::new(VirtualKey::Letter(b'F')).ctrl(),
            cx.callback(|()| Message::Find),
        )
        .child(toolbar)
        .child(panes)
        .child(
            row()
                .align(Align::Center)
                .spacing(12.0)
                .child(
                    label(status.clone())
                        .width(Length::Fill(1.0))
                        .color(status_color)
                        .tooltip(status)
                        .ellipsis(),
                )
                .children(app.watch.as_ref().map(|watch| {
                    row()
                        .spacing(4.0)
                        .child(
                            button("Values")
                                .enabled(watch.comparing)
                                .on_click(cx.callback(|()| Message::Compare(false))),
                        )
                        .child(
                            button(format!("Changes ({})", watch.changes.len()))
                                .enabled(!watch.comparing)
                                .on_click(cx.callback(|()| Message::Compare(true))),
                        )
                }))
                .child(
                    check_box(app.watch.is_some(), "Watch")
                        .enabled(app.can_watch())
                        .tooltip("Watch this subkey for value changes")
                        .on_change(cx.callback(Message::Watch)),
                ),
        )
        .children(app.edit.as_ref().map(|edit| {
            let item = &app.values[edit.index];
            let id = edit.id;
            let busy = edit.write.is_some();
            let fields = column()
                .spacing(8.0)
                .child(label(app.current().path.to_string()).ellipsis())
                .child(
                    label(format!(
                        "{} ({})",
                        item.title(),
                        registry::kind(item.raw.ty())
                    ))
                    .ellipsis(),
                )
                .child(
                    text_field(edit.text.clone())
                        .id("draft")
                        .name("Value data")
                        .enabled(!busy && !edit.reversing)
                        .on_change(cx.callback(move |text| Message::Edit(id, Action::Draft(text)))),
                )
                .children(
                    edit.error
                        .as_ref()
                        .map(|error| label(error.clone()).color(Color::Critical).wrap()),
                );
            if busy {
                return dialog("Modify value", fields)
                    .close_button("Saving...")
                    .enabled(false);
            }

            let prompt = dialog("Modify value", fields)
                .close_button("Cancel")
                .on_close(cx.callback(move |()| Message::Edit(id, Action::Cancel)));
            if edit.reversing {
                prompt
            } else {
                prompt.primary_button(
                    "Save",
                    cx.callback(move |()| Message::Edit(id, Action::Save)),
                )
            }
        }));
    let mut window = window(content).min_width(760.0).min_height(360.0);
    if let Some(edit) = &app.edit {
        let id = edit.id;
        window = window.on_close(cx.callback(move |_| Message::Edit(id, Action::Cancel)));
    }
    window.into()
}

fn changes(watch: &watch::Watch, cx: &ViewContext<Browser>) -> Table {
    let columns = TableColumns::new([
        table_column("Change", ColumnWidth::Fixed(94.0)),
        table_column("Name", ColumnWidth::Fill(0.8)),
        table_column("Before", ColumnWidth::Fill(1.0)),
        table_column("After", ColumnWidth::Fill(1.0)),
    ]);
    let cells = columns.clone();
    let list = cx
        .list(
            watch.visible.len(),
            Metric::ControlHeight,
            move |app, i, _| {
                let watch = app.watch.as_ref().unwrap();
                let diff = &watch.changes[watch.visible[i]];
                let color = match diff.status {
                    "Added" => Color::Success,
                    "Removed" => Color::Critical,
                    _ => Color::AccentText,
                };
                cells
                    .row([
                        label(diff.status).color(color),
                        label(&diff.name).tooltip(&diff.name).ellipsis(),
                        label(&diff.before).tooltip(&diff.before).ellipsis(),
                        label(&diff.after).tooltip(&diff.after).ellipsis(),
                    ])
                    .into()
            },
        )
        .id("changes")
        .name("Value changes");
    table(&columns, list)
        .width(Length::Fill(2.0))
        .height(Length::Fill(1.0))
}

fn keys(app: &Browser, cx: &ViewContext<Browser>) -> Table {
    let depth = app.keys.iter().map(|key| key.depth).max().unwrap();
    let columns = TableColumns::new([table_column(
        "Key",
        ColumnWidth::Fixed(320.0 + depth as f32 * 20.0),
    )]);
    let cells = columns.clone();
    let tree = app.keys.clone();
    let select = tree.clone();
    let expand = tree.clone();
    let invoke = tree.clone();
    let list = cx
        .list(
            app.keys.len(),
            Metric::ControlHeight,
            move |app, index, cx| {
                let key = &app.keys[index];
                let name = key.name();
                let title = if let Some(error) = &key.error {
                    label(format!("{name} - {error}"))
                        .tooltip(error.to_string())
                        .color(Color::Critical)
                } else if app.loads.contains_key(&key.id) {
                    label(format!("{name}..."))
                } else {
                    label(name)
                        .color(if key.depth == 0 {
                            Color::AccentText
                        } else {
                            Color::Text
                        })
                        .tooltip(key.path.to_string())
                };
                cells.tree_row(cx, [title.ellipsis()]).key(key.id).into()
            },
        )
        .id("keys")
        .name("Registry keys")
        .tree(move |i| TreeItem {
            depth: tree[i].depth,
            expanded: tree[i].expanded,
        })
        .selected(app.index(app.selected))
        .on_select(cx.callback(move |i: usize| Message::Select(select[i].id)))
        .on_expand(cx.callback(move |(i, open): (usize, bool)| Message::Expand(expand[i].id, open)))
        .on_invoke(cx.callback(move |i: usize| {
            Message::Expand(invoke[i].id, invoke[i].expanded == Some(false))
        }));
    table(&columns, list)
        .width(Length::Fill(1.0))
        .height(Length::Fill(1.0))
}

fn values(app: &Browser, cx: &ViewContext<Browser>) -> Stack {
    let columns = TableColumns::new(
        ["Name", "Type", "Data"]
            .into_iter()
            .zip(app.widths)
            .map(|(name, width)| table_column(name, width)),
    );
    let cells = columns.clone();
    let visible = app.visible.clone();
    let base = app.base;
    let invoke = visible.clone();
    let path = app.current().path.clone();
    let selection = app.selection();
    let list = cx
        .list(visible.len(), Metric::ControlHeight, move |app, i, cx| {
            let index = app.visible[i];
            let id = base + index;
            let item = &app.values[index];
            let row = cells.row([
                label(item.title()).ellipsis(),
                label(registry::kind(item.raw.ty()))
                    .color(Color::TextSecondary)
                    .size(Metric::CaptionFontSize)
                    .ellipsis(),
                label(item.data.clone()).ellipsis(),
            ]);
            context_menu(
                row,
                [menu_item("Modify...")
                    .enabled(item.editable(&path))
                    .on_click(cx.callback(move |()| Message::Modify(id)))],
            )
            .key(id)
            .into()
        })
        .id("values")
        .name("Registry values")
        .selected(selection)
        .on_select(cx.callback(move |i: usize| Message::Value(base + visible[i])))
        .on_invoke(cx.callback(move |i: usize| Message::Modify(base + invoke[i])));
    let table = table(&columns, list)
        .key(app.selected)
        .sorted(app.sort, app.order)
        .on_sort(cx.callback(Message::Sort))
        .on_resize(cx.callback(|(i, width)| Message::Resize(i, width)))
        .height(Length::Fill(1.0));
    let preview = selection.map(|_| {
        let current = app.inspection.unwrap();
        let index = current.index;
        let id = base + index;
        let item = &app.values[index];
        let text = match &item.detail {
            registry::Detail::Binary => return binary(app, cx, current, item.raw.len()),
            registry::Detail::Text(text) => text.clone(),
            registry::Detail::Preview => Rope::from(&item.data),
        };
        let actions = column()
            .spacing(4.0)
            .child(
                button("Modify")
                    .enabled(item.editable(&app.current().path))
                    .on_click(cx.callback(move |()| Message::Modify(id))),
            )
            .children(app.current_undo().map(|undo| {
                let command = undo.id;
                button(if undo.redo { "Redo" } else { "Undo" })
                    .key(command)
                    .on_click(cx.callback(move |()| Message::Reverse(command)))
            }));
        surface(row())
            .padding(8.0)
            .spacing(8.0)
            .height(if matches!(item.detail, registry::Detail::Text(_)) {
                Length::Fill(0.85)
            } else {
                Length::Fixed(100.0)
            })
            .child(
                scroll_view(text_area(text).name("Data preview"))
                    .key(current.key)
                    .width(Length::Fill(1.0)),
            )
            .child(actions)
    });
    column()
        .width(Length::Fill(2.0))
        .height(Length::Fill(1.0))
        .spacing(8.0)
        .child(table)
        .children(preview)
}

fn binary(app: &Browser, cx: &ViewContext<Browser>, current: Inspection, len: usize) -> Stack {
    const WIDTH: usize = 8;
    let index = current.index;
    let id = app.base + index;
    let lines = cx
        .list(len.div_ceil(WIDTH), 24.0, move |app, line, _| {
            use std::fmt::Write;
            let bytes = &app.values[index].raw;
            let offset = line * WIDTH;
            let slice = &bytes[offset..len.min(offset + WIDTH)];
            let mut text = String::with_capacity(34);
            for byte in slice {
                write!(text, "{byte:02X} ").unwrap();
            }
            text.extend(std::iter::repeat_n(' ', (WIDTH - slice.len()) * 3 + 1));
            text.extend(slice.iter().map(|&b| {
                if b.is_ascii_graphic() || b == b' ' {
                    b as char
                } else {
                    '.'
                }
            }));
            label("")
                .font("Consolas")
                .span(span(format!("{offset:08X}  ")).color(Color::AccentText))
                .span(text)
                .into()
        })
        .name("Binary data")
        .key(current.key)
        .selected(Some(current.line))
        .on_select(cx.callback(move |line| Message::Line(id, line)))
        .height(Length::Fill(1.0));
    surface(column())
        .padding(8.0)
        .spacing(4.0)
        .height(Length::Fill(0.85))
        .child(
            label("")
                .span(span(app.values[index].title()).bold())
                .span(span(format!("    {len} bytes")).color(Color::TextSecondary))
                .ellipsis(),
        )
        .child(lines)
}
