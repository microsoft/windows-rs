# windows-ui core working plan

**Goal:** Make one part of `windows-ui` cheaper or replaceable without teaching its callers
how it works. Keep the public programming model, samples, native host, editing and accessibility
working throughout. Count the rules the app and library must maintain together.

Work inside `windows-ui`. Use the `ui-next` branch for counterexamples and tests, not as a
second implementation to complete. Keep lasting decisions in [design.md](design.md). Remove
this plan when the architectural questions are settled.

## First: what survives list eviction?

Layout supplies the viewport. `ListState::realize_rows` decides which rows survive.
The question is which parts of a row need to live longer than its geometry.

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

The visible builder calls cannot distinguish a move beyond the viewport from deletion.
`List::find` lets Workbench reuse its project lookup without maintaining another index.
Selection and status share one scan. A focused Sync button can require a separate scan on
declaration, not on scroll. Reversing 32 projects keeps Sync on `windows` with `windows-core`
selected. The 399-seed model kept focus through 40 steps per seed with at most 18 builds
per step, including the new declaration. This bounds builder calls, not lookup time.

Removing visible button 4 focuses 5 as in WinUI 2.6.4 ListView, with or without lookup.
Tab continues to 6. Test visibility before the scroll offset clamps: shrinking the list
can bring an offscreen index back into view. Without lookup a move beyond the built rows
still looks like removal. Keep scroll anchoring separate.

1. Check `TextSession` ownership. Rows declaring a session still yield to visible claimants.
   Check a session introduced by a new declaration and an editor sharing a row with a popup.
   Do not change ownership to make the kept-row tests pass.
2. Check live UIA focus and offscreen state against the headless snapshot. Compare a press,
   scroll away and back, then release against WinUI before deciding whether to cancel it.
   WinUI keeps the popup in place when its anchor moves. Moving row 4 below the viewport
   here puts the popup against the window bottom. Check scrolling and multiple anchors.
3. Measure editable-list scroll and declaration costs. Checking which visible row held focus
   can walk its siblings' subtrees on a new declaration even without a lookup.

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
