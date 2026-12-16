//! Attente du TE de l'ecran, parcourue sans l'interpreter.
//!
//! Avant de pousser une trame, le firmware Paradise attend le front montant
//! du TE (P1.10, la synchronisation verticale de l'ecran) dans une petite
//! fonction en XIP, relevee a 0x1006DF34 sur Jade Forest :
//!
//! ```text
//!       push  {r7, lr}
//!       nop
//!   A:  movs  r0, #0x1a         ; broche 0x1A : port 1, bit 10, le TE
//!       bl    gpio_lire
//!       cbz   r0, B             ; TE bas : passer a la seconde boucle
//!       nop
//!       b     A                 ; tant que le TE est haut
//!       nop                     ; <- retour de la seconde boucle
//!   B:  movs  r0, #0x1a
//!       bl    gpio_lire
//!       cmp   r0, #0
//!       it    ne
//!       popne {r7, pc}          ; TE haut : c'est le front, on rend la main
//!       b     B-2               ; tant que le TE est bas
//! ```
//!
//! `gpio_lire` vit en PRAM, compilee sans optimisation : une soixantaine
//! d'instructions par appel. Pendant le jeu, ces deux boucles prenaient plus
//! de la moitie du temps d'emulation, a ne rien faire d'autre qu'attendre.
//!
//! Quand le PC est sur la tete d'une des boucles et que le TE n'a pas encore
//! le niveau attendu, la machine fait avancer le temps et les peripheriques
//! jusqu'au changement du TE, sans executer d'instruction. L'etat du
//! programme n'est pas touche : registres et memoire restent ceux de la tete
//! de boucle, et c'est un vrai tour de boucle qui lit ensuite le nouveau
//! niveau et sort. Une interruption qui devient prenable arrete l'avance,
//! comme elle couperait la boucle sur la puce.
//!
//! La fonction est reconnue a son code, pas a son adresse : les appels sont
//! des jokers, mais ils doivent viser la meme fonction. Une edition qui ne la
//! contient pas, ou qui la contiendrait deux fois, garde l'interpretation
//! normale.

use crate::emulator::mmu::map::{ICACHE_BASE, ICACHE_END};

/// Demi-mots de la fonction. `None` marque la place des deux moities d'un BL.
const MOTIF: [Option<u16>; 16] = [
    Some(0xB580), // push {r7, lr}
    Some(0xBF00), // nop
    Some(0x201A), // movs r0, #0x1a
    None,         // bl gpio_lire
    None,
    Some(0xB110), // cbz r0, +4
    Some(0xBF00), // nop
    Some(0xE7F9), // b A
    Some(0xBF00), // nop
    Some(0x201A), // movs r0, #0x1a
    None,         // bl gpio_lire
    None,
    Some(0x2800), // cmp r0, #0
    Some(0xBF18), // it ne
    Some(0xBD80), // popne {r7, pc}
    Some(0xE7F7), // b B-2
];

/// Position du premier BL dans le motif, en demi-mots.
const BL_A: usize = 3;
/// Position du second BL dans le motif, en demi-mots.
const BL_B: usize = 10;

/// Tete de la boucle qui tourne tant que le TE est haut, en octets depuis le
/// debut de la fonction.
const TETE_TANT_QUE_HAUT: u32 = 4;
/// Les deux entrees de la boucle qui tourne tant que le TE est bas : le `nop`
/// ou revient son branchement, et le `movs` ou arrive le `cbz`.
const TETES_TANT_QUE_BAS: [u32; 2] = [16, 18];

/// Cible d'un BL Thumb-2, relative a l'offset de son premier demi-mot.
fn cible_bl(premier: u16, second: u16) -> Option<i64> {
    if premier & 0xF800 != 0xF000 || second & 0xD000 != 0xD000 {
        return None;
    }
    let s = ((premier >> 10) & 1) as i64;
    let i1 = 1 ^ ((second >> 13) & 1) as i64 ^ s;
    let i2 = 1 ^ ((second >> 11) & 1) as i64 ^ s;
    let imm = (i1 << 23) | (i2 << 22) | (((premier & 0x3FF) as i64) << 12) | (((second & 0x7FF) as i64) << 1);
    let decalage = if s != 0 { imm - (1 << 24) } else { imm };
    Some(4 + decalage)
}

