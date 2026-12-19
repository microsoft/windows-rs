# windows-ui design

`crates/libs/ui` (unpublished, branch `ui-experiment`) is an experimental toolkit that draws its own
controls with Canvas and windows-text. It is Windows-first, not Windows-only. Samples are in
`crates/samples/ui`.

This file is the charter: the invariants, the plan, the decisions with their reopen conditions,
and the open risks. It holds current state only. Behavior of a feature is documented on its public
item in rustdoc, internal mechanics in module docs, and live testing rules in
`crates/tests/libs/ui/readme.md`. Change this file when an invariant, step, decision, or risk
changes, not when a feature is added.

## Invariants

- **Component model.** Component/update/view with messages. Declarations are diffed into a
  retained tree by key and position; nodes own focus, caret, selection, scroll offset, and popup
  open state. Child components are plain fields of their parent, which owns their state and tasks.
- **One thread, one sequence.** `update`, `view`, reconcile, layout, and paint run in order on the
  UI thread. Handlers queue messages; nothing calls back into the app during a commit.
- **Controlled values.** The declaration decides a value. Only input produces `on_change`, so a
  programmatic change is never echoed as user input.
- **Submitted geometry.** Input hit-tests the last submitted frame, so the first frame is drawn
  before a window is shown and input sent the moment it appears is handled.
- **Controls are composites.** Controls are built from public stacks, labels, styles, and handlers,
  one file per control in `src/controls/`. `tests/controls.rs` compiles that directory outside the
  crate, so a control that reaches private state fails the build. No built-in node kinds for
  controls.
- **Declared lifetimes.** Windows, popups, and modals exist while declared. Closing is a request
  carrying the final placement; removal drops the tree before the native window is destroyed, and
  input to a removed id is ignored. Dropping a `Task` cancels its future.
- **Virtual time.** The executor runs on a clock the host passes in; the core never reads the real
  clock, so headless tests drive time.
- **Platform seam.** `src/backend/mod.rs` is the contract. Only `src/backend/windows` names Canvas,
  windows-text, windows-threading, or Win32. The core builds for Linux against an uninhabited
  backend.
- **Platform text.** DirectWrite (later CoreText) shapes, wraps, and renders. The retained tree is
  the layout cache.
- **Numbers are data.** Builder sizes, weights, spacing, and indices never panic: invalid values
  are normalized. A panic in `update` or `view` aborts, so asserts guard only contracts no data
  can produce.
- **Fail fast inside.** Internal bugs and unexpected native failures panic; `Result` is returned
  only where the app can act (image decoding, file dialogs, startup).
- **Behavior is tested from outside.** What a user or assistive technology can observe is tested
  in `tests/behavior` through `Harness`, as an app tests itself, so a refactor of the internals
  keeps its tests. `src/tests` keeps cases that need internal state: pixels, hover and press
  state, input at arbitrary points, raw UIA actions and events, IME, and the clipboard.
  `Harness` gains an accessor only for something UIA or the user can observe.

## Core direction

The core provides mechanisms. Controls, including the crate's own, are built only from public
seams that an outside crate can use to build the same control. The animation seam is the model: a
built-in feature became `Arrange::now`/`animate`/`request_frame` and `Context::animate`, and
Solitaire owns its motions.

The kernel keeps the message queue, turns, and executor; reconcile by key; the layout fixpoint;
paint and submitted hit geometry; the layer stack and focus scopes; Tab traversal, access keys,
capture, and hit testing; the accessibility snapshot; and the platform adapter. An audit at
`4337eedf23` found the architecture sound and its growth structural, with three causes:

| Cause | Examples |
| --- | --- |
| Extension points are closed sets, so features add a variant or field where it is cheapest | `NodeKind` matches in `input/`, `StackProps` fields, `Effects`, `Routed` accessors, `TargetKind`, role inference in `access::walk`, a flag per timed feature |
| One rule is implemented several times and the copies drift | Turn order in host, `Harness`, and tests; four definitions of a group's items; selection semantics in `access` and `uia`; untyped text offset spaces |
| Policy sits in the wrong layer | Host-only input policy; tree keys, list navigation, and menu hover in `input/`; field chrome in the painter; drawing resource release and fade steps decided by what paint visits |

Primitives and controls have different boundaries. A primitive is a node kind the kernel needs for
virtualization, layers, or text (`List`, `Popup`, text fields); its own input may be its built-in
default. Control behavior (tree keys, menus, context-row selection, column fit) runs only through
public seams, with a proof compiled outside the crate.

