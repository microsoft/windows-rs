use std::path::PathBuf;
use windows_ui::*;

struct Example {
    path: PathBuf,
}

impl Component for Example {
    type Message = ();

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let path = self.path.clone();
        window(
            column()
                .padding(24.0)
                .spacing(12.0)
                .child(
                    label(
                        "Move, resize or maximize this window. Close it with X or Exit, \
                    then run the sample again.",
                    )
                    .wrap(),
                )
                .child(button("Exit").on_click(cx.message(()))),
        )
        .on_save_placement(move |p| {
            let data = format!("{} {} {} {} {}", p.x, p.y, p.width, p.height, p.maximized);
            if let Err(error) = std::fs::write(path, data) {
                eprintln!("Cannot save window placement: {error}");
            }
        })
        .into()
    }

    fn update(&mut self, (): (), cx: &mut Context<Self>) {
        cx.exit();
    }
}

fn main() -> Result<()> {
    let path = PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap())
        .join("windows-ui-window-placement.txt");
    let mut app = Application::new("Window placement").size(480.0, 240.0);
    match std::fs::read_to_string(&path) {
        Ok(data) => match parse(&data) {
            Some(placement) => app = app.placement(placement),
            None => eprintln!("Invalid window placement in {}", path.display()),
        },
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => eprintln!("Cannot load window placement: {error}"),
    }
    app.run(Example { path })
}

fn parse(data: &str) -> Option<Placement> {
    let mut fields = data.split_whitespace();
    let placement = Placement {
        x: fields.next()?.parse().ok()?,
        y: fields.next()?.parse().ok()?,
        width: fields.next()?.parse().ok()?,
        height: fields.next()?.parse().ok()?,
        maximized: fields.next()?.parse().ok()?,
    };
    placement.x.checked_add(placement.width)?;
    placement.y.checked_add(placement.height)?;
    (placement.width > 0 && placement.height > 0 && fields.next().is_none()).then_some(placement)
}
