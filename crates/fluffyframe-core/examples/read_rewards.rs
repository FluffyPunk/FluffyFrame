//! Reads a screenshot's text the way the relic reward reader does, for tuning:
//! `cargo run --release -p fluffyframe-core --example read_rewards -- shot.png [left top width height]`
//! (the region as fractions of the image; by default the reader's).
//! `SCRIPT=cyrillic|korean|cjk` reads a Russian or Ukrainian, Korean, or Chinese or Japanese game.

use std::time::Instant;

use fluffyframe_core::services::ocr::{Ocr, Script};
use fluffyframe_core::services::relic_rewards;

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let image = image::open(args.first().expect("a screenshot"))?.into_rgb8();
    let region = match args[1..] {
        [ref l, ref t, ref w, ref h] => [l.parse()?, t.parse()?, w.parse()?, h.parse()?],
        _ => relic_rewards::NAME_BAND,
    };
    let (iw, ih) = (image.width() as f32, image.height() as f32);
    let (x, y) = ((region[0] * iw) as u32, (region[1] * ih) as u32);
    let (w, h) = ((region[2] * iw) as u32, (region[3] * ih) as u32);
    // As captured: each pixel's brightest channel.
    let gray: Vec<u8> =
        (y..y + h).flat_map(|py| (x..x + w).map(move |px| (px, py))).map(|(px, py)| image.get_pixel(px, py).0.into_iter().max().unwrap()).collect();

    let start = Instant::now();
    let script = match std::env::var("SCRIPT").as_deref() {
        Ok("cyrillic") => Script::Cyrillic,
        Ok("korean") => Script::Korean,
        Ok("cjk") => Script::ChineseJapanese,
        _ => Script::Latin,
    };
    let ocr = Ocr::load(script)?;
    let boxes = ocr.read(&gray, w, h)?;
    eprintln!("read in {:?}", start.elapsed());
    for b in boxes {
        println!("{:5.0} {:5.0} {:5.0} {:5.0}  {}", b.left, b.top, b.right, b.bottom, b.text);
    }
    Ok(())
}
