#![doc = include_str!("../readme.md")]

#[expect(
    non_snake_case,
    non_upper_case_globals,
    non_camel_case_types,
    clippy::upper_case_acronyms,
    clippy::too_many_arguments
)]
mod bindings;
mod bitmap;
mod color;
#[cfg(feature = "composition")]
mod composition;
mod device;
mod device_lost;
mod effect;
mod geometry;
mod image_data;
#[cfg(feature = "reactor")]
mod reactor;
#[cfg(feature = "reactor")]
#[expect(non_snake_case, clippy::upper_case_acronyms)]
mod reactor_bindings;
mod render_target;
mod session;
mod swap_chain;
mod types;

use bindings::*;
pub use device_lost::{check_device_lost, device_lost_error, is_device_lost};
use std::cell::Cell;
use std::os::windows::ffi::OsStrExt;
use windows_core::*;
use windows_text::{TextFormat, TextLayout};

pub use bitmap::Bitmap;
pub use color::ColorF;
#[cfg(feature = "composition")]
pub use composition::CanvasCompositionExt;
pub use device::GpuDevice;
pub use effect::{Effect, RectShadow};
pub use geometry::*;
pub use image_data::ImageData;
#[cfg(feature = "reactor")]
pub use reactor::*;
pub use render_target::RenderTarget;
pub use session::DrawingSession;
pub use swap_chain::SwapChain;
pub use types::*;

pub use windows_core::Result;
pub use windows_numerics::{Matrix3x2, Rect, Vector2};
