use super::*;
use egui::{pos2, vec2, Color32, Rect, Sense, Shape, Stroke, StrokeKind, Ui, ViewportCommand as Cmd};

#[derive(Clone, Copy)]
enum MiniIcone {
    Accueil,
    Pause,
    Lecture,
    Moins,
    Plus,
    EcranSeul,
    SonActif,
    SonCoupe,
    Epingle,
    Reduire,
    Fermer,
}

fn bouton_icone(
    ui: &mut Ui,
    icone: MiniIcone,
    actif: bool,
    danger: bool,
    autorise: bool,
    bulle: &str,
) -> bool {
    let taille = vec2(23., 24.);
    let (rect, rep) = ui.allocate_exact_size(
        taille,
        if autorise { Sense::click() } else { Sense::hover() },
    );
    let survol = autorise && rep.hovered();
    let fond = if !autorise {
        Color32::from_rgb(31, 31, 48)
    } else if danger && survol {
        Color32::from_rgb(138, 46, 62)
    } else if actif {
        Color32::from_rgb(92, 74, 152)
    } else if survol {
        Color32::from_rgb(66, 60, 102)
    } else {
        Color32::from_rgb(44, 42, 68)
    };
    let bord = if actif {
        Stroke::new(1.2_f32, Color32::from_rgb(174, 148, 255))
    } else if danger && survol {
        Stroke::new(1.0_f32, Color32::from_rgb(236, 122, 138))
    } else {
        Stroke::new(1.0_f32, Color32::from_rgb(64, 62, 92))
    };
    let encre = if !autorise {
        Color32::from_rgb(106, 104, 132)
    } else if danger && survol {
        Color32::WHITE
    } else if actif {
        Color32::from_rgb(245, 242, 255)
    } else {
        Color32::from_rgb(218, 216, 240)
    };

    let p = ui.painter();
    p.rect_filled(rect, 7., fond);
    p.rect_stroke(rect, 7., bord, StrokeKind::Inside);

    let c = rect.center();
    let s = Stroke::new(1.6_f32, encre);
    let xy = |dx: f32, dy: f32| pos2(c.x + dx, c.y + dy);

    match icone {
        MiniIcone::Accueil => {
            // Petite maison (toit + murs)
            p.line_segment([xy(-6., 0.), xy(0., -5.5)], s);
            p.line_segment([xy(0., -5.5), xy(6., 0.)], s);
            p.line_segment([xy(-4.5, -1.), xy(-4.5, 5.5)], s);
            p.line_segment([xy(4.5, -1.), xy(4.5, 5.5)], s);
            p.line_segment([xy(-4.5, 5.5), xy(4.5, 5.5)], s);
        }
        MiniIcone::Pause => {
            p.rect_filled(Rect::from_center_size(xy(-2.5, 0.), vec2(2.6, 10.)), 1., encre);
            p.rect_filled(Rect::from_center_size(xy(2.5, 0.), vec2(2.6, 10.)), 1., encre);
        }
        MiniIcone::Lecture => {
            p.add(Shape::convex_polygon(
                vec![xy(-3.5, -5.2), xy(5.2, 0.), xy(-3.5, 5.2)],
                encre,
                Stroke::NONE,
            ));
        }
        MiniIcone::Moins => {
            p.line_segment([xy(-4.5, 0.), xy(4.5, 0.)], Stroke::new(1.9_f32, encre));
        }
        MiniIcone::Plus => {
            p.line_segment([xy(-4.5, 0.), xy(4.5, 0.)], Stroke::new(1.9_f32, encre));
            p.line_segment([xy(0., -4.5), xy(0., 4.5)], Stroke::new(1.9_f32, encre));
        }
        MiniIcone::EcranSeul => {
            // Cadre ecran LCD carre + coins
            p.rect_stroke(
                Rect::from_center_size(c, vec2(11., 9.5)),
                2.,
                s,
                StrokeKind::Middle,
            );
            p.rect_filled(Rect::from_center_size(c, vec2(5., 4.)), 1., encre);
        }
        MiniIcone::SonActif | MiniIcone::SonCoupe => {
            // Haut-parleur
            p.add(Shape::convex_polygon(
                vec![
                    xy(-6., -2.2),
                    xy(-3., -2.2),
                    xy(0.5, -5.2),
                    xy(0.5, 5.2),
                    xy(-3., 2.2),
                    xy(-6., 2.2),
                ],
                encre,
                Stroke::NONE,
            ));
            if matches!(icone, MiniIcone::SonActif) {
                p.line_segment([xy(3., -2.6), xy(4.2, 0.)], Stroke::new(1.4_f32, encre));
                p.line_segment([xy(4.2, 0.), xy(3., 2.6)], Stroke::new(1.4_f32, encre));
                p.line_segment([xy(5.2, -4.4), xy(6.6, 0.)], Stroke::new(1.3_f32, encre));
                p.line_segment([xy(6.6, 0.), xy(5.2, 4.4)], Stroke::new(1.3_f32, encre));
            } else {
                let rs = Stroke::new(1.6_f32, Color32::from_rgb(242, 118, 134));
                p.line_segment([xy(2.5, -3.2), xy(6.8, 3.2)], rs);
                p.line_segment([xy(6.8, -3.2), xy(2.5, 3.2)], rs);
            }
        }
        MiniIcone::Epingle => {
            // Punaise stylisee
            p.line_segment([xy(-3.8, -4.8), xy(3.8, -4.8)], s);
            p.line_segment([xy(-2.6, -4.5), xy(-2.6, 0.2)], s);
            p.line_segment([xy(2.6, -4.5), xy(2.6, 0.2)], s);
            p.line_segment([xy(-4.6, 0.4), xy(4.6, 0.4)], s);
            p.line_segment([xy(0., 0.6), xy(0., 5.6)], s);
        }
        MiniIcone::Reduire => {
            p.line_segment([xy(-4.8, 3.5), xy(4.8, 3.5)], Stroke::new(1.9_f32, encre));
        }
        MiniIcone::Fermer => {
            let cs = Stroke::new(1.8_f32, encre);
            p.line_segment([xy(-4.2, -4.2), xy(4.2, 4.2)], cs);
            p.line_segment([xy(4.2, -4.2), xy(-4.2, 4.2)], cs);
        }
    }

    let rep = rep.on_hover_text(bulle);
    autorise && rep.clicked()
}

