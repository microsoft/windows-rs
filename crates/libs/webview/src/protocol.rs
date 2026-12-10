use super::*;
use std::cell::RefCell;

/// Filter context matching every resource type (`COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL`).
pub(crate) const WEB_RESOURCE_CONTEXT_ALL: COREWEBVIEW2_WEB_RESOURCE_CONTEXT = 0;

/// Request sources matching every kind (`COREWEBVIEW2_WEB_RESOURCE_REQUEST_SOURCE_KINDS_ALL`),
/// so a filter also intercepts requests from iframes and workers.
const WEB_RESOURCE_REQUEST_SOURCE_KINDS_ALL: COREWEBVIEW2_WEB_RESOURCE_REQUEST_SOURCE_KINDS = -1;

/// Registers a filter for every request source when the runtime supports it.
pub(crate) unsafe fn add_requested_filter(
    webview: &ICoreWebView2,
    uri: impl Param<PCWSTR>,
) -> Result<()> {
    unsafe {
        match webview.cast::<ICoreWebView2_22>() {
            Ok(webview) => webview
                .AddWebResourceRequestedFilterWithRequestSourceKinds(
                    uri,
                    WEB_RESOURCE_CONTEXT_ALL,
                    WEB_RESOURCE_REQUEST_SOURCE_KINDS_ALL,
                )
                .ok(),
            Err(_) => webview
                .AddWebResourceRequestedFilter(uri, WEB_RESOURCE_CONTEXT_ALL)
                .ok(),
        }
    }
}

/// Removes a filter registered with [`add_requested_filter`].
pub(crate) unsafe fn remove_requested_filter(
    webview: &ICoreWebView2,
    uri: impl Param<PCWSTR>,
) -> Result<()> {
    unsafe {
        match webview.cast::<ICoreWebView2_22>() {
            Ok(webview) => webview
                .RemoveWebResourceRequestedFilterWithRequestSourceKinds(
                    uri,
                    WEB_RESOURCE_CONTEXT_ALL,
                    WEB_RESOURCE_REQUEST_SOURCE_KINDS_ALL,
                )
                .ok(),
            Err(_) => webview
                .RemoveWebResourceRequestedFilter(uri, WEB_RESOURCE_CONTEXT_ALL)
                .ok(),
        }
    }
}

/// Details about an intercepted resource request, delivered to
/// [`WebView::on_web_resource_requested_with_args`].
///
/// To respond after the callback returns, take a [`Deferral`] during the callback and retain these
/// args. Set the response before completing or dropping the deferral. Without a response, WebView2
/// continues its normal request handling.
///
/// Args and deferrals stay on the owning UI STA. Workers may build a [`WebResourceResponse`], but
/// the application must dispatch it back to that STA to set the response and complete the deferral.
/// Keep the event registration and its filters until pending responses are complete. Removing them
/// can interrupt pending requests even if deferral completion succeeds.
/// During shutdown, release pending args and deferrals on the STA before uninitializing COM.
pub struct WebResourceRequestedArgs {
    args: ICoreWebView2WebResourceRequestedEventArgs,
    environment: ICoreWebView2Environment,
}

impl WebResourceRequestedArgs {
    /// Returns the intercepted request.
    pub fn request(&self) -> Result<WebResourceRequest> {
        Ok(WebResourceRequest(unsafe { self.args.Request()? }))
    }

    /// Sets the response from memory. Does not complete an outstanding deferral.
    ///
    /// Native response creation and assignment errors are returned to the caller.
    pub fn set_response(&self, response: WebResourceResponse) -> Result<()> {
        let response = unsafe { response.into_response(&self.environment)? };
        unsafe { self.args.SetResponse(&response) }.ok()
    }

    /// Keeps the request pending after the callback returns. Call this during the callback.
    pub fn defer(&self) -> Result<Deferral> {
        Ok(Deferral::new(unsafe { self.args.GetDeferral()? }))
    }
}

impl WebResourceRequest {
    /// Returns the request body, or an empty vector when the request has none.
    pub fn content(&self) -> Result<Vec<u8>> {
        let mut content = Vec::new();
        let stream = match unsafe { self.0.Content() } {
            Ok(stream) => stream,
            // A null stream with S_OK means the request has no body.
            Err(error) if error.code().is_ok() => return Ok(content),
            Err(error) => return Err(error),
        };
        let mut buffer = [0u8; 4096];
        loop {
            let mut read = 0;
            unsafe {
                stream
                    .Read(
                        buffer.as_mut_ptr().cast(),
                        buffer.len() as u32,
                        Some(&mut read),
                    )
                    .ok()?;
            }
            if read == 0 {
                return Ok(content);
            }
            content.extend_from_slice(&buffer[..read as usize]);
        }
    }

