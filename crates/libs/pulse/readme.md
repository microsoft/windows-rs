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

Press Ctrl+F to search, Enter to inspect a match and Escape to clear the search or close details.
On Performance, select a resource and move the pointer over its graph to inspect a past reading.

## Record and replay

```powershell
windows-pulse --demo
windows-pulse --record processes.jsonl --frames 120
windows-pulse --replay processes.jsonl
```

Recording creates a new file containing process names, IDs and resource usage. Review it before
sharing. Replay reads the recording without opening the recorded processes. At the frame limit
or end of the recording, Pulse stops sampling and leaves the window open.
