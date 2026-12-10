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

The resolver searches each native inheritance family and rejects missing or ambiguous members.
Types and parameter directions drive the same conversions for methods and properties. A versioned
call queries its owner; wrapper storage retains the original interface baseline.

| Contract | Owning layer |
| --- | --- |
| HRESULT, retval classification, native vtables | Metadata and bindgen |
| Scalar, enum, string, object input/output conversion | Shared projection conversion |
| Object-result nullability | `Option` by default; schema `required = true` needs native semantic evidence |
| Callback signatures and event token pairing | Metadata, validated before emitting adapters |
| STA capture storage, at-most-once completion, event callback borrowing | Private handler macros |
| Subscription removal and deferral completion on drop | Handwritten lifecycle types |

Callbacks retain borrowed objects before invoking application code. Subscription guards retain
their native source. Initiating methods return synchronous failures; completion callbacks receive
the asynchronous outcome when invoked. A failed version query consumes the callback without
calling it. Successful initiation does not guarantee delivery during shutdown. ABI bindings and
native implementation handles remain private.

Unsupported directions, optional parameters, buffer shapes, and unknown callback shapes are skipped
and reported in `target\webview\skipped.txt`. Documenting, renaming, or assigning a nullability
contract to a skipped member fails generation. Stale schema entries, ambiguous members, duplicate
method names, and empty wrappers also fail. Review generated API changes and both the capture
omissions and projection skips when updating the SDK.

The emitter currently shares one adapter per native callback interface, so methods sharing it must
use the same result conversion. Conflicting contracts fail generation rather than using whichever
method was processed first. This is an emitter restriction, not a COM nullability rule.

There is no fallback-value configuration. Native failures propagate. Successful string outputs
retain the decoder's null/malformed-UTF-16-to-empty behavior; object nullability does not change
that separate data-fidelity policy.

`src\webview.txt` contains only the remaining handwritten surface and platform dependencies.
Selected method, enum constant, callback implementation, and removal filters are derived by the
projection. Generated files are `generated.rs`, `generated_handlers.rs`, and `bindings.rs`.
Unchanged output retains its file timestamp; wrapper sources are formatted before comparison.

Run `cargo test -p tool-webview` for shared-call composition, extension to another member/family,
unsupported-contract rejection, and no-op generation. A synthetic metadata fixture compiles and
executes the projection with real bindgen output and the production callback macros. It checks
optional and required object results, native failures, and retained ownership, and compiles
versioned events with base-interface senders and parameter-name collisions. Runtime and native
checks are documented in `crates\tests\libs\webview\readme.md`.
