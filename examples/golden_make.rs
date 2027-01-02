//! Writes a golden reference with the current build: a session folder whose
//! checkpoints also carry the memory hash (SRAM, PRAM and core registers).
//! Later builds replay it with `rejouer`. A change to the emulator that keeps
//! the console's behaviour must reproduce every checkpoint bit for bit; one
//! that changes timing or results shows up at the first checkpoint after the
//! difference.
//!
//! Usage: cargo run --release --example golden_make --
//!            <dump.bin> <key hex> <output folder> <seconds> <scene>
//!
//! The scene is one of:
//! - `boot`: cold boot (battery replaced), pressed through first-time setup
//!   by the same button script as `boucle_check`, left to fall asleep, and
//!   woken by B at 200 s;
//! - a recovery point (`.tamastate`), left alone;
//! - a recorded session folder: its inputs are replayed, and `seconds` is
//!   ignored. This turns a play session into a golden reference.
//!
//! Make the references with a build from before the change, then replay them
//! with a build that has it.
use capybara::emulator::enregistrement::{self, Enregistreur, Evenement};
use capybara::emulator::etat::Instantane;
use capybara::emulator::{Machine, StepResult};
use std::path::Path;

/// (emulated ms, mask bit in `enregistrement::BROCHES`, pressed).
/// Bits: 0 wheel, 1 A, 2 C, 3 B.
const SCRIPT: &[(u64, u8, bool)] = &[
    (3000, 3, true), (3150, 3, false), (4000, 3, true), (4150, 3, false),
    (5000, 3, true), (5150, 3, false), (6000, 3, true), (6150, 3, false),
    (7000, 3, true), (7150, 3, false), (8000, 3, true), (8150, 3, false),
    (9000, 3, true), (9150, 3, false), (10000, 3, true), (10150, 3, false),
    (11000, 3, true), (11150, 3, false), (12000, 3, true), (12150, 3, false),
    (13000, 3, true), (13150, 3, false), (14000, 3, true), (14150, 3, false),
    (16000, 1, true), (16150, 1, false), (17500, 3, true), (17650, 3, false),
    (19000, 2, true), (19150, 2, false), (20500, 2, true), (20650, 2, false),
    (22000, 3, true), (22150, 3, false), (23500, 1, true), (23650, 1, false),
    (25000, 3, true), (25150, 3, false), (26500, 2, true), (26650, 2, false),
    (28000, 3, true), (28150, 3, false),
    (200000, 3, true), (200150, 3, false),
];

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    if a.len() != 5 {
        eprintln!("usage: golden_make <dump.bin> <key hex> <output folder> <seconds> <boot | state.tamastate | session folder>");
        std::process::exit(2);
    }
    let key = u32::from_str_radix(a[1].trim_start_matches("0x"), 16).expect("key hex");
    let sortie = Path::new(&a[2]);
    let secondes: f64 = a[3].parse().expect("seconds");
    let scene = a[4].as_str();
    let mut m = Machine::new();
    m.device_key = Some(key);
    m.load_firmware_file(&a[0]).expect("dump");
    let session = Path::new(scene).join("entrees.txt").exists().then(|| Path::new(scene));
    match (scene, session) {
        (_, Some(d)) => m.restaurer(&Instantane::lire(&d.join("debut.tamastate")).unwrap()),
        ("boot", None) => m.remplacer_la_pile(),
        (chemin, None) => m.restaurer(&Instantane::lire(Path::new(chemin)).unwrap()),
    }
    m.is_running = true;
    std::fs::create_dir_all(sortie).unwrap();
    let (mut rec, etat) = Enregistreur::demarrer(sortie, &m).unwrap();
    rec.riche = true;
    // As in the app, the machine restarts from the state it just wrote.
    m.restaurer(&etat);

    let evenements = session.map(|d| enregistrement::lire(d).unwrap()).unwrap_or_default();
    let fin_session = evenements.iter().map(|(n, _)| *n).max();
    let fin = (secondes * 96e6) as u64;
    let (mut t, mut avant, mut suivant, mut i, mut masque) = (0u64, m.cpu.cycles, 0usize, 0usize, 0u8);
    let mut trames = 0u64;
    rec.entrees(0);
    enregistrement::appliquer_masque(&mut m, 0);
    loop {
        match fin_session {
            Some(f) if trames >= f => break,
            None if t >= fin => break,
            _ => {}
        }
        // Inputs before this run_frame.
        let masque_avant = masque;
        while scene == "boot" && suivant < SCRIPT.len() && t >= SCRIPT[suivant].0 * 96_000 {
            let (_, bit, bas) = SCRIPT[suivant];
            if bas { masque |= 1 << bit } else { masque &= !(1 << bit) }
            suivant += 1;
        }
        let mut reveil = false;
        while i < evenements.len() && evenements[i].0 == trames {
            match evenements[i].1 {
                Evenement::Broches(x) => masque = x,
                Evenement::Reveil => reveil = true,
                Evenement::Horloge(duree) => {
                    m.periph.snsys.avancer_horloge(duree);
                    rec.horloge(duree);
                }
                _ => {}
            }
            i += 1;
        }
        // The app tries a wake before applying a held input; a recorded
        // session says when it succeeded.
        let tenter = if session.is_some() { reveil } else { masque != 0 && masque != masque_avant };
        if tenter && m.reveiller_par_broche() {
            for b in enregistrement::BROCHES {
                m.relacher(b);
            }
            rec.reveil();
            masque = 0;
        } else if masque != masque_avant || (session.is_some() && evenements.iter().any(|(n, e)| *n == trames && matches!(e, Evenement::Broches(_)))) {
            enregistrement::appliquer_masque(&mut m, masque);
            rec.entrees(masque);
        }
        if !matches!(m.run_frame(), StepResult::Ok(_)) {
            println!("emulation stopped at run_frame {trames}");
            break;
        }
        rec.trame(&m);
        trames += 1;
        let apres = m.cpu.cycles;
        t += if apres < avant { apres } else { apres - avant };
        avant = apres;
    }
    println!("{}: {} run_frame calls, {:.1} s of console time", rec.dossier.display(), trames, t as f64 / 96e6);
    rec.terminer(&m);
}
