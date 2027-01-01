//! Lecture et edition securisee des sauvegardes Paradise et My Lab en flash.
//!
//! Prend en charge les quatre familles Paradise (Gen 1 : Land/Water/Sky/Earth,
//! Jade Forest, Gen 3 : Tropical/Glacier, et Neon Planets) ainsi que My Lab,
//! avec verification systematique des tables flash, des sommes CRC-16/ARC des
//! pages de reglages et des sommes de controle des enregistrements 16 Ko.

use std::collections::BTreeMap;

use super::catalogue::{self, ObjetArc2};
use super::etat::PAGE_FLASH;
use super::{Edition, Machine};

const TAILLE_RECORD: usize = 0x4000;
const TAILLE_SPRITES: usize = 0x1D34;
const SET_A: usize = 0xEFE000;
const SET_B: usize = 0xEFF000;
const NEON_SETTINGS: [usize; 5] = [0xD86000, 0xD87000, 0xD88000, 0xD89000, 0xD8A000];
const NEON_GENERATION: usize = 0xAD0;

const MYLAB_SETTINGS: [usize; 5] = [0xDFB000, 0xDFC000, 0xDFD000, 0xDFE000, 0xDFF000];
const MYLAB_GENERATION: usize = 0x04;
const MYLAB_POINTS: usize = 0x80;
const MYLAB_LEVEL: usize = 0x8A;
const MYLAB_BAG_IDS: usize = 0x8C;
const MYLAB_BAG_COUNTS: usize = 0x21C;
const MYLAB_ENCOUNTERS: usize = 0x280;
const MYLAB_ROSTER_COUNT: usize = 157;
const MYLAB_TREASURES: usize = 0x388;

const ARC2_SLOTS: usize = 40;
const DAY_SECONDS: i64 = 86_400;

pub const PLAFOND_POINTS: u32 = 99_999;

pub const NOMS_MISSIONS: [&str; 22] = [
    "Feed Meals",
    "Feed Snacks",
    "Clean Tamas",
    "Play Wins",
    "Clean Poop",
    "Collect Poop",
    "Fast Collections",
    "Visit Planets",
    "Put to Sleep",
    "Wake Tamas",
    "Connections",
    "Send Gifts",
    "Minigame Wins",
    "Earn Points",
    "Breeding",
    "Egg Hunt Wins",
    "Egg Food Types",
    "Chef Meals",
    "Land Adults",
    "Water Adults",
    "Sky Adults",
    "Tama Colors",
];

const MISSION_TARGETS: [u32; 22] = [
    500, 500, 100, 100, 100, 1000, 10, 7, 50, 50, 100, 50, 100, 99999, 50, 50, 18, 12, 16, 16, 16,
    16,
];

const MISSION_OFFSETS_STD: [usize; 22] = [
    0xB8, 0xBA, 0xBC, 0xBE, 0xC0, 0xC2, 0xC4, 0xC6, 0xC8, 0xCA, 0xCC, 0xCE, 0xD0, 0xD4, 0xD8,
    0xDA, 0xDC, 0xDF, 0xE1, 0xE3, 0xE5, 0xE7,
];

const MISSION_OFFSETS_NEON: [(usize, usize); 22] = [
    (0xC4, 0),
    (0xC6, 0),
    (0xC8, 0),
    (0xCA, 0),
    (0xCC, 0),
    (0xCE, 0),
    (0xD0, 0),
    (0xD2, 1),
    (0xD4, 0),
    (0xD6, 0),
    (0xD8, 0),
    (0xDA, 0),
    (0xDC, 0),
    (0xE0, 0),
    (0xE4, 0),
    (0xE6, 0),
    (0xE8, 3),
    (0xEB, 2),
    (0xED, 2),
    (0xEF, 2),
    (0xF1, 2),
    (0xF3, 2),
];

const NEON_MISSION_FLAGS: [usize; 3] = [0xF8, 0xFC, 0x100];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FamilleParadise {
    Gen1,
    Jade,
    Gen3,
    Neon,
}

#[derive(Debug, Clone, Copy)]
struct Layout {
    famille: FamilleParadise,
    points: usize,
    level: usize,
    tama: usize,
    poop: usize,
    dirt: usize,
    timers: usize,
    illness_timers: usize,
    elapsed: usize,
    bag: usize,
    roster: usize,
    roster_stride: usize,
    roster_packed: bool,
    stars: usize,
    table: usize,
    count: usize,
    active: usize,
    first: usize,
    first_index: usize,
    arc2_start: usize,
    arc2_bitmap: usize,
    noms_champs: [&'static str; 3],
}

const LAYOUT_GEN1: Layout = Layout {
    famille: FamilleParadise::Gen1,
    points: 0xB4,
    level: 0x7C,
    tama: 0x104,
    poop: 0x140,
    dirt: 0x142,
    timers: 0x170,
    illness_timers: 0x17C,
    elapsed: 0x18A,
    bag: 0x240,
    roster: 0x1BC,
    roster_stride: 8,
    roster_packed: true,
    stars: 0x1DC,
    table: 0x94214,
    count: 24,
    active: 0xDEE000,
    first: 0xDF2000,
    first_index: 1,
    arc2_start: 0xD4E000,
    arc2_bitmap: 0xA7C,
    noms_champs: ["Land", "Water", "Sky"],
};

const LAYOUT_JADE: Layout = Layout {
    famille: FamilleParadise::Jade,
    points: 0xB4,
    level: 0x7C,
    tama: 0x108,
    poop: 0x144,
    dirt: 0x146,
    timers: 0x174,
    illness_timers: 0x180,
    elapsed: 0x18E,
    bag: 0x244,
    roster: 0x1C0,
    roster_stride: 8,
    roster_packed: true,
    stars: 0x1E0,
    table: 0x9954C,
    count: 24,
    active: 0xDEE000,
    first: 0xDF2000,
    first_index: 1,
    arc2_start: 0xD4E000,
    arc2_bitmap: 0xA84,
    noms_champs: ["Land", "Water", "Forest"],
};

const LAYOUT_GEN3: Layout = Layout {
    famille: FamilleParadise::Gen3,
    points: 0xC0,
    level: 0x88,
    tama: 0x114,
    poop: 0x150,
    dirt: 0x152,
    timers: 0x188,
    illness_timers: 0x194,
    elapsed: 0x1A2,
    bag: 0x270,
    roster: 0x1F8,
    roster_stride: 4,
    roster_packed: false,
    stars: 0x20C,
    table: 0xACBB8,
    count: 32,
    active: 0xDCE000,
    first: 0xDD2000,
    first_index: 1,
    arc2_start: 0xD2E000,
    arc2_bitmap: 0xAB0,
    noms_champs: ["Tropical", "Glacier", "Forest"],
};

const LAYOUT_NEON: Layout = Layout {
    famille: FamilleParadise::Neon,
    points: 0xC0,
    level: 0x88,
    tama: 0x114,
    poop: 0x151,
    dirt: 0x153,
    timers: 0x190,
    illness_timers: 0x19C,
    elapsed: 0x1AA,
    bag: 0x284,
    roster: 0x20C,
    roster_stride: 4,
    roster_packed: false,
    stars: 0x220,
    table: 0xAE954,
    count: 33,
    active: 0xE4E000,
    first: 0xE52000,
    first_index: 2,
    arc2_start: 0xDAE000,
    arc2_bitmap: 0xAC4,
    noms_champs: ["Cosmic Planet", "New Planet", "Planet"],
};

fn layout_pour(edition: Edition) -> Option<&'static Layout> {
    match edition {
        Edition::Land | Edition::Water | Edition::Sky | Edition::Earth => Some(&LAYOUT_GEN1),
        Edition::JadeForest => Some(&LAYOUT_JADE),
        Edition::Tropics | Edition::Glacier => Some(&LAYOUT_GEN3),
        Edition::Neon => Some(&LAYOUT_NEON),
        Edition::Inconnue => None,
    }
}

fn lire_u16(b: &[u8], o: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(o..o + 2)?.try_into().ok()?))
}

fn lire_u32(b: &[u8], o: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(o..o + 4)?.try_into().ok()?))
}

fn ecrire_u16(b: &mut [u8], o: usize, v: u16) {
    b[o..o + 2].copy_from_slice(&v.to_le_bytes());
}

fn ecrire_u32(b: &mut [u8], o: usize, v: u32) {
    b[o..o + 4].copy_from_slice(&v.to_le_bytes());
}

/// CRC-16/ARC (polynome 0xA001), identique au controle du firmware sur les pages
/// de reglages de 4 Ko.
pub fn crc16_arc(data: &[u8]) -> u16 {
    let mut c: u16 = 0;
    for &byte in data {
        c ^= byte as u16;
        for _ in 0..8 {
            if c & 1 != 0 {
                c = (c >> 1) ^ 0xA001;
            } else {
                c >>= 1;
            }
        }
    }
    c
}

pub fn page_valide(page: &[u8]) -> bool {
    if page.len() != PAGE_FLASH {
        return false;
    }
    let calc = crc16_arc(&page[4..]);
    let u0 = lire_u16(page, 0).unwrap_or(0);
    let u2 = lire_u16(page, 2).unwrap_or(0);
    u0 == calc && u2 == !calc
}

pub fn sceller_page(page: &mut [u8]) {
    debug_assert_eq!(page.len(), PAGE_FLASH);
    let calc = crc16_arc(&page[4..]);
    ecrire_u16(page, 0, calc);
    ecrire_u16(page, 2, !calc);
}

fn somme_mots(buf: &[u8], debut: usize, fin: usize) -> u32 {
    let mut s: u32 = 0;
    let mut o = debut;
    while o + 4 <= fin {
        s = s.wrapping_add(u32::from_le_bytes([
            buf[o],
            buf[o + 1],
            buf[o + 2],
            buf[o + 3],
        ]));
        o += 4;
    }
    s
}

#[derive(Debug, Clone, Copy)]
pub struct InfosFantome {
    pub id: u16,
    pub stage: u16,
    pub longueur: usize,
}

/// Verifie la structure et la somme de controle d'un enregistrement 16 Ko de
/// personnage (actif, resident de champ ou etoile souvenir).
pub fn fantome_valide(record: &[u8], autoriser_tous_stades: bool) -> Option<InfosFantome> {
    if record.len() < TAILLE_SPRITES {
        return None;
    }
    let longueur = lire_u32(record, 0x10C)? as usize;
    let id_10a = lire_u16(record, 0x10A)?;
    let id_0e = lire_u16(record, 0x0E)?;
    let id = if id_10a != 0 { id_10a } else { id_0e };
    let stage = lire_u16(record, 0xFC)?;
    if id == 0 || id == 0xFFFF {
        return None;
    }
    let stade_ok = if autoriser_tous_stades {
        (2..=5).contains(&stage)
    } else {
        stage == 5
    };
    if !stade_ok {
        return None;
    }
    if longueur < TAILLE_SPRITES
        || longueur > TAILLE_RECORD
        || longueur > record.len()
        || longueur % 4 != 0
    {
        return None;
    }
    let s0 = lire_u32(record, 0)?;
    let s4 = lire_u32(record, 4)?;
    if s0.wrapping_add(s4) != 0 {
        return None;
    }
    if somme_mots(record, 8, longueur) != s0 {
        return None;
    }
    let mut fin = TAILLE_SPRITES;
    for p in 0..6 {
        let start = lire_u32(record, 0x110 + 8 * p)? as usize;
        let size = lire_u32(record, 0x114 + 8 * p)? as usize;
        if start == 0 && size == 0 {
            continue;
        }
        if start < fin || size < 24 || start + size > longueur || (start | size) % 4 != 0 {
            return None;
        }
        fin = start + size;
    }
    Some(InfosFantome {
        id,
        stage,
        longueur,
    })
}

fn table_valide(flash: &[u8], lay: &Layout) -> bool {
    if flash.len() < 0x1000000 {
        return false;
    }
    let Some(actif_ptr) = lire_u32(flash, lay.table) else {
        return false;
    };
    let Some(actif_len) = lire_u32(flash, lay.table + lay.count * 4) else {
        return false;
    };
    actif_ptr == 0x6000_0000 + lay.active as u32 && actif_len == TAILLE_RECORD as u32
}

fn adresse_slot_table(flash: &[u8], lay: &Layout, index: usize) -> Option<usize> {
    if index >= lay.count {
        return None;
    }
    let ptr = lire_u32(flash, lay.table + index * 4)?;
    let len = lire_u32(flash, lay.table + (lay.count + index) * 4)?;
    let attendu = if index == 0 {
        lay.active
    } else {
        lay.first + index.checked_sub(lay.first_index)? * TAILLE_RECORD
    };
    if ptr == 0x6000_0000 + attendu as u32 && len == TAILLE_RECORD as u32 {
        Some(attendu)
    } else {
        None
    }
}

fn adresse_miroir_actif(flash: &[u8], lay: &Layout) -> Option<usize> {
    let idx = lay.count.checked_sub(1)?;
    let ptr = lire_u32(flash, lay.table + idx * 4)?;
    let len = lire_u32(flash, lay.table + (lay.count + idx) * 4)?;
    if ptr >= 0x6000_0000 && len >= TAILLE_RECORD as u32 {
        let off = (ptr - 0x6000_0000) as usize;
        if off + TAILLE_RECORD <= flash.len() {
            return Some(off);
        }
    }
    None
}

struct PageActive {
    page: Vec<u8>,
    neon_index: usize,
    neon_gen: u32,
}

fn lire_page_active(flash: &[u8], lay: &Layout) -> Option<PageActive> {
    if lay.famille == FamilleParadise::Neon {
        let mut meilleur: Option<PageActive> = None;
        for (idx, &addr) in NEON_SETTINGS.iter().enumerate() {
            let p = flash.get(addr..addr + PAGE_FLASH)?;
            if !page_valide(p) {
                continue;
            }
            let gen = lire_u32(p, NEON_GENERATION)?;
            if meilleur.as_ref().is_none_or(|m| gen >= m.neon_gen) {
                meilleur = Some(PageActive {
                    page: p.to_vec(),
                    neon_index: idx,
                    neon_gen: gen,
                });
            }
        }
        meilleur
    } else {
        for addr in [SET_A, SET_B] {
            if let Some(p) = flash.get(addr..addr + PAGE_FLASH) {
                if page_valide(p) {
                    return Some(PageActive {
                        page: p.to_vec(),
                        neon_index: 0,
                        neon_gen: 0,
                    });
                }
            }
        }
        None
    }
}

