use super::*;
use windows_ui::testing::*;

fn pages() -> impl Iterator<Item = Page> {
    std::iter::once(Page::Home).chain(SECTIONS.iter().flat_map(|(_, pages)| pages.iter().copied()))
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
fn home_and_search_reach_examples_in_collapsed_groups() {
    let mut ui = Harness::new(Gallery::new()).size(900.0, 680.0);
    let inbox = || nav(Page::Inbox);
    assert!(ui.try_find(inbox()).is_none());
    ui.click(Query::name("Explore Inbox"));
    assert_eq!(ui.find(inbox()).selected(), Some(true));
    ui.find(Query::name("3 unread"));
    ui.click(Query::name("Collections").and(Query::role(Role::Button)));
    assert!(ui.try_find(inbox()).is_none());
    ui.click(Query::name("Find an example"));
    ui.type_text("TaBs");
    ui.key(VirtualKey::Enter);
    ui.find(Query::name("Use short labels"));
    ui.key(VirtualKey::Escape);
    assert!(ui.try_find(inbox()).is_none());
    assert_eq!(ui.find(nav(Page::Tabs)).selected(), Some(true));
    ui.find(nav(Page::Expander));
}

#[test]
fn search_finds_examples_inside_pages_but_prefers_page_titles() {
    let mut ui = show(Page::Home);
    ui.click(Query::name("Find an example"));
    for (query, page) in [
        (" Password ", Page::Fields),
        ("validation", Page::Fields),
        ("favorite", Page::Buttons),
        ("text", Page::Fields),
        ("calendar", Page::DatePicker),
        ("stopwatch", Page::Timers),
        ("wrap", Page::Wrap),
    ] {
        ui.type_text(query);
        if page == Page::Wrap {
            ui.find(nav(Page::Labels));
        }
        ui.key(VirtualKey::Enter);
        assert_eq!(ui.component().page, page, "{query}");
        ui.key(VirtualKey::Escape);
        assert_eq!(ui.find(nav(page)).selected(), Some(true));
    }
}

#[test]
fn editing_a_long_filter_reveals_the_enter_target_without_moving_focus() {
    let mut ui = show(Page::ProgressRing).size(640.0, 400.0);
    ui.focus(nav(Page::ProgressRing));
    ui.advance(std::time::Duration::from_secs(1));
    let search = || Query::name("Find an example");
    ui.click(search());
    for query in ["a", "the"] {
        select_everything(&mut ui);
        ui.type_text(query);
        ui.advance(std::time::Duration::from_secs(1));
        let first = ui.find_all(&Query::role(Role::ListItem)).remove(0);
        assert!(first.is_visible(), "{query}: {}", first.name());
        if query == "a" {
            ui.wheel(Query::id(first.name()), -20.0);
            ui.advance(std::time::Duration::from_secs(1));
            assert!(!ui.find(Query::id(first.name())).is_visible());
        }
        assert!(ui.find(search()).is_focused());
        ui.key(VirtualKey::Enter);
        ui.advance(std::time::Duration::from_secs(1));
        assert_eq!(ui.component().page.title(), first.name());
        assert!(ui.find(nav(ui.component().page)).is_visible());
    }
    assert_eq!(ui.component().page, Page::Theme);
}

#[test]
fn clearing_a_search_reveals_the_selected_page_in_its_section() {
    let mut ui = show(Page::Home).size(640.0, 400.0);
    ui.click(Query::name("Find an example"));
    for page in pages().skip(1) {
        ui.type_text(page.title());
        ui.key(VirtualKey::Enter);
        ui.key(VirtualKey::Escape);
        ui.advance(std::time::Duration::from_secs(1));
        let item = ui.find(nav(page));
        assert_eq!(item.selected(), Some(true), "{page:?}");
        assert!(item.is_visible(), "{page:?}");
        assert!(ui.find(Query::name("Find an example")).is_focused());
    }
}

#[test]
fn clearing_a_filter_reopens_the_current_pages_section() {
    let mut ui = show(Page::Buttons).size(640.0, 400.0);
    ui.click(Query::name("Collections"));
    ui.click(Query::name("Find an example"));
    ui.type_text("calendar");
    ui.key(VirtualKey::Escape);
    assert!(ui.find(nav(Page::Buttons)).is_visible());
}

#[test]
fn home_links_reveal_the_destination_in_the_sidebar() {
    let mut ui = show(Page::Home).size(640.0, 400.0);
    ui.click(Query::name("Explore Theme"));
    ui.advance(std::time::Duration::from_secs(1));
    assert!(ui.find(nav(Page::Theme)).is_visible());
}

#[test]
fn search_from_a_scrolled_pane_can_be_cleared_without_leaving_the_page() {
    let mut ui = show(Page::ProgressRing).size(640.0, 400.0);
    ui.focus(nav(Page::ProgressRing));
    let search = || Query::name("Find an example");
    ui.click(search());
    ui.type_text("inbox");
    assert!(ui.find(nav(Page::Inbox)).is_visible());
    ui.type_text("z");
    ui.find(Query::name("No matching examples"));
    ui.click(Query::name("Clear"));
    assert!(ui.find(search()).is_focused());
    assert_eq!(ui.find(nav(Page::ProgressRing)).selected(), Some(true));
}

#[test]
fn the_navigation_list_shows_every_page() {
    let mut ui = Harness::new(Gallery::new()).size(900.0, 680.0);
    ui.focus(nav(Page::Home));
    for &(heading, pages) in SECTIONS {
        ui.key(VirtualKey::Down);
        assert_eq!(ui.focused().unwrap().name(), heading);
        ui.key(VirtualKey::Enter);
        for &page in pages {
            ui.key(VirtualKey::Down);
            ui.key(VirtualKey::Enter);
            assert_eq!(ui.component().page, page);
            let item = ui.find(nav(page));
            assert_eq!(item.selected(), Some(true));
            assert!(item.is_focused() && item.is_visible());
        }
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
fn tab_reveals_the_last_examples_in_a_short_window() {
    for (page, name) in [
        (
            Page::Typography,
            "Choose sizes and spacing that work for both fingers and a mouse.",
        ),
        (Page::Spacing, "11 DIP gap"),
        (Page::Colors, "Critical swatch: Cannot connect"),
        (Page::Fields, "Account"),
        (Page::Buttons, "Notifications are off"),
        (Page::SearchBox, "Artichokes"),
    ] {
        let mut ui = show(page).size(640.0, 400.0);
        ui.focus(Query::name("Find an example"));
        ui.key(Shortcut::new(VirtualKey::Tab).shift());
        ui.advance(std::time::Duration::from_secs(1));
        let bounds = ui.find(Query::name(name)).bounds();
        assert!(
            bounds.top >= 0.0 && bounds.bottom <= 400.0,
            "{page:?}: {bounds:?}"
        );
    }
}

#[test]
fn button_and_field_examples_fit_before_interaction() {
    for (page, name) in [
        (Page::Buttons, "Notifications are off"),
        (Page::Fields, "Sample password"),
    ] {
        let ui = show(page).size(640.0, 400.0);
        let item = ui.find(Query::name(name));
        assert!(item.is_visible() && item.bounds().bottom <= 400.0, "{name}");
    }
}

#[test]
fn the_four_image_examples_fit_the_smallest_window() {
    let ui = show(Page::Images).size(640.0, 400.0);
    let images = ui.find_all(&Query::role(Role::Image));
    assert_eq!(images.len(), 4);
    for image in images {
        let caption = ui.find(Query::name(image.name()).and(Query::role(Role::Text)));
        assert!(image.is_visible() && image.bounds().top >= 0.0);
        assert!(
            caption.is_visible() && caption.bounds().bottom <= 400.0,
            "{:?}",
            caption.bounds()
        );
    }
}

#[test]
fn the_send_result_is_visible_without_leaving_the_button() {
    let mut ui = show(Page::Buttons).size(640.0, 400.0);
    ui.focus(nav(Page::Buttons));
    for _ in 0..4 {
        ui.key(VirtualKey::Tab);
    }
    ui.advance(std::time::Duration::from_secs(1));
    assert!(ui.find(Query::name("Send")).is_focused());
    ui.key(VirtualKey::Enter);
    let result = ui.find(Query::name("Sent"));
    assert!(result.is_visible() && result.bounds().bottom <= 400.0);
    assert_eq!(result.live(), Some(Politeness::Polite));
}

#[test]
fn a_short_window_scrolls_to_the_end_of_a_page() {
    let mut ui = show(Page::Buttons).size(640.0, 240.0);
    let last = || Query::name("Notify me");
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
    ui.click(nav(Page::Checks));
    ui.click(nav(Page::Buttons));
    ui.find(Query::name("Clicks: 1"));
}

#[test]
fn the_favorite_button_reports_its_state_for_pointer_and_keyboard() {
    let mut ui = show(Page::Buttons);
    let star = || Query::role(Role::Button).and(Query::name("Favorite"));
    ui.click(star());
    assert_eq!(ui.find(star()).toggled(), Some(Toggle::On));
    ui.find(Query::name("In favorites"));
    ui.key(VirtualKey::Space);
    assert_eq!(ui.find(star()).toggled(), Some(Toggle::Off));
    ui.find(Query::name("Not in favorites"));
}

#[test]
fn the_crust_description_follows_the_selection_and_clears_with_it() {
    let mut ui = show(Page::Combo);
    let combo = || Query::role(Role::ComboBox);
    let clear = || Query::name("Clear choice");
    assert!(!ui.find(clear()).is_enabled());
    ui.click(combo());
    ui.click(Query::role(Role::ListItem).and(Query::name("Deep dish")));
    let description = || Query::name("A thick crust with a high edge.");
    ui.find(description());
    ui.key(VirtualKey::Enter);
    ui.key(VirtualKey::Down);
    ui.key(VirtualKey::Enter);
    assert_eq!(ui.find(combo()).value(), Some("Stuffed"));
    assert!(ui.try_find(description()).is_none());
    let stuffed = || Query::name("Cheese baked into the rim.");
    ui.find(stuffed());
    ui.click(clear());
    assert!(ui.find(combo()).is_focused());
    assert_eq!(ui.find(combo()).value(), Some(""));
    assert!(ui.try_find(stuffed()).is_none());
    assert!(!ui.find(clear()).is_enabled());
}

#[test]
fn clearing_with_the_keyboard_returns_to_the_crust_picker() {
    let mut ui = show(Page::Combo);
    ui.focus(Query::role(Role::ComboBox));
    ui.key(VirtualKey::Enter);
    ui.key(VirtualKey::Enter);
    ui.key(VirtualKey::Tab);
    assert!(ui.find(Query::name("Clear choice")).is_focused());
    ui.key(VirtualKey::Space);
    assert!(ui.find(Query::role(Role::ComboBox)).is_focused());
    ui.key(VirtualKey::Enter);
    ui.find(Query::name("Deep dish").and(Query::role(Role::ListItem)));
}

#[test]
fn menu_commands_share_visible_feedback_and_the_view_setting() {
    let mut ui = show(Page::Menus).size(640.0, 400.0);
    ui.focus(Query::name("Add one"));
    ui.key(Shortcut::new(VirtualKey::Function(10)).shift());
    ui.key(VirtualKey::Enter);
    ui.advance(std::time::Duration::from_secs(1));
    let count = ui.find(Query::name("The count is 1"));
    assert!(count.is_visible());
    assert_eq!(count.live(), Some(Politeness::Polite));
    ui.alt_key(VirtualKey::Letter(b'V'));
    ui.key(VirtualKey::Enter);
    ui.find(Query::name("The count is hidden"));
    ui.click(Query::name("Options"));
    assert_eq!(
        ui.find(Query::name("Hide count")).toggled(),
        Some(Toggle::On)
    );
}

#[test]
fn the_popup_shows_the_count_beside_its_anchor_and_closes_on_command() {
    let mut ui = show(Page::Popups).size(640.0, 400.0);
    ui.click(Query::name("Details"));
    let anchor = ui.find(Query::name("Details"));
    assert!(ui.find(Query::name("Count: 0")).bounds().bottom <= anchor.bounds().bottom);
    ui.click(Query::name("Add one"));
    assert!(ui.find(Query::name("Details")).is_focused());
    assert!(ui.try_find(Query::name("Add one")).is_none());
    assert!(ui.find(Query::name("Count: 1")).is_visible());
}

#[test]
fn restoring_info_bars_returns_focus_to_the_messages() {
    let mut ui = show(Page::Status).size(640.0, 400.0);
    ui.click(Query::name("Restart"));
    ui.focus(Query::name("Show all"));
    ui.key(VirtualKey::Enter);
    ui.advance(std::time::Duration::from_secs(1));
    let action = ui.find(Query::name("Restart"));
    assert!(action.is_focused() && action.is_visible());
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
    let mut ui = show(Page::ContextMenus);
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
fn checking_a_code_selects_it_for_correction() {
    let mut ui = show(Page::Fields);
    let code = || Query::name("Pickup code").and(Query::role(Role::Edit));
    ui.click(code());
    ui.type_text("١٢٣٤");
    ui.click(Query::name("Check code"));
    let field = ui.find(code());
    assert!(field.is_focused());
    assert_eq!(field.selection(), Some(0.."١٢٣٤".len()));
    let error = || Query::name("Enter four digits (0-9).");
    assert_eq!(ui.find(error()).live(), Some(Politeness::Polite));
    ui.type_text("0123");
    assert!(ui.try_find(error()).is_none());
    ui.key(VirtualKey::Enter);
    ui.find(Query::name("Code accepted."));
    assert_eq!(ui.find(code()).text(), Some("0123"));
}

#[test]
fn the_password_is_masked_and_tab_skips_the_disabled_field() {
    let mut ui = show(Page::Fields);
    let password = || Query::role(Role::Edit).and(Query::name("Sample password"));
    ui.focus(Query::name("Check code"));
    ui.key(VirtualKey::Tab);
    assert!(ui.find(password()).is_focused());
    ui.type_text("abc");
    assert_eq!(ui.find(password()).text(), Some("\u{25cf}\u{25cf}\u{25cf}"));
    assert!(
        !ui.find(Query::role(Role::Edit).and(Query::name("Account")))
            .is_enabled()
    );
    ui.key(VirtualKey::Tab);
    assert!(ui.find(Query::name("Find an example")).is_focused());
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
    let mut ui = show(Page::Tabs);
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
    let mut ui = show(Page::Checks);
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
    assert_eq!(ui.focused().unwrap().name(), "Find an example");
}

#[test]
fn the_search_filters_the_toppings() {
    let mut ui = show(Page::SearchBox);
    ui.click(Query::name("Search toppings"));
    ui.type_text("ONION");
    ui.find(Query::name("1 of 12 toppings"));
    ui.find(Query::name("Onions"));
    assert!(ui.try_find(Query::name("Garlic")).is_none());
    ui.key(VirtualKey::Tab);
    assert_eq!(ui.focused().unwrap().name(), "Find an example");
    ui.click(Query::name("Clear"));
    assert!(ui.find(Query::name("Search toppings")).is_focused());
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
fn the_inbox_uses_the_page_and_reveals_more_messages_as_it_grows() {
    let small = show(Page::Inbox).size(640.0, 480.0);
    let before = small.find(Query::id("inbox")).bounds();
    let large = small.size(1220.0, 800.0);
    let after = large.find(Query::id("inbox")).bounds();
    assert_eq!(after.right - before.right, 580.0);
    assert_eq!(
        large
            .find(Query::name("Show selected message"))
            .bounds()
            .right,
        after.right
    );
    assert!(after.height() >= 6.0 * 56.0);
    assert!(
        large
            .find(Query::name("Maya, Design review, unread"))
            .is_visible()
    );
}

#[test]
fn collection_views_grow_with_the_window() {
    for (page, role, name) in [
        (Page::Lists, Role::List, "Numbers"),
        (Page::Tables, Role::Table, "Files"),
        (Page::Trees, Role::Table, "Files"),
    ] {
        let ui = show(page);
        let view = || Query::role(role).and(Query::name(name));
        let before = ui.find(view()).bounds();
        let ui = ui.size(1220.0, 800.0);
        let after = ui.find(view()).bounds();
        assert_eq!(after.width() - before.width(), 320.0, "{page:?}");
        assert_eq!(after.bottom - before.bottom, 120.0, "{page:?}");
    }
}

#[test]
fn long_notes_scroll_inside_the_resized_editor() {
    let mut ui = show(Page::Areas).size(640.0, 480.0);
    let editor = || Query::role(Role::ScrollView).inside(Query::role(Role::ScrollView));
    let before = ui.find(editor()).bounds();
    ui.click(Query::name("Notes"));
    for _ in 0..40 {
        ui.key(VirtualKey::Enter);
    }
    assert_eq!(ui.find(editor()).bounds(), before);
    let ui = ui.size(1220.0, 800.0);
    let after = ui.find(editor()).bounds();
    assert!(after.width() > before.width() && after.height() > before.height());
    assert!(after.bottom <= 800.0);
}

#[test]
fn chart_hit_testing_uses_the_resized_plot() {
    let mut ui = show(Page::Drawing);
    ui.click(Query::name("Record"));
    ui.advance(std::time::Duration::from_secs(2));
    ui.click(Query::name("Pause"));
    let chart = || Query::role(Role::Slider);
    let before = ui.find(chart()).bounds();
    let mut ui = ui.size(1220.0, 800.0);
    let plot = ui.find(chart()).bounds();
    assert!(plot.width() > before.width() && plot.height() > before.height());
    let last = ui.find(chart()).range().unwrap().max;
    assert!(last > 2.0);
    let point = Vector2::new(plot.right - 2.0 * plot.width() / 59.0, plot.top + 20.0);
    ui.pointer(Pointer::Down(point, 1));
    ui.pointer(Pointer::Up(point));
    assert_eq!(ui.find(chart()).range().unwrap().value, last - 2.0);
}

#[test]
fn focusing_the_inbox_reveals_the_selected_message_and_opening_it_marks_it_read() {
    let mut ui = show(Page::Inbox).size(900.0, 480.0);
    let item = |name| Query::role(Role::ListItem).and(Query::name(name));
    let unread = || item("Maya, Design review, unread");
    assert!(ui.find(item("Alex, Team lunch, unread")).is_visible());
    assert!(ui.try_find(unread()).is_none_or(|row| !row.is_visible()));

    ui.focus(Query::name("Show selected message"));
    ui.key(VirtualKey::Enter);
    let selected = ui.find(unread());
    assert!(selected.is_visible() && selected.is_focused());
    assert_eq!(selected.selected(), Some(true));
    ui.key(VirtualKey::Up);
    assert!(ui.find(item("Sam, Release notes, unread")).is_focused());
    ui.key(VirtualKey::Down);
    assert!(ui.find(unread()).is_focused());
    ui.key(VirtualKey::Enter);
    ui.find(Query::role(Role::Dialog));
    ui.key(VirtualKey::Escape);
    assert!(ui.find(item("Maya, Design review, read")).is_focused());
    ui.find(Query::name("2 unread"));
}

#[test]
fn inbox_commands_update_the_target_row_and_unread_count_without_opening_mail() {
    let mut ui = show(Page::Inbox);
    let item = |name| Query::role(Role::ListItem).and(Query::name(name));
    ui.find(Query::name("3 unread"));
    ui.right_click(item("Rae, Photos, read"));
    ui.click(Query::name("Mark as unread"));
    ui.find(Query::name("4 unread"));
    assert!(ui.find(item("Rae, Photos, unread")).is_focused());
    ui.key(Shortcut::new(VirtualKey::Function(10)).shift());
    ui.find(Query::name("Mark as read"));
    ui.key(VirtualKey::Enter);
    ui.find(Query::name("3 unread"));
    assert!(ui.find(item("Rae, Photos, read")).is_focused());
    assert!(ui.try_find(Query::role(Role::Dialog)).is_none());
}

#[test]
fn the_inbox_returns_to_the_selection_after_scrolling_away() {
    let mut ui = show(Page::Inbox).size(900.0, 480.0);
    let show_selected = || Query::name("Show selected message");
    let selected = || Query::role(Role::ListItem).and(Query::name("Sam, Release notes, unread"));
    ui.focus(show_selected());
    ui.key(VirtualKey::Enter);
    ui.key(VirtualKey::Up);
    assert!(ui.find(selected()).is_visible());
    ui.wheel(selected(), 3.0);
    assert!(ui.try_find(selected()).is_none_or(|row| !row.is_visible()));
    ui.click(show_selected());
    let row = ui.find(selected());
    assert!(row.is_focused() && row.is_visible());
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
    let mut ui = show(Page::Trees);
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
    for page in [Page::Tables, Page::Trees] {
        let mut ui = show(page);
        let size = || Query::name("Size").and(Query::role(Role::ColumnHeader));
        let header = ui.find(size()).bounds();
        let start = Vector2::new(header.right + 4.0, (header.top + header.bottom) / 2.0);
        let end = Vector2::new(start.x - 24.0, start.y);
        ui.pointer(Pointer::Down(start, 1));
        ui.pointer(Pointer::Move(end));
        assert_eq!(ui.find(size()).bounds().right, header.right - 24.0);
        ui.pointer(Pointer::Up(end));
    }
}

#[test]
fn resizing_a_column_moves_its_cells_with_the_header() {
    let mut ui = show(Page::Trees);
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
fn stack_alignment_uses_the_available_width() {
    let mut ui = show(Page::Grid).size(1100.0, 680.0);
    ui.click(nav(Page::Stacks));
    ui.focus(Query::name("Maximum width"));
    let mut positions = |key| {
        ui.key(key);
        ["Start", "Center", "End"].map(|name| ui.find(Query::name(name)).bounds().left)
    };
    let narrow = positions(VirtualKey::Home);
    let wide = positions(VirtualKey::End);
    assert_eq!(wide[0], narrow[0]);
    assert_eq!(wide[1] - narrow[1], (wide[2] - narrow[2]) / 2.0);
    assert!(wide[2] > narrow[2]);
}

#[test]
fn scrolling_the_schedule_keeps_its_heading_in_place() {
    let mut ui = show(Page::Grid);
    ui.click(nav(Page::ScrollViews));
    let heading = || Query::name("Conference schedule");
    let top = ui.find(heading()).bounds().top;
    let first = || Query::name("Registration");
    let last = || Query::name("Closing remarks");
    assert!(!ui.find(last()).is_visible());
    ui.wheel(first(), -12.0);
    ui.advance(std::time::Duration::from_secs(1));
    assert!(ui.find(last()).is_visible());
    assert!(!ui.find(first()).is_visible());
    assert_eq!(ui.find(heading()).bounds().top, top);
}

#[test]
fn the_schedule_is_one_tab_stop_and_reveals_the_focused_session() {
    let mut ui = show(Page::ScrollViews).size(640.0, 400.0);
    ui.focus(nav(Page::ScrollViews));
    for (key, name) in [
        (VirtualKey::Tab, "09:00 Registration"),
        (VirtualKey::Down, "09:30 Opening keynote"),
        (VirtualKey::End, "16:00 Closing remarks"),
        (VirtualKey::Up, "15:30 Questions and answers"),
        (VirtualKey::Home, "09:00 Registration"),
        (VirtualKey::Tab, "Find an example"),
    ] {
        ui.key(key);
        ui.advance(std::time::Duration::from_secs(1));
        let focused = ui.focused().unwrap();
        assert_eq!(focused.name(), name);
        assert!(focused.is_visible());
    }
}

#[test]
fn rounding_a_border_leaves_the_corner_outside_the_fill() {
    let mut ui = show(Page::Grid);
    ui.click(nav(Page::Borders));
    let image = ui.screenshot();
    let colors = |name| {
        let bounds = ui.find(Query::name(name)).bounds();
        [1, 10].map(|inset| image.pixel(bounds.left as u32 + inset, bounds.top as u32 + inset))
    };
    let square = colors("Square corners");
    let rounded = colors("Rounded corners");
    assert_eq!(square[0], square[1]);
    assert_eq!(square[1], rounded[1]);
    assert_ne!(rounded[0], rounded[1]);
}

#[test]
fn tooltip_commands_expose_their_hints_and_respond_to_access_keys() {
    let mut ui = show(Page::Menus);
    ui.click(nav(Page::Tooltips));
    let send = ui.find(Query::name("Send"));
    assert_eq!(send.help_text(), "Send the message now");
    assert_eq!(send.access_key(), Some('S'));
    ui.alt();
    ui.type_text("s");
    assert_eq!(
        ui.find(Query::name("Sent")).live(),
        Some(Politeness::Polite)
    );
    ui.click(Query::name("Save as draft"));
    ui.find(Query::name("Saved as a draft"));
}

#[test]
fn narrowing_the_preview_stacks_the_panes_and_wraps_the_last_item() {
    let mut ui = show(Page::Panes);
    let bounds = |ui: &Harness<Gallery>, name: &str| ui.find(Query::name(name)).bounds();
    ui.focus(Query::name("Maximum width"));
    ui.key(VirtualKey::End);
    assert_eq!(bounds(&ui, "Inbox").top, bounds(&ui, "Reading pane").top);
    ui.send(Message::Navigate(Page::Wrap));
    assert_eq!(bounds(&ui, "Monday").top, bounds(&ui, "Sunday").top);

    ui.focus(Query::name("Maximum width"));
    ui.key(VirtualKey::Home);
    assert!(bounds(&ui, "Monday").bottom < bounds(&ui, "Sunday").top);
    ui.send(Message::Navigate(Page::Panes));
    assert!(bounds(&ui, "Inbox").bottom < bounds(&ui, "Reading pane").top);

    ui.focus(Query::name("Maximum width"));
    ui.key(VirtualKey::End);
    let mut ui = ui.size(640.0, 400.0);
    assert_eq!(bounds(&ui, "Inbox").top, bounds(&ui, "Reading pane").top);
    ui.key(VirtualKey::Home);
    assert!(bounds(&ui, "Inbox").bottom < bounds(&ui, "Reading pane").top);
    ui.key(VirtualKey::End);
    ui.send(Message::Navigate(Page::Wrap));
    assert!(bounds(&ui, "Monday").bottom < bounds(&ui, "Sunday").top);
}

#[test]
fn the_grid_shares_the_remaining_width_and_spans_both_fill_columns() {
    let mut ui = show(Page::Grid).size(1100.0, 680.0);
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
fn compact_changes_the_type_scale_and_control_spacing_together() {
    let mut ui = show(Page::Theme);
    ui.click(nav(Page::Typography));
    let title = || Query::name("Title");
    let standard = ui.find(title()).bounds().height();
    ui.click(Query::name("Compact"));
    assert!(ui.find(title()).bounds().height() < standard);
    ui.find(Query::name("20 DIP"));

    ui.click(nav(Page::Spacing));
    let sample = || Query::name("Control padding");
    let compact = ui.find(sample()).bounds();
    ui.click(Query::name("Compact"));
    let regular = ui.find(sample()).bounds();
    assert!(regular.height() > compact.height());
    assert!(regular.width() > compact.width());
    let left = |name| ui.find(Query::name(name)).bounds().left;
    assert_eq!(left("11 x 5 DIP"), left("10 x 6 DIP"));
}

#[test]
fn color_samples_follow_the_gallery_palette_and_appearance() {
    let mut ui = show(Page::Theme);
    ui.click(nav(Page::Colors));
    let accent = |ui: &Harness<Gallery>| {
        let bounds = ui
            .find(Query::name("Accent swatch: Text on accent"))
            .bounds();
        ui.screenshot()
            .pixel(bounds.left as u32 + 8, bounds.top as u32 + 8)
    };
    ui.click(Query::name("Light"));
    ui.click(Query::name("Rose").and(Query::role(Role::Tab)));
    assert_eq!(accent(&ui), [0xA1, 0x41, 0x35]);
    ui.click(Query::name("Dark"));
    assert_eq!(accent(&ui), [0xD9, 0x8B, 0x7C]);
}

#[test]
fn the_icon_catalog_is_one_tab_stop_and_reveals_the_last_tile() {
    let mut ui = show(Page::Icons).size(640.0, 400.0);
    ui.focus(nav(Page::Icons));
    assert!(!ui.find(Query::name("U+E716")).is_visible());
    ui.key(VirtualKey::Tab);
    assert_eq!(ui.focused().unwrap().name(), "Home U+E80F");
    ui.key(VirtualKey::Right);
    assert_eq!(ui.focused().unwrap().name(), "Settings U+E713");
    ui.key(VirtualKey::Down);
    assert_eq!(ui.focused().unwrap().name(), "Settings U+E713");
    ui.key(VirtualKey::End);
    ui.advance(std::time::Duration::from_secs(1));
    let last = ui.focused().unwrap();
    assert_eq!(last.name(), "People U+E716");
    assert!(last.bounds().bottom <= 400.0);
    assert!(ui.find(Query::name("U+E716")).is_visible());
    ui.key(VirtualKey::Tab);
    assert_eq!(ui.focused().unwrap().name(), "Find an example");
}

#[test]
fn the_icon_catalog_wraps_whole_examples() {
    let mut ui = show(Page::Theme).size(1100.0, 800.0);
    ui.click(nav(Page::Icons));
    let top = |ui: &Harness<Gallery>, name| ui.find(Query::name(name)).bounds().top;
    assert_eq!(top(&ui, "Search"), top(&ui, "Mail"));
    let ui = ui.size(640.0, 800.0);
    assert!(ui.try_find(Query::name("Mail icon")).is_none());
    assert!(top(&ui, "Search") < top(&ui, "Mail U+E715"));
    assert!(top(&ui, "Mail U+E715") < top(&ui, "Mail"));
    assert!(top(&ui, "U+E715") > top(&ui, "Mail"));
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
    assert!(ui.find(Query::name("Same as Windows")).is_focused());
    assert!(!ui.find(Query::role(Role::Slider)).is_enabled());
}
