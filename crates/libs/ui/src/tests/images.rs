//! The internal `Images` cache of GPU copies, premultiplied decoded pixels, and failures for
//! oversized or invalid pixels on a WARP target. The rest are in `tests/behavior/images.rs`.

use super::*;

fn solid(width: u32, height: u32) -> ImageSource {
    ImageSource::from_rgba(
        width,
        height,
        &[255, 0, 0, 255].repeat((width * height) as usize),
    )
}

#[test]
fn sources_decode_to_premultiplied_pixels() {
    // A 2x1 PNG: opaque red, then white at half alpha.
    let png = include_bytes!("../../../../tests/libs/canvas/alpha.png");
    let decoded = ImageSource::decode(png).unwrap();
    let rgba = ImageSource::from_rgba(2, 1, &[255, 0, 0, 255, 255, 255, 255, 128]);
    assert_eq!(decoded.0.data, rgba.0.data);
    assert_eq!(rgba.0.data, [0, 0, 255, 255, 128, 128, 128, 128]);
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
