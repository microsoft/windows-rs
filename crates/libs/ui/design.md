# windows-ui design and plan

Can a small Rust application grow into a desktop tool like [Pulse](../pulse/readme.md) without
giving up ordinary controls, native Windows behavior or a simple programming model?

`windows-ui` draws its controls with Canvas and windows-text. It is an experiment, not a commitment
to replace Reactor. Keep Reactor maintained. Reconsider this direction if accessible controls or
text editing require the same accumulation of workarounds we set out to avoid.

## Current work

| Question | Where to start |
| --- | --- |
| Can people navigate real apps without sight? | [Assistive technology](#assistive-technology) |
| Does editing work across languages? | [Text input](#text-input) |
| What survives device loss and window changes? | [Recovery and lifetime](#recovery-and-lifetime) |
| Does the first action reach the app? | [First interaction](#first-interaction) |
| Can an app author work from public APIs? | [Building apps](#building-apps) |

Take one independently reviewable change at a time. Follow the [design rules](#design-rules)
and [check the result](#how-to-judge-a-change). Remove completed work, keep regressions in the
owning crate and document feature behavior in rustdoc. Keep a mechanism only if it simplifies
apps, preserves user-visible behavior or has a measured benefit.

Before changing the architecture, check the [workloads](#workloads-and-deferred-features) and
[decisions](#decisions-to-revisit-only-with-evidence). Reopen a decision only when the workload,
observed behavior or cost changes.

## Performance and comparison

### Pulse profile

Separate startup, idle, changed and unchanged samples, pointer movement, scrolling, sorting,
filtering, column and window resizing, and graph animation. Compare List and Tree. Hold the
viewport and DPI fixed and vary the data from 100 to 10,000 to 100,000 items where feasible.
Distinguish costs per item, visible row, changed value, frame and window.

- Attribute allocation requests, bytes requested and bytes retained to their callers. Separate
  Rust from native allocations and the sampler from the UI. Check formatting, conversions,
  closures, temporary vectors, text layouts and per-node storage before adding caches or pools.
- With `--cfg windows_cast_diagnostics`, drain `windows_core::imp::take_cast_counts()` between
  actions in an isolated process. Separate avoidable casts from hints and repeated queries for
  required interfaces. Check object creation and release, including teardown. Cast counts do
  not measure all native queries or reference counting.
- Time release builds separately. Trace input, update, view, reconciliation, layout, drawing,
  submission and desktop presentation. Check what a no-op redraws, including other windows.
  Offscreen tests do not measure presentation. Keep profiling code out of production paths.

Baseline at `6d17321995`. In the headless Pulse demo at 1240 by 800 DIPs and 144 DPI, send
`source::demo` samples 2 and 3 with eight processors. Hold sample 3's data fixed for samples
4 through 6, advancing the sequence and all system and process timestamps by one second per
step. CPU falls to zero at 4. Check that `stopped` stays `None`: replaying the same sequence
tests an error, not a steady refresh.

| Mode and sample | UI-thread Rust requests | Bytes requested | `Interface::cast` calls |
| --- | ---: | ---: | ---: |
| List, 3 | 2,730 | 1,460,300 | 168 |
| List, 6 | 1,760 | 1,340,299 | 0 |
| Tree, 3 | 3,690 | 1,755,579 | 322 |
| Tree, 6 | 1,948 | 1,578,030 | 0 |

Release allocation counts cover `Harness::send`, including processing the snapshot and
publishing accessibility data, not generating the input. Reallocations count the new size,
not the difference. Casts were counted separately. None were flagged as avoidable.

The harness requests accessibility snapshots. On the desktop, distinguish windows that have
received a UI Automation request from those that have not. Requested bytes are not retained
bytes or evidence of a CPU bottleneck.

### Review by subtraction

For layout, identity, invalidation, scene damage, text, input, accessibility, tasks and test
support, name the user action or contract at risk. Remove one mechanism experimentally. Run
the same workload and inspect failures: what would the user, app author or assistive client
lose? Preserve the regression for a real obligation. Otherwise prefer the simpler version.
Check inaccessible commands and misleading values rather than treating every clipped label as
a bug. Recheck fractional scroll offsets before trusting a label diagnostic. Keep inspection
off the frame path. Do not couple drawing, hit testing, focus and scrolling without a repro.

### Compare the same changes

Use WinUI for Windows behavior, GPUI for Rust ownership and rendering, and CushtyUI for
allocation costs and tooling. Distinguish Reactor hosting WinUI from direct WinUI. Consider
Flutter for layout, invalidation and tests. Use SwiftUI and AppKit as design references, not
as cross-machine timing baselines.

In equivalent apps, filter a virtualized table, preserve selection and editing across a sort,
cancel background work, halve the available width, add a context menu and shortcut, and test
each change. Compare concepts, edits, explicit refreshes, synchronized state, workarounds,
test setup and supporting library code. Record missing functionality alongside the results.
Compare startup, CPU, GPU, memory, latency and deployment size on matched workloads. Attribute
binary growth to crates, features, generic instantiations and bindings.

If the same core files keep changing together, examine what they share before moving
responsibilities. Do not turn a diagnostic into a runtime guarantee.

### Keep full declarations

Three interleaved release runs at 144 DPI (bd17af2c35). Times in milliseconds from entry to
`update` through submission of the last window, not input latency or physical display. Totals
show the range of warm medians and include work between phases. Each phase shows the middle
of the three medians. Draw includes `EndDraw`. The 33 ms dashboard is `ui-compare` d900641.

| Change | Total | View + reconciliation | Layout | Draw | Present |
| --- | --- | --- | --- | --- | --- |
| One of 125 labels | 0.49-0.51 | 0.05 | 0.05 | 0.31 | 0.07 |
| All 125 labels | 0.86-0.90 | 0.10 | 0.39 | 0.30 | 0.08 |
| One of 500 labels | 1.02-1.06 | 0.13 | 0.10 | 0.70 | 0.08 |
| Edit one of 60 fields | 1.01-1.03 | 0.05 | 0.07 | 0.62 | 0.07 |
| Streaming dashboard | 1.90-1.93 | 0.63 | 0.46 | 0.68 | 0.08 |
| Pulse demo, once a second | 2.04-2.20 | 0.05 | 0.99 | 0.63 | 0.07 |

Updating one of five children with 25 labels each cost 0.47-0.49 ms. Even changing none of
125 labels cost 0.46 ms. A second, static 125-label window laid out and submitted a full frame
on every warm update. With it, changing one label in the main window cost 0.77-0.85 ms and
Pulse took 2.34-2.55 ms. Only the update frames are compared, not other activity such as
caret blinks. In the idle form, a blink took 0.30-0.33 ms from draw to partial submission.

In [navigation](../../samples/ui/navigation), typing in either editor submitted both visible
windows on every edit. A minimized window submitted nothing and idle caret blinks updated only
the focused window. With UI Automation attached, warm median time from `update` to the edited
window's submission was 0.70-0.72 ms alone, 0.71-0.74 ms first in the pair and 0.89-0.91 ms
second (three release runs at 144 DPI). Compare both orders: work after one submission can
delay the next.

At 144 DPI on a 60 Hz desktop, [Clock](../../samples/ui/clock) drew and submitted its whole
900 x 900 surface about 60 times a second even when another window covered half or all of it.
Minimizing stopped both. Animation was visible again on exposure and restore. These counts say
nothing about which pixels the compositor displayed. The DXGI occlusion event signaled at
registration but not on cover or exposure. Don't suspend drawing on a guess: a missed exposure
could leave stale content. Revisit this with a reliable per-window signal.

For tabs, declare only the active page. An opaque sibling over Clock left it drawing at 60 Hz.
Omitting Clock gave the same visible result with no further frames. A drawing fully outside
its clip also stops requesting frames.

With live sampling at about 320 processes, switching Pulse from smooth graphs to a temporary
static Settings page cut paints from about 30 per second to about one. Each sample still
updated the model and history. Ordering rows took about 0.15 ms and rebuilding, laying out
and submitting Settings took about 0.35 ms per sample. Skipping both saved less time than
avoiding the process list size query. Keep rows current: ordering also maintains selection
and expanded groups. Reconsider skipping view updates if unchanged pages cost more in a
faster stream.

For equal counts of unkeyed siblings, apply declarations in place. Collecting into the same
vector saved the allocation but still moved the nodes. On `ui-compare`'s dashboard, rebuilding
all 300 Hosts rows each tick, median reconciliation fell from 130 to 86 us (eight paired
release runs, WARP, 144 DPI, with inline accessibility roles in both builds). Total time for
300 virtual ticks fell in seven pairs, with a median paired saving of 4.5%.

Skipping view construction alone would save little in the form or Pulse. If declaration cost
matters in a workload like the dashboard, try reusing one subtree with explicit inputs and count
the work the app must do to keep them correct before adding a mechanism.

## Open questions

### First interaction

Gallery's Start Invoke once returned success without an observed change right after show.
An immediate read still said Start in 19 of 20 launches, but all 20 changed to Stop and enabled
Lap after one Invoke. That does not explain the original failure. If it recurs, trace the first
connection, queued action and submitted state without a warm-up action or retry. Check whether
the first snapshot came from prepared layout before changing publication.

A UIA Toggle once brought the inspector to the foreground. Distinguish activation on show,
activation of the window containing the check box and changes to the inspector's window style.
Compare WinUI before assigning blame.

### Building apps

Keep each [sample](../../samples/ui/readme.md) focused on one idea. Use the same `Component`
model from Hello onward, without a shared sample framework. Teach composition in the
[programming guide](guide.md), not in a second set of examples here.

The guide, samples and public API docs were enough to build a reusable rating control and
check input, theme and accessibility tree behavior offscreen. Check a custom control with a
screen reader. Try a responsive command bar in [Gallery](../../samples/ui/gallery) before
adding API. Check parent inputs (`view` takes none) and repeated automation ids. Before
stabilizing the API, have someone outside the project build a real tool with it.

Settle popup focus before revisiting search suggestions. An overlapping grid lets clicks on
padding reach the field underneath. A non-blocking popup stopped those clicks but exposed
disagreements about which layer owns focus. Check ordinary popups and dialogs without changing
the public API.

At unchanged width, WinUI `TextBox` scrolls back to the caret on restore even without a new
focus request. Keep the reader's position in a visible text area so switching documents does
not lose the passage being read. Revisit if restoring a window needs a different rule from
switching documents.

### Assistive technology

Walk a form and Pulse with Narrator and NVDA. Check names, focus and selection as virtual
rows enter and leave the viewport. Navigate offscreen lines, check character units and text
change events without Value events. Switch high contrast live with a popup open and check
the title bar, system buttons, text, focus and selection.

### Text input

- **IME ownership.** A composition belongs to the field and its text session, not the window.
  Keep the [Japanese partial commit fixture](../../tests/libs/ui/readme.md#japanese-ime) aligned
  with Win32 `EDIT`. Microsoft Japanese IME sends result, end, start and preedit separately.
  Check an IME that sends result and preedit in one `WM_IME_COMPOSITION` and confirm real
  composition in WinUI `TextBox`. A queued event test does not establish native message delivery.

Check candidate placement across a real DPI change. Compare varied scripts,
line breaks, hits and caret positions with DirectWrite. Keep the text scope and the conditions
for reopening bidirectional editing below.

### Recovery and lifetime

Exercise native device loss and resize failure through recovery. Check the next submitted
frame, input targets and accessibility state, not just a successful draw. Track resource
retention through repeated resize and window creation and destruction. Distinguish growth
while a device lives from resources retained after its release.

For apps that outlive their windows (#5780), keep the root and its executor, not a hidden
application window or a second dispatcher. The Windows wake window must receive broadcasts
while no windows are declared. Keep notification icons separate from this lifetime policy.

Keep hardware rendering as the default. A small utility can select WARP for all its windows.
Choose the adapter when creating the shared device, including after loss or closing the last
window. Keep this independent of application lifetime. The live software test checks the DXGI
adapter and a screen pixel after a canvas reports loss, not native device removal.

Three x64 release runs at 144 DPI on an NVIDIA T1000 (621.47), with a 360x240 DIP settings
window (label, toggle, checkbox and button). Times run from sending a worker command to a
visible HWND, not display. Each reopen value is the median of eight opens.

| Settings | Hardware | WARP |
| --- | --- | --- |
| First open | 221-235 ms | 31-38 ms |
| Reopen | 164-171 ms | 12-13 ms |
| Private before first open | 2 MiB | 2 MiB |
| Private open or minimized | 54-55 MiB | 6 MiB |
| Private after first close | 19-20 MiB | 4.4-4.5 MiB |

In one run, GPU Process Memory reported 11.4 MiB committed on hardware and 2.1 MiB on WARP
while open, then 16 KiB and zero after close. In separate 200-cycle runs, private memory
after 50, 100 and 200 closes was 33, 36 and 38 MiB on hardware and 6.7, 7.5 and 8 MiB on
WARP. A longer WARP run held 9 MiB and 205 handles at both 500 and 1000 closes. Bare
`D3D11CreateDevice` took 148 ms median on hardware and 2.4 ms on WARP. Recheck on other
drivers before trading idle memory for faster opens.

In three release runs of the ui-compare workloads at 144 DPI, scrolling a 10,000-row table
with 120 wheel messages 33 ms apart took 0.52-0.63 s of process CPU on hardware and
1.33-1.56 s on WARP. Both reached Worker 0320 from Worker 0000. For 128 graphs, CPU from
startup through 150 model updates was 0.86-1.19 s on hardware and 10.66-14.55 s on WARP.
The same checksum and 15 s of updates do not establish equal frame rates.

Keep resize cost separate from alignment. Drag the editor's bottom right with 22 MB of varied
prose at 144 DPI (1600x1080, 72 steps of 3x2 pixels in and back at 60 steps/s). Match caption
and status text separately against all 73 sizes. The same prose can match several widths.
Skipping empty shaping batches and the second paragraph buffer cut median time to drawing
from 8.1 to 7.2 ms in paced resizes. In real drags the status still lagged the caption in
8 of 423 captures against 9 of 428, with the prose matching the status width throughout.

Before changing pacing, establish when DWM takes the client frame. In a separate trace,
`Present` had returned before Desktop Duplication's `LastPresentTime` in 16 of 21 mismatches
excluding combined captures. That timestamp is not DWM's deadline for including a frame.

Check activation, touchpad scrolling and Windows 10 icons live. Compare fades on an unpainted
stack when they can be observed. Check picker cancellation races, Canvas default alpha and
overlapping text effects in their owning crates.

#### Placement and display changes

Load a `Placement` at creation and save the final value from `Window::on_close`, as the
[window-placement](../../samples/ui/window-placement) sample does. The app chooses storage and
needs no stream of observations, cached last event or `Drop`. `tests/automation/lifecycle.rs` in
`test-ui` checks the moved restore frame on immediate close after maximizing (#5569) and both
restore states when closing a minimized window.

Check independent windows, a disconnected monitor, changed DPI and work area. Placement uses the
platform's physical restore coordinates; the initial client size is in DIPs.

Removal by the model and `Context::exit` do not deliver a placement, so an app with its own
Exit command cannot save one there. Find an app that needs it before adding API.

#### Native frame

`Window::title_bar` puts app content in the title bar beside the system's buttons, as the
[title-bar](../../samples/ui/title-bar) sample does. `tests/automation/title_bar.rs` in `test-ui`
checks the native frame. Still to do:

- Decide whether taller strips need taller buttons. The system's are about 30 DIPs high and stay at
  the top, so they sit above the center of a strip that holds a 32 DIP control and padding.
- Check window icons, button alignment and hit testing across DPI changes, Windows 10 and an
  auto-hide taskbar, which a maximized custom frame can cover.
- Build overflow as a control (#5535), not window policy.
- Treat Mica, Acrylic and transparency separately.

## Workloads and deferred features

### Pulse

Keep the flat processor grid on multi-group or multi-node systems until the PDH mapping is
verified there. A NUMA node is not a processor group. Do not infer core type from numbering
or SMT. Compare with [Argus](https://argustask.com/en/docs/architecture/core/hardware/) before
adding CPU-specific fallbacks or distinguishing low-power efficiency cores.

Other Pulse investigations, one at a time:

- **Graph gaps:** check unavailable readings separately from delays in collection. Missing GPU
  readings do not explain gaps on other charts. Check GPU accuracy and collection cost on other
  drivers and hardware.
- **Latency:** separate input, submission, desktop updates and physical display. Keep workloads,
  sampling semantics and measurements in the [Pulse reference](../pulse/plan.md).

### Registry Editor

Use [Registry Editor](../../samples/ui/regedit/readme.md) to test list identity alongside Pulse.
Sort a selected row out of the viewport, filter it out and back in, then refresh after an
insertion or deletion. The app can restore a selection by name across reads without letting
a queued edit target a replacement row. An Undo command has a shorter lifetime than its row:
after Undo and Redo, the same row offers Undo again but the old command must not run.

Close and reopen Modify on the same row. Text, Save and Cancel from the first dialog must
not affect the second. The draft owns the write task and has its own id. The browser keeps
the original value, defers watched snapshots and installs the inverse command on success.
A child component would still need the id check and a way to report the committed value.

Keep list events indexed. End selects a row before the list builds it, so the visual key
need not exist yet. Pulse uses numeric element keys but selects a process instance or a group
name. Regedit's invocation also needs the expansion state from the displayed order. Helpers
that capture an `Rc` for selection, invocation and expansion still require the app to supply
the matching order and map rows to commands. Revisit if one declaration can enforce that
correspondence without building offscreen rows or copying the order on each edit.

While watching a key, insert a value above the one being inspected. The new snapshot must
reject stale row commands without resetting focus or scroll in the unchanged byte inspector.
Its element key and the callback's snapshot id have different lifetimes. Cancelling delivery
also does not interrupt a native wait: the task owns the watched key so closing it signals
the event even without another write.

### Test Reactor workloads, not control counts

Use the original repros, including closed issues. A different implementation is not evidence that
the behavior works. Keep Reactor issues separate from windows-ui results.

| Area | Contract to demonstrate |
| --- | --- |
| Lists (#5562, #5380) | Realize only visible rows in a grouped list. |
| Chat (#5703, #5645, #5724) | Open at the end, read history during a reply, jump by message. |
| Accessibility (#5615) | Name custom rows and reveal the selected row when focus enters. |
| Tabs (#5568) | Select by identity despite duplicate or translated labels. |
| Themes (#5567) | Recolor open controls and popups live. |
| Input (#5396, #5193, #5559) | Handle the first click. Normalize edits without event echoes. |
| Failure (#5551, #5399) | Normalize bad dimensions. Report image failures without aborting. |
| Composition (#5178) | Place a user component in a grid like any other child. |
| Menus (#5403) | Test shortcuts, context targets, flyout placement and keyboard dismissal. |

After the fundamentals, prioritize OLE drag and drop. A drop can contain both files and text
(#5619). Use #5401 and #5402 to test pre-show configuration, activation, icons
and the need for native access. Treat notification icons and app notifications
as shell services (#5404, #5550), not control types. Wait for an app before adding WebView2
hosting, touch panning, RTL mirroring, rich text editing, SVG or animated images.

## Design rules

### Deciding behavior and mechanism

1. Can a user tell the difference with stock controls and no application handlers?
2. If yes, observe WinUI first, then Win32 or a shell app. Capture the observation in a headless
   test that names the reference. Do not maintain a parallel reference app.
3. Otherwise choose the mechanism or API with the fewest concepts. Break ties by consistency.
4. Depart from observed behavior only for a demonstrated defect, workload or measured cost.
   Record the evidence and what would reopen the decision.

### When to add public API

Build the feature in an app with public APIs first. If that proves awkward, look for a missing
primitive before adding a helper. Keep the abstraction in the app unless independent apps repeat
the work, the core can enforce a guarantee apps cannot, or measurements show a cost only the
core can avoid. In each case, show how the change simplifies the app and library together.

### What the core owns

- **One sequence.** The host and `Harness` share the driver. Messages, update, view, reconciliation,
  layout and paint run on one UI thread. Queue input during native calls; never reenter app code
  during a commit. Settle an update's requests before the next input, even when sizing a new
  window sends messages. Resolve requests with the initial client size (maximized if requested)
  and the caption bounds available before show. A change to the buttons after show triggers
  layout, not a retry of missing requests. The host supplies time. Dropping a `Task` cancels its
  future.
- **Shutdown.** Callbacks do not own the message queue. No task is polled after an update requests
  exit. An ordinary close can wait for the driver. `WM_ENDSESSION` cannot: Windows can terminate
  the process on return. When free, deliver all close requests with placements and their updates
  before dropping the component, even if one requests exit. Never reenter the app or queue a
  final save behind a nested message loop. Keep both cases in `test-ui`'s lifecycle tests.
- **State and lifetime.** Components borrow both contexts by shared reference. Only `start` and
  `update` borrow the component mutably. Parents own child components and tasks.
  Declarations control values; only input produces change events. Match siblings by key or
  unkeyed position. A change of key or kind replaces the node even at a window root or list header.
  The tree holds focus, selection, scroll and editing state. Windows, popups and modals live while
  declared. Drop the tree before destroying the native window and ignore stale input. File dialogs
  run on their own STA. Keep deadlines and frames running during system move, size and menu loops.
- **Input.** Submit the first frame before showing a window. Hit-test the last submitted frame,
  respecting layers and capture. Popup focus and dismissal follow paint order: above the anchor's
  popups and below the content's. Enter layers after layout builds them and restore focus through
  the layers still open. Record each layer's stop when focus moves: once the stop is removed,
  nothing says which layer held it. The window settles row removal, modal scope and focus before
  input drops stale targets. Commit a departing editor's composition only if the editor still
  exists. After reserved keys, run listeners outwards before defaults, then Tab traversal. UIA
  acts on the target, not by simulating routed input.
- **Disabled focus:** WinUI 2.6.4 advances to the next button and wraps to the first on a page,
  in a ContentDialog and in a Flyout. Stay in the same layer. Removing the focused button instead
  moves to the first remaining button in all three WinUI cases. Here removal clears page focus
  unless a list takes it. A popup or dialog falls back to its entry stop.
- **Composition.** Keep primitives for virtualization, layers and editing. Build controls with
  public layout, drawing, style, input and accessibility APIs. `tests/controls.rs` compiles stock
  controls outside the crate. A new composite should require zero core edits.
- **Platform.** Only `src/backend/windows` binds the core to Win32, Canvas, windows-text and
  windows-threading. Platform text handles shaping, wrapping and drawing. The Linux build checks
  separation, not a working second backend.
- **Failure.** Normalize numeric inputs. Return `Result` for actionable failures such as startup,
  decoding and file dialogs. Panic on broken contracts and unexpected native failures. Panics
  under `Application::run` abort; `Harness` unwinds.

### Decisions to revisit only with evidence

#### Layout, identity and tasks

- **Place, then fill:** Placement has neither the component nor node ids. Once bounds are known,
  one walk fills list rows, panels and open popups. Even a panel with declared children can call
  `Arrange::build`. Only a layout with `BUILDS` can replace its children. Popup content sees the
  window, not the anchor's scroll viewport, including on a frame requested by the anchor.
- **Retained and current children:** Building rows early cannot remove this distinction. A
  minimized window skips layout, so a `responsive` panel can still hold an editor whose session
  moved to another window. Removing only the panel check in `current_children` makes both
  `minimized_panel` tests fail with `duplicate text session`, without a list in either case.
- **Control policy:** watch `Stack::fit_group`, `Drag::fit`, list trees and headers, popup
  positioning and table-specific UIA logic. Extract a common rule when another control needs
  it. Move roving focus off `Stack` when a second container needs it.
- **Scroll placement:** scrolling translates content by whole pixels relative to the viewport.
  Moving a parent must not change a child's rounding at a half pixel. Round cumulative row
  boundaries before scrolling so a row keeps its height. Clip to the allocated pixels and
  use the same boundaries to find the first and last visible rows. Focus and reveal can
  change offsets before the next layout. Locate a target in the last arrangement, but
  decide whether it needs to move at the current offsets. For vertical reveal, aim for
  the part of the viewport exposed by its fixed slots and the window. Stop at the next
  scrolling ancestor: it can still move the viewport. Pass only the part of the target
  the inner view can paint to the outer view. Clipping does not change the scroll range.
- **Virtual content:** the scroll view owns following the end, including the destination of a
  wheel glide. A virtual panel owns row heights and knows which measurements changed above the
  reader. Apply those corrections together before placing the rows. A later frame is too late:
  in Feed a 48 DIP wheel step moved the same line by 24 DIPs when a new row wrapped.
- **Roving focus:** tabs, Pulse's title bar, the navigation pane and the Settings radio group
  share bounded movement along a stack. Keep it opt-in: the Gallery's wrapping chips sit in a
  column but need both axes. Resolve the group in the focus traversal, not in a key handler:
  `focus_child` enters a nested group at its first focusable child, not its selected one.
  Keep Tab entry and Home/End consistent across groups. WinUI's SelectorBar remembers
  unselected focus on re-entry and RadioButtons ignores Home/End. Revisit those differences
  if an app needs them rather than adding a policy for each control.
- **Identity:** the app owns the collection and routes messages by the same stable id it uses
  to key the view. An index locates state only within the current view. Ignore messages for
  removed children and do not reuse ids while messages can still arrive. Key a separate editor
  when its owner changes, even if the text is identical. The core rejects duplicate keys among
  siblings, windows and realized rows. Implicit row indices cannot alias explicit keys.
  Check the old index before calling `List::find`. Without a lookup, a move outside the built
  rows can look like removal. Do not scan by building offscreen rows. Removing a popup's row
  does not request a change to the app's open state.
  On a double press, selection can reorder the list before the invocation message runs.
  Map both indices to ids in the callbacks using the declared rows.
  Pulse and Explorer can share those rows. In Contacts, sharing the mutable filter results
  would copy them when an edit removes a match. Revisit state-aware callbacks only if they can
  avoid a second message pass and prevent stale child lookups without tracking view generations.
- **Components:** use the same child lookup for the immediate view and deferred builders.
  Route messages by stable identity even when the lookup uses a position in the current view.
  Keep composite state in the declaring component. Reconsider if several apps duplicate state
  or a control needs private retained state. Prefer `FocusHandle` for repeated instances;
  string ids are window-wide. Revisit if large lists make handles burdensome.
- **Task cancellation:** Removing a task prevents another poll, even if it cancels itself.
  Drop futures outside the task table borrow: a future can own another task. Check queued
  results at delivery, since an earlier message in the same batch can cancel a completed task.
  Discarding a result does not stop background work. Pulse can cancel its sampling delay but
  lets an in-flight read finish because it advances the sampler's counters and frame limit.
  The waiting future owns the result slot and waker. A worker checks for a receiver after
  finishing its work. Cancellation can still race a wake already in progress.
- **Layout and lists:** use `Layout` with typed child data and keyed rebuilds. Keep the list's
  viewport, single selection, fixed row height and UIA rows together until another virtualizer
  duplicates them or an app needs multiple selection. Layout chooses the visible range. List
  reconciliation reuses overlapping rows between declarations, including rows with editors.
  `ListState` supplies each built row's index. Rows with focus or an open popup can leave
  gaps between built rows. Arrange them at their list positions and clip to the viewport.
  A button on the last submitted frame can still take a click before the next submission.
  A popup follows its anchor and stays inside the window rather than remembering a fixed
  screen position as WinUI does.
- **List focus:** WinUI 2.6.4 ListView keeps a scrolled-away button focused but Tab leaves
  the list. Use ordinary tree order here, including offscreen stops. On removal WinUI focuses
  an item container. With no such stop, focus the list. Tab then reaches the first built
  control. Moving straight to the next Delete button let one held Enter delete five rows.
  Enter repeats must not activate the new focus, including a list's selected item.

#### Editing and accessibility

- **Session lifetime:** the document owns editing state through `TextSession`. A field without
  an explicit session has a private one. Check for duplicates across windows after layout and
  modal suppression, not while a move can still leave the old field in a panel. Record the
  enclosing scroll offset there too. Composition belongs to the field. Only a new view can
  answer an edit; rebuilding the same value during layout leaves the pending edit alone.
- **Semantics:** roles identify controls; declared state supplies toggle, selection and range
  patterns. Keep default roles contextual. Extend only for a concrete missing pattern. Text-only
  cells use their text as the name, unlike Explorer's column name and value. Ctrl+Left/Right and
  UIA resize columns; revisit if this conflicts with navigation or screen reader use.
- **Accessibility snapshots:** Size the node vector and lookup table from the previous node
  count, not its capacity. After a tree shrinks, the next build uses the smaller count.
  Compare child IDs in order without collecting them. Snapshot indices can stay the same when
  keyed rows change. In two x64 release runs of `windows-pulse --demo`, six submissions before
  the first UI Automation request built no snapshot. With 142 nodes, building and comparing a
  typical subsequent snapshot went from 261 Rust allocation requests (219,930 bytes) to 223
  (67,566 bytes). The first build was unchanged. This excludes native provider and event costs.
  Disconnect at `WM_DESTROY`, not at the client's last release. A UI Automation client held
  providers for all 150 closed Inspector windows. Discard the published snapshot and queued
  requests on close, and check the window under the queue lock before posting a request.
- **Text scope:** `text_area` edits plain text; it is not a code editor engine. Reopen it for wrong
  text or carets, crashes, data loss, accessibility or IME failures, or an app that is measurably
  too slow. If wrapping without shaping causes another bug, first consider removing or narrowing
  it. Single-line fields share this layout, caret and UIA code, so a Cargo feature would add
  a second text path rather than remove one.
- **Text:** keep undo, selection, caret and composition in `text_input`. Use one model/display
  projection and ICU graphemes, not glyph clusters. Query visible color runs at paint. Revisit
  for a second editor needing its own input client, shaping changes or accessible run attributes.
- **Reflow:** keep run metrics, not a layout per paragraph. A shorter run can stand alone after
  a resize even when every original line had the same height. Keeping 6,000 DirectWrite layouts
  added about 150 MiB and changing their width cost as much as creating fresh layouts. Compare
  against a single layout for lines, carets and hits, including fonts whose units per em are not
  a power of two (Sitka), where scaling rounds. DirectWrite adds cluster advances one at a time
  in `f32` from the start of each line. At widths a line exactly fills, unconditional word
  totals chose different breaks in 8% of cases across the installed fonts. Group advances only
  when every partial sum is exact. Keep individual advances for pieces that can join a different
  paragraph after an edit, since the bound on the sum would not carry over.
  For cost, alternate 500 and 255 DIPs after Ctrl+End in 6,000 mixed-script paragraphs and check
  initial measurement of long unbroken text.
- **Bidirectional editing: shelved.** The `ui-bidi` branch (`2fc2a31497`) keeps the
  phrasebook, editing and UIA tests and a DirectWrite comparison. Reopen when incremental
  layout preserves bidi context without reshaping a long paragraph on each edit or resize.
  In a release WARP `Harness`, put one Hebrew letter and a newline before 1 MiB of English
  prose without line breaks. Insert and erase a digit at the start of the prose and alternate
  widths of 440 and 500 DIPs. Shaping whole took about 173 ms per edit and 140 ms per resize
  against 6 and 4 ms on the LTR baseline. Many short paragraphs hid the cost. Splitting at
  wrapped lines in repeated `"word! "` kept the same breaks but moved a caret over 400 DIPs.
  Compare both character edges against one layout, not just line metrics.
  - WinUI 2.6.4 `TextBox` detects reading order across the field independently of parent
    mirroring. Delete the `a` in `"a\u{05d0}\u{05d1}\u{05d2}"`: Home moves to the right and
    Left advances. Keep the decision in the field, not in the lifetime of a cached layout.
  - Replacing Hebrew with ASCII digits keeps RTL until refocus. With an English keyboard
    refocus restores LTR, even in a mirrored parent. Check the converse with an RTL keyboard.
    RichEdit uses `BOE_CONTEXTREADING` and `BOE_CONTEXTALIGNMENT`. ICU punctuation classes
    alone missed the distinction between `\u{3010}` and `\u{2014}` before Hebrew (LTR vs RTL).
  - Preserve the clicked caret edge through UIA point ranges, cloning, selection and reveal.
    One offset can have two visual positions. Reveal the selected runs, not just the endpoints,
    and preserve distance from the leading edge through resize, measurement and session restore.

#### Drawing and presentation

- **Appearance:** resolve metrics during reconciliation and colors at paint. Use one app theme,
  system high-contrast colors and public chrome recipes. Add per-window themes, new roles or
  replaceable indicators only when a real design cannot use these.
- **Solid brushes:** keep one mutable brush per frame and separate brushes for text ranges.
  With 40 identical lines of 20 ranges, reusing brushes across lines took 2.39-2.53 ms per
  offscreen frame against 2.48-2.66 ms on hardware. Revisit caching for a measured app cost.
  Check creation independently of `EndDraw`: with a process memory limit, WARP returned
  `E_OUTOFMEMORY` for both the frame brush and a later text brush without losing the device.
  Keep memory pressure out of shared tests. A limited hardware probe faulted in the NVIDIA driver.
- **Frames:** a turn to poll a newly started timer need not draw. Use paint deadlines for
  drawings, arrange only requesting layouts and keep drawing resources while declared.
  A blink, drawing or fade alone keeps the published accessibility snapshot. Input or layout
  changes in the same frame still publish, even when the pixels match. In five navigation
  views, ten 16 ms clock advances in the WARP harness took 6-10% less time and made 73-83%
  fewer Rust allocation requests with accessibility active. In Pulse's Memory view with smooth
  graphs, 900 ms of simulated motion took 4.34 ms (4.27-4.51) vs 4.09 ms (3.95-4.13) and
  2900 vs 1226 Rust allocation requests. These are medians of eight alternating release pairs
  on an i9-12900K, WARP at 1000 by 680, 8 warmup and 24 measured demo samples per run. Sample
  updates showed no clear timing change. Keep collecting pointer targets:
  skipping them or reserving space for the last scene's command count cut allocation traffic
  without a consistent timing improvement.
- **Window ownership:** keep one level of native ownership for inspectors. Win32 can leave a
  nested inspector visible when the root minimizes, and changing an inspector's topmost state
  can change its owner's. Keep the owner stable for the window's lifetime and retire owned
  windows first: destroying their owner would destroy them outside the driver's close path.
- **Window pacing:** share the GPU device, not the frame queue. Each window has a waitable
  composition chain from its first frame. A busy chain waits for a wake without holding up
  the other windows. If the pixels match, check `EndDraw` and publish the hit targets and
  accessibility tree, but keep the frame permit. An animation still submits to pace its next
  frame. Hidden and minimized windows have no drawable area. Keep the last layout and retry
  on restore: the surface wake may have arrived while there was nothing to draw. Losing the
  shared device retires every chain, including those waiting to draw.
  In two alternating release pairs against `ceb5f29fb0` at 144 DPI, Pulse demo with 20
  Properties windows used 71-72 MiB of private commit and 27-29 threads instead of 384-387 MiB
  and 443-445 threads. Changing the search submitted one window instead of 21. Updating all
  windows still took 9.0-9.5 ms per turn against 8.0-9.6 ms. A single window used about 60 MiB
  either way. Recheck continuous animation CPU and small window counts: at 60 submissions/s
  Circles had overlapping cycle counts but often higher reported CPU time. In top-left Pulse
  drags at 60 and 120 steps/s the Pause glyph stayed aligned with the caption buttons in all
  432 desktop captures against 429 of 429. This measures composition, not physical display.
- **Drawing:** paint records commands in a `Scene`, which compares them with the last frame's and
  draws disjoint rectangles in one submission. Merge overlapping ink and skip blocks of commands
  outside each repair, including inside viewport clips. Count the clipped pixel rectangles sent
  to the swap chain. Draw everything if they cover more than half the buffer, number more than
  256 or intersect more blocks in total than 16 passes over the scene. Alternating draws at
  opposite corners can make every block intersect every repair. Also draw everything after
  creation, a resize, `WM_PAINT` or a settings change,
  since font smoothing changes pixels without changing a command. Only `Scene` tracks changes.
  Visible plain drawings and text color runs are called for every frame, caret
  blinks included; canvases and viewport drawings reuse their images. The reason is separation,
  not speed: over ten live runs each, a hover frame took 0.79 ms to draw and present instead of
  0.93 ms, and typing and scrolling took the same time. CPU use varied more between runs than
  between versions. Recording and comparing adds 0.05-0.1 ms to other frames. Several rectangles
  cut typing to 1.9% of the window without saving frame time, since ending the draw and presenting
  dominate. In a 1,250-label grid, 125 scattered updates per tick touched a median of 119
  rectangles. Treating a scroll viewport as one block made each repair scan the whole grid.
  Indexing commands inside it cut median replay from 0.65-0.68 to 0.47 ms per frame. Walking
  content out of view costs about 0.1 ms per 1,000 labels in a plain scroll view; long content
  belongs in a list.

#### Control costs

- **Fill space:** Use the same running pixel rounding in measure and arrange. Only keep shares
  when a minimum binds. This saved 1,283 allocations per Pulse update with 18 rows and six columns.
- **Narrow layouts:** Give variable content a share of the space. `max_width` caps the element,
  not its share: Explorer left 104 DIPs unused next to a trimmed path at its default width.
  Use `wrap_panel` for groups that can move to another line. Test the command or value at risk,
  not whether every label fits. Revisit Calculator when the display can distinguish long numbers
  that differ only in the middle.
- **Table rows:** Build the header and rows from sized iterators. With 18 rows and six columns
  this saves 19 reallocations and 30,400 requested bytes per Pulse update. Keep the inner cell:
  without it an auto-sized label measures before the gap and `10.0 MiB` paints into the gap
  at 48 DIPs. Of 366 nonempty stacks in Tree sample 6, 338 had one or two children. Collecting
  the first batch separately in `Stack::children` saved another 72,960 bytes but added one
  reallocation. Neither version consistently sped up `Harness::send` in 12 paired release
  runs. Keep the general builder simple unless a workload shows a benefit beyond capacity.
- **Accessibility roles:** Keep the role inline. A table cell needs no other accessibility
  properties. This saves 111 allocations and 17,760 requested bytes per steady Pulse update
  without growing `Frame`, `Element` or `Node` on x64 or x86.
- **Tree cells:** Indentation and the chevron belong to the first cell. Place them there rather
  than clipping every stack. A grid also contained the content but requested about 200 more
  allocations per Pulse update than a two-child panel for 18 rows at 144 DPI. Creating expansion
  callbacks on demand saved 12 allocations per update in Tree and 16 in Groups, but did not
  consistently reduce update time. Keep the shared builder unless a workload shows a timing
  benefit that justifies a separate path for rows.
- **Text reuse:** Share two single-line trimming formats per thread, not layouts. DirectWrite
  builds the ellipsis even for text that fits. With trimmed numeric cells, sharing the formats
  cut median Pulse layout from 0.89 to 0.72 ms at normal widths and 0.90 to 0.73 ms with all
  columns at 24 DIPs (eight alternating release runs, WARP, 144 DPI). Shaping without trimming
  first made narrow columns slower because overflowing text had to be shaped twice.
  Reusing DirectWrite layouts between paragraphs with the same text and format cut median layout
  time per frame from 0.88 to 0.67 ms in Pulse, 2.08 to 1.87 ms in its
  streaming demo and 0.54 to 0.32 ms scrolling Contacts, over nine alternating live runs each. CPU
  use stayed within noise except perhaps in Contacts. It cost two caches, about 90 lines and 3-7 MB.
  Reopen layout reuse for an app measurably slow in text layout.
- **Moving images:** keep placement and drawing deadlines independent. Compare viewport sizes in
  device pixels and derive both callbacks' DIP sizes from those pixels. Keep the offset separate
  from the image size. At 150% scale, translating a 101-DIP rectangle by 27.01 DIPs changed its
  rounded width from 152 to 151 pixels when computed from translated edges. Keep native
  canvas targets separate from ordinary drawings so the first native draw initializes resources.
  Pulse moves previews and sparklines but redraws plots with stationary grids. In two interleaved
  release pairs against #5664 (Pulse `--demo`, Performance, Smooth graphs, 28 s warm-up, 12 samples
  per run), median process GPU engine sums fell from 3.45-3.66% to 0.92-0.99%. Both paths painted
  the whole window and submitted 30.0-30.1 frames/s. Private commit rose by 0.2-1.6 MiB. This
  excludes compositor GPU work and does not measure display timing. Revisit broader caching only
  for a measured cost that moving one image cannot avoid.

#### Window frame and resize

- **Resize memory:** no workaround for device-lifetime retention on NVIDIA T1000. At 144 DPI,
  resize Pulse `--demo --frames 1` from 1280x800 to 1664x992 and back in 8x4 pixel steps with
  `SetWindowPos`. Over 200 cycles live heap grew 15.5 MiB on 595.79 and 14.4 MiB on 621.47,
  only 0.38 MiB in the last 80 cycles on 621.47. The extra blocks survived `Trim` and window
  teardown but not final D3D11 device release. Shorter Intel UHD 770 and WARP runs did not
  show this pattern. Revisit for growth in ordinary use or evidence of retained UI resources.
- **Window resize:** let Canvas submit the first frame after a buffer resize at sync interval
  zero. During three top-left Pulse drags at 60 steps/s, the right toolbar moved up to 9 pixels
  against the fixed caption buttons at interval one (420 of 428 composed frames). At interval
  zero it stayed aligned in 430 of 430. Recheck both landmarks if changing presentation pacing;
  counting draws or tracking the window rectangle alone misses the movement.
- **Title bar:** present every window through DirectComposition, and one with title-bar content
  through a premultiplied swap chain that leaves a transparent hole over the system's buttons. The
  system draws and handles them (`DwmDefWindowProc`), so hover, Snap Layouts and accessibility are
  its own. Popups that would cover the buttons lay out below them so their controls stay visible.
  Switching between HWND and composition swap chains left stale client pixels when restoring
  the title bar. On an NVIDIA T1000 at 3840x2160, a prototype kept the hole in place in 723 of 723
  composed frames of a resize. Clipping two opaque visuals around the buttons instead misplaced
  them in some frames of 2 of 3 runs. In interleaved runs, click to composed frame had a median of
  19-22 ms with an HWND swap chain, 18-21 ms composed and 19-21 ms with title-bar content; resizes
  left 1 of 1442, 1 of 1438 and 2 of 1445 frames misaligned. The premultiplied chain costs about
  0.85 ms of GPU time per presented frame and nothing when idle, so windows without title-bar
  content stay opaque. The system handles its buttons only while the client area starts at the
  window's top, so a maximized window's client area extends above the monitor by the resize border
  and the title bar is inset by it. Moving the client area down instead leaves all three buttons
  dead; maximizing to a smaller rectangle through `WM_GETMINMAXINFO` is ignored. Default
  processing does not open the system menu over such a title bar, so the host does. Above 100%
  scale the system reports the buttons' final size only once the window is shown, but in 20
  launches the frame that corrects it came before the first composed one, so the window is not
  cloaked. Drag regions come from the submitted frame. Reopen for Mica, which needs transparency
  behind all content.
- **Resize paint:** the full draw after resizing the buffers covers pending client damage.
  Validate it before calling application code so new invalidations still request a paint.
  In 144-step editor drags this cut extra draws from 136-137 to zero. Do not suppress the next
  `WM_PAINT`: cross-thread `SetWindowPos` can invalidate after the resize draw.
- **Scale:** profile ink, hit targets and popups before changing tree walks.
  Try a disposable second backend before committing to another platform. Move window policy out
  of the Windows host only where another backend repeats it.

## How to judge a change

Write the failing test first and make sure it catches a mutation. Use `tests/behavior` and
`Harness` for what users or assistive technology observe, `src/tests` for internal state, and
[test-ui](../../tests/libs/ui/readme.md) for native behavior. Host and input translation changes
need a live case. Ask for an idle desktop before live input and a quiet machine before benchmarking.

Count concepts, special cases and obligations across the app and library, not lines. Keep one
implementation per rule. Prove new public mechanisms outside the crate. Preserve size guards and
compare affected `ui-compare` workloads in release builds. Report ranges, not a single run.

Reference measurements at 144 DPI: Contacts with 10,000 rows opened in 0.3 s and used 52 MB
versus Reactor's 1.2-1.4 s and 258-283 MB. Contacts builds visible rows; Reactor declares them
all. These are app costs, not library ratios. For regression checks, grid CPU was 1.9-2.1 s,
graphs 1.0-1.1 s, table content 214-246 ms, editor content 238-275 ms with 188 MB private memory,
and dashboard streaming 78-84 ms/s visible and 34-41 hidden. Editor CPU in the first five seconds
varied from 5.0 to 7.2 s in one session. Reestablish a baseline when conditions change.

Scrolling at 144 DPI in release builds before placement was separated from filling, ranges of three
run medians. The headless harness includes invariant checks. The `ui-compare` table measures ten
wheel inputs per run to DWM presentation, not physical display.

| Workload | Time |
| --- | --- |
| Scroll 100,000 rows | 723-763 us |
| Scroll 100,000 editable rows | 1085-1097 us |
| Table wheel response, 10,000 rows | 11.8-19.4 ms |
