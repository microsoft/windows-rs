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

## Performance Plan

Optimize crates in turn, starting with `windows-metadata` and its main consumer `windows-bindgen`.
Judge each change end-to-end against HEAD. Generated output must stay byte-identical: run the `gen`
tools and confirm a clean `git status`. Land each item as a separate, reviewable change. Before
recording numbers, ask the maintainer to quiet the machine.

### Workloads

| Workload | What it exercises |
| --- | --- |
| `cargo run -p tool-package --release` | Bindgen `--package` over `crates/tools/package/compat` (Win32 22.7MB, Wdk 1.2MB, Windows 7MB) |
| `tool-win32`, `tool-winrt` | Merge and writer |
| `cargo run -p tool-bench --release -- [all\|read\|merge\|walk\|index] [reps]` | `File::read`, `Index::new`, `new_for_architecture`, lookups, attribute probes, decode walk, properties/events, merge; prints checksums |

Profile with `samply record --save-only --unstable-presymbolicate` on a `--profile profiling`
build. Samply needs elevation (it waits on a UAC prompt) and does not resolve Rust PDB symbols
here; symbolicate with dbghelp `SymFromAddrW` and filter samples to the tool's pid. To time
bindgen without rustfmt, run `target\release\tool-package.exe` with `cargo\bin` removed from
PATH; that writes unformatted output, so re-run `tool-package` afterwards.

### Results (ms unless noted, i9-12900K, quiet machine, HEAD worktree vs branch, PR #5589)

| Measurement | Baseline | Current |
| --- | --- | --- |
| compat Win32 `File::read` | 6.5-6.8 | 12.2-12.5 |
| compat Win32 `Index::new` / `new_for_architecture(X64)` | 47-48 / 58-60 | 32-34 / 33-35 |
| compat Win32 attribute probes | 54-55 | 8.1-8.8 |
| compat Win32 decode walk | 142-144 | 78-81 |
| WinRT `properties()` + `events()` over all types | 178-183 | 0.56-0.63 |
| All three compat files: `Index::new` / decode walk | 58-59 / 212-213 | 42-44 / 130-139 |
| Merge: compat Win32 / WinRT | 707-820 / 157-173 | 583-595 / 138-142 after PR #5589; 352-368 / 72-75 after step 8 (606-621 / 145-147 baseline in the same session) |
| `tool-package` wall time | 20.4-21.2 s | 15.0-16.0 s |

`File::read` is slower because `KeyRanges` are built eagerly (about 5 ms for Win32). A lazy
`OnceLock` made `File`, and so `TypeDef`/`Row`, interiorly mutable, which triggers clippy
`mutable_key_type` for every `HashMap` keyed by reader rows, downstream included.

### Remaining findings

- Bindgen planning (branch `bindgen-plan`, `tool-package` release without rustfmt, 8.6-9.1 s
  baseline; main thread 7.1 -> 4.6 s): shared journaled legacy exclusion walk in
  `TypeClosure::build` via `TypeMap::reaches` (7.4-7.8 s); `TypeTree::new` sorts precomputed
  `Type::dedup_key`s once (7.0-7.3 s); `CppStruct.nested` behind `Arc` (6.8-7.1 s);
  `with_full_name` skips `find_name` for cached names (about 6.4 s); `Selection` roots in a
  `HashSet`, sorted once (6.1-6.3 s). Remaining main-thread cost is spread out: `Selection::resolve`
  25% (half of it `with_full_name`), `reaches` 15%, `TypeTree::new` 14%, `File::str` 11%.
- Merge after step 8 (branch `metadata-writer`): `write_method` 27%, `write_field` 23%,
  `into_stream` 18% (string heap suffix sort 10%), `Strings::insert` 11%, reader signature
  decoding about 15% with `TypeName` allocations, `Index::new_for_architecture` 6%, `File::str`
  8% self. Tried without gain: an 8-byte prefix key and compact elements for the string sort,
  an allocation-free pointer-chain encoder.
