# Pulse - a Task Manager for windows-ui

Can a dense, live application stay fast using ordinary windows-ui controls?
Use Argus as a reference for information density
and interaction, not as a design to copy or a measure of framework speed.

## Scope

Processes, rich rows, linked charts and Properties windows use public windows-ui APIs.
Keep the stock search field and virtualized table, including its keyboard handling and
accessibility. Draw graphs, not rows. Track work in the [windows-ui plan](../ui/design.md).

```powershell
cargo run --release -p windows-pulse
cargo test -p windows-pulse
cargo clippy -p windows-pulse --all-targets -- -D warnings
```

Use `--demo` for repeatable process churn and graph updates. Compare the same sample sequence,
not wall time. Demo does not measure live collection or metadata lookup. Sampling stops at the
frame limit, leaving the window open. Pause lets an in-flight read finish.
Pulse excludes idle time (PID 0) from the workload list and totals.

## Interaction

Ctrl+F from either page selects the search text. Enter selects the first match, skipping tree
ancestors shown only for context. Escape clears the search in the field or the selection in
the table. New queries start at the top. Explicit sort and arrangement changes reveal the
selection; periodic samples leave the viewport alone. List uses flat rows without tree levels.
Double-click or Enter on a row opens Properties for a process or toggles a group. Filtering
shows matching members without changing group expansion.

In `--demo`, open Properties for `worker-123.exe` and `worker-124.exe`, then open the first
again. Its existing window should come forward. Close it and check that the other window keeps
its history. Reopen the first and close the main window. Both windows should close with Pulse.

Properties follows a process instance, not a reusable PID. Keep history only for open windows
and use the shared sampler. Check read and write transfer counts against `GetProcessIoCounters`,
not disk activity. Query the command line on demand through the handle used to verify creation
time. Demo must not open live processes.

End process targets the instance that opened the prompt, not the current selection. Request
termination rights only on confirmation. Check the creation time and critical status on the
same handle used to end the process. Leave exit detection to the sampler.

For a live check, start a disposable worker and verify its PID in the row, Properties title
and confirmation. Check that Enter cancels, then explicitly confirm and check both the worker's
exit and the "Process exited" status in Properties. Never target a search result by position.

Restore live preferences before the first sample. Read `HKEY_CURRENT_USER\Software\Windows Pulse`
at launch and write preferences on close, not on resize or sampling. Keep column overrides by
name. Missing or invalid settings must not prevent startup, and a failed save must not prevent
exit. Keep demo independent of local preferences.

To check Find window, start a second Pulse with `--demo`. From Performance in the live instance,
drag the title bar crosshair to the second window. Check the frame and PID, then release.
Processes must open with the second instance selected inside the group. Repeat with Escape and
with capture loss. Both must leave Performance open. Close the target under the stationary
pointer before release: the move Windows sends at the same point must not select the window
behind it or change pages.

Metadata is shared by path while processes live. A group gets a title and icon only when all
displayed members resolve to the same path. Inaccessible processes keep their executable name.
After a batch, check for arrivals during the read even if sampling has stopped.

Hovering a chart selects the same age across the page's charts. On Processes, disk shows read
plus write and network shows receive plus send, each scaled to its own 30-second peak. Process
and thread counts cover the full list, not the search results.

Performance keeps the selected resource when changing pages. Select it by click or arrow key.
Processor shows a grid of logical processors, Memory shows current physical memory, and GPU
shows the busiest engine. Disk and Network plot both directions against the same peak, with
write and send dashed. While inspecting a past reading, the time axis also shows the latest
reading.

Processor groups logical processors by Windows efficiency class when CPU sets and PDH both
enumerate the same dense range on node 0 in group 0. Higher classes favor performance. Show the
highest and lowest as performance and efficiency cores and label intermediate classes by number.
Each class averages logical processor busy time, not physical core capacity. A missing thread
reading or changed topology leaves a gap in the class history. Keep the flat grid for uniform
or unknown topology.

Distinguish warmup, unavailable counters and measured zero. Per-process I/O includes non-disk
activity and is not used to estimate disk traffic. Process-only snapshots between system
collections preserve the last system observation and its timestamp.