Each step pairs a seam with an outside-crate proof that deletes the core code it replaces:

| Step | Seam | Exit | Failure |
| --- | --- | --- | --- |
| 0 | Fix the audit's verified defects, each with a test | Done | - |
| 1 | One turn driver; host and `Harness` are adapters of a `Platform` | Done | - |
| 2 | Routed events along the focus or hit path: listeners from the target outward, then defaults | Control key, pointer, context, and UIA behavior runs through public listeners and defaults; only primitives' own input is matched by kind in `input/`; `Routed` accessors do not grow; routed events are one type | A behavior needs a public accessor only one control uses: it stays a primitive behavior and is recorded |
| 3 | Behaviors attached to nodes; parent links and an id index | Behavior fields leave `StackProps`; `Element` shrinks under its `size_of` guard; lookups replace tree searches | A behavior is slower to find than a field on the grid or 10 MB document workloads |
| 4 | Layout seam with per-child data, retained state, children built at layout | Done: `grid` and `responsive` are `Layout` implementations in `controls/`; list rows build through the seam's rebuild; a photo grid and a splitter are outside proofs | A layout needs per-kind cases in the fixpoint |
| 5 | Declared accessibility semantics; UIA maps them | Done: roles carry no state; toggle, selection, and range are declared and patterns follow them; a three-state check box is an outside proof; primitives' default roles stay in `walk` | A control's UIA behavior differs from the live fixtures |
| 6 | Public text primitives: layout with hit testing and caret geometry, an input and IME client, a text-pattern contract; typed model and display offsets with one map | Partly: text field and text area are recipes in `controls/` over the bare `text_input`, and field chrome is declared; displayed offsets are typed and go through one projection; the code view sample colors and highlights its text from outside. Editing state stays in the primitive, so no app-owned caret or selection; password is a primitive option | The text field needs a private hook, or an editing feature converts offsets outside the map |
| 7 | Open theme: app roles, public recipes, chrome as tokens | Tooltip and field chrome are composites; a dense branded theme needs no core change | A stock control needs a painter-owned appearance |

Steps 2 and 5 are the largest; each needs a real control (table, menu bar) to get simpler before
it replaces anything. Pointer-only stacks, unrealized list rows, and the stock grid and 10 MB
document workloads must hold.

### Judging progress

A slice succeeds when the design gets simpler to reason about and extend: fewer concepts and
special cases, one implementation per rule, fewer places that must know about a control, controls
built only from public seams, contracts covered by tests that catch a mutation, and no regression
on the workloads. It fails when it adds a mechanism without retiring one, when a control still
needs private access, or when a workload regresses.

Line counts are a signal, reported per step, never a gate. A clearer design can cost lines
(explicit types, a general mechanism replacing shortcuts, written invariants); growth must be
explained by what the slice gained, and shrinkage by density or indirection is not a gain. Step 2's
exit required net-zero library lines; that gate was replaced by these criteria. As with
Reactor, a change is justified only if total application-plus-library obligations go down.

| Measure | Target |
| --- | --- |
| Core files a new composite control edits | 0 |
| Control-specific variants and fields in generic code (`NodeKind` arms in `input/`, `StackProps` fields, `Effects` fields, `Routed` accessors) | Only decreasing |
| Public seams with behavior proven from outside the crate | All |
| New contracts whose tests catch a deliberate mutation | All |
| Places each rule is implemented | 1 |
| `size_of` guards and the ui-compare workloads | No regression beyond noise |

### Deciding behavior and mechanism

Each question about how something should work goes through these steps:

1. Ask whether a user could see the difference with stock controls and no application handlers.
2. If so, follow Windows: a WinUI control's behavior, else Win32 and shell applications. Observe
   it once, on the application or on WinUI through Reactor, and record it as a headless test that
   cites the observation. A live side-by-side suite is not kept.
3. If not, it is mechanism or API: choose the design with the fewest concepts that produces the
   observed behavior, judged as above. DOM and WinUI designs are prior art, not authority; on a
   tie, stay consistent with existing rules.
4. A deviation from observed Windows behavior needs evidence (a workload, a known defect, or a
   measured cost) and goes in the decisions table with its reopen condition.

### Step status

