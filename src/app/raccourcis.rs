use super::*;
use egui::{Ui, ViewportCommand as Cmd};

impl TamagotchiApp {
    fn taille_rapide(&mut self, ui: &mut Ui) {
        let mut change = ui
            .checkbox(&mut self.screen_only, self.i18n.t("prefs.only"))
            .changed();
        if self.screen_only {
            ui.small(self.lcd_resolution());
            ui.horizontal_wrapped(|ui| {
                for n in 1..=4 {
                    change |= ui
                        .selectable_value(&mut self.screen_scale, n, format!("{n}×"))
                        .changed();
                }
            });
        } else {
            ui.horizontal_wrapped(|ui| {
                for delta in [-0.25, 0.25] {
                    let z = (self.zoom_jeu + delta).clamp(0.5, 3.);
                    if ui
                        .add_enabled(
                            z != self.zoom_jeu,
                            egui::Button::new(if delta < 0. { "−25 %" } else { "+25 %" }),
                        )
                        .clicked()
                    {
                        self.zoom_jeu = z;
                        change = true;
                    }
                }
                ui.label(format!("{:.0} %", self.zoom_jeu * 100.));
            });
            if ui.button(self.i18n.t("menu.original")).clicked() {
                self.zoom_jeu = 1.;
                change = true;
            }
        }
        if change {
            ui.ctx().send_viewport_cmd(Cmd::Maximized(false));
            self.mode_applique = None;
            self.retenir_la_partie();
            ui.close();
        }
    }

    fn reprise_rapide(&mut self, ui: &mut Ui) {
        if self.reprises.points().is_empty() {
            ui.small(self.i18n.t("save.none"));
        }
        for (i, p) in self.reprises.points().iter().enumerate().rev().take(6) {
            let date = p.quand.format(&self.i18n.t("save.date")).to_string();
            if ui.button(date).clicked() {
                let nom = p.fichier.clone();
                self.aller(Onglet::Sauvegardes);
                self.espace.images = false;
                self.espace.apercu = Some(nom.clone());
                self.espace.confirmation = Some((nom, true));
                if let Some(path) = self.reprises.chemin_du_point(i) {
                    let p = &self.reprises.points()[i];
                    self.espace.vues.entry(path.clone()).or_insert_with(|| {
                        parties::Vue::lire(
                            ui.ctx(),
                            &path,
                            p.scene,
                            p.precedente,
                            &self.machine.bus.flash.data,
                            self.machine.edition,
                            self.machine.periph.display.my_lab,
                        )
                    });
                }
                ui.close();
                return;
            }
        }
        if ui.button(self.i18n.t("save.all")).clicked() {
            self.aller(Onglet::Sauvegardes);
            ui.close();
        }
        if ui.button(self.i18n.t("save.import")).clicked() {
            self.importer_un_point();
            ui.close();
        }
        if ui.button(self.i18n.t("menu.export")).clicked() {
            self.exporter_l_etat();
            ui.close();
        }
    }

    pub(super) fn menu_jeu(&mut self, ui: &mut Ui) {
        if self.reprises.deces() && ui.button(self.i18n.t("save.rescue")).clicked() {
            self.aller(Onglet::Sauvegardes);
            self.espace.secours = true;
            self.espace.images = false;
            ui.close();
        }
        ui.horizontal_wrapped(|ui| {
            if ui.button(self.i18n.t("nav.home")).clicked() {
                self.aller(Onglet::Accueil);
                ui.close();
            }
            if ui
                .button(self.i18n.t(if self.vitesse == 0. {
                    "home.play"
                } else {
                    "lab.pause"
                }))
                .clicked()
            {
                self.vitesse = if self.vitesse == 0. { 1. } else { 0. };
                self.veille = Default::default();
                self.ancre_allure = None;
                ui.close();
            }
        });
        ui.separator();
        ui.collapsing(self.i18n.t("menu.size"), |ui| self.taille_rapide(ui));
        ui.collapsing(self.i18n.t("save.moment"), |ui| self.reprise_rapide(ui));
        if ui.button(self.i18n.t("save.take")).clicked() {
            self.poser_un_point();
            ui.close();
        }
        ui.collapsing(self.i18n.t("menu.game"), |ui| {
            for n in self.emplacements.clone() {
                if ui
                    .selectable_label(n == self.emplacement_choisi, &n)
                    .clicked()
                {
                    if n != self.emplacement_choisi {
                        self.ouvrir_emplacement(n);
                    }
                    ui.close();
                }
            }
            for (cle, but) in [
                ("home.new", ButDeLaSaisie::PartieNeuve),
                ("save.dup", ButDeLaSaisie::EnregistrerSous),
                ("save.rename", ButDeLaSaisie::Renommer),
            ] {
                if ui.button(self.i18n.t(cle)).clicked() {
                    self.aller(Onglet::Sauvegardes);
                    self.but_de_la_saisie = but;
                    self.saisie_sauvegarde = Some(if but == ButDeLaSaisie::Renommer {
                        self.emplacement_choisi.clone()
                    } else {
                        self.nom_de_partie_libre()
                    });
                    ui.close();
                }
            }
        });
        ui.horizontal_wrapped(|ui| {
            for (cle, onglet) in [
                ("nav.saves", Onglet::Sauvegardes),
                ("nav.look", Onglet::Personnalisation),
                ("nav.bonus", Onglet::Bonus),
                ("nav.prefs", Onglet::Console),
                ("nav.controls", Onglet::Commandes),
            ] {
                if ui.button(self.i18n.t(cle)).clicked() {
                    self.aller(onglet);
                    ui.close();
                }
            }
        });
        ui.separator();
        if ui
            .checkbox(&mut self.audio.enabled, self.i18n.t("prefs.audio"))
            .changed()
        {
            self.retenir_la_partie();
        }
        if ui
            .checkbox(&mut self.toujours_devant, self.i18n.t("prefs.top"))
            .changed()
        {
            self.mode_applique = None;
            self.retenir_la_partie();
            ui.close();
        }
        ui.collapsing(self.i18n.t("prefs.capture"), |ui| {
            self.dessiner_captures(ui)
        });
        if self.machine.periph.display.my_lab {
            ui.collapsing(self.i18n.t("menu.sd"), |ui| self.my_lab_sd_controls(ui));
        }
        ui.collapsing(self.i18n.t("menu.controls"), |ui| {
            self.bouton_machines(ui);
            if ui.button(self.i18n.t("nav.uart")).clicked() {
                self.aller(Onglet::Uart);
                ui.close();
            }
            if ui.button(self.i18n.t("nav.more")).clicked() {
                self.aller(Onglet::Outils);
                ui.close();
            }
            ui.horizontal_wrapped(|ui| {
                for l in [Language::Fr, Language::En, Language::Zh] {
                    if ui
                        .selectable_label(self.i18n.language() == l, l.sigle())
                        .clicked()
                    {
                        self.changer_langue(l);
                    }
                }
            });
        });
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            if ui.button(self.i18n.t("menu.min")).clicked() {
                ui.ctx().send_viewport_cmd(Cmd::Minimized(true));
                ui.close();
            }
            if ui.button(self.i18n.t("menu.close")).clicked() {
                ui.ctx().send_viewport_cmd(Cmd::Close);
            }
        });
    }
}