- `TypeName` owns `String`s and is public; removing those allocations is an API decision.
- Tried without measurable gain and reverted: `CStr::from_bytes_until_nul` in `File::str`;
  avoiding proc_macro2 `TokenStream` copies in `write_tokens`; skipping the key clone in
  `TypeMap::insert_reached`.

### Steps

| # | Step | Status |
| --- | --- | --- |
| 1 | Add a repeatable benchmark and record a quiet-machine baseline | Done: `tool-bench`; steps 1-7 and 9 in PR #5589 |
| 2 | Validate the string heap once at load; cheap string access afterwards | Done: UTF-8 checked once; per-call char-boundary check for suffix-shared strings |
| 3 | Borrowed `&str` index keys, fast hasher, flatter `Index` maps | Done: Fx hashing, `&'static str` keys borrowed from immutable heaps |
| 4 | Precompute architecture bits per type in `Index::new` | Done: filtered at build time; `arches()` fast path via `Attribute::first_i32` |
| 5 | Resolve well-known attribute types once; compare rows, not names | Partly: dense `KeyRanges` make `equal_range` O(1); name comparison remains |
| 6 | Index PropertyMap and EventMap by parent at load | Done |
| 7 | Specialize column readers with precomputed offsets and widths | Done: `ColumnReader`, unaligned reads over checked table extents |
| 8 | Writer/merge: precomputed sort keys, arena interning, scratch buffers, pre-sized tables | Done in PR #5591: Fx maps (585 ms); hash-only `Interner` for strings/blobs (491); scratch blob buffer (431); merge caches ctor `MemberRef` + signature per input row (359); flat attribute staging with ranked ctor sort (323). Output hashes unchanged; public API unchanged |
| 8b | Merge follow-up | Done in PR #5592. Same-session baseline 378 / 77 ms. Multikey radix sort for the string heap suffix sort (343 / 73); merge caches output field/method signature blobs per input blob (296 / 67); merge caches attribute value blobs per ctor + input blob (~300 / 59; 47% Win32 and 87% WinRT hit rate). Hashes unchanged; no public API changes |
| 8c | Reader indexing (PR #5593) | Baseline Win32 `File::read` 13.3 / `Index::new` 36.9 ms; combined 17.1 / 45.1 ms. Inline `Slots` for single-row names and u32 entries (Index 27 ms); two-pass exactly sized `key_ranges` (read 10.7 ms); items maps presized per namespace from types + `Apis` members (Index 23.4 ms). Combined now 14.5 / 30.1 ms. Merge ~300 / 55 ms; hashes unchanged; gen tools clean; no public API changes |
| 9 | Bindgen: batch rustfmt or call toolchain rustfmt directly; bounded thread pool | Done: rustfmt resolved once via `rustup which` (21.5 -> 15.4 s); bounded worker pool; Fx maps (14.7 s); lazy `Type` sort comparison (14.1 s) |
| 10 | Larger API changes (borrowed `TypeName`, fewer `Type` boxes, cached ctor signatures, shared lazy index for bindgen) only if measurements still justify them | Paused: superseded by the bindgen + metadata investigation below, which may point the reader API in a different direction |

For each step, record the measured before/after numbers in the step's row or a short note below,
and drop findings that a landed step resolves.

### Bindgen + metadata investigation

Priority: small filtered generation (`tool-reactor`, build.rs users) first; `tool-package` is the
legacy model and secondary. Phase timings (temporary `BINDGEN_TIMING` laps, reverted; harness in
`%TEMP%\bgtime`), release, default embedded WinRT + Win32 metadata:

| Workload | Total | Dominant phases |
| --- | --- | --- |
| `--sys Windows.Win32.GetTickCount` | ~170 ms | File::new x2 ~10, Index::new ~20, Reader `enum_members` 10-19, Selection namespace scan ~50, `rustup which` 30-45, rustfmt ~30, codegen ~0 |
| `Windows.Foundation.Uri` | ~100-120 ms | reader ~40-55, `rustup which` ~30, rustfmt ~31, plan < 1 |
| `ID3D12Device` | ~215 ms | as GetTickCount; rustfmt ~42 |
| `Windows.UI.Xaml` | ~2.4-2.7 s | plan ~75, codegen ~0.9 s, rustfmt ~1.6 s |
| `tool-reactor` main bindings (477 filter entries, 402 member filters) | ~1.4 s | Selection namespace scan 0.9-2 s (noisy), codegen ~0.24 s, rustfmt ~0.22 s |

Findings:
- `Selection::resolve` enumerates `reader.type_names(namespace)` for every namespace a rule touches
  (all ~150k items for flat Win32), running `item_name` (remap string matches, category, attribute
  probes) per item and then matching each name against every rule linearly (`NameRules::matching`,
  O(names x rules)). Exact type and member rules need no enumeration; only namespace rules do.
- Eager whole-metadata work dominates small jobs: embedded winmd copied (`to_vec`) and parsed,
  full `Index::new` with `Apis` expansion, bindgen `Reader` `enum_members` scan of every enum.
- `rustup which rustfmt` costs 30-45 ms per process; for build scripts the toolchain is known
  (`RUSTC` sibling) without spawning rustup.
- Friction: two string-keyed indexes (metadata `Index`, bindgen `Reader` cache); references resolve
  by `(namespace, name)` strings through `with_full_name` -> `find_name` -> `get_item` ->
  `item_name` -> `remap` (76 call sites); signatures decode into owned metadata `Type`/`TypeName`
  and are converted immediately to bindgen `Type`; attribute probes by name (66 sites) resolve
  ctor -> parent -> name per probe.

Direction to evaluate: lazy, demand-driven resolution (touch only reached definitions), rule
indexing by exact name with namespace enumeration only for namespace rules, TypeRef -> TypeDef
resolution and well-known attribute classification once per row, allocation-free signature views.
This may reshape the metadata reader API rather than adding borrowed `TypeName`.

| # | Step | Status |
| --- | --- | --- |
| B1 | Rule-indexed selection: hash rule matching; enumerate a namespace only when a namespace rule covers it (`Selection::resolve`, `References::new`) | PR #5594. A/B (noisy machine, min of 5): reactor main bindings 2.55 -> 0.96 s; `--sys GetTickCount` 249 -> 168 ms; `Uri`, `Windows.Foundation` unchanged; full Win32 sys identical output |
| B2 | Run the `rustfmt` beside `CARGO` (toolchain cargo set for build scripts and `cargo run`); drop `rustup which` and the cached path | PR #5595 (merged). A/B min of 5: `--sys GetTickCount` 241 -> 195 ms; `Uri` 165 -> 118 ms; identical output; package ~15 s |
| B3 | Simplify bindgen `Reader`: one per-namespace state (lazy enum members + resolution cache), drop `NameKey` and the eager enum scan | PR #5596. -22 lines; identical output. Pre-rustfmt ms (min of 5): `Uri` 38 -> 30; `--sys GetTickCount` 38 -> 42; reactor 64 -> 70. Rejected: a fully built per-namespace name table (`Windows.Win32` is one 186k-name namespace, so building it costs ~35 ms vs the 8 ms enum scan), and `Index::namespace_types` (saves ~1 ms) |
| B5 | Drop eager per-method `dependencies` walks (`Method`, `CppMethod`); walk on demand only in package cfg paths (`Cfg::difference` takes `&impl Dependencies`); remove `TypeMap::combine` | PR #5597. -63 lines; identical output (7 generators). End-to-end without rustfmt, min of 5 interleaved: reactor 291 -> 112 ms; `Windows.UI.Xaml` 992 -> 446 ms; `Uri`/`--sys GetTickCount` unchanged; `tool-package` 13.6 -> 13.9 s. Earlier "pre-finish" timers excluded the writer and missed this |
| B6 | `format::write_tokens` keeps only spacing state for the previous token and drops a group before recursing, so its stream is moved rather than deep-copied by proc_macro2 | PR #5598. Format pass Xaml ~90 -> ~45 ms, reactor ~10 -> ~6 ms; identical output. Rejected: `combine` via `into_token_stream` (noise) |
| B7 | Custom String-backed token stream / `quote!` (drop proc_macro2 copies, per-ident allocs, separate format pass) | Measured first, with and without rustfmt (median of 5, noisy): reactor 125 vs 374 ms; Xaml 541 vs 2246 ms; Uri 36 vs 133 ms. rustfmt is ~65-75% of wall time; token layer (write + format) ~35 ms reactor, ~300 ms Xaml, so ceiling ~10% end to end. Undecided |
| B8 | `File` stores `Cow<'static, [u8]>`; `File::new` takes `impl Into<Cow<..>>` so embedded default metadata (~21 MB) is borrowed, not copied (bindgen, rdl, tool-reactor-metadata) | Validated (7 generators, tests, clippy). Noisy A/B median: `Uri` 35 -> 29 ms; `--sys GetTickCount` 47 -> 43 ms; reactor ~unchanged. PR #5599 (with B9) |
| B9 | `Index` per-namespace `{ types, apis }` instead of duplicate `types` + `items` maps (types no longer re-inserted as items) | Validated eager version. Noisy (busy machine): `Uri` ~10% faster than B8 alone; reactor/`--sys` within noise; index.rs +24 lines. Rejected: lazy `OnceLock` apis (Uri 2x faster but reactor/`--sys` same since they touch Win32 broadly, and interior mutability trips `clippy::mutable_key_type` for every map keyed by rows, including consumers); saved as `files\index_lazy.rs`. PR #5599. Quiet machine, median of 11 vs master: `Uri` 31.8 -> 25.9 (B8) -> 22.8 ms; `--sys GetTickCount` 41.4 -> 36.4 -> 34.4; reactor 111.0 -> 106.8 -> 103.7; Xaml 417 -> 410 -> 410 |
| B4 | Reassess deeper redesign (resolved refs, attribute classification, signature views) | Pending |

### RDL investigation

Workload: `tool-roundtrip` (~7 s), with an in-process phase harness (`%TEMP%\rdltime`). Win32 write
is spread out with no single hotspot: types 48%, constants 21%, functions 21%, format 21%, file I/O
about 20% (`create_dir_all` per file). Win32 read: syn parsing ~36%, attributes ~35%. `item_names`
re-parses every Win32 RDL file (~19% of the roundtrip).

| # | Change | Status |
| --- | --- | --- |
| R1 | Writer `Layout` keeps `TokenStream`s and formats tokens directly (`formatter::format_tokens`, new public API) instead of token -> text -> token; owned `format_seq` avoids proc_macro2 deep copies | Byte-identical roundtrip. winrt-write ~1100 -> ~930 ms; win32-write ~-3%. PR #5600 |
| R2 | Attribute predicates resolve names only (`find_attribute_name`) instead of encoding constructor signatures; single-parse fn-arg attributes; single-allocation `unraw_to_string` | Byte-identical roundtrip. winrt-read ~2060 -> ~1820 ms; win32-read ~-3%. PR #5600 (with R1) |
| R3 | `partition_map` helper parses `.rdl` files in parallel for `tool-roundtrip` and `merge_arch_rdl` | Win32 item names ~1300 -> ~240 ms; roundtrip ~6.5-7.4 -> ~5.5-6.0 s. PR #5601 |
| R4 | Rejected: single `create_dir_all` per write (~70 ms of ~1.9 s, within roundtrip noise). Remaining candidates: cache `AttributeInfo` per type; run WinRT phase in parallel in `tool-roundtrip` | - |

### tool-win32 investigation

Workload: `.\target\profiling\tool-win32.exe --partial --sdk-imports --sdk-macros` from the repo
root (byte-identical output check: `git status`). Baseline ~180 s. Three capture threads (one per
target) are the critical path; main thread (merge/project/compile) ~25 s. Profile the companion with
a `/Z7 /DEBUG` build of `windows_clang.dll` swapped into the bin dir (update and restore
`build-inputs.txt`); libclang.dll itself has no symbols.

| # | Change | Status |
| --- | --- | --- |
| W1 | `MacroProbeAction::discard` visits only lookup entries for names declared in the failed unit instead of the whole TU lookup map after every failed probe (~30k failures) | Verified against the full scan over the whole workload (no misses). ~180 -> ~132 s. PR #5602 (merged) |
| W2 | `parameter_contracts` calls `clang_getCursor` once per identifier instead of twice | ~132 -> ~125 s. PR #5602 (merged) |
| W3 | Interval index over top-level preprocessing cursors replaces per-token `clang_getCursor` (each a TU-wide search) for macro-expansion lookups | Agrees with `clang_getCursor` whenever it reports an expansion; 2319 of ~10.6M lookups additionally find an enclosing expansion where libclang's declaration pass stopped first. Output byte-identical. ~125 -> ~97 s. PR #5603 (merged) |

### Runtime crates investigation

Workloads: `reactor-stress` (untracked sample `crates/samples/reactor/stress`, 400 rows x 300
iterations, ~2.7 s profiling build) and a microbenchmark crate kept outside the repo in the session
`files\rtbench` (path dependencies on the workspace; native baselines where available).

Reactor stress main thread: WinUI ~68%, Reactor's own Rust ~23% (planning, drop glue, heap,
memcpy), runtime crates ~3.5% combined (cast/QI ~2.5% incl, HSTRING ~0.5%, IReference ~0.4%).

