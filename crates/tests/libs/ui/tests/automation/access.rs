//! Roles, names, patterns, and events, through UI Automation alone.

use super::*;

#[test]
fn the_first_invoke_as_the_window_appears_reaches_the_app() {
    // Connect at first visibility, before registering event handlers or requesting focus.
    let serial = Fixture::prepare();
    let client = Fixture::client();
    let child = Process(
        Command::new(env!("CARGO_BIN_EXE_test-ui-modal"))
            .spawn()
            .unwrap(),
    );
    let hwnd = system::first_window(child.id());
    let window = unsafe { client.ElementFromHandle(hwnd.cast()).unwrap() };
    let fixture = Fixture {
        child,
        client,
        window,
        log: Arc::default(),
        _serial: serial,
    };
    invoke_element(&fixture.find("increment"));
    // Invoke posts a request. The count changes in the snapshot published after submission.
    let count = fixture.find("count");
    wait_until("the first increment", &|| unsafe {
        count.CurrentName().unwrap() == "Count 1"
    });
    fixture.close();
}

#[test]
fn controls_expose_types_names_and_state() {
    let fixture = Fixture::start();
    unsafe {
        let check = fixture.find("check");
        assert_eq!(
            check.CurrentControlType().unwrap(),
            UIA_CheckBoxControlTypeId
        );
        assert_eq!(check.CurrentName().unwrap(), "Remember me");
        let toggle: IUIAutomationTogglePattern =
            check.GetCurrentPatternAs(UIA_TogglePatternId).unwrap();
        assert_eq!(toggle.CurrentToggleState().unwrap(), 0);

        let disabled = fixture.find("disabled");
        assert_eq!(
            disabled.CurrentControlType().unwrap(),
            UIA_ButtonControlTypeId
        );
        assert!(!disabled.CurrentIsEnabled().unwrap().as_bool());

        let volume = fixture.find("volume");
        assert_eq!(
            volume.CurrentControlType().unwrap(),
            UIA_SliderControlTypeId
        );
        assert_eq!(volume.CurrentName().unwrap(), "Volume");
        let range: IUIAutomationRangeValuePattern =
            volume.GetCurrentPatternAs(UIA_RangeValuePatternId).unwrap();
        assert_eq!(
            (
                range.CurrentMinimum().unwrap(),
                range.CurrentMaximum().unwrap()
            ),
            (0.0, 100.0)
        );

        let label = fixture.find("volume-label");
        assert_eq!(label.CurrentControlType().unwrap(), UIA_TextControlTypeId);
        assert!(!label.CurrentIsOffscreen().unwrap().as_bool());
    }
    fixture.close();
}

#[test]
fn patterns_reach_the_app_and_changes_raise_events() {
    let fixture = Fixture::start();
    unsafe {
        let toggle: IUIAutomationTogglePattern = fixture
            .find("check")
            .GetCurrentPatternAs(UIA_TogglePatternId)
            .unwrap();
        toggle.Toggle().ok().unwrap();
        fixture.log.wait(&Observed::Property(
            "check".into(),
            UIA_ToggleToggleStatePropertyId,
            ToggleState_On.to_string(),
        ));
        // Events follow the published snapshot, so reads agree with them.
        assert_eq!(toggle.CurrentToggleState().unwrap(), ToggleState_On);

        let range: IUIAutomationRangeValuePattern = fixture
            .find("volume")
            .GetCurrentPatternAs(UIA_RangeValuePatternId)
            .unwrap();
        range.SetValue(40.0).ok().unwrap();
        fixture.log.wait(&Observed::Property(
            "volume".into(),
            UIA_RangeValueValuePropertyId,
            "40".into(),
        ));
        fixture.log.wait(&Observed::Property(
            "volume-label".into(),
            UIA_NamePropertyId,
            "Volume 40".into(),
        ));
        assert_eq!(range.SetValue(1000.0), E_INVALIDARG);

        // The new label is a child of the window itself, whose runtime id UIA owns.
        assert!(!fixture.try_find("extra"));
        let add: IUIAutomationInvokePattern = fixture
            .find("add")
            .GetCurrentPatternAs(UIA_InvokePatternId)
            .unwrap();
        fixture.log.clear();
        add.Invoke().ok().unwrap();
        fixture.log.wait(&Observed::Structure(
            StructureChangeType_ChildrenInvalidated,
        ));
        assert!(fixture.try_find("extra"));

        let disabled: IUIAutomationInvokePattern = fixture
            .find("disabled")
            .GetCurrentPatternAs(UIA_InvokePatternId)
            .unwrap();
        assert_eq!(disabled.Invoke(), UIA_E_ELEMENTNOTENABLED);
    }
    fixture.close();
}

