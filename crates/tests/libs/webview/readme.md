# WebView tests

Install the WebView2 Evergreen Runtime and make the SDK's matching `WebView2Loader.dll` available
on the DLL search path, then run:

```powershell
$env:RUSTFLAGS = "-D warnings --cfg windows_cast_diagnostics"
cargo +stable test -p windows-webview -p test-webview
cargo +stable run -p test-webview -- --headless
```

`cargo test` covers private library invariants without loading WebView2.
`cargo run` executes the native fixtures and checks COM leak diagnostics at exit. Fixtures create
windows and require a Windows desktop; `--headless` disables the interactive wait at the end.
Bootstrap failures, including an unavailable runtime, fail the run with a TAP bailout and a
nonzero exit code. The required CI run must execute the fixtures, not report a successful skip.

Use `--list-fixtures` to list cases, or `--headless --filter <name>` to select them by substring.

For the Reactor browser sample, edit the address without submitting it, then use "Run script" to
change the page title. The draft must survive that refresh; navigation must still update the address.

## Callback lifetime

Native fixtures record invocation and destruction of non-`Send` captures:

| Fixture | Coverage |
| --- | --- |
| `Callback_CreationOutsideSta` | Both creation entry points on uninitialized and MTA threads |
| `Callback_CreationAndFailure` | Creation, error delivery, closed-object rejection, event release on close, runner bootstrap failure |
| `Callback_NativeCaptureLifetime` | Script completion, subscription removal, close with pending work |
| `SystemHost_CloseDuringCreation` | Creation cancellation |
| `Protocol_CloseWithDeferredResource` | Shutdown with retained request args and deferral |

Library tests cover private invariants: non-agility, once-only completion, marshaled release, and
apartment shutdown with outstanding proxies. Capture destruction and leak counts do not identify
the thread of a completion object's final COM release.

## Generated wrapper contracts

Library tests inject native getter failures, preserve unknown enum values through input/output,
check empty and Unicode strings, and exercise a base-only Profile without requiring newer interfaces.
The status-only completion test checks error delivery and once-only capture release.
Request-body tests cover null streams, chunked reads, read failures, and seek requirements.
`Protocol_NavigateWithRequestPost` reads the same native body twice and checks the exact bytes
forwarded to a loopback server. Reading a body must preserve its stream position.

Regenerate with `cargo run -p tool-webview` and review the checked-in output when changing the
projection tool or schema.
`Script_ExecuteWithResult` checks a successful native result and a script error with an exception,
retaining returned objects beyond the callback and parent result lifetimes. Exception access requires
`succeeded() == false`; its message can include a stack trace.

`Profile_ClearBrowsingDataCompletion` checks the native completion and capture release.
`Download_DeferredAndSubscriptions` retains a download operation through a deferral, checks progress
and state callbacks, verifies the downloaded bytes, and removes a subscription. Its loopback response
gates the second half of the body until subscriptions are installed; it needs no injected input.
The fixture writes and removes one file beneath the repository's `target\webview` directory.

A complete blob was already fully received before the first attempted progress subscription
(`bytes_received == 131072`), so it could not test subsequent byte changes. The gated response checks
that subscription precedes the remaining body. Use ordinary Win32 destination paths: WebView2
reported `FileFailed` for the canonicalizer's `\\?\`-prefixed path in this fixture.
