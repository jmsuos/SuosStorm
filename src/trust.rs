//! Vertrouwen per projectmap ("beperkte modus").
//!
//! Een map die je nog niet vertrouwt kan code bevatten die vanzelf zou draaien:
//! `.git/config` (`core.fsmonitor`, filters) bij `git status`, en taalservers die
//! `build.rs`, proc-macro's, `node_modules/typescript` of een `node.bat` uit de map
//! uitvoeren. Tot je de map vertrouwt staan git, de taalservers en Claude Code
//! daarom uit en toont SuosStorm een balk met de vraag.

use super::*;

impl SuosStorm {
    /// Vertrouw je het geopende project? Zonder project: ja (losse bestanden).
    pub(crate) fn project_trusted(&self) -> bool {
        match &self.root {
            None => true,
            Some(r) => is_trusted(&self.persist.trusted_projects, r),
        }
    }

    /// De map vertrouwen en uitgezette onderdelen starten.
    pub(crate) fn trust_project(&mut self, ctx: &egui::Context) {
        let Some(root) = self.root.clone() else { return };
        if !self.project_trusted() {
            self.persist.trusted_projects.push(root);
        }
        self.trust_hidden = false;
        self.sync_lsp_enabled();
        self.git.checked_root = false;
        self.git_refresh(ctx);
        self.set_status("Project vertrouwd: git, taalservers en Claude Code staan aan", false);
    }

    /// Taalservers volgen de instelling én het vertrouwen in het project.
    pub(crate) fn sync_lsp_enabled(&mut self) {
        let want = self.persist.lsp_enabled && self.project_trusted();
        if self.lsp.enabled != want {
            self.lsp.enabled = want;
            if !want {
                self.lsp.shutdown_all();
                self.lsp_comp = None;
            }
            for t in &mut self.tabs {
                t.lsp_path = None;
            }
        }
    }

    /// Eenmalig: projecten die je al eerder opende gelden als vertrouwd.
    pub(crate) fn migrate_trust(&mut self) {
        if self.persist.trust_migrated {
            return;
        }
        self.persist.trust_migrated = true;
        let mut known = self.persist.recent_projects.clone();
        known.extend(self.persist.last_project.clone());
        for p in known {
            if !is_trusted(&self.persist.trusted_projects, &p) {
                self.persist.trusted_projects.push(p);
            }
        }
    }

    /// Balk onder het menu zolang het project niet vertrouwd is.
    pub(crate) fn trust_ui(&mut self, ctx: &egui::Context) {
        if self.project_trusted() || self.trust_hidden {
            return;
        }
        let mut trust = false;
        egui::TopBottomPanel::top("vertrouwen")
            .frame(egui::Frame::none().fill(th().panel_dark).inner_margin(Margin::symmetric(10.0, 6.0)))
            .show(ctx, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new("⚠ Beperkte modus").color(th().warn).strong());
                    ui.label(
                        RichText::new(
                            "Git, taalservers en Claude Code staan uit: een onbekend project kan via .git/config of de taalserver vanzelf code uitvoeren. Vertrouw je dit project?",
                        )
                        .color(th().text),
                    );
                    if ui.button("Project vertrouwen").clicked() {
                        trust = true;
                    }
                    if ui.button("Beperkt laten").clicked() {
                        self.trust_hidden = true;
                    }
                });
            });
        if trust {
            self.trust_project(ctx);
        }
    }
}

/// Staat `root` (of een map erboven) in de lijst met vertrouwde projecten?
pub(crate) fn is_trusted(list: &[PathBuf], root: &Path) -> bool {
    let key = git::path_key(root);
    list.iter().any(|t| {
        let t = git::path_key(t);
        let t = t.trim_end_matches('\\');
        !t.is_empty() && (key.trim_end_matches('\\') == t || key.strip_prefix(t).is_some_and(|rest| rest.starts_with('\\')))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trusted_paths() {
        let list = vec![PathBuf::from("/home/a/werk")];
        assert!(is_trusted(&list, Path::new("/home/a/werk")));
        assert!(is_trusted(&list, Path::new("/home/a/werk/sub")));
        assert!(!is_trusted(&list, Path::new("/home/a/werkmap")));
        assert!(!is_trusted(&list, Path::new("/home/a")));
        assert!(!is_trusted(&[], Path::new("/home/a")));
    }
}
