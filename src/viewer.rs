//! Afbeeldingsviewer en voorbeeld naast de editor (Markdown en SVG), zoals in PhpStorm.
//! UI-deel van `SuosStorm`; de logica zit in `media.rs` en `markdown.rs`.

use super::*;
use crate::markdown::{self, Block, Span};
use crate::media;

/// Wat een Markdown- of SVG-tab toont.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum View {
    Editor,
    Both,
    Preview,
}

/// Zoomstand van een afbeelding. `fit`: passend in het venster.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Zoom {
    pub fit: bool,
    pub scale: f32,
    /// schaal die in het vorige frame getoond werd (ook bij `fit`)
    pub shown: f32,
}

impl Default for Zoom {
    fn default() -> Self {
        Zoom { fit: true, scale: 1.0, shown: 1.0 }
    }
}

impl Zoom {
    fn step(&mut self, factor: f32) {
        self.fit = false;
        self.scale = (self.shown * factor).clamp(0.02, 32.0);
    }
}

pub struct ImageTab {
    /// nog naar de GPU te sturen pixels
    pending: Option<media::Pixels>,
    tex: Option<egui::TextureHandle>,
    pub w: u32,
    pub h: u32,
    pub format: &'static str,
    pub bytes: u64,
    pub zoom: Zoom,
}

impl ImageTab {
    pub fn load(path: &Path) -> Result<ImageTab, String> {
        let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
        let p = media::decode(&bytes)?;
        Ok(ImageTab { w: p.w, h: p.h, format: p.format, bytes: bytes.len() as u64, pending: Some(p), tex: None, zoom: Zoom::default() })
    }

    /// "800 × 600 · PNG · 34,5 KB"
    pub fn info(&self) -> String {
        format!("{} × {} · {} · {}", self.w, self.h, self.format, media::human_size(self.bytes))
    }
}

/// Voorbeeld van Markdown of SVG (cache per tab).
#[derive(Default)]
pub struct Preview {
    /// (rev, blokken)
    md: Option<(u64, Arc<Vec<Block>>)>,
    svg_key: u64,
    svg_tex: Option<egui::TextureHandle>,
    /// natuurlijke grootte van de SVG
    svg_size: (f32, f32),
    svg_err: Option<String>,
    svg_at: Option<Instant>,
    svg_zoom: Zoom,
}

