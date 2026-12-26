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

## Next: editor ownership

Move an editor between a panel, list, popup and second window. Keep caret, selection and undo
with the session without electing a holder. Decide simultaneous editing separately.

Keep the measurement experiment bounded to labels at a known width. Rebuilt subtrees still
measure every realized label. Do not infer general sizing or popup parity from reflow:
in `root_popup_content_stays_in_the_client`, `windows-ui` fills the window with the anchor
and places the first action below it.

Defer more controls and Pulse. After each experiment, decide what can move back into `windows-ui`
independently. Keep open questions here, lasting contracts in the README and regressions in tests.
Remove this plan when the replacement decisions are made.
