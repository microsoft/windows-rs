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
- [x] Compare nested resize, wheel fallback, focus and clicks with an independent model.
- [x] Use one list mechanism. Test realization without the driver or layout engine, including
  capture release, identity, builder calls and layout invalidation.
- [x] Put a controlled popup over a list. Use one layer order for painting, hit testing and
  focus. Cover nesting, failed submissions, dismissal and anchor replacement.
- [ ] **Next: measure a wrapped label in a panel** without giving layout a renderer or application
  state. Check reflow inside a popup as well as on the page.
- [ ] Move an editor between a panel, list, popup and second window. Test session-owned caret,
  selection and undo without a holder election. Decide simultaneous editor behavior separately.

Stop if a rule depends on where content lives or requires peers to know each other's internals.
Defer more controls and a Pulse port. Use these experiments to decide what can move back into
`windows-ui` one subsystem at a time.

Popup limits: one open child per layer, full client width, button anchors. The shared column
case agrees with `windows-ui`. In `root_popup_content_stays_in_the_client`, `windows-ui` fills
the window with the anchor and places the first action below it. Keep that distinction explicit
when deciding how measured content fits.

Keep this plan temporary. Update the open work as evidence changes, keep regressions in tests,
and move lasting decisions into the relevant contracts before removing this file.
