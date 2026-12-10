#![windows_subsystem = "windows"]

use std::rc::Rc;
use windows_reactor::*;
use windows_webview::{EventRegistration, PrintDialogKind, Result, WebView, webview_result};

const HOME: &str = "https://learn.microsoft.com/windows/apps/";

#[derive(Default)]
struct Browser {
    address: String,
    webview: Option<WebView>,
    registrations: Vec<EventRegistration>,
    status: String,
    link: String,
    title: String,
    active_navigation_id: Option<u64>,
    can_go_back: bool,
    can_go_forward: bool,
    muted: bool,
    playing_audio: bool,
}

#[derive(Clone)]
enum Message {
    Address(String),
    Back,
    DevTools,
    Downloads,
    Forward,
    Go,
    HistoryChanged,
    Initialized(std::result::Result<WebView, IntegrationError>),
    Navigated { navigation_id: u64, status: String },
    Navigating { navigation_id: u64, uri: String },
    Print,
    ReceivedFromPage(String),
    Refresh,
    Reload,
    Script,
    SendToPage,
    Status(String),
    Stop,
    TaskManager,
    ToggleMute,
}

impl Component for Browser {
    type Input = ();
    type Message = Message;

    fn create(_input: &(), _context: &ComponentContext<Self>) -> Self {
        Self {
            address: HOME.to_string(),
            status: "creating".to_string(),
            ..Default::default()
        }
    }

    fn update(&mut self, message: Message, context: &ComponentContext<Self>) {
        match message {
            Message::Address(address) => self.address = address,
            Message::Back => self.command(WebView::go_back),
            Message::DevTools => self.command(WebView::open_dev_tools_window),
            Message::Downloads => self.command(WebView::open_default_download_dialog),
            Message::Forward => self.command(WebView::go_forward),
            Message::Go => {
                let address = normalize(&self.address);
                self.command(|webview| webview.navigate(&address));
            }
            Message::HistoryChanged => {
                self.refresh();
                self.refresh_source();
            }
            Message::Initialized(result) => match result {
                Ok(webview) => match setup(&webview, context.sender()) {
                    Ok(registrations) => {
                        self.registrations = registrations;
                        self.status = "installing page bridge".to_string();
                        self.webview = Some(webview);
                    }
                    Err(error) => self.status = format!("setup failed: {error}"),
                },
                Err(error) => self.status = format!("creation failed: {error:?}"),
            },
            Message::Navigated {
                navigation_id,
                status,
            } => self.navigation_completed(navigation_id, status),
            Message::Navigating { navigation_id, uri } => {
                self.navigation_started(navigation_id, uri);
            }
            Message::Print => {
                self.command(|webview| webview.show_print_ui(PrintDialogKind::Browser));
            }
            Message::ReceivedFromPage(message) => {
                self.status = format!("page message: {message}");
            }
            Message::Refresh => self.refresh(),
            Message::Reload => self.command(WebView::reload),
            Message::Script => {
                if let Some(webview) = &self.webview {
                    let sender = context.sender();
                    if let Err(error) = webview.execute_script(
                        r#"document.title = "windows-rs script";
                           window.chrome.webview.postMessage(location.href);
                           document.title"#,
                        move |result| {
                            _ = sender.send(Message::Status(format!("script result: {result:?}")));
                        },
                    ) {
                        self.status = format!("command failed: {error}");
                    }
                }
            }
            Message::SendToPage => {
                self.command(|webview| webview.post_web_message_as_string("Hello from Rust"));
            }
            Message::Status(status) => self.status = status,
            Message::Stop => self.command(WebView::stop),
            Message::TaskManager => self.command(WebView::open_task_manager_window),
            Message::ToggleMute => {
                let muted = !self.muted;
                self.command(|webview| webview.set_muted(muted));
            }
        }
    }

