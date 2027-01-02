use super::*;
use std::cell::OnceCell;
use std::rc::Rc;
use windows_core::Interface;

#[expect(non_camel_case_types, non_snake_case, clippy::upper_case_acronyms)]
mod bindings {
    include!(concat!(env!("OUT_DIR"), "/software.rs"));
}
use bindings::*;

#[derive(Default)]
pub struct Software(Rc<OnceCell<IDXGIDevice>>);

impl Component for Software {
    type Message = ();

    fn update(&mut self, (): (), _: &Context<Self>) {}

    fn view(&self, _: &ViewContext<Self>) -> Element {
        let first = self.0.clone();
        canvas::canvas(move |cx| {
            let device: IDXGIDevice = cx.device().d3d_device().cast()?;
            let adapter: IDXGIAdapter1 = unsafe { device.GetAdapter()? }.cast()?;
            let mut desc = DXGI_ADAPTER_DESC1::default();
            unsafe { adapter.GetDesc1(&mut desc).ok()? };
            assert_ne!(desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE as u32, 0);
            if let Some(previous) = first.get() {
                assert_ne!(&device, previous);
                cx.clear(windows_canvas::ColorF::GREEN);
                Ok(())
            } else {
                first.set(device).unwrap();
                Err(windows_canvas::device_lost_error())
            }
        })
        .width(Length::Fill(1.0))
        .height(Length::Fill(1.0))
        .into()
    }
}
