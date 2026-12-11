use windows_webview::*;

const PAGE: &str = r#"<!DOCTYPE html><html><body>
<h1>windows-webview IPC</h1>
<button onclick="chrome.webview.postMessage('ping from page')">Send to host</button>
<pre id="log"></pre>
<script>
  chrome.webview.addEventListener('message', e => {
    document.getElementById('log').textContent += 'host says: ' + e.data + '\n';
  });
</script>
</body></html>"#;

fn main() -> Result<()> {
    WebViewWindow::new("WebView2 IPC - windows-rs")
        .size(1024, 768)
        .run(|host| {
            let webview = host.webview();
            let reply = webview.clone();
            let script = webview.clone();

            let registrations = vec![
                webview.on_web_message_received(move |args| {
                    if let Err(error) = args.web_message_as_json().and_then(|message| {
                        println!("page sent: {message}");
                        reply.post_web_message_as_string(&format!("echo {message}"))
                    }) {
                        eprintln!("message echo failed: {error}");
                    }
                })?,
                webview.on_navigation_completed(move |args| {
                    if let Err(error) = args.is_success().and_then(|success| {
                        if !success {
                            eprintln!("navigation failed; skipping script execution");
                            return Ok(());
                        }
                        script.execute_script("document.title", |result| {
                            println!("execute_script returned: {result:?}");
                        })
                    }) {
                        eprintln!("could not execute script after navigation: {error}");
                    }
                })?,
            ];
            host.retain_all(registrations);
            let navigate = webview.clone();
            webview.add_script_to_execute_on_document_created(
                "chrome.webview.postMessage('document created: ' + location.href);",
                move |result| {
                    if let Err(error) = result.and_then(|_| navigate.navigate_to_string(PAGE)) {
                        eprintln!("page initialization failed: {error}");
                    }
                },
            )?;
            Ok(())
        })
}