    /// Returns the request headers as `(name, value)` pairs.
    pub fn headers(&self) -> Result<Vec<(String, String)>> {
        let iterator = unsafe { self.0.Headers()?.GetIterator()? };
        let mut headers = Vec::new();

        while unsafe { iterator.HasCurrentHeader()? }.as_bool() {
            let mut name = PWSTR::null();
            let mut value = PWSTR::null();
            unsafe { iterator.GetCurrentHeader(&mut name, &mut value).ok()? };
            headers.push((unsafe { string::take(name) }, unsafe {
                string::take(value)
            }));
            let _ = unsafe { iterator.MoveNext()? };
        }

        Ok(headers)
    }
}

/// A response that fulfills a resource request from memory. Return it from a
/// [`WebView::on_web_resource_requested`] handler or pass it to
/// [`WebResourceRequestedArgs::set_response`]. Defaults to `200 OK` with no headers; add a
/// [`content_type`](Self::content_type) so the page interprets the body correctly.
pub struct WebResourceResponse {
    body: Vec<u8>,
    status_code: i32,
    reason_phrase: String,
    headers: Vec<(String, String)>,
}

impl WebResourceResponse {
    /// Creates a `200 OK` response with the given body bytes.
    pub fn new(body: impl Into<Vec<u8>>) -> Self {
        Self {
            body: body.into(),
            status_code: 200,
            reason_phrase: "OK".to_string(),
            headers: Vec::new(),
        }
    }

    /// Sets the HTTP status code and reason phrase, for example `404` and
    /// `Not Found`.
    pub fn status(mut self, code: u16, reason: &str) -> Self {
        self.status_code = i32::from(code);
        self.reason_phrase = reason.to_string();
        self
    }

    /// Adds a response header.
    pub fn header(mut self, name: &str, value: &str) -> Self {
        self.headers.push((name.to_string(), value.to_string()));
        self
    }

    /// Sets the `Content-Type` header, for example `text/html`.
    pub fn content_type(self, value: &str) -> Self {
        self.header("Content-Type", value)
    }

    unsafe fn into_response(
        self,
        environment: &ICoreWebView2Environment,
    ) -> Result<ICoreWebView2WebResourceResponse> {
        let stream = if self.body.is_empty() {
            None
        } else {
            unsafe { SHCreateMemStream(self.body.as_ptr(), self.body.len() as u32) }
        };

        let mut headers = String::new();
        for (name, value) in &self.headers {
            headers.push_str(name);
            headers.push_str(": ");
            headers.push_str(value);
            headers.push_str("\r\n");
        }

        let reason = HSTRING::from(&self.reason_phrase);
        let headers = HSTRING::from(&headers);

        unsafe {
            environment.CreateWebResourceResponse(
                stream.as_ref(),
                self.status_code,
                &reason,
                &headers,
            )
        }
    }
}

implement_decl_sta! {
    impl WebResourceRequested as pub(crate) WebResourceRequested_Impl:
        [ICoreWebView2WebResourceRequestedEventHandler]
}
/// Adapts a Rust request handler to WebView2's COM event interface.
pub(crate) struct WebResourceRequested {
    handler: RefCell<Box<dyn FnMut(WebResourceRequestedArgs) -> Result<()>>>,
    environment: ICoreWebView2Environment,
}

// Only non-agile interfaces escape; construction, native calls, and final release follow the
// STA ownership contract in handler.rs.
unsafe impl Send for WebResourceRequested {}
unsafe impl Sync for WebResourceRequested {}

impl WebResourceRequested {
    pub(crate) fn create<F>(
        environment: ICoreWebView2Environment,
        handler: F,
    ) -> ICoreWebView2WebResourceRequestedEventHandler
    where
        F: FnMut(WebResourceRequestedArgs) -> Result<()> + 'static,
    {
        Self {
            handler: RefCell::new(Box::new(handler)),
            environment,
        }
        .into()
    }
}

impl ICoreWebView2WebResourceRequestedEventHandler_Impl for WebResourceRequested_Impl {
    fn Invoke(
        &self,
        _sender: Ref<ICoreWebView2>,
        args: Ref<ICoreWebView2WebResourceRequestedEventArgs>,
    ) -> HRESULT {
        args.ok()
            .and_then(|args| {
                (*self.handler.borrow_mut())(WebResourceRequestedArgs {
                    args: args.clone(),
                    environment: self.environment.clone(),
                })
            })
            .into()
    }
}
