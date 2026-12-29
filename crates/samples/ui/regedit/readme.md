# Registry Editor sample

Browse the five local registry hives and edit existing values under `HKEY_CURRENT_USER` with
[windows-ui](https://github.com/microsoft/windows-rs/tree/master/crates/libs/ui).

From the root of a windows-rs checkout on Windows:

```powershell
cargo run --release -p sample_ui_regedit
```

Press Ctrl+L, type `HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion` and press Enter. You
can also paste a path copied from Registry Editor, including the `Computer\` prefix. Back and
Forward revisit keys. Up selects the parent.

Press Ctrl+F and type `ProductName`. Enter or Down moves to the matching value. Escape in the
filter clears it. Select a column header to sort by name, type or displayed data. F5 reads the
key again and reselects the value by name if it still exists.

The table shows a short preview. Select a value to read long strings, see each entry of a
multi-string on its own line or browse binary data by offset in hex and ASCII.

## Watch a key

Select a subkey and check Watch. The table updates as programs write to that key. Choose Changes
to compare with the values on screen when you checked Watch. Added, changed and removed values
show their before and after data. If two previews look identical, the table shows the first
different byte. Ctrl+F filters either table.

Watch shows net changes, not a history of writes. A value restored to its original type and
data disappears from Changes. Watch covers this key's values, not its subkeys. Uncheck Watch,
press F5 or leave the key to stop watching and discard the comparison.

## Edit a value

`(Default)` denotes the unnamed value. A value literally named `(Default)` appears in quotes.

Press Enter on a value or choose Modify from its context menu. The editor accepts decimal
DWORD and QWORD values and single-line strings up to 1023 UTF-16 units. Expandable strings
keep their environment variables. Other data and the hive roots are read-only.

Save, Undo and Redo write to the registry. Escape discards a draft. If the stored value differs
from the one you opened, the write fails. Refresh to see the new data. The last edit can be
undone or redone from that value's preview until you refresh, change keys or Watch detects a
change to that value. While you edit, Watch waits for the dialog to close before updating
the tables.