fn bouton_langue(ui: &mut Ui, sigle: &str, bulle: &str) -> bool {
    let taille = vec2(27., 24.);
    let (rect, rep) = ui.allocate_exact_size(taille, Sense::click());
    let survol = rep.hovered();
    let fond = if survol {
        Color32::from_rgb(66, 60, 102)
    } else {
        Color32::from_rgb(44, 42, 68)
    };
    let bord = Stroke::new(1.0_f32, Color32::from_rgb(64, 62, 92));
    let encre = Color32::from_rgb(228, 224, 248);

    let p = ui.painter();
    p.rect_filled(rect, 7., fond);
    p.rect_stroke(rect, 7., bord, StrokeKind::Inside);
    p.text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        sigle,
        egui::FontId::proportional(10.5),
        encre,
    );
    rep.on_hover_text(bulle).clicked()
}

impl TamagotchiApp {
    /// Barre sticky d'icones en haut du menu contextuel : une seule ligne alignee, toujours visible.
    pub(super) fn barre_menu_jeu(&mut self, ui: &mut Ui) {
        let mut taille_changee = false;
        let etiquette_taille = if self.screen_only {
            format!("{}× ({})", self.screen_scale, self.lcd_resolution())
        } else {
            format!("{:.0} %", self.zoom_jeu * 100.)
        };
        let lbl_home = self.i18n.t("nav.home");
        let lbl_pause = self.i18n.t(if self.vitesse == 0. {
            "home.play"
        } else {
            "lab.pause"
        });
        let lbl_only = self.i18n.t("prefs.only");
        let lbl_audio = self.i18n.t("prefs.audio");
        let lbl_top = self.i18n.t("prefs.top");
        let lbl_min = self.i18n.t("menu.min");
        let lbl_close = self.i18n.t("menu.close");
        let lbl_zoom_m = format!(
            "{} ({})",
            self.i18n.choisir("Réduire la taille", "Smaller"),
            etiquette_taille
        );
        let lbl_zoom_p = format!(
            "{} ({})",
            self.i18n.choisir("Agrandir la taille", "Larger"),
            etiquette_taille
        );

        // Une seule ligne alignee : Accueil, Pause, -/+, Ecran seul, Son, Epingle | Reduire, Fermer.
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 3.;
            if bouton_icone(ui, MiniIcone::Accueil, false, false, true, &lbl_home) {
                self.aller(Onglet::Accueil);
                ui.close();
            }
            let en_pause = self.vitesse == 0.;
            if bouton_icone(
                ui,
                if en_pause { MiniIcone::Lecture } else { MiniIcone::Pause },
                en_pause,
                false,
                true,
                &lbl_pause,
            ) {
                self.vitesse = if en_pause { 1. } else { 0. };
                self.veille = Default::default();
                self.ancre_allure = None;
                ui.close();
            }

            let langue_actuelle = self.i18n.language();
            let langue_suivante = match langue_actuelle {
                Language::Fr => Language::En,
                Language::En => Language::Zh,
                Language::Zh => Language::Fr,
            };
            let bulle_langue = format!(
                "{} -> {}",
                langue_actuelle.display_name(),
                langue_suivante.display_name()
            );
            if bouton_langue(ui, langue_actuelle.sigle(), &bulle_langue) {
                self.changer_langue(langue_suivante);
            }

            let peut_moins = if self.screen_only {
                self.screen_scale > 1
            } else {
                self.zoom_jeu > 0.51
            };
            let peut_plus = if self.screen_only {
                self.screen_scale < 4
            } else {
                self.zoom_jeu < 2.99
            };
            if bouton_icone(ui, MiniIcone::Moins, false, false, peut_moins, &lbl_zoom_m) {
                if self.screen_only {
                    self.screen_scale = self.screen_scale.saturating_sub(1).max(1);
                } else {
                    self.zoom_jeu = (self.zoom_jeu - 0.25).clamp(0.5, 3.);
                }
                taille_changee = true;
            }
            if bouton_icone(ui, MiniIcone::Plus, false, false, peut_plus, &lbl_zoom_p) {
                if self.screen_only {
                    self.screen_scale = (self.screen_scale + 1).min(4);
                } else {
                    self.zoom_jeu = (self.zoom_jeu + 0.25).clamp(0.5, 3.);
                }
                taille_changee = true;
            }
            if bouton_icone(ui, MiniIcone::EcranSeul, self.screen_only, false, true, &lbl_only) {
                self.screen_only = !self.screen_only;
                taille_changee = true;
            }
            if bouton_icone(
                ui,
                if self.audio.enabled {
                    MiniIcone::SonActif
                } else {
                    MiniIcone::SonCoupe
                },
                self.audio.enabled,
                false,
                true,
                &lbl_audio,
            ) {
                self.audio.enabled = !self.audio.enabled;
                self.retenir_la_partie();
            }
            if bouton_icone(
                ui,
                MiniIcone::Epingle,
                self.toujours_devant,
                false,
                true,
                &lbl_top,
            ) {
                self.toujours_devant = !self.toujours_devant;
                self.mode_applique = None;
                self.retenir_la_partie();
                ui.close();
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 3.;
                if bouton_icone(ui, MiniIcone::Fermer, false, true, true, &lbl_close) {
                    ui.ctx().send_viewport_cmd(Cmd::Close);
                }
                if bouton_icone(ui, MiniIcone::Reduire, false, false, true, &lbl_min) {
                    ui.ctx().send_viewport_cmd(Cmd::Minimized(true));
                    ui.close();
                }
            });
        });

        if taille_changee {
            ui.ctx().send_viewport_cmd(Cmd::Maximized(false));
            self.mode_applique = None;
            self.retenir_la_partie();
        }
    }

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
        let fmt_date = self.i18n.t("save.date");
        let recents: Vec<_> = self
            .reprises
            .points()
            .iter()
            .enumerate()
            .rev()
            .take(6)
            .map(|(i, p)| {
                (
                    i,
                    p.quand.format(&fmt_date).to_string(),
                    p.fichier.clone(),
                    p.protege,
                    p.scene,
                    p.precedente,
                    self.reprises.chemin_du_point(i),
                )
            })
            .collect();

        let ctx = ui.ctx().clone();
        for (_i, date, fichier, protege, pt_scene, pt_prec, path_opt) in recents {
            let etiquette = if protege {
                format!("★ {date}")
            } else {
                date.clone()
            };
            let rep = ui.button(&etiquette);
            if rep.clicked() {
                self.aller(Onglet::Sauvegardes);
                self.espace.images = false;
                self.espace.apercu = Some(fichier.clone());
                self.espace.sync_confirmation = self.sync_horloge_apres_reprise;
                self.espace.confirmation = Some((fichier, true));
                if let Some(path) = path_opt {
                    self.espace.vues.entry(path.clone()).or_insert_with(|| {
                        parties::Vue::lire(
                            &ctx,
                            &path,
                            pt_scene,
                            pt_prec,
                            &self.machine.bus.flash.data,
                            self.machine.edition,
                            self.machine.periph.display.my_lab,
                        )
                    });
                }
                ui.close();
                return;
            }
            if let Some(path) = path_opt {
                rep.on_hover_ui(|ui| {
                    let largeur = (ctx.screen_rect().width() - 24.).clamp(200., 285.);
                    ui.set_max_width(largeur);

                    if !self.espace.vues.contains_key(&path) {
                        let vue = parties::Vue::lire(
                            &ctx,
                            &path,
                            pt_scene,
                            pt_prec,
                            &self.machine.bus.flash.data,
                            self.machine.edition,
                            self.machine.periph.display.my_lab,
                        );
                        self.espace.vues.insert(path.clone(), vue);
                    }

                    let (tex_id, tex_size, etat_cle, note_idx, resume_opt) = {
                        let v = self.espace.vues.get(&path);
                        let img = v.and_then(|v| v.image.as_ref()).map(|t| (t.id(), t.size_vec2()));
                        let sc = v
                            .and_then(|v| v.scene)
                            .or(pt_scene)
                            .and_then(|id| {
                                self.table_scenes
                                    .as_ref()?
                                    .observation(id, v.and_then(|v| v.precedente).or(pt_prec))
                            })
                            .and_then(parties::etat);
                        (
                            img.map(|(id, _)| id),
                            img.map(|(_, s)| s),
                            sc,
                            v.map(|v| v.note).unwrap_or_default(),
                            v.and_then(|v| v.resume),
                        )
                    };

                    ui.horizontal_top(|ui| {
                        // Miniature capture LCD du point de reprise
                        if let (Some(id), Some(size)) = (tex_id, tex_size) {
                            let ratio = size / size.max_elem().max(1.);
                            ui.add(egui::Image::new((id, ratio * 66.)).corner_radius(7));
                        } else {
                            let (r, _) = ui.allocate_exact_size(vec2(66., 58.), Sense::hover());
                            ui.painter()
                                .rect_filled(r, 8, Color32::from_rgb(24, 25, 45));
                            ui.painter().text(
                                r.center(),
                                egui::Align2::CENTER_CENTER,
                                self.i18n.t("save.off"),
                                egui::FontId::proportional(10.5),
                                Color32::from_rgb(168, 164, 198),
                            );
                        }

                        ui.vertical(|ui| {
                            ui.label(egui::RichText::new(&date).strong().size(12.5));
                            if protege {
                                bureau::badge(ui, self.i18n.t("save.protected"));
                            }
                            if let Some(cle) = etat_cle {
                                ui.label(
                                    egui::RichText::new(self.i18n.t(cle))
                                        .size(11.5)
                                        .color(Color32::from_rgb(186, 178, 224)),
                                );
                            } else if note_idx > 0 && note_idx < parties::ETATS.len() {
                                ui.label(
                                    egui::RichText::new(self.i18n.t(parties::ETATS[note_idx]))
                                        .size(11.5)
                                        .color(Color32::from_rgb(186, 178, 224)),
                                );
                            }
                        });
                    });

                    if let Some(resume) = resume_opt {
                        ui.add_space(4.);
                        ui.separator();
                        ui.add_space(4.);
                        self.afficher_fiche_tama(ui, &ctx, resume, 42.);
                    }
                });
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
        if !self.machine.periph.display.my_lab {
            if ui
                .checkbox(&mut self.maintien_auto, self.i18n.t("bonus.autocare_toggle"))
                .changed()
            {
                self.retenir_la_partie();
                if self.maintien_auto {
                    crate::emulator::compagnon::maintenir_en_vie_sram(
                        &self.machine.bus.flash.data,
                        &mut self.machine.bus.sram.data,
                        self.machine.edition,
                        &mut self.sram_miroir_base,
                    );
                }
            }
        }
        if ui.button(self.i18n.t("save.take")).clicked() {
            self.poser_un_point();
            ui.close();
        }
        ui.collapsing(self.i18n.t("save.moment"), |ui| self.reprise_rapide(ui));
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
        ui.collapsing(self.i18n.t("prefs.capture"), |ui| {
            self.dessiner_captures(ui)
        });
        let etiquette_taille = if self.screen_only {
            format!("{} · {}×", self.i18n.t("menu.size"), self.screen_scale)
        } else {
            format!("{} · {:.0} %", self.i18n.t("menu.size"), self.zoom_jeu * 100.)
        };
        ui.collapsing(etiquette_taille, |ui| self.taille_rapide(ui));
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
    }
}
