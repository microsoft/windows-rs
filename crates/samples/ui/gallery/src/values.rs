use super::*;

pub struct Values {
    volume: f64,
}

impl Default for Values {
    fn default() -> Self {
        Self { volume: 40.0 }
    }
}

#[derive(Clone)]
pub enum ValuesMessage {
    Set(f64),
    Step(f64),
}

impl Component for Values {
    type Message = ValuesMessage;

    fn update(&mut self, message: ValuesMessage, cx: &Context<Self>) {
        match message {
            ValuesMessage::Set(value) => self.volume = value,
            ValuesMessage::Step(delta) => {
                self.volume = (self.volume + delta).clamp(0.0, 100.0);
                if self.volume == 100.0 {
                    cx.focus("down");
                } else if self.volume == 0.0 {
                    cx.focus("up");
                }
            }
        }
    }

    fn view(&self, cx: &ViewContext<Self>) -> Element {
        self.slider(cx).into()
    }
}

impl Values {
    pub fn tooltips(&self, cx: &ViewContext<Self>) -> Element {
        let down = icon_button(icon('\u{E738}'), "Volume down")
            .id("down")
            .tooltip("Decrease volume by 5")
            .access_key('D')
            .enabled(self.volume > 0.0)
            .on_click(cx.message(ValuesMessage::Step(-5.0)));
        let up = icon_button(icon('\u{E710}'), "Volume up")
            .id("up")
            .tooltip("Increase volume by 5")
            .access_key('U')
            .enabled(self.volume < 100.0)
            .on_click(cx.message(ValuesMessage::Step(5.0)));
        card("Hints and access keys")
            .child(
                row()
                    .align(Align::Center)
                    .spacing(8.0)
                    .child(down)
                    .child(up)
                    .child(label(format!("Volume {}", self.volume)).live(Politeness::Polite)),
            )
            .into()
    }

    fn slider(&self, cx: &ViewContext<Self>) -> Stack {
        card("Volume")
            .child(
                slider(self.volume, 0.0..=100.0)
                    .step(5.0)
                    .name("Volume")
                    .width(Length::Fixed(280.0))
                    .on_change(cx.callback(ValuesMessage::Set)),
            )
            .child(label(format!("Volume {}", self.volume)))
    }

    pub fn progress(&self, cx: &ViewContext<Self>) -> Element {
        let width = Length::Fixed(280.0);
        let progress = card("Determinate and indeterminate")
            .child(
                progress_bar(self.volume as f32 / 100.0)
                    .name("Volume level")
                    .width(width),
            )
            .child(
                progress_bar(0.0)
                    .indeterminate()
                    .name("Working")
                    .width(width),
            );
        cards([self.slider(cx), progress])
    }
}