Microbenchmarks (ns, not on a quiet machine): cast/AddRef/Release, `#[implement]` creation,
IReference boxing, `Error` and future `ready().join()` are at or below native equivalents. Stock
`IVector::GetAt` is ~10 ns (RwLock read; inherent to the thread-safe contract).

| # | Change | Result |
| --- | --- | --- |
| S1 | HSTRING: memcpy `from_wide`; chunked ASCII-prefix widening for `From<&str>`/`From<&OsStr>`; vectorized ASCII compare for `eq` with str/OsStr; ASCII narrowing for `String::try_from`, `to_string_lossy`, `to_os_string` | Quiet, interleaved vs master, 225 chars: from_str 158 -> 39, from_wide 115 -> 31 (native 32), eq 122 -> 19, to_string 189 -> 40; ASCII with non-ASCII tail: from_str 161 -> 45, eq 123 -> 28; 14 chars ~1.15-1.3x; all-Greek flat (eq ~2.5 ns slower). PR #5604 (merged, with `reactor-stress` sample) |

Reactor's own overhead (post-#5604 profile, parked: alternative Reactor experiments are under way
elsewhere): WinUI control creation ~25% and `TextBox.Text` sets ~17% dominate. Reactor's own Rust
is ~21%; an estimated 5-7% of it is recoverable:
- Repeated SipHash `kind`/`owners`/`index_writes` lookups per property in `WinUiAdapter`
  (~3-4%).
