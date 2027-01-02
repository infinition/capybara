pub mod aes;
pub mod attente_te;
pub mod catalogue;
pub mod compagnon;
pub mod cpu;
pub mod edition;
pub mod enregistrement;
pub mod etat;
pub mod loader;
pub mod my_lab_sd;
pub mod reprises;
pub mod mmu;
pub mod sauvegarde;
pub mod peripherals;
pub mod scenes;
pub mod sonix;

pub use cpu::{Cpu, DisassembledInst, Disassembler, Mode, Registers, StepResult};
pub use edition::Edition;
pub use loader::{FirmwareLoader, ImageKind, LoadReport, LoadedRegion};
pub use mmu::{BootRom, InternalSram, LogEntry, MemoryBus, MmioStat, MmioTrace, Pram, SpiFlash};
pub use peripherals::{
    DisplayController, FuseRegisters, GpioController, Peripherals, SysRegisters, Timers,
    UartController,
};

use std::collections::HashSet;
use std::path::Path;

/// Raison pour laquelle l'execution s'est arretee.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StopReason {
    Breakpoint(u32),
    Halted(u32),
    /// Instruction non decodee : l'emulateur ne sait pas executer ce code.
    Undefined { pc: u32, opcode: u32 },
}

/// Ce que la console faisait au moment ou elle a refuse un paquet.
#[derive(Debug, Clone, Default)]
pub struct TraceRefus {
    pub pc: u32,
    pub lr: u32,
    pub sp: u32,
    pub registres: [u32; 8],
    /// Adresses de retour relevees sur la pile, qui donnent la chaine d'appels.
    pub retours: Vec<u32>,
    /// Appels traverses juste avant le refus, dans l'ordre. Contrairement a la
    /// pile, qui garde des valeurs perimees des cadres precedents, ceci est le
    /// chemin reellement parcouru.
    pub chemin: Vec<u32>,
}

pub struct Machine {
    pub cpu: Cpu,
    pub bus: MemoryBus,
    pub periph: Peripherals,
    pub my_lab_card: Option<my_lab_sd::Card>,
    pub breakpoints: HashSet<u32>,
    pub is_running: bool,
    pub instructions_per_frame: u32,
    /// Console de debug du firmware, telle qu'elle sortirait sur l'UART.
    ///
    /// Dans la boucle de formatage du printf, l'instruction 0x00001070 appelle
    /// la sortie avec le caractere dans r0. L'intercepter donne le journal
    /// complet sans modeliser le port serie.
    pub console: String,
    pub firmware_path: Option<String>,
    /// Cle de la puce, indispensable pour dechiffrer un dump chiffre.
    pub device_key: Option<u32>,
    pub last_report: Option<LoadReport>,
    pub last_stop: Option<StopReason>,
    /// Contexte fige au premier refus emis sur la liaison serie. C'est la seule
    /// facon de savoir d'ou le firmware decide ce refus : l'echange n'a lieu
    /// qu'avec un outil exterieur, et toute sonde qui le ralentit l'empeche.
    pub trace_refus: Option<TraceRefus>,
    /// Vrai uniquement pendant l'affichage de l'onglet UART. Le lien serie ne
    /// depend pas de ce drapeau, seulement son instrumentation couteuse.
    diagnostic_uart_actif: bool,
    /// Anneau des derniers appels traverses. Il n'est rempli que lorsque la
    /// liaison serie est ouverte : hors de ce cas il ne servirait a rien et
    /// couterait une ecriture par instruction.
    anneau_appels: Vec<u32>,
    curseur_anneau: usize,
    /// Registre de lien du pas precedent, pour reconnaitre un appel.
    dernier_lr: u32,
    /// Empreinte du dump charge, qui range ses sauvegardes a part.
    pub empreinte: Option<String>,
    /// Edition reconnue, qui donne la couleur de la coque.
    pub edition: Edition,
    /// Fichier de sauvegarde suivi. Sans lui, la partie ne vit que le temps de
    /// la session, comme avant.
    pub sauvegarde_active: Option<std::path::PathBuf>,
    /// Revision de flash deja recopiee sur le disque.
    pub revision_ecrite: u64,
    /// Adresses des entrees du tableau des voix audio, reperees en memoire.
    ///
    /// Le tableau n'est pas au meme endroit d'une edition a l'autre :
    /// 0x1801C820 sur Water, huit octets plus loin sur Jade Forest, sortie plus
    /// tard. Le chercher plutot que le coder en dur evite de le relever a
    /// chaque edition, et c'est ce qui rendait Jade Forest muette.
    ///
    /// On garde les adresses exactes et non une base avec un pas : une base
    /// suppose de savoir quelle entree on a trouvee, ce qu'on ignore, et
    /// balayer a l'aveugle autour d'elle manquait le tableau une fois sur deux.
    pub voix: Vec<u32>,
    /// Laisser passer le temps sur le WFI de la veille profonde, voir
    /// `sauter_veille_profonde`. Vrai par defaut ; la variable d'environnement
    /// `CAPYBARA_SANS_SAUT_VEILLE` le coupe, pour comparer avec
    /// l'interpretation complete.
    pub saut_veille: bool,
    /// WFI de la veille deja depasse une fois depuis l'endormissement, voir
    /// `avancer_dans_la_veille`.
    pub(crate) veille_wfi_vu: Option<u32>,
    /// Parcourir l'attente du TE sans l'interpreter, voir `attente_te`. Vrai
    /// par defaut ; la variable d'environnement `CAPYBARA_SANS_SAUT_TE` le
    /// coupe, pour comparer avec l'interpretation complete.
    pub saut_attente_te: bool,
    /// Offset flash de la fonction d'attente du TE, cherche au chargement.
    attente_te_decalage: Option<usize>,
    /// Ses tetes de boucle, pour la base XIP courante.
    attente_te: Option<attente_te::AttenteTe>,
    /// Laisser `run_frame` executer des suites d'instructions sans les
    /// controles de chaque pas, voir `Cpu::executer_d_affilee`. Vrai par
    /// defaut ; `CAPYBARA_PAS_A_PAS` le coupe.
    pub d_affilee: bool,
}

/// Plus longue avance d'un seul pas dans une attente reconnue, en cycles.
///
/// Avancer par petites tranches laisse l'interface et le lien serie servis
/// aussi souvent qu'en interpretation, pour un cout negligeable : une tranche
/// ne coute qu'une quinzaine d'entretiens de peripheriques.
const PLAFOND_ATTENTE: u32 = 4096;

/// Encodage Thumb de WFI.
const WFI: u16 = 0xBF30;

impl Default for Machine {
    fn default() -> Self {
        Self::new()
    }
}