fn demi_mot(flash: &[u8], o: usize) -> u16 {
    u16::from_le_bytes([flash[o], flash[o + 1]])
}

/// Verifie le motif a l'offset `o` et que les deux BL visent la meme fonction.
///
/// Sert aussi a chaque saut : la flash peut etre reecrite apres le chargement,
/// et des tetes de boucle placees sur du code qui n'est plus le motif feraient
/// sauter autre chose qu'une attente.
pub(crate) fn correspond(flash: &[u8], o: usize) -> bool {
    if o + MOTIF.len() * 2 > flash.len() {
        return false;
    }
    for (i, attendu) in MOTIF.iter().enumerate() {
        if let Some(v) = attendu {
            if demi_mot(flash, o + i * 2) != *v {
                return false;
            }
        }
    }
    let cible = |i: usize| {
        let a = o + i * 2;
        cible_bl(demi_mot(flash, a), demi_mot(flash, a + 2)).map(|d| a as i64 + d)
    };
    matches!((cible(BL_A), cible(BL_B)), (Some(x), Some(y)) if x == y)
}

/// Offset flash de la fonction d'attente, s'il y en a exactement une.
pub fn chercher(flash: &[u8]) -> Option<usize> {
    // Le premier demi-mot fixe sert de filtre : la verification complete ne
    // tourne que sur ses occurrences.
    let mut trouve = None;
    let mut o = 0;
    while o + MOTIF.len() * 2 <= flash.len() {
        if flash[o] == 0x80 && flash[o + 1] == 0xB5 && correspond(flash, o) {
            if trouve.is_some() {
                return None;
            }
            trouve = Some(o);
        }
        o += 2;
    }
    trouve
}

/// Adresses des tetes de boucle pour une base XIP donnee.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AttenteTe {
    /// Offset flash du debut de la fonction.
    pub decalage: usize,
    /// Registre de base XIP pour lequel les adresses ont ete calculees.
    pub base_xip: u32,
    /// Tete de la boucle qui tourne tant que le TE est haut.
    pub tete_tant_que_haut: u32,
    /// Entrees de la boucle qui tourne tant que le TE est bas.
    pub tetes_tant_que_bas: [u32; 2],
}

impl AttenteTe {
    /// Place la fonction dans la fenetre XIP. Rien si la fenetre ne la couvre
    /// pas avec cette base.
    pub fn placer(decalage: usize, base_xip: u32) -> Option<Self> {
        let debut_fenetre = (base_xip & 0x00FF_FFFF) as usize;
        let dans_fenetre = decalage.checked_sub(debut_fenetre)? as u32;
        let adresse = ICACHE_BASE.checked_add(dans_fenetre)?;
        if adresse.checked_add(MOTIF.len() as u32 * 2)? > ICACHE_END {
            return None;
        }
        Some(Self {
            decalage,
            base_xip,
            tete_tant_que_haut: adresse + TETE_TANT_QUE_HAUT,
            tetes_tant_que_bas: TETES_TANT_QUE_BAS.map(|t| adresse + t),
        })
    }

