# Copilot Instructions for windows-rs

Read this file at the start of every session. It contains the essential commands, conventions, and
architecture knowledge needed to work on this repository.

## Workflow

Do not create git commits automatically. The maintainer reviews all changes first and handles
commits manually. Make changes locally, run fmt/clippy/tests to verify, and report back.

### Reactor and Canvas reliability gates

Treat reliability work as a sequence of small contracts, not a broad cleanup or rewrite. A fast
demo, a green suite, and a review with no findings do not establish an untested contract.

1. **Define the claim before implementation.** State the observable behavior, failure behavior,
   and non-goals. Trace it through callers, queues, native calls, completion, and teardown,
   including unchanged code. Distinguish input delivery, drawing completion, swap-chain submission,
   and physical display. Do not use evidence from one stage to claim another.
2. **Make the claim falsifiable.** For a fix, reproduce the defect before changing production code.
   For a new contract, identify a violation the test must detect. Exercise failures at the layer
   that produces them: returning an error from a draw callback does not test Direct2D `EndDraw`.
   Use focused state/WARP tests for deterministic logic and `test-reactor` fixtures for native
   input, completion, and lifetime contracts. Do not add public test-only APIs or separate runners.
3. **Preserve failing conditions.** Do not make a failure disappear by adding pointer movement,
   changing focus, waiting longer, retrying, or weakening an assertion. A fixture correction needs
   evidence that its setup, rather than the product contract, was wrong. A narrower passing case
   does not resolve the original failure; retain its reproduction in a fixture or focused issue.
   Synchronize on the relevant completion, not elapsed time or successful `SendInput`.
4. **Fix one owning layer before expanding scope.** Do not combine unresolved runtime guarantees
   with sample replacement, API growth, or presentation tuning. Keep independently useful fixes
   separable. Do not revive shelved ownership wrappers, transactional emulation, or crate splits
   without evidence that they remove the demonstrated failure mechanism.
5. **Validate the actual configuration.** Before PR readiness, run the applicable workflow's
   toolchain, flags, feature combinations, and commands on the final code. In particular, follow
   `.github/workflows/reactor.yml`: nightly or feature-unified Clippy is not a substitute for its
   isolated stable checks. Run the default `test-reactor` suite with its COM diagnostics for
   native runtime changes. Report unavailable checks, ignored cases, and toolchain differences.
6. **Review the guarantee, not the test count.** Before recommending a runtime/API change for PR,
   obtain an independent review of the final diff and failure evidence. Give the reviewer the
   contract, assumptions, and unresolved observations, not a desired verdict. Check which defects
   could still pass the tests. If independent review is unavailable, report it as pending.
   Reconcile external findings before recommending merge.

A known defect in the claimed path blocks readiness for that path. A Reactor-only reproduction is
not proof of a WinUI defect; preserve the exact conditions and compare a minimal native reproduction
before assigning ownership. Do not replace a failing contract with a timing workaround.

Report what is verified, what failed, and what remains unverified. Do not call the whole framework
"solid", "hardened", or "ready" from a bounded result. Once a contract has its regression, fix,
validation, and review, stop expanding it and deliver that change. More tests, agents, benchmarks,
or speculative refactoring are not substitutes for closing the specific failure.

## Repository Layout

Cargo workspace (`resolver = "3"`). Members are globbed from:

- `crates/libs/*` - the published/library crates (`windows`, `windows-sys`, `windows-core`, plus
  `windows-bindgen`, `metadata`, `rdl`, and the newer `reactor`/`canvas`/`text`/`webview`/`window`
  crates).
  See `docs/readme.md` for the categorized index and each crate's `readme.md` for getting started.
- `crates/tools/*` - code generators and CI helpers, run via `cargo run -p tool-*`.
- `crates/tests/*/*` - test crates; `crates/tests/libs/<crate>` mirrors each library crate. Check
  its `Cargo.toml` for the package name, such as `test_clang` or `test-reactor`.
- `crates/samples/*/*` - runnable examples.

The crates fall into rough groups (see `docs/readme.md` for the authoritative list): core & errors
(`windows-core`, `windows-result`, `windows-strings`); values & collections (`numerics`,
`collections`, `reference`, `time`); async & threading (`future`, `threading`); system services
(`registry`, `services`, `version`); COM macros & linking (`implement`, `interface`, `link`); UI &
graphics (`reactor`, `canvas`, `text`, `webview`, `window`, `animation`, `reactor-setup`);
codegen & metadata tooling (`bindgen`, `metadata`, `rdl`, `cppwinrt`); and the full API projection
(`windows`, `windows-sys`).

## Before Finalizing Changes

```sh
cargo fmt --all
```

CI enforces rustfmt. Always format before finalizing changes. On Windows, the workspace-wide
command may exceed the process command-line limit; use `cargo fmt -p <crate>` for each affected
crate instead.

## Build & Test Commands

### Core crates

```sh
cargo check -p windows-core --quiet
cargo check -p windows --quiet
cargo clippy -p <crate> --all-targets
cargo test -p <crate>

# Run a single test by name filter
cargo test -p <crate> <test_name_substring>
```

CI sets `RUSTFLAGS: -D warnings`, so any warning fails the build. Workspace-wide lints are
configured in the root `Cargo.toml` (`[workspace.lints]`) - clippy lints like
`uninlined_format_args`, `redundant_clone`, and `semicolon_if_nothing_returned` are promoted to
warnings and therefore enforced.

### Reactor

```sh
# Refresh WinUI metadata after changing Windows App SDK or WebView2 pins
cargo run -p tool-reactor-metadata --quiet

# Regenerate Reactor code after editing schema.toml or tool-reactor source
cargo run -p tool-reactor --quiet

# Regenerate bindings (after editing filter .txt files)
cargo run -p tool-bindings --quiet

# Verify reactor compiles
cargo check -p windows-reactor --quiet

# Unit tests (headless, fast)
cargo test -p windows-reactor --quiet

# Public API tests (x64 interactive desktop; Cargo deploys the runtime)
cargo test -p test-reactor
cargo test -p test-reactor --test ui window::

# Clippy
cargo clippy -p windows-reactor --all-targets
```

### Canvas

```sh
cargo check -p windows-canvas --quiet
cargo test -p windows-canvas --quiet
cargo clippy -p windows-canvas --all-targets
```

### Text

```sh
cargo check -p windows-text --quiet
cargo test -p test_text --quiet
cargo clippy -p windows-text -p test_text --all-targets
```

### Full workspace

```sh
cargo run -p tool-clippy-all    # runs clippy across all crates
```

## Code Generation Pipeline

**Never hand-edit generated files.** Generated outputs are committed, and CI fails if regenerating
produces a diff (the `gen` workflow runs each `cargo run -p tool-*` and rejects any change; the
`test` workflow likewise fails if tests modify tracked files). After editing generators or filters,
re-run the tool and leave the generated changes with the source changes for review.

For behavior-preserving generator refactors, regenerated output should remain unchanged. Review
intentional output changes against focused fixtures rather than treating every diff as a failure.

The core `windows` / `windows-sys` crates are generated from Windows metadata (`.winmd`) via
`windows-bindgen` (driven by `tool-package`). `windows-metadata` and `windows-rdl` support
reading/authoring that metadata. The reactor / canvas / webview pipelines layer on top:

1. **`tool-reactor-metadata`** - refreshes committed WinUI / Windows App SDK / WebView2 `.winmd`
   metadata and generates `extras.winmd`.

2. **`tool-reactor`** - reads `crates/tools/reactor/src/schema.toml` plus the shared WinUI
   metadata -> generates Reactor declarations, native projection code, the Reactor native
   bindings, and the canvas Reactor bridge bindings.

3. **`tool-bindings`** - reads filter `.txt` files from `crates/tools/bindings/src/` -> runs
   `windows-bindgen` -> generates `bindings.rs` in each crate:
   - `crates/libs/canvas/src/bindings.rs` (from `canvas.txt`)
   - `crates/libs/text/src/bindings.rs` (from `text.txt`)
   - `crates/libs/time/src/bindings.rs`, `numerics`, `reference`, etc.

4. **`tool-package`** - generates the published `windows` and `windows-sys` package crates using
   `--package` mode (per-namespace files + Cargo.toml features) from the pinned metadata in
   `crates/tools/package/compat`. That metadata carries the older Win32metadata attributes, so
   bindgen applies its legacy rules and the output stays close to `windows` 0.62 and
   `windows-sys` 0.61 while depending on the latest `windows-core` and companion crates. The
   hand-written `crates/libs/windows/src/extensions` are not regenerated.

After regenerating, verify: `cargo check -p <affected-crate> --quiet`.

## Key Architecture Facts

### Crate relationships

- `windows-core` is the foundation - almost everything depends on it.
- `windows` is the umbrella crate that re-exports from `windows-core`, `windows-numerics`,
  `windows-time`, `windows-collections`, `windows-reference`, etc.
- `windows-reactor` depends on `windows-core` (not `windows`) and uses bindgen's default minimal
  bindings.
- `windows-canvas` similarly uses minimal bindings for D2D/DXGI/WIC.
- `windows-text` wraps DirectWrite fonts and text layout with its own minimal bindings. Canvas
  depends on it, re-exports its text types and `Rect`, and casts with `to_interface` to its own
  `IDWriteTextFormat`/`IDWriteTextLayout` bindings for Direct2D calls. Text positions in the public
  API are UTF-8 byte offsets.
- `windows-animation` wraps Win32 UIAnimation Manager COM APIs.

### Reactor architecture

- WinUI backend ownership is split across `crates/libs/reactor/src/native/winui/mod.rs` and
  `crates/libs/reactor/src/native/winui/`.
- The TOML config (`crates/tools/reactor/src/schema.toml`) declares WinUI controls. Keys are WinUI
  metadata names; the tool infers types, setter patterns, and event handlers from `.winmd` files.
- COM casts: classes Deref to their default interface (zero-cost). Only cast to non-default parent
  interfaces. The `Param` trait handles parent-class conversions automatically.

### Reactor architectural decisions

Read these decisions before proposing another redesign. Shelving code or starting a new session
does not reset the conclusions. Reopening a direction requires naming the changed premise and a
bounded experiment that can disprove the claimed improvement.

- **Construction-once WinUI replacement: shelved, not adopted.** The scoped native-owned editor
  hid weak references, subscription lists, and explicit row refreshes, but added ownership,
  binding, and row-adapter machinery. It did not demonstrate lower total application-plus-library
  complexity. Revisit only with a representative workload that reduces total obligations, not
  just the visible application or wrapper size.
- **Optimistic scalar reconciliation: shelved, not adopted.** Comparing declarations alone misses
  normalization back to the previous model value. The experiment needed explicit writes and
  application guards against native event echoes; passing headless tests did not establish native
  editing behavior. Do not revive it without resolving same-value normalization, callback delivery,
  caret/selection, and IME obligations without application repair logic.
- **List-control replacement is not a general reliability fix.** In the closed #5380
  investigation, top-of-list cases passed while nonzero-scroll resets jumped; granular updates
  traded reset behavior for per-item notification cost. Native reorder also separated item keys
  from source indices and container leases. Preserve these distinctions in any replacement.
  Compare the same workload, including nonzero scroll and churn; do not transfer readiness claims
  from a discarded branch to the current implementation.
- **Subscription-owned event lifetime: preserve when porting.** The experimental
  `NativeSubscription` owns the lifetime token; queued and deferred occurrences hold only weak
  references. Callback replacement preserves the subscription; removal or owner destruction
  expires its occurrences. This makes cancellation follow ownership instead of depending solely
  on every teardown path remembering to clear queues. Preserve both sides of this contract when
  assessing the change independently of the custom control.
- **Canvas process table: specialized control, not a backend replacement.** The experimental
  viewport-sized surface avoids native row containers and has promising manual visual/input
  results. That does not establish failure-path correctness, input-to-pixel latency, or a complete
  control toolkit. Keep its missing accessibility and input capabilities explicit. An owned
  Direct3D backend remains unproven: rendering/text primitives do not settle editing, IME, focus,
  or accessibility.
