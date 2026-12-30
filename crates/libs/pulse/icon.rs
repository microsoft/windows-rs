use std::path::PathBuf;

pub fn images(ico: &[u8]) -> impl Iterator<Item = (&[u8; 16], &[u8])> {
    let count = u16::from_le_bytes([ico[4], ico[5]]) as usize;
    let (entries, _) = ico[6..].as_chunks::<16>();
    entries[..count].iter().map(|entry| {
        let size = u32::from_le_bytes(entry[8..12].try_into().unwrap()) as usize;
        let offset = u32::from_le_bytes(entry[12..16].try_into().unwrap()) as usize;
        (entry, &ico[offset..offset + size])
    })
}

/// The MSVC linker accepts a .res file directly. Split the .ico directory into one
/// RT_GROUP_ICON resource and an RT_ICON resource for each image.
pub fn embed(bin: &str, ico: &[u8]) {
    if std::env::var("CARGO_CFG_TARGET_ENV").unwrap() != "msvc" {
        return;
    }
    let mut res = Vec::new();
    resource(&mut res, 0, 0, &[]);
    let mut group = ico[..6].to_vec();
    for (id, (entry, image)) in (1u16..).zip(images(ico)) {
        resource(&mut res, 3, id, image);
        group.extend(&entry[..12]);
        group.extend(id.to_le_bytes());
    }
    resource(&mut res, 14, 101, &group);
    let path = PathBuf::from(std::env::var_os("OUT_DIR").unwrap()).join("icon.res");
    std::fs::write(&path, res).unwrap();
    println!("cargo:rustc-link-arg-bin={bin}={}", path.display());
}

fn resource(res: &mut Vec<u8>, kind: u16, id: u16, data: &[u8]) {
    res.extend((data.len() as u32).to_le_bytes());
    res.extend(32u32.to_le_bytes());
    // Ordinal type and name, followed by the unused version, flags, language and characteristics.
    for value in [0xffff, kind, 0xffff, id] {
        res.extend(value.to_le_bytes());
    }
    res.extend([0; 16]);
    res.extend(data);
    res.resize(res.len().next_multiple_of(4), 0);
}