## Graphs and appearance

Task Manager's CPU plot changed six times in 55 observations over about six seconds in both
dark mode and Desert. Pulse steps per sample by default. Smooth graphs opts into 30 Hz on
Performance. `Draw::request_frame_at` schedules up to 29 intermediate paints. Skip missed slots;
the sample owns the one-second boundary. Other paints can happen sooner. Pause, inspection,
the frame limit and reduced motion stop scrolling.

Keep the last 60 system observations and plot 30 seconds by elapsed time. Connect delayed
readings, but break the line at unavailable values or when an interval exceeds the entire plot.
Inspection uses the nearest observation within 750 ms, not the line between observations.
Only readings inside the plot count toward the peak. A short live pause preserves the next
system reading's deadline.

In Desert, Task Manager uses window text for traces, highlight for the grid and no area shading.
A live Pulse demo in Desert matched:
`#3D3D3D` traces, `#903909` grid and `#FFFAEF` background, with no CPU heat shading on Processes.
The headless test checks the grid and a window matching the normal trace color, then checks
at least 3:1 CPU trace contrast against both the panel and the fill in light and dark modes.

## Evidence

Local Windows release runs at 144 DPI unless stated otherwise. Ask for a quiet machine before
benchmarking and an idle desktop before live input or capture. Alternate order and match size,
focus, theme, visible content, sampling and motion. Report revisions, hardware, medians and
ranges. Separate paused, demo and live work. Neither CPU cycles nor successful submission
measure physical display, compositor or GPU cost.
Replay measurements below describe historical builds with file recording. Use `--demo` for
repeatable rendering comparisons, not as a substitute for measuring live collection.

### Properties

Release at `e0f62e6ab3` with and without Properties, i9-12900K, UHD 770 and T1000, 144 DPI.
Two live Processes/List runs per build in ABBA order, about seven seconds each. With no
Properties open, master vs feature: 50.8-52.3 vs 52.5-53.8 M cycles/s, 11.9-13.9 vs
17.9-18.0 CPU ms/s, 65.2-67.2 vs 64.9-66.1 MiB private commit. The CPU difference did not
repeat in reverse order with five seconds of warmup and 30 seconds per run: master vs feature
52.8-54.2 vs 50.4-51.3 M cycles/s, 16.7-17.3 vs 16.8 CPU ms/s, 65.2-66.6 vs 65.1-65.9 MiB.

One live run with two sleeping workers. Clear the PID search after each activation. GPU time
sums the process's engine running times, not desktop composition or elapsed frame time.

| Open | Private MiB | M cycles/s | CPU ms/s | GPU engine ms/s |
| --- | ---: | ---: | ---: | ---: |
| 0 | 66.9 | 45.8 | 11.9 | 0.15 |
| 1 | 67.7 | 44.4 | 13.9 | 0.29 |
| 2 | 68.7 | 48.5 | 14.0 | 0.30 |
| Both closed | 68.5 | 49.0 | 19.8 | 0.16 |

Pause `--demo`, select List, filter to PID 592 and repeatedly invoke the row through UI
Automation. Find "Paused" in each Properties window, post `WM_CLOSE` and check destruction
and disappearance through UI Automation. Collect the .NET client every 100 cycles. From
cycle 100 to 600, private commit grew from 65.46 to 75.40 MiB with snapshots held until
provider release, vs 63.22 to 66.70 MiB with snapshots discarded at window destruction.
Without querying the secondary window through UI Automation, commit settled at 62.4 MiB
from cycles 125 to 200. Private commit alone does not identify live objects.

### Processes

Live startup on an i9-12900K with NVIDIA T1000 at 144 DPI, 1620x1080 physical client. Eight
alternating release launches per build after one warmup each, with executable names swapped
from the first run. Saved registry settings used the default layout. Medians and ranges:

| Metric | `1d34301d37` | Same base with saved settings |
| --- | --- | --- |
| Visible foreground window, ms | 227 (221-236) | 231 (226-238) |
| Process row text, ms | 261 (259-277) | 273 (260-278) |
| Private commit 350 ms after rows, MiB | 65.1 (63.1-68.3) | 65.0 (63.5-65.9) |

