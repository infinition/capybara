use super::{bureau::*, *};
use crate::emulator::catalogue::{self, CatalogueRom};
use crate::emulator::compagnon::{
    self, EditsParadise, EtatMyLab, EtatParadise, HorlogeJeu, ModifFlash, PLAFOND_POINTS,
};
use crate::emulator::{sauvegarde, Edition};
use chrono::{Datelike, Timelike};
use egui::{vec2, ColorImage, Context, TextureHandle, TextureOptions};

// Acces direct en SRAM verifie sur une revision de Neon Planets (sans redemarrage).
const REVISION_NEON_SRAM: &str = "-0ed69349";
const SOLDE_SRAM: std::ops::Range<usize> = 0x350..0x354;
const AJOUTS: [u32; 3] = [100, 500, 1000];

fn lire_sram(ram: &[u8]) -> Option<u32> {
    let n = u32::from_le_bytes(ram.get(SOLDE_SRAM)?.try_into().ok()?);
    (n <= PLAFOND_POINTS).then_some(n)
}

fn total(n: u32, ajout: u32) -> Option<u32> {
    n.checked_add(ajout)
        .filter(|s| *s <= PLAFOND_POINTS && AJOUTS.contains(&ajout))
}

fn cible_manuelle(saisie: &str, avant: u32) -> Option<u32> {
    let nettoye: String = saisie
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '_' && *c != ',')
        .collect();
    if nettoye.is_empty() {
        return None;
    }
    let valeur = nettoye.parse::<u32>().ok()?;
    (valeur <= PLAFOND_POINTS && valeur != avant).then_some(valeur)
}

pub(super) fn format_horloge(h: HorlogeJeu) -> String {
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
        h.annee, h.mois, h.jour, h.heure, h.minute, h.seconde
    )
}

fn horloge_pc_locale() -> HorlogeJeu {
    let now = chrono::Local::now();
    HorlogeJeu {
        annee: now.year().clamp(2025, 2099) as u16,
        mois: now.month() as u16,
        jour: now.day() as u16,
        heure: now.hour() as u16,
        minute: now.minute() as u16,
        seconde: now.second() as u16,
    }
}

fn delta_vers_heure(h: HorlogeJeu, heure_cible: u16) -> i64 {
    let cur = h.heure as i64 * 3600 + h.minute as i64 * 60 + h.seconde as i64;
    let cible = heure_cible as i64 * 3600;
    cible - cur
}

impl TamagotchiApp {
    pub(super) fn assurer_catalogue(&mut self) {
        let Some(ref emp) = self.machine.empreinte else {
            return;
        };
        let fr = self.i18n.language() == Language::Fr;
        let cle = format!("{emp}:{}:{fr}", self.machine.periph.display.my_lab);
        if self.espace.catalogue_cle == cle {
            return;
        }
        self.espace.catalogue = CatalogueRom::charger(
            &self.machine.bus.flash.data,
            self.machine.edition,
            self.machine.periph.display.my_lab,
            fr,
        );
        self.espace.portraits.clear();
        self.espace.icones_objets.clear();
        self.espace.icones_arc2.clear();
        self.espace.resumes_slots.clear();
        self.espace.categorie_objets = 0;
        self.espace.sac_seulement = false;
        self.espace.catalogue_cle = cle;
    }

    fn icone_objet_texture(&mut self, ctx: &Context, id: u16) -> Option<TextureHandle> {
        if let Some(cached) = self.espace.icones_objets.get(&id) {
            return cached.clone();
        }
        let tex = self
            .espace
            .catalogue
            .icone_objet(&self.machine.bus.flash.data, id)
            .map(|img| {
                let data = ColorImage::from_rgba_unmultiplied(
                    [img.width() as usize, img.height() as usize],
                    img.as_raw(),
                );
                ctx.load_texture(format!("item:{id}"), data, TextureOptions::NEAREST)
            });
        self.espace.icones_objets.insert(id, tex.clone());
        tex
    }

    fn icone_arc2_texture(
        &mut self,
        ctx: &Context,
        slot: usize,
        id: u16,
        adresse: usize,
    ) -> Option<TextureHandle> {
        let cle = (slot, id);
        if let Some(cached) = self.espace.icones_arc2.get(&cle) {
            return cached.clone();
        }
        let tex = self
            .machine
            .bus
            .flash
            .data
            .get(adresse..adresse + 0x4000)
            .and_then(catalogue::icone_objet_arc2)
            .map(|img| {
                let data = ColorImage::from_rgba_unmultiplied(
                    [img.width() as usize, img.height() as usize],
                    img.as_raw(),
                );
                ctx.load_texture(format!("arc2:{slot}:{id}"), data, TextureOptions::NEAREST)
            });
        self.espace.icones_arc2.insert(cle, tex.clone());
        tex
    }

    fn assurer_arc2_locaux(&mut self, forcer: bool) {
        let fr = self.i18n.language() == Language::Fr;
        let cle = format!("{}:{fr}", self.espace.liste.len());
        if !forcer && self.espace.arc2_locaux_cle == cle {
            return;
        }
        let chemins = if self.espace.liste.is_empty() {
            sauvegarde::firmwares_connus()
        } else {
            self.espace.liste.clone()
        };
        self.espace.arc2_locaux = catalogue::scanner_arc2_locaux(&chemins, fr);
        self.espace.icones_arc2_locaux.clear();
        self.espace.arc2_locaux_cle = cle;
    }

    fn icone_arc2_local_texture(
        &mut self,
        ctx: &Context,
        empreinte: u32,
        octets: &[u8],
    ) -> Option<TextureHandle> {
        if let Some(cached) = self.espace.icones_arc2_locaux.get(&empreinte) {
            return cached.clone();
        }
        let tex = catalogue::icone_objet_arc2(octets).map(|img| {
            let data = ColorImage::from_rgba_unmultiplied(
                [img.width() as usize, img.height() as usize],
                img.as_raw(),
            );
            ctx.load_texture(format!("arc2loc:{empreinte}"), data, TextureOptions::NEAREST)
        });
        self.espace.icones_arc2_locaux.insert(empreinte, tex.clone());
        tex
    }

    pub(super) fn portrait_texture(
        &mut self,
        ctx: &Context,
        id: u16,
        pal_set: usize,
    ) -> Option<TextureHandle> {
        let cle = (id, pal_set);
        if let Some(t) = self.espace.portraits.get(&cle) {
            return Some(t.clone());
        }
        let img = self
            .espace
            .catalogue
            .portrait_personnage(&self.machine.bus.flash.data, id, pal_set)?;
        let data = ColorImage::from_rgba_unmultiplied(
            [img.width() as usize, img.height() as usize],
            img.as_raw(),
        );
        let tex = ctx.load_texture(format!("tama:{id}:{pal_set}"), data, TextureOptions::NEAREST);
        self.espace.portraits.insert(cle, tex.clone());
        Some(tex)
    }

    fn version_sram_verifiee(&self) -> bool {
        self.machine.edition == Edition::Neon
            && !self.machine.periph.display.my_lab
            && self
                .machine
                .empreinte
                .as_deref()
                .is_some_and(|id| id.ends_with(REVISION_NEON_SRAM))
            && self.table_scenes.as_ref().is_some_and(|t| {
                t.nom(59) == Some("INFO_USERINFO") && t.nom(77) == Some("EVENT_DEAD")
            })
    }

    fn solde_sram(&self) -> Option<u32> {
        if !self.version_sram_verifiee()
            || !self.machine.is_running
            || !self.reprises.actif()
            || self.reprises.deces()
            || !matches!(
                self.scene_actuelle()?,
                "HOME_TAMA"
                    | "HOME_FIELD"
                    | "HOME_SPACE"
                    | "INFO_USERINFO"
                    | "LABOMENU"
                    | "LABOMENU_INFO"
            )
        {
            return None;
        }
        lire_sram(&self.machine.bus.sram.data)
    }

    fn proteger_avant_modif(&mut self) -> bool {
        if !self.reprises.actif() {
            return true;
        }
        if !self.reprises.prendre_maintenant(&self.machine) {
            self.espace.erreur = Some(self.i18n.t("save.fail"));
            return false;
        }
        let dernier = self.reprises.points().len().saturating_sub(1);
        self.reprises.proteger(dernier);
        true
    }

    /// Applique une modification flash verifiee avec point de retour protege,
    /// ecriture de la sauvegarde et redemarrage propre avec alarme armee.
    fn appliquer_modif_compagnon(
        &mut self,
        modif: ModifFlash,
        message: String,
        effacer_deces: bool,
    ) {
        if !self.proteger_avant_modif() {
            return;
        }
        compagnon::appliquer_modif_flash(&mut self.machine, &modif);
        let _ = self.machine.ecrire_sauvegarde();
        let snap_sav = sauvegarde::Sauvegarde::depuis(&self.machine);
        snap_sav.appliquer(&mut self.machine);
        self.machine.remplacer_la_pile();
        let tournait = self.machine.is_running;
        self.machine.reset();
        self.machine.is_running = tournait;
        self.historique.vider();
        self.veille = Default::default();
        self.ancre_allure = None;
        if effacer_deces {
            self.reprises.reprendre();
            self.espace.secours = false;
        }
        if self.vitesse == 0.0 && !self.pause_apres_reprise {
            self.vitesse = 1.0;
        }
        self.espace.credit = None;
        self.espace.action_bonus = None;
        self.espace.saisie_gp.clear();
        self.espace.information = Some(message);
    }

