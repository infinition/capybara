//! Noyaux de boucles : trois boucles chaudes du firmware, reconnues a leurs
//! instructions exactes, dont la boucle rapide execute des tours entiers d'un
//! coup au lieu de les interpreter une instruction a la fois.
//!
//! Releve sur Jade Forest avec guest_profile, attentes du TE deja sautees, les
//! fonctions de ces boucles font une large part des instructions executees :
//! dans une scene chargee, le decodeur RLE des images 26 %, memcpy et memset
//! 15 % ; en jeu, 14 % et 8 %. Les tours des boucles elles-memes, seuls pris
//! ici, en font environ 10 % et 4 % : le reste est l'entree et la sortie de
//! nombreux petits appels.
//!
//! - `Remplir` : la boucle de remplissage de `__aeabi_memset`, 32 octets par
//!   tour, `ittt cs` puis deux `stmia` et `subscs`. Les blocs s'arretent a
//!   une instruction IT : sans noyau, elle passe une instruction a la fois.
//! - `Copier` : la boucle de `__aeabi_memcpy`, 32 octets par tour, deux paires
//!   `ldmia`/`stmia` puis `subs`.
//! - `Litteral` : la copie des octets litteraux du decodeur RLE, un octet par
//!   tour, lu, compte, masque par la cle (`eors`) et range.
//!
//! Un noyau fait exactement ce que ferait l'interpreteur : memes registres,
//! drapeaux, memoire, cycles, et meme nombre d'instructions comptees. Il ne
//! fait que des tours entiers, et seulement :
//! - tant que le prochain entretien des peripheriques n'est pas atteint : les
//!   cycles sont comptes par instruction, et un entretien peut lever une
//!   interruption au milieu d'un tour, que l'interpreteur doit alors prendre ;
//!   le tour qui franchirait l'entretien lui est laisse ;
//! - quand il n'ecrit qu'en SRAM, sans effet de bord, et ne lit qu'en SRAM,
//!   PRAM ou flash par XIP, par les lectures memes de l'interpreteur.
//!
//! Lectures et ecritures passent par le bus, comme celles de l'interpreteur.
//! Sinon il rend la main sans rien faire, et la boucle passe par le chemin
//! habituel. `CAPYBARA_SANS_NOYAUX` les coupe, pour comparer.
//!
//! Comme les blocs, les noyaux ne sont que dans la version de bureau : le
//! portage embarque a sa propre avance, `Cpu::step_countdown`.

use super::{thumb32::add_with_carry, Cpu};
use crate::emulator::mmu::{map, MemoryBus};
use crate::emulator::peripherals::Peripherals;

/// Le code de chaque noyau, range dans l'index des blocs ; 0 y note
/// l'absence de noyau.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub(super) enum Noyau {
    Remplir = 1,
    Copier = 2,
    Litteral = 3,
}

const TOUS: [Noyau; 3] = [Noyau::Remplir, Noyau::Copier, Noyau::Litteral];

/// `ittt cs ; stmiacs.w r0!, {r2, r3, ip, lr} ; stmiacs.w r0!, {r2, r3, ip,
/// lr} ; subscs.w r1, r1, #32 ; bcs.w` vers l'`ittt`.
const REMPLIR: [u16; 9] = [0xBF22, 0xE8A0, 0x500C, 0xE8A0, 0x500C, 0xF1B1, 0x0120, 0xF4BF, 0xAFF7];

/// `ldmia.w r1!, {r3, r4, ip, lr} ; stmia.w r0!, {r3, r4, ip, lr}` deux fois,
/// puis `subs r2, #32 ; bcs.w` vers le premier `ldmia`.
const COPIER: [u16; 11] = [0xE8B1, 0x5018, 0xE8A0, 0x5018, 0xE8B1, 0x5018, 0xE8A0, 0x5018, 0x3A20, 0xF4BF, 0xAFF5];

/// `ldrb.w r2, [r5], #1 ; subs r1, #1 ; eors r2, r0 ; lsls r3, r1, #24 ;
/// strb.w r2, [r4], #1 ; bne` vers le `ldrb.w`.
const LITTERAL: [u16; 8] = [0xF815, 0x2B01, 0x3901, 0x4042, 0x060B, 0xF804, 0x2B01, 0xD1F7];

impl Noyau {
    /// Code sur deux bits, 0 restant pour l'absence de noyau.
    pub(super) fn code(self) -> u32 {
        self as u32
    }

