#![doc = include_str!("../readme.md")]

#[cfg_attr(not(feature = "reactor"), expect(dead_code))]
#[expect(non_snake_case, non_camel_case_types, clippy::upper_case_acronyms)]
mod bindings;
mod controller;
mod cookie;
mod deferral;
mod environment;
mod generated;
mod handler;
mod host;
mod options;
#[cfg(test)]
mod projection_tests;
mod protocol;
#[cfg(feature = "reactor")]
mod reactor;
mod registration;
mod script;
mod string;
mod webview;
#[cfg(feature = "system")]
mod window;

use bindings::*;
use windows_core::*;

pub use controller::{Color, ControllerOptions};
pub use cookie::{Cookie, SameSite};
pub use deferral::Deferral;
pub use generated::*;
pub use host::{WebViewHost, WebViewHostBuilder};
pub use options::{EnvironmentOptions, ScrollBarStyle};
pub use protocol::{WebResourceRequestedArgs, WebResourceResponse};
#[cfg(feature = "reactor")]
pub use reactor::{webview, webview_result};
pub use registration::EventRegistration;
pub use script::ScriptId;
pub use webview::NavigationRequest;
#[cfg(feature = "system")]
pub use window::{WebViewWindow, WebViewWindowBuilder};
pub use windows_core::Result;