    fn view(&self, _input: &(), context: &mut ViewContext<Self>) -> View {
        context.window_title(if self.title.is_empty() {
            "WebView2 - Reactor host".to_string()
        } else {
            format!("{} - WebView2", self.title)
        });
        context.window_visuals(
            WindowVisuals::new()
                .backdrop(SystemBackdrop::Mica)
                .client_size(1000.0, 750.0),
        );

        let ready = self.webview.is_some();
        let button = |label: &str, message| {
            Button::new()
                .on_click(context.message(message))
                .is_enabled(ready)
                .content(label)
        };
        let (reload_label, reload) = if self.active_navigation_id.is_some() {
            ("Stop", Message::Stop)
        } else {
            ("Reload", Message::Reload)
        };
        let toolbar = Grid::new()
            .columns([
                GridLength::Auto,
                GridLength::Auto,
                GridLength::Auto,
                GridLength::STAR,
                GridLength::Auto,
            ])
            .column_spacing(8.0)
            .margin(Thickness::uniform(8.0))
            .children((
                button("Back", Message::Back)
                    .is_enabled(self.can_go_back)
                    .grid_column(0),
                button("Forward", Message::Forward)
                    .is_enabled(self.can_go_forward)
                    .grid_column(1),
                button(reload_label, reload).grid_column(2),
                TextBox::new()
                    .text(&self.address)
                    .placeholder_text("Enter a URL")
                    .on_text_changed(
                        context.callback(|value: Rc<str>| Message::Address(value.to_string())),
                    )
                    .grid_column(3),
                button("Go", Message::Go).grid_column(4),
            ));
        let mute_label = match (self.muted, self.playing_audio) {
            (true, _) => "Unmute",
            (false, true) => "Mute (playing)",
            (false, false) => "Mute",
        };
        let actions = StackPanel::new()
            .orientation(Orientation::Horizontal)
            .spacing(8.0)
            .margin(Thickness::uniform(8.0))
            .grid_row(2)
            .children((
                button("Run script", Message::Script),
                button("Post message", Message::SendToPage),
                button(mute_label, Message::ToggleMute),
                button("Print", Message::Print),
                button("Downloads", Message::Downloads),
                button("DevTools", Message::DevTools),
                button("Task manager", Message::TaskManager),
            ));
        let status = TextBlock::new()
            .margin(Thickness::uniform(8.0))
            .grid_row(3)
            .text(if self.link.is_empty() {
                &self.status
            } else {
                &self.link
            });

        Grid::new()
            .rows([
                GridLength::Auto,
                GridLength::STAR,
                GridLength::Auto,
                GridLength::Auto,
            ])
            .children((
                toolbar,
                Border::new()
                    .grid_row(1)
                    .content(webview_result(context.callback(Message::Initialized))),
                actions,
                status,
            ))
            .into()
    }
}

impl Browser {
    fn navigation_started(&mut self, navigation_id: u64, uri: String) {
        self.active_navigation_id = Some(navigation_id);
        self.status = format!("loading: {uri}");
    }

    fn navigation_completed(&mut self, navigation_id: u64, status: String) {
        if self.active_navigation_id != Some(navigation_id) {
            return;
        }
        self.active_navigation_id = None;
        self.status = status;
        self.refresh();
        self.refresh_source();
    }

    fn command(&mut self, action: impl FnOnce(&WebView) -> Result<()>) {
        if let Some(webview) = &self.webview
            && let Err(error) = action(webview)
        {
            self.status = format!("command failed: {error}");
        }
    }

    // Property-change events only signal; the current values are read here on the UI thread.
    fn refresh(&mut self) {
        let Some(webview) = &self.webview else {
            return;
        };
        let result = (|| {
            self.title = webview.document_title()?;
            self.can_go_back = webview.can_go_back()?;
            self.can_go_forward = webview.can_go_forward()?;
            self.muted = webview.is_muted()?;
            self.playing_audio = webview.is_document_playing_audio()?;
            self.link = webview.status_bar_text()?;
            Result::Ok(())
        })();
        if let Err(error) = result {
            self.status = format!("refresh failed: {error}");
        }
    }

    // Only navigation events may replace the editable address.
    fn refresh_source(&mut self) {
        let Some(webview) = &self.webview else {
            return;
        };
        match webview.source() {
            Ok(source) if !source.is_empty() && self.active_navigation_id.is_none() => {
                self.address = source;
            }
            Ok(_) => {}
            Err(error) => self.status = format!("refresh failed: {error}"),
        }
    }
}

