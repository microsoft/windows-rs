# Testing windows-ui

Before running live tests, unlock the desktop, quit Microsoft Teams and leave the mouse and
keyboard alone. The clipboard test restores text only. Other formats are lost.

| What to check | Command |
| --- | --- |
| Internal state | `cargo test -p windows-ui --lib` |
| Component behavior offscreen | `cargo test -p windows-ui --features testing --test behavior` |
| Native windows and input | `cargo test -p test-ui` |

## Live tests

Each test starts a fixture and drives it from the test process.

| Module | What it checks |
| --- | --- |
| `access` | UI Automation patterns, properties, events and hit testing |
| `posted` | Mouse, wheel, keyboard, context menu and DPI messages |
| `system` | `SendInput`, capture, shortcuts, clipboard, first click and list reorder |
| `lifecycle` | Close, placement, session end, tasks, file dialogs, modal loops and panics |
| `title_bar` | System buttons, borders, maximization and painting behind the caption |

Posted messages do not move the system pointer or need the foreground, so those cases run with the
window in the background. `system` cases refuse to inject unless the fixture has the foreground,
owns the window under the target point, and no button or modifier is held; touching the keyboard or
mouse during a run fails them with that message rather than sending input elsewhere. The drag case
moves the pointer outside the window only while the fixture holds the capture, and releases the
button if a step fails.

The caret case samples five screen pixels in the empty name field to observe blinking. The
hit-test case asks UI Automation for the element at a screen point, so another window covering the
fixture fails it. On a locked desktop, pattern calls such as Toggle or Invoke wait about 2 s each
while UI Automation tries to focus the hosting window, and hit tests reach the lock screen.

Teams opens windows that disappear while UI Automation is connecting. The 60 s connection
timeout can stall whichever test is running. The fixture warns if Teams is running.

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
- Wait for a UIA event, a submitted-frame marker or an observable condition with a bounded
  timeout. Do not sleep before acting, retry the action or move the pointer to wake the window.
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

```powershell
cargo llvm-cov --no-report -p windows-ui
cargo llvm-cov --no-report -p test-ui
cargo llvm-cov report -p windows-ui -p test-ui --summary-only
```

Reference coverage with live tests: about 91% of lines, 95% of handwritten code and 85% of
`backend/windows/host.rs`. Gaps include IME composition, theme, setting and system color changes,
high contrast, activation, file dialog ownership and queuing, placement saved at another DPI,
destruction by other code and device loss.

Unresolved: in one full run of `access::bounds_are_on_screen_and_points_find_elements`,
`ElementFromPoint` missed the check box at its center. The covering window was not identified.
If it recurs, record the element and window reported by the assertion.
