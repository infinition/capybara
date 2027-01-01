//! Liaison locale directe (Playdate, Reproduction / Breed, Cadeaux) entre la
//! console active et une autre sauvegarde Paradise locale en memoire.
//!
//! La console partenaire tourne en parallele dans le meme processus et ses
//! lignes UART TX/RX sont reliees directement en memoire a la console principale,
//! sans port reseau ni seconde fenetre.

use std::path::PathBuf;

use egui::{vec2, Color32, ColorImage, Context, Margin, RichText, Stroke, TextureHandle, TextureOptions, Ui};

use super::bureau::*;
use super::TamagotchiApp;
use crate::emulator::catalogue::CatalogueRom;
use crate::emulator::compagnon::{self, ResumeTama};
use crate::emulator::{sauvegarde, Edition, Machine};

#[derive(Clone)]
pub(crate) struct SauvegardePartenaire {
    pub firmware: PathBuf,
    pub empreinte: String,
    pub edition_nom: String,
    pub slot: String,
    pub chemin_save: PathBuf,
    pub resume: ResumeTama,
    pub nom_tama: String,
    pub portrait_rgba: Option<(u32, u32, Vec<u8>)>,
}

pub(crate) struct PartenaireActif {
    pub machine: Machine,
    pub encodeur: crate::molette::Encodeur,
    pub nom_tama: String,
    pub slot: String,
    pub edition_nom: String,
    pub temporaire: bool,
    pub texture_ecran: Option<TextureHandle>,
    pub boutons_tenus: [bool; 4], // [A, B, C, Molette]
    pub impulsion_restante: [u8; 4],
}

impl PartenaireActif {
    fn poser_encodeur(&mut self) {
        if self.machine.periph.display.my_lab || self.machine.en_veille_profonde() {
            return;
        }
        let (v1, v2) = self.encodeur.niveaux(self.machine.cpu.cycles);
        for (broche, haute) in [(Machine::ENCODEUR_1, v1), (Machine::ENCODEUR_2, v2)] {
            if self.machine.broche_basse(broche) != haute {
                continue;
            }
            if haute {
                self.machine.relacher(broche);
            } else {
                self.machine.appuyer(broche);
            }
        }
    }

    fn appliquer_boutons(&mut self) {
        let broches = [
            Machine::BOUTON_A,
            Machine::BOUTON_B,
            Machine::BOUTON_C,
            Machine::BOUTON_MOLETTE,
        ];
        for (idx, &broche) in broches.iter().enumerate() {
            let actif = self.boutons_tenus[idx] || self.impulsion_restante[idx] > 0;
            if self.impulsion_restante[idx] > 0 {
                self.impulsion_restante[idx] -= 1;
            }
            if actif {
                if !self.machine.broche_basse(broche) {
                    self.machine.appuyer(broche);
                    if self.machine.en_veille_profonde() {
                        self.machine.reveiller_par_broche();
                    }
                }
            } else if self.machine.broche_basse(broche) {
                self.machine.relacher(broche);
            }
        }
    }

    pub fn avancer_tranche(&mut self) {
        self.appliquer_boutons();
        if self.machine.is_running {
            let _ = self.machine.run_frame();
            self.poser_encodeur();
        }
    }

    fn rafraichir_texture(&mut self, ctx: &Context) -> Option<TextureHandle> {
        let w = self.machine.periph.display.width;
        let h = self.machine.periph.display.height;
        if w == 0 || h == 0 {
            return None;
        }
        let mut rgba = Vec::with_capacity(w * h * 4);
        if self.machine.en_veille_profonde() {
            for _ in 0..(w * h) {
                rgba.extend_from_slice(&[14, 13, 24, 255]);
            }
        } else {
            for &px in self.machine.periph.display.vram.iter().take(w * h) {
                let r = (((px >> 11) & 31) as u32 * 255 / 31) as u8;
                let g = (((px >> 5) & 63) as u32 * 255 / 63) as u8;
                let b = ((px & 31) as u32 * 255 / 31) as u8;
                rgba.extend_from_slice(&[r, g, b, 255]);
            }
        }
        let img = ColorImage::from_rgba_unmultiplied([w, h], &rgba);
        match &mut self.texture_ecran {
            Some(tex) => {
                tex.set(img, TextureOptions::NEAREST);
                Some(tex.clone())
            }
            None => {
                let tex = ctx.load_texture("partenaire-lcd", img, TextureOptions::NEAREST);
                self.texture_ecran = Some(tex.clone());
                Some(tex)
            }
        }
    }
}

