use super::*;

fn solid(width: u32, height: u32) -> ImageSource {
    ImageSource::from_rgba(
        width,
        height,
        &[255, 0, 0, 255].repeat((width * height) as usize),
    )
}

#[test]
fn images_measure_their_own_size_keeping_aspect() {
    let harness = flag(|_| {
        let source = solid(40, 20);
        column()
            .align(Align::Start)
            .child(image(&source).name("natural"))
            .child(image(&source).name("wide").width(Length::Fixed(80.0)))
            .child(image(&source).name("short").height(Length::Fixed(10.0)))
            .child(
                column()
                    .width(Length::Fixed(20.0))
                    .child(image(&source).name("narrow")),
            )
            .into()
    });
    let sizes: Vec<_> = ["natural", "wide", "short", "narrow"]
        .map(|name| {
            let (_, _, width, height) = edges(&harness, name);
            (width, height)
        })
        .into();
    assert_eq!(
        sizes,
        [(40.0, 20.0), (80.0, 40.0), (20.0, 10.0), (20.0, 10.0)]
    );
}

#[test]
fn sources_decode_or_fail() {
    // A 2x1 PNG: opaque red, then white at half alpha.
    let png = include_bytes!("../../../../tests/libs/canvas/alpha.png");
    let decoded = ImageSource::decode(png).unwrap();
    assert_eq!((decoded.width(), decoded.height()), (2, 1));

    assert!(ImageSource::decode(b"not an image").is_err());
}

#[test]
fn named_images_are_exposed_and_others_are_decorative() {
    let harness = flag(|_| {
        let source = solid(10, 10);
        column()
            .child(image(&source).name("Logo").id("logo"))
            .child(image(&source).tooltip("Status").id("status"))
            .child(image(&source).id("plain"))
            .into()
    });
    let exposed: Vec<_> = harness
        .find_all(&Query::matching("an automation id", |found| {
            found.automation_id().is_some()
        }))
        .iter()
        .map(|found| {
            (
                found.automation_id().unwrap().to_string(),
                found.role(),
                found.name().to_string(),
            )
        })
        .collect();
    assert_eq!(
        exposed,
        [
            ("logo".to_string(), Some(Role::Image), "Logo".to_string()),
            (
                "status".to_string(),
                Some(Role::Image),
                "Status".to_string()
            ),
        ]
    );
}

#[test]
fn stretch_places_the_image_within_its_bounds() {
    fn view(stretch: Stretch) -> Element {
        column()
            .align(Align::Start)
            .child(
                image(&solid(2, 2))
                    .stretch(stretch)
                    .width(Length::Fixed(200.0))
                    .height(Length::Fixed(100.0)),
            )
            .into()
    }

    // Left, center, and right of the box, below it, and just beside the center.
    let points = [(25, 50), (100, 50), (175, 50), (100, 120), (90, 50)];
    let cases: [(fn(bool) -> Element, [bool; 5]); 4] = [
        (
            |_| view(Stretch::Uniform),
            [false, true, false, false, true],
        ),
        (|_| view(Stretch::Fill), [true, true, true, false, true]),
        (
            |_| view(Stretch::UniformToFill),
            [true, true, true, false, true],
        ),
        (|_| view(Stretch::None), [false, true, false, false, false]),
    ];
    for (view, expected) in cases {
        let screenshot = flag(view).screenshot();
        let red = points.map(|(x, y)| screenshot.pixel(x, y) == [255, 0, 0]);
        assert_eq!(red, expected);
    }
}