    #[inline(always)]
    pub(super) fn depuis_code(code: u32) -> Option<Noyau> {
        match code {
            1 => Some(Noyau::Remplir),
            2 => Some(Noyau::Copier),
            3 => Some(Noyau::Litteral),
            _ => None,
        }
    }

    /// Les demi mots de la boucle, depuis sa tete.
    fn motif(self) -> &'static [u16] {
        match self {
            Noyau::Remplir => &REMPLIR,
            Noyau::Copier => &COPIER,
            Noyau::Litteral => &LITTERAL,
        }
    }

    /// Longueur de la boucle en octets.
    pub(super) fn octets(self) -> u32 {
        2 * self.motif().len() as u32
    }
}

/// Le noyau dont les instructions commencent en `pc`, s'il y en a un.
pub(super) fn reconnaitre(pc: u32, bus: &MemoryBus, periph: &Peripherals) -> Option<Noyau> {
    TOUS.into_iter().find(|n| {
        n.motif().iter().enumerate().all(|(i, m)| {
            bus.fetch_pair(pc.wrapping_add(2 * i as u32), periph).is_some_and(|(w, _)| w == *m)
        })
    })
}

/// Vrai si les `n` octets depuis `adresse` sont tous en SRAM, la ou les
/// ecritures n'ont aucun effet de bord qui devrait arreter la boucle rapide.
fn en_sram(bus: &MemoryBus, adresse: u32, n: u32) -> bool {
    adresse >= map::SRAM_BASE
        && adresse.checked_add(n).is_some_and(|fin| fin <= map::SRAM_END)
        && (adresse - map::SRAM_BASE + n) as usize <= bus.sram.data.len()
}

/// Vrai si les `n` octets depuis `adresse` se lisent sans effet de bord et
/// dans une seule memoire : SRAM, PRAM ou flash par XIP.
fn lisible(bus: &MemoryBus, adresse: u32, n: u32) -> bool {
    let Some(fin) = adresse.checked_add(n) else {
        return false;
    };
    en_sram(bus, adresse, n)
        || fin <= map::PRAM_END
        || (adresse >= map::ICACHE_BASE && fin <= map::ICACHE_END)
}

impl Cpu {
    /// Execute des tours entiers du noyau en `pc`, au plus `budget`
    /// instructions. Rend le nombre d'instructions executees, 0 si aucun tour
    /// n'a pu se faire ici.
    #[inline(never)]
    pub(super) fn executer_noyau(&mut self, noyau: Noyau, bus: &mut MemoryBus, periph: &mut Peripherals, budget: u32) -> u32 {
        // Une IRQ du DMA en instance serait inscrite par la premiere
        // instruction : c'est a l'interpreteur de la voir passer.
        if periph.dma.irq_a_lever || self.regs.itstate != 0 {
            return 0;
        }
        let pc = self.regs.pc;
        let marge = Self::GRAIN_PERIPHERIQUES - 1 - self.cycles_en_attente.min(Self::GRAIN_PERIPHERIQUES - 1);
        let (instructions, cycles, derniere) = match noyau {
            Noyau::Remplir => self.remplir(bus, periph, pc, budget, marge),
            Noyau::Copier => self.copier(bus, periph, pc, budget, marge),
            Noyau::Litteral => self.litteral(bus, periph, pc, budget, marge),
        };
        if instructions != 0 {
            #[cfg(test)]
            tests::PRIS.with(|p| p.set(p.get() + 1));
            self.cycles += u64::from(cycles);
            self.cycles_en_attente += cycles;
            bus.current_pc = derniere;
        }
        instructions
    }

    /// Rend (instructions, cycles, adresse de la derniere instruction).
    fn remplir(&mut self, bus: &mut MemoryBus, periph: &mut Peripherals, tete: u32, budget: u32, marge: u32) -> (u32, u32, u32) {
        const INSTRUCTIONS: u32 = 5;
        let (mut n, mut cycles) = (0, 0);
        // `ittt cs` saute les trois suivantes si C est a zero : ce tour la
        // reste a l'interpreteur.
        while self.regs.flag_c() && n + INSTRUCTIONS <= budget {
            let reste = self.regs.get_reg(1);
            // it 1, deux stm 3 + 3, subs 1, bcs.w pris 3 ou non 1.
            let cout = if reste >= 32 { 11 } else { 9 };
            let dst = self.regs.get_reg(0);
            if cycles + cout > marge || !en_sram(bus, dst, 32) {
                break;
            }
            let mots = [self.regs.get_reg(2), self.regs.get_reg(3), self.regs.get_reg(12), self.regs.get_reg(14)];
            for (k, v) in mots.iter().chain(mots.iter()).enumerate() {
                bus.write_u32(dst + 4 * k as u32, *v, periph, &mut self.nvic);
            }
            self.regs.set_reg(0, dst + 32);
            self.soustraire(1, reste, 32);
            self.regs.pc = if self.regs.flag_c() { tete } else { tete + 18 };
            n += INSTRUCTIONS;
            cycles += cout;
        }
        (n, cycles, tete + 14)
    }

