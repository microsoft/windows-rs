use super::*;
use Accelerator::*;

enum Accelerator {
    Ctrl(u8),
    CtrlShift(u8),
    Function(u8),
    ShiftFunction(u8),
}

/// The menu is the first child of the editor column. Bind its shortcuts on the column so
/// they work while a document has focus, even when the menu items aren't on screen.
pub fn with_menu(editor: &Editor, cx: &ViewContext<App>) -> Stack {
    let mut bindings = Vec::new();
    let mut command = |title: &str, access, key, message| {
        let ctrl = |letter| Shortcut::new(VirtualKey::Letter(letter)).ctrl();
        let (shortcut, hint) = match key {
            Ctrl(c) => (ctrl(c), format!("Ctrl+{}", c as char)),
            CtrlShift(c) => (ctrl(c).shift(), format!("Ctrl+Shift+{}", c as char)),
            Function(n) => (Shortcut::new(VirtualKey::Function(n)), format!("F{n}")),
            ShiftFunction(n) => (
                Shortcut::new(VirtualKey::Function(n)).shift(),
                format!("Shift+F{n}"),
            ),
        };
        let action = cx.message(message);
        bindings.push((shortcut, action.clone()));
        menu_item(title)
            .access_key(access)
            .shortcut(hint)
            .on_click(action)
    };

    let close = Intent::Close(editor.document().id);
    let file = [
        command("New", 'N', Ctrl(b'N'), Message::Request(Intent::New)),
        command("Open...", 'O', Ctrl(b'O'), Message::Request(Intent::Open)),
        command("Save", 'S', Ctrl(b'S'), Message::Save),
        command("Save As...", 'A', CtrlShift(b'S'), Message::SaveAs),
        command("Close", 'C', Ctrl(b'W'), Message::Request(close)),
        menu_separator(),
        menu_item("Exit")
            .access_key('X')
            .on_click(cx.message(Message::Request(Intent::Exit))),
    ];
    let open = |replace| Message::Find(FindMessage::Open { replace });
    let next = Message::Find(FindMessage::Next);
    let previous = Message::Find(FindMessage::Previous);
    let edit = [
        command("Find...", 'F', Ctrl(b'F'), open(false)),
        command("Find Next", 'N', Function(3), next),
        command("Find Previous", 'P', ShiftFunction(3), previous),
        command("Replace...", 'R', Ctrl(b'H'), open(true)),
    ];
    let wrap = menu_item("Word Wrap")
        .access_key('W')
        .checked(editor.wrap)
        .on_click(cx.message(Message::Wrap));
    let bar = menu_bar()
        .menu(menu_item("File").access_key('F'), file)
        .menu(menu_item("Edit").access_key('E'), edit)
        .menu(menu_item("Format").access_key('O'), [wrap]);

    let tab = Shortcut::new(VirtualKey::Tab).ctrl();
    let mut content = column()
        .child(bar)
        .on_key(tab, cx.message(Message::Cycle(true)))
        .on_key(tab.shift(), cx.message(Message::Cycle(false)));
    for (key, action) in bindings {
        content = content.on_key(key, action);
    }
    content
}
