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

The scroll experiment in `tests/behavior/list.rs` keeps one extra row per list for a focused
button. A key alone cannot route Enter through the button's ancestors. Retaining the row uses
the existing keyboard path, but keeps the whole subtree and adds a box per list. A partial
scroll builds three entering rows, not five. The row is absent from hit testing and the
accessibility snapshot. A captured pointer press ends even if the button returns before release.
Rows with open popups or shared session declarations and focused editors are outside this case.

1. Check the cost and scope of retaining the subtree. Test submitted hits before the next
   frame and compare offscreen accessibility with Windows. Do not infer UIA behavior from Tab.
2. A new declaration ends the pin. The prepend case is still broken: the builder supplies
   keys only for rows it builds. How can the list distinguish movement from deletion and reuse
   without building hidden rows? Keep scroll anchoring separate.
3. Decide the controlled popup contract separately. Stop if consumers need their own eviction
   flags or the app must repair focus.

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
