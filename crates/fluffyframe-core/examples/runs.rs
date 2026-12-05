//! Reads an EE.log and prints every run in it (arbitrations, Profit-Taker
//! fights, Eidolon hunts) with each timing's calculation, as the app's run
//! analyzer computes it:
//!
//! `cargo run -p fluffyframe-core --example runs [path/to/EE.log]`
//!
//! Without a path it reads the game's current EE.log (as the app finds it).
//! Runs still in progress at the log's end aren't printed.

use fluffyframe_core::services::arbi_run::{ArbiRecord, CADENCE_EDGES, LUCK_LEVELS, words};
use fluffyframe_core::services::ee_log_path;
use fluffyframe_core::services::eidolon_run::{CAPSHOT_LOCKOUT, EidolonRecord, LIMB_LOCKOUT};
use fluffyframe_core::services::pt_run::{PhaseKind, PtRecord};
use fluffyframe_core::services::run_tracker::{Finished, read_log};

fn main() {
    let path = std::env::args().nth(1).map(Into::into).or_else(|| ee_log_path::resolve(None));
    let Some(path) = path else {
        eprintln!("EE.log not found; pass its path");
        std::process::exit(1);
    };
    let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("reading {}: {e}", path.display()));
    println!("{}\n", path.display());

    let runs = read_log(&String::from_utf8_lossy(&bytes), chrono::Utc::now());
    for done in &runs {
        match done {
            Finished::Arbitration(r) => arbitration(r),
            Finished::ProfitTaker(r) => profit_taker(r),
            Finished::Eidolons(r) => eidolons(r),
        }
        println!();
    }
    println!("{} finished run(s)", runs.len());
}

/// Seconds as "8.111s" or "2:29.052".
fn t(secs: f64) -> String {
    if secs.abs() < 60.0 { format!("{secs:.3}s") } else { format!("{}:{:06.3}", (secs / 60.0) as i64, secs.abs() % 60.0) }
}

fn opt(secs: Option<f64>) -> String {
    secs.map_or("—".into(), t)
}

fn arbitration(r: &ArbiRecord) {
    let num = |n: Option<f64>| n.map_or("—".into(), |n| format!("{n:.1}"));
    println!("== Arbitration: {} [{}] ended {}", r.name.as_deref().unwrap_or(&r.node), if r.completed { "completed" } else { "aborted" }, r.ended_at);
    println!("tileset           {}", r.tileset.as_deref().map(words).unwrap_or_default());
    println!("loaded → end      {}", t(r.duration));
    println!("total             {}  (mission start {} → extraction {})", t(r.total_secs()), opt(r.mission_start), opt(r.extracted));
    println!("active            {}  (total − breaks between waves/rounds: {:?})", t(r.active_secs()), r.pauses);
    println!("drones            {} spawned, {} despawned (unseen 20 s)", r.drones.len(), r.despawned);
    println!("per hour          {}  (drones × 3600 / active)", num(r.drones_per_hour()));
    println!("average gap       {}  ((last spawn − first spawn) / (drones − 1))", opt(r.mean_interval()));
    println!("enemies           {}  (drones included; companions, allies and agents that never tick left out)", r.enemies.map_or("—".into(), |n| n.to_string()));
    println!("per minute        {}  (enemies × 60 / active)", num(r.enemies_per_minute()));
    println!("per drone         {}", num(r.enemies_per_drone()));
    let phases: Vec<String> = r.rotation_phases().iter().map(|p| format!("{}→{} ({})", t(p.0), t(p.1), t(p.2))).collect();
    println!("rotations         {}  [{}]", r.rotations.len(), phases.join(", "));
    println!("  drones in each  {:?}; enemies in each {:?}", r.drones_per_rotation(), r.enemies_per_rotation);
    let c = r.cadence();
    let shares: Vec<String> = c.shares.iter().zip(CADENCE_EDGES.iter().map(|e| format!("<{e}s")).chain(["12s+".into()])).map(|(s, l)| format!("{l} {:.1}%", s * 100.0)).collect();
    println!("cadence           {}; dry ≥12s {:.1}%; peak/10s {}", shares.join(", "), c.dry * 100.0, c.peak_10s);
    let sat = r.saturation("Survival");
    let rows: Vec<String> = sat.rows.iter().map(|(l, s)| format!("{l} {:.1}%", s * 100.0)).collect();
    println!("saturation        {}  ({}+: {:.1}%, coverage {:.1}%; Survival's scale)", rows.join(", "), sat.threshold, sat.above * 100.0, sat.coverage * 100.0);
    let comp: Vec<String> = r.composition.iter().map(|(a, n)| format!("{} {n}", words(a))).collect();
    println!("composition       {}", comp.join(", "));
    if let Some(v) = r.vitus() {
        let levels: Vec<String> = LUCK_LEVELS.iter().enumerate().map(|(i, (_, chance))| format!("{chance} {}", v.at(i))).collect();
        println!("vitus             ≈{:.1} ± {:.1}: {}  (booster on, blessing fresh at the start)", v.mean, v.spread, levels.join(", "));
    }
    let times: Vec<String> = r.drones.iter().map(|d| t(*d)).collect();
    println!("spawn times       {}", times.join(" "));
}

