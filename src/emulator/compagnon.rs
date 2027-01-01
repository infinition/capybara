//! Lecture et edition securisee de la sauvegarde Paradise en flash.
//!
//! Prend en charge les quatre familles Paradise (Gen 1 : Land/Water/Sky/Earth,
//! Jade Forest, Gen 3 : Tropical/Glacier, et Neon Planets) avec verification
//! systematique des tables flash, des sommes CRC-16/ARC des pages de reglages
//! et des sommes de controle des enregistrements 16 Ko de personnages.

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

pub const PLAFOND_POINTS: u32 = 99_999;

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
    illness_timers: usize,
    roster: usize,
    roster_stride: usize,
    roster_packed: bool,
    stars: usize,
    table: usize,
    count: usize,
    active: usize,
    first: usize,
    first_index: usize,
    noms_champs: [&'static str; 3],
}

const LAYOUT_GEN1: Layout = Layout {
    famille: FamilleParadise::Gen1,
    points: 0xB4,
    level: 0x7C,
    tama: 0x104,
    poop: 0x140,
    dirt: 0x142,
    illness_timers: 0x17C,
    roster: 0x1BC,
    roster_stride: 8,
    roster_packed: true,
    stars: 0x1DC,
    table: 0x94214,
    count: 24,
    active: 0xDEE000,
    first: 0xDF2000,
    first_index: 1,
    noms_champs: ["Land", "Water", "Sky"],
};

const LAYOUT_JADE: Layout = Layout {
    famille: FamilleParadise::Jade,
    points: 0xB4,
    level: 0x7C,
    tama: 0x108,
    poop: 0x144,
    dirt: 0x146,
    illness_timers: 0x180,
    roster: 0x1C0,
    roster_stride: 8,
    roster_packed: true,
    stars: 0x1E0,
    table: 0x9954C,
    count: 24,
    active: 0xDEE000,
    first: 0xDF2000,
    first_index: 1,
    noms_champs: ["Land", "Water", "Forest"],
};

const LAYOUT_GEN3: Layout = Layout {
    famille: FamilleParadise::Gen3,
    points: 0xC0,
    level: 0x88,
    tama: 0x114,
    poop: 0x150,
    dirt: 0x152,
    illness_timers: 0x194,
    roster: 0x1F8,
    roster_stride: 4,
    roster_packed: false,
    stars: 0x20C,
    table: 0xACBB8,
    count: 32,
    active: 0xDCE000,
    first: 0xDD2000,
    first_index: 1,
    noms_champs: ["Tropical", "Glacier", "Forest"],
};