#[cfg(test)]
impl Preview {
    pub fn svg_ready(&self) -> bool {
        self.svg_tex.is_some() && self.svg_err.is_none()
    }
    pub fn md_blocks(&self) -> usize {
        self.md.as_ref().map(|m| m.1.len()).unwrap_or(0)
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Text,
    Image,
    Markdown,
    Svg,
}

pub fn kind_of(t: &Tab) -> Kind {
    if t.image.is_some() {
        Kind::Image
    } else if t.lang == Lang::Markdown {
        Kind::Markdown
    } else if t.path.as_deref().map(media::is_svg).unwrap_or(false) {
        Kind::Svg
    } else {
        Kind::Text
    }
}

fn tex_opts() -> egui::TextureOptions {
    // vergroot met scherpe pixels (zoals PhpStorm), verkleind vloeiend
    egui::TextureOptions {
        magnification: egui::TextureFilter::Nearest,
        minification: egui::TextureFilter::Linear,
        mipmap_mode: Some(egui::TextureFilter::Linear),
        ..egui::TextureOptions::LINEAR
    }
}

fn to_texture(ctx: &egui::Context, name: String, p: &media::Pixels) -> egui::TextureHandle {
    let img = egui::ColorImage::from_rgba_unmultiplied([p.w as usize, p.h as usize], &p.rgba);
    ctx.load_texture(name, img, tex_opts())
}

/// Schaal waarbij `size` past in `avail` (met wat rand). Zonder `upscale` nooit groter dan 100%.
fn fit_scale(avail: Vec2, size: Vec2, upscale: bool) -> f32 {
    let s = ((avail.x - 32.0) / size.x.max(1.0)).min((avail.y - 32.0) / size.y.max(1.0)).max(0.01);
    if upscale {
        s
    } else {
        s.min(1.0)
    }
}

/// Ruitjespatroon achter doorzichtige delen, uitgelijnd op `origin`.
fn checker(p: &egui::Painter, area: Rect, origin: Pos2) {
    if !area.is_positive() {
        return;
    }
    let t = 8.0;
    p.rect_filled(area, 0.0, th().panel_dark);
    let x0 = ((area.left() - origin.x) / t).floor() as i64;
    let y0 = ((area.top() - origin.y) / t).floor() as i64;
    let x1 = ((area.right() - origin.x) / t).ceil() as i64;
    let y1 = ((area.bottom() - origin.y) / t).ceil() as i64;
    let mut shapes = Vec::new();
    for y in y0..y1 {
        for x in x0..x1 {
            if (x + y).rem_euclid(2) == 0 {
                let r = Rect::from_min_size(pos2(origin.x + x as f32 * t, origin.y + y as f32 * t), vec2(t, t)).intersect(area);
                shapes.push(Shape::rect_filled(r, 0.0, th().widget));
            }
        }
    }
    p.extend(shapes);
}

/// Toont `tex` gecentreerd op ruitjes. `size` is de grootte in punten bij 100%.
/// Ctrl+scrollwiel zoomt. Geeft het gebied van de viewer terug.
fn zoom_view(ui: &mut egui::Ui, id: Id, tex: &egui::TextureHandle, size: Vec2, zoom: &mut Zoom, upscale: bool) -> Rect {
    let area = ui.available_rect_before_wrap();
    let fit = fit_scale(area.size(), size, upscale);
    if ui.rect_contains_pointer(area) {
        let d = ui.input(|i| i.zoom_delta());
        if (d - 1.0).abs() > 0.001 {
            zoom.fit = false;
            zoom.scale = ((if zoom.fit { fit } else { zoom.scale }) * d).clamp(0.02, 32.0);
        }
    }
    let scale = if zoom.fit { fit } else { zoom.scale };
    zoom.shown = scale;
    let disp = size * scale;
    egui::ScrollArea::both().id_source(id).auto_shrink([false, false]).show(ui, |ui| {
        let inner = vec2(disp.x.max(ui.available_width()), disp.y.max(ui.available_height()));
        let (rect, _) = ui.allocate_exact_size(inner, Sense::hover());
        let img = Rect::from_center_size(rect.center(), disp);
        let img = Rect::from_min_size(img.min.round(), img.size());
        checker(ui.painter(), img.intersect(ui.clip_rect()), img.min);
        ui.painter().image(tex.id(), img, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
        ui.painter().rect_stroke(img.expand(0.5), 0.0, Stroke::new(1.0_f32, th().border));
    });
    area
}

/// Knoppen −, +, 1:1, Passend en het zoompercentage.
fn zoom_buttons(ui: &mut egui::Ui, zoom: &mut Zoom) {
    if ui.small_button("−").on_hover_text("Uitzoomen (Ctrl+- of Ctrl+scrollwiel)").clicked() {
        zoom.step(1.0 / 1.25);
    }
    if ui.small_button("+").on_hover_text("Inzoomen (Ctrl+=)").clicked() {
        zoom.step(1.25);
    }
    if ui.small_button("1:1").on_hover_text("Ware grootte (Ctrl+0)").clicked() {
        *zoom = Zoom { fit: false, scale: 1.0, ..*zoom };
    }
    if ui.selectable_label(zoom.fit, "Passend").clicked() {
        zoom.fit = true;
    }
    ui.label(RichText::new(format!("{:.0}%", zoom.shown * 100.0)).small().color(th().text_dim));
}

/// Taal van een codeblok (```php enz.) voor de kleuren.
fn fence_lang(name: &str) -> Lang {
    let ext = match name.to_ascii_lowercase().as_str() {
        "rust" => "rs".to_string(),
        "python" => "py".into(),
        "javascript" | "node" => "js".into(),
        "typescript" => "ts".into(),
        "bash" | "shell" | "console" | "powershell" | "bat" => "sh".into(),
        "markdown" => "md".into(),
        "c++" => "cpp".into(),
        "csharp" | "c#" => "cs".into(),
        other => other.to_string(),
    };
    Lang::from_path(Path::new(&format!("x.{ext}")))
}

impl SuosStorm {
    /// Ctrl+= / Ctrl+- / Ctrl+0 op een afbeelding of SVG-voorbeeld. `false` als de actieve tab dat niet is.
    pub(super) fn image_zoom(&mut self, a: Action) -> bool {
        let Some(t) = self.tabs.get_mut(self.active) else { return false };
        let kind = kind_of(t);
        let zoom = match kind {
            Kind::Image => match t.image.as_mut() {
                Some(i) => &mut i.zoom,
                None => return false,
            },
            Kind::Svg if t.view == View::Preview => &mut t.preview.svg_zoom,
            _ => return false,
        };
        match a {
            Action::ZoomIn => zoom.step(1.25),
            Action::ZoomOut => zoom.step(1.0 / 1.25),
            _ => *zoom = Zoom { fit: false, scale: 1.0, ..*zoom },
        }
        true
    }

    pub(super) fn image_ui(&mut self, ui: &mut egui::Ui, idx: usize) {
        let ctx = ui.ctx().clone();
        let ppp = ctx.pixels_per_point();
        let Some(t) = self.tabs.get_mut(idx) else { return };
        let uid = t.uid;
        let Some(img) = t.image.as_mut() else { return };
        if let Some(p) = img.pending.take() {
            img.tex = Some(to_texture(&ctx, format!("suos_img_{uid}"), &p));
        }
        egui::Frame::none().fill(th().panel_dark).inner_margin(Margin::symmetric(8.0, 3.0)).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                ui.label(RichText::new(img.info()).small().color(th().text));
                ui.separator();
                zoom_buttons(ui, &mut img.zoom);
            });
        });
        let mut rect = None;
        if let Some(tex) = img.tex.clone() {
            rect = Some(zoom_view(ui, Id::new("suos_img_view").with(uid), &tex, vec2(img.w as f32, img.h as f32) / ppp, &mut img.zoom, false));
        }
        if rect.is_some() {
            self.zoom_rect = rect;
        }
    }

    /// Markdown of SVG: werkbalk en daaronder editor, voorbeeld of beide naast elkaar.
    pub(super) fn preview_split_ui(&mut self, ui: &mut egui::Ui, idx: usize) {
        let kind = kind_of(&self.tabs[idx]);
        let mut focus = false;
        {
            let t = &mut self.tabs[idx];
            egui::Frame::none().fill(th().panel_dark).inner_margin(Margin::symmetric(8.0, 3.0)).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    for (v, label) in [(View::Editor, "Editor"), (View::Both, "Editor en voorbeeld"), (View::Preview, "Voorbeeld")] {
                        if ui.selectable_label(t.view == v, RichText::new(label).small()).clicked() {
                            t.view = v;
                            focus = v != View::Preview;
                        }
                    }
                    if kind == Kind::Svg && t.view != View::Editor {
                        ui.separator();
                        let (w, h) = t.preview.svg_size;
                        if w > 0.0 {
                            ui.label(RichText::new(format!("{} × {}", w.round(), h.round())).small().color(th().text_dim));
                        }
                        zoom_buttons(ui, &mut t.preview.svg_zoom);
                    }
                });
            });
        }
        if focus {
            self.focus_editor = true;
        }
        match self.tabs[idx].view {
            View::Editor => self.editor_pane(ui, idx),
            View::Preview => self.preview_ui(ui, idx, kind),
            View::Both => {
                let avail = ui.available_size();
                let w = ((avail.x - 1.0) / 2.0).floor();
                ui.horizontal_top(|ui| {
                    ui.allocate_ui_with_layout(vec2(w, avail.y), egui::Layout::top_down(Align::Min), |ui| {
                        ui.set_width(w);
                        ui.set_height(avail.y);
                        self.editor_pane(ui, idx);
                    });
                    let (r, _) = ui.allocate_exact_size(vec2(1.0, avail.y), Sense::hover());
                    ui.painter().rect_filled(r, 0.0, th().separator);
                    let w2 = avail.x - w - 1.0;
                    ui.allocate_ui_with_layout(vec2(w2, avail.y), egui::Layout::top_down(Align::Min), |ui| {
                        ui.set_width(w2);
                        ui.set_height(avail.y);
                        self.preview_ui(ui, idx, kind);
                    });
                });
            }
        }
    }

    fn preview_ui(&mut self, ui: &mut egui::Ui, idx: usize, kind: Kind) {
        match kind {
            Kind::Svg => self.svg_preview_ui(ui, idx),
            Kind::Markdown => self.md_preview_ui(ui, idx),
            _ => {}
        }
    }

    fn svg_preview_ui(&mut self, ui: &mut egui::Ui, idx: usize) {
        let ctx = ui.ctx().clone();
        let ppp = ctx.pixels_per_point();
        let avail = ui.available_size();
        let t = &mut self.tabs[idx];
        let uid = t.uid;
        let dir = t.path.as_deref().and_then(Path::parent).map(Path::to_path_buf);
        let pv = &mut t.preview;
        // zo veel pixels tekenen als er op het scherm komen (in stappen, zodat zoomen niet elke keer opnieuw tekent)
        let nat = vec2(pv.svg_size.0.max(1.0), pv.svg_size.1.max(1.0));
        let scale = if pv.svg_zoom.fit || pv.svg_size.0 <= 0.0 { fit_scale(avail, nat, true) } else { pv.svg_zoom.scale };
        let side = if pv.svg_size.0 > 0.0 { nat.x.max(nat.y) * scale } else { avail.x.max(avail.y) };
        let target = (((side * ppp).clamp(16.0, 4096.0) / 64.0).ceil() as u32) * 64;
        let key = hash_of(&(&t.text, target));
        if key != pv.svg_key {
            let since = pv.svg_at.map(|a| a.elapsed()).unwrap_or(Duration::from_secs(1));
            if since < Duration::from_millis(150) {
                ctx.request_repaint_after(Duration::from_millis(150) - since);
            } else {
                pv.svg_at = Some(Instant::now());
                pv.svg_key = key;
                match media::render_svg(&t.text, dir.as_deref(), target) {
                    Ok((p, natural)) => {
                        let first = pv.svg_size.0 <= 0.0;
                        pv.svg_tex = Some(to_texture(&ctx, format!("suos_svg_{uid}"), &p));
                        pv.svg_size = natural;
                        pv.svg_err = None;
                        if first {
                            ctx.request_repaint();
                        }
                    }
                    Err(e) => pv.svg_err = Some(e),
                }
            }
        }
        if let Some(e) = &pv.svg_err {
            egui::Frame::none().fill(th().panel_dark).inner_margin(Margin::symmetric(8.0, 3.0)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new(e).small().color(th().err));
            });
        }
        let mut rect = None;
        match pv.svg_tex.clone() {
            Some(tex) => {
                let size = vec2(pv.svg_size.0, pv.svg_size.1);
                rect = Some(zoom_view(ui, Id::new("suos_svg_view").with(uid), &tex, size, &mut pv.svg_zoom, true));
            }
            None => {
                ui.add_space(20.0);
                ui.vertical_centered(|ui| ui.label(RichText::new("Geen voorbeeld").color(th().text_dim)));
            }
        }
        if rect.is_some() {
            self.zoom_rect = rect;
        }
    }

    fn md_preview_ui(&mut self, ui: &mut egui::Ui, idx: usize) {
        let ctx = ui.ctx().clone();
        let t = &mut self.tabs[idx];
        let uid = t.uid;
        if t.preview.md.as_ref().map(|m| m.0) != Some(t.rev) {
            t.preview.md = Some((t.rev, Arc::new(markdown::parse(&t.text))));
        }
        let blocks = t.preview.md.as_ref().map(|m| m.1.clone()).unwrap_or_default();
        let dir = t.path.as_deref().and_then(Path::parent).map(Path::to_path_buf);
        let mut clicked: Option<String> = None;
        let mut r = MdRender { imgs: &mut self.md_images, dir: dir.as_deref(), clicked: &mut clicked, ctx: &ctx };
        egui::ScrollArea::vertical().id_source(("md_preview", uid)).auto_shrink([false, false]).show(ui, |ui| {
            egui::Frame::none().inner_margin(Margin::symmetric(20.0, 14.0)).show(ui, |ui| {
                ui.set_max_width(860.0);
                ui.spacing_mut().item_spacing = vec2(6.0, 4.0);
                r.blocks(ui, &blocks, th().text);
            });
        });
        if let Some(url) = clicked {
            self.open_link(&ctx, dir.as_deref(), &url);
        }
    }

    /// Link uit het voorbeeld: web in de browser, een bestand in de editor.
    pub(crate) fn open_link(&mut self, ctx: &egui::Context, dir: Option<&Path>, url: &str) {
        if url.starts_with("http://") || url.starts_with("https://") || url.starts_with("mailto:") {
            ctx.open_url(egui::OpenUrl::new_tab(url));
            return;
        }
        let file = url.split('#').next().unwrap_or("").replace("%20", " ");
        if file.is_empty() || file.contains("://") {
            return;
        }
        if crate::project::is_network_path(Path::new(&file)) {
            self.set_status(format!("Link naar een netwerkpad niet geopend: {file}"), true);
            return;
        }
        let p = match dir {
            Some(d) => d.join(&file),
            None => PathBuf::from(&file),
        };
        if p.is_file() {
            self.open_file(&p, None);
        } else {
            self.set_status(format!("Niet gevonden: {}", p.display()), true);
        }
    }
}

