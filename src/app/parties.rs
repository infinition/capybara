use super::{bureau::*, *};
use crate::emulator::{compagnon, etat::Instantane, reprises, sauvegarde};
use egui::{vec2, RichText, Ui};
use std::path::Path;
pub(super) const ETATS: [&str; 6] = [
    "save.unset",
    "save.alive",
    "save.ill",
    "save.asleep",
    "save.egg",
    "save.dead",
];
pub(super) struct Vue {
    pub(super) image: Option<egui::TextureHandle>,
    pub(super) note: usize,
    pub(super) scene: Option<u16>,
    pub(super) precedente: Option<u16>,
    pub(super) resume: Option<compagnon::ResumeTama>,
}
pub(super) fn etat(scene: &str) -> Option<&'static str> {
    match scene {
        "EVENT_DEAD" => Some("save.dead"),
        "EVENT_DYING" => Some("save.critical"),
        "EVENT_CURE_COLD" => Some("save.cold"),
        "EVENT_CURE_INJURY" => Some("save.injury"),
        "EVENT_RESCUE" => Some("save.care"),
        "SYSTEM_POWERDOWN" => Some("save.off"),
        "HOME_TAMA" | "OSEWA_GOHAN" | "OSEWA_OTEIRE" | "OSEWA_TOGETHER" | "OSEWA_HUNT"
        | "EVENT_METAMORPHO" | "EVENT_UNCHI" => Some("save.alive"),
        s if s.starts_with("OSEWAGAME_") => Some("save.alive"),
        "EVENT_TO_SLEEP" => Some("save.asleep"),
        "EVENT_TO_WAKE" | "EVENT_BIRTH" | "EVENT_EVOLUTION" => Some("save.alive"),
        _ => None,
    }
}
impl Vue {
    pub(super) fn lire(
        ctx: &Context,
        path: &Path,
        mut scene: Option<u16>,
        mut precedente: Option<u16>,
        flash_base: &[u8],
        edition: crate::emulator::Edition,
        est_mylab: bool,
    ) -> Self {
        let image = path.with_extension("preview.png");
        let mut resume = None;
        if let Ok(ancien) = Instantane::lire(path) {
            resume = compagnon::resumer_pages(&ancien.pages_flash, flash_base, edition, est_mylab);
            if precedente.is_none() {
                (scene, precedente) = reprises::apercu(&ancien, path).unzip();
            }
        }
        let note = std::fs::read_to_string(path.with_extension("note.json"))
            .ok()
            .and_then(|s| serde_json::from_str::<String>(&s).ok())
            .and_then(|k| ETATS.iter().position(|v| *v == k))
            .unwrap_or_default();
        Self {
            note,
            scene,
            precedente,
            resume,
            image: illustrations::texture(ctx, &image, 320),
        }
    }
    pub(super) fn etat(
        &self,
        table: Option<&crate::emulator::scenes::TableScenes>,
    ) -> Option<&'static str> {
        table?
            .observation(self.scene?, self.precedente)
            .and_then(etat)
    }
    fn afficher(&self, ui: &mut Ui, i: &I18n) -> egui::Response {
        if let Some(t) = &self.image {
            let size = t.size_vec2();
            let ratio = size / size.max_elem();
            let rep = ui.add(
                egui::Image::new((t.id(), ratio * 72.))
                    .corner_radius(8)
                    .sense(egui::Sense::click()),
            );
            rep.on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_ui(|ui| {
                    ui.image((
                        t.id(),
                        ratio * ui.ctx().screen_rect().width().min(286.) * 0.88,
                    ));
                })
        } else {
            let (r, rep) = ui.allocate_exact_size(vec2(72., 62.), egui::Sense::click());
            ui.painter()
                .rect_filled(r, 10, Color32::from_rgb(24, 25, 45));
            ui.painter().text(
                r.center(),
                egui::Align2::CENTER_CENTER,
                i.t("save.off"),
                egui::FontId::proportional(11.),
                GRIS,
            );
            rep
        }
    }
}
impl TamagotchiApp {
    fn resume_emplacement(&mut self, emp: &str, nom: &str) -> Option<compagnon::ResumeTama> {
        let est_mylab = self.machine.periph.display.my_lab;
        if self.emplacement_choisi == nom {
            return compagnon::resumer_flash(
                &self.machine.bus.flash.data,
                self.machine.edition,
                est_mylab,
            );
        }
        let chemin = sauvegarde::chemin(emp, nom);
        let mtime = std::fs::metadata(&chemin).ok().and_then(|m| m.modified().ok());
        if let Some((cached_mtime, cached_res)) = self.espace.resumes_slots.get(&chemin) {
            if *cached_mtime == mtime {
                return *cached_res;
            }
        }
        let res = sauvegarde::Sauvegarde::lire(&chemin).ok().and_then(|sav| {
            compagnon::resumer_pages(
                &sav.pages,
                &self.machine.bus.flash.data,
                self.machine.edition,
                est_mylab,
            )
        });
        self.espace.resumes_slots.insert(chemin, (mtime, res));
        res
    }

