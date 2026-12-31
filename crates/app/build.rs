//! Gives the program its icon on Windows, where it is a part of the file. A Mac
//! has it in the app's folder: see scripts/bundle-macos.sh.

use std::path::{Path, PathBuf};
use std::{env, fs};

const PICTURES: [(u16, &str); 7] = [
    (16, "icon_16x16.png"),
    (32, "icon_32x32.png"),
    (64, "icon_32x32@2x.png"),
    (128, "icon_128x128.png"),
    (256, "icon_256x256.png"),
    (512, "icon_512x512.png"),
    (1024, "icon_512x512@2x.png"),
];

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    // The way it is given to the linker is Microsoft's.
    let is = |key: &str, value: &str| env::var(key).is_ok_and(|it| it == value);
    if !is("CARGO_CFG_TARGET_OS", "windows") || !is("CARGO_CFG_TARGET_ENV", "msvc") {
        return;
    }
    let here = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("cargo sets it"));
    let icons = here.join("../../assets/icon/notanib.xcassets/AppIcon.appiconset");
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("cargo sets it")).join("icon.res");
    fs::write(&out, resources(&icons)).expect("the icon can be written");
    println!("cargo:rustc-link-arg-bins={}", out.display());
}

/// What `rc.exe` would make of an icon with these pictures. They go in as they
/// are, and nobody needs that program.
fn resources(icons: &Path) -> Vec<u8> {
    const ICON: u16 = 3;
    const GROUP: u16 = 14;
    // Windows has none larger than 256.
    let pictures = PICTURES.iter().filter(|(side, _)| *side <= 256);
    let mut file = Vec::new();
    // Every such file begins with an empty one.
    add(&mut file, 0, 0, &[]);
    let mut group = Vec::new();
    let count = pictures.clone().count() as u16;
    for number in [0, 1, count] {
        group.extend(number.to_le_bytes());
    }
    for ((side, name), id) in pictures.zip(1_u16..) {
        let path = icons.join(name);
        println!("cargo:rerun-if-changed={}", path.display());
        let picture = fs::read(&path).expect("the icon is there");
        // 256 is written as 0.
        let side = *side as u8;
        group.extend([side, side, 0, 0]);
        // One plane, 32 bits.
        group.extend([1, 0, 32, 0]);
        group.extend((picture.len() as u32).to_le_bytes());
        group.extend(id.to_le_bytes());
        add(&mut file, ICON, id, &picture);
    }
    // GPUI gives its windows the icon that is called 1.
    add(&mut file, GROUP, 1, &group);
    file
}

fn add(file: &mut Vec<u8>, kind: u16, id: u16, data: &[u8]) {
    const HEAD: u32 = 32;
    file.extend((data.len() as u32).to_le_bytes());
    file.extend(HEAD.to_le_bytes());
    for number in [kind, id] {
        // What follows is a number, not a name.
        file.extend([0xff, 0xff]);
        file.extend(number.to_le_bytes());
    }
    // No version, may be moved and thrown away, any language, nothing more.
    file.extend([0; 4]);
    file.extend(if kind == 0 {
        [0; 2]
    } else {
        0x1030_u16.to_le_bytes()
    });
    file.extend([0; 10]);
    // Each begins at a whole word.
    file.extend(data);
    file.resize(file.len().next_multiple_of(4), 0);
}
