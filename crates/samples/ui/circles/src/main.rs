#![windows_subsystem = "windows"]

use std::time::Instant;
use windows_ui::*;

struct Circles {
    count: u32,
    start: Instant,
}

#[derive(Clone)]
enum Message {
    Add,
    Remove,
}

impl Default for Circles {
    fn default() -> Self {
        Self {
            count: 5,
            start: Instant::now(),
        }
    }
}

impl Component for Circles {
    type Message = Message;

    fn update(&mut self, message: Message, _: &mut Context<Self>) {
        match message {
            Message::Add => self.count += 1,
            Message::Remove => self.count = self.count.saturating_sub(1),
        }
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        let count = self.count;
        let start = self.start;
        let surface = drawing(move |draw| {
            let time = draw.now().duration_since(start).as_secs_f32() * 1.2;
            let center_x = draw.width() / 2.0;
            let center_y = draw.height() / 2.0;
            let orbit = center_x.min(center_y) * 0.5;
            for index in 0..count {
                let phase = time + index as f32 * 1.2;
                let x = center_x + phase.cos() * orbit;
                let y = center_y + phase.sin() * (orbit * 0.7);
                let radius = 20.0 + (phase * 0.7).sin().abs() * 30.0;
                let channel = |value: f32| (value * 255.0).round() as u8;
                let color = Color::Rgba(
                    channel(0.3 + (phase * 0.3).sin().abs() * 0.7),
                    channel(0.4 + (phase * 0.5).cos().abs() * 0.5),
                    channel(0.8),
                    channel(0.85),
                );
                draw.fill_ellipse(x, y, radius, radius, color);
            }
            if count > 0 {
                draw.request_frame();
            }
        });

        column()
            .padding(16.0)
            .spacing(16.0)
            .child(
                grid()
                    .columns([Length::Fill(1.0)])
                    .rows([Length::Fill(1.0), Length::Fixed(40.0)])
                    .height(Length::Fill(1.0))
                    .cell_span(0, 0, 2, 1, surface)
                    .cell(
                        1,
                        0,
                        column().align(Align::Center).child(
                            label("")
                                .span(span(format!("{count} circles")).bold())
                                .size(Metric::SubtitleFontSize),
                        ),
                    ),
            )
            .child(
                row()
                    .spacing(8.0)
                    .child(button("Add circle").on_click(cx.message(Message::Add)))
                    .child(button("Remove circle").on_click(cx.message(Message::Remove))),
            )
            .into()
    }
}

fn main() -> Result<()> {
    Application::new("Circles")
        .size(800.0, 600.0)
        .run(Circles::default())
}
