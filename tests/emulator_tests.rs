use capybara::emulator::cpu::registers::Registers;
use capybara::emulator::cpu::thumb16::{StepResult, Thumb16};
use capybara::emulator::cpu::thumb32::Thumb32;
use capybara::emulator::cpu::Nvic;
use capybara::emulator::mmu::{map, periph, MemoryBus};
use capybara::emulator::peripherals::Peripherals;
use capybara::emulator::Machine;

#[test]
fn negative_pc_relative_loads_use_the_full_immediate() {
    let mut regs = Registers::default();
    let mut bus = MemoryBus::default();
    let mut p = Peripherals::default();
    let mut nvic = Nvic::default();
    regs.pc = 0xE0E; // instruction at 0xE0A; align architectural PC to 0xE0C
    regs.r[12] = 0xDEAD_BEEF; // must not be used as an offset register
    bus.write_u32(0xAF0, 0x9CB4, &mut p, &mut nvic);
    assert!(matches!(Thumb32::execute(0xF85F, 0x231C,
        &mut regs, &mut bus, &mut p, &mut nvic), StepResult::Ok(_)));
    assert_eq!(regs.r[2], 0x9CB4);
    // The literal's immediate may have bit 11 set too.
    bus.write_u32(0x50C, 0x1234_ABCD, &mut p, &mut nvic);
    Thumb32::execute(0xF85F, 0x2900, &mut regs, &mut bus, &mut p, &mut nvic);
    assert_eq!(regs.r[2], 0x1234_ABCD);
}

#[test]
fn paramix_audio_uses_pwm_and_ignores_reused_factory_sram() {
    let mut m = Machine::new();
    m.bus.pram.data[0x140..0x144].copy_from_slice(b"FELD");
    let address = m.adresse_son_en_cours();
    m.bus.write_u8(address, 1, &mut m.periph, &mut m.cpu.nvic);
    assert!(!m.son_en_cours());
    assert_eq!(m.note_courante(), 0.0);
    assert!(m.voix_audio().is_empty());
    for (off, value) in [(0x24, 72000), (0x18, 69750), (0x34, 0x100001), (0, 1)] {
        m.bus.write_u32(0x40007000 + off, value, &mut m.periph, &mut m.cpu.nvic);
    }
    assert_eq!(m.note_courante(), 1000.0);
    assert!(m.son_en_cours());
    m.bus.write_u32(0x40007034, 0, &mut m.periph, &mut m.cpu.nvic);
    assert_eq!(m.note_courante(), 0.0);
    assert!(m.voix_audio().is_empty());
}

#[test]
fn paramix_code_at_factory_sleep_addresses_does_not_trigger_a_reset() {
    let mut m = Machine::new();
    m.bus.pram.data[0x140..0x144].copy_from_slice(b"FELD");
    m.cpu.regs.pc = 0x23E0;
    assert!(!m.en_veille_profonde());
    m.appuyer(Machine::BOUTON_C);
    assert_eq!(m.cpu.regs.pc, 0x23E0);
    assert!(m.broche_basse(Machine::BOUTON_C));
}

#[test]
fn wake_resets_nvic_and_uses_the_reset_vectors() {
    let mut m = Machine::new();
    m.bus.pram.data[..4].copy_from_slice(&0x1801E000u32.to_le_bytes());
    m.bus.pram.data[4..8].copy_from_slice(&0x101u32.to_le_bytes());
    m.cpu.nvic.vtor = 0x800;
    m.cpu.nvic.iser[0] = 0xFFFF;
    m.cpu.nvic.ispr[0] = 0xFFFF;
    m.cpu.nvic.systick_pending = true;
    m.cpu.regs.primask = 1;
    m.periph.pmu.deep_sleep_active = true;
    m.appuyer(Machine::BOUTON_A);
    assert_eq!(m.cpu.regs.pc, 0x100);
    assert_eq!(m.cpu.regs.msp, 0x1801E000);
    assert_eq!(m.cpu.regs.primask, 0);
    assert_eq!(m.cpu.nvic.iser, [0;8]);
    assert_eq!(m.cpu.nvic.ispr, [0;8]);
    assert!(!m.cpu.nvic.systick_pending);
    assert!(!m.en_veille_profonde());
}

#[test]
fn power_down_register_wakes_outside_the_legacy_sleep_loop() {
    let mut m = Machine::new();
    m.bus.pram.data[..4].copy_from_slice(&0x1801E000u32.to_le_bytes());
    m.bus.pram.data[4..8].copy_from_slice(&0x101u32.to_le_bytes());
    m.cpu.regs.pc = 0x6000; // different firmware build, different sleep routine
    m.bus.write_u32(0x45000300, 1, &mut m.periph, &mut m.cpu.nvic);
    assert!(m.en_veille_profonde());
    m.appuyer(Machine::BOUTON_B);
    assert_eq!(m.cpu.regs.pc, 0x100);
    assert!(!m.en_veille_profonde());
    assert_eq!(m.periph.pmu.status & 0x40, 0x40);
}

#[test]
fn implicit_thumb_flags_are_preserved_through_an_it_block() {
    let mut m = Machine::new();
    // CMP r0,#0; ITTT NE; MOVNE r1,#0; ADDNE r2,#1; MOVNE r3,#2.
    // The zero result in r1 must not change the remaining NE conditions.
    for (i, opcode) in [0x2800u16, 0xBF1E, 0x2100, 0x3201, 0x2302].iter().enumerate() {
        m.bus.pram.data[0x100 + i * 2..0x102 + i * 2].copy_from_slice(&opcode.to_le_bytes());
    }
    m.cpu.regs.pc = 0x100;
    m.cpu.regs.r[0] = 1;
    for _ in 0..5 { assert!(matches!(m.step(), StepResult::Ok(_))); }
    assert_eq!(m.cpu.regs.r[1..4], [0, 1, 2]);
    assert!(!m.cpu.regs.flag_z());
    assert_eq!(m.cpu.regs.itstate, 0);
}

#[test]
fn paramix_direct_spi_draws_a_rectangle_without_dma() {
    let mut m = Machine::new();
    // P0.5 is the LCD command/data output, driven via the bit-band alias.
    m.bus.write_u32(0x4001_8004, 1 << 5, &mut m.periph, &mut m.cpu.nvic);
    let dc = 0x4230_0014;
    for (command, params) in [
        (0x2A, vec![0, 2, 0, 3]),
        (0x2B, vec![0, 1, 0, 2]),
        (0x2C, vec![0xF8, 0, 0x07, 0xE0, 0, 0x1F, 0xFF, 0xFF]),
    ] {
        m.bus.write_u32(dc, 0, &mut m.periph, &mut m.cpu.nvic);
        m.bus.write_u32(0x4000_E01C, command, &mut m.periph, &mut m.cpu.nvic);
        m.bus.write_u32(dc, 1, &mut m.periph, &mut m.cpu.nvic);
        for byte in params {
            m.bus.write_u32(0x4000_E01C, byte, &mut m.periph, &mut m.cpu.nvic);
        }
    }
    assert_eq!(&m.periph.display.vram[..2], &[0xF800, 0x07E0]);
    assert_eq!(&m.periph.display.vram[128..130], &[0x001F, 0xFFFF]);
    assert_eq!(m.periph.display.trames, 1);
    // Unrelated display configuration must keep the factory polling behavior.
    assert_eq!(m.bus.read_u32(0x4000_E00C, &mut m.periph, &m.cpu.nvic), 0);
}

#[test]
fn aircr_requires_the_write_key() {
    let mut nvic = Nvic::default();
    for value in [4, 0xFA05_0004, 0x1234_0704] {
        nvic.write_reg(0xE000_ED0C, value);
        assert!(!nvic.reset_requested);
        assert_eq!(nvic.read_reg(0xE000_ED0C), 0xFA05_0000);
    }
    nvic.write_reg(0xE000_ED0C, 0x05FA_0300);
    assert_eq!(nvic.read_reg(0xE000_ED0C), 0xFA05_0300);
    assert!(!nvic.reset_requested);
    nvic.write_reg(0xE000_ED0C, 0x05FA_0304);
    assert!(nvic.reset_requested);
}

#[test]
fn paramix_reset_boots_replaced_pram_and_preserves_ram() {
    let mut machine = Machine::new();
    let mut image = vec![0; 0x200];
    image[0..4].copy_from_slice(&0x1801_E000u32.to_le_bytes());
    image[4..8].copy_from_slice(&0x101u32.to_le_bytes());
    image[0x100..0x102].copy_from_slice(&0x225Au16.to_le_bytes()); // MOVS r2,#90
    image[0x102..0x104].copy_from_slice(&0xE7FEu16.to_le_bytes()); // B .
    image[0x180..0x182].copy_from_slice(&0x6001u16.to_le_bytes()); // STR r1,[r0]
    image[0x182..0x184].copy_from_slice(&0xE7FEu16.to_le_bytes()); // wait for reset
    machine.bus.pram.load(&image);
    machine.cpu.regs.pc = 0x180;
    machine.cpu.regs.set_reg(0, 0xE000_ED0C);
    machine.cpu.regs.set_reg(1, 0x05FA_0004);
    machine.cpu.regs.primask = 1;
    machine.cpu.nvic.vtor = 0x800;
    machine.cpu.nvic.iser[0] = 1;
    machine.cpu.nvic.ispr[0] = 1;
    machine.cpu.nvic.syst_csr = 7;
    machine.cpu.cycles = 100;
    machine.periph.snsys.secondes = 123;
    machine.bus.write_u32(0x1800_0100, 0x1234_5678,
        &mut machine.periph, &mut machine.cpu.nvic);
    machine.bus.write_u32(0x2000_0FFC, 0x5258_4D50,
        &mut machine.periph, &mut machine.cpu.nvic);

    assert!(matches!(machine.step(), StepResult::Ok(_)));
    assert!(machine.cpu.nvic.reset_requested);
    assert!(matches!(machine.step(), StepResult::Ok(_)));
    assert_eq!(machine.cpu.regs.pc, 0x100);
    assert_eq!(machine.cpu.regs.msp, 0x1801_E000);
    assert_eq!(machine.cpu.regs.primask, 0);
    assert_eq!(machine.cpu.nvic.vtor, 0);
    assert_eq!(machine.cpu.nvic.iser, [0; 8]);
    assert_eq!(machine.cpu.nvic.ispr, [0; 8]);
    assert_eq!(machine.cpu.nvic.syst_csr, 0);
    assert!(!machine.cpu.nvic.reset_requested);
    assert!(machine.cpu.cycles > 100);
    assert_eq!(machine.periph.snsys.secondes, 123);
    assert_eq!(machine.bus.read_u32(0x1800_0100,
        &mut machine.periph, &machine.cpu.nvic), 0x1234_5678);
    assert_eq!(machine.bus.read_u32(0x2000_0FFC,
        &mut machine.periph, &machine.cpu.nvic), 0x5258_4D50);
    assert_eq!(&machine.bus.pram.data[..image.len()], image.as_slice());
    assert!(machine.bus.pram.data[image.len()..].iter().all(|b| *b == 0));
    assert!(matches!(machine.step(), StepResult::Ok(_)));
    assert_eq!(machine.cpu.regs.get_reg(2), 90);
}

/// Dump de la console de l'auteur, absent du depot. Les tests qui en dependent
/// sont neutres quand il n'est pas la.
const REAL_DUMP: &str = r"%SONIX_DUMPS%\Tamagotchi_Paradise_Earth_MX25L12835F.bin";
/// Water est la seule edition qui imprime sa console de debug pendant le boot.
/// C'est donc elle qui rend visible le rejet du fabricant de flash.
const REAL_DUMP_WATER: &str = r"%SONIX_DUMPS%\Tamagotchi_Paradise_Water_MX25L12835F.bin";
const REAL_DEVICE_KEY: u32 = 0x0000_0000;
const REAL_ENTRY_SP: u32 = 0x1801_EE38;
const REAL_ENTRY_PC: u32 = 0x0000_02F5;

#[test]
fn machine_sans_firmware_ne_tourne_pas() {
    let machine = Machine::new();
    assert!(
        !machine.is_running,
        "rien ne doit s'executer sans dump charge"
    );
    assert!(!machine.bus.pram.loaded);
    assert!(machine.last_report.is_none());
}

#[test]
fn test_thumb16_mov_and_add() {
    let mut regs = Registers::default();
    let mut bus = MemoryBus::default();
    let mut periph = Peripherals::default();
    let mut nvic = Nvic::default();

    // MOVS r0, #42
    assert!(matches!(
        Thumb16::execute(0x202A, &mut regs, &mut bus, &mut periph, &mut nvic),
        StepResult::Ok(_)
    ));
    assert_eq!(regs.get_reg(0), 42);
    assert!(!regs.flag_z());
    assert!(!regs.flag_n());

    // ADDS r0, #8
    assert!(matches!(
        Thumb16::execute(0x3008, &mut regs, &mut bus, &mut periph, &mut nvic),
        StepResult::Ok(_)
    ));
    assert_eq!(regs.get_reg(0), 50);
}

#[test]
fn test_thumb32_movw_movt() {
    let mut regs = Registers::default();
    let mut bus = MemoryBus::default();
    let mut periph = Peripherals::default();
    let mut nvic = Nvic::default();

    Thumb32::execute(0xF244, 0x1100, &mut regs, &mut bus, &mut periph, &mut nvic);
    assert_eq!(regs.get_reg(1), 0x0000_4100);
    Thumb32::execute(0xF2C4, 0x5100, &mut regs, &mut bus, &mut periph, &mut nvic);
    assert_eq!(regs.get_reg(1), 0x4500_4100);
}

#[test]
fn str_word_immediate_ecrit_32_bits_pas_un_octet() {
    let mut regs = Registers::default();
    let mut bus = MemoryBus::default();
    let mut periph = Peripherals::default();
    let mut nvic = Nvic::default();

    // STR r1, [r2, #0] = 0x6011. Le flag octet est le bit 12, pas le bit 13.
    regs.set_reg(1, 0xA55A_0000);
    regs.set_reg(2, map::SRAM_BASE);
    assert!(matches!(
        Thumb16::execute(0x6011, &mut regs, &mut bus, &mut periph, &mut nvic),
        StepResult::Ok(_)
    ));
    assert_eq!(
        bus.read_u32(map::SRAM_BASE, &mut periph, &nvic),
        0xA55A_0000
    );
}

#[test]
fn orr_immediat_32_bits_positionne_le_bit_demande() {
    let mut regs = Registers::default();
    let mut bus = MemoryBus::default();
    let mut periph = Peripherals::default();
    let mut nvic = Nvic::default();

    // ORR r0, r0, #0x10 = 0xF040 0x0010. Devait positionner le bit 4 de r0.
    Thumb32::execute(0xF040, 0x0010, &mut regs, &mut bus, &mut periph, &mut nvic);
    assert_eq!(regs.get_reg(0), 0x10);

    // ADD r0, r0, #1 = 0xF100 0x0001 (op=8).
    Thumb32::execute(0xF100, 0x0001, &mut regs, &mut bus, &mut periph, &mut nvic);
    assert_eq!(regs.get_reg(0), 0x11);

    // BIC r1, r1, #0x10 = 0xF021 0x0110 (op=1).
    regs.set_reg(1, 0xFFFF_FFFF);
    Thumb32::execute(0xF021, 0x0110, &mut regs, &mut bus, &mut periph, &mut nvic);
    assert_eq!(regs.get_reg(1), 0xFFFF_FFEF);
}

