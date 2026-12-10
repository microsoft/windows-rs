# WebView generation

Run `cargo run -p tool-webview` from the repository root. The tool captures the pinned SDK headers
for x86, x64, and ARM64, writes metadata under `target\webview`, generates the selected safe wrappers,
and runs bindgen for the private ABI. The SDK pin does not select the installed browser runtime.

After a schema-only change, `cargo run -p tool-webview -- --projection-only` reuses that captured
metadata. Use the full command when changing the SDK pin or capture pipeline.

## Selection and contracts

`src\schema.toml` selects native interface families. Each wrapper exposes every supported member
of its family unless excluded. The schema records public-name overrides, Rust usage documentation,
and required object-result contracts; it does not repeat signatures or declaring interfaces.
Referenced non-flags enums include every native variant and preserve other values in `Other`,
using the native integer width and signedness. Every member links to its native reference.

Object results are optional unless marked `required = true`, which needs evidence from the native
contract. Versioned calls query their declaring interface; wrappers retain the base interface.
Lifecycle and application policy stay handwritten.

Unsupported directions, optional parameters, buffer shapes, and unknown callback shapes are skipped
and reported in `target\webview\skipped.txt`. Documenting, renaming, or assigning a nullability
contract to a skipped member fails generation. Stale schema entries, ambiguous members, duplicate
method names, and empty wrappers also fail. Review generated API changes and both the capture
omissions and projection skips when updating the SDK.

Methods sharing a native callback interface must agree on its result conversion. Conflicting
contracts fail generation.

`src\webview.txt` contains only the remaining handwritten surface and platform dependencies.
Selected method, enum constant, callback implementation, and removal filters are derived by the
projection. Generated files are `generated.rs`, `generated_handlers.rs`, and `bindings.rs`.
Unchanged output retains its file timestamp; wrapper sources are formatted before comparison.

Validate the tool by regenerating the checked-in output, reviewing the diff, and compiling
`windows-webview`. A generator refactor should leave the output unchanged. Runtime and native
checks are documented in `crates\tests\libs\webview\readme.md`.
