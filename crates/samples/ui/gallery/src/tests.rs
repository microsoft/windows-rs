use super::*;
use windows_ui::testing::*;

fn pages() -> impl Iterator<Item = Page> {
    SECTIONS.into_iter().flat_map(|(_, pages)| pages).copied()
}

fn nav(page: Page) -> Query {
    Query::name(page.title()).and(Query::role(Role::ListItem))
}

fn show(page: Page) -> Harness<Gallery> {
    let mut ui = Harness::new(Gallery::new()).size(900.0, 680.0);
    ui.send(Message::Navigate(page));
    ui
}

fn select_everything(ui: &mut Harness<Gallery>) {
    ui.key(Shortcut::new(VirtualKey::Letter(b'A')).ctrl());
}

#[test]
fn the_navigation_list_shows_every_page() {
    let mut ui = Harness::new(Gallery::new()).size(900.0, 680.0);
    for page in pages() {
        ui.focus(nav(page));
        ui.key(VirtualKey::Enter);
        assert_eq!(ui.component().page, page);
        let item = ui.find(nav(page));
        assert_eq!(item.selected(), Some(true));
        assert!(item.is_focused() && item.is_visible());
    }
    ui.key(VirtualKey::Up);
    ui.key(VirtualKey::Enter);
    assert_eq!(ui.component().page, Page::Chips);
}

#[test]
fn every_page_fits_the_narrowest_window() {
    for page in pages() {
        let ui = show(page).size(640.0, 3000.0);
        let inside = Query::matching("anything", |_| true);
        for found in ui.find_all(&inside) {
            let bounds = found.bounds();
            assert!(
                bounds.right <= 640.0,
                "{page:?}: {:?} {bounds:?}",
                found.name()
            );
        }
    }
}

#[test]
fn a_short_window_scrolls_to_the_end_of_a_page() {
    let mut ui = show(Page::Selection).size(640.0, 240.0);
    let last = || Query::name("More options");
    assert!(!ui.find(last()).is_visible());
    ui.focus(last());
    ui.advance(std::time::Duration::from_secs(1));
    let bounds = ui.find(last()).bounds();
    assert!(ui.find(last()).is_visible() && bounds.top >= 0.0 && bounds.bottom <= 240.0);
}

#[test]
fn a_page_keeps_its_state_while_another_is_shown() {
    let mut ui = show(Page::Buttons);
    ui.click(Query::name("Click me"));
    ui.click(nav(Page::Text));
    ui.click(nav(Page::Buttons));
    ui.find(Query::name("Clicked 1 times"));
}

#[test]
fn the_format_flyout_stays_open_for_options_and_closes_on_a_choice() {
    let mut ui = show(Page::Flyouts).size(640.0, 400.0);
    let anchor = || Query::name("Choose format");
    ui.click(anchor());
    let picker = ui.find(Query::name("File formats")).bounds();
    assert_eq!(picker.width(), 522.0);
    assert!(picker.left >= 0.0 && picker.right <= 640.0);
    assert!(picker.top >= ui.find(anchor()).bounds().bottom && picker.bottom <= 400.0);
    let before = ui.screenshot();
    ui.click(Query::name("Show extensions"));
    let command = ui
        .find(Query::name("CSV Open the data in a spreadsheet .csv").and(Query::role(Role::Button)))
        .bounds();
    assert_eq!((command.left, command.right), (picker.left, picker.right));
    // The extension is in the last 66 DIPs, beyond WinUI's default flyout width.
    let after = ui.screenshot();
    assert!((command.top as u32..command.bottom as u32).any(|y| {
        (command.right as u32 - 66..command.right as u32)
            .any(|x| before.pixel(x, y) != after.pixel(x, y))
    }));
    let extension = Vector2::new(command.right - 24.0, (command.top + command.bottom) / 2.0);
    ui.pointer(Pointer::Down(extension, 1));
    ui.pointer(Pointer::Up(extension));
    assert!(ui.try_find(Query::name("File formats")).is_none());
    assert!(ui.find(anchor()).is_focused());
    ui.find(Query::name("Format: CSV"));

    ui.key(VirtualKey::Enter);
    assert!(ui.find(Query::name("Show extensions")).is_focused());
    ui.key(VirtualKey::Escape);
    assert!(ui.find(anchor()).is_focused());
    assert_eq!(ui.find(anchor()).expanded(), Some(false));
    ui.find(Query::name("Format: CSV"));

    ui.click(anchor());
    ui.click_over(nav(Page::Menus));
    assert_eq!(ui.component().page, Page::Flyouts);
    assert_eq!(ui.find(anchor()).expanded(), Some(false));
}

