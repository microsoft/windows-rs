use super::*;

/// A request to navigate with a custom HTTP method, headers, or body, passed to
/// [`WebView::navigate_with_request`]. Defaults to a `GET` with no extra headers
/// or body.
#[derive(Clone, Debug)]
pub struct NavigationRequest {
    uri: String,
    method: String,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl NavigationRequest {
    /// Creates a `GET` request for `uri`.
    pub fn new(uri: &str) -> Self {
        Self {
            uri: uri.to_string(),
            method: "GET".to_string(),
            headers: Vec::new(),
            body: Vec::new(),
        }
    }

    /// Sets the HTTP method, for example `POST`.
    pub fn method(mut self, method: &str) -> Self {
        self.method = method.to_string();
        self
    }

    /// Adds a request header, such as an `Authorization` token.
    pub fn header(mut self, name: &str, value: &str) -> Self {
        self.headers.push((name.to_string(), value.to_string()));
        self
    }

    /// Sets the request body bytes.
    pub fn body(mut self, body: impl Into<Vec<u8>>) -> Self {
        self.body = body.into();
        self
    }
}

impl WebView {
    /// Wraps an existing `ICoreWebView2`. Used by the optional `reactor` feature
    /// to build a `WebView` from the WinUI XAML `WebView2` control's bridged COM
    /// core.
    #[cfg(feature = "reactor")]
    pub(crate) fn from_core(core: ICoreWebView2) -> Self {
        Self(core)
    }

    /// Navigates the browser using a [`NavigationRequest`], allowing a custom
    /// HTTP method, request headers, or body - for example a `POST` or an
    /// `Authorization` header that a plain [`navigate`](Self::navigate) cannot
    /// supply.
    pub fn navigate_with_request(&self, request: &NavigationRequest) -> Result<()> {
        let source: ICoreWebView2_2 = self.0.cast()?;
        let environment: ICoreWebView2Environment2 = unsafe { source.Environment()? }.cast()?;

        let uri = HSTRING::from(&request.uri);
        let method = HSTRING::from(&request.method);
        let mut headers = String::new();
        for (name, value) in &request.headers {
            headers.push_str(name);
            headers.push_str(": ");
            headers.push_str(value);
            headers.push_str("\r\n");
        }
        let headers = HSTRING::from(&headers);
        let stream = if request.body.is_empty() {
            None
        } else {
            unsafe { SHCreateMemStream(request.body.as_ptr(), request.body.len() as u32) }
        };

        unsafe {
            let request =
                environment.CreateWebResourceRequest(&uri, &method, stream.as_ref(), &headers)?;
            source.NavigateWithWebResourceRequest(&request).ok()
        }
    }

    /// Subscribes to a Chrome DevTools Protocol event by name.
    ///
    /// Most CDP events require enabling their domain before they fire.
    pub fn on_dev_tools_protocol_event<F>(
        &self,
        event_name: &str,
        handler: F,
    ) -> Result<EventRegistration>
    where
        F: FnMut(DevToolsProtocolEventReceivedArgs) + 'static,
    {
        let event_name = HSTRING::from(event_name);
        let receiver = unsafe { self.0.GetDevToolsProtocolEventReceiver(&event_name)? };
        let handler = handler::DevToolsProtocolEventReceived::create(handler);
        let mut token = Default::default();
        unsafe {
            receiver
                .add_DevToolsProtocolEventReceived(&handler, &mut token)
                .ok()?;
        };
        Ok(EventRegistration::new(move || {
            let _ = unsafe { receiver.remove_DevToolsProtocolEventReceived(token) };
        }))
    }

    /// Registers JavaScript to run before any other script in each new document.
    ///
    /// `handler` receives the registration identifier later on the UI thread.
    pub fn add_script_to_execute_on_document_created<F: FnOnce(Result<ScriptId>) + 'static>(
        &self,
        javascript: &str,
        handler: F,
    ) -> Result<()> {
        let javascript = HSTRING::from(javascript);
        let handler =
            handler::AddScriptCompleted::create(move |result| handler(result.map(ScriptId)));
        unsafe {
            self.0
                .AddScriptToExecuteOnDocumentCreated(&javascript, &handler)
        }
        .ok()
    }

    /// Removes a script previously registered on document creation.
    pub fn remove_script_to_execute_on_document_created(&self, id: &ScriptId) -> Result<()> {
        let id = HSTRING::from(&id.0);
        unsafe { self.0.RemoveScriptToExecuteOnDocumentCreated(&id) }.ok()
    }

    /// Intercepts requests whose URI matches `uri_filter` from every resource context and, when
    /// the runtime supports it, every request source, including iframes and workers. `*` matches
    /// any sequence of characters. Matching requests raise
    /// [`on_web_resource_requested`](Self::on_web_resource_requested) subscriptions.
    pub fn add_web_resource_requested_filter(&self, uri_filter: &str) -> Result<()> {
        unsafe { protocol::add_requested_filter(&self.0, &HSTRING::from(uri_filter)) }
    }

    /// Removes a filter added with
    /// [`add_web_resource_requested_filter`](Self::add_web_resource_requested_filter).
    pub fn remove_web_resource_requested_filter(&self, uri_filter: &str) -> Result<()> {
        unsafe { protocol::remove_requested_filter(&self.0, &HSTRING::from(uri_filter)) }
    }

    /// Subscribes to requests matching any filter added with
    /// [`add_web_resource_requested_filter`](Self::add_web_resource_requested_filter) and
    /// optionally fulfills them from memory. Every subscription receives every matching request;
    /// inspect the request URI to decide whether to respond.
    ///
    /// For responses produced after the callback returns, use
    /// [`on_web_resource_requested_with_args`](Self::on_web_resource_requested_with_args).
    pub fn on_web_resource_requested<F>(&self, mut handler: F) -> Result<EventRegistration>
    where
        F: FnMut(WebResourceRequest) -> Option<WebResourceResponse> + 'static,
    {
        self.subscribe_web_resource_requested(move |args| {
            if let Some(response) = handler(args.request()?) {
                args.set_response(response)?;
            }
            Ok(())
        })
    }

    /// Subscribes to filtered resource requests with access to the event args. Like
    /// [`on_web_resource_requested`](Self::on_web_resource_requested), every subscription receives
    /// every request matching any filter.
    ///
    /// Set a response with [`WebResourceRequestedArgs::set_response`], or leave the request to
    /// WebView2. To respond later, call [`WebResourceRequestedArgs::defer`] during the callback
    /// and retain the args and deferral on the owning UI STA. The application owns dispatch back
    /// to that thread and cleanup of pending requests during shutdown. Keep the registration and
    /// its filters until pending responses are complete.
    pub fn on_web_resource_requested_with_args<F>(
        &self,
        mut handler: F,
    ) -> Result<EventRegistration>
    where
        F: FnMut(WebResourceRequestedArgs) + 'static,
    {
        self.subscribe_web_resource_requested(move |args| {
            handler(args);
            Ok(())
        })
    }

    fn subscribe_web_resource_requested<F>(&self, handler: F) -> Result<EventRegistration>
    where
        F: FnMut(WebResourceRequestedArgs) -> Result<()> + 'static,
    {
        let environment = unsafe { self.0.cast::<ICoreWebView2_2>()?.Environment()? };
        let handler = protocol::WebResourceRequested::create(environment, handler);
        let mut token = Default::default();
        unsafe { self.0.add_WebResourceRequested(&handler, &mut token) }.ok()?;
        let source = self.0.clone();
        Ok(EventRegistration::new(move || {
            let _ = unsafe { source.remove_WebResourceRequested(token) };
        }))
    }
}
