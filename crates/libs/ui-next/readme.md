# windows-ui-next

An unpublished experiment in replacing parts of `windows-ui` independently. The core has no
dependencies. The Windows host is a consumer of the same driver as the headless tests.

```sh
cargo run -p windows-ui-next --example tasks
cargo test -p windows-ui-next --all-targets
```

In Day list, type a task and press Enter. Select a task to complete it. Hide completed tasks,
then finish another one. Tab and Shift+Tab follow the new order. The wheel scrolls without moving
focus. Select Clear completed to open a confirmation popup. Escape cancels it. Data is in memory.

## Replacement contracts

Replace one implementation without changing its callers, peers or fixtures. Tree, layout, input,
focus and pointer each compile in isolation. Realization builds without the driver, host, input
or layout engine. `src/shape.rs` is data shared across the boundaries:
`Kind` for matching and `Span` for arrangement. Both streams include container boundaries.

`component.rs` describes what the app declares. `realize.rs` owns the entries and their tree.
One entry holds a declaration, its position and any viewport state. A view replaces the root;
a change in visible items or assigned size replaces a builder's children. Both use the same
parent-first tree walk. Release drops application captures before model updates but preserves
identity and geometry. The result of an update says whether layout spans changed, not whether
builders ran. Input reads identity and eligibility from one snapshot. Layout receives row heights,
not control roles, text, callbacks or component state.

`layers.rs` keeps the page and its open popups in paint order. Each layer runs the same
realization, layout and input code. Only the top layer publishes hits and receives input.
Changing the top layer invalidates submitted pointer and wheel targets, even when the same
anchor reopens before another frame is submitted.

| Fixture in `tests/` | Rule |
| --- | --- |
| `tree.rs` | Replace one sibling scope. Preserve other scopes and never revive an ID. |
| `realize.rs` | Replace values and callbacks independently of identity and layout. |
| `layout.rs` | Reserve fixed panel bounds. Only submission changes the hit map. |
| `layout_seam.rs` | Measure siblings before building a filling list. Route hits by pane. |
| `input.rs` | Resolve a submitted ID against current eligibility and return an effect. |
| `focus.rs` | Wrap once in either direction and skip ineligible rows. |
| `pointer.rs` | Only release over the same surviving button activates it. |
| `compat.rs` | Rebuild responsive content on width change without calling the root view. |
| `viewport.rs` | Match the list before building its rows. Route the wheel by submitted ID. |
| `pins.rs` | Keep focus and popup anchors across eviction, but expire submitted hits. |
| `popup_wheel.rs` | Scrolling past focus has the same effect on the page and in a popup. |
| `nesting.rs` | Resize nested siblings, reveal focus and preserve wheel direction changes. |
| `nested_model.rs` | Compare geometry, focus and clicks with a model across skipped submissions. |
| `interaction.rs` | Settle each input before the next. Retain old hits on failed submission. |
| `popup.rs` | Keep focus, presses, wheel input and dismissal in the active layer. |
| `shared.rs` | Compare callback delivery, nested scrolling and popups with `windows-ui`. |
| `snapshot.rs` | Resolve current values on release without confusing a reused PID with an instance. |

`Component::view` returns one `Element`. Use `cx.callback` to map an input to a message without
requiring `Clone`. A callback targets its component's queue, not the lifetime of a particular row.
`field` proposes an append or deletion. The model accepts, transforms or rejects the edit.

`Driver::new` gives labels a fixed height of 28 pixels. `Driver::with_label_height` takes a
function of text and available width. Day list uses the same DirectWrite format for measurement
and drawing. A label can move later rows but cannot grow a fixed panel or list item. A matched
label reuses its height when text and width match, even when its siblings change.

Keys are local to siblings. An unkeyed child's position includes keyed siblings. Duplicate keys
panic, including across roles. Changing a container's kind retires its whole subtree. Resize
follows visible focus by ID. A page reflow reveals previously visible focus without undoing a
wheel scroll. List position follows the viewport rules below, independently of focus.

Lists and responsive panels take `Length::Fixed(pixels)` or `Length::Fill`. One child can
take the height left after measuring its siblings and spacing. `split(width, left, right)`
takes that space and gives the left pane a fixed width and the right pane the remaining width.
Nested columns share the same vertical flow. Each pane, panel and list item starts its own.

`cx.responsive` receives its assigned width and height in client pixels. Content is
clipped to that height without resizing the rows. Fully clipped panel rows are not focusable.
Minimize retains the last usable size. The driver publishes visible bounds and IDs on `Ok(true)`,
not actions. Submission does not establish physical display.

`cx.list(count, row_height, build).height(Length::Fixed(height))` builds visible items plus
items containing focus or an open popup anchor. Offscreen items occupy no layout space. Their
presses and submitted hits expire even if they return before the next submission. Enter can
activate and reveal a retained button. Tab visits the items in the viewport. A nested list in
an offscreen item builds only the items needed for focus or an open popup anchor.

Unkeyed items use absolute indices. For moving items, give each item an explicit key and call
`.find(|app, key| app.position(key))` before `.height(...)`. Return the current index or `None`
for a deleted key. A scrolled list follows the first visible key and partial offset; at the top,
new items appear first. Without lookup, the offset stays put and an offscreen key can only be
found at its previous index. Change the list's own key to reset it.

`popup(button("Open"), content).open(open, cx.callback(Message::Open))` asks the app to
change visibility. Escape and an outside press request dismissal without activating the page.
Moving an anchor offscreen keeps the popup open. When deleting the anchor, clear the model's
open state in the same update. Removing a declaration does not call its old callback.
Opening preserves the parent's focus, falling back to the anchor if nothing had focus. Clearing
focus inside a popup survives a refresh. Tab in a popup without tab stops requests dismissal
and continues only if the same parent becomes active. Use `Driver::paint` to draw backgrounds and
rows in order. `Driver::rows` includes covered rows and omits backgrounds.

`Inbox::post` captures submitted hits before queueing. A batch excludes reentrant input posts.
The driver drains up to 64 component messages before input and after each activation, edit or
external update. External updates join the same queue behind pending callbacks and can still be
pending on return. `Inbox::is_empty` includes pending component messages.

Adjacent resizes can merge unless they cross the usable content threshold. Same-direction wheel
events can merge on the same submitted path. At delivery the innermost list that can move takes
the delta, falling back to the active layer. Neither event can merge into a batch in progress.
The inbox rejects posts after teardown or when its 256 slots fill. Day list reports an
interruption, drains the admitted prefix, cancels the press, resets partial input and reads the
client size again. Rejected input is lost.

## Scope

Use `cx.list` for large collections. Ordinary columns realize every child. Without builders,
value changes with the same order skip identity and layout work. A model update rebuilds visible
list items. Scrolling scans declarations but matches only the affected subtree, and moving within
the same item range skips builders. A row count change reindexes later rows. A geometry change
still arranges all spans. `src/tests.rs` counts tree matches, position writes, spans and allocation
requests, not elapsed time.

The slice does not skip building a list just because an ancestor clips it. Popups are full-width,
controlled by the app and anchored to buttons. They can nest, but only one anchor per layer may
be open. There is one window and no
automatic panel sizing, session transfer, selection, undo or IME. The sample does not establish
redraw during a modal resize drag. These are not stable APIs.
