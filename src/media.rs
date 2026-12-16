//! Afbeeldingen en SVG omzetten naar RGBA-pixels voor de afbeeldingsviewer en het SVG-voorbeeld.
//! Geen egui: `main.rs` maakt er een texture van.

use std::path::Path;
use std::sync::OnceLock;

/// Pixels van een afbeelding (RGBA, niet voorvermenigvuldigd).
pub struct Pixels {
    pub w: u32,
    pub h: u32,
    pub rgba: Vec<u8>,
    /// bestandsformaat voor de statusregel, bijv. "PNG"
    pub format: &'static str,
}

/// Extensies die de viewer als afbeelding opent (SVG opent als tekst met voorbeeld).
const IMAGE_EXT: &[&str] = &["png", "jpg", "jpeg", "gif", "webp", "bmp", "ico"];

fn ext(path: &Path) -> String {
    path.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default()
}

pub fn is_image(path: &Path) -> bool {
    IMAGE_EXT.contains(&ext(path).as_str())
}

pub fn is_svg(path: &Path) -> bool {
    ext(path) == "svg"
}

/// Grootste breedte of hoogte die we decoderen; grotere afbeeldingen weigeren we
/// (een texture van 16k × 16k past niet in het videogeheugen).
pub const MAX_SIDE: u32 = 16384;

/// Decodeert PNG, JPEG, GIF (eerste beeld), WebP, BMP of ICO.
pub fn decode(bytes: &[u8]) -> Result<Pixels, String> {
    let fmt = image::guess_format(bytes).map_err(|_| "onbekend afbeeldingsformaat".to_string())?;
    let format = match fmt {
        image::ImageFormat::Png => "PNG",
        image::ImageFormat::Jpeg => "JPEG",
        image::ImageFormat::Gif => "GIF",
        image::ImageFormat::WebP => "WebP",
        image::ImageFormat::Bmp => "BMP",
        image::ImageFormat::Ico => "ICO",
        _ => return Err("dit afbeeldingsformaat wordt niet ondersteund".into()),
    };
    let mut reader = image::ImageReader::with_format(std::io::Cursor::new(bytes), fmt);
    // afmetingen vóór het decoderen controleren: een klein bestand dat 60000 × 60000
    // pixels opgeeft zou anders gigabytes geheugen vragen
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_SIDE);
    limits.max_image_height = Some(MAX_SIDE);
    limits.max_alloc = Some(1_200 << 20);
    reader.limits(limits);
    let img = reader.decode().map_err(|e| format!("kan de afbeelding niet lezen: {e}"))?;
    if img.width() > MAX_SIDE || img.height() > MAX_SIDE {
        return Err(format!("afbeelding te groot ({} × {})", img.width(), img.height()));
    }
    let rgba = img.to_rgba8();
    Ok(Pixels { w: rgba.width(), h: rgba.height(), rgba: rgba.into_raw(), format })
}

/// `<image href="…">` in een SVG: alleen gewone lokale bestanden, geen netwerkpaden
/// (die zouden je Windows-inlog-hash naar een vreemde server sturen) of apparaten.
fn safe_href_resolver() -> resvg::usvg::ImageHrefStringResolverFn<'static> {
    let default = resvg::usvg::ImageHrefResolver::default_string_resolver();
    Box::new(move |href, opts, res| {
        let href = href.trim();
        if href.contains("://") || crate::project::is_network_path(Path::new(href)) {
            return None;
        }
        let path = opts.get_abs_path(Path::new(href));
        // eerst controleren, dan pas het bestand aanraken (metadata maakt al verbinding)
        if crate::project::is_network_path(&path) && !opts.resources_dir.as_deref().is_some_and(crate::project::is_network_path) {
            return None;
        }
        let meta = std::fs::metadata(&path).ok()?;
        if !meta.is_file() || meta.len() > 64 << 20 {
            return None;
        }
        default(href, opts, res)
    })
}

/// Systeemlettertypen voor tekst in SVG (worden pas bij het eerste gebruik geladen).
fn fonts() -> &'static resvg::usvg::FontdbResolver {
    static F: OnceLock<resvg::usvg::FontdbResolver> = OnceLock::new();
    F.get_or_init(resvg::usvg::FontdbResolver::system)
}

/// Natuurlijke grootte van een SVG (uit width/height of viewBox).
#[cfg(test)]
pub fn svg_size(text: &str) -> Result<(f32, f32), String> {
    let tree = parse_svg(text, None)?;
    let s = tree.size();
    Ok((s.width(), s.height()))
}

fn parse_svg(text: &str, dir: Option<&Path>) -> Result<resvg::usvg::Tree, String> {
    let opt = resvg::usvg::Options { resources_dir: dir.map(Path::to_path_buf), ..Default::default() };
    let mut res = resvg::usvg::Resolvers { font: fonts(), ..Default::default() };
    res.image_href.resolve_string = safe_href_resolver();
    resvg::usvg::Tree::from_str(text, &opt, &res).map_err(|e| format!("ongeldige SVG: {e}"))
}

