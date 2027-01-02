//! Enregistrement d'une session de jeu, pour la rejouer a l'identique sans
//! interface.
//!
//! L'emulation est deterministe : depuis le meme etat, les memes changements
//! de broches appliques avant le meme appel a `run_frame` donnent la meme
//! console. Une session se resume donc a un etat de depart, puis, reperes par
//! le nombre d'appels a `run_frame` depuis ce depart, a chaque changement des
//! broches d'entree, chaque reveil par broche, chaque avance de l'horloge sans
//! execution, et a des points de controle qui prouvent qu'une relecture n'a
//! pas devie.
//!
//! Un dossier de session contient :
//! - `debut.tamastate` : l'etat de depart ;
//! - `entrees.txt` : un evenement par ligne, `<numero d'appel> <evenement>` :
//!   - `P <masque>` : les six broches apres un changement, en hexadecimal
//!     (bit a 1 = tenue basse, dans l'ordre de [`BROCHES`]) ;
//!   - `W` : un reveil par broche, apres quoi les broches sont relachees ;
//!   - `H <secondes> <nanosecondes>` : l'horloge de la console a avance sans
//!     executer, comme le fait l'application au sortir d'une mise en veille
//!     de l'ordinateur ;
//!   - `C <cycles> <images> <empreinte ecran> [<empreinte memoire>]` : un
//!     point de controle apres ce nombre d'appels. L'empreinte memoire (SRAM,
//!     PRAM et registres) n'est ecrite que par les references dorees, qu'une
//!     modification de l'interpreteur doit reproduire au bit pres ;
//!   - `E` : la fin.
//!
//! Les lignes qui commencent par `#` sont des commentaires. Une relecture a
//! besoin du meme dump que l'enregistrement.

use crate::emulator::Machine;
use std::io::Write;
use std::path::{Path, PathBuf};

/// Les broches d'entree dans l'ordre du masque : appui de la molette, A, C,
/// B, puis les deux voies de l'encodeur.
pub const BROCHES: [u32; 6] = [
    Machine::BOUTON_MOLETTE,
    Machine::BOUTON_A,
    Machine::BOUTON_C,
    Machine::BOUTON_B,
    Machine::ENCODEUR_1,
    Machine::ENCODEUR_2,
];

/// Un point de controle tous les tant d'appels a `run_frame` (environ 0,6 s
/// de temps console quand elle est eveillee).
pub const PAS_CONTROLE: u64 = 3000;

/// FNV-1a, sur des octets.
fn fnv(octets: impl IntoIterator<Item = u8>) -> u64 {
    octets.into_iter().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3))
}

/// Empreinte de l'image affichee.
pub fn empreinte_ecran(m: &Machine) -> u64 {
    fnv(m.periph.display.vram.iter().flat_map(|p| p.to_le_bytes()))
}

/// Empreinte de la SRAM, de la PRAM et des registres du coeur.
pub fn empreinte_memoire(m: &Machine) -> u64 {
    let r = &m.cpu.regs;
    // Le pointeur de pile actif est R13. Des deux piles, seule l'inactive est
    // prise en plus, pour que l'endroit ou l'active est rangee ne compte pas.
    let inactif = if r.use_psp() { r.msp } else { r.psp };
    let en_mode_handler = matches!(r.mode, crate::emulator::cpu::Mode::Handler) as u32;
    let registres = (0..16)
        .map(|i| r.get_reg(i))
        .chain([inactif, r.xpsr, r.primask, r.control, r.itstate as u32, en_mode_handler])
        .flat_map(u32::to_le_bytes);
    fnv(m.bus.sram.data.iter().chain(m.bus.pram.data.iter()).copied().chain(registres))
}

/// Empreinte de la SRAM seule : les outils de l'application (soins
/// automatiques, Gotchi Points) y ecrivent entre deux tranches sans toucher
/// au coeur, ce qu'un enregistrement ne peut pas rejouer.
pub fn empreinte_sram(m: &Machine) -> u64 {
    fnv(m.bus.sram.data.iter().copied())
}

/// Les six broches d'entree en masque, lues sur la machine : bit a 1 = tenue
/// basse.
///
/// Relues plutot que suivies, pour voir chaque broche posee entre deux appels
/// a `run_frame`, quel que soit celui qui l'a posee.
pub fn masque_des_broches(m: &Machine) -> u8 {
    BROCHES
        .iter()
        .enumerate()
        .filter(|(_, b)| m.broche_basse(**b))
        .fold(0, |masque, (i, _)| masque | 1 << i)
}

/// Applique un masque comme le fait l'application : les quatre boutons, puis
/// les deux voies de l'encodeur.
pub fn appliquer_masque(m: &mut Machine, masque: u8) {
    for (i, broche) in BROCHES.iter().enumerate() {
        if masque & (1 << i) != 0 {
            m.appuyer(*broche);
        } else {
            m.relacher(*broche);
        }
    }
}