#[test]
fn the_report_context_menu_acts_on_the_clicked_or_keyboard_selected_row() {
    let mut ui = show(Page::Flyouts);
    let report = |name| Query::name(name).and(Query::role(Role::ListItem));
    ui.right_click(report("Inventory"));
    ui.click(Query::name("Pin Inventory"));
    ui.find(Query::name("Pinned: Inventory"));
    ui.key(VirtualKey::Down);
    assert_eq!(ui.find(report("Orders")).selected(), Some(true));
    ui.key(Shortcut::new(VirtualKey::Function(10)).shift());
    ui.key(VirtualKey::Enter);
    ui.find(Query::name("Pinned: Orders"));
}

#[test]
fn a_draft_commits_when_focus_moves_to_another_control() {
    let mut ui = show(Page::NumberBox);
    let field = |name| Query::role(Role::Edit).and(Query::name(name));
    ui.click(field("Quantity"));
    select_everything(&mut ui);
    ui.type_text("60");
    assert_eq!(ui.component().quantity.value, 1.0);
    ui.click(field("Weight"));
    assert_eq!(ui.component().quantity.value, 60.0);
    select_everything(&mut ui);
    ui.type_text("2.5");
    ui.click(nav(Page::Chips));
    assert_eq!(ui.component().page, Page::Chips);
    assert_eq!(ui.component().weight.value, 2.5);
}

#[test]
fn tabs_keep_the_selected_log_when_labels_match_and_order_changes() {
    let mut ui = show(Page::Selection).size(640.0, 1600.0);
    let tab = |name| Query::role(Role::Tab).and(Query::name(name));
    ui.click(Query::name("Use short labels"));
    assert_eq!(ui.find_all(&tab("Log")).len(), 2);
    ui.focus(Query::role(Role::Tab).and(Query::selected(true)));
    ui.key(VirtualKey::Right);
    ui.find(Query::name("Sensor log: 42 C"));
    ui.click(Query::name("Reverse order"));
    assert_eq!(ui.find_all(&tab("Log"))[0].selected(), Some(true));
    ui.click(Query::name("Use short labels"));
    assert_eq!(ui.find(tab("Sensor log")).selected(), Some(true));
    ui.click(tab("Run log"));
    ui.find(Query::name("Run log: Test started"));
}

#[test]
fn all_extras_is_indeterminate_while_some_are_chosen() {
    let mut ui = show(Page::Selection);
    let all = || Query::name("All extras").and(Query::role(Role::CheckBox));
    assert_eq!(ui.find(all()).toggled(), Some(Toggle::Off));
    ui.click(Query::name("Greeting card"));
    assert_eq!(ui.find(all()).toggled(), Some(Toggle::Indeterminate));
    // Clicking an indeterminate box clears every option, as WinUI's example does.
    ui.click(all());
    assert_eq!(ui.find(all()).toggled(), Some(Toggle::Off));
    assert_eq!(ui.component().selection.extras, [false; 3]);
    ui.invoke(all());
    assert_eq!(ui.find(all()).toggled(), Some(Toggle::On));
    assert_eq!(ui.component().selection.extras, [true; 3]);
}

#[test]
fn the_chips_are_one_tab_stop() {
    let mut ui = show(Page::Chips);
    ui.focus(Query::name("Cheese"));
    ui.key(VirtualKey::Right);
    assert_eq!(ui.focused().unwrap().name(), "Olives");
    ui.key(VirtualKey::Space);
    let olives = ui.find(Query::name("Olives"));
    assert_eq!(olives.toggled(), Some(Toggle::On));
    ui.key(VirtualKey::Tab);
    assert_eq!(ui.focused().unwrap().role(), Some(Role::ListItem));
}

#[test]
fn the_search_filters_the_toppings() {
    let mut ui = show(Page::SearchBox);
    ui.click(Query::role(Role::Edit));
    ui.type_text("ONION");
    ui.find(Query::name("1 of 12 toppings"));
    ui.find(Query::name("Onions"));
    assert!(ui.try_find(Query::name("Garlic")).is_none());
    ui.key(VirtualKey::Tab);
    assert_eq!(ui.focused().unwrap().role(), Some(Role::ListItem));
    ui.click(Query::name("Clear"));
    assert!(ui.find(Query::role(Role::Edit)).is_focused());
    ui.find(Query::name("12 of 12 toppings"));
}

fn number(name: &str) -> Query {
    Query::role(Role::ListItem).and(Query::name(name))
}