fn nom_edition_fichier(path: &std::path::Path) -> (Edition, String) {
    let s = path
        .file_stem()
        .and_then(|v| v.to_str())
        .unwrap_or("Paradise")
        .to_lowercase();
    if s.contains("neon") {
        (Edition::Neon, "Neon Planets".into())
    } else if s.contains("glacier") {
        (Edition::Glacier, "Glacier".into())
    } else if s.contains("tropic") {
        (Edition::Tropics, "Tropical".into())
    } else if s.contains("jade") {
        (Edition::JadeForest, "Jade Forest".into())
    } else if s.contains("water") {
        (Edition::Water, "Water".into())
    } else if s.contains("sky") {
        (Edition::Sky, "Sky".into())
    } else {
        (Edition::Land, "Land".into())
    }
}

/// Scanne les sauvegardes Paradise locales de l'utilisateur (toutes consoles importees)
/// pour permettre une connexion Playdate / Breed en un clic.
pub(crate) fn scanner_sauvegardes_partenaires(
    firmwares: &[PathBuf],
    emp_courant: Option<&str>,
    slot_courant: &str,
    fr: bool,
) -> Vec<SauvegardePartenaire> {
    let mut out = Vec::new();
    for fw in firmwares {
        let lower = fw
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_lowercase();
        if lower.contains("mylab") || lower.contains("my_lab") {
            continue;
        }
        let Ok(brut) = std::fs::read(fw) else {
            continue;
        };
        if brut.len() < 0x1000000 {
            continue;
        }
        // Dechiffre le dump si necessaire pour obtenir la meme empreinte que Machine::load_firmware_file.
        let rom = if crate::emulator::sonix::SonixImage::is_sonix(&brut) {
            let key = crate::emulator::loader::resolve_device_key(fw);
            match crate::emulator::sonix::SonixImage::load(&brut, key) {
                Ok(img) if img.decrypted => img.flash,
                _ => continue,
            }
        } else {
            brut
        };
        let emp = sauvegarde::empreinte(fw, &rom);
        let slots = sauvegarde::emplacements(&emp);
        if slots.is_empty() {
            continue;
        }
        let (edition, edition_nom) = nom_edition_fichier(fw);
        let cat = CatalogueRom::charger(&rom, edition, false, fr);

        for slot in slots {
            if emp_courant == Some(emp.as_str()) && slot == slot_courant {
                continue;
            }
            let chemin_save = sauvegarde::chemin(&emp, &slot);
            let Ok(sav) = sauvegarde::Sauvegarde::lire(&chemin_save) else {
                continue;
            };
            // Exclut les sauvegardes jamais initialisees (pile neuve / reglage horloge non termine).
            if sav.est_vide()
                || sav.compteur == 0
                || sav.alarme == 0
                || sav.registres_systeme.is_empty()
            {
                continue;
            }
            // Exige une page de reglages ecrite dans la sauvegarde (sans repli sur la ROM d'usine).
            let Some(resume) = compagnon::resumer_pages(&sav.pages, &[], edition, false) else {
                continue;
            };
            if !resume.vivant {
                continue;
            }
            let nom_tama = cat.nom_personnage(resume.id);
            let portrait_rgba = cat
                .portrait_personnage(&rom, resume.id, (resume.couleur_corps as usize).min(15))
                .map(|img| (img.width(), img.height(), img.into_raw()));
            out.push(SauvegardePartenaire {
                firmware: fw.clone(),
                empreinte: emp.clone(),
                edition_nom: edition_nom.clone(),
                slot,
                chemin_save,
                resume,
                nom_tama,
                portrait_rgba,
            });
        }
    }
    out
}

fn liberer_partenaire(actif: &mut Option<PartenaireActif>, sauvegarder: bool) -> Result<(), String> {
    if let Some(part) = actif.as_mut() {
        if sauvegarder && !part.temporaire {
            part.machine.ecrire_sauvegarde()?;
        }
        *actif = None;
    }
    Ok(())
}

fn meme_partie(a: &std::path::Path, b: &std::path::Path) -> bool {
    a == b || matches!((a.canonicalize(), b.canonicalize()), (Ok(a), Ok(b)) if a == b)
}