    fn appliquer_solde_sram(&mut self, avant: u32, apres: u32) {
        self.espace.credit = None;
        if apres > PLAFOND_POINTS || apres == avant {
            return;
        }
        if self.solde_sram() != Some(avant) {
            return;
        }
        if !self.proteger_avant_modif() {
            return;
        }
        self.machine.bus.sram.data[SOLDE_SRAM].copy_from_slice(&apres.to_le_bytes());
        self.espace.saisie_gp.clear();
        self.espace.information = Some(self.i18n.t_args("gp.done", &[("n", &apres.to_string())]));
    }

    pub(super) fn horloge_console(&self) -> Option<HorlogeJeu> {
        self.machine.empreinte.as_ref()?;
        let rtc = self.machine.periph.snsys.secondes;
        if self.machine.periph.display.my_lab {
            compagnon::horloge_courante_mylab(&self.machine.bus.flash.data, rtc)
        } else {
            compagnon::horloge_courante_paradise(
                &self.machine.bus.flash.data,
                self.machine.edition,
                rtc,
            )
        }
    }

    pub(super) fn synchroniser_horloge_pc(&mut self) {
        if self.machine.empreinte.is_none() {
            return;
        }
        let cible = horloge_pc_locale();
        let rtc = self.machine.periph.snsys.secondes;
        let res = if self.machine.periph.display.my_lab {
            compagnon::synchroniser_horloge_mylab(&self.machine.bus.flash.data, cible, rtc)
        } else {
            compagnon::synchroniser_horloge_paradise(
                &self.machine.bus.flash.data,
                self.machine.edition,
                cible,
                rtc,
            )
        };
        match res {
            Ok(modif) => {
                let msg = self
                    .i18n
                    .t_args("prefs.sync_clock_done", &[("date", &format_horloge(cible))]);
                self.appliquer_modif_compagnon(modif, msg, false);
            }
            Err(err) => self.espace.erreur = Some(err),
        }
    }

    fn appliquer_solde_flash(&mut self, apres: u32) {
        let res = if self.machine.periph.display.my_lab {
            compagnon::modifier_points_mylab(&self.machine.bus.flash.data, apres)
        } else {
            compagnon::modifier_points(&self.machine.bus.flash.data, self.machine.edition, apres)
        };
        match res {
            Ok(modif) => {
                let msg = self
                    .i18n
                    .t_args("gp.flash_done", &[("n", &apres.to_string())]);
                self.appliquer_modif_compagnon(modif, msg, false);
            }
            Err(e) => {
                self.espace.erreur = Some(e);
            }
        }
    }

    pub(super) fn page_bonus(&mut self, ui: &mut egui::Ui, ctx: &Context) {
        if self.machine.empreinte.is_none() {
            carte(ui, |ui| {
                titre(ui, self.i18n.t("nav.bonus"));
                info(ui, self.i18n.t("bonus.empty"));
            });
            return;
        }
        self.assurer_catalogue();

        if self.machine.periph.display.my_lab {
            self.page_bonus_mylab(ui, ctx);
            return;
        }

        // Sous-onglets clairs et compacts pour Paradise.
        ui.horizontal_wrapped(|ui| {
            for (idx, cle) in [
                "bonus.tab_general",
                "bonus.tab_fields",
                "bonus.tab_items",
                "bonus.tab_missions",
                "bonus.tab_clock",
            ]
            .iter()
            .enumerate()
            {
                if ui
                    .selectable_label(self.espace.bonus_onglet == idx, self.i18n.t(cle))
                    .clicked()
                {
                    self.espace.bonus_onglet = idx;
                }
            }
        });
        ui.add_space(4.);

        let etat = compagnon::inspecter(&self.machine.bus.flash.data, self.machine.edition);
        match self.espace.bonus_onglet {
            0 => {
                let source = self
                    .solde_sram()
                    .map(|s| (s, true))
                    .or_else(|| etat.as_ref().map(|e| (e.points, false)));
                self.carte_portefeuille_valeur(ui, source, None);
                self.carte_soins_et_editeur(ui, ctx, etat.as_ref());
                self.carte_revivre(ui, ctx, etat.as_ref());
            }
            1 => {
                self.carte_champs_et_swap(ui, ctx, etat.as_ref());
                self.carte_revivre(ui, ctx, etat.as_ref());
            }
            2 => {
                self.carte_sac_paradise(ui, ctx, etat.as_ref());
                self.carte_arc2(ui, ctx, etat.as_ref());
            }
            3 => {
                self.carte_missions_paradise(ui, etat.as_ref());
            }
            _ => {
                self.carte_horloge_paradise(ui, etat.as_ref());
                self.carte_visites_paradise(ui, etat.as_ref());
            }
        }
    }

    fn page_bonus_mylab(&mut self, ui: &mut egui::Ui, ctx: &Context) {
        ui.horizontal_wrapped(|ui| {
            for (idx, cle) in [
                "bonus.tab_general",
                "bonus.tab_items",
                "bonus.tab_missions",
                "bonus.tab_clock",
            ]
            .iter()
            .enumerate()
            {
                if ui
                    .selectable_label(self.espace.bonus_onglet == idx, self.i18n.t(cle))
                    .clicked()
                {
                    self.espace.bonus_onglet = idx;
                }
            }
        });
        ui.add_space(4.);
        let etat = compagnon::inspecter_mylab(&self.machine.bus.flash.data);
        match self.espace.bonus_onglet {
            0 => {
                self.carte_portefeuille_valeur(
                    ui,
                    etat.as_ref().map(|e| (e.points, false)),
                    etat.as_ref().map(|e| e.niveau),
                );
                self.carte_niveau_mylab(ui, etat.as_ref());
            }
            1 => {
                self.carte_sac_mylab(ui, ctx, etat.as_ref());
            }
            2 => {
                self.carte_tresors_mylab(ui, etat.as_ref());
            }
            _ => {
                self.carte_horloge_mylab(ui, etat.as_ref());
            }
        }
    }

    fn carte_portefeuille_valeur(
        &mut self,
        ui: &mut egui::Ui,
        source: Option<(u32, bool)>,
        niveau_mylab: Option<u8>,
    ) {
        carte(ui, |ui| {
            titre(ui, self.i18n.t("gp.title"));
            let Some((n, mode_sram)) = source else {
                self.espace.credit = None;
                info(ui, self.i18n.t("gp.unavailable_all"));
                return;
            };
            if let Some(lvl) = niveau_mylab {
                info(
                    ui,
                    self.i18n
                        .t_args("bonus.mylab_level", &[("lvl", &lvl.to_string())]),
                );
            }
            if self.espace.credit.is_some_and(|(ancien, _)| ancien != n) {
                self.espace.credit = None;
            }
            ui.horizontal_wrapped(|ui| {
                badge(ui, self.i18n.t_args("gp.balance", &[("n", &n.to_string())]));
                for ajout in AJOUTS {
                    if let Some(cible) = total(n, ajout) {
                        if ui.button(format!("+{ajout} G")).clicked() {
                            self.espace.credit = Some((n, cible));
                            self.espace.information = None;
                        }
                    } else {
                        ui.add_enabled(false, egui::Button::new(format!("+{ajout} G")));
                    }
                }
            });
            ui.horizontal_wrapped(|ui| {
                ui.label(self.i18n.t("gp.manual"));
                let champ = ui.add(
                    egui::TextEdit::singleline(&mut self.espace.saisie_gp)
                        .desired_width(104.)
                        .hint_text("0 - 99999"),
                );
                let cible = cible_manuelle(&self.espace.saisie_gp, n);
                let entree = champ.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if ui
                    .add_enabled(cible.is_some(), egui::Button::new(self.i18n.t("gp.set")))
                    .clicked()
                    || entree
                {
                    if let Some(m) = cible {
                        self.espace.credit = Some((n, m));
                        self.espace.information = None;
                    }
                }
                if !self.espace.saisie_gp.trim().is_empty() && cible.is_none() {
                    info(ui, self.i18n.t("gp.range"));
                }
            });
            if let Some((avant, apres)) = self.espace.credit {
                ui.strong(self.i18n.t_args(
                    "gp.confirm",
                    &[("n", &avant.to_string()), ("m", &apres.to_string())],
                ));
                info(ui, self.i18n.t("gp.safe"));
                ui.horizontal_wrapped(|ui| {
                    if bouton(ui, self.i18n.t("gp.apply")) {
                        if mode_sram {
                            self.appliquer_solde_sram(avant, apres);
                        } else {
                            self.appliquer_solde_flash(apres);
                        }
                    }
                    if ui.button(self.i18n.t("save.cancel")).clicked() {
                        self.espace.credit = None;
                    }
                });
            }
        });
    }