#[test]
fn mov_immediat_32_bits_rn_zero_ne_lit_pas_pc() {
    let mut regs = Registers::default();
    let mut bus = MemoryBus::default();
    let mut periph = Peripherals::default();
    let mut nvic = Nvic::default();

    regs.pc = 0x0000_8A68;
    // MOV r1, #0x45000000 = ORR r1, 0xF, #imm = 0xF04F 0x418A.
    // ThumbExpandImm(0x48A) = ROR(0x8A, 9) = 0x45000000.
    Thumb32::execute(0xF04F, 0x418A, &mut regs, &mut bus, &mut periph, &mut nvic);
    assert_eq!(regs.get_reg(1), 0x4500_0000);
}

#[test]
fn cbz_et_cbnz_visent_la_bonne_adresse() {
    let mut regs = Registers::default();
    let mut bus = MemoryBus::default();
    let mut periph = Peripherals::default();
    let mut nvic = Nvic::default();

    // CBNZ r0, +8 = 0xB920. Le PC architectural vaut adresse + 4, or step()
    // n'a avance que de 2 : la cible vaut adresse + 4 + 8, pas + 2 + 8.
    regs.pc = 0x1002; // adresse 0x1000, step() a deja ajoute 2.
    regs.set_reg(0, 1);
    Thumb16::execute(0xB920, &mut regs, &mut bus, &mut periph, &mut nvic);
    assert_eq!(regs.pc, 0x100C);

    // CBZ r0, +8 = 0xB120, pris quand r0 est nul.
    regs.pc = 0x1002;
    regs.set_reg(0, 0);
    Thumb16::execute(0xB120, &mut regs, &mut bus, &mut periph, &mut nvic);
    assert_eq!(regs.pc, 0x100C);

    // Non pris : le PC ne bouge pas.
    regs.pc = 0x1002;
    regs.set_reg(0, 0);
    Thumb16::execute(0xB920, &mut regs, &mut bus, &mut periph, &mut nvic);
    assert_eq!(regs.pc, 0x1002);
}

#[test]
fn tbb_et_tbh_branchent_via_la_table() {
    let mut regs = Registers::default();
    let mut bus = MemoryBus::default();
    let mut periph = Peripherals::default();
    let mut nvic = Nvic::default();

    // TBB [PC, R1] a l'adresse 0x1000 : le PC architectural vaut 0x1004.
    regs.pc = 0x1004;
    regs.set_reg(1, 4);
    bus.write_u32(0x1008, 0x0C, &mut periph, &mut nvic); // octet de table 0x0C
    Thumb32::execute(0xE8DF, 0xF001, &mut regs, &mut bus, &mut periph, &mut nvic);
    assert_eq!(regs.pc, 0x1004 + 2 * 0x0C);

    // TBH [PC, R1, LSL#1] : bit 4 du second demi-mot = 1, demi-mot a PC + 2*Rm.
    regs.pc = 0x1004;
    regs.set_reg(1, 2);
    bus.write_u32(0x1008, 0x0005, &mut periph, &mut nvic); // demi-mot de table 5
    Thumb32::execute(0xE8DF, 0xF011, &mut regs, &mut bus, &mut periph, &mut nvic);
    assert_eq!(regs.pc, 0x1004 + 2 * 5);
}

#[test]
fn alu_32_bits_forme_registre_additionne_et_soustrait() {
    let mut regs = Registers::default();
    let mut bus = MemoryBus::default();
    let mut periph = Peripherals::default();
    let mut nvic = Nvic::default();

    regs.set_reg(0, 0x20);
    regs.set_reg(1, 0x0F);
    // Le champ d'operation tient sur 4 bits, comme la forme immediat.
    // ADD.W r0, r0, r1 : op = 1000, donc w1 = 0xEB00.
    Thumb32::execute(0xEB00, 0x0001, &mut regs, &mut bus, &mut periph, &mut nvic);
    assert_eq!(regs.get_reg(0), 0x2F);

    // SUB.W r0, r0, r1 : op = 1101, donc w1 = 0xEBA0.
    Thumb32::execute(0xEBA0, 0x0001, &mut regs, &mut bus, &mut periph, &mut nvic);
    assert_eq!(regs.get_reg(0), 0x20);

    // MOV.W r2, r1 : op = 0010 avec Rn = PC, donc w1 = 0xEA4F.
    // Cette forme s'executait en SUB avec l'ancien decodage sur 3 bits.
    Thumb32::execute(0xEA4F, 0x0201, &mut regs, &mut bus, &mut periph, &mut nvic);
    assert_eq!(regs.get_reg(2), 0x0F);

    // ORR.W r3, r0, r1 : op = 0010 avec un Rn reel.
    Thumb32::execute(0xEA40, 0x0301, &mut regs, &mut bus, &mut periph, &mut nvic);
    assert_eq!(regs.get_reg(3), 0x2F);
}

#[test]
fn ldr_word_immediate_lit_32_bits_pas_un_octet() {
    let mut regs = Registers::default();
    let mut bus = MemoryBus::default();
    let mut periph = Peripherals::default();
    let mut nvic = Nvic::default();

    // LDR r1, [r1, #0] = 0x6809.
    bus.write_u32(map::SRAM_BASE, 0xDEAD_BEEF, &mut periph, &mut nvic);
    regs.set_reg(1, map::SRAM_BASE);
    assert!(matches!(
        Thumb16::execute(0x6809, &mut regs, &mut bus, &mut periph, &mut nvic),
        StepResult::Ok(_)
    ));
    assert_eq!(regs.get_reg(1), 0xDEAD_BEEF);
}

// -- Carte memoire, datasheet SNC7340 V1.7 section 4 --

#[test]
fn la_pram_est_mappee_a_zero_et_pas_la_rom() {
    let mut bus = MemoryBus::default();
    let mut periph = Peripherals::default();
    let nvic = Nvic::default();

    bus.pram.write_u8(0, 0xAB);
    assert_eq!(bus.read_u8(0, &mut periph, &nvic), 0xAB);
}

#[test]
fn sram_et_mailbox_aux_adresses_du_datasheet() {
    let mut bus = MemoryBus::default();
    let mut periph = Peripherals::default();
    let mut nvic = Nvic::default();

    bus.write_u32(map::SRAM_BASE, 0xDEAD_BEEF, &mut periph, &mut nvic);
    assert_eq!(
        bus.read_u32(map::SRAM_BASE, &mut periph, &nvic),
        0xDEAD_BEEF
    );
    // Le sommet de pile du vrai firmware doit tomber dans la SRAM.
    assert!((map::SRAM_BASE..=map::SRAM_END).contains(&REAL_ENTRY_SP));

    bus.write_u32(map::MAILBOX_BASE, 0x1234_5678, &mut periph, &mut nvic);
    assert_eq!(
        bus.read_u32(map::MAILBOX_BASE, &mut periph, &nvic),
        0x1234_5678
    );
    // La mailbox ne fait que 4 Ko, elle ne deborde pas sur la suite.
    assert_eq!(
        map::MAILBOX_END - map::MAILBOX_BASE + 1,
        map::MAILBOX_SIZE as u32
    );
}

#[test]
fn les_deux_fenetres_flash_voient_le_meme_octet() {
    let mut bus = MemoryBus::default();
    let mut periph = Peripherals::default();
    let nvic = Nvic::default();

    bus.flash.write_u8(0x11000, 0x5A);
    assert_eq!(
        bus.read_u8(map::ICACHE_BASE + 0x11000, &mut periph, &nvic),
        0x5A
    );
    assert_eq!(
        bus.read_u8(map::FLASH_BASE + 0x11000, &mut periph, &nvic),
        0x5A
    );
}

#[test]
fn les_fusibles_exposent_la_device_key() {
    let mut bus = MemoryBus::default();
    let mut periph = Peripherals::default();
    let nvic = Nvic::default();

    periph.fuses.device_key = Some(REAL_DEVICE_KEY);
    // FEUSE3 porte le mot complet, FEUSE2 seulement les 16 bits de poids fort.
    assert_eq!(
        bus.read_u32(periph::FUSES + 0x3c, &mut periph, &nvic),
        REAL_DEVICE_KEY
    );
    assert_eq!(
        bus.read_u32(periph::FUSES + 0x38, &mut periph, &nvic),
        REAL_DEVICE_KEY & 0xFFFF_0000
    );
}

#[test]
fn test_sonix_sys0_osc_ctrl_hide_bit() {
    let mut machine = Machine::new();
    assert!(!machine.bus.boot_rom.is_hidden);
    machine.bus.write_u32(
        periph::SYSCTRL0,
        0x08,
        &mut machine.periph,
        &mut machine.cpu.nvic,
    );
    assert!(machine.bus.boot_rom.is_hidden);
}

#[test]
fn test_uart_console_capture() {
    let mut uart = capybara::emulator::peripherals::UartController::new();
    uart.write_reg(0x00, b'X' as u32);
    assert!(uart.console_history.is_empty());

    uart.diagnostic_actif = true;
    for c in b"HI!" {
        uart.write_reg(0x00, *c as u32);
    }
    assert_eq!(uart.console_history, "HI!");
}

#[test]
fn test_gpio_buttons_and_dial() {
    let mut machine = Machine::new();

    let initial = machine
        .bus
        .read_u32(periph::GPIO0, &mut machine.periph, &machine.cpu.nvic);
    assert_eq!(initial, 0xFFFF_FFFF);

    machine.periph.gpio.set_button_a(true);
    let pressed = machine
        .bus
        .read_u32(periph::GPIO0, &mut machine.periph, &machine.cpu.nvic);
    assert_eq!(pressed & 1, 0);

    machine.periph.gpio.step_dial(3);
    let dial = machine
        .bus
        .read_u32(periph::GPIO0 + 4, &mut machine.periph, &machine.cpu.nvic);
    assert_eq!(dial, 3);
}

#[test]
fn un_registre_non_mappe_est_trace_et_pas_avale() {
    let mut machine = Machine::new();
    machine.bus.mmio_trace.enabled = true;

    // SPI1 n'est pas encore modelise : l'acces doit laisser une trace.
    machine.bus.write_u32(
        periph::SPI1 + 8,
        0x42,
        &mut machine.periph,
        &mut machine.cpu.nvic,
    );
    machine
        .bus
        .read_u32(periph::SPI1 + 8, &mut machine.periph, &machine.cpu.nvic);

    let stat = machine
        .bus
        .mmio_trace
        .unknown
        .get(&(periph::SPI1 + 8))
        .copied();
    let stat = stat.expect("l'acces aurait du etre enregistre");
    assert_eq!(stat.writes, 1);
    assert_eq!(stat.reads, 1);
    assert_eq!(stat.last_write, 0x42);

    let hot = machine.bus.mmio_trace.hottest(1);
    assert_eq!(
        hot[0].1, "SPI1",
        "le registre doit etre attribue a son peripherique"
    );
}

// -- Chargement --

/// Construit un dump minimal mais valide : load table V3 en clair, image
/// utilisateur portant une table de vecteurs.
fn dump_synthetique(entry_pc: u32, entry_sp: u32) -> Vec<u8> {
    let mut d = vec![0u8; 2 * 1024 * 1024];
    d[0..8].copy_from_slice(b"SONIXDEV");
    d[0x08..0x0c].copy_from_slice(&0u32.to_le_bytes()); // non chiffre
    d[0x10..0x14].copy_from_slice(&0x6000_1000u32.to_le_bytes());
    d[0x14..0x18].copy_from_slice(&0x0001_0000u32.to_le_bytes());
    d[0x1f8..0x1fc].copy_from_slice(&0x5a5a_0033u32.to_le_bytes());

    d[0x1000..0x1004].copy_from_slice(&entry_sp.to_le_bytes());
    d[0x1004..0x1008].copy_from_slice(&entry_pc.to_le_bytes());
    // NOP a l'adresse de reset, pour que le premier pas soit deterministe.
    let off = 0x1000 + (entry_pc & !1) as usize;
    d[off..off + 2].copy_from_slice(&0x46C0u16.to_le_bytes());
    d
}

#[test]
fn charge_une_load_table_en_clair_et_demarre() {
    let mut machine = Machine::new();
    let path = std::env::temp_dir().join("sonix_clear.bin");
    std::fs::write(&path, dump_synthetique(0x0000_0201, REAL_ENTRY_SP)).unwrap();

    let report = machine.load_firmware_file(&path).unwrap();
    let _ = std::fs::remove_file(&path);

    assert!(report.bootable);
    assert!(!report.encrypted);
    assert_eq!(report.entry_sp, REAL_ENTRY_SP);
    assert_eq!(report.entry_pc, 0x0000_0201);
    assert_eq!(machine.cpu.regs.msp, REAL_ENTRY_SP);
    assert_eq!(machine.cpu.regs.pc, 0x0000_0200);
    assert!(machine.is_running);

    let pc_avant = machine.cpu.regs.pc;
    assert!(matches!(machine.step(), StepResult::Ok(_)));
    assert_eq!(machine.cpu.regs.pc, pc_avant + 2);
}

#[test]
fn un_fichier_sans_load_table_n_est_pas_demarrable() {
    let mut machine = Machine::new();
    let path = std::env::temp_dir().join("pas_sonix.bin");
    std::fs::write(&path, vec![0xAAu8; 4096]).unwrap();

    let report = machine.load_firmware_file(&path).unwrap();
    let _ = std::fs::remove_file(&path);

    assert!(!report.bootable);
    assert!(!machine.is_running);
}

#[test]
fn dump_reel_chiffre_sans_cle_reste_inspectable() {
    let path = std::path::Path::new(REAL_DUMP);
    if !path.exists() {
        return;
    }
    // Le dump est recopie dans un dossier temporaire : un fichier <dump>.key
    // pose a cote de l'original suffirait sinon a fournir la cle et le test
    // ne testerait plus rien.
    let nu = std::env::temp_dir().join("sonix_sans_cle.bin");
    std::fs::copy(path, &nu).unwrap();
    let _ = std::fs::remove_file(nu.with_extension("bin.key"));

    let mut machine = Machine::new();
    machine.device_key = None;
    std::env::remove_var("SONIX_DEVICE_KEY");

    let report = machine.load_firmware_file(&nu).unwrap();
    let _ = std::fs::remove_file(&nu);

    assert!(report.encrypted, "le code de boot du dump reel est chiffre");
    assert!(
        !report.bootable,
        "sans cle, on ne pretend pas pouvoir demarrer"
    );
    assert!(!machine.is_running);
    // Le code XIP, lui, est en clair et reste lisible.
    assert_eq!(machine.bus.flash.read_u16(0x11000), 0xB082);
}

