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
    ///
    /// Reads from the beginning and restores the stream's position, including after a read error.
    /// Returns an error if the stream cannot seek or read.
    pub fn content(&self) -> Result<Vec<u8>> {
        let mut content = Vec::new();
        let stream = match unsafe { self.0.Content() } {
            Ok(stream) => stream,
            // A null stream with S_OK means the request has no body.
            Err(error) if error.code().is_ok() => return Ok(content),
            Err(error) => return Err(error),
        };
        let mut position = ULARGE_INTEGER::default();
        unsafe {
            stream
                .Seek(
                    LARGE_INTEGER::default(),
                    STREAM_SEEK_CUR as u32,
                    Some(&mut position),
                )
                .ok()?;
        }
        let position = i64::try_from(unsafe { position.QuadPart })
            .map_err(|_| Error::from_hresult(E_INVALIDARG))?;
        let result = (|| {
            unsafe {
                stream
                    .Seek(LARGE_INTEGER::default(), STREAM_SEEK_SET as u32, None)
                    .ok()?;
            }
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
        })();
        unsafe {
            stream
                .Seek(
                    LARGE_INTEGER { QuadPart: position },
                    STREAM_SEEK_SET as u32,
                    None,
                )
                .ok()?;
        }
        result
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

#[cfg(all(test, windows, feature = "system", not(miri)))]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};
    use windows_core::{IUnknown, interface};

    const E_FAIL: HRESULT = HRESULT(0x80004005_u32 as i32);
    const E_NOTIMPL: HRESULT = HRESULT(0x80004001_u32 as i32);
    const S_FALSE: HRESULT = HRESULT(1);

    // These fixtures are queried through the full native interfaces, not just their used methods.
    const _: () = {
        assert!(size_of::<<TestStream as Interface>::Vtable>() == size_of::<IStream_Vtbl>());
        assert!(
            size_of::<<TestRequest as Interface>::Vtable>()
                == size_of::<ICoreWebView2WebResourceRequest_Vtbl>()
        );
    };

    #[interface("0000000c-0000-0000-c000-000000000046")]
    unsafe trait TestStream: IUnknown {
        fn read(&self, pv: *mut core::ffi::c_void, cb: u32, read: *mut u32) -> HRESULT;
        fn write(&self, pv: *const core::ffi::c_void, cb: u32, written: *mut u32) -> HRESULT;
        fn seek(
            &self,
            offset: LARGE_INTEGER,
            origin: u32,
            position: *mut ULARGE_INTEGER,
        ) -> HRESULT;
        fn set_size(&self, size: ULARGE_INTEGER) -> HRESULT;
        fn copy_to(
            &self,
            stream: *mut core::ffi::c_void,
            size: ULARGE_INTEGER,
            read: *mut ULARGE_INTEGER,
            written: *mut ULARGE_INTEGER,
        ) -> HRESULT;
        fn commit(&self, flags: u32) -> HRESULT;
        fn revert(&self) -> HRESULT;
        fn lock_region(&self, offset: ULARGE_INTEGER, size: ULARGE_INTEGER, kind: u32) -> HRESULT;
        fn unlock_region(&self, offset: ULARGE_INTEGER, size: ULARGE_INTEGER, kind: u32)
        -> HRESULT;
        fn stat(&self, value: *mut core::ffi::c_void, flags: u32) -> HRESULT;
        fn clone(&self, stream: *mut *mut core::ffi::c_void) -> HRESULT;
    }

    #[implement(TestStream)]
    struct StreamObject(Arc<Stream>);

    struct Stream {
        body: Vec<u8>,
        position: Mutex<usize>,
        fail_at: Option<usize>,
        seekable: bool,
    }

    impl TestStream_Impl for StreamObject_Impl {
        unsafe fn read(&self, pv: *mut core::ffi::c_void, cb: u32, read: *mut u32) -> HRESULT {
            let mut position = self.0.position.lock().unwrap();
            unsafe { *read = 0 };
            if self.0.fail_at.is_some_and(|offset| *position >= offset) {
                return E_FAIL;
            }
            let count = (self.0.body.len() - *position).min(cb as usize);
            unsafe {
                core::ptr::copy_nonoverlapping(self.0.body[*position..].as_ptr(), pv.cast(), count);
                *read = count as u32;
            }
            *position += count;
            if count == cb as usize {
                HRESULT(0)
            } else {
                S_FALSE
            }
        }

        unsafe fn write(
            &self,
            _pv: *const core::ffi::c_void,
            _cb: u32,
            _written: *mut u32,
        ) -> HRESULT {
            E_NOTIMPL
        }

        unsafe fn seek(
            &self,
            offset: LARGE_INTEGER,
            origin: u32,
            output: *mut ULARGE_INTEGER,
        ) -> HRESULT {
            if !self.0.seekable {
                return E_NOTIMPL;
            }
            let mut position = self.0.position.lock().unwrap();
            let base = match origin {
                0 => 0,
                1 => *position,
                _ => return E_NOTIMPL,
            };
            let next = base as i64 + unsafe { offset.QuadPart };
            if next < 0 || next as usize > self.0.body.len() {
                return E_INVALIDARG;
            }
            *position = next as usize;
            if !output.is_null() {
                unsafe { (*output).QuadPart = *position as u64 };
            }
            HRESULT(0)
        }

        unsafe fn set_size(&self, _size: ULARGE_INTEGER) -> HRESULT {
            E_NOTIMPL
        }

        unsafe fn copy_to(
            &self,
            _stream: *mut core::ffi::c_void,
            _size: ULARGE_INTEGER,
            _read: *mut ULARGE_INTEGER,
            _written: *mut ULARGE_INTEGER,
        ) -> HRESULT {
            E_NOTIMPL
        }

        unsafe fn commit(&self, _flags: u32) -> HRESULT {
            E_NOTIMPL
        }

        unsafe fn revert(&self) -> HRESULT {
            E_NOTIMPL
        }

        unsafe fn lock_region(
            &self,
            _offset: ULARGE_INTEGER,
            _size: ULARGE_INTEGER,
            _kind: u32,
        ) -> HRESULT {
            E_NOTIMPL
        }

        unsafe fn unlock_region(
            &self,
            _offset: ULARGE_INTEGER,
            _size: ULARGE_INTEGER,
            _kind: u32,
        ) -> HRESULT {
            E_NOTIMPL
        }

        unsafe fn stat(&self, _value: *mut core::ffi::c_void, _flags: u32) -> HRESULT {
            E_NOTIMPL
        }

        unsafe fn clone(&self, stream: *mut *mut core::ffi::c_void) -> HRESULT {
            unsafe { *stream = core::ptr::null_mut() };
            E_NOTIMPL
        }
    }

    #[interface("97055cd4-512c-4264-8b5f-e3f446cea6a5")]
    unsafe trait TestRequest: IUnknown {
        fn uri(&self, value: *mut PWSTR) -> HRESULT;
        fn set_uri(&self, value: PCWSTR) -> HRESULT;
        fn method(&self, value: *mut PWSTR) -> HRESULT;
        fn set_method(&self, value: PCWSTR) -> HRESULT;
        fn content(&self, value: *mut *mut core::ffi::c_void) -> HRESULT;
        fn set_content(&self, value: *mut core::ffi::c_void) -> HRESULT;
        fn headers(&self, value: *mut *mut core::ffi::c_void) -> HRESULT;
    }

    enum RequestContent {
        None,
        Stream(Arc<Stream>),
        Error(HRESULT),
    }

    #[implement(TestRequest)]
    struct Request(RequestContent);

    impl TestRequest_Impl for Request_Impl {
        unsafe fn uri(&self, _value: *mut PWSTR) -> HRESULT {
            E_NOTIMPL
        }

        unsafe fn set_uri(&self, _value: PCWSTR) -> HRESULT {
            E_NOTIMPL
        }

        unsafe fn method(&self, _value: *mut PWSTR) -> HRESULT {
            E_NOTIMPL
        }

        unsafe fn set_method(&self, _value: PCWSTR) -> HRESULT {
            E_NOTIMPL
        }

        unsafe fn content(&self, value: *mut *mut core::ffi::c_void) -> HRESULT {
            match &self.0 {
                RequestContent::None => {
                    unsafe { *value = core::ptr::null_mut() };
                    HRESULT(0)
                }
                RequestContent::Stream(state) => unsafe {
                    let stream: TestStream = StreamObject(state.clone()).into();
                    stream.query(&IStream::IID, value)
                },
                RequestContent::Error(error) => {
                    unsafe { *value = core::ptr::null_mut() };
                    *error
                }
            }
        }

        unsafe fn set_content(&self, _value: *mut core::ffi::c_void) -> HRESULT {
            E_NOTIMPL
        }

        unsafe fn headers(&self, value: *mut *mut core::ffi::c_void) -> HRESULT {
            unsafe { *value = core::ptr::null_mut() };
            E_NOTIMPL
        }
    }

    fn request(content: RequestContent) -> WebResourceRequest {
        let request: TestRequest = Request(content).into();
        WebResourceRequest(request.cast().unwrap())
    }

    #[test]
    fn request_content_null_stream_is_empty() {
        assert!(request(RequestContent::None).content().unwrap().is_empty());
    }

    #[test]
    fn request_content_reads_multiple_chunks_and_partial_s_false() {
        let expected: Vec<u8> = (0..8209).map(|i| (i % 251) as u8).collect();
        let stream = Arc::new(Stream {
            body: expected.clone(),
            position: Mutex::new(7),
            fail_at: None,
            seekable: true,
        });
        let request = request(RequestContent::Stream(stream.clone()));
        for _ in 0..2 {
            assert_eq!(request.content().unwrap(), expected);
            assert_eq!(*stream.position.lock().unwrap(), 7);
        }
    }

    #[test]
    fn request_content_propagates_stream_read_failures() {
        let stream = Arc::new(Stream {
            body: vec![0; 8192],
            position: Mutex::new(7),
            fail_at: Some(4096),
            seekable: true,
        });
        let error = request(RequestContent::Stream(stream.clone()))
            .content()
            .unwrap_err();

        assert_eq!(error.code(), E_FAIL);
        assert_eq!(*stream.position.lock().unwrap(), 7);
    }

    #[test]
    fn request_content_rejects_nonseekable_streams_without_reading() {
        let stream = Arc::new(Stream {
            body: vec![1, 2, 3],
            position: Mutex::new(0),
            fail_at: None,
            seekable: false,
        });
        assert_eq!(
            request(RequestContent::Stream(stream.clone()))
                .content()
                .unwrap_err()
                .code(),
            E_NOTIMPL,
        );
        assert_eq!(*stream.position.lock().unwrap(), 0);
    }

    #[test]
    fn request_content_propagates_content_getter_failures() {
        let error = request(RequestContent::Error(E_FAIL))
            .content()
            .unwrap_err();

        assert_eq!(error.code(), E_FAIL);
    }
}
