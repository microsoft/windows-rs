# windows-ui core working plan

**Goal:** Make one part of `windows-ui` cheaper or replaceable without teaching its callers
how it works. Keep the public programming model, samples, native host, editing and accessibility
working throughout. Count the rules the app and library must maintain together.

Work inside `windows-ui`. Use the `ui-next` branch for counterexamples and tests, not as a
second implementation to complete. Keep lasting decisions in [design.md](design.md). Remove
this plan when the architectural questions are settled.

## First: what survives list eviction?

Layout requests a range from `ListState::realize_rows`. Reconciliation decides which rows
survive. The question is which parts of a row need to live longer than its geometry.

Reproduced on `cdb96e7fe2` with `Harness`, a 300 x 200 filling list of 40 DIP rows keyed 1..30,
each a button with a controlled popup:

| Action | Observed |
| --- | --- |
| Focus 2, wheel -8 notches, then +20 | No focus when 2 returns |
| Focus 4, prepend 100..109, then remove them | No focus when 4 returns |
| Open 4, prepend 100..109 | Popup disappears, model still says open |

WinUI 2.6.4 `ListView` at 150% scale, with a button per item and another after the list:
the same button kept keyboard focus at offset 640 and back at 0. Tab while away moved focus
to the following button. Neither Tab nor explicit focus there was undone on return. Prepending
ten items moved button 4 from y=120 to 520 without scrolling or changing focus. Removing them
returned it to y=120. These observations do not establish popup or deletion behavior.

`ListState` supplies the indices of built rows in order. Focus and open popups can keep rows
outside the viewport. A declaration checks the old index and reconciles matching keys, including
the new handlers. In `tests/behavior/list.rs` a three-row scroll builds three rows and the
return builds two. Updating the five-row viewport with focus away builds six. Typing brings
the editor back. `src/tests/list.rs` checks clicks on either side of submission.

1. The prepend case is still broken. In `Feed`, focus 4,
   prepend 100..109 and either keep 4 or replace it with 99. Both declarations give the list
   count 40 and five builder calls for keys 100..104. Restore the original 30 rows. Neither
   case has focus. Remembering key 4 would restore both, including the replacement. The builder
   alone cannot distinguish the cases. Use Workbench as the next test: its rows have Sync
   buttons and it already scans projects by id for selection. Check whether one lookup can
   serve both without adding another scan or keeping an index in the app. A lookup alone
   does not refresh a hidden button's enabled state or callback. Keep scroll anchoring separate.
2. Check live UIA focus and offscreen state against the headless snapshot. Compare a press,
   scroll away and back, then release against WinUI before deciding whether to cancel it.
   Check popup position during scrolling, multiple anchors and deletion separately. A popup
   fitting inside the window after resize does not prove it stays in place.
3. Rows declaring `TextSession` still yield to visible claimants. Check a session introduced
   by a new declaration and an editor sharing a row with a popup. Do not change ownership to
   make the kept-row tests pass. Measure editable-list scroll cost before judging speed.

## Boundaries to test next

| Owner | Change that should stay local |
| --- | --- |
| Focus and layers | Change restoration without separate page and popup repair paths. |
| Geometry | Change arrangement without changing hit testing, painting or accessibility. |
| Editing | Move a session between windows or containers without editor code walking the tree. |

These are ownership tests, not proposed modules. Keep prepared and submitted state distinct.
The driver owns sequencing.
Do not introduce a second tree, copy every frame or add an abstraction just to hide a dependency.

## Gate for each change

- Name the failure or cost, the owner and the dependency or special case to remove. Prove the
  regression catches a broken implementation. A failed experiment is not a case for a rewrite.
- Run the [review checks](design.md#how-to-judge-a-change) on each independently reviewable
  change, including unchanged samples and applicable release `ui-compare` workloads. Count work
  as well as elapsed time. Exercise native behavior separately from headless tests.
- Record what got simpler and what still costs more. If the rule only moved, reconsider it.