fn profit_taker(r: &PtRecord) {
    println!("== Profit-Taker [{}]  (times since the bounty started)", if r.completed { "killed" } else { "aborted" });
    println!("pre-fight         {}  (first attack phase)", opt(r.pre_fight()));
    println!("fight             {}  (kill {} − first attack {})", opt(r.fight()), opt(r.killed), opt(r.fight_start));
    println!("total             {}", t(r.duration));
    println!("shields           {}  (Σ phase start → first limb)", t(r.shields_total()));
    println!("limbs             {}  (Σ first limb → last limb)", t(r.limbs_total()));
    println!("pylons            {}  (Σ pylon phase → next attack)", t(r.pylons_total()));
    println!("body              {}  (kill − final phase's last limb)", opt(r.body()));
    let (mut attack, mut pylons) = (0, 0);
    for p in &r.phases {
        match p.kind {
            PhaseKind::Attack => {
                attack += 1;
                println!("  phase {attack} at {}: {}  (shield {}, limbs {})", t(p.start), opt(p.duration()), opt(p.shield_time()), opt(p.limbs_time()));
                let shields: Vec<String> = p.shield_elements().into_iter().map(|(e, d)| format!("{} {}", e.trim_start_matches("DT_"), opt(d))).collect();
                println!("    shield elements  {}", shields.join(", "));
                let limbs: Vec<String> = p.limb_breaks().into_iter().map(|(l, d)| format!("{l} +{}", t(d))).collect();
                println!("    limbs            {}", limbs.join(", "));
            }
            PhaseKind::Pylons => {
                pylons += 1;
                println!("  pylons {pylons} at {}: {}", t(p.start), opt(p.duration()));
            }
        }
    }
}

fn eidolons(r: &EidolonRecord) {
    let at = |v: f64| t(r.since_arrival(v));
    println!("== Eidolon hunt: {} capture(s){}  (times since arriving in the Plains)", r.captures(), if r.completed() { ", Tridolon" } else { "" });
    let last_arcane = r.eidolons.iter().filter_map(|e| e.arcane_at()).reduce(f64::max);
    println!(
        "real time         {}  (last arcane {} − night {})",
        opt(r.real_time()),
        opt(last_arcane.map(|v| r.since_arrival(v))),
        opt(r.night.map(|v| r.since_arrival(v)))
    );
    println!("extraction        {}  (back in town)", t(r.extraction_time()));
    println!("load              {}  (town gate → in the Plains)", opt(r.load));
    println!("last limb         {}", opt(r.last_limb()));
    println!("median limb break {}", opt(r.median_limb_break()));
    for (i, e) in r.eidolons.iter().enumerate() {
        println!("  -- {:?} [{}]", e.kind, if e.captured.is_some() { "captured" } else { "not captured" });
        let extras: Vec<String> = r.water_extras(i).into_iter().map(|x| format!("+{}", t(x))).collect();
        println!("    water limb     {} {}  (first limb {} − spawn {})", opt(e.water_limb()), extras.join(" "), opt(e.limbs.first().map(|v| r.since_arrival(*v))), at(e.spawned));
        for (n, (w, b)) in e.limbs.windows(2).zip(e.limb_breaks()).enumerate() {
            println!("    limb {}         {}  (({} − {}) − {LIMB_LOCKOUT})", n + 2, t(b), at(w[1]), at(w[0]));
        }
        println!("    last limb      {}", opt(e.last_limb().map(|v| r.since_arrival(v))));
        let arcane = if e.arcane.is_some() { "arcane" } else { "capture + 15 s" };
        println!(
            "    capshot        {}  ({arcane} {} − last limb {} − {CAPSHOT_LOCKOUT})",
            opt(e.capshot()),
            opt(e.arcane_at().map(|v| r.since_arrival(v))),
            opt(e.last_limb().map(|v| r.since_arrival(v)))
        );
        if let Some((shrine, shard)) = e.shrine_time(r.prev_arcane(i)) {
            println!(
                "    shrine         {} +{}  (enabled {} − previous arcane {}; shard after {})",
                t(shrine),
                opt(shard),
                opt(e.shrine.map(|v| r.since_arrival(v))),
                opt(r.prev_arcane(i).map(|v| r.since_arrival(v))),
                opt(shard)
            );
        }
    }
}
