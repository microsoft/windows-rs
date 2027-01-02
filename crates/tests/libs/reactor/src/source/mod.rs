use super::*;
use diagnostics::*;
use std::cell::Cell;
use std::sync::{Arc, Mutex};

mod diagnostics;

#[expect(dead_code, non_camel_case_types, non_snake_case, clippy::all)]
mod native {
    include!(concat!(env!("OUT_DIR"), "\\source_bindings.rs"));
}

/// Runs with source labels on, so that every kind of label write happens in a real app.
pub(super) fn run() -> windows_core::Result<()> {
    // SAFETY: changing the environment is always safe on Windows.
    unsafe { std::env::set_var("REACTOR_DIAGNOSTICS", "1") };
    App::run_component::<SourceFixture>(())
}

#[derive(Clone)]
enum Message {
    Change,
    Read,
}

struct SourceFixture {
    changed: bool,
    labels: [String; 3],
    /// Leads to the native controls, which Reactor does not expose.
    focused: Arc<Mutex<Option<native::DependencyObject>>>,
    _got_focus: windows_core::EventRevoker,
}

impl Component for SourceFixture {
    type Input = ();
    type Message = Message;

    fn create(_: &(), _: &ComponentContext<Self>) -> Self {
        let focused = Arc::new(Mutex::new(None));
        let target = Arc::clone(&focused);
        connect().unwrap();
        Self {
            changed: false,
            labels: Default::default(),
            focused,
            _got_focus: native::FocusManager::GotFocus(move |_, args| {
                *target.lock().unwrap() = args.unwrap().NewFocusedElement().ok();
            })
            .unwrap(),
        }
    }

    fn update(&mut self, message: Message, _: &ComponentContext<Self>) {
        match message {
            Message::Change => self.changed = !self.changed,
            Message::Read => {
                let focused = self.focused.lock().unwrap();
                let panel = native::VisualTreeHelper::GetParent(focused.as_ref().unwrap()).unwrap();
                let child =
                    |parent: &_, index| native::VisualTreeHelper::GetChild(parent, index).unwrap();
                // The row is inside a content control and its presenter.
                let row = (0..3).fold(child(&panel, 3), |parent, _| child(&parent, 0));
                self.labels =
                    [child(&panel, 0), child(&panel, 1), row].map(|object| label(&object));
            }
        }
    }

    fn view(&self, _: &(), context: &mut ViewContext<Self>) -> View {
        context.window_title("Reactor UI fixture: source-labels");
        // The same control declared on another line is reused.
        let (state, line) = if self.changed {
            (TextBlock::new().text("Changed"), line!())
        } else {
            (TextBlock::new().text("Mounted"), line!())
        };
        // Equal views from different places must not count as a changed input.
        let same = [TextBlock::new(), TextBlock::new()].map(|text| View::from(text.text("Same")));
        StackPanel::new()
            .children((
                state.automation_id("state"),
                View::component::<ReplacedRoot>(()),
                Button::new()
                    .automation_id("change")
                    .content(TextBlock::new().text("Change"))
                    .on_click(context.message(Message::Change)),
                ItemsRepeater::new().virtual_source(VirtualSource::new(
                    0,
                    1,
                    |index| index,
                    |_| TextBlock::new().automation_id("row").text("Row"),
                )),
                Button::new()
                    .automation_id("read")
                    .content(TextBlock::new().text("Read"))
                    .on_click(context.message(Message::Read)),
                TextBlock::new().automation_id("published").text(
                    std::env::var("REACTOR_SOURCE_PUBLISHED").unwrap_or_else(|_| "none".into()),
                ),
                TextBlock::new()
                    .automation_id("line")
                    .text(format!("{}:{line}", file!())),
                TextBlock::new()
                    .automation_id("reused-label")
                    .text(self.labels[0].as_str()),
                TextBlock::new()
                    .automation_id("replaced-label")
                    .text(self.labels[1].as_str()),
                TextBlock::new()
                    .automation_id("row-label")
                    .text(self.labels[2].as_str()),
                TreeView::new().nodes([TreeNode::new("node", "Node")]),
                View::component::<Counted>(same[usize::from(self.changed)].clone()),
            ))
            .into()
    }
}

/// Changes the type of its outermost control without its parent rendering.
struct ReplacedRoot(bool);

impl Component for ReplacedRoot {
    type Input = ();
    type Message = ();

    fn create(_: &(), _: &ComponentContext<Self>) -> Self {
        Self(false)
    }

    fn update(&mut self, (): (), _: &ComponentContext<Self>) {
        self.0 = true;
    }

    fn view(&self, _: &(), context: &mut ViewContext<Self>) -> View {
        if self.0 {
            Border::new()
                .content(TextBlock::new().automation_id("replaced").text("Replaced"))
                .into()
        } else {
            Button::new()
                .automation_id("replace")
                .content(TextBlock::new().text("Replace"))
                .on_click(context.message(()))
                .into()
        }
    }
}
/// Shows how often its code runs.
struct Counted {
    inputs: usize,
    renders: Cell<usize>,
}

impl Component for Counted {
    type Input = View;
    type Message = ();

    fn create(_: &View, _: &ComponentContext<Self>) -> Self {
        Self {
            inputs: 0,
            renders: Cell::new(0),
        }
    }

    fn input_changed(&mut self, _: &View, _: &ComponentContext<Self>) {
        self.inputs += 1;
    }

    fn view(&self, input: &View, _: &mut ViewContext<Self>) -> View {
        self.renders.set(self.renders.get() + 1);
        StackPanel::new()
            .children((
                input.clone(),
                TextBlock::new().automation_id("runs").text(format!(
                    "{} input changes, {} renders",
                    self.inputs,
                    self.renders.get()
                )),
            ))
            .into()
    }
}
