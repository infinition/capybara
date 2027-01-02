//! Self-test of the session recorder on a real dump, without the app: boots
//! the dump and presses through setup, starts a recording midway the way the
//! app does (state written, then restored into the live machine), keeps
//! pressing buttons, including a wake from deep sleep, then stops.
//!
//! Usage: cargo run --release --example enregistrement_test --
//!            <dump.bin> <key hex> <output folder>
//!
//! Then replay the session folder it prints with `rejouer`, which must report
//! `REPLAY MATCHES`.
use capybara::emulator::enregistrement::{appliquer_masque, Enregistreur};
use capybara::emulator::{Machine, StepResult};

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    if a.len() != 3 {
        eprintln!("usage: enregistrement_test <dump.bin> <key hex> <output folder>");
        std::process::exit(2);
    }
    let key = u32::from_str_radix(a[1].trim_start_matches("0x"), 16).expect("key hex");
    let mut m = Machine::new();
    m.device_key = Some(key);
    m.load_firmware_file(&a[0]).expect("dump");
    m.remplacer_la_pile();
    m.is_running = true;

    // (run_frame index, mask): presses during setup, roughly every 0.5 s.
    let mut script: Vec<(u64, u8)> = Vec::new();
    for k in 0..40u64 {
        let bouton = [1u8 << 3, 1 << 3, 1 << 1, 1 << 2][(k % 4) as usize];
        script.push((2000 + k * 1600, bouton));
        script.push((2000 + k * 1600 + 300, 0));
    }
    let debut_enregistrement = 20_000u64;
    let mut rec: Option<Enregistreur> = None;
    let mut n = 0u64;
    let mut s = 0usize;
    let mut reveils = 0;
    while n < 700_000 {
        if n == debut_enregistrement {
            let (e, etat) = Enregistreur::demarrer(std::path::Path::new(&a[2]), &m).unwrap();
            m.restaurer(&etat);
            println!("recording into {}", e.dossier.display());
            rec = Some(e);
        }
        // Wake attempts while asleep, as the app makes them when a button is held.
        let mut masque = None;
        while s < script.len() && script[s].0 == n {
            masque = Some(script[s].1);
            s += 1;
        }
        if n == 600_000 {
            masque = Some(1 << 3);
        }
        if masque.is_some_and(|x| x != 0) && m.reveiller_par_broche() {
            for b in capybara::emulator::enregistrement::BROCHES {
                m.relacher(b);
            }
            reveils += 1;
            if let Some(e) = rec.as_mut() {
                e.reveil();
            }
        } else if let Some(x) = masque {
            appliquer_masque(&mut m, x);
            if let Some(e) = rec.as_mut() {
                e.entrees(x);
            }
        }
        if !matches!(m.run_frame(), StepResult::Ok(_)) {
            println!("stopped");
            break;
        }
        if let Some(e) = rec.as_mut() {
            e.trame(&m);
        }
        n += 1;
    }
    println!("{} wakes; asleep at end: {}", reveils, m.en_veille_profonde());
    rec.unwrap().terminer(&m);
}
