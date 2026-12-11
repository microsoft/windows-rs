# windows-webview

Show web content in a Windows app with Microsoft Edge WebView2, and exchange messages between Rust
and JavaScript. The WebView2 runtime ships with Windows 11 and is installed on most Windows 10
machines.

COM-based apps also need the SDK's architecture-matched `WebView2Loader.dll` beside the executable
or on its DLL search path. Installing the Evergreen Runtime does not deploy this loader for the app.

- 📦 [crates.io](https://crates.io/crates/windows-webview)
- 📖 [docs.rs](https://docs.rs/windows-webview)
- 🧩 [Samples](https://github.com/microsoft/windows-rs/tree/master/crates/samples/webview)
- 📁 [Source](https://github.com/microsoft/windows-rs/tree/master/crates/libs/webview)

## Open a page

```toml
[dependencies]
windows-webview = "0.101"
```

```rust,no_run
use windows_webview::*;

fn main() -> Result<()> {
    WebViewWindow::new("WebView2")
        .size(1000, 700)
        .run(|host| host.webview().navigate("https://github.com/microsoft/windows-rs"))
}
```

`run` initializes a COM STA, creates the window and browser, and runs until the window closes.
It cannot run on a thread already initialized as an MTA.

Event methods return an `EventRegistration` that unsubscribes when dropped; `host.retain` keeps it
for the life of the window. Treat page messages as untrusted input.

`Settings`, `Profile`, downloads, and the navigation, permission, focus, key, process, and message
event arguments return `Result` from native accessors, including getters. Handle errors rather than
treating them as empty strings, zero, or `false`. Versioned operations query their required native
interface when called; acquiring a wrapper does not require the newest WebView2 runtime.
Their enums retain unrecognized native values in `Other(i32)` and are non-exhaustive.
`PermissionKind::Unknown` represents the native unspecified permission kind, not unrecognized values.

Callbacks return `()`: report recoverable errors through application state or diagnostics, rather
than expecting them to propagate out of `run`. Group dependent operations in a `Result`-returning
function or `and_then` chain and handle failure at the callback boundary. Completion callbacks
receive their asynchronous outcome separately from the initiating method's `Result`.
A failed version query returns `E_NOINTERFACE` and drops the supplied callback without invoking it.
Successful initiation does not guarantee completion delivery during shutdown.
An escaping callback panic aborts the process at the native boundary. Use `unwrap` only when
terminating the process is the intended response, not for optional logging or untrusted message data.

## Use another UI framework

With Reactor, enable the `reactor` feature and add `webview(...)` to a view. Its callback receives
the `WebView` once it is ready. Self-contained Reactor apps also need
[windows-reactor-setup](https://docs.rs/windows-reactor-setup).

For a window you create yourself, use `WebViewHost::builder` with its `HWND`. Your code then owns
the message loop and resizing, and closes the host before destroying the window.
The thread must be initialized as a COM STA. Drop hosts, event registrations, and WebView objects
before uninitializing COM.

See the [raw window][raw] sample for a complete HWND host or the [Reactor browser][reactor] for a
browser built with controls.

The [deferred response][deferred] sample serves a JavaScript `fetch` from a Rust worker without a
local HTTP server. Reactor dispatches the response back to the UI thread; request args and deferrals
stay there.

[raw]: https://github.com/microsoft/windows-rs/tree/master/crates/samples/webview/raw-window
[reactor]: https://github.com/microsoft/windows-rs/tree/master/crates/samples/webview/reactor
[deferred]: https://github.com/microsoft/windows-rs/tree/master/crates/samples/webview/deferred-protocol