- **Step 1** (`050f821456`): `driver.rs` owns turn and frame order. `Shell::step` runs one borrowed
  section of the `Driver`, then performs queued native calls with the driver free; input arriving
  meanwhile waits in order. The Windows host and `Harness` are `Platform`s. `Surface::native`
  still exposes Direct2D to the canvas under `cfg(windows)`.
- **Step 2** routing order is mechanism (step 3 of the procedure above): kernel stages that act
  regardless of focus (Escape on the top layer, a focused field's editing keys), then listeners from
  focus outward, then defaults from focus outward, then Tab. Applications override a control's key
  with one concept, where WinUI needs preview events. Pointer moves route the same way along the hit
  path, captured by the pressed element during any press. Done: the defaults tier with tree keys and
  roving on it (`632ae3d33b`); built-in keys as each element's defaults (`0d09cddbd1`); one ancestor
  walk and roving lookup (`2eaac86cd6`); routed pointer moves with menu hover switching in the menu
  bar (`6a1fb430df`); one `Routed<E>` and one walk (`Input::route`) for keys, the wheel, and
  pointer moves, with shortcuts as key listeners and every wheel listener before any scrolling, so
  the list scrollbar exception and the wheel's target scan are gone. That slice removed 61 library
  code lines; `NodeKind` matches in `input/` are 49. The pointer targets the
  topmost element under it that takes the pointer, scrolls, or listens, so a listener's empty area
  is its own. Whether the wheel scrolls beneath an open popup is user-visible and is checked against
  Windows first; it stays in the top layer until then. Context requests walk outward from the same
  pointer target, or from focus, to the innermost enabled context popup whose anchor holds it, as
  `WM_CONTEXTMENU` reaches the window under the pointer and then its parents: an element drawn
  over a region but outside it opens nothing. Presses, hover state, the cursor, tooltips, and hover
  handlers go outward from the same element, as Windows hit-tests the topmost window and then its
  parents: an element on top hides what is beneath even when it takes no presses, and a press
  over it reaches its innermost container that takes one. UIA actions go to their element, as
  WinUI's patterns call the control rather than routing input: what `Input::act` matches is
  primitives' own behavior (rows, popups, fields, links, scrolling), pressing, or a declared
  callback (`on_set_value`, `on_set_width`). Ctrl+Left and Ctrl+Right resizing is the resizable
  element's default, so the kernel stages before bindings are Escape for drags and popups,
  access keys, and a field's editing keys.
- **Step 3**: a window's tree is a `Tree` holding the root and a table of each node's parent and
  position, built by the first lookup after a change and discarded by any mutable access, so the
  type system rules out a stale table. Input finds nodes and paths through it instead of searching;
  debug builds check each lookup against the search. The hit test collects the topmost layer's
  targets under the point once, and each query (press target, hover, tooltip, hover handlers)
  reads only those. On a 70x70 grid of clickable cells (9,871 nodes, release), a pointer move
  costs 12 us, against 44 us with searches and per-query scans and 21.7 us before the single hit
  test. The table costs about 180 us to build for that tree, once per changed tree that input
  reads. A stack's behaviors (click, drag, hover, focus, fit group, focusability, cursor, and
  roving) are `Behavior` values on the node, so input reads them through `Node` accessors
  without matching node kinds, and `StackProps` holds only layout and style. A `Stack` holds the
  last behavior of each kind apart from its public `Frame` and adds them when it becomes an
  element, so replacing the frame keeps them. `Behaviors` holds a single behavior inline: a heap
  list per interactive stack cost one allocation per cell per view, 3% of a stock grid update
  (4,900 clickable cells, 10% changing). `NodeKind` matches in `input/` are 39. `tests/tree.rs`
  guards `StackProps` (112 bytes on x64, from 200), `Element` (320, from 400), `NodeKind` (256),
  and `Node` (488, from 480; the inline behavior is 8 bytes larger than a `Vec`).
  Done: on that grid with the pointer inside, an update rebuilds the parent table once, 243 us of
  about 19 ms (1.2%), and the update costs the same as before step 3 within noise (headless,
  release, 12 interleaved runs). Recording parents during arrange would save most of that walk
  but couple layout to lookups; reopen if a workload rebuilds the table more than once per
  frame.
