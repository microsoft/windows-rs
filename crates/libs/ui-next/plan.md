# windows-ui-next working plan

Prove a simpler implementation alongside `windows-ui` before replacing anything. Keep the
component and callback model familiar. Judge simplicity by what the app and library together
must know and maintain, not by line count or the number of controls ported.

## Design rules

- Give each rule one owner. A subsystem should be replaceable without changing its callers,
  peers or behavioral fixtures. Keep the [replacement contracts](readme.md#replacement-contracts)
  executable so work can proceed in parallel.
- The app owns model values. Realization owns declarations and identity. Layout computes geometry
  without calling the app. Input resolves submitted hits against current targets. The driver
  sequences these operations without implementing their policies.
- Follow observed Windows behavior. For implementation choices, prefer the fewest concepts.
  Require a failing example or measured cost before adding machinery.

## Implementation

- [x] Exercise the same driver through Day list on Windows and a headless harness.
- [x] Cover keyed identity, callback lifetime, focus, pointer routing and failed submission.
- [x] Build responsive content and nested virtual lists. Match only the changed subtree and
  skip rebuilding when scrolling leaves the visible item range unchanged.
- [x] Stress a scrolled process list through updates, reorder and PID reuse. Work follows visible
  rows. Keep flat indexing for now: changing row count reindexes later realized rows.
- [x] Drain bounded callback chains and report pending work to the host. Route wheel input by
  submitted ancestry and current limits. Clip oversized panel content.
- [x] Run the same callback and nested wheel cases against both libraries.
- [ ] **Next: cover missed mutations and nested model churn.** Check the model against wheel
  fallback. Investigate differences between libraries rather than copying bugs.
- [ ] Retire `buttons` in favor of one list mechanism. Isolate realization behind a tested
  contract for declarations, identity, builder calls and layout invalidation.
- [ ] Put one popup over a list. Use one layer order for painting, hit testing and focus.
- [ ] Measure a wrapped label in a panel without giving layout a renderer or application state.
- [ ] Move an editor between a panel, list, popup and second window. Test session-owned caret,
  selection and undo without a holder election. Decide simultaneous editor behavior separately.

Stop if a rule depends on where content lives or requires peers to know each other's internals.
Defer more controls and a Pulse port. Use these experiments to decide what can move back into
`windows-ui` one subsystem at a time.

Keep this plan temporary. Update the open work as evidence changes, keep regressions in tests,
and move lasting decisions into the relevant contracts before removing this file.
