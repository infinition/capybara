//! Instructions pre-decodees pour les blocs traduits.
//!
//! A la traduction d'un bloc, chaque instruction d'une forme courante est
//! decodee une fois pour toutes : registres, immediat deplie, adresse d'un
//! chargement litteral, cible d'un branchement. Le bloc la rejoue ensuite sans
//! repasser par les aiguillages de `Thumb16` et `Thumb32`. Les autres formes
//! restent `Op::Generique` et passent par `executer_mots`, comme avant.
//!
//! Chaque forme reprend exactement le comportement de l'interpreteur : memes
//! drapeaux, memes cycles, memes acces au bus dans le meme ordre. Le test de
//! ce module le verifie sur tous les encodages 16 bits et sur des encodages
//! 32 bits tires au hasard, dans des etats tires au hasard.
//!
//! Un bloc ne contient jamais d'instruction IT et commence hors bloc IT : les
//! formes pre-decodees n'ont donc pas a traiter ITSTATE.
//!
//! Ces formes couvrent environ 83 % des instructions executees dans une scene
//! chargee. En couvrir presque toutes (blocs IT, PUSH et POP, LDM et STM, TBB,
//! multiplications...) ne rend rien de mesurable, pas plus que d'alleger les
//! controles d'apres chaque instruction : le temps va desormais a l'aiguillage
//! de `executer` lui-meme, un saut indirect par instruction. Un gain de plus
//! demanderait de produire du code natif pour les blocs chauds.

use super::blocs::Traduite;
use super::registers::Registers;
use super::thumb16::{StepResult, Thumb16};
use super::thumb32::{add_with_carry, shift_c, thumb_expand_imm_c};
use super::{Cpu, Nvic};
use crate::emulator::mmu::MemoryBus;
use crate::emulator::peripherals::Peripherals;

/// Largeur, sens et extension d'un transfert simple.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Genre {
    Ldr,
    Ldrh,
    Ldrb,
    Ldrsh,
    Ldrsb,
    Str,
    Strh,
    Strb,
}

/// Une instruction pre-decodee. Les registres notes `rd`, `rn`, `rm` et `rt`
/// valent moins de 13 : ce sont des cases de `Registers::r`. Les formes qui
/// touchent SP, LR ou PC autrement restent generiques, sauf `DonneesI` et
/// `DonneesR`, qui passent par `get_reg` et `set_reg` comme l'interpreteur.
#[derive(Clone, Copy, Debug)]
pub(super) enum Op {
    /// Rejouee par `executer_mots`.
    Generique { w1: u16, w2: u16, longue: bool },
    /// NOP et indications sans effet, NOP.W, barrieres, PLD.
    Nop,
    /// Rd recoit une constante, sans drapeaux : MOVW, ADR, MOV.W #imm.
    MovC { rd: u8, val: u32 },
    /// MOVT : la moitie haute de Rd.
    Movt { rd: u8, val: u16 },
    /// MOV sans drapeaux.
    MovR { rd: u8, rm: u8 },
    /// MOVS #imm8.
    MovsI { rd: u8, val: u32 },
    /// MOVS registre (LSLS #0) : N et Z, retenue gardee.
    MovsR { rd: u8, rm: u8 },
    LslI { rd: u8, rm: u8, sh: u8 },
    LsrI { rd: u8, rm: u8, sh: u8 },
    AsrI { rd: u8, rm: u8, sh: u8 },
    AddsR { rd: u8, rn: u8, rm: u8 },
    SubsR { rd: u8, rn: u8, rm: u8 },
    AddsI { rd: u8, rn: u8, imm: u32 },
    SubsI { rd: u8, rn: u8, imm: u32 },
    CmpI { rn: u8, imm: u32 },
    /// Addition sans drapeaux ; une soustraction y est une addition de l'oppose.
    AddI { rd: u8, rn: u8, imm: u32 },
    AddR { rd: u8, rn: u8, rm: u8 },
    CmpR { rn: u8, rm: u8 },
    AndsR { rd: u8, rm: u8 },
    EorsR { rd: u8, rm: u8 },
    OrrsR { rd: u8, rm: u8 },
    BicsR { rd: u8, rm: u8 },
    MulsR { rd: u8, rm: u8 },
    MvnsR { rd: u8, rm: u8 },
    TstR { rn: u8, rm: u8 },
    NegsR { rd: u8, rm: u8 },
    /// MUL.W, sans drapeaux.
    MulR { rd: u8, rn: u8, rm: u8 },
    Sxtb { rd: u8, rm: u8 },
    Sxth { rd: u8, rm: u8 },
    Uxtb { rd: u8, rm: u8 },
    Uxth { rd: u8, rm: u8 },
    /// Transfert a [Rn, #imm].
    AccesI { genre: Genre, rt: u8, rn: u8, imm: u32 },
    /// Transfert a une adresse connue : chargement litteral.
    AccesC { genre: Genre, rt: u8, addr: u32 },
    /// Transfert a [SP, #imm].
    AccesSp { genre: Genre, rt: u8, imm: u32 },
    /// Transfert a [Rn, #+-imm8], pre ou post indexe, avec ou sans mise a jour.
    AccesIdx { genre: Genre, rt: u8, rn: u8, pre: bool, wb: bool, off: i16 },
    /// Transfert a [Rn, Rm, LSL #sh].
    AccesR { genre: Genre, rt: u8, rn: u8, rm: u8, sh: u8 },
    /// ADD Rd, SP, #imm.
    AddSp { rd: u8, imm: u32 },
    /// ADD ou SUB SP, SP, #imm.
    AjusteSp { delta: u32 },
    /// Branchement conditionnel : `pris` cycles s'il est pris, un sinon.
    Bcc { cond: u8, pris: u8, cible: u32 },
    B { cible: u32, cycles: u8 },
    Bl { cible: u32 },
    Cbz { rn: u8, non_nul: bool, cible: u32 },
    /// Traitement de donnees 32 bits a immediat modifie. `c` donne la retenue
    /// du deplieur : 0 la retenue courante, 1 zero, 2 un.
    DonneesI { op: u8, s: bool, rd: u8, rn: u8, c: u8, imm: u32 },
    /// Traitement de donnees 32 bits a registre decale.
    DonneesR { op: u8, s: bool, rd: u8, rn: u8, rm: u8, sh: u8, type_: u8 },
}