impl TamagotchiApp {
    /// Relie les lignes serie TX/RX entre la console principale et la console partenaire.
    pub(crate) fn relayer_uart_partenaire(&mut self) {
        let Some(ref mut part) = self.partenaire else {
            return;
        };
        let a_vers_b = self.machine.periph.uart.drain_hote();
        let b_vers_a = part.machine.periph.uart.drain_hote();
        if !a_vers_b.is_empty() {
            part.machine.periph.uart.inject_rx_bytes(&a_vers_b);
        }
        if !b_vers_a.is_empty() {
            self.machine.periph.uart.inject_rx_bytes(&b_vers_a);
        }
    }

    /// Fait avancer la console partenaire en phase avec la console principale.
    pub(crate) fn avancer_partenaire(&mut self) {
        if self.partenaire.is_none() {
            return;
        }
        self.relayer_uart_partenaire();
        if let Some(ref mut part) = self.partenaire {
            part.avancer_tranche();
        }
        self.relayer_uart_partenaire();
    }

    pub(crate) fn demarrer_partenaire(&mut self, cible: &SauvegardePartenaire) {
        if !self.arreter_partenaire(true) {
            return;
        }
        if self.machine.sauvegarde_active.as_deref().is_some_and(|p| meme_partie(p, &cible.chemin_save)) {
            self.espace.erreur = Some(self.i18n.t("save.partner_conflict"));
            return;
        }
        // Coupe un eventuel pont UART externe pour eviter tout conflit.
        self.uart_bridge.disconnect();
        self.machine.periph.uart.vider_la_ligne();

        let mut m = Machine::new();
        m.device_key =
            crate::emulator::loader::resolve_device_key(&cible.firmware).or(self.machine.device_key);
        if let Err(err) = m.load_firmware_file(&cible.firmware) {
            self.espace.erreur = Some(err);
            return;
        }
        if let Err(err) = m.ouvrir_sauvegarde(cible.chemin_save.clone()) {
            self.espace.erreur = Some(err);
            return;
        }
        m.remplacer_la_pile();
        m.reset();
        m.is_running = true;
        m.periph.uart.vider_la_ligne();

        let mut part = PartenaireActif {
            machine: m,
            encodeur: crate::molette::Encodeur::default(),
            nom_tama: cible.nom_tama.clone(),
            slot: cible.slot.clone(),
            edition_nom: cible.edition_nom.clone(),
            temporaire: false,
            texture_ecran: None,
            boutons_tenus: [false; 4],
            impulsion_restante: [0, 24, 0, 0], // Reveil doux par B
        };
        if part.machine.en_veille_profonde() {
            part.machine.reveiller_par_broche();
        }
        if self.vitesse == 0.0 {
            self.vitesse = 1.0;
        }
        self.partenaire = Some(part);
        self.espace.information = Some(self.i18n.t_args(
            "bonus.link_connected",
            &[("name", &cible.nom_tama), ("slot", &cible.slot)],
        ));
    }

    /// Connecte une copie temporaire en memoire de la console Paradise active,
    /// deja configuree et prete pour Playdate / Breed / Cadeau sans toucher a la sauvegarde.
    pub(crate) fn demarrer_partenaire_copie(&mut self) {
        if self.machine.periph.display.my_lab {
            return;
        }
        let Some(fw_str) = self.machine.firmware_path.clone() else {
            return;
        };
        let fw_path = PathBuf::from(&fw_str);
        let Some(etat) = compagnon::inspecter(&self.machine.bus.flash.data, self.machine.edition)
        else {
            self.espace.erreur = Some(self.i18n.t("bonus.no_save"));
            return;
        };
        if !etat.vivant {
            self.espace.erreur = Some(self.i18n.t("bonus.no_save"));
            return;
        }
        let nom_tama = self.espace.catalogue.nom_personnage(etat.id);
        let (_, edition_nom) = nom_edition_fichier(&fw_path);
        let slot_lbl = self.i18n.t("bonus.link_clone_slot");
        let mut snap = sauvegarde::Sauvegarde::depuis(&self.machine);
        if snap.compteur < 2 {
            snap.compteur = 10;
            snap.alarme = 9;
        }

        if !self.arreter_partenaire(true) {
            return;
        }
        self.uart_bridge.disconnect();
        self.machine.periph.uart.vider_la_ligne();

        let mut m = Machine::new();
        m.device_key = self
            .machine
            .device_key
            .or_else(|| crate::emulator::loader::resolve_device_key(&fw_path));
        if let Err(err) = m.load_firmware_file(&fw_path) {
            self.espace.erreur = Some(err);
            return;
        }
        snap.appliquer(&mut m);
        m.remplacer_la_pile();
        m.reset();
        m.is_running = true;
        m.periph.uart.vider_la_ligne();

        let mut part = PartenaireActif {
            machine: m,
            encodeur: crate::molette::Encodeur::default(),
            nom_tama: nom_tama.clone(),
            slot: slot_lbl.clone(),
            edition_nom,
            temporaire: true,
            texture_ecran: None,
            boutons_tenus: [false; 4],
            impulsion_restante: [0, 24, 0, 0],
        };
        if part.machine.en_veille_profonde() {
            part.machine.reveiller_par_broche();
        }
        if self.vitesse == 0.0 {
            self.vitesse = 1.0;
        }
        self.partenaire = Some(part);
        self.espace.information = Some(self.i18n.t_args(
            "bonus.link_connected",
            &[("name", &nom_tama), ("slot", &slot_lbl)],
        ));
    }