pub struct Enregistreur {
    pub dossier: PathBuf,
    fichier: std::io::BufWriter<std::fs::File>,
    /// Appels a `run_frame` depuis le depart.
    pub trames: u64,
    /// Reference doree : les points de controle portent aussi l'empreinte
    /// memoire.
    pub riche: bool,
    masque: u8,
    /// Compteur de cycles et empreinte de la SRAM a la fin de la derniere
    /// tranche enregistree, pour remarquer un etat change du dehors : retour
    /// en arriere, restauration, autre dump, ecriture de l'application dans
    /// la memoire du jeu.
    attendu: Option<(u64, u64)>,
}

impl Enregistreur {
    /// Ouvre une session dans un nouveau dossier sous `racine`, y ecrit l'etat
    /// de la machine et le rend. L'appelant restaure ce meme etat dans la
    /// machine vivante, pour que la console et sa relecture partent de
    /// machines identiques.
    pub fn demarrer(racine: &Path, m: &Machine) -> std::io::Result<(Self, crate::emulator::etat::Instantane)> {
        let base = chrono::Local::now().format("%Y%m%d-%H%M%S").to_string();
        // Deux sessions ouvertes dans la meme seconde ne partagent pas leur
        // dossier.
        let dossier = (0..)
            .map(|k| racine.join(if k == 0 { base.clone() } else { format!("{base}-{k}") }))
            .find(|d| !d.exists())
            .unwrap();
        std::fs::create_dir_all(&dossier)?;
        let etat = m.instantane();
        etat.ecrire(&dossier.join("debut.tamastate")).map_err(std::io::Error::other)?;
        let mut fichier = std::io::BufWriter::new(std::fs::File::create(dossier.join("entrees.txt"))?);
        writeln!(fichier, "# capybara input recording v2")?;
        if let Some(f) = &m.firmware_path {
            let nom = Path::new(f).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            writeln!(fichier, "# firmware {nom}")?;
        }
        Ok((
            // 0xFF : aucun masque encore, le premier est toujours ecrit.
            Enregistreur { dossier, fichier, trames: 0, riche: false, masque: 0xFF, attendu: None },
            etat,
        ))
    }

    /// Un reveil par broche a eu lieu avant le prochain `run_frame`.
    pub fn reveil(&mut self) {
        let _ = writeln!(self.fichier, "{} W", self.trames);
        self.masque = 0;
    }

    /// Les broches telles que l'application les laisse avant le prochain
    /// `run_frame`. Rien n'est ecrit si elles n'ont pas change.
    pub fn entrees(&mut self, masque: u8) {
        if masque != self.masque {
            self.masque = masque;
            let _ = writeln!(self.fichier, "{} P {:02x}", self.trames, masque);
        }
    }

    /// L'horloge de la console a avance de `duree` sans executer, avant le
    /// prochain `run_frame`.
    pub fn horloge(&mut self, duree: std::time::Duration) {
        let _ = writeln!(self.fichier, "{} H {} {}", self.trames, duree.as_secs(), duree.subsec_nanos());
    }

    /// Retient l'etat laisse par la tranche, pour [`Self::rompu`].
    pub fn fin_de_tranche(&mut self, m: &Machine) {
        self.attendu = Some((m.cpu.cycles, empreinte_sram(m)));
    }

    /// Vrai quand la machine a change depuis la derniere tranche par quelque
    /// chose que l'enregistrement ne peut pas rejouer. La session doit alors
    /// se terminer.
    pub fn rompu(&self, m: &Machine) -> bool {
        self.attendu.is_some_and(|(cycles, sram)| cycles != m.cpu.cycles || sram != empreinte_sram(m))
    }

    /// Un appel a `run_frame` vient de se terminer.
    pub fn trame(&mut self, m: &Machine) {
        self.trames += 1;
        if self.trames % PAS_CONTROLE == 0 {
            self.controle(m);
            let _ = self.fichier.flush();
        }
    }

    fn controle(&mut self, m: &Machine) {
        let _ = write!(
            self.fichier,
            "{} C {} {} {:016x}",
            self.trames, m.cpu.cycles, m.periph.display.trames, empreinte_ecran(m)
        );
        if self.riche {
            let _ = write!(self.fichier, " {:016x}", empreinte_memoire(m));
        }
        let _ = writeln!(self.fichier);
    }

    /// Ecrit un dernier point de controle et la fin.
    pub fn terminer(mut self, m: &Machine) {
        self.controle(m);
        let _ = writeln!(self.fichier, "{} E", self.trames);
        let _ = self.fichier.flush();
    }
}