/// Decode une instruction en vue de la rejouer dans un bloc.
pub(super) fn decoder(pc: u32, w1: u16, w2: u16, longue: bool) -> Op {
    let generique = Op::Generique { w1, w2, longue };
    let op = if longue { decoder32(pc, w1, w2) } else { decoder16(pc, w1) };
    op.unwrap_or(generique)
}

fn decoder16(pc: u32, w: u16) -> Option<Op> {
    use Genre::*;
    use Op::*;
    let r0 = (w & 7) as u8;
    let r3 = ((w >> 3) & 7) as u8;
    let r6 = ((w >> 6) & 7) as u8;
    let r8 = ((w >> 8) & 7) as u8;
    let imm5 = ((w >> 6) & 0x1F) as u8;
    let imm8 = (w & 0xFF) as u32;
    // Le PC architectural : adresse de l'instruction plus 4.
    let pc4 = pc.wrapping_add(4);
    Some(match w >> 11 {
        0x00 if imm5 == 0 => MovsR { rd: r0, rm: r3 },
        0x00 => LslI { rd: r0, rm: r3, sh: imm5 },
        0x01 => LsrI { rd: r0, rm: r3, sh: if imm5 == 0 { 32 } else { imm5 } },
        0x02 => AsrI { rd: r0, rm: r3, sh: if imm5 == 0 { 32 } else { imm5 } },
        0x03 => match (w >> 9) & 3 {
            0 => AddsR { rd: r0, rn: r3, rm: r6 },
            1 => SubsR { rd: r0, rn: r3, rm: r6 },
            2 => AddsI { rd: r0, rn: r3, imm: r6 as u32 },
            _ => SubsI { rd: r0, rn: r3, imm: r6 as u32 },
        },
        0x04 => MovsI { rd: r8, val: imm8 },
        0x05 => CmpI { rn: r8, imm: imm8 },
        0x06 => AddsI { rd: r8, rn: r8, imm: imm8 },
        0x07 => SubsI { rd: r8, rn: r8, imm: imm8 },
        0x08 if w & 0x0400 == 0 => match (w >> 6) & 0xF {
            0 => AndsR { rd: r0, rm: r3 },
            1 => EorsR { rd: r0, rm: r3 },
            8 => TstR { rn: r0, rm: r3 },
            9 => NegsR { rd: r0, rm: r3 },
            10 => CmpR { rn: r0, rm: r3 },
            12 => OrrsR { rd: r0, rm: r3 },
            13 => MulsR { rd: r0, rm: r3 },
            14 => BicsR { rd: r0, rm: r3 },
            15 => MvnsR { rd: r0, rm: r3 },
            _ => return None,
        },
        0x08 => {
            // Registres hauts. SP et PC restent a l'interpreteur.
            let rm = ((w >> 3) & 0xF) as u8;
            let rdn = ((w & 7) | ((w >> 4) & 8)) as u8;
            if rm >= 13 || rdn >= 13 {
                return None;
            }
            match (w >> 8) & 3 {
                0 => AddR { rd: rdn, rn: rdn, rm },
                1 => CmpR { rn: rdn, rm },
                2 => MovR { rd: rdn, rm },
                _ => return None,
            }
        }
        0x09 => AccesC { genre: Ldr, rt: r8, addr: (pc4 & !3).wrapping_add(imm8 * 4) },
        0x0A | 0x0B => {
            let genre = match (w >> 9) & 7 {
                0 => Str,
                1 => Strh,
                2 => Strb,
                3 => Ldrsb,
                4 => Ldr,
                5 => Ldrh,
                6 => Ldrb,
                _ => Ldrsh,
            };
            AccesR { genre, rt: r0, rn: r3, rm: r6, sh: 0 }
        }
        0x0C => AccesI { genre: Str, rt: r0, rn: r3, imm: imm5 as u32 * 4 },
        0x0D => AccesI { genre: Ldr, rt: r0, rn: r3, imm: imm5 as u32 * 4 },
        0x0E => AccesI { genre: Strb, rt: r0, rn: r3, imm: imm5 as u32 },
        0x0F => AccesI { genre: Ldrb, rt: r0, rn: r3, imm: imm5 as u32 },
        0x10 => AccesI { genre: Strh, rt: r0, rn: r3, imm: imm5 as u32 * 2 },
        0x11 => AccesI { genre: Ldrh, rt: r0, rn: r3, imm: imm5 as u32 * 2 },
        0x12 => AccesSp { genre: Str, rt: r8, imm: imm8 * 4 },
        0x13 => AccesSp { genre: Ldr, rt: r8, imm: imm8 * 4 },
        0x14 => MovC { rd: r8, val: (pc4 & !3).wrapping_add(imm8 * 4) },
        0x15 => AddSp { rd: r8, imm: imm8 * 4 },
        0x16 | 0x17 => {
            if w & 0xFF00 == 0xB000 {
                let imm = (w & 0x7F) as u32 * 4;
                AjusteSp { delta: if w & 0x80 != 0 { imm.wrapping_neg() } else { imm } }
            } else if w & 0xF500 == 0xB100 {
                let imm = (((w >> 9) & 1) << 6 | ((w >> 3) & 0x1F) << 1) as u32;
                Cbz { rn: r0, non_nul: w & 0x0800 != 0, cible: pc4.wrapping_add(imm) }
            } else if w & 0xFF00 == 0xB200 {
                match (w >> 6) & 3 {
                    0 => Sxth { rd: r0, rm: r3 },
                    1 => Sxtb { rd: r0, rm: r3 },
                    2 => Uxth { rd: r0, rm: r3 },
                    _ => Uxtb { rd: r0, rm: r3 },
                }
            } else if w & 0xFF0F == 0xBF00 {
                Nop
            } else {
                return None;
            }
        }
        0x1A | 0x1B => {
            let cond = ((w >> 8) & 0xF) as u8;
            if cond >= 0xE {
                return None;
            }
            let dep = ((w & 0xFF) as i8 as i32 * 2) as u32;
            Bcc { cond, pris: 2, cible: pc4.wrapping_add(dep) }
        }
        0x1C => {
            let dep = ((((w & 0x7FF) as i32) << 21 >> 21) * 2) as u32;
            B { cible: pc4.wrapping_add(dep), cycles: 2 }
        }
        _ => return None,
    })
}