#[test]
fn bounds_are_on_screen_and_points_find_elements() {
    let fixture = Fixture::start();
    unsafe {
        let window = fixture.window.CurrentBoundingRectangle().unwrap();
        let check = fixture.find("check").CurrentBoundingRectangle().unwrap();
        assert!(
            check.left > window.left
                && check.top > window.top
                && check.right < window.right
                && check.bottom < window.bottom
                && check.right > check.left
                && check.bottom > check.top,
            "{check:?} not inside {window:?}"
        );
        // Needs the fixture window on top at that point; another window there fails the test.
        let center = POINT {
            x: (check.left + check.right) / 2,
            y: (check.top + check.bottom) / 2,
        };
        let found = fixture.client.ElementFromPoint(center).unwrap();
        assert_eq!(
            found.CurrentAutomationId().unwrap(),
            "check",
            "{center:?} found {:?} ({:?}) in window {:?}",
            found.CurrentName().unwrap(),
            found.CurrentControlType().unwrap(),
            found.CurrentNativeWindowHandle().unwrap(),
        );
    }
    fixture.close();
}

/// The rectangles of a text range, from left, top, width, height quadruples.
fn rects(array: *mut SAFEARRAY) -> Vec<[f64; 4]> {
    unsafe {
        let mut last = 0;
        SafeArrayGetUBound(array, 1, &mut last).ok().unwrap();
        let mut values = Vec::new();
        for mut index in 0..=last {
            let mut value = 0.0f64;
            SafeArrayGetElement(array, &mut index, (&mut value as *mut f64).cast())
                .ok()
                .unwrap();
            values.push(value);
        }
        SafeArrayDestroy(array).ok().unwrap();
        let (rects, rest) = values.as_chunks::<4>();
        assert!(rest.is_empty());
        rects.to_vec()
    }
}

