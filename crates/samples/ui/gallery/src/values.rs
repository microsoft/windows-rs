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
pub struct ValuesMessage(f64);

impl Component for Values {
    type Message = ValuesMessage;

    fn update(&mut self, message: ValuesMessage, _: &mut Context<Self>) {
        self.volume = message.0;
    }

    fn view(&self, cx: &mut ViewContext<Self>) -> Element {
        self.slider(cx).into()
    }
}

impl Values {
    fn slider(&self, cx: &ViewContext<Self>) -> Stack {
        card("Volume")
            .child(
                slider(self.volume, 0.0..=100.0)
                    .step(5.0)
                    .name("Volume")
                    .width(Length::Fixed(280.0))
                    .on_change(cx.callback(ValuesMessage)),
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
