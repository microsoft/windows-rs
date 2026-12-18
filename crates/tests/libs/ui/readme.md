Live tests for `windows-ui`. Each test starts the `test-ui` fixture and drives it through UI
Automation from the test process, as a screen reader would.

```sh
cargo test -p test-ui
```

The tests are grouped by what they drive:

| Module | Drives the fixture with | Needs |
| --- | --- | --- |
| `access` | UI Automation patterns, properties, and events | An unlocked desktop |
| `posted` | Mouse, wheel, keyboard (including Alt and F10), context menu, and DPI messages posted to its window | An unlocked desktop |
| `system` | `SendInput`: the pointer, a drag that leaves the window, Ctrl and Shift shortcuts, the clipboard, and a click as the window appears | The foreground and hands off the keyboard and mouse |
| `lifecycle` | Window close, saved placement, session end, background work, file dialogs, and nested modal loops | An unlocked desktop |

Posted messages do not move the system pointer or need the foreground, so those cases run with the
window in the background. `system` cases refuse to inject unless the fixture has the foreground,
owns the window under the target point, and no button or modifier is held; touching the keyboard or
mouse during a run fails them with that message rather than sending input elsewhere. The drag case
moves the pointer outside the window only while the fixture holds the capture, and releases the
button if a step fails. The clipboard case saves the clipboard's text and restores it afterwards;
other formats copied with the text are not restored, and it refuses to run while the clipboard holds
content without text. The tests capture no pixels. The hit-test case asks UI Automation for the
element at a screen point, so another window covering the fixture fails it. On a locked desktop,
pattern calls such as Toggle or Invoke wait about 2 s each while UI Automation tries to focus the
hosting window, and hit tests reach the lock screen.

Quit Microsoft Teams before running the tests. It shows windows that it destroys within
milliseconds, and UI Automation's event thread, which connects to each window as it is shown,
then blocks the client for its 60 s connection timeout; the test waiting at that moment fails.
Each fixture prints a warning, shown with a failing test's output, while Teams is running.

CI runs the tests on the x64 and i686 hosted runners. The Arm64 runner is excluded in `test.yml`
because its first sign-in window covers the desktop and holds the foreground
(actions/runner-images#14069).

The test process is per-monitor DPI aware, as screen readers are, so the coordinates it passes
and receives are physical pixels.

The nested modal loop tests start `test-ui-modal`, which shows a message box or runs a nested
application from application code. The test sends input to the fixture's windows while the box is
open, closes it, and checks that the input then applies.

Behavior that does not need a window belongs in the headless tests in `crates/libs/ui/src/tests`.