#[test]
fn text_fields_expose_their_value_and_text() {
    let fixture = Fixture::start();
    unsafe {
        let name = fixture.find("name");
        assert_eq!(name.CurrentControlType().unwrap(), UIA_EditControlTypeId);
        assert_eq!(name.CurrentName().unwrap(), "Name");
        let value: IUIAutomationValuePattern =
            name.GetCurrentPatternAs(UIA_ValuePatternId).unwrap();
        assert_eq!(value.CurrentValue().unwrap(), "");
        assert!(!value.CurrentIsReadOnly().unwrap().as_bool());

        // Setting the value is an edit the application accepts, then reports.
        value.SetValue(&BSTR::from("Ada Lovelace")).ok().unwrap();
        fixture.log.wait(&Observed::Property(
            "name".into(),
            UIA_ValueValuePropertyId,
            "Ada Lovelace".into(),
        ));
        fixture
            .log
            .wait(&Observed::Event("name".into(), UIA_Text_TextChangedEventId));
        fixture.log.wait(&Observed::Property(
            "greeting".into(),
            UIA_NamePropertyId,
            "Hello Ada Lovelace".into(),
        ));
        // The edit also moved the caret.
        fixture.log.wait(&Observed::Event(
            "name".into(),
            UIA_Text_TextSelectionChangedEventId,
        ));
        fixture.log.clear();
        assert_eq!(value.CurrentValue().unwrap(), "Ada Lovelace");

        let text: IUIAutomationTextPattern = name.GetCurrentPatternAs(UIA_TextPatternId).unwrap();
        let document = text.DocumentRange().unwrap();
        assert_eq!(document.GetText(-1).unwrap(), "Ada Lovelace");
        assert_eq!(document.Move(TextUnit_Word, 1).unwrap(), 1);
        assert_eq!(document.GetText(-1).unwrap(), "Lovelace");

        // Selecting a range selects it in the field.
        let found = text
            .DocumentRange()
            .unwrap()
            .FindText(&BSTR::from("love"), false, true)
            .unwrap();
        assert_eq!(found.GetText(-1).unwrap(), "Love");
        found.Select().ok().unwrap();
        fixture.log.wait(&Observed::Event(
            "name".into(),
            UIA_Text_TextSelectionChangedEventId,
        ));
        let selection = text.GetSelection().unwrap();
        assert_eq!(selection.Length().unwrap(), 1);
        assert_eq!(
            selection.GetElement(0).unwrap().GetText(-1).unwrap(),
            "Love"
        );

        // The range is drawn inside the field, and a point on it finds its word.
        let field = name.CurrentBoundingRectangle().unwrap();
        let bounds = rects(found.GetBoundingRectangles().unwrap());
        assert_eq!(bounds.len(), 1);
        let [left, top, width, height] = bounds[0];
        assert!(
            left > field.left as f64
                && top >= field.top as f64
                && left + width < field.right as f64
                && top + height <= field.bottom as f64
                && width > 0.0,
            "{bounds:?} not inside {field:?}"
        );
        let point = POINT {
            x: (left + width / 2.0) as i32,
            y: (top + height / 2.0) as i32,
        };
        let word = text.RangeFromPoint(point).unwrap();
        word.ExpandToEnclosingUnit(TextUnit_Word).ok().unwrap();
        assert_eq!(word.GetText(-1).unwrap(), "Lovelace");

        // Without a change handler, a field is read-only.
        let fixed: IUIAutomationValuePattern = fixture
            .find("fixed")
            .GetCurrentPatternAs(UIA_ValuePatternId)
            .unwrap();
        assert!(fixed.CurrentIsReadOnly().unwrap().as_bool());
        assert_eq!(fixed.SetValue(&BSTR::from("other")), E_INVALIDOPERATION);
        assert_eq!(fixed.CurrentValue().unwrap(), "Read only");
    }
    fixture.close();
}
#[test]
fn text_ranges_compare_move_and_scroll_into_view() {
    let fixture = Fixture::start();
    unsafe {
        let notes = fixture.find("notes");
        let text: IUIAutomationTextPattern = notes.GetCurrentPatternAs(UIA_TextPatternId).unwrap();
        let last = text
            .DocumentRange()
            .unwrap()
            .FindText(&BSTR::from("last"), true, false)
            .unwrap();
        assert_eq!(
            last.GetEnclosingElement()
                .unwrap()
                .CurrentAutomationId()
                .unwrap(),
            "notes"
        );

        // Clones are equal until one moves, and endpoints compare by offset.
        let line = last.Clone().unwrap();
        assert!(line.Compare(&last).unwrap().as_bool());
        line.ExpandToEnclosingUnit(TextUnit_Line).ok().unwrap();
        assert!(line.Compare(&last).unwrap().as_bool());
        let moved = last.Clone().unwrap();
        assert_eq!(
            moved
                .MoveEndpointByUnit(TextPatternRangeEndpoint_Start, TextUnit_Character, -3)
                .unwrap(),
            -3
        );
        assert!(!moved.Compare(&last).unwrap().as_bool());
        assert_eq!(moved.GetText(-1).unwrap(), "20\nlast");
        let start = TextPatternRangeEndpoint_Start;
        let end = TextPatternRangeEndpoint_End;
        assert_eq!(moved.CompareEndpoints(start, &last, start).unwrap(), -3);
        assert_eq!(moved.CompareEndpoints(end, &last, end).unwrap(), 0);
        moved.MoveEndpointByRange(end, &last, start).ok().unwrap();
        assert_eq!(moved.GetText(-1).unwrap(), "20\n");

        // Ranges from another element are rejected.
        let other: IUIAutomationTextPattern = fixture
            .find("name")
            .GetCurrentPatternAs(UIA_TextPatternId)
            .unwrap();
        let other = other.DocumentRange().unwrap();
        assert_eq!(
            last.CompareEndpoints(start, &other, start)
                .unwrap_err()
                .code(),
            E_INVALIDARG
        );
        assert!(!last.Compare(&other).unwrap().as_bool());

        // The last line starts out of view, and scrolling it into view gives it bounds inside
        // the area, without selecting it.
        let visible = |text: &IUIAutomationTextPattern| {
            let ranges = text.GetVisibleRanges().unwrap();
            assert_eq!(ranges.Length().unwrap(), 1);
            String::from_utf16_lossy(&ranges.GetElement(0).unwrap().GetText(-1).unwrap())
        };
        let before = visible(&text);
        assert!(
            before.starts_with("line 1\n") && !before.contains("last"),
            "{before:?}"
        );
        let area = notes.CurrentBoundingRectangle().unwrap();
        assert!(rects(last.GetBoundingRectangles().unwrap()).is_empty());
        last.ScrollIntoView(true).ok().unwrap();
        let deadline = Instant::now() + TIMEOUT;
        let bounds = loop {
            let bounds = rects(last.GetBoundingRectangles().unwrap());
            if !bounds.is_empty() {
                break bounds;
            }
            assert!(Instant::now() < deadline, "range not scrolled into view");
            std::thread::sleep(Duration::from_millis(20));
        };
        let [left, top, width, height] = bounds[0];
        assert!(
            left >= area.left as f64
                && top >= area.top as f64
                && left + width <= area.right as f64
                && top + height <= area.bottom as f64,
            "{bounds:?} not inside {area:?}"
        );
        let after = visible(&text);
        assert!(
            after.ends_with("last") && !after.starts_with("line 1\n"),
            "{after:?}"
        );
        let selection = text.GetSelection().unwrap().GetElement(0).unwrap();
        assert_eq!(selection.GetText(-1).unwrap(), "");
    }
    fixture.close();
}

