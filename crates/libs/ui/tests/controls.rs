//! Compiles the stock controls outside the crate, so they can use only what applications can.

#![allow(dead_code, unused_imports)]

use windows_ui::*;

#[path = "../src/controls/mod.rs"]
mod controls;
