# Windows Pulse

Pulse is a process and performance monitor built with
[windows-ui](https://github.com/microsoft/windows-rs/tree/master/crates/libs/ui). Search processes
by name or PID, follow a process through its parent tree, or inspect CPU, memory, disk, network
and GPU activity over the last 30 seconds.

- 📁 [Source](https://github.com/microsoft/windows-rs/tree/master/crates/libs/pulse)

## Run the preview

From the root of a windows-rs checkout on Windows:

```powershell
cargo install --path .\crates\libs\pulse
windows-pulse
```

Search by name or PID in the title bar on either page. Typing in the field or pressing Ctrl+F
opens Processes. Press Enter to select the first match or Escape to clear the search.

Double-click a process or press Enter on its row to open Properties. Open several to compare
CPU, working set and I/O side by side. The graphs start when you open the window. Pause applies
to all windows. If a process exits, its window keeps the last readings. Press Escape to close it.
You can select and copy the image path and command line when Windows allows access to them.

In live mode, right-click a process and choose End process, press Delete on a selected row,
or choose End process in Properties. Check the name and PID before confirming. This forcibly
ends that process, not its children. Unsaved work will be lost.

When you close Pulse, it remembers the selected tab (Processes or Performance), window position,
size and maximized state, process arrangement, sort order, column widths and Smooth graphs setting.
Demo mode uses the defaults and leaves your settings alone.

In live mode, drag the crosshair beside the search field to another window. Release over the
highlighted window to open Processes and select its process, or press Escape to cancel. Pulse
opens collapsed rows and clears the search only if it hides the process.

On Performance, select a resource and move the pointer over its graph to inspect a past reading.
On supported hybrid CPUs, the Processor page groups graphs by core class. Each group shows the
average utilization of its logical processors. Hover over a logical processor to see which
physical core it belongs to. Tab between groups and use the arrow keys, Home or End to move
within a group. Try `--demo` to see both groups on any machine.

## Try a repeatable workload

```powershell
windows-pulse --demo --frames 120
```

`--demo` generates changing process loads, arrivals, exits and resource graphs without querying
live processes. `--frames` limits the number of samples in either mode and leaves the window open.