fn effacer_evenement(page: &mut [u8], tama: usize, ev: usize) {
    let octet = ev >> 3;
    let masque = !(1u8 << (ev & 7));
    if tama >= 10 && octet < 5 {
        page[tama - 10 + octet] &= masque;
        page[tama - 5 + octet] &= masque;
    }
}

/// Remet toutes les jauges au maximum et reinitialise les compteurs de maladie,
/// de salete, de decroissance faim/bonheur et de temperature/meteo (Neon) pour
/// eviter qu'une maladie ne se redeclenche juste apres le redemarrage.
fn appliquer_soins_page(page: &mut [u8], lay: &Layout) {
    let t = lay.tama;
    page[t + 0x1C] = 6;
    page[t + 0x1D] = 20;
    // Preserve le bit 0 (Tama Sitter / nounou) tout en retirant les bits maladie.
    page[t + 0x10] &= 0x01;
    page[t + 0x14] &= !0x10;
    page[lay.dirt] = 0;
    page[lay.poop..lay.poop + 2].fill(0);
    page[lay.timers..lay.timers + 12].fill(0);
    page[lay.elapsed..lay.elapsed + 2].fill(0);
    page[lay.illness_timers..lay.illness_timers + 8].fill(0);
    // Compteurs de decroissance faim/bonheur (+0x40..+0x44) et compteur froid/pluie (+0x4C..+0x50).
    page[t + 0x40..t + 0x44].fill(0);
    page[t + 0x4C..t + 0x50].fill(0);
    // Efface les drapeaux d'evenements maladie (0x0A, 0x0B), salete (0x0E, 0x10), faim (0x11), bonheur (0x12).
    for ev in [0x0A, 0x0B, 0x0E, 0x10, 0x11, 0x12] {
        effacer_evenement(page, t, ev);
    }
}

/// Retrouve dynamiquement l'adresse du miroir SRAM de la page de reglages
/// Paradise active (valide sur les 4 familles sans adresse hardcodee).
pub fn localiser_miroir_sram(flash: &[u8], sram: &[u8], edition: Edition) -> Option<usize> {
    let lay = layout_pour(edition)?;
    let active = lire_page_active(flash, lay)?;
    let page = &active.page;
    let id_bytes = page.get(lay.tama + 4..lay.tama + 6)?;
    if id_bytes == [0, 0] || id_bytes == [0xFF, 0xFF] {
        return None;
    }
    let fenetre_fin = 0x300usize.min(page.len());
    let seuil = (fenetre_fin - 4) * 85 / 100;
    let max_base = sram.len().checked_sub(PAGE_FLASH)?;
    let mut base = 0usize;
    while base <= max_base {
        if sram[base + lay.tama + 4..base + lay.tama + 6] == *id_bytes
            && sram[base + lay.level] == page[lay.level]
        {
            let identiques = (4..fenetre_fin)
                .filter(|&i| sram[base + i] == page[i])
                .count();
            if identiques >= seuil {
                return Some(base);
            }
        }
        base += 4;
    }
    None
}

/// Maintient silencieusement le Tama en pleine sante directement dans le miroir
/// SRAM en direct (sans redemarrage ni interruption d'ecran).
pub fn maintenir_en_vie_sram(
    flash: &[u8],
    sram: &mut [u8],
    edition: Edition,
    cache_base: &mut Option<usize>,
) -> bool {
    let Some(lay) = layout_pour(edition) else {
        return false;
    };
    // Une ancienne adresse peut encore contenir un Tama plausible.
    // Revalider le miroir avec la page active, même après un réveil matériel.
    *cache_base = localiser_miroir_sram(flash, sram, edition);
    let Some(base) = *cache_base else {
        return false;
    };
    let miroir = &mut sram[base..base + PAGE_FLASH];
    let id = lire_u16(miroir, lay.tama + 4).unwrap_or(0);
    let stage = (miroir[lay.tama + 0x18] >> 2) & 7;
    if id == 0 || id == 0xFFFF || !(2..=5).contains(&stage) {
        return false;
    }
    appliquer_soins_page(miroir, lay);
    true
}

fn bit_page(page: &[u8], bit: usize) -> bool {
    let at = bit >> 3;
    at < page.len() && (page[at] & (1 << (bit & 7))) != 0
}

fn definir_bit_page(page: &mut [u8], bit: usize, val: bool) {
    let at = bit >> 3;
    if at < page.len() {
        let mask = 1u8 << (bit & 7);
        if val {
            page[at] |= mask;
        } else {
            page[at] &= !mask;
        }
    }
}

// ---------------------------------------------------------------------------
// Calendrier interne (2025-01-01 = jour 0) pour le decalage d'horloge en jeu
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HorlogeJeu {
    pub annee: u16,
    pub mois: u16,
    pub jour: u16,
    pub heure: u16,
    pub minute: u16,
    pub seconde: u16,
}

fn est_bissextile(y: i32) -> bool {
    (y % 4 == 0 && y % 100 != 0) || (y % 400 == 0)
}

fn jours_du_mois(y: i32, m: i32) -> i32 {
    match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if est_bissextile(y) {
                29
            } else {
                28
            }
        }
        _ => 30,
    }
}

fn calendrier_vers_secondes_2025(h: HorlogeJeu) -> Option<i64> {
    let y = h.annee as i32;
    let m = h.mois as i32;
    let d = h.jour as i32;
    if !(2025..=2099).contains(&y)
        || !(1..=12).contains(&m)
        || d < 1
        || d > jours_du_mois(y, m)
        || h.heure > 23
        || h.minute > 59
        || h.seconde > 59
    {
        return None;
    }
    let mut jours: i64 = 0;
    for yr in 2025..y {
        jours += if est_bissextile(yr) { 366 } else { 365 };
    }
    for mo in 1..m {
        jours += jours_du_mois(y, mo) as i64;
    }
    jours += (d - 1) as i64;
    Some(
        jours * DAY_SECONDS
            + h.heure as i64 * 3600
            + h.minute as i64 * 60
            + h.seconde as i64,
    )
}

fn secondes_2025_vers_calendrier(total: i64) -> Option<HorlogeJeu> {
    if total < 0 {
        return None;
    }
    let mut jours = total / DAY_SECONDS;
    let reste = total % DAY_SECONDS;
    let mut y = 2025i32;
    loop {
        let j_an = if est_bissextile(y) { 366 } else { 365 };
        if jours < j_an {
            break;
        }
        jours -= j_an;
        y += 1;
        if y > 2099 {
            return None;
        }
    }
    let mut m = 1i32;
    loop {
        let j_m = jours_du_mois(y, m) as i64;
        if jours < j_m {
            break;
        }
        jours -= j_m;
        m += 1;
    }
    let d = jours as u16 + 1;
    let heure = (reste / 3600) as u16;
    let minute = ((reste % 3600) / 60) as u16;
    let seconde = (reste % 60) as u16;
    Some(HorlogeJeu {
        annee: y as u16,
        mois: m as u16,
        jour: d,
        heure,
        minute,
        seconde,
    })
}

fn lire_calendrier_page(page: &[u8]) -> Option<HorlogeJeu> {
    let h = HorlogeJeu {
        annee: lire_u16(page, 0x1C)?,
        mois: lire_u16(page, 0x1E)?,
        jour: lire_u16(page, 0x20)?,
        heure: lire_u16(page, 0x22)?,
        minute: lire_u16(page, 0x24)?,
        seconde: lire_u16(page, 0x26)?,
    };
    calendrier_vers_secondes_2025(h)?;
    Some(h)
}

fn ecrire_calendrier_page(page: &mut [u8], h: HorlogeJeu) {
    ecrire_u16(page, 0x1C, h.annee);
    ecrire_u16(page, 0x1E, h.mois);
    ecrire_u16(page, 0x20, h.jour);
    ecrire_u16(page, 0x22, h.heure);
    ecrire_u16(page, 0x24, h.minute);
    ecrire_u16(page, 0x26, h.seconde);
}

fn lire_horloge_courante_page(page: &[u8], est_mylab: bool, rtc_secondes: u32) -> Option<HorlogeJeu> {
    let off = if est_mylab { 0x14 } else { 0x0C };
    let jours = lire_u32(page, off)? as i64;
    let secs = lire_u32(page, off + 4)? as i64;
    if jours > 30_000 || secs >= DAY_SECONDS {
        return lire_calendrier_page(page);
    }
    let total = jours * DAY_SECONDS + secs + rtc_secondes as i64;
    secondes_2025_vers_calendrier(total).or_else(|| lire_calendrier_page(page))
}

fn decaler_horloge_page(page: &mut [u8], est_mylab: bool, delta_secondes: i64) -> Result<(), String> {
    let off = if est_mylab { 0x14 } else { 0x0C };
    let jours = lire_u32(page, off).ok_or_else(|| "horloge illisible".to_string())? as i64;
    let secs = lire_u32(page, off + 4).ok_or_else(|| "horloge illisible".to_string())? as i64;
    let base_tot = jours * DAY_SECONDS + secs + delta_secondes;
    if base_tot < 0 {
        return Err("date cible anterieure a 2025".into());
    }
    if let Some(cal) = lire_calendrier_page(page) {
        let cal_tot = calendrier_vers_secondes_2025(cal)
            .ok_or_else(|| "calendrier invalide".to_string())?
            + delta_secondes;
        if cal_tot < 0 {
            return Err("date cible anterieure a 2025".into());
        }
        let nouveau_cal = secondes_2025_vers_calendrier(cal_tot)
            .ok_or_else(|| "date cible hors limites".to_string())?;
        ecrire_calendrier_page(page, nouveau_cal);
    }
    ecrire_u32(page, off, (base_tot / DAY_SECONDS) as u32);
    ecrire_u32(page, off + 4, (base_tot % DAY_SECONDS) as u32);
    Ok(())
}