#[test]
fn combo_boxes_and_expanders_expand_and_collapse() {
    let fixture = Fixture::start();
    let state = |id: &str, state: ExpandCollapseState| {
        Observed::Property(
            id.into(),
            UIA_ExpandCollapseExpandCollapseStatePropertyId,
            state.to_string(),
        )
    };
    unsafe {
        let fruit = fixture.find("fruit");
        assert_eq!(
            fruit.CurrentControlType().unwrap(),
            UIA_ComboBoxControlTypeId
        );
        assert_eq!(fruit.CurrentName().unwrap(), "Fruit");
        let value: IUIAutomationValuePattern =
            fruit.GetCurrentPatternAs(UIA_ValuePatternId).unwrap();
        assert_eq!(value.CurrentValue().unwrap(), "");
        assert!(value.CurrentIsReadOnly().unwrap().as_bool());
        assert_eq!(value.SetValue(&BSTR::from("Pear")), E_INVALIDOPERATION);
        let expand: IUIAutomationExpandCollapsePattern = fruit
            .GetCurrentPatternAs(UIA_ExpandCollapsePatternId)
            .unwrap();
        assert_eq!(
            expand.CurrentExpandCollapseState().unwrap(),
            ExpandCollapseState_Collapsed
        );

        // The items appear inside the combo box while it is expanded.
        expand.Expand().ok().unwrap();
        fixture
            .log
            .wait(&state("fruit", ExpandCollapseState_Expanded));
        let all = fixture.client.CreateTrueCondition().unwrap();
        let items = fruit.FindAll(TreeScope_Children, &all).unwrap();
        assert_eq!(items.Length().unwrap(), 2);
        let pear = items.GetElement(1).unwrap();
        assert_eq!(pear.CurrentName().unwrap(), "Pear");
        assert_eq!(
            pear.CurrentControlType().unwrap(),
            UIA_ListItemControlTypeId
        );

        fixture.log.clear();
        let select: IUIAutomationSelectionItemPattern = pear
            .GetCurrentPatternAs(UIA_SelectionItemPatternId)
            .unwrap();
        let container = select.CurrentSelectionContainer().unwrap();
        assert_eq!(container.CurrentAutomationId().unwrap(), "fruit");
        select.Select().ok().unwrap();
        fixture
            .log
            .wait(&state("fruit", ExpandCollapseState_Collapsed));
        fixture.log.wait(&Observed::Property(
            "fruit".into(),
            UIA_ValueValuePropertyId,
            "Pear".into(),
        ));
        assert_eq!(value.CurrentValue().unwrap(), "Pear");

        // Selecting raised the collapse that the next step waits for, so only later ones count.
        fixture.log.clear();
        expand.Expand().ok().unwrap();
        fixture
            .log
            .wait(&state("fruit", ExpandCollapseState_Expanded));
        fixture.log.clear();
        expand.Collapse().ok().unwrap();
        fixture
            .log
            .wait(&state("fruit", ExpandCollapseState_Collapsed));

        // An expander's header expands it by clicking, once.
        let details: IUIAutomationExpandCollapsePattern = fixture
            .search(UIA_NamePropertyId, "Details")
            .unwrap()
            .GetCurrentPatternAs(UIA_ExpandCollapsePatternId)
            .unwrap();
        details.Expand().ok().unwrap();
        fixture
            .log
            .wait(&state("Details", ExpandCollapseState_Expanded));
        assert!(fixture.search(UIA_NamePropertyId, "Shown").is_some());
        details.Collapse().ok().unwrap();
        fixture
            .log
            .wait(&state("Details", ExpandCollapseState_Collapsed));
    }
    fixture.close();
}

#[test]
fn split_buttons_invoke_or_expand() {
    let fixture = Fixture::start();
    let state = |state: ExpandCollapseState| {
        Observed::Property(
            "visit".into(),
            UIA_ExpandCollapseExpandCollapseStatePropertyId,
            state.to_string(),
        )
    };
    unsafe {
        // As in WinUI, one element with no children, invoked or expanded.
        let visit = fixture.find("visit");
        assert_eq!(
            visit.CurrentControlType().unwrap(),
            UIA_SplitButtonControlTypeId
        );
        assert_eq!(visit.CurrentName().unwrap(), "Visit");
        let all = fixture.client.CreateTrueCondition().unwrap();
        let children = visit.FindAll(TreeScope_Children, &all).unwrap();
        assert_eq!(children.Length().unwrap(), 0);
        let expand: IUIAutomationExpandCollapsePattern = visit
            .GetCurrentPatternAs(UIA_ExpandCollapsePatternId)
            .unwrap();
        assert_eq!(
            expand.CurrentExpandCollapseState().unwrap(),
            ExpandCollapseState_Collapsed
        );

        // Expanding opens the menu without running the primary action.
        expand.Expand().ok().unwrap();
        fixture.log.wait(&state(ExpandCollapseState_Expanded));
        assert!(fixture.try_find("visit-later"));
        assert_eq!(
            fixture.find("visits").CurrentName().unwrap(),
            "Visit the site, visited 0"
        );
        expand.Collapse().ok().unwrap();
        fixture.log.wait(&state(ExpandCollapseState_Collapsed));

        let invoke: IUIAutomationInvokePattern =
            visit.GetCurrentPatternAs(UIA_InvokePatternId).unwrap();
        invoke.Invoke().ok().unwrap();
        fixture.log.wait(&Observed::Property(
            "visits".into(),
            UIA_NamePropertyId,
            "Visit the site, visited 1".into(),
        ));
    }
    fixture.close();
}

