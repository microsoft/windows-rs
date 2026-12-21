# windows-ui design

`crates/libs/ui` is an experimental library that draws its own controls with Canvas
and windows-text. It is Windows-first, not Windows-only. Samples are in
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
  are normalized, so asserts guard only contracts no data can produce.
- **Fail fast inside.** Internal bugs, broken library assumptions, and native failures that should
  not happen panic, and a panic anywhere under `Application::run` aborts the process. `Result` is
  returned only for failures an app can expect and act on (image decoding, file dialogs,
  startup). `Harness` unwinds, so tests can expect a panic.
- **Behavior is tested from outside.** What a user or assistive technology can observe is tested
  in `tests/behavior` through `Harness`, as an app tests itself, so a refactor of the internals
  keeps its tests. Pixels of the drawn frame and the cursor are observable there, and it sends
  pointer input at any point, separate key presses and releases, and window focus changes, as
  Windows delivers them. `src/tests` keeps cases that need internal state: unsubmitted frames, node
  identity, animation state, raw UIA patterns and events, IME, and the clipboard. `Harness` gains
  an accessor only for something UIA or the user can observe, and an input only for one Windows
  delivers.

## Core direction

The core provides mechanisms. Controls, including the crate's own, are built only from public
seams that an outside crate can use to build the same control. The animation seam is the model: a
built-in feature became `Arrange::now`/`animate`/`request_frame` and `Context::animate`, and
Solitaire owns its motions.

The kernel keeps the message queue, turns, and executor; reconcile by key; the layout fixpoint;
paint and submitted hit geometry; the layer stack and focus scopes; Tab traversal, access keys,
capture, and hit testing; the accessibility snapshot; and the platform adapter. An audit of the
core found the architecture sound and its growth structural, with three causes:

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
| 4 | Layout seam with per-child data, state kept across views, children built at layout | Done: `grid` and `responsive` are `Layout` implementations in `controls/`; list rows build through the seam's rebuild; a photo grid, a variable-height feed, and a splitter are outside proofs | A layout needs per-kind cases in the fixpoint |
| 5 | Declared accessibility semantics; UIA maps them | Done: roles carry no state; toggle, selection, and range are declared and patterns follow them; a three-state check box is an outside proof; primitives' default roles stay in `walk` | A control's UIA behavior differs from the live fixtures |
| 6 | Public text primitives: layout with hit testing and caret geometry, an input and IME client, a text-pattern contract; typed model and display offsets with one map | Done: text field and text area are recipes in `controls/` over the bare `text_input`, and field chrome is declared; displayed offsets are typed and go through one projection; the code view sample colors and highlights its text, finds, replaces, and shows the caret's line and column from outside with no core change. Editing state stays in the primitive, and apps use the caret and selection through `on_select` and text requests; password is a primitive option | The text field needs a private hook, or an editing feature converts offsets outside the map |
| 7 | Open theme: public chrome recipes sized and colored by theme roles | Done: tooltip and key tip are composites, list row chrome is declared, and field and text colors are recorded roles; a dense square branded theme reshapes every boxed stock control with no core change | A stock control needs a painter-owned appearance |

Steps 2 and 5 are the largest; each needs a real control (table, menu bar) to get simpler before
it replaces anything. Pointer-only stacks, unrealized list rows, and the stock grid and 10 MB
document workloads must hold.

### Judging progress

A slice succeeds when the design gets simpler to reason about and extend: fewer concepts and
special cases, one implementation per rule, fewer places that must know about a control, controls
built only from public seams, contracts covered by tests that catch a mutation, and no regression
on the workloads. It fails when it adds a mechanism without retiring one, when a control still
needs private access, or when a workload regresses.

Line counts are a signal, never a gate. A clearer design can cost lines (explicit types, a general
mechanism replacing shortcuts, written invariants); growth must be explained by what the slice
gained, and shrinkage by density or indirection is not a gain. As with Reactor, a change is
justified only if total application-plus-library obligations go down.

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

Steps 0-7 are done. No further step is scheduled: work comes from the responses under Risks and
from Open items. What each step established:

- **Step 1**: `driver.rs` owns turn and frame order. `Shell::step` runs one borrowed section of the
  `Driver`, then performs queued native calls with the driver free; input arriving meanwhile waits
  in order. The Windows host and `Harness` are `Platform`s.