#[test]
fn dump_reel_avec_cle_demarre_sur_le_vrai_vecteur() {
    let path = std::path::Path::new(REAL_DUMP);
    if !path.exists() {
        return;
    }
    let mut machine = Machine::new();
    machine.device_key = Some(REAL_DEVICE_KEY);

    let report = machine.load_firmware_file(path).unwrap();
    assert!(report.encrypted);
    assert!(report.bootable);
    assert_eq!(report.entry_sp, REAL_ENTRY_SP);
    assert_eq!(report.entry_pc, REAL_ENTRY_PC);
    assert_eq!(machine.cpu.regs.pc, REAL_ENTRY_PC & !1);

    // Les vecteurs MemManage, BusFault et UsageFault du firmware reel.
    assert_eq!(machine.bus.pram.read_u32(0x10), 0x0000_0321);
    assert_eq!(machine.bus.pram.read_u32(0x14), 0x0000_0323);
    assert_eq!(machine.bus.pram.read_u32(0x18), 0x0000_0325);
}

#[test]
fn blx_registre_revient_sur_l_instruction_suivante() {
    let mut regs = Registers::default();

    // BLX r3 a l'adresse 0x1000 : step() a deja avance le PC de 2.
    regs.pc = 0x1002;
    regs.set_reg(3, 0x2001);
    Thumb16::execute(
        0x4798,
        &mut regs,
        &mut MemoryBus::default(),
        &mut Peripherals::default(),
        &mut Nvic::default(),
    );
    assert_eq!(regs.pc, 0x2000, "la cible perd le bit Thumb");
    assert_eq!(
        regs.lr, 0x1003,
        "LR doit viser l'instruction suivante, pas celle d'apres"
    );
}

#[test]
fn cmp_registre_16_bits_pose_les_drapeaux() {
    let mut regs = Registers::default();
    let mut bus = MemoryBus::default();
    let mut periph = Peripherals::default();
    let mut nvic = Nvic::default();

    // CMP r0, r1 avec deux valeurs egales : Z doit monter.
    regs.set_reg(0, 0x494E4F53);
    regs.set_reg(1, 0x494E4F53);
    Thumb16::execute(0x4288, &mut regs, &mut bus, &mut periph, &mut nvic);
    assert!(regs.flag_z(), "Z apres une comparaison egale");
    assert!(regs.flag_c(), "C apres une soustraction sans emprunt");
    assert_eq!(regs.get_reg(0), 0x494E4F53, "CMP ne range pas de resultat");

    // CMP avec r0 < r1 : Z tombe, C tombe.
    regs.set_reg(1, 0x494E4F54);
    Thumb16::execute(0x4288, &mut regs, &mut bus, &mut periph, &mut nvic);
    assert!(!regs.flag_z());
    assert!(!regs.flag_c(), "emprunt sur une soustraction negative");
}

#[test]
fn ldr_post_indexe_avance_la_base() {
    let mut regs = Registers::default();
    let mut bus = MemoryBus::default();
    let mut periph = Peripherals::default();
    let mut nvic = Nvic::default();

    bus.write_u8(0x100, 0xAB, &mut periph, &mut nvic);
    bus.write_u8(0x101, 0xCD, &mut periph, &mut nvic);

    // LDRB r6, [r0], #1 : l'acces se fait a la base, qui avance ensuite.
    regs.set_reg(0, 0x100);
    Thumb32::execute(0xF810, 0x6B01, &mut regs, &mut bus, &mut periph, &mut nvic);
    assert_eq!(regs.get_reg(6), 0xAB, "l'octet lu est celui de la base");
    assert_eq!(regs.get_reg(0), 0x101, "la base avance de 1 apres l'acces");

    Thumb32::execute(0xF810, 0x6B01, &mut regs, &mut bus, &mut periph, &mut nvic);
    assert_eq!(regs.get_reg(6), 0xCD);
    assert_eq!(regs.get_reg(0), 0x102);
}

#[test]
fn push_w_ecrit_sous_le_pointeur_de_pile() {
    let mut regs = Registers::default();
    let mut bus = MemoryBus::default();
    let mut periph = Peripherals::default();
    let mut nvic = Nvic::default();

    regs.msp = 0x1000;
    regs.set_reg(4, 0x11111111);
    regs.set_reg(5, 0x22222222);

    // PUSH.W {r4, r5} = STMDB SP!, {r4, r5}
    Thumb32::execute(0xE92D, 0x0030, &mut regs, &mut bus, &mut periph, &mut nvic);
    assert_eq!(regs.get_sp(), 0x0FF8, "la pile descend de deux mots");
    assert_eq!(bus.read_u32(0x0FF8, &mut periph, &nvic), 0x11111111);
    assert_eq!(bus.read_u32(0x0FFC, &mut periph, &nvic), 0x22222222);
}

#[test]
fn bloc_it_saute_l_instruction_quand_la_condition_est_fausse() {
    let mut machine = Machine::new();
    // IT NE puis SUBS r3, r7, r3, a executer depuis la PRAM.
    // Pas a l'adresse 0 : le coeur y voit un saut nul et s'arrete.
    machine.bus.pram.write_u8(0x100, 0x18);
    machine.bus.pram.write_u8(0x101, 0xBF); // 0xBF18 = IT NE
    machine.bus.pram.write_u8(0x102, 0xFB);
    machine.bus.pram.write_u8(0x103, 0x1A); // 0x1AFB = SUBS r3, r7, r3
    machine.cpu.regs.pc = 0x100;
    machine.cpu.regs.set_reg(3, 5);
    machine.cpu.regs.set_reg(7, 100);
    machine.cpu.regs.set_flag_z(true); // condition NE fausse

    machine.step(); // IT NE
    assert_eq!(machine.cpu.regs.itstate & 0x0F, 0x08, "le bloc IT est arme");
    machine.step(); // SUBNE, ne doit pas s'executer
    assert_eq!(
        machine.cpu.regs.get_reg(3),
        5,
        "l'instruction conditionnelle est sautee"
    );
    assert_eq!(machine.cpu.regs.itstate, 0, "le bloc IT est termine");
}

#[test]
fn multiplications_longues_et_divisions_32_bits() {
    let mut regs = Registers::default();
    let mut bus = MemoryBus::default();
    let mut periph = Peripherals::default();
    let mut nvic = Nvic::default();

    // UMULL r0, r1, r2, r3 : 0xFBA2 0x0103. Le firmware s'en sert pour diviser
    // par 1000 via le reciproque magique 0x10624DD3.
    regs.set_reg(2, 12_000_000);
    regs.set_reg(3, 0x1062_4DD3);
    Thumb32::execute(0xFBA2, 0x0103, &mut regs, &mut bus, &mut periph, &mut nvic);
    let produit = ((regs.get_reg(1) as u64) << 32) | regs.get_reg(0) as u64;
    assert_eq!(produit, 12_000_000u64 * 0x1062_4DD3u64);
    // Le decalage de 38 bits qui suit donne bien 12000 kHz.
    assert_eq!((produit >> 38) as u32, 12_000);

    // SMULL r0, r1, r2, r3 : 0xFB82 0x0103, avec un operande negatif.
    regs.set_reg(2, (-3i32) as u32);
    regs.set_reg(3, 1000);
    Thumb32::execute(0xFB82, 0x0103, &mut regs, &mut bus, &mut periph, &mut nvic);
    let signe = (((regs.get_reg(1) as u64) << 32) | regs.get_reg(0) as u64) as i64;
    assert_eq!(signe, -3000);

    // UDIV r0, r2, r3 : 0xFBB2 0xF0F3. Le champ de discrimination tient sur
    // quatre bits ; masque sur trois, cette forme etait inatteignable.
    regs.set_reg(2, 1000);
    regs.set_reg(3, 3);
    Thumb32::execute(0xFBB2, 0xF0F3, &mut regs, &mut bus, &mut periph, &mut nvic);
    assert_eq!(regs.get_reg(0), 333);

    // SDIV r0, r2, r3 : 0xFB92 0xF0F3.
    regs.set_reg(2, (-1000i32) as u32);
    regs.set_reg(3, 3);
    Thumb32::execute(0xFB92, 0xF0F3, &mut regs, &mut bus, &mut periph, &mut nvic);
    assert_eq!(regs.get_reg(0) as i32, -333);

    // Division par zero : resultat nul, pas de panique.
    regs.set_reg(3, 0);
    Thumb32::execute(0xFBB2, 0xF0F3, &mut regs, &mut bus, &mut periph, &mut nvic);
    assert_eq!(regs.get_reg(0), 0);
}

#[test]
fn la_fenetre_xip_suit_la_base_programmee() {
    let mut bus = MemoryBus::default();
    let mut periph = Peripherals::default();
    let mut nvic = Nvic::default();

    bus.flash.write_u8(0x11000, 0x42);
    bus.flash.write_u8(0x00000, 0x99);

    // Base par defaut : la fenetre montre le debut de la flash.
    assert_eq!(bus.read_u8(map::ICACHE_BASE, &mut periph, &nvic), 0x99);

    // Le firmware programme la base sur le debut de la region XIP.
    bus.write_u32(periph::XIP_CTRL + 4, 0x6001_1000, &mut periph, &mut nvic);
    bus.write_u32(periph::XIP_CTRL, 3, &mut periph, &mut nvic);
    assert_eq!(bus.read_u8(map::ICACHE_BASE, &mut periph, &nvic), 0x42);

    // C'est ce decalage qui fait tomber un saut vers 0x1006D1C4 sur le
    // prologue reel, a l'offset flash 0x11000 + 0x6D1C4.
    bus.flash.write_u8(0x11000 + 0x6D1C4, 0x7E);
    assert_eq!(
        bus.read_u8(map::ICACHE_BASE + 0x6D1C4, &mut periph, &nvic),
        0x7E
    );
}

#[test]
fn la_region_bit_band_adresse_un_bit_a_la_fois() {
    let mut bus = MemoryBus::default();
    let mut periph = Peripherals::default();
    let mut nvic = Nvic::default();

    // L'alias 0x42340000 vise l'octet 0x4001A000, bit 0 ; 0x42340004 son bit 1.
    // Le firmware scrute un statut par ce chemin, et sans lui le coeur partait
    // executer les octets de l'alias comme du code.
    assert_eq!(map::bitband_target(0x4234_0000), Some((0x4001_A000, 0)));
    assert_eq!(map::bitband_target(0x4234_0004), Some((0x4001_A000, 1)));
    assert_eq!(map::bitband_target(0x2200_0000), Some((0x2000_0000, 0)));
    // Hors des deux fenetres, aucune traduction.
    assert_eq!(map::bitband_target(0x4001_A000), None);

    // Ecrire par l'alias ne touche que le bit vise de la mailbox.
    bus.write_u32(map::MAILBOX_BASE, 0, &mut periph, &mut nvic);
    bus.write_u32(0x2200_0008, 1, &mut periph, &mut nvic); // octet 0, bit 2
    assert_eq!(
        bus.read_u32(map::MAILBOX_BASE, &mut periph, &nvic) & 0xFF,
        0b100
    );
    assert_eq!(bus.read_u32(0x2200_0008, &mut periph, &nvic), 1);
    assert_eq!(bus.read_u32(0x2200_0004, &mut periph, &nvic), 0);

    bus.write_u32(0x2200_0008, 0, &mut periph, &mut nvic);
    assert_eq!(
        bus.read_u32(map::MAILBOX_BASE, &mut periph, &nvic) & 0xFF,
        0
    );
}

#[test]
fn le_dma_du_controleur_flash_recopie_vraiment() {
    let mut bus = MemoryBus::default();
    let mut periph = Peripherals::default();
    let mut nvic = Nvic::default();

    for i in 0..64u32 {
        bus.flash
            .write_u8((0xD49000 + i) as usize, (i as u8).wrapping_mul(3));
    }

    // Sequence relevee dans le firmware : adresse flash, longueur, adresse RAM,
    // puis depart.
    let base = periph::FLASH_CTL;
    bus.write_u32(base + 0x10C, 0x60D4_9000, &mut periph, &mut nvic);
    bus.write_u32(base + 0x104, 64, &mut periph, &mut nvic);
    bus.write_u32(base + 0x100, map::SRAM_BASE + 0x100, &mut periph, &mut nvic);
    // Bit de direction pose pour aller de la flash vers la memoire, puis depart.
    bus.write_u32(base + 0x108, 2, &mut periph, &mut nvic);
    bus.write_u32(base + 0x108, 3, &mut periph, &mut nvic);

    for i in 0..64u32 {
        let attendu = (i as u8).wrapping_mul(3);
        let obtenu = bus.read_u8(map::SRAM_BASE + 0x100 + i, &mut periph, &nvic);
        assert_eq!(obtenu, attendu, "octet {} du transfert", i);
    }
    // Le bit de depart est retombe, le transfert est termine.
    assert_eq!(bus.read_u32(base + 0x108, &mut periph, &nvic) & 1, 0);
}

#[test]
fn le_modele_herite_saradc_sur_0x4000a000_leve_son_bit_6() {
    let mut bus = MemoryBus::default();
    let mut periph = Peripherals::default();
    let mut nvic = Nvic::default();

    // Ce test eprouve le modele SarAdc herite, pose sur 0x4000A000. Cette page
    // est en realite UART0, etabli par la meme mesure que UART1 en 0x4000B000 ;
    // le modele y est laisse tel quel, en attendant qu'une mesure tranche. Le
    // bit 6 de +0x14, lu "fin de conversion" ici, est le TEMT de l'UART reel :
    // cette coincidence explique que rien n'ait proteste jusqu'au routage de
    // 0x4000B000 vers l'UART.
    assert_eq!(
        bus.read_u32(periph::SAR_ADC0 + 0x14, &mut periph, &nvic) & 0x40,
        0
    );

    // Une ecriture sur +0x00, puis la lecture du bit 6 pose, comme le modele
    // l'a toujours decrit pour son "canal".
    bus.write_u32(periph::SAR_ADC0, 3, &mut periph, &mut nvic);
    let statut = bus.read_u32(periph::SAR_ADC0 + 0x14, &mut periph, &nvic);
    assert_ne!(statut << 25 & 0x8000_0000, 0, "le bit 6 doit etre pose");
}

#[test]
fn decalages_par_registre_et_extensions() {
    let mut regs = Registers::default();
    let mut bus = MemoryBus::default();
    let mut periph = Peripherals::default();
    let mut nvic = Nvic::default();

    // LSL.W r2, r0, r1 : 0xFA00 0xF201, la forme du set_bit du firmware.
    regs.set_reg(0, 1);
    regs.set_reg(1, 12);
    Thumb32::execute(0xFA00, 0xF201, &mut regs, &mut bus, &mut periph, &mut nvic);
    assert_eq!(regs.get_reg(2), 1 << 12);

    // Un decalage de 32 ou plus vide le resultat, la ou l'operateur Rust panique.
    regs.set_reg(1, 40);
    Thumb32::execute(0xFA00, 0xF201, &mut regs, &mut bus, &mut periph, &mut nvic);
    assert_eq!(regs.get_reg(2), 0);

    // ASR.W conserve le signe : 0xFA40 0xF201.
    regs.set_reg(0, 0xFFFF_FF00);
    regs.set_reg(1, 4);
    Thumb32::execute(0xFA40, 0xF201, &mut regs, &mut bus, &mut periph, &mut nvic);
    assert_eq!(regs.get_reg(2), 0xFFFF_FFF0);

    // UXTB r2, r0 : 0xFA5F 0xF280.
    regs.set_reg(0, 0xDEAD_BE95);
    Thumb32::execute(0xFA5F, 0xF280, &mut regs, &mut bus, &mut periph, &mut nvic);
    assert_eq!(regs.get_reg(2), 0x95);
    // SXTB r2, r0 : 0xFA4F 0xF280, le bit de signe est propage.
    Thumb32::execute(0xFA4F, 0xF280, &mut regs, &mut bus, &mut periph, &mut nvic);
    assert_eq!(regs.get_reg(2), 0xFFFF_FF95);
}

