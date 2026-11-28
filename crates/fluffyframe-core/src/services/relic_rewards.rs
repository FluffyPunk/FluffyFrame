//! Reading the relic reward screen's cards. OCR text is never taken as read:
//! each card is matched to a reward the squad's relics can give (from the
//! log, see [`super::ee_log_monitor::RelicRewards`]), or failing that to any
//! relic's, and only a close match counts.

use std::collections::{HashMap, HashSet};

use super::item_database::ItemDb;
use super::ocr::{Script, TextBox};

/// Where the cards' names are, as fractions of the game's window (left, top,
/// width, height): a band across the middle, wide enough for four cards at
/// larger UI scales and for wider screens, where the cards stay centred. Only
/// this part is captured and read.
pub const NAME_BAND: [f32; 4] = [0.15, 0.28, 0.70, 0.26];

/// How close a card's text must be to a name (0–1, from [`similarity`]):
/// looser for the few rewards the squad's relics give than for any relic's.
/// Tight enough that part of a name ("BLUEPRINT", 0.64 to "Forma
/// Blueprint") doesn't pass for a whole one.
const SQUAD_MATCH: f32 = 0.72;
const ANY_MATCH: f32 = 0.8;
/// A name wraps on at most this many lines on its card.
const MAX_NAME_LINES: usize = 3;

/// Forma Blueprint: warframe.market doesn't list it, so it has no price and
/// no name in other languages there. Its card is known by Forma's name in
/// the game's languages (DE's own: "Forma Blaupause", "Plano de Forma",
/// "Форма", "포르마", "フォーマ"; Chinese keeps "Forma").
pub const FORMA_BLUEPRINT: &str = "/Lotus/Types/Recipes/Components/FormaBlueprint";
const FORMA: [&str; 4] = ["Forma", "Форма", "포르마", "フォーマ"];
/// How close a card with "Forma" in it counts as (when no name is closer),
/// and how long its text may be: one card's name, not several.
const FORMA_MATCH: f32 = 0.9;
const FORMA_TEXT: usize = 24;

/// The script the cards are written in for the game's `language` (the log's
/// code: `zh` simplified Chinese, `tc` traditional); `None` for Thai, which
/// warframe.market has no names in.
pub fn script(language: &str) -> Option<Script> {
    match language {
        "en" | "de" | "es" | "fr" | "it" | "pl" | "pt" | "tr" => Some(Script::Latin),
        "ru" | "uk" => Some(Script::Cyrillic),
        "ko" => Some(Script::Korean),
        "ja" | "zh" | "tc" => Some(Script::ChineseJapanese),
        _ => None,
    }
}

/// warframe.market's code for the game's `language`, to match the cards
/// against names in it; `None` for English (the item data's own) and for
/// languages the cards can't be read in.
pub fn market_language(language: &str) -> Option<&'static str> {
    Some(match language {
        "de" => "de",
        "es" => "es",
        "fr" => "fr",
        "it" => "it",
        "pl" => "pl",
        "pt" => "pt",
        "tr" => "tr",
        "ru" => "ru",
        "uk" => "uk",
        "ko" => "ko",
        "ja" => "ja",
        "zh" => "zh-hans",
        "tc" => "zh-hant",
        _ => return None,
    })
}

/// A reward a card may show.
#[derive(Debug, Clone)]
struct Candidate {
    unique: String,
    /// Its name, reduced by [`key`].
    key: String,
}

/// The rewards a screen's cards can show, most likely first.
#[derive(Debug, Default)]
pub struct Candidates {
    /// The squad's relics' rewards and those the log named.
    squad: Vec<Candidate>,
    /// Every relic's rewards: for relics the log missed.
    any: Vec<Candidate>,
}

impl Candidates {
    /// `names`: the rewards' names in the game's language, by unique name
    /// (English ones from the item data stand in for any missing).
    pub fn new(db: &ItemDb, relics: &[String], known: &[String], names: Option<&HashMap<String, String>>) -> Self {
        let name = |unique: &str| names.and_then(|n| n.get(unique)).cloned().unwrap_or_else(|| db.name(unique));
        let candidate = |unique: &str| Candidate { unique: unique.to_string(), key: key(&name(unique)) };
        let mut seen = HashSet::new();
        let squad = relics
            .iter()
            .filter_map(|r| db.relics.get(r))
            .flat_map(|r| r.rewards.iter().map(|w| w.unique_name.as_str()))
            .chain(known.iter().map(String::as_str))
            .filter(|u| seen.insert(*u))
            .map(candidate)
            .collect();
        let mut seen = HashSet::new();
        let any = db
            .relics
            .values()
            .flat_map(|r| r.rewards.iter().map(|w| w.unique_name.as_str()))
            .filter(|u| seen.insert(*u))
            .map(candidate)
            .collect();
        Self { squad, any }
    }