const LAYOUT_NEON: Layout = Layout {
    famille: FamilleParadise::Neon,
    points: 0xC0,
    level: 0x88,
    tama: 0x114,
    poop: 0x151,
    dirt: 0x153,
    illness_timers: 0x19C,
    roster: 0x20C,
    roster_stride: 4,
    roster_packed: false,
    stars: 0x220,
    table: 0xAE954,
    count: 33,
    active: 0xE4E000,
    first: 0xE52000,
    first_index: 2,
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
        s = s.wrapping_add(u32::from_le_bytes([buf[o], buf[o + 1], buf[o + 2], buf[o + 3]]));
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
    if longueur < TAILLE_SPRITES || longueur > TAILLE_RECORD || longueur > record.len() || longueur % 4 != 0 {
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

fn appliquer_soins_page(page: &mut [u8], lay: &Layout) {
    let t = lay.tama;
    page[t + 0x1C] = 6;
    page[t + 0x1D] = 20;
    page[t + 0x10] = 0;
    page[t + 0x14] &= !0x10;
    page[lay.dirt] = 0;
    page[lay.poop] = 0;
    page[lay.illness_timers..lay.illness_timers + 8].fill(0);
    page[t - 9] &= !0x0C;
    page[t - 4] &= !0x0C;
}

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
pub struct EtatParadise {
    pub famille: FamilleParadise,
    pub points: u32,
    pub niveau: u8,
    pub id: u16,
    pub stage: u8,
    pub age: u16,
    pub faim: u8,
    pub bonheur: u8,
    pub malade: u8,
    pub caca: u8,
    pub salete: u8,
    pub vivant: bool,
    pub fantome_actif_valide: bool,
    pub etoiles: Vec<EtoileSouvenir>,
    pub residents: Vec<ResidentChamp>,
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

/// Ecrit les pages modifiees dans la flash de la machine et les marque salies.
pub fn appliquer_modif_flash(machine: &mut Machine, modif: &ModifFlash) {
    for (addr, data) in &modif.pages {
        let fin = (addr + data.len()).min(machine.bus.flash.data.len());
        if *addr < fin {
            machine.bus.flash.data[*addr..fin].copy_from_slice(&data[..(fin - *addr)]);
            machine.bus.flash.pages_salies.insert(*addr / PAGE_FLASH);
        }
    }
    machine.cpu.oublier_le_cache();
}

#[derive(Debug, Clone)]
pub struct EtatMyLab {
    pub points: u32,
    pub niveau: u8,
}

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

/// Inspecte la sauvegarde My Lab (anneau APPDATA 0xDFB000..0xE00000, CRC-16/ARC).
pub fn inspecter_mylab(flash: &[u8]) -> Option<EtatMyLab> {
    let active = lire_page_mylab(flash)?;
    let points = lire_u32(&active.page, MYLAB_POINTS)?;
    let niveau = active.page[MYLAB_LEVEL];
    Some(EtatMyLab { points, niveau })
}

/// Modifie le solde Gotchi Points dans la sauvegarde My Lab (anneau 5 pages).
pub fn modifier_points_mylab(flash: &[u8], points: u32) -> Result<ModifFlash, String> {
    if points > PLAFOND_POINTS {
        return Err("solde hors limites".into());
    }
    let active = lire_page_mylab(flash)
        .ok_or_else(|| "page de reglages My Lab absente ou invalide".to_string())?;
    let next_gen = active
        .neon_gen
        .checked_add(1)
        .ok_or_else(|| "generation My Lab saturee".to_string())?;
    let mut page = active.page.clone();
    ecrire_u32(&mut page, MYLAB_GENERATION, next_gen);
    ecrire_u32(&mut page, MYLAB_POINTS, points);
    sceller_page(&mut page);
    let next_addr = MYLAB_SETTINGS[(active.neon_index + 1) % MYLAB_SETTINGS.len()];
    Ok(ModifFlash {
        pages: vec![(next_addr, page)],
    })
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
    let malade = p[t + 0x10];
    let stage = (p[t + 0x18] >> 2) & 7;
    let faim = p[t + 0x1C];
    let bonheur = p[t + 0x1D];
    let caca = p[lay.poop];
    let salete = p[lay.dirt];
    let vivant = id > 0 && id < 0xFFFF && (2..=5).contains(&stage);
    let fantome_actif_valide = flash
        .get(lay.active..lay.active + TAILLE_RECORD)
        .and_then(|r| fantome_valide(r, true))
        .is_some();

    // Etoiles souvenirs (anciens Tamas decedes, slots 0..5).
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

    Some(EtatParadise {
        famille: lay.famille,
        points,
        niveau,
        id,
        stage,
        age,
        faim,
        bonheur,
        malade,
        caca,
        salete,
        vivant,
        fantome_actif_valide,
        etoiles,
        residents,
    })
}

/// Modifie le solde Gotchi Points dans la sauvegarde flash (toutes editions Paradise).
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

/// Soigne la maladie, nettoie et remplit faim (6/6) et bonheur (20/20).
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

/// Ressuscite directement le Tama dans la partie en cours :
/// - si `etoile_slot` est fourni, restaure le personnage 16 Ko de cette etoile
///   souvenir dans l'emplacement actif ;
/// - sinon, reactive le Tama actif courant (ou a defaut la derniere etoile
///   souvenir valide) et remet toutes les jauges au maximum.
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
            // Prend l'etoile souvenir la plus recente.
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

/// Echange bidirectionnel (Swap) entre le Tama actif (doit etre adulte, stade 5)
/// et un Tama resident deja place dans un champ.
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
    // Echange des deux enregistrements 16 Ko (actif <-> champ) + miroir actif.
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
        // Un sprite dans part 1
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
        // Remplit la table flash des enregistrements 16 Ko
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
        // Page de reglages initiale
        let mut page = vec![0u8; PAGE_FLASH];
        ecrire_u32(&mut page, lay.points, 1200);
        page[lay.level] = 0x33;
        ecrire_u16(&mut page, lay.tama + 4, 4001);
        ecrire_u16(&mut page, lay.tama + 6, 4001);
        page[lay.tama + 0x18] = 5 << 2; // Adulte
        page[lay.tama + 0x1C] = 2;
        page[lay.tama + 0x1D] = 5;
        page[lay.tama + 0x10] = 1; // Malade
        page[lay.poop] = 3;
        // Resident en champ 0, slot 0
        if lay.roster_packed {
            ecrire_u16(&mut page, lay.roster, 1 << 6);
        } else {
            page[lay.roster + 1] = 1;
        }
        // Etoile souvenir en slot 0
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
        // Place les enregistrements 16 Ko (actif, resident 0/0, etoile 0)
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
    fn toutes_les_familles_supportent_points_soins_revive_et_swap() {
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
            assert_eq!(etat.stage, 5);
            assert_eq!(etat.etoiles.len(), 1);
            assert_eq!(etat.etoiles[0].id, 3139);
            assert_eq!(etat.residents.len(), 1);
            assert_eq!(etat.residents[0].id, 4002);

            // 1. Points
            let m = modifier_points(&flash, edition, 54321).unwrap();
            appliquer_brut(&mut flash, &m);
            assert_eq!(inspecter(&flash, edition).unwrap().points, 54321);

            // 2. Soins complets
            let m = soigner_et_combler(&flash, edition).unwrap();
            appliquer_brut(&mut flash, &m);
            let apres_soins = inspecter(&flash, edition).unwrap();
            assert_eq!(apres_soins.faim, 6);
            assert_eq!(apres_soins.bonheur, 20);
            assert_eq!(apres_soins.malade, 0);
            assert_eq!(apres_soins.caca, 0);

            // 3. Swap bidirectionnel actif (4001) <-> resident (4002)
            let m = echanger_avec_resident(&flash, edition, 0, 0).unwrap();
            appliquer_brut(&mut flash, &m);
            let apres_swap = inspecter(&flash, edition).unwrap();
            assert_eq!(apres_swap.id, 4002);
            assert_eq!(apres_swap.residents[0].id, 4001);
            assert_eq!(apres_swap.points, 54321);

            // 4. Resurrection depuis l'etoile souvenir 0 (3139, stade 4)
            let m = ressusciter(&flash, edition, Some(0)).unwrap();
            appliquer_brut(&mut flash, &m);
            let apres_revive = inspecter(&flash, edition).unwrap();
            assert_eq!(apres_revive.id, 3139);
            assert_eq!(apres_revive.stage, 4);
            assert_eq!(apres_revive.faim, 6);
            assert_eq!(apres_revive.bonheur, 20);
            assert_eq!(apres_revive.points, 54321);

            // 5. Un Tama non-adulte (stade 4) ne peut pas swapper dans un champ adulte
            assert!(echanger_avec_resident(&flash, edition, 0, 0).is_err());
        }
    }

    #[test]
    fn mylab_lit_et_modifie_les_gotchi_points() {
        let mut flash = vec![0xFFu8; 0x1000000];
        let mut page = vec![0u8; PAGE_FLASH];
        ecrire_u32(&mut page, MYLAB_GENERATION, 102);
        ecrire_u32(&mut page, MYLAB_POINTS, 450);
        page[MYLAB_LEVEL] = 3;
        sceller_page(&mut page);
        flash[MYLAB_SETTINGS[2]..MYLAB_SETTINGS[2] + PAGE_FLASH].copy_from_slice(&page);

        let etat = inspecter_mylab(&flash).expect("inspection My Lab doit reussir");
        assert_eq!(etat.points, 450);
        assert_eq!(etat.niveau, 3);

        let modif = modifier_points_mylab(&flash, 88888).unwrap();
        assert_eq!(modif.pages.len(), 1);
        assert_eq!(modif.pages[0].0, MYLAB_SETTINGS[3]);
        appliquer_brut(&mut flash, &modif);

        let apres = inspecter_mylab(&flash).unwrap();
        assert_eq!(apres.points, 88888);
        assert_eq!(apres.niveau, 3);
    }
}