    fn carte_soins_et_editeur(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &Context,
        etat: Option<&EtatParadise>,
    ) {
        carte(ui, |ui| {
            titre(ui, self.i18n.t("bonus.care_title"));
            let Some(e) = etat else {
                info(ui, self.i18n.t("bonus.no_save"));
                return;
            };
            let nom_tama = self.espace.catalogue.nom_personnage(e.id);
            let portrait = if e.vivant {
                self.portrait_texture(ctx, e.id, (e.couleur_corps as usize).min(15))
            } else {
                None
            };
            ui.horizontal(|ui| {
                if let Some(tex) = portrait {
                    ui.image((tex.id(), vec2(52., 52.)));
                }
                ui.vertical(|ui| {
                    if e.vivant {
                        ui.label(
                            egui::RichText::new(format!("{nom_tama} (#{})", e.id))
                                .strong()
                                .size(16.),
                        );
                    }
                    ui.label(self.i18n.t_args(
                        "bonus.stats",
                        &[
                            ("lvl", &e.niveau.to_string()),
                            ("hunger", &e.faim.to_string()),
                            ("happy", &e.bonheur.to_string()),
                            ("age", &e.age.to_string()),
                        ],
                    ));
                    ui.horizontal_wrapped(|ui| {
                        badge(
                            ui,
                            self.i18n.t(if e.malade != 0 {
                                "bonus.sick"
                            } else {
                                "bonus.healthy"
                            }),
                        );
                        if e.caca > 0 {
                            badge(
                                ui,
                                self.i18n
                                    .t_args("bonus.poop_count", &[("n", &e.caca.to_string())]),
                            );
                        }
                    });
                });
            });
            ui.add_space(4.);
            let peut_evoluer = e.vivant && (1..=4).contains(&e.stage);
            ui.horizontal_wrapped(|ui| {
                if ui
                    .add_enabled(e.vivant, egui::Button::new(self.i18n.t("bonus.care_btn")))
                    .clicked()
                {
                    match compagnon::soigner_et_combler(
                        &self.machine.bus.flash.data,
                        self.machine.edition,
                    ) {
                        Ok(modif) => {
                            let msg = self.i18n.t("bonus.care_done");
                            self.appliquer_modif_compagnon(modif, msg, false);
                        }
                        Err(err) => self.espace.erreur = Some(err),
                    }
                }
                let btn_evo = ui.add_enabled(
                    peut_evoluer,
                    egui::Button::new(self.i18n.t("bonus.evolve")),
                );
                if btn_evo.clicked() {
                    let mins = self.espace.catalogue.minutes_evolution(e.id);
                    match compagnon::declencher_evolution_paradise(
                        &self.machine.bus.flash.data,
                        self.machine.edition,
                        mins,
                    ) {
                        Ok(modif) => {
                            let msg = self.i18n.t("bonus.evolve_done");
                            self.appliquer_modif_compagnon(modif, msg, false);
                        }
                        Err(err) => self.espace.erreur = Some(err),
                    }
                }
                if e.vivant && e.stage >= 5 {
                    btn_evo.on_disabled_hover_text(self.i18n.t("bonus.evolve_adult"));
                }
            });

            // Controle direct du niveau de planete (toujours visible en 1 clic).
            ui.add_space(4.);
            let mut nouveau_niveau: Option<u8> = None;
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    egui::RichText::new(format!("{} : {}/10", self.i18n.t("bonus.level"), e.niveau))
                        .strong(),
                );
                if ui
                    .add_enabled(e.niveau > 0, egui::Button::new("-1").small())
                    .clicked()
                {
                    nouveau_niveau = Some(e.niveau - 1);
                }
                if ui
                    .add_enabled(e.niveau < 10, egui::Button::new("+1").small())
                    .clicked()
                {
                    nouveau_niveau = Some(e.niveau + 1);
                }
                if ui
                    .add_enabled(e.niveau < 10, egui::Button::new(self.i18n.t("bonus.max_btn")).small())
                    .clicked()
                {
                    nouveau_niveau = Some(10);
                }
            });
            if let Some(lvl) = nouveau_niveau {
                let edits = EditsParadise {
                    niveau: Some(lvl),
                    ..Default::default()
                };
                match compagnon::appliquer_editions_paradise(
                    &self.machine.bus.flash.data,
                    self.machine.edition,
                    &edits,
                ) {
                    Ok(modif) => {
                        let msg = self.i18n.t("bonus.edited");
                        self.appliquer_modif_compagnon(modif, msg, false);
                    }
                    Err(err) => self.espace.erreur = Some(err),
                }
            }

            // Editeur rapide de parametres (niveau, age, carburant, erreurs, palette).
            ui.add_space(4.);
            ui.collapsing(self.i18n.t("bonus.editor_title"), |ui| {
                let mut edits = EditsParadise::default();
                ui.horizontal_wrapped(|ui| {
                    ui.label(self.i18n.t("bonus.level"));
                    for lvl in [0u8, 3, 5, 8, 10] {
                        if ui
                            .selectable_label(e.niveau == lvl, format!("Lv.{lvl}"))
                            .clicked()
                            && e.niveau != lvl
                        {
                            edits.niveau = Some(lvl);
                        }
                    }
                    if e.niveau < 10 && ui.small_button("+1").clicked() {
                        edits.niveau = Some(e.niveau + 1);
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    ui.label(format!("{} : {}", self.i18n.t("bonus.age"), e.age));
                    if ui.small_button("+1").clicked() {
                        edits.age = Some(e.age.saturating_add(1).min(999));
                    }
                    if ui.small_button("+5").clicked() {
                        edits.age = Some(e.age.saturating_add(5).min(999));
                    }
                    if e.age > 0 && ui.small_button("0").clicked() {
                        edits.age = Some(0);
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    ui.label(format!("{} : {}/60", self.i18n.t("bonus.fuel"), e.carburant));
                    if e.carburant < 60 && ui.small_button("60/60").clicked() {
                        edits.carburant = Some(60);
                    }
                    ui.label(format!(
                        "{} : {}",
                        self.i18n.t("bonus.mistakes"),
                        e.erreurs_soin
                    ));
                    if e.erreurs_soin > 0 && ui.small_button("0").clicked() {
                        edits.erreurs_soin = Some(0);
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    ui.label(format!(
                        "{} : {}",
                        self.i18n.t("bonus.color"),
                        e.couleur_corps
                    ));
                    if ui.small_button("-").clicked() {
                        edits.couleur_corps = Some(if e.couleur_corps == 0 {
                            15
                        } else {
                            e.couleur_corps - 1
                        });
                    }
                    if ui.small_button("+").clicked() {
                        edits.couleur_corps = Some((e.couleur_corps + 1) % 16);
                    }
                });
                if edits.niveau.is_some()
                    || edits.age.is_some()
                    || edits.carburant.is_some()
                    || edits.erreurs_soin.is_some()
                    || edits.couleur_corps.is_some()
                {
                    match compagnon::appliquer_editions_paradise(
                        &self.machine.bus.flash.data,
                        self.machine.edition,
                        &edits,
                    ) {
                        Ok(modif) => {
                            let msg = self.i18n.t("bonus.edited");
                            self.appliquer_modif_compagnon(modif, msg, false);
                        }
                        Err(err) => self.espace.erreur = Some(err),
                    }
                }
            });
        });
    }

