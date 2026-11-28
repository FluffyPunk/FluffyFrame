//! Text recognition for the relic reward screen, nothing to install: ocrs (a
//! pure-Rust OCR engine) finds the text in any script and reads Latin;
//! PaddleOCR models read Cyrillic, Korean, and Chinese and Japanese, run on
//! the same engine. Only the models the game's language needs are downloaded,
//! once, into the cache, checked against pinned hashes. The engine is loaded
//! only while a screen is read: ~150 MB for a fraction of a second, nothing
//! in between.

use anyhow::{Context, bail};
use ocrs::{ImageSource, OcrEngine, OcrEngineParams, TextItem};
use rten_tensor::NdTensor;
use rten_tensor::prelude::*;
use sha2::{Digest, Sha256};

use super::{atomic_file, http};
use crate::config::paths;

/// The script the game's text is in, which decides the model that reads it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Script {
    Latin,
    Cyrillic,
    Korean,
    /// Chinese (simplified and traditional) and Japanese: one model reads both.
    ChineseJapanese,
}

struct ModelFile {
    /// Its name in the cache.
    name: &'static str,
    url: &'static str,
    sha256: &'static str,
}

// The ocrs project's models (its URLs aren't promised to last; the hashes pin
// the files this was tested with).
const DETECTION: ModelFile = ModelFile {
    name: "text-detection.onnx",
    url: "https://ocrs-models.s3-accelerate.amazonaws.com/text-detection.onnx",
    sha256: "a917b23dbd9524b465df7e922641b3ff2981623df4ded5a0234004ef2fee7cfe",
};
const LATIN: ModelFile = ModelFile {
    name: "text-recognition.onnx",
    url: "https://ocrs-models.s3-accelerate.amazonaws.com/text-recognition.onnx",
    sha256: "86c145c2edb96c8caed5b1ebb8f44d706408922211451c309c625157dd6061c5",
};

/// A PaddleOCR recognition model as PaddlePaddle exports it (Apache-2.0): the
/// model, and its `inference.yml`, which lists the characters it reads.
struct Paddle {
    model: ModelFile,
    config: ModelFile,
}

/// East Slavic: Ukrainian, Russian and Belarusian letters, and English.
const CYRILLIC: Paddle = Paddle {
    model: ModelFile {
        name: "eslav-recognition.onnx",
        url: "https://huggingface.co/PaddlePaddle/eslav_PP-OCRv5_mobile_rec_onnx/resolve/main/inference.onnx",
        sha256: "b3018ef2b09a0250b6e0c8e871c927098363e5fd4df890cc68e8358eb0aaf1bd",
    },
    config: ModelFile {
        name: "eslav-recognition.yml",
        url: "https://huggingface.co/PaddlePaddle/eslav_PP-OCRv5_mobile_rec_onnx/resolve/main/inference.yml",
        sha256: "025039bac23eb4a308efcefa4d58eab3af440767815c6ba6938468bf6353ee5a",
    },
};
const KOREAN: Paddle = Paddle {
    model: ModelFile {
        name: "korean-recognition.onnx",
        url: "https://huggingface.co/PaddlePaddle/korean_PP-OCRv5_mobile_rec_onnx/resolve/main/inference.onnx",
        sha256: "92f0b7785e64fc9090106a241cf4c1eb97472824558272751b88a2a4476d3a08",
    },
    config: ModelFile {
        name: "korean-recognition.yml",
        url: "https://huggingface.co/PaddlePaddle/korean_PP-OCRv5_mobile_rec_onnx/resolve/main/inference.yml",
        sha256: "f757fa1c40e99edcf27e9cce879b93eb2a51fa46f5ef39095689b8c37dd75998",
    },
};
/// PaddleOCR's main model: Chinese (both scripts), Japanese and English.
const CHINESE_JAPANESE: Paddle = Paddle {
    model: ModelFile {
        name: "chinese-japanese-recognition.onnx",
        url: "https://huggingface.co/PaddlePaddle/PP-OCRv5_mobile_rec_onnx/resolve/main/inference.onnx",
        sha256: "da72dc72ca4dc220df0dfde68c1dedc31c58d3e76a25871122e5056227d50092",
    },
    config: ModelFile {
        name: "chinese-japanese-recognition.yml",
        url: "https://huggingface.co/PaddlePaddle/PP-OCRv5_mobile_rec_onnx/resolve/main/inference.yml",
        sha256: "5dfeb2777f6d0db8177d8128a8acfcf6e6276dc4ac73ea3bf0dc06d6a5e85d8e",
    },
};
/// The height PaddleOCR's models read lines at.
const PADDLE_HEIGHT: usize = 48;