- **Step 4** (`68d4359643`, `c37238f2a2`): `Layout` has a typed `Child` (per-child data set with
  `Panel::child_with`), keeps its own state across views (`&mut self`), and with `BUILDS` declares
  its children during arrange through `Arrange::rebuild`, which matches them by key or position as
  a view does, so focus and field contents survive. `Measure` and `Arrange` expose rounding and the
  visible rect, narrowed by scroll views and lists. `place` clips a child to the panel when it
  overflows; `place_in` clips it to the given slot. `grid` and `responsive` moved into `controls/`
  on the public seam, removing two `NodeKind` variants and their 13 matches (one `Panel` match was
  added). Outside proofs in `tests/behavior/panel.rs`: a virtualized wrapping photo grid that
  builds only visible items, and a splitter as a layout plus a drag handle. Grid cells and spans
  past 10,000 tracks clamp to the last track, as CSS clamps oversized grids. Field sessions are
  reclaimed before measure whenever layout is stale, so a kept child measures with its contents.
  `Ui::layout` repeats only while a popup opens that has not yet been arranged, so a layout that
  rebuilds on every arrange cannot loop. List rows use the same rebuild function as a building
  layout, and rows see only the list viewport. Library code is 21,244 lines, from 21,109: the
  grid's core cases became a 469-line control and the seam gained typed data, building, and
  rounding; `NodeKind` matches in `input/` stay at 39 and the `size_of` guards are unchanged.
- **Step 5** (`53e4857092`): `Role` names what an element is and carries no state. Toggle state
  (`Toggle`: off, on, indeterminate), selection, and a range value are declared with
  `Framed::toggled`, `selected`, and `range`. Toggle, SelectionItem, and RangeValue patterns exist
  exactly when their state is declared, and a button, link, or menu item that toggles has no
  Invoke, as WinUI's ToggleButton. Selection is declared once: `Stack::selected` is gone, and Tab
  entry into a roving set, `IsSelected`, and `GetSelection` read the same value. The UIA provider
  reads those states instead of role lists (11 removed from patterns, state events, and getters);
  Invoke, Selection, and Grid/Table still follow the role, as they describe what an element is. The
  controls sample's "All extras" box is a three-state check box built outside the crate. Library
  code is 21,282 lines, from 21,244 (`Toggle`, three builders, two harness queries); the
  `size_of` guards are unchanged.
- **Step 6** (in progress): 6a (`8090d4614b`) types displayed offsets and maps them through one
  projection; an app text request discards the target field's IME composition. 6b makes
  `text_input` a bare editing primitive with declared chrome, and `text_field`, `text_area`, and
  `text_control` recipes in `controls/`. The painter draws field chrome through the stack's box
  painter with the same fades, so fields fade between states; frames of the stock fields in
  light, dark, and compact themes were compared byte for byte before and after. Library code is
  21,487 lines, from 21,379 (chrome builders, `FieldStyles`, two padding roles); the `size_of`
  guards are unchanged. 6c adds color and highlight runs: `TextField::runs` takes a `Builder`
  that the field calls once per paint with the model range of its visible paragraphs, so a large
  document pays only for what it shows. `Builder` is generic in its result for this. Library
  code is 21,631 lines (`TextRun`, run painting, `Projection::covering`); the `size_of` guards
  are unchanged. 6d adds `TextField::font` and the code view sample (`samples/ui/code`): a bare
  `text_input` in Consolas whose runs come from a Rust lexer that saves its line state every
  16 KB, so a query lexes from the nearest saved line, and an edit drops only the states after
  the first changed byte. On 10 MB of generated bindings, the first query at the end lexes
  25 ms; a later screen-sized query takes 0.04 ms; comparing the old and new text after a
  keystroke takes 0.01 ms, since unchanged rope pieces are shared. Colored text costs 1-2 ms
  more per frame on WARP than plain (`Harness`, 1000x700, release: wheel 12.2-13.2 against
  11.8-12.5 ms, keystroke 3.8-4.1 against 1.7-2.1 ms); keeping the query but returning no runs
  costs the same as plain, so the difference is DirectWrite drawing effects, not the query.
  Library code is 21,641 lines.
  Open against the step's proof: an app-owned caret and selection (the reviewer's code view
  row); `Label::selection`, `Label::caret`, a text input client, and a text pattern over labels
  were drafted and not built, since editing state stays in the primitive (decision below).
  Password is a primitive option, not a composite with a reveal button.
