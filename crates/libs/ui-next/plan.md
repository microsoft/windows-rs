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

## Paused for design review before editing

1. List position and logical focus. Inserting above a scrolled list moves the first visible
   item. At offset zero new items should appear, but pushing focus out of view loses it even
   when the item returns. Decide how to locate keys without building offscreen rows, what a
   sort should preserve and how to distinguish eviction from deletion. Test partial rows,
   removal and key reuse. Never revive a retired press or submitted hit.
2. Popup anchor retirement. A popup disappears when its anchor leaves the list and reopens
   on return if the model still requests it. Decide who owns dismissal without keeping old
   callback captures across model updates or closing a replacement.

Agreement with `windows-ui` is not proof. Check wheel chaining at a list boundary, page scrolling
after reflow and Tab in a popup without stops against Windows before extending those policies.

## Later: editor ownership

Move an editor between a panel, list, popup and second window. Keep caret, selection and undo
with the session without electing a holder. Decide simultaneous editing separately.

Keep the measurement experiment bounded to labels at a known width. Rebuilt subtrees still
measure every realized label. Do not infer general sizing or popup parity from reflow:
in `root_popup_content_stays_in_the_client`, `windows-ui` fills the window with the anchor
and places the first action below it.

Defer more controls and Pulse. After each experiment, decide what can move back into `windows-ui`
independently. Keep open questions here, lasting contracts in the README and regressions in tests.
Remove this plan when the replacement decisions are made.
