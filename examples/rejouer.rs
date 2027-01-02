//! Replays a recorded play session, or a golden reference, headless, and
//! checks every checkpoint against the recording.
//!
//! Usage: cargo run --release --example rejouer --
//!            <dump.bin> <key hex> <session folder>
//!
//! A session folder comes from the app run with CAPYBARA_ENREGISTRER set to a
//! folder, or from `golden_make`; see `capybara::emulator::enregistrement` for
//! its format. It must be replayed with the dump it was recorded on.
//!
//! Prints one line: run_frame calls, console seconds, host seconds and speed,
//! then `REPLAY MATCHES` or the number of mismatches. Exits with status 1 on
//! any mismatch, so a script can run a set of sessions before and after a
//! change.
//!
//! REJOUER_MAX=<n> prints the first n mismatches (default 5).
//! REJOUER_TRONCONS=1 also lists the slowest 5 s stretches of console time.
use capybara::emulator::enregistrement::{self, Evenement};
use capybara::emulator::etat::Instantane;
use capybara::emulator::{Machine, StepResult};

const CPS: f64 = 96e6;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    if a.len() != 3 {
        eprintln!("usage: rejouer <dump.bin> <key hex> <session folder>");
        std::process::exit(2);
    }
    let key = u32::from_str_radix(a[1].trim_start_matches("0x"), 16).expect("key hex");
    let dossier = std::path::Path::new(&a[2]);
    let max_affiches: usize = std::env::var("REJOUER_MAX").ok().and_then(|v| v.parse().ok()).unwrap_or(5);
    let evenements = enregistrement::lire(dossier).unwrap_or_else(|e| panic!("entrees.txt: {e}"));
    let mut m = Machine::new();
    m.device_key = Some(key);
    m.load_firmware_file(&a[0]).expect("dump");
    m.restaurer(&Instantane::lire(&dossier.join("debut.tamastate")).expect("debut.tamastate"));
    m.is_running = true;

    let fin = evenements.iter().map(|(n, _)| *n).max().unwrap_or(0);
    let (mut trames, mut i) = (0u64, 0usize);
    let (mut controles, mut riches, mut ecarts, mut reveils, mut changements) = (0, 0, 0usize, 0, 0);
    let mut emules = 0u64;
    let mut avant = m.cpu.cycles;
    // (emulated seconds at the start of the stretch, its length, host seconds)
    let mut troncons: Vec<(f64, f64, f64)> = Vec::new();
    let (mut debut_troncon, mut chrono_troncon) = (0u64, std::time::Instant::now());
    let t0 = std::time::Instant::now();
    loop {
        while i < evenements.len() && evenements[i].0 == trames {
            match evenements[i].1 {
                Evenement::Broches(masque) => {
                    enregistrement::appliquer_masque(&mut m, masque);
                    changements += 1;
                }
                Evenement::Reveil => {
                    if !m.reveiller_par_broche() {
                        println!("frame {trames}: recorded wake, but the console was not asleep");
                        ecarts += 1;
                    }
                    for b in enregistrement::BROCHES {
                        m.relacher(b);
                    }
                    reveils += 1;
                }
                Evenement::Horloge(duree) => m.periph.snsys.avancer_horloge(duree),
                Evenement::Controle { cycles, trames_ecran, empreinte, memoire } => {
                    controles += 1;
                    let ici = (m.cpu.cycles, m.periph.display.trames, enregistrement::empreinte_ecran(&m));
                    let mem_ici = memoire.map(|_| enregistrement::empreinte_memoire(&m));
                    if memoire.is_some() {
                        riches += 1;
                    }
                    if ici != (cycles, trames_ecran, empreinte) || mem_ici != memoire {
                        ecarts += 1;
                        if ecarts <= max_affiches {
                            println!(
                                "frame {trames}: DIVERGED: recorded cycles {cycles} frames {trames_ecran} screen {empreinte:016x} memory {:?}, replay {} {} {:016x} {:?}",
                                memoire.map(|v| format!("{v:016x}")), ici.0, ici.1, ici.2, mem_ici.map(|v| format!("{v:016x}"))
                            );
                        }
                    }
                    let duree = (emules - debut_troncon) as f64 / CPS;
                    if duree > 0.0 {
                        troncons.push((debut_troncon as f64 / CPS, duree, chrono_troncon.elapsed().as_secs_f64()));
                    }
                    debut_troncon = emules;
                    chrono_troncon = std::time::Instant::now();
                }
                Evenement::Fin => {}
            }
            i += 1;
        }
        if trames >= fin {
            break;
        }
        if !matches!(m.run_frame(), StepResult::Ok(_)) {
            println!("frame {trames}: emulation stopped");
            break;
        }
        let apres = m.cpu.cycles;
        emules += if apres < avant { apres } else { apres - avant };
        avant = apres;
        trames += 1;
    }
    let hote = t0.elapsed().as_secs_f64();
    println!(
        "{}: {} run_frame calls, {:.1} s of console time in {:.1} s host ({:.2}x), {} pin changes, {} wakes, {} checkpoints ({} with memory), {}",
        dossier.display(), trames, emules as f64 / CPS, hote, emules as f64 / CPS / hote,
        changements, reveils, controles, riches,
        if ecarts == 0 { "REPLAY MATCHES".to_string() } else { format!("{ecarts} MISMATCHES") }
    );
    if std::env::var_os("REJOUER_TRONCONS").is_some() {
        // Slowest stretches of at least 0.3 s of console time, merged by 5 s.
        let mut par_5s: std::collections::BTreeMap<u64, (f64, f64)> = Default::default();
        for (debut, duree, h) in &troncons {
            let e = par_5s.entry((*debut / 5.0) as u64).or_insert((0.0, 0.0));
            e.0 += duree;
            e.1 += h;
        }
        let mut v: Vec<_> = par_5s.into_iter().filter(|(_, (d, _))| *d >= 0.3).collect();
        v.sort_by(|x, y| (x.1 .0 / x.1 .1).total_cmp(&(y.1 .0 / y.1 .1)));
        println!("slowest 5 s stretches (console time):");
        for (k, (d, h)) in v.iter().take(8) {
            println!("  {:>5}-{:<5} s  {:.2}x", k * 5, k * 5 + 5, d / h);
        }
    }
    if ecarts != 0 {
        std::process::exit(1);
    }
}
