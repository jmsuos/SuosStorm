//! Huisstijl: maakt bij het bouwen uit de bronafbeeldingen in `assets/`
//! - `suosstorm.ico` (16–256 px) voor de .exe en de taakbalk,
//! - `icon256.png` / `icon64.png` voor het venstericoon en de menubalk,
//! - `logo.png` voor het welkomstscherm en "Over SuosStorm".
//! De uitvoer staat in OUT_DIR en wordt met `include_bytes!` in de .exe opgenomen.

use std::path::{Path, PathBuf};

use image::imageops::FilterType;
use image::{ExtendedColorType, ImageEncoder, RgbaImage};

const ICON_SRC: &str = "assets/SuosStorm_icon.png";
const LOGO_SRC: &str = "assets/SuosStorm_full.png";

fn png_bytes(img: &RgbaImage) -> Vec<u8> {
    let mut buf = Vec::new();
    image::codecs::png::PngEncoder::new(&mut buf)
        .write_image(img.as_raw(), img.width(), img.height(), ExtendedColorType::Rgba8)
        .expect("PNG schrijven mislukt");
    buf
}

fn square(img: &RgbaImage, size: u32) -> RgbaImage {
    image::imageops::resize(img, size, size, FilterType::Lanczos3)
}

fn write(out: &Path, name: &str, data: &[u8]) {
    std::fs::write(out.join(name), data).unwrap_or_else(|e| panic!("{name} schrijven mislukt: {e}"));
}

fn main() {
    println!("cargo:rerun-if-changed={ICON_SRC}");
    println!("cargo:rerun-if-changed={LOGO_SRC}");
    println!("cargo:rerun-if-changed=build.rs");
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());

    let icon = image::open(ICON_SRC).unwrap_or_else(|e| panic!("{ICON_SRC} openen mislukt: {e}")).to_rgba8();
    write(&out, "icon256.png", &png_bytes(&square(&icon, 256)));
    write(&out, "icon64.png", &png_bytes(&square(&icon, 64)));

    // Logo: 768 px breed (scherp genoeg voor 150 % schaal op het welkomstscherm)
    let logo = image::open(LOGO_SRC).unwrap_or_else(|e| panic!("{LOGO_SRC} openen mislukt: {e}")).to_rgba8();
    let w = 768;
    let h = (logo.height() as f32 * w as f32 / logo.width() as f32).round() as u32;
    write(&out, "logo.png", &png_bytes(&image::imageops::resize(&logo, w, h, FilterType::Lanczos3)));

    // Windows-icoon met meerdere formaten
    let ico_path = out.join("suosstorm.ico");
    {
        let frames: Vec<image::codecs::ico::IcoFrame> = [16u32, 20, 24, 32, 40, 48, 64, 128, 256]
            .iter()
            .map(|&s| {
                let img = square(&icon, s);
                image::codecs::ico::IcoFrame::as_png(img.as_raw(), s, s, ExtendedColorType::Rgba8).expect("ICO-frame mislukt")
            })
            .collect();
        let f = std::fs::File::create(&ico_path).expect("ICO aanmaken mislukt");
        image::codecs::ico::IcoEncoder::new(f).encode_images(&frames).expect("ICO schrijven mislukt");
    }

    // Icoon + versie-info in de .exe insluiten (alleen bij bouwen op Windows).
    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon(ico_path.to_str().unwrap());
        res.set("ProductName", "SuosStorm");
        res.set("FileDescription", "SuosStorm IDE");
        res.set("CompanyName", "SuosStorm");
        if let Err(e) = res.compile() {
            println!("cargo:warning=Icoon niet ingesloten ({e}); de app werkt gewoon.");
        }
    }
}