    fn carte_revivre(&mut self, ui: &mut egui::Ui, ctx: &Context, etat: Option<&EtatParadise>) {
        carte(ui, |ui| {
            titre(ui, self.i18n.t("bonus.revive_title"));
            info(ui, self.i18n.t("bonus.revive_desc"));
            let Some(e) = etat else {
                info(ui, self.i18n.t("bonus.no_save"));
                return;
            };
            let deces_actif = self.reprises.deces() || !e.vivant;
            if deces_actif {
                ui.horizontal_wrapped(|ui| {
                    if bouton(ui, self.i18n.t("bonus.revive_now")) {
                        self.espace.action_bonus =
                            Some(ActionBonus::Ressusciter { etoile: None });
                    }
                    if self.reprises.deces()
                        && ui.button(self.i18n.t("bonus.revive_checkpoint")).clicked()
                    {
                        self.aller(Onglet::Sauvegardes);
                        self.espace.secours = true;
                    }
                });
            }
            if !e.etoiles.is_empty() {
                ui.add_space(4.);
                ui.label(egui::RichText::new(self.i18n.t("bonus.revive_stars")).strong());
                for star in &e.etoiles {
                    let nom = self.espace.catalogue.nom_personnage(star.id);
                    let tex = self.portrait_texture(ctx, star.id, 0);
                    ui.horizontal_wrapped(|ui| {
                        if let Some(t) = tex {
                            ui.image((t.id(), vec2(36., 36.)));
                        }
                        ui.label(format!(
                            "{} · {}",
                            nom,
                            self.i18n.t_args(
                                "bonus.revive_star_row",
                                &[
                                    ("slot", &(star.slot + 1).to_string()),
                                    ("id", &star.id.to_string()),
                                    ("age", &star.age.to_string()),
                                ],
                            )
                        ));
                        if ui.button(self.i18n.t("bonus.revive_star_btn")).clicked() {
                            self.espace.action_bonus = Some(ActionBonus::Ressusciter {
                                etoile: Some(star.slot),
                            });
                        }
                        if e.vivant && ui.small_button(self.i18n.t("bonus.delete_star")).clicked() {
                            self.espace.action_bonus = Some(ActionBonus::SupprimerEtoile {
                                slot: star.slot,
                                id: star.id,
                            });
                        }
                    });
                }
            } else if !deces_actif {
                info(ui, self.i18n.t("bonus.revive_none"));
            }

            match self.espace.action_bonus.clone() {
                Some(ActionBonus::Ressusciter { etoile }) => {
                    ui.separator();
                    ui.strong(self.i18n.t("bonus.revive_confirm"));
                    ui.horizontal_wrapped(|ui| {
                        if bouton(ui, self.i18n.t("gp.apply")) {
                            match compagnon::ressusciter(
                                &self.machine.bus.flash.data,
                                self.machine.edition,
                                etoile,
                            ) {
                                Ok(modif) => {
                                    let msg = self.i18n.t("bonus.revive_done");
                                    self.appliquer_modif_compagnon(modif, msg, true);
                                }
                                Err(err) => {
                                    self.espace.erreur = Some(err);
                                    self.espace.action_bonus = None;
                                }
                            }
                        }
                        if ui.button(self.i18n.t("save.cancel")).clicked() {
                            self.espace.action_bonus = None;
                        }
                    });
                }
                Some(ActionBonus::SupprimerEtoile { slot, id }) => {
                    let nom = self.espace.catalogue.nom_personnage(id);
                    ui.separator();
                    ui.strong(self.i18n.t_args("bonus.confirm_star_del", &[("name", &nom)]));
                    ui.horizontal_wrapped(|ui| {
                        if bouton(ui, self.i18n.t("gp.apply")) {
                            match compagnon::supprimer_etoile(
                                &self.machine.bus.flash.data,
                                self.machine.edition,
                                slot,
                            ) {
                                Ok(modif) => {
                                    let msg = self.i18n.t("bonus.star_deleted");
                                    self.appliquer_modif_compagnon(modif, msg, false);
                                }
                                Err(err) => {
                                    self.espace.erreur = Some(err);
                                    self.espace.action_bonus = None;
                                }
                            }
                        }
                        if ui.button(self.i18n.t("save.cancel")).clicked() {
                            self.espace.action_bonus = None;
                        }
                    });
                }
                _ => {}
            }
        });
    }

    fn carte_champs_et_swap(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &Context,
        etat: Option<&EtatParadise>,
    ) {
        carte(ui, |ui| {
            titre(ui, self.i18n.t("bonus.swap_title"));
            info(ui, self.i18n.t("bonus.swap_desc"));
            let Some(e) = etat else {
                info(ui, self.i18n.t("bonus.no_save"));
                return;
            };
            if e.residents.is_empty() {
                info(ui, self.i18n.t("bonus.swap_empty"));
                return;
            }
            let peut_swap = e.stage == 5 && e.fantome_actif_valide;
            if !peut_swap {
                info(
                    ui,
                    self.i18n
                        .t_args("bonus.swap_need_adult", &[("stage", &e.stage.to_string())]),
                );
            }
            for res in &e.residents {
                let nom = self.espace.catalogue.nom_personnage(res.id);
                let tex = self.portrait_texture(ctx, res.id, 0);
                ui.horizontal_wrapped(|ui| {
                    if let Some(t) = tex {
                        ui.image((t.id(), vec2(38., 38.)));
                    }
                    ui.label(format!(
                        "{} · {}",
                        nom,
                        self.i18n.t_args(
                            "bonus.swap_row",
                            &[
                                ("field", res.nom_champ),
                                ("slot", &(res.slot + 1).to_string()),
                                ("id", &res.id.to_string()),
                            ],
                        )
                    ));
                    if ui
                        .add_enabled(peut_swap, egui::Button::new(self.i18n.t("bonus.swap_btn")))
                        .clicked()
                    {
                        self.espace.action_bonus = Some(ActionBonus::Echanger {
                            champ: res.champ,
                            slot: res.slot,
                            id: res.id,
                            nom_champ: res.nom_champ,
                        });
                    }
                    for autre in 0..3 {
                        if autre != res.champ {
                            let label = self
                                .i18n
                                .t_args("bonus.move_to", &[("field", e.noms_champs[autre])]);
                            if ui.small_button(label).clicked() {
                                self.espace.action_bonus = Some(ActionBonus::Deplacer {
                                    de_champ: res.champ,
                                    de_slot: res.slot,
                                    vers_champ: autre,
                                    id: res.id,
                                });
                            }
                        }
                    }
                    if ui.small_button(self.i18n.t("bonus.remove")).clicked() {
                        self.espace.action_bonus = Some(ActionBonus::RetirerResident {
                            champ: res.champ,
                            slot: res.slot,
                            id: res.id,
                        });
                    }
                });
            }

            match self.espace.action_bonus.clone() {
                Some(ActionBonus::Echanger {
                    champ,
                    slot,
                    id,
                    nom_champ,
                }) => {
                    ui.separator();
                    ui.strong(self.i18n.t_args(
                        "bonus.swap_confirm",
                        &[
                            ("cur", &e.id.to_string()),
                            ("target", &id.to_string()),
                            ("field", nom_champ),
                        ],
                    ));
                    ui.horizontal_wrapped(|ui| {
                        if bouton(ui, self.i18n.t("gp.apply")) {
                            match compagnon::echanger_avec_resident(
                                &self.machine.bus.flash.data,
                                self.machine.edition,
                                champ,
                                slot,
                            ) {
                                Ok(modif) => {
                                    let msg = self
                                        .i18n
                                        .t_args("bonus.swap_done", &[("id", &id.to_string())]);
                                    self.appliquer_modif_compagnon(modif, msg, false);
                                }
                                Err(err) => {
                                    self.espace.erreur = Some(err);
                                    self.espace.action_bonus = None;
                                }
                            }
                        }
                        if ui.button(self.i18n.t("save.cancel")).clicked() {
                            self.espace.action_bonus = None;
                        }
                    });
                }
                Some(ActionBonus::Deplacer {
                    de_champ,
                    de_slot,
                    vers_champ,
                    id,
                }) => {
                    let nom = self.espace.catalogue.nom_personnage(id);
                    let champ_nom = e.noms_champs[vers_champ];
                    ui.separator();
                    ui.strong(self.i18n.t_args(
                        "bonus.confirm_move",
                        &[("name", &nom), ("field", champ_nom)],
                    ));
                    ui.horizontal_wrapped(|ui| {
                        if bouton(ui, self.i18n.t("gp.apply")) {
                            match compagnon::deplacer_resident(
                                &self.machine.bus.flash.data,
                                self.machine.edition,
                                de_champ,
                                de_slot,
                                vers_champ,
                            ) {
                                Ok(modif) => {
                                    let msg = self
                                        .i18n
                                        .t_args("bonus.moved", &[("field", champ_nom)]);
                                    self.appliquer_modif_compagnon(modif, msg, false);
                                }
                                Err(err) => {
                                    self.espace.erreur = Some(err);
                                    self.espace.action_bonus = None;
                                }
                            }
                        }
                        if ui.button(self.i18n.t("save.cancel")).clicked() {
                            self.espace.action_bonus = None;
                        }
                    });
                }
                Some(ActionBonus::RetirerResident { champ, slot, id }) => {
                    let nom = self.espace.catalogue.nom_personnage(id);
                    ui.separator();
                    ui.strong(self.i18n.t_args("bonus.confirm_remove", &[("name", &nom)]));
                    ui.horizontal_wrapped(|ui| {
                        if bouton(ui, self.i18n.t("gp.apply")) {
                            match compagnon::retirer_resident(
                                &self.machine.bus.flash.data,
                                self.machine.edition,
                                champ,
                                slot,
                            ) {
                                Ok(modif) => {
                                    let msg = self.i18n.t("bonus.removed");
                                    self.appliquer_modif_compagnon(modif, msg, false);
                                }
                                Err(err) => {
                                    self.espace.erreur = Some(err);
                                    self.espace.action_bonus = None;
                                }
                            }
                        }
                        if ui.button(self.i18n.t("save.cancel")).clicked() {
                            self.espace.action_bonus = None;
                        }
                    });
                }
                _ => {}
            }
        });
    }

    fn carte_sac_paradise(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &Context,
        etat: Option<&EtatParadise>,
    ) {
        carte(ui, |ui| {
            let Some(e) = etat else {
                titre(ui, self.i18n.t("bonus.items_title"));
                info(ui, self.i18n.t("bonus.no_save"));
                return;
            };
            titre(
                ui,
                self.i18n
                    .t_args("bonus.bag_title", &[("n", &e.sac.len().to_string())]),
            );

            let mut par_id: std::collections::HashMap<u16, (usize, u8, u8)> =
                std::collections::HashMap::new();
            for item in &e.sac {
                par_id.insert(item.id, (item.slot, item.quantite, item.reserve));
            }

            // Barre de recherche + filtre "Dans mon sac".
            ui.horizontal_wrapped(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.espace.filtre_objets)
                        .hint_text(self.i18n.t("bonus.bag_search"))
                        .desired_width(210.),
                );
                let lbl_sac = self
                    .i18n
                    .t_args("bonus.in_bag_only", &[("n", &e.sac.len().to_string())]);
                if ui
                    .selectable_label(self.espace.sac_seulement, lbl_sac)
                    .clicked()
                {
                    self.espace.sac_seulement = !self.espace.sac_seulement;
                }
            });

