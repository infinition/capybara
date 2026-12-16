//! Differential check of the TE-wait skip.
//!
//! Usage: cargo run --release --example te_skip_check --
//!            <dump.bin> <key hex> <emulated seconds> [state.tamastate]
//!
//! Without a state: cold boot (battery replaced), press OK through the setup
//! screens, explore a little, then leave the console alone so it dims and
//! falls asleep. With a state: restore it and press nothing (alarm wakes).
//!
//! Runs the same script twice, interpreting every instruction and with the
//! TE-wait skip on, and compares every frame (pixels and arrival time), the console
//! clock, the sleep/wake timeline and the final SRAM. Time is the sum of the
//! cycles each step reports, which runs on across the core resets that wakes
//! cause. EXPLORE=1 runs only the skip machine and prints the timeline. Both
//! machines skip the deep-sleep WFI (checked on its own by veille_check), so
//! the TE-wait skip is the only difference between them.

use capybara::emulator::etat::Instantane;
use capybara::emulator::{Machine, StepResult};

const CPS: u64 = 96_000_000;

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
    // Every edition is asleep by now (121.8 s): wake it with a button, and
    // let it doze off again.
    (200000, Machine::BOUTON_B, true), (200150, Machine::BOUTON_B, false),
];

struct Run {
    frames: Vec<(u64, u64)>, // (pixel hash, emulated cycle)
    events: Vec<(u64, String)>,
    asleep_cycles: u64,
    te_skipped: u64,
    host_s: f64,
    stop: String,
    /// Lowest and highest stack pointer seen: the stack's extent.
    sp_range: (u32, u32),
    m: Machine,
}

fn fnv(pixels: &[u16]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for p in pixels {
        for b in p.to_le_bytes() {
            h ^= b as u64;
            h = h.wrapping_mul(0x100_0000_01b3);
        }
    }
    h
}