- **windows-ui: adopted direction, experimental.** A Reactor-style toolkit that draws its own
  controls with Canvas and windows-text instead of hosting WinUI. Changed premise: dense workloads
  showed WinUI layout and per-element rendering, not Reactor or ABI calls, dominate Reactor's
  cost, and each Reactor control accumulated workarounds without becoming reliable. Same-app
  measurements favor it by 4x or more on startup, memory, and CPU (see the windows-ui section).
  Reopen Reactor-first only if accessibility or text editing cannot be built without the same
  workaround growth. Plan, rules, and progress live in the windows-ui section below.
When an experiment ends, update its decision, evidence, limitations, and reopening condition here
before shelving or replacing it. Keep executable regressions in the owning test crate and unresolved
reproductions in Focused Investigations or focused issues. Preserve the resulting invariant after
removing a resolved investigation; do not rely on chat history or local stashes as the only record.
Keep this section to current decisions, not a chronological account of rewrites.

### Canvas architecture

- Canvas wraps D2D/DXGI behind safe Rust types (`GpuDevice`, `SwapChain`, `DrawingSession`,
  `PathBuilder`).
- `animated_canvas()` (reactor feature) renders on UI thread via `CompositionTarget::Rendering`.
- Device-lost recovery is automatic.
- Owned drawing sessions retain the complete `EndDraw` result until the owner checks it.
  `SwapChain::present` must reject failed drawing before calling DXGI; `RenderTarget::draw` must
  report deferred errors. Native `EndDraw` device loss takes precedence; otherwise callback
  device-loss errors are preserved. Borrowed sessions leave draw completion to their caller.
  Preserve the native-error regressions in `test_canvas` and the Canvas error-path fixture in
  `test-reactor`; a successful draw closure is not completion.
- `Canvas::on_submitted` runs only after successful drawing and swap-chain submission, outside the
  render-state borrow. Publish prepared hit-test geometry there and resolve it in routed pointer
  callbacks before queuing messages. Changing pointer delivery mode replaces the callback, not the
  subscription: queued occurrences retain their original callbacks. Test replacement before removal
  or teardown, which cancel pending occurrences and can mask a replacement bug. Preserve
  the native submitted-input and routing fixtures described in the `test-reactor` README; neither
  submission nor their injected callback device loss proves physical display or native removal.

### windows-ui

`crates/libs/ui` (unpublished, branch `ui-experiment`) is treated as a potential product but kept
experimental so the design can change quickly. It is Windows-first, not Windows-only, and stays in
windows-rs. Samples are in `crates/samples/ui`. This section is the plan tracker: update the status
and roadmap as milestones land, and keep it to current state rather than a history.

Design rules:

