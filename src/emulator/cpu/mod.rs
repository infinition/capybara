#[cfg(not(feature = "embedded"))]
mod blocs;
#[cfg(not(feature = "embedded"))]
mod noyaux;
#[cfg(not(feature = "embedded"))]
mod ops;
pub mod disasm;
pub mod nvic;
pub mod registers;
pub mod thumb16;
pub mod thumb32;

pub use disasm::{DisassembledInst, Disassembler};
pub use nvic::Nvic;
pub use registers::{Mode, Registers};
pub use thumb16::{StepResult, Thumb16};
pub use thumb32::Thumb32;

use crate::emulator::mmu::MemoryBus;
use crate::emulator::peripherals::Peripherals;

/// Une instruction deja lue, retenue par `Cpu::executer_d_affilee`.
///
/// Le cache ne sert qu'a l'application de bureau : le portage embarque n'a
/// pas de place pour lui et ne passe pas par la boucle rapide.
#[cfg(not(feature = "embedded"))]
#[derive(Clone, Copy)]
struct Lue {
    /// Adresse de l'instruction ; `u32::MAX`, impair, marque une place vide.
    pc: u32,
    w1: u16,
    w2: u16,
    longue: bool,
}

#[cfg(not(feature = "embedded"))]
const VIDE: Lue = Lue { pc: u32::MAX, w1: 0, w2: 0, longue: false };

/// Places du cache, indexees par les bits bas de l'adresse en demi mots. Le
/// code chaud tient dans quelques kilo-octets.
#[cfg(not(feature = "embedded"))]
const TAILLE_CACHE: usize = 1 << 14;

pub struct Cpu {
    pub regs: Registers,
    pub nvic: Nvic,
    pub cycles: u64,
    pub is_halted: bool,
    /// Cycles pas encore distribues aux peripheriques.
    ///
    /// Les entretenir a chaque instruction coutait sept appels par pas, dont
    /// une division en soixante quatre bits pour le signal de trame. Or rien ne
    /// se joue en dessous de quelques microsecondes : le SysTick compte 96000
    /// cycles, la demi periode de trame 800000. On les regroupe donc, ce qui ne
    /// change rien a ce que le firmware observe et rend le coeur nettement plus
    /// rapide.
    cycles_en_attente: u32,
    /// Vrai des qu'un entretien des peripheriques a eu lieu, voir
    /// `executer_d_affilee`.
    pub(crate) entretien_fait: bool,
    /// Instructions deja lues, pour ne pas refaire la lecture et la mesure de
    /// longueur a chaque passage. Valables tant que `cle_cache` (version de la
    /// PRAM, revision de la flash, base XIP) n'a pas change.
    #[cfg(not(feature = "embedded"))]
    cache: Box<[Lue]>,
    #[cfg(not(feature = "embedded"))]
    cle_cache: (u64, u64, u32),
    /// Suites d'instructions traduites, rejouees par la boucle rapide. Elles
    /// suivent la meme cle que le cache.
    #[cfg(not(feature = "embedded"))]
    blocs: blocs::Blocs,
    /// Faux pour revenir a une instruction a la fois dans la boucle rapide,
    /// pour comparer (`CAPYBARA_SANS_BLOCS`).
    #[cfg(not(feature = "embedded"))]
    pub blocs_actifs: bool,
}

impl Default for Cpu {
    fn default() -> Self {
        Self::new()
    }
}

impl Cpu {
    pub fn new() -> Self {
        Self {
            regs: Registers::default(),
            nvic: Nvic::default(),
            cycles: 0,
            is_halted: false,
            cycles_en_attente: 0,
            entretien_fait: false,
            #[cfg(not(feature = "embedded"))]
            cache: vec![VIDE; TAILLE_CACHE].into_boxed_slice(),
            #[cfg(not(feature = "embedded"))]
            cle_cache: (u64::MAX, u64::MAX, u32::MAX),
            #[cfg(not(feature = "embedded"))]
            blocs: blocs::Blocs::new(),
            #[cfg(not(feature = "embedded"))]
            blocs_actifs: std::env::var_os("CAPYBARA_SANS_BLOCS").is_none(),
        }
    }