/// Characters item names use in Latin script: recognising nothing else
/// avoids look-alikes.
const ALLOWED: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789 -'&";

/// A gap between words wider than this many times their height parts two
/// pieces of text (names side by side); spaces within a name are narrower.
const PIECE_GAP: f32 = 1.5;

/// A piece of text and where it is (pixels).
#[derive(Debug, Clone, PartialEq)]
pub struct TextBox {
    pub text: String,
    pub left: f32,
    pub right: f32,
    pub top: f32,
    pub bottom: f32,
}

impl TextBox {
    pub fn height(&self) -> f32 {
        self.bottom - self.top
    }
    pub fn center(&self) -> f32 {
        (self.left + self.right) / 2.0
    }
}

/// The PaddleOCR model for `script` (`None`: ocrs reads it).
fn paddle_for(script: Script) -> Option<&'static Paddle> {
    match script {
        Script::Latin => None,
        Script::Cyrillic => Some(&CYRILLIC),
        Script::Korean => Some(&KOREAN),
        Script::ChineseJapanese => Some(&CHINESE_JAPANESE),
    }
}

fn files(script: Script) -> Vec<&'static ModelFile> {
    match paddle_for(script) {
        None => vec![&DETECTION, &LATIN],
        Some(p) => vec![&DETECTION, &p.model, &p.config],
    }
}

fn model_path(model: &ModelFile) -> std::path::PathBuf {
    paths::cache_file(&format!("ocr/{}", model.name))
}

fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

/// Downloads the files `script` needs that aren't cached yet (or don't match
/// their hash).
pub fn download_models(script: Script) -> crate::Result<()> {
    for file in files(script) {
        let path = model_path(file);
        if std::fs::read(&path).is_ok_and(|b| sha256_hex(&b) == file.sha256) {
            continue;
        }
        log::info!("downloading OCR model {}", file.name);
        let bytes = http::get_bytes(file.url)?;
        if sha256_hex(&bytes) != file.sha256 {
            bail!("OCR model {} doesn't match its expected hash", file.name);
        }
        atomic_file::write(&path, &bytes)?;
    }
    Ok(())
}

fn load(model: &ModelFile) -> crate::Result<rten::Model> {
    rten::Model::load_file(model_path(model)).with_context(|| format!("loading OCR model {}", model.name))
}

/// A PaddleOCR model and the characters its outputs stand for.
struct PaddleModel {
    model: rten::Model,
    chars: Vec<String>,
}

/// A loaded engine. Drop it when done: it holds the models.
pub struct Ocr {
    engine: OcrEngine,
    /// The model reading the text when it isn't Latin (ocrs reads Latin).
    paddle: Option<PaddleModel>,
}

impl Ocr {
    /// Loads the models for `script`, downloading them first if needed.
    pub fn load(script: Script) -> crate::Result<Self> {
        download_models(script)?;
        let paddle = paddle_for(script);
        let engine = OcrEngine::new(OcrEngineParams {
            detection_model: Some(load(&DETECTION)?),
            recognition_model: if paddle.is_none() { Some(load(&LATIN)?) } else { None },
            allowed_chars: Some(ALLOWED.into()),
            ..Default::default()
        })?;
        let paddle = match paddle {
            Some(p) => {
                let config = std::fs::read_to_string(model_path(&p.config))?;
                let chars = paddle_chars(&config);
                if chars.is_empty() {
                    bail!("no characters in {}", p.config.name);
                }
                Some(PaddleModel { model: load(&p.model)?, chars })
            }
            None => None,
        };
        Ok(Self { engine, paddle })
    }

