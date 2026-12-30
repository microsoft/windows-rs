#[path = "../../../libs/pulse/icon.rs"]
mod icon;

fn main() {
    icon::embed("sample_ui_gallery", include_bytes!("gallery.ico"));
}