- `Rc<[_]>`/`Vec` collects and clones in `reconcile_object` (~1.5%).
- Component-layer SipHash (~1%).

Dropped: non-ASCII HSTRING -> `String` with an ASCII prefix (244 -> 108 ns for a 33-char ASCII prefix
and non-ASCII tail, but rare and not hot), and the non-agile `FactoryCache` class-name HSTRING (31 ns against a ~970 ns agile factory
load; only non-agile factories pay it).

### Canvas and text investigation

Benchmarks in the session `files\gfxbench` compare the wrappers with native calls on the same
objects (`as_interface`). Canvas drawing is at native parity (1000 `fill_rect` 319 vs 313 us).
windows-text overheads are small absolute costs next to DirectWrite:

| Case (630-byte paragraph) | Wrapper | Native | Cause |
| --- | --- | --- | --- |
| `line_metrics` ASCII / mixed | 146 / ~460 ns | 52 ns | `GetMetrics` + `GetFlowDirection` (needed for bounds), output Vec; mixed adds the cursor walk |
| `cluster_metrics` ASCII / mixed | ~7-9 / ~8-10 us | ~5-7 us | output conversion (~3 ns/cluster); cursor per cluster |
| `glyph_runs` | ~10 ns/glyph | - | renderer callback, cursor per glyph |