    /// The reward `text` names and how close the match is, from the squad's
    /// relics if any is close enough, else from any relic's.
    fn best(&self, text: &str) -> Option<(&str, f32)> {
        let text = key(text);
        [(&self.squad, SQUAD_MATCH), (&self.any, ANY_MATCH)].into_iter().find_map(|(tier, min)| {
            tier.iter()
                .map(|c| (c.unique.as_str(), score(c, &text)))
                .max_by(|a, b| a.1.total_cmp(&b.1))
                .filter(|&(_, score)| score >= min)
        })
    }
}

/// The rewards the cards show, left to right, from the text read off the
/// screen ([`super::ocr::Ocr::read`]). A name is a piece of text with up to
/// two more lines centred under it; text that names no reward (other labels,
/// the scene behind) is dropped. Cards sit side by side, so matches that
/// overlap across are one card: the closest is kept, and at most `players`.
pub fn read(boxes: &[TextBox], players: usize, candidates: &Candidates) -> Vec<String> {
    let mut matches: Vec<(f32, f32, &str, f32)> = Vec::new();
    for stack in stacks(boxes) {
        // The name may start lower in the stack (a label above it), or end higher.
        for start in 0..stack.len() {
            for end in start + 1..=stack.len() {
                let lines = &stack[start..end];
                let text: Vec<&str> = lines.iter().map(|b| b.text.as_str()).collect();
                if let Some((unique, score)) = candidates.best(&text.join(" ")) {
                    let (left, right) = lines.iter().fold((f32::MAX, f32::MIN), |(l, r), b| (l.min(b.left), r.max(b.right)));
                    matches.push((left, right, unique, score));
                }
            }
        }
    }
    matches.sort_by(|a, b| b.3.total_cmp(&a.3));
    let mut cards: Vec<(f32, f32, &str, f32)> = Vec::new();
    for m in matches {
        if cards.len() < players && !cards.iter().any(|c| m.0 < c.1 && c.0 < m.1) {
            cards.push(m);
        }
    }
    cards.sort_by(|a, b| a.0.total_cmp(&b.0));
    cards.into_iter().map(|c| c.2.to_string()).collect()
}

/// Each piece of text with the lines that continue it below: centred under
/// it, about a line apart; up to [`MAX_NAME_LINES`] in all.
fn stacks(boxes: &[TextBox]) -> Vec<Vec<&TextBox>> {
    boxes
        .iter()
        .map(|first| {
            let mut stack = vec![first];
            while stack.len() < MAX_NAME_LINES {
                let last = stack[stack.len() - 1];
                let next = boxes
                    .iter()
                    .filter(|b| {
                        let gap = b.top - last.bottom;
                        let width = last.right.max(b.right) - last.left.min(b.left);
                        gap > -last.height() / 2.0 && gap < last.height() && (b.center() - last.center()).abs() < width / 4.0
                    })
                    .min_by(|a, b| a.top.total_cmp(&b.top));
                match next {
                    Some(b) => stack.push(b),
                    None => break,
                }
            }
            stack
        })
        .collect()
}

/// How close `text` (a [`key`]) is to a candidate's name.
fn score(c: &Candidate, text: &str) -> f32 {
    let score = similarity(&c.key, text);
    let forma = FORMA.iter().any(|word| text.contains(&key(word)));
    if c.unique == FORMA_BLUEPRINT && forma && text.chars().count() <= FORMA_TEXT { score.max(FORMA_MATCH) } else { score }
}

/// A name reduced to what OCR reads reliably: letters and digits, upper case,
/// Latin accents dropped (the Latin model reads none). Cyrillic letters that
/// look like Latin ones (or digits) count as those, as the Cyrillic model
/// mixes them up ("Зpa3oк" for "Зразок"). Spaces and punctuation go too: OCR
/// often drops or adds them.
fn key(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars().flat_map(char::to_lowercase) {
        let plain = match c {
            'а' => "A",
            'в' => "B",
            'е' | 'ё' | 'є' => "E",
            'з' => "3",
            'і' | 'ї' => "I",
            'к' => "K",
            'м' => "M",
            'н' => "H",
            'о' => "O",
            'р' => "P",
            'с' => "C",
            'т' => "T",
            'у' => "Y",
            'х' => "X",
            'ь' => "B",
            c if ('а'..='я').contains(&c) || matches!(c, 'ґ' | 'й' | 'ў') => {
                out.extend(c.to_uppercase());
                continue;
            }
            'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'ą' => "A",
            'ç' | 'ć' => "C",
            'è' | 'é' | 'ê' | 'ë' | 'ę' => "E",
            'ğ' => "G",
            'ì' | 'í' | 'î' | 'ï' | 'ı' => "I",
            'ł' => "L",
            'ñ' | 'ń' => "N",
            'ò' | 'ó' | 'ô' | 'õ' | 'ö' => "O",
            'ś' | 'ş' => "S",
            'ù' | 'ú' | 'û' | 'ü' => "U",
            'ý' | 'ÿ' => "Y",
            'ź' | 'ż' => "Z",
            'ß' => "SS",
            'æ' => "AE",
            'œ' => "OE",
            c if c.is_ascii_alphanumeric() => {
                out.push(c.to_ascii_uppercase());
                continue;
            }
            // Hangul, kanji, kana: as they are.
            c if c.is_alphanumeric() => {
                out.push(c);
                continue;
            }
            _ => continue,
        };
        out.push_str(plain);
    }
    out
}

