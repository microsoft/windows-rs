# windows-ui-next working plan

**Goal:** Prove which parts of `windows-ui` we can simplify and replace independently. Keep the
component and callback model familiar. Judge alternatives at the same behavior by how few rules
the app and library together must maintain and how much work they do. This is not a control port.

## How to judge each change

1. State the rule and reproduce its failure or measure its cost. Follow observed Windows behavior.
2. Give the rule one owner. Keep the driver responsible for sequencing, not policy. Stop if the
   rule changes between a page, panel, list and popup or requires peers to know each other's state.
3. Run the same [behavioral fixtures](readme.md#replacement-contracts) across implementations.
   Stress identity, lifetime and skipped submissions. Check work and allocations as the workload
   grows. Name what got simpler and what still costs more before moving on.

## Open questions

The unchanged samples pass on `windows-ui`. None compile here. All three need the host,
spacing and test APIs. `counter` also needs a horizontal row, title styling and scaled input.
`hello` and `converter` need a controlled text field with selection and undo. Do not add
compatibility stubs or compare timings for different behavior.

Day list can draw measured labels without calling Canvas from layout. Its five-entry cache
needs a second text lookup and eviction policy. `windows-ui` paints the line held by the node.
Keep the WARP cost case, not the sample's cache policy, as the requirement for a replacement.

`layout_seam.rs` bounds row builds and label measurements for a wrapped title, two panes and
a footer. The app supplies no viewport arithmetic. The library still walks static declarations
on resize and indexes text on rebuild. A split adds two pane entries and a break in vertical
search order. Judge that cost before generalizing to arbitrary rows or multiple fills.

Offscreen focus and popup anchors retain their item subtrees. Nested lists build only the
retained paths, but ordinary children still build. Decide how Tab should leave an offscreen
item and where to place an offscreen anchor's popup. Deletion is distinct from eviction:
the model must clear a deleted anchor.
The external `open.rs` case changes keys 100..149 to 50..99 but keeps 101 open. Its expectation
of a dismissal callback conflicts with that ownership rule. Keep this distinction under review.

Agreement with `windows-ui` is not proof. Check wheel chaining at a list boundary, page scrolling
after reflow, sorting and Tab in a popup without stops against Windows before extending policy.

## Next, one experiment at a time

1. Check whether `windows-ui` can supply text and host behavior without duplicating its state.
   Use `counter` to separate layout and host costs from editing. Retry the unchanged samples
   before claiming a simpler implementation.
2. Move an editor across containers and windows. Keep selection and undo in the session.
   Test native hosting and accessibility separately.

Keep measurement bounded to labels at a known width. Do not infer popup parity from reflow:
in `root_popup_content_stays_in_the_client`, `windows-ui` fills the window with the anchor
and places the first action below it.

Defer more controls and Pulse. After each experiment, decide what can move back into `windows-ui`
independently. Keep open questions here, lasting contracts in the README and regressions in tests.
Remove this plan when the replacement decisions are made.