Cursor (`offsets.rs`, ~0.5 ns/byte) experiments with 16-byte ASCII skipping: long steps over
ASCII up to 1.5x faster, but per-cluster steps and dense non-ASCII/CJK 10-30% slower in every
variant. Not pursued.

### Registry and version investigation

Benchmarks in the session `files\regbench` compare windows-registry with windows-sys calls.
`get_u32`, `set_string`, `open`, and key/value enumeration were at native parity. `get_value`
(and `get_string`, `get_hstring`, `get_multi_string`, `get_bytes` through it) queried the size and
then the data: ~5.2 vs 2.6 us native for a short string. A single query into a 512-byte stack
buffer, retrying on `ERROR_MORE_DATA`, matches native (~2.7 us) and no longer fails when a value
grows between the two queries. windows-version is thin (`RtlGetVersion`, one registry read).

### Macros investigation

Benchmarks in the session `files\macrobench`: 200 types x 2 interfaces, external crates using the
repo by path (proc macros at opt-level 0, as users build them). Expansion measured with
`-Ztime-passes` (`macro_expand_crate`).

| Crate | Clean debug | `macro_expand_crate` |
| --- | --- | --- |
| proc (`#[interface]` + `#[implement]`) | 7.9 s | 0.99 s |
| decl (`interface_decl!` + `implement_decl!`) | 4.2 s | 0.20 s |
| `#[interface]` + `implement_decl!` | - | 0.29 s |
| `interface_decl!` + `#[implement]` | - | 0.93 s -> 0.36 s |