- **Before step 7**, catch up on review findings for steps 4-6, in order: build the photo grid
  sample (`samples/ui/photos`) against the current API and fix the core gaps it shows (reveal
  without focus, shape reaching `update` without shared cells, the layout cache reset each view,
  grid position for declared items, a multi-select decision); port the internal list and table
  tests through the harness (press at an element, double press, expand with level); correct
  this charter's claim that layouts keep retained state, `Panel::child_with`'s runtime type check,
  building `controls/` as an outside crate in CI, and UIA `State` events raised for every declared
  state; run the `size_of` and workload guards on a quiet machine; close the uncaught mutations
  under Open items; check the unverified Windows behaviors as one batch; then move host coverage
  into fake-platform tests, starting with IME.

## Decisions

Each is a bet to evaluate against later controls and apps. Per-feature rationale is on the owning
item in rustdoc.

| Decision | Reopen if |
| --- | --- |
| Controls are composites (`Framed` plus `From<_> for Element`); no element trait with layout, paint, hit testing, and input | A control needs paint or hit testing a `drawing` inside stacks cannot give, or app controls repeat a workaround |
| Custom layout is a `Layout` trait (`panel`) with typed child data, retained state, and children built at arrange | A layout needs child-driven invalidation or non-declaration focus order |
| The list stays a primitive (offset, selection, viewport, pinned header, UIA rows); its rows share the seam's rebuild rather than becoming a `Rows` layout, which would add a node between list and rows in every list match and the UIA tree | A second virtualizing control repeats the list's offset and selection logic |
| Accessibility is a closed, stateless `Role` plus declared state and hooks (`toggled`, `selected`, `range`, `name`, `value`, `expanded`, `on_set_value`, `on_click`); Toggle, SelectionItem, and RangeValue follow the declared state; Invoke, Selection, and Grid/Table follow the role | A control needs a pattern the hooks cannot express, or roles grow without bound |
| Primitives' default roles (a label is text, a field is an edit, a focusable clickable stack is a button, a named stack is a group) stay in `access::walk`. Moving them to declaration time needs a finalize step, since `name`, `on_click`, and `focusable` come in any order, and a role slot on every label; rows and the table's rows stay contextual either way | An app needs to remove a default role, or a default depends on more than the node and its row hint |
| Repeated components target requests with a `FocusHandle`; string ids stay window-wide | Two ways to address an element confuse apps, or handles burden large row sets |
| Two-dimensional navigation is model-driven (the calendar grid's `on_key`) | A virtualized grid cannot keep its focused item in the model |
| Focus within is an event (`Stack::on_focus`), not a query | A composite needs focus state during `view` |
| Popups are uncontrolled by default; `Popup::open` makes one controlled | Most apps make popups controlled |
| One app-wide `Theme` from the root's `Component::theme`; `Metric` roles resolve at reconcile, `Color` roles at paint | An app needs two themes at once, or metric-derived values no role expresses |
| `Palette` has one field per color role; high contrast replaces it with system colors | Brands want derivation from a few seeds, or a legitimate high contrast style |
| Style recipes (`raised`, `subtle`, `surface`) are public functions, so stock controls have nothing apps lack | Apps need the indicator recipes, or `raised`'s sizes get in the way |
| Announcements are declarative live regions (`Framed::live`) | A message must be read without showing text |
| App tests run in `Harness` against the accessibility snapshot through the host's paths | Tests need state the snapshot does not expose, or IME and the system clipboard |
| Access keys are one-character KeyTips; the first match in tree order wins | An app needs more than 36 targets in a layer, or underlined mnemonics |
| Producers are app-side (`samples/ui/maxcpu`): one `spawn` of a wait in flight gives backpressure | A second app repeats the pattern with the same rules |
| `drawing` (portable, small `Draw`) and `canvas` (full Windows session) both stay; so do `popup` and `popup_with` | One of each pair loses its last user |
| `on_set_value` is on every frame and sets a declared `range`; without it the range is read-only | An element needs a settable value that is not a range |
| A split button is a composite of two parts, with no SplitButton role | Screen reader users need one element, or users expect Alt+Down on the primary part |
| Indeterminate progress is a `drawing` using `Draw::elapsed` and `request_frame` | A control needs time-driven motion a drawing cannot paint, such as moving children |
| A tree row reads its `TreeItem` from `ViewContext::tree_item` | A row needs tree facts the list does not compute |
| A cell holding only text is atomic and named by it | A cell's label needs its own text pattern or links |
| A password field is a `TextField` option; UIA reads its masks with `IsPassword` | Assistive technology users expect no text pattern on password fields |
| A pointer-only stack (`focusable(false)`) has no role unless it declares one | Most app pointer-only stacks turn out to be buttons |
| Window limits and frame options are `Window` builders, live like titles; `size` and `placement` are creation-only | Frame options (owner, tool window, no resize) grow a long builder list; group them then |
| Severity colors are theme roles, not app tokens | Apps can define their own color roles and no stock control uses these |
| No app-defined color roles; apps use `Color::Rgba` or the stock roles | An app repeats the same per-mode `Rgba` in several controls |
| `Theme::appearance` (`System`, `Light`, `Dark`) chooses the palette and title bars | Apps need appearance per window |
| `Metrics::font_family` is `&'static str`; so is a field's `TextField::font`, which replaces it for the text and placeholder | Apps load fonts at run time |
| Editing state (caret, selection, undo, composition, motions, the `Document`) stays in the `text_input` primitive, as the list keeps its offset and selection; moving it to `controls/` needs per-control retained state that composites do not have, and an app-held state per field would burden every form | A second editor repeats the field's editing logic, or an app needs a caret or selection the field does not draw |
| Field chrome is declared on the editing primitive (`text_input`'s `style`, `hover`, `focused`, `disabled`, `corner_radius`, `padding_xy`) and `text_field`, `text_area`, and the public recipe `text_control` set it; the chrome is boxed on the field's data and does not grow `Style` or `StackProps` | A field needs chrome a `Style` cannot express, or a text control must wrap its field in stacks |
| Field padding is two `Metric` roles (`FieldPaddingX`, `FieldPaddingY`), separate from control padding as in WinUI | A style needs fields padded like buttons |
| Disabled beats focused in a field's chrome; a focused field ignores hover | WinUI shows a focused disabled field differently |
| `text_field`'s control-height minimum is a frame `min_height`, so it holds against a smaller fixed height, as WinUI's `MinHeight` does | Apps size stock fields below the control height and forget `min_height(0.0)` |
| A field's color and highlight runs are a paint-time query (`TextField::runs`, a `Builder` over the visible model range), not a declared list, so the view does not rebuild runs for text it does not show | A run source needs to know about scrolling or layout beyond the asked range |
| Runs change color and fill only, never font, weight, or size, so they do not reshape; later runs win; the selection draws over them; a password field ignores them | A code view needs bold or italic tokens; those would be spans that reshape |
| UIA text ranges report no run attributes (foreground, background) | A screen reader user needs syntax or highlight colors read out |
| Painter chrome geometry is fixed: focus ring, a field's bottom stroke thickness (2 while focused), list selection pill, scrollbar | A style needs another indicator or scrollbar; prefer a hook over more tokens |
| Font sizes are four `Metric` roles from the WinUI type ramp; weight stays per span | A style needs a weight per step, or apps need the other ramp steps |
| List row heights take a `Metric`; samples use `ControlHeight` | A style needs rows taller or shorter than its controls |
| No `ViewContext` accessor for the metrics; an app reads the theme it owns | A child component or control library needs a value derived from the metrics |
| The table's cell padding and gap are fixed at 12 | A dense table needs tighter columns |
| `Theme` is about 1.6 KB and is not behind an `Rc` | Theme switches show up in a profile |
| The host keeps Alt and F10 releases from the system menu | Users miss Alt, Space from a window without access keys |
| Menu bar titles take `impl Into<MenuItem>` to carry an access key | A title needs more than its text and frame |
| Shadows are a general `Stack::elevation` drawn by the Direct2D shadow effect each paint | Shadow cost shows up in a profile, or a control needs a non-rectangular or colored shadow |
| A drawing keeps its resources while declared, painted or not, as Win2D keeps a control's resources while it is loaded | Off-screen drawings' memory shows up in a profile |
| Column resize from the keyboard and UIA is `Framed::on_set_width`: Ctrl+Left/Right and UIA Transform `Resize` | Users find Ctrl+arrows undiscoverable or conflicting, or an element needs a height too |

Decisions a user can see, to observe on Windows under the procedure above. Until observed, each
is a deviation without evidence:

| Decision | Observe |
| --- | --- |
| Split button is two elements with no SplitButton type; F4 and Alt+Down do not open it | WinUI `SplitButton`: UIA control type, patterns, and keys |
| Access keys are one character; the first match in tree order wins | WinUI access keys: multi-character sequences and duplicate keys |
| Password fields keep a text pattern that reads masks | WinUI `PasswordBox`: patterns and what Value returns |
| A cell holding only text is atomic and named by it | Explorer's details view cells in UIA |
| Column resize from the keyboard is Ctrl+Left and Ctrl+Right | Explorer's details view and header keys |
| The host keeps Alt and F10 releases from the system menu | A WinUI window with and without access keys |
| Whether arrow keys move focus inside dialogs | WinUI `ContentDialog` and a Win32 dialog |
| A stack not painted in the previous frame shows its state without a fade | A WinUI button hovered, then scrolled out and back during its transition |
| Whether the wheel scrolls beneath an open popup | A WinUI flyout and a Win32 menu over a scrolled page |

Windows: declared like popups and reconciled by key, one UI thread and loop for all. Dialogs are
in-window modal overlays; owned windows are not built. System file dialogs run on their own STA
threads, so a nested modal loop never stalls the UI thread. Nested modal loops in application code
do not reenter it: input is queued while the driver is borrowed and applied in order afterwards.
Pre-show configuration is declared, never applied through a native handle.

## Risks

Reactor's churn concentrated in event lifetime and teardown, list reconciliation, controlled
values, and dialogs, popups, and windows. Drawing the controls removes the WinUI-owned half of
each; the inherent half must be designed in.

| Stress point | Position | Status |
| --- | --- | --- |
| Partial native state, callbacks during commit, borrow reentry | One retained tree, one sequence, queued messages | Designed in |
| Echo of programmatic changes (#5193, #5559) | Controlled values | Designed in |
| Queued occurrences outliving owners | Callbacks are declaration values; input resolves submitted geometry; tasks cancel on drop | Designed in |
| Virtualization and container reuse (#5380, #5562) | Exact heights, keyed rows, rows built on demand; groups are tree rows; text areas estimate the unmeasured tail | Partial |
| First input after show (#5396, microsoft/microsoft-ui-xaml#12753) | First frame before `ShowWindow` | Live case passes |
| Invalid values abort (#5551), image failures (#5399) | Numbers normalized; decoding returns `Result` | Designed in |
| Dialog and window destruction (#5440), final placement (#5569) | Declared windows; close requests carry placement | Designed in |
| Native window access before show (#5401, #5402) | Limits and frame options declared; no HWND, icon, or owner API | Partial |
| Tray icon and notifications (#5404, #5550) | Shell APIs, not drawing | Not started |

Risks to the core direction itself:

| Risk | Evidence | Response |
| --- | --- | --- |
| Per-update cost follows view size, not the change | Reviewer's dashboard: one changed label costs about 70% of 125; 3.5 ms per update for 2,600 elements | Not needed yet; decide a subtree boundary with explicit inputs before the public API settles |
| Animation frames lay out the whole window | `Ui::tick` relays out every node when a `Layout` requests a frame | Measure an animated panel beside the stock grid; scope to the requesting subtree if it shows |
| Editing is about 18% of the core | `field.rs`, `document.rs`, `rope.rs`, `session.rs`, `ui/text.rs`, `access/text.rs` | Step 6 kept it in the `text_input` primitive and opened chrome, runs, and font around it; an app-owned editor would need the drafted label caret and input client |
| Paint cost follows the tree, not the view | Reviewer's dashboard: skipping nodes outside the clip cut streaming CPU from 114 to 81 ms/s (GPUI 84). Paint now skips a node whose `Node::ink`, computed in arrange from bounds, rings, shadows, glyph bounds, and children within their clips, is out of view. Glyph bounds take one DirectWrite metrics call per glyph run, cached per label layout. `GetOverhangMetrics` is cheaper but measures from the layout box, which is unbounded | Hit targets and popups still walk the whole tree. Revisit overhang metrics if layouts get finite boxes for another reason or ink shows in a profile |
| The platform seam has one implementation | `Platform` is about 30 methods; `Surface::native` exposes Direct2D | A throwaway second backend (wgpu with a shaping crate) before the Mac; record every core change it forces |

## Evidence

Release builds at 144 DPI on a quiet machine. Comparisons are like for like.

| Workload | windows-ui | Comparison |
| --- | --- | --- |
| Contacts, 10k rows (`samples/ui/contacts` vs Reactor) | Startup 0.3 s, 52 MB, filter under 8 ms CPU per key | Reactor 1.2-1.4 s, 258-283 MB, about 95 ms |
| Stock grid, 4900 labels, 10% change per 33 ms | About 17 ms UI-thread CPU per update | GPUI 16.6 ms, Reactor 55.1 ms |
| Text area, 10 MB prose | Layout 347 ms, keystroke 8 ms, resize 9-13 ms | Zed resize about 1.5 s CPU; WinUI `TextBox` startup 8.8-10.5 s |
| Task Manager Processes, 600 samples at 1 ms | 1.5-1.7 s CPU, 50 MB | Reactor 14.0-14.5 s, 134-136 MB |

Quality baseline (ui-compare workloads, medians), checked after each step: stock grid about 2.1 s,
graphs 0.95 s, table content 223-246 ms and wheel 18 ms, editor 20 MB content 247-275 ms, key
18-19 ms, startup CPU 5.7-6.1 s, private memory 188 MB. Run-to-run ranges are about 10%.

## Open items

Frozen beyond the core direction: features are added only when an app needs them and they cannot
be built outside the crate. Missing, in rough priority: owned windows, drag and drop, touch
panning, rich text editing, RTL mirroring, a macOS backend (waiting for hardware), and Acrylic or
Mica presentation.

Not verified live: `Context::activate`, Japanese IME end to end (injected IME keys did not turn
the IME on; compare a native edit control first), a real DPI change between monitors, device loss,
touchpad wheel feel, the icon font on Windows 10, a placement saved at another DPI, and a real
session end. IME placement re-syncs on `WM_DPICHANGED` by code review only. Pending: the editor's
live check and its stage 4 measurements (non-ASCII, mixed endings, Notepad comparison), and an
accessibility evaluation (offscreen line navigation, `TextChanged` without Value events, scalar
versus cluster character units, virtualized rows).

Unresolved observations:

- Once, a UIA Invoke on the gallery's Start button right after first show returned success but did
  not apply. 16 relaunches did not reproduce it.
- A UIA Toggle on a check box in `test-ui`'s inspector window makes it the foreground window. The
  provider only posts `WM_ACCESS`; compare a WinUI check box before changing it. The window-style
  test's no-activation check covers the topmost `SetWindowPos`, not this path.
- Step 0's two host-only fixes (resize render failure, brush creation) have no headless test.
- Mutations no test catches: rows that are always invokable, a fill slot's minimum without its
  gap, Space key-up ignoring focus, the wheel scrolling past its end, double-press words across a
  newline, access keys on disabled controls, stack spacing gaps, and wheel chaining from the
  target. Add a test with the next change to each area.

Public API review, decided per step rather than piecemeal:

| Finding | Direction |
| --- | --- |
| Control-specific options on building blocks: `Stack::fit_group`, `Drag::fit`, `List::tree`, `List::header`, `Popup::context`, `Popup::beside`, the `TableRow` transform in `walk` | Generalize or move in steps 2-5 |
| `Role` is closed: an app cannot expose a control type the crate lacks (ToolTip) or a settable text value outside text fields | Add roles and state as controls need them |
| Roving focus is a `Stack` option moving in declaration order | Move to `Frame` when a second app container needs it; spatial navigation when a wrap or grid needs it |

Child component obligations (forgetting one gives no error): `Component::view` takes no inputs,
so a child copies parent data into its state; a child cannot remove itself, so its close message
routes to the parent; repeated children need a `key` on their wrapper or the second gets the
first's retained state (untested); and the `ViewContext::child` state closure must be written in
the call, since Rust does not infer the borrow through a `let`.

Known gaps: visited links, submenus opening on hover, an open-state look on menu bar titles, fades
for row states, clipping along a stack's own direction, touch panning, and a dialog that
keeps its 320 minimum width in a narrow window. Automation ids repeat across repeated components.
A field without a `TextSession` keeps its state only while declared, and a session moving between
two list rows within one layout gets fresh state. An expander builds its content while collapsed.
No per-corner radii or clipping to a rounded outline, no label weight builder (bold needs a span),
and a text field cannot hold adornments such as spin buttons. Each message batch rebuilds the
whole view and the visible rows; measure a subtree boundary with explicit inputs before adding
caching. There are no dirty rectangles: a dense full frame costs about 1.3 ms of CPU at 1280x800
and 2.3 ms at 4K. Theme font names and icon code points are Windows strings. Images use linear
interpolation; no animated GIF, EXIF orientation, color management, or SVG, and images over the
device's maximum bitmap size are not drawn.