fn synchroniser_horloge_page(
    page: &mut [u8],
    est_mylab: bool,
    cible: HorlogeJeu,
    rtc_secondes: u32,
) -> Result<(), String> {
    let cible_tot = calendrier_vers_secondes_2025(cible)
        .ok_or_else(|| "date cible hors limites (2025..2099)".to_string())?;
    let base_tot = cible_tot - rtc_secondes as i64;
    if base_tot < 0 {
        return Err("compteur horloge superieur a la date cible".into());
    }
    let off = if est_mylab { 0x14 } else { 0x0C };
    ecrire_u32(page, off, (base_tot / DAY_SECONDS) as u32);
    ecrire_u32(page, off + 4, (base_tot % DAY_SECONDS) as u32);
    if lire_calendrier_page(page).is_some() {
        ecrire_calendrier_page(page, cible);
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Structures d'etat exposees a l'interface
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct EtoileSouvenir {
    pub slot: usize,
    pub id: u16,
    pub stage: u16,
    pub age: u16,
    pub cause: u8,
    pub adresse: usize,
}

#[derive(Debug, Clone)]
pub struct ResidentChamp {
    pub champ: usize,
    pub nom_champ: &'static str,
    pub slot: usize,
    pub id: u16,
    pub stage: u16,
    pub adresse: usize,
}

#[derive(Debug, Clone)]
pub struct ObjetSac {
    pub slot: usize,
    pub id: u16,
    pub quantite: u8,
    pub reserve: u8,
}

#[derive(Debug, Clone)]
pub struct EtatMission {
    pub index: usize,
    pub nom: &'static str,
    pub complete: bool,
    pub actuel: u32,
    pub cible: u32,
}

#[derive(Debug, Clone)]
pub struct SlotArc2Installe {
    pub slot: usize,
    pub adresse: usize,
    pub id: u16,
    pub nom: String,
}

#[derive(Debug, Clone)]
pub struct EtatParadise {
    pub famille: FamilleParadise,
    pub points: u32,
    pub niveau: u8,
    pub id: u16,
    pub stage: u8,
    pub age: u16,
    pub faim: u8,
    pub bonheur: u8,
    pub proprete: u8,
    pub carburant: u8,
    pub erreurs_soin: u8,
    pub couleur_corps: u8,
    pub malade: u8,
    pub nounou: bool,
    pub caca: u8,
    pub salete: u8,
    pub vivant: bool,
    pub fantome_actif_valide: bool,
    pub horloge: Option<HorlogeJeu>,
    pub noms_champs: [&'static str; 3],
    pub capacite_champ: usize,
    pub etoiles: Vec<EtoileSouvenir>,
    pub residents: Vec<ResidentChamp>,
    pub sac: Vec<ObjetSac>,
    pub missions: Vec<EtatMission>,
    pub arc2_installes: Vec<SlotArc2Installe>,
}

#[derive(Debug, Clone)]
pub struct EtatMyLab {
    pub points: u32,
    pub niveau: u8,
    pub tresors: u32,
    pub tama_file_debloques: usize,
    pub horloge: Option<HorlogeJeu>,
    pub sac: Vec<ObjetSac>,
}

/// Ensemble de pages flash de 4 Ko a ecrire de maniere atomique avant redemarrage.
#[derive(Debug, Clone)]
pub struct ModifFlash {
    pub pages: Vec<(usize, Vec<u8>)>,
}

impl ModifFlash {
    fn ajouter_record(&mut self, base_addr: usize, record: &[u8]) {
        for k in 0..(TAILLE_RECORD / PAGE_FLASH) {
            let addr = base_addr + k * PAGE_FLASH;
            self.pages
                .push((addr, record[k * PAGE_FLASH..(k + 1) * PAGE_FLASH].to_vec()));
        }
    }

    fn effacer_record(&mut self, base_addr: usize) {
        let vide = vec![0xFFu8; PAGE_FLASH];
        for k in 0..(TAILLE_RECORD / PAGE_FLASH) {
            self.pages.push((base_addr + k * PAGE_FLASH, vide.clone()));
        }
    }

    fn ajouter_page_reglages(
        &mut self,
        lay: &Layout,
        active: &PageActive,
        mut page: Vec<u8>,
    ) -> Result<(), String> {
        if lay.famille == FamilleParadise::Neon {
            let next_gen = active
                .neon_gen
                .checked_add(1)
                .ok_or_else(|| "generation Neon saturee".to_string())?;
            ecrire_u32(&mut page, NEON_GENERATION, next_gen);
            sceller_page(&mut page);
            let next_addr = NEON_SETTINGS[(active.neon_index + 1) % NEON_SETTINGS.len()];
            self.pages.push((next_addr, page));
        } else {
            sceller_page(&mut page);
            self.pages.push((SET_A, page.clone()));
            self.pages.push((SET_B, page));
        }
        Ok(())
    }
}

/// Une écriture refusée laisse la flash et le suivi des pages dans leur état initial.
pub fn enregistrer_modif_flash(machine: &mut Machine, modif: &ModifFlash) -> Result<(), String> {
    let avant = machine.instantane();
    let revision = machine.bus.flash.revision;
    appliquer_modif_flash(machine, modif);
    if let Err(e) = machine.ecrire_sauvegarde() {
        machine.restaurer(&avant);
        machine.bus.flash.revision = revision;
        return Err(e);
    }
    Ok(())
}

/// Ecrit les pages modifiees dans la flash de la machine et les marque salies.
pub fn appliquer_modif_flash(machine: &mut Machine, modif: &ModifFlash) {
    for (addr, data) in &modif.pages {
        let fin = (addr + data.len()).min(machine.bus.flash.data.len());
        if *addr < fin {
            machine.bus.flash.data[*addr..fin].copy_from_slice(&data[..(fin - *addr)]);
            machine.bus.flash.pages_salies.insert(*addr / PAGE_FLASH);
            machine.bus.flash.revision = machine.bus.flash.revision.wrapping_add(1);
        }
    }
    machine.cpu.oublier_le_cache();
}

// ---------------------------------------------------------------------------
// My Lab : inspection et editions
// ---------------------------------------------------------------------------

fn lire_page_mylab(flash: &[u8]) -> Option<PageActive> {
    if flash.len() < 0x1000000 {
        return None;
    }
    let mut meilleur: Option<PageActive> = None;
    for (idx, &addr) in MYLAB_SETTINGS.iter().enumerate() {
        let p = flash.get(addr..addr + PAGE_FLASH)?;
        if !page_valide(p) {
            continue;
        }
        let gen = lire_u32(p, MYLAB_GENERATION)?;
        if meilleur.as_ref().is_none_or(|m| gen >= m.neon_gen) {
            meilleur = Some(PageActive {
                page: p.to_vec(),
                neon_index: idx,
                neon_gen: gen,
            });
        }
    }
    meilleur
}

fn sceller_modif_mylab(active: &PageActive, mut page: Vec<u8>) -> Result<ModifFlash, String> {
    let next_gen = active
        .neon_gen
        .checked_add(1)
        .ok_or_else(|| "generation My Lab saturee".to_string())?;
    ecrire_u32(&mut page, MYLAB_GENERATION, next_gen);
    sceller_page(&mut page);
    let next_addr = MYLAB_SETTINGS[(active.neon_index + 1) % MYLAB_SETTINGS.len()];
    Ok(ModifFlash {
        pages: vec![(next_addr, page)],
    })
}

/// Inspecte la sauvegarde My Lab (anneau APPDATA 0xDFB000..0xE00000, CRC-16/ARC).
pub fn inspecter_mylab(flash: &[u8]) -> Option<EtatMyLab> {
    let active = lire_page_mylab(flash)?;
    let p = &active.page;
    let points = lire_u32(p, MYLAB_POINTS)?;
    let niveau = p[MYLAB_LEVEL];
    let tresors = lire_u32(p, MYLAB_TREASURES).unwrap_or(0);
    let horloge = lire_calendrier_page(p);
    let mut tama_file_debloques = 0usize;
    for i in 0..MYLAB_ROSTER_COUNT {
        if (p[MYLAB_ENCOUNTERS + (i >> 3)] >> (i & 7)) & 1 != 0 {
            tama_file_debloques += 1;
        }
    }
    let mut sac = Vec::new();
    for slot in 0..200 {
        let q = (p[MYLAB_BAG_COUNTS + (slot >> 1)] >> ((slot & 1) * 4)) & 15;
        if q > 0 {
            let id = lire_u16(p, MYLAB_BAG_IDS + slot * 2).unwrap_or(0);
            if id > 0 {
                sac.push(ObjetSac {
                    slot,
                    id,
                    quantite: q,
                    reserve: 0,
                });
            }
        }
    }
    Some(EtatMyLab {
        points,
        niveau,
        tresors,
        tama_file_debloques,
        horloge,
        sac,
    })
}

pub fn modifier_points_mylab(flash: &[u8], points: u32) -> Result<ModifFlash, String> {
    if points > PLAFOND_POINTS {
        return Err("solde hors limites".into());
    }
    let active = lire_page_mylab(flash)
        .ok_or_else(|| "page de reglages My Lab absente ou invalide".to_string())?;
    let mut page = active.page.clone();
    ecrire_u32(&mut page, MYLAB_POINTS, points);
    sceller_modif_mylab(&active, page)
}

pub fn modifier_niveau_mylab(flash: &[u8], niveau: u8) -> Result<ModifFlash, String> {
    if !(1..=5).contains(&niveau) {
        return Err("niveau chercheur hors limites (1..5)".into());
    }
    let active = lire_page_mylab(flash)
        .ok_or_else(|| "page de reglages My Lab absente ou invalide".to_string())?;
    let mut page = active.page.clone();
    page[MYLAB_LEVEL] = niveau;
    sceller_modif_mylab(&active, page)
}

pub fn modifier_tresor_mylab(
    flash: &[u8],
    index: Option<usize>,
    valeur: bool,
) -> Result<ModifFlash, String> {
    let active = lire_page_mylab(flash)
        .ok_or_else(|| "page de reglages My Lab absente ou invalide".to_string())?;
    let mut page = active.page.clone();
    let mut mask = lire_u32(&page, MYLAB_TREASURES).unwrap_or(0);
    if let Some(i) = index {
        if i >= 30 {
            return Err("index tresor invalide".into());
        }
        if valeur {
            mask |= 1 << i;
        } else {
            mask &= !(1 << i);
        }
    } else if valeur {
        mask |= (1u32 << 30) - 1;
    } else {
        mask &= !((1u32 << 30) - 1);
    }
    ecrire_u32(&mut page, MYLAB_TREASURES, mask);
    sceller_modif_mylab(&active, page)
}

pub fn debloquer_tama_file_mylab(flash: &[u8]) -> Result<ModifFlash, String> {
    let active = lire_page_mylab(flash)
        .ok_or_else(|| "page de reglages My Lab absente ou invalide".to_string())?;
    let mut page = active.page.clone();
    for i in 0..MYLAB_ROSTER_COUNT {
        page[MYLAB_ENCOUNTERS + (i >> 3)] |= 1 << (i & 7);
    }
    sceller_modif_mylab(&active, page)
}

pub fn modifier_sac_mylab(flash: &[u8], slot: usize, quantite: u8) -> Result<ModifFlash, String> {
    if slot >= 200 || quantite > 10 {
        return Err("slot ou quantite invalide".into());
    }
    let active = lire_page_mylab(flash)
        .ok_or_else(|| "page de reglages My Lab absente ou invalide".to_string())?;
    let mut page = active.page.clone();
    let off = MYLAB_BAG_COUNTS + (slot >> 1);
    let shift = (slot & 1) * 4;
    page[off] = (page[off] & !(15 << shift)) | ((quantite & 15) << shift);
    sceller_modif_mylab(&active, page)
}

pub fn ajouter_objet_mylab(flash: &[u8], id: u16, quantite: u8) -> Result<ModifFlash, String> {
    if id == 0 || id == 0xFFFF || !(1..=10).contains(&quantite) {
        return Err("objet ou quantite invalide".into());
    }
    let active = lire_page_mylab(flash)
        .ok_or_else(|| "page de reglages My Lab absente ou invalide".to_string())?;
    let mut page = active.page.clone();
    let mut libre = None;
    for slot in 0..200 {
        let off = MYLAB_BAG_COUNTS + (slot >> 1);
        let shift = (slot & 1) * 4;
        let q = (page[off] >> shift) & 15;
        let cur_id = lire_u16(&page, MYLAB_BAG_IDS + slot * 2).unwrap_or(0);
        if q > 0 && cur_id == id {
            let nouvelle = (q + quantite).min(10);
            page[off] = (page[off] & !(15 << shift)) | (nouvelle << shift);
            return sceller_modif_mylab(&active, page);
        }
        if libre.is_none() && q == 0 {
            libre = Some(slot);
        }
    }
    let slot = libre.ok_or_else(|| "sac plein".to_string())?;
    ecrire_u16(&mut page, MYLAB_BAG_IDS + slot * 2, id);
    let off = MYLAB_BAG_COUNTS + (slot >> 1);
    let shift = (slot & 1) * 4;
    page[off] = (page[off] & !(15 << shift)) | (quantite << shift);
    sceller_modif_mylab(&active, page)
}

pub fn horloge_courante_mylab(flash: &[u8], rtc_secondes: u32) -> Option<HorlogeJeu> {
    let active = lire_page_mylab(flash)?;
    lire_horloge_courante_page(&active.page, true, rtc_secondes)
}

pub fn decaler_horloge_mylab(flash: &[u8], delta_secondes: i64) -> Result<ModifFlash, String> {
    let active = lire_page_mylab(flash)
        .ok_or_else(|| "page de reglages My Lab absente ou invalide".to_string())?;
    let mut page = active.page.clone();
    decaler_horloge_page(&mut page, true, delta_secondes)?;
    sceller_modif_mylab(&active, page)
}

pub fn synchroniser_horloge_mylab(
    flash: &[u8],
    cible: HorlogeJeu,
    rtc_secondes: u32,
) -> Result<ModifFlash, String> {
    let active = lire_page_mylab(flash)
        .ok_or_else(|| "page de reglages My Lab absente ou invalide".to_string())?;
    let mut page = active.page.clone();
    synchroniser_horloge_page(&mut page, true, cible, rtc_secondes)?;
    sceller_modif_mylab(&active, page)
}

// ---------------------------------------------------------------------------
// Paradise : inspection complete et editions
// ---------------------------------------------------------------------------

/// Resume leger de l'etat du Tama extrait d'un jeu de pages flash (sauvegarde ou instantane).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResumeTama {
    pub id: u16,
    pub stage: u8,
    pub vivant: bool,
    pub niveau: u8,
    pub faim: u8,
    pub bonheur: u8,
    pub age: u16,
    pub malade: u8,
    pub nounou: bool,
    pub caca: u8,
    pub couleur_corps: u8,
    pub points: u32,
    pub est_mylab: bool,
    pub tresors_mylab: usize,
}

fn lire_page_mixte<'a>(
    pages: &'a BTreeMap<usize, Vec<u8>>,
    flash_base: &'a [u8],
    addr: usize,
) -> Option<&'a [u8]> {
    if let Some(p) = pages.get(&(addr / PAGE_FLASH)) {
        if p.len() >= PAGE_FLASH {
            return Some(&p[..PAGE_FLASH]);
        }
    }
    flash_base.get(addr..addr + PAGE_FLASH)
}

/// Extrait un resume rapide du Tama a partir des pages modifiees d'une sauvegarde
/// (.tamasave) ou d'un instantane (.tamastate), sans copier les 16 Mo de flash.
pub fn resumer_pages(
    pages: &BTreeMap<usize, Vec<u8>>,
    flash_base: &[u8],
    edition: Edition,
    est_mylab: bool,
) -> Option<ResumeTama> {
    if est_mylab {
        let mut meilleur: Option<(u32, &[u8])> = None;
        for &addr in &MYLAB_SETTINGS {
            let Some(p) = lire_page_mixte(pages, flash_base, addr) else {
                continue;
            };
            if !page_valide(p) {
                continue;
            }
            let gen = lire_u32(p, MYLAB_GENERATION)?;
            if meilleur.as_ref().is_none_or(|(g, _)| gen >= *g) {
                meilleur = Some((gen, p));
            }
        }
        let (_, p) = meilleur?;
        let points = lire_u32(p, MYLAB_POINTS)?;
        let niveau = p[MYLAB_LEVEL];
        let tresors = lire_u32(p, MYLAB_TREASURES).unwrap_or(0);
        let tresors_mylab = (tresors & ((1u32 << 30) - 1)).count_ones() as usize;
        return Some(ResumeTama {
            id: 0,
            stage: 0,
            vivant: true,
            niveau,
            faim: 0,
            bonheur: 0,
            age: 0,
            malade: 0,
            nounou: false,
            caca: 0,
            couleur_corps: 0,
            points,
            est_mylab: true,
            tresors_mylab,
        });
    }

    let lay = layout_pour(edition)?;
    let page = if lay.famille == FamilleParadise::Neon {
        let mut meilleur: Option<(u32, &[u8])> = None;
        for &addr in &NEON_SETTINGS {
            let Some(p) = lire_page_mixte(pages, flash_base, addr) else {
                continue;
            };
            if !page_valide(p) {
                continue;
            }
            let gen = lire_u32(p, NEON_GENERATION)?;
            if meilleur.as_ref().is_none_or(|(g, _)| gen >= *g) {
                meilleur = Some((gen, p));
            }
        }
        meilleur?.1
    } else {
        let mut trouvee = None;
        for addr in [SET_A, SET_B] {
            if let Some(p) = lire_page_mixte(pages, flash_base, addr) {
                if page_valide(p) {
                    trouvee = Some(p);
                    break;
                }
            }
        }
        trouvee?
    };

    let t = lay.tama;
    let points = lire_u32(page, lay.points)?;
    let niveau = page[lay.level] & 15;
    let id = lire_u16(page, t + 4)?;
    let age = lire_u16(page, t + 0xC)?;
    let brut_etat = page[t + 0x10];
    let nounou = (brut_etat & 0x01) != 0;
    let malade = brut_etat & !0x01;
    let stage = (page[t + 0x18] >> 2) & 7;
    let couleur_corps = page[t + 0x19] & 31;
    let faim = page[t + 0x1C];
    let bonheur = page[t + 0x1D];
    let caca = page[lay.poop];
    let vivant = id > 0 && id < 0xFFFF && (2..=5).contains(&stage);
    Some(ResumeTama {
        id,
        stage,
        vivant,
        niveau,
        faim,
        bonheur,
        age,
        malade,
        nounou,
        caca,
        couleur_corps,
        points,
        est_mylab: false,
        tresors_mylab: 0,
    })
}