#[test]
fn the_selection_indicator_has_room_beside_the_number() {
    let scale = 1.5;
    let mut ui = show(Page::Lists).scale(scale);
    ui.click(number("1"));
    let bounds = ui.find(number("1")).bounds();
    let image = ui.screenshot();
    // The center of the selection pill should be solid from top to bottom, clear of the digit.
    let x = ((bounds.left + 3.5) * scale) as u32;
    let y = ((bounds.top + bounds.bottom) / 2.0 * scale) as u32;
    let accent = image.pixel(x, y - 7);
    assert_ne!(accent, image.pixel(x + 5, y - 7));
    for line in y - 7..=y + 7 {
        assert_eq!(image.pixel(x, line), accent);
    }
}

#[test]
fn filtering_keeps_the_selected_number_and_opens_only_on_invocation() {
    let mut ui = show(Page::Lists);
    let filter = || Query::name("Multiples of 5 only");
    ui.click(number("5"));
    ui.click(filter());
    assert_eq!(ui.find(number("5")).selected(), Some(true));
    ui.click(number("10"));
    ui.key(VirtualKey::Down);
    assert_eq!(ui.find(number("15")).selected(), Some(true));
    assert!(ui.try_find(Query::role(Role::Dialog)).is_none());
    ui.key(VirtualKey::Enter);
    ui.find(Query::name("Binary: 1111"));
    ui.key(VirtualKey::Escape);
    ui.double_click(number("5"));
    ui.find(Query::name("Binary: 101"));
}

#[test]
fn a_filtered_out_selection_returns_when_the_filter_is_cleared() {
    let mut ui = show(Page::Lists);
    let filter = || Query::name("Multiples of 5 only");
    ui.click(number("6"));
    ui.click(filter());
    assert!(ui.try_find(number("6")).is_none());
    assert_eq!(ui.find(number("5")).selected(), Some(false));
    ui.click(filter());
    assert_eq!(ui.find(number("6")).selected(), Some(true));
}

#[test]
fn the_list_reaches_the_last_number_without_showing_all_rows() {
    let mut ui = show(Page::Lists);
    assert!(ui.try_find(number("100000")).is_none());
    ui.focus(Query::name("Numbers"));
    ui.key(VirtualKey::End);
    let last = ui.find(number("100000"));
    assert!(last.is_visible());
    assert_eq!(last.selected(), Some(true));
    assert!(ui.try_find(number("1")).is_none());
}

#[test]
fn sorting_keeps_files_with_their_folder_and_selection_with_the_file() {
    let mut ui = show(Page::Tables);
    let rows = || Query::role(Role::TableRow);
    let folder = || Query::name("Documents 120 KB").and(rows());
    let file = || Query::name("Notes.txt 8 KB").and(rows());
    ui.click(folder());
    ui.key(VirtualKey::Left);
    assert!(ui.try_find(file()).is_none());
    ui.key(VirtualKey::Right);
    ui.key(VirtualKey::Right);
    assert_eq!(ui.find(file()).selected(), Some(true));

    let size = Query::name("Size").and(Query::role(Role::ColumnHeader));
    ui.click(size);
    let sorted = ui.find_all(&rows());
    assert_eq!(sorted[0].name(), "Pictures 960 KB");
    assert_eq!(sorted[1].name(), "Forest.jpg 640 KB");
    assert_eq!(sorted[3].name(), "Documents 120 KB");
    assert_eq!(sorted[4].name(), "Report.pdf 112 KB");
    assert_eq!(sorted[5].name(), "Notes.txt 8 KB");
    assert_eq!(ui.find(file()).selected(), Some(true));

    ui.click(Query::name("Size, sorted descending"));
    let sorted = ui.find_all(&rows());
    assert_eq!(sorted[0].name(), "Documents 120 KB");
    assert_eq!(sorted[1].name(), "Notes.txt 8 KB");
    assert_eq!(ui.find(file()).selected(), Some(true));
}

#[test]
fn the_size_divider_follows_the_pointer_before_name_is_resized() {
    let mut ui = show(Page::Tables);
    let size = || Query::name("Size").and(Query::role(Role::ColumnHeader));
    let header = ui.find(size()).bounds();
    let start = Vector2::new(header.right + 4.0, (header.top + header.bottom) / 2.0);
    let end = Vector2::new(start.x - 24.0, start.y);
    ui.pointer(Pointer::Down(start, 1));
    ui.pointer(Pointer::Move(end));
    assert_eq!(ui.find(size()).bounds().right, header.right - 24.0);
    ui.pointer(Pointer::Up(end));
}