impl Machine {
    pub fn new() -> Self {
        let mut bus = MemoryBus::default();
        let mut periph = Peripherals::default();
        FirmwareLoader::install_idle_state(&mut bus);

        let mut cpu = Cpu::default();
        cpu.reset(&mut bus, &mut periph);

        Self {
            cpu,
            bus,
            periph,
            my_lab_card: None,
            breakpoints: HashSet::new(),
            // Sans firmware charge, rien ne tourne.
            is_running: false,
            instructions_per_frame: 20_000,
            console: String::new(),
            firmware_path: None,
            device_key: None,
            last_report: None,
            last_stop: None,
            empreinte: None,
            edition: Edition::default(),
            sauvegarde_active: None,
            revision_ecrite: 0,
            voix: Vec::new(),
            trace_refus: None,
            diagnostic_uart_actif: false,
            anneau_appels: vec![0; 256],
            curseur_anneau: 0,
            dernier_lr: 0,
            saut_veille: std::env::var_os("CAPYBARA_SANS_SAUT_VEILLE").is_none(),
            veille_wfi_vu: None,
            saut_attente_te: std::env::var_os("CAPYBARA_SANS_SAUT_TE").is_none(),
            attente_te_decalage: None,
            attente_te: None,
            d_affilee: std::env::var_os("CAPYBARA_PAS_A_PAS").is_none(),
        }
    }

    /// Vrai quand une attente reconnue est possible : seulement alors
    /// `sauter_une_attente` vaut d'etre appelee.
    ///
    /// Ce test a lieu avant chaque instruction, et il doit rester aussi
    /// petit : quelques comparaisons, rien a lire en memoire. Le crochet
    /// entier, deplie dans la boucle de `run_frame`, la ralentissait de 17 %
    /// en jeu eveille, alors qu'il n'y faisait rien.
    #[inline(always)]
    fn attente_possible(&self) -> bool {
        self.periph.snsys.power_down_requested
            || self.periph.pmu.deep_sleep_active
            || self.veille_wfi_vu.is_some()
            || self
                .attente_te
                .is_some_and(|a| a.boucle(self.cpu.regs.pc).is_some())
    }

    /// Si le coeur attend, d'une facon reconnue, un evenement qu'aucune de
    /// ses instructions ne peut hater, fait passer le temps au lieu
    /// d'executer. Rend les cycles ecoules, zero s'il faut interpreter.
    ///
    /// C'est le seul point d'entree de ces raccourcis : `run_frame` l'appelle
    /// avant une instruction quand `attente_possible` est vrai,
    /// `step_ou_attendre` aussi. Chaque attente reconnue est une fonction qui
    /// rend zero hors de son cas ; l'avance elle-meme passe par
    /// `Cpu::laisser_passer_le_temps`, qui s'arrete sur tout ce qui ferait
    /// sortir la puce de l'attente. `step` n'y passe pas : le pas a pas du
    /// debogueur reste d'une instruction exacte.
    #[cold]
    #[inline(never)]
    fn sauter_une_attente(&mut self) -> u32 {
        let sautes = self.sauter_veille_profonde();
        if sautes != 0 {
            return sautes;
        }
        self.sauter_attente_te()
    }

    /// Recalcule les tetes de boucle de l'attente du TE si la base XIP a
    /// change, ce que fait le firmware a son demarrage.
    #[inline(always)]
    fn actualiser_attente_te(&mut self) {
        let Some(decalage) = self.attente_te_decalage else {
            return;
        };
        let base = self.periph.xip.base;
        if self.attente_te.map(|a| a.base_xip) != Some(base) {
            self.attente_te = attente_te::AttenteTe::placer(decalage, base);
        }
    }

    /// Fonction d'attente du TE reconnue dans le firmware charge, et ses tetes
    /// de boucle pour la base XIP courante si elles sont deja placees.
    pub fn attente_te(&self) -> (Option<usize>, Option<attente_te::AttenteTe>) {
        (self.attente_te_decalage, self.attente_te)
    }

    /// Si le PC est sur une tete de boucle de l'attente du TE et que le TE n'a
    /// pas encore change, fait passer le temps au lieu d'executer. Rend les
    /// cycles ecoules, zero quand il faut interpreter normalement.
    #[inline(always)]
    fn sauter_attente_te(&mut self) -> u32 {
        if !self.saut_attente_te {
            return 0;
        }
        let Some(attente) = self.attente_te else {
            return 0;
        };
        let Some(tant_que_haut) = attente.boucle(self.cpu.regs.pc) else {
            return 0;
        };
        self.avancer_dans_l_attente_te(tant_que_haut)
    }

    #[inline(never)]
    fn avancer_dans_l_attente_te(&mut self, tant_que_haut: bool) -> u32 {
        use crate::emulator::peripherals::gpio_port::{DATA, TE_PIN};
        // La fonction a ete reconnue au chargement ; si la flash a ete reecrite
        // depuis a cet endroit, ce n'est plus elle, et on interprete.
        if !self
            .attente_te_decalage
            .is_some_and(|d| attente_te::correspond(&self.bus.flash.data, d))
        {
            return 0;
        }
        // Le raccourci suppose aussi que la broche lue est bien l'entree que le
        // TE entretient. Sinon, la boucle s'execute telle quelle.
        let port = &self.periph.port1;
        if port.direction & (1 << TE_PIN) != 0
            || port.periodique.map(|(broche, _)| broche) != Some(TE_PIN)
        {
            return 0;
        }
        self.cpu.laisser_passer_le_temps(
            &mut self.periph,
            |p| (p.port1.read_reg(DATA) & (1 << TE_PIN) != 0) == tant_que_haut,
            PLAFOND_ATTENTE,
        )
    }

    /// En veille profonde, sur le WFI, fait passer le temps au lieu
    /// d'executer. Rend les cycles ecoules, zero s'il faut interpreter.
    ///
    /// Pour dormir, le firmware demande la mise hors tension (bit 0 de
    /// `0x45000300`) puis execute WFI, dans une boucle qui recommence apres
    /// chaque reveil : sur Jade Forest, de `0x000023D0` a `0x00002432`. Sur la
    /// puce, le coeur s'arrete la ; seuls l'alarme du RTC ou un bouton le
    /// reveillent, par une remise a zero. Ici WFI ne fait rien, et la boucle
    /// tournait sans fin : le temps de la console n'avancait qu'au rythme ou
    /// l'interpreteur la parcourait, moins de la moitie du temps reel sur une
    /// machine modeste.
    ///
    /// Le premier passage sur le WFI est interprete, et la boucle fait un tour
    /// complet : apres le WFI elle efface les attentes et pose `0xE0` dans
    /// `0x45000200`, dont le bit 7 met le RTC en marche. Une console endormie
    /// pendant son reglage de date, RTC arrete, le redemarre ainsi. Apres ce
    /// tour, les ecritures repetees ne changent plus rien (les memes bits
    /// poses, les memes attentes effacees) : les sauter ne change que le cout.
    ///
    /// L'avance s'arrete sur la demande de reveil, et sur toute interruption
    /// devenue prenable, qui ferait sur la puce comme ici sortir du WFI.
    #[inline(always)]
    fn sauter_veille_profonde(&mut self) -> u32 {
        // Les deux drapeaux d'abord : ils ne coutent rien, et la lecture de
        // l'instruction n'a lieu qu'en veille.
        if !self.saut_veille
            || !(self.periph.snsys.power_down_requested || self.periph.pmu.deep_sleep_active)
        {
            // Eveillee : le prochain endormissement refera son premier tour.
            if self.veille_wfi_vu.is_some() {
                self.veille_wfi_vu = None;
            }
            return 0;
        }
        self.avancer_dans_la_veille()
    }

