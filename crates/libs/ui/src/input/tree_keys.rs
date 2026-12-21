//! The keys of a tree list. Nothing here uses crate internals, so the file also compiles outside
//! the crate (`tests/controls.rs`), as an application's key handler would.

use crate::{Callback, KeyPress, Routed, VirtualKey};

/// The keys of a [`List::tree`] with focus. Right expands the selected row, or selects its first
/// child if it is expanded. Left collapses it, or selects its parent: the nearest row before it
/// with a smaller depth. Both are used even when they change nothing, so they never scroll the
/// list horizontally. Ctrl+Left and Ctrl+Right are left to scroll it, as in a Win32 tree view.
pub(crate) fn tree_keys(
    press: &mut Routed<KeyPress>,
    on_expand: Option<&Callback<(usize, bool)>>,
) -> bool {
    let KeyPress { key, ctrl, alt, .. } = *press.event();
    if ctrl || alt {
        return false;
    }
    let right = match key {
        VirtualKey::Right => true,
        VirtualKey::Left => false,
        _ => return false,
    };
    if !press.has_focus() {
        return false;
    }
    let Some(index) = press.selected_row() else {
        return true;
    };
    let Some(item) = press.tree_item(index) else {
        return true;
    };
    match (right, item.expanded) {
        (true, Some(false)) | (false, Some(true)) => {
            if let Some(on_expand) = on_expand {
                press.call(on_expand, (index, right));
            }
        }
        (true, Some(true)) => {
            if press
                .tree_item(index + 1)
                .is_some_and(|child| child.depth > item.depth)
            {
                press.select_row(index + 1);
            }
        }
        (false, _) if item.depth > 0 => {
            if let Some(parent) = (0..index).rev().find(|&row| {
                press
                    .tree_item(row)
                    .is_some_and(|row| row.depth < item.depth)
            }) {
                press.select_row(parent);
            }
        }
        _ => {}
    }
    true
}