#[test]
fn links_are_hyperlinks_inside_their_label() {
    let fixture = Fixture::start();
    unsafe {
        let label = fixture.find("visits");
        let link = fixture
            .search(UIA_NamePropertyId, "site")
            .expect("link not found");
        assert_eq!(
            link.CurrentControlType().unwrap(),
            UIA_HyperlinkControlTypeId
        );
        let outer = label.CurrentBoundingRectangle().unwrap();
        let inner = link.CurrentBoundingRectangle().unwrap();
        assert!(
            inner.left > outer.left
                && inner.right < outer.right
                && inner.top >= outer.top
                && inner.bottom <= outer.bottom,
            "{inner:?} not inside {outer:?}"
        );
        let invoke: IUIAutomationInvokePattern =
            link.GetCurrentPatternAs(UIA_InvokePatternId).unwrap();
        invoke.Invoke().ok().unwrap();
        fixture.log.wait(&Observed::Property(
            "visits".into(),
            UIA_NamePropertyId,
            "Visit the site, visited 1".into(),
        ));
    }
    fixture.close();
}

#[test]
fn dialogs_are_dialog_panes_and_hide_the_page() {
    let fixture = Fixture::start();
    unsafe {
        let invoke = |element: &IUIAutomationElement| {
            let pattern: IUIAutomationInvokePattern =
                element.GetCurrentPatternAs(UIA_InvokePatternId).unwrap();
            pattern.Invoke().ok().unwrap();
        };
        assert!(!fixture.try_find("dialog"));
        fixture.log.clear();
        invoke(&fixture.find("discard"));
        fixture.log.wait(&Observed::Structure(
            StructureChangeType_ChildrenInvalidated,
        ));
        let dialog = fixture.find("dialog");
        assert_eq!(dialog.CurrentControlType().unwrap(), UIA_PaneControlTypeId);
        assert_eq!(dialog.CurrentName().unwrap(), "Discard notes?");
        let modal = dialog
            .GetCurrentPropertyValue(UIA_IsDialogPropertyId)
            .unwrap();
        assert_eq!(text(&modal), "true");
        let page = fixture
            .find("add")
            .GetCurrentPropertyValue(UIA_IsDialogPropertyId);
        assert_eq!(text(&page.unwrap()), "false");

        // A request on the page while the dialog is open is ignored. Requests are handled in
        // order, so it has been handled once the dialog closes.
        fixture.log.clear();
        invoke(&fixture.find("add"));
        let keep = fixture
            .search(UIA_NamePropertyId, "Keep")
            .expect("close button not found");
        invoke(&keep);
        fixture.log.wait(&Observed::Structure(
            StructureChangeType_ChildrenInvalidated,
        ));
        assert!(!fixture.try_find("dialog"));
        assert!(!fixture.try_find("extra"));
    }
    fixture.close();
}

pub(super) fn int_property(element: &IUIAutomationElement, property: PROPERTYID) -> String {
    text(&unsafe { element.GetCurrentPropertyValue(property).unwrap() })
}

pub(super) fn selection(pattern: &IUIAutomationSelectionPattern) -> Vec<String> {
    unsafe {
        let selected = pattern.GetCurrentSelection().unwrap();
        (0..selected.Length().unwrap())
            .map(|index| {
                let element = selected.GetElement(index).unwrap();
                String::from_utf16_lossy(&element.CurrentName().unwrap())
            })
            .collect()
    }
}