    pub(crate) fn arreter_partenaire(&mut self, sauvegarder: bool) -> bool {
        if self.partenaire.is_some() {
            if liberer_partenaire(&mut self.partenaire, sauvegarder).is_err() {
                let message = self.i18n.t("save.partner_error");
                self.status_msg = Some(message.clone());
                self.espace.erreur = Some(message);
                return false;
            }
            self.machine.periph.uart.vider_la_ligne();
        }
        true
    }

    fn assurer_partenaires_locaux(&mut self, forcer: bool) {
        let fr = self.i18n.language() == crate::i18n::Language::Fr;
        let cle = format!(
            "{:?}:{}:{}:{fr}",
            self.machine.empreinte,
            self.emplacement_choisi,
            self.espace.liste.len()
        );
        if !forcer && self.espace.partenaires_cle == cle {
            return;
        }
        let chemins = if self.espace.liste.is_empty() {
            sauvegarde::firmwares_connus()
        } else {
            self.espace.liste.clone()
        };
        self.espace.partenaires_locaux = scanner_sauvegardes_partenaires(
            &chemins,
            self.machine.empreinte.as_deref(),
            &self.emplacement_choisi,
            fr,
        );
        self.espace.portraits_partenaires.clear();
        self.espace.partenaires_cle = cle;
    }

    pub(super) fn carte_playdate_breed(&mut self, ui: &mut Ui, ctx: &Context) {
        carte(ui, |ui| {
            titre(ui, self.i18n.t("bonus.link_title"));
            info(ui, self.i18n.t("bonus.link_desc"));

            if self.partenaire.is_some() {
                let mut deconnecter = false;
                let (nom, slot, ed, veille, temporaire, tex) = {
                    let part = self.partenaire.as_mut().unwrap();
                    let tex = part.rafraichir_texture(ctx);
                    (
                        part.nom_tama.clone(),
                        part.slot.clone(),
                        part.edition_nom.clone(),
                        part.machine.en_veille_profonde(),
                        part.temporaire,
                        tex,
                    )
                };
                ui.add_space(6.);
                ui.horizontal_top(|ui| {
                    egui::Frame::new()
                        .fill(Color32::from_rgb(16, 15, 26))
                        .stroke(Stroke::new(1.5_f32, Color32::from_rgb(132, 110, 214)))
                        .corner_radius(12.)
                        .inner_margin(Margin::same(8))
                        .show(ui, |ui| {
                            if let Some(t) = tex {
                                ui.image((t.id(), vec2(176., 176.)));
                            } else {
                                ui.allocate_exact_size(vec2(176., 176.), egui::Sense::hover());
                            }
                        });
                    ui.add_space(8.);
                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new(format!("{nom} ({slot})"))
                                .strong()
                                .size(15.5),
                        );
                        badge(ui, ed);
                        ui.add_space(4.);
                        info(ui, self.i18n.t("bonus.link_howto"));
                        ui.add_space(6.);

                        if let Some(ref mut part) = self.partenaire {
                            let lbl_dial = self.i18n.t("bonus.link_dial_btn");
                            ui.horizontal_wrapped(|ui| {
                                for (idx, lbl) in [
                                    (0, "A"),
                                    (1, "B"),
                                    (2, "C"),
                                    (3, lbl_dial.as_str()),
                                ] {
                                    let rep = ui.button(lbl);
                                    part.boutons_tenus[idx] = rep.is_pointer_button_down_on();
                                    if rep.clicked() {
                                        part.impulsion_restante[idx] = 30;
                                    }
                                }
                            });
                            ui.horizontal_wrapped(|ui| {
                                if ui.button(self.i18n.t("bonus.link_dial_prev")).clicked() {
                                    part.encodeur.tourner(-1);
                                }
                                if ui.button(self.i18n.t("bonus.link_dial_next")).clicked() {
                                    part.encodeur.tourner(1);
                                }
                                if veille && ui.button(self.i18n.t("bonus.link_wake")).clicked() {
                                    part.impulsion_restante[1] = 24;
                                    part.machine.reveiller_par_broche();
                                }
                            });
                        }
                        ui.add_space(8.);
                        let lbl_disc = if temporaire {
                            self.i18n.t("bonus.link_disconnect_temp")
                        } else {
                            self.i18n.t("bonus.link_disconnect")
                        };
                        if bouton(ui, lbl_disc) {
                            deconnecter = true;
                        }
                    });
                });
                if deconnecter {
                    self.arreter_partenaire(!temporaire);
                    self.espace.partenaires_cle.clear();
                    self.espace.information = Some(self.i18n.t(if temporaire {
                        "bonus.link_disconnected_temp"
                    } else {
                        "bonus.link_disconnected"
                    }));
                }
                return;
            }

