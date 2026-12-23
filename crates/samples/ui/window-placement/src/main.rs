#![windows_subsystem = "windows"]

use windows_registry::*;
use windows_ui::*;

const KEY: &str = r"Software\sample_ui_window_placement";

struct App;

#[derive(Clone)]
enum Message {
    Close(Placement),
}

impl Component for App {
    type Message = Message;

    fn update(&mut self, message: Message, cx: &mut Context<Self>) {
        match message {
            Message::Close(placement) => {
                // Failing to save the placement should not keep the window open.
                _ = save(KEY, placement);
                cx.exit();
            }
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let content = column().padding(24.0).child(
            label("Move, resize or maximize this window. Close it and run it again.").wrap(),
        );
        window(content).on_close(cx.callback(Message::Close)).into()
    }
}

fn load(key: &str) -> Result<Placement> {
    let key = CURRENT_USER.open(key)?;
    let get = |name| key.get_u32(name).map(u32::cast_signed);
    Ok(Placement {
        x: get("x")?,
        y: get("y")?,
        width: get("width")?,
        height: get("height")?,
        maximized: get("maximized")? != 0,
    })
}

fn save(key: &str, placement: Placement) -> Result<()> {
    let key = CURRENT_USER.create(key)?;
    let set = |name, value: i32| key.set_u32(name, value.cast_unsigned());
    set("x", placement.x)?;
    set("y", placement.y)?;
    set("width", placement.width)?;
    set("height", placement.height)?;
    set("maximized", placement.maximized.into())
}

fn main() -> Result<()> {
    let mut application = Application::new("Window placement").size(480.0, 240.0);
    // There is nothing to load the first time.
    if let Ok(placement) = load(KEY) {
        application = application.placement(placement);
    }
    application.run(App)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn placements_left_of_the_primary_monitor_round_trip() {
        let key = format!(r"{KEY}_test_{}", std::process::id());
        assert!(load(&key).is_err());
        let placement = Placement {
            x: -1200,
            y: -40,
            width: 900,
            height: 700,
            maximized: true,
        };
        let saved = save(&key, placement);
        let loaded = load(&key);
        CURRENT_USER.remove_tree(&key).unwrap();
        saved.unwrap();
        assert_eq!(loaded.unwrap(), placement);
    }
}