    #[inline(never)]
    fn avancer_dans_la_veille(&mut self) -> u32 {
        let pc = self.cpu.regs.pc;
        let instruction = self.bus.fetch_pair(pc, &self.periph).map(|(w, _)| w);
        if instruction != Some(WFI) {
            return 0;
        }
        // Premier passage : on interprete, pour que la boucle fasse son tour.
        if self.veille_wfi_vu != Some(pc) {
            self.veille_wfi_vu = Some(pc);
            return 0;
        }
        self.cpu.laisser_passer_le_temps(
            &mut self.periph,
            |p| !p.snsys.reveil_demande,
            PLAFOND_ATTENTE,
        )
    }

    /// Vrai quand le jeu a ecrit dans sa flash depuis la derniere copie sur le
    /// disque. C'est le seul signal a surveiller pour tenir la sauvegarde a
    /// jour sans comparer seize mega-octets a chaque image.
    pub fn sauvegarde_a_ecrire(&self) -> bool {
        self.sauvegarde_active.is_some() && self.bus.flash.revision != self.revision_ecrite
    }

    /// Ouvre un emplacement de sauvegarde et y verse son contenu.
    ///
    /// A appeler juste apres le chargement du dump. Un emplacement qui n'existe
    /// pas encore est accepte : c'est une partie neuve, qui s'ecrira des que le
    /// jeu sauvegardera.
    pub fn ouvrir_sauvegarde(&mut self, chemin: std::path::PathBuf) -> Result<bool, String> {
        // Lire et valider avant de toucher à la partie encore ouverte.
        let existe = chemin.try_exists().map_err(|e| e.to_string())?;
        let source = existe.then(|| sauvegarde::Sauvegarde::lire(&chemin)).transpose()?;
        let flash = &mut self.bus.flash;
        if let Some(sav) = &source {
            if sav.pages.iter().any(|(&n, page)| {
                n >= flash.data.len().div_ceil(etat::PAGE_FLASH)
                    || page.len() != etat::PAGE_FLASH.min(flash.data.len() - n * etat::PAGE_FLASH)
            }) {
                return Err(std::io::Error::from(std::io::ErrorKind::InvalidData).to_string());
            }
        }
        // Les sauvegardes ne contiennent que les différences avec le dump.
        if flash.reference.is_empty() {
            flash.figer_reference();
        }
        flash.revenir_a_la_reference();
        self.cpu.oublier_le_cache();
        if let Some(sav) = source {
            sav.appliquer(self);
        }
        self.revision_ecrite = self.bus.flash.revision;
        self.sauvegarde_active = Some(chemin);
        Ok(existe)
    }

    /// Ferme l'emplacement suivi, sans rien effacer sur le disque.
    pub fn fermer_sauvegarde(&mut self) {
        self.sauvegarde_active = None;
    }

    /// Recopie les pages ecrites par le jeu dans le fichier suivi.
    pub fn ecrire_sauvegarde(&mut self) -> Result<(), String> {
        let Some(chemin) = self.sauvegarde_active.clone() else {
            return Ok(());
        };
        sauvegarde::Sauvegarde::depuis(self).ecrire(&chemin)?;
        self.revision_ecrite = self.bus.flash.revision;
        Ok(())
    }

    /// Attache l'etat courant a un nouvel emplacement sans recharger la flash
    /// ni redemarrer le firmware.
    pub fn creer_sauvegarde_depuis_etat(
        &mut self,
        chemin: std::path::PathBuf,
    ) -> Result<(), String> {
        let precedente = self.sauvegarde_active.replace(chemin);
        if let Err(e) = self.ecrire_sauvegarde() {
            self.sauvegarde_active = precedente;
            return Err(e);
        }
        Ok(())
    }

    pub fn reset(&mut self) {
        self.cpu.reset(&mut self.bus, &mut self.periph);
        // Le coeur repart, ses peripheriques aussi. L'UART surtout : ses files
        // materielles sont videes par un reset sur la console, et les y laisser
        // bloquait le message de demarrage derriere des octets d'avant.
        self.periph.uart.reinitialiser();
        self.last_stop = None;
    }

    /// Supply a card to the supported My Lab bootloader and game at their
    /// block-device interfaces. FatFs and the update checks run in firmware.
    fn step_my_lab_card(&mut self) -> Option<StepResult> {
        let card = self.my_lab_card.as_mut()?;
        let pc = self.cpu.regs.pc;
        if !self.periph.display.my_lab || !self.periph.xip.is_enabled() {
            return None;
        }
        #[derive(Clone, Copy)]
        enum BlockCall { Ioctl, Ready, Read, Write }
        use BlockCall::*;
        let (call, signature): (BlockCall, &[u8]) = match (self.periph.xip.base, pc) {
            (0x6001_1000, 0x1000_9110) | (0x6011_1000, 0x1000_f348) =>
                (Ioctl, &[0x80, 0xb5, 0x84, 0xb0, 0x03, 0x90, 0x02, 0x91, 0x03, 0x98, 0x01, 0x28]),
            (0x6001_1000, 0x1000_914c) =>
                (Ready, &[0x00, 0x20, 0x70, 0x47, 0x80, 0xb5, 0x82, 0xb0]),
            (0x6001_1000, 0x1000_9150) =>
                (Ready, &[0x80, 0xb5, 0x82, 0xb0, 0x03, 0xf0, 0x94, 0xff, 0x20, 0xb9]),
            (0x6011_1000, 0x1000_f388) =>
                (Ready, &[0x80, 0xb5, 0x82, 0xb0, 0x0e, 0xf0, 0x38, 0xfc, 0x20, 0xb9]),
            (0x6001_1000, 0x1000_9178) | (0x6011_1000, 0x1000_f3b0) =>
                (Read, &[0x80, 0xb5, 0x84, 0xb0, 0x03, 0x90, 0x02, 0x91, 0x01, 0x92]),
            (0x6001_1000, 0x1000_9194) =>
                (Write, &[0x80, 0xb5, 0x84, 0xb0, 0x03, 0x90, 0x02, 0x91, 0x01, 0x92]),
            _ => return None,
        };
        let start = self.periph.xip.flash_offset(pc - 0x1000_0000);
        if self.bus.flash.data.get(start..start + signature.len()) != Some(signature) {
            return None;
        }
        let regs = &mut self.cpu.regs;
        let Some(return_pc) = (regs.lr & 1 != 0).then_some(regs.lr & !1) else { return None };
        let r0 = regs.get_reg(0);
        let r1 = regs.get_reg(1);
        let r2 = regs.get_reg(2);
        let offset = r0.checked_sub(mmu::map::SRAM_BASE).map(|n| n as usize);
        let status = match call {
            Ioctl if r0 == 1 => {
                let target = r1.checked_sub(mmu::map::SRAM_BASE).map(|n| n as usize);
                if let Some(out) = target.and_then(|i| self.bus.sram.data.get_mut(i..i + 8)) {
                    out.copy_from_slice(&u64::from(card.sector_count()).to_le_bytes());
                    0
                } else {
                    255
                }
            }
            Ready => 0,
            Read => {
                let length = (r2 as usize).checked_mul(512);
                let out = offset.zip(length).and_then(|(i, n)| self.bus.sram.data.get_mut(i..i.saturating_add(n)));
                if out.is_some_and(|out| card.read(r1, out)) { 0 } else { 255 }
            }
            _ => 255, // Read-only card.
        };
        regs.set_reg(0, status);
        regs.pc = return_pc;
        self.cpu.finish_execution(12, &mut self.periph);
        Some(StepResult::Ok(12))
    }

