use alloc::vec::Vec;
use alloc::collections::BTreeMap;

/// Nombre de cycles du coeur pour une seconde reelle.
///
/// Le firmware programme lui-meme son SysTick a 95999 pour obtenir une
/// milliseconde : le coeur tourne donc a 96 MHz, et c'est cette cadence qui
/// donne la seconde du compteur d'horloge.
pub const CYCLES_PAR_SECONDE: u64 = 96_000_000;

/// Registres d'horloge et de PLL de la zone systeme SN_SYS0 (0x45000000),
/// hors fusibles FEUSE qui ont leur propre modele.
///
/// Le firmware ecrit une sequence de verrouillage PLL puis attend le bit 8 du
/// statut (offset 0x08). Les valeurs ecrites sont memorisees pour que le
/// read-modify-write sur l'offset 0x00 retrouve l'etat precedent.
///
/// La page porte aussi le compteur de temps de la console, en `0x304`. C'est
/// un compteur de secondes libre : le firmware lui ajoute un decalage garde
/// en memoire pour obtenir la date affichee. Le reglage de date desactive puis
/// reactive le RTC, remettant le compteur a zero. Tant qu'il reste
/// fige, le calendrier du jeu ne bouge pas d'une seconde, l'oeuf n'eclot pas et
/// les jauges ne descendent pas.
#[derive(Default, Clone, serde::Serialize, serde::Deserialize)]
pub struct SnSysRegisters {
    regs: BTreeMap<u32, u32>,
    pll_locked: bool,
    /// Secondes ecoulees, telles que le firmware les lit en `0x45000304`.
    #[serde(default)]
    pub secondes: u32,
    /// Cycles accumules depuis la derniere seconde entiere.
    #[serde(default)]
    reste: u64,
    /// Pose quand l'echeance d'alarme vient d'etre atteinte. C'est le reveil
    /// materiel, qui sur la puce remet le coeur a zero.
    #[serde(default)]
    pub reveil_demande: bool,
    #[serde(default)]
    pub power_down_requested: bool,
}

impl SnSysRegisters {
    pub fn power_down_active(&self) -> bool {
        // The register is also present in snapshots made before the explicit
        // flag existed. It is the hardware source of truth after migration.
        self.power_down_requested || self.read_reg(0x300) & 1 != 0
    }

    pub fn clear_power_down(&mut self) {
        self.power_down_requested = false;
        if let Some(value) = self.regs.get_mut(&0x300) {
            *value &= !1;
        }
    }

    /// Compteur de secondes de la console, lu par la couche date du firmware en
    /// `0x00003754`, qui n'est qu'un `ldr r0, [0x45000304]`.
    pub const COMPTEUR_SECONDES: u32 = 0x304;
    /// ISO RTC control: bit 7 enables the counter. Disabling it resets both
    /// whole seconds and the fractional divider before a new date is applied.
    pub const CONTROLE_RTC: u32 = 0x200;
    pub const RTC_ACTIF: u32 = 1 << 7;

    pub fn read_reg(&self, offset: u32) -> u32 {
        match offset {
            // Statut PLL : bit 4 = verrouillage initial (poll LSR #4), bit 6 =
            // verrouillage final apres reconfiguration (poll LSR #6).
            0x08 => {
                if self.pll_locked {
                    0x10 | 0x40
                } else {
                    0
                }
            }
            // Selection de la source d'horloge. Le firmware ecrit la source
            // demandee dans les bits 2:0, puis verifie que le materiel la
            // recopie dans les bits 6:4 avant de continuer. Sans cet echo il
            // appelle panic(4).
            0x0C => {
                let v = self.regs.get(&0x0C).copied().unwrap_or(0);
                (v & !0x70) | ((v & 0x07) << 4)
            }
            Self::COMPTEUR_SECONDES => self.secondes,
            _ => self.regs.get(&offset).copied().unwrap_or(0),
        }
    }

    pub fn write_reg(&mut self, offset: u32, val: u32) {
        if offset == Self::CONTROLE_RTC && val & Self::RTC_ACTIF == 0 {
            self.secondes = 0;
            self.reste = 0;
        }
        if offset == 0x300 {
            self.power_down_requested = val & 1 != 0;
        }
        // 0x04 recoit la valeur magique de deblocage avant la configuration.
        if offset == 0x04 && val == 0xA55A_0000 {
            self.pll_locked = true;
        }
        // Le firmware ne le fait pas, mais un compteur qu'on peut poser reste
        // le seul moyen de rejouer une console qui a deja vecu.
        if offset == Self::COMPTEUR_SECONDES {
            self.secondes = val;
            self.reste = 0;
        }
        self.regs.insert(offset, val);
    }

    /// Comparateur d'alarme. Le firmware y pose l'echeance de son prochain
    /// reveil avant de s'endormir, en `0x00002196`, et la compare au compteur
    /// en `0x00005CAC`.
    pub const ALARME: u32 = 0x230;

