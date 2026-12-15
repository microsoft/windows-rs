use super::*;

const RED: [u8; 3] = [255, 0, 0];

fn solid(width: u32, height: u32) -> ImageSource {
    ImageSource::from_rgba(
        width,
        height,
        &[255, 0, 0, 255].repeat((width * height) as usize),
    )
}

#[test]
fn images_measure_their_own_size_keeping_aspect() {
    let mut ui = fixed(|_| {
        let source = solid(40, 20);
        column()
            .align(Align::Start)
            .child(image(&source))
            .child(image(&source).width(Length::Fixed(80.0)))
            .child(image(&source).height(Length::Fixed(10.0)))
            .child(column().width(Length::Fixed(20.0)).child(image(&source)))
            .into()
    });
    ui.prepare();
    let root = ui.root(MAIN);
    let sizes: Vec<_> = root.children[..3]
        .iter()
        .chain(&root.children[3].children)
        .map(|node| (node.bounds.width(), node.bounds.height()))
        .collect();
    assert_eq!(
        sizes,
        [(40.0, 20.0), (80.0, 40.0), (20.0, 10.0), (20.0, 10.0)]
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
        let mut ui = fixed(view);
        let colors = colors(&mut ui, points);
        assert_eq!(colors.map(|color| color == RED), expected);
    }
}

#[test]
fn sources_decode_to_premultiplied_pixels() {
    // A 2x1 PNG: opaque red, then white at half alpha.
    let png = include_bytes!("../../../../tests/libs/canvas/alpha.png");
    let decoded = ImageSource::decode(png).unwrap();
    let rgba = ImageSource::from_rgba(2, 1, &[255, 0, 0, 255, 255, 255, 255, 128]);
    assert_eq!((decoded.width(), decoded.height()), (2, 1));
    assert_eq!(decoded.0.data, rgba.0.data);
    assert_eq!(rgba.0.data, [0, 0, 255, 255, 128, 128, 128, 128]);

    assert!(ImageSource::decode(b"not an image").is_err());
}

#[test]
fn named_images_are_exposed_and_others_are_decorative() {
    let mut ui = fixed(|_| {
        let source = solid(10, 10);
        column()
            .child(image(&source).name("Logo").id("logo"))
            .child(image(&source).tooltip("Status").id("status"))
            .child(image(&source).id("plain"))
            .into()
    });
    let tree = ui.access(MAIN).unwrap();
    let exposed: Vec<_> = tree
        .nodes
        .iter()
        .filter_map(|node| Some((node.automation_id?, node.role, node.name.as_str())))
        .collect();
    assert_eq!(
        exposed,
        [
            ("logo", Some(Role::Image), "Logo"),
            ("status", Some(Role::Image), "Status")
        ]
    );
}

#[test]
fn gpu_copies_are_released_with_their_source() {
    // Each view creates a new source, so the previous one is dropped when it is replaced while
    // painting. Its copy is released when the next frame starts.
    let mut ui = fixed(|_| image(&solid(4, 4)).into());
    let device = GpuDevice::new_warp().unwrap();
    let target = device.create_render_target(300, 300).unwrap();
    let images = Images::default();
    for expected in [1, 2, 2, 2] {
        ui.queue(true);
        ui.update();
        target
            .draw(|session| {
                Direct2D::draw(session, &device, &images, |surface| ui.paint(MAIN, surface))
            })
            .unwrap();
        assert_eq!(images.0.borrow().len(), expected);
    }
}

#[test]
fn images_too_large_are_skipped_and_other_failures_fail_the_frame() {
    let device = GpuDevice::new_warp().unwrap();
    let target = device.create_render_target(300, 300).unwrap();
    let images = Images::default();
    let draw = |ui: &mut Ui<Static>| {
        target.draw(|session| {
            Direct2D::draw(session, &device, &images, |surface| ui.paint(MAIN, surface))
        })
    };

    // Wider than the device allows: not drawn, remembered, and the frame still succeeds.
    let mut ui = fixed(|_| {
        let pixels = Pixels {
            width: (1 << 23) + 1,
            height: 1,
            data: vec![0; ((1 << 23) + 1) * 4],
        };
        image(&ImageSource(Arc::new(pixels)))
            .width(Length::Fixed(100.0))
            .into()
    });
    ui.prepare();
    draw(&mut ui).unwrap();
    assert!(matches!(images.0.borrow().values().next(), Some((_, None))));
    draw(&mut ui).unwrap();
    assert_eq!(images.0.borrow().len(), 1);

    drop(ui);

    // Pixels the device rejects for another reason fail the frame and are not remembered.
    let mut ui = fixed(|_| {
        let pixels = Pixels {
            width: 2,
            height: 2,
            data: vec![0; 4],
        };
        image(&ImageSource(Arc::new(pixels))).into()
    });
    ui.prepare();
    let invalid_arg = windows_core::HRESULT(0x80070057_u32 as i32);
    assert_eq!(draw(&mut ui).unwrap_err().code(), invalid_arg);
    assert!(images.0.borrow().is_empty());
}