    /// The text of a greyscale image (`width` × `height`, one byte a pixel),
    /// in pieces: lines split where words are far apart, so names side by
    /// side (one per card) are read apart.
    pub fn read(&self, gray: &[u8], width: u32, height: u32) -> crate::Result<Vec<TextBox>> {
        let input = self.engine.prepare_input(ImageSource::from_bytes(gray, (width, height))?)?;
        let words = self.engine.detect_words(&input)?;
        let pieces: Vec<_> = self
            .engine
            .find_text_lines(&input, &words)
            .into_iter()
            .flat_map(|line| {
                let mut spans: Vec<((f32, f32, f32), _)> = line
                    .into_iter()
                    .map(|word| {
                        let xs = word.corners().map(|p| p.x);
                        let left = xs.iter().copied().fold(f32::MAX, f32::min);
                        let right = xs.iter().copied().fold(f32::MIN, f32::max);
                        ((left, right, word.width().min(word.height())), word)
                    })
                    .collect();
                spans.sort_by(|a, b| a.0.0.total_cmp(&b.0.0));
                let runs = split_at_gaps(&spans.iter().map(|s| s.0).collect::<Vec<_>>());
                runs.into_iter().map(move |r| spans[r].iter().map(|s| s.1).collect::<Vec<_>>())
            })
            .collect();
        let Some(paddle) = &self.paddle else {
            return Ok(self
                .engine
                .recognize_text(&input, &pieces)?
                .into_iter()
                .flatten()
                .map(|line| {
                    let r = line.bounding_rect();
                    let text = line.to_string().trim().to_string();
                    TextBox { text, left: r.left() as f32, right: r.right() as f32, top: r.top() as f32, bottom: r.bottom() as f32 }
                })
                .filter(|b| !b.text.is_empty())
                .collect());
        };
        let mut out = Vec::new();
        for piece in &pieces {
            let (mut left, mut top, mut right, mut bottom) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
            for p in piece.iter().flat_map(|w| w.corners()) {
                (left, top, right, bottom) = (left.min(p.x), top.min(p.y), right.max(p.x), bottom.max(p.y));
            }
            let Some(line) = line_input(gray, width, height, [left - 3.0, top - 3.0, right + 3.0, bottom + 3.0]) else { continue };
            let scores = paddle.model.run_one(line.view().into(), None)?.into_tensor::<f32>().context("OCR model output")?;
            let scores: NdTensor<f32, 3> = scores.try_into().context("OCR model output shape")?;
            let text = ctc_decode(&scores, &paddle.chars).trim().to_string();
            if !text.is_empty() {
                out.push(TextBox { text, left, right, top, bottom });
            }
        }
        Ok(out)
    }
}

/// The characters a PaddleOCR `inference.yml` lists under `character_dict`,
/// one a `- ` line: plain, or quoted (`'…'`, `''` for `'`; `"…"`). Only
/// ASCII spaces are trimmed: the first Chinese one is an ideographic space.
fn paddle_chars(config: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut inside = false;
    for line in config.lines() {
        let item = line.trim_start_matches(' ');
        if item.trim_end_matches(' ') == "character_dict:" {
            inside = true;
            continue;
        }
        if !inside {
            continue;
        }
        let Some(value) = item.strip_prefix("- ") else {
            if item.trim_matches(' ').is_empty() {
                continue;
            }
            break;
        };
        let value = value.trim_end_matches(' ');
        let value = if let Some(quoted) = value.strip_prefix('\'').and_then(|v| v.strip_suffix('\'')) {
            quoted.replace("''", "'")
        } else if let Some(quoted) = value.strip_prefix('"').and_then(|v| v.strip_suffix('"')) {
            quoted.replace("\\\"", "\"").replace("\\\\", "\\")
        } else {
            value.to_string()
        };
        out.push(value);
    }
    out
}

/// A PaddleOCR model's input for the `rect` (left, top, right, bottom) of a
/// greyscale image: scaled to its line height, in all three colour channels,
/// from -1 to 1.
fn line_input(gray: &[u8], width: u32, height: u32, rect: [f32; 4]) -> Option<NdTensor<f32, 4>> {
    let (w, h) = (width as f32, height as f32);
    let [left, top, right, bottom] = [rect[0].clamp(0.0, w), rect[1].clamp(0.0, h), rect[2].clamp(0.0, w), rect[3].clamp(0.0, h)];
    if right - left < 2.0 || bottom - top < 2.0 {
        return None;
    }
    let scale = (bottom - top) / PADDLE_HEIGHT as f32;
    let out_width = (((right - left) / scale).round() as usize).max(16);
    let mut tensor = NdTensor::<f32, 4>::zeros([1, 3, PADDLE_HEIGHT, out_width]);
    let pixel = |x: usize, y: usize| f32::from(gray[y.min(height as usize - 1) * width as usize + x.min(width as usize - 1)]);
    for y in 0..PADDLE_HEIGHT {
        for x in 0..out_width {
            // Bilinear sample at the output pixel's centre.
            let sx = (left + (x as f32 + 0.5) * scale - 0.5).max(0.0);
            let sy = (top + (y as f32 + 0.5) * scale - 0.5).max(0.0);
            let (x0, y0) = (sx as usize, sy as usize);
            let (fx, fy) = (sx.fract(), sy.fract());
            let value = pixel(x0, y0) * (1.0 - fx) * (1.0 - fy)
                + pixel(x0 + 1, y0) * fx * (1.0 - fy)
                + pixel(x0, y0 + 1) * (1.0 - fx) * fy
                + pixel(x0 + 1, y0 + 1) * fx * fy;
            let value = value / 127.5 - 1.0;
            for c in 0..3 {
                tensor[[0, c, y, x]] = value;
            }
        }
    }
    Some(tensor)
}