#[test]
fn grouped_rows_belong_to_the_list_selection_even_without_a_visible_heading() {
    let fixture = Fixture::start_args(&["--grouped"]);
    unsafe {
        let rows = fixture.find("rows");
        let scroll: IUIAutomationScrollPattern =
            rows.GetCurrentPatternAs(UIA_ScrollPatternId).unwrap();
        scroll.SetScrollPercent(-1.0, 100.0).ok().unwrap();
        fixture.log.wait(&Observed::Property(
            "rows".into(),
            UIA_ScrollVerticalScrollPercentPropertyId,
            "100".into(),
        ));
        let row = fixture.search(UIA_NamePropertyId, "Row 99").unwrap();
        let item: IUIAutomationSelectionItemPattern =
            row.GetCurrentPatternAs(UIA_SelectionItemPatternId).unwrap();
        let container = item.CurrentSelectionContainer().unwrap();
        assert_eq!(container.CurrentAutomationId().unwrap(), "rows");
        item.Select().ok().unwrap();
        fixture.log.wait(&Observed::Event(
            "Row 99".into(),
            UIA_SelectionItem_ElementSelectedEventId,
        ));
        let pattern: IUIAutomationSelectionPattern =
            rows.GetCurrentPatternAs(UIA_SelectionPatternId).unwrap();
        assert_eq!(selection(&pattern), ["Row 99"]);
        fixture.search(UIA_NamePropertyId, "Group 50").unwrap();
    }
}

#[test]
fn lists_and_tabs_expose_selection_scrolling_and_set_positions() {
    let fixture = Fixture::start();
    unsafe {
        let rows = fixture.find("rows");
        assert_eq!(rows.CurrentControlType().unwrap(), UIA_ListControlTypeId);
        let rows_selection: IUIAutomationSelectionPattern =
            rows.GetCurrentPatternAs(UIA_SelectionPatternId).unwrap();
        assert!(!rows_selection.CurrentCanSelectMultiple().unwrap().as_bool());
        assert!(
            !rows_selection
                .CurrentIsSelectionRequired()
                .unwrap()
                .as_bool()
        );
        assert!(selection(&rows_selection).is_empty());

        // Rows report their place in the whole list, not among the rows built.
        let row = |name: &str| fixture.search(UIA_NamePropertyId, name).unwrap();
        let first = row("Row 0");
        assert_eq!(int_property(&first, UIA_PositionInSetPropertyId), "1");
        assert_eq!(int_property(&first, UIA_SizeOfSetPropertyId), "30");

        let item: IUIAutomationSelectionItemPattern = row("Row 1")
            .GetCurrentPatternAs(UIA_SelectionItemPatternId)
            .unwrap();
        item.Select().ok().unwrap();
        fixture.log.wait(&Observed::Event(
            "Row 1".into(),
            UIA_SelectionItem_ElementSelectedEventId,
        ));
        assert_eq!(selection(&rows_selection), ["Row 1"]);

        // Thirty rows of 20 pixels in a 100-pixel viewport scroll 500 pixels.
        let scroll: IUIAutomationScrollPattern =
            rows.GetCurrentPatternAs(UIA_ScrollPatternId).unwrap();
        assert!(scroll.CurrentVerticallyScrollable().unwrap().as_bool());
        assert_eq!(scroll.SetScrollPercent(0.0, 50.0), E_INVALIDOPERATION);
        assert_eq!(scroll.SetScrollPercent(-1.0, 150.0), E_INVALIDARG);
        assert_eq!(
            scroll.Scroll(ScrollAmount_SmallIncrement, ScrollAmount_NoAmount),
            E_INVALIDOPERATION
        );
        // Listen on the list itself, independently of the window's subtree subscription.
        let changes = Arc::new(Log::default());
        let handler = ComObject::new(Handler(changes.clone()));
        fixture
            .client
            .AddStructureChangedEventHandler(
                &rows,
                TreeScope_Element,
                None,
                handler.as_interface::<IUIAutomationStructureChangedEventHandler>(),
            )
            .ok()
            .unwrap();
        scroll.SetScrollPercent(-1.0, 50.0).ok().unwrap();
        fixture.log.wait(&Observed::Property(
            "rows".into(),
            UIA_ScrollVerticalScrollPercentPropertyId,
            "50".into(),
        ));
        changes.wait(&Observed::Structure(
            StructureChangeType_ChildrenInvalidated,
        ));
        assert_eq!(
            int_property(&row("Row 14"), UIA_PositionInSetPropertyId),
            "15"
        );
        // The selected row is not built, so it is not part of the selection a client sees.
        assert!(selection(&rows_selection).is_empty());

        // Row 17 is partly visible; showing it moves the list until its bottom is in view.
        let reveal: IUIAutomationScrollItemPattern = row("Row 17")
            .GetCurrentPatternAs(UIA_ScrollItemPatternId)
            .unwrap();
        reveal.ScrollIntoView().ok().unwrap();
        fixture
            .log
            .wait_for("rows scrolled to 260 of 500 pixels", |event| {
                matches!(event, Observed::Property(id, property, value)
                    if id == "rows"
                        && *property == UIA_ScrollVerticalScrollPercentPropertyId
                        // Offsets are single precision.
                        && (value.parse::<f64>().unwrap() - 52.0).abs() < 1e-4)
            });

        let tabs = fixture.find("tabs");
        assert_eq!(tabs.CurrentControlType().unwrap(), UIA_TabControlTypeId);
        let tabs_selection: IUIAutomationSelectionPattern =
            tabs.GetCurrentPatternAs(UIA_SelectionPatternId).unwrap();
        assert!(
            tabs_selection
                .CurrentIsSelectionRequired()
                .unwrap()
                .as_bool()
        );
        assert_eq!(selection(&tabs_selection), ["One"]);
        let two: IUIAutomationSelectionItemPattern = row("Two")
            .GetCurrentPatternAs(UIA_SelectionItemPatternId)
            .unwrap();
        two.Select().ok().unwrap();
        fixture.log.wait(&Observed::Event(
            "Two".into(),
            UIA_SelectionItem_ElementSelectedEventId,
        ));
        assert_eq!(selection(&tabs_selection), ["Two"]);
    }
    fixture.close();
}