    /// Statut de l'alarme. Le firmware y lit les bits 9 et 11 en `0x00005CD2`
    /// pour savoir si c'est elle qui a reveille la console, puis les efface en
    /// `0x00005CE4`.
    pub const STATUT_ALARME: u32 = 0x234;
    /// Bits que le materiel pose quand l'echeance est atteinte.
    pub const ALARME_ECHUE: u32 = 0xA00;
    /// Temoin d'alarme armee, pose par le firmware en `0x00002468` juste apres
    /// avoir ecrit l'echeance. Le materiel l'efface en sonnant, et le firmware
    /// exige de le trouver efface en `0x00005CC2` pour croire au reveil.
    pub const ALARME_ARMEE: u32 = 0x100;

    /// Avance le compteur de secondes du nombre de cycles ecoules, et pose le
    /// statut d'alarme quand l'echeance est atteinte.
    ///
    /// Sans elle, la console programme son reveil en `0x00002196` puis s'endort
    /// pour toujours, et le personnage ne vieillit plus.
    pub fn tick(&mut self, cycles: u32) {
        self.ajouter_cycles(cycles as u64);
    }

    /// Avance la RTC et son comparateur sans exécuter le CPU pendant la veille.
    pub fn avancer_horloge(&mut self, duree: core::time::Duration) {
        let fraction = duree.subsec_nanos() as u64 * CYCLES_PAR_SECONDE / 1_000_000_000;
        self.ajouter_cycles(duree.as_secs().min(u32::MAX as u64) * CYCLES_PAR_SECONDE + fraction);
    }

    fn ajouter_cycles(&mut self, cycles: u64) {
        // Keep compatibility with old states that never recorded ISO_CTRL;
        // once configured, its enable bit governs the counter.
        if self.regs.get(&Self::CONTROLE_RTC).is_some_and(|v| v & Self::RTC_ACTIF == 0) {
            return;
        }
        let avant = self.secondes;
        self.reste += cycles;
        if self.reste < CYCLES_PAR_SECONDE {
            return;
        }
        let secondes = self.reste / CYCLES_PAR_SECONDE;
        self.reste %= CYCLES_PAR_SECONDE;
        self.secondes = avant.wrapping_add(secondes as u32);
        // Le firmware pose `echeance - 1` dans le comparateur, en `0x0000218C`,
        // et teste `comparateur < compteur` en `0x00005CAC`. L'alarme ne sonne
        // donc qu'une fois le comparateur depasse, pas atteint.
        let echeance = self.regs.get(&Self::ALARME).copied().unwrap_or(0);
        if echeance != 0 && avant <= echeance && avant as u64 + secondes > echeance as u64 {
            self.declencher_reveil();
        }
    }

    /// Rend tous les registres poses, pour les faire voyager avec une
    /// sauvegarde.
    ///
    /// Cette zone est alimentee en permanence sur la puce : elle garde son
    /// contenu quand le coeur s'eteint. Une console rangee la retrouve intacte,
    /// et c'est ce qui lui permet de savoir d'ou vient son reveil.
    pub fn registres(&self) -> Vec<(u32, u32)> {
        self.regs.iter().map(|(&k, &v)| (k, v)).collect()
    }

    /// Repose des registres lus dans une sauvegarde.
    pub fn poser_registres(&mut self, paires: &[(u32, u32)]) {
        for &(offset, valeur) in paires {
            self.regs.insert(offset, valeur);
        }
    }

    /// Marque le reveil : le temoin d'armement retombe, les deux bits de sonnerie
    /// se posent, et le coeur est a rallumer.
    ///
    /// L'appui sur un bouton passe par la meme porte. Le materiel a
    /// vraisemblablement un temoin distinct pour la broche de reveil, qu'on n'a
    /// pas identifie ; mais le firmware n'a qu'un seul chemin de reprise apres
    /// veille profonde, celui de `0x00005CDA`, et il y recalcule la date depuis
    /// le compteur. Rien n'y est fausse.
    pub fn declencher_reveil(&mut self) {
        // Le firmware exige d'abord, en `0x00005CAC`, que le compteur ait
        // depasse le comparateur. Un reveil par bouton arrive avant l'echeance
        // prevue : on ramene donc celle ci a l'instant, ce qui revient a dire
        // que le reveil a bien eu lieu maintenant.
        let echeance = self.regs.entry(Self::ALARME).or_default();
        if *echeance >= self.secondes {
            *echeance = self.secondes.saturating_sub(1);
        }
        let statut = self.regs.entry(Self::STATUT_ALARME).or_default();
        *statut = (*statut & !Self::ALARME_ARMEE) | Self::ALARME_ECHUE;
        self.reveil_demande = true;
    }
}
