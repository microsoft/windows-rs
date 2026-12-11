use std::{collections::BTreeMap, thread, time::Duration};
use windows_reactor::*;
use windows_webview::*;

#[derive(Default)]
struct Browser {
    pending: BTreeMap<u64, (Deferral, WebResourceRequestedArgs)>,
    registrations: Vec<EventRegistration>,
    next_request: u64,
}

enum Message {
    Ready(WebView),
    Request(WebResourceRequestedArgs, Deferral),
    Response(u64, WebResourceResponse),
}

impl Component for Browser {
    type Input = ();
    type Message = Message;

    fn create(_input: &(), _context: &ComponentContext<Self>) -> Self {
        Self::default()
    }

    fn update(&mut self, message: Message, context: &ComponentContext<Self>) {
        match message {
            Message::Ready(webview) => {
                let sender = context.sender();
                webview
                    .add_web_resource_requested_filter("https://app.example/*")
                    .unwrap();
                self.registrations.push(
                    webview
                        .on_web_resource_requested_with_args(move |args| {
                            let uri = args.request().unwrap().uri().unwrap();
                            if uri == "https://app.example/report" {
                                let deferral = args.defer().unwrap();
                                _ = sender.send(Message::Request(args, deferral));
                            } else {
                                let response = if uri == "https://app.example/" {
                                    WebResourceResponse::new(include_str!("index.html"))
                                        .content_type("text/html")
                                } else {
                                    WebResourceResponse::new(Vec::new()).status(404, "Not Found")
                                };
                                args.set_response(response).unwrap();
                            }
                        })
                        .unwrap(),
                );
                self.registrations.push(
                    webview
                        .on_web_message_received(|args| {
                            println!("page message: {:?}", args.try_web_message_as_string());
                        })
                        .unwrap(),
                );
                webview.navigate("https://app.example/").unwrap();
            }
            Message::Request(args, deferral) => {
                let id = self.next_request;
                self.next_request += 1;
                self.pending.insert(id, (deferral, args));
                let completion = context.completion();
                println!("Generating report {id} on a worker...");
                thread::spawn(move || {
                    // Stand in for slow I/O without blocking the UI thread.
                    thread::sleep(Duration::from_secs(2));
                    let response = WebResourceResponse::new(format!(
                        "Report {id}: generated on a Rust worker."
                    ))
                    .content_type("text/plain")
                    .header("Cache-Control", "no-store");
                    // Only response data crosses threads. Reactor discards delivery after teardown.
                    _ = completion.complete_with(move || Message::Response(id, response));
                });
            }
            Message::Response(id, response) => {
                let (deferral, args) = self.pending.remove(&id).unwrap();
                args.set_response(response).unwrap();
                deferral.complete().unwrap();
            }
        }
    }

    fn view(&self, _input: &(), context: &mut ViewContext<Self>) -> View {
        context.window_title("WebView2 deferred responses");
        context.window_visuals(WindowVisuals::new().client_size(760.0, 480.0));
        webview(context.callback(Message::Ready))
    }
}

fn main() -> Result<()> {
    App::run_component::<Browser>(())
}
