#![windows_subsystem = "windows"]

use windows_registry::{CURRENT_USER, Key};
use windows_result::WIN32_ERROR;
use windows_ui::*;

const KEY: &str = r"Software\sample_ui_settings";
const ERROR_FILE_NOT_FOUND: WIN32_ERROR = WIN32_ERROR(2);

struct Settings {
    key: Key,
    theme: Theme,
    save_failed: bool,
}

impl Settings {
    fn load(key: Key) -> Result<Self> {
        let appearance = match key.get_u32("Theme") {
            Ok(1) => Appearance::Light,
            Ok(2) => Appearance::Dark,
            Ok(_) => Appearance::System,
            Err(error) if error.code() == ERROR_FILE_NOT_FOUND.to_hresult() => Appearance::System,
            Err(error) => return Err(error),
        };
        Ok(Self {
            key,
            theme: Theme {
                appearance,
                ..Theme::FLUENT
            },
            save_failed: false,
        })
    }
}

impl Component for Settings {
    type Message = Appearance;

    fn update(&mut self, appearance: Appearance, _: &mut Context<Self>) {
        self.theme.appearance = appearance;
        let value = match appearance {
            Appearance::System => 0,
            Appearance::Light => 1,
            Appearance::Dark => 2,
        };
        self.save_failed = self.key.set_u32("Theme", value).is_err();
    }

    fn theme(&self) -> &Theme {
        &self.theme
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let options = [
            (Appearance::System, "Use system setting"),
            (Appearance::Light, "Light"),
            (Appearance::Dark, "Dark"),
        ];
        column()
            .padding(24.0)
            .spacing(12.0)
            .child(label("App theme"))
            .child(
                column()
                    .roving_axis(Roving::Select)
                    .children(options.map(|(mode, name)| {
                        radio_button(self.theme.appearance == mode, name)
                            .on_select(cx.message(mode))
                    })),
            )
            .children(
                self.save_failed
                    .then(|| label("Couldn't save the theme.").wrap()),
            )
            .into()
    }
}

fn main() -> Result<()> {
    Application::new("Settings")
        .size(360.0, 240.0)
        .run(Settings::load(CURRENT_USER.create(KEY)?)?)
}

#[test]
fn theme_changes_immediately_and_survives_restart() {
    use testing::*;

    let path = format!(r"{KEY}_test_{}", std::process::id());
    let open = || {
        let settings = Settings::load(CURRENT_USER.create(&path).unwrap()).unwrap();
        Harness::new(settings).size(360.0, 240.0)
    };
    let mut ui = open();
    let light = ui.screenshot().pixel(2, 2);
    ui.click(Query::name("Dark"));
    let dark = ui.screenshot().pixel(2, 2);
    drop(ui);
    let mut ui = open();
    let restored = ui.screenshot().pixel(2, 2);
    ui.set_appearance(true, None);
    ui.key(VirtualKey::Tab);
    ui.key(VirtualKey::Up);
    let forced_light = ui.screenshot().pixel(2, 2);
    ui.click(Query::name("Use system setting"));
    let system = ui.screenshot().pixel(2, 2);
    drop(ui);
    let saved = open().component().theme.appearance;
    CURRENT_USER.remove_tree(&path).unwrap();
    assert_ne!(light, dark);
    assert_eq!(restored, dark);
    assert_eq!(forced_light, light);
    assert_eq!(system, dark);
    assert_eq!(saved, Appearance::System);
}

#[test]
fn winui_vertical_radio_buttons_leave_the_theme_alone_while_browsing() {
    use testing::*;

    let path = format!(r"{KEY}_browse_{}", std::process::id());
    let key = CURRENT_USER.create(&path).unwrap();
    let mut ui = Harness::new(Settings::load(key).unwrap());
    ui.click(Query::name("Dark"));
    ui.key(VirtualKey::Right);
    let across = ui.focused().unwrap();
    ui.key(VirtualKey::Down);
    let end = ui.focused().unwrap();
    ui.key(Shortcut::new(VirtualKey::Up).ctrl());
    let saved = Settings::load(CURRENT_USER.open(&path).unwrap())
        .unwrap()
        .theme
        .appearance;
    CURRENT_USER.remove_tree(&path).unwrap();
    assert_eq!(across.name(), "Dark");
    assert_eq!(end.name(), "Dark");
    assert_eq!(ui.focused().unwrap().name(), "Light");
    assert_eq!(saved, Appearance::Dark);
}

#[test]
fn a_read_only_key_allows_a_temporary_change() {
    use testing::*;

    let path = format!(r"{KEY}_read_only_{}", std::process::id());
    let key = CURRENT_USER.create(&path).unwrap();
    let settings = Settings::load(CURRENT_USER.open(&path).unwrap()).unwrap();
    let mut ui = Harness::new(settings);
    let light = ui.screenshot().pixel(2, 2);
    ui.click(Query::name("Dark"));
    let dark = ui.screenshot().pixel(2, 2);
    let warning = ui.try_find(Query::name("Couldn't save the theme."));
    drop(ui);
    let saved = Settings::load(key).unwrap().theme.appearance;
    CURRENT_USER.remove_tree(&path).unwrap();
    assert!(warning.is_some());
    assert_ne!(dark, light);
    assert_eq!(saved, Appearance::System);
}