            // Filtres par categorie d'objet.
            ui.horizontal_wrapped(|ui| {
                for (cat, cle) in [
                    (0u8, "bonus.cat_all"),
                    (1, "bonus.cat_food"),
                    (2, "bonus.cat_snacks"),
                    (3, "bonus.cat_toys"),
                    (4, "bonus.cat_outdoor"),
                    (5, "bonus.cat_acc"),
                    (7, "bonus.cat_planet"),
                ] {
                    if ui
                        .selectable_label(self.espace.categorie_objets == cat, self.i18n.t(cle))
                        .clicked()
                    {
                        self.espace.categorie_objets = cat;
                    }
                }
            });
            ui.add_space(4.);

            let q = self.espace.filtre_objets.trim().to_lowercase();
            let cat = self.espace.categorie_objets;
            let sac_seul = self.espace.sac_seulement;
            let elements: Vec<(u16, String, Option<u16>)> = self
                .espace
                .catalogue
                .objets
                .iter()
                .filter(|o| {
                    let ok_cat = match cat {
                        0 => true,
                        5 => matches!(o.categorie, 5 | 6),
                        7 => matches!(o.categorie, 7 | 8),
                        c => o.categorie == c,
                    };
                    let ok_sac = !sac_seul || par_id.contains_key(&o.id);
                    let ok_q = q.is_empty()
                        || o.nom.to_lowercase().contains(&q)
                        || o.id.to_string().contains(&q);
                    ok_cat && ok_sac && ok_q
                })
                .map(|o| (o.id, o.nom.clone(), o.prix))
                .collect();

            let mut action_modif: Option<(usize, u8)> = None;
            let mut action_ajout: Option<u16> = None;