/// Tekent een SVG zo dat de langste zijde `target` pixels wordt (maar niet groter dan
/// `MAX_SIDE / 4`). Geeft ook de natuurlijke grootte terug.
pub fn render_svg(text: &str, dir: Option<&Path>, target: u32) -> Result<(Pixels, (f32, f32)), String> {
    let tree = parse_svg(text, dir)?;
    let s = tree.size();
    let (nw, nh) = (s.width(), s.height());
    let scale = target.clamp(16, MAX_SIDE / 4) as f32 / nw.max(nh).max(1.0);
    let w = ((nw * scale).ceil() as u32).max(1);
    let h = ((nh * scale).ceil() as u32).max(1);
    let mut pix = resvg::tiny_skia::Pixmap::new(w, h).ok_or("SVG heeft geen geldige grootte")?;
    resvg::render(&tree, resvg::tiny_skia::Transform::from_scale(scale, scale), &mut pix.as_mut());
    // tiny-skia levert voorvermenigvuldigde kleuren
    let mut rgba = pix.take();
    for px in rgba.chunks_mut(4) {
        let a = px[3] as u32;
        if a > 0 && a < 255 {
            for c in &mut px[..3] {
                *c = ((*c as u32 * 255 + a / 2) / a).min(255) as u8;
            }
        }
    }
    Ok((Pixels { w, h, rgba, format: "SVG" }, (nw, nh)))
}

/// "12,3 KB" (decimale komma, zoals in Verkenner).
pub fn human_size(n: u64) -> String {
    let f = |x: f64| format!("{x:.1}").replace('.', ",");
    if n < 1024 {
        format!("{n} bytes")
    } else if n < 1024 * 1024 {
        format!("{} KB", f(n as f64 / 1024.0))
    } else {
        format!("{} MB", f(n as f64 / (1024.0 * 1024.0)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Kleine PNG van 2×1: rood en half doorzichtig blauw.
    fn png_bytes() -> Vec<u8> {
        let mut out = Vec::new();
        let mut img = image::RgbaImage::new(2, 1);
        img.put_pixel(0, 0, image::Rgba([255, 0, 0, 255]));
        img.put_pixel(1, 0, image::Rgba([0, 0, 255, 128]));
        img.write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png).unwrap();
        out
    }

    /// Een PNG die 60000 × 60000 pixels opgeeft wordt geweigerd vóór het decoderen.
    #[test]
    fn refuses_decompression_bomb() {
        fn crc(data: &[u8]) -> u32 {
            let mut c = 0xFFFF_FFFFu32;
            for &b in data {
                c ^= b as u32;
                for _ in 0..8 {
                    c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
                }
            }
            !c
        }
        let mut b = png_bytes();
        // IHDR begint na de handtekening (8) + lengte (4): "IHDR" + breedte + hoogte
        b[16..20].copy_from_slice(&60000u32.to_be_bytes());
        b[20..24].copy_from_slice(&60000u32.to_be_bytes());
        let c = crc(&b[12..29]);
        b[29..33].copy_from_slice(&c.to_be_bytes());
        assert!(decode(&b).is_err());
    }

    /// `<image href="\\server\share">` wordt niet geladen (geen verbinding naar buiten).
    #[test]
    fn svg_ignores_network_images() {
        let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="10" height="10"><image width="10" height="10" xlink:href="\\\\192.0.2.1\\s\\a.png"/><image width="10" height="10" xlink:href="//192.0.2.1/s/b.png"/></svg>"#;
        let dir = std::env::temp_dir();
        assert!(render_svg(svg, Some(&dir), 32).is_ok());
    }

    #[test]
    fn decodes_png() {
        let p = decode(&png_bytes()).unwrap();
        assert_eq!((p.w, p.h, p.format), (2, 1, "PNG"));
        assert_eq!(&p.rgba[..4], &[255, 0, 0, 255]);
        assert_eq!(&p.rgba[4..], &[0, 0, 255, 128]);
        assert!(decode(b"geen afbeelding").is_err());
    }

    #[test]
    fn recognises_extensions() {
        assert!(is_image(Path::new("a/B.PNG")));
        assert!(is_image(Path::new("foto.jpeg")));
        assert!(!is_image(Path::new("logo.svg")));
        assert!(is_svg(Path::new("logo.SVG")));
        assert!(!is_image(Path::new("index.php")));
    }

    #[test]
    fn renders_svg() {
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="10"><rect width="10" height="10" fill="#00ff00"/></svg>"##;
        assert_eq!(svg_size(svg).unwrap(), (20.0, 10.0));
        let (p, natural) = render_svg(svg, None, 40).unwrap();
        assert_eq!(natural, (20.0, 10.0));
        assert_eq!((p.w, p.h), (40, 20));
        // links groen, rechts leeg
        assert_eq!(&p.rgba[..4], &[0, 255, 0, 255]);
        let right = ((p.w - 1) * 4) as usize;
        assert_eq!(p.rgba[right + 3], 0);
        assert!(render_svg("<svg", None, 40).is_err());
    }

    #[test]
    fn sizes() {
        assert_eq!(human_size(512), "512 bytes");
        assert_eq!(human_size(1536), "1,5 KB");
        assert_eq!(human_size(3 * 1024 * 1024), "3,0 MB");
    }
}