fn names(elements: &IUIAutomationElementArray) -> Vec<String> {
    unsafe {
        (0..elements.Length().unwrap())
            .map(|index| {
                let element = elements.GetElement(index).unwrap();
                String::from_utf16_lossy(&element.CurrentName().unwrap())
            })
            .collect()
    }
}

#[test]
fn tables_find_cells_by_row_and_column_under_their_headers() {
    let fixture = Fixture::start();
    let state =
        |name: &str| Observed::Property("table-state".into(), UIA_NamePropertyId, name.into());
    unsafe {
        let table = fixture.find("table");
        assert_eq!(
            table.CurrentControlType().unwrap(),
            UIA_DataGridControlTypeId
        );
        let grid: IUIAutomationGridPattern = table.GetCurrentPatternAs(UIA_GridPatternId).unwrap();
        assert_eq!(grid.CurrentRowCount().unwrap(), 30);
        assert_eq!(grid.CurrentColumnCount().unwrap(), 2);
        let pattern: IUIAutomationTablePattern =
            table.GetCurrentPatternAs(UIA_TablePatternId).unwrap();
        assert_eq!(
            pattern.CurrentRowOrColumnMajor().unwrap(),
            RowOrColumnMajor_RowMajor
        );
        let headers = pattern.GetCurrentColumnHeaders().unwrap();
        assert_eq!(names(&headers), ["Name", "Id"]);
        assert!(names(&pattern.GetCurrentRowHeaders().unwrap()).is_empty());

        // A cell knows its place and its column's header.
        let cell = grid.GetItem(2, 1).unwrap();
        assert_eq!(String::from_utf16_lossy(&cell.CurrentName().unwrap()), "2");
        assert_eq!(
            cell.CurrentControlType().unwrap(),
            UIA_DataItemControlTypeId
        );
        let item: IUIAutomationGridItemPattern =
            cell.GetCurrentPatternAs(UIA_GridItemPatternId).unwrap();
        assert_eq!(item.CurrentRow().unwrap(), 2);
        assert_eq!(item.CurrentColumn().unwrap(), 1);
        let container = item.CurrentContainingGrid().unwrap();
        assert_eq!(
            String::from_utf16_lossy(&container.CurrentAutomationId().unwrap()),
            "table"
        );
        let item: IUIAutomationTableItemPattern =
            cell.GetCurrentPatternAs(UIA_TableItemPatternId).unwrap();
        let header = item.GetCurrentColumnHeaderItems().unwrap();
        assert_eq!(names(&header), ["Id"]);
        let header = header.GetElement(0).unwrap();
        assert_eq!(
            header.CurrentControlType().unwrap(),
            UIA_HeaderItemControlTypeId
        );

        // Headers resize in DIPs from physical pixels, but do not move.
        let transform: IUIAutomationTransformPattern =
            header.GetCurrentPatternAs(UIA_TransformPatternId).unwrap();
        assert!(transform.CurrentCanResize().unwrap().as_bool());
        assert!(!transform.CurrentCanMove().unwrap().as_bool());
        assert!(transform.Move(0.0, 0.0).is_err());
        assert_eq!(
            transform.Resize(-1.0, 0.0).ok().unwrap_err().code(),
            E_INVALIDARG
        );
        let scale = GetDpiForWindow(fixture.hwnd()) as f64 / 96.0;
        transform.Resize(80.0 * scale, 0.0).ok().unwrap();
        fixture.log.wait(&Observed::Property(
            "table-width".into(),
            UIA_NamePropertyId,
            "Id width Some(Fixed(80.0))".into(),
        ));

        // Only built rows have cells; asking outside the grid is an error of the caller.
        assert_eq!(
            grid.GetItem(29, 0).unwrap_err().code(),
            UIA_E_ELEMENTNOTAVAILABLE
        );
        assert_eq!(grid.GetItem(0, 2).unwrap_err().code(), E_INVALIDARG);

        // The header row comes first, then the rows, which open when invoked.
        let children = table
            .FindAll(
                TreeScope_Children,
                &fixture.client.CreateTrueCondition().unwrap(),
            )
            .unwrap();
        let first = children.GetElement(0).unwrap();
        assert_eq!(first.CurrentControlType().unwrap(), UIA_HeaderControlTypeId);
        let row = children.GetElement(2).unwrap();
        assert_eq!(row.CurrentControlType().unwrap(), UIA_DataItemControlTypeId);
        assert_eq!(int_property(&row, UIA_PositionInSetPropertyId), "2");
        invoke_element(&row);
        fixture
            .log
            .wait(&state("Sorted None, opened Some(1), collapsed false"));

        // Tree rows report their level; a row with children expands and collapses.
        let parent = children.GetElement(1).unwrap();
        assert_eq!(int_property(&parent, UIA_LevelPropertyId), "1");
        assert_eq!(int_property(&row, UIA_LevelPropertyId), "2");
        assert!(
            row.GetCurrentPatternAs::<IUIAutomationExpandCollapsePattern>(
                UIA_ExpandCollapsePatternId
            )
            .is_err()
        );
        let third = children.GetElement(4).unwrap();
        assert_eq!(first_cell(&fixture, &third), "Item 3");
        assert_eq!(int_property(&third, UIA_PositionInSetPropertyId), "4");
        let expand: IUIAutomationExpandCollapsePattern = parent
            .GetCurrentPatternAs(UIA_ExpandCollapsePatternId)
            .unwrap();
        assert_eq!(
            expand.CurrentExpandCollapseState().unwrap(),
            ExpandCollapseState_Expanded
        );
        expand.Collapse().unwrap();
        fixture
            .log
            .wait(&state("Sorted None, opened Some(1), collapsed true"));
        assert_eq!(grid.CurrentRowCount().unwrap(), 28);
        assert_eq!(
            expand.CurrentExpandCollapseState().unwrap(),
            ExpandCollapseState_Collapsed
        );
        // Elements follow their rows' keys: a hidden child is gone, and a row that moved up is
        // the same element at its new position.
        assert_eq!(
            row.CurrentName().unwrap_err().code(),
            UIA_E_ELEMENTNOTAVAILABLE
        );
        assert_eq!(first_cell(&fixture, &third), "Item 3");
        assert_eq!(int_property(&third, UIA_PositionInSetPropertyId), "2");

        // Sorting reverses the rows, so the parent moves out of the built rows and its element
        // does not become the row now in its place.
        invoke_element(&header);
        fixture
            .log
            .wait(&state("Sorted Some(1), opened Some(1), collapsed true"));
        assert_eq!(
            names(&pattern.GetCurrentColumnHeaders().unwrap()),
            ["Name", "Id, sorted descending"]
        );
        assert_eq!(
            parent.CurrentName().unwrap_err().code(),
            UIA_E_ELEMENTNOTAVAILABLE
        );
        assert_eq!(
            String::from_utf16_lossy(&grid.GetItem(0, 0).unwrap().CurrentName().unwrap()),
            "Item 29"
        );
    }
    fixture.close();
}