    /// Une instruction exacte, comme le pas a pas du debogueur l'attend : les
    /// attentes reconnues sont interpretees, voir `sauter_une_attente`.
    pub fn step(&mut self) -> StepResult {
        self.pas(false)
    }

    /// Comme `step`, mais une attente reconnue passe d'un coup, comme dans
    /// `run_frame` : pour les outils et les tests qui avancent pas a pas.
    pub fn step_ou_attendre(&mut self) -> StepResult {
        self.pas(true)
    }

    fn pas(&mut self, attentes: bool) -> StepResult {
        // Meme raison que dans run_frame : le drapeau est teste ici, l'appel
        // n'a lieu que le jour ou il y a vraiment un reveil a appliquer.
        if self.periph.snsys.reveil_demande && self.reveil_materiel() {
            return StepResult::Ok(1);
        }
        if let Some(result) = self.step_my_lab_card() {
            return result;
        }
        if attentes {
            self.actualiser_attente_te();
        }
        if attentes && self.attente_possible() {
            let sautes = self.sauter_une_attente();
            if sautes != 0 {
                return StepResult::Ok(sautes);
            }
        }
        self.cpu.step(&mut self.bus, &mut self.periph)
    }

    /// Active ou coupe les sondes UART sans toucher au transport.
    pub fn regler_diagnostic_uart(&mut self, actif: bool) {
        if actif && !self.diagnostic_uart_actif {
            self.trace_refus = None;
            self.anneau_appels.fill(0);
            self.curseur_anneau = 0;
            self.dernier_lr = self.cpu.regs.lr;
        }
        self.diagnostic_uart_actif = actif;
        self.periph.uart.diagnostic_actif = actif;
        if !actif {
            self.periph.uart.refus_emis = false;
        }
    }

    /// Applique le reveil materiel quand il y en a un a appliquer.
    ///
    /// La veille profonde n'a pas de sortie logicielle : le firmware programme
    /// son echeance en `0x45000230`, s'endort, et c'est le bloc d'horloge qui
    /// rallume le coeur. Le firmware retrouve ensuite la raison du reveil dans
    /// le statut `0x45000234`, qu'on a pose en meme temps.
    fn reveil_materiel(&mut self) -> bool {
        if !self.periph.snsys.reveil_demande {
            return false;
        }
        self.periph.snsys.reveil_demande = false;
        if !self.en_veille_profonde() {
            return false;
        }
        self.reset();
        self.is_running = true;
        true
    }

    /// Releve ce que la console faisait au moment ou elle a refuse un paquet.
    fn relever_le_refus(&mut self) -> TraceRefus {
        let mut registres = [0u32; 8];
        for (i, r) in registres.iter_mut().enumerate() {
            *r = self.cpu.regs.get_reg(i as u8);
        }
        let sp = self.cpu.regs.get_sp();
        let mut retours = Vec::new();
        for k in 0..48u32 {
            let v = self.bus.read_u32(sp + k * 4, &mut self.periph, &self.cpu.nvic);
            // Une adresse de retour est impaire, le bit de pouce etant pose, et
            // tombe dans la memoire de programme ou dans la fenetre XIP.
            let cible = v & !1;
            if v & 1 == 1
                && ((0x100..0x10000).contains(&cible)
                    || (0x1000_0000..0x1010_0000).contains(&cible))
            {
                retours.push(cible);
            }
        }
        retours.truncate(10);
        // L'anneau est relu dans l'ordre chronologique, du plus ancien au plus
        // recent, en sautant les cases jamais ecrites.
        let n = self.anneau_appels.len();
        let mut chemin: Vec<u32> = Vec::with_capacity(n);
        for k in 0..n {
            let v = self.anneau_appels[(self.curseur_anneau + k) % n];
            if v != 0 && chemin.last() != Some(&v) {
                chemin.push(v);
            }
        }
        if chemin.len() > 40 {
            chemin = chemin.split_off(chemin.len() - 40);
        }
        TraceRefus {
            chemin,
            pc: self.cpu.regs.pc,
            lr: self.cpu.regs.lr,
            sp,
            registres,
            retours,
        }
    }

