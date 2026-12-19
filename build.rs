//! Huisstijl: maakt bij het bouwen uit de bronafbeeldingen in `assets/`
//! - `suosstorm.ico` voor de .exe: kleine formaten (≤ 48 px) tonen een uitsnede van
//!   het gezicht (het volledige logo is daar onleesbaar), grotere het hele icoon,
//! - `icon_small.png` (gezicht, 64 px) voor het venster-/taakbalkicoon en de menubalk,
//! - `logo.png` voor het welkomstscherm en "Over SuosStorm".
//! De uitvoer staat in OUT_DIR en wordt met `include_bytes!` in de .exe opgenomen.

use std::path::{Path, PathBuf};

use image::imageops::FilterType;
use image::{ExtendedColorType, ImageEncoder, RgbaImage};

const ICON_SRC: &str = "assets/SuosStorm_icon.png";
const LOGO_SRC: &str = "assets/SuosStorm_full.png";

/// Uitsnede (x, y, zijde) van het gezicht in SuosStorm_icon.png, als fractie van de breedte.
const FACE: (f32, f32, f32) = (730.0 / 2000.0, 290.0 / 2000.0, 570.0 / 2000.0);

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

/// Gezicht uitsnijden, schalen en afronden (zelfde stijl als het grote icoon).
fn face(icon: &RgbaImage, size: u32) -> RgbaImage {
    let w = icon.width() as f32;
    let (x, y, s) = ((FACE.0 * w) as u32, (FACE.1 * w) as u32, (FACE.2 * w) as u32);
    let s = s.min(icon.width() - x).min(icon.height() - y);
    let crop = image::imageops::crop_imm(icon, x, y, s, s).to_image();
    let mut img = square(&crop, size);
    round_corners(&mut img, size as f32 * 0.22);
    img
}

/// Afgeronde hoeken met zachte (anti-aliased) rand.
fn round_corners(img: &mut RgbaImage, r: f32) {
    let (w, h) = (img.width() as f32, img.height() as f32);
    for (px, py, p) in img.enumerate_pixels_mut() {
        let (fx, fy) = (px as f32 + 0.5, py as f32 + 0.5);
        let cx = fx.clamp(r, w - r);
        let cy = fy.clamp(r, h - r);
        let d = ((fx - cx).powi(2) + (fy - cy).powi(2)).sqrt();
        let cover = (r + 0.5 - d).clamp(0.0, 1.0);
        p.0[3] = (p.0[3] as f32 * cover).round() as u8;
    }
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
    write(&out, "icon_small.png", &png_bytes(&face(&icon, 64)));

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
                let img = if s <= 48 { face(&icon, s) } else { square(&icon, s) };
                image::codecs::ico::IcoFrame::as_png(img.as_raw(), s, s, ExtendedColorType::Rgba8).expect("ICO-frame mislukt")
            })
            .collect();
        let f = std::fs::File::create(&ico_path).expect("ICO aanmaken mislukt");
        image::codecs::ico::IcoEncoder::new(f).encode_images(&frames).expect("ICO schrijven mislukt");
    }

    // Versie: SUOS_VERSION (gezet door de pipeline) of VERSION-bestand + "-dev"
    println!("cargo:rerun-if-env-changed=SUOS_VERSION");
    println!("cargo:rerun-if-env-changed=SUOS_VERSION_NUM");
    println!("cargo:rerun-if-changed=VERSION");
    let base = std::fs::read_to_string("VERSION").unwrap_or_default().trim().to_string();
    let version = std::env::var("SUOS_VERSION").ok().filter(|v| !v.is_empty()).unwrap_or_else(|| format!("{base}-dev"));
    println!("cargo:rustc-env=SUOS_APP_VERSION={version}");

    // Icoon + versie-info in de .exe insluiten (alleen bij bouwen op én voor Windows).
    #[cfg(windows)]
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let core = version.split(['-', '+']).next().unwrap_or("0.0.0").to_string();
        let num = std::env::var("SUOS_VERSION_NUM").ok().filter(|v| !v.is_empty()).unwrap_or(format!("{core}.0"));
        let mut res = winresource::WindowsResource::new();
        res.set_icon(ico_path.to_str().unwrap());
        res.set("ProductName", "SuosStorm");
        res.set("FileDescription", "SuosStorm IDE");
        res.set("CompanyName", "SuosStorm");
        res.set("OriginalFilename", "SuosStorm.exe");
        res.set("ProductVersion", &version);
        res.set("FileVersion", &num);
        let mut n = [0u64; 4];
        for (i, p) in num.split('.').take(4).enumerate() {
            n[i] = p.parse().unwrap_or(0);
        }
        let packed = (n[0] << 48) | (n[1] << 32) | (n[2] << 16) | n[3];
        res.set_version_info(winresource::VersionInfo::PRODUCTVERSION, packed);
        res.set_version_info(winresource::VersionInfo::FILEVERSION, packed);
        if let Err(e) = res.compile() {
            println!("cargo:warning=Icoon niet ingesloten ({e}); de app werkt gewoon.");
        }
    }
}