/// Extrait le resume du Tama directement depuis la flash courante de la console.
pub fn resumer_flash(flash: &[u8], edition: Edition, est_mylab: bool) -> Option<ResumeTama> {
    resumer_pages(&BTreeMap::new(), flash, edition, est_mylab)
}

/// Inspecte la sauvegarde Paradise presente en flash (toutes editions Paradise).
pub fn inspecter(flash: &[u8], edition: Edition) -> Option<EtatParadise> {
    let lay = layout_pour(edition)?;
    if !table_valide(flash, lay) {
        return None;
    }
    let active = lire_page_active(flash, lay)?;
    let p = &active.page;
    let t = lay.tama;
    let points = lire_u32(p, lay.points)?;
    let niveau = p[lay.level] & 15;
    let id = lire_u16(p, t + 4)?;
    let age = lire_u16(p, t + 0xC)?;
    let brut_etat = p[t + 0x10];
    let nounou = (brut_etat & 0x01) != 0;
    let malade = brut_etat & !0x01;
    let stage = (p[t + 0x18] >> 2) & 7;
    let couleur_corps = p[t + 0x19] & 31;
    let carburant = p[t + 0x1B];
    let faim = p[t + 0x1C];
    let bonheur = p[t + 0x1D];
    let erreurs_soin = p[t + 0x1E];
    let caca = p[lay.poop];
    let salete = p[lay.dirt];
    let proprete = if p[t + 0x14] & 16 != 0 {
        0
    } else {
        3u8.saturating_sub(salete)
    };
    let vivant = id > 0 && id < 0xFFFF && (2..=5).contains(&stage);
    let fantome_actif_valide = flash
        .get(lay.active..lay.active + TAILLE_RECORD)
        .and_then(|r| fantome_valide(r, true))
        .is_some();
    let horloge = lire_calendrier_page(p);

    // Etoiles souvenirs (slots 0..5).
    let (star_shift, star_mask) = if lay.famille == FamilleParadise::Neon {
        (13u32, 1023u32)
    } else {
        (4u32, 255u32)
    };
    let mut etoiles = Vec::new();
    for slot in 0..5 {
        let word = lire_u32(p, lay.stars + slot * 4).unwrap_or(0);
        if word & 1 == 0 {
            continue;
        }
        let idx = lay.count - 7 + slot;
        let Some(addr) = adresse_slot_table(flash, lay, idx) else {
            continue;
        };
        let Some(rec) = flash.get(addr..addr + TAILLE_RECORD) else {
            continue;
        };
        let Some(info) = fantome_valide(rec, true) else {
            continue;
        };
        etoiles.push(EtoileSouvenir {
            slot,
            id: info.id,
            stage: info.stage,
            age: ((word >> star_shift) & star_mask) as u16,
            cause: ((word >> 1) & 7) as u8,
            adresse: addr,
        });
    }

    // Residents actuellement places dans les 3 champs.
    let mut residents = Vec::new();
    let slots_par_champ = if lay.roster_packed { 4 } else { 8 };
    for champ in 0..3 {
        let ra = lay.roster + champ * lay.roster_stride;
        let mask = if lay.roster_packed {
            (lire_u16(p, ra).unwrap_or(0) >> 6) & 0x0F
        } else {
            p[ra + 1] as u16
        };
        for slot in 0..slots_par_champ {
            if mask & (1 << slot) == 0 {
                continue;
            }
            let idx = lay.first_index + champ * slots_par_champ + slot;
            let Some(addr) = adresse_slot_table(flash, lay, idx) else {
                continue;
            };
            let Some(rec) = flash.get(addr..addr + TAILLE_RECORD) else {
                continue;
            };
            let Some(info) = fantome_valide(rec, false) else {
                continue;
            };
            residents.push(ResidentChamp {
                champ,
                nom_champ: lay.noms_champs[champ],
                slot,
                id: info.id,
                stage: info.stage,
                adresse: addr,
            });
        }
    }

    // Sac d'objets (640 emplacements).
    let neon = lay.famille == FamilleParadise::Neon;
    let mut sac = Vec::new();
    for slot in 0..640 {
        let item_id = lire_u16(p, lay.bag + slot * 2).unwrap_or(0);
        if !neon && item_id == 0 {
            break;
        }
        let off = lay.bag + 0x500 + (slot >> 1);
        let shift = (slot & 1) * 4;
        let quantite = (p[off] >> shift) & 15;
        let reserve = if neon { (p[off + 320] >> shift) & 15 } else { 0 };
        if item_id > 0 && item_id != 0xFFFF && quantite > 0 {
            sac.push(ObjetSac {
                slot,
                id: item_id,
                quantite,
                reserve,
            });
        }
    }

    // 22 missions.
    let mut missions = Vec::with_capacity(22);
    if neon {
        let flags = lire_u32(p, NEON_MISSION_FLAGS[0]).unwrap_or(0);
        for i in 0..22 {
            let cible = MISSION_TARGETS[i];
            let (off, bytes) = MISSION_OFFSETS_NEON[i];
            let actuel = if bytes > 0 {
                let mut cur = 0u32;
                for k in 0..bytes {
                    cur += p.get(off + k).copied().unwrap_or(0).count_ones();
                }
                cur
            } else if i == 13 {
                lire_u32(p, off).unwrap_or(0)
            } else {
                lire_u16(p, off).unwrap_or(0) as u32
            };
            missions.push(EtatMission {
                index: i,
                nom: NOMS_MISSIONS[i],
                complete: (flags & (1 << i)) != 0,
                actuel,
                cible,
            });
        }
    } else {
        let shift = if lay.famille == FamilleParadise::Gen3 {
            12
        } else {
            0
        };
        for i in 0..22 {
            let cible = MISSION_TARGETS[i];
            let bit = (0xF4 + shift) * 8 + i;
            let off = MISSION_OFFSETS_STD[i] + shift;
            let actuel = if i >= 16 {
                let mut cur = 0u32;
                for k in 0..(cible as usize) {
                    if bit_page(p, off * 8 + k) {
                        cur += 1;
                    }
                }
                cur
            } else if i == 13 {
                lire_u32(p, off).unwrap_or(0)
            } else {
                lire_u16(p, off).unwrap_or(0) as u32
            };
            missions.push(EtatMission {
                index: i,
                nom: NOMS_MISSIONS[i],
                complete: bit_page(p, bit),
                actuel,
                cible,
            });
        }
    }

    // Objets ARC2 installes (40 slots telechargeables).
    let mut arc2_installes = Vec::new();
    for slot in 0..ARC2_SLOTS {
        if (p[lay.arc2_bitmap + (slot >> 3)] & (1 << (slot & 7))) == 0 {
            continue;
        }
        let addr = lay.arc2_start + slot * TAILLE_RECORD;
        if let Some(slice) = flash.get(addr..addr + TAILLE_RECORD) {
            if let Some(obj) = catalogue::analyser_objet_arc2(slice) {
                arc2_installes.push(SlotArc2Installe {
                    slot,
                    adresse: addr,
                    id: obj.id,
                    nom: obj.nom,
                });
            }
        }
    }

    Some(EtatParadise {
        famille: lay.famille,
        points,
        niveau,
        id,
        stage,
        age,
        faim,
        bonheur,
        proprete,
        carburant,
        erreurs_soin,
        couleur_corps,
        malade,
        nounou,
        caca,
        salete,
        vivant,
        fantome_actif_valide,
        horloge,
        noms_champs: lay.noms_champs,
        capacite_champ: slots_par_champ,
        etoiles,
        residents,
        sac,
        missions,
        arc2_installes,
    })
}

pub fn modifier_points(flash: &[u8], edition: Edition, points: u32) -> Result<ModifFlash, String> {
    if points > PLAFOND_POINTS {
        return Err("solde hors limites".into());
    }
    let lay = layout_pour(edition).ok_or_else(|| "edition non prise en charge".to_string())?;
    if !table_valide(flash, lay) {
        return Err("table flash non reconnue".into());
    }
    let active = lire_page_active(flash, lay)
        .ok_or_else(|| "page de reglages absente ou invalide".to_string())?;
    let mut page = active.page.clone();
    ecrire_u32(&mut page, lay.points, points);
    let mut modif = ModifFlash { pages: Vec::new() };
    modif.ajouter_page_reglages(lay, &active, page)?;
    Ok(modif)
}

pub fn soigner_et_combler(flash: &[u8], edition: Edition) -> Result<ModifFlash, String> {
    let lay = layout_pour(edition).ok_or_else(|| "edition non prise en charge".to_string())?;
    if !table_valide(flash, lay) {
        return Err("table flash non reconnue".into());
    }
    let active = lire_page_active(flash, lay)
        .ok_or_else(|| "page de reglages absente ou invalide".to_string())?;
    let mut page = active.page.clone();
    let id = lire_u16(&page, lay.tama + 4).unwrap_or(0);
    let stage = (page[lay.tama + 0x18] >> 2) & 7;
    if id == 0 || id == 0xFFFF || !(2..=5).contains(&stage) {
        return Err("aucun Tama actif a soigner".into());
    }
    appliquer_soins_page(&mut page, lay);
    let mut modif = ModifFlash { pages: Vec::new() };
    modif.ajouter_page_reglages(lay, &active, page)?;
    Ok(modif)
}

/// Active ou desactive la nounou native du jeu (Tama Sitter, bit 0 de tama+0x10).
/// Lorsque la nounou est appelee en dehors de sa plage horaire (7h-19h), l'heure
/// de la console est ajustee a 10h00 pour que le firmware la maintienne active.
pub fn definir_nounou(
    flash: &[u8],
    edition: Edition,
    actif: bool,
    rtc_secondes: u32,
) -> Result<(ModifFlash, bool), String> {
    let lay = layout_pour(edition).ok_or_else(|| "edition non prise en charge".to_string())?;
    if !table_valide(flash, lay) {
        return Err("table flash non reconnue".into());
    }
    let active = lire_page_active(flash, lay)
        .ok_or_else(|| "page de reglages absente ou invalide".to_string())?;
    let mut page = active.page.clone();
    let id = lire_u16(&page, lay.tama + 4).unwrap_or(0);
    let stage = (page[lay.tama + 0x18] >> 2) & 7;
    if id == 0 || id == 0xFFFF || !(2..=5).contains(&stage) {
        return Err("aucun Tama actif".into());
    }
    let mut heure_ajustee = false;
    if actif {
        page[lay.tama + 0x10] |= 0x01;
        if let Some(mut h) = lire_horloge_courante_page(&page, false, rtc_secondes) {
            if h.heure < 7 || h.heure >= 19 {
                h.heure = 10;
                h.minute = 0;
                h.seconde = 0;
                if synchroniser_horloge_page(&mut page, false, h, rtc_secondes).is_ok() {
                    heure_ajustee = true;
                }
            }
        }
    } else {
        page[lay.tama + 0x10] &= !0x01;
    }
    let mut modif = ModifFlash { pages: Vec::new() };
    modif.ajouter_page_reglages(lay, &active, page)?;
    Ok((modif, heure_ajustee))
}

/// Endort (22h05, sans nounou) ou reveille (10h00) le Tama proprement en calant
/// la base horaire du jeu sans simuler de faim.
pub fn definir_sommeil(
    flash: &[u8],
    edition: Edition,
    dormir: bool,
    rtc_secondes: u32,
) -> Result<ModifFlash, String> {
    let lay = layout_pour(edition).ok_or_else(|| "edition non prise en charge".to_string())?;
    if !table_valide(flash, lay) {
        return Err("table flash non reconnue".into());
    }
    let active = lire_page_active(flash, lay)
        .ok_or_else(|| "page de reglages absente ou invalide".to_string())?;
    let mut page = active.page.clone();
    let id = lire_u16(&page, lay.tama + 4).unwrap_or(0);
    let stage = (page[lay.tama + 0x18] >> 2) & 7;
    if id == 0 || id == 0xFFFF || !(2..=5).contains(&stage) {
        return Err("aucun Tama actif".into());
    }
    let mut h = lire_horloge_courante_page(&page, false, rtc_secondes)
        .ok_or_else(|| "horloge du jeu introuvable".to_string())?;
    if dormir {
        page[lay.tama + 0x10] &= !0x01;
        h.heure = 22;
        h.minute = 5;
        h.seconde = 0;
    } else {
        h.heure = 10;
        h.minute = 0;
        h.seconde = 0;
    }
    synchroniser_horloge_page(&mut page, false, h, rtc_secondes)?;
    let mut modif = ModifFlash { pages: Vec::new() };
    modif.ajouter_page_reglages(lay, &active, page)?;
    Ok(modif)
}

#[derive(Debug, Clone, Default)]
pub struct EditsParadise {
    pub niveau: Option<u8>,
    pub age: Option<u16>,
    pub carburant: Option<u8>,
    pub erreurs_soin: Option<u8>,
    pub couleur_corps: Option<u8>,
}

