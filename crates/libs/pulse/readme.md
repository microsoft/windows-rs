# Windows Pulse

Pulse is a read-only process and performance monitor built with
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
opens Processes. Press Enter to inspect a match and Escape to clear the search or close details.

In live mode, drag the crosshair beside the search field to another window. Release over the
highlighted window to open Processes and select its process, or press Escape to cancel. Pulse
opens collapsed rows and clears the search only if it hides the process.

On Performance, select a resource and move the pointer over its graph to inspect a past reading.
On supported hybrid CPUs, the Processor page groups graphs by core class. Each group shows the
average utilization of its logical processors. Hover over a logical processor to see which
physical core it belongs to. Tab between groups and use the arrow keys, Home or End to move
within a group. Try `--demo` to see both groups on any machine.

## Record and replay

```powershell
windows-pulse --demo
windows-pulse --record processes.jsonl --frames 120
windows-pulse --replay processes.jsonl
```

Recording creates a new file containing process names, IDs and resource usage. Review it before
sharing. Replay reads the recording without opening the recorded processes. At the frame limit
or end of the recording, Pulse stops sampling and leaves the window open.
