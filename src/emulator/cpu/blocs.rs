//! Traduction par blocs : des suites d'instructions lues une fois, puis
//! rejouees par la boucle rapide sans repasser par la lecture.
//!
//! Un bloc commence a une adresse et suit le code en ligne droite jusqu'a un
//! branchement inconditionnel, une instruction IT, une adresse guettee, la fin
//! d'une memoire de code ou `LONGUEUR_MAX` instructions. Il est rejoue avec
//! exactement les sorties de `Cpu::executer_d_affilee` : un branchement pris
//! le quitte, comme un acces a un peripherique, un entretien des peripheriques
//! ou une interruption devenue prenable. Ses instructions passent pour
//! l'instant par `executer_mots`, le meme corps que `step` : le bloc retire la
//! lecture et les controles d'avant chaque instruction, pas encore le decodage.
//!
//! Les blocs valent tant que la cle du cache d'instructions (version de la
//! PRAM, revision de la flash, base XIP) et les adresses guettees n'ont pas
//! change : ils sont alors tous oublies d'un coup.

use crate::emulator::mmu::MemoryBus;
use crate::emulator::peripherals::Peripherals;

/// Plus longue suite traduite d'un coup.
const LONGUEUR_MAX: usize = 32;

/// Places de l'index, de l'adresse de depart vers le bloc.
const TAILLE_INDEX: usize = 1 << 12;

/// Au dela de ce nombre d'instructions traduites, on repart de zero plutot que
/// de laisser grossir la table : les blocs ecrases dans l'index y restent.
const INSTRUCTIONS_MAX: usize = 1 << 16;

/// Une instruction d'un bloc, telle que `executer_mots` l'attend.
#[derive(Clone, Copy)]
pub(super) struct Traduite {
    pub pc: u32,
    pub w1: u16,
    pub w2: u16,
    pub longue: bool,
}

impl Traduite {
    /// Adresse de l'instruction qui suit, si rien ne branche.
    #[inline(always)]
    pub fn suivante(&self) -> u32 {
        self.pc.wrapping_add(if self.longue { 4 } else { 2 })
    }
}

/// Une entree de l'index : `pc` impair marque une place vide. `debut == fin`
/// note une adresse ou aucun bloc n'est possible (instruction IT en tete, code
/// hors des memoires de code), pour ne pas retenter a chaque passage.
#[derive(Clone, Copy)]
struct Entree {
    pc: u32,
    debut: u32,
    fin: u32,
}

const ENTREE_VIDE: Entree = Entree { pc: u32::MAX, debut: 0, fin: 0 };

pub(super) struct Blocs {
    index: Box<[Entree]>,
    /// Les instructions de tous les blocs, bout a bout.
    pub instructions: Vec<Traduite>,
    /// Adresses guettees au moment de la traduction : un bloc s'arrete avant
    /// elles, il faut donc tout oublier si elles changent.
    guettes: [u32; 4],
}

impl Blocs {
    pub fn new() -> Self {
        Self {
            index: vec![ENTREE_VIDE; TAILLE_INDEX].into_boxed_slice(),
            instructions: Vec::new(),
            guettes: [u32::MAX; 4],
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
    /// le traduisant s'il n'existe pas encore. Un intervalle vide veut dire
    /// qu'il faut passer par le chemin d'une instruction a la fois.
    #[inline(always)]
    pub fn trouver(&mut self, pc: u32, bus: &MemoryBus, periph: &Peripherals) -> (usize, usize) {
        let i = (pc >> 1) as usize & (TAILLE_INDEX - 1);
        let entree = self.index[i];
        if entree.pc == pc {
            return (entree.debut as usize, entree.fin as usize);
        }
        self.traduire(i, pc, bus, periph)
    }

    #[inline(never)]
    fn traduire(&mut self, i: usize, pc: u32, bus: &MemoryBus, periph: &Peripherals) -> (usize, usize) {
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
            let t = Traduite { pc: p, w1, w2, longue };
            self.instructions.push(t);
            p = t.suivante();
            if termine_le_bloc(w1, w2, longue) {
                break;
            }
        }
        let fin = self.instructions.len();
        self.index[i] = Entree { pc, debut: debut as u32, fin: fin as u32 };
        (debut, fin)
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
