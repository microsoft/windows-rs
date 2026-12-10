macro_rules! status_handler {
    ($name:ident / $impl:ident, $handler:ident / $handler_trait:ident) => {
        implement_decl_sta! {
            impl $name as pub(crate) $impl: [$handler]
        }
        pub(crate) struct $name(Cell<Option<Box<dyn FnOnce(Result<()>)>>>);

        unsafe impl Send for $name {}
        unsafe impl Sync for $name {}

        impl $name {
            pub(crate) fn create<F: FnOnce(Result<()>) + 'static>(handler: F) -> $handler {
                Self(Cell::new(Some(Box::new(handler)))).into()
            }
        }

        impl $handler_trait for $impl {
            fn Invoke(&self, errorcode: HRESULT) -> HRESULT {
                if let Some(handler) = self.0.take() {
                    handler(errorcode.ok());
                }
                HRESULT(0)
            }
        }
    };
}

/// Defines adapters from WebView2 completion COM interfaces that report a value with their status.
/// `$convert` reads the borrowed `$value` and produces a `Result<$output>`.
macro_rules! result_handler {
    ($name:ident / $impl:ident, $handler:ident / $handler_trait:ident, $value:ident: $param:ty => $output:ty, $convert:expr) => {
        implement_decl_sta! {
            impl $name as pub(crate) $impl: [$handler]
        }
        pub(crate) struct $name(Cell<Option<Box<dyn FnOnce(Result<$output>)>>>);

        unsafe impl Send for $name {}
        unsafe impl Sync for $name {}

        impl $name {
            pub(crate) fn create<F: FnOnce(Result<$output>) + 'static>(handler: F) -> $handler {
                Self(Cell::new(Some(Box::new(handler)))).into()
            }
        }

        impl $handler_trait for $impl {
            fn Invoke(&self, errorcode: HRESULT, $value: $param) -> HRESULT {
                if let Some(handler) = self.0.take() {
                    handler(errorcode.ok().and_then(|()| $convert));
                }
                HRESULT(0)
            }
        }
    };
}

/// Defines adapters from WebView2 event COM interfaces to Rust closures.
macro_rules! event_handler {
    ($name:ident / $impl:ident, $handler:ident / $handler_trait:ident, $sender:ident, $args:ident => $wrapper:ident) => {
        implement_decl_sta! {
            impl $name as pub(crate) $impl: [$handler]
        }
        pub(crate) struct $name(RefCell<Box<dyn FnMut($wrapper)>>);

        unsafe impl Send for $name {}
        unsafe impl Sync for $name {}

        impl $name {
            pub(crate) fn create<F: FnMut($wrapper) + 'static>(handler: F) -> $handler {
                Self(RefCell::new(Box::new(handler))).into()
            }
        }

        impl $handler_trait for $impl {
            fn Invoke(&self, _sender: Ref<$sender>, args: Ref<$args>) -> HRESULT {
                args.ok().map(|args| {
                    let args = $wrapper(args.clone());
                    (*self.0.borrow_mut())(args);
                }).into()
            }
        }
    };
    ($name:ident / $impl:ident, $handler:ident / $handler_trait:ident, sender $sender:ident => $wrapper:ident) => {
        implement_decl_sta! {
            impl $name as pub(crate) $impl: [$handler]
        }
        pub(crate) struct $name(RefCell<Box<dyn FnMut($wrapper)>>);

        unsafe impl Send for $name {}
        unsafe impl Sync for $name {}

        impl $name {
            pub(crate) fn create<F: FnMut($wrapper) + 'static>(handler: F) -> $handler {
                Self(RefCell::new(Box::new(handler))).into()
            }
        }

        impl $handler_trait for $impl {
            fn Invoke(&self, sender: Ref<$sender>, _args: Ref<IUnknown>) -> HRESULT {
                sender.ok().map(|sender| {
                    let value = $wrapper(sender.clone());
                    (*self.0.borrow_mut())(value);
                }).into()
            }
        }
    };
}