fn decoder32(pc: u32, w1: u16, w2: u16) -> Option<Op> {
    use Op::*;
    let pc4 = pc.wrapping_add(4);
    match w1 >> 8 {
        0xF8 | 0xF9 => return transfert32(pc4, w1, w2),
        0xE8 | 0xE9 => return None,
        0xEA | 0xEB => return donnees_r(w1, w2),
        _ => {}
    }
    let rd = ((w2 >> 8) & 0xF) as u8;

    // Branchements : memes champs et meme ordre que l'interpreteur.
    if w1 & 0xF800 == 0xF000 {
        let s = ((w1 >> 10) & 1) as u32;
        let j1 = ((w2 >> 13) & 1) as u32;
        let j2 = ((w2 >> 11) & 1) as u32;
        let imm11 = (w2 & 0x07FF) as u32;
        match w2 & 0xD000 {
            0xD000 | 0x9000 => {
                let i1 = !(j1 ^ s) & 1;
                let i2 = !(j2 ^ s) & 1;
                let imm10 = (w1 & 0x03FF) as u32;
                let imm25 = (s << 24) | (i1 << 23) | (i2 << 22) | (imm10 << 12) | (imm11 << 1);
                let cible = pc4.wrapping_add(((imm25 << 7) as i32 >> 7) as u32);
                return Some(if w2 & 0x4000 != 0 { Bl { cible } } else { B { cible, cycles: 3 } });
            }
            0x8000 => {
                let cond = ((w1 >> 6) & 0xF) as u8;
                if cond < 0xE {
                    let imm6 = (w1 & 0x3F) as u32;
                    let imm21 = (s << 20) | (j2 << 19) | (j1 << 18) | (imm6 << 12) | (imm11 << 1);
                    let cible = pc4.wrapping_add(((imm21 << 11) as i32 >> 11) as u32);
                    return Some(Bcc { cond, pris: 3, cible });
                }
            }
            _ => {}
        }
    }

    let imm16 = || {
        ((w1 & 0xF) as u32) << 12
            | ((w1 >> 10) & 1) as u32 * 0x800
            | ((w2 >> 12) & 7) as u32 * 0x100
            | (w2 & 0xFF) as u32
    };
    if w1 & 0xFBF0 == 0xF240 && rd < 13 {
        return Some(MovC { rd, val: imm16() });
    }
    if w1 & 0xFBF0 == 0xF2C0 && rd < 13 {
        return Some(Movt { rd, val: imm16() as u16 });
    }
    if (w1 == 0xF3BF && w2 & 0xFF00 == 0x8F00) || (w1 == 0xF3AF && w2 & 0xFF00 == 0x8000) {
        return Some(Nop);
    }
    if w1 & 0xFBF0 == 0xF200 || w1 & 0xFBF0 == 0xF2A0 {
        // ADDW et SUBW, et ADR quand Rn vaut 15.
        let sub = w1 & 0xFBF0 == 0xF2A0;
        let rn = (w1 & 0xF) as u8;
        let imm12 = ((w1 >> 10) & 1) as u32 * 0x800 | ((w2 >> 12) & 7) as u32 * 0x100 | (w2 & 0xFF) as u32;
        let imm = if sub { imm12.wrapping_neg() } else { imm12 };
        if rd >= 13 {
            return None;
        }
        return Some(if rn == 15 {
            MovC { rd, val: (pc4 & !3).wrapping_add(imm) }
        } else if rn < 13 {
            AddI { rd, rn, imm }
        } else {
            return None;
        });
    }
    if w1 & 0xFFF0 == 0xFB00 && w2 >> 12 == 0xF {
        // MUL.W : sans accumulateur, w2[7:4] n'est pas lu.
        let rn = (w1 & 0xF) as u8;
        let rm = (w2 & 0xF) as u8;
        if rd >= 13 || rn >= 13 || rm >= 13 {
            return None;
        }
        return Some(MulR { rd, rn, rm });
    }
    if w1 & 0xFF80 == 0xFA00 && w2 & 0xF080 == 0xF080 {
        // SXTH, UXTH, SXTB, UXTB sans rotation ni accumulateur.
        let rm = (w2 & 0xF) as u8;
        if w1 & 0xF != 0xF || (w2 >> 4) & 3 != 0 || rd >= 13 || rm >= 13 {
            return None;
        }
        return Some(match w1 & 0xF0 {
            0x00 => Sxth { rd, rm },
            0x10 => Uxth { rd, rm },
            0x40 => Sxtb { rd, rm },
            0x50 => Uxtb { rd, rm },
            _ => return None,
        });
    }
    if w1 & 0xFA00 == 0xF000 && w2 & 0x8000 == 0 {
        return donnees_i(w1, w2);
    }
    None
}

