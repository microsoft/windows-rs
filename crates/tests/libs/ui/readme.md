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
| `system` | `SendInput`: the pointer, a drag that leaves the window, Ctrl and Shift shortcuts, the clipboard, a click as the window appears, and a list reorder after a click | The foreground and hands off the keyboard and mouse |
| `lifecycle` | Window close, saved placement, session end, background work, file dialogs, nested and system modal loops, and panics aborting from startup, tasks, and input | An unlocked desktop |

Posted messages do not move the system pointer or need the foreground, so those cases run with the
window in the background. `system` cases refuse to inject unless the fixture has the foreground,
owns the window under the target point, and no button or modifier is held; touching the keyboard or
mouse during a run fails them with that message rather than sending input elsewhere. The drag case
moves the pointer outside the window only while the fixture holds the capture, and releases the
button if a step fails. The clipboard case saves the clipboard's text and restores it afterwards;
other formats, including content without text, are cleared. The caret case samples five screen
pixels in the empty name field to observe the system blink cycle when blinking is enabled. The
hit-test case asks UI Automation for the element at a screen point, so another window covering the
fixture fails it. On a locked desktop, pattern calls such as Toggle or Invoke wait about 2 s each
while UI Automation tries to focus the hosting window, and hit tests reach the lock screen.

Quit Microsoft Teams before running the tests. It shows windows that it destroys within
milliseconds, and UI Automation's event thread, which connects to each window as it is shown,
then blocks the client for its 60 s connection timeout; the test waiting at that moment fails.
Each fixture prints a warning, shown with a failing test's output, while Teams is running.

`ui.yml` runs `test-ui` in separate x64 and i686 jobs, outside the workspace test run. It checks
the UI feature combinations and runs `cargo test -p windows-ui --features testing --test behavior`.
The Arm64 runner is excluded because its first sign-in window holds the foreground
(actions/runner-images#14069).

If a clipboard shortcut times out, compare the field's focus and value with the events received.
The clipboard sequence number detects a change of contents, not another process opening the
clipboard for reading. A reader can block a paste without changing the sequence number.

The headless dialog test checks the exact cursor requested under a stationary pointer. The live
test checks the window under the pointer and the desktop cursor. During process startup Windows
can display `IDC_APPSTARTING` for `IDC_ARROW` even though `GetCursor` on the window thread still
returns `IDC_ARROW`. Only the arrow has this alternative.

The test process is per-monitor DPI aware, as screen readers are, so the coordinates it passes
and receives are physical pixels.

The nested modal loop tests start `test-ui-modal`, which shows a message box or runs a nested
application from application code. The test sends input to the fixture's windows while the box is
open, closes it, and checks that the input then applies.

## Japanese IME

Run `cargo run -p test-ui --bin test-ui -- --ime`. The first field moves focus to the second
on its first change. With Microsoft Japanese IME in Hiragana mode, type `KYOUHATENKI`, Space,
Ctrl+Down. Check that conversion produced `今日は天気` and that only `今日は` was committed.
Press Enter. As in Win32 `EDIT`, the second field must stay empty. Repeat from a fresh window
but type `KA` before Enter. The second field must contain `か`, not `天気か`. Repeat with
`KA`, Space, `NA`, Enter. The conversion of `か` can vary, but the next syllable must be `な`,
not `あ`.

The posted test checks native context identity across focus and caret changes and ordinary typing
with the IME disabled. It does not drive a language profile or candidate conversion.

## Writing fixtures

- Behavior belongs in the headless tests in `crates/libs/ui/tests/behavior`, which drive
  `Harness` with virtual time, or in `crates/libs/ui/src/tests` when a case needs internal state.
  Live fixtures check only what the host adds: message translation, foreground, cursor, IME, UIA,
  and readiness.
- Every wait observes an event the fixture raises after the state is committed (UIA events, or a
  submitted-frame marker), with one generous ceiling. No sleeps before acting, no retries, and no
  extra pointer moves to wake the window.
- Readiness is a contract, not a delay: input sent as soon as the window is visible must be
  handled, because hit tests use submitted geometry and the frame loop creates, shows, and draws a
  window in one `render` call before it reads input. The `system` case clicks the moment
  `EnumWindows` finds the window visible, before any UIA client asks. Removing the pre-show frame
  does not fail it (that frame keeps DWM from showing an unpainted surface); drawing after input
  is read would. The `access` case connects at first visibility and invokes once without first
  subscribing to events. `Invoke` posts a request. Check the resulting count in the published
  snapshot, not the return code or an immediate read.
- Prefer posting window messages to the fixture's window for translation cases; use `SendInput`
  only where the system input path is the claim, and check the target owns the point first.
- A failure names the case and step and prints the fixture's state; a rerun that passes does not
  close it. Run `test-ui` in CI before the branch is proposed.

## Coverage

Measure with `cargo llvm-cov --no-report -p windows-ui`, then `-p test-ui`, then
`cargo llvm-cov report -p windows-ui -p test-ui --summary-only`. With the live cases, about 91% of
lines and 95% of hand-written code are covered, and `backend/windows/host.rs` about 85%. Without
live coverage: IME composition, theme, setting, and system color changes, high contrast,
activation, the file dialog owner choice and queued or ownerless dialogs, a placement saved at
another DPI, destruction by other code, and device loss.

Unresolved: once, in a full run, `access::bounds_are_on_screen_and_points_find_elements` found that
`ElementFromPoint` at the check box's center did not return it, so another window covered the
point; which one was not captured. The assertion reports the element found and its window.
