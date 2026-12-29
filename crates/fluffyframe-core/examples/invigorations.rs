//! Prints the Helminth invigorations predicted for any player name and week, as
//! the dashboard computes them, to check against the game or browse.wf's oracle:
//!
//! `cargo run -p fluffyframe-core --example invigorations -- <player name> [options]`
//!
//! - `--week <index | YYYY-MM-DD>`: the first week to print (default: the current one)
//! - `--count <N>`: how many weeks (default 4)
//! - `--last <A,B,C>`: the warframes offered the week before, which the draw leaves out
//! - `--rolled <A,B,C>`: the warframes the game already offers in the first week
//! - `--without <A,B,...>`: leaves warframes out of the game's list, as before the update
//!   that added them (the list's length and order change every draw)
//!
//! Without `--last` or `--rolled` the first week's warframes are a guess, and the
//! later weeks chain from it. The warframe list comes from DE's export, downloaded
//! into the app's cache on first use.

use chrono::{DateTime, NaiveDate, Utc};
use fluffyframe_core::services::invigorations::{plan, week_index, week_start};
use fluffyframe_core::services::item_database::{ItemDb, ItemDbBuilder};
use fluffyframe_core::services::public_export;

const USAGE: &str = "usage: invigorations <player name> [--week <index | YYYY-MM-DD>] [--count N] [--last A,B,C | --rolled A,B,C] [--without A,B,...]";

fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), String> {
    let (mut name, mut now, mut count, mut last, mut rolled, mut without) = (None, Utc::now(), 4, None, None, None);
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        let mut value = || args.next().ok_or(format!("{arg} needs a value\n{USAGE}"));
        match arg.as_str() {
            "--week" => now = parse_week(&value()?)?,
            "--count" => count = value()?.parse().map_err(|e| format!("--count: {e}"))?,
            "--last" => last = Some(value()?),
            "--rolled" => rolled = Some(value()?),
            "--without" => without = Some(value()?),
            _ if name.is_none() && !arg.starts_with("--") => name = Some(arg),
            _ => return Err(format!("unexpected argument {arg}\n{USAGE}")),
        }
    }
    let name = name.ok_or(USAGE)?;
    // Cross-platform names carry a "#1234" suffix the seed leaves out.
    let name = name.split('#').next().unwrap_or(&name);

    let mut builder = ItemDbBuilder::default();
    public_export::load(&|_| {}, |file, manifest| builder.add(file, manifest)).map_err(|e| format!("game data: {e:#}"))?;
    let mut db = builder.finish();
    if let Some(names) = without {
        let removed = parse_suits(&db, &names)?;
        db.invigoration_suits.retain(|s| !removed.contains(s));
    }

    let first = week_index(now);
    let seen = match (last, rolled) {
        (Some(_), Some(_)) => return Err(format!("--last and --rolled exclude each other\n{USAGE}")),
        (Some(names), None) => Some((first - 1, parse_offered(&db, &names)?)),
        (None, Some(names)) => Some((first, parse_offered(&db, &names)?)),
        (None, None) => None,
    };

    println!("{name}, {} warframes in the draw", db.invigoration_suits.len());
    for week in plan(name, &db.invigoration_suits, seen.as_ref().map(|(w, s)| (*w, s.as_slice())), now, count) {
        let source = match &seen {
            _ if week.from_inventory => "warframes given",
            None if week.index == first => "warframes estimated: last week's unknown",
            _ => "calculated",
        };
        println!("\nweek {} from {}  ({source})", week.index, week_start(week.index).format("%Y-%m-%d"));
        let o = &week.offerings;
        for ((suit, offensive), utility) in o.suits.iter().zip(&o.offensive).zip(&o.utility) {
            println!("  {:<16} {offensive:<20} {utility}", suit_name(&db, suit));
        }
    }
    Ok(())
}

/// A week index, or any date in the week.
fn parse_week(s: &str) -> Result<DateTime<Utc>, String> {
    if let Ok(index) = s.parse::<u32>() {
        return Ok(week_start(index.into()));
    }
    let date: NaiveDate = s.parse().map_err(|e| format!("--week {s}: {e}"))?;
    Ok(date.and_time(chrono::NaiveTime::MIN).and_utc())
}

/// Base suits by warframe name. A mistyped name is an error: it would silently change the draw.
fn parse_suits(db: &ItemDb, names: &str) -> Result<Vec<String>, String> {
    let mut suits: Vec<String> = Vec::new();
    for name in names.split(',').map(str::trim) {
        let suit = db.invigoration_suits.iter().find(|s| suit_name(db, s).eq_ignore_ascii_case(name));
        let suit = suit.ok_or_else(|| format!("unknown warframe {name:?}"))?;
        if !suits.contains(suit) {
            suits.push(suit.clone());
        }
    }
    Ok(suits)
}

/// One week's three offered warframes.
fn parse_offered(db: &ItemDb, names: &str) -> Result<Vec<String>, String> {
    let suits = parse_suits(db, names)?;
    if suits.len() == 3 { Ok(suits) } else { Err(format!("expected 3 different warframes, got {names:?}")) }
}

fn suit_name<'a>(db: &'a ItemDb, suit: &'a str) -> &'a str {
    db.suit_names.get(suit).map_or(suit, String::as_str)
}