/// Les operations definies de `exec_donnees`.
fn op_donnees_definie(op: u8) -> bool {
    matches!(op, 0 | 1 | 2 | 3 | 4 | 8 | 10 | 11 | 13 | 14)
}

fn donnees_i(w1: u16, w2: u16) -> Option<Op> {
    use Op::*;
    let op = ((w1 >> 5) & 0xF) as u8;
    let s = w1 & 0x0010 != 0;
    let rn = (w1 & 0xF) as u8;
    let rd = ((w2 >> 8) & 0xF) as u8;
    if !op_donnees_definie(op) {
        return None;
    }
    let imm12 = ((w1 >> 10) & 1) as u32 * 0x800 | ((w2 >> 12) & 7) as u32 * 0x100 | (w2 & 0xFF) as u32;
    let (imm, c0) = thumb_expand_imm_c(imm12, false);
    let (_, c1) = thumb_expand_imm_c(imm12, true);
    if rd < 13 && rn < 13 {
        match (op, s) {
            (8, false) => return Some(AddI { rd, rn, imm }),
            (13, false) => return Some(AddI { rd, rn, imm: imm.wrapping_neg() }),
            (8, true) => return Some(AddsI { rd, rn, imm }),
            (13, true) => return Some(SubsI { rd, rn, imm }),
            _ => {}
        }
    }
    if op == 13 && s && rd == 15 && rn < 13 {
        return Some(CmpI { rn, imm });
    }
    if op == 2 && !s && rn == 15 && rd < 13 {
        return Some(MovC { rd, val: imm });
    }
    let c = if c0 != c1 { 0 } else if c0 { 2 } else { 1 };
    Some(DonneesI { op, s, rd, rn, c, imm })
}

fn donnees_r(w1: u16, w2: u16) -> Option<Op> {
    use Op::*;
    let op = ((w1 >> 5) & 0xF) as u8;
    let s = w1 & 0x0010 != 0;
    let rn = (w1 & 0xF) as u8;
    let rd = ((w2 >> 8) & 0xF) as u8;
    let rm = (w2 & 0xF) as u8;
    let sh = (((w2 >> 12) & 7) << 2 | ((w2 >> 6) & 3)) as u8;
    let type_ = ((w2 >> 4) & 3) as u8;
    if !op_donnees_definie(op) {
        return None;
    }
    if op == 2 && rn == 15 && sh == 0 && type_ == 0 && rd < 13 && rm < 13 {
        // MOV.W et MOVS.W : un LSL #0 garde la retenue.
        return Some(if s { MovsR { rd, rm } } else { MovR { rd, rm } });
    }
    Some(DonneesR { op, s, rd, rn, rm, sh, type_ })
}

fn transfert32(pc4: u32, w1: u16, w2: u16) -> Option<Op> {
    use Genre::*;
    use Op::*;
    let is_ldr = w1 & 0x0010 != 0;
    let size = (w1 >> 5) & 3;
    let is_signed = w1 & 0x0100 != 0;
    let rn = (w1 & 0xF) as u8;
    let rt = ((w2 >> 12) & 0xF) as u8;
    if size == 3 || (!is_ldr && (is_signed || rn == 0xF)) || (is_ldr && is_signed && size == 2) {
        return None;
    }
    if is_ldr && rt == 0xF && size < 2 {
        // PLD et PLI.
        return Some(Nop);
    }
    if rt >= 13 {
        return None;
    }
    let genre = match (is_ldr, size, is_signed) {
        (true, 0, false) => Ldrb,
        (true, 0, true) => Ldrsb,
        (true, 1, false) => Ldrh,
        (true, 1, true) => Ldrsh,
        (true, _, _) => Ldr,
        (false, 0, _) => Strb,
        (false, 1, _) => Strh,
        (false, _, _) => Str,
    };
    if rn == 0xF {
        // Seul le chargement litteral arrive ici.
        let offset = (w2 & 0x0FFF) as u32;
        let base = pc4 & !3;
        let addr = if w1 & 0x0080 != 0 { base.wrapping_add(offset) } else { base.wrapping_sub(offset) };
        return Some(AccesC { genre, rt, addr });
    }
    if rn >= 13 {
        return None;
    }
    if w1 & 0x0080 != 0 {
        return Some(AccesI { genre, rt, rn, imm: (w2 & 0x0FFF) as u32 });
    }
    if w2 & 0x0800 != 0 {
        let imm8 = (w2 & 0xFF) as i16;
        return Some(AccesIdx {
            genre,
            rt,
            rn,
            pre: w2 & 0x0400 != 0,
            wb: w2 & 0x0100 != 0,
            off: if w2 & 0x0200 != 0 { imm8 } else { -imm8 },
        });
    }
    let rm = (w2 & 0xF) as u8;
    if rm >= 13 {
        return None;
    }
    Some(AccesR { genre, rt, rn, rm, sh: ((w2 >> 4) & 3) as u8 })
}

