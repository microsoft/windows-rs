mod icon;

fn main() {
    let ico = include_bytes!("pulse.ico");
    icon::embed("windows-pulse", ico);

    // The custom title bar draws the same icon at 16 DIPs. Use its 200% PNG rather
    // than letting the image decoder pick the first (16 pixel) frame.
    let (_, png) = icon::images(ico).find(|(entry, _)| entry[0] == 32).unwrap();
    let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    std::fs::write(out.join("pulse.png"), png).unwrap();
}