- **Step 2**: routing order is mechanism (step 3 of the procedure above): kernel stages that act
  regardless of focus (Escape for drags and popups, access keys, a focused field's editing keys),
  then listeners from focus outward, then defaults from focus outward, then Tab. Applications
  override a control's key with one concept, where WinUI needs preview events. Keys, the wheel, and
  pointer moves are one `Routed<E>` walked by `Input::route`; shortcuts are key listeners, and
  every wheel listener runs before any scrolling. Pointer moves route along the hit path, captured
  by the pressed element during any press. The pointer targets the topmost element under it that
  takes the pointer, scrolls, or listens, so a listener's empty area is its own. As with a WinUI
  flyout, the wheel outside an open popup scrolls nothing and leaves the popup open: it stays in
  the top layer. Context requests walk outward from the same pointer target, or from focus, to the
  innermost enabled context popup whose anchor holds it, as `WM_CONTEXTMENU` reaches the window
  under the pointer and then its parents: an element drawn over a region but outside it opens
  nothing. Presses, hover state, the cursor, tooltips, and hover handlers go outward from the same
  element, as Windows hit-tests the topmost window and then its parents: an element on top hides
  what is beneath even when it takes no presses, and a press over it reaches its innermost
  container that takes one. UIA actions go to their element, as WinUI's patterns call the control
  rather than routing input: what `Input::act` matches is primitives' own behavior (rows, popups,
  fields, links, scrolling), pressing, or a declared callback (`on_set_value`, `on_set_width`).
  Ctrl+Left and Ctrl+Right resizing is the resizable element's default.
- **Step 3**: a window's tree is a `Tree` holding the root and a table of each node's parent and
  position, built by the first lookup after a change and discarded by any mutable access, so the
  type system rules out a stale table. Input finds nodes and paths through it instead of searching;
  debug builds check each lookup against the search. The hit test collects the topmost layer's
  targets under the point once, and each query (press target, hover, tooltip, hover handlers)
  reads only those. On a 70x70 grid of clickable cells (9,871 nodes, release), a pointer move
  costs 12 us, against 44 us with searches and per-query scans; an update rebuilds the table once,
  243 us of about 19 ms (1.2%). Recording parents during arrange would save most of that walk but
  couple layout to lookups; reopen if a workload rebuilds the table more than once per frame. A
  stack's behaviors (click, drag, hover, focus, fit group, focusability, cursor, and roving) are
  `Behavior` values on the node, read through `Node` accessors without matching node kinds, and
  `StackProps` holds only layout and style. A `Stack` holds the last behavior of each kind apart
  from its public `Frame` and adds them when it becomes an element, so replacing the frame keeps
  them. `Behaviors` holds a single behavior inline: a heap list per interactive stack cost one
  allocation per cell per view, 3% of a stock grid update. `src/tests/tree.rs` guards the sizes of
  `StackProps` (112 bytes on x64), `Element` (320), `NodeKind` (264), and `Node` (496).
- **Step 4**: `Layout` has a typed `Child` (per-child data set with `Panel::child_with`), keeps
  state across views by taking each new declaration in `Layout::update` (the default replaces it),
  and with `BUILDS` declares its children during arrange through `Arrange::rebuild`, which matches
  them by key or position as a view does, so focus and field contents survive. A building layout
  must build again on its first arrangement after each view, since its children show component
  state; core panics otherwise. `Measure` and `Arrange` expose rounding and the visible rect,
  narrowed by scroll views and lists. `place` clips a child to the panel when it overflows;
  `place_in` clips it to the given slot. `grid` and `responsive` are `Layout` implementations in
  `controls/`; grid cells and spans past 10,000 tracks clamp to the last track, as CSS clamps
  oversized grids. List rows use the same rebuild function for the visible range. Between view
  declarations, layout keeps overlapping rows unless the old rows contain text fields. Field
  sessions are reclaimed before measure whenever layout is stale, so a kept child measures with its
  contents. `Ui::layout` repeats only while a popup opens that has not yet been arranged, so a
  layout that rebuilds on every arrange cannot loop. Outside proofs: a virtualized wrapping photo
  grid and a splitter in `tests/behavior/panel.rs`, and the `photos` and `feed` samples.
