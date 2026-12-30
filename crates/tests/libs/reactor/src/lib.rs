use std::rc::Rc;
use windows_reactor::*;

mod accessibility;
mod application;
mod backdrop;
mod background;
mod callback_lifetime;
mod canvas;
mod canvas_image;
mod collections;
mod command_bar;
mod context;
mod controlled;
mod dialog;
mod dialog_theme;
mod drag;
mod events;
mod flyout;
mod image;
mod keyboard;
mod list;
mod pane;
mod pointer;
mod reference;
mod repeater;
mod retirement;
mod scale;
mod scroll;
mod selection;
mod smoke;
mod source;
mod surface;
mod tab;
mod text;
mod timer;
mod tray;
mod tree;
mod typography;
mod webview;
mod window;

pub use controlled::{CHURN_ITEMS, date};

#[derive(Clone, Copy, PartialEq)]
enum MenuSurface {
    Button,
    DropDown,
    MenuBar,
    Context,
    TextContext,
    CommandBar,
}

struct MenuFixture {
    generation: u32,
    calls: u32,
    selected: u32,
    attached: bool,
    changed: bool,
    owner: u32,
}

#[derive(Clone)]
enum MenuMessage {
    Replace,
    Change,
    Remove,
    Attach,
    ReplaceOwner,
    Selected(u32),
}

impl Component for MenuFixture {
    type Input = MenuSurface;
    type Message = MenuMessage;

    fn create(_: &MenuSurface, _: &ComponentContext<Self>) -> Self {
        Self {
            generation: 0,
            calls: 0,
            selected: 0,
            attached: true,
            changed: false,
            owner: 0,
        }
    }

    fn update(&mut self, message: MenuMessage, _: &ComponentContext<Self>) {
        match message {
            MenuMessage::Replace => self.generation += 1,
            MenuMessage::Change => self.changed = true,
            MenuMessage::Remove => self.attached = false,
            MenuMessage::Attach => self.attached = true,
            MenuMessage::ReplaceOwner => {
                self.owner += 1;
                self.generation += 1;
            }
            MenuMessage::Selected(generation) => {
                self.selected = generation;
                self.calls += 1;
            }
        }
    }

    fn view(&self, input: &MenuSurface, context: &mut ViewContext<Self>) -> View {
        let generation = self.generation;
        let (title, mut target): (&str, View) = match input {
            MenuSurface::Button => (
                "Reactor UI fixture: menu",
                Button::new()
                    .automation_id("open")
                    .content("Open menu")
                    .into(),
            ),
            MenuSurface::DropDown => (
                "Reactor UI fixture: menu-dropdown",
                DropDownButton::new()
                    .automation_id("open")
                    .content("Open menu")
                    .into(),
            ),
            MenuSurface::MenuBar => (
                "Reactor UI fixture: menu-bar",
                MenuBarItem::new()
                    .automation_id("open")
                    .title("Open menu")
                    .into(),
            ),
            MenuSurface::CommandBar => (
                "Reactor UI fixture: command-bar",
                Button::new()
                    .automation_id("open")
                    .content("Open commands")
                    .into(),
            ),
            MenuSurface::Context => (
                "Reactor UI fixture: menu-context",
                Border::new()
                    .automation_id("open")
                    .automation_name("Context menu")
                    .is_tab_stop(true)
                    .background(ThemeBrush::CardBackground)
                    .padding(16.0)
                    .content(TextBlock::new().text("Open context menu"))
                    .into(),
            ),
            MenuSurface::TextContext => (
                "Reactor UI fixture: menu-text-context",
                TextBox::new()
                    .automation_id("open")
                    .automation_name("Context menu")
                    .text("Editable text")
                    .into(),
            ),
        };
        if self.attached {
            let label = if self.changed {
                "Changed command"
            } else {
                "Command"
            };
            let callback = context.callback(move |key: Key| {
                assert_eq!(key.as_str(), Some("command"));
                MenuMessage::Selected(generation)
            });
            target = if *input == MenuSurface::CommandBar {
                target.command_bar_flyout(CommandBarFlyout::new(
                    [CommandBarCommand::button("command", label)],
                    [],
                    callback,
                ))
            } else {
                target.menu(Menu::new(
                    [
                        MenuItem::item("command", label),
                        MenuItem::submenu("more", "More", [MenuItem::item("nested", "Nested")]),
                    ],
                    callback,
                ))
            };
        }
        let target = if *input == MenuSurface::MenuBar {
            MenuBar::new().items([target]).into()
        } else {
            target
        };
        context.window_visuals(WindowVisuals::new().client_size(500.0, 500.0));
        context.window_frame(
            title,
            StackPanel::new().margin(20.0).spacing(12.0).children((
                StackPanel::new().keyed_children([keyed(self.owner, target)]),
                Button::new()
                    .automation_id("replace")
                    .content("Replace callback")
                    .on_click(context.message(MenuMessage::Replace)),
                Button::new()
                    .automation_id("change")
                    .content("Change content")
                    .on_click(context.message(MenuMessage::Change)),
                Button::new()
                    .automation_id("remove")
                    .content("Remove menu")
                    .on_click(context.message(MenuMessage::Remove)),
                Button::new()
                    .automation_id("attach")
                    .content("Attach menu")
                    .on_click(context.message(MenuMessage::Attach)),
                Button::new()
                    .automation_id("replace-owner")
                    .content("Replace owner")
                    .on_click(context.message(MenuMessage::ReplaceOwner)),
                TextBlock::new().automation_id("state").text(format!(
                    "Generation {}; attached {}",
                    generation, self.attached
                )),
                TextBlock::new()
                    .automation_id("selection")
                    .text(format!("Selected {}; calls {}", self.selected, self.calls)),
                TextBlock::new()
                    .automation_id("content")
                    .text(if self.changed { "Changed" } else { "Original" }),
                TextBlock::new()
                    .automation_id("owner")
                    .text(format!("Owner {}", self.owner)),
            )),
        )
    }
}