            self.assurer_partenaires_locaux(false);
            let actif_vivant = compagnon::inspecter(&self.machine.bus.flash.data, self.machine.edition)
                .is_some_and(|e| e.vivant);
            let mut lancer_copie = false;
            ui.horizontal_wrapped(|ui| {
                if ui
                    .add_enabled(actif_vivant, egui::Button::new(self.i18n.t("bonus.link_clone")))
                    .clicked()
                {
                    lancer_copie = true;
                }
                if ui.button(self.i18n.t("bonus.link_rescan")).clicked() {
                    self.espace.actualiser();
                    self.assurer_partenaires_locaux(true);
                }
            });
            if lancer_copie {
                self.demarrer_partenaire_copie();
                return;
            }
            ui.add_space(6.);

            if self.espace.partenaires_locaux.is_empty() {
                info(ui, self.i18n.t("bonus.link_empty"));
                return;
            }

            let mut a_lancer: Option<usize> = None;
            let largeur = ui.available_width();
            let cols = ((largeur + 12.) / 192.).floor().clamp(1., 4.) as usize;
            let carte_w = ((largeur - 12. * (cols.saturating_sub(1) as f32)) / cols as f32)
                .max(166.)
                .floor();
            let lbl_connect = self.i18n.t("bonus.link_connect");
            let total = self.espace.partenaires_locaux.len();
            let indices: Vec<usize> = (0..total).collect();