pub fn appliquer_editions_paradise(
    flash: &[u8],
    edition: Edition,
    edits: &EditsParadise,
) -> Result<ModifFlash, String> {
    let lay = layout_pour(edition).ok_or_else(|| "edition non prise en charge".to_string())?;
    if !table_valide(flash, lay) {
        return Err("table flash non reconnue".into());
    }
    let active = lire_page_active(flash, lay)
        .ok_or_else(|| "page de reglages absente ou invalide".to_string())?;
    let mut page = active.page.clone();
    let t = lay.tama;
    if let Some(lvl) = edits.niveau {
        let lvl = lvl.min(10);
        let cur = page[lay.level] & 15;
        page[lay.level] = if lay.famille != FamilleParadise::Neon && lvl > cur {
            (page[lay.level] & 0xF0) | lvl
        } else {
            lvl * 0x11
        };
    }
    if let Some(age) = edits.age {
        ecrire_u16(&mut page, t + 0xC, age.min(999));
    }
    if let Some(fuel) = edits.carburant {
        page[t + 0x1B] = fuel.min(60);
    }
    if let Some(mistakes) = edits.erreurs_soin {
        let visible = mistakes.min(6);
        for i in 0..6 {
            if i >= visible as usize {
                page[t + 0x34 + i] = 0;
            } else if i >= page[t + 0x33] as usize || page[t + 0x34 + i] == 0 {
                page[t + 0x34 + i] = 0x11;
            }
        }
        page[t + 0x33] = visible;
        page[t + 0x1E] = mistakes;
    }
    if let Some(col) = edits.couleur_corps {
        page[t + 0x19] = (page[t + 0x19] & !31) | (col & 31);
    }
    let mut modif = ModifFlash { pages: Vec::new() };
    modif.ajouter_page_reglages(lay, &active, page)?;
    Ok(modif)
}

/// Scelle le bloc fantome/genes de 16 Ko (somme u32 sur [8..longueur] + oppose).
pub fn sceller_fantome(rec: &mut [u8], longueur: usize) {
    if rec.len() < TAILLE_RECORD || longueur < TAILLE_SPRITES || longueur > TAILLE_RECORD {
        return;
    }
    let ln = (longueur + 3) & !3;
    ecrire_u32(rec, 0x10C, ln as u32);
    let mut sum: u32 = 0;
    let mut o = 8usize;
    while o + 4 <= ln {
        sum = sum.wrapping_add(lire_u32(rec, o).unwrap_or(0));
        o += 4;
    }
    ecrire_u32(rec, 0, sum);
    ecrire_u32(rec, 4, sum.wrapping_neg());
}

/// Modifie directement l'espece (ID + stade), les yeux (genes d'un autre personnage
/// ou retour aux yeux d'origine) et/ou la palette de couleur du Tama actif.
/// Met a jour simultanement la page de reglages, l'enregistrement actif de 16 Ko
/// et son miroir en Flash.
pub fn modifier_espece_et_genes(
    flash: &[u8],
    edition: Edition,
    nouvelle_espece: Option<(u16, u8)>,
    nouveaux_yeux: Option<Option<(u16, &[u8], &[u8])>>,
    nouvelle_couleur: Option<u8>,
) -> Result<ModifFlash, String> {
    let lay = layout_pour(edition).ok_or_else(|| "edition non prise en charge".to_string())?;
    if !table_valide(flash, lay) {
        return Err("table flash non reconnue".into());
    }
    let active = lire_page_active(flash, lay)
        .ok_or_else(|| "page de reglages absente ou invalide".to_string())?;
    let mut page = active.page.clone();
    let t = lay.tama;
    let mut id_courant = lire_u16(&page, t + 4).unwrap_or(0);
    let mut stage_courant = (page[t + 0x18] >> 2) & 7;
    if id_courant == 0 || id_courant == 0xFFFF || !(1..=5).contains(&stage_courant) {
        return Err("aucun Tama actif a modifier".into());
    }

    if let Some((new_id, new_stage)) = nouvelle_espece {
        if !(2..=5).contains(&new_stage) || new_id == 0 || new_id == 0xFFFF {
            return Err("espece ou stade invalide".into());
        }
        id_courant = new_id;
        stage_courant = new_stage;
        ecrire_u16(&mut page, t + 4, new_id);
        ecrire_u16(&mut page, t + 6, new_id);
        page[t + 0x18] = (page[t + 0x18] & !0x1C) | ((new_stage & 7) << 2);
        ecrire_u32(&mut page, t + 0x48, 0);
    }
    if let Some(col) = nouvelle_couleur {
        page[t + 0x19] = (page[t + 0x19] & !31) | (col & 31);
    }

    let mut modif = ModifFlash { pages: Vec::new() };
    if nouvelle_espece.is_some() || nouveaux_yeux.is_some() {
        let mut rec = flash
            .get(lay.active..lay.active + TAILLE_RECORD)
            .ok_or_else(|| "zone active hors limites".to_string())?
            .to_vec();
        if fantome_valide(&rec, true).is_none() {
            rec.fill(0);
            rec[8] = 1;
            ecrire_u16(&mut rec, 0x0C, id_courant);
            ecrire_u16(&mut rec, 0x0E, id_courant);
            ecrire_u16(&mut rec, 0xFC, stage_courant as u16);
            ecrire_u16(&mut rec, 0x10A, id_courant);
            sceller_fantome(&mut rec, TAILLE_SPRITES);
        }
        ecrire_u16(&mut rec, 0x0E, id_courant);
        ecrire_u16(&mut rec, 0xFC, stage_courant as u16);
        ecrire_u16(&mut rec, 0x10A, id_courant);

        if let Some(choix_yeux) = nouveaux_yeux {
            // Reconstruit les 6 slots de sprites a partir de TAILLE_SPRITES (0x1D34) en preservant l'en-tete 0x140..0x1D34.
            let mut parts: [Option<Vec<u8>>; 6] = [None, None, None, None, None, None];
            for p in 0..6 {
                let st = lire_u32(&rec, 0x110 + 8 * p).unwrap_or(0) as usize;
                let sz = lire_u32(&rec, 0x114 + 8 * p).unwrap_or(0) as usize;
                if sz >= 24 && st >= TAILLE_SPRITES && st + sz <= TAILLE_RECORD {
                    parts[p] = Some(rec[st..st + sz].to_vec());
                }
            }
            match choix_yeux {
                None => {
                    ecrire_u16(&mut rec, 0x0C, id_courant);
                    parts[1] = None;
                    parts[4] = None;
                }
                Some((eye_id, grand, petit)) => {
                    ecrire_u16(&mut rec, 0x0C, eye_id);
                    parts[1] = Some(grand.to_vec());
                    parts[4] = Some(petit.to_vec());
                }
            }
            rec[0x110..0x140].fill(0);
            rec[TAILLE_SPRITES..TAILLE_RECORD].fill(0);
            let mut cur = TAILLE_SPRITES;
            for p in 0..6 {
                if let Some(ref blob) = parts[p] {
                    let al = (blob.len() + 3) & !3;
                    if cur + al > TAILLE_RECORD {
                        return Err("sprites trop volumineux pour le bloc actif (16 Ko)".into());
                    }
                    ecrire_u32(&mut rec, 0x110 + 8 * p, cur as u32);
                    ecrire_u32(&mut rec, 0x114 + 8 * p, al as u32);
                    rec[cur..cur + blob.len()].copy_from_slice(blob);
                    cur += al;
                }
            }
            sceller_fantome(&mut rec, cur);
        } else {
            let ln = lire_u32(&rec, 0x10C).unwrap_or(TAILLE_SPRITES as u32) as usize;
            sceller_fantome(&mut rec, ln.clamp(TAILLE_SPRITES, TAILLE_RECORD));
        }

        modif.ajouter_record(lay.active, &rec);
        if let Some(miroir) = adresse_miroir_actif(flash, lay) {
            modif.ajouter_record(miroir, &rec);
        }
    }

    modif.ajouter_page_reglages(lay, &active, page)?;
    Ok(modif)
}

/// Avance le compteur d'evolution du stade courant jusqu'a son seuil afin que
/// le firmware declenche l'evolution naturelle du Tama juste apres relance.
pub fn declencher_evolution_paradise(
    flash: &[u8],
    edition: Edition,
    minutes_evolution: Option<u16>,
) -> Result<ModifFlash, String> {
    let lay = layout_pour(edition).ok_or_else(|| "edition non prise en charge".to_string())?;
    if !table_valide(flash, lay) {
        return Err("table flash non reconnue".into());
    }
    let active = lire_page_active(flash, lay)
        .ok_or_else(|| "page de reglages absente ou invalide".to_string())?;
    let mut page = active.page.clone();
    let t = lay.tama;
    let id = lire_u16(&page, t + 4).unwrap_or(0);
    let stage = (page[t + 0x18] >> 2) & 7;
    if id == 0 || id == 0xFFFF || !(1..=4).contains(&stage) {
        return Err("le Tama actif est deja adulte ou inactif".into());
    }
    let cible_sec: u32 = match stage {
        1 => 60,
        2 => minutes_evolution.unwrap_or(60).max(1) as u32 * 60,
        3 | 4 => minutes_evolution.unwrap_or(1440).max(1) as u32 * 60,
        _ => return Err("stade non evolutif".into()),
    };
    let cur_evo = lire_u32(&page, t + 0x48).unwrap_or(0);
    if cur_evo < cible_sec {
        ecrire_u32(&mut page, t + 0x48, cible_sec);
    }
    // Pour le stade bebe (stage 2), s'assure qu'au moins 4 cellules de champ sont presentes
    // afin que l'evolution vers Enfant puisse se declencher immediatement.
    if stage == 2 {
        let cellules: u32 = (0..4).map(|k| page[t + 0x20 + k] as u32).sum();
        if cellules < 4 {
            page[t + 0x21] = page[t + 0x21].max(4);
        }
    }
    // Evite qu'une maladie ou faim n'interrompe la sequence d'evolution.
    appliquer_soins_page(&mut page, lay);
    let mut modif = ModifFlash { pages: Vec::new() };
    modif.ajouter_page_reglages(lay, &active, page)?;
    Ok(modif)
}

fn appliquer_mission_page(page: &mut [u8], lay: &Layout, index: usize, complete: bool) {
    if index >= 22 {
        return;
    }
    let target = MISSION_TARGETS[index];
    if lay.famille == FamilleParadise::Neon {
        let mask = 1u32 << index;
        if complete && (lire_u32(page, NEON_MISSION_FLAGS[0]).unwrap_or(0) & mask) != 0 {
            return;
        }
        let (off, bytes) = MISSION_OFFSETS_NEON[index];
        if bytes > 0 {
            let mut cur = 0u32;
            for i in 0..bytes {
                cur += page[off + i].count_ones();
            }
            let next = if complete {
                cur.max(target)
            } else {
                cur.min(target.saturating_sub(1))
            };
            let mut count = cur;
            for i in 0..(bytes * 8) {
                if count == next {
                    break;
                }
                let bit = if complete { i } else { bytes * 8 - 1 - i };
                let at = off + (bit >> 3);
                let flag = 1u8 << (bit & 7);
                if complete && (page[at] & flag) == 0 {
                    page[at] |= flag;
                    count += 1;
                } else if !complete && (page[at] & flag) != 0 {
                    page[at] &= !flag;
                    count -= 1;
                }
            }
        } else if index == 13 {
            let cur = lire_u32(page, off).unwrap_or(0);
            let next = if complete {
                cur.max(target)
            } else {
                cur.min(target.saturating_sub(1))
            };
            ecrire_u32(page, off, next);
        } else {
            let cur = lire_u16(page, off).unwrap_or(0) as u32;
            let next = if complete {
                cur.max(target)
            } else {
                cur.min(target.saturating_sub(1))
            };
            ecrire_u16(page, off, next as u16);
        }
        for &at in &NEON_MISSION_FLAGS {
            let f = lire_u32(page, at).unwrap_or(0);
            ecrire_u32(page, at, if complete { f | mask } else { f & !mask });
        }
    } else {
        let shift = if lay.famille == FamilleParadise::Gen3 {
            12
        } else {
            0
        };
        let flag = (0xF4 + shift) * 8 + index;
        if bit_page(page, flag) == complete {
            return;
        }
        let off = MISSION_OFFSETS_STD[index] + shift;
        if index >= 16 {
            for i in 0..(target as usize) {
                definir_bit_page(page, off * 8 + i, complete);
            }
        } else if index == 13 {
            let cur = lire_u32(page, off).unwrap_or(0);
            let next = if complete {
                cur.max(target)
            } else {
                cur.min(target.saturating_sub(1))
            };
            ecrire_u32(page, off, next);
        } else {
            let cur = lire_u16(page, off).unwrap_or(0) as u32;
            let next = if complete {
                cur.max(target)
            } else {
                cur.min(target.saturating_sub(1))
            };
            ecrire_u16(page, off, next as u16);
        }
        for i in 0..3 {
            definir_bit_page(page, flag - i * 32, complete);
        }
    }
}

pub fn lire_carnet_labo(
    flash: &[u8],
    edition: Edition,
    entrees: &[catalogue::EntreeCarnet],
) -> Option<Vec<(catalogue::EntreeCarnet, bool)>> {
    let lay = layout_pour(edition)?;
    let active = lire_page_active(flash, lay)?;
    Some(
        entrees
            .iter()
            .copied()
            .map(|e| (e, bit_page(&active.page, e.bit)))
            .collect(),
    )
}

/// Debloque ou verrouille une ou plusieurs vignettes du Carnet Labo / Microscope (Lab Stickers).
pub fn modifier_carnet_labo(
    flash: &[u8],
    edition: Edition,
    changements: &[(usize, usize, bool)],
) -> Result<ModifFlash, String> {
    let lay = layout_pour(edition).ok_or_else(|| "edition non prise en charge".to_string())?;
    if !table_valide(flash, lay) {
        return Err("table flash non reconnue".into());
    }
    let active = lire_page_active(flash, lay)
        .ok_or_else(|| "page de reglages absente ou invalide".to_string())?;
    let mut page = active.page.clone();
    for &(bit, viewed, debloque) in changements {
        definir_bit_page(&mut page, bit, debloque);
        if !debloque {
            definir_bit_page(&mut page, viewed, false);
        }
    }
    let mut modif = ModifFlash { pages: Vec::new() };
    modif.ajouter_page_reglages(lay, &active, page)?;
    Ok(modif)
}

