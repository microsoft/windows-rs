# Building an app with windows-ui

Start with the [counter](readme.md#get-started) for setup and a complete app. From the repository
root on Windows, try [Contacts](../../samples/ui/readme.md) and open the API reference:

```powershell
cargo run -p sample_ui_contacts
cargo test -p sample_ui_contacts
cargo doc -p windows-ui --features testing --no-deps --open
```

## Follow an edit

In [Hello](../../samples/ui/hello/src/main.rs), the component owns a name. Its view reads the
name twice: once for the text field and once for the greeting. Typing sends the new string to
`update`, which assigns it to the name. The next view describes both controls. There's no
second call to change the greeting.

For one action, the string itself can be the message. When the app needs to distinguish actions,
use an enum. For example, in a contact list:

```rust
text_field(&self.filter)
    .name("Search contacts")
    .on_change(cx.callback(Message::Filter))
```

`cx.callback` maps the string to `Message::Filter(String)`. For a button that needs no input,
use `cx.message(Message::Add)`. The framework calls `update` for each message, then `view` after
the batch. Keep `view` free of side effects. Start work in `start` or `update`.

In the API reference, look under `Framed` for methods shared by element builders, such as
`name`, `key`, `width` and `on_key`.

## Keep the editor with its record

In [Contacts](../../samples/ui/contacts/src/main.rs), select a contact, search for its name,
then edit the name until the row disappears. Undo the edit. The row returns, still selected.
Three decisions make that work:

1. Store the selected contact's id, not its row number. Keep the visible ids in display order.
   Pass the selected id's position in that order to `List::selected`, or `None` if filtered out.
2. Build rows with `cx.list(count, row_height, ...)`. Look up each id by index and give the row
   `.key(id)`. Only some rows exist at a time. Map `on_select` through the ordered ids, not the
   built rows. If another message can change the order before `update`, capture that order in
   the callback and send the id.
3. Declare the editor outside the list, keyed by the selected id. Filtering leaves the same
   editor in place. Selecting a different contact starts a new undo history, even if both names
   are identical.

A key must be unique among siblings. It doesn't keep a removed element alive. To switch
between documents and keep each editing session, store a `TextSession` with each document and
attach it with `.session(&document.session)`. See [Editor](../../samples/ui/editor/src/editor.rs).

## Decide who owns the work

For a search that runs after typing stops, store an `Option<Task>` next to the query. Each edit
replaces the task. The [Async sample](../../samples/ui/async/src/main.rs) uses this pattern to
count words:

```rust
let delay = cx.timer(PAUSE);
self.pending = Some(cx.spawn(async move {
    delay.await;
    let words = background(move || text.slice(0..text.len()).split_whitespace().count()).await;
    Message::Counted(words)
}));
```

`spawn` polls the future on the UI thread. Putting `background` after the delay avoids starting
work for every keystroke. Dropping the task cancels the future and discards even a result waiting
for delivery. It does **not** stop a background closure that has started.

That distinction matters for a save. A canceled search can discard its answer, but a write may
still reach disk. If saves must finish, keep them with the records they belong to, not with the
currently selected row. Only mark the draft clean if it still matches what was saved.

## Split a view or add a component?

Use a function when the caller owns the state and handles the events. For example, the
[Gallery chip](../../samples/ui/gallery/src/custom/chip.rs) takes a value and a caption and
returns a styled stack. The caller attaches the click handler.

Use a child component when state and messages belong together. If `app.search` is a component
and `Message::Search` wraps its messages, the parent connects it in two places:

| In the parent | Call |
| --- | --- |
| `view` | `cx.view(self, \|app\| &app.search, Message::Search)` |
| `update` for `Message::Search(msg)` | `self.search.update(msg, &cx.child(Message::Search))` |

Only the root starts automatically. If the child implements `start`, call
`self.search.start(&cx.child(Message::Search))` when the parent creates it, for example in
the parent's `start`.

The lookup also finds the child when layout builds a row later. Use `ViewContext::child` directly
if you need to call several methods with the same context. For children that move, see
[Components](../../samples/ui/components/src/main.rs): an index finds the child in this view,
but a stable id routes its messages after a reorder.

## Open and close windows

For one window, return its content. For several, return `windows(...)` with a `window(content)`
for each open window. Give each a stable key. In
[Navigation](../../samples/ui/navigation/src/main.rs), opening a workspace creates its state
only if absent, then calls `cx.activate(key)`. Opening it again brings back the existing
workspace without replacing its draft.

Without `Window::on_close`, closing a window exits the app. To close just an editor, route its
close request and its Close button to the same message. Stop declaring the window to close it.

By default, `windows([])` exits. Use `Application::new("My app").keep_alive(true)` to let the
root wait for a task with no windows open. Its next message can open a window or call `cx.exit()`.

For an unsaved draft, keep declaring the window and add a `dialog` to its content instead.
`Dialog::on_close` handles both Escape and the close button. For a destructive action, use
`.default_button(DialogButton::Close)` to make Cancel the default. See the
[Editor dialogs](../../samples/ui/editor/src/main.rs).

## Give a custom control Windows behavior

Start with the interaction. A `row()` or `column()` with `on_click` takes focus and responds to
pointer clicks, Space and Enter. Put a `drawing` inside it for custom pixels. Give the drawing
space with `width` and `height` and use theme colors such as `Color::Accent`.

Put the accessible name, role and state on the interactive element. For example, a check box
uses `Role::CheckBox` and `toggled`, while a radio button uses `Role::RadioButton` and `selected`.
Disabling the stack with `.enabled(false)` disables its children too. Changing the paint alone
doesn't disable input.

Use `on_key` for additional keys while the control or one of its children has focus. To move
focus, keep a `FocusHandle` for each target, attach it with `focus_handle`, and call
`cx.focus(&handle)` in `update`. Unlike a fixed automation id, each handle belongs to one
instance. See the [Gallery controls](../../samples/ui/gallery/src/custom).

## Test what the user can do

Enable `testing` in [dev-dependencies](readme.md#get-started). `testing::Harness` starts with
an 800 by 600 window painted offscreen. Use `ui.dump()` to see names, roles and focus.
If a label and field share a name, ask for both name and role:

```rust
ui.click(Query::role(Role::Edit).and(Query::name("Search contacts")));
ui.type_text("avery");
```

| To check | Use |
| --- | --- |
| Hit testing versus accessible activation | `click` versus `invoke` |
| Keyboard navigation | Check `focused()` before and after `key(VirtualKey::Tab)` |
| A timer boundary | `advance` to just before the deadline, check, then advance to it |
| A real worker's completion | `wait_until` with a condition on the component |
| Another window | `window(key)` before querying its contents |
| Focus cues or custom drawing | `set_appearance`, then `screenshot().pixel(x, y)` |

The timer clock is virtual. Worker threads still run in real time. Bounds are in
device-independent pixels; screenshots use device pixels. The harness checks the component,
not native window messages or a screen reader. See the
[Contacts tests](../../samples/ui/contacts/src/tests.rs) for an edit, a filter and an undo
driven by input.