Detect row text by contrast across a 410x290 desktop patch in the name column. The first run
also showed a gap (262 vs 275 ms). Rotating settings in the same build did not reproduce it:
median 269 ms with no key, 268 ms without placement and 263 ms with all settings, six launches
each. The cause is unresolved. This measures warm launches, not cold startup or steady-state
memory.

Live preview comparison on an i9-12900K at 144 DPI, about 310 processes. Pulse `eb2412583c`
and Argus `aa631b7c` with default motion, three alternating release runs. Measure startup at
each app's default size, then match the 1640x1573 physical client of Windows Task Manager
10.0.26737.1006. Idle CPU and private commit use 12 s after a 12 s warmup. Task Manager has
three idle intervals in one launch; no input or startup comparison. Medians and ranges:

| Metric | Pulse | Argus | Windows Task Manager |
| --- | --- | --- | --- |
| Visible window, ms | 205 (201-218) | 459 (458-511) | - |
| Populated rows, ms | 254 (249-255) | 711 (701-713) | - |
| Idle CPU, ms/s | 11.7 (10.4-11.7) | 89.8 (79.4-93.7) | 84.6 (78.1-99.0) |
| Private commit, MiB | 65.5 (64.9-65.9) | 184.3 (183.9-185.1) | 146.0 (144.6-146.5) |
| Search, ms | 17.5 (8.5-40.9) | 29.9 (21.5-866.9) | - |
| Keyboard paging CPU, ms/s | 60 (47-65) | 463 (419-470) | - |

Detect text in a 410x290 desktop patch for startup and 48 edits per app alternating `ex` and
`exq`. Search p95 was 38.0 vs 37.5 ms. Paging is a separate run: select a row and alternate
six Page Down with six Page Up four times at 140 ms per key. Both tables moved, but page
sizes, animations and inspector work differ. Do not compare wheel CPU: injected notches moved
Pulse but did not reliably move Argus. These are application costs, not toolkit ratios.

In the comparisons below, "Baseline" means the windows-ui Task Manager sample, not Windows
Task Manager.

A 36-snapshot live recording with short-lived child processes had 317-329 non-idle processes,
82 arrivals and 84 exits. Release headless replay at 800x520 and 1080x720 checked each sample's
timestamp and count, search focus while typing, a nonzero scroll position across updates,
Enter, selection through CPU sorting and scrolling, tree search and end of stream. No live
metadata was loaded during replay.

Three pairs per mode, 1860x1200 physical client, one-second sampling, 5 s warmup and 20 s
measured. Replay used one 38-snapshot recording of about 300 processes. Medians and ranges:

| Mode | App | CPU ms/s | Private commit MiB |
| --- | --- | --- | --- |
| Replay | Baseline | 6.25 (4.68-7.03) | 58.4 (57.9-58.5) |
| Replay | Pulse | 10.93 (10.15-11.71) | 59.4 (58.6-60.2) |
| Live | Baseline | 7.03 (7.03-15.62) | 61.3 (61.1-62.2) |
| Live | Pulse | 15.62 (13.28-16.40) | 62.7 (62.6-63.6) |

Layout, visible rows, charts and focus differ. Blink-only paints accounted for 45-51% of
Pulse's measured replay frame cycles before caret repair. Separate live reference, same size,
three runs, 15 s warmup and 60 s measured: baseline 12.0 CPU ms/s and 60 MiB, Argus with fluid
charts 81.2 ms/s and 183 MiB. Argus had more collectors and visible content.

**Open counters on the sampling worker.** Three interleaved launches per variant: first present
fell from 436-465 to 180-199 ms, first model rows from 456-484 to 287-312 ms. Search timings
overlapped (72 edits each).

