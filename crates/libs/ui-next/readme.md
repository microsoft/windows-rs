# windows-ui-next

An unpublished experiment in replacing parts of `windows-ui` independently. The core has no
dependencies. The Windows host is a consumer of the same driver as the headless tests.

```sh
cargo run -p windows-ui-next --example tasks
cargo test -p windows-ui-next --all-targets
```

In Day list, type a task and press Enter. Select a task to complete it. Hide completed tasks,
then finish another one. Tab and Shift+Tab follow the new order. The wheel scrolls without moving
focus. Data is in memory.

## Replacement contracts

Replace one implementation without changing its callers, peers or fixtures. Tree, layout, input,
focus and pointer each compile in isolation. `src/shape.rs` is data shared across the boundaries:
`Kind` for matching and `Span` for arrangement. Both streams include container boundaries.

`component.rs` describes what the app declares. `realize.rs` owns the entries and their tree.
One entry holds a declaration, its position and any viewport state. A view replaces the root;
a change in visible items or content width replaces a builder's children. Both use the same
parent-first tree walk. Scrolling within the same item range only changes layout.
Input reads identity and eligibility from one snapshot. Layout receives spans without callbacks
or component state.

| Fixture in `tests/` | Rule |
| --- | --- |
| `tree.rs` | Replace one sibling scope. Preserve other scopes and never revive an ID. |
| `layout.rs` | Reserve fixed panel bounds. Only submission changes the hit map. |
| `input.rs` | Resolve a submitted ID against current eligibility and return an effect. |
| `focus.rs` | Wrap once in either direction and skip ineligible rows. |
| `pointer.rs` | Only release over the same surviving button activates it. |
| `compat.rs` | Rebuild responsive content on width change without calling the root view. |
| `viewport.rs` | Match the list before building its rows. Route the wheel by submitted ID. |
| `interaction.rs` | Settle each input before the next. Retain old hits on failed submission. |
| `shared.rs` | Compare callback delivery and nested scrolling with `windows-ui`. |
| `snapshot.rs` | Resolve current values on release without confusing a reused PID with an instance. |

`Component::view` returns one `Element`. Use `cx.callback` to map an input to a message without
requiring `Clone`. A callback targets its component's queue, not the lifetime of a particular row.
`field` proposes an append or deletion. The model accepts, transforms or rejects the edit.

Keys are local to siblings. An unkeyed child's position includes keyed siblings. Duplicate keys
panic, including across roles. Changing a container's kind retires its whole subtree. A resize
follows a previously visible focus by ID after layout, not by its previous position.

`cx.responsive` takes the available column width and a fixed height in client pixels. Content is
clipped to that height. Fully clipped rows in a fixed panel are not focusable. Minimize retains
the last usable layout size. The driver publishes only visible bounds
and IDs on `Ok(true)`, not actions. Submission does not establish physical display.

`cx.list(count, row_height, build).height(Length::Fixed(height))` builds the rows intersecting
the list's own viewport. Unkeyed rows use their absolute indices. Use explicit keys for rows that
move. Rows leaving the viewport retire, even if they return before the next submission. Independent
scroll offsets follow surviving lists. Pointer hits and drawing use the same vertical clips.
Keyboard reveal moves enclosing viewports from the inside out.

`Inbox::post` captures submitted hits before queueing. A batch excludes reentrant input posts.
The driver drains up to 64 component messages before input and after each activation, edit or
external update. `Inbox::is_empty` includes pending component messages.

Adjacent resizes can merge unless they cross the usable content threshold. Same-direction wheel
events can merge on the same submitted path. At delivery the innermost list that can move takes
the delta, falling back to the page. Neither event can merge into a batch in progress.
The inbox rejects posts after teardown or when its
256 slots fill. Day list reports an interruption, drains the admitted prefix, cancels the press,
resets partial input and reads the client size again. Rejected input is lost.

## Scope

`buttons` repeats sibling buttons from an ordered key vector. It is not a virtual list. In a view
without builders, value changes with the same order skip identity and layout work. Scrolling scans
declaration entries, but matches only the affected subtree. A change in row count reindexes later
rows. A geometry change still arranges all spans. `src/tests.rs` counts matches and spans, not
total work.

Tab visits realized controls only. The slice does not retain an evicted editor or skip building a
list just because an ancestor clips it. There is one window and no overlapping layers, content
measurement, session transfer, selection, undo or IME. The sample does not establish redraw during
a modal resize drag. These are not stable APIs.
