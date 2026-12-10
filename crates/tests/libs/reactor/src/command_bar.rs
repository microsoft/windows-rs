use super::*;

pub(super) struct Fixture {
    bar: ElementRef<CommandBar>,
    label: Option<CommandBarDefaultLabelPosition>,
    narrow: bool,
    focus: String,
    clicked: &'static str,
}

#[derive(Clone)]
pub(super) enum Message {
    Label(Option<CommandBarDefaultLabelPosition>),
    Narrow,
    Focus,
    Focused(Result<bool, FocusError>),
    Clicked(&'static str),
}

impl Component for Fixture {
    type Input = bool;
    type Message = Message;

    fn create(_: &bool, _: &ComponentContext<Self>) -> Self {
        Self {
            bar: ElementRef::new(),
            label: None,
            narrow: false,
            focus: "Not requested".into(),
            clicked: "None",
        }
    }

    fn update(&mut self, message: Message, context: &ComponentContext<Self>) {
        match message {
            Message::Label(label) => self.label = label,
            Message::Narrow => self.narrow = true,
            Message::Focus => {
                let completed = context.callback(Message::Focused);
                self.focus = format!(
                    "Queued {}",
                    self.bar
                        .request_focus_result(move |result| completed.call(result))
                );
            }
            Message::Focused(result) => self.focus = format!("{result:?}"),
            Message::Clicked(id) => self.clicked = id,
        }
    }

    fn view(&self, priority: &bool, context: &mut ViewContext<Self>) -> View {
        let fixture = if *priority {
            "command-bar-priority"
        } else {
            "command-bar-properties"
        };
        context.window_title(format!("Reactor UI fixture: {fixture}"));
        context.window_visuals(
            WindowVisuals::new()
                .client_size(760.0, 400.0)
                .theme(WindowTheme::Light),
        );
        let command = |id, label, icon, order| {
            let button = AppBarButton::new()
                .automation_id(id)
                .label(label)
                .icon(icon)
                .on_click(context.message(Message::Clicked(id)));
            if *priority {
                button.dynamic_overflow_order(order)
            } else {
                button
            }
        };
        let mut bar = CommandBar::new()
            .automation_id("bar")
            .element_ref(&self.bar)
            .width(if self.narrow { 190.0 } else { 680.0 })
            .horizontal_alignment(HorizontalAlignment::Left)
            .primary_commands((
                command("alpha", "Alpha action", Symbol::Add, 1),
                command("beta", "Beta action", Symbol::Edit, 2),
                command("gamma", "Gamma action", Symbol::Delete, 3),
            ))
            .secondary_commands((AppBarButton::new().label("Secondary action"),));
        if let Some(label) = self.label {
            bar = bar.default_label_position(label);
        }
        let action = |id: &str, message| {
            Button::new()
                .automation_id(id)
                .content(id)
                .on_click(context.message(message))
        };
        StackPanel::new()
            .margin(20.0)
            .spacing(12.0)
            .children((
                TextBox::new().automation_id("outside"),
                bar,
                StackPanel::new()
                    .orientation(Orientation::Horizontal)
                    .spacing(8.0)
                    .children((
                        action(
                            "right",
                            Message::Label(Some(CommandBarDefaultLabelPosition::Right)),
                        ),
                        action("clear-label", Message::Label(None)),
                        action("narrow", Message::Narrow),
                        action("focus-bar", Message::Focus),
                    )),
                TextBlock::new()
                    .automation_id("state")
                    .text(format!("Label {:?}; narrow {}", self.label, self.narrow)),
                TextBlock::new()
                    .automation_id("focus-result")
                    .text(&self.focus),
                TextBlock::new().automation_id("clicked").text(self.clicked),
            ))
            .into()
    }
}