impl Cpu {
    /// Execute une instruction d'un bloc : `executer_mots` pour une forme
    /// generique, sinon la forme pre-decodee, avec la meme avance du PC et la
    /// meme fin d'instruction.
    #[inline(always)]
    pub(super) fn executer_traduite(
        &mut self,
        bus: &mut MemoryBus,
        periph: &mut Peripherals,
        t: &Traduite,
    ) -> StepResult {
        if let Op::Generique { w1, w2, longue } = t.op {
            return self.executer_mots(bus, periph, w1, w2, longue);
        }
        self.regs.pc = t.suivante;
        let c = executer(t.op, &mut self.regs, bus, periph, &mut self.nvic);
        self.finish_execution(c, periph);
        StepResult::Ok(c)
    }
}

#[inline(always)]
fn nz(regs: &mut Registers, v: u32) {
    regs.xpsr = (regs.xpsr & 0x3FFF_FFFF) | (v & 0x8000_0000) | (((v == 0) as u32) << 30);
}

#[inline(always)]
fn nzcv(regs: &mut Registers, v: u32, c: bool, o: bool) {
    regs.xpsr = (regs.xpsr & 0x0FFF_FFFF)
        | (v & 0x8000_0000)
        | (((v == 0) as u32) << 30)
        | ((c as u32) << 29)
        | ((o as u32) << 28);
}

#[inline(always)]
fn nzc(regs: &mut Registers, v: u32, c: bool) {
    regs.xpsr = (regs.xpsr & 0x1FFF_FFFF) | (v & 0x8000_0000) | (((v == 0) as u32) << 30) | ((c as u32) << 29);
}

#[inline(always)]
fn acceder(
    genre: Genre,
    rt: u8,
    addr: u32,
    regs: &mut Registers,
    bus: &mut MemoryBus,
    periph: &mut Peripherals,
    nvic: &mut Nvic,
) {
    let r = rt as usize;
    match genre {
        Genre::Ldr => regs.r[r] = bus.read_u32(addr, periph, nvic),
        Genre::Ldrh => regs.r[r] = bus.read_u16(addr, periph, nvic) as u32,
        Genre::Ldrb => regs.r[r] = bus.read_u8(addr, periph, nvic) as u32,
        Genre::Ldrsh => regs.r[r] = bus.read_u16(addr, periph, nvic) as i16 as i32 as u32,
        Genre::Ldrsb => regs.r[r] = bus.read_u8(addr, periph, nvic) as i8 as i32 as u32,
        Genre::Str => bus.write_u32(addr, regs.r[r], periph, nvic),
        Genre::Strh => bus.write_u16(addr, regs.r[r] as u16, periph, nvic),
        Genre::Strb => bus.write_u8(addr, regs.r[r] as u8, periph, nvic),
    }
}

/// Le corps de `exec_donnees`, operande deja calcule.
#[inline(always)]
fn donnees(regs: &mut Registers, op: u8, s: bool, rd: u8, val_n: u32, val_op2: u32, shifter_c: bool) {
    let carry_in = regs.flag_c();
    let mut c_out = shifter_c;
    let mut v_out = regs.flag_v();
    let mut awc = |a, b, c| {
        let (r, c, v) = add_with_carry(a, b, c);
        c_out = c;
        v_out = v;
        r
    };
    let res = match op {
        0 => val_n & val_op2,
        1 => val_n & !val_op2,
        2 => val_n | val_op2,
        3 => val_n | !val_op2,
        4 => val_n ^ val_op2,
        8 => awc(val_n, val_op2, false),
        10 => awc(val_n, val_op2, carry_in),
        11 => awc(val_n, !val_op2, carry_in),
        13 => awc(val_n, !val_op2, true),
        _ => awc(!val_n, val_op2, true),
    };
    if !(rd == 0xF && matches!(op, 0 | 4 | 8 | 13)) {
        regs.set_reg(rd, res);
    }
    if s {
        regs.set_nz(res);
        regs.set_flag_c(c_out);
        regs.set_flag_v(v_out);
    }
}