/// Tekent Markdown-blokken.
pub(crate) struct MdRender<'a> {
    pub(crate) imgs: &'a mut HashMap<PathBuf, Option<egui::TextureHandle>>,
    pub(crate) dir: Option<&'a Path>,
    pub(crate) clicked: &'a mut Option<String>,
    pub(crate) ctx: &'a egui::Context,
}

const MD_SIZE: f32 = 14.0;

impl MdRender<'_> {
    pub(crate) fn blocks(&mut self, ui: &mut egui::Ui, blocks: &[Block], color: Color32) {
        for (k, b) in blocks.iter().enumerate() {
            ui.push_id(k, |ui| self.block(ui, b, color));
            ui.add_space(8.0);
        }
    }

    fn block(&mut self, ui: &mut egui::Ui, b: &Block, color: Color32) {
        match b {
            Block::Heading(n, spans) => {
                let size = [26.0, 21.0, 18.0, 16.0, 14.0, 13.0][(*n as usize).clamp(1, 6) - 1];
                ui.add_space(if *n <= 2 { 6.0 } else { 2.0 });
                self.spans(ui, spans, size, th().heading, true);
                if *n <= 2 {
                    ui.add_space(2.0);
                    let r = ui.available_rect_before_wrap();
                    ui.painter().hline(r.x_range(), r.top(), Stroke::new(1.0_f32, th().separator));
                    ui.add_space(2.0);
                }
            }
            Block::Para(spans) => self.spans(ui, spans, MD_SIZE, color, false),
            Block::Code(lang, code) => {
                egui::Frame::none().fill(th().panel_dark).rounding(4.0).inner_margin(Margin::same(10.0)).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    let job = build_job(code, fence_lang(lang), None, &FontId::monospace(13.0), &[]);
                    egui::ScrollArea::horizontal().auto_shrink([false, true]).show(ui, |ui| {
                        ui.add(egui::Label::new(job).wrap_mode(egui::TextWrapMode::Extend));
                    });
                });
            }
            Block::Quote(inner) => {
                let r = ui
                    .horizontal_top(|ui| {
                        ui.add_space(14.0);
                        ui.vertical(|ui| self.blocks(ui, inner, th().text_dim));
                    })
                    .response
                    .rect;
                let bar = Rect::from_min_size(r.min + vec2(2.0, 0.0), vec2(3.0, (r.height() - 8.0).max(4.0)));
                ui.painter().rect_filled(bar, 1.0, th().accent2);
            }
            Block::List(items) => {
                // nummering per niveau
                let mut counters: Vec<Option<u64>> = Vec::new();
                for (k, it) in items.iter().enumerate() {
                    counters.truncate(it.depth + 1);
                    while counters.len() <= it.depth {
                        counters.push(None);
                    }
                    let marker = match (it.task, it.number) {
                        (Some(_), _) => String::new(),
                        (None, Some(n)) => {
                            let c = counters[it.depth].map(|c| c + 1).unwrap_or(n);
                            counters[it.depth] = Some(c);
                            format!("{c}.")
                        }
                        (None, None) => if it.depth % 2 == 0 { "•" } else { "–" }.to_string(),
                    };
                    ui.push_id(k, |ui| {
                        ui.horizontal_top(|ui| {
                            ui.add_space(4.0 + it.depth as f32 * 20.0);
                            if let Some(mut done) = it.task {
                                ui.add_enabled(false, egui::Checkbox::without_text(&mut done));
                            } else {
                                ui.label(RichText::new(marker).size(MD_SIZE).color(th().accent));
                            }
                            ui.vertical(|ui| self.spans(ui, &it.text, MD_SIZE, color, false));
                        });
                    });
                }
            }
            Block::Rule => {
                ui.add_space(2.0);
                ui.separator();
            }
            Block::Table { head, rows, .. } => {
                egui::ScrollArea::horizontal().auto_shrink([false, true]).show(ui, |ui| {
                    egui::Grid::new("md_table").striped(true).spacing([18.0, 6.0]).show(ui, |ui| {
                        for (k, h) in head.iter().enumerate() {
                            ui.push_id(("h", k), |ui| self.spans(ui, h, MD_SIZE, th().heading, true));
                        }
                        ui.end_row();
                        for (r, row) in rows.iter().enumerate() {
                            for (k, c) in row.iter().enumerate() {
                                ui.push_id((r, k), |ui| self.spans(ui, c, MD_SIZE, color, false));
                            }
                            ui.end_row();
                        }
                    });
                });
            }
        }
    }

    fn spans(&mut self, ui: &mut egui::Ui, spans: &[Span], size: f32, color: Color32, strong: bool) {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, 2.0);
            for sp in spans {
                if sp.image {
                    self.image(ui, sp);
                    continue;
                }
                for (k, part) in sp.text.split('\n').enumerate() {
                    if k > 0 {
                        ui.end_row();
                    }
                    if part.is_empty() {
                        continue;
                    }
                    let mut rt = RichText::new(part).size(size).color(color);
                    if strong || sp.bold {
                        rt = rt.strong().color(th().heading);
                    }
                    if sp.italic {
                        rt = rt.italics();
                    }
                    if sp.strike {
                        rt = rt.strikethrough();
                    }
                    if sp.code {
                        rt = rt.code().color(th().string);
                    }
                    match &sp.link {
                        Some(url) => {
                            let r = ui.add(egui::Label::new(rt.color(th().accent).underline()).sense(Sense::click())).on_hover_text(url);
                            if r.hovered() {
                                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                            }
                            if r.clicked() {
                                *self.clicked = Some(url.clone());
                            }
                        }
                        None => {
                            ui.label(rt);
                        }
                    }
                }
            }
        });
    }

    /// Lokale afbeelding tonen; een afbeelding van het web als link.
    fn image(&mut self, ui: &mut egui::Ui, sp: &Span) {
        let url = sp.link.clone().unwrap_or_default();
        // geen netwerkpaden (\\server\share): Windows zou er je inlog-hash heen sturen
        let local = !url.contains("://") && !url.is_empty() && !crate::project::is_network_path(Path::new(&url));
        let path = self.dir.map(|d| d.join(url.split(['?', '#']).next().unwrap_or("").replace("%20", " ")));
        let tex = match path.filter(|_| local) {
            Some(p) => {
                let ctx = self.ctx;
                self.imgs
                    .entry(p.clone())
                    .or_insert_with(|| {
                        let pix = if media::is_svg(&p) {
                            std::fs::read_to_string(&p).ok().and_then(|s| media::render_svg(&s, p.parent(), 512).ok()).map(|x| x.0)
                        } else {
                            std::fs::read(&p).ok().and_then(|b| media::decode(&b).ok())
                        };
                        pix.map(|px| to_texture(ctx, format!("suos_md_{}", p.display()), &px))
                    })
                    .clone()
            }
            None => None,
        };
        match tex {
            Some(t) => {
                let ppp = ui.ctx().pixels_per_point();
                let mut size = t.size_vec2() / ppp;
                let maxw = ui.available_width().max(40.0);
                if size.x > maxw {
                    size *= maxw / size.x;
                }
                ui.add(egui::Image::new(&t).fit_to_exact_size(size)).on_hover_text(&sp.text);
            }
            None => {
                let r = ui.add(egui::Label::new(RichText::new(format!("[afbeelding: {}]", sp.text)).size(MD_SIZE).color(th().accent)).sense(Sense::click()));
                if r.clicked() && !url.is_empty() {
                    *self.clicked = Some(url);
                }
            }
        }
    }
}