The fixed clean-build cost is syn/quote/proc-macro2 (~3.7 s). `#[implement]` built `syn::Item`s with
`parse_quote!` and re-tokenized them; emitting tokens directly with `quote!` (output identical
after syn normalization) cut its expansion ~2.6x. What remains is mostly token construction
through the proc-macro bridge, not syn parsing.

### Collections investigation

Benchmarks in the session `files\collbench` compare `IMap<HSTRING, IInspectable>` from
`BTreeMap` with native `PropertySet` (n = 1000). Full iteration was already ~2x faster than
native (pair objects dominate). Map views stored a `BTreeMap` and copied every entry on `First`
(22 us vs native 166 ns). Views now share a sorted `Arc<[(K, V)]>` with their iterators:
`First` 52 ns, view iteration 78 -> 57 us, `Lookup` 90 -> 76 ns (binary search; native hash 37
ns). `IMap::GetView` stays an O(n) snapshot (22 us vs native 148 ns) by contract.

### Numerics, future, and animation

Numerics had no `#[inline]`, so matrix operations were cross-crate calls (vectors were already
auto-inlined as tiny leaf functions). Adding `#[inline]` (session `files\numbench`, n = 4096):
4x4 add 3.2 -> 0.65 ns, 4x4 mul throughput 5.7-11 -> 3.3 ns, 3x2 mul chain 4.1 -> 2.4 ns.
LLVM already vectorizes the scalar 4x4 multiply to SSE (16 mulps), so a row-wise rewrite or
intrinsics produce the same code. Forcing `inline(always)` on 4x4 mul makes dependent chains 2.5x
faster but throughput loops 1.4-2.4x slower (loop vectorizer shuffles), so LLVM keeps the choice.
Future and animation are thin wrappers dominated by COM calls and kernel waits; nothing to gain.

## Quality Sweep

A manual crate-by-crate review did not scale, so the sweep enables workspace lints one at a time
and keeps only those whose actual fixes are clearly better.

### Lint selection