/// Execute une forme pre-decodee, PC deja avance. Rend les cycles.
#[inline(always)]
fn executer(op: Op, regs: &mut Registers, bus: &mut MemoryBus, periph: &mut Peripherals, nvic: &mut Nvic) -> u32 {
    use Op::*;
    macro_rules! r {
        ($i:expr) => {
            regs.r[$i as usize]
        };
    }
    match op {
        Generique { .. } | Nop => 1,
        MovC { rd, val } => {
            r!(rd) = val;
            1
        }
        Movt { rd, val } => {
            r!(rd) = (r!(rd) & 0xFFFF) | (val as u32) << 16;
            1
        }
        MovR { rd, rm } => {
            r!(rd) = r!(rm);
            1
        }
        MovsI { rd, val } => {
            r!(rd) = val;
            nz(regs, val);
            1
        }
        MovsR { rd, rm } => {
            let v = r!(rm);
            r!(rd) = v;
            nz(regs, v);
            1
        }
        LslI { rd, rm, sh } => {
            let v = r!(rm);
            let res = v << sh;
            r!(rd) = res;
            nzc(regs, res, v & (1 << (32 - sh as u32)) != 0);
            1
        }
        LsrI { rd, rm, sh } => {
            let v = r!(rm);
            let res = if sh >= 32 { 0 } else { v >> sh };
            r!(rd) = res;
            nzc(regs, res, v & (1 << (sh - 1)) != 0);
            1
        }
        AsrI { rd, rm, sh } => {
            let v = r!(rm);
            let res = ((v as i32) >> sh.min(31)) as u32;
            r!(rd) = res;
            nzc(regs, res, v & (1 << (sh - 1)) != 0);
            1
        }
        AddsR { rd, rn, rm } => {
            let (res, c, v) = add_with_carry(r!(rn), r!(rm), false);
            r!(rd) = res;
            nzcv(regs, res, c, v);
            1
        }
        SubsR { rd, rn, rm } => {
            let (res, c, v) = add_with_carry(r!(rn), !r!(rm), true);
            r!(rd) = res;
            nzcv(regs, res, c, v);
            1
        }
        AddsI { rd, rn, imm } => {
            let (res, c, v) = add_with_carry(r!(rn), imm, false);
            r!(rd) = res;
            nzcv(regs, res, c, v);
            1
        }
        SubsI { rd, rn, imm } => {
            let (res, c, v) = add_with_carry(r!(rn), !imm, true);
            r!(rd) = res;
            nzcv(regs, res, c, v);
            1
        }
        CmpI { rn, imm } => {
            let (res, c, v) = add_with_carry(r!(rn), !imm, true);
            nzcv(regs, res, c, v);
            1
        }
        AddI { rd, rn, imm } => {
            r!(rd) = r!(rn).wrapping_add(imm);
            1
        }
        AddR { rd, rn, rm } => {
            r!(rd) = r!(rn).wrapping_add(r!(rm));
            1
        }
        CmpR { rn, rm } => {
            let (res, c, v) = add_with_carry(r!(rn), !r!(rm), true);
            nzcv(regs, res, c, v);
            1
        }
        AndsR { rd, rm } => {
            let res = r!(rd) & r!(rm);
            r!(rd) = res;
            nz(regs, res);
            1
        }
        EorsR { rd, rm } => {
            let res = r!(rd) ^ r!(rm);
            r!(rd) = res;
            nz(regs, res);
            1
        }
        OrrsR { rd, rm } => {
            let res = r!(rd) | r!(rm);
            r!(rd) = res;
            nz(regs, res);
            1
        }
        BicsR { rd, rm } => {
            let res = r!(rd) & !r!(rm);
            r!(rd) = res;
            nz(regs, res);
            1
        }
        MulsR { rd, rm } => {
            let res = r!(rd).wrapping_mul(r!(rm));
            r!(rd) = res;
            nz(regs, res);
            1
        }
        MvnsR { rd, rm } => {
            let res = !r!(rm);
            r!(rd) = res;
            nz(regs, res);
            1
        }
        TstR { rn, rm } => {
            let res = r!(rn) & r!(rm);
            nz(regs, res);
            1
        }
        NegsR { rd, rm } => {
            let (res, c, v) = add_with_carry(!r!(rm), 0, true);
            r!(rd) = res;
            nzcv(regs, res, c, v);
            1
        }
        MulR { rd, rn, rm } => {
            r!(rd) = r!(rn).wrapping_mul(r!(rm));
            1
        }
        Sxtb { rd, rm } => {
            r!(rd) = r!(rm) as i8 as i32 as u32;
            1
        }
        Sxth { rd, rm } => {
            r!(rd) = r!(rm) as i16 as i32 as u32;
            1
        }
        Uxtb { rd, rm } => {
            r!(rd) = r!(rm) & 0xFF;
            1
        }
        Uxth { rd, rm } => {
            r!(rd) = r!(rm) & 0xFFFF;
            1
        }
        AccesI { genre, rt, rn, imm } => {
            let addr = r!(rn).wrapping_add(imm);
            acceder(genre, rt, addr, regs, bus, periph, nvic);
            2
        }
        AccesC { genre, rt, addr } => {
            acceder(genre, rt, addr, regs, bus, periph, nvic);
            2
        }
        AccesSp { genre, rt, imm } => {
            let addr = regs.get_sp().wrapping_add(imm);
            acceder(genre, rt, addr, regs, bus, periph, nvic);
            2
        }
        AccesIdx { genre, rt, rn, pre, wb, off } => {
            let base = r!(rn);
            let decale = base.wrapping_add(off as i32 as u32);
            acceder(genre, rt, if pre { decale } else { base }, regs, bus, periph, nvic);
            // La base est mise a jour apres l'acces, et l'emporte sur un
            // chargement dans le meme registre, comme dans l'interpreteur.
            if wb {
                r!(rn) = decale;
            }
            2
        }
        AccesR { genre, rt, rn, rm, sh } => {
            let addr = r!(rn).wrapping_add(r!(rm) << sh);
            acceder(genre, rt, addr, regs, bus, periph, nvic);
            2
        }
        AddSp { rd, imm } => {
            r!(rd) = regs.get_sp().wrapping_add(imm);
            1
        }
        AjusteSp { delta } => {
            let sp = regs.get_sp().wrapping_add(delta);
            regs.set_sp(sp);
            1
        }
        Bcc { cond, pris, cible } => {
            if Thumb16::eval_condition(cond as u16, regs) {
                regs.pc = cible;
                pris as u32
            } else {
                1
            }
        }
        B { cible, cycles } => {
            regs.pc = cible;
            cycles as u32
        }
        Bl { cible } => {
            regs.lr = regs.pc | 1;
            regs.pc = cible;
            3
        }
        Cbz { rn, non_nul, cible } => {
            if (r!(rn) != 0) == non_nul {
                regs.pc = cible;
                2
            } else {
                1
            }
        }
        DonneesI { op, s, rd, rn, c, imm } => {
            let val_n = if rn == 0xF { 0 } else { regs.get_reg(rn) };
            let shifter_c = match c {
                0 => regs.flag_c(),
                1 => false,
                _ => true,
            };
            donnees(regs, op, s, rd, val_n, imm, shifter_c);
            1
        }
        DonneesR { op, s, rd, rn, rm, sh, type_ } => {
            let val_n = if rn == 0xF { 0 } else { regs.get_reg(rn) };
            let (val_op2, shifter_c) = shift_c(regs.get_reg(rm), sh as u32, type_ as u32, regs.flag_c());
            donnees(regs, op, s, rd, val_n, val_op2, shifter_c);
            1
        }
    }
}