    /// Niveau du TE qui fait tourner la boucle dont `pc` est la tete : vrai
    /// pour la boucle qui attend le niveau bas, faux pour celle qui attend le
    /// front. Rien hors des tetes de boucle.
    #[inline(always)]
    pub fn boucle(&self, pc: u32) -> Option<bool> {
        if pc == self.tete_tant_que_haut {
            Some(true)
        } else if pc == self.tetes_tant_que_bas[0] || pc == self.tetes_tant_que_bas[1] {
            Some(false)
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Encode un BL Thumb-2 place a l'offset `depuis` et visant `vers`.
    fn bl(depuis: usize, vers: usize) -> [u16; 2] {
        let d = vers as i64 - depuis as i64 - 4;
        let s = ((d >> 24) & 1) as u16;
        let j1 = 1 ^ ((d >> 23) & 1) as u16 ^ s;
        let j2 = 1 ^ ((d >> 22) & 1) as u16 ^ s;
        [
            0xF000 | (s << 10) | ((d >> 12) & 0x3FF) as u16,
            0xD000 | (j1 << 13) | (j2 << 11) | ((d >> 1) & 0x7FF) as u16,
        ]
    }

    /// Une flash synthetique : le motif a l'offset `o`, ses deux BL visant
    /// une meme fonction imaginaire en `cible`. Aucun octet de firmware.
    fn image(o: usize, cible: usize) -> Vec<u8> {
        let mut f = vec![0u8; 0x1000];
        let mut ecrire = |i: usize, h: u16| f[o + i * 2..o + i * 2 + 2].copy_from_slice(&h.to_le_bytes());
        for (i, h) in MOTIF.iter().enumerate() {
            if let Some(h) = h {
                ecrire(i, *h);
            }
        }
        for depart in [BL_A, BL_B] {
            let [premier, second] = bl(o + depart * 2, cible);
            ecrire(depart, premier);
            ecrire(depart + 1, second);
        }
        f
    }

    #[test]
    fn le_decodage_des_bl_retrouve_leur_cible() {
        for (depuis, vers) in [(0x120, 0x800), (0x800, 0x120), (0x10_0000, 0x2_468A), (0, 0x3F_FFFE)] {
            let [premier, second] = bl(depuis, vers);
            assert_eq!(depuis as i64 + cible_bl(premier, second).unwrap(), vers as i64);
        }
    }

    #[test]
    fn trouve_la_fonction_et_place_ses_tetes() {
        let f = image(0x120, 0x800);
        assert_eq!(chercher(&f), Some(0x120));
        let a = AttenteTe::placer(0x120, 0x6000_0000).unwrap();
        assert_eq!(a.tete_tant_que_haut, 0x1000_0124);
        assert_eq!(a.tetes_tant_que_bas, [0x1000_0130, 0x1000_0132]);
        assert_eq!(a.boucle(0x1000_0124), Some(true));
        assert_eq!(a.boucle(0x1000_0132), Some(false));
        assert_eq!(a.boucle(0x1000_0126), None);
    }

    #[test]
    fn refuse_des_appels_vers_deux_fonctions() {
        let mut f = image(0x120, 0x800);
        // Le second BL vise un autre endroit.
        let [premier, second] = bl(0x120 + BL_B * 2, 0x900);
        f[0x120 + BL_B * 2..0x120 + BL_B * 2 + 2].copy_from_slice(&premier.to_le_bytes());
        f[0x120 + BL_B * 2 + 2..0x120 + BL_B * 2 + 4].copy_from_slice(&second.to_le_bytes());
        assert_eq!(chercher(&f), None);
    }

    #[test]
    fn refuse_deux_exemplaires() {
        let mut f = image(0x120, 0x800);
        let copie = f[0x120..0x140].to_vec();
        f[0x400..0x420].copy_from_slice(&copie);
        // La copie a ses BL decales d'autant : ils visent un autre relais mais
        // restent coherents entre eux, c'est donc bien une seconde fonction.
        assert_eq!(chercher(&f), None);
    }

    #[test]
    fn une_fonction_reecrite_n_est_plus_reconnue() {
        let mut f = image(0x120, 0x800);
        assert!(correspond(&f, 0x120));
        // Le `cmp r0, #0` devient autre chose.
        f[0x120 + 24..0x120 + 26].copy_from_slice(&0x2801u16.to_le_bytes());
        assert!(!correspond(&f, 0x120));
    }

    #[test]
    fn hors_de_la_fenetre_rien_n_est_place() {
        assert_eq!(AttenteTe::placer(0x100, 0x6000_1000), None);
    }
}