    fn copier(&mut self, bus: &mut MemoryBus, periph: &mut Peripherals, tete: u32, budget: u32, marge: u32) -> (u32, u32, u32) {
        const INSTRUCTIONS: u32 = 6;
        let (mut n, mut cycles) = (0, 0);
        while n + INSTRUCTIONS <= budget {
            let reste = self.regs.get_reg(2);
            // Quatre ldm/stm 3 chacun, subs 1, bcs.w pris 3 ou non 1.
            let cout = if reste >= 32 { 16 } else { 14 };
            let (src, dst) = (self.regs.get_reg(1), self.regs.get_reg(0));
            if cycles + cout > marge || !lisible(bus, src, 32) || !en_sram(bus, dst, 32) {
                break;
            }
            // Dans l'ordre des instructions : seize octets lus, puis ecrits,
            // deux fois. Des zones qui se chevauchent donnent donc le meme
            // resultat que l'interpreteur.
            let mut mots = [0u32; 4];
            for moitie in 0..2u32 {
                for (k, m) in mots.iter_mut().enumerate() {
                    *m = bus.read_u32(src + 16 * moitie + 4 * k as u32, periph, &self.nvic);
                }
                for (k, m) in mots.iter().enumerate() {
                    bus.write_u32(dst + 16 * moitie + 4 * k as u32, *m, periph, &mut self.nvic);
                }
            }
            for (r, m) in [3u8, 4, 12, 14].into_iter().zip(mots) {
                self.regs.set_reg(r, m);
            }
            self.regs.set_reg(1, src + 32);
            self.regs.set_reg(0, dst + 32);
            self.soustraire(2, reste, 32);
            self.regs.pc = if self.regs.flag_c() { tete } else { tete + 22 };
            n += INSTRUCTIONS;
            cycles += cout;
            if self.regs.pc != tete {
                break;
            }
        }
        (n, cycles, tete + 18)
    }

    fn litteral(&mut self, bus: &mut MemoryBus, periph: &mut Peripherals, tete: u32, budget: u32, marge: u32) -> (u32, u32, u32) {
        const INSTRUCTIONS: u32 = 6;
        let (mut n, mut cycles) = (0, 0);
        let cle = self.regs.get_reg(0);
        while n + INSTRUCTIONS <= budget {
            let (src, dst) = (self.regs.get_reg(5), self.regs.get_reg(4));
            let compte = self.regs.get_reg(1);
            let suivant = compte.wrapping_sub(1);
            // ldrb.w 2, subs 1, eors 1, lsls 1, strb.w 2, bne pris 2 ou non 1.
            let cout = if suivant << 24 != 0 { 9 } else { 8 };
            if cycles + cout > marge || !lisible(bus, src, 1) || !en_sram(bus, dst, 1) {
                break;
            }
            let octet = bus.read_u8(src, periph, &self.nvic) as u32;
            let r2 = octet ^ cle;
            bus.write_u8(dst, r2 as u8, periph, &mut self.nvic);
            self.regs.set_reg(2, r2);
            self.regs.set_reg(5, src + 1);
            self.regs.set_reg(4, dst + 1);
            // subs pose V, que ni eors ni lsls ne touchent ; lsls pose N, Z et
            // C, sorti du bit 8.
            self.soustraire(1, compte, 1);
            let r3 = suivant << 24;
            self.regs.set_reg(3, r3);
            self.regs.set_nz(r3);
            self.regs.set_flag_c(suivant & 0x100 != 0);
            self.regs.pc = if r3 != 0 { tete } else { tete + 16 };
            n += INSTRUCTIONS;
            cycles += cout;
            if self.regs.pc != tete {
                break;
            }
        }
        (n, cycles, tete + 14)
    }