pub fn modifier_missions(
    flash: &[u8],
    edition: Edition,
    changements: &[(usize, bool)],
) -> Result<ModifFlash, String> {
    let lay = layout_pour(edition).ok_or_else(|| "edition non prise en charge".to_string())?;
    if !table_valide(flash, lay) {
        return Err("table flash non reconnue".into());
    }
    let active = lire_page_active(flash, lay)
        .ok_or_else(|| "page de reglages absente ou invalide".to_string())?;
    let mut page = active.page.clone();
    for &(idx, val) in changements {
        appliquer_mission_page(&mut page, lay, idx, val);
    }
    let mut modif = ModifFlash { pages: Vec::new() };
    modif.ajouter_page_reglages(lay, &active, page)?;
    Ok(modif)
}

pub fn modifier_sac_paradise(
    flash: &[u8],
    edition: Edition,
    slot: usize,
    quantite: u8,
) -> Result<ModifFlash, String> {
    if slot >= 640 || quantite > 15 {
        return Err("emplacement ou quantite invalide".into());
    }
    let lay = layout_pour(edition).ok_or_else(|| "edition non prise en charge".to_string())?;
    if !table_valide(flash, lay) {
        return Err("table flash non reconnue".into());
    }
    let active = lire_page_active(flash, lay)
        .ok_or_else(|| "page de reglages absente ou invalide".to_string())?;
    let mut page = active.page.clone();
    let off = lay.bag + 0x500 + (slot >> 1);
    let shift = (slot & 1) * 4;
    page[off] = (page[off] & !(15 << shift)) | ((quantite & 15) << shift);
    let mut modif = ModifFlash { pages: Vec::new() };
    modif.ajouter_page_reglages(lay, &active, page)?;
    Ok(modif)
}

pub fn ajouter_objet_sac_paradise(
    flash: &[u8],
    edition: Edition,
    id: u16,
    quantite: u8,
) -> Result<ModifFlash, String> {
    if !(5000..=8999).contains(&id) || !(1..=15).contains(&quantite) {
        return Err("identifiant ou quantite d'objet invalide".into());
    }
    let lay = layout_pour(edition).ok_or_else(|| "edition non prise en charge".to_string())?;
    if !table_valide(flash, lay) {
        return Err("table flash non reconnue".into());
    }
    let active = lire_page_active(flash, lay)
        .ok_or_else(|| "page de reglages absente ou invalide".to_string())?;
    let mut page = active.page.clone();
    let neon = lay.famille == FamilleParadise::Neon;
    let counts = lay.bag + 0x500;
    let mut libre = None;
    for slot in 0..640 {
        let cur_id = lire_u16(&page, lay.bag + slot * 2).unwrap_or(0);
        let off = counts + (slot >> 1);
        let shift = (slot & 1) * 4;
        let held = (page[off] >> shift) & 15;
        let reserved = if neon { (page[off + 320] >> shift) & 15 } else { 0 };
        if cur_id == id && (held > 0 || reserved > 0 || !neon) {
            let nouvelle = (held + quantite).min(15u8.saturating_sub(reserved));
            page[off] = (page[off] & !(15 << shift)) | (nouvelle << shift);
            let mut modif = ModifFlash { pages: Vec::new() };
            modif.ajouter_page_reglages(lay, &active, page)?;
            return Ok(modif);
        }
        if libre.is_none() && (if neon { held == 0 && reserved == 0 } else { cur_id == 0 }) {
            libre = Some(slot);
        }
        if !neon && cur_id == 0 {
            break;
        }
    }
    let slot = libre.ok_or_else(|| "sac plein".to_string())?;
    ecrire_u16(&mut page, lay.bag + slot * 2, id);
    let off = counts + (slot >> 1);
    let shift = (slot & 1) * 4;
    page[off] = (page[off] & !(15 << shift)) | (quantite << shift);
    let mut modif = ModifFlash { pages: Vec::new() };
    modif.ajouter_page_reglages(lay, &active, page)?;
    Ok(modif)
}

/// Installe un fichier autonome Lab Item (ARC2, 16 Ko) dans un slot libre (0..40)
/// ou remplace un slot portant deja le meme identifiant.
pub fn installer_objet_arc2(
    flash: &[u8],
    edition: Edition,
    objet: &ObjetArc2,
    slot_cible: Option<usize>,
) -> Result<ModifFlash, String> {
    let lay = layout_pour(edition).ok_or_else(|| "edition non prise en charge".to_string())?;
    if !table_valide(flash, lay) {
        return Err("table flash non reconnue".into());
    }
    let active = lire_page_active(flash, lay)
        .ok_or_else(|| "page de reglages absente ou invalide".to_string())?;
    let mut page = active.page.clone();

    let cible = if let Some(s) = slot_cible {
        if s >= ARC2_SLOTS {
            return Err("slot ARC2 invalide".into());
        }
        Some(s)
    } else {
        let chk_nouveau = objet.octets.get(4..8);
        let mut premier_libre = None;
        let mut meme_archive = None;
        for slot in 0..ARC2_SLOTS {
            let occ = (page[lay.arc2_bitmap + (slot >> 3)] & (1 << (slot & 7))) != 0;
            let addr = lay.arc2_start + slot * TAILLE_RECORD;
            if occ {
                if chk_nouveau.is_some() && flash.get(addr + 4..addr + 8) == chk_nouveau {
                    meme_archive = Some(slot);
                    break;
                }
            } else if premier_libre.is_none() {
                premier_libre = Some(slot);
            }
        }
        meme_archive.or(premier_libre)
    };
    let slot = cible.ok_or_else(|| "les 40 emplacements ARC2 sont pleins".to_string())?;
    let addr = lay.arc2_start + slot * TAILLE_RECORD;
    page[lay.arc2_bitmap + (slot >> 3)] |= 1 << (slot & 7);

    let mut modif = ModifFlash { pages: Vec::new() };
    modif.ajouter_record(addr, &objet.octets);
    modif.ajouter_page_reglages(lay, &active, page)?;
    Ok(modif)
}

pub fn retirer_objet_arc2(
    flash: &[u8],
    edition: Edition,
    slot: usize,
) -> Result<ModifFlash, String> {
    if slot >= ARC2_SLOTS {
        return Err("slot ARC2 invalide".into());
    }
    let lay = layout_pour(edition).ok_or_else(|| "edition non prise en charge".to_string())?;
    if !table_valide(flash, lay) {
        return Err("table flash non reconnue".into());
    }
    let active = lire_page_active(flash, lay)
        .ok_or_else(|| "page de reglages absente ou invalide".to_string())?;
    let mut page = active.page.clone();
    page[lay.arc2_bitmap + (slot >> 3)] &= !(1 << (slot & 7));
    let mut modif = ModifFlash { pages: Vec::new() };
    modif.effacer_record(lay.arc2_start + slot * TAILLE_RECORD);
    modif.ajouter_page_reglages(lay, &active, page)?;
    Ok(modif)
}

pub fn horloge_courante_paradise(
    flash: &[u8],
    edition: Edition,
    rtc_secondes: u32,
) -> Option<HorlogeJeu> {
    let lay = layout_pour(edition)?;
    let active = lire_page_active(flash, lay)?;
    lire_horloge_courante_page(&active.page, false, rtc_secondes)
}

pub fn decaler_horloge_paradise(
    flash: &[u8],
    edition: Edition,
    delta_secondes: i64,
) -> Result<ModifFlash, String> {
    let lay = layout_pour(edition).ok_or_else(|| "edition non prise en charge".to_string())?;
    if !table_valide(flash, lay) {
        return Err("table flash non reconnue".into());
    }
    let active = lire_page_active(flash, lay)
        .ok_or_else(|| "page de reglages absente ou invalide".to_string())?;
    let mut page = active.page.clone();
    decaler_horloge_page(&mut page, false, delta_secondes)?;
    let mut modif = ModifFlash { pages: Vec::new() };
    modif.ajouter_page_reglages(lay, &active, page)?;
    Ok(modif)
}

pub fn synchroniser_horloge_paradise(
    flash: &[u8],
    edition: Edition,
    cible: HorlogeJeu,
    rtc_secondes: u32,
) -> Result<ModifFlash, String> {
    let lay = layout_pour(edition).ok_or_else(|| "edition non prise en charge".to_string())?;
    if !table_valide(flash, lay) {
        return Err("table flash non reconnue".into());
    }
    let active = lire_page_active(flash, lay)
        .ok_or_else(|| "page de reglages absente ou invalide".to_string())?;
    let mut page = active.page.clone();
    synchroniser_horloge_page(&mut page, false, cible, rtc_secondes)?;
    let mut modif = ModifFlash { pages: Vec::new() };
    modif.ajouter_page_reglages(lay, &active, page)?;
    Ok(modif)
}

// ---------------------------------------------------------------------------
// Resurrection, gestion des champs, etoiles et visites locales (.ghost)
// ---------------------------------------------------------------------------

fn precedent_slot(bits: u16, slot: usize, count: usize) -> usize {
    for step in 1..count {
        let cand = (slot + count - step) % count;
        if bits & (1 << cand) != 0 {
            return cand;
        }
    }
    0
}

fn ecrire_roster(page: &mut [u8], lay: &Layout, champ: usize, slot: usize, occupe: bool) {
    let at = lay.roster + champ * lay.roster_stride;
    if lay.roster_packed {
        let mut v = lire_u16(page, at).unwrap_or(0);
        let mark = 1u16 << (slot + 6);
        if occupe {
            v |= mark;
            v = (v & !0x3F) | ((((slot + 1) % 4) as u16 & 7) | ((slot as u16) << 3));
        } else {
            v &= !mark;
            if ((v >> 3) & 7) as usize == slot {
                let last = precedent_slot(v >> 6, slot, 4) as u16;
                v = (v & !0x38) | (last << 3);
                v = (v & !7) | (slot as u16);
            }
        }
        ecrire_u16(page, at, v);
    } else {
        if occupe {
            page[at + 1] |= 1 << slot;
            page[at] = ((slot as u8) << 4) | (((slot + 1) % 8) as u8);
        } else {
            page[at + 1] &= !(1 << slot);
            if (page[at] >> 4) as usize == slot {
                let last = precedent_slot(page[at + 1] as u16, slot, 8) as u8;
                page[at] = (last << 4) | (slot as u8);
            }
        }
        page[at + 2] &= !(1 << slot);
    }
}

pub fn ressusciter(
    flash: &[u8],
    edition: Edition,
    etoile_slot: Option<usize>,
) -> Result<ModifFlash, String> {
    let lay = layout_pour(edition).ok_or_else(|| "edition non prise en charge".to_string())?;
    if !table_valide(flash, lay) {
        return Err("table flash non reconnue".into());
    }
    let active = lire_page_active(flash, lay)
        .ok_or_else(|| "page de reglages absente ou invalide".to_string())?;
    let mut page = active.page.clone();
    let mut modif = ModifFlash { pages: Vec::new() };

    let slot_choisi = if let Some(s) = etoile_slot {
        Some(s)
    } else {
        let id = lire_u16(&page, lay.tama + 4).unwrap_or(0);
        let stage = (page[lay.tama + 0x18] >> 2) & 7;
        let actif_ok = id > 0
            && id < 0xFFFF
            && (2..=5).contains(&stage)
            && flash
                .get(lay.active..lay.active + TAILLE_RECORD)
                .and_then(|r| fantome_valide(r, true))
                .is_some();
        if actif_ok {
            None
        } else {
            let etat = inspecter(flash, edition).ok_or_else(|| "etat illisible".to_string())?;
            etat.etoiles.last().map(|e| e.slot)
        }
    };

    if let Some(slot) = slot_choisi {
        let idx = lay.count - 7 + slot;
        let addr = adresse_slot_table(flash, lay, idx)
            .ok_or_else(|| "emplacement d'etoile introuvable".to_string())?;
        let rec = flash
            .get(addr..addr + TAILLE_RECORD)
            .ok_or_else(|| "enregistrement souvenir hors limites".to_string())?;
        let info = fantome_valide(rec, true)
            .ok_or_else(|| "enregistrement souvenir invalide".to_string())?;

        modif.ajouter_record(lay.active, rec);
        if let Some(miroir) = adresse_miroir_actif(flash, lay) {
            modif.ajouter_record(miroir, rec);
        }
        let t = lay.tama;
        ecrire_u16(&mut page, t + 4, info.id);
        ecrire_u16(&mut page, t + 6, info.id);
        page[t + 0x18] = (page[t + 0x18] & !0x1C) | (((info.stage as u8) & 7) << 2);
    }

    appliquer_soins_page(&mut page, lay);
    modif.ajouter_page_reglages(lay, &active, page)?;
    Ok(modif)
}