/// The text in a CTC model's scores (`[1, steps, classes]`): the likeliest
/// class each step, repeats merged, blanks (class 0) dropped; past `chars`,
/// a space.
fn ctc_decode(scores: &NdTensor<f32, 3>, chars: &[String]) -> String {
    let [_, steps, classes] = scores.shape();
    let mut text = String::new();
    let mut previous = 0;
    for step in 0..steps {
        let best = (0..classes).max_by(|&a, &b| scores[[0, step, a]].total_cmp(&scores[[0, step, b]])).unwrap_or(0);
        if best != 0 && best != previous {
            text.push_str(chars.get(best - 1).map_or(" ", String::as_str));
        }
        previous = best;
    }
    text
}

/// A line's words (`(left, right, height)`, left to right) in runs, parted
/// where the gap is wider than [`PIECE_GAP`] word heights.
fn split_at_gaps(words: &[(f32, f32, f32)]) -> Vec<std::ops::Range<usize>> {
    let mut out = Vec::new();
    let mut start = 0;
    for i in 1..words.len() {
        let (prev, word) = (words[i - 1], words[i]);
        if word.0 - prev.1 > PIECE_GAP * prev.2.max(word.2) {
            out.push(start..i);
            start = i;
        }
    }
    if !words.is_empty() {
        out.push(start..words.len());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_part_at_wide_gaps() {
        // "Caliban Prime" then, a card over, "Forma".
        let words = [(100.0, 180.0, 20.0), (188.0, 240.0, 20.0), (320.0, 380.0, 20.0)];
        assert_eq!(split_at_gaps(&words), [0..2, 2..3]);
        assert!(split_at_gaps(&[]).is_empty());
    }

    #[test]
    fn reads_the_character_list_from_a_paddle_config() {
        // As in PaddlePaddle's files: quoted ASCII, an ideographic space
        // first (only ASCII spaces trim), a flag that is two code points.
        let config = "PostProcess:\n  name: CTCLabelDecode\n  character_dict:\n  - \u{3000}\n  - '!'\n  - ''''\n  - '\"'\n  - 가\n  - 🇯🇵\nHpi:\n  x: 1\n";
        assert_eq!(paddle_chars(config), ["\u{3000}", "!", "'", "\"", "가", "🇯🇵"]);
        assert!(paddle_chars("Global:\n  model_name: x\n").is_empty());
    }

    #[test]
    fn ctc_merges_repeats_and_drops_blanks() {
        let chars: Vec<String> = ["Е", "н", "д", "о"].map(String::from).into();
        let space = chars.len() + 1;
        // Е Е blank н д д blank о, then the space class: "Ендо ".
        let steps = [1, 1, 0, 2, 3, 3, 0, 4, space];
        let mut scores = NdTensor::<f32, 3>::zeros([1, steps.len(), chars.len() + 2]);
        for (step, &c) in steps.iter().enumerate() {
            scores[[0, step, c]] = 1.0;
        }
        assert_eq!(ctc_decode(&scores, &chars), "Ендо ");
    }

    #[test]
    fn line_input_scales_to_the_models_height() {
        let gray = vec![255u8; 100 * 20];
        let t = line_input(&gray, 100, 20, [10.0, 0.0, 70.0, 20.0]).unwrap();
        assert_eq!(t.shape(), [1, 3, 48, 144]);
        assert!(t.iter().all(|&v| (v - 1.0).abs() < 1e-5), "white is 1");
        assert!(line_input(&gray, 100, 20, [50.0, 5.0, 51.0, 6.0]).is_none());
    }
}