    pub fn run_frame(&mut self) -> StepResult {
        if !self.is_running {
            return StepResult::Halt;
        }

        // Sans point d'arret pose, il n'y a rien a chercher. La table est une
        // table de hachage : l'interroger a chaque instruction coutait un
        // hachage complet par pas, soit plus cher que le decodage lui meme, et
        // pour rien la quasi totalite du temps. La sonde de vitesse passait a
        // cote, elle appelle step sans passer par ici.
        let poses = !self.breakpoints.is_empty();

        let par_trame = self.instructions_per_frame;
        let mut executed = 0;
        self.actualiser_attente_te();
        // Les suites d'instructions sans controle ne servent que hors des cas
        // qui demandent de regarder chaque pas : points d'arret, carte MyLab,
        // diagnostic du lien serie. `CAPYBARA_PAS_A_PAS` les coupe, pour
        // comparer avec le chemin d'une instruction a la fois.
        let d_affilee =
            self.d_affilee && !poses && self.my_lab_card.is_none() && !self.diagnostic_uart_actif;
        // Adresses ou la boucle doit reprendre la main : la sortie console, et
        // les tetes de boucle de l'attente du TE.
        let mut guettes = [Self::SORTIE_CONSOLE, u32::MAX, u32::MAX, u32::MAX];
        if let Some(a) = self.attente_te {
            guettes[1] = a.tete_tant_que_haut;
            guettes[2] = a.tetes_tant_que_bas[0];
            guettes[3] = a.tetes_tant_que_bas[1];
        }
        while executed < par_trame {
            if d_affilee
                && !self.periph.snsys.reveil_demande
                && !self.cpu.nvic.reset_requested
                && !self.cpu.is_halted
                && !self.attente_possible()
            {
                let (n, fin) = self.cpu.executer_d_affilee(
                    &mut self.bus,
                    &mut self.periph,
                    par_trame - executed,
                    &guettes,
                );
                executed += n;
                match fin {
                    None => {
                        // Meme releve qu'apres un pas : la derniere instruction
                        // est peut-etre celle qui a emis le refus.
                        if n != 0 && self.periph.uart.refus_emis {
                            self.periph.uart.refus_emis = false;
                            if self.trace_refus.is_none() {
                                self.trace_refus = Some(self.relever_le_refus());
                            }
                        }
                        if n != 0 {
                            continue;
                        }
                        // Rien d'execute : l'instruction suivante demande le
                        // chemin complet, ci-dessous.
                    }
                    Some((StepResult::Breakpoint, pc)) => {
                        self.is_running = false;
                        self.last_stop = Some(StopReason::Breakpoint(pc));
                        return StepResult::Breakpoint;
                    }
                    Some((StepResult::Halt, pc)) => {
                        self.is_running = false;
                        self.last_stop = Some(StopReason::Halted(pc));
                        return StepResult::Halt;
                    }
                    Some((StepResult::Undefined(op), pc)) => {
                        self.is_running = false;
                        self.last_stop = Some(StopReason::Undefined { pc, opcode: op as u32 });
                        return StepResult::Undefined(op);
                    }
                    Some((StepResult::Ok(_), _)) => unreachable!(),
                }
            }
            let pc = self.cpu.regs.pc;
            if poses && self.breakpoints.contains(&pc) {
                self.is_running = false;
                self.last_stop = Some(StopReason::Breakpoint(pc));
                return StepResult::Breakpoint;
            }
            if pc == Self::SORTIE_CONSOLE {
                let c = (self.cpu.regs.get_reg(0) & 0xFF) as u8;
                if c == 10 || (0x20..0x7F).contains(&c) {
                    self.console.push(c as char);
                }
                // Le journal ne sert qu'au diagnostic : on borne sa taille.
                if self.console.len() > 8000 {
                    let reste = self.console.split_off(self.console.len() - 4000);
                    self.console = reste;
                }
            }

            // Le drapeau est teste ici plutot que dans l'appel : un reveil
            // materiel arrive une fois par mise en veille, l'appel de fonction
            // arrivait a chaque instruction.
            if self.periph.snsys.reveil_demande && self.reveil_materiel() {
                executed += 1;
                continue;
            }
            if self.my_lab_card.is_some() && self.step_my_lab_card().is_some() {
                executed += 1;
                continue;
            }
            // Le temps passe dans une attente compte comme les instructions
            // qu'il remplace, a deux cycles l'une : une trame de run_frame
            // couvre ainsi le meme temps de console qu'avant, et l'interface
            // comme le lien serie restent servis au meme rythme.
            if self.attente_possible() {
                let sautes = self.sauter_une_attente();
                if sautes != 0 {
                    executed += (sautes / 2).max(1);
                    continue;
                }
            }
            let lien_ouvert =
                self.diagnostic_uart_actif && self.periph.uart.ctrl & 0x41 == 0x41;
            match self.cpu.step(&mut self.bus, &mut self.periph) {
                StepResult::Ok(_) => {
                    executed += 1;
                    // Seuls les appels sont retenus, reconnus au registre de
                    // lien qui vient de changer. Garder toutes les ruptures de
                    // flot remplissait l'anneau avec la seule boucle d'emission,
                    // qui saute des milliers de fois sur place.
                    if lien_ouvert && self.trace_refus.is_none() {
                        let lr = self.cpu.regs.lr;
                        if lr != self.dernier_lr {
                            self.dernier_lr = lr;
                            let entree = self.cpu.regs.pc;
                            // Les fonctions d'aide du formatage vivent tout en
                            // bas de la memoire de programme et sont appelees
                            // une fois par caractere. Les retenir saturait
                            // l'anneau et masquait ce qui precede.
                            if entree >= 0x2000 {
                                let n = self.anneau_appels.len();
                                self.anneau_appels[self.curseur_anneau] = entree;
                                self.curseur_anneau = (self.curseur_anneau + 1) % n;
                            }
                        }
                    }
                    // Le contexte d'un refus se fige ici, au pas suivant celui
                    // qui l'a emis. Attendre la fin de la trame le perdrait :
                    // vingt mille instructions plus loin, la pile a change.
                    if self.periph.uart.refus_emis {
                        self.periph.uart.refus_emis = false;
                        if self.trace_refus.is_none() {
                            self.trace_refus = Some(self.relever_le_refus());
                        }
                    }
                }
                StepResult::Breakpoint => {
                    self.is_running = false;
                    self.last_stop = Some(StopReason::Breakpoint(pc));
                    return StepResult::Breakpoint;
                }
                StepResult::Halt => {
                    self.is_running = false;
                    self.last_stop = Some(StopReason::Halted(pc));
                    return StepResult::Halt;
                }
                // Une instruction non decodee fausse tout ce qui suit. On s'arrete
                // au lieu de continuer sur un etat de registres devenu faux.
                StepResult::Undefined(op) => {
                    self.is_running = false;
                    self.last_stop = Some(StopReason::Undefined { pc, opcode: op as u32 });
                    return StepResult::Undefined(op);
                }
            }
        }

        // L'afficheur n'est plus recopie depuis la SRAM : il recoit les trames
        // que le controleur de transferts lui pousse, comme sur la console.
        StepResult::Ok(executed)
    }

    /// Charge un dump et prepare le demarrage du vrai firmware.
    /// Adresses des deux pages de sauvegarde, principale puis copie.
    pub const PAGES_SAUVEGARDE: [usize; 2] = [0xEFE000, 0xEFF000];
    /// Longueur d'une page de sauvegarde, en-tete compris.
    pub const TAILLE_PAGE_SAUVEGARDE: usize = 0x1000;
    /// Polynome de la somme de controle des pages de sauvegarde, celui que le
    /// firmware programme dans l'accelerateur en 0x1000569E.
    pub const POLYNOME_SAUVEGARDE: u16 = 0xA001;
    /// Drapeau de pile faible, bit 3 du premier octet de l'etat sauvegarde.
    ///
    /// Le firmware le lit en 0x10030E54, imprime
    /// "** LOW BATTERY FLAG DETECTED **" et passe a l'etat 111, qui affiche
    /// "remplacez la pile" puis eteint la console. Le dump d'origine porte ce
    /// drapeau : la console etait en fin de pile au moment de l'extraction.
    pub const DRAPEAU_PILE_FAIBLE: u8 = 1 << 3;