            for ligne in indices.chunks(cols) {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 12.;
                    for &idx in ligne {
                        let (nom, slot, ed, lvl, age, cle_tex, portrait_rgba) = {
                            let p = &self.espace.partenaires_locaux[idx];
                            (
                                p.nom_tama.clone(),
                                p.slot.clone(),
                                p.edition_nom.clone(),
                                p.resume.niveau,
                                p.resume.age,
                                format!("{}:{}", p.empreinte, p.slot),
                                p.portrait_rgba.clone(),
                            )
                        };
                        let tex = if let Some(t) = self.espace.portraits_partenaires.get(&cle_tex) {
                            t.clone()
                        } else {
                            let t = portrait_rgba.map(|(w, h, raw)| {
                                let img = ColorImage::from_rgba_unmultiplied(
                                    [w as usize, h as usize],
                                    &raw,
                                );
                                ctx.load_texture(
                                    format!("partner:{cle_tex}"),
                                    img,
                                    TextureOptions::NEAREST,
                                )
                            });
                            self.espace.portraits_partenaires.insert(cle_tex, t.clone());
                            t
                        };
                        egui::Frame::new()
                            .fill(Color32::from_rgb(30, 27, 43))
                            .stroke(Stroke::new(1.0_f32, Color32::from_rgb(66, 60, 92)))
                            .corner_radius(12.)
                            .inner_margin(Margin::same(10))
                            .show(ui, |ui| {
                                ui.set_width((carte_w - 22.).max(144.));
                                ui.vertical_centered(|ui| {
                                    egui::Frame::new()
                                        .fill(Color32::from_rgb(19, 17, 29))
                                        .corner_radius(10.)
                                        .inner_margin(Margin::same(6))
                                        .show(ui, |ui| {
                                            if let Some(t) = tex {
                                                ui.image((t.id(), vec2(56., 56.)));
                                            } else {
                                                ui.allocate_exact_size(
                                                    vec2(56., 56.),
                                                    egui::Sense::hover(),
                                                );
                                            }
                                        });
                                    ui.add_space(6.);
                                    ui.label(RichText::new(&nom).strong().size(13.5));
                                    ui.label(
                                        RichText::new(format!("{slot} · {ed}"))
                                            .size(11.5)
                                            .color(Color32::from_rgb(166, 160, 192)),
                                    );
                                    ui.label(
                                        RichText::new(format!("Lv.{lvl} · {age} j"))
                                            .size(11.)
                                            .color(Color32::from_rgb(138, 132, 164)),
                                    );
                                    ui.add_space(6.);
                                    if ui.button(&lbl_connect).clicked() {
                                        a_lancer = Some(idx);
                                    }
                                });
                            });
                    }
                });
                ui.add_space(10.);
            }

            if let Some(idx) = a_lancer {
                let cible = self.espace.partenaires_locaux[idx].clone();
                self.demarrer_partenaire(&cible);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn regression_partenaire_libere_apres_ecriture_uniquement() {
        let dir = std::env::temp_dir().join(format!("capy-{:016x}", rand::random::<u64>()));
        let b = dir.join("b.tamasave");
        let tmp = b.with_extension("tamasave.tmp");
        let mut machine = Machine::new();
        machine.ouvrir_sauvegarde(b.clone()).unwrap();
        machine.periph.snsys.secondes = 999;
        machine.bus.flash.write_u8(0x1000, 42);
        let mut actif = Some(PartenaireActif {
            machine, encodeur: Default::default(), nom_tama: String::new(),
            slot: "b".into(), edition_nom: String::new(), temporaire: false,
            texture_ecran: None, boutons_tenus: [false; 4], impulsion_restante: [0; 4],
        });
        std::fs::create_dir_all(&tmp).unwrap();
        assert!(liberer_partenaire(&mut actif, true).is_err());
        assert!(actif.is_some());
        std::fs::remove_dir(tmp).unwrap();
        liberer_partenaire(&mut actif, true).unwrap();
        assert!(actif.is_none());
        assert!(meme_partie(&b, &dir.join("./b.tamasave")));
        let mut principale = Machine::new();
        principale.ouvrir_sauvegarde(b).unwrap();
        assert_eq!(principale.bus.flash.read_u8(0x1000), 42);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    #[ignore]
    fn verif_partenaire_neon_local() {
        let fws = sauvegarde::firmwares_connus();
        let parts = scanner_sauvegardes_partenaires(&fws, None, "", true);
        println!("Partenaires prets trouves: {}", parts.len());
        for p in &parts {
            println!("  - {} ({}) [{}] Lv.{} age={}", p.nom_tama, p.slot, p.edition_nom, p.resume.niveau, p.resume.age);
            assert_ne!(p.slot, "partie", "ne doit pas inclure une sauvegarde non initialisee");
        }
        if let Some(cible) = parts.first() {
            let mut m = Machine::new();
            m.device_key = crate::emulator::loader::resolve_device_key(&cible.firmware);
            m.load_firmware_file(&cible.firmware).unwrap();
            m.ouvrir_sauvegarde(cible.chemin_save.clone()).unwrap();
            m.remplacer_la_pile();
            m.reset();
            m.is_running = true;
            for i in 0..1400 {
                if i == 800 {
                    m.appuyer(Machine::BOUTON_B);
                    if m.en_veille_profonde() {
                        m.reveiller_par_broche();
                    }
                } else if i == 830 {
                    m.relacher(Machine::BOUTON_B);
                }
                let _ = m.run_frame();
            }
            let table = crate::emulator::scenes::TableScenes::reperer(
                &m.bus.flash.data,
                m.periph.xip.base,
            );
            let scene = crate::emulator::scenes::lire(&m.bus.sram.data, m.edition)
                .and_then(|(id, _)| table.as_ref().and_then(|t| t.nom(id)).map(|n| (id, n.to_string())));
            println!("Scene partenaire apres boot: {:?} (veille={})", scene, m.en_veille_profonde());
            if let Some((_, ref nom)) = scene {
                assert!(!nom.contains("INIT") && !nom.contains("CLOCK") && !nom.contains("SETTING_TIME"),
                    "ne doit pas demander le reglage initial: {nom}");
            }
        }
    }
}