**Show processes before opening counters.** Unbounded live views take a process-only sample,
then immediately collect the first full sample. Demo and frame-limited runs
keep their first frame. Six alternating release pairs at 144 DPI: median launch to populated
rows in desktop capture fell from 424 to 261 ms (367-479 vs 236-500). Five pairs improved.
Foreground time did not improve (209 vs 232 ms). This measures desktop pixels, not physical
display. Creating the hardware device took 149-159 ms in three startup traces. Explicitly
enumerating the default adapter did not shorten device creation.

**Keep one metadata batch.** In three launches it arrived 81-99 ms after the rows. None of the
first nine rows had an icon then. The first row with an icon was built at the second sample.
A slow file can still delay the batch.

**Keep flat rows for semantics, not speed.** WARP at 1080x720 DIPs, 160 wheel events, three
runs: median call 2.08-2.29 ms fixed vs 2.09-2.19 ms with churn every eighth event. Native
demo, 120 notches in 4.81 s before flat rows: 3442 (3025-3520) M cycles sampling vs
3351 (3257-3424) paused.

**Report changes of second, not every move.** Headless, 300 moves at 1000x680: 31 vs 300
view builds on each page, correct age throughout. Live light window, `32b7966521` plus chart
changes, 1080x720 DIPs, demo stopped after one sample. Three pairs of 360 moves over 6 s
across the CPU preview: 723 (717-744) vs 1970 (1877-2000) M process cycles. This measured
mostly empty history beside a populated table.

**Keep square heat cells.** Live Processes, 1860x1200 physical client, 120 wheel notches in
4.92-4.93 s, four alternating pairs on an i9-12900K. Removing the 4 DIP radius from CPU and
working-set fills reduced process M cycles/s in every pair: 508 (493-531) rounded vs 487
(478-507) square. This recovers only part of the increase from 383 to 509 M cycles/s in the
separate three-pair comparison of `208278a04e` and `9ccbe61505` (12 vs 17 complete rows).

Keeping overlapping list rows on scroll reduced the median from 506 to 466 M cycles/s in
four alternating pairs. A three-line scroll builds three rows instead of the whole viewport.
These runs compare row reuse alone; do not add the savings from separate runs.

Release WARP, same size, 31 demo samples and 120 wheel events per run. Four rotated runs per
variant, median ms per event: 3.12 with the dense table, 2.62 with 42 DIP rows, 2.85 without
painting the charts and 2.54 without heat cells. Each variant changes one thing. WARP timings
include software drawing and do not predict the size of the live saving.

### Disk collection

Read `PhysicalDisk(_Total)` bytes per second on the sampling worker. A separate PDH query
isolates disk provider failures from CPU collection. Twelve release reads at one-second
intervals, alternating before and after CPU collection, took a median 139 us (92-220) and
440 k thread cycles (292-696) per read. Opening the query after CPU setup took 16.8 ms in
one run. These are collector costs, not whole-app timings. A five-sample live recording
replayed at 800x420 matched the system observations, including warmup and four rate pairs.

### Network and GPU collection

Pulse sums receive and send rates for active hardware interfaces, not virtual
interfaces, filters or endpoints. A change of interface set or a counter reset starts a new
interval. GPU shows the largest global node running-time delta across DXGI hardware adapters,
divided by elapsed time. Refresh the node list when the DXGI factory becomes stale. Missing or
invalid counters do not count as idle.

Twelve release intervals after warmup, rotating CPU, disk, network and GPU collection. Alternate
the two network reads within each interval. Median and range per call, not application cost:

| Read | Elapsed us | Thread k cycles |
| --- | ---: | ---: |
| All interface statistics | 2977 (1817-5874) | 4927 (2816-9817) |
| Inventory then active hardware statistics | 695 (441-999) | 1388 (988-2380) |
| GPU Engine per-process counters (rejected) | 984 (745-2952) | 3028 (2343-9156) |
| Global GPU nodes (separate run) | 4222 (3345-11286) | 12847 (10562-32962) |

On Intel UHD and NVIDIA T1000, query 26 nodes once per second. A saturated node advanced
about 10 million ticks per second. In two 29-sample runs, we compared readings with Task
Manager's GPU tiles. Sustained Direct3D clears reached 98-100% in both apps. Starting a new
680 ms GPU workload each second exposed work lost when a process exits between PDH reads:
Pulse showed under 1% while Task Manager showed 70-75%. With global node times Pulse showed
71-74% and Task Manager 70-75% during steady churn. Sample boundaries differ at transitions.