pub fn supprimer_etoile(flash: &[u8], edition: Edition, slot: usize) -> Result<ModifFlash, String> {
    if slot >= 5 {
        return Err("slot etoile invalide".into());
    }
    let lay = layout_pour(edition).ok_or_else(|| "edition non prise en charge".to_string())?;
    if !table_valide(flash, lay) {
        return Err("table flash non reconnue".into());
    }
    let active = lire_page_active(flash, lay)
        .ok_or_else(|| "page de reglages absente ou invalide".to_string())?;
    let mut page = active.page.clone();
    let base = lay.stars;
    let cursor = base - 4;
    let mut words = [0u32; 5];
    for s in 0..5 {
        words[s] = lire_u32(&page, base + s * 4).unwrap_or(0);
    }
    if words[slot] & 1 == 0 {
        return Err("etoile deja vide".into());
    }
    let mut latest = ((page[cursor] >> 3) & 7) as usize;
    let id_actif = lire_u16(&page, lay.tama + 4).unwrap_or(0);
    let stage_actif = (page[lay.tama + 0x18] >> 2) & 7;
    let vivant = id_actif > 0 && id_actif < 0xFFFF && (2..=5).contains(&stage_actif);
    if !vivant && latest == slot {
        return Err("impossible de supprimer l'etoile du deces en cours".into());
    }
    words[slot] = 0;

    let occupied: Vec<usize> = (0..5).filter(|&s| words[s] & 1 != 0).collect();
    if latest >= 5 || words[latest] & 1 == 0 {
        latest = occupied.last().copied().unwrap_or(0);
    }
    let last_idx = occupied.iter().position(|&s| s == latest).unwrap_or(0);
    let next = if occupied.len() < 5 {
        occupied.len()
    } else {
        0
    };
    page[cursor] = (page[cursor] & !0x3F) | ((last_idx as u8) << 3) | (next as u8);

    let mut modif = ModifFlash { pages: Vec::new() };
    for s in 0..5 {
        let addr_dst = adresse_slot_table(flash, lay, lay.count - 7 + s)
            .ok_or_else(|| "adresse etoile invalide".to_string())?;
        if let Some(&src_slot) = occupied.get(s) {
            ecrire_u32(&mut page, base + s * 4, words[src_slot]);
            if src_slot != s {
                let addr_src = adresse_slot_table(flash, lay, lay.count - 7 + src_slot)
                    .ok_or_else(|| "adresse etoile source invalide".to_string())?;
                modif.ajouter_record(addr_dst, &flash[addr_src..addr_src + TAILLE_RECORD]);
            }
        } else {
            ecrire_u32(&mut page, base + s * 4, 0);
            modif.effacer_record(addr_dst);
        }
    }
    modif.ajouter_page_reglages(lay, &active, page)?;
    Ok(modif)
}

pub fn echanger_avec_resident(
    flash: &[u8],
    edition: Edition,
    champ: usize,
    slot: usize,
) -> Result<ModifFlash, String> {
    let lay = layout_pour(edition).ok_or_else(|| "edition non prise en charge".to_string())?;
    if !table_valide(flash, lay) {
        return Err("table flash non reconnue".into());
    }
    let active = lire_page_active(flash, lay)
        .ok_or_else(|| "page de reglages absente ou invalide".to_string())?;
    let mut page = active.page.clone();
    let t = lay.tama;
    let actif_stage = (page[t + 0x18] >> 2) & 7;
    if actif_stage != 5 {
        return Err("le Tama actif doit etre adulte pour echanger avec un champ".into());
    }
    let rec_actif = flash
        .get(lay.active..lay.active + TAILLE_RECORD)
        .ok_or_else(|| "enregistrement actif manquant".to_string())?;
    let _info_actif = fantome_valide(rec_actif, false)
        .ok_or_else(|| "enregistrement du Tama actif invalide ou non adulte".to_string())?;

    let etat = inspecter(flash, edition).ok_or_else(|| "etat illisible".to_string())?;
    let res = etat
        .residents
        .iter()
        .find(|r| r.champ == champ && r.slot == slot)
        .ok_or_else(|| "resident introuvable dans ce champ".to_string())?;
    let rec_res = flash
        .get(res.adresse..res.adresse + TAILLE_RECORD)
        .ok_or_else(|| "enregistrement du resident manquant".to_string())?;
    let info_res = fantome_valide(rec_res, false)
        .ok_or_else(|| "enregistrement du resident invalide".to_string())?;

    let mut modif = ModifFlash { pages: Vec::new() };
    modif.ajouter_record(lay.active, rec_res);
    modif.ajouter_record(res.adresse, rec_actif);
    if let Some(miroir) = adresse_miroir_actif(flash, lay) {
        modif.ajouter_record(miroir, rec_res);
    }

    ecrire_u16(&mut page, t + 4, info_res.id);
    ecrire_u16(&mut page, t + 6, info_res.id);
    page[t + 0x18] = (page[t + 0x18] & !0x1C) | (((info_res.stage as u8) & 7) << 2);
    appliquer_soins_page(&mut page, lay);
    modif.ajouter_page_reglages(lay, &active, page)?;
    Ok(modif)
}

pub fn deplacer_resident(
    flash: &[u8],
    edition: Edition,
    de_champ: usize,
    de_slot: usize,
    vers_champ: usize,
) -> Result<ModifFlash, String> {
    if de_champ >= 3 || vers_champ >= 3 || de_champ == vers_champ {
        return Err("champ cible invalide".into());
    }
    let lay = layout_pour(edition).ok_or_else(|| "edition non prise en charge".to_string())?;
    if !table_valide(flash, lay) {
        return Err("table flash non reconnue".into());
    }
    let active = lire_page_active(flash, lay)
        .ok_or_else(|| "page de reglages absente ou invalide".to_string())?;
    let mut page = active.page.clone();
    let slots_par_champ = if lay.roster_packed { 4 } else { 8 };
    let idx_src = lay.first_index + de_champ * slots_par_champ + de_slot;
    let addr_src = adresse_slot_table(flash, lay, idx_src)
        .ok_or_else(|| "slot source introuvable".to_string())?;
    let rec = flash
        .get(addr_src..addr_src + TAILLE_RECORD)
        .ok_or_else(|| "enregistrement source manquant".to_string())?;
    let _info = fantome_valide(rec, false)
        .ok_or_else(|| "enregistrement resident invalide".to_string())?;

    // Trouve le premier slot libre dans le champ destination.
    let ra_dst = lay.roster + vers_champ * lay.roster_stride;
    let mask_dst = if lay.roster_packed {
        (lire_u16(&page, ra_dst).unwrap_or(0) >> 6) & 0x0F
    } else {
        page[ra_dst + 1] as u16
    };
    let slot_dst = (0..slots_par_champ)
        .find(|&s| (mask_dst & (1 << s)) == 0)
        .ok_or_else(|| "aucune place libre dans ce champ".to_string())?;
    let idx_dst = lay.first_index + vers_champ * slots_par_champ + slot_dst;
    let addr_dst = adresse_slot_table(flash, lay, idx_dst)
        .ok_or_else(|| "slot destination introuvable".to_string())?;

    ecrire_roster(&mut page, lay, de_champ, de_slot, false);
    ecrire_roster(&mut page, lay, vers_champ, slot_dst, true);
    let mut modif = ModifFlash { pages: Vec::new() };
    modif.ajouter_record(addr_dst, rec);
    modif.effacer_record(addr_src);
    modif.ajouter_page_reglages(lay, &active, page)?;
    Ok(modif)
}

pub fn retirer_resident(
    flash: &[u8],
    edition: Edition,
    champ: usize,
    slot: usize,
) -> Result<ModifFlash, String> {
    if champ >= 3 {
        return Err("champ invalide".into());
    }
    let lay = layout_pour(edition).ok_or_else(|| "edition non prise en charge".to_string())?;
    if !table_valide(flash, lay) {
        return Err("table flash non reconnue".into());
    }
    let active = lire_page_active(flash, lay)
        .ok_or_else(|| "page de reglages absente ou invalide".to_string())?;
    let mut page = active.page.clone();
    let slots_par_champ = if lay.roster_packed { 4 } else { 8 };
    let idx = lay.first_index + champ * slots_par_champ + slot;
    let addr = adresse_slot_table(flash, lay, idx)
        .ok_or_else(|| "slot introuvable".to_string())?;
    ecrire_roster(&mut page, lay, champ, slot, false);
    let mut modif = ModifFlash { pages: Vec::new() };
    modif.effacer_record(addr);
    modif.ajouter_page_reglages(lay, &active, page)?;
    Ok(modif)
}

/// Exporte le personnage actif (16 Ko) pour partage / visite locale (.ghost).
pub fn exporter_fantome_actif(flash: &[u8], edition: Edition) -> Option<Vec<u8>> {
    let lay = layout_pour(edition)?;
    if !table_valide(flash, lay) {
        return None;
    }
    let rec = flash.get(lay.active..lay.active + TAILLE_RECORD)?;
    fantome_valide(rec, false)?;
    Some(rec.to_vec())
}