    pub fn reset(&mut self, bus: &mut MemoryBus, periph: &mut Peripherals) {
        self.regs = Registers::default();
        self.nvic = Nvic::default();
        periph.snsys.clear_power_down();
        self.cycles = 0;
        self.is_halted = false;
        self.cycles_en_attente = 0;

        // Fetch initial SP from 0x00000000 / VTOR
        let sp = bus.read_u32(self.nvic.vtor, periph, &self.nvic);
        // Fetch initial PC (Reset Vector) from 0x00000004 / VTOR + 4
        let pc = bus.read_u32(self.nvic.vtor + 4, periph, &self.nvic);

        self.regs.msp = sp;
        self.regs.pc = pc & !1; // Clear Thumb bit for address
    }

    // The H717 executes from SPI flash and also reads guest data from PSRAM.
    // Keep the interpreter's hot dispatch path in on-chip instruction RAM.
    #[cfg_attr(target_arch = "xtensa", link_section = ".iram1.h717_cpu_step")]
    pub fn step(&mut self, bus: &mut MemoryBus, periph: &mut Peripherals) -> StepResult {
        if self.nvic.reset_requested {
            // Paramix replaces PRAM before requesting a system reset. Boot the
            // vectors now in RAM, without reloading the original flash image.
            // Keep the host cycle timeline monotonic across guest resets.
            let cycles = self.cycles;
            self.nvic = Nvic::default();
            self.reset(bus, periph);
            self.cycles = cycles + 1;
            periph.uart.reinitialiser();
            periph.timers.buzzer_regs = [0; 16];
            return StepResult::Ok(1);
        }
        if self.is_halted {
            return StepResult::Halt;
        }

        let pc = self.regs.pc;

        // Retour d'exception. Le coeur ne branche pas vraiment vers 0xFFFFFFFx :
        // cette valeur placee dans LR a l'entree du handler demande la
        // restauration du contexte empile.
        if pc >= 0xFFFF_FFF0 {
            if self.regs.mode == Mode::Handler {
                self.exception_return(bus, periph);
                return StepResult::Ok(1);
            }
            self.is_halted = true;
            return StepResult::Halt;
        }
        if pc == 0 {
            self.is_halted = true;
            return StepResult::Halt;
        }

        // Exceptions en attente. On ne les prend que depuis le mode Thread :
        // sans modele de priorites, autoriser la preemption d'un handler par un
        // autre empilerait indefiniment.
        if self.nvic.en_attente && self.regs.mode == Mode::Thread && self.regs.primask == 0 {
            if self.nvic.systick_pending {
                self.nvic.systick_pending = false;
                self.enter_exception(Nvic::SYSTICK_EXCEPTION, bus, periph);
                return StepResult::Ok(1);
            }
            if let Some(irq) = self.nvic.get_highest_pending_irq() {
                self.enter_exception(irq + 16, bus, periph);
                return StepResult::Ok(1);
            }
            // Rien a prendre, et on etait en etat de le prendre : inutile de
            // regarder a nouveau tant que rien n'est demande.
            self.nvic.en_attente = false;
        }

        self.executer_instruction(bus, periph, pc)
    }

    /// Recupere, decode et execute l'instruction en `pc`, sans les controles
    /// qui la precedent dans `step` (remise a zero, arret, retour
    /// d'exception, interruptions). Partage par `step` et
    /// `executer_d_affilee`, pour que les deux chemins executent exactement la
    /// meme chose.
    #[inline(always)]
    fn executer_instruction(
        &mut self,
        bus: &mut MemoryBus,
        periph: &mut Peripherals,
        pc: u32,
    ) -> StepResult {
        // La trace MMIO attribue chaque acces a l'instruction qui le provoque.
        bus.current_pc = pc;
        // Les deux demi mots viennent d'une seule resolution de region. Le
        // chemin general reste la pour le code qui ne serait ni en PRAM ni dans
        // la fenetre XIP, ce qui n'arrive pas en fonctionnement normal.
        let (w1, w2_lu) = match bus.fetch_pair(pc, periph) {
            Some(paire) => paire,
            None => {
                let premier = bus.read_u16(pc, periph, &self.nvic);
                // Le second demi mot n'est lu que s'il existe : hors des deux
                // memoires de code, une lecture de plus pourrait tomber sur un
                // registre et fausser la trace.
                let second = if Self::est_longue(premier) {
                    bus.read_u16(pc.wrapping_add(2), periph, &self.nvic)
                } else {
                    0
                };
                (premier, second)
            }
        };

        let is_32 = Self::est_longue(w1);
        self.executer_mots(bus, periph, w1, w2_lu, is_32)
    }