/// The name of a row's first cell.
unsafe fn first_cell(fixture: &Fixture, row: &IUIAutomationElement) -> String {
    unsafe {
        let cell = row
            .FindFirst(
                TreeScope_Children,
                &fixture.client.CreateTrueCondition().unwrap(),
            )
            .unwrap();
        String::from_utf16_lossy(&cell.CurrentName().unwrap())
    }
}

#[test]
fn scroll_views_scroll_and_reveal_disabled_elements() {
    let fixture = Fixture::start();
    unsafe {
        let view = fixture.find("notes-view");
        assert_eq!(view.CurrentControlType().unwrap(), UIA_PaneControlTypeId);
        let scroll: IUIAutomationScrollPattern =
            view.GetCurrentPatternAs(UIA_ScrollPatternId).unwrap();
        assert!(scroll.CurrentVerticallyScrollable().unwrap().as_bool());
        assert_eq!(scroll.CurrentVerticalScrollPercent().unwrap(), 0.0);
        scroll
            .Scroll(ScrollAmount_NoAmount, ScrollAmount_LargeIncrement)
            .ok()
            .unwrap();
        fixture.log.wait_for("a scroll of notes-view", |event| {
            matches!(event, Observed::Property(id, property, _)
                if id == "notes-view" && *property == UIA_ScrollVerticalScrollPercentPropertyId)
        });
        assert!(scroll.CurrentVerticalScrollPercent().unwrap() > 0.0);

        // Showing an element only changes what is seen, so disabled elements accept it.
        let disabled: IUIAutomationScrollItemPattern = fixture
            .find("disabled")
            .GetCurrentPatternAs(UIA_ScrollItemPatternId)
            .unwrap();
        disabled.ScrollIntoView().ok().unwrap();
    }
    fixture.close();
}