### Search latency

Three rotated release runs per mode, 1660x1150 physical outer window, 40 edits each. Alternate
a no-match Unicode character and Backspace at randomized intervals. Measure QPC immediately
before `SendInput` to Desktop Duplication's `LastPresentTime` for the first matching 160x32
pixel patch at the table header. All 360 matched, no accumulated frames on matching updates.
This measures the desktop image, not hardware input, scanout or panel response.

| Mode | Median ms | p95 ms | Max ms |
| --- | ---: | ---: | ---: |
| Live | 17.74 | 20.28 | 26.88 |
| Demo | 17.67 | 20.14 | 35.83 |
| Demo stopped after one frame | 17.61 | 20.47 | 23.34 |

### Animation

Performance replay, NVIDIA T1000 display, 1620x1080 physical pixels, two large charts and
12 visible logical processors of 24. Three rotated rounds, one 55-snapshot recording with
31 preloaded. Process counters for 12 s after 3 s warmup; submissions for 12 s starting
2.5 s after graphics creation. Medians:

| Schedule | Process M cycles/s | CPU ms/s | Submissions | p95 interval |
| --- | ---: | ---: | ---: | ---: |
| Display-paced | 504 | 169 | 720 | 17.2 ms |
| 30 Hz component timer | 240 | 78 | 359 | 35.0 ms |
| 30 Hz paint deadlines | 211 | 64 | 360 | 34.5 ms |

Paint deadlines avoid a task, message and view rebuild per step. Two reversed pairs without
probes confirmed 198-209 vs 449-492 M process cycles/s for display pacing. At 30 Hz the large
traces move about 1.2 physical pixels per step. Separate stepped runs took 5-8 CPU ms/s.

Paired UI-thread measurements from drawing through submission, including deferred `EndDraw`:

- Keep sparklines. Omitting the small charts' fills saved 21-23% at 60 Hz (261-272 vs
  330-353 M cycles/s), not a consistent whole-process CPU saving.
- Reusing paths did not help (275-277 vs 267-273 M cycles/s). Bitmap reuse saved 17-18%
  but needs extra surfaces and filters the image during subpixel scrolling.
- Do not extend damage tracking. One bounding rectangle saved 3-10% on Performance and
  18-21% beside a process table, but cost more on a lone plot.

### Caret and framework checks

Match WinUI's idle timeout: at a 530 ms blink interval and 5000 ms timeout, stop with the caret
visible. Repair only blink frames. A drawing or text run builder overlapping the repair requires
full paint. WARP checks reconstructed pixels at 100%, 125%, 150% and 200%; the live fixture
samples the visible caret. Canvas checks submission and deferred drawing failure.

With timeout, three warm release pairs, demo stopped after two samples, four edits alternating
`wo` and `w`, value checked after 250 ms, three seconds without input per edit. Four pauses
cost 160 (153-181) M process cycles with repair vs 222 (201-238) full. Including edits:
239 (221-251) vs 307 (276-318). Cycles fell in every pair; CPU time was too coarse to quantify.

`ui-compare`, windows-ui only, pinned `c9d6fcb073` vs `ca4965c441` plus adaptive colors.
Same workload sources except `ColumnWidth::Fixed` at unchanged widths. Three runs each, two
more in reverse order except grid. Median CPU ms from launch to workload boundary:

| Workload | Pinned | Local |
| --- | ---: | ---: |
| Dashboard | 1266 (1250-1375) | 1000 (953-1063) |
| Graphs | 984 (969-1047) | 1000 (891-1125) |
| Grid | 1984 (1906-2031) | 2063 (2016-2094) |
| Table | 203 (188-234) | 234 (188-250) |
| Editor | 203 (203-219) | 234 (188-250) |

Only dashboard ranges separated. Order varied and revisions differ by more than Pulse work.
Repeat grid when the pin moves. Investigate negative first-frame timestamps before using them.
