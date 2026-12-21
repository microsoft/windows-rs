//! Stands in for the UI Automation provider when the `accessibility` feature is off. The window
//! answers `WM_GETOBJECT` with the system's default provider and builds no snapshots, since no
//! request is recognized.

use super::*;
use std::sync::Arc;

/// Never posted, since nothing queues requests.
pub(super) const WM_ACCESS: i32 = bindings::WM_APP + 1;

#[derive(Default)]
pub(super) struct Access {}

impl Access {
    pub fn is_request(_: isize) -> bool {
        false
    }

    pub fn connect(
        &mut self,
        _: bindings::HWND,
        _: u32,
        _: impl FnOnce() -> Arc<AccessTree>,
    ) -> Connection {
        Connection
    }

    pub fn publish(&mut self, _: Option<(Arc<AccessTree>, Vec<AccessEvent>)>, _: u32) {}

    pub fn pending(&mut self) -> Pending {
        Pending
    }

    pub fn action(&self) -> Option<(NodeId, Action)> {
        None
    }

    pub fn close(&mut self) -> Closed {
        Closed
    }
}

pub(super) struct Connection;

impl Connection {
    pub fn answer(self, _: bindings::HWND, _: usize, _: isize) -> isize {
        0
    }
}

pub(super) struct Pending;

impl Pending {
    pub fn is_empty(&self) -> bool {
        true
    }

    pub fn raise(self) {}
}

pub(super) struct Closed;

impl Closed {
    pub fn release(self, _: bindings::HWND) {}
}