#[test]
fn bfc_efface_le_champ_au_lieu_d_extraire() {
    let mut regs = Registers::default();
    let mut bus = MemoryBus::default();
    let mut periph = Peripherals::default();
    let mut nvic = Nvic::default();

    // BFC r4, #0, #3 = 0xF36F 0x0402, l'alignement de pile du handler SysTick.
    // Decode en SBFX, il mettait r4 a zero, donc SP a zero.
    regs.set_reg(4, 0x1801_EE3F);
    Thumb32::execute(0xF36F, 0x0402, &mut regs, &mut bus, &mut periph, &mut nvic);
    assert_eq!(regs.get_reg(4), 0x1801_EE38);

    // UBFX r0, r0, #4, #3 : extraction non signee des bits 6:4.
    regs.set_reg(0, 0b0101_0000);
    Thumb32::execute(0xF3C0, 0x1002, &mut regs, &mut bus, &mut periph, &mut nvic);
    assert_eq!(regs.get_reg(0), 0b101);

    // BFI r0, r1, #4, #4 : insertion de quatre bits a partir du rang 4.
    regs.set_reg(0, 0xFFFF_FF0F);
    regs.set_reg(1, 0xA);
    Thumb32::execute(0xF361, 0x1007, &mut regs, &mut bus, &mut periph, &mut nvic);
    assert_eq!(regs.get_reg(0), 0xFFFF_FFAF);
}

#[test]
fn ldrd_et_strd_transferent_deux_registres() {
    let mut regs = Registers::default();
    let mut bus = MemoryBus::default();
    let mut periph = Peripherals::default();
    let mut nvic = Nvic::default();

    regs.set_reg(4, map::SRAM_BASE);
    regs.set_reg(2, 0x1111_2222);
    regs.set_reg(1, 0x3333_4444);
    // STRD r2, r1, [r4, #4] = 0xE9C4 0x2101.
    Thumb32::execute(0xE9C4, 0x2101, &mut regs, &mut bus, &mut periph, &mut nvic);
    assert_eq!(
        bus.read_u32(map::SRAM_BASE + 4, &mut periph, &nvic),
        0x1111_2222
    );
    assert_eq!(
        bus.read_u32(map::SRAM_BASE + 8, &mut periph, &nvic),
        0x3333_4444
    );

    // LDRD r5, r6, [r4, #4] = 0xE9D4 0x5601.
    Thumb32::execute(0xE9D4, 0x5601, &mut regs, &mut bus, &mut periph, &mut nvic);
    assert_eq!(regs.get_reg(5), 0x1111_2222);
    assert_eq!(regs.get_reg(6), 0x3333_4444);
}

#[test]
fn lire_r15_rend_le_pc_architectural() {
    let mut regs = Registers::default();
    let mut bus = MemoryBus::default();
    let mut periph = Peripherals::default();
    let mut nvic = Nvic::default();

    // ADD r3, pc = 0x447B, a l'adresse 0x1058 : step() a deja ajoute 2, le PC
    // architectural vaut 0x105C. Deux octets manquants suffisaient a faire
    // pointer un pointeur de fonction sur le BX lr de la fonction precedente.
    regs.pc = 0x105A;
    regs.set_reg(3, 0x1000);
    Thumb16::execute(0x447B, &mut regs, &mut bus, &mut periph, &mut nvic);
    assert_eq!(regs.get_reg(3), 0x105C + 0x1000);
}

#[test]
fn le_retour_d_exception_restaure_le_contexte() {
    use capybara::emulator::Mode;

    let mut machine = Machine::new();
    machine.bus.pram.load(&[0u8; 256]);
    machine.cpu.regs.msp = map::SRAM_BASE + 0x1000;
    machine.cpu.regs.pc = 0x200;
    machine.cpu.regs.set_reg(0, 0xAAAA_AAAA);

    let sp_avant = machine.cpu.regs.get_sp();
    // SysTick actif, interruption armee, compteur a bout.
    machine.cpu.nvic.syst_csr = 0b11;
    machine.cpu.nvic.syst_rvr = 1;
    machine.cpu.nvic.syst_cvr = 0;
    machine.cpu.nvic.systick_pending = true;

    machine.step();
    assert_eq!(machine.cpu.regs.mode, Mode::Handler);
    assert_eq!(
        machine.cpu.regs.lr, 0xFFFF_FFF9,
        "EXC_RETURN attendu dans LR"
    );
    assert_eq!(machine.cpu.regs.get_sp(), sp_avant - 32);

    // Le coeur doit reconnaitre EXC_RETURN et depiler, pas s'arreter.
    machine.cpu.regs.pc = 0xFFFF_FFF9;
    machine.step();
    assert_eq!(machine.cpu.regs.mode, Mode::Thread);
    assert_eq!(machine.cpu.regs.get_sp(), sp_avant);
    assert_eq!(machine.cpu.regs.get_reg(0), 0xAAAA_AAAA);
    assert_eq!(machine.cpu.regs.pc, 0x200);
}

#[test]
fn l_accelerateur_calcule_le_crc_de_la_page_de_sauvegarde() {
    let path = std::path::Path::new(REAL_DUMP);
    if !path.exists() {
        return;
    }
    let mut machine = Machine::new();
    machine.device_key = Some(REAL_DEVICE_KEY);
    machine.load_firmware_file(path).unwrap();

    // Une page de sauvegarde porte sa propre somme en tete : les deux premiers
    // octets valent le CRC des 4092 suivants, et les deux d'apres son complement.
    // C'est ce controle qui rejetait la sauvegarde tant que l'accelerateur
    // rendait zero, et le firmware affichait alors la chaine de repli constructeur
    // "unsupport chip", sans rapport avec le fabricant de la flash.
    const PAGE: usize = 0xEFE000;
    let attendu = u16::from_le_bytes([
        machine.bus.flash.read_u8(PAGE),
        machine.bus.flash.read_u8(PAGE + 1),
    ]);
    let complement = u16::from_le_bytes([
        machine.bus.flash.read_u8(PAGE + 2),
        machine.bus.flash.read_u8(PAGE + 3),
    ]);
    assert_eq!(attendu, !complement, "en-tete de page coherent");

    // Recopie de la page en SRAM par le DMA du controleur de flash.
    let tampon = map::SRAM_BASE + 0x6000;
    let fc = periph::FLASH_CTL;
    let (p, n) = (&mut machine.periph, &mut machine.cpu.nvic);
    machine
        .bus
        .write_u32(fc + 0x10C, 0x6000_0000 + PAGE as u32, p, n);
    machine.bus.write_u32(fc + 0x104, 0x1000, p, n);
    machine.bus.write_u32(fc + 0x100, tampon, p, n);
    machine.bus.write_u32(fc + 0x108, 2, p, n);
    machine.bus.write_u32(fc + 0x108, 3, p, n);

    // Puis la sequence exacte de l'accelerateur, relevee dans le firmware.
    let cs = periph::CHECKSUM;
    machine.bus.write_u32(cs + 0x18, 0xA001, p, n);
    machine.bus.write_u32(cs + 0x14, 0xF0, p, n);
    machine.bus.write_u32(cs + 0x04, tampon + 4, p, n);
    machine.bus.write_u32(cs + 0x08, 0xFFC, p, n);
    machine.bus.write_u32(cs + 0x00, 0x10, p, n);

    let obtenu = machine.bus.read_u32(cs + 0x1C, p, n) as u16;
    assert_eq!(obtenu, attendu, "le CRC calcule doit valider la page");
    // Le bit de lancement doit etre retombe.
    assert_eq!(machine.bus.read_u32(cs, p, n) & 0x10, 0);
}

#[test]
fn le_firmware_reel_valide_sa_sauvegarde_et_cesse_de_se_plaindre() {
    let path = std::path::Path::new(REAL_DUMP);
    if !path.exists() {
        return;
    }
    let mut machine = Machine::new();
    machine.device_key = Some(REAL_DEVICE_KEY);
    machine.load_firmware_file(path).unwrap();

    // La boucle de formatage du printf appelle la sortie avec le caractere dans
    // r0 : l'intercepter donne la console de debug du firmware.
    const SORTIE: u32 = 0x0000_1070;
    let mut console = Vec::new();
    for _ in 0..40_000_000u64 {
        if machine.cpu.regs.pc == SORTIE {
            console.push((machine.cpu.regs.get_reg(0) & 0xFF) as u8);
        }
        if !matches!(machine.step(), StepResult::Ok(_)) {
            break;
        }
    }

    let texte = String::from_utf8_lossy(&console);
    assert!(
        !texte.contains("unsupport chip"),
        "la sauvegarde doit etre validee, console obtenue : {}",
        texte
    );
}

#[test]
fn le_controleur_rend_le_fabricant_de_la_flash_montee() {
    let mut bus = MemoryBus::default();
    let mut periph = Peripherals::default();
    let mut nvic = Nvic::default();
    let fc = periph::FLASH_CTL;

    // Sequence relevee en 0x000039C0 : poser le bit 15 de la commande, attendre
    // qu'il retombe ainsi que le bit 1, puis lire la paire d'identification.
    bus.write_u32(fc + 0x04, 1 << 15, &mut periph, &mut nvic);
    assert_eq!(
        bus.read_u32(fc + 0x04, &mut periph, &nvic) & ((1 << 15) | 2),
        0
    );
    let paire = bus.read_u32(fc + 0x18, &mut periph, &nvic);

    // Le firmware en fait `(paire & 0xFFFF) << 8` puis compare les bits 23:16 au
    // fabricant. Tout ce qui n'est ni 0xC2 ni 0xC8 le fige sans sortie.
    let identifiant = (paire & 0xFFFF) << 8;
    assert_eq!(
        (identifiant >> 16) & 0xFF,
        0xC2,
        "le fabricant doit etre Macronix, sinon le firmware boucle sur son message d'erreur"
    );
}

#[test]
fn le_firmware_reel_accepte_la_flash_et_quitte_son_identification() {
    let path = std::path::Path::new(REAL_DUMP_WATER);
    if !path.exists() {
        return;
    }
    let mut machine = Machine::new();
    machine.device_key = Some(REAL_DEVICE_KEY);
    machine.load_firmware_file(path).unwrap();

    // 0x1006A018 est la boucle d'impression sans sortie du rejet de fabricant.
    // 0x000093C8 suit l'identification dans la fonction d'initialisation :
    // l'atteindre prouve que l'appel a rendu la main.
    const BOUCLE_REJET: u32 = 0x1006_A018;
    const APRES_IDENTIFICATION: u32 = 0x0000_93C8;
    // L'identification aboutit vers 41,4 millions de pas : l'essentiel du delai
    // vient des temporisations d'initialisation qui la suivent.
    let mut passe = false;
    for _ in 0..60_000_000u64 {
        let pc = machine.cpu.regs.pc;
        assert_ne!(
            pc, BOUCLE_REJET,
            "le firmware a rejete le fabricant de la flash"
        );
        if pc == APRES_IDENTIFICATION {
            passe = true;
            break;
        }
        if !matches!(machine.step(), StepResult::Ok(_)) {
            break;
        }
    }
    assert!(
        passe,
        "l'identification de la flash doit rendre la main a l'initialisation"
    );
}

#[test]
fn le_port_relit_ses_sorties_et_le_niveau_de_ses_entrees() {
    let mut bus = MemoryBus::default();
    let mut periph = Peripherals::default();
    let mut nvic = Nvic::default();
    let p1 = periph::GPIO_PORT1;

    // Broche 5 en sortie, broche 10 en entree : c'est le brochage reel, ou la
    // broche 5 commande le CS de l'ecran et la broche 10 recoit son TE.
    bus.write_u32(p1 + 0x04, 1 << 5, &mut periph, &mut nvic);
    assert_eq!(bus.read_u32(p1 + 0x04, &mut periph, &nvic), 1 << 5);

    // Une sortie doit se relire telle qu'ecrite, sinon la lecture-modification
    // -ecriture du bit-band perd l'etat a chaque bit repositionne.
    let donnees = bus.read_u32(p1, &mut periph, &nvic) & !(1 << 5);
    bus.write_u32(p1, donnees, &mut periph, &mut nvic);
    assert_eq!(bus.read_u32(p1, &mut periph, &nvic) & (1 << 5), 0);

    // Une entree ignore le verrou de sortie et suit le niveau exterieur.
    periph.port1.entrees &= !(1 << 10);
    assert_eq!(bus.read_u32(p1, &mut periph, &nvic) & (1 << 10), 0);
    periph.port1.entrees |= 1 << 10;
    assert_ne!(bus.read_u32(p1, &mut periph, &nvic) & (1 << 10), 0);
}

#[test]
fn le_te_de_l_ecran_bat_sur_la_broche_dix_du_port_un() {
    let mut periph = Peripherals::default();
    let demi = capybara::emulator::peripherals::gpio_port::TE_DEMI_PERIODE;

    let etat = |p: &Peripherals| (p.port1.read_reg(0) >> 10) & 1;
    let depart = etat(&periph);
    let _ = periph.port1.tick(demi as u32 + 1);
    assert_ne!(
        etat(&periph),
        depart,
        "le TE doit changer d'etat a la demi-periode"
    );
    let _ = periph.port1.tick(demi as u32);
    assert_eq!(
        etat(&periph),
        depart,
        "puis revenir, sinon aucun front ne se produit"
    );
}

#[test]
fn le_front_du_te_leve_une_interruption_quand_elle_est_autorisee() {
    use capybara::emulator::peripherals::gpio_port::{TE_DEMI_PERIODE, TE_PIN};
    let mut periph = Peripherals::default();
    let demi = TE_DEMI_PERIODE as u32;

    // Sans autorisation, le front ne doit rien lever.
    let _ = periph.port1.tick(demi + 1);
    assert!(
        !periph.port1.tick(demi),
        "aucune interruption tant qu'elle n'est pas autorisee"
    );

    periph.port1.irq_enable = 1 << TE_PIN;
    let _ = periph.port1.tick(demi);
    // Le front montant suivant pose le drapeau et signale l'interruption.
    let mut leve = false;
    for _ in 0..4 {
        leve |= periph.port1.tick(demi);
    }
    assert!(
        leve,
        "le front montant du TE doit lever l'interruption du port 1"
    );
    assert_ne!(
        periph.port1.irq_status & (1 << TE_PIN),
        0,
        "le drapeau doit rester lisible"
    );

    // Le gestionnaire l'efface en ecrivant un a la meme position en 0x20.
    periph.port1.write_reg(0x20, 1 << TE_PIN);
    assert_eq!(periph.port1.irq_status & (1 << TE_PIN), 0);
}