Adopt a lint only if it catches bugs, wasted work, or dead code, or clearly simplifies the code; not
for taste. Read its hits before adopting. Use `warn` (CI's `-D warnings` enforces it), not `deny`.
Skip lints with no hits. Change bindgen output only when the generated code gets clearly better.
Generated `windows`/`windows-sys` do not inherit workspace lints, but per-crate `bindings.rs`,
bindgen `expected/*.rs`, and build.rs `OUT_DIR` bindings are linted.

Per lint (about 2.5 minutes): add it to `Cargo.toml`, run one JSON clippy pass to find packages
with hits, run `clippy --fix` and `cargo fmt` only on those packages, then verify both passes of
`.github/workflows/clippy.yml` with `-D warnings`. Never run `clippy --fix` workspace-wide: it is
~5x slower than clippy (~6 min) and invalidates clippy's cache. Fixes can cascade (deriving `Eq` on
an inner type makes outer types eligible), so rerun until clean. Lints without machine fixes need
hand edits.

| Lint | Decision |
| --- | --- |
| `checked_conversions`, `explicit_into_iter_loop`, `unnested_or_patterns`, `unnecessary_semicolon`, `redundant_else`, `derive_partial_eq_without_eq` | Adopted |
| `significant_drop_in_scrutinee` | Adopted: found a mutex held across `TimerRegistration::cancel` in Reactor `TaskControl::cancel` |
| `redundant_imports` | Rejected: clippy runs with unified features, so it flags `alloc::vec::Vec` imports that `no_std` builds of strings/result/collections need, and a `pub use` other modules glob-import. Clean hits applied by hand |
| `redundant_closure_for_method_calls` | Rejected: long trait paths in generated and hand-written code; conflicts with `unused_qualifications` |
| `ignored_unit_patterns` | Rejected: rewrites `_: &()` to `(): &()` in every Reactor component |
| `elidable_lifetime_names`, `cast_lossless` | Rejected: cosmetic bindgen output churn; `u16::from(b'a')` is noisier than `b'a' as u16` |
| `missing_const_for_fn`, `redundant_pub_crate`, `option_if_let_else`, `suboptimal_flops`, `trivial_numeric_casts`, `ptr_as_ptr` | Rejected: `const` is an API commitment; style churn; less readable; `mul_add` changes results; mostly bindgen `as` casts |
| `needless_collect`, `collection_is_never_read`, `suspicious_operation_groupings`, `iter_on_single_items`, `redundant_lifetimes` | Rejected: false positives (scoped threads must all spawn before joining, keep-alive Vecs, matrix math) or intentional test code |
| `needless_pass_by_ref_mut`, `unused_self`, `unnecessary_wraps`, `or_fun_call`, `branches_sharing_code`, `fallible_impl_from`, `needless_continue` | Rejected: hits are deliberate signatures or judgment calls; fix individual hits by hand when clearly better |

### Workspace build cost

Cold `cargo clippy --all-targets` ~77 s and `cargo test --no-run` ~122 s; warm clippy ~1 s.
Samples (147 of 236 members) do not affect wall time. The critical path is the proc macros, then
`windows-core`, then the `windows` crate with 99 unified features (most from `test_windows`).
`bench = false` in the `windows`/`windows-sys` `[lib]` stops `--all-targets` building each a second
time in test mode (~50 s, 4.7 GB for `windows`); `tool-package` preserves it.

### Manual review decisions

Decisions from reviewing `windows-metadata`; do not reopen them without new evidence:

| Finding | Decision |
| --- | --- |
| `MethodParamMap`, `reader::ModuleRef`, `MemberForwarded`, `AssemblyFlags`, `writer::BlobId`/`StringId` are never named outside the crate | Keep: reachable through used public signatures |
| `hash.rs` copied into bindgen (93% similar) | Keep both: sharing would add public API to metadata |
| `BufferInfo` has no coverage in `test_metadata` | Accept: covered by the rdl and clang round trips |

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