#[cfg(test)]
mod tests {
    //! Chaque forme pre-decodee contre l'interpreteur : memes registres,
    //! drapeaux, cycles et memoire, depuis des etats tires au hasard.

    use super::*;
    use crate::emulator::cpu::registers::Mode;
    use std::collections::BTreeMap;

    /// Generateur xorshift : le test reste reproductible et sans dependance.
    struct Alea(u64);

    impl Alea {
        fn suivant(&mut self) -> u32 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0 >> 16) as u32
        }

        /// Une valeur de registre, souvent un cas limite.
        fn valeur(&mut self) -> u32 {
            match self.suivant() % 8 {
                0 => 0,
                1 => 1,
                2 => 0x7FFF_FFFF,
                3 => 0x8000_0000,
                4 => 0xFFFF_FFFF,
                5 => self.suivant() & 0xFF,
                _ => self.suivant(),
            }
        }
    }

    /// Zone de memoire vive ou pointent les bases des transferts.
    const FENETRE: u32 = 0x1800_2000;
    const FENETRE_OCTETS: std::ops::Range<usize> = 0x1000..0x8000;

    struct Banc {
        cpu: Cpu,
        bus: MemoryBus,
        periph: Peripherals,
    }

    fn banc() -> Banc {
        let mut bus = MemoryBus::default();
        let mut alea = Alea(0x9E37_79B9_7F4A_7C15);
        for o in &mut bus.sram.data[FENETRE_OCTETS] {
            *o = alea.suivant() as u8;
        }
        // Le code et ses litteraux sont en PRAM.
        for o in &mut bus.pram.data[0x2000..0x8000] {
            *o = alea.suivant() as u8;
        }
        Banc { cpu: Cpu::new(), bus, periph: Peripherals::default() }
    }

    /// Les registres qui servent d'adresse a une forme : base, puis index.
    fn adresses(op: &Op) -> (Option<u8>, Option<u8>) {
        match *op {
            Op::AccesI { rn, .. } | Op::AccesIdx { rn, .. } => (Some(rn), None),
            Op::AccesR { rn, rm, .. } => (Some(rn), Some(rm)),
            _ => (None, None),
        }
    }

    fn etat(alea: &mut Alea, pc: u32, op: &Op) -> Registers {
        let mut r = Registers::default();
        for i in 0..13 {
            r.r[i] = alea.valeur();
        }
        r.lr = alea.valeur();
        r.msp = FENETRE + 0x2000 + (alea.suivant() & 0x7FC);
        r.psp = FENETRE + 0x2000 + (alea.suivant() & 0x7FC);
        r.control = alea.suivant() & 2;
        r.mode = if alea.suivant() & 1 == 0 { Mode::Thread } else { Mode::Handler };
        r.primask = alea.suivant() & 1;
        r.xpsr = (alea.suivant() & 0xF000_0000) | 0x0100_0000;
        r.pc = pc;
        let (base, index) = adresses(op);
        if let Some(rm) = index {
            r.r[rm as usize] = alea.suivant() & 0xFF;
        }
        if let Some(rn) = base {
            if index != Some(rn) {
                r.r[rn as usize] = FENETRE + 0x400 + (alea.suivant() & 0x3FF);
            }
        }
        r
    }

    /// Le nom d'une forme, avec le genre de transfert s'il y en a un.
    fn nom(op: &Op) -> String {
        let d = format!("{op:?}");
        let variante = d.split(' ').next().unwrap_or("").to_string();
        match d.split("genre: ").nth(1) {
            Some(g) => format!("{variante} {}", g.split(',').next().unwrap_or("")),
            None => variante,
        }
    }

    /// Fait executer l'encodage par l'interpreteur et par sa forme
    /// pre-decodee, depuis le meme etat, et compare tout ce qui en sort.
    fn comparer(a: &mut Banc, b: &mut Banc, alea: &mut Alea, pc: u32, w1: u16, w2: u16, longue: bool) -> Option<String> {
        let op = decoder(pc, w1, w2, longue);
        if matches!(op, Op::Generique { .. }) {
            return None;
        }
        let regs = etat(alea, pc, &op);
        a.cpu.regs = regs.clone();
        b.cpu.regs = regs.clone();
        let ra = a.cpu.executer_mots(&mut a.bus, &mut a.periph, w1, w2, longue);
        let suivante = pc.wrapping_add(if longue { 4 } else { 2 });
        let t = Traduite { pc, suivante, op };
        let rb = b.cpu.executer_traduite(&mut b.bus, &mut b.periph, &t);
        let cycles = |r: StepResult| match r {
            StepResult::Ok(c) => Some(c),
            _ => None,
        };
        let (ca, cb) = (cycles(ra), cycles(rb));
        let ecart = if ca != cb {
            Some(format!("cycles {ca:?} / {cb:?}"))
        } else if format!("{:?}", a.cpu.regs) != format!("{:?}", b.cpu.regs) {
            Some(format!("registres\n  interpreteur {:?}\n  pre-decode   {:?}", a.cpu.regs, b.cpu.regs))
        } else if a.bus.sram.data[FENETRE_OCTETS] != b.bus.sram.data[FENETRE_OCTETS] {
            Some("memoire".to_string())
        } else if (a.cpu.cycles, a.cpu.cycles_en_attente, a.bus.acces_peripherique)
            != (b.cpu.cycles, b.cpu.cycles_en_attente, b.bus.acces_peripherique)
        {
            Some("compteurs".to_string())
        } else {
            None
        };
        ecart.map(|e| format!("{w1:04x} {w2:04x} ({op:?}) depuis {regs:?} : {e}"))
    }

    #[test]
    fn les_formes_pre_decodees_font_comme_l_interpreteur() {
        let (mut a, mut b) = (banc(), banc());
        let mut alea = Alea(0x2545_F491_4F6C_DD1D);
        let mut vues: BTreeMap<String, u32> = BTreeMap::new();
        let mut ecarts = Vec::new();
        let mut essayer = |a: &mut Banc, b: &mut Banc, alea: &mut Alea, w1: u16, w2: u16, longue: bool| {
            let pc = 0x4000 + (alea.suivant() & 0x1FFE);
            if let Some(e) = comparer(a, b, alea, pc, w1, w2, longue) {
                if ecarts.len() < 10 {
                    ecarts.push(e);
                }
            }
            let op = decoder(pc, w1, w2, longue);
            if !matches!(op, Op::Generique { .. }) {
                *vues.entry(nom(&op)).or_default() += 1;
            }
        };
        // Tous les encodages 16 bits, quatre etats chacun.
        for w in 0..0xE800u16 {
            for _ in 0..4 {
                essayer(&mut a, &mut b, &mut alea, w, 0, false);
            }
        }
        // Des encodages 32 bits tires dans chaque groupe.
        for _ in 0..300_000 {
            let w1 = match alea.suivant() % 4 {
                0 => 0xF800 | (alea.suivant() as u16 & 0x01FF),
                1 => 0xEA00 | (alea.suivant() as u16 & 0x01FF),
                2 => 0xF000 | (alea.suivant() as u16 & 0x07FF),
                _ => 0xFA00 | (alea.suivant() as u16 & 0x01FF),
            };
            let w2 = alea.suivant() as u16;
            essayer(&mut a, &mut b, &mut alea, w1, w2, true);
        }
        assert!(ecarts.is_empty(), "ecarts :\n{}", ecarts.join("\n"));
        // Chaque forme doit avoir ete essayee assez souvent pour compter.
        let attendues = [
            "Nop", "MovC", "Movt", "MovR", "MovsI", "MovsR", "LslI", "LsrI", "AsrI", "AddsR", "SubsR", "AddsI",
            "SubsI", "CmpI", "AddI", "AddR", "CmpR", "AndsR", "EorsR", "OrrsR", "BicsR", "MulsR", "MvnsR", "TstR",
            "NegsR", "MulR", "Sxtb", "Sxth", "Uxtb", "Uxth", "AddSp", "AjusteSp", "Bcc", "B", "Bl", "Cbz",
            "DonneesI", "DonneesR",
        ];
        let mut manquantes: Vec<String> =
            attendues.iter().filter(|n| vues.get(**n).copied().unwrap_or(0) < 50).map(|n| n.to_string()).collect();
        for acces in ["AccesI", "AccesC", "AccesSp", "AccesIdx", "AccesR"] {
            let genres: &[&str] = match acces {
                "AccesSp" => &["Ldr", "Str"],
                _ => &["Ldr", "Ldrh", "Ldrb", "Ldrsh", "Ldrsb", "Str", "Strh", "Strb"],
            };
            for g in genres {
                let n = format!("{acces} {g}");
                // Le litteral n'existe qu'en chargement.
                if acces == "AccesC" && g.starts_with("St") {
                    continue;
                }
                if vues.get(&n).copied().unwrap_or(0) < 50 {
                    manquantes.push(n);
                }
            }
        }
        assert!(manquantes.is_empty(), "formes trop peu essayees : {manquantes:?}\n{vues:?}");
    }
}