    /// Somme de controle d'une page de sauvegarde, sur ses 0xFFC octets utiles.
    fn somme_sauvegarde(&self, page: usize) -> u16 {
        let mut crc: u16 = 0;
        for i in 4..Self::TAILLE_PAGE_SAUVEGARDE {
            crc ^= self.bus.flash.read_u8(page + i) as u16;
            for _ in 0..8 {
                crc = if crc & 1 != 0 {
                    (crc >> 1) ^ Self::POLYNOME_SAUVEGARDE
                } else {
                    crc >> 1
                };
            }
        }
        crc
    }

    /// Efface le drapeau de pile faible des deux pages de sauvegarde et remet
    /// leur en-tete d'accord avec le contenu.
    ///
    /// C'est l'equivalent exact du geste physique : sans cela le firmware
    /// affiche son message de pile a remplacer et s'eteint, quel que soit le
    /// reste du modele.
    pub fn remplacer_la_pile(&mut self) {
        for page in Self::PAGES_SAUVEGARDE {
            let etat = self.bus.flash.read_u8(page + 4);
            if etat & Self::DRAPEAU_PILE_FAIBLE == 0 {
                continue;
            }
            self.bus.flash.write_u8(page + 4, etat & !Self::DRAPEAU_PILE_FAIBLE);
            let somme = self.somme_sauvegarde(page);
            self.bus.flash.write_u8(page, (somme & 0xFF) as u8);
            self.bus.flash.write_u8(page + 1, (somme >> 8) as u8);
            let complement = !somme;
            self.bus.flash.write_u8(page + 2, (complement & 0xFF) as u8);
            self.bus.flash.write_u8(page + 3, (complement >> 8) as u8);
        }
    }

    /// Instruction qui appelle la sortie caractere du printf de debug, avec le
    /// caractere dans r0.
    pub const SORTIE_CONSOLE: u32 = 0x0000_1070;

    /// Drapeau pose par le firmware tant qu'un son joue, teste par son moteur
    /// en `0x1007922C` avant de faire quoi que ce soit.
    ///
    /// Adresse relevee sur Water. Elle ne vaut pas pour toutes les editions :
    /// voir `decalage_son`, qui la corrige.
    pub const SON_EN_COURS: u32 = 0x1801_4284;

    /// Deplacement du bloc du moteur audio par rapport a l'adresse relevee sur
    /// Water.
    ///
    /// Jade Forest range ce bloc huit octets plus loin. Mesure faite en lisant
    /// la memoire sur deux etats muets, un menu et l'ecran d'accueil :
    ///
    /// ```text
    ///   0x18014280  00 00 00 00 | 70 8a 00 00 | 01 01 01 00
    ///                80 81 82 83   84 85 86 87   88 89 8a 8b
    /// ```
    ///
    /// `0x18014284` y vaut `0x70` puis `0x03` alors que la console est muette,
    /// et change de valeur : ce n'est pas un booleen, c'est autre chose. Huit
    /// octets plus loin tout retombe juste, `0x1801428A` a 1 pour le moteur
    /// pret et `0x1801428C` a 0 pour le silence.
    ///
    /// Sans cette correction le modele lisait une adresse qui n'est pas le
    /// drapeau, la trouvait non nulle en permanence, et tenait une voix pour
    /// active sans arret : c'est le bourdonnement de quarante secondes en tete
    /// des sons de Jade Forest.
    ///
    /// L'edition se reconnait au nom du fichier, comme la coque : rien dans
    /// l'image ne la nomme. Une edition inconnue garde l'adresse de Water.
    pub fn decalage_son(edition: Edition) -> u32 {
        match edition {
            Edition::JadeForest => 8,
            _ => 0,
        }
    }

    /// L'adresse du drapeau pour l'edition chargee.
    pub fn adresse_son_en_cours(&self) -> u32 {
        Self::SON_EN_COURS + Self::decalage_son(self.edition)
    }
    /// Tableau des voix du moteur audio, huit entrees de 0x34 octets.
    ///
    /// L'allocation, en `0x10022BE2`, indexe ce tableau par le type de son.
    /// Une voix porte l'horloge du coeur en tete, son compte de rechargement
    /// en `+4`, un temoin d'activite en `+8` et son volume en `+0xC`. Le compte
    /// n'est pas une frequence : voir `BASE_DE_TEMPS_AUDIO`.
    /// Base relevee sur Water. Elle sert de repere et de repli ; la base reelle
    /// est cherchee en memoire, voir `localiser_les_voix`.
    pub const VOIX_AUDIO: u32 = 0x1801_C820;
    pub const TAILLE_VOIX: u32 = 0x34;
    pub const NOMBRE_VOIX: u32 = 8;

    /// Base de temps du generateur de notes, en hertz.
    ///
    /// Le champ `+4` d'une voix n'est pas une frequence, c'est un compte de
    /// rechargement : la hauteur vaut cette base divisee par lui. Trois choses
    /// le montrent, et la premiere suffit.
    ///
    /// Les valeurs relevees sur des notes reelles, 4545, 1911, 1516, 1351, 955,
    /// 758 et 568, ne tombent sur la gamme temperee que prises ainsi, a trois
    /// cents pres : Mi3, Sol4, Si4, Do#5, Sol5, Si5 et Mi6. Lues comme des
    /// hertz elles en sont toutes a quarante deux cents, presque un quart de
    /// ton, et un firmware ne compose pas faux de facon aussi reguliere.
    ///
    /// La hauteur etant l'inverse du compte, le contour de chaque melodie
    /// s'inverse : une suite qui monte dans le tableau descend a l'oreille.
    /// C'est ce qui faisait entendre les melodies a l'envers.
    ///
    /// L'octave, elle, ne se deduit pas de la gamme : doubler ou diviser par
    /// deux garde toutes les notes justes. Elle a ete calee a l'oreille contre
    /// la console posee a cote, et donne 750 000. Ce chiffre est le plus
    /// naturel des deux pour du materiel : c'est 96 MHz divises par 64, donc
    /// une base de 1,5 MHz, puis par deux parce qu'un timer en carre bascule sa
    /// sortie a chaque comparaison et met donc deux comparaisons par periode.
    /// Le son de validation vaut alors Do#5 puis Sol4.
    pub const BASE_DE_TEMPS_AUDIO: f32 = 750_000.0;

    /// Hauteur d'une voix, en hertz, a partir du compte range dans son champ.
    ///
    /// Rend zero hors de la bande audible : c'est alors une voix au repos ou un
    /// champ mal lu, pas une note.
    pub fn hauteur_de_voix(compte: u32) -> f32 {
        if compte == 0 {
            return 0.0;
        }
        let hz = Self::BASE_DE_TEMPS_AUDIO / compte as f32;
        if (20.0..=12_000.0).contains(&hz) {
            hz
        } else {
            0.0
        }
    }