#[test]
fn resizing_a_column_moves_its_cells_with_the_header() {
    let mut ui = show(Page::Tables);
    let name = || Query::name("Name, sorted ascending").and(Query::role(Role::ColumnHeader));
    let cell = || Query::name("Documents").and(Query::role(Role::Cell));
    let header = ui.find(name()).bounds();
    let width = ui.find(cell()).bounds().width();
    ui.focus(name());
    ui.key(Shortcut::new(VirtualKey::Left).ctrl());
    let delta = header.width() - ui.find(name()).bounds().width();
    assert!(delta > 0.0);
    assert_eq!(width - ui.find(cell()).bounds().width(), delta);
}

#[test]
fn narrowing_the_preview_stacks_the_panes_and_wraps_the_last_item() {
    let mut ui = show(Page::Layout);
    let bounds = |ui: &Harness<Gallery>, name: &str| ui.find(Query::name(name)).bounds();
    ui.focus(Query::name("Maximum width"));
    ui.key(VirtualKey::End);
    assert_eq!(bounds(&ui, "Inbox").top, bounds(&ui, "Reading pane").top);
    assert_eq!(bounds(&ui, "Monday").top, bounds(&ui, "Sunday").top);

    ui.key(VirtualKey::Home);
    assert!(bounds(&ui, "Inbox").bottom < bounds(&ui, "Reading pane").top);
    assert!(bounds(&ui, "Monday").bottom < bounds(&ui, "Sunday").top);

    ui.key(VirtualKey::End);
    let ui = ui.size(640.0, 680.0);
    assert!(bounds(&ui, "Inbox").bottom < bounds(&ui, "Reading pane").top);
    assert!(bounds(&ui, "Monday").bottom < bounds(&ui, "Sunday").top);
}

#[test]
fn the_grid_shares_the_remaining_width_and_spans_both_fill_columns() {
    let mut ui = show(Page::Layout).size(1100.0, 680.0);
    ui.focus(Query::name("Maximum width"));
    let mut positions = |key| {
        ui.key(key);
        ["72", "Auto", "1x", "2x", "Shared space"]
            .map(|name| ui.find(Query::name(name)).bounds().left)
    };
    let narrow = positions(VirtualKey::Home);
    let wide = positions(VirtualKey::End);
    assert_eq!(narrow[..2], wide[..2]);
    // The centered labels move by 1/6, 2/3 and 1/2 of the added width.
    let added = 640.0 - 288.0;
    assert!((wide[2] - narrow[2] - added / 6.0).abs() <= 1.0);
    assert!((wide[3] - narrow[3] - added * 2.0 / 3.0).abs() <= 1.0);
    assert!((wide[4] - narrow[4] - added / 2.0).abs() <= 1.0);
}

#[test]
fn the_open_dropdown_recolors_without_losing_focus_or_selection() {
    let mut ui = show(Page::Theme);
    ui.click(Query::name("Light"));
    ui.click(Query::role(Role::ComboBox));
    let focused = ui.focused().unwrap();
    let accent = |ui: &Harness<Gallery>| {
        let item = ui.find(Query::name("Speakers").and(Query::role(Role::ListItem)));
        assert_eq!(item.selected(), Some(true));
        let bounds = item.bounds();
        let image = ui.screenshot();
        let y = ((bounds.top + bounds.bottom) / 2.0) as u32;
        image.pixel(bounds.left as u32 + 1, y)
    };
    let fluent = accent(&ui);
    ui.send(Message::Theme(ThemeMessage::Palette(2)));
    assert_eq!(accent(&ui), [0xA1, 0x41, 0x35]);
    assert!(ui.find(&focused).is_focused());
    ui.send(Message::Theme(ThemeMessage::Palette(0)));
    assert_eq!(accent(&ui), fluent);
    assert!(ui.find(&focused).is_focused());
    ui.click(Query::name("Headphones").and(Query::role(Role::ListItem)));
    assert_eq!(
        ui.find(Query::role(Role::ComboBox)).value(),
        Some("Headphones")
    );
}

#[test]
fn compact_spacing_preserves_the_palette_and_reset_keeps_preview_choices() {
    let mut ui = show(Page::Theme);
    ui.click(Query::name("Dark"));
    ui.click(Query::name("Rose").and(Query::role(Role::Tab)));
    ui.click(Query::name("Compact"));
    let theme = ui.component().theme().clone();
    assert_eq!(theme.appearance, Appearance::Dark);
    assert_eq!(theme.dark.accent, Rgba::from_rgb8(0xD9, 0x8B, 0x7C));
    assert_eq!(theme.metrics.corner_radius, 0.0);
    ui.click(Query::name("Mute"));
    ui.click(Query::name("Reset theme"));
    assert_eq!(*ui.component().theme(), Theme::FLUENT);
    assert!(!ui.find(Query::role(Role::Slider)).is_enabled());
}
