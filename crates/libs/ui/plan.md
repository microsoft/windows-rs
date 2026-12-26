# windows-ui core working plan

**Goal:** Make one part of `windows-ui` cheaper or replaceable without teaching its callers
how it works. Keep the public programming model, samples, native host, editing and accessibility
working throughout. Count the rules the app and library must maintain together.

Work inside `windows-ui`. Use the `ui-next` branch for counterexamples and tests, not as a
second implementation to complete. Keep lasting decisions in [design.md](design.md). Remove
this plan when the architectural questions are settled.

## First: what survives list eviction?

`arrange_list` chooses visible indices, builds and reconciles rows, and searches their subtrees
for text fields to decide whether reuse is safe. Separate the viewport calculation from the
decision about which identities survive. Do not assume a live identity needs a live subtree.

Reproduced on `cdb96e7fe2` with `Harness`, a 300 x 200 filling list of 40 DIP rows keyed 1..30,
each a button with a controlled popup:

| Action | Observed |
| --- | --- |
| Focus 2, wheel -8 notches, then +20 | No focus when 2 returns |
| Focus 4, prepend 100..109, then remove them | No focus when 4 returns |
| Open 4, prepend 100..109 | Popup disappears, model still says open |

1. Observe WinUI focus during eviction and after return. Check Tab and explicit focus changes
   while away. Decide the controlled popup contract separately. Capture the agreed behavior
   in `tests/behavior` before changing the core.
2. Distinguish eviction, deletion and key reuse. Check stale presses and submitted hits,
   offscreen accessibility, and the first visible claimant of a shared editing session.
   Keep scroll anchoring separate: moving the viewport can hide a focus failure.
3. Bound builder calls and retained state as the list grows. Preserve overlapping row reuse.
   Stop if consumers need their own eviction flags or the app must repair focus.

## Boundaries to test next

| Owner | Change that should stay local |
| --- | --- |
| Reconciliation | Change row reuse without changing layout's knowledge of editor types. |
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