- **Step 5**: `Role` names what an element is and carries no state. Toggle state (`Toggle`: off,
  on, indeterminate), selection, and a range value are declared with `Framed::toggled`, `selected`,
  and `range`. Toggle, SelectionItem, and RangeValue patterns exist exactly when their state is
  declared, and a button, link, or menu item that toggles has no Invoke, as WinUI's ToggleButton.
  Tab entry into a roving set, `IsSelected`, and `GetSelection` read the same declared selection.
  Invoke, Selection, and Grid/Table follow the role, as they describe what an element is. UIA
  raises toggle, selection, and range changes separately, and one function decides what to raise:
  each property once, from the value clients last heard, nothing for a property back at it,
  ElementSelected only for an item clients last heard as not selected, and nothing for elements
  gone from the newest snapshot. The controls sample's "All extras" box is a three-state check box
  built outside the crate.
- **Step 6**: displayed offsets are typed and map to model offsets through one projection; an app
  text request discards the target field's IME composition. `text_input` is a bare editing
  primitive with declared chrome, and `text_field`, `text_area`, and `text_control` are recipes in
  `controls/`; the painter draws field chrome through the stack's box painter with the same fades.
  `TextField::runs` takes a `Builder` that the field calls once per paint with the model range of
  its visible paragraphs, so a large document pays only for what it shows. The code view sample
  (`samples/ui/code`) is a bare `text_input` in Consolas whose runs come from a Rust lexer that
  saves its line state every 16 KB, so a query lexes from the nearest saved line and an edit drops
  only the states after the first changed byte. On 10 MB of generated bindings, the first query at
  the end lexes in 25 ms, a later screen-sized query in 0.04 ms, and comparing the old and new text
  after a keystroke in 0.01 ms, since unchanged rope pieces are shared. Colored text costs 1-2 ms
  more per frame on WARP than plain (`Harness`, 1000x700, release: wheel 12.2-13.2 against
  11.8-12.5 ms, keystroke 3.8-4.1 against 1.7-2.1 ms); returning no runs costs the same as plain,
  so the difference is DirectWrite drawing effects. On hardware (Intel UHD 770) the keystroke is
  2.6-2.8 against 1.1-1.2 ms, and the sample's key-to-screen time is 18 ms either way. The code
  view tracks the selection from `on_select`, finds next and previous with wrapping, replaces a
  selected match and selects the next one, replaces all as one undo step, and shows the caret's
  line and column, with no core change. Find streams over the rope's pieces and is shared with the
  highlights, so Next selects the matches that are drawn; the line number costs 3 us a view at the
  end of 10.7 MB, and 65 us after an edit. `Label::selection`, `Label::caret`, a text input client,
  and a text pattern over labels were drafted and not built; they wait until something outside
  needs them.
- **Step 7**: the tooltip and access-key tips are composites of the public recipes `tooltip` and
  `key_tip` in `controls/`; the core keeps when they show, where they go, and the tooltip's UIA
  help text, and lays key tips out at paint from the topmost layer's access-key targets. A list
  declares its row chrome, and field and text colors are recorded roles (see Decisions). The exit
  test renders every boxed stock control in a compact square branded theme and in Fluent, checks
  each corner and height, and fails if the field's or the row's radius is hard-coded.
- **Backends**: one grapheme segmentation, one tree expand handler, one frame path for animation,
  and the WinUI comparisons are Decisions rows. Each backend provides a concrete `Surface`
  implementing the portable `Render` trait, as it provides `TextLine`, so the core draws without
  dynamic dispatch and the Windows canvas reaches Direct2D without the trait naming it. The
  driver's host paths have fake-platform tests (IME position, scale and cancellation, pointer
  capture, the cursor, the wake deadline for caret blink, frames paced by presentation, close
  requests, and key input moving focus); Win32 message translation stays in the live `posted`
  tests, which run in CI on x64 and i686.

## Decisions

Each is a bet to evaluate against later controls and apps. Per-feature rationale is on the owning
item in rustdoc. The basis says why a row is not open to preference:

| Basis | Meaning |
| --- | --- |
| A Windows name | User-visible behavior follows that WinUI or Windows reference |
| Accepted | Differs from Explorer, a secondary reference, where WinUI has no equivalent control |
| Observe | User-visible behavior not yet compared with Windows; listed after this table with the reason |
| Scope | A capability Windows has that is not built; a gap, not a different behavior |
| Concepts | Mechanism or API, which Windows does not decide; the option with the fewest concepts |