    /// Execute l'instruction dont les demi mots viennent d'etre lus en `pc`
    /// (le PC n'a pas encore avance).
    #[inline(always)]
    fn executer_mots(
        &mut self,
        bus: &mut MemoryBus,
        periph: &mut Peripherals,
        w1: u16,
        w2_lu: u16,
        is_32: bool,
    ) -> StepResult {
        let w2 = if is_32 {
            self.regs.pc = self.regs.pc.wrapping_add(4);
            w2_lu
        } else {
            self.regs.pc = self.regs.pc.wrapping_add(2);
            0
        };

        // Bloc IT : l'instruction courante est conditionnee par ITSTATE[7:4].
        // On fait avancer l'etat avant d'executer, car une instruction IT ne peut
        // pas elle-meme se trouver dans un bloc.
        let in_it_block = (self.regs.itstate & 0x0F) != 0;
        if in_it_block {
            let cond = ((self.regs.itstate >> 4) & 0xF) as u16;
            let taken = Thumb16::eval_condition(cond, &self.regs);
            self.advance_itstate();
            if !taken {
                // L'instruction sautee occupe quand meme son cycle, et les
                // peripheriques doivent le voir passer : l'emulation est reglee
                // sur le compteur du coeur, et tout cycle qu'ils ne voient pas
                // retarde d'autant l'horloge de la console.
                self.finish_execution(1, periph);
                return StepResult::Ok(1);
            }
        }

        let flags = self.regs.xpsr & 0xF000_0000;
        let result = if is_32 {
            Thumb32::execute(w1, w2, &mut self.regs, bus, periph, &mut self.nvic)
        } else {
            Thumb16::execute(w1, &mut self.regs, bus, periph, &mut self.nvic)
        };

        // Narrow arithmetic/logical instructions have implicit SetFlags =
        // !InITBlock(). CMP, CMN and TST still update flags explicitly.
        let implicit_flags = w1 < 0x2000
            || ((0x2000..0x4000).contains(&w1) && w1 & 0xF800 != 0x2800)
            || (w1 & 0xFC00 == 0x4000 && !matches!((w1 >> 6) & 15, 8 | 10 | 11));
        if in_it_block && !is_32 && implicit_flags {
            self.regs.xpsr = (self.regs.xpsr & !0xF000_0000) | flags;
        }

        match result {
            StepResult::Ok(c) => {
                self.finish_execution(c as u32, periph);
                StepResult::Ok(c)
            }
            StepResult::Breakpoint => StepResult::Breakpoint,
            StepResult::Halt => {
                self.is_halted = true;
                StepResult::Halt
            }
            StepResult::Undefined(op) => StepResult::Undefined(op),
        }
    }

    /// Oublie les cycles pas encore distribues aux peripheriques. Un etat
    /// restaure ne les contient pas : sans cela, la meme restauration donnait
    /// un coeur different selon la machine qui la recevait.
    #[cfg(not(feature = "embedded"))]
    pub(crate) fn oublier_cycles_en_attente(&mut self) {
        self.cycles_en_attente = 0;
    }