#[test]
fn le_canal_de_transfert_recopie_puis_signale_sa_fin() {
    use capybara::emulator::peripherals::dma;
    let mut bus = MemoryBus::default();
    let mut periph = Peripherals::default();
    let mut nvic = Nvic::default();
    let canal = periph::DMA + dma::CANAL0;
    let source = map::SRAM_BASE + 0x400;
    let destination = map::SRAM_BASE + 0x800;

    // Le canal transfere des demi-mots : la source du seul transfert observe
    // n'est alignee que sur deux octets, et son compte correspond exactement a
    // une image de 128 x 128 en RGB565.
    for i in 0..8u32 {
        bus.write_u16(source + 2 * i, (0x1000 + i) as u16, &mut periph, &mut nvic);
    }

    // Sequence du pilote en 0x000044B8 : compte, destination, source, depart.
    bus.write_u32(canal + dma::COMPTE, 8, &mut periph, &mut nvic);
    bus.write_u32(
        canal + dma::DESTINATION,
        destination,
        &mut periph,
        &mut nvic,
    );
    bus.write_u32(canal + dma::SOURCE, source, &mut periph, &mut nvic);
    bus.write_u32(canal + dma::CTRL, dma::DEPART, &mut periph, &mut nvic);

    for i in 0..8u32 {
        assert_eq!(
            bus.read_u16(destination + 2 * i, &mut periph, &nvic) as u32,
            0x1000 + i,
            "le canal doit avoir recopie l'unite {}",
            i
        );
    }
    // Le bit de depart retombe, le drapeau reste lisible jusqu'a l'acquittement.
    assert_eq!(
        bus.read_u32(canal + dma::CTRL, &mut periph, &nvic) & dma::DEPART,
        0
    );
    assert_ne!(
        bus.read_u32(periph::DMA + dma::STATUS, &mut periph, &nvic) & 1,
        0
    );
    assert!(
        periph.dma.irq_a_lever,
        "la fin de transfert doit etre signalee"
    );

    bus.write_u32(periph::DMA + dma::ACQUIT, 1, &mut periph, &mut nvic);
    assert_eq!(
        bus.read_u32(periph::DMA + dma::STATUS, &mut periph, &nvic) & 1,
        0
    );
}

#[test]
fn l_immediat_modifie_replique_son_octet_au_lieu_de_le_decaler() {
    let mut regs = Registers::default();
    let mut bus = MemoryBus::default();
    let mut periph = Peripherals::default();
    let mut nvic = Nvic::default();

    // Les quatre motifs de l'architecture, quand imm12[11:10] vaut 00.
    // MOV.W r0, #imm = 0xF04F 0x0<imm3><Rd><imm8>, ici Rd = 0.
    let cas: [(u16, u16, u32); 4] = [
        (0xF04F, 0x00FF, 0x0000_00FF), // imm12[9:8] = 00
        (0xF04F, 0x10FF, 0x00FF_00FF), // 01
        (0xF04F, 0x20FF, 0xFF00_FF00), // 10
        (0xF04F, 0x30FF, 0xFFFF_FFFF), // 11
    ];
    for (w1, w2, attendu) in cas {
        Thumb32::execute(w1, w2, &mut regs, &mut bus, &mut periph, &mut nvic);
        assert_eq!(
            regs.get_reg(0),
            attendu,
            "l'immediat modifie {:#06x} doit valoir {:#010x}",
            w2,
            attendu
        );
    }

    // Consequence directe : CMP.W rX, #-1 doit voir un negatif comme negatif.
    // Le decodeur de sprites s'en sert pour distinguer une repetition d'une
    // suite litterale, et ne voyait que des repetitions.
    regs.set_reg(0, 0xFFFF_FFD1);
    Thumb32::execute(0xF1B0, 0x3FFF, &mut regs, &mut bus, &mut periph, &mut nvic);
    assert!(regs.flag_n(), "0xFFFFFFD1 compare a -1 doit rester negatif");
    assert!(!regs.flag_z());

    regs.set_reg(0, 0x0000_0017);
    Thumb32::execute(0xF1B0, 0x3FFF, &mut regs, &mut bus, &mut periph, &mut nvic);
    assert!(!regs.flag_n(), "0x17 compare a -1 doit rester positif");
}

#[test]
fn le_registre_de_configuration_de_la_flash_se_relit() {
    let mut bus = MemoryBus::default();
    let mut periph = Peripherals::default();
    let mut nvic = Nvic::default();
    let fc = periph::FLASH_CTL;

    // Au repos, le firmware attend 0x40 en 0x0000918C : Quad Enable pose et
    // aucune ecriture en cours. Son bit 0 est le temoin d'ecriture, scrute
    // apres chaque programmation.
    bus.write_u32(fc + 0x04, 1 << 14, &mut periph, &mut nvic);
    assert_eq!(bus.read_u32(fc + 0x14, &mut periph, &nvic), 0x40);

    // Sequence d'ecriture de 0x00005808 : la donnee en 0x10, puis l'ordre.
    bus.write_u32(fc + 0x10, 0x42, &mut periph, &mut nvic);
    bus.write_u32(fc + 0x04, 1 << 11, &mut periph, &mut nvic);
    bus.write_u32(fc + 0x04, 1 << 14, &mut periph, &mut nvic);
    assert_eq!(bus.read_u32(fc + 0x14, &mut periph, &nvic), 0x42);
}

#[test]
fn le_convertisseur_de_pile_rend_son_echantillon_et_enchaine() {
    use capybara::emulator::peripherals::adc_pile;
    let mut bus = MemoryBus::default();
    let mut periph = Peripherals::default();
    let mut nvic = Nvic::default();
    let adc = periph::WDT;

    // Sequence de depart relevee en 0x000051F6 a 0x000052D8.
    bus.write_u32(adc + adc_pile::CTRL, 0x8000, &mut periph, &mut nvic);
    bus.write_u32(adc + adc_pile::COMMANDE, 0x8000, &mut periph, &mut nvic);
    bus.write_u32(adc + adc_pile::COMMANDE, 0x8001, &mut periph, &mut nvic);

    // Le gestionnaire de l'IRQ 9 extrait l'echantillon par UBFX #6, #10.
    let brut = bus.read_u32(adc + adc_pile::RESULTAT, &mut periph, &nvic);
    assert_eq!(
        (brut >> adc_pile::DECALAGE_RESULTAT) & 0x3FF,
        adc_pile::PILE_PLEINE,
        "les dix bits utiles doivent commencer au rang 6"
    );
    assert!(
        periph.adc_pile.irq_a_lever,
        "le depart doit produire un premier echantillon"
    );
    periph.adc_pile.irq_a_lever = false;

    // Le firmware ne relance jamais la conversion : elle doit s'enchainer.
    assert!(
        !periph.adc_pile.tick(1),
        "aucun echantillon avant la fin de la conversion"
    );
    assert!(
        periph.adc_pile.tick(adc_pile::DUREE_CONVERSION as u32),
        "le convertisseur doit produire un echantillon a chaque duree ecoulee"
    );

    // Le bit de depart retombe, comme sur la puce.
    assert_eq!(
        bus.read_u32(adc + adc_pile::COMMANDE, &mut periph, &nvic) & adc_pile::DEPART,
        0
    );
}

#[test]
fn remplacer_la_pile_efface_le_drapeau_et_refait_la_somme() {
    // Earth et Land ont ete extraites pile faible, Water et Sky non.
    let path = std::path::Path::new(REAL_DUMP);
    if !path.exists() {
        return;
    }
    let mut machine = Machine::new();
    machine.device_key = Some(REAL_DEVICE_KEY);
    machine.load_firmware_file(path).unwrap();

    // Ce dump porte le drapeau : la console etait en fin de pile a l'extraction.
    let page = Machine::PAGES_SAUVEGARDE[0];
    assert_ne!(
        machine.bus.flash.read_u8(page + 4) & Machine::DRAPEAU_PILE_FAIBLE,
        0,
        "le dump de reference doit porter le drapeau de pile faible"
    );

    machine.remplacer_la_pile();
    for page in Machine::PAGES_SAUVEGARDE {
        assert_eq!(
            machine.bus.flash.read_u8(page + 4) & Machine::DRAPEAU_PILE_FAIBLE,
            0
        );
        // L'en-tete doit rester d'accord avec le contenu, sinon le firmware
        // rejette la page et la reformate.
        let entete = u16::from_le_bytes([
            machine.bus.flash.read_u8(page),
            machine.bus.flash.read_u8(page + 1),
        ]);
        let complement = u16::from_le_bytes([
            machine.bus.flash.read_u8(page + 2),
            machine.bus.flash.read_u8(page + 3),
        ]);
        assert_eq!(
            entete, !complement,
            "en-tete de page coherent apres correction"
        );
    }
}

#[test]
fn une_exception_prise_dans_un_bloc_it_ne_saute_pas_la_premiere_instruction() {
    let mut machine = Machine::new();
    let (p, n) = (&mut machine.periph, &mut machine.cpu.nvic);

    // Vecteur d'IRQ 0 vers un gestionnaire fictif, et pile utilisable.
    machine.bus.write_u32(0x40, 0x0000_2001, p, n);
    machine.cpu.regs.set_sp(map::SRAM_BASE + 0x1000);
    machine.cpu.regs.pc = 0x1000;

    // Le coeur est au milieu d'un bloc IT dont la condition est fausse : les
    // instructions restantes doivent etre sautees, mais seulement celles du
    // code interrompu, jamais celles du gestionnaire.
    machine.cpu.regs.itstate = 0x08; // condition EQ, une instruction restante
    machine.cpu.regs.set_flag_z(false);

    let sp_avant = machine.cpu.regs.get_sp();
    machine.cpu.nvic.iser[0] = 1;
    machine.cpu.nvic.request_irq(0);
    machine.step();

    assert_eq!(machine.cpu.regs.pc, 0x2000, "le gestionnaire doit demarrer");
    assert_eq!(
        machine.cpu.regs.itstate, 0,
        "le gestionnaire demarre hors bloc IT"
    );
    assert_eq!(
        machine.cpu.regs.get_sp(),
        sp_avant - 32,
        "le contexte doit etre empile"
    );

    // L'etat du bloc IT voyage dans le xPSR empile et revient au retour.
    let xpsr = machine.bus.read_u32(
        machine.cpu.regs.get_sp() + 28,
        &mut machine.periph,
        &machine.cpu.nvic,
    );
    assert_eq!((xpsr >> 25) & 0x3, 0, "les deux bits bas de l'etat IT");
    assert_eq!((xpsr >> 10) & 0x3F, 0x02, "les six bits hauts de l'etat IT");

    machine.cpu.regs.pc = 0xFFFF_FFF9;
    machine.step();
    assert_eq!(
        machine.cpu.regs.itstate, 0x08,
        "le bloc IT interrompu doit reprendre"
    );
}

#[test]
fn un_appui_tire_la_broche_du_bouton_vers_le_bas() {
    let mut machine = Machine::new();

    // Les entrees sont a resistance de tirage : hautes au repos, basses sous
    // l'appui. Le firmware designe ses broches par port dans les bits hauts et
    // broche dans les quatre bits bas.
    let lire = |m: &Machine, id: u32| -> u32 {
        let port = match id >> 4 {
            0 => &m.periph.port0,
            1 => &m.periph.port1,
            _ => &m.periph.port2,
        };
        (port.read_reg(0) >> (id & 0xF)) & 1
    };

    for bouton in [
        Machine::BOUTON_MOLETTE,
        Machine::BOUTON_A,
        Machine::BOUTON_B,
        Machine::BOUTON_C,
        Machine::ENCODEUR_1,
        Machine::ENCODEUR_2,
    ] {
        assert_eq!(
            lire(&machine, bouton),
            1,
            "broche {:#x} haute au repos",
            bouton
        );
        machine.appuyer(bouton);
        assert_eq!(
            lire(&machine, bouton),
            0,
            "broche {:#x} basse sous l'appui",
            bouton
        );
        machine.relacher(bouton);
        assert_eq!(
            lire(&machine, bouton),
            1,
            "broche {:#x} remonte au relachement",
            bouton
        );
    }

    // Un appui ne doit pas deborder sur les broches voisines.
    machine.appuyer(Machine::BOUTON_A);
    assert_eq!(lire(&machine, Machine::BOUTON_C), 1);
    assert_eq!(lire(&machine, Machine::BOUTON_B), 1);
}

#[test]
fn le_firmware_reel_pousse_des_trames_vers_le_panneau() {
    let path = std::path::Path::new(REAL_DUMP_WATER);
    if !path.exists() {
        return;
    }
    let mut machine = Machine::new();
    machine.device_key = Some(REAL_DEVICE_KEY);
    machine.load_firmware_file(path).unwrap();
    machine.remplacer_la_pile();
    machine.instructions_per_frame = 1_000_000;

    // L'ecran titre arrive vers deux cent cinquante millions de pas.
    for _ in 0..400 {
        machine.run_frame();
        if machine.periph.display.trames >= 20 {
            break;
        }
    }

    assert!(
        machine.periph.display.trames >= 20,
        "le panneau doit recevoir des trames, il en a recu {}",
        machine.periph.display.trames
    );
    // La puce est reconnue : le firmware ne se plaint plus de son fabricant.
    // Les chiffres de l'identifiant partent par un autre chemin que la sortie
    // caractere interceptee ici, seul l'entete apparait donc.
    assert!(
        machine.console.contains("flash id"),
        "la console doit annoncer la lecture de l'identifiant, elle dit : {}",
        machine.console
    );
    assert!(
        !machine.console.contains("unsupport chip"),
        "le fabricant de la flash doit etre accepte"
    );
    assert!(
        !machine.console.contains("LOW BATTERY"),
        "la pile ne doit pas etre vue vide"
    );

    // Une image reellement dessinee porte plus de deux couleurs.
    let couleurs: std::collections::HashSet<u16> =
        machine.periph.display.vram.iter().copied().collect();
    assert!(
        couleurs.len() > 16,
        "image trop uniforme : {} couleurs",
        couleurs.len()
    );
}

#[test]
fn un_instantane_remet_la_machine_dans_son_etat() {
    let path = std::path::Path::new(REAL_DUMP_WATER);
    if !path.exists() {
        return;
    }
    let mut machine = Machine::new();
    machine.device_key = Some(REAL_DEVICE_KEY);
    machine.load_firmware_file(path).unwrap();
    machine.remplacer_la_pile();
    machine.instructions_per_frame = 200_000;

    for _ in 0..40 {
        machine.run_frame();
    }
    let etat = machine.instantane();
    let pc = machine.cpu.regs.pc;
    let cycles = machine.cpu.cycles;
    let sram: Vec<u8> = machine.bus.sram.data.clone();

    // On avance, puis on revient : tout doit correspondre a nouveau.
    for _ in 0..40 {
        machine.run_frame();
    }
    assert_ne!(machine.cpu.cycles, cycles, "l'execution doit avoir avance");

    machine.restaurer(&etat);
    assert_eq!(machine.cpu.regs.pc, pc);
    assert_eq!(machine.cpu.cycles, cycles);
    assert_eq!(
        machine.bus.sram.data, sram,
        "la memoire vive doit etre revenue"
    );

    // Une ecriture en flash faite apres l'instantane ne doit pas survivre.
    let page = Machine::PAGES_SAUVEGARDE[0];
    let avant = machine.bus.flash.read_u8(page + 8);
    machine.bus.flash.write_u8(page + 8, avant ^ 0xFF);
    machine.restaurer(&etat);
    assert_eq!(
        machine.bus.flash.read_u8(page + 8),
        avant,
        "la page de sauvegarde doit revenir a son contenu d'instantane"
    );
}

