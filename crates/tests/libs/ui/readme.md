Live tests for `windows-ui`. Each test starts the `test-ui` fixture and drives it through UI
Automation from the test process, as a screen reader would.

```sh
cargo test -p test-ui
```

The tests inject no input and capture no pixels. The hit-test case asks UI Automation for the
element at a screen point, so another window covering the fixture fails it. On a locked desktop,
pattern calls such as Toggle or Invoke wait about 2 s each while UI Automation tries to focus the
hosting window; they take a few milliseconds when unlocked.

The test process is per-monitor DPI aware, as screen readers are, so the coordinates it passes
and receives are physical pixels.

Behavior that does not need a window belongs in the headless tests in `crates/libs/ui/src/tests`.
