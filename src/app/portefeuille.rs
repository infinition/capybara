use super::{bureau::*, *};
use crate::emulator::Edition;

// Cette disposition a été vérifiée sur une seule révision de Neon Planets.
const REVISION: &str = "-0ed69349";
const SOLDE: std::ops::Range<usize> = 0x350..0x354;
const PLAFOND: u32 = 99_999;
const AJOUTS: [u32; 3] = [100, 500, 1000];

fn lire(ram: &[u8]) -> Option<u32> {
    let n = u32::from_le_bytes(ram.get(SOLDE)?.try_into().ok()?);
    (n <= PLAFOND).then_some(n)
}
fn total(n: u32, ajout: u32) -> Option<u32> {
    n.checked_add(ajout)
        .filter(|s| *s <= PLAFOND && AJOUTS.contains(&ajout))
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
    (valeur <= PLAFOND && valeur != avant).then_some(valeur)
}
impl TamagotchiApp {
    fn version_verifiee(&self) -> bool {
        self.machine.edition == Edition::Neon
            && !self.machine.periph.display.my_lab
            && self
                .machine
                .empreinte
                .as_deref()
                .is_some_and(|id| id.ends_with(REVISION))
            && self.table_scenes.as_ref().is_some_and(|t| {
                t.nom(59) == Some("INFO_USERINFO") && t.nom(77) == Some("EVENT_DEAD")
            })
    }

    fn solde(&self) -> Option<u32> {
        if !self.version_verifiee()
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
        lire(&self.machine.bus.sram.data)
    }

    fn appliquer_solde(&mut self, avant: u32, apres: u32) {
        self.espace.credit = None;
        if apres > PLAFOND || apres == avant {
            return;
        }
        if self.solde() != Some(avant) {
            return;
        }
        if !self.reprises.prendre_maintenant(&self.machine) {
            self.espace.erreur = Some(self.i18n.t("save.fail"));
            return;
        }
        self.reprises.proteger(self.reprises.points().len() - 1);
        self.machine.bus.sram.data[SOLDE].copy_from_slice(&apres.to_le_bytes());
        self.espace.saisie_gp.clear();
        self.espace.information = Some(self.i18n.t_args("gp.done", &[("n", &apres.to_string())]));
    }

    pub(super) fn portefeuille(&mut self, ui: &mut egui::Ui) {
        if self.machine.periph.display.my_lab || self.machine.empreinte.is_none() {
            return;
        }
        carte(ui, |ui| {
            titre(ui, self.i18n.t("gp.title"));
            let Some(n) = self.solde() else {
                self.espace.credit = None;
                info(
                    ui,
                    self.i18n.t(if self.version_verifiee() {
                        "gp.wait"
                    } else {
                        "gp.unavailable"
                    }),
                );
                return;
            };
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
                        self.appliquer_solde(avant, apres);
                    }
                    if ui.button(self.i18n.t("save.cancel")).clicked() {
                        self.espace.credit = None;
                    }
                });
            }
        });
    }
}

#[test]
fn limites_du_solde() {
    assert_eq!(lire(&[]), None);
    let mut ram = vec![0; 0x400];
    ram[SOLDE].copy_from_slice(&800u32.to_le_bytes());
    assert_eq!(lire(&ram), Some(800));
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