#[test]
fn les_chargements_registre_a_extension_de_signe_chargent_vraiment() {
    let mut regs = Registers::default();
    let mut bus = MemoryBus::default();
    let mut periph = Peripherals::default();
    let mut nvic = Nvic::default();

    let base = map::SRAM_BASE + 0x100;
    bus.write_u8(base + 4, 0xF0, &mut periph, &mut nvic);
    bus.write_u16(base + 8, 0xFFF0, &mut periph, &mut nvic);

    // LDRSB r1, [r1, r2] = 0x5689. Le firmware y lit la borne d'une boucle de
    // remplissage dans une table de petits entiers signes ; sans chargement, le
    // registre gardait l'adresse de la table et le remplissage ecrasait la
    // memoire jusqu'a corrompre ses propres pointeurs.
    regs.set_reg(1, base);
    regs.set_reg(2, 4);
    Thumb16::execute(0x5689, &mut regs, &mut bus, &mut periph, &mut nvic);
    assert_eq!(regs.get_reg(1), 0xFFFF_FFF0, "LDRSB doit etendre le signe");

    // LDRSH r3, [r1, r2] = 0x5E8B, avec r1 = base et r2 = 8.
    regs.set_reg(1, base);
    regs.set_reg(2, 8);
    Thumb16::execute(0x5E8B, &mut regs, &mut bus, &mut periph, &mut nvic);
    assert_eq!(regs.get_reg(3), 0xFFFF_FFF0, "LDRSH doit etendre le signe");

    // Une valeur positive ne doit pas etre etendue a tort.
    bus.write_u8(base + 4, 0x7F, &mut periph, &mut nvic);
    regs.set_reg(1, base);
    regs.set_reg(2, 4);
    Thumb16::execute(0x5689, &mut regs, &mut bus, &mut periph, &mut nvic);
    assert_eq!(regs.get_reg(1), 0x7F);
}

#[test]
fn le_dma_flash_lit_et_ecrit_selon_son_bit_de_direction() {
    let mut bus = MemoryBus::default();
    let mut periph = Peripherals::default();
    let mut nvic = Nvic::default();
    let fc = periph::FLASH_CTL;
    let tampon = map::SRAM_BASE + 0x200;

    for i in 0..32u32 {
        bus.flash.write_u8((0xEFE000 + i) as usize, 0xA0 + i as u8);
    }

    // Le registre de controle porte deux bits distincts : bit 0 le depart, bit 1
    // la direction. Le firmware procede par lecture-modification-ecriture, donc
    // il doit relire ce qu'il a ecrit, sinon le bit de direction se perd et
    // toute lecture passe pour une ecriture.
    bus.write_u32(fc + 0x10C, 0x60EF_E000, &mut periph, &mut nvic);
    bus.write_u32(fc + 0x104, 32, &mut periph, &mut nvic);
    bus.write_u32(fc + 0x100, tampon, &mut periph, &mut nvic);

    // Bit de direction pose : flash vers memoire.
    bus.write_u32(fc + 0x108, 2, &mut periph, &mut nvic);
    assert_eq!(
        bus.read_u32(fc + 0x108, &mut periph, &nvic),
        2,
        "le bit de direction se relit"
    );
    bus.write_u32(fc + 0x108, 3, &mut periph, &mut nvic);
    for i in 0..32u32 {
        assert_eq!(bus.read_u8(tampon + i, &mut periph, &nvic), 0xA0 + i as u8);
    }

    // Bit de direction a zero : memoire vers flash, ce qui permet de sauvegarder.
    // Sur flash NOR, il faut effacer le secteur avant de reprogrammer des bits a 1.
    let demi = 0xEFE000u32 >> 1;
    bus.write_u32(fc + 0x08, demi >> 16, &mut periph, &mut nvic);
    bus.write_u32(fc + 0x0C, demi & 0xFFFF, &mut periph, &mut nvic);
    bus.write_u32(fc + 0x04, 1 << 10, &mut periph, &mut nvic);
    for i in 0..32u32 {
        bus.write_u8(tampon + i, 0x50 + i as u8, &mut periph, &mut nvic);
    }
    bus.write_u32(fc + 0x108, 0, &mut periph, &mut nvic);
    assert_eq!(
        bus.read_u32(fc + 0x108, &mut periph, &nvic),
        0,
        "le bit de direction se relit"
    );
    bus.write_u32(fc + 0x108, 1, &mut periph, &mut nvic);
    for i in 0..32u32 {
        assert_eq!(
            bus.flash.read_u8((0xEFE000 + i) as usize),
            0x50 + i as u8,
            "octet {} remonte en flash",
            i
        );
    }
}

#[test]
fn les_entrees_du_port_2_sont_hautes_au_repos() {
    let mut bus = MemoryBus::default();
    let mut periph = Peripherals::default();
    let nvic = Nvic::default();

    // Le firmware lit les broches 0x20 et 0x21, soit le port 2 broches 0 et 1,
    // les combine en pin0 | (pin1 << 1) et attend la valeur 3. Des entrees a
    // resistance de tirage se lisent hautes au repos.
    let lire = |bus: &mut MemoryBus, p: &mut Peripherals, pin: u32| {
        bus.read_u32(0x4200_0000 + 0x1A000 * 32 + pin * 4, p, &nvic)
    };
    let p0 = lire(&mut bus, &mut periph, 0);
    let p1 = lire(&mut bus, &mut periph, 1);
    assert_eq!(p0 | (p1 << 1), 3, "les deux broches doivent etre au repos");

    // Un appui tire la broche vers le bas, et elle seule.
    periph.port2.appuyer(0);
    assert_eq!(lire(&mut bus, &mut periph, 0), 0);
    assert_eq!(lire(&mut bus, &mut periph, 1), 1);
    periph.port2.relacher(0);
    assert_eq!(lire(&mut bus, &mut periph, 0), 1);
}

// Sauvegardes persistantes : ce que la console garde quand l'ordinateur
// s'eteint. A ne pas confondre avec les instantanes, qui figent toute la
// machine pour la mise au point.
mod sauvegarde_persistante {
    use capybara::emulator::sauvegarde::Sauvegarde;
    use capybara::emulator::Machine;

    /// Les pages ecrites par le jeu font l'aller retour sans perte.
    #[test]
    fn les_pages_survivent_a_l_encodage() {
        let mut m = Machine::new();
        m.bus.flash.figer_reference();
        m.bus.flash.write_u8(0xEFE000, 0x42);
        m.bus.flash.write_u8(0xEFF00F, 0x99);
        let avant = Sauvegarde::depuis(&m);
        assert_eq!(avant.pages.len(), 2);

        let apres = Sauvegarde::decoder(&avant.encoder()).expect("relecture");
        assert_eq!(apres.pages.len(), 2);
        for (page, contenu) in &avant.pages {
            assert_eq!(apres.pages.get(page), Some(contenu));
        }
    }

    /// Une sauvegarde reposee remet les octets du jeu dans la flash.
    #[test]
    fn une_sauvegarde_se_repose_dans_la_flash() {
        let mut source = Machine::new();
        source.bus.flash.figer_reference();
        source.bus.flash.write_u8(0xEFE004, 0x5A);
        let partie = Sauvegarde::decoder(&Sauvegarde::depuis(&source).encoder()).unwrap();

        let mut cible = Machine::new();
        cible.bus.flash.figer_reference();
        assert_ne!(cible.bus.flash.read_u8(0xEFE004), 0x5A);
        partie.appliquer(&mut cible);
        assert_eq!(cible.bus.flash.read_u8(0xEFE004), 0x5A);
        // La page compte comme salie, sinon un instantane pris ensuite la
        // laisserait de cote.
        assert!(cible.bus.flash.pages_salies.contains(&(0xEFE004 / 0x1000)));
    }

    /// L'horloge de la console voyage avec la partie, et avance du temps
    /// reellement passe. Sans cela un Tamagotchi range ne vieillirait pas.
    #[test]
    fn l_horloge_repart_ou_elle_en_etait() {
        let mut source = Machine::new();
        source.bus.flash.figer_reference();
        source.periph.snsys.secondes = 12_345;
        let partie = Sauvegarde::decoder(&Sauvegarde::depuis(&source).encoder()).unwrap();
        assert_eq!(partie.compteur, 12_345);

        let mut cible = Machine::new();
        cible.bus.flash.figer_reference();
        partie.appliquer(&mut cible);
        assert!(cible.periph.snsys.secondes >= 12_345);
    }

    /// Un fichier qui n'en est pas un se refuse au lieu de tout casser.
    #[test]
    fn un_fichier_etranger_est_refuse() {
        assert!(Sauvegarde::decoder(b"pas une sauvegarde").is_err());
        assert!(Sauvegarde::decoder(&[]).is_err());
    }

    /// Le compteur d'ecritures ne bouge que sur un changement reel : c'est lui
    /// qui declenche la recopie sur le disque.
    #[test]
    fn la_revision_suit_les_vraies_ecritures() {
        let mut m = Machine::new();
        m.bus.flash.write_u8(0x1000, 0x33);
        let apres_ecriture = m.bus.flash.revision;
        assert!(apres_ecriture > 0);
        m.bus.flash.write_u8(0x1000, 0x33);
        assert_eq!(m.bus.flash.revision, apres_ecriture);
    }
}

#[test]
fn creer_un_emplacement_conserve_l_etat_courant() {
    let mut machine = Machine::new();
    machine.cpu.regs.pc = 0x1234_5678;
    machine.bus.flash.data[0x2000] = 0x5a;
    machine.bus.flash.pages_salies.insert(2);
    let identifiant = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let chemin = std::env::temp_dir().join(format!(
        "capybara-save-as-{}-{}.tamasave",
        std::process::id(),
        identifiant
    ));

    machine
        .creer_sauvegarde_depuis_etat(chemin.clone())
        .expect("la sauvegarde doit etre creee");

    assert_eq!(machine.cpu.regs.pc, 0x1234_5678);
    assert_eq!(machine.bus.flash.data[0x2000], 0x5a);
    assert_eq!(machine.sauvegarde_active.as_deref(), Some(chemin.as_path()));
    assert!(chemin.is_file());
    let _ = std::fs::remove_file(chemin);
}

#[test]
fn une_broche_reveille_toute_veille_signalee_par_le_pmu() {
    let mut machine = Machine::new();
    machine.cpu.regs.pc = 0x0055_5554;
    machine.periph.pmu.deep_sleep_active = true;
    machine.is_running = false;

    assert!(machine.reveiller_par_broche());

    assert!(machine.is_running);
    assert!(!machine.periph.pmu.deep_sleep_active);
    assert_ne!(machine.cpu.regs.pc, 0x0055_5554);
    assert_ne!(
        machine.periph.pmu.status
            & capybara::emulator::peripherals::PmuController::FLAG_WAKEUP_PIN,
        0
    );
}

#[test]
fn test_controleur_spi0_emission_et_etat() {
    let mut spi = capybara::emulator::peripherals::SpiController::default();

    // STAT en 0x08 : TXEMPTY (0x01) et RXEMPTY (0x04) = 0x05
    let stat = spi.read_reg(0x08);
    assert_eq!(stat & 0x05, 0x05);

    // Ecriture d'un mot de donnees ecran en DATA (0x1C)
    spi.write_reg(0x1C, 0xF800);
    assert_eq!(spi.tx_fifo.len(), 1);
    assert_eq!(spi.total_octets_emis, 2);
}

#[test]
fn test_controleur_pmu_reveil_et_drapeaux() {
    let mut pmu = capybara::emulator::peripherals::PmuController::default();

    // Ecriture du mode Deep Power Down
    pmu.write_reg(0x00, 1);
    assert!(pmu.deep_sleep_active);

    // Reveil par broche IO
    pmu.declencher_reveil_broche();
    let stat = pmu.read_reg(0x04);
    assert_ne!(stat & (1 << 6), 0, "Drapeau broche IO pose");
    assert_ne!(stat & (1 << 7), 0, "Drapeau interruption pose");
    assert!(!pmu.deep_sleep_active);
}

#[test]
fn test_controleur_usb_echange_paquets() {
    let mut usb = capybara::emulator::peripherals::UsbController::default();

    // Connexion USB
    usb.write_reg(0x00, 1);
    assert!(usb.est_connecte);

    // Injection paquet externe CDC sur EP1
    usb.injecter_paquet_externe(b"TAMA_CMD");
    let count = usb.read_reg(0x24);
    assert_eq!(count, 8);

    // Lecture du premier octet
    let premier = usb.read_reg(0x34);
    assert_eq!(premier, b'T' as u32);
}

#[test]
fn une_instruction_sautee_d_un_bloc_it_fait_avancer_les_peripheriques() {
    // Boucle dont l'instruction conditionnelle est toujours sautee :
    //   0x100  cmp   r0, #1      (r0 = 0 : Z reste a zero)
    //   0x102  it    eq
    //   0x104  moveq r1, #2      (jamais executee)
    //   0x106  b     0x100
    let mut machine = Machine::new();
    for (i, mot) in [0x2801u16, 0xBF08, 0x2102, 0xE7FB].iter().enumerate() {
        let a = 0x100 + i * 2;
        machine.bus.pram.data[a..a + 2].copy_from_slice(&mot.to_le_bytes());
    }
    machine.cpu.regs.pc = 0x100;
    machine.cpu.regs.set_reg(0, 0);
    machine.cpu.regs.set_reg(1, 0);

    // SysTick en compteur libre, sans interruption : il mesure le temps que
    // voient les peripheriques, cycle pour cycle.
    machine.cpu.nvic.syst_csr = 0b101;
    machine.cpu.nvic.syst_rvr = 0x00FF_FFFF;
    machine.cpu.nvic.syst_cvr = 0x00FF_FFFF;

    let depart = machine.cpu.cycles;
    for _ in 0..40_000 {
        assert!(matches!(machine.step(), StepResult::Ok(_)));
    }
    assert_eq!(machine.cpu.regs.get_reg(1), 0, "le moveq ne doit jamais s'executer");

    let coeur = machine.cpu.cycles - depart;
    let peripheriques = u64::from(0x00FF_FFFF - machine.cpu.nvic.syst_cvr);
    // Les peripheriques sont entretenus par tranches de 256 cycles : au plus
    // une tranche peut rester en attente. Sans le cycle de l'instruction
    // sautee, l'ecart serait de dix mille cycles, un par tour de boucle.
    assert!(
        coeur - peripheriques < 256,
        "coeur {coeur} cycles, peripheriques {peripheriques} : l'ecart doit tenir dans une tranche"
    );
}

