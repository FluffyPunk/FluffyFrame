//! Captures the relic reward reader's region of the game's window as a PGM:
//! `cargo run -p fluffyframe-overlay --example capture -- out.pgm [left top width height]`.

use std::time::Instant;

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let out = args.first().map_or("capture.pgm", String::as_str);
    let region = match args.get(1..5) {
        Some(r) => [r[0].parse()?, r[1].parse()?, r[2].parse()?, r[3].parse()?],
        None => [0.15, 0.28, 0.70, 0.26],
    };
    let start = Instant::now();
    let gray = fluffyframe_overlay::capture::game_region(region)?;
    eprintln!("{}x{} in {:?}", gray.width, gray.height, start.elapsed());
    let mut pgm = format!("P5\n{} {}\n255\n", gray.width, gray.height).into_bytes();
    pgm.extend_from_slice(&gray.pixels);
    std::fs::write(out, pgm)?;
    Ok(())
}
