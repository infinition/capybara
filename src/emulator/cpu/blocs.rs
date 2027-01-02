//! Traduction par blocs : des suites d'instructions lues une fois, puis
//! rejouees par la boucle rapide sans repasser par la lecture.
//!
//! Un bloc commence a une adresse et suit le code en ligne droite jusqu'a un
//! branchement inconditionnel, une instruction IT, une adresse guettee, la fin
//! d'une memoire de code ou `LONGUEUR_MAX` instructions. Il est rejoue avec
//! exactement les sorties de `Cpu::executer_d_affilee` : un branchement pris
//! le quitte, comme un acces a un peripherique, un entretien des peripheriques
//! ou une interruption devenue prenable. Le bloc retire la lecture et les
//! controles d'avant chaque instruction ; les formes courantes y sont de plus
//! decodees une fois pour toutes (voir `ops`), les autres passent par
//! `executer_mots`, le meme corps que `step`.
//!
//! Les blocs valent tant que la cle du cache d'instructions (version de la
//! PRAM, revision de la flash, base XIP) et les adresses guettees n'ont pas
//! change : ils sont alors tous oublies d'un coup.

use super::noyaux::{self, Noyau};
use super::ops::{decoder, Op};
use crate::emulator::mmu::MemoryBus;
use crate::emulator::peripherals::Peripherals;

/// Plus longue suite traduite d'un coup.
const LONGUEUR_MAX: usize = 32;

/// Places de l'index, de l'adresse de depart vers le bloc.
const TAILLE_INDEX: usize = 1 << 12;

/// Au dela de ce nombre d'instructions traduites, on repart de zero plutot que
/// de laisser grossir la table : les blocs ecrases dans l'index y restent.
const INSTRUCTIONS_MAX: usize = 1 << 16;

/// Une instruction d'un bloc : son adresse, celle qui suit en ligne droite,
/// et sa forme pre-decodee.
#[derive(Clone, Copy)]
pub(super) struct Traduite {
    pub pc: u32,
    pub suivante: u32,
    pub op: Op,
}

/// Une entree de l'index : `pc` impair marque une place vide. `debut == fin`
/// note une adresse ou aucun bloc n'est possible (instruction IT en tete, code
/// hors des memoires de code), pour ne pas retenter a chaque passage.
/// Les deux bits hauts de `fin` notent la tete d'une boucle reconnue, par le
/// code de son noyau (voir `noyaux`), pour garder l'entree sur 12 octets ; son
/// bloc reste traduit, pour les tours que le noyau laisse a la boucle rapide.
#[derive(Clone, Copy)]
struct Entree {
    pc: u32,
    debut: u32,
    fin: u32,
}

const ENTREE_VIDE: Entree = Entree { pc: u32::MAX, debut: 0, fin: 0 };

/// Place du noyau dans `Entree::fin`, au-dessus de `INSTRUCTIONS_MAX`.
const DECALAGE_NOYAU: u32 = 30;
const _: () = assert!(INSTRUCTIONS_MAX < 1 << DECALAGE_NOYAU);

pub(super) struct Blocs {
    index: Box<[Entree]>,
    /// Les instructions de tous les blocs, bout a bout.
    pub instructions: Vec<Traduite>,
    /// Adresses guettees au moment de la traduction : un bloc s'arrete avant
    /// elles, il faut donc tout oublier si elles changent.
    guettes: [u32; 4],
    /// Faux pour ne reconnaitre aucun noyau, pour comparer
    /// (`CAPYBARA_SANS_NOYAUX`).
    noyaux: bool,
}

impl Blocs {
    pub fn new() -> Self {
        Self {
            index: vec![ENTREE_VIDE; TAILLE_INDEX].into_boxed_slice(),
            instructions: Vec::new(),
            guettes: [u32::MAX; 4],
            noyaux: std::env::var_os("CAPYBARA_SANS_NOYAUX").is_none(),
        }
    }

    /// Oublie tous les blocs.
    pub fn vider(&mut self) {
        self.index.fill(ENTREE_VIDE);
        self.instructions.clear();
    }