- Component/update/view with messages; declarations are diffed into a retained tree by key and
  position. Nodes own focus, caret, selection, scroll offset, and popup open state. A component
  holds child components as plain fields and owns their state and tasks: `ViewContext::child` (a
  path to the child's state and a message map) and `Context::child` (the map) give the child its own
  contexts, and the map can route a child's message to the parent or a sibling. Rows of a child's
  list find the child through that path, so they build from its state during layout. The gallery
  sample is the proof: four panels with their own messages and tasks, one parent `update` of four
  lines.
- Controls are composites of public styled stacks and labels (`src/controls/`, one file per
  control). A new control touches one file and no internal match sites; do not add built-in node
  kinds for controls. `tests/controls.rs` compiles `src/controls` outside the crate, so a control
  that reaches a private field or function fails the build (a submenu moves its item's key to its
  popup with `Frame::take_key`). Theme color roles resolve at paint time; a stack with a click
  handler gives its subtree a shared interaction state.
- Layout rounding follows WinUI's `UseLayoutRounding`: padding, spacing, `Fill` shares
  (cumulative rounding), and centering offsets are whole device pixels in both measure and
  arrange; desired sizes round up; edges snap. Arranged widths then equal measured widths, so text
  is not re-wrapped narrower. `Fixed` and minimum sizes are kept when the parent has less room and
  clipped to the parent's slot (`Node::clip`: paint, hit targets, and UIA visible bounds). A `Fill`
  child whose share is below its minimum keeps the minimum and the others share the rest
  (`Fit::fill_shares`, the same in measure and arrange), as WinUI star sizing does.
  A label clips its text only when the layout is larger than the label, as WinUI does, so glyph
  ink that overhangs a layout that fits (italics) is drawn.
- Input hit-tests the last submitted geometry. A list press records the drawn row's key and selects
  that key's current index (`Ui::current_row`), since the model can change first. Scroll views clip
  paint and hit targets, take the wheel innermost-first until a view reaches its end, and reveal
  keyboard focus. Scroll views are vertical; a list also scrolls horizontally when its pinned
  header (`List::header`, children[0], tab stops before the rows) is wider than the list. Header
  and rows share `offset_x`; a horizontal bar under the rows takes space, the vertical bar spans
  only the rows. Shift+wheel and `WM_MOUSEHWHEEL` (sign flipped, `SPI_GETWHEELSCROLLCHARS`) and
  Left/Right on a focused list scroll horizontally; revealing a rect that spans the viewport (a
  row) keeps `offset_x`. A popup's anchor toggles it; an invoked item, Escape, an outside press, or
  deactivation closes it; its content draws over everything and only the topmost popup takes input
  and Tab/arrow focus. Content is built only while open (`popup_with`; `popup` takes it built), so a
  closed ComboBox does not declare its options.
- A context popup (`Popup::context`, used by `context_menu`) opens on `Event::ContextMenu` instead
  of anchor invocation: the host forwards `WM_CONTEXTMENU` (secondary click, Shift+F10, Menu key;
  `WM_KEYUP` gets default processing for the Menu key). A pointer request opens the innermost
  enabled region under the point in the topmost layer and places the content at the point; over a
  list row it first focuses the list and selects the row, as Explorer and Task Manager do. A
  request outside an open popup only closes it, as a press does. A key request opens the innermost
  region holding focus, below the focused element, unless focus is in a popup's content. The
  placement is passed when the popup opens (`PopupState::at`). Its anchor does not report
  expand/collapse. `menu` and `context_menu` build menus from `menu_item` (shortcut text, icon,
  check) and `menu_separator`; items are named by their text alone. Shortcut text only displays:
  bind keys outside the menu, whose content exists only while open.
- `Popup::beside` places content to the anchor's right (left when there is more room there), tops
  aligned; `MenuItem::submenu` uses it. Right opens a side popup from its anchor and Left closes
  the topmost side popup; invoking a submenu item toggles only the submenu, since only the
  innermost popup around an anchor responds. A press on the parent menu closes only the submenu
  (the press reaches only the topmost layer). Submenus do not open on hover.
- `menu_bar` is a `Roving::Menus` row of popup anchors (`Role::MenuBar`): one Tab stop, Left/Right
  move, Down opens. With one of its menus open, Left/Right (after submenus) and hovering another
  title switch menus (`Input::switch_menu`: focus moves to the title before the old menu closes, so
  the new menu restores to its own title). Hover switching takes the topmost target at the point;
  the open menu or a popup layer above it there hides the bar. A press in progress does not switch.
- The text field is controlled: the declaration decides the value, a rejected edit restores text and
  caret and drops its undo step, and a value the app changed after an edit, undo, or redo joins the
  last undo step and the next redo step, so history stays consistent with the text. Text offsets are
  UTF-8 bytes. IME uses IMM32 inline composition.
- Text requests: `Context::select_text(target, range)` and `Context::replace_text(target, ranges,
  text)` are queued like `focus` and resolved after it, in order, once the view and layout are
  current (`Ui::resolve_requests`). A `TextTarget` is a tag (the first text field with it or inside
  it) or a `TextSession` (the field holding it, else dropped). An editor whose documents share one
  field must target the session: a later message in the batch can show another document under the
  same tag. They go through the field's edit path (`Ui::edit`), so a replacement is the user's edit:
  one undo step for every range (changes built from the end, so their offsets hold both ways),
  reported by `on_change` and rejected by the declaration like typing. Ranges out of order or
  overlapping are skipped and ranges already holding the text are left alone. Select reveals the
  whole range (`reveal_text`) without moving focus. `TextField::on_select` reports the selection
  once per batch for each field an edit touched, if it changed (`FieldState::reported`); a
  declaration that moves it is not reported, since the app caused it. An unfocused field paints a
  non-empty selection in `selection_inactive` roles, so a find bar's match stays visible.
- A field holds its text as a `Rope` (`rope.rs`): an `Arc` list of `Arc<str>` pieces of about 4 KB,
  so an edit copies only the pieces it touches and clones share the rest. Ropes made from one
  another compare by skipping shared pieces, which finds the edited range without an edit hint.
  `text_field`/`text_area` take `impl Into<Rope>` and `on_change` takes a `Callback<T>` for any
  `T: From<Rope>`, so short fields keep `String` models (one copy per edit) and large documents
  keep the `Rope` (the editor and bigtext samples). Keep it one storage type: a `String` app pays
  only at its boundary, and a rope under 8 KB is one piece.
- Time: `update` and `start` get a `Context` with `spawn` (future -> message, returns a `Task`;
  dropping it cancels the future and discards its result if still queued, checked at delivery since
  an earlier message in the batch may drop it) and `timer`; the free function `background` runs work
  on another thread, so a task can start it after a timer and deliver one message. Every delivered
  message rebuilds, lays out, and paints the view, so a cycle should deliver one message. The
  single-threaded executor in `task.rs` runs on a clock the host passes to `Ui::tick`; the core
  never reads the real clock, so tests use virtual instants. The Windows host ticks once at the
  start of each frame, before settling requests and drawing every window, and before drawing during
  the modal size loop; drawing itself does not tick. After settling, it calls `Ui::sync_blink` so a
  caret that a request or a new window moved blinks from its next deadline. It posts `WM_APP` from
  wakers to a message-only window that also owns the clipboard, so neither depends on a declared
  window. For `Ui::deadline` it sets a high-resolution waitable timer that the loop waits on with
  the message queue; window timers round to the 15.6 ms system tick and can fire early, and once it
  fires the host sets it again even for the same deadline. Drop removed futures outside executor
  borrows. A turn (`Ui::update`, `Ui::tick`) delivers the queued messages, polls the tasks ready at
  its start once, and delivers their messages; work raised meanwhile waits for the next turn and
  `Ui::busy` makes the host render again after pending input, so a self-waking task or message chain
  cannot starve input or drawing.
- The Windows backend owns its window class, window procedure, and frame loop
  (`backend/windows/window.rs`), not windows-window: the host receives messages from
  `WM_NCCREATE`, and the loop renders after every message. It waits with
  `MsgWaitForMultipleObjectsEx(QS_ALLINPUT)` because `GetMessageW` handles messages sent from
  other threads (the theme's `WM_SETTINGCHANGE` "ImmersiveColorSet") without returning, so they
  would not be drawn until the next input. Messages a handler causes, such as `WM_SIZE` from
  `SetWindowPos`, get default processing rather than reentering the host. The loop ends when the
  app exits; `run` then destroys the remaining windows.
- Motion: caret blink (system rate, focused window, no selection, restarts on typing), wheel
  glides (150 ms ease-out toward a target; chaining uses targets; keyboard, scrollbar, and reveal
  moves are immediate and cancel it), and 83 ms state-style fades on stacks. Animations start at
  the next tick, not the event, and fades store only the from-state, so both ends follow live
  theme changes. The host follows the system animation setting and keeps presenting while
  `Ui::animating`; with animation off, everything is immediate.
- The platform contract is `src/backend/mod.rs`: `run`, `spawn_background`, a `TextSystem`,
  `TextLine`, and a `Surface` (fill, stroke, clip, text). Only `src/backend/windows` names
  Canvas, windows-text, windows-threading, or Win32; they are `cfg(windows)` dependencies. The
  Linux check in `no-default-features.yml` builds the core against the uninhabited
  `unsupported` backend.
- `drawing(callback)` paints with `Draw` (fills, strokes, ellipses, text) and is called on every
  paint while any part is visible. `Draw::request_frame` repaints without rebuilding the view or
  layout; it keeps `Ui::animating` true only while a drawing that asks is visible in a nonempty
  window. On Windows, `windows_ui::canvas::canvas` draws with a full `windows-canvas` session into
  a retained offscreen target on the window's device. It draws again only on a new declaration,
  `request_frame`, or a size, scale, or device change, and otherwise composites the last image.
  The core holds each drawing's backend resources as an opaque `Retained` slot; a paint that does
  not take them back, or a fully clipped drawing, drops them. `CanvasContext::color` resolves a
  theme role, and a palette change redraws the canvas. Draw many small plots in one canvas with
  batched paths rather than a canvas each: each canvas has its own target and Direct2D context.
- Lean on the platform text engine (DirectWrite, later CoreText) for shaping, wrapping, bidi,
  fallback, and rendering instead of reimplementing GPUI's line wrapper and glyph atlas. The
  retained tree is the layout cache.
- Layout is height-for-width: `measure` passes each node the width its parent can offer
  (vertical stacks their inner width; rows give non-`Fill` children what is left in order, then
  split the rest among `Fill` children as arrange does). Labels can `wrap`, `max_lines(n)` (wrap,
  ellipsis on the last line), or `ellipsis` (one trimmed line). A label keeps the layout it
  measured unless it is arranged narrower, so wrapping is not repeated with a slightly different
  width on the normal path.
- `grid()` places children in cells (`cell`, `cell_span`) of `Fixed`, `Auto`, and `Fill` column
  and row tracks. Columns are sized first: `Fixed`, then each `Auto` column from its single-span
  children against the room left, then spans that touch no `Fill` column (excess to the last
  `Auto` column spanned), then `Fill` columns share the rest. Rows then take their children's
  heights at those widths. With unbounded width, `Fill` columns size as `Auto`. Arrange recomputes
  columns only if the inner width changed. Children stretch in their cell unless `Fixed` and are
  clipped when they overflow it. Focus follows declaration order.
- `Label::span` appends styled text (bold, italic, underline, strikethrough, font, color). Fonts
  and decorations are set when shaping; span colors are theme roles resolved at paint and drawn
  as per-frame DirectWrite drawing effects (`TextLayout::set_drawing_effect` with a Canvas
  brush), cleared after drawing. Color-only changes do not reshape.
- `text_area(value)` shares the text field's state and editing. It wraps to its width and grows
  with its lines (at least three); put it in a `scroll_view` to bound its height. Enter inserts
  `\n`; paste and UIA SetValue turn CRLF and CR into `\n` (a single-line field takes the first
  line). Up/Down keep a sticky column, Home/End are per visual line, and PageUp/PageDown move by
  the enclosing scroll view's height and scroll it by the caret's move. The caret is downstream
  unless End or a pointer hit puts it at the end of a wrapped line (upstream). Edits reveal the
  caret through enclosing scroll views after layout. Trailing spaces hang past the wrap width, as
  DirectWrite lays them out.
- Text areas lay out a `Document` (`document.rs`): one DirectWrite layout per paragraph (split after
  each newline; CRLF is one break; the trailing empty line DirectWrite adds after a break is
  dropped). An edit reshapes only the paragraphs between the unchanged head and tail; paint, hit
  testing, and navigation touch only the paragraphs they need. Paint culls to the scroll view clip.
  A width change keeps paragraphs laid out as one line no wider than the new width. Others wrap
  without shaping: each wrapped paragraph keeps its break opportunities (`Line::segments`: the
  advance up to each break and of the whitespace after it, from DirectWrite cluster metrics) and
  breaks them greedily as DirectWrite does. This applies only when every line has the font's own
  line height, compared as `LineMetrics::height` since the difference of a line's bounds rounds far
  down a paragraph (a taller fallback font, as for Myanmar, depends on which line it lands on), no
  tab is present (its advance depends on its position) nor a vertical tab or form feed (each ends a
  line), and no segment is wider than the box (DirectWrite then breaks inside the word).
  Whitespace-only segments join the previous segment's trailing whitespace, since whitespace hangs.
  Those paragraphs are shaped again. A wrapped paragraph records the widths that make the same
  greedy comparisons (`Keeps`), and a chunk the widths all its paragraphs keep, so a resize
  (`Document::at_width`, before any edit is applied) shares whole chunks whose lines still fit and
  skips paragraphs whose breaks do not move. Debug builds check predicted breaks against each layout
  shaped on demand. Batches are split into runs of about 16 KB that at most 8 workers take in turn
  through `windows_threading::for_each`; beyond about 8, DirectWrite contention adds CPU without
  saving wall time. A wrapped paragraph of at least `LONG` (16 KB) is shaped in pieces of about
  `PIECE` (4 KB) and kept as soft paragraphs (`Shaped::continues`) that wrap and edit like one
  layout: pieces are cut only between a space and an ASCII letter after a space that follows an
  ASCII alphanumeric or closing punctuation (UAX #14 LB18 allows the break and LB14 does not forbid
  it; windows-ui sets no reading direction, and without right-to-left or Arabic number characters
  every character resolves left to right). The joined break opportunities are wrapped and cut again
  at line starts; each piece's tops are summed from its own first line, as its layout does. An edit
  reshapes only the pieces it reaches, and a piece is reused only if the characters on both sides of
  it, or the text's start or end, are unchanged; wrapping the joined paragraph stays O(n) per
  keystroke. Paragraphs with a tab, vertical tab, form feed, bidi control, right-to-left or Arabic
  number character, no such split point (CJK, minified text), or a piece that cannot rewrap (taller
  fallback lines, emergency breaks), and unwrapped fields, are shaped whole. A resize splits a whole
  long paragraph again where its new lines allow it. A large changed text is measured from the top:
  `Document::new` shapes about `FIRST` (64 KB, counting each paragraph as 80 bytes, since a
  paragraph costs about 2 us apart from its text) and estimates the rest from the measured height
  per byte; `Measured::end` is where the unmeasured text starts. While a field is pending, each
  `Ui::tick` measures one `BATCH` (256 KB by the same count, 7-8.5 ms on 8 workers for prose and
  logs alike) for the first pending field across all windows, so more fields or windows do not add
  work per frame, and lays out that window again; `Ui::animating` stays true. Measured paragraphs
  never move; only the estimate changes. Queries that reach unmeasured text (hit testing, paint,
  line moves, `lines`) measure up to it, so caret and text reveals lay out again when their field
  was pending. An edit on a pending document first measures past the change, so the unmeasured text
  is unchanged. A large change before a larger measured tail is shaped fully and keeps the tail, as
  before; otherwise the tail is measured again later. Dragging the scrollbar into the estimate
  measures up to it at once, and the thumb can jump; a UIA client and Ctrl+End measure everything. A
  batch of more than 256 paragraphs keeps only line metrics, and `Document::layout` shapes a
  released paragraph again on demand, keeping at most 256 layouts (oldest released first); a layout
  costs about 22 KB. Paragraphs are grouped in chunks of about 256 with chunk-relative offsets, so
  an edit rebuilds only the chunks it touches and shares the rest with the old document. Paragraph
  breaks are found by a byte scan of the rope's pieces, not per character.
- Undo steps record their replacements (coalesced typing extends the last insertion) and the
  selection to restore, not copies of the text. Replacing many ranges (`Context::replace_text`)
  and undoing or redoing it edit the rope in one pass (`Rope::edit`), sharing the pieces between
  the ranges: replacing 367k matches in 10 MB takes 28 ms, not 9 s of one `Rope::replace` each.
  A change that reaches text not measured yet measures the new text from the change instead of
  the old text past it. The caret then follows the last replacement, and revealing it measures
  the text up to it (about 0.6 s to the end of 10 MB).
- `TextSession` (`session.rs`) is an app-owned handle for a field's editing state (undo and redo,
  selection, scroll, and the laid-out `Document`), declared with `TextField::session`, so a document
  keeps it while no field shows it. Each declaration, the first field declaring a session holds it;
  later ones get fresh state and take over once the holder is gone. Before windows reconcile,
  `release_sessions` moves every held state and its nearest scroll view's offset into the slot
  (unmatched nodes drop after their siblings reconcile, so swaps need this first); the scroll view
  restores the offset after its children. Popup content has no enclosing scroll view, as for
  reveals. A kept layout is reused unless it showed a composition or was laid out for the other of
  single- and multi-line. The pre-pass releases list rows too (with no outer offset): reconciling a
  list clears `realized`, so the next layout declares every visible row again after the header and
  the rest of the view. A window without area (minimized) is not laid out, so its layout pass calls
  `reclaim_sessions` instead, which gives rows their state back unless a declared field took the
  session. Whenever a list reconciles its rows (after a view, a restore, or a scroll), its old rows
  release their sessions first, so each session goes to the first row declaring it. A scroll
  reconciles only that list: a row it brings into view takes a session only if no field still
  shown holds it, so scrolling never moves editing state away from a visible field. Reveals do
  nothing without area, since the geometry predates the view, and reveal only the painted band of
  a pinned header (the band itself if the target is outside it). Focusing a text area taller than
  a list or scroll view around it leaves the scroll where it is if part of the area shows through
  all of them (innermost first, a pinned header clipped to its painted band, stopping at popup
  content), and otherwise reveals its caret line, so focus after a switch keeps the restored
  offset. Composition, paint, and UIA caches stay with the field: switching state cancels the
  composition and bumps the field's generation, which `Ui::text_input` reports so the host sends
  `CPS_CANCEL`. An app value that changed while hidden applies as any declared change does (history
  clears).
- Fields select by unit: a double press selects a word (a run of whitespace or non-whitespace
  clusters, as for Ctrl+Left/Right, never crossing a newline), a triple press the logical line
  without its newline. Dragging or Shift+pressing then extends by that unit from the original
  unit; Shift+press extends a plain selection from its anchor. The Windows host counts presses
  (`GetMessageTime`, `GetDoubleClickTime`, `SM_CXDOUBLECLK`/`SM_CYDOUBLECLK`) because the window
  class has no `CS_DBLCLKS`; other backends report their native click count. Buttons ignore the
  count.
- `span(..).on_click(callback)` makes a link: underlined, in the `AccentText` roles unless the
  span sets a color. Each link's line rectangles are its hit targets, so the rest of the label
  does not take the pointer. Each link is a Tab stop (node id plus `Input::focused_link`); Enter
  invokes it, and a press invokes only on release over the same link. Wherever focus is set
  outside `input.rs` (popup open and restore), the link index must be set with it.
- `Ui::cursor` reports the pointer shape: I-beam over fields and while drag-selecting, hand over
  links, a pressable stack's `Stack::cursor` over it and while it is dragged, arrow elsewhere,
  `None` outside the window. The Windows host applies it on `WM_SETCURSOR` (client area only) and
  after input and frames, since `WM_SETCURSOR` precedes the move it belongs to and stops during
  capture. A stack with `focusable(false)` takes the pointer but not focus or a UIA role; pressing
  it leaves focus where it is.
- Accessibility (`accessibility` default feature): `src/access` builds a snapshot (roles, names,
  values, bounds, text) after each submitted frame, but only once a UIA client has asked; apps
  without a client pay nothing. The UIA provider in `backend/windows/uia` uses `implement_decl!` and
  posts actions to the UI thread as input: each queued action has its own `WM_ACCESS`, and each
  message applies one action, so actions stay in order with input deferred during a nested modal
  loop. `implement_decl!` objects have no `IRustObject`, so
  `cast_object_ref` is rejected at compile time; use a private interface. A scroll view is a pane
  with the Scroll pattern, as WinUI exposes a ScrollViewer, except inside a list, tab list, or combo
  box, whose items stay their children. Lists and scroll views take vertical percent, line, and page
  requests; lists, tab lists, and combo boxes support Selection; list rows report their position in
  the whole list. Every element supports ScrollItem, which scrolls enclosing lists and scroll views,
  as keyboard focus does. Reveals (ScrollIntoView on elements and text ranges) work on disabled
  elements. `GetSelection` returns only built rows, and ItemContainer and VirtualizedItem are not
  implemented: unrealized rows have no node ids until they are built. A row built already
  selected (End in a long list) raises ElementSelected only if its key differs from the selected
  row last built (`ListState::selected_key`), so scrolling back to it or moving rows above it is
  silent. High contrast reads `SPI_GETHIGHCONTRAST` and `GetSysColor` into the palette and follows
  `WM_SYSCOLORCHANGE`.
- Text snapshots (`access/text.rs`) hold the field's `Rope` and its measured lines in chunks
  (`AccessLines`) keyed by the document's `Rc<Chunk>`, so a snapshot after an edit rebuilds only
  the lines of the chunks it touched, and a snapshot never measures: text after `Measured::end`
  moves by paragraphs until the ticks measure it. Units iterate the rope instead of flattening it.
  At 12 MB with a client, the first frame after loading takes 18 ms (800 ms when snapshots
  measured every line) and a keystroke 5-6 ms (25-35 ms). A text area raises only
  `TextChanged` on edits, not a Value property change: its value is the whole text, which would
  cost a BSTR copy per keystroke (about 20 ms at 12 MB), so clients read it on request, as for
  RichEdit. Single-line fields raise both. Character units are Unicode scalars, while the editor
  moves by shaped clusters.
- Builder numbers are data, never a reason to panic: sizes, weights, spacing, padding, radii,
  row heights, and the window size treat negative, NaN, and infinite values as zero (`extent`);
  an invalid font size or slider step is ignored; a NaN slider value shows the range start, and
  an inverted range collapses to its start. Out-of-range indices select nothing. A panic in
  `update` or `view` aborts through the window procedure, so asserts are reserved for contracts
  no data can produce, such as an `ImageSource::from_rgba` buffer that does not match its size.
- Modal overlays (`modal(content)`) are out of flow and open while declared; the declaration is
  the state, so closing means removing it. A new modal closes popups outside it, focuses the
  first focusable in its content, and restores the previous focus when removed. While shown,
  pointer, keyboard, shortcut, and UIA requests reach only the top modal's content; Escape calls
  its `on_dismiss` instead of closing it. A smoke scrim covers the window (transparent in high
  contrast). `dialog(title, content)` is a card on it (`max_width` 548, `min_width` 320) exposed
  to UIA as a pane with `IsDialog`, as browsers expose dialogs. Its buttons are primary,
  secondary, and close, in that order, as in WinUI's ContentDialog. `max_width` caps a node's
  measured and arranged width.
- Windows: a view returns content (one window), `window(content)`, or `windows([..])`; a `window`
  anywhere else panics. Windows are matched by `key`, or by position among unkeyed ones, like
  children; a new one gets a `WindowId` and its declared `size` and `placement` (the first window
  falls back to the `Application`'s). One `Ui`, component, executor, palette, and loop serve every
  window; each `WindowState` has its own tree, layout, input, focus, popups, modals, blink, and
  UIA snapshot. Removing a declaration drops the tree at once: per-window `Ui` calls ignore an id
  no longer declared, so input to the native window before the frame loop destroys it does
  nothing. Calls whose outcome depends on which windows exist (`event`, `declares`, `on_close`,
  `end_session`) reconcile pending updates before resolving the id, since a message can remove
  or reorder windows before the next frame. The host (`backend/windows/host.rs`) keeps a `Native` per id, creates and destroys them
  in the frame loop to follow `Ui::windows` (first frame before `ShowWindow`), and routes each
  window procedure with its id. Declaring no windows ends the app. A focus request moves focus in
  the window with the tag without activating it.
- File dialogs: `Context::choose_file(FileDialog)` returns a future of `Result<Option<PathBuf>>`
  (cancel is `None`); the backend uses windows-pickers. Each dialog runs on its own STA thread,
  owned by an app window (`owner(key)`, else the active, else the first window), so the frame
  loop, tasks, timers, and other windows keep running; a nested modal loop on the UI thread would
  stall them all. One dialog per owner; later requests for it wait in order. A dialog outlives a
  destroyed owner (it becomes unowned), so cancellation is explicit: each request gets a
  `PickerCancel` token before its thread starts. The token skips a dialog cancelled before it is
  shown and otherwise posts `WM_CLOSE` to the window recorded at the dialog's first
  `OnFolderChange`, which arrives before it takes input. Dropping the future, removing the owner,
  and exit cancel; a cancelled request completes as `None`. `test-ui` covers ownership, DPI
  awareness, a live main window, and closing by drop and by owner removal; `test_pickers` covers
  the token owned and unowned and before showing. A cancel between those two points has no live
  case.
- Closing: with `on_close`, the X button, Alt+F4, and `WM_CLOSE` are requests carrying the final
  `Placement` (restore rectangle in physical pixels plus maximized); the app removes the window
  or not, as with confirming unsaved edits. Without it, closing any window ends the app.
  `Context::exit` ends the loop after the current update: later messages, input, ticks, and focus
  requests are dropped, no further frame is drawn, and `run` destroys the windows; the component
  drops with the host. Session end (`WM_ENDSESSION`) delivers every window's request, then ends
  the app and drops the component before returning, since Windows can end the process after. A
  window destroyed by other code ends the app. A placement is applied twice before the window is
  shown, so a saved size on a monitor with another DPI is not rescaled by `WM_DPICHANGED`. Titles
  are set after the frame is drawn and before its UIA events, falling back to the `Application`
  title.
- Images: `ImageSource` holds decoded premultiplied BGRA pixels in an `Arc` and is cheap to clone
  into declarations. Decoding (`decode`, `open`) is Canvas `ImageData` (WIC) behind the backend
  seam; the Windows backend joins the process MTA once, since windows-ui never initializes COM.
  `from_rgba` builds sources without a backend. An image measures one DIP per pixel, keeps its
  aspect for a single fixed dimension, and shrinks (never grows) to the available width;
  `Stretch` (WinUI's four modes) places it in its bounds at arrange, snapped, and paint clips
  when it overflows. The host keeps one GPU bitmap per source per device, keyed by the pixels'
  address with a `Weak` that pins it, pruned when each frame starts and dropped with the device.
  Images are decorative unless named or given a tooltip (`Role::Image`).
- Custom drawing: `drawing(callback)` is a leaf with no intrinsic size; the callback gets a `Draw`
  that borrows the frame's surface for the call only (no backend handles escape) and fills and
  strokes rectangles, lines, polylines, and filled polygons in local DIPs, clipped to the drawing's
  bounds. Colors are theme roles resolved at paint. Full-frame rendering redraws it every frame;
  each view replaces the callback, so state it captures follows messages. It takes no input, focus,
  or role of its own: a named drawing is `Role::Image`, and a wrapping stack adds drag, keys, and a
  slider role (the gallery's chart). Paths are built per call from the device's factory, and a
  failure to build one fails the frame like an image upload. No text, transforms, gradients, or hit
  testing inside a drawing yet; compose labels and stacks around it.
- Editor sample files (`crates/samples/ui/editor`): `text.rs` decodes UTF-8 (BOM kept) and
  UTF-16 with a BOM and rejects anything else (invalid data, NUL characters) rather than guess,
  since saving a misread file corrupts it. Text is edited with `\n` breaks, because the text
  area inserts `\n` and pastes CRLF as `\n`, and saved with the file's most common ending, so
  consistent files save byte for byte and mixed ones are reported. `file.rs` writes a temporary
  file beside the target, flushes it, and renames it over, and first compares a stamp (length and
  modified time) from the last read or write: another program's change, creation, or deletion
  asks before overwriting. Changes are noticed only at save, and the rename does not keep ACLs,
  hard links, or streams. `editor.rs` is the flow as a pure `step(message) -> effects`, tested
  without windows: a request that discards the document (New, Open, Exit) asks about unsaved
  changes; one made while a file operation runs waits for it; a failure or a cancelled save drops
  the pending request, so a failure's alert is seen first; edits are rejected from choosing a
  file to open until it is read. Session end delivers the close request, but the app ends before
  the prompt can be answered, so unsaved edits are lost. `find.rs` is the find bar the same way:
  it searches the `Rope` with Knuth-Morris-Pratt over characters (streamed across pieces, no
  copy; without Match case each character compares by its single-character lowercase, so `ss`
  does not match `ß`), Next searches from the selection's end and Previous before its start, both
  wrapping. The app tracks the selection from `on_select` and moves it as soon as it selects a
  match, so a second F3 in the same batch moves on. Replace replaces the selection only if it is
  a match and then selects the next match in the predicted text; Replace All is one request.
- Tests: headless WARP tests in `src/tests/` (one file per area) drive `Ui` directly; the
  `test-ui` crate runs live UIA fixtures against real windows. Check that each new contract's
  tests catch mutations. Commands: `cargo test -p windows-ui`, `cargo test -p test-ui`, and
  Clippy with `-D warnings` on `-p windows-ui -p test-ui --all-targets` (x64 and i686),
  `-p windows-ui --no-default-features --all-targets`, and `-p windows-ui --target
  x86_64-unknown-linux-gnu`.

Evidence: the same 10k-row Contacts app (`crates/samples/ui/contacts` vs
`crates/samples/reactor/contacts`, release, 144 DPI, quiet machine, 3 runs): app code 180 vs 192
lines; startup to idle 0.3 vs 1.2-1.4 s; working set 52 vs 258-283 MB; filter CPU under 8 vs about
95 ms per keystroke; 40 wheel notches 78-109 vs 625-734 ms CPU. The library is about 16k lines,
excluding tests and generated bindings; a clean debug build of the contacts sample takes about 4 s
(Reactor 13 s, a GPUI hello world 67 s).

Stock grid stress test (4900 labels in 70x70 cells, 10% change every 33 ms, 300 updates, release,
quiet machine): UI-thread CPU per update is about 17.0 ms (GPUI 16.6, Reactor 55.1). A WPR profile
split it into paint 7.4 ms (Direct2D `DrawTextLayout` 5.2), layout 4.7 (mostly DirectWrite shaping
of the changed labels), reconcile 2.8, and view 1.0 (struct moves and heap). Clipping each label
only on overflow saved 1.2 ms. Updating unkeyed children in place saved about 0.5 ms and was not
adopted; the rest of reconcile and view is moves of 300-byte declarations and nodes, which only a
different declaration design would remove.

Large documents (text area in an 800x600 scroll view, hardware render target, release, quiet
machine; medians in ms; paint is UI-thread CPU time, not display):

| Size | Initial layout | Keystroke model + layout | Arrow key model | Paint per frame |
| --- | --- | --- | --- | --- |
| 10 KB | 3.5 -> 4.2 | 1.3 -> 0.05 | 0.1 -> 0.00 | 0.3 -> 0.2 |
| 100 KB | 13 -> 18 | 13 -> 0.08 | 1.6 -> 0.00 | 2.0 -> 0.2 |
| 1 MB | 210 -> 175 -> 42 | 206 -> 0.8 -> 0.9 | 18 -> 0.00 | 20 -> 0.3 -> 0.4 |
| 10 MB | - -> 347 | - -> 8.1 | 0.01 | 1.0 |

Before -> per-paragraph layout -> parallel shaping, metrics-only paragraphs, and edit-based undo.
Prose (4.4k paragraphs per MB): resize 1 MB about 30 ms, 10 MB about 290 ms; working set after
loading and editing 10 MB about 133 MB (about 1 GB when every paragraph kept its layout).
Log-style lines (18k paragraphs per MB): initial layout 1 MB 69 ms, 10 MB 620 ms; resize under
8 ms because one-line paragraphs are kept. Shaping is about 4 MB/s per thread and batching
paragraphs into one layout saves only about 25%, so exact measurement of 10 MB stays at
0.3-0.6 s. Shaping runs on `windows_threading::for_each`, 10-25% faster than scoped `std` threads
in a same-session A/B. Uncapped, a 10 MB prose resize used about 3.8 s CPU for 200 ms wall (24
logical processors); 8 workers use 1.6 s for 210 ms, and the 10 MB log layout drops from 620 to
500 ms. Wrapping from kept break opportunities brings a 10 MB resize to 9-13 ms (prose) and 6-7 ms
(log) headless, for about 18 MB more working set at 10 MB prose; startup layout is unchanged
within noise.
With the rope and chunked paragraphs (same harness, quiet machine, 3 runs, 10 MB prose / log): a
keystroke costs 0.38-0.39 / 0.27 ms including paint (0.30 / 0.19 of it; an arrow key frame is
0.28-0.30 / 0.17-0.18), down from 7.8-8.9 / 7.5 ms with whole-text copies. A `String` model keeps
the old cost (7.6 / 8.5 ms), so large documents keep the `Rope`. Narrowing drops from 17 / 13 to
14 / 11 ms; initial layout is unchanged (355-385 / 626-675 -> 357-362 / 650-667 ms). Keeping
chunks and paragraphs whose breaks do not move takes a 3 DIP resize step (`Document::new` alone,
not quiet) from 9.6 / 9.0 to 1.8 / 0.02 ms, and layout plus paint of a drag step from 9.3 / 10 to
4.2 / 0.3 ms; a 200 DIP jump in prose still rewraps every paragraph (16-18 ms). Earlier,
noisier runs: 1 MB keystroke 0.4 ms, 100 MB 0.8 ms. A shared `Arc<String>` value with an edit hint
reached only 2.2-2.5 ms at 10 MB, since each edit still copied the text, and IME composition
copied it again.

Real input against WinUI (Reactor `TextBox`, wrapping) and Zed 1.32 (soft wrap), the same files,
release, 1200x900 window, 2 runs, uncapped shaping (before the 8-worker cap). Startup to idle in
ms; CPU ms for 20 typed characters and for 4 window resizes; working set MB:

| File | windows-ui | WinUI TextBox | Zed |
| --- | --- | --- | --- |
| Prose 1 MB | 240-360, 94, 1.8-2.0 s, 65 | 1240-1520, 720-780, 930, 116 | 1460-1480, 390-420, 230-330, 200 |
| Prose 10 MB | 530-580, 200-250, 18-19 s, 114-119 | 8760-10490, 5300, 8900, 195 | 1430-1670, 250-360, 1450-1520, 245 |
| Log 1 MB | 290-530, 47-78, 0-16, 60-63 | 1540-1560, 312, 1050-1080, 117 | 1410-1660, 390-440, 230-340, 195 |
| Log 10 MB | 860-880, 270-340, 47-78, 125 | 15880, 1200-1300, 10200, 201 | 1420-1440, 330-340, 1470-1520, 219 |

Zed starts at a fixed cost and wraps in the background, so its 10 MB resize CPU was about a tenth
of the windows-ui figure at the time, when windows-ui reshaped every prose paragraph before the
next frame. Startup CPU at 10 MB log was 10-11 s across threads for under 0.9 s wall.

Rerun after the 8-worker cap and wrapping from break opportunities (same harness, 2 runs; startup
wall ms with total CPU ms, then typing CPU, resize CPU, working set MB):

| File | windows-ui | Zed |
| --- | --- | --- |
| Prose 1 MB | 261-363 (391-500), 31-109, 0-62, 64 | 1663-2255 (1219), 391-422, 219-234, 199-202 |
| Prose 10 MB | 559-579 (2375-2562), 250, 62-94, 131-132 | 1465-1695 (1469-1578), 219-250, 1438-1500, 245-246 |
| Log 1 MB | 532-554 (594-656), 16-94, 16-47, 65 | 903-2504 (1125-1266), 438, 188-344, 194-195 |
| Log 10 MB | 817-895 (4328-4594), 281-312, 62-109, 159-160 | 1429-1445 (1578-1797), 219-422, 1516-1531, 218-219 |

windows-ui now wins resize by 15-25x at 10 MB and keeps its startup wall-time, small-document, and
memory lead. Typing at 10 MB is level. Startup CPU at 10 MB is 1.6-2.7x Zed's, which wraps in
the background after showing the file.

Measuring from the top (headless WARP, 800x600, release, quiet machine, 3 runs): the first frame
of a 10 MB text takes 9-15 ms (prose and log) instead of 355-385 / 626-675 ms. The rest is measured
in 55 / 112 ticks of 8.3-8.4 / 7.4-7.5 ms median (9-13 ms max) including layout and paint, so about
0.9 / 1.9 s at 60 Hz; total CPU is 474-477 / 854-875 ms. Before batches counted paragraphs, a 256
KB log batch took 16-19 ms, over a frame.

Task Manager Performance page (`crates/samples/ui/task-manager` vs
`crates/samples/reactor/task-manager --logical`, a 128-processor replay of 150 samples, release,
144 DPI, quiet machine, medians of 3):

| Case | Interval | Wall | CPU | Peak working set | GPU memory |
| --- | --- | --- | --- | --- | --- |
| windows-ui, one canvas | 100 ms | 15.3 s | 906 ms | 57 MB | 23 MB |
| windows-ui, a canvas per plot | 100 ms | 15.3 s | 2641 ms | 59 MB | 27 MB |
| windows-ui, a `drawing` per plot | 100 ms | 15.3 s | 1422 ms | 58 MB | 19 MB |
| Reactor | 100 ms | 16.6 s | 1781 ms | 132 MB | 51 MB |
| windows-ui, one canvas | 1 ms | 2.8 s | 812 ms | 65 MB | 23 MB |
| Reactor | 1 ms | 3.0 s | 1766 ms | 144 MB | 60 MB |

At 1 ms every case is bound by the 60 Hz display. Per frame, one canvas with three batched paths
(grid, fill, line) and 128 labels costs 5.2 ms of CPU; labels are 0.85 ms of it. A canvas per plot
costs 14.6 ms and a `drawing` per plot 7.3 ms. The sample keeps the one-canvas chart. Two fixes
came from this workload: the deadline timer (a `SetTimer` deadline fired 5-30 ms late, sometimes
early and then a whole period late; 150 samples at 100 ms took 19-21 s) and one message per
sampling cycle (a timer message and a sample message painted every sample twice).

Task Manager Processes page (`--processes` vs Reactor `--sort-cpu`, a replay of 600 samples of
256 churning demo processes sorted by CPU, 1 ms interval, release, 144 DPI, quiet machine, 3 runs):

| Case | Wall | CPU | Peak working set |
| --- | --- | --- | --- |
| windows-ui, Processes page | 10.4-10.5 s | 1.5-1.7 s | 50 MB |
| windows-ui, Performance page, same replay | 10.3-10.4 s | 1.3-2.1 s | 53 MB |
| Reactor, Processes page | 13.4-13.8 s | 14.0-14.5 s | 134-136 MB |

A same-session rerun of the parity port measured 2.3-2.7 s CPU and 52 MB for windows-ui (both
pages) against 12.9-13.4 s and 133-137 MB for Reactor; the previous commit built in a worktree
measured the same 2.3-2.6 s, so the change from the table above is machine state, not the port.
windows-ui is bound by the 60 Hz display. The table's own cost is within the noise of the page
without it; parsing each 83 KB snapshot and updating the model dominate. The table is a composite
(`controls/table.rs`): one `TableColumns` builds the header and every row, so cells share column
edges; rows are keyed list rows, so the offset holds and the selection follows its key under churn,
and a declared selection does not scroll. Each column is a slot of its cell and a 12 DIP gap, the
same in the header and the rows. A `Fixed` width includes the gap, so dragging the header gap (a
pointer-only stack: `focusable(false)`, `Cursor::ResizeHorizontal`) sets the width from
`Drag::start_width + dx` and the edge lands on the pointer at any scale. `Fill` columns absorb a
resize, so the edge follows the pointer only when no `Fill` column comes before it; the sample
uses fixed widths as Task Manager does. Columns are `Fixed` or `Fill`; `table_column` rejects
`Auto`, since content-sized slots would not share edges across rows. A double press on the gap
fits the column: each column's slots share a `Stack::fit_group`, and a drag start on a grouped
stack reports `Drag::fit`, the widest natural width (measured without its own width or minimum)
among the group's stacks in the nearest enclosing list (else the window root), including that
scope node, which holds the header and the built rows; off-screen rows are not measured.
`Drag::clicks` is the same in every phase, so the release that ends a double press does not undo
the fit. The header is the list's pinned header, and a `Fill` slot keeps `MIN_WIDTH + GAP`, so
columns wider than the table scroll horizontally instead of shrinking.
`List::on_invoke` opens a row on Enter, UIA Invoke, or a double press whose two presses hit the same
row by key (`Input::row_press`; any other list press clears it), not by position, so a row that
moved or scrolled between presses does not open. UIA sees a DataGrid (`Role::Table`) with a Header
of HeaderItems and DataItem rows whose slots are cells (`Role::Cell`, GridItem and TableItem);
`walk` turns a `ListItem` under a `Table` into `TableRow` and gives each cell its row position and
its index among the row's cells. `IGridProvider::GetItem` finds only built rows and returns
`UIA_E_ELEMENTNOTAVAILABLE` for others. A held row element follows its keyed row through collapse
and sort and expires once the row is not built (`test-ui` table fixture). Keyboard focus is the
list's: UIA reports focus on the DataGrid, rows are not keyboard focusable, and `SetFocus` on a
row fails; selection changes raise ElementSelected. The list costs O(visible rows): a 4-column
table on WARP takes 0.15-0.2 ms per idle frame and about 0.35 ms per wheel or arrow-key frame
from 1k to 10M rows. Mapping a selected key back to an index in `view` is the application's O(n).
`List::tree` makes the rows a flattened tree: each index has a `TreeItem` (depth, and
`expanded` for rows with children), and `on_expand` asks the application to show or hide a row's
children; the application owns the expanded set and the flattening. `TableColumns::tree_row`
indents the first cell and puts a chevron in a pointer-only `Stack::expands_row` stack, which
toggles its enclosing row through the same `on_expand` without selecting it. Right expands a
collapsed row or selects its first child, Left collapses an expanded row or selects its parent;
a tree list does not scroll horizontally with them. A row stays hovered while the pointer is over
a pressable inside it. UIA sees the depth as `Level` and ExpandCollapse on rows with children.
The sample's model (`task-manager/src/model.rs`) arranges processes grouped by name, as a tree
of verified parents (a parent must have started before its child, so a reused PID is not
ancestry; a process without a creation time is neither child nor parent), or flat. A filter
matches the folded name or PID and also shows the matches' tree ancestors; nothing collapses while
filtering. A hidden selection moves to the collapsed row holding it, is kept while only the
filter hides it, and is dropped once the process is gone. Columns can be shown and hidden (Name
always); hiding the sort column sorts by name. Details and End task (and tree) act on the
selected process in live mode only; ending re-verifies the creation time before
`TerminateProcess` and refuses a tree containing the viewer. A key that runs an `on_key` binding
does not also type its `WM_CHAR` (`Input::bound_key`, cleared at the next key-down or key-up), so
Ctrl+Space pauses without typing a space into the search field.

Risks and stress points. Reactor's churn concentrated in event lifetime and teardown, list
reconciliation, controlled values, and dialogs/popups/windows (see the WinUI wishlist gist and the
open Reactor issues). Drawing the controls removes the WinUI-owned half of each; the inherent half
remains and must be designed in, not patched later:

| Reactor stress point | windows-ui position | Status |
| --- | --- | --- |
| Partial native state, callbacks during commit, borrow reentry (gist 1) | One retained tree; `update`, `view`, reconcile, layout, paint run in sequence on one thread; handlers queue messages | Designed in |
| Echo of programmatic changes as user input (gist 2, #5193, #5559) | Controlled fields compare against the declaration; only input produces `on_change` | Designed in |
| Event and subscription lifetime, queued occurrences outliving owners | Callbacks are declaration values replaced each `view`; input resolves submitted geometry, then sends a message to the component; removed `Task`s cancel on drop; a removed window's id is ignored | Designed in |
| Virtualization guesses and container reuse (gist 8, #5380, #5562) | Exact heights; keyed rows; no native containers. Grouped/on-demand rows not built. Large text areas estimate the unmeasured tail until it is measured over the next frames | Partial |
| First input after show ignored (#5396, microsoft/microsoft-ui-xaml#12753) | First frame is presented before `ShowWindow`; hit tests use submitted geometry | A `SendInput` click the moment the window is visible is handled |
| Invalid values abort the process (#5551) | Builder numbers are data and are normalized (see the design rule); `tests/values.rs` declares NaN, negative, zero, and infinite values everywhere | Designed in |
| Image load failure fail-fasts (#5399) | `ImageSource::open`/`decode` return `Result`; the app chooses | Designed in |
| Dialog vs window destruction crash (#5440) | In-window modal dialogs need no second native window. Declared windows: the tree drops with the declaration, the native window is destroyed later by the loop with no borrow held, and nothing targets a removed id | Designed in; live test opens, closes, and reopens a second window |
| Final placement and closing callback (#5569) | Each window's `on_close` receives close and session-end requests with its final placement; `Context::exit` ends the loop; placement applies before show, and the first frame is drawn before show | Designed in |
| Window native access before show (#5401, #5402) | No HWND, icon, style, or owner API | Open |
| Keyed selection (#5568), live theme overrides (#5567) | Controls take model values; palette roles resolve at paint | Mostly designed in; no per-control style overrides |
| Grid placement (#5178) | `grid()` with fixed, auto, and fill tracks and spans | Designed in |
| Menus, accelerators, access keys (#5403) | Context menus, menu buttons, submenus, and menu bar designed in; no access keys | M11 |
| Tray icon and notifications (#5404, #5550) | Not started; shell APIs, not drawing | Later |

Window rules that keep #5440-class failures out (implemented in M11a; keep them):

- Windows are declared, like popups: the component's state decides which windows exist; the host
  reconciles native windows by key. One UI thread and one loop serve every window.
- Closing is a request, not an event after the fact: the X button, Alt+F4, and session end deliver
  a message with the final placement; the window closes when the declaration is removed. The app
  ends when no windows remain.
- Removing a window drops its tree before `DestroyWindow`; no handler runs for a removed window.
  Tasks belong to the component, which outlives its windows, so no callback targets a destroyed
  owner.
- Prefer in-window modal overlays (popups with a scrim, focus trapped) for dialogs. Owned windows
  (owner disabling, focus return, z-order, no taskbar button) are not built; every window is an
  independent top-level window. System file dialogs are the exception: the OS owns them, on their
  own thread.
- Nested modal loops in application code (a message box, a native dialog, a nested
  `Application::run`) do not reenter it. While application code runs (`HostCell::busy` in
  `backend/windows/host.rs`), `receive` answers what each message needs now (default processing
  for messages that need the host, such as `WM_GETOBJECT`; DPI rectangles) and queues its input.
  Once the code returns, the queue is applied in order before newer input, so a close request
  during the loop is honored afterwards. A destroyed window's queued input is dropped. During the
  loop the application's state, frames, and UIA snapshot do not change, and `WM_ENDSESSION`
  cannot run the application. The `test-ui-modal` fixture covers update, click handler, task, an
  owned box, and a nested application; input order and replay without a later message are not
  tested. Modal UI belongs off the UI thread, as the file dialogs are.
- Pre-show configuration (owner, style, icon, hidden start, placement) is declared, not applied
  after creation through a native handle.

Coverage (`cargo llvm-cov`, lines): with the live `test-ui` cases, 91% overall and about 95% of
hand-written code (excluding generated bindings). Core modules are 95-100%.
`backend/windows/host.rs` is 82%: posted messages cover clicks, capture loss, double presses,
wheel and tilt, characters and surrogates, navigation keys, context requests, and `WM_DPICHANGED`;
`SendInput` covers the cursor (moves and frames under a stationary pointer), Ctrl shortcuts with
the clipboard, Shift+F10, and a click as the window appears. IME, theme and system color changes,
queued and ownerless file dialogs, restoring a saved placement, destruction by other code, and
device loss have no live coverage. Measure with
`cargo llvm-cov --no-report -p windows-ui`, then `-p test-ui`, then
`cargo llvm-cov report -p windows-ui -p test-ui --summary-only`.

Test reliability. `test-reactor` first attempts failed in 15 of about 200 recent `reactor.yml` runs
(Dec 2026), each passing on rerun: 8 in `pointer_wheel_routing_controls_ancestor_scrolling`, 1 in
the wheel delta test, 2 WebView fixture timeouts, 1 each in list move, UIA live regions, and cursor.
Most wait on a native completion with no signal, such as WinUI's first-input readiness, scroll
animation, or WebView startup. `test-ui` with UIA cases only passed 30 of 30 runs and 10 of 10 with
every core busy; with its posted and `SendInput` cases (33 cases, about 23 s) it passed every full
run on an idle, unlocked desktop. A `SendInput` case fails, refusing to inject, if someone uses the
keyboard or mouse during it. It has never run in CI: `test.yml` runs it (`cargo test --all`, x64,
i686, and Arm64) only on pull requests and pushes to master. Keep it that way as input fixtures
are added:

- Behavior belongs in the headless tests, which drive `Ui` with virtual time. Live fixtures check
  only what the host adds: message translation, foreground, cursor, IME, UIA, and readiness.
- Every wait observes an event the fixture raises after the state is committed (UIA events, or a
  submitted-frame marker), with one generous ceiling. No sleeps before acting, no retries, and no
  extra pointer moves to wake the window.
- Readiness is a contract, not a delay: input sent as soon as the window is visible must be
  handled, because hit tests use submitted geometry and the frame loop creates, shows, and draws a
  window in one `render` call before it reads input. The `system` case clicks the moment
  `EnumWindows` finds the window visible, before any UIA client asks. Removing the pre-show
  frame does not fail it (that frame keeps DWM from showing an unpainted surface); drawing after
  input is read would.
- Prefer posting window messages to the fixture's window for translation cases; use `SendInput`
  only where the system input path is the claim, and check the target owns the point first.
- A failure names the case and step and prints the fixture's state; a rerun that passes does not
  close it. Run `test-ui` in CI before the branch is proposed.

Roadmap criteria. Progress is whether an ordinary application change needs no toolkit change and
no private knowledge, not feature counts or parity with Reactor:

- Freeze the toolkit and request ordinary changes, each testing one contract: Find Next selects
  and reveals (apps command existing editing), switching documents keeps undo, selection, and
  scroll (identity outlives the view), two reusable inspector panels (focus, identity, and tasks
  stay local), chart hover and wheel zoom (drawings take normal input and accessibility), a dense
  appearance (styling without copying behavior).
- An extension made for one sample is proven once a second, different consumer uses it unchanged.
- Count obligations, not lines: the rules an application author must remember, what breaks when
  one is forgotten, and the library changes a sample needed.
- Test intent across sequences. Editor: edit, start saving, edit, close, the save fails, cancel,
  undo; text, dirty state, and history stay consistent. Task Manager: select, re-sort, open the
  context menu, receive a snapshot, invoke; the command targets the same process identity.
- Compare equivalent work (application, supporting controls, and framework changes) and measure
  startup to accepting input, interaction tail latency, idle wakeups, build time, and resources.
- Learnability needs a handoff to another developer; same-author or AI-written samples do not
  establish it.
- Defer broad control expansion and further large-document optimization unless a measured
  workload needs them.

Roadmap:

| Milestone | Status |
| --- | --- |
| M1-M3: window, layout, buttons, focus, virtualized list, single-line text field with IME | Done |
| M4: Contacts comparison with Reactor | Done |
| M5: styled primitives, composite controls, light/dark theme, gallery | Done |
| M6: scroll view, popups and ComboBox, platform seam | Done (accessibility deferred) |
| M7: time - tasks, timers, background work, caret blink, smooth wheel, state fades | Done |
| M8: text - wrapping layout, styled spans, multi-line editing, large documents, quality | Done |
| M9: controls - slider, progress, tabs, expander, tooltips, roving focus, shortcuts, drag | Done |
| M10: accessibility (UIA), high contrast, layout rounding, overflow clipping | Done |
| M11a: windows and lifecycle - close requests with placement and exit, in-window modal dialogs, declared multiple windows, teardown order | Done (owned windows later) |
| M11b: live input fixtures - posted mouse, wheel, keyboard, context, and DPI messages, and `SendInput` cursor, Ctrl and clipboard, Shift+F10, and readiness cases; IME is not verified | Done (IME open) |
| M11c: app essentials - images, custom drawing, and grid layout, context menus, submenus, and menu bar, file dialogs (done), access keys, shadows | In progress |
| Table/tree control (the Canvas details-control goal): header, keyed virtualized rows, fixed and fill columns, single selection, controlled sorting by header, column resize by dragging, horizontal scrolling, row invoke, UIA grid and table patterns, tree rows, autosize by double-clicking a divider done; next keyboard and UIA column resize | In progress |
| Task Manager sample: Performance page (CPU overall and per logical processor, memory, replay and recording) | Done |
| Task Manager sample: Processes page with groups, process tree, flat view, search, column chooser, Details page, End task and End process tree, Ctrl+Space pause (live, demo, and replay data) | Parity with the Reactor sample; under review |
| Editor sample, stage 1: one reliable file (`crates/samples/ui/editor`): open, edit, Save and Save As, dirty state, close with save, don't save, or cancel, encoding and line endings kept, unsupported data rejected, failures keep edits, changes by other programs noticed at save | Done; live check pending |
| Editor stage 2: find and replace (Ctrl+F, Ctrl+H, F3, Shift+F3, match case, Replace All as one undo step) done on `select_text`, `replace_text`, and `on_select`; next line and column status, wrap on and off | In progress |
| Editor stage 3: two documents with undo, selection, caret, and scroll kept when switching, without hidden editor trees (an app-owned document or session type) | Done: `TextSession`; the editor opens documents in tabs (Ctrl+Tab, Ctrl+W), asks about each unsaved one on exit, and applies file completions to their document by id. Switching a 9 MB document reuses its layout (about 3 ms CPU) |
| Editor stage 4: measured scale (prose, many short lines, one huge line, non-ASCII, mixed endings) and native behavior against Notepad | In progress: a 4 MB single-line file starts in 0.4 s (0.9 s CPU), types 20 characters in 0.4 s CPU, and peaks at 96 MB; non-ASCII, mixed endings, and Notepad comparison remain |
| Task Manager stage 2: two independent reusable inspector panels (element ids scoped to a child component), chart hover and wheel zoom on a drawing, the intent sequence above | Planned |
| Theming: public theme tokens and appearance hooks for stock controls (text field chrome, list indicators, scrollbars, and focus rings are fixed in the painter today), with Fluent as the default. Acceptance: one app in Fluent and in a dense branded style, with the same logic and input code and no toolkit changes | After M11 |
| Mac backend (AppKit, CoreText, Metal or CoreGraphics) running the samples unchanged | Waiting for hardware |
| Drag and drop, touch panning and inertia, RTL mirroring | Later |

Parity with Reactor (WinUI) and GPUI. Have: component model, stacks, virtualized list, scroll view,
popups, tooltips, text field and area, wrapping/spans/links, large documents, nine controls plus
combo box, focus/roving/shortcuts, drag within a window, light/dark/high contrast, DPI rounding,
IMM32 IME (emoji panel works, so TSF is not needed yet), UIA, timers/tasks/fades, images, custom
drawing, grid layout, in-window modal dialogs, declared multiple windows, child components, context
menus, submenus, and menu bar, file dialogs. Missing, roughly in priority order: access keys, owned windows,
shadows, table and tree controls, drag and drop, touch panning, number box and date picker, rich
text editing, RTL mirroring, macOS.

Not verified: Japanese IME end to end (with the fixture's layout switched to Japanese by
`WM_INPUTLANGCHANGEREQUEST`, injected Hiragana, Kanji, and Alt+` keys did not turn the IME on;
compare a native edit control on the same machine before assigning a cause), a live DPI change (both
monitors here are 144 DPI; a posted `WM_DPICHANGED` rescales the content, and IME placement re-syncs
on it by code review only), device loss, touchpad wheel feel, icon font on Windows 10, restoring a
placement saved on a monitor with a different DPI, and a real session end (the fixture sends
`WM_ENDSESSION` itself).
Unresolved: once, a UIA Invoke on the gallery's Start button right after first show returned success
but did not apply (Stop never appeared; a later link Invoke in the same run worked). The debug build
had just been linked. 16 relaunches with the same and earlier timing did not reproduce it, and the
cause is unconfirmed.
Known gaps: no popup or tooltip shadows, visited links, submenus opening on hover, menu bar access
keys (Alt, F10, mnemonics), an open-state look on menu bar titles, fades for text field and list row
states, or clipping of overflow along a stack's own direction; a dialog keeps its 320 minimum width
in a narrower window (clipped, not shrunk). Touch drag does not pan (pen and touch arrive as
promoted mouse messages). List and table rows do not take UIA focus (WinUI list items do), so
screen readers follow the selection rather than a focused item.
Element ids are window-wide `&'static str`s, so instances of one child component cannot give
their elements distinct ids for focus requests and automation. A field without a `TextSession`
keeps its state only while declared; do not keep hidden editors laid out to retain it. A session
moving between two list rows within one layout gets fresh state. Each message batch
rebuilds the whole view and the visible list rows (a review probe counted 1,000 row builds for
100 unrelated label updates on a 10-row viewport); measure a subtree boundary with explicit inputs
before adding caching or a dependency graph. An expander builds its content while collapsed.
No dirty rectangles: a dense full frame costs about 1.3 ms at 1280x800 and 2.3 ms at 4K of CPU
record plus `EndDraw`, so revisit only for a measured animation or power workload. Theme font names
and icon code points are Windows strings; another backend needs a font mapping. Images draw with
linear interpolation, so large downscales alias (no mipmaps or high-quality cubic); no animated
GIF frames, EXIF orientation, color management, or SVG; images larger than the device's maximum
bitmap size (16384 on most hardware) are not drawn, and other failures to copy one to the GPU fail
the frame.

## Conventions

- **Module layout**: When a module has a directory, put its entry point in `name/mod.rs`, not
  `name.rs` beside the `name/` directory. The workspace enables Clippy's `self_named_module_files`
  lint to enforce this for modules with external submodules.
- **Fail fast**: Contract violations, internal bugs, and unexpected native failures panic
  (`.unwrap()` or `panic!`); Reactor does not roll back or poison state. Return `Result` only where
  the caller can act: startup through the `App::run_*` entry points and imperative completions such
  as `FocusError`. A dispatcher that rejects work is shutting down; drop the work rather than
  failing.
- **`.unwrap()` over `.expect("...")`** - the panic hook provides full context.
- **Stock collection retirement**: Replacement, removal, clear, and whole-vector replacement
  release retired entries after unlocking, before observable notifications. Destruction may reenter
  and mutate the committed collection; nested insertions during clear or replacement must survive.
- **Collection storage**: Safe direct factories constrain actual retained defaults to `Send + Sync`.
  Unsafe direct factories cover all retained objects and future writes for the collection's entire
  lifetime. Marshaled factories retain agile references through views, iterators, and pairs, resolving
  outside structural locks. Preserve null outputs without converting resolver errors to null.
- **Stock async results**: `ready` and `spawn` transfer successful values once, including their
  progress-interface variants, which do not produce intermediate results. Keep completion status
  and error information independent of value consumption. Results need `Send`, not `Sync`; do not
  clone values or access native error information under the completion-handler mutex.
- **No `thread_local!` in app code** - keep state in components and pass shared values through typed
  contexts. `thread_local!` is reserved for framework plumbing.
- **Test naming**: Reactor unit tests live in `windows-reactor`. Public behavioral coverage belongs
  in `test-reactor`. Prefer a small set of high-value contracts over exhaustive UIA matrices or
  preserving every legacy assertion. Do not add separate runners or test scripts. Keep library tests
  headless rather than adding ignored native fixtures. The functional crate participates in
  workspace tests and uses `windows-reactor-setup` in its build script. Live UI cases run on x64;
  setup's filesystem and multiprocess tests run on all Windows architectures.
  Run the crate alone when checking default features rather than the workspace's unified
  features.
  Canvas tests use WARP rendering.
- **Reactor test documentation**: Keep testing instructions in
  `crates/tests/libs/reactor/readme.md`, not the library README. `cargo test -p test-reactor`
  must run the automated suite without ignored-test flags. Generate its native bindings with
  `windows-bindgen` in `build.rs` rather than depending on the `windows` crate.

## Documentation

Each crate has one maintained getting-started page:

- **`crates/libs/<crate>/readme.md`** - purpose, setup, a working example, essential usage
  constraints, and links to API docs and samples. This is also the crates.io landing and, for most
  crates, the rustdoc introduction.
- **`docs/readme.md`** - the documentation hub and crate index.

`docs/` also holds `contributing.md`, `code_of_conduct.md`, and `security.md`.

Keep READMEs concise and user-facing. Preserve the standard emoji link headers. Use links that
work on GitHub, crates.io, and rustdoc. Update a README when setup or essential usage changes,
not for every fix or addition. Avoid implementation walkthroughs and change journals.
Put detailed API behavior in rustdoc and testing instructions beside the tests. Keep substantial
references, such as `crates/libs/rdl/rdl.md`, separate without duplicating getting-started material.

## Writing Style for Docs and Comments

These rules were established while cleaning up the docs and code comments and apply to all Markdown
(`.md`) and Rust comments/doc-comments across the repo. Keep new writing consistent with them.

- **ASCII punctuation only.** Use `-` for dashes (never em/en-dashes), `...` for ellipsis, `->` for
  arrows, `<=`/`>=`/`!=` for comparisons, and straight quotes. Drop the section sign from standard
  references (write `ECMA-335 II.22`, `C11 6.4.4.1`, not `\u00a7...`). The only non-ASCII that stays
  is genuine test data (e.g. a Greek-letter string literal exercising UTF-8 handling).
- **100-column wrap.** Hard-wrap Markdown prose and long comment blocks at 100 columns. Keep the
  wrap consistent within a file - do not mix wrapped and unwrapped paragraphs.
- **No LLM tells.** Avoid the vocabulary and tics that mark agent-written text: `faithful`,
  `corpus`, `ledger`, `crucially`, `notably`, `essentially`, `robust`, `seamless`, `comprehensive`,
  `deliberately`, `simply`, `under the hood`, `that said`, `importantly`, `conceptually`,
  `effectively`, `single source of truth`, `industry-standard`, `first-class`, `leverage`,
  `utilize`, `Note that ...`. Say the concrete thing instead. `ergonomic` and rustdoc `**bold**` are
  fine.
- **No decorative formatting.** No box-drawing banner comments (`// -- Title ------`), no duplicated
  doc paragraphs (a real copy-paste tell), no filler that restates the code.
- **Prefer tables over wordy paragraphs** where the content is a set of parallel cases (rules,
  mappings, options).
- **Describe the code as it is,** not its history. Avoid churn narration (`used to`, `previously`,
  `an earlier version`, `no longer`) unless it describes real runtime behavior, not codebase edits.
- **Do not edit generated files** to satisfy these rules; only hand-written sources.

## Clang and Metadata

Use the [header annotation reference](../docs/header-annotations.md) for publication contracts and
the [RDL reference](../crates/libs/rdl/rdl.md) for syntax and encoding. Dependency pins, native
builds, and update commands are documented beside the tools that own them.

### Capture and reconciliation

- Compiler queries establish types, layouts, calling conventions, vtable slots, UUIDs, and constant
  values. Successful expression folding alone does not establish a valid static initializer.
  Do not replace native evidence with token parsing, spelling guesses, or SDK-specific exceptions.
- Reconcile native observations before public naming or dependency pruning, including observations
  later omitted by partial publication. Conflicts fail; failed observations are omissions, not
  evidence of agreement. A failed definition cannot fall back to an incomplete declaration.
- Preserve written typedefs, callback identities, annotation owners, qualifiers, and native
  semantics even when publication does not expose them. Parameters with unpublished contracts are
  marked `incomplete`. Do not erase nominal distinctions or contracts to make declarations agree.
- Macro discovery uses active definitions and compiler-evaluated probes in one incremental parse
  per target. Keep failed macro probes separate from native value failures; a probe must not erase
  a valid function with the same name. Do not reintroduce PCH replay, per-macro reparsing, or
  parentheses around initializer fragments.
- SDK include ordering, definition inputs, SAL transport, and `INITGUID` contexts belong in
  `tool-win32`, not parser or per-symbol policy. Do not enable `INITGUID` globally across repeated
  SDK GUID blocks.
- Preserve capture synchronization: index creation touches LLVM's process-global target registry
  and must not overlap live native sessions. Native companion and runtime versions must match;
  explicit `LIBCLANG_PATH` builds remain caller-owned.

### Public ownership and ABI

- Supplied WinMD references own matched public names after compatibility and target checks.
  Ambiguous matches fail. Do not add HRESULT, BOOL, or string canonicalization to clang.
- Primary names follow unique native defining typedefs, not alphabetical order or stripped
  underscores. Keep native records distinct unless checked by-value aliases establish a public
  family. Anonymous nested identity uses the owner and first native field, not generated-looking
  names or source offsets.
- Resolve header ownership across targets before partitioning. Shared declarations go to
  `shared.rdl`; do not seed routing from canonical metadata or add per-name/header preferences.
- Import ownership follows exact target-native compiler symbols and ordered, machine-filtered
  import-library evidence with checked overrides. Preserve named/ordinal evidence and code/data
  distinctions. A missing library is not the same as a present library missing a symbol; neither
  establishes native API absence. Do not guess decorated names or force a blanket x86 stdcall
  default. Callback ABI needs its own evidence.
- Layout and callable ABI are separate checks. Verify parameter and return eligibility
  independently; matching size or trivial copyability is not enough. Opaque records are
  pointer-only, not substitutes for by-value storage.
- Preserve field offsets, packing/alignment requests, bitfield member types, pointer-level
  constness, and architecture variants. Never form aligned references to byte-backed underaligned
  fields. Use `Interface::assume_vtable` for alignment-safe COM vtable-pointer loads.
- COM references are not ordinary value records. Const COM objects do not promise immutability;
  ordinary volatile/restrict evidence does not make generated field access volatile or exclusive.
- Use structural C/stdcall function-pointer signatures only when they preserve the callable
  contract. Contracts needing an attribute owner must retain a compatible named callback.
  Dependency traversal includes results, every parameter, and nested function-pointer signatures.
- Direction, optionality, nullability, success conditions, buffer phases, and incomplete markers
  are separate facts. Missing direction is unspecified. Do not combine conditional facts into a
  stronger unconditional contract or infer safe Rust signature transformations from metadata
  markers alone. C++ defaults and exception specifications are native compatibility evidence,
  not portable invocation or unwind contracts.

### Validation

Prefer focused `.h`/`.rdl` fixtures in `test_clang`, covering all three parsing targets. Verify
native companion queries in `test_clang_sys`. Keep procedural cases until their behavior is
individually verified and covered by dedicated fixtures.

Review regenerated `metadata/win32` and WDK output, including intended gains and unexpected losses.
Leave partial-generation changes visible, including deletions. Committed metadata is a review
baseline, not a correctness oracle; partial output and declaration counts do not prove coverage.
Validate metadata semantics independently of downstream generators, and add generated-code or ABI
coverage when a change affects consumers. Do not omit correct metadata to hide a consumer defect.

## Focused Investigations

Keep only unresolved questions here, with the affected file and symbol. Use focused GitHub issues
for reproducible bugs. Remove resolved entries rather than appending a history of fixes.

### Mutable COM collections

- Direct stock storage still clones and compares values under structural locks, including map keys.
  `Send + Sync` does not prohibit reentrant `Clone`, `AddRef`, or comparison. Reproduce the owning
  path before changing storage; retirement safety does not establish arbitrary callback reentrancy.
- Native `PropertySet` is not behaviorally identical to the stock observable map. The comparison
  in `crates/tests/libs/collections/tests/stock_observable_map.rs::native_property_set_contract`
  covers nulls, snapshot invalidation, reset notifications, and mutation during notification.
  Native map behavior alone does not establish WinUI binding compatibility or apartment ownership.

### Metadata and tooling

- x86 raw import spelling: `link!` in `crates/libs/link/src/lib.rs` imports `scprintf` for
  `extern "C" fn _scprintf(format: *const i8, ...) -> i32`, but `msvcrt.dll` exports `_scprintf`.
  Reproduces without bindgen on Rust 1.100.0 for `i686-pc-windows-msvc`, using a plain
  `#[link(name = "msvcrt.dll", kind = "raw-dylib", modifiers = "+verbatim",
  import_name_type = "undecorated")]` declaration. A passing `sprintf` call tests argument
  passing, not leading-underscore import spelling.
- Metadata reader bounds: `File::new` in `crates/libs/metadata/src/reader/file.rs` and decoding in
  `blob.rs` need focused malformed-input coverage for container/table/heap bounds, compressed
  integers, signature depth, and relationship ordering.
- WDK/SDK x86 callback ownership: `CLFS_BLOCK_ALLOCATION`, `CLFS_BLOCK_DEALLOCATION`, and
  `PIO_IRP_EXT_PROCESS_TRACKED_OFFSET_CALLBACK` are written without a convention in both SDK and
  WDK headers, so x86 user-mode builds read C and driver builds read stdcall. The SDK owns the
  `Windows.Win32` names and `crates/tools/win32/src/wdk.rs` correctly omits the kernel
  observations; no published ntdll/offreg import depends on them. Publishing kernel exports such
  as `ClfsCreateMarshallingArea` or `IoSetFsTrackOffsetState` needs a separate home for kernel
  metadata, not a per-name or per-header preference.
- SAL transport ownership: review the split between the producer in `crates/tools/win32/src/sal.h`
  and capture-time decoder in `crates/libs/clang/src/sal/transport.rs`; changes must keep them
  synchronized.
- Public color value: `DARK_SLATE_BLUE` in `crates/libs/canvas/src/color.rs` does not match the CSS
  color of that name. Changing it needs a public-value decision, not a silent refactor.

### Native UI behavior and coverage

#### Canvas details recovery

The destination is a reusable in-house details/list control, proved with the Task Manager sample.
Use that workload to harden Reactor and Canvas at the layer owning each demonstrated failure.
This is not another Reactor rewrite or an attempt to match every WinUI ListView feature.

Build on updated master, retaining `reactor-experiments` and closed PR #5382 as salvage references,
not a patch to import wholesale. Paths and symbols for the custom control below refer to that
experimental branch until ported. Keep each iteration independently reviewable and leave the
sample runnable. Subscription-lifetime fixes can be assessed separately.

Current gate: maintainer acceptance of the bounded submitted-frame input change. After acceptance,
integrate that boundary into the existing table, harden it under churn, and adopt it in Task Manager,
keeping those changes separate. Measure performance against the same workload and an agreed
baseline; drawing time is not input-to-pixel latency.

1. **Integrate submitted-frame input in the table.** Use `Canvas::on_submitted` to publish prepared
   geometry and routed pointer callbacks to resolve row targets before queuing messages. Retain
   the small Canvas fixture while adding control-level coverage; do not infer the table's behavior
   from the framework fixture.
   In `crates/tests/libs/reactor/tests/ui/canvas_details.rs`, wheel injection alone is not evidence
   that the scrolled frame was submitted; observe the marker before asserting a new-frame click.
2. **One submitted geometry for input feedback.** In
   `crates/samples/reactor/task-manager/src/details_view/`, review `Frames::present`, pointer
   state, and drawing together. Hover and divider feedback must follow the submitted geometry
   when scrolling or resizing without pointer movement. Cover wheel, keyboard, and scrollbar
   changes, stale row targets, and failed-frame publication with focused cases.
3. **Resolve the cursor observation without changing the reproduction.** In the experimental
   `RoutingFixture` in `crates/tests/libs/reactor/src/pointer.rs`, change a child's cursor while the
   pointer stays over it and its ancestor has an explicit cursor. The experimental test in
   `tests/ui/main.rs` moves away before changing mode; it proves re-entry behavior only. Compare the
   unchanged case with native WinUI before fixing Reactor or documenting a native limitation.

The drawing-completion contract is a prerequisite for claiming successful-frame publication.
Only then assess the complete process-view replacement. Remove resolved items from this recovery
section rather than extending it into a change journal.

#### Other native observations

`test-ui` UIA client stall (`crates/tests/libs/ui/tests/automation.rs`): about 1 full run in 4
blocks a desktop `FindAll`/`FindFirst` for 60 s, and the test waiting under its 10 s `TIMEOUT`
fails (seen in `wait_for_windows`, `Fixture::start`, and others). Fixtures register UIA event
handlers, so the test process's UIA event thread answers `EVENT_OBJECT_SHOW` for every top-level
window by calling `ConnectUsingHwnd`. An ETW trace (`Microsoft-Windows-UIAutomationCore`) showed
it connecting to an `Internet Explorer_Hidden` window that was shown and destroyed about 8 ms
later without answering; the call returned `NobodyThereEvent signaled` 59.8 s later, holding the
client lock throughout. A WinEvent monitor found the window's owner: ms-teams.exe creates them in
pairs at irregular intervals, not the file dialog. A helper that creates, shows (`SW_SHOWNA`), and
destroys a popup every 200 ms with an 8 ms life stalled 3 of 5 runs; the same churn with hidden
windows stalled none of 8. This is UIA client behavior any client with event handlers can hit, not
a windows-ui defect; CI runners have no such process. Quit Teams before local `test-ui` runs. Do
not shorten the UIA connection timeout or retry.

`bounds_are_on_screen_and_points_find_elements` (`crates/tests/libs/ui/tests/automation.rs`) failed
once in a full `test-ui` run: `ElementFromPoint` at the check box's center did not return it.
Fixtures are serialized, so another window covered the point; which one was not captured. The
assertion now reports the element found and its window. Four later full runs passed.

The `pointer_wheel_changed_delivers_delta` test in
`crates/tests/libs/reactor/tests/ui/main.rs` once observed `+120` but not the following `-120`.
Keep that exact sequence without pointer movement or wheel retries. The cause was not captured.
Subsequent runs passed. A later full-suite failure injected the first wheel below the target after
unrequested cursor movement; a separate focus test also detected the pointer over another process.
That establishes interference in that run, not the cause of the original failure. Wheel injection
now checks target bounds and logs cursor positions; the fixture logs callback delivery.

In `pointer::WheelRoutingFixture` (`crates/tests/libs/reactor/src/pointer.rs`), a test sent
`-120`, observed a positive UIA vertical scroll percentage, changed callback mode, and called
`IUIAutomationScrollPattern::SetScrollPercent(-1, 0)` before the next wheel. After the second wheel
and reset, the call succeeded but the percentage stayed at `8.78048780487805` instead of zero.
Wheel delivery and parent routing had completed; the test had not observed native scroll completion.
The relationship to an in-progress WinUI scroll animation is unconfirmed. The wheel-routing test
uses a fresh scroller for each mode; it does not establish UIA reset behavior during scrolling.

`pointer_wheel_routing_controls_ancestor_scrolling` (#5566) failed its first attempt in 8 CI runs
from Dec 11 to 14 (for example 49356159941, 49315383621), each with `calls` still empty after
`-120`: no wheel callback was delivered. Those errors did not name the case; they now do. Cases 0
and 4 both expect `parent, queued`, and case 0 sends the wheel to a fresh process with no prior
interaction, which matches microsoft/microsoft-ui-xaml#12753. Read the case from the next failure
before assigning a cause; do not add a settle move or delay.

Investigate `pointer_cursor_follows_declarations_under_a_stationary_pointer` in
`crates/tests/libs/reactor/tests/ui/main.rs` and `system_cursor` in `tests/ui/pointer.rs`.
CI run 47250723506 observed clearing the outer cursor with the pointer stationary: the state read
`Inner Some(IBeam); outer None`, but the global cursor stayed `0x10019` instead of Arrow `0x10003`.
The fixture owned the foreground and pointer target, and its UI thread responded. The observed
handle's shape was not captured; the cause remains unconfirmed.
Keep the same input sequence and assertion when reproducing; a green rerun does not resolve it.

Investigate `MenuThemeState::refresh` and `show_pending` in
`crates/libs/reactor/src/native/transient_menu.rs`: a CI run observed a flyout item remaining Light
while its anchor reported Dark. The cause is unconfirmed; headless preference and callback tests
do not establish native theme propagation.

Live coverage still needs a flyout-driven `DatePicker::on_date_changed` case. Objects without UIA
peers (`InfoBadge`, `PersonPicture`, shapes, icons) have lifecycle coverage without observed
property values. WebView process failure, actual downloads, and deferral paths also need behavioral
coverage.

Keep native reproductions separate from Reactor-only observations; do not add timing workarounds:

| Area | Observation | Reproduction |
| --- | --- | --- |
| `ToggleSwitch.IsOn` | Repeated updates become progressively slower | Plain C# WinUI |
| `UIElement.ScaleTransition` | Setting a scale axis to zero hides the element immediately, without visible intermediate shrinkage | Plain C# WinUI 2.6.4; `test-reactor` scale fixture: full, transition, zero |
| `NavigationView.IsPaneOpen` | Reopening before layout leaves compact width while the property reads true | Plain C# WinUI |
| `DynamicOverflowOrder` | Changing priorities after a `CommandBar` has overflowed does not move commands, even after `InvalidateMeasure` or a 1px resize; they apply when commands are restored and overflow again. `CommandBar` recomputes overflow only on collection, `IsDynamicOverflowEnabled`, or overflow-threshold changes | Plain C# WinUI 2.6.4; matches `CommandBar_Partial.cpp` |
| `TeachingTip.IsOpen` | Changes during open/close animation can be ignored without an event | Reactor only |
| `ListView.ScrollIntoView` (#5146) | Access violation after seven removals, insert, append, and scroll on the next tick | Rust and C# WinUI; C# hangs after the same access violation |
| `ItemsRepeater` pinned element (microsoft/microsoft-ui-xaml#12659) | A focused row scrolled out of view keeps its old index after a reorder; the next keyed Reset fails with "unique id is not unique" | Plain C# WinUI; the same steps in ListView are correct |
| Pointer input after first show (microsoft/microsoft-ui-xaml#12753) | The first injected move within about 40-60 ms of root `Loaded` raises no pointer events; `Loaded` and `Rendered` do not signal readiness | Plain C# WinUI; WinForms receives the same move |

For `NavigationView`, reopening from `PaneClosed` avoided the width defect in the native repro,
but visibly closes and reopens the pane. That behavior is not implemented in Reactor; the `pane`
fixture does not assert width after a rejected toggle.
