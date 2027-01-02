# windows-ui samples

Start with [Hello](hello/src/main.rs) to see how a component handles an edit, or open the
[Gallery](gallery/src) to try the controls. From the repository root on Windows:

```powershell
cargo run -p sample_ui_hello
cargo run -p sample_ui_gallery --release
```

For another sample, replace `hello` with its folder name, using underscores for hyphens.
For example, run [Title bar](title-bar/src/main.rs) with `cargo run -p sample_ui_title_bar`.
See the [programming guide](../../libs/ui/guide.md) for how to put the examples together.

## Learn the basics

| Sample | Try it |
| --- | --- |
| [Counter](counter/src/main.rs) | Route three buttons to one `update` with a message enum. |
| [Converter](converter/src/main.rs) | Type in either field to update the other. |
| [Form](form/src/main.rs) | Submit an incomplete order to focus the first invalid field. |
| [Calculator](calculator/src/main.rs) | Use the keypad or number pad to send the same messages. |
| [Todo](todo/src/main.rs) | Press Ctrl+Enter while editing. The selection moves with the task. |
| [Contacts](contacts/src/main.rs) | Edit a name out of the search results, then undo the edit. |

## Find a control

Search the Gallery by page name or topic, such as `password` or `calendar`. Press Enter to open
the first match and Escape to clear the search.

| Page | Try it |
| --- | --- |
| [Lists](gallery/src/lists.rs) | Filter 100,000 rows and keep the selected number. |
| [Tables](gallery/src/tables.rs) | Sort and resize columns or expand a tree row. |
| [Combo box](gallery/src/selection.rs) | Replace the placeholder by choosing a pizza crust. |
| [Menus](gallery/src/menus.rs) | Share commands between a button and a menu bar. |
| [Inbox](gallery/src/inbox.rs) | Scroll away, then focus the list to reveal the selected message. |
| [Flyouts](gallery/src/flyouts.rs) | Toggle an option, then choose a format to close the flyout. |
| [Layout](gallery/src/layout.rs) | Change the preview width to compare stacks, grids and wrapping. |
| [Design](gallery/src/design.rs) | Try Compact on Typography, then compare the gaps on Spacing. |
| [Theme](gallery/src/theme.rs) | Change the palette and spacing across the app. |
| [Build your own](gallery/src/custom) | Build a date picker, search box or progress ring. |

## Work with tasks and windows

| Sample | Try it |
| --- | --- |
| [Async](async/src/main.rs) | Keep typing to replace a pending word count. |
| [Components](components/src/main.rs) | Start several timers and remove one while it runs. |
| [Downloads](downloads/src) | Retry a failed transfer while another simulated download runs. |
| [Maxcpu](maxcpu/src) | Watch a worker report memory usage as you adjust the allocation. |
| [Navigation](navigation/src) | Open two workspaces with independent pages and a shared theme. |
| [Settings](settings/src/main.rs) | Change the theme and restart the app to see it restored. |
| [Title bar](title-bar/src/main.rs) | Search and navigate from the window's title bar. |
| [Window placement](window-placement/src/main.rs) | Move or maximize the window, then reopen it. |

## Draw and lay out content

| Sample | Try it |
| --- | --- |
| [Circles](circles/src/main.rs) | Remove the last circle to stop requesting animation frames. |
| [Clock](clock/src/main.rs) | Use Canvas to draw the hands and apply a shadow. |
| [Feed](feed/src/main.rs) | Jump to message 4627 during a chat reply, then choose Latest. |
| [Photos](photos/src/main.rs) | Resize a virtualized grid and navigate it with the arrow keys. |
| [Solitaire](solitaire/src) | Drag cards across a board that scales with the window. |

## Explore larger examples

| Sample | Try it |
| --- | --- |
| [Editor](editor/src) | Switch between documents and keep each tab's editing session. |
| [Code](code/src) | Find and replace text in a syntax-highlighted Rust file. |
| [Explorer](explorer/src/main.rs) | Expand a folder to load its contents in the background. |
| [Registry Editor](regedit) | Browse registry keys, filter values and watch for changes. |