    /// Oublie tout si les adresses guettees ont change depuis la traduction.
    #[inline(always)]
    pub fn suivre_les_guettes(&mut self, guettes: &[u32; 4]) {
        if *guettes != self.guettes {
            self.vider();
            self.guettes = *guettes;
        }
    }

    /// Rend les bornes, dans `instructions`, du bloc qui commence en `pc`, en
    /// le traduisant s'il n'existe pas encore, et le noyau de boucle qui
    /// commence la s'il y en a un. Un intervalle vide veut dire qu'il faut
    /// passer par le chemin d'une instruction a la fois.
    #[inline(always)]
    pub fn trouver(&mut self, pc: u32, bus: &MemoryBus, periph: &Peripherals) -> (usize, usize, Option<Noyau>) {
        let i = (pc >> 1) as usize & (TAILLE_INDEX - 1);
        let entree = self.index[i];
        if entree.pc == pc {
            let fin = entree.fin & ((1 << DECALAGE_NOYAU) - 1);
            return (entree.debut as usize, fin as usize, Noyau::depuis_code(entree.fin >> DECALAGE_NOYAU));
        }
        self.traduire(i, pc, bus, periph)
    }

    #[inline(never)]
    fn traduire(&mut self, i: usize, pc: u32, bus: &MemoryBus, periph: &Peripherals) -> (usize, usize, Option<Noyau>) {
        // Une adresse guettee dans la boucle doit rester visible de la boucle
        // rapide : le noyau n'est alors pas pris.
        let noyau = noyaux::reconnaitre(pc, bus, periph)
            .filter(|n| self.noyaux && !self.guettes.iter().any(|g| g.wrapping_sub(pc) < n.octets()));
        if self.instructions.len() + LONGUEUR_MAX > INSTRUCTIONS_MAX {
            self.vider();
        }
        let debut = self.instructions.len();
        let mut p = pc;
        while self.instructions.len() - debut < LONGUEUR_MAX {
            // La boucle rapide rend la main avant ces adresses : le bloc
            // s'arrete juste avant, pour les laisser a `run_frame`.
            if p != pc && (p >= 0xFFFF_FFF0 || p == 0 || self.guettes.contains(&p)) {
                break;
            }
            let Some((w1, w2)) = bus.fetch_pair(p, periph) else {
                break;
            };
            // Une instruction IT rend les suivantes conditionnelles : elle et
            // son bloc restent au chemin d'une instruction a la fois.
            if w1 & 0xFF00 == 0xBF00 && w1 & 0x000F != 0 {
                break;
            }
            let longue = super::Cpu::est_longue(w1);
            let suivante = p.wrapping_add(if longue { 4 } else { 2 });
            self.instructions.push(Traduite { pc: p, suivante, op: decoder(p, w1, w2, longue) });
            p = suivante;
            if termine_le_bloc(w1, w2, longue) {
                break;
            }
        }
        let fin = self.instructions.len();
        let code = noyau.map_or(0, Noyau::code) << DECALAGE_NOYAU;
        self.index[i] = Entree { pc, debut: debut as u32, fin: fin as u32 | code };
        (debut, fin, noyau)
    }
}

/// Vrai pour un branchement toujours pris : ce qui suit n'est pas atteint en
/// ligne droite, inutile de le traduire. Un branchement conditionnel, lui,
/// reste dans le bloc : pris, il le quitte au moment de l'execution.
fn termine_le_bloc(w1: u16, w2: u16, longue: bool) -> bool {
    if !longue {
        return w1 & 0xF800 == 0xE000 // B
            || w1 & 0xFF00 == 0x4700 // BX, BLX
            || w1 & 0xFF00 == 0xBD00 // POP avec PC
            || w1 & 0xFC87 == 0x4487; // ADD ou MOV vers PC
    }
    // B.W, BL et BLX immediats.
    (w1 & 0xF800 == 0xF000 && matches!(w2 & 0xD000, 0x9000 | 0xD000 | 0xC000))
        // LDM et POP.W avec PC.
        || (w1 & 0xFFD0 == 0xE890 && w2 & 0x8000 != 0)
        // TBB et TBH.
        || (w1 & 0xFFF0 == 0xE8D0 && w2 & 0xFFE0 == 0xF000)
}