/// Une ligne de `entrees.txt`.
#[derive(Clone, Debug, PartialEq)]
pub enum Evenement {
    Broches(u8),
    Reveil,
    Horloge(std::time::Duration),
    Controle { cycles: u64, trames_ecran: u64, empreinte: u64, memoire: Option<u64> },
    Fin,
}

/// Lit `entrees.txt` : (numero d'appel a `run_frame`, evenement), dans
/// l'ordre du fichier.
pub fn lire(dossier: &Path) -> Result<Vec<(u64, Evenement)>, String> {
    let texte = std::fs::read_to_string(dossier.join("entrees.txt")).map_err(|e| e.to_string())?;
    texte
        .lines()
        .filter(|l| !l.starts_with('#') && !l.trim().is_empty())
        .map(|l| lire_ligne(l).ok_or_else(|| format!("bad line: {l}")))
        .collect()
}

fn lire_ligne(ligne: &str) -> Option<(u64, Evenement)> {
    let c: Vec<&str> = ligne.split_whitespace().collect();
    let hex = |i: usize| c.get(i).and_then(|v| u64::from_str_radix(v, 16).ok());
    let dec = |i: usize| c.get(i).and_then(|v| v.parse::<u64>().ok());
    let e = match *c.get(1)? {
        "P" => Evenement::Broches(u8::try_from(hex(2)?).ok()?),
        "W" => Evenement::Reveil,
        "H" => Evenement::Horloge(std::time::Duration::new(dec(2)?, u32::try_from(dec(3)?).ok()?)),
        "C" => Evenement::Controle {
            cycles: dec(2)?,
            trames_ecran: dec(3)?,
            empreinte: hex(4)?,
            memoire: match c.get(5) {
                Some(_) => Some(hex(5)?),
                None => None,
            },
        },
        "E" => Evenement::Fin,
        _ => return None,
    };
    Some((dec(0)?, e))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn racine(nom: &str) -> PathBuf {
        std::env::temp_dir().join(format!("capybara-{nom}-{}", std::process::id()))
    }

    #[test]
    fn un_changement_hors_tranche_rompt_la_session() {
        let racine = racine("rec");
        let mut m = Machine::new();
        let (mut e, _) = Enregistreur::demarrer(&racine, &m).unwrap();
        assert!(!e.rompu(&m), "rien a comparer avant la premiere tranche");
        e.fin_de_tranche(&m);
        assert!(!e.rompu(&m));
        // Les soins automatiques ecrivent dans la SRAM sans toucher au coeur.
        m.bus.sram.data[0x100] ^= 1;
        assert!(e.rompu(&m));
        m.bus.sram.data[0x100] ^= 1;
        assert!(!e.rompu(&m));
        // Un retour en arriere ou une restauration change le compteur.
        m.cpu.cycles += 1;
        assert!(e.rompu(&m));
        e.terminer(&m);
        let _ = std::fs::remove_dir_all(racine);
    }

    #[test]
    fn une_session_ecrite_se_relit() {
        let racine = racine("rec-relu");
        let mut m = Machine::new();
        assert_eq!(masque_des_broches(&m), 0);
        appliquer_masque(&mut m, 0b11_0100);
        assert_eq!(masque_des_broches(&m), 0b11_0100);
        let (mut e, _) = Enregistreur::demarrer(&racine, &m).unwrap();
        e.riche = true;
        e.entrees(masque_des_broches(&m));
        e.entrees(masque_des_broches(&m));
        e.horloge(std::time::Duration::new(36_000, 250_000_000));
        e.trame(&m);
        e.reveil();
        let dossier = e.dossier.clone();
        e.terminer(&m);
        let lus = lire(&dossier).unwrap();
        let controle = Evenement::Controle {
            cycles: m.cpu.cycles,
            trames_ecran: m.periph.display.trames,
            empreinte: empreinte_ecran(&m),
            memoire: Some(empreinte_memoire(&m)),
        };
        assert_eq!(
            lus,
            vec![
                (0, Evenement::Broches(0b11_0100)),
                (0, Evenement::Horloge(std::time::Duration::new(36_000, 250_000_000))),
                (1, Evenement::Reveil),
                (1, controle),
                (1, Evenement::Fin),
            ]
        );
        // Une seconde session dans la meme seconde a son propre dossier.
        let (autre, _) = Enregistreur::demarrer(&racine, &m).unwrap();
        assert_ne!(autre.dossier, dossier);
        let _ = std::fs::remove_dir_all(racine);
    }

    #[test]
    fn une_ligne_mal_formee_est_refusee() {
        for ligne in ["12", "12 P", "12 P 1ff", "x P 01", "12 H 5", "12 C 1 2", "12 Z"] {
            assert_eq!(lire_ligne(ligne), None, "{ligne}");
        }
        assert_eq!(lire_ligne("7 P 3f"), Some((7, Evenement::Broches(0x3f))));
    }
}
