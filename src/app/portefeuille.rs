use super::{bureau::*, *};
use crate::emulator::compagnon::{self, EtatParadise, ModifFlash, PLAFOND_POINTS};
use crate::emulator::{sauvegarde, Edition};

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

impl TamagotchiApp {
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

    pub(super) fn page_bonus(&mut self, ui: &mut egui::Ui) {
        if self.machine.empreinte.is_none() {
            carte(ui, |ui| {
                titre(ui, self.i18n.t("nav.bonus"));
                info(ui, self.i18n.t("bonus.empty"));
            });
            return;
        }
        if self.machine.periph.display.my_lab {
            let etat_lab = compagnon::inspecter_mylab(&self.machine.bus.flash.data);
            self.carte_portefeuille_valeur(
                ui,
                etat_lab.as_ref().map(|e| (e.points, false)),
                etat_lab.as_ref().map(|e| e.niveau),
            );
            carte(ui, |ui| {
                titre(ui, self.i18n.t("nav.bonus"));
                info(ui, self.i18n.t("bonus.mylab_note"));
            });
            return;
        }

        let etat = compagnon::inspecter(&self.machine.bus.flash.data, self.machine.edition);
        let source = self
            .solde_sram()
            .map(|s| (s, true))
            .or_else(|| etat.as_ref().map(|e| (e.points, false)));
        self.carte_portefeuille_valeur(ui, source, None);
        self.carte_soins(ui, etat.as_ref());
        self.carte_revivre(ui, etat.as_ref());
        self.carte_swap(ui, etat.as_ref());
        carte(ui, |ui| {
            titre(ui, self.i18n.t("bonus.items_title"));
            info(ui, self.i18n.t("bonus.items_soon"));
        });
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

    fn carte_soins(&mut self, ui: &mut egui::Ui, etat: Option<&EtatParadise>) {
        carte(ui, |ui| {
            titre(ui, self.i18n.t("bonus.care_title"));
            let Some(e) = etat else {
                info(ui, self.i18n.t("bonus.no_save"));
                return;
            };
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
            ui.add_space(4.);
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
        });
    }

    fn carte_revivre(&mut self, ui: &mut egui::Ui, etat: Option<&EtatParadise>) {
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
                    ui.horizontal_wrapped(|ui| {
                        ui.label(self.i18n.t_args(
                            "bonus.revive_star_row",
                            &[
                                ("slot", &(star.slot + 1).to_string()),
                                ("id", &star.id.to_string()),
                                ("age", &star.age.to_string()),
                            ],
                        ));
                        if ui.button(self.i18n.t("bonus.revive_star_btn")).clicked() {
                            self.espace.action_bonus = Some(ActionBonus::Ressusciter {
                                etoile: Some(star.slot),
                            });
                        }
                    });
                }
            } else if !deces_actif {
                info(ui, self.i18n.t("bonus.revive_none"));
            }

            if let Some(ActionBonus::Ressusciter { etoile }) = self.espace.action_bonus.clone() {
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
        });
    }

    fn carte_swap(&mut self, ui: &mut egui::Ui, etat: Option<&EtatParadise>) {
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
                ui.horizontal_wrapped(|ui| {
                    ui.label(self.i18n.t_args(
                        "bonus.swap_row",
                        &[
                            ("field", res.nom_champ),
                            ("slot", &(res.slot + 1).to_string()),
                            ("id", &res.id.to_string()),
                        ],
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
                });
            }
            if let Some(ActionBonus::Echanger {
                champ,
                slot,
                id,
                nom_champ,
            }) = self.espace.action_bonus.clone()
            {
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