/// Registres SysTick, adresses du System Control Space.
const SYST_CSR: u32 = 0xE000_E010;
const SYST_RVR: u32 = 0xE000_E014;
const SYST_CVR: u32 = 0xE000_E018;

#[test]
fn le_systick_bat_exactement_rvr_plus_un_cycles() {
    // La milliseconde du firmware : RVR = 95 999 a 96 MHz. Les peripheriques
    // sont entretenus par tranches irregulieres, comme quand les instructions
    // debordent du grain de 256 cycles.
    let mut nvic = Nvic::default();
    nvic.syst_csr = 0b011;
    nvic.syst_rvr = 95_999;
    nvic.syst_cvr = 95_999;

    // Valeur du registre apres t cycles : il atteint zero au cycle 95 999,
    // recharge au suivant, et repasse par zero toutes les 96 000.
    let attendu = |t: u64| -> u32 {
        if t < 95_999 {
            return (95_999 - t) as u32;
        }
        let dans_la_periode = (t - 95_999) % 96_000;
        if dans_la_periode == 0 { 0 } else { (96_000 - dans_la_periode) as u32 }
    };

    let tranches = [256u32, 257, 258, 259, 260, 263];
    let total: u64 = 96_000 * 10_000;
    let (mut ecoules, mut battements, mut i) = (0u64, 0u32, 0usize);
    while ecoules < total {
        let t = (tranches[i % tranches.len()] as u64).min(total - ecoules) as u32;
        i += 1;
        if nvic.tick_systick(t) {
            battements += 1;
        }
        ecoules += t as u64;
        assert_eq!(nvic.read_reg(SYST_CVR), attendu(ecoules), "CVR apres {ecoules} cycles");
    }
    // Le dix-millieme passage par zero tombe au cycle 959 999 999 ; au cycle
    // suivant, le compteur a recharge RVR.
    assert_eq!(battements, 10_000, "dix secondes doivent compter dix mille millisecondes");
    assert_eq!(nvic.read_reg(SYST_CVR), 95_999);
}

#[test]
fn le_systick_garde_un_compte_au_dessus_d_un_rvr_abaisse() {
    // Compteur libre en cours (RVR = 0xFFFFFF), puis RVR ramene a la
    // milliseconde sans effacer CVR : le compte en cours se poursuit, le
    // nouveau RVR ne sert qu'au rechargement.
    let mut nvic = Nvic::default();
    nvic.syst_csr = 0b011;
    nvic.syst_rvr = 0x00FF_FFFF;
    nvic.syst_cvr = 0x0080_0000;
    nvic.write_reg(SYST_RVR, 95_999);

    assert!(!nvic.tick_systick(1000));
    assert_eq!(nvic.read_reg(SYST_CVR), 0x0080_0000 - 1000, "le compte en cours se lit tel quel");

    // Jusqu'au passage par zero, puis une periode complete avec le nouveau RVR.
    assert!(nvic.tick_systick(0x0080_0000 - 1000));
    assert_eq!(nvic.read_reg(SYST_CVR), 0);
    assert!(!nvic.tick_systick(95_999));
    assert_eq!(nvic.read_reg(SYST_CVR), 1);
    assert!(nvic.tick_systick(1), "passage par zero une periode de RVR + 1 cycles plus tard");
}

#[test]
fn une_ecriture_de_cvr_ne_declenche_pas_le_systick() {
    // La sequence de SysTick_Config : RVR, CVR efface, puis CSR. Le compteur
    // a zero recharge au premier cycle sans signaler de passage : la premiere
    // milliseconde tombe une periode plus tard, pas tout de suite.
    let mut nvic = Nvic::default();
    nvic.write_reg(SYST_RVR, 95_999);
    nvic.write_reg(SYST_CVR, 1234);
    nvic.write_reg(SYST_CSR, 0b111);
    assert_eq!(nvic.read_reg(SYST_CVR), 0);

    assert!(!nvic.tick_systick(256), "pas d'exception juste apres l'effacement");
    assert!(!nvic.systick_pending);
    assert_eq!(nvic.read_reg(SYST_CVR), 96_000 - 256);
    assert_eq!(nvic.read_reg(SYST_CSR) & (1 << 16), 0, "COUNTFLAG reste a zero");

    assert!(!nvic.tick_systick(96_000 - 256 - 1));
    assert!(nvic.tick_systick(1), "premier passage par zero au cycle 96 000");
    assert!(nvic.systick_pending);
}

#[test]
fn un_rvr_nul_laisse_le_systick_a_l_arret() {
    // Avec RVR a zero, le compteur reste a zero et ne passe jamais de 1 a 0.
    let mut nvic = Nvic::default();
    nvic.syst_csr = 0b011;
    nvic.syst_rvr = 0;
    nvic.syst_cvr = 0;
    for _ in 0..100 {
        assert!(!nvic.tick_systick(256));
    }
    assert_eq!(nvic.read_reg(SYST_CVR), 0);
    assert!(!nvic.systick_pending);
}

#[test]
fn ldm16_ne_reecrit_pas_la_base_si_rn_est_dans_la_liste() {
    let mut regs = Registers::default();
    let mut bus = MemoryBus::default();
    let mut periph = Peripherals::default();
    let mut nvic = Nvic::default();
    let base = map::SRAM_BASE + 0x300;
    bus.write_u32(base, 0x1111_2222, &mut periph, &mut nvic);
    bus.write_u32(base + 4, 0x3333_4444, &mut periph, &mut nvic);

    // LDMIA r0, {r0, r1} : 0xC803 -> r0 dans la liste, pas de writeback.
    regs.set_reg(0, base);
    assert!(matches!(
        Thumb16::execute(0xC803, &mut regs, &mut bus, &mut periph, &mut nvic),
        StepResult::Ok(_)
    ));
    assert_eq!(regs.get_reg(0), 0x1111_2222);
    assert_eq!(regs.get_reg(1), 0x3333_4444);

    // LDMIA r0!, {r1, r2} : 0xC806 -> r0 hors liste, writeback de +8.
    regs.set_reg(0, base);
    assert!(matches!(
        Thumb16::execute(0xC806, &mut regs, &mut bus, &mut periph, &mut nvic),
        StepResult::Ok(_)
    ));
    assert_eq!(regs.get_reg(0), base + 8);
    assert_eq!(regs.get_reg(1), 0x1111_2222);
    assert_eq!(regs.get_reg(2), 0x3333_4444);
}

#[test]
fn rev_et_rbit_32_bits_inversent_octets_et_bits() {
    let mut regs = Registers::default();
    let mut bus = MemoryBus::default();
    let mut periph = Peripherals::default();
    let mut nvic = Nvic::default();
    regs.set_reg(1, 0x1234_80AB);

    // REV.W r2, r1 : 0xFA91 0xF281
    assert!(matches!(
        Thumb32::execute(0xFA91, 0xF281, &mut regs, &mut bus, &mut periph, &mut nvic),
        StepResult::Ok(_)
    ));
    assert_eq!(regs.get_reg(2), 0xAB80_3412);

    // REV16.W r3, r1 : 0xFA91 0xF391
    assert!(matches!(
        Thumb32::execute(0xFA91, 0xF391, &mut regs, &mut bus, &mut periph, &mut nvic),
        StepResult::Ok(_)
    ));
    assert_eq!(regs.get_reg(3), 0x3412_AB80);

    // RBIT r4, r1 : 0xFA91 0xF4A1
    assert!(matches!(
        Thumb32::execute(0xFA91, 0xF4A1, &mut regs, &mut bus, &mut periph, &mut nvic),
        StepResult::Ok(_)
    ));
    assert_eq!(regs.get_reg(4), 0x1234_80ABu32.reverse_bits());

    // REVSH.W r5, r1 : 0xFA91 0xF5B1 (0x80AB -> 0xAB80 etendu en signe)
    assert!(matches!(
        Thumb32::execute(0xFA91, 0xF5B1, &mut regs, &mut bus, &mut periph, &mut nvic),
        StepResult::Ok(_)
    ));
    assert_eq!(regs.get_reg(5), 0xFFFF_AB80);
}

#[test]
fn pld_pli_et_ldrd_litteral_aligne_pc() {
    let mut regs = Registers::default();
    let mut bus = MemoryBus::default();
    let mut periph = Peripherals::default();
    let mut nvic = Nvic::default();

    // PLD [r0, #0] = LDRB.W pc, [r0, #0] : 0xF890 0xF000. Aucun branchement.
    regs.pc = 0x200;
    regs.set_reg(0, map::SRAM_BASE);
    assert!(matches!(
        Thumb32::execute(0xF890, 0xF000, &mut regs, &mut bus, &mut periph, &mut nvic),
        StepResult::Ok(1)
    ));
    assert_eq!(regs.pc, 0x200);

    // Encodage non alloue (size = 3 : 0xF8F0 0x0000) -> Undefined.
    assert!(matches!(
        Thumb32::execute(0xF8F0, 0x0000, &mut regs, &mut bus, &mut periph, &mut nvic),
        StepResult::Undefined(_)
    ));

    // LDRD r0, r1, [pc, #8] avec PC non aligne sur 4 (0x106 -> Align(PC,4) = 0x104).
    // Adresse cible = 0x104 + 8 = 0x10C.
    bus.pram.data[0x10C..0x110].copy_from_slice(&0xCAFE_BABEu32.to_le_bytes());
    bus.pram.data[0x110..0x114].copy_from_slice(&0xDEAD_BEEFu32.to_le_bytes());
    regs.pc = 0x106;
    // 1110 100 1(P) 1(U) 1 0(W) 1(L) 1111(PC) = 0xE9DF ; rt=0, rt2=1, imm8=2 (8 octets) = 0x0102
    assert!(matches!(
        Thumb32::execute(0xE9DF, 0x0102, &mut regs, &mut bus, &mut periph, &mut nvic),
        StepResult::Ok(_)
    ));
    assert_eq!(regs.get_reg(0), 0xCAFE_BABE);
    assert_eq!(regs.get_reg(1), 0xDEAD_BEEF);
}

#[test]
fn misc16_non_alloues_retournent_undefined() {
    let mut regs = Registers::default();
    let mut bus = MemoryBus::default();
    let mut periph = Peripherals::default();
    let mut nvic = Nvic::default();

    for op in [0xBA80u16, 0xB700, 0xB800, 0xB650] {
        assert!(
            matches!(
                Thumb16::execute(op, &mut regs, &mut bus, &mut periph, &mut nvic),
                StepResult::Undefined(_)
            ),
            "opcode 0x{op:04X} doit etre Undefined"
        );
    }
    // NOP (0xBF00) reste valide.
    assert!(matches!(
        Thumb16::execute(0xBF00, &mut regs, &mut bus, &mut periph, &mut nvic),
        StepResult::Ok(1)
    ));
}

#[test]
fn uart1_ecriture_octet_et_demi_mot_ne_depile_pas_rx() {
    let mut bus = MemoryBus::default();
    let mut periph = Peripherals::default();
    let mut nvic = Nvic::default();

    // Active UART1 (EN + TX + RX) et fait entrer les 3 octets dans rx_fifo.
    bus.write_u32(periph::UART1 + 0x30, 0xC1, &mut periph, &mut nvic);
    periph.uart.inject_rx_bytes(&[0x41, 0x42, 0x43]);
    periph.uart.tick(1_000_000, 96_000_000);
    assert_eq!(periph.uart.rx_fifo.len(), 3);

    // Ecriture octet puis demi-mot dans THR (0x4000_B000) : ne doit pas lire RBR.
    bus.write_u8(periph::UART1, 0x55, &mut periph, &mut nvic);
    bus.write_u16(periph::UART1, 0x0066, &mut periph, &mut nvic);

    assert_eq!(periph.uart.tx_fifo.iter().copied().collect::<Vec<_>>(), vec![0x55, 0x66]);
    assert_eq!(bus.read_u32(periph::UART1, &mut periph, &nvic) & 0xFF, 0x41);
    assert_eq!(bus.read_u32(periph::UART1, &mut periph, &nvic) & 0xFF, 0x42);
    assert_eq!(bus.read_u32(periph::UART1, &mut periph, &nvic) & 0xFF, 0x43);
}

#[test]
fn flash_nor_efface_secteur_et_programme_en_et_logique() {
    let mut bus = MemoryBus::default();
    let mut periph = Peripherals::default();
    let mut nvic = Nvic::default();
    let fc = periph::FLASH_CTL;
    let tampon = map::SRAM_BASE + 0x400;

    // Remplit deux secteurs voisins (0x100000 et 0x101000) de donnees non effacees.
    for i in 0..4096usize {
        bus.flash.write_u8(0x100000 + i, 0xAA);
        bus.flash.write_u8(0x101000 + i, 0x55);
    }

    // Sans effacement, programmer 0xF0 sur 0xAA donne 0xAA & 0xF0 = 0xA0.
    bus.write_u8(tampon, 0xF0, &mut periph, &mut nvic);
    bus.write_u32(fc + 0x10C, 0x6010_0000, &mut periph, &mut nvic);
    bus.write_u32(fc + 0x104, 1, &mut periph, &mut nvic);
    bus.write_u32(fc + 0x100, tampon, &mut periph, &mut nvic);
    bus.write_u32(fc + 0x108, 1, &mut periph, &mut nvic);
    assert_eq!(bus.flash.read_u8(0x100000), 0xA0);

    // Effacement secteur de 0x100000 : remet exactement 4 Ko a 0xFF sans toucher 0x101000.
    let demi = 0x100000u32 >> 1;
    bus.write_u32(fc + 0x08, demi >> 16, &mut periph, &mut nvic);
    bus.write_u32(fc + 0x0C, demi & 0xFFFF, &mut periph, &mut nvic);
    bus.write_u32(fc + 0x04, 1 << 10, &mut periph, &mut nvic);
    assert_eq!(bus.flash.read_u8(0x100000), 0xFF);
    assert_eq!(bus.flash.read_u8(0x100FFF), 0xFF);
    assert_eq!(bus.flash.read_u8(0x101000), 0x55);

    // Apres effacement, programmer 0xF0 ecrit bien 0xF0.
    bus.write_u32(fc + 0x108, 1, &mut periph, &mut nvic);
    assert_eq!(bus.flash.read_u8(0x100000), 0xF0);
}