    pub(super) fn afficher_fiche_tama(
        &mut self,
        ui: &mut Ui,
        ctx: &Context,
        resume: compagnon::ResumeTama,
        taille_portrait: f32,
    ) {
        if resume.est_mylab {
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new(
                        self.i18n
                            .t_args("bonus.mylab_level", &[("lvl", &resume.niveau.to_string())]),
                    )
                    .strong(),
                );
                badge(
                    ui,
                    self.i18n
                        .t_args("gp.balance", &[("n", &resume.points.to_string())]),
                );
                badge(
                    ui,
                    self.i18n.t_args(
                        "bonus.mylab_treasures",
                        &[("done", &resume.tresors_mylab.to_string())],
                    ),
                );
            });
            return;
        }
        let nom_tama = self.espace.catalogue.nom_personnage(resume.id);
        let portrait = if resume.vivant {
            self.portrait_texture(ctx, resume.id, (resume.couleur_corps as usize).min(15))
        } else {
            None
        };
        ui.horizontal_top(|ui| {
            if let Some(tex) = portrait {
                egui::Frame::new()
                    .fill(Color32::from_rgb(19, 17, 29))
                    .corner_radius(8.)
                    .inner_margin(egui::Margin::same(3))
                    .show(ui, |ui| {
                        ui.image((tex.id(), vec2(taille_portrait, taille_portrait)));
                    });
            }
            ui.vertical(|ui| {
                if resume.vivant {
                    ui.label(
                        RichText::new(format!("{nom_tama} (#{})", resume.id))
                            .strong()
                            .size(if taille_portrait >= 48. { 15. } else { 13.5 }),
                    );
                }
                ui.label(self.i18n.t_args(
                    "bonus.stats",
                    &[
                        ("lvl", &resume.niveau.to_string()),
                        ("hunger", &resume.faim.to_string()),
                        ("happy", &resume.bonheur.to_string()),
                        ("age", &resume.age.to_string()),
                    ],
                ));
                ui.horizontal_wrapped(|ui| {
                    badge(
                        ui,
                        self.i18n.t(if !resume.vivant {
                            "save.dead"
                        } else if resume.malade != 0 {
                            "bonus.sick"
                        } else {
                            "bonus.healthy"
                        }),
                    );
                    if resume.caca > 0 {
                        badge(
                            ui,
                            self.i18n.t_args(
                                "bonus.poop_count",
                                &[("n", &resume.caca.to_string())],
                            ),
                        );
                    }
                });
            });
        });
    }

    pub(super) fn parties(&mut self, ui: &mut Ui) {
        let Some(emp) = self.machine.empreinte.clone() else {
            carte(ui, |ui| {
                info(ui, self.i18n.t("save.empty"));
                if bouton(ui, self.i18n.t("nav.home")) {
                    self.aller(Onglet::Accueil);
                }
            });
            return;
        };
        let ctx = ui.ctx().clone();
        self.assurer_catalogue();
        carte(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                titre(ui, self.i18n.t("save.slot"));
                if ui.button(self.i18n.t("home.new")).clicked() {
                    self.but_de_la_saisie = ButDeLaSaisie::PartieNeuve;
                    self.saisie_sauvegarde = Some(self.nom_de_partie_libre());
                }
                if ui.button(self.i18n.t("save.dup")).clicked() {
                    self.but_de_la_saisie = ButDeLaSaisie::EnregistrerSous;
                    self.saisie_sauvegarde = Some(self.nom_de_partie_libre());
                }
            });
            let mut noms = self.emplacements.clone();
            if !self.emplacement_choisi.is_empty() && !noms.contains(&self.emplacement_choisi) {
                noms.insert(0, self.emplacement_choisi.clone());
            }
            let mut a_ouvrir: Option<String> = None;
            ui.horizontal_wrapped(|ui| {
                for nom in &noms {
                    let selection = self.emplacement_choisi == *nom;
                    let res_slot = self.resume_emplacement(&emp, nom);
                    let rep = ui.selectable_label(selection, nom);
                    if let Some(r) = res_slot {
                        if !r.est_mylab && r.vivant {
                            let nom_tama = self.espace.catalogue.nom_personnage(r.id);
                            rep.clone().on_hover_text(format!(
                                "{nom_tama} (#{})\n{}",
                                r.id,
                                self.i18n.t_args(
                                    "bonus.stats",
                                    &[
                                        ("lvl", &r.niveau.to_string()),
                                        ("hunger", &r.faim.to_string()),
                                        ("happy", &r.bonheur.to_string()),
                                        ("age", &r.age.to_string()),
                                    ],
                                )
                            ));
                        }
                    }
                    if rep.clicked() && !selection {
                        a_ouvrir = Some(nom.clone());
                    }
                }
                if !self.emplacement_choisi.is_empty() {
                    if ui.button(self.i18n.t("save.rename")).clicked() {
                        self.but_de_la_saisie = ButDeLaSaisie::Renommer;
                        self.saisie_sauvegarde = Some(self.emplacement_choisi.clone());
                    }
                    ui.menu_button("•••", |ui| {
                        if ui.button(self.i18n.t("save.delete")).clicked() {
                            self.suppression_demandee = Some(self.emplacement_choisi.clone());
                            ui.close();
                        }
                    });
                }
            });
            if let Some(nom) = a_ouvrir {
                self.ouvrir_emplacement(nom);
                self.espace.confirmation = None;
            }
            if !self.emplacement_choisi.is_empty() {
                let nom_actif = self.emplacement_choisi.clone();
                if let Some(resume) = self.resume_emplacement(&emp, &nom_actif) {
                    ui.add_space(4.);
                    self.afficher_fiche_tama(ui, &ctx, resume, 52.);
                    ui.add_space(2.);
                }
            }
            if self.emplacement_choisi.is_empty() {
                info(ui, self.i18n.t("home.unsaved"));
            } else {
                ui.horizontal_wrapped(|ui| {
                    badge(ui, self.i18n.t("save.auto"));
                    if !self.machine.periph.display.my_lab {
                        let path = sauvegarde::dossier_reprises(&emp, &self.emplacement_choisi)
                            .join("observation.json");
                        let v = self.espace.vues.entry(path.clone()).or_insert_with(|| Vue {
                            image: None,
                            scene: None,
                            precedente: None,
                            resume: None,
                            note: std::fs::read_to_string(&path)
                                .ok()
                                .and_then(|s| serde_json::from_str::<usize>(&s).ok())
                                .filter(|n| *n < ETATS.len())
                                .unwrap_or_default(),
                        });
                        let old = v.note;
                        egui::ComboBox::from_id_salt("slot-note")
                            .selected_text(self.i18n.t(ETATS[old]))
                            .show_ui(ui, |ui| {
                                for (j, k) in ETATS.iter().enumerate() {
                                    ui.selectable_value(&mut v.note, j, self.i18n.t(k));
                                }
                            })
                            .response
                            .on_hover_text(self.i18n.t("save.manual"));
                        if old != v.note && std::fs::write(path, v.note.to_string()).is_err() {
                            v.note = old;
                            self.espace.erreur = Some(self.i18n.t("save.failed"));
                        }
                        if let Some(k) = self.scene_actuelle().and_then(etat) {
                            ui.strong(self.i18n.t(k))
                                .on_hover_text(self.i18n.t("save.automatic"));
                        } else {
                            ui.small(self.i18n.t("save.notknown"));
                        }
                    }
                });
            }
        });
        if !self.reprises.actif() {
            return;
        }
        if self.reprises.deces() {
            ui.horizontal_wrapped(|ui| {
                ui.strong(self.i18n.t("save.wait"));
                if ui.button(self.i18n.t("save.continue")).clicked() {
                    self.reprises.reprendre();
                }
            });
        }
        ui.add_space(5.);
        ui.horizontal_wrapped(|ui| {
            titre(ui, self.i18n.t("save.points"));
            if ui.button(self.i18n.t("save.take")).clicked() {
                self.poser_un_point();
            }
            if !self.machine.periph.display.my_lab
                && ui
                    .selectable_label(self.espace.secours, self.i18n.t("save.rescue"))
                    .clicked()
            {
                self.espace.secours = !self.espace.secours;
                self.espace.apercu = None;
                self.espace.confirmation = None;
                self.espace.images = false;
            }
            ui.menu_button("•••", |ui| {
                if ui.button(self.i18n.t("save.import")).clicked() {
                    self.importer_un_point();
                    ui.close();
                }
                if ui.button(self.i18n.t("save.export")).clicked() {
                    self.exporter_l_etat();
                    ui.close();
                }
            });
        });
        info(
            ui,
            self.i18n.t(if self.espace.secours {
                "save.hint"
            } else {
                "save.help"
            }),
        );
        if self.reprises.points().is_empty() {
            carte(ui, |ui| info(ui, self.i18n.t("save.none")));
            return;
        }
        ui.checkbox(&mut self.espace.images, self.i18n.t("save.previewonly"));
        let mut action = None;
        let mut survol = None;
        let mut ordre = (0..self.reprises.points().len()).rev().collect::<Vec<_>>();
        ordre.sort_by_key(|i| !self.reprises.points()[*i].protege);
        if self.espace.vues.len() > ordre.len() + 8 {
            self.espace.vues.clear();
        }
        let mut ancien_charge = false;
        let mut presents = 0;
        let mut candidat = false;
        for i in ordre {
            let (date, fichier, protege, pt_scene, pt_prec) = {
                let point = &self.reprises.points()[i];
                (
                    point.quand.format(&self.i18n.t("save.date")).to_string(),
                    point.fichier.clone(),
                    point.protege,
                    point.scene,
                    point.precedente,
                )
            };
            let Some(path) = self.reprises.chemin_du_point(i) else {
                continue;
            };
            let visible = ui.next_widget_position().y < ui.clip_rect().max.y + 200.
                && ui.next_widget_position().y > ui.clip_rect().min.y - 200.;
            if (self.espace.images || self.espace.secours || visible)
                && !self.espace.vues.contains_key(&path)
            {
                if !ancien_charge {
                    self.espace.vues.insert(
                        path.clone(),
                        Vue::lire(
                            ui.ctx(),
                            &path,
                            pt_scene,
                            pt_prec,
                            &self.machine.bus.flash.data,
                            self.machine.edition,
                            self.machine.periph.display.my_lab,
                        ),
                    );
                    ancien_charge = true;
                } else {
                    ui.ctx().request_repaint();
                }
            }
            if self.espace.images
                && self
                    .espace
                    .vues
                    .get(&path)
                    .is_none_or(|v| v.image.is_none())
            {
                continue;
            }
            if self.espace.secours && !self.espace.vues.contains_key(&path) {
                continue;
            }
            presents += 1;
            let scene = self
                .espace
                .vues
                .get(&path)
                .and_then(|v| v.scene)
                .or(pt_scene)
                .and_then(|id| {
                    self.table_scenes.as_ref()?.observation(
                        id,
                        self.espace
                            .vues
                            .get(&path)
                            .and_then(|v| v.precedente)
                            .or(pt_prec),
                    )
                })
                .and_then(etat);
            let exclu = matches!(scene, Some("save.dead" | "save.critical"))
                || self
                    .espace
                    .vues
                    .get(&path)
                    .is_some_and(|v| ETATS[v.note] == "save.dead");
            if self.espace.secours && exclu {
                presents -= 1;
                continue;
            }
            let suggere = self.espace.secours
                && !candidat
                && (protege
                    || scene == Some("save.alive")
                    || self
                        .espace
                        .vues
                        .get(&path)
                        .is_some_and(|v| ETATS[v.note] == "save.alive"));
            if suggere && self.espace.apercu.is_none() {
                self.espace.apercu = Some(fichier.clone());
                ui.ctx().request_repaint();
            }
            candidat |= suggere;
            let resume_point = self.espace.vues.get(&path).and_then(|v| v.resume);
            ui.push_id(&fichier, |ui| {
                carte(ui, |ui| {
                    ui.horizontal_top(|ui| {
                        if let Some(v) = self.espace.vues.get(&path) {
                            let rep = v.afficher(ui, &self.i18n);
                            if rep.hovered() {
                                survol = Some(fichier.clone());
                            }
                            if rep.clicked() {
                                self.espace.confirmation = None;
                                self.espace.apercu = Some(fichier.clone());
                            }
                            if self.espace.apercu.as_ref() == Some(&fichier) {
                                ui.painter().rect_stroke(
                                    rep.rect.expand(3.),
                                    10,
                                    (2., VIOLET),
                                    egui::StrokeKind::Outside,
                                );
                            }
                        } else {
                            ui.allocate_space(vec2(72., 62.));
                        }
                        ui.vertical(|ui| {
                            ui.horizontal_wrapped(|ui| {
                                ui.label(RichText::new(date).strong().color(ENCRE));
                                if suggere {
                                    badge(ui, self.i18n.t("save.recent"));
                                }
                                if protege {
                                    badge(ui, self.i18n.t("save.protected"));
                                }
                                if let Some(k) = scene {
                                    ui.strong(self.i18n.t(k))
                                        .on_hover_text(self.i18n.t("save.seen"));
                                }
                            });
                            if let Some(r) = resume_point {
                                self.afficher_fiche_tama(ui, &ctx, r, 40.);
                            }
                            ui.horizontal_wrapped(|ui| {
                                if let Some(v) = self
                                    .espace
                                    .vues
                                    .get_mut(&path)
                                    .filter(|_| !self.machine.periph.display.my_lab)
                                {
                                    let old = v.note;
                                    egui::ComboBox::from_id_salt(&fichier)
                                        .width(106.)
                                        .selected_text(self.i18n.t(ETATS[old]))
                                        .show_ui(ui, |ui| {
                                            for (j, k) in ETATS.iter().enumerate() {
                                                ui.selectable_value(&mut v.note, j, self.i18n.t(k));
                                            }
                                        })
                                        .response
                                        .on_hover_text(self.i18n.t("save.manual"));
                                    if old != v.note
                                        && std::fs::write(
                                            path.with_extension("note.json"),
                                            serde_json::to_string(ETATS[v.note]).unwrap(),
                                        )
                                        .is_err()
                                    {
                                        v.note = old;
                                        self.espace.erreur = Some(self.i18n.t("save.failed"));
                                    }
                                }
                                if ui
                                    .button(self.i18n.t(if self.espace.secours {
                                        "save.rescue"
                                    } else {
                                        "save.restore"
                                    }))
                                    .clicked()
                                {
                                    self.espace.apercu = Some(fichier.clone());
                                    self.espace.confirmation = Some((fichier.clone(), true));
                                }
                                if !protege && ui.button(self.i18n.t("save.lock")).clicked() {
                                    action = Some((i, 2));
                                }
                                ui.menu_button("•••", |ui| {
                                    if ui.button(self.i18n.t("save.export")).clicked() {
                                        action = Some((i, 3));
                                        ui.close();
                                    }
                                    if !protege
                                        && ui.button(self.i18n.t("save.delete")).clicked()
                                    {
                                        self.espace.confirmation = Some((fichier.clone(), false));
                                        ui.close();
                                    }
                                });
                            });
                            if let Some((_, restore)) = self
                                .espace
                                .confirmation
                                .clone()
                                .filter(|(n, _)| n == &fichier)
                            {
                                ui.horizontal_wrapped(|ui| {
                                    ui.label(self.i18n.t(if restore {
                                        "save.back"
                                    } else {
                                        "save.ask"
                                    }));
                                    if ui
                                        .button(self.i18n.t(if restore {
                                            "save.restore"
                                        } else {
                                            "save.delete"
                                        }))
                                        .clicked()
                                    {
                                        action = Some((i, if restore { 1 } else { 0 }));
                                        self.espace.confirmation = None;
                                    }
                                    if ui.button(self.i18n.t("save.cancel")).clicked() {
                                        self.espace.confirmation = None;
                                    }
                                });
                            }
                        });
                    });
                })
            });
        }
        if survol != self.espace.survol {
            self.espace.survol = survol;
            ui.ctx().request_repaint();
        }
        if presents == 0 {
            info(
                ui,
                self.i18n.t(if self.espace.images {
                    "save.nopreview"
                } else {
                    "save.norecovery"
                }),
            );
        }
        info(ui, self.i18n.t("save.pin"));
        match action {
            Some((i, 0)) => self.reprises.oublier(i),
            Some((i, 1)) => self.revenir_au_point(i),
            Some((i, 2)) => self.reprises.proteger(i),
            Some((i, 3)) => self.exporter_un_point(i),
            _ => {}
        }
    }
}