| Decision | Reopen if | Basis |
| --- | --- | --- |
| An idle caret stays visible and stops scheduling wakes at the system caret timeout. Typing or moving the caret restarts its clock. | A Windows control behaves differently on the same settings | WinUI `TextBox` |
| Only a caret blink may repair a rectangle. Canvas `present_rect_pixels` requires a full submission after creation or resize. With the timeout, four warm typing pauses in Pulse cost 160 vs 222 M process cycles. WARP compares repairs with full paint; the live fixture checks visible flips | Another measured workload justifies the extra invalidation and submission rules, or maintaining them costs more than the savings | Concepts |
| Controls are composites (`Framed` plus `From<_> for Element`); no element trait with layout, paint, hit testing, and input | A control needs paint or hit testing a `drawing` inside stacks cannot give, or app controls repeat a workaround | Concepts |
| Custom layout is a `Layout` trait (`panel`) with typed child data, state kept across views through `update`, and children built at arrange | A layout needs child-driven invalidation or non-declaration focus order | Concepts |
| A layout reports what it found at arrange, such as a grid's columns and rows in view, to `update` through a cell the component shares with it, as the photo grid moves by rows and pages | A second layout repeats the pattern, or a key acts on a shape from before the last arrange | Concepts |
| Selection is single: the list and outside layouts select one item; there is no Ctrl or Shift extension and no UIA `CanSelectMultiple` | An app needs to act on several items at once | Scope: WinUI `ListView` has multiple and extended selection |
| The list stays a primitive (offset, selection, viewport, pinned header, UIA rows); its rows share the seam's rebuild rather than becoming a `Rows` layout, which would add a node between list and rows in every list match and the UIA tree | A second virtualizing control repeats the list's offset and selection logic | Concepts |
| A view declaration rebuilds visible rows. Layout alone reuses overlapping rows unless any old row contains a text field: a field that stays visible may need to take the departing owner's session. Reuse cut Pulse scrolling from 506 to 466 M process cycles/s in four pairs | Revisit field reuse if rebuilding editable rows costs enough to justify a separate handoff in declaration order | Concepts |
| Accessibility is a closed, stateless `Role` plus declared state and hooks (`toggled`, `selected`, `position_in_set`, `range`, `name`, `value`, `expanded`, `on_set_value`, `on_click`); Toggle, SelectionItem, and RangeValue follow the declared state; Invoke, Selection, and Grid/Table follow the role | A control needs a pattern the hooks cannot express, or roles grow without bound | Concepts |
| An item an application lays out declares its position in its set (`position_in_set`), as WinUI's GridView items report PositionInSet and SizeOfSet; there is no declared GridItem, since GridView items have none and grid cells come only from the table | A declared grid, such as a calendar of days, needs GridItem and the Grid pattern | WinUI `GridView` |
| Primitives' default roles (a label is text, a field is an edit, a focusable clickable stack is a button, a named stack is a group) stay in `access::walk`. Moving them to declaration time needs a finalize step, since `name`, `on_click`, and `focusable` come in any order, and a role slot on every label; rows and the table's rows stay contextual either way | An app needs to remove a default role, or a default depends on more than the node and its row hint | Concepts |
| Repeated components target requests with a `FocusHandle`; string ids stay window-wide | Two ways to address an element confuse apps, or handles burden large row sets | Concepts |
| Two-dimensional navigation is model-driven (the calendar grid's `on_key`) | A virtualized grid cannot keep its focused item in the model | Concepts |
| Focus within is an event (`Stack::on_focus`), not a query | A composite needs focus state during `view` | Concepts |
| Popups are uncontrolled by default; `Popup::open` makes one controlled | Most apps make popups controlled | Concepts |
| One app-wide `Theme` from the root's `Component::theme`; `Metric` roles resolve at reconcile, `Color` roles at paint | An app needs two themes at once, or metric-derived values no role expresses | Scope: WinUI sets `RequestedTheme` per element |
| High contrast replaces the palette with system colors. `Color::Adaptive` selects window text, highlight or transparency at paint; `Rgba` stays fixed | A drawing needs another system color | Task Manager CPU plots in Desert use window text for traces, highlight for guides and no area fill |
| Style recipes (`raised`, `subtle`, `surface`) and the window's chrome recipes (`tooltip`, `key_tip`) are public functions, so stock controls have nothing apps lack | Apps need the indicator recipes, or `raised`'s sizes get in the way | Concepts |
| Announcements are declarative live regions (`Framed::live`) | A message must be read without showing text | WinUI `AutomationProperties.LiveSetting` |
| App tests run in `Harness` against the accessibility snapshot through the host's paths | Tests need state the snapshot does not expose, or IME and the system clipboard | Concepts |
| Access keys are one-character KeyTips; the first match in tree order wins | An app needs more than 36 targets in a layer, or underlined mnemonics | WinUI access keys: a duplicate invokes the first, without cycling. Scope: WinUI's multi-character keys (Alt, B, R) |
| Producers are app-side (`samples/ui/maxcpu`): one `spawn` of a wait in flight gives backpressure | A second app repeats the pattern with the same rules | Concepts |
| `drawing` (portable, small `Draw`) and `canvas` (full Windows session) both stay; so do `popup` and `popup_with` | One of each pair loses its last user | Concepts |
| `on_set_value` is on every frame and sets a declared `range`; without it the range is read-only | An element needs a settable value that is not a range | Concepts |
| A split button is one focusable `Role::SplitButton` element: Space and Enter run the primary action, F4 and Alt+Down open the menu, and UIA invokes or toggles it and expands it. Its primary part and chevron are pointer-only. An atomic element holding a popup is expanded while it is open, with the content beside it | A split button needs its parts focusable or exposed separately | WinUI `SplitButton` and `ToggleSplitButton` |
| A combo box opens with F4 and Alt+Down and closes with Alt+Up; a button holding a menu opens with Space and Enter only. Alt with other keys reaches handlers, not the built-in keys | An app needs F4 on its own popup anchors | WinUI `ComboBox` and `DropDownButton` |
| Ctrl+Alt key presses do nothing; AltGr characters still type | A layout needs Ctrl+Alt shortcuts | WinUI `TextBox` and accelerators |
| In a dialog, Left and Right move between the buttons without wrapping; Up and Down do nothing, and Tab stays inside | Dialog content needs arrow navigation it cannot declare | WinUI `ContentDialog` |
| Indeterminate progress is a `drawing` using `Draw::elapsed` and `request_frame` | A control needs time-driven motion a drawing cannot paint, such as moving children | Concepts |
| `Draw::request_frame_at` uses the window's earliest paint request and the existing deadline timer. Input, fades and immediate frame requests can paint sooner. Pulse at 30 Hz took 211 M process cycles/s versus 240 with timer messages rebuilding the view and 504 at display rate | A drawing needs work independent of whether it is painted | Concepts |
| An animation frame arranges again only the nodes that requested it, layouts and gliding viewports, in the bounds they have, without measuring; content they build lays the window out again. Fades and drawings only paint again. A full layout cost about 2 ms of each frame beside a 70x70 grid | A motion needs to change an element's size | Concepts |
| A tree row reads its `TreeItem` from `ViewContext::tree_item` | A row needs tree facts the list does not compute | Concepts |
| A cell holding only text is atomic and named by it | A cell's label needs its own text pattern or links | Accepted: Explorer's details cells are also childless, but named by their column with the text as their value |
| A password field is a `TextField` option; UIA reads its masks with `IsPassword` | Assistive technology users expect no text pattern on password fields | WinUI `PasswordBox`: Value and Text patterns, `IsPassword`, and Value reads masks |
| A pointer-only stack (`focusable(false)`) has no role unless it declares one | Most app pointer-only stacks turn out to be buttons | WinUI: a `Border` with pointer handlers has no automation peer |
| Window limits and frame options are `Window` builders, live like titles; `size` and `placement` are creation-only | Frame options (owner, tool window, no resize) grow a long builder list; group them then | Concepts |
| `Application` keeps only the title, size, and placement of the window it creates when the view declares none; size limits and frame options need `window(content)`, so there is one place for each | Most one-window apps declare a window only for its limits | Concepts |
| Title bars follow the appearance (`DWMWA_USE_IMMERSIVE_DARK_MODE`) with system caption colors; there is no caption color | An app needs a branded title bar | WinUI windows with the default title bar |
| Severity colors are theme roles, not app tokens | Apps can define their own color roles and no stock control uses these | WinUI `SystemFillColorCritical` and siblings |
| No app-defined color roles; apps choose fixed colors, adaptive colors or stock roles | An app repeats the same per-mode `Rgba` in several controls | Concepts |
| `Theme::appearance` (`System`, `Light`, `Dark`) chooses the palette and title bars | Apps need appearance per window | WinUI `Application.RequestedTheme` |
| `Metrics::font_family` is `&'static str`; so is a field's `TextField::font`, which replaces it for the text and placeholder | Apps load fonts at run time | Scope |
| Editing state (caret, selection, undo, composition, motions, the `Document`) stays in the `text_input` primitive, as the list keeps its offset and selection; moving it to `controls/` needs per-control retained state that composites do not have, and an app-held state per field would burden every form. Apps use the caret and selection through `on_select`, `select_text`, and `replace_text`, as the editor and code view find, replace, and report line and column | A second editor repeats the field's editing logic, or an app needs a caret or selection the field does not draw | Concepts |
| Field chrome is declared on the editing primitive (`text_input`'s `style`, `hover`, `focused`, `disabled`, `corner_radius`, `padding_xy`) and `text_field`, `text_area`, and the public recipe `text_control` set it; the chrome is boxed on the field's data and does not grow `Style` or `StackProps` | A field needs chrome a `Style` cannot express, or a text control must wrap its field in stacks | Concepts |
| Field padding is two `Metric` roles (`FieldPaddingX`, `FieldPaddingY`), separate from control padding as in WinUI | A style needs fields padded like buttons | WinUI `TextControlThemePadding` |
| Disabled beats focused in a field's chrome; a focused field ignores hover | A field needs another precedence | WinUI `CTextBoxBase::UpdateVisualState`: Disabled, Focused, PointerOver, Normal |
| `text_field`'s control-height minimum is a frame `min_height`, so it holds against a smaller fixed height, as WinUI's `MinHeight` does | Apps size stock fields below the control height and forget `min_height(0.0)` | WinUI `MinHeight` |
| A field's color and highlight runs are a paint-time query (`TextField::runs`, a `Builder` over the visible model range), not a declared list, so the view does not rebuild runs for text it does not show | A run source needs to know about scrolling or layout beyond the asked range | Concepts |
| Runs change color and fill only, never font, weight, or size, so they do not reshape; later runs win; the selection draws over them; a password field ignores them | A code view needs bold or italic tokens; those would be spans that reshape | Scope: WinUI `RichEditBox` formats per range |
| UIA text ranges report no run attributes (foreground, background) | A screen reader user needs syntax or highlight colors read out | Scope |
| The focus ring and scroll bars are kernel chrome with the same geometry in every theme, colored by roles, as are a field's focused bottom stroke (2, as WinUI's `TextControlBorderThemeThicknessFocused`, colored by the declared `focused` style) and the selection pill's 3 by 16 geometry | A style needs another focus indicator or scroll bar; prefer a hook over more tokens | WinUI `TextControlBorderThemeThicknessFocused` |
| List row chrome is declared on the list primitive (`row_hover`, `selected_row`, `selected_row_hover`, `selection_indicator`), as WinUI's `ListViewItemPresenter` brushes; rows stay app elements with no wrapper node, and `cx.list` declares the Fluent roles | A row needs chrome a `Style` cannot express, or row states need fades | WinUI `ListViewItemPresenter` |
| Text colors without a declaration are roles: links `AccentText`, `AccentTextHover`, and `AccentTextPressed`, as WinUI's hyperlinks; disabled text `TextDisabled`, which a disabled style overrides; a field's selection `Accent` and `TextOnAccent`, or the inactive selection roles without focus; the caret `Text` | An app needs per-control selection or caret colors, as WinUI's `SelectionHighlightColor` | WinUI hyperlink and selection brushes; WinUI `TextBox` draws its caret in the theme's text color, not its `Foreground` |
| The caret, word moves, and UIA characters use one segmentation: grapheme clusters from the platform's ICU, windowed by `Rope::graphemes`; DirectWrite clusters, which join ligatures, are not a unit. An ICU failure panics, as other native failures do | Windows moves the caret over a unit graphemes split, or ICU shows in a keystroke profile | WinUI `TextBox`: the caret stops between the letters of "office" in Calibri, and `FindText` matches inside a grapheme |
| Themes recolor and resize stock chrome through the palette and metrics roles; apps define no roles of their own. No stock control or sample needs a color that no role names | An app needs a color no role names | Concepts |
| Apps can build the `tooltip` and `key_tip` recipes but cannot replace the ones a window shows; a theme resizes and recolors them, not reshapes them (elevation, padding, an icon) | An app needs a tooltip or key tip that roles cannot express | Scope: WinUI restyles `ToolTip` |
| Composites keep no state of their own; what one needs across views lives in the component that declares it. A paint-time query that caches, as the code sample's lexer states behind `TextField::runs`, uses interior mutability in that component, and a panic there is a panic at paint | A stock control needs per-instance state an app should not hold, as editing does, or two apps repeat the same cache | Concepts |
| A tree list has one expand handler, `List::on_expand`, for keys, UIA, and elements in its rows through `ViewContext::expand_row`, as WinUI's `TreeView` raises one `Expanding` and `Collapsed` for the chevron, keys, and automation | A row needs to expand something the list does not show | WinUI `TreeView` |
| Font sizes are four `Metric` roles from the WinUI type ramp; weight stays per span | A style needs a weight per step, or apps need the other ramp steps | WinUI type ramp |
| List row heights take a `Metric`; samples use `ControlHeight` | A style needs rows taller or shorter than its controls | Concepts |
| A row's content is clipped to the row, with no debug assertion when it is taller: the system text size enlarges content legitimately, so an assertion would fire on an accessibility setting | Apps ship rows clipped at the default text size | Concepts |
| No `ViewContext` accessor for the metrics; an app reads the theme it owns | A child component or control library needs a value derived from the metrics | Concepts |
| The table's cell padding and gap are fixed at 12 | A dense table needs tighter columns | Accepted: Explorer's details view leaves about 14 between columns |
| `Theme` is about 1.6 KB and is not behind an `Rc` | Theme switches show up in a profile | Concepts |
| `Theme`, `Metrics`, and `Palette` keep public fields; apps start from a stock value with `..Theme::FLUENT`, so new fields break no such literal. `#[non_exhaustive]` would forbid that outside the crate | Apps write whole literals, or a field needs checking when set | Concepts |
| The host keeps Alt and F10 releases from the system menu | Users miss Alt, Space from a window without access keys | WinUI windows, with or without access keys |
| Menu bar titles take `impl Into<MenuItem>` to carry an access key | A title needs more than its text and frame | Concepts |
| Shadows are a general `Stack::elevation` drawn by the Direct2D shadow effect each paint | Shadow cost shows up in a profile, or a control needs a non-rectangular or colored shadow | Concepts |
| A drawing keeps its resources while declared, painted or not, as Win2D keeps a control's resources while it is loaded | Off-screen drawings' memory shows up in a profile | Win2D |
| Column resize from the keyboard and UIA is `Framed::on_set_width`: Ctrl+Left/Right and UIA Transform `Resize` | Users find Ctrl+arrows undiscoverable or conflicting, or an element needs a height too | Accepted: Explorer's header has neither; its Ctrl+Right moves focus |

The WinUI and Explorer bases above were observed on Windows App SDK 2.6.4 and Windows 11. These
user-visible decisions could not be compared, so each is a deviation without evidence until it is:

| Decision | Why not |
| --- | --- |
| A stack not painted in the previous frame shows its state without a fade | WinUI's transition ends before a scroll out and back can be captured |
| An app text request cancels the field's IME composition (`CPS_CANCEL`) | Injected keys do not turn the IME on; compare a native edit control first |

Windows: declared like popups and reconciled by key, one UI thread and loop for all. Dialogs are
in-window modal overlays; owned windows are not built. System file dialogs run on their own STA
threads, so a nested modal loop never stalls the UI thread. Nested modal loops in application code
do not reenter it: input is queued while the driver is borrowed and applied in order afterwards.
Pre-show configuration is declared, never applied through a native handle. Tasks, deadlines, and
animation keep running in the system's move, size, and menu loops, as a WinUI window keeps
rendering while dragged.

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
| Per-update cost follows view size, not the change | ui-compare dashboard: one changed label costs about 70% of 125; 3.5 ms per update for 2,600 elements | Not needed yet; decide a subtree boundary with explicit inputs before the public API settles |
| Animation frames paint the whole window | A panel beside a 70x70 grid spends about 7 ms painting on WARP. In a hardware experiment a single damage rectangle saved 18-21% of drawing through submission cycles beside a process table, 3-10% on Pulse Performance and cost more on a lone plot | Revisit damage for sustained local animation beside expensive static content, not plots spread across the window |
| Editing is about 18% of the core | `field.rs`, `document.rs`, `rope.rs`, `session.rs`, `ui/text.rs`, `access/text.rs` | Step 6 kept it in the `text_input` primitive and opened chrome, runs, and font around it; an app-owned editor would need the drafted label caret and input client |
| Paint cost follows the tree, not the view | ui-compare dashboard: skipping nodes outside the clip cut streaming CPU from 114 to 81 ms/s (GPUI 84). Paint skips a node whose `Node::ink`, computed in arrange from bounds, rings, shadows, glyph bounds, and children within their clips, is out of view. Glyph bounds take one DirectWrite metrics call per glyph run, cached per label layout. `GetOverhangMetrics` is cheaper but measures from the layout box, which is unbounded | Hit targets and popups still walk the whole tree each frame, and arrange computes ink for every changed label, off screen included. Measure each before changing it; revisit overhang metrics if layouts get finite boxes for another reason or ink shows in a profile |
| The platform seam has one implementation | `Platform` is about 30 methods; window policy (title bar appearance, styles, placement) is in the Windows backend | A throwaway second backend (wgpu with a shaping crate) before the Mac; record every core change it forces, and move window policy into the driver when it repeats there |

## Evidence

Release builds at 144 DPI on a quiet machine. These are application measurements, not
isolated library costs. Contacts builds visible rows in windows-ui and declares all 10,000
items in Reactor. The text measurements cover different stages of opening and editing.

| Workload | windows-ui | Comparison |
| --- | --- | --- |
| Contacts, 10k rows (`samples/ui/contacts` vs Reactor) | Startup 0.3 s, 52 MB, filter under 8 ms CPU per key | Reactor 1.2-1.4 s, 258-283 MB, about 95 ms |
| Stock grid, 4900 labels, 10% change per 33 ms | About 17 ms UI-thread CPU per update | GPUI 16.6 ms, Reactor 55.1 ms |
| Text area, 10 MB prose | Layout 347 ms, keystroke 8 ms, resize 9-13 ms | Zed resize about 1.5 s CPU; WinUI `TextBox` startup 8.8-10.5 s |
| Task Manager Processes, 600 samples at 1 ms | 1.5-1.7 s CPU, 50 MB | Reactor 14.0-14.5 s, 134-136 MB |

Quality baseline (ui-compare workloads, medians): stock grid 1.9-2.1 s, graphs 1.0-1.1 s, table
content 214-246 ms and wheel 18 ms, editor 20 MB content 238-275 ms, key 18-19 ms, private memory
188 MB, dashboard streaming 78-84 ms/s shown and 34-41 ms/s hidden. Run-to-run ranges are about
10%, except editor CPU in its first 5 s, which ranges 5.0-7.2 s within one session.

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
- The host's handling of a failed render on resize and of brush creation has no headless test.
- No test catches a wake that never rearms: in the live case other messages run turns anyway.
- An unwrapped document's width may grow while idle as background batches measure more lines;
  confirm on a 20 MB document.

Public API review:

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
A field without a `TextSession` keeps its state only while declared. An expander builds its
content while collapsed.
No per-corner radii or clipping to a rounded outline, no label weight builder (bold needs a span),
and a text field cannot hold adornments such as spin buttons. Each message batch rebuilds the
whole view and the visible rows; measure a subtree boundary with explicit inputs before adding
caching. Except for caret blink, a dense full frame costs about 1.3 ms of CPU at 1280x800
and 2.3 ms at 4K. Theme font names and icon code points are Windows strings. Images use linear
interpolation; no animated GIF, EXIF orientation, color management, or SVG, and images and
canvases over the device's maximum bitmap size are not drawn.