            if elements.is_empty() {
                info(ui, self.i18n.t("bonus.bag_empty"));
            } else {
                let largeur = ui.available_width();
                let cols = ((largeur + 8.) / 142.).floor().clamp(2., 5.) as usize;
                let carte_w = ((largeur - 8. * (cols.saturating_sub(1) as f32)) / cols as f32)
                    .max(118.)
                    .floor();
                let lbl_add = self.i18n.t("bonus.add_one");

                egui::ScrollArea::vertical()
                    .id_salt("galerie-paradise")
                    .max_height(390.)
                    .show(ui, |ui| {
                        for ligne in elements.chunks(cols) {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 8.;
                                for (id, nom, prix) in ligne {
                                    let possession = par_id.get(id).copied();
                                    let tex = self.icone_objet_texture(ctx, *id);
                                    let bord = if possession.is_some() {
                                        egui::Stroke::new(1.3_f32, egui::Color32::from_rgb(162, 134, 245))
                                    } else {
                                        egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(56, 52, 74))
                                    };
                                    egui::Frame::new()
                                        .fill(egui::Color32::from_rgb(30, 27, 43))
                                        .stroke(bord)
                                        .corner_radius(10.)
                                        .inner_margin(egui::Margin::same(8))
                                        .show(ui, |ui| {
                                            ui.set_width((carte_w - 18.).max(96.));
                                            ui.vertical_centered(|ui| {
                                                // Socle miniature pixel-art.
                                                egui::Frame::new()
                                                    .fill(egui::Color32::from_rgb(19, 17, 29))
                                                    .corner_radius(8.)
                                                    .inner_margin(egui::Margin::same(4))
                                                    .show(ui, |ui| {
                                                        if let Some(t) = tex {
                                                            ui.image((t.id(), vec2(48., 48.)));
                                                        } else {
                                                            ui.allocate_exact_size(
                                                                vec2(48., 48.),
                                                                egui::Sense::hover(),
                                                            );
                                                        }
                                                    });
                                                ui.add_space(4.);
                                                let court = if nom.chars().count() > 15 {
                                                    let t: String = nom.chars().take(14).collect();
                                                    format!("{t}…")
                                                } else {
                                                    nom.clone()
                                                };
                                                ui.label(
                                                    egui::RichText::new(court).strong().size(12.5),
                                                )
                                                .on_hover_text(format!("{nom} (#{id})"));
                                                if let Some(p) = prix {
                                                    ui.label(
                                                        egui::RichText::new(format!("{p} G"))
                                                            .size(11.)
                                                            .color(egui::Color32::from_rgb(166, 160, 190)),
                                                    );
                                                } else {
                                                    ui.label(
                                                        egui::RichText::new(format!("#{id}"))
                                                            .size(11.)
                                                            .color(egui::Color32::from_rgb(130, 125, 152)),
                                                    );
                                                }
                                                ui.add_space(3.);
                                                if let Some((slot, qte, res)) = possession {
                                                    ui.horizontal(|ui| {
                                                        if ui.small_button("-").clicked() {
                                                            action_modif = Some((slot, qte - 1));
                                                        }
                                                        ui.label(
                                                            egui::RichText::new(format!("×{qte}"))
                                                                .strong()
                                                                .color(egui::Color32::from_rgb(196, 178, 255)),
                                                        );
                                                        let max_q = 15u8.saturating_sub(res);
                                                        if ui
                                                            .add_enabled(
                                                                qte < max_q,
                                                                egui::Button::new("+").small(),
                                                            )
                                                            .clicked()
                                                        {
                                                            action_modif = Some((slot, qte + 1));
                                                        }
                                                    });
                                                } else if ui.small_button(&lbl_add).clicked() {
                                                    action_ajout = Some(*id);
                                                }
                                            });
                                        });
                                }
                            });
                            ui.add_space(8.);
                        }
                    });
            }

            if let Some((slot, qte)) = action_modif {
                match compagnon::modifier_sac_paradise(
                    &self.machine.bus.flash.data,
                    self.machine.edition,
                    slot,
                    qte,
                ) {
                    Ok(m) => {
                        let msg = self.i18n.t("bonus.bag_updated");
                        self.appliquer_modif_compagnon(m, msg, false);
                    }
                    Err(err) => self.espace.erreur = Some(err),
                }
            } else if let Some(id) = action_ajout {
                match compagnon::ajouter_objet_sac_paradise(
                    &self.machine.bus.flash.data,
                    self.machine.edition,
                    id,
                    1,
                ) {
                    Ok(m) => {
                        let msg = self.i18n.t("bonus.bag_updated");
                        self.appliquer_modif_compagnon(m, msg, false);
                    }
                    Err(err) => self.espace.erreur = Some(err),
                }
            }
        });
    }

    fn carte_arc2(&mut self, ui: &mut egui::Ui, ctx: &Context, etat: Option<&EtatParadise>) {
        carte(ui, |ui| {
            let n = etat.map(|e| e.arc2_installes.len()).unwrap_or(0);
            titre(
                ui,
                self.i18n
                    .t_args("bonus.arc2_title", &[("n", &n.to_string())]),
            );
            let Some(e) = etat else {
                info(ui, self.i18n.t("bonus.no_save"));
                return;
            };
            self.assurer_arc2_locaux(false);
            let fr = self.i18n.language() == Language::Fr;
            ui.horizontal_wrapped(|ui| {
                if ui.button(self.i18n.t("bonus.arc2_import")).clicked() {
                    if let Some(p) = rfd::FileDialog::new()
                        .add_filter("ARC2 Lab Item", &["bin", "arc", "arc2"])
                        .pick_file()
                    {
                        match std::fs::read(&p) {
                            Ok(bytes) => {
                                if let Some(obj) = catalogue::analyser_objet_arc2_lang(&bytes, fr) {
                                    let nom = obj.nom.clone();
                                    match compagnon::installer_objet_arc2(
                                        &self.machine.bus.flash.data,
                                        self.machine.edition,
                                        &obj,
                                    ) {
                                        Ok(m) => {
                                            self.espace.icones_arc2.clear();
                                            let msg = self
                                                .i18n
                                                .t_args("bonus.arc2_installed", &[("name", &nom)]);
                                            self.appliquer_modif_compagnon(m, msg, false);
                                        }
                                        Err(err) => self.espace.erreur = Some(err),
                                    }
                                } else {
                                    self.espace.erreur = Some(self.i18n.t("bonus.arc2_invalid"));
                                }
                            }
                            Err(err) => self.espace.erreur = Some(err.to_string()),
                        }
                    }
                }
                if ui.button(self.i18n.t("bonus.arc2_rescan")).clicked() {
                    self.espace.actualiser();
                    self.assurer_arc2_locaux(true);
                }
            });
            if e.arc2_installes.is_empty() {
                info(ui, self.i18n.t("bonus.arc2_empty"));
            } else {
                ui.add_space(4.);
                let mut a_retirer: Option<usize> = None;
                let lbl_retirer = self.i18n.t("bonus.remove");
                ui.horizontal_wrapped(|ui| {
                    for slot in &e.arc2_installes {
                        let tex = self.icone_arc2_texture(ctx, slot.slot, slot.id, slot.adresse);
                        egui::Frame::new()
                            .fill(egui::Color32::from_rgb(30, 27, 43))
                            .stroke(egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(76, 68, 108)))
                            .corner_radius(10.)
                            .inner_margin(egui::Margin::same(8))
                            .show(ui, |ui| {
                                ui.set_width(126.);
                                ui.vertical_centered(|ui| {
                                    egui::Frame::new()
                                        .fill(egui::Color32::from_rgb(19, 17, 29))
                                        .corner_radius(8.)
                                        .inner_margin(egui::Margin::same(4))
                                        .show(ui, |ui| {
                                            if let Some(t) = tex {
                                                ui.image((t.id(), vec2(44., 44.)));
                                            } else {
                                                ui.allocate_exact_size(
                                                    vec2(44., 44.),
                                                    egui::Sense::hover(),
                                                );
                                            }
                                        });
                                    ui.add_space(3.);
                                    ui.label(egui::RichText::new(&slot.nom).strong().size(12.));
                                    ui.label(
                                        egui::RichText::new(format!(
                                            "Slot #{} · ID {}",
                                            slot.slot + 1,
                                            slot.id
                                        ))
                                        .size(10.5)
                                        .color(egui::Color32::from_rgb(150, 145, 176)),
                                    );
                                    if ui.small_button(&lbl_retirer).clicked() {
                                        a_retirer = Some(slot.slot);
                                    }
                                });
                            });
                    }
                });
                if let Some(s) = a_retirer {
                    match compagnon::retirer_objet_arc2(
                        &self.machine.bus.flash.data,
                        self.machine.edition,
                        s,
                    ) {
                        Ok(m) => {
                            self.espace.icones_arc2.clear();
                            let msg = self.i18n.t("bonus.arc2_removed");
                            self.appliquer_modif_compagnon(m, msg, false);
                        }
                        Err(err) => self.espace.erreur = Some(err),
                    }
                }
            }

            // Bibliotheque locale extraite a la volee des dumps de l'utilisateur (My Lab / Paradise).
            ui.separator();
            let nb_locaux = self.espace.arc2_locaux.len();
            ui.label(
                egui::RichText::new(self.i18n.t_args(
                    "bonus.arc2_local_title",
                    &[("n", &nb_locaux.to_string())],
                ))
                .strong(),
            );
            info(ui, self.i18n.t("bonus.arc2_local_desc"));
            if nb_locaux == 0 {
                info(ui, self.i18n.t("bonus.arc2_local_empty"));
                return;
            }

            let installes_chk: std::collections::HashSet<u32> = e
                .arc2_installes
                .iter()
                .filter_map(|s| {
                    let b = self.machine.bus.flash.data.get(s.adresse + 4..s.adresse + 8)?;
                    Some(u32::from_le_bytes(b.try_into().ok()?))
                })
                .collect();
            let q = self.espace.filtre_objets.trim().to_lowercase();
            let indices: Vec<usize> = self
                .espace
                .arc2_locaux
                .iter()
                .enumerate()
                .filter(|(_, it)| {
                    q.is_empty()
                        || it.objet.nom.to_lowercase().contains(&q)
                        || it.source.to_lowercase().contains(&q)
                        || it.objet.id.to_string().contains(&q)
                })
                .map(|(idx, _)| idx)
                .collect();

            let mut a_installer: Option<usize> = None;
            let largeur = ui.available_width();
            let cols = ((largeur + 8.) / 142.).floor().clamp(2., 5.) as usize;
            let carte_w = ((largeur - 8. * (cols.saturating_sub(1) as f32)) / cols as f32)
                .max(118.)
                .floor();
            let lbl_install = self.i18n.t("bonus.arc2_install");
            let lbl_ok = self.i18n.t("bonus.arc2_installed_badge");

            egui::ScrollArea::vertical()
                .id_salt("arc2-locaux-grid")
                .max_height(320.)
                .show(ui, |ui| {
                    for ligne in indices.chunks(cols) {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 8.;
                            for &idx in ligne {
                                let (empreinte, id, nom, source, octets) = {
                                    let it = &self.espace.arc2_locaux[idx];
                                    (
                                        it.empreinte,
                                        it.objet.id,
                                        it.objet.nom.clone(),
                                        it.source.clone(),
                                        it.objet.octets.clone(),
                                    )
                                };
                                let deja = installes_chk.contains(&empreinte);
                                let tex = self.icone_arc2_local_texture(ctx, empreinte, &octets);
                                let bord = if deja {
                                    egui::Stroke::new(
                                        1.3_f32,
                                        egui::Color32::from_rgb(106, 206, 152),
                                    )
                                } else {
                                    egui::Stroke::new(
                                        1.0_f32,
                                        egui::Color32::from_rgb(56, 52, 74),
                                    )
                                };
                                egui::Frame::new()
                                    .fill(egui::Color32::from_rgb(30, 27, 43))
                                    .stroke(bord)
                                    .corner_radius(10.)
                                    .inner_margin(egui::Margin::same(8))
                                    .show(ui, |ui| {
                                        ui.set_width((carte_w - 18.).max(96.));
                                        ui.vertical_centered(|ui| {
                                            egui::Frame::new()
                                                .fill(egui::Color32::from_rgb(19, 17, 29))
                                                .corner_radius(8.)
                                                .inner_margin(egui::Margin::same(4))
                                                .show(ui, |ui| {
                                                    if let Some(t) = tex {
                                                        ui.image((t.id(), vec2(48., 48.)));
                                                    } else {
                                                        ui.allocate_exact_size(
                                                            vec2(48., 48.),
                                                            egui::Sense::hover(),
                                                        );
                                                    }
                                                });
                                            ui.add_space(4.);
                                            let court = if nom.chars().count() > 15 {
                                                let t: String = nom.chars().take(14).collect();
                                                format!("{t}…")
                                            } else {
                                                nom.clone()
                                            };
                                            ui.label(
                                                egui::RichText::new(court).strong().size(12.5),
                                            )
                                            .on_hover_text(format!("{nom} (ID {id} · {source})"));
                                            ui.label(
                                                egui::RichText::new(source)
                                                    .size(10.5)
                                                    .color(egui::Color32::from_rgb(150, 145, 176)),
                                            );
                                            ui.add_space(3.);
                                            if deja {
                                                ui.label(
                                                    egui::RichText::new(&lbl_ok)
                                                        .size(11.5)
                                                        .strong()
                                                        .color(egui::Color32::from_rgb(
                                                            124, 214, 162,
                                                        )),
                                                );
                                            } else if ui.small_button(&lbl_install).clicked() {
                                                a_installer = Some(idx);
                                            }
                                        });
                                    });
                            }
                        });
                        ui.add_space(8.);
                    }
                });

            if let Some(idx) = a_installer {
                let obj = self.espace.arc2_locaux[idx].objet.clone();
                let nom = obj.nom.clone();
                match compagnon::installer_objet_arc2(
                    &self.machine.bus.flash.data,
                    self.machine.edition,
                    &obj,
                ) {
                    Ok(m) => {
                        self.espace.icones_arc2.clear();
                        let msg = self
                            .i18n
                            .t_args("bonus.arc2_installed", &[("name", &nom)]);
                        self.appliquer_modif_compagnon(m, msg, false);
                    }
                    Err(err) => self.espace.erreur = Some(err),
                }
            }
        });
    }

    fn carte_missions_paradise(&mut self, ui: &mut egui::Ui, etat: Option<&EtatParadise>) {
        carte(ui, |ui| {
            let Some(e) = etat else {
                titre(ui, self.i18n.t("bonus.tab_missions"));
                info(ui, self.i18n.t("bonus.no_save"));
                return;
            };
            let done = e.missions.iter().filter(|m| m.complete).count();
            ui.horizontal_wrapped(|ui| {
                titre(
                    ui,
                    self.i18n
                        .t_args("bonus.missions_title", &[("done", &done.to_string())]),
                );
                if done < 22 && ui.button(self.i18n.t("bonus.missions_all")).clicked() {
                    let tous: Vec<(usize, bool)> = (0..22).map(|i| (i, true)).collect();
                    match compagnon::modifier_missions(
                        &self.machine.bus.flash.data,
                        self.machine.edition,
                        &tous,
                    ) {
                        Ok(m) => {
                            let msg = self.i18n.t("bonus.missions_done");
                            self.appliquer_modif_compagnon(m, msg, false);
                        }
                        Err(err) => self.espace.erreur = Some(err),
                    }
                }
            });
            for mission in &e.missions {
                let mut val = mission.complete;
                if ui.checkbox(&mut val, mission.nom).changed() {
                    match compagnon::modifier_missions(
                        &self.machine.bus.flash.data,
                        self.machine.edition,
                        &[(mission.index, val)],
                    ) {
                        Ok(m) => {
                            let msg = self.i18n.t("bonus.missions_done");
                            self.appliquer_modif_compagnon(m, msg, false);
                        }
                        Err(err) => self.espace.erreur = Some(err),
                    }
                }
            }
        });
    }

    fn carte_horloge_paradise(&mut self, ui: &mut egui::Ui, etat: Option<&EtatParadise>) {
        carte(ui, |ui| {
            titre(ui, self.i18n.t("bonus.clock_title"));
            info(ui, self.i18n.t("bonus.clock_desc"));
            let Some(h) = self.horloge_console().or_else(|| etat.and_then(|e| e.horloge)) else {
                info(ui, self.i18n.t("bonus.no_save"));
                return;
            };
            badge(
                ui,
                self.i18n
                    .t_args("bonus.clock_now", &[("date", &format_horloge(h))]),
            );
            let mut delta: Option<i64> = None;
            let mut sync_pc = false;
            ui.horizontal_wrapped(|ui| {
                for (lbl, sec) in [
                    ("-6 h", -6 * 3600),
                    ("-1 h", -3600),
                    ("+1 h", 3600),
                    ("+6 h", 6 * 3600),
                ] {
                    if ui.button(lbl).clicked() {
                        delta = Some(sec);
                    }
                }
            });
            ui.horizontal_wrapped(|ui| {
                if ui.button(self.i18n.t("bonus.clock_morning")).clicked() {
                    delta = Some(delta_vers_heure(h, 9));
                }
                if ui.button(self.i18n.t("bonus.clock_noon")).clicked() {
                    delta = Some(delta_vers_heure(h, 12));
                }
                if ui.button(self.i18n.t("bonus.clock_evening")).clicked() {
                    delta = Some(delta_vers_heure(h, 20));
                }
                if ui.button(self.i18n.t("prefs.sync_clock")).clicked() {
                    sync_pc = true;
                }
            });
            if sync_pc {
                self.synchroniser_horloge_pc();
            } else if let Some(d) = delta.filter(|&d| d != 0) {
                match compagnon::decaler_horloge_paradise(
                    &self.machine.bus.flash.data,
                    self.machine.edition,
                    d,
                ) {
                    Ok(m) => {
                        let msg = self.i18n.t("bonus.clock_done");
                        self.appliquer_modif_compagnon(m, msg, false);
                    }
                    Err(err) => self.espace.erreur = Some(err),
                }
            }
        });
    }

    fn carte_visites_paradise(&mut self, ui: &mut egui::Ui, etat: Option<&EtatParadise>) {
        carte(ui, |ui| {
            titre(ui, self.i18n.t("bonus.visit_title"));
            info(ui, self.i18n.t("bonus.visit_desc"));
            let Some(e) = etat else {
                info(ui, self.i18n.t("bonus.no_save"));
                return;
            };
            let peut_export = e.stage == 5 && e.fantome_actif_valide;
            if !peut_export {
                info(ui, self.i18n.t("bonus.visit_need_adult"));
            }
            ui.horizontal_wrapped(|ui| {
                if ui
                    .add_enabled(
                        peut_export,
                        egui::Button::new(self.i18n.t("bonus.visit_export")),
                    )
                    .clicked()
                {
                    if let Some(ghost) = compagnon::exporter_fantome_actif(
                        &self.machine.bus.flash.data,
                        self.machine.edition,
                    ) {
                        let nom = format!("tama-{}.ghost", e.id);
                        if let Some(dest) = rfd::FileDialog::new()
                            .set_file_name(&nom)
                            .add_filter("Ghost", &["ghost", "bin"])
                            .save_file()
                        {
                            match std::fs::write(&dest, &ghost) {
                                Ok(()) => {
                                    let p = dest.display().to_string();
                                    self.espace.information = Some(
                                        self.i18n.t_args("bonus.visit_exported", &[("path", &p)]),
                                    );
                                }
                                Err(err) => self.espace.erreur = Some(err.to_string()),
                            }
                        }
                    }
                }
            });
            ui.add_space(4.);
            ui.horizontal_wrapped(|ui| {
                ui.label(self.i18n.t("bonus.visit_field"));
                for i in 0..3 {
                    if ui
                        .selectable_label(self.espace.champ_visite == i, e.noms_champs[i])
                        .clicked()
                    {
                        self.espace.champ_visite = i;
                    }
                }
                if ui.button(self.i18n.t("bonus.visit_import")).clicked() {
                    if let Some(src) = rfd::FileDialog::new()
                        .add_filter("Ghost", &["ghost", "bin"])
                        .pick_file()
                    {
                        match std::fs::read(&src) {
                            Ok(bytes) => {
                                let champ = self.espace.champ_visite.min(2);
                                match compagnon::importer_fantome_dans_champ(
                                    &self.machine.bus.flash.data,
                                    self.machine.edition,
                                    champ,
                                    &bytes,
                                ) {
                                    Ok(m) => {
                                        let msg = self.i18n.t_args(
                                            "bonus.visit_imported",
                                            &[("field", e.noms_champs[champ])],
                                        );
                                        self.appliquer_modif_compagnon(m, msg, false);
                                    }
                                    Err(err) => self.espace.erreur = Some(err),
                                }
                            }
                            Err(err) => self.espace.erreur = Some(err.to_string()),
                        }
                    }
                }
            });
        });
    }

    // -----------------------------------------------------------------------
    // Cartes My Lab
    // -----------------------------------------------------------------------

    fn carte_niveau_mylab(&mut self, ui: &mut egui::Ui, etat: Option<&EtatMyLab>) {
        carte(ui, |ui| {
            titre(ui, self.i18n.t("bonus.mylab_progress"));
            let Some(e) = etat else {
                info(ui, self.i18n.t("bonus.no_save"));
                return;
            };
            ui.horizontal_wrapped(|ui| {
                for lvl in 1u8..=5 {
                    if ui
                        .selectable_label(e.niveau == lvl, format!("Lv.{lvl}"))
                        .clicked()
                        && e.niveau != lvl
                    {
                        match compagnon::modifier_niveau_mylab(&self.machine.bus.flash.data, lvl) {
                            Ok(m) => {
                                let msg = self.i18n.t("bonus.edited");
                                self.appliquer_modif_compagnon(m, msg, false);
                            }
                            Err(err) => self.espace.erreur = Some(err),
                        }
                    }
                }
            });
        });
    }

    fn carte_sac_mylab(&mut self, ui: &mut egui::Ui, ctx: &Context, etat: Option<&EtatMyLab>) {
        carte(ui, |ui| {
            let Some(e) = etat else {
                titre(ui, self.i18n.t("bonus.items_title"));
                info(ui, self.i18n.t("bonus.no_save"));
                return;
            };
            titre(
                ui,
                self.i18n
                    .t_args("bonus.bag_title", &[("n", &e.sac.len().to_string())]),
            );
            let mut par_id: std::collections::HashMap<u16, (usize, u8)> =
                std::collections::HashMap::new();
            for item in &e.sac {
                par_id.insert(item.id, (item.slot, item.quantite));
            }

            ui.horizontal_wrapped(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.espace.filtre_objets)
                        .hint_text(self.i18n.t("bonus.bag_search"))
                        .desired_width(210.),
                );
                let lbl_sac = self
                    .i18n
                    .t_args("bonus.in_bag_only", &[("n", &e.sac.len().to_string())]);
                if ui
                    .selectable_label(self.espace.sac_seulement, lbl_sac)
                    .clicked()
                {
                    self.espace.sac_seulement = !self.espace.sac_seulement;
                }
            });
            ui.horizontal_wrapped(|ui| {
                for (cat, cle) in [
                    (0u8, "bonus.cat_all"),
                    (1, "bonus.cat_food"),
                    (9, "bonus.cat_items"),
                    (13, "bonus.cat_decor"),
                ] {
                    if ui
                        .selectable_label(self.espace.categorie_objets == cat, self.i18n.t(cle))
                        .clicked()
                    {
                        self.espace.categorie_objets = cat;
                    }
                }
            });
            ui.add_space(4.);

            let q = self.espace.filtre_objets.trim().to_lowercase();
            let cat = self.espace.categorie_objets;
            let sac_seul = self.espace.sac_seulement;
            let elements: Vec<(u16, String, Option<u16>, bool)> = self
                .espace
                .catalogue
                .objets
                .iter()
                .filter(|o| {
                    let ok_cat = match cat {
                        0 => true,
                        9 => matches!(o.categorie, 9 | 10 | 11 | 12 | 14),
                        c => o.categorie == c,
                    };
                    let ok_sac = !sac_seul || par_id.contains_key(&o.id);
                    let ok_q = q.is_empty()
                        || o.nom.to_lowercase().contains(&q)
                        || o.id.to_string().contains(&q);
                    ok_cat && ok_sac && ok_q
                })
                .map(|o| (o.id, o.nom.clone(), o.prix, o.decoration))
                .collect();

            let mut action_modif: Option<(usize, u8)> = None;
            let mut action_ajout: Option<u16> = None;

            if elements.is_empty() {
                info(ui, self.i18n.t("bonus.bag_empty"));
            } else {
                let largeur = ui.available_width();
                let cols = ((largeur + 8.) / 142.).floor().clamp(2., 5.) as usize;
                let carte_w = ((largeur - 8. * (cols.saturating_sub(1) as f32)) / cols as f32)
                    .max(118.)
                    .floor();
                let lbl_add = self.i18n.t("bonus.add_one");

                egui::ScrollArea::vertical()
                    .id_salt("galerie-mylab")
                    .max_height(400.)
                    .show(ui, |ui| {
                        for ligne in elements.chunks(cols) {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 8.;
                                for (id, nom, prix, deco) in ligne {
                                    let possession = par_id.get(id).copied();
                                    let tex = self.icone_objet_texture(ctx, *id);
                                    let bord = if possession.is_some() {
                                        egui::Stroke::new(1.3_f32, egui::Color32::from_rgb(162, 134, 245))
                                    } else {
                                        egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(56, 52, 74))
                                    };
                                    egui::Frame::new()
                                        .fill(egui::Color32::from_rgb(30, 27, 43))
                                        .stroke(bord)
                                        .corner_radius(10.)
                                        .inner_margin(egui::Margin::same(8))
                                        .show(ui, |ui| {
                                            ui.set_width((carte_w - 18.).max(96.));
                                            ui.vertical_centered(|ui| {
                                                egui::Frame::new()
                                                    .fill(egui::Color32::from_rgb(19, 17, 29))
                                                    .corner_radius(8.)
                                                    .inner_margin(egui::Margin::same(4))
                                                    .show(ui, |ui| {
                                                        if let Some(t) = tex {
                                                            ui.image((t.id(), vec2(48., 48.)));
                                                        } else {
                                                            ui.allocate_exact_size(
                                                                vec2(48., 48.),
                                                                egui::Sense::hover(),
                                                            );
                                                        }
                                                    });
                                                ui.add_space(4.);
                                                let court = if nom.chars().count() > 15 {
                                                    let t: String = nom.chars().take(14).collect();
                                                    format!("{t}…")
                                                } else {
                                                    nom.clone()
                                                };
                                                ui.label(
                                                    egui::RichText::new(court).strong().size(12.5),
                                                )
                                                .on_hover_text(format!("{nom} (#{id})"));
                                                if let Some(p) = prix {
                                                    ui.label(
                                                        egui::RichText::new(format!("{p} G"))
                                                            .size(11.)
                                                            .color(egui::Color32::from_rgb(166, 160, 190)),
                                                    );
                                                } else {
                                                    ui.label(
                                                        egui::RichText::new(format!("#{id}"))
                                                            .size(11.)
                                                            .color(egui::Color32::from_rgb(130, 125, 152)),
                                                    );
                                                }
                                                ui.add_space(3.);
                                                if let Some((slot, qte)) = possession {
                                                    ui.horizontal(|ui| {
                                                        if ui.small_button("-").clicked() {
                                                            action_modif = Some((slot, qte - 1));
                                                        }
                                                        ui.label(
                                                            egui::RichText::new(format!("×{qte}"))
                                                                .strong()
                                                                .color(egui::Color32::from_rgb(196, 178, 255)),
                                                        );
                                                        if ui
                                                            .add_enabled(
                                                                qte < 10,
                                                                egui::Button::new("+").small(),
                                                            )
                                                            .clicked()
                                                        {
                                                            action_modif = Some((slot, qte + 1));
                                                        }
                                                    });
                                                } else if !deco {
                                                    if ui.small_button(&lbl_add).clicked() {
                                                        action_ajout = Some(*id);
                                                    }
                                                } else {
                                                    ui.label(
                                                        egui::RichText::new(self.i18n.t("bonus.cat_decor"))
                                                            .size(10.5)
                                                            .color(egui::Color32::from_rgb(130, 125, 152)),
                                                    );
                                                }
                                            });
                                        });
                                }
                            });
                            ui.add_space(8.);
                        }
                    });
            }

            if let Some((slot, qte)) = action_modif {
                match compagnon::modifier_sac_mylab(&self.machine.bus.flash.data, slot, qte) {
                    Ok(m) => {
                        let msg = self.i18n.t("bonus.bag_updated");
                        self.appliquer_modif_compagnon(m, msg, false);
                    }
                    Err(err) => self.espace.erreur = Some(err),
                }
            } else if let Some(id) = action_ajout {
                match compagnon::ajouter_objet_mylab(&self.machine.bus.flash.data, id, 1) {
                    Ok(m) => {
                        let msg = self.i18n.t("bonus.bag_updated");
                        self.appliquer_modif_compagnon(m, msg, false);
                    }
                    Err(err) => self.espace.erreur = Some(err),
                }
            }
        });
    }

    fn carte_tresors_mylab(&mut self, ui: &mut egui::Ui, etat: Option<&EtatMyLab>) {
        carte(ui, |ui| {
            let Some(e) = etat else {
                titre(ui, self.i18n.t("bonus.tab_missions"));
                info(ui, self.i18n.t("bonus.no_save"));
                return;
            };
            let done = (e.tresors & ((1u32 << 30) - 1)).count_ones();
            ui.horizontal_wrapped(|ui| {
                titre(
                    ui,
                    self.i18n
                        .t_args("bonus.mylab_treasures", &[("done", &done.to_string())]),
                );
                if done < 30 && ui.button(self.i18n.t("bonus.mylab_treasures_all")).clicked() {
                    match compagnon::modifier_tresor_mylab(&self.machine.bus.flash.data, None, true)
                    {
                        Ok(m) => {
                            let msg = self.i18n.t("bonus.edited");
                            self.appliquer_modif_compagnon(m, msg, false);
                        }
                        Err(err) => self.espace.erreur = Some(err),
                    }
                }
            });
            ui.separator();
            ui.horizontal_wrapped(|ui| {
                titre(
                    ui,
                    self.i18n.t_args(
                        "bonus.mylab_book",
                        &[("done", &e.tama_file_debloques.to_string())],
                    ),
                );
                if e.tama_file_debloques < 157
                    && ui.button(self.i18n.t("bonus.mylab_book_all")).clicked()
                {
                    match compagnon::debloquer_tama_file_mylab(&self.machine.bus.flash.data) {
                        Ok(m) => {
                            let msg = self.i18n.t("bonus.edited");
                            self.appliquer_modif_compagnon(m, msg, false);
                        }
                        Err(err) => self.espace.erreur = Some(err),
                    }
                }
            });
        });
    }

    fn carte_horloge_mylab(&mut self, ui: &mut egui::Ui, etat: Option<&EtatMyLab>) {
        carte(ui, |ui| {
            titre(ui, self.i18n.t("bonus.clock_title"));
            info(ui, self.i18n.t("bonus.clock_desc"));
            let Some(h) = self.horloge_console().or_else(|| etat.and_then(|e| e.horloge)) else {
                info(ui, self.i18n.t("bonus.no_save"));
                return;
            };
            badge(
                ui,
                self.i18n
                    .t_args("bonus.clock_now", &[("date", &format_horloge(h))]),
            );
            let mut delta: Option<i64> = None;
            let mut sync_pc = false;
            ui.horizontal_wrapped(|ui| {
                for (lbl, sec) in [
                    ("-6 h", -6 * 3600),
                    ("-1 h", -3600),
                    ("+1 h", 3600),
                    ("+6 h", 6 * 3600),
                ] {
                    if ui.button(lbl).clicked() {
                        delta = Some(sec);
                    }
                }
            });
            ui.horizontal_wrapped(|ui| {
                if ui.button(self.i18n.t("bonus.clock_morning")).clicked() {
                    delta = Some(delta_vers_heure(h, 9));
                }
                if ui.button(self.i18n.t("bonus.clock_noon")).clicked() {
                    delta = Some(delta_vers_heure(h, 12));
                }
                if ui.button(self.i18n.t("bonus.clock_evening")).clicked() {
                    delta = Some(delta_vers_heure(h, 20));
                }
                if ui.button(self.i18n.t("prefs.sync_clock")).clicked() {
                    sync_pc = true;
                }
            });
            if sync_pc {
                self.synchroniser_horloge_pc();
            } else if let Some(d) = delta.filter(|&d| d != 0) {
                match compagnon::decaler_horloge_mylab(&self.machine.bus.flash.data, d) {
                    Ok(m) => {
                        let msg = self.i18n.t("bonus.clock_done");
                        self.appliquer_modif_compagnon(m, msg, false);
                    }
                    Err(err) => self.espace.erreur = Some(err),
                }
            }
        });
    }
}

#[test]
fn limites_du_solde() {
    assert_eq!(lire_sram(&[]), None);
    let mut ram = vec![0; 0x400];
    ram[SOLDE_SRAM].copy_from_slice(&800u32.to_le_bytes());
    assert_eq!(lire_sram(&ram), Some(800));
    assert_eq!(total(800, 100), Some(900));
    assert_eq!(total(99950, 100), None);
    assert_eq!(total(u32::MAX, 500), None);
    assert_eq!(total(800, 17), None);
    assert_eq!(cible_manuelle("12500", 800), Some(12_500));
    assert_eq!(cible_manuelle("12 500", 800), Some(12_500));
    assert_eq!(cible_manuelle("0", 800), Some(0));
    assert_eq!(cible_manuelle("99999", 800), Some(99_999));
    assert_eq!(cible_manuelle("100000", 800), None);
    assert_eq!(cible_manuelle("800", 800), None);
    assert_eq!(cible_manuelle("-5", 800), None);
    assert_eq!(cible_manuelle("", 800), None);
}