    /// `subs rd, a, #b`, drapeaux compris.
    fn soustraire(&mut self, rd: u8, a: u32, b: u32) {
        let (res, c, v) = add_with_carry(a, !b, true);
        self.regs.set_reg(rd, res);
        self.regs.set_nz(res);
        self.regs.set_flag_c(c);
        self.regs.set_flag_v(v);
    }
}

#[cfg(test)]
mod tests {
    //! Chaque noyau contre l'interpreteur, une instruction a la fois, depuis
    //! des etats tires au hasard : memes registres, drapeaux, cycles, nombre
    //! d'instructions et memoire.

    use super::*;
    use crate::emulator::StepResult;
    use std::cell::Cell;

    thread_local! {
        /// Appels de noyau qui ont fait au moins un tour, sur le fil du test
        /// qui les compte : un test voisin ne peut pas les faire monter.
        pub(super) static PRIS: Cell<u64> = const { Cell::new(0) };
    }

    fn pris() -> u64 {
        PRIS.with(Cell::get)
    }

    /// xorshift, reproductible.
    struct Alea(u64);
    impl Alea {
        fn suivant(&mut self) -> u32 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0 >> 16) as u32
        }
    }

    const CODE: u32 = 0x2000;
    const SRAM: u32 = 0x1800_4000;
    /// Donnees en flash, lues par la fenetre XIP (base 0).
    const XIP: u32 = map::ICACHE_BASE + 0x1000;

    struct Banc {
        cpu: Cpu,
        bus: MemoryBus,
        periph: Peripherals,
    }

    /// Le motif en PRAM a `CODE`, la memoire remplie au hasard, et les
    /// registres poses par `poser`.
    fn banc(motif: &[u16], graine: u64, poser: &dyn Fn(&mut Cpu, &mut Alea)) -> Banc {
        let mut alea = Alea(graine);
        let mut bus = MemoryBus::default();
        for o in &mut bus.sram.data[0x3000..0xC000] {
            *o = alea.suivant() as u8;
        }
        for o in &mut bus.pram.data[0x4000..0x8000] {
            *o = alea.suivant() as u8;
        }
        for o in &mut bus.flash.data[0x1000..0x4000] {
            *o = alea.suivant() as u8;
        }
        for (i, m) in motif.iter().enumerate() {
            let a = CODE as usize + 2 * i;
            bus.pram.data[a..a + 2].copy_from_slice(&m.to_le_bytes());
        }
        let mut periph = Peripherals::default();
        periph.xip.base = 0;
        let mut cpu = Cpu::new();
        for i in 0..13 {
            cpu.regs.r[i] = alea.suivant();
        }
        cpu.regs.set_reg(14, alea.suivant());
        cpu.regs.xpsr = (alea.suivant() & 0xF000_0000) | 0x0100_0000;
        cpu.regs.pc = CODE;
        cpu.cycles_en_attente = alea.suivant() % Cpu::GRAIN_PERIPHERIQUES;
        poser(&mut cpu, &mut alea);
        Banc { cpu, bus, periph }
    }

    fn etat(b: &Banc) -> (Vec<u32>, u32, u8, u64, u32) {
        let regs = (0..16).map(|i| b.cpu.regs.get_reg(i)).collect();
        (regs, b.cpu.regs.xpsr, b.cpu.regs.itstate, b.cpu.cycles, b.cpu.cycles_en_attente)
    }

    /// Une source au hasard : en SRAM, parfois chevauchant `dst`, en PRAM ou
    /// en flash par XIP.
    fn source(a: &mut Alea, dst: u32) -> u32 {
        match a.suivant() % 4 {
            0 => dst.wrapping_add(a.suivant() % 64).wrapping_sub(32),
            1 => 0x4000 + (a.suivant() % 0x2000),
            2 => XIP + (a.suivant() % 0x2000),
            _ => SRAM + 0x3000 + (a.suivant() % 0x2000),
        }
    }

    /// Fait tourner la boucle jusqu'a sa sortie, en `CODE + octets`, par la
    /// boucle rapide (noyaux compris) et par `step`, et compare. La boucle
    /// rapide recoit un budget d'instructions tire au hasard, parfois plus
    /// court qu'un tour. Rend vrai si le noyau a pu faire au moins un tour
    /// depuis l'etat de depart.
    fn comparer(noyau: Noyau, graine: u64, poser: &dyn Fn(&mut Cpu, &mut Alea)) -> bool {
        let sortie = CODE + noyau.octets();
        let mut rapide = banc(noyau.motif(), graine, poser);
        let mut lent = banc(noyau.motif(), graine, poser);
        let mut essai = banc(noyau.motif(), graine, poser);
        assert_eq!(reconnaitre(CODE, &essai.bus, &essai.periph), Some(noyau));
        let utile = essai.cpu.executer_noyau(noyau, &mut essai.bus, &mut essai.periph, 1000) != 0;

        let mut alea = Alea(graine.wrapping_mul(0x9E37_79B9) | 1);
        let guettes = [sortie, u32::MAX, u32::MAX, u32::MAX];
        let pris_avant = pris();
        let mut faites_rapide = 0u64;
        for _ in 0..100_000 {
            if rapide.cpu.regs.pc == sortie {
                break;
            }
            let budget = if alea.suivant() % 2 == 0 { 1 + alea.suivant() % 40 } else { 1000 };
            let (n, fin) = rapide.cpu.executer_d_affilee(&mut rapide.bus, &mut rapide.periph, budget, &guettes);
            assert!(fin.is_none(), "{noyau:?} graine {graine}: arret a {:?}", fin.map(|f| f.1));
            assert!(n <= budget, "{noyau:?} graine {graine}: {n} instructions pour un budget de {budget}");
            if n == 0 {
                // Ce que ferait run_frame : une instruction par step.
                assert!(matches!(rapide.cpu.step(&mut rapide.bus, &mut rapide.periph), StepResult::Ok(_)));
                faites_rapide += 1;
            }
            faites_rapide += u64::from(n);
        }
        let mut faites_lent = 0u64;
        while lent.cpu.regs.pc != sortie && faites_lent < 1_000_000 {
            assert!(matches!(lent.cpu.step(&mut lent.bus, &mut lent.periph), StepResult::Ok(_)));
            faites_lent += 1;
        }
        assert_eq!(rapide.cpu.regs.pc, sortie, "{noyau:?} graine {graine}: pas sorti");
        assert_eq!(etat(&rapide), etat(&lent), "{noyau:?} graine {graine}");
        assert_eq!(faites_rapide, faites_lent, "{noyau:?} graine {graine}: instructions");
        assert!(rapide.bus.sram.data == lent.bus.sram.data, "{noyau:?} graine {graine}: SRAM");
        // La boucle rapide doit elle-meme passer par le noyau, pas seulement
        // l'appel direct de `essai`.
        utile && pris() > pris_avant + 1
    }

    #[test]
    fn les_noyaux_font_comme_l_interpreteur() {
        let mut utiles = [0; 3];
        for graine in 1..=200u64 {
            // memset : r1 = octets restants moins 32, C pose par le subs qui
            // precede ; r0 parfois non aligne.
            utiles[0] += comparer(Noyau::Remplir, graine, &|cpu, a| {
                cpu.regs.set_reg(0, SRAM + (a.suivant() % 0x2000));
                cpu.regs.set_reg(1, a.suivant() % 2000);
                cpu.regs.set_flag_c(a.suivant() % 8 != 0);
            }) as u32;
            utiles[1] += comparer(Noyau::Copier, graine, &|cpu, a| {
                let dst = SRAM + (a.suivant() % 0x2000);
                let src = source(a, dst);
                cpu.regs.set_reg(0, dst);
                cpu.regs.set_reg(1, src);
                cpu.regs.set_reg(2, a.suivant() % 2000);
            }) as u32;
            // Litteraux : un compte de 1 a 127, ou sur 32 bits avec un octet
            // bas quelconque, la cle sur 32 bits.
            utiles[2] += comparer(Noyau::Litteral, graine, &|cpu, a| {
                let compte = if a.suivant() % 4 == 0 { a.suivant() | 1 } else { 1 + a.suivant() % 127 };
                let dst = SRAM + (a.suivant() % 0x2000);
                let src = source(a, dst);
                cpu.regs.set_reg(1, compte);
                cpu.regs.set_reg(4, dst);
                cpu.regs.set_reg(5, src);
            }) as u32;
        }
        // Sans cela le test passerait aussi avec des noyaux jamais pris.
        assert!(utiles.iter().all(|u| *u >= 100), "tours faits par les noyaux : {utiles:?}");
    }

    #[test]
    fn le_code_du_noyau_fait_l_aller_retour() {
        for n in TOUS {
            assert_eq!(Noyau::depuis_code(n.code()), Some(n));
            assert!((1..4).contains(&n.code()));
        }
        assert_eq!(Noyau::depuis_code(0), None);
    }

    #[test]
    fn le_noyau_ne_depasse_pas_le_budget() {
        let b = || {
            banc(&COPIER, 3, &|cpu, _| {
                cpu.regs.set_reg(0, SRAM);
                cpu.regs.set_reg(1, SRAM + 0x3000);
                cpu.regs.set_reg(2, 500);
                cpu.cycles_en_attente = 0;
            })
        };
        let mut court = b();
        assert_eq!(court.cpu.executer_noyau(Noyau::Copier, &mut court.bus, &mut court.periph, 5), 0);
        let mut juste = b();
        assert_eq!(juste.cpu.executer_noyau(Noyau::Copier, &mut juste.bus, &mut juste.periph, 11), 6);
    }

    #[test]
    fn une_irq_du_dma_en_instance_reste_a_l_interpreteur() {
        let mut b = banc(&REMPLIR, 5, &|cpu, _| {
            cpu.regs.set_reg(0, SRAM);
            cpu.regs.set_reg(1, 500);
            cpu.regs.set_flag_c(true);
            cpu.cycles_en_attente = 0;
        });
        b.periph.dma.irq_a_lever = true;
        assert_eq!(b.cpu.executer_noyau(Noyau::Remplir, &mut b.bus, &mut b.periph, 1000), 0);
        b.periph.dma.irq_a_lever = false;
        assert_ne!(b.cpu.executer_noyau(Noyau::Remplir, &mut b.bus, &mut b.periph, 1000), 0);
    }

    #[test]
    fn une_adresse_guettee_dans_la_boucle_la_laisse_a_l_interpreteur() {
        // Une guette sur le premier stmia de la copie : le bloc s'arrete
        // avant elle, et la boucle rapide doit y rendre la main apres le
        // ldmia, sans noyau.
        let mut b = banc(&COPIER, 9, &|cpu, _| {
            cpu.regs.set_reg(0, SRAM);
            cpu.regs.set_reg(1, SRAM + 0x3000);
            cpu.regs.set_reg(2, 500);
            cpu.cycles_en_attente = 0;
        });
        let guettes = [CODE + 4, u32::MAX, u32::MAX, u32::MAX];
        // Sur un coeur neuf, une interruption est en attente jusqu'au premier
        // step.
        assert!(matches!(b.cpu.step(&mut b.bus, &mut b.periph), StepResult::Ok(_)));
        b.cpu.regs.pc = CODE;
        let avant = pris();
        let (n, fin) = b.cpu.executer_d_affilee(&mut b.bus, &mut b.periph, 1000, &guettes);
        assert!(fin.is_none());
        assert_eq!((n, b.cpu.regs.pc, pris()), (1, CODE + 4, avant));
    }

    #[test]
    fn hors_de_la_sram_le_noyau_laisse_faire_l_interpreteur() {
        // Destination dans les peripheriques : rien ne doit se faire.
        let mut b = banc(&REMPLIR, 7, &|cpu, _| {
            cpu.regs.set_reg(0, 0x4000_1000);
            cpu.regs.set_reg(1, 500);
            cpu.regs.set_flag_c(true);
        });
        assert_eq!(b.cpu.executer_noyau(Noyau::Remplir, &mut b.bus, &mut b.periph, 1000), 0);
        // Le bout de la SRAM : le tour qui en sortirait reste a l'interpreteur.
        let fin = map::SRAM_BASE + b.bus.sram.data.len() as u32;
        let mut b = banc(&COPIER, 7, &|cpu, _| {
            cpu.regs.set_reg(0, fin - 16);
            cpu.regs.set_reg(1, SRAM);
            cpu.regs.set_reg(2, 500);
        });
        assert_eq!(b.cpu.executer_noyau(Noyau::Copier, &mut b.bus, &mut b.periph, 1000), 0);
        // Source dans les peripheriques : leur lecture a des effets.
        let mut b = banc(&COPIER, 7, &|cpu, _| {
            cpu.regs.set_reg(0, SRAM);
            cpu.regs.set_reg(1, 0x4000_1000);
            cpu.regs.set_reg(2, 500);
        });
        assert_eq!(b.cpu.executer_noyau(Noyau::Copier, &mut b.bus, &mut b.periph, 1000), 0);
    }
}