/// 1 for the same text, falling with each edit (Levenshtein) needed.
fn similarity(a: &str, b: &str) -> f32 {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let longest = a.len().max(b.len());
    if longest == 0 {
        return 0.0;
    }
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.iter().enumerate() {
        let mut diagonal = row[0];
        row[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let next = (diagonal + usize::from(ca != cb)).min(row[j] + 1).min(row[j + 1] + 1);
            diagonal = row[j + 1];
            row[j + 1] = next;
        }
    }
    1.0 - row[b.len()] as f32 / longest as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    fn candidates(squad: &[&str], any: &[&str]) -> Candidates {
        let c = |name: &&str| Candidate { unique: format!("/{name}"), key: key(name) };
        Candidates { squad: squad.iter().map(c).collect(), any: any.iter().chain(squad).map(c).collect() }
    }

    /// A line of text centred on `x`, its top at `y`.
    fn text(x: f32, y: f32, text: &str) -> TextBox {
        let half = text.chars().count() as f32 * 5.0;
        TextBox { text: text.into(), left: x - half, right: x + half, top: y, bottom: y + 20.0 }
    }

    #[test]
    fn names_wrap_and_ocr_slips_still_match() {
        let c = candidates(&["Caliban Prime Blueprint", "Forma Blueprint", "Rubico Prime Blueprint"], &[]);
        let boxes = [
            // A header spanning the cards, then three cards; a name on two
            // lines, one with a dropped letter, one with a label above.
            text(400.0, 0.0, "VOID FISSURE REWARDS CHOOSE ONE"),
            text(150.0, 100.0, "CALIBAN PRIME"),
            text(150.0, 122.0, "BLEPRINT"),
            text(400.0, 78.0, "anv.anik"),
            text(400.0, 100.0, "RUBICO PRIME"),
            text(400.0, 122.0, "BLUEPRINT"),
            text(650.0, 100.0, "STATS"),
        ];
        assert_eq!(read(&boxes, 4, &c), ["/Caliban Prime Blueprint", "/Rubico Prime Blueprint"]);
    }

    #[test]
    fn a_real_screens_text() {
        // Read off the game's end-of-mission item grid (same font, names
        // wrapped under icons, counts and buttons around them).
        let b = |left, top, right, bottom, text: &str| TextBox { text: text.into(), left, right, top, bottom };
        let boxes = [
            b(756.0, 155.0, 882.0, 178.0, "Ayatan Amber"),
            b(68.0, 175.0, 132.0, 195.0, "Credits"),
            b(239.0, 176.0, 320.0, 199.0, "Blueprint"),
            b(389.0, 175.0, 529.0, 195.0, "Meso V17 Relic"),
            b(801.0, 177.0, 839.0, 195.0, "Star"),
            b(203.0, 213.0, 269.0, 240.0, "0194"),
            b(216.0, 154.0, 342.0, 175.0, "Caliban Prime"),
            b(21.0, 354.0, 176.0, 380.0, "Ayatan Cyan Star"),
            b(637.0, 403.0, 817.0, 424.0, "REPEAT MISSION"),
        ];
        let c = candidates(&["Caliban Prime Blueprint", "Ayatan Amber Star", "Ayatan Cyan Star", "Forma Blueprint"], &[]);
        assert_eq!(read(&boxes, 4, &c), ["/Ayatan Cyan Star", "/Caliban Prime Blueprint", "/Ayatan Amber Star"]);
    }

    #[test]
    fn other_relics_need_a_closer_match() {
        let c = candidates(&["Forma Blueprint"], &["Lex Prime Barrel", "Akstiletto Prime Barrel"]);
        assert_eq!(read(&[text(100.0, 0.0, "LEX PRIME BARREL")], 1, &c), ["/Lex Prime Barrel"]);
        assert!(read(&[text(100.0, 0.0, "LEX PRME BRL")], 1, &c).is_empty(), "too far from any name outside the squad's relics");
    }

    #[test]
    fn at_most_one_reward_per_card_and_player() {
        let c = candidates(&["Forma Blueprint", "Braton Prime Blueprint"], &[]);
        let boxes = [text(100.0, 0.0, "FORMA BLUEPRNT"), text(350.0, 0.0, "BRATON PRIME BLUEPRINT"), text(600.0, 0.0, "FORMA BLUEPRINT")];
        assert_eq!(read(&boxes, 2, &c), ["/Braton Prime Blueprint", "/Forma Blueprint"]);
        // Two names read off one card: the closer one.
        let one_card = [text(100.0, 0.0, "FORMA BLUEPRINT"), text(100.0, 22.0, "PRIME")];
        assert_eq!(read(&one_card, 4, &c), ["/Forma Blueprint"]);
    }

    #[test]
    fn other_languages_match_without_accents() {
        // The OCR model reads Latin letters only: "Schéma" comes out "Schema".
        let c = candidates(&["Caliban Prime (Schéma)", "Kalıp Daikyu Prime"], &[]);
        assert_eq!(read(&[text(100.0, 0.0, "CALIBAN PRIME (SCHEMA)")], 4, &c), ["/Caliban Prime (Schéma)"]);
        assert_eq!(key("Kalıp Łódź Straße"), "KALIPLODZSTRASSE");
    }

    #[test]
    fn korean_and_japanese_names_match() {
        let c = candidates(&["칼리반 프라임 설계도", "Caliban Prime 設計図"], &[]);
        assert_eq!(read(&[text(100.0, 0.0, "칼리반 프라임"), text(100.0, 22.0, "설계도")], 4, &c), ["/칼리반 프라임 설계도"]);
        assert_eq!(read(&[text(100.0, 0.0, "CALIBAN PRIME 設計図")], 4, &c), ["/Caliban Prime 設計図"]);
        let mut c = c;
        c.squad.push(Candidate { unique: FORMA_BLUEPRINT.into(), key: key("Forma Blueprint") });
        assert_eq!(read(&[text(100.0, 0.0, "포르마 설계도")], 4, &c), [FORMA_BLUEPRINT]);
    }

    #[test]
    fn cyrillic_names_match_despite_latin_look_alikes() {
        // Read off the game in Ukrainian: Latin p, a, o and the digit 3 for
        // Cyrillic р, а, о and З; punctuation and case don't count.
        assert_eq!(key("Зpa3oк"), key("Зразок"));
        let c = candidates(&["Калібан-Прайм (кресленик)", "Акбронко-Прайм: Споровувач"], &[]);
        let boxes = [text(100.0, 0.0, "Акбронко-"), text(100.0, 22.0, "Прайм:"), text(100.0, 44.0, "Cпopoвyвaч"), text(400.0, 0.0, "КАЛІБАН-ПРАЙМ: КРЕСЛЕНИК")];
        assert_eq!(read(&boxes, 4, &c), ["/Акбронко-Прайм: Споровувач", "/Калібан-Прайм (кресленик)"]);
    }

    #[test]
    fn forma_by_its_word_in_any_language() {
        let mut c = candidates(&["Caliban Prime Blaupause"], &[]);
        c.squad.push(Candidate { unique: FORMA_BLUEPRINT.into(), key: key("Forma Blueprint") });
        let boxes = [text(100.0, 0.0, "PLANO DE FORMA"), text(400.0, 0.0, "CALIBAN PRIME BLAUPAUSE"), text(700.0, 0.0, "Фopмa (кресленик)")];
        assert_eq!(read(&boxes, 4, &c), [FORMA_BLUEPRINT, "/Caliban Prime Blaupause", FORMA_BLUEPRINT]);
        assert!(read(&[text(100.0, 0.0, "FORMATION OF A VERY LONG UNRELATED LABEL")], 4, &c).is_empty());
    }

    #[test]
    fn languages_the_cards_can_be_read_in() {
        assert_eq!(script("de"), Some(Script::Latin));
        assert_eq!(script("uk"), Some(Script::Cyrillic));
        assert_eq!(script("ko"), Some(Script::Korean));
        assert_eq!(script("tc"), Some(Script::ChineseJapanese));
        assert_eq!(script("th"), None);
        assert_eq!(market_language("tc"), Some("zh-hant"));
        assert_eq!(market_language("uk"), Some("uk"));
        assert_eq!(market_language("en"), None);
        assert_eq!(market_language("../x"), None);
    }

    #[test]
    fn similarity_counts_edits() {
        assert_eq!(similarity("FORMA", "FORMA"), 1.0);
        assert_eq!(similarity("FORMA", "F0RMA"), 0.8);
        assert_eq!(similarity("", "X"), 0.0);
    }
}
