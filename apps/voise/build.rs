#[allow(dead_code)]
#[path = "src/pixel_v.rs"]
mod pixel_v;

use std::env;
use std::fs::File;
use std::io::BufWriter;
use std::path::{Path, PathBuf};

const ICON_SIZES: [u32; 7] = [16, 20, 24, 32, 48, 64, 256];

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=src/pixel_v.rs");

    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR is set by cargo"));
    let ico_path = out_dir.join("voise.ico");
    write_icon(&ico_path);

    let mut res = winresource::WindowsResource::new();
    res.set_icon(ico_path.to_str().expect("OUT_DIR is valid UTF-8"))
        .set("FileDescription", "Voise")
        .set("ProductName", "Voise")
        .set("InternalName", "voise")
        .set("OriginalFilename", "voise.exe")
        .set("CompanyName", "pambudi")
        .set("LegalCopyright", "MIT License");
    res.compile().expect("failed to compile Windows resources");
}

fn write_icon(path: &Path) {
    let mut dir = ico::IconDir::new(ico::ResourceType::Icon);
    for size in ICON_SIZES {
        let rgba = pixel_v::render_pixel_v_rgba(size, pixel_v::TrayIconVisual::Active);
        let image = ico::IconImage::from_rgba_data(size, size, rgba);
        let entry = ico::IconDirEntry::encode(&image).expect("failed to encode icon entry");
        dir.add_entry(entry);
    }
    let file = File::create(path).expect("failed to create voise.ico");
    dir.write(BufWriter::new(file)).expect("failed to write voise.ico");
}
