//! Debuggen in de browser (Chrome/Edge/Chromium/Brave via het DevTools Protocol) en
//! van Python (debugpy). UI-deel van `SuosStorm`; de protocollen zitten in `cdp.rs`
//! en `dap.rs`.

use super::*;

impl SuosStorm {
    /// Start een browser met de debugpoort open en koppelt de debugger eraan.
    pub(crate) fn start_browser_debug(&mut self) {
        if self.dbg.session() {
            self.set_status("Er loopt al een debugsessie — stop die eerst (Ctrl+F2)", true);
            return;
        }
        let Some(exe) = cdp::find_browser() else {
            self.set_status("Geen Chrome, Edge, Chromium of Brave gevonden", true);
            return;
        };
        let url = self.persist.browser_url.trim().to_string();
        if url.is_empty() {
            self.browser_dlg = true;
            return;
        }
        self.sync_debug_settings();
        let port = cdp::free_port();
        match cdp::launch_browser(&exe, port, &url) {
            Ok(_) => {
                self.dbg.connected_once = false;
                self.dbg.attach_browser(port, Duration::from_secs(20));
                self.persist.show_bottom = true;
                self.bottom = Bottom::Debug;
                self.set_status(format!("Browser gestart voor {url}"), false);
            }
            Err(e) => self.set_status(format!("Browser starten mislukt: {e}"), true),
        }
    }

    /// Venster met het adres en de webmap voor browserdebuggen.
    pub(crate) fn browser_debug_ui(&mut self, ctx: &egui::Context) {
        if !self.browser_dlg {
            return;
        }
        let mut open = true;
        let mut start = false;
        egui::Window::new("Debuggen in de browser")
            .id(Id::new("browser_dbg"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(460.0)
            .frame(egui::Frame::window(&ctx.style()).fill(th().panel).inner_margin(Margin::same(12.0)))
            .show(ctx, |ui| {
                egui::Grid::new("browser_grid").num_columns(2).spacing([12.0, 8.0]).show(ui, |ui| {
                    ui.label("Adres");
                    ui.add(egui::TextEdit::singleline(&mut self.persist.browser_url).desired_width(300.0).hint_text("http://localhost:5173"));
                    ui.end_row();
                    ui.label("Webmap");
                    ui.add(egui::TextEdit::singleline(&mut self.persist.browser_web_root).desired_width(300.0).hint_text("(projectmap)"))
                        .on_hover_text("De map in het project die de webserver op / serveert, bijv. public of dist. Nodig voor scripts zonder source map.");
                    ui.end_row();
                });
                ui.add_space(4.0);
                ui.label(
                    RichText::new("SuosStorm start de browser met een eigen profiel. Breakpoints in je bronbestanden (ook TypeScript of Vue via source maps) werken na het laden van de pagina; herlaad de pagina voor code die bij het laden draait.")
                        .small()
                        .color(th().text_dim),
                );
                ui.add_space(6.0);
                if ui.button(RichText::new("▶ Starten").strong()).clicked() {
                    start = true;
                }
            });
        if start {
            self.browser_dlg = false;
            self.start_browser_debug();
        } else if !open {
            self.browser_dlg = false;
        }
    }

    /// Shift+F9 in een .py-bestand.
    pub(crate) fn debug_python(&mut self, ctx: &egui::Context, path: &Path) {
        let Some(py) = dap::find_python() else {
            self.set_status("Python niet gevonden in PATH", true);
            return;
        };
        if self.tabs[self.active].dirty && !self.save_tab(self.active, false) {
            return;
        }
        self.sync_debug_settings();
        if let Some(j) = &self.term.job {
            j.kill();
            self.term.job = None;
        }
        if let Some(parent) = path.parent() {
            self.term.cwd = parent.to_path_buf();
        }
        self.dbg.connected_once = false;
        self.persist.show_bottom = true;
        self.bottom = Bottom::Debug;
        self.dbg_run = None;
        let port = cdp::free_port();
        self.term_run(dap::python_debug_command(&py, path, port), ctx);
        self.dbg.attach_python(port, Duration::from_secs(15));
    }
}
