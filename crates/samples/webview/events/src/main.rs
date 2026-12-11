use windows_webview::*;

fn main() -> Result<()> {
    WebViewWindow::new("WebView2 events - windows-rs")
        .size(1024, 768)
        .run(|host| {
            let webview = host.webview();
            let completed = webview.clone();

            let registrations = vec![
                webview.on_navigation_starting(|args| {
                    println!(
                        "navigation {:?} starting: {:?} (user initiated = {:?})",
                        args.navigation_id(),
                        args.uri(),
                        args.is_user_initiated()
                    );
                })?,
                webview.on_content_loading(|args| {
                    println!(
                        "content loading: navigation {:?} (error page = {:?})",
                        args.navigation_id(),
                        args.is_error_page()
                    );
                })?,
                webview.on_navigation_completed(move |args| {
                    println!(
                        "navigation {:?} completed: success = {:?}, title = {:?}",
                        args.navigation_id(),
                        args.is_success(),
                        completed.document_title()
                    );
                })?,
                webview.on_document_title_changed(|webview| {
                    println!("document title changed: {:?}", webview.document_title());
                })?,
                webview.on_new_window_requested(|args| {
                    // Fail fast if the popup policy cannot be applied, not if logging fails.
                    args.set_handled(true).unwrap();
                    println!("blocked new window for: {:?}", args.uri());
                })?,
                webview.on_permission_requested(|args| {
                    // Continuing after a failed denial could leave the browser's default policy.
                    args.set_state(PermissionState::Deny).unwrap();
                    println!("denied {:?} permission for {:?}", args.kind(), args.uri());
                })?,
                webview.on_window_close_requested(|_| {
                    println!("page requested window close");
                })?,
                webview.on_process_failed(|args| {
                    println!("process failed: {:?}", args.kind());
                })?,
            ];

            webview.navigate("https://learn.microsoft.com/windows/dev-environment/")?;
            host.retain_all(registrations);
            Ok(())
        })
}