struct TextFixture {
    text: Rc<str>,
}

#[derive(Clone)]
enum TextMessage {
    Changed(Rc<str>),
    Reset,
}

impl Component for TextFixture {
    type Input = ();
    type Message = TextMessage;

    fn create(_: &(), _: &ComponentContext<Self>) -> Self {
        Self { text: Rc::from("") }
    }

    fn update(&mut self, message: TextMessage, _: &ComponentContext<Self>) {
        self.text = match message {
            TextMessage::Changed(text) => text,
            TextMessage::Reset => Rc::from(""),
        };
    }

    fn view(&self, _: &(), context: &mut ViewContext<Self>) -> View {
        context.window_frame(
            "Reactor UI fixture: text",
            StackPanel::new().margin(20.0).spacing(12.0).children((
                TextBox::new()
                    .automation_id("input")
                    .text(self.text.clone())
                    .on_text_changed(context.callback(TextMessage::Changed)),
                TextBlock::new()
                    .automation_id("echo")
                    .text(format!("Text: {}", self.text)),
                Button::new()
                    .automation_id("reset")
                    .content("Reset")
                    .on_click(context.message(TextMessage::Reset)),
            )),
        )
    }
}

struct ReorderFixture {
    order: Vec<&'static str>,
}

impl Component for ReorderFixture {
    type Input = ();
    type Message = ();

    fn create(_: &(), _: &ComponentContext<Self>) -> Self {
        Self {
            order: vec!["a", "b", "c", "d"],
        }
    }

    fn update(&mut self, _: (), _: &ComponentContext<Self>) {
        self.order = vec!["d", "a", "b", "c"];
    }

    fn view(&self, _: &(), context: &mut ViewContext<Self>) -> View {
        let rows = self.order.iter().map(|&key| {
            let mut row = TextBox::new().automation_id(key);
            if key == "b" {
                row = row.on_text_changed(context.callback(|_| ()));
            }
            KeyedView::new(key, row)
        });
        context.window_frame(
            "Reactor UI fixture: keyed-reorder",
            StackPanel::new().margin(20.0).spacing(12.0).children((
                TextBlock::new()
                    .automation_id("order")
                    .text(format!("Order {}", self.order.join(" "))),
                StackPanel::new().spacing(8.0).keyed_children(rows),
            )),
        )
    }
}

