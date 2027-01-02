use super::*;

/// A round sun near the edge makes stretching and cropping easy to spot.
pub struct Sunset(ImageSource);

impl Default for Sunset {
    fn default() -> Self {
        let (width, height) = (128, 64);
        let mut rgba = Vec::with_capacity(width * height * 4);
        for y in 0..height {
            for x in 0..width {
                let dx = x as i32 - 18;
                let dy = y as i32 - 40;
                if dx * dx + dy * dy <= 12 * 12 {
                    rgba.extend([255, 248, 200, 255]);
                    continue;
                }
                let (x, y) = (x as f32 / width as f32, y as f32 / height as f32);
                let [r, g, b] = [255.0, 96.0 + 120.0 * y, 64.0 + 160.0 * x];
                rgba.extend([r as u8, g as u8, b as u8, 255]);
            }
        }
        Self(ImageSource::from_rgba(width as u32, height as u32, &rgba))
    }
}

pub fn images(sunset: &Sunset) -> Element {
    let images = [
        ("Uniform", Stretch::Uniform),
        ("Uniform to fill", Stretch::UniformToFill),
        ("Fill", Stretch::Fill),
        ("None", Stretch::None),
    ]
    .map(|(name, stretch)| {
        let image = image(&sunset.0)
            .stretch(stretch)
            .width(Length::Fixed(112.0))
            .height(Length::Fixed(72.0));
        let frame = row()
            .padding(4.0)
            .corner_radius(Metric::CornerRadius)
            .style(Style::new().stroke(Color::ControlStroke))
            .child(image.name(name));
        let caption = label(name)
            .size(Metric::CaptionFontSize)
            .color(Color::TextSecondary);
        column().spacing(4.0).child(frame).child(caption)
    });
    card("Stretch")
        .child(wrap_panel(12.0).children(images))
        .into()
}