#[test]
fn crc_supporte_crc32_modbus_et_additionneur() {
    let mut bus = MemoryBus::default();
    let mut periph = Peripherals::default();
    let mut nvic = Nvic::default();
    let cs = periph::CHECKSUM;
    let src = map::SRAM_BASE + 0x500;
    for (i, &b) in b"123456789".iter().enumerate() {
        bus.write_u8(src + i as u32, b, &mut periph, &mut nvic);
    }

    // CRC-32 IEEE : largeur 32 (ordre = 31 -> 0x1F0), init=1 (b0), xor=1 (b1), poly 0xEDB88320.
    bus.write_u32(cs + 0x18, 0xEDB8_8320, &mut periph, &mut nvic);
    bus.write_u32(cs + 0x14, (31 << 4) | 0b11, &mut periph, &mut nvic);
    bus.write_u32(cs + 0x04, src, &mut periph, &mut nvic);
    bus.write_u32(cs + 0x08, 9, &mut periph, &mut nvic);
    bus.write_u32(cs + 0x00, 0, &mut periph, &mut nvic);
    bus.write_u32(cs + 0x00, 0x10, &mut periph, &mut nvic);
    assert_ne!(bus.read_u32(cs + 0x00, &mut periph, &nvic) & (1 << 9), 0, "CRC_OK doit etre leve");
    assert_eq!(bus.read_u32(cs + 0x1C, &mut periph, &nvic), 0xCBF4_3926);

    // CRC-16/MODBUS : largeur 16 (ordre = 15), init=1, xor=0, poly 0xA001 -> 0x4B37.
    bus.write_u32(cs + 0x18, 0xA001, &mut periph, &mut nvic);
    bus.write_u32(cs + 0x14, (15 << 4) | 0b01, &mut periph, &mut nvic);
    bus.write_u32(cs + 0x00, 0, &mut periph, &mut nvic);
    bus.write_u32(cs + 0x00, 0x10, &mut periph, &mut nvic);
    assert_eq!(bus.read_u32(cs + 0x1C, &mut periph, &nvic), 0x4B37);

    // Mode additionneur (CTRL bit 0 = 1) : somme des octets ASCII de "123456789" = 477.
    bus.write_u32(cs + 0x00, 0, &mut periph, &mut nvic);
    bus.write_u32(cs + 0x00, 0x11, &mut periph, &mut nvic);
    assert_eq!(bus.read_u32(cs + 0x1C, &mut periph, &nvic), 477);
}

#[test]
fn le_saut_de_veille_laisse_la_boucle_faire_son_premier_tour() {
    // La boucle de veille du firmware, reduite a l'essentiel : WFI, puis
    // l'ecriture qui remet le RTC en marche, puis retour au WFI.
    //   0x100 WFI ; 0x102 STR r1, [r0] ; 0x104 B 0x100
    let mut m = Machine::new();
    for (i, mot) in [0xBF30u16, 0x6001, 0xE7FC].iter().enumerate() {
        m.bus.pram.data[0x100 + 2 * i..0x102 + 2 * i].copy_from_slice(&mot.to_le_bytes());
    }
    m.cpu.regs.pc = 0x100;
    m.cpu.regs.primask = 1;
    m.cpu.regs.set_reg(0, 0x4500_0200);
    m.cpu.regs.set_reg(1, 0xE0);
    // Reglage de date en cours : RTC arrete. Puis demande de mise hors tension.
    m.bus.write_u32(0x4500_0200, 0, &mut m.periph, &mut m.cpu.nvic);
    m.bus.write_u32(0x4500_0300, 1, &mut m.periph, &mut m.cpu.nvic);
    m.saut_veille = true;
    m.is_running = true;
    // Interpretee, la boucle ne parcourrait que quelques centaines de milliers
    // de cycles en trente mille pas. Une seconde de RTC ecoulee prouve a la
    // fois que le tour a eu lieu (le RTC tourne) et que la suite est sautee.
    for _ in 0..30_000 {
        assert!(matches!(m.step_ou_attendre(), capybara::emulator::StepResult::Ok(_)));
    }
    assert!(m.periph.snsys.secondes >= 1, "RTC: {} s", m.periph.snsys.secondes);
}

#[test]
fn le_pas_a_pas_du_debogueur_n_avance_pas_le_temps_sur_le_wfi_de_veille() {
    // Meme boucle de veille, deja parcourue une fois : `step_ou_attendre`
    // sauterait le WFI, `step` doit l'executer comme une instruction.
    let mut m = Machine::new();
    for (i, mot) in [0xBF30u16, 0x6001, 0xE7FC].iter().enumerate() {
        m.bus.pram.data[0x100 + 2 * i..0x102 + 2 * i].copy_from_slice(&mot.to_le_bytes());
    }
    m.cpu.regs.pc = 0x100;
    m.cpu.regs.primask = 1;
    m.cpu.regs.set_reg(0, 0x4500_0200);
    m.cpu.regs.set_reg(1, 0xE0);
    m.bus.write_u32(0x4500_0300, 1, &mut m.periph, &mut m.cpu.nvic);
    m.saut_veille = true;
    m.is_running = true;
    for _ in 0..3 {
        assert!(matches!(m.step_ou_attendre(), capybara::emulator::StepResult::Ok(_)));
    }
    assert_eq!(m.cpu.regs.pc, 0x100);
    let avant = m.cpu.cycles;
    assert!(matches!(m.step(), capybara::emulator::StepResult::Ok(_)));
    assert_eq!(m.cpu.regs.pc, 0x102, "step must execute the WFI");
    assert!(m.cpu.cycles - avant < 16, "step advanced {} cycles", m.cpu.cycles - avant);
}

#[test]
fn un_etat_restaure_donne_la_meme_console_quelle_que_soit_la_machine() {
    // Une boucle sur place en PRAM, rien d'autre : seuls le compteur du coeur
    // et les peripheriques avancent.
    let mut vive = Machine::new();
    vive.bus.pram.data[0x100..0x102].copy_from_slice(&0xE7FEu16.to_le_bytes()); // b .
    vive.cpu.regs.pc = 0x100;
    vive.cpu.regs.primask = 1;
    for _ in 0..100 {
        vive.step();
    }
    let etat = vive.instantane();

    // La meme console restauree dans une machine neuve, et dans celle qui
    // tournait, apres quelques pas de plus.
    let mut neuve = Machine::new();
    neuve.restaurer(&etat);
    for _ in 0..77 {
        vive.step();
    }
    vive.restaurer(&etat);

    // Les peripheriques doivent voir passer le meme temps dans les deux
    // machines, a chaque pas : sur quelques centaines de cycles, un ecart de
    // cadence finit forcement par faire tomber leur entretien a des pas
    // differents.
    let peripheriques = |m: &Machine| serde_json::to_string(&m.instantane().periph).unwrap();
    for pas in 0..1_000 {
        vive.step();
        neuve.step();
        assert_eq!(vive.cpu.cycles, neuve.cpu.cycles);
        assert!(
            peripheriques(&vive) == peripheriques(&neuve),
            "the peripherals diverge {pas} steps after the restore"
        );
    }
}

/// Programme qui se reecrit : l'instruction en `+0x10` vaut d'abord
/// `adds r4, #1`, puis, au second tour, le programme y range
/// `adds r4, #16` (r2) a l'adresse r1 avant de l'executer de nouveau. Au
/// troisieme tour il s'arrete sur place. r4 finit a 17 si l'instruction
/// reecrite est bien relue, a 2 si un cache l'a gardee.
const PROGRAMME_QUI_SE_REECRIT: [u16; 11] = [
    0x3501, // adds r5, #1
    0x2D03, // cmp r5, #3
    0xD006, // beq +0x14 (arret)
    0x2D02, // cmp r5, #2
    0xD100, // bne +0x0C
    0x800A, // strh r2, [r1]
    0xE000, // +0x0C : b +0x10
    0xBF00, // nop
    0x3401, // +0x10 : adds r4, #1, reecrite en adds r4, #16
    0xE7F5, // b +0x00
    0xE7FE, // +0x14 : b .
];

fn poser_mots(dest: &mut [u8], mots: &[u16]) {
    for (i, mot) in mots.iter().enumerate() {
        dest[2 * i..2 * i + 2].copy_from_slice(&mot.to_le_bytes());
    }
}

/// Fait tourner quelques appels de run_frame, d'une suite d'instructions a
/// la fois ou instruction par instruction, et rend (r4, cycles).
fn faire_tourner(m: &mut Machine, d_affilee: bool, trames: usize) -> (u32, u64) {
    m.d_affilee = d_affilee;
    m.is_running = true;
    for _ in 0..trames {
        assert!(matches!(m.run_frame(), capybara::emulator::StepResult::Ok(_)));
    }
    (m.cpu.regs.get_reg(4), m.cpu.cycles)
}

#[test]
fn le_cache_d_instructions_relit_le_code_reecrit_en_pram() {
    let mut resultats = Vec::new();
    for d_affilee in [false, true] {
        let mut m = Machine::new();
        poser_mots(&mut m.bus.pram.data[0x100..], &PROGRAMME_QUI_SE_REECRIT);
        m.cpu.regs.pc = 0x100;
        m.cpu.regs.primask = 1;
        m.cpu.regs.set_reg(1, 0x110);
        m.cpu.regs.set_reg(2, 0x3410);
        resultats.push(faire_tourner(&mut m, d_affilee, 2));
    }
    assert_eq!(resultats[0].0, 17, "one instruction at a time");
    assert_eq!(resultats[1], resultats[0], "the fast loop must see the rewritten instruction");
}

#[test]
fn le_cache_d_instructions_relit_le_code_reecrit_dans_la_fenetre_xip() {
    let mut resultats = Vec::new();
    for d_affilee in [false, true] {
        let mut m = Machine::new();
        let base = m.periph.xip.flash_offset(0x100);
        poser_mots(&mut m.bus.flash.data[base..], &PROGRAMME_QUI_SE_REECRIT);
        m.cpu.regs.pc = 0x1000_0100;
        m.cpu.regs.primask = 1;
        m.cpu.regs.set_reg(1, 0x1000_0110);
        m.cpu.regs.set_reg(2, 0x3410);
        resultats.push(faire_tourner(&mut m, d_affilee, 2));
    }
    assert_eq!(resultats[0].0, 17, "one instruction at a time");
    assert_eq!(resultats[1], resultats[0], "the fast loop must see the rewritten instruction");
}

#[test]
fn le_cache_d_instructions_suit_un_changement_de_base_xip() {
    // Deux boucles a deux endroits de la flash ; entre deux trames, la
    // fenetre XIP passe de l'une a l'autre sous la meme adresse.
    let mut resultats = Vec::new();
    for d_affilee in [false, true] {
        let mut m = Machine::new();
        let premiere = m.periph.xip.flash_offset(0x100);
        poser_mots(&mut m.bus.flash.data[premiere..], &[0x3401, 0xE7FD]); // adds r4, #1 ; b .-2
        poser_mots(&mut m.bus.flash.data[premiere + 0x1_0000..], &[0x3410, 0xE7FD]); // adds r4, #16 ; b .-2
        m.cpu.regs.pc = 0x1000_0100;
        m.cpu.regs.primask = 1;
        let (avant, _) = faire_tourner(&mut m, d_affilee, 1);
        m.periph.xip.base += 0x1_0000;
        let (apres, cycles) = faire_tourner(&mut m, d_affilee, 1);
        assert!(apres - avant >= 16 * 100, "the second loop must run after the remap");
        resultats.push((apres, cycles));
    }
    assert_eq!(resultats[1], resultats[0]);
}

/// Fait tourner la meme machine par les trois chemins de `run_frame` : une
/// instruction a la fois, la boucle rapide sans blocs, la boucle rapide avec
/// blocs. Rend pour chacun les registres, le compteur de cycles et la console.
fn par_les_trois_chemins(preparer: impl Fn(&mut Machine), trames: usize) -> Vec<(Vec<u32>, u64, String)> {
    let mut resultats = Vec::new();
    for (d_affilee, blocs) in [(false, false), (true, false), (true, true)] {
        let mut m = Machine::new();
        preparer(&mut m);
        m.d_affilee = d_affilee;
        m.cpu.blocs_actifs = blocs;
        m.is_running = true;
        for _ in 0..trames {
            assert!(matches!(m.run_frame(), capybara::emulator::StepResult::Ok(_)));
        }
        let regs: Vec<u32> = (0..16)
            .map(|r| m.cpu.regs.get_reg(r))
            .chain([m.cpu.regs.xpsr, m.cpu.regs.primask, m.cpu.regs.msp])
            .collect();
        resultats.push((regs, m.cpu.cycles, m.console.clone()));
    }
    resultats
}

#[test]
fn les_blocs_suivent_les_branchements_et_laissent_le_bloc_it_au_pas_a_pas() {
    let r = par_les_trois_chemins(
        |m| {
            poser_mots(
                &mut m.bus.pram.data[0x100..],
                &[
                    0x2000, // movs r0, #0
                    0x210A, // movs r1, #10
                    0x1840, // 0x104 : adds r0, r0, r1
                    0x3901, // subs r1, #1
                    0x2903, // cmp r1, #3
                    0xBF08, // it eq
                    0x3064, // addeq r0, #100
                    0x2900, // cmp r1, #0
                    0xD1F8, // bne 0x104
                    0xE7FE, // b .
                ],
            );
            m.cpu.regs.pc = 0x100;
            m.cpu.regs.primask = 1;
        },
        2,
    );
    assert_eq!(r[0].0[0], 155, "one instruction at a time");
    assert_eq!(r[1], r[0], "fast loop");
    assert_eq!(r[2], r[0], "fast loop with blocks");
}

#[test]
fn un_bloc_s_arrete_avant_la_sortie_console() {
    // Du code en ligne droite qui traverse l'adresse guettee de la console :
    // run_frame doit y relever r0 a chaque passage.
    let r = par_les_trois_chemins(
        |m| {
            let base = 0x1060;
            let mut mots = vec![0x2040u16]; // movs r0, #0x40
            mots.extend([0x3001u16; 8]); // 0x1062-0x1070 : adds r0, #1
            mots.extend([
                0x2860, // cmp r0, #0x60
                0xD1F5, // bne 0x1062
                0xE7FE, // b .
            ]);
            poser_mots(&mut m.bus.pram.data[base..], &mots);
            m.cpu.regs.pc = base as u32;
            m.cpu.regs.primask = 1;
        },
        2,
    );
    assert_eq!(r[0].2, "GOW_", "one instruction at a time");
    assert_eq!(r[1], r[0], "fast loop");
    assert_eq!(r[2], r[0], "fast loop with blocks");
}

#[test]
fn un_bloc_s_arrete_quand_une_interruption_devient_prenable() {
    // Une interruption en attente, masquee : CPSIE la rend prenable, et elle
    // doit etre prise avant l'instruction suivante, au milieu du bloc.
    let r = par_les_trois_chemins(
        |m| {
            m.bus.pram.data[0x40..0x44].copy_from_slice(&0x301u32.to_le_bytes()); // IRQ 0
            poser_mots(
                &mut m.bus.pram.data[0x200..],
                &[
                    0xB662, // cpsie i
                    0x3001, // adds r0, #1
                    0x3001, // adds r0, #1
                    0x3001, // adds r0, #1
                    0xE7FE, // b .
                ],
            );
            poser_mots(&mut m.bus.pram.data[0x300..], &[0x2507, 0xE7FE]); // movs r5, #7 ; b .
            m.cpu.regs.pc = 0x200;
            m.cpu.regs.msp = 0x1800_4000;
            m.cpu.regs.primask = 1;
            m.cpu.nvic.iser[0] = 1;
            m.cpu.nvic.request_irq(0);
        },
        2,
    );
    assert_eq!((r[0].0[0], r[0].0[5]), (0, 7), "one instruction at a time: taken right after CPSIE");
    assert_eq!(r[1], r[0], "fast loop");
    assert_eq!(r[2], r[0], "fast loop with blocks");
}