pub fn run(fixture: &str) -> windows_core::Result<()> {
    match fixture {
        "webview-callbacks" => webview::run()?,
        "accessibility" => App::run_component::<accessibility::AccessibilityFixture>(())?,
        "backdrop" => App::run_component::<backdrop::BackdropFixture>(())?,
        "application" => App::run_application::<application::ApplicationFixture>(())?,
        "background" => background::run(false)?,
        "background-shutdown" => background::run(true)?,
        "callback-lifetime" => callback_lifetime::run()?,
        "window-replacement" => App::run_component::<application::ReplacingWindow>(false)?,
        "exit-with-window" => App::run_application::<application::ExitFixture>(())?,
        "canvas" => App::run_component::<canvas::CanvasFixture>(false)?,
        "canvas-demand" => App::run_component::<canvas::CanvasFixture>(true)?,
        "canvas-submitted-input" => App::run_component::<canvas::SubmittedInputFixture>(())?,
        "canvas-root" => App::run_application::<canvas::CanvasRootFixture>(())?,
        "canvas-image" => App::run_component::<canvas_image::CanvasImageFixture>(())?,
        "collection-contracts" => collections::run()?,
        "collection-live-mutable" => collections::run_live(collections::Source::Mutable)?,
        "collection-live-read-only" => collections::run_live(collections::Source::ReadOnly)?,
        "collection-live-shared" => collections::run_live(collections::Source::Shared)?,
        "collection-live-trusted" => collections::run_live(collections::Source::Trusted)?,
        "context" => App::run_component::<context::ContextFixture>(false)?,
        "context-virtual" => App::run_component::<context::ContextFixture>(true)?,
        "controlled" => App::run_component::<controlled::ControlledFixture>(())?,
        "property-ownership" => App::run_component::<controlled::OwnershipFixture>(())?,
        "radio" => App::run_component::<controlled::RadioFixture>(())?,
        "controlled-input" => App::run_component::<controlled::InputFixture>(())?,
        "controlled-churn" => App::run_component::<controlled::ChurnFixture>(())?,
        "flyout" => App::run_component::<flyout::FlyoutFixture>(false)?,
        "flyout-dropdown" => App::run_component::<flyout::FlyoutFixture>(true)?,
        "smoke" => App::run_component::<smoke::SmokeFixture>(())?,
        "button-padding" => App::run_component::<smoke::ButtonPaddingFixture>(())?,
        "rejected-value" => App::run_component::<smoke::RejectedValueFixture>(false)?,
        "rejected-value-mount" => App::run_component::<smoke::RejectedValueFixture>(true)?,
        "scale" => App::run_component::<scale::ScaleFixture>(())?,
        "source-labels" => source::run()?,
        "surface" => App::run_component::<surface::SurfaceFixture>(())?,
        "pane" => App::run_component::<pane::PaneFixture>(())?,
        "dialog" => App::run_component::<dialog::DialogFixture>(())?,
        "dialog-theme-light" => {
            App::run_component::<dialog_theme::DialogThemeFixture>((WindowTheme::Light, true))?;
        }
        "dialog-theme-dark" => {
            App::run_component::<dialog_theme::DialogThemeFixture>((WindowTheme::Dark, true))?;
        }
        "dialog-theme-late" => {
            App::run_component::<dialog_theme::DialogThemeFixture>((WindowTheme::Light, false))?;
        }
        "image" => App::run_component::<image::ImageFixture>(false)?,
        "image-transparent" => {
            App::run_component::<image::ImageFixture>(true)?;
        }
        "image-bitmap" => App::run_component::<image::BitmapFixture>(())?,
        "keyboard" => App::run_component::<keyboard::KeyboardFixture>(())?,
        "list" => App::run_component::<list::ListFixture>(())?,
        "list-transitions" => App::run_component::<list::TransitionsFixture>(false)?,
        "list-transitions-empty" => App::run_component::<list::TransitionsFixture>(true)?,
        "reference" => App::run_component::<reference::ReferenceFixture>(())?,
        "repeater" => App::run_component::<repeater::RepeaterFixture>(repeater::Rows::Default)?,
        "repeater_items" => App::run_component::<repeater::RepeaterFixture>(repeater::Rows::Items)?,
        "repeater_virtual" => {
            App::run_component::<repeater::RepeaterFixture>(repeater::Rows::Virtual)?;
        }
        "repeater_short" => App::run_component::<repeater::RepeaterFixture>(repeater::Rows::Short)?,
        "repeater_mixed" => App::run_component::<repeater::RepeaterFixture>(repeater::Rows::Mixed)?,
        "repeater_layout_short" => {
            App::run_component::<repeater::RepeaterLayoutFixture>(
                repeater::Selector::FlipViewShort,
            )?;
        }
        "repeater_layout_mixed" => {
            App::run_component::<repeater::RepeaterLayoutFixture>(
                repeater::Selector::FlipViewMixed,
            )?;
        }
        "repeater_layout" => {
            App::run_component::<repeater::RepeaterLayoutFixture>(
                repeater::Selector::RadioButtons,
            )?;
        }
        "repeater_layout_flip_view" => {
            App::run_component::<repeater::RepeaterLayoutFixture>(repeater::Selector::FlipView)?;
        }
        "repeater_layout_pivot" => {
            App::run_component::<repeater::RepeaterLayoutFixture>(repeater::Selector::Pivot)?;
        }
        "repeater_layout_keyed_reset" => {
            App::run_component::<repeater::RepeaterLayoutFixture>(
                repeater::Selector::FlipViewBeforeReset,
            )?;
        }
        "events" => App::run_component::<events::EventsFixture>(())?,
        "retirement" => App::run_component::<retirement::RetirementFixture>(())?,
        "retirement-nested" => App::run_component::<retirement::NestedFixture>(false)?,
        "retirement-virtual" => App::run_component::<retirement::NestedFixture>(true)?,
        "scroll" => App::run_component::<scroll::ScrollFixture>(())?,
        "scroll-layout" => App::run_component::<scroll::ScrollLayoutFixture>(false)?,
        "scroll-orientation" => App::run_component::<scroll::ScrollLayoutFixture>(true)?,
        "scroll-prepend" => App::run_component::<scroll::ScrollPrependFixture>(())?,
        "selection" => App::run_component::<selection::SelectionFixture>(())?,
        "selection-index" => App::run_component::<selection::IndexSelectionFixture>(())?,
        "selection-items" => App::run_component::<selection::ItemSelectionFixture>(())?,
        "tab" => App::run_component::<tab::TabFixture>(())?,
        "timer" => App::run_component::<timer::TimerFixture>(())?,
        "tree" => App::run_component::<tree::TreeFixture>(())?,
        "menu" => App::run_component::<MenuFixture>(MenuSurface::Button)?,
        "menu-dropdown" => App::run_component::<MenuFixture>(MenuSurface::DropDown)?,
        "menu-bar" => App::run_component::<MenuFixture>(MenuSurface::MenuBar)?,
        "menu-context" => App::run_component::<MenuFixture>(MenuSurface::Context)?,
        "menu-text-context" => App::run_component::<MenuFixture>(MenuSurface::TextContext)?,
        "window-focus" => App::run_component::<window::FocusFixture>(window::FocusMode::Controls)?,
        "window-focus-empty" => {
            App::run_component::<window::FocusFixture>(window::FocusMode::Empty)?;
        }
        "window-focus-hyperlink" => {
            App::run_component::<window::FocusFixture>(window::FocusMode::Hyperlink)?;
        }
        "command-bar" => App::run_component::<MenuFixture>(MenuSurface::CommandBar)?,
        "command-bar-properties" => App::run_component::<command_bar::Fixture>(false)?,
        "command-bar-priority" => App::run_component::<command_bar::Fixture>(true)?,
        "tray" => App::run_application::<tray::TrayFixture>(())?,
        "window" => App::run_component::<window::WindowFixture>(window::WindowMode::Native)?,
        "window-maximizable" => App::run_component::<window::MaximizableFixture>(false)?,
        "window-maximizable-frame" => App::run_component::<window::MaximizableFixture>(true)?,
        "window-placement" => App::run_component::<window::PlacementFixture>(())?,
        "window-visuals" => App::run_component::<window::VisualsFixture>(())?,
        "window-titlebar-initial" => App::run_component::<window::TitleBarFixture>(true)?,
        "window-titlebar-dynamic" => App::run_component::<window::TitleBarFixture>(false)?,
        "window-frame" => App::run_component::<window::WindowFixture>(window::WindowMode::Custom)?,
        "window-frame-policy" => App::run_component_with_policy::<window::WindowFixture>(
            window::WindowMode::CustomPolicy,
            WindowPolicy::new().client_size(480.0, 320.0),
        )?,
        "text" => App::run_component::<TextFixture>(())?,
        "text-appearance" => App::run_component::<text::AppearanceFixture>(())?,
        "text-multiline" => App::run_component::<text::MultilineFixture>(())?,
        "text-transform" => {
            App::run_component::<text::TransformFixture>(text::TextControl::Text)?;
        }
        "suggest-transform" => {
            App::run_component::<text::TransformFixture>(text::TextControl::Suggest)?;
        }
        "rich-transform" => {
            App::run_component::<text::TransformFixture>(text::TextControl::Rich)?;
        }
        "typography" => App::run_component::<typography::TypographyFixture>(())?,
        "typography-inherited" => {
            App::run_component::<typography::InheritedTypographyFixture>(())?;
        }
        "keyed-reorder" => App::run_component::<ReorderFixture>(())?,
        "pointer-capture-mounted" => pointer::run(true, true)?,
        "pointer-capture-added" => pointer::run(true, false)?,
        "pointer-focus-mounted" => pointer::run(false, true)?,
        "pointer-focus-added" => pointer::run(false, false)?,
        "pointer-wheel" => pointer::run_wheel()?,
        "pointer-wheel-routing" => App::run_component::<pointer::WheelRoutingFixture>(())?,
        "pointer-clicks" => pointer::run_clicks()?,
        "pointer-routing" => pointer::run_routing()?,
        "pointer-cursor" => pointer::run_cursor()?,
        "drag-mounted" => drag::run(true)?,
        "drag-added" => drag::run(false)?,
        "exit" => {}
        "panic" => {
            println!("UI fixture panic probe stdout");
            panic!("UI fixture panic probe stderr");
        }
        "hang" => {
            eprintln!("UI fixture hang probe");
            loop {
                std::thread::park();
            }
        }
        _ => panic!("unknown fixture: {fixture}"),
    }
    Ok(())
}