    /// Horloge du coeur, en tete de chaque entree de voix. C'est elle qui
    /// signe le tableau.
    const HORLOGE_VOIX: u32 = 0x05B8_D800;

    /// Vrai quand le firmware est en train de jouer un son.
    pub fn son_en_cours(&self) -> bool {
        if let Some(note) = self.note_programme() { return note > 0.0; }
        self.lire_sram_u8(self.adresse_son_en_cours()) != 0
    }

    /// Use the programmed PWM whenever the guest has configured its period.
    /// Factory voice addresses vary between ROM revisions; the hardware does
    /// not. A configured but disabled timer means silence, even if stale voice
    /// data remains in SRAM. Older ROMs without PWM retain the voice fallback.
    pub fn note_programme(&self) -> Option<f32> {
        let custom_vectors = self.last_report.as_ref().is_some_and(|report| {
            self.bus.pram.read_u32(0) != report.entry_sp
                || self.bus.pram.read_u32(4) != report.entry_pc
        });
        let regs = &self.periph.timers.buzzer_regs;
        let pwm_configured = regs[0x24 / 4] > 0
            && regs[0x18 / 4] > 0 && regs[0x18 / 4] < regs[0x24 / 4];
        if pwm_configured || custom_vectors || self.bus.pram.read_u32(0x140) == 0x444C4546 {
            Some(self.periph.timers.buzzer_frequency())
        } else { None }
    }

    /// Cherche le tableau des voix en memoire vive et retient ses adresses.
    ///
    /// Une entree porte l'horloge du coeur en tete. On releve toutes les
    /// adresses qui la portent, puis on garde le plus gros groupe aligne sur le
    /// pas d'une entree : une valeur isolee qui vaut l'horloge par hasard ne
    /// fait pas un tableau. A appeler pendant qu'un son joue, et a chaque
    /// nouveau son : au silence le tableau peut n'avoir jamais ete rempli, et
    /// le firmware peut le reallouer ailleurs entre deux sons.
    pub fn localiser_les_voix(&mut self) {
        let d = &self.bus.sram.data;
        let mut candidats: Vec<u32> = Vec::new();
        let mut o = 0usize;
        while o + 16 <= d.len() {
            if u32::from_le_bytes([d[o], d[o + 1], d[o + 2], d[o + 3]]) == Self::HORLOGE_VOIX {
                candidats.push(0x1800_0000 + o as u32);
            }
            o += 4;
        }
        if candidats.is_empty() {
            return;
        }
        let mut meilleur: Vec<u32> = Vec::new();
        for &a in &candidats {
            let groupe: Vec<u32> = candidats
                .iter()
                .copied()
                .filter(|&b| (b.max(a) - b.min(a)) % Self::TAILLE_VOIX == 0)
                .collect();
            if groupe.len() > meilleur.len() {
                meilleur = groupe;
            }
        }
        self.voix = meilleur;
    }

    /// Frequence de la note en cours, zero au silence.
    ///
    /// Version sans allocation de `voix_audio`, appelee tres souvent pour
    /// suivre la melodie note par note au lieu de l'echantillonner a la cadence
    /// de l'interface, bien trop grossiere : une melodie dure cent cinquante
    /// millisecondes et l'interface ne rend que soixante images par seconde.
    pub fn note_courante(&self) -> f32 {
        if let Some(note) = self.note_programme() { return note; }
        if !self.son_en_cours() {
            return 0.0;
        }
        for &base in &self.voix {
            // L'entree doit toujours porter l'horloge : le firmware reutilise
            // sa memoire, et une adresse reperee peut avoir change de nature.
            if self.lire_sram_u32(base) != Self::HORLOGE_VOIX {
                continue;
            }
            if self.lire_sram_u8(base + 8) == 0 {
                continue;
            }
            let hauteur = Self::hauteur_de_voix(self.lire_sram_u32(base + 4));
            if hauteur > 0.0 && self.lire_sram_u32(base + 0xC) > 0 {
                return hauteur;
            }
        }
        0.0
    }

    /// Frequences et volumes des voix actives, telles que le firmware les a
    /// calculees.
    ///
    /// Le buzzer de la console est un signal carre : reproduire ces frequences
    /// rend donc le vrai son, sans avoir a modeliser le peripherique de sortie,
    /// que le firmware n'atteint pas dans le modele actuel.
    pub fn voix_audio(&self) -> Vec<(f32, f32)> {
        if let Some(note) = self.note_programme() {
            return if note > 0.0 { vec![(note, 1.0)] } else { Vec::new() };
        }
        if !self.son_en_cours() {
            return Vec::new();
        }
        self.voix
            .iter()
            .filter_map(|&base| {
                if self.lire_sram_u32(base) != Self::HORLOGE_VOIX {
                    return None;
                }
                // L'octet en `+8` distingue la voix qui joue de celles qui
                // gardent seulement leur derniere valeur : le tableau reste
                // rempli au silence, seule celle la est en cours.
                if self.lire_sram_u8(base + 8) == 0 {
                    return None;
                }
                let hauteur = Self::hauteur_de_voix(self.lire_sram_u32(base + 4));
                let volume = self.lire_sram_u32(base + 0xC);
                if hauteur > 0.0 && volume > 0 {
                    Some((hauteur, (volume.min(100) as f32) / 100.0))
                } else {
                    None
                }
            })
            .collect()
    }

    fn lire_sram_u8(&self, adresse: u32) -> u8 {
        self.bus
            .sram
            .data
            .get((adresse - 0x1800_0000) as usize)
            .copied()
            .unwrap_or(0)
    }

    fn lire_sram_u32(&self, adresse: u32) -> u32 {
        let o = (adresse - 0x1800_0000) as usize;
        let d = &self.bus.sram.data;
        if o + 4 > d.len() {
            return 0;
        }
        u32::from_le_bytes([d[o], d[o + 1], d[o + 2], d[o + 3]])
    }

    /// Boutons de la console, avec l'identifiant que le firmware leur donne :
    /// port dans les bits hauts, broche dans les quatre bits bas.
    pub const BOUTON_MOLETTE: u32 = 0x08;
    pub const BOUTON_A: u32 = 0x09;
    pub const BOUTON_C: u32 = 0x0A;
    pub const BOUTON_B: u32 = 0x0B;
    pub const ENCODEUR_1: u32 = 0x20;
    pub const ENCODEUR_2: u32 = 0x21;

    /// Translate the frontend's Paradise button IDs for the My Lab board.
    fn input_pin(&self, id: u32) -> u32 {
        if !self.periph.display.my_lab {
            return id;
        }
        match id {
            Self::BOUTON_A => 0x1f,
            Self::BOUTON_B => 0x1e,
            Self::BOUTON_C => 0x1d,
            _ => id,
        }
    }