fn setup(webview: &WebView, sender: LocalSender<Message>) -> Result<Vec<EventRegistration>> {
    // The host draws link targets in its own status line.
    webview.settings()?.set_status_bar_enabled(false)?;
    initialize(webview, sender.clone())?;

    let refresh = |sender: &LocalSender<Message>| {
        let sender = sender.clone();
        move |_: WebView| _ = sender.send(Message::Refresh)
    };
    let navigating = sender.clone();
    let navigated = sender.clone();
    let history = sender.clone();
    let page = sender.clone();
    let new_window = webview.clone();
    let new_window_sender = sender.clone();
    let downloads = sender.clone();
    let permissions = sender.clone();
    let failures = sender.clone();

    Ok(vec![
        webview.on_document_title_changed(refresh(&sender))?,
        webview.on_history_changed(move |_| _ = history.send(Message::HistoryChanged))?,
        webview.on_status_bar_text_changed(refresh(&sender))?,
        webview.on_is_muted_changed(refresh(&sender))?,
        webview.on_is_document_playing_audio_changed(refresh(&sender))?,
        webview.on_navigation_starting(move |args| {
            let message = match (args.navigation_id(), args.uri()) {
                (Ok(navigation_id), Ok(uri)) => Message::Navigating { navigation_id, uri },
                (Err(error), _) | (_, Err(error)) => {
                    Message::Status(format!("navigation starting: {error}"))
                }
            };
            _ = navigating.send(message);
        })?,
        webview.on_navigation_completed(move |args| {
            let navigation_id = match args.navigation_id() {
                Ok(navigation_id) => navigation_id,
                Err(error) => {
                    _ = navigated.send(Message::Status(format!(
                        "navigation status failed: {error}"
                    )));
                    return;
                }
            };
            let status = match (args.is_success(), args.web_error_status()) {
                (Ok(true), _) => "loaded".to_string(),
                (Ok(false), Ok(error)) => format!("navigation failed: {error:?}"),
                (Err(error), _) | (_, Err(error)) => format!("navigation status failed: {error}"),
            };
            _ = navigated.send(Message::Navigated {
                navigation_id,
                status,
            });
        })?,
        // Keep pop-ups in this view rather than opening unmanaged browser windows.
        webview.on_new_window_requested(move |args| {
            let result = args
                .set_handled(true)
                .and_then(|()| args.uri())
                .and_then(|uri| new_window.navigate(&uri));
            if let Err(error) = result {
                _ = new_window_sender.send(Message::Status(format!("new window failed: {error}")));
            }
        })?,
        webview.on_download_starting(move |args| {
            let status = match args.result_file_path() {
                Ok(path) => format!("downloading: {path}"),
                Err(error) => format!("download failed: {error}"),
            };
            _ = downloads.send(Message::Status(status));
        })?,
        webview.on_permission_requested(move |args| {
            let status = match (args.kind(), args.uri()) {
                (Ok(kind), Ok(uri)) => format!("{kind:?} permission requested by {uri}"),
                (Err(error), _) | (_, Err(error)) => format!("permission request: {error}"),
            };
            _ = permissions.send(Message::Status(status));
        })?,
        webview.on_process_failed(move |args| {
            let status = match (args.kind(), args.reason()) {
                (Ok(kind), Ok(reason)) => format!("process failed: {kind:?} ({reason:?})"),
                (Err(error), _) | (_, Err(error)) => format!("process failed: {error}"),
            };
            _ = failures.send(Message::Status(status));
        })?,
        webview.on_web_message_received(move |args| {
            let message = match args.web_message_as_json() {
                Ok(message) => Message::ReceivedFromPage(message),
                Err(error) => Message::Status(format!("message retrieval failed: {error}")),
            };
            _ = page.send(message);
        })?,
    ])
}

fn initialize(webview: &WebView, sender: LocalSender<Message>) -> Result<()> {
    let ready = webview.clone();
    webview.add_script_to_execute_on_document_created(
        r#"window.chrome.webview.addEventListener("message", event => {
               document.title = "Host message: " + String(event.data);
               window.chrome.webview.postMessage(event.data);
           });"#,
        move |result| {
            let status = match result {
                Ok(_) => match ready.navigate(HOME) {
                    Ok(()) => "ready".to_string(),
                    Err(error) => format!("initial navigation failed: {error}"),
                },
                Err(error) => format!("page bridge failed: {error}"),
            };
            _ = sender.send(Message::Status(status));
        },
    )
}

fn normalize(address: &str) -> String {
    let address = address.trim();
    if address.contains("://") {
        address.to_string()
    } else {
        format!("https://{address}")
    }
}

fn main() -> Result<()> {
    App::run_component::<Browser>(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn superseded_navigation_cannot_finish_the_active_navigation() {
        let mut browser = Browser {
            address: "address draft".into(),
            ..Default::default()
        };
        browser.navigation_started(1, "https://first.example".into());
        browser.navigation_started(2, "https://second.example".into());
        browser.navigation_completed(1, "cancelled".into());
        assert_eq!(browser.active_navigation_id, Some(2));
        assert_eq!(browser.status, "loading: https://second.example");
        assert_eq!(browser.address, "address draft");

        browser.navigation_completed(2, "loaded".into());
        assert_eq!(browser.active_navigation_id, None);
        assert_eq!(browser.status, "loaded");

        browser.navigation_completed(1, "cancelled".into());
        assert_eq!(browser.status, "loaded");
    }
}
