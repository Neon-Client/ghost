use std::{env, fs, path::PathBuf};

fn main() {
    const ICON: &str = "../neon/assets/images/icon.png";

    println!("cargo::rerun-if-changed={ICON}");

    if env::var("CARGO_CFG_TARGET_OS").unwrap() != "windows" {
        return;
    }

    let png = fs::read(ICON).expect("failed to read icon.png");
    let icon = PathBuf::from(env::var("OUT_DIR").unwrap()).join("icon.ico");

    fs::write(&icon, png_to_ico(&png)).expect("failed to write icon.ico");

    winresource::WindowsResource::new()
        .set_icon_with_id(icon.to_str().expect("OUT_DIR must be valid UTF-8"), "1")
        .compile()
        .expect("failed to compile Windows resources");
}

fn png_to_ico(png: &[u8]) -> Vec<u8> {
    const HEADER_LEN: u32 = 6;
    const ENTRY_LEN: u32 = 16;

    let width = u32::from_be_bytes(png[16..20].try_into().unwrap());
    let height = u32::from_be_bytes(png[20..24].try_into().unwrap());

    assert!(
        (1..=256).contains(&width) && (1..=256).contains(&height),
        "icon.png must be at most 256x256, got {width}x{height}"
    );

    let mut ico = Vec::with_capacity((HEADER_LEN + ENTRY_LEN) as usize + png.len());

    ico.extend_from_slice(&0u16.to_le_bytes());
    ico.extend_from_slice(&1u16.to_le_bytes());
    ico.extend_from_slice(&1u16.to_le_bytes());

    ico.extend_from_slice(&[width as u8, height as u8, 0, 0]);
    ico.extend_from_slice(&1u16.to_le_bytes());
    ico.extend_from_slice(&32u16.to_le_bytes());
    ico.extend_from_slice(&(png.len() as u32).to_le_bytes());
    ico.extend_from_slice(&(HEADER_LEN + ENTRY_LEN).to_le_bytes());

    ico.extend_from_slice(png);

    ico
}