    /// Execute des instructions a la suite, au plus `budget`, tant que rien ne
    /// demande la boucle exterieure de `Machine::run_frame`. Rend le nombre
    /// d'instructions executees et, si la derniere n'a pas rendu `Ok`, son
    /// resultat et son adresse.
    ///
    /// La boucle exterieure fait avant chaque instruction des controles qui
    /// ne changent presque jamais d'issue. Ici on ne garde que ce qui peut
    /// changer d'une instruction a l'autre, et on lui rend la main des que le
    /// reste a pu changer :
    /// - avant une instruction dont l'adresse est guettee (`guettes`), ou qui
    ///   demande un retour d'exception ou un arret, ou quand une interruption
    ///   devient prenable : `step` doit alors la traiter ;
    /// - apres une instruction qui a touche un peripherique ou le NVIC
    ///   (reveil, mise en veille, remise a zero, emission serie) ;
    /// - apres un entretien des peripheriques, qui peut lever un reveil.
    ///
    /// Les instructions passent par `executer_instruction`, comme dans `step`.
    pub fn executer_d_affilee(
        &mut self,
        bus: &mut MemoryBus,
        periph: &mut Peripherals,
        budget: u32,
        guettes: &[u32; 4],
    ) -> (u32, Option<(StepResult, u32)>) {
        let mut n = 0;
        bus.acces_peripherique = false;
        self.entretien_fait = false;
        // Une ecriture dans une memoire de code arrete la suite precedente :
        // il suffit donc de verifier la cle ici, une fois par suite.
        #[cfg(not(feature = "embedded"))]
        let cle = (bus.pram.version, bus.flash.revision, periph.xip.base);
        #[cfg(not(feature = "embedded"))]
        if cle != self.cle_cache {
            self.cache.fill(VIDE);
            self.blocs.vider();
            self.cle_cache = cle;
        }
        #[cfg(not(feature = "embedded"))]
        self.blocs.suivre_les_guettes(guettes);
        // L'etiquette ne sert qu'aux blocs, absents du portage embarque.
        #[cfg_attr(feature = "embedded", allow(unused_labels))]
        'suite: while n < budget {
            let pc = self.regs.pc;
            if pc >= 0xFFFF_FFF0 || pc == 0 || guettes.contains(&pc) {
                break;
            }
            if self.nvic.en_attente && self.regs.mode == Mode::Thread && self.regs.primask == 0 {
                break;
            }
            #[cfg(not(feature = "embedded"))]
            if self.blocs_actifs && self.regs.itstate == 0 {
                let (debut, fin, noyau) = self.blocs.trouver(pc, bus, periph);
                // Des tours entiers d'une boucle reconnue, d'un coup. Ils ne
                // franchissent jamais un entretien des peripheriques.
                if let Some(noyau) = noyau {
                    let faites = self.executer_noyau(noyau, bus, periph, budget - n);
                    if faites != 0 {
                        n += faites;
                        continue;
                    }
                }
                // Un bloc plus long que ce qui reste du budget passe par le
                // chemin d'une instruction a la fois.
                if fin > debut && (fin - debut) as u32 <= budget - n {
                    for i in debut..fin {
                        let t = self.blocs.instructions[i];
                        bus.current_pc = t.pc;
                        match self.executer_traduite(bus, periph, &t) {
                            StepResult::Ok(_) => n += 1,
                            autre => return (n, Some((autre, t.pc))),
                        }
                        // Les memes sorties qu'apres une instruction de la
                        // boucle, plus le branchement pris, qui quitte le bloc.
                        if bus.acces_peripherique || self.entretien_fait {
                            break 'suite;
                        }
                        if self.regs.pc != t.suivante {
                            continue 'suite;
                        }
                        // Celle qui precede chaque instruction de la boucle :
                        // les adresses speciales et guettees sont exclues du
                        // bloc a la traduction, reste l'interruption.
                        if self.nvic.en_attente
                            && self.regs.mode == Mode::Thread
                            && self.regs.primask == 0
                        {
                            break 'suite;
                        }
                    }
                    continue;
                }
            }
            match self.executer_en_cache(bus, periph, pc) {
                StepResult::Ok(_) => n += 1,
                autre => return (n, Some((autre, pc))),
            }
            if bus.acces_peripherique || self.entretien_fait {
                break;
            }
        }
        (n, None)
    }

    /// Execute l'instruction en `pc`, en reprenant ses demi mots du cache
    /// quand ils y sont.
    #[cfg(not(feature = "embedded"))]
    #[inline(always)]
    fn executer_en_cache(&mut self, bus: &mut MemoryBus, periph: &mut Peripherals, pc: u32) -> StepResult {
        let i = (pc >> 1) as usize & (TAILLE_CACHE - 1);
        let lue = self.cache[i];
        if lue.pc == pc {
            bus.current_pc = pc;
            self.executer_mots(bus, periph, lue.w1, lue.w2, lue.longue)
        } else if let Some((w1, w2)) = bus.fetch_pair(pc, periph) {
            let longue = Self::est_longue(w1);
            self.cache[i] = Lue { pc, w1, w2, longue };
            bus.current_pc = pc;
            self.executer_mots(bus, periph, w1, w2, longue)
        } else {
            // Hors des deux memoires de code : chemin general, sans cache.
            self.executer_instruction(bus, periph, pc)
        }
    }

    /// Sans cache dans le portage embarque : la lecture habituelle.
    #[cfg(feature = "embedded")]
    #[inline(always)]
    fn executer_en_cache(&mut self, bus: &mut MemoryBus, periph: &mut Peripherals, pc: u32) -> StepResult {
        self.executer_instruction(bus, periph, pc)
    }

    /// Vide le cache d'instructions lues, pour un etat restaure ou un autre
    /// dump : la flash peut y changer sans que sa revision avance.
    #[cfg(not(feature = "embedded"))]
    pub(crate) fn oublier_le_cache(&mut self) {
        // Les blocs suivent la meme cle : ils seront oublies avec le cache.
        self.cle_cache = (u64::MAX, u64::MAX, u32::MAX);
    }

    /// Vrai pour le premier demi mot d'une instruction de 32 bits.
    #[inline(always)]
    fn est_longue(w: u16) -> bool {
        (w & 0xF800) == 0xE800 || (w & 0xF800) == 0xF000 || (w & 0xF800) == 0xF800
    }

    /// Grain d'entretien des peripheriques, en cycles.
    ///
    /// Deux cent cinquante six cycles valent moins de trois microsecondes a
    /// 96 MHz, cent fois plus fin que la plus courte echeance du firmware.
    const GRAIN_PERIPHERIQUES: u32 = 256;

    #[inline(always)]
    pub(crate) fn finish_execution(&mut self, cycles: u32, periph: &mut Peripherals) {
        self.cycles += u64::from(cycles);
        if periph.dma.irq_a_lever {
            periph.dma.irq_a_lever = false;
            self.nvic.request_irq(crate::emulator::peripherals::dma::IRQ);
        }
        self.cycles_en_attente += cycles;
        if self.cycles_en_attente >= Self::GRAIN_PERIPHERIQUES {
            let elapsed = self.cycles_en_attente;
            self.cycles_en_attente = 0;
            self.entretenir_peripheriques(elapsed, periph);
            self.entretien_fait = true;
        }
    }

    /// Fait passer le temps sans executer d'instruction, tant que `attendre`
    /// reste vrai et au plus `plafond` cycles. Rend les cycles ecoules.
    ///
    /// Sert aux boucles d'attente active dont on sait qu'elles ne font que
    /// relire un signal : registres et memoire restent tels quels, seuls le
    /// compteur de cycles et les peripheriques avancent, par pas qui tombent
    /// sur les entretiens, la ou les signaux changent. Tout ce qui ferait
    /// sortir la puce de sa boucle arrete l'avance : une interruption prenable,
    /// un reveil, une remise a zero.
    pub fn laisser_passer_le_temps(
        &mut self,
        periph: &mut Peripherals,
        attendre: impl Fn(&Peripherals) -> bool,
        plafond: u32,
    ) -> u32 {
        let mut ecoules = 0;
        while ecoules < plafond {
            if self.is_halted
                || self.nvic.reset_requested
                || self.regs.itstate != 0
                || periph.snsys.reveil_demande
                || periph.dma.irq_a_lever
                || (self.nvic.en_attente && self.regs.mode == Mode::Thread && self.regs.primask == 0)
                || !attendre(periph)
            {
                break;
            }
            let pas = Self::GRAIN_PERIPHERIQUES
                .saturating_sub(self.cycles_en_attente)
                .clamp(1, plafond - ecoules);
            self.finish_execution(pas, periph);
            ecoules += pas;
        }
        ecoules
    }

    #[cfg(feature = "embedded")]
    pub fn can_run_block(&self, cycles: u32, periph: &Peripherals) -> bool {
        !self.is_halted
            && !self.nvic.reset_requested
            && self.regs.itstate == 0
            && !periph.snsys.reveil_demande
            && !periph.dma.irq_a_lever
            && !(self.nvic.en_attente && self.regs.mode == Mode::Thread && self.regs.primask == 0)
            && self.cycles_en_attente + cycles < Self::GRAIN_PERIPHERIQUES
    }

    /// Execute complete iterations of the PRAM `SUBS r0, r0, #1; NOP;
    /// BPL` countdown. Use the regular interpreter at peripheral tick boundaries.
    #[cfg(feature = "embedded")]
    pub fn step_countdown(
        &mut self,
        bus: &mut MemoryBus,
        periph: &mut Peripherals,
        budget: u32,
    ) -> u32 {
        let pc = self.regs.pc;
        let offset = pc as usize;
        if budget < 3 || pc == 0 || pc >= crate::emulator::mmu::PRAM_SIZE as u32
            || bus.pram.data.get(offset..offset + 6) != Some(&[0x40, 0x1e, 0x00, 0xbf, 0xfc, 0xd5])
        {
            return 0;
        }

        let mut steps = 0;
        while budget - steps >= 3 && self.regs.pc == pc {
            if self.is_halted || self.nvic.reset_requested || self.regs.itstate != 0
                || periph.snsys.reveil_demande || periph.dma.irq_a_lever
                || (self.nvic.en_attente && self.regs.mode == Mode::Thread && self.regs.primask == 0)
            {
                break;
            }

            let counter = self.regs.r[0];
            if counter == 0 || counter > i32::MAX as u32 {
                break;
            }
            // Taken iterations cost 1 + 1 + 2 cycles. Leave the instruction
            // that crosses the next peripheral boundary to the interpreter.
            let before_tick = (Self::GRAIN_PERIPHERIQUES - 1 - self.cycles_en_attente) / 4;
            let rounds = counter.min(before_tick).min((budget - steps) / 3);
            if rounds != 0 {
                let remaining = counter - rounds;
                self.regs.r[0] = remaining;
                self.regs.set_nz(remaining);
                self.regs.set_flag_c(true);
                self.regs.set_flag_v(false);
                self.cycles += u64::from(rounds * 4);
                self.cycles_en_attente += rounds * 4;
                bus.current_pc = pc + 4;
                steps += rounds * 3;
            } else {
                for instruction in 0..3 {
                    if self.regs.pc != pc + instruction * 2 || periph.snsys.reveil_demande
                        || (self.nvic.en_attente && self.regs.mode == Mode::Thread && self.regs.primask == 0)
                    {
                        return steps;
                    }
                    if !matches!(self.step(bus, periph), StepResult::Ok(_)) {
                        return steps;
                    }
                    steps += 1;
                }
            }
        }
        steps
    }

    /// Fait avancer tout ce qui vit au rythme des cycles.
    fn entretenir_peripheriques(&mut self, ecoules: u32, periph: &mut Peripherals) {
        // Le SysTick pose lui-meme son drapeau d'attente : c'est une exception
        // systeme, pas une IRQ externe a inscrire dans ISPR.
        self.nvic.tick_systick(ecoules);
        // Le TE de l'ecran est entretenu ici : c'est un signal exterieur, sans
        // quoi le firmware l'attend sans fin.
        if periph.port1.tick(ecoules) {
            self.nvic
                .request_irq(crate::emulator::peripherals::gpio_port::PORT1_IRQ);
        }
        if let Some(irq) = periph.tic.tick(ecoules) {
            self.nvic.request_irq(irq);
        }
        if periph.adc_pile.irq_a_lever | periph.adc_pile.tick(ecoules) {
            periph.adc_pile.irq_a_lever = false;
            self.nvic
                .request_irq(crate::emulator::peripherals::adc_pile::IRQ);
        }
        if periph.timers.tick(ecoules) {
            self.nvic.request_irq(16);
        }
        // Les lignes serie avancent a leur debit programme. Le tampon d'entree
        // peut ainsi contenir un gros bloc venu de l'hote sans saturer la FIFO
        // materielle de seize octets.
        periph.uart.tick(
            ecoules,
            crate::emulator::peripherals::snsys::CYCLES_PAR_SECONDE as u32,
        );
        if periph.uart.irq_pending {
            self.nvic.request_irq(37);
        }
        // Le compteur de secondes de la zone systeme. C'est la seule source de
        // temps du calendrier du jeu : sans lui la date reste sur celle qui a
        // ete reglee, et rien ne vieillit. Son alarme est ce qui sort la console
        // de sa veille profonde.
        periph.snsys.tick(ecoules);
    }

    /// ITAdvance : le masque est decale d'un cran, et le bloc se termine quand
    /// les trois bits de poids faible sont nuls.
    fn advance_itstate(&mut self) {
        if (self.regs.itstate & 0x07) == 0 {
            self.regs.itstate = 0;
        } else {
            let low = (self.regs.itstate & 0x1F) << 1;
            self.regs.itstate = (self.regs.itstate & 0xE0) | (low & 0x1F);
        }
    }

    fn enter_exception(
        &mut self,
        exception_num: u32,
        bus: &mut MemoryBus,
        periph: &mut Peripherals,
    ) {
        let mut sp = self.regs.get_sp();

        // L'etat du bloc IT voyage dans le xPSR empile, aux places que lui donne
        // l'architecture : bits 26:25 pour ses deux bits bas, 15:10 pour les six
        // hauts. Sans cela une exception prise entre un IT et son instruction
        // conditionnelle laisse le gestionnaire heriter de la condition, et sa
        // premiere instruction est sautee. C'est ainsi que le gestionnaire du TE
        // perdait le PUSH de son adresse de retour et ne revenait jamais.
        let it = self.regs.itstate as u32;
        let xpsr_empile =
            (self.regs.xpsr & !0x0600_FC00) | ((it & 0x3) << 25) | (((it >> 2) & 0x3F) << 10);

        // Stack frame: R0, R1, R2, R3, R12, LR, ReturnAddress (PC), xPSR
        let frame = [
            self.regs.get_reg(0),
            self.regs.get_reg(1),
            self.regs.get_reg(2),
            self.regs.get_reg(3),
            self.regs.get_reg(12),
            self.regs.lr,
            self.regs.pc,
            xpsr_empile,
        ];

        for &val in frame.iter().rev() {
            sp -= 4;
            bus.write_u32(sp, val, periph, &mut self.nvic);
        }
        self.regs.set_sp(sp);

        self.regs.lr = 0xFFFF_FFF9; // Return to Thread mode with Main Stack
        self.regs.mode = Mode::Handler;
        // Le gestionnaire demarre hors de tout bloc IT.
        self.regs.itstate = 0;

        let handler_addr = bus.read_u32(self.nvic.vtor + exception_num * 4, periph, &self.nvic);
        self.regs.pc = handler_addr & !1;
        // Seules les IRQ externes ont un bit dans ISPR. Acquitter une exception
        // systeme via ce chemin effacerait le bit d'une IRQ sans rapport.
        if exception_num >= 16 {
            self.nvic.acknowledge_irq(exception_num - 16);
        }
    }

    /// Restaure le contexte empile par `enter_exception` et rend la main au
    /// code interrompu.
    fn exception_return(&mut self, bus: &mut MemoryBus, periph: &mut Peripherals) {
        let mut sp = self.regs.get_sp();
        let mut pop = |bus: &mut MemoryBus, periph: &mut Peripherals, nvic: &Nvic| {
            let v = bus.read_u32(sp, periph, nvic);
            sp += 4;
            v
        };

        let r0 = pop(bus, periph, &self.nvic);
        let r1 = pop(bus, periph, &self.nvic);
        let r2 = pop(bus, periph, &self.nvic);
        let r3 = pop(bus, periph, &self.nvic);
        let r12 = pop(bus, periph, &self.nvic);
        let lr = pop(bus, periph, &self.nvic);
        let ret = pop(bus, periph, &self.nvic);
        let xpsr = pop(bus, periph, &self.nvic);

        self.regs.set_reg(0, r0);
        self.regs.set_reg(1, r1);
        self.regs.set_reg(2, r2);
        self.regs.set_reg(3, r3);
        self.regs.set_reg(12, r12);
        self.regs.lr = lr;
        self.regs.xpsr = xpsr;
        // Le bloc IT interrompu reprend la ou il en etait.
        self.regs.itstate = ((((xpsr >> 25) & 0x3) | (((xpsr >> 10) & 0x3F) << 2)) & 0xFF) as u8;
        self.regs.mode = Mode::Thread;
        self.regs.set_sp(sp);
        self.regs.pc = ret & !1;
    }
}
