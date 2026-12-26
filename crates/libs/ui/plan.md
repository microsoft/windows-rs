# windows-ui core working plan

**Goal:** Make one part of `windows-ui` cheaper or replaceable without teaching its callers
how it works. Keep the public programming model, samples, native host, editing and accessibility
working throughout. Count the rules the app and library must maintain together.

Work inside `windows-ui`. Use the `ui-next` branch for counterexamples and tests, not as a
second implementation to complete. Keep lasting decisions in [design.md](design.md). Remove
this plan when the architectural questions are settled.

## Ownership experiments

After the focus and session changes land, try lists alone. Build rows for the last known
scroll position before placement. Request another build only if placement needs different
rows. Stop for a measurable scroll regression or if common frames need more than one extra
pass. Record a failed experiment in `design.md` and keep the current design.

If lists pass, agree on how public `Layout` builders get their size before moving `responsive`.
Keep the result only if total source shrinks and it removes `current`, `current_children`,
the component and ids in `Realize` and the distinction between rebuilds and answers to edits.

Release measurements at 144 DPI, ranges of three run medians. The headless 100,000-row
workload includes harness invariant checks only in the sessions column. The 10,000-row
`ui-compare` table uses ten wheel inputs per run and DWM presentation, not physical display.

| Workload | 71f3f6372f | List changes | Sessions |
| --- | --- | --- | --- |
| Scroll list | 735-817 us | 707-757 us | 730-813 us |
| Scroll editable list | 1081-1303 us | 1058-1107 us | 1054-1161 us |
| Table wheel response | 14.9-20.6 ms | 9.9-19.4 ms | 14.9-17.9 ms |

## Boundaries to test next

| Owner | Change that should stay local |
| --- | --- |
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