/// Importe un personnage adulte (.ghost de 16 Ko) comme visiteur/resident dans
/// le premier emplacement libre du champ choisi.
pub fn importer_fantome_dans_champ(
    flash: &[u8],
    edition: Edition,
    champ: usize,
    ghost: &[u8],
) -> Result<ModifFlash, String> {
    if champ >= 3 {
        return Err("champ invalide".into());
    }
    if ghost.len() != TAILLE_RECORD {
        return Err("fichier visiteur invalide (16 Ko attendus)".into());
    }
    let _info = fantome_valide(ghost, false)
        .ok_or_else(|| "fichier visiteur invalide ou non adulte".to_string())?;
    let lay = layout_pour(edition).ok_or_else(|| "edition non prise en charge".to_string())?;
    if !table_valide(flash, lay) {
        return Err("table flash non reconnue".into());
    }
    let active = lire_page_active(flash, lay)
        .ok_or_else(|| "page de reglages absente ou invalide".to_string())?;
    let mut page = active.page.clone();
    let slots_par_champ = if lay.roster_packed { 4 } else { 8 };
    let ra = lay.roster + champ * lay.roster_stride;
    let mask = if lay.roster_packed {
        (lire_u16(&page, ra).unwrap_or(0) >> 6) & 0x0F
    } else {
        page[ra + 1] as u16
    };
    let slot = (0..slots_par_champ)
        .find(|&s| (mask & (1 << s)) == 0)
        .ok_or_else(|| "aucune place libre dans ce champ".to_string())?;
    let idx = lay.first_index + champ * slots_par_champ + slot;
    let addr = adresse_slot_table(flash, lay, idx)
        .ok_or_else(|| "slot introuvable".to_string())?;

    ecrire_roster(&mut page, lay, champ, slot, true);
    let mut modif = ModifFlash { pages: Vec::new() };
    modif.ajouter_record(addr, ghost);
    modif.ajouter_page_reglages(lay, &active, page)?;
    Ok(modif)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fabriquer_fantome(id: u16, stage: u16, marqueur: u8) -> Vec<u8> {
        let mut rec = vec![0xFFu8; TAILLE_RECORD];
        let longueur = TAILLE_SPRITES + 64;
        for b in &mut rec[0..longueur] {
            *b = 0;
        }
        ecrire_u32(&mut rec, 8, 1);
        ecrire_u16(&mut rec, 0x0E, id);
        ecrire_u16(&mut rec, 0xFC, stage);
        ecrire_u16(&mut rec, 0x10A, id);
        ecrire_u32(&mut rec, 0x10C, longueur as u32);
        ecrire_u32(&mut rec, 0x110 + 8, TAILLE_SPRITES as u32);
        ecrire_u32(&mut rec, 0x114 + 8, 64);
        rec[TAILLE_SPRITES..longueur].fill(marqueur);
        let sum = somme_mots(&rec, 8, longueur);
        ecrire_u32(&mut rec, 0, sum);
        ecrire_u32(&mut rec, 4, sum.wrapping_neg());
        rec
    }

    fn fabriquer_flash(edition: Edition) -> Vec<u8> {
        let lay = layout_pour(edition).unwrap();
        let mut flash = vec![0xFFu8; 0x1000000];
        for i in 0..lay.count {
            let addr = if i == 0 {
                lay.active
            } else if i == lay.count - 1 {
                if lay.famille == FamilleParadise::Neon {
                    0xEE6000
                } else {
                    0xE66000
                }
            } else if i >= lay.first_index {
                lay.first + (i - lay.first_index) * TAILLE_RECORD
            } else {
                0xD8F000
            };
            let len = if i == lay.count - 1 {
                0x1B000u32
            } else {
                TAILLE_RECORD as u32
            };
            ecrire_u32(&mut flash, lay.table + i * 4, 0x6000_0000 + addr as u32);
            ecrire_u32(&mut flash, lay.table + (lay.count + i) * 4, len);
        }
        let mut page = vec![0u8; PAGE_FLASH];
        ecrire_u32(&mut page, 0x0C, 365);
        ecrire_u32(&mut page, 0x10, 36000);
        ecrire_calendrier_page(
            &mut page,
            HorlogeJeu {
                annee: 2026,
                mois: 12,
                jour: 15,
                heure: 22,
                minute: 30,
                seconde: 0,
            },
        );
        ecrire_u32(&mut page, lay.points, 1200);
        page[lay.level] = 0x33;
        ecrire_u16(&mut page, lay.tama + 4, 4001);
        ecrire_u16(&mut page, lay.tama + 6, 4001);
        page[lay.tama + 0x18] = 5 << 2;
        page[lay.tama + 0x1C] = 2;
        page[lay.tama + 0x1D] = 5;
        page[lay.tama + 0x10] = 2;
        page[lay.tama + 0x4C] = 175; // Timer meteo proche du seuil maladie
        page[lay.poop] = 3;
        if lay.roster_packed {
            ecrire_u16(&mut page, lay.roster, 1 << 6);
        } else {
            page[lay.roster + 1] = 1;
        }
        ecrire_u32(&mut page, lay.stars, 0x2003);
        if lay.famille == FamilleParadise::Neon {
            ecrire_u32(&mut page, NEON_GENERATION, 10);
            sceller_page(&mut page);
            flash[NEON_SETTINGS[0]..NEON_SETTINGS[0] + PAGE_FLASH].copy_from_slice(&page);
        } else {
            sceller_page(&mut page);
            flash[SET_A..SET_A + PAGE_FLASH].copy_from_slice(&page);
            flash[SET_B..SET_B + PAGE_FLASH].copy_from_slice(&page);
        }
        let rec_actif = fabriquer_fantome(4001, 5, 0xAA);
        flash[lay.active..lay.active + TAILLE_RECORD].copy_from_slice(&rec_actif);
        let rec_res = fabriquer_fantome(4002, 5, 0xBB);
        flash[lay.first..lay.first + TAILLE_RECORD].copy_from_slice(&rec_res);
        let star_addr = adresse_slot_table(&flash, lay, lay.count - 7).unwrap();
        let rec_star = fabriquer_fantome(3139, 4, 0xCC);
        flash[star_addr..star_addr + TAILLE_RECORD].copy_from_slice(&rec_star);
        flash
    }

    fn appliquer_brut(flash: &mut [u8], modif: &ModifFlash) {
        for (addr, data) in &modif.pages {
            flash[*addr..*addr + data.len()].copy_from_slice(data);
        }
    }

    #[test]
    fn regression_soins_apres_changement_de_tama() {
        let flash = fabriquer_flash(Edition::Neon);
        let page = lire_page_active(&flash, &LAYOUT_NEON).unwrap().page;
        let mut ram = vec![0u8; 0x20000];
        let t = LAYOUT_NEON.tama;
        let (a, b) = (0x290, 0x4000);
        ram[a..a + PAGE_FLASH].copy_from_slice(&page);
        let mut cache = None;
        assert!(maintenir_en_vie_sram(&flash, &mut ram, Edition::Neon, &mut cache));
        ram[b..b + PAGE_FLASH].copy_from_slice(&page);
        ram[a + t + 4..a + t + 6].copy_from_slice(&12345u16.to_le_bytes());
        ram[a + t + 0x1c] = 1;
        ram[b + t + 0x1c] = 1;
        assert!(maintenir_en_vie_sram(&flash, &mut ram, Edition::Neon, &mut cache));
        assert_eq!((cache, ram[a + t + 0x1c], ram[b + t + 0x1c]), (Some(b), 1, 6));
    }

    #[test]
    fn toutes_les_familles_supportent_tous_les_outils() {
        for edition in [
            Edition::Land,
            Edition::JadeForest,
            Edition::Tropics,
            Edition::Neon,
        ] {
            let mut flash = fabriquer_flash(edition);
            let etat = inspecter(&flash, edition).expect("inspection doit reussir");
            assert_eq!(etat.points, 1200);
            assert_eq!(etat.id, 4001);
            assert_eq!(etat.horloge.unwrap().heure, 22);

            // 1. Points + soins (verifie la remise a zero du timer +0x4C)
            let p = modifier_points(&flash, edition, 54321).unwrap();
            appliquer_brut(&mut flash, &p);
            let p = soigner_et_combler(&flash, edition).unwrap();
            appliquer_brut(&mut flash, &p);
            let lay = layout_pour(edition).unwrap();
            let p_act = lire_page_active(&flash, lay).unwrap().page;
            assert_eq!(p_act[lay.tama + 0x4C], 0);
            assert_eq!(p_act[lay.tama + 0x10], 0);

            // 2. Editions (niveau, age, carburant, erreurs)
            let p = appliquer_editions_paradise(
                &flash,
                edition,
                &EditsParadise {
                    niveau: Some(8),
                    age: Some(12),
                    carburant: Some(60),
                    erreurs_soin: Some(0),
                    couleur_corps: Some(7),
                },
            )
            .unwrap();
            appliquer_brut(&mut flash, &p);
            let e2 = inspecter(&flash, edition).unwrap();
            assert_eq!(e2.niveau, 8);
            assert_eq!(e2.age, 12);
            assert_eq!(e2.carburant, 60);
            assert_eq!(e2.couleur_corps, 7);

            // 3. Missions
            let p = modifier_missions(&flash, edition, &[(0, true), (13, true)]).unwrap();
            appliquer_brut(&mut flash, &p);
            let e3 = inspecter(&flash, edition).unwrap();
            assert!(e3.missions[0].complete);
            assert!(e3.missions[13].complete);

            // 4. Sac d'objets
            let p = ajouter_objet_sac_paradise(&flash, edition, 7002, 5).unwrap();
            appliquer_brut(&mut flash, &p);
            let e4 = inspecter(&flash, edition).unwrap();
            assert_eq!(e4.sac.len(), 1);
            assert_eq!(e4.sac[0].id, 7002);
            assert_eq!(e4.sac[0].quantite, 5);

            // 5. Decalage horloge (+3h : 22:30 -> 01:30 le 16/12/2026) + sync PC
            let p = decaler_horloge_paradise(&flash, edition, 3 * 3600).unwrap();
            appliquer_brut(&mut flash, &p);
            let h = inspecter(&flash, edition).unwrap().horloge.unwrap();
            assert_eq!((h.jour, h.heure, h.minute), (16, 1, 30));

            let cible_pc = HorlogeJeu {
                annee: 2027,
                mois: 1,
                jour: 1,
                heure: 19,
                minute: 25,
                seconde: 42,
            };
            let rtc = 1_345_395u32;
            let p = synchroniser_horloge_paradise(&flash, edition, cible_pc, rtc).unwrap();
            appliquer_brut(&mut flash, &p);
            let h_live = horloge_courante_paradise(&flash, edition, rtc).unwrap();
            assert_eq!(h_live, cible_pc);

            // 6. Deplacement resident champ 0 -> champ 1, puis Swap, puis export/import .ghost
            let p = deplacer_resident(&flash, edition, 0, 0, 1).unwrap();
            appliquer_brut(&mut flash, &p);
            let e5 = inspecter(&flash, edition).unwrap();
            assert_eq!(e5.residents[0].champ, 1);
            let p = echanger_avec_resident(&flash, edition, 1, 0).unwrap();
            appliquer_brut(&mut flash, &p);
            assert_eq!(inspecter(&flash, edition).unwrap().id, 4002);

            let ghost = exporter_fantome_actif(&flash, edition).unwrap();
            let p = importer_fantome_dans_champ(&flash, edition, 2, &ghost).unwrap();
            appliquer_brut(&mut flash, &p);
            assert_eq!(inspecter(&flash, edition).unwrap().residents.len(), 2);

            // 7. Suppression etoile + resurrection + evolution naturelle
            let p = ressusciter(&flash, edition, Some(0)).unwrap();
            appliquer_brut(&mut flash, &p);
            assert_eq!(inspecter(&flash, edition).unwrap().id, 3139);
            assert!(echanger_avec_resident(&flash, edition, 1, 0).is_err());
            let p = declencher_evolution_paradise(&flash, edition, Some(1440)).unwrap();
            appliquer_brut(&mut flash, &p);
            let p_evo = lire_page_active(&flash, lay).unwrap().page;
            assert_eq!(lire_u32(&p_evo, lay.tama + 0x48), Some(1440 * 60));
            let p = supprimer_etoile(&flash, edition, 0).unwrap();
            appliquer_brut(&mut flash, &p);
            assert!(inspecter(&flash, edition).unwrap().etoiles.is_empty());

            // 8. Resume rapide depuis pages eparses (tamasave / tamastate)
            let res_direct = resumer_flash(&flash, edition, false).unwrap();
            let mut epars = BTreeMap::new();
            for addr in if lay.famille == FamilleParadise::Neon {
                NEON_SETTINGS.as_slice()
            } else {
                &[SET_A, SET_B][..]
            } {
                epars.insert(*addr / PAGE_FLASH, flash[*addr..*addr + PAGE_FLASH].to_vec());
            }
            let res_epars = resumer_pages(&epars, &[], edition, false).unwrap();
            assert_eq!(res_direct, res_epars);
            assert_eq!(res_epars.id, 3139);
            assert_eq!(res_epars.niveau, 8);

            // 9. Modification directe espece + yeux (genes) + couleur
            let faux_yeux_g = vec![0xA7u8; 40];
            let faux_yeux_p = vec![0xA7u8; 28];
            let p = modifier_espece_et_genes(
                &flash,
                edition,
                Some((4100, 5)),
                Some(Some((4017, &faux_yeux_g, &faux_yeux_p))),
                Some(11),
            )
            .unwrap();
            appliquer_brut(&mut flash, &p);
            let e_gene = inspecter(&flash, edition).unwrap();
            assert_eq!(e_gene.id, 4100);
            assert_eq!(e_gene.stage, 5);
            assert_eq!(e_gene.couleur_corps, 11);
            assert!(e_gene.fantome_actif_valide);
            assert_eq!(lire_u16(&flash, lay.active + 0x0C), Some(4017));
        }
    }

    #[test]
    fn mylab_lit_et_modifie_points_niveau_tresors_sac_et_horloge() {
        let mut flash = vec![0xFFu8; 0x1000000];
        let mut page = vec![0u8; PAGE_FLASH];
        ecrire_u32(&mut page, MYLAB_GENERATION, 102);
        ecrire_u32(&mut page, 0x14, 400);
        ecrire_u32(&mut page, 0x18, 36000);
        ecrire_calendrier_page(
            &mut page,
            HorlogeJeu {
                annee: 2026,
                mois: 12,
                jour: 15,
                heure: 10,
                minute: 0,
                seconde: 0,
            },
        );
        ecrire_u32(&mut page, MYLAB_POINTS, 450);
        page[MYLAB_LEVEL] = 3;
        sceller_page(&mut page);
        flash[MYLAB_SETTINGS[2]..MYLAB_SETTINGS[2] + PAGE_FLASH].copy_from_slice(&page);

        let p = modifier_points_mylab(&flash, 88888).unwrap();
        appliquer_brut(&mut flash, &p);
        let p = modifier_niveau_mylab(&flash, 5).unwrap();
        appliquer_brut(&mut flash, &p);
        let p = modifier_tresor_mylab(&flash, None, true).unwrap();
        appliquer_brut(&mut flash, &p);
        let p = debloquer_tama_file_mylab(&flash).unwrap();
        appliquer_brut(&mut flash, &p);
        let p = ajouter_objet_mylab(&flash, 123, 4).unwrap();
        appliquer_brut(&mut flash, &p);
        let p = decaler_horloge_mylab(&flash, 2 * 3600).unwrap();
        appliquer_brut(&mut flash, &p);

        let apres = inspecter_mylab(&flash).unwrap();
        assert_eq!(apres.points, 88888);
        assert_eq!(apres.niveau, 5);
        assert_eq!(apres.tresors, (1u32 << 30) - 1);
        assert_eq!(apres.tama_file_debloques, MYLAB_ROSTER_COUNT);
        assert_eq!(apres.sac.len(), 1);
        assert_eq!(apres.sac[0].id, 123);
        assert_eq!(apres.sac[0].quantite, 4);
        assert_eq!(apres.horloge.unwrap().heure, 12);

        let cible_pc = HorlogeJeu {
            annee: 2027,
            mois: 1,
            jour: 1,
            heure: 19,
            minute: 30,
            seconde: 15,
        };
        let rtc = 2_797_203u32;
        let p = synchroniser_horloge_mylab(&flash, cible_pc, rtc).unwrap();
        appliquer_brut(&mut flash, &p);
        assert_eq!(horloge_courante_mylab(&flash, rtc), Some(cible_pc));
    }

    #[test]
    fn nounou_sommeil_et_maintien_auto_sram() {
        let mut flash = fabriquer_flash(Edition::Neon);
        let rtc = 1_000u32;
        // Initialise l'horloge a 22h30 pour tester l'ajustement automatique a 10h pour la nounou.
        let h_nuit = HorlogeJeu {
            annee: 2027,
            mois: 1,
            jour: 1,
            heure: 22,
            minute: 30,
            seconde: 0,
        };
        let p = synchroniser_horloge_paradise(&flash, Edition::Neon, h_nuit, rtc).unwrap();
        appliquer_brut(&mut flash, &p);

        // Appeler la nounou ajuste l'heure a 10h00 et positionne bit 0 sans toucher aux bits maladie.
        let (modif, ajustee) = definir_nounou(&flash, Edition::Neon, true, rtc).unwrap();
        assert!(ajustee);
        appliquer_brut(&mut flash, &modif);
        let etat = inspecter(&flash, Edition::Neon).unwrap();
        assert!(etat.nounou);
        assert_eq!(etat.malade, 2); // fabriquer_flash initialise le Tama malade (0x02)
        assert_eq!(horloge_courante_paradise(&flash, Edition::Neon, rtc).unwrap().heure, 10);

        // Maintien auto en SRAM : copie la page active dans une SRAM synthetique a 0x290,
        // degrade faim/bonheur/maladie/caca et verifie la remise a neuf en preservant la nounou.
        let active = lire_page_active(&flash, &LAYOUT_NEON).unwrap();
        let mut sram = vec![0u8; 0x20000];
        let base = 0x290usize;
        sram[base..base + PAGE_FLASH].copy_from_slice(&active.page);
        let t = LAYOUT_NEON.tama;
        sram[base + t + 0x1C] = 1; // faim basse
        sram[base + t + 0x1D] = 3; // bonheur bas
        sram[base + t + 0x10] |= 0x02; // malade + nounou
        sram[base + LAYOUT_NEON.poop] = 2;

        let mut cache = None;
        assert!(maintenir_en_vie_sram(&flash, &mut sram, Edition::Neon, &mut cache));
        assert_eq!(cache, Some(base));
        assert_eq!(sram[base + t + 0x1C], 6);
        assert_eq!(sram[base + t + 0x1D], 20);
        assert_eq!(sram[base + t + 0x10], 0x01); // maladie effacee, nounou preservee
        assert_eq!(sram[base + LAYOUT_NEON.poop], 0);

        // Endormir met l'heure a 22h05 et retire la nounou.
        let m_sleep = definir_sommeil(&flash, Edition::Neon, true, rtc).unwrap();
        appliquer_brut(&mut flash, &m_sleep);
        let etat_nuit = inspecter(&flash, Edition::Neon).unwrap();
        assert!(!etat_nuit.nounou);
        assert_eq!(horloge_courante_paradise(&flash, Edition::Neon, rtc).unwrap().heure, 22);

        // Reveiller remet l'heure a 10h00.
        let m_wake = definir_sommeil(&flash, Edition::Neon, false, rtc).unwrap();
        appliquer_brut(&mut flash, &m_wake);
        assert_eq!(horloge_courante_paradise(&flash, Edition::Neon, rtc).unwrap().heure, 10);
    }
}
