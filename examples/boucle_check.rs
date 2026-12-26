//! Differential check of the fast instruction loop in run_frame.
//!
//! Usage: cargo run --release --example boucle_check --
//!            <dump.bin> <key hex> <emulated seconds> <boot | state.tamastate>
//!
//! With `boot`: cold boot (battery replaced), press through the setup screens,
//! then leave the console alone so it falls asleep, and wake it with a button
//! at 200 s. With a state: restore it and press nothing.
//!
//! Runs two machines in lockstep, one interpreting a single instruction per
//! check (CAPYBARA_PAS_A_PAS) and one with the fast loop, and compares them
//! after every run_frame call: cycle counter, PC and frame count every call,
//! registers, SRAM, PRAM and screen every 2000 calls and at the end.

use capybara::emulator::etat::Instantane;
use capybara::emulator::{Machine, StepResult};

const SCRIPT: &[(u64, u32, bool)] = &[
    (3000, Machine::BOUTON_B, true), (3150, Machine::BOUTON_B, false),
    (4000, Machine::BOUTON_B, true), (4150, Machine::BOUTON_B, false),
    (5000, Machine::BOUTON_B, true), (5150, Machine::BOUTON_B, false),
    (6000, Machine::BOUTON_B, true), (6150, Machine::BOUTON_B, false),
    (7000, Machine::BOUTON_B, true), (7150, Machine::BOUTON_B, false),
    (8000, Machine::BOUTON_B, true), (8150, Machine::BOUTON_B, false),
    (9000, Machine::BOUTON_B, true), (9150, Machine::BOUTON_B, false),
    (10000, Machine::BOUTON_B, true), (10150, Machine::BOUTON_B, false),
    (11000, Machine::BOUTON_B, true), (11150, Machine::BOUTON_B, false),
    (12000, Machine::BOUTON_B, true), (12150, Machine::BOUTON_B, false),
    (13000, Machine::BOUTON_B, true), (13150, Machine::BOUTON_B, false),
    (14000, Machine::BOUTON_B, true), (14150, Machine::BOUTON_B, false),
    (16000, Machine::BOUTON_A, true), (16150, Machine::BOUTON_A, false),
    (17500, Machine::BOUTON_B, true), (17650, Machine::BOUTON_B, false),
    (19000, Machine::BOUTON_C, true), (19150, Machine::BOUTON_C, false),
    (20500, Machine::BOUTON_C, true), (20650, Machine::BOUTON_C, false),
    (22000, Machine::BOUTON_B, true), (22150, Machine::BOUTON_B, false),
    (23500, Machine::BOUTON_A, true), (23650, Machine::BOUTON_A, false),
    (25000, Machine::BOUTON_B, true), (25150, Machine::BOUTON_B, false),
    (26500, Machine::BOUTON_C, true), (26650, Machine::BOUTON_C, false),
    (28000, Machine::BOUTON_B, true), (28150, Machine::BOUTON_B, false),
    (200000, Machine::BOUTON_B, true), (200150, Machine::BOUTON_B, false),
];

fn fnv(octets: impl Iterator<Item = u8>) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in octets {
        h ^= b as u64;
        h = h.wrapping_mul(0x100_0000_01b3);
    }
    h
}

fn etat_complet(m: &Machine) -> (u64, u64, u64, Vec<u32>) {
    let regs: Vec<u32> = (0..16).map(|r| m.cpu.regs.get_reg(r)).chain([m.cpu.regs.xpsr]).collect();
    (
        fnv(m.bus.sram.data.iter().copied()),
        fnv(m.bus.pram.data.iter().copied()),
        fnv(m.periph.display.vram.iter().flat_map(|p| p.to_le_bytes())),
        regs,
    )
}

fn machine(dump: &str, key: u32, scene: &str, d_affilee: bool) -> Machine {
    let mut m = Machine::new();
    m.device_key = Some(key);
    m.load_firmware_file(dump).unwrap();
    if scene == "boot" {
        m.remplacer_la_pile();
    } else {
        m.restaurer(&Instantane::lire(std::path::Path::new(scene)).unwrap());
    }
    m.is_running = true;
    m.d_affilee = d_affilee;
    m
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let key = u32::from_str_radix(a[1].trim_start_matches("0x"), 16).unwrap();
    let secondes: f64 = a[2].parse().unwrap();
    let scene = a[3].as_str();
    let mut lent = machine(&a[0], key, scene, false);
    let mut vite = machine(&a[0], key, scene, true);
    let fin = (secondes * 96e6) as u64;
    let (mut t, mut avant, mut suivant, mut appels) = (0u64, lent.cpu.cycles, 0usize, 0u64);
    let (mut t_lent, mut t_vite) = (0.0f64, 0.0f64);
    let mut ecart = None;
    while t < fin {
        while scene == "boot" && suivant < SCRIPT.len() && t >= SCRIPT[suivant].0 * 96_000 {
            let (_, b, bas) = SCRIPT[suivant];
            for m in [&mut lent, &mut vite] {
                if bas { m.appuyer(b) } else { m.relacher(b) }
            }
            suivant += 1;
        }
        let c = std::time::Instant::now();
        let r1 = lent.run_frame();
        t_lent += c.elapsed().as_secs_f64();
        let c = std::time::Instant::now();
        let r2 = vite.run_frame();
        t_vite += c.elapsed().as_secs_f64();
        appels += 1;
        let ok1 = matches!(r1, StepResult::Ok(_));
        let ok2 = matches!(r2, StepResult::Ok(_));
        let pareil = ok1 == ok2
            && lent.cpu.cycles == vite.cpu.cycles
            && lent.cpu.regs.pc == vite.cpu.regs.pc
            && lent.periph.display.trames == vite.periph.display.trames
            && (appels % 2000 != 0 || etat_complet(&lent) == etat_complet(&vite));
        if !pareil {
            ecart = Some(format!(
                "run_frame {appels} at {:.3} s: cycles {} vs {}, pc {:#x} vs {:#x}, frames {} vs {}",
                t as f64 / 96e6, lent.cpu.cycles, vite.cpu.cycles, lent.cpu.regs.pc, vite.cpu.regs.pc,
                lent.periph.display.trames, vite.periph.display.trames
            ));
            break;
        }
        if !ok1 {
            ecart = Some(format!("both stopped at run_frame {appels}"));
            break;
        }
        let apres = lent.cpu.cycles;
        t += if apres < avant { apres } else { apres - avant };
        avant = apres;
    }
    let final_pareil = etat_complet(&lent) == etat_complet(&vite);
    let nom = scene.rsplit(['/', '\\']).next().unwrap();
    match ecart {
        None if final_pareil => println!(
            "PASS | {nom} | {appels} run_frame calls, {:.1} s emulated, identical state every call | one at a time {:.1} s, fast loop {:.1} s host",
            t as f64 / 96e6, t_lent, t_vite
        ),
        None => {
            println!("FAIL | {nom} | final SRAM/PRAM/screen/registers differ");
            std::process::exit(1);
        }
        Some(e) => {
            println!("FAIL | {nom} | {e}");
            std::process::exit(1);
        }
    }
}
