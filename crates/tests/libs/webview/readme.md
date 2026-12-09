# WebView tests

Install the WebView2 Evergreen Runtime and make the SDK's matching `WebView2Loader.dll` available
on the DLL search path, then run:

```powershell
$env:RUSTFLAGS = "-D warnings --cfg windows_cast_diagnostics"
cargo +stable test -p windows-webview -p test-webview
cargo +stable run -p test-webview -- --headless
```

`cargo test` covers private library invariants and public environment-creation behavior.
`cargo run` executes the native fixtures and checks COM leak diagnostics at exit. Fixtures create
windows and require a Windows desktop; `--headless` disables the interactive wait at the end.
The native runner reports a startup skip if the runtime is unavailable.

Use `--list-fixtures` to list cases, or `--headless --filter <name>` to select them by substring.

## Callback lifetime

`tests/environment.rs` checks both creation entry points on uninitialized and MTA threads.
Native fixtures record invocation and destruction of non-`Send` captures:

| Fixture | Coverage |
| --- | --- |
| `Callback_CreationAndFailure` | Creation, error delivery, closed-object rejection, event release on close |
| `Callback_NativeCaptureLifetime` | Script completion, subscription removal, close with pending work |
| `SystemHost_CloseDuringCreation` | Creation cancellation |
| `Protocol_CloseWithDeferredResource` | Shutdown with retained request args and deferral |

Library tests cover private invariants: non-agility, once-only completion, marshaled release, and
apartment shutdown with outstanding proxies. Capture destruction and leak counts do not identify
the thread of a completion object's final COM release.