    /// Port correspondant a un identifiant de broche, s'il est modelise.
    fn port_de(&mut self, id: u32) -> Option<&mut crate::emulator::peripherals::GpioPort> {
        match id >> 4 {
            0 => Some(&mut self.periph.port0),
            1 => Some(&mut self.periph.port1),
            2 => Some(&mut self.periph.port2),
            _ => None,
        }
    }

    /// Sleep is requested by hardware registers, never by an address range:
    /// the old Water sleep-loop addresses contain ordinary GPIO code in
    /// Tropical, where a held key otherwise reset the CPU during every boot.
    pub fn en_veille_profonde(&self) -> bool {
        self.periph.pmu.deep_sleep_active
            || self.periph.snsys.power_down_active()
    }

    /// Reveille le coeur par une entree utilisateur et indique si un reveil a
    /// effectivement ete applique.
    pub fn reveiller_par_broche(&mut self) -> bool {
        if !self.en_veille_profonde() {
            return false;
        }
        self.periph.snsys.declencher_reveil();
        self.periph.pmu.declencher_reveil_broche();
        // Le controleur d'alimentation vient de quitter l'etat profond. Il ne
        // faut donc pas repasser par reveil_materiel, dont le test de sommeil
        // serait maintenant faux sur les editions garees hors de la boucle
        // historique.
        self.periph.snsys.reveil_demande = false;
        self.reset();
        self.is_running = true;
        true
    }

    /// Vrai quand la broche est tiree bas, donc le bouton enfonce.
    ///
    /// C'est ce que l'habillage regarde pour animer un bouton : peu importe
    /// que l'appui vienne du clavier, de la souris, de l'ecran ou du
    /// navigateur, la broche dit la verite.
    pub fn broche_basse(&self, id: u32) -> bool {
        let id = self.input_pin(id);
        let masque = 1u32 << (id & 0xF);
        let port = match id >> 4 {
            0 => &self.periph.port0,
            1 => &self.periph.port1,
            2 => &self.periph.port2,
            _ => return false,
        };
        port.entrees & masque == 0
    }

    /// Tire une broche vers le bas, ce que fait un appui.
    ///
    /// Les entrees sont a resistance de tirage : au repos elles se lisent
    /// hautes, un appui les tire bas. C'est la convention que le firmware
    /// attend, verifiee sur les broches 0x20 et 0x21 de l'encodeur.
    ///
    /// En veille profonde, l'appui ne tire pas seulement la broche : il rallume
    /// la console. La memoire vive est effacee par le demarrage du firmware,
    /// mais la sauvegarde est en flash et l'horloge continue de tourner, donc
    /// la partie reprend la ou elle en etait.
    pub fn appuyer(&mut self, id: u32) {
        let id = self.input_pin(id);
        if self.reveiller_par_broche() {
            return;
        }
        let broche = id & 0xF;
        if let Some(port) = self.port_de(id) {
            port.appuyer(broche);
        }
    }

    /// Relache une broche, qui remonte par sa resistance de tirage.
    pub fn relacher(&mut self, id: u32) {
        let id = self.input_pin(id);
        let broche = id & 0xF;
        if let Some(port) = self.port_de(id) {
            port.relacher(broche);
        }
    }

    pub fn load_firmware_file<P: AsRef<Path>>(&mut self, path: P) -> Result<LoadReport, String> {
        let p = path.as_ref();
        let report = FirmwareLoader::load_flash_dump(&mut self.bus, p, self.device_key)?;
        self.cpu.oublier_le_cache();

        self.firmware_path = Some(p.to_string_lossy().to_string());
        // Le firmware peut relire la cle dans les fusibles, comme sur la puce.
        self.periph.fuses.device_key = self.device_key;
        self.bus.mmio_trace.clear();
        self.bus.mmio_trace.enabled = true;

        // L'image chargee sert de fond aux instantanes.
        self.bus.flash.figer_reference();
        // L'empreinte range les sauvegardes par dump : les cinq editions n'ont
        // ni les memes ressources ni la meme disposition, leurs parties ne se
        // melangent pas.
        self.empreinte = Some(sauvegarde::empreinte(p, &self.bus.flash.reference));
        self.edition = Edition::depuis_le_nom(p);
        self.sauvegarde_active = None;
        self.revision_ecrite = self.bus.flash.revision;

        // Le tableau des voix est propre a une edition : celui de la
        // precedente ne veut plus rien dire ici.
        self.voix.clear();
        // Ne pas laisser l'image de l'edition precedente visible pendant le
        // demarrage de la nouvelle.
        use crate::emulator::peripherals::DisplayController;
        // Identify the My Lab firmware by the entry of its XIP AES driver.
        // This region is in cleartext and survives filename and save changes.
        const MY_LAB_DRIVER: &[u8] = &[0x81, 0xb0, 0x49, 0xf2, 0x04, 0x00, 0xc4, 0xf2,
            0x02, 0x00, 0x00, 0x68, 0x18, 0xb1, 0xff, 0xe7];
        let my_lab = self.bus.flash.data.get(0x11000..0x11000 + MY_LAB_DRIVER.len()) == Some(MY_LAB_DRIVER)
            && self.bus.flash.data.get(0x19D100..0x19D108) != Some(b"PXMLABP1");
        use crate::emulator::peripherals::gpio_port::{TE_PIN, TE_DEMI_PERIODE};
        self.periph.port1.periodique = Some((if my_lab { 12 } else { TE_PIN }, TE_DEMI_PERIODE));
        self.periph.display = if my_lab {
            DisplayController::for_my_lab()
        } else {
            DisplayController::default()
        };
        self.reset();
        // Cherchee dans l'image dechiffree. Les tetes de boucle sont placees
        // au premier pas, une fois la base XIP connue.
        self.attente_te_decalage = attente_te::chercher(&self.bus.flash.data);
        self.attente_te = None;
        self.is_running = report.bootable;
        // L'afficheur n'est plus recopie depuis la SRAM : il recoit les trames
        // que le controleur de transferts lui pousse, comme sur la console.
        self.last_report = Some(report.clone());
        Ok(report)
    }

    pub fn get_disassembly_window(&mut self, count: usize) -> Vec<DisassembledInst> {
        self.get_disassembly_at(self.cpu.regs.pc, count)
    }

    pub fn get_disassembly_at(&mut self, start_addr: u32, count: usize) -> Vec<DisassembledInst> {
        let mut list = Vec::new();
        let mut cur_pc = start_addr;

        for _ in 0..count {
            let w1 = self.bus.read_u16(cur_pc, &mut self.periph, &self.cpu.nvic);
            let w2 = self.bus.read_u16(cur_pc + 2, &mut self.periph, &self.cpu.nvic);
            let inst = Disassembler::disassemble(cur_pc, &[w1, w2]);
            let advance = if inst.is_32bit { 4 } else { 2 };
            list.push(inst);
            cur_pc = cur_pc.wrapping_add(advance);
        }

        list
    }
}
