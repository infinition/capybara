//! Speed benchmark: host seconds to emulate a window of console time, through
//! run_frame as the app calls it, on one or more scenes.
//!
//! Usage: cargo run --release --example bench_scenes --
//!            <dump.bin> <key hex> <default length s> <runs> <scene>...
//!
//! A scene is `boot` or a recovery point (`.tamastate`), followed by
//! optional suffixes: `@<start s>` to start the window later, and
//! `+<length s>` to give it its own length. For example `boot+120`, or
//! `point.tamastate@60+25` for 25 s starting 60 s after the point. `boot` is
//! a cold boot (battery replaced), pressed through first-time setup by the
//! same button script as `boucle_check`, so it needs nothing but a dump. A
//! recovery point is left alone.
//!
//! The machine is brought to the window's start untimed, then the window is
//! timed. Each scene runs `runs` times and the fastest run is kept, as the
//! one least disturbed by the rest of the computer. Prints one line per
//! scene: host seconds, speed as a multiple of real time, console seconds
//! spent in deep sleep (cheap to emulate), and frames drawn.
//!
//! The figures depend on the computer, the dump and the scene, so compare
//! builds on the same machine with the same arguments, with little else
//! running. `vitesse_probe` measures a single recovery point.

use capybara::emulator::etat::Instantane;
use capybara::emulator::peripherals::snsys::CYCLES_PAR_SECONDE;
use capybara::emulator::{Machine, StepResult};

const CPS: f64 = CYCLES_PAR_SECONDE as f64;

/// Button script for a cold boot: (emulated ms, button, pressed).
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
];

struct Scene {
    m: Machine,
    script: bool,
    suivant: usize,
    /// Emulated cycles since the scene's origin.
    t: u64,
    avant: u64,
}

impl Scene {
    fn new(dump: &str, key: u32, chemin: &str) -> Scene {
        let mut m = Machine::new();
        m.device_key = Some(key);
        m.load_firmware_file(dump).expect("dump");
        let script = chemin == "boot";
        if script {
            m.remplacer_la_pile();
        } else {
            m.restaurer(&Instantane::lire(std::path::Path::new(chemin)).expect("recovery point"));
        }
        m.is_running = true;
        let avant = m.cpu.cycles;
        Scene { m, script, suivant: 0, t: 0, avant }
    }

    /// One run_frame, after the script's presses due by now. Returns false if
    /// the emulation stopped.
    fn trame(&mut self) -> bool {
        while self.script && self.suivant < SCRIPT.len() && self.t >= SCRIPT[self.suivant].0 * 96_000 {
            let (_, b, bas) = SCRIPT[self.suivant];
            if bas { self.m.appuyer(b) } else { self.m.relacher(b) }
            self.suivant += 1;
        }
        let r = self.m.run_frame();
        let apres = self.m.cpu.cycles;
        // The counter restarts from zero when the console wakes from deep
        // sleep.
        self.t += if apres < self.avant { apres } else { apres - self.avant };
        self.avant = apres;
        matches!(r, StepResult::Ok(_))
    }
}

struct Mesure {
    seconds: f64,
    host_s: f64,
    asleep_s: f64,
    frames: u64,
}

/// `<path>[@<start s>][+<length s>]`.
fn lire_scene(spec: &str, longueur: f64) -> (&str, f64, f64) {
    let (reste, longueur) = match spec.rsplit_once('+') {
        Some((s, l)) => (s, l.parse().unwrap_or_else(|_| panic!("length in {spec}"))),
        None => (spec, longueur),
    };
    let (chemin, debut) = match reste.rsplit_once('@') {
        Some((c, d)) => (c, d.parse().unwrap_or_else(|_| panic!("start in {spec}"))),
        None => (reste, 0.0),
    };
    (chemin, debut, longueur)
}

fn une(dump: &str, key: u32, spec: &str, longueur: f64) -> Mesure {
    let (chemin, debut, seconds) = lire_scene(spec, longueur);
    let mut s = Scene::new(dump, key, chemin);
    let debut = (debut * CPS) as u64;
    while s.t < debut {
        if !s.trame() {
            break;
        }
    }
    let fin = debut + (seconds * CPS) as u64;
    let trames0 = s.m.periph.display.trames;
    let mut dort = 0u64;
    let chrono = std::time::Instant::now();
    while s.t < fin {
        let endormie = s.m.en_veille_profonde();
        let t0 = s.t;
        if !s.trame() {
            println!("{spec}: emulation stopped early");
            break;
        }
        if endormie {
            dort += s.t - t0;
        }
    }
    Mesure {
        seconds,
        host_s: chrono.elapsed().as_secs_f64(),
        asleep_s: dort as f64 / CPS,
        frames: s.m.periph.display.trames - trames0,
    }
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    if a.len() < 5 {
        eprintln!("usage: bench_scenes <dump.bin> <key hex> <default length s> <runs> <scene>...");
        eprintln!("  scene: boot | <state.tamastate>, then optional @<start s> and +<length s>");
        std::process::exit(2);
    }
    let key = u32::from_str_radix(a[1].trim_start_matches("0x"), 16).expect("key hex");
    let seconds: f64 = a[2].parse().expect("default length s");
    let reps: usize = a[3].parse::<usize>().expect("runs").max(1);
    println!("{:<34} {:>8} {:>8} {:>8} {:>7}", "scene", "host s", "x real", "asleep s", "frames");
    for spec in &a[4..] {
        let best = (0..reps)
            .map(|_| une(&a[0], key, spec, seconds))
            .min_by(|x, y| x.host_s.total_cmp(&y.host_s))
            .unwrap();
        let nom = spec.rsplit(['/', '\\']).next().unwrap().replace(".tamastate", "");
        println!(
            "{:<34} {:>8.2} {:>8.2} {:>8.1} {:>7}",
            nom, best.host_s, best.seconds / best.host_s, best.asleep_s, best.frames
        );
    }
}

