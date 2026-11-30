//! Replays a saved EE.log into a file as the game would write it, keeping the
//! lines' timing, so the app (and its overlays) can be watched on an old run:
//!
//! `cargo run -p fluffyframe-core --example replay -- <saved EE.log> <target> [--speed N] [--from SECS] [--to SECS]`
//!
//! 1. Run this: it empties `<target>` and waits.
//! 2. Start the app following it: `FLUFFYFRAME_EE_LOG=<target> cargo run --release`.
//!    (The app follows the newest EE.log it knows of, and the target is.)
//! 3. Press Enter here. `--speed 10` plays ten times faster; `--from`/`--to`
//!    pick a stretch by the log's own clock (the first number on each line).

use std::io::{BufRead, Write};
use std::time::{Duration, Instant};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let flag = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).and_then(|v| v.parse::<f64>().ok());
    let positional: Vec<&String> = args.iter().enumerate().filter(|(i, a)| !a.starts_with("--") && (*i == 0 || !args[i - 1].starts_with("--"))).map(|(_, a)| a).collect();
    let [source, target] = positional[..] else {
        eprintln!("usage: replay <saved EE.log> <target> [--speed N] [--from SECS] [--to SECS]");
        std::process::exit(2);
    };
    let speed = flag("--speed").unwrap_or(1.0).max(0.001);
    let (from, to) = (flag("--from").unwrap_or(0.0), flag("--to").unwrap_or(f64::MAX));

    let bytes = std::fs::read(source).unwrap_or_else(|e| panic!("reading {source}: {e}"));
    let text = String::from_utf8_lossy(&bytes);
    let mut out = std::fs::File::create(target).unwrap_or_else(|e| panic!("creating {target}: {e}"));
    println!("{target} is empty. Start the app with FLUFFYFRAME_EE_LOG={target}, then press Enter.");
    std::io::stdin().lock().read_line(&mut String::new()).ok();

    // Log time → wall time: the first line written is "now".
    let mut clock: Option<(f64, Instant)> = None;
    let mut in_range = false;
    let mut written = 0usize;
    for line in text.lines() {
        // Lines without a time continue the one before (long dialogs).
        if let Some(at) = line.split_whitespace().next().and_then(|t| t.parse::<f64>().ok()) {
            if at > to {
                break;
            }
            in_range = at >= from;
            if in_range {
                let (start, wall) = *clock.get_or_insert((at, Instant::now()));
                let due = wall + Duration::from_secs_f64(((at - start) / speed).max(0.0));
                if let Some(wait) = due.checked_duration_since(Instant::now()) {
                    std::thread::sleep(wait);
                }
                if written.is_multiple_of(2000) {
                    println!("log time {at:.1}");
                }
            }
        }
        if in_range {
            writeln!(out, "{line}").expect("writing the target");
            out.flush().ok();
            written += 1;
        }
    }
    println!("done: {written} lines");
}