fn run(path: &str, key: u32, state: Option<&str>, skip: bool, seconds: f64) -> Run {
    let mut m = Machine::new();
    m.device_key = Some(key);
    let report = m.load_firmware_file(path).expect("load");
    assert!(report.bootable, "not bootable (wrong key?)");
    match state {
        Some(s) => m.restaurer(&Instantane::lire(std::path::Path::new(s)).expect("state")),
        None => m.remplacer_la_pile(),
    }
    m.saut_attente_te = skip;
    m.saut_veille = true;
    m.is_running = true;

    let end = (seconds * CPS as f64) as u64;
    let per_ms = CPS / 1000;
    let mut t: u64 = 0;
    let mut next = 0;
    let mut r = Run {
        frames: Vec::new(), events: Vec::new(), asleep_cycles: 0, te_skipped: 0,
        host_s: 0.0, stop: String::new(), m: Machine::new(),
        sp_range: (u32::MAX, 0),
    };
    let mut seen = m.periph.display.trames;
    let mut asleep = m.en_veille_profonde();
    let mut last_cycles = m.cpu.cycles;
    let t0 = std::time::Instant::now();
    while t < end {
        while state.is_none() && next < SCRIPT.len() && t >= SCRIPT[next].0 * per_ms {
            let (_, b, down) = SCRIPT[next];
            if down { m.appuyer(b) } else { m.relacher(b) }
            next += 1;
        }
        let pc = m.cpu.regs.pc;
        let was_asleep = m.en_veille_profonde();
        let n = match m.step_ou_attendre() {
            StepResult::Ok(n) => n as u64,
            StepResult::Halt => { r.stop = format!("halt@{:#x}", m.cpu.regs.pc); break; }
            StepResult::Undefined(op) => { r.stop = format!("undefined {op:#06x}@{:#x}", m.cpu.regs.pc); break; }
            StepResult::Breakpoint => { r.stop = "breakpoint".into(); break; }
        };
        // A skipped wait leaves the PC on the loop head and reports many cycles.
        if skip && n > 64 && m.cpu.regs.pc == pc {
            r.te_skipped += n;
        }
        if was_asleep { r.asleep_cycles += n; }
        t += n;
        let now_asleep = m.en_veille_profonde();
        if now_asleep != asleep {
            asleep = now_asleep;
            r.events.push((t, if asleep { "sleep".into() } else { "awake".into() }));
        }
        if m.cpu.cycles < last_cycles {
            r.events.push((t, "core reset".into()));
        }
        last_cycles = m.cpu.cycles;
        if m.periph.display.trames != seen {
            seen = m.periph.display.trames;
            r.frames.push((fnv(&m.periph.display.vram), t));
        }
        let sp = m.cpu.regs.get_sp();
        r.sp_range = (r.sp_range.0.min(sp), r.sp_range.1.max(sp));
    }
    r.host_s = t0.elapsed().as_secs_f64();
    r.m = m;
    r
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let path = &a[0];
    let key = u32::from_str_radix(a[1].trim_start_matches("0x"), 16).unwrap();
    let seconds: f64 = a[2].parse().unwrap();
    let state = a.get(3).map(|s| s.as_str());
    let name = std::path::Path::new(path).file_stem().unwrap().to_string_lossy().to_string();

    let probe = {
        let mut m = Machine::new();
        m.device_key = Some(key);
        m.load_firmware_file(path).expect("load");
        m.attente_te().0
    };
    println!("== {name}");
    println!("TE wait pattern : {}", probe.map_or("NOT FOUND".to_string(), |d| format!("flash {d:#x}")));

    let show = |r: &Run, label: &str| {
        println!(
            "{label:<11}: {} frames, {:.1} s host, asleep {:.1} s, skipped {:.1} s, rtc {} s {}",
            r.frames.len(), r.host_s, r.asleep_cycles as f64 / CPS as f64,
            r.te_skipped as f64 / CPS as f64,
            r.m.periph.snsys.secondes, r.stop
        );
        let ev: Vec<String> = r.events.iter().take(24)
            .map(|(t, e)| format!("{e}@{:.2}", *t as f64 / CPS as f64)).collect();
        println!("             events: {}", ev.join(" "));
    };

    let s = run(path, key, state, true, seconds);
    show(&s, "with skip");
    if std::env::var_os("EXPLORE").is_some() {
        return;
    }
    let i = run(path, key, state, false, seconds);
    show(&i, "interpreted");

    let mut mismatches = 0;
    let mut max_drift: i64 = 0;
    let mut distinct = std::collections::HashSet::new();
    for (k, (x, y)) in i.frames.iter().zip(&s.frames).enumerate() {
        distinct.insert(x.0);
        max_drift = max_drift.max((y.1 as i64 - x.1 as i64).abs());
        if x.0 != y.0 {
            mismatches += 1;
            if mismatches <= 5 {
                println!("  frame {k}: pixels differ at {:.3} s", x.1 as f64 / CPS as f64);
            }
        }
    }
    // The two runs stop on the cycle budget, rarely on the same instruction,
    // so their stacks hold different frames at the end. Differences inside
    // the stack's extent (lowest stack pointer seen up to the initial one in
    // the vector table) are expected; outside it is the game's own data,
    // which must match.
    let top = u32::from_le_bytes(i.m.bus.pram.data[0..4].try_into().unwrap())
        .max(i.sp_range.1).max(s.sp_range.1);
    let bottom = i.sp_range.0.min(s.sp_range.0);
    let (mut in_stack, mut outside) = (0, Vec::new());
    for (k, (x, y)) in i.m.bus.sram.data.iter().zip(&s.m.bus.sram.data).enumerate() {
        if x != y {
            let addr = 0x1800_0000 + k as u32;
            if (bottom..top).contains(&addr) { in_stack += 1 } else { outside.push(addr) }
        }
    }
    println!(
        "SRAM       : stack {:#010x}..{:#010x}, {} bytes differ inside it, {} outside",
        bottom, top, in_stack, outside.len()
    );
    for addr in outside.iter().take(12) {
        println!("    outside the stack: {addr:#010x}");
    }
    // Same events in the same order, each within a millisecond.
    let same_events = i.events.len() == s.events.len()
        && i.events.iter().zip(&s.events).all(|(x, y)| x.1 == y.1 && x.0.abs_diff(y.0) < CPS / 1000);
    let pass = mismatches == 0 && i.frames.len() == s.frames.len() && same_events && outside.is_empty()
        && i.m.periph.snsys.secondes == s.m.periph.snsys.secondes && i.stop == s.stop;
    println!(
        "result     : {} | frames {} vs {}, {} distinct, {} with pixel changes, max drift {:.1} us | events {} | rtc {} vs {} | SRAM outside the stack {}",
        if pass { "PASS" } else { "FAIL" },
        i.frames.len(), s.frames.len(), distinct.len(), mismatches, max_drift as f64 / 96.0,
        if same_events { "identical" } else { "DIFFER" },
        i.m.periph.snsys.secondes, s.m.periph.snsys.secondes, outside.len()
    );
    if !pass {
        std::process::exit(1);
    }
}
