//! Riven market lookups (original: `services/wfmRivenItems.ts`, `wfmRivenSearch.ts`).

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::json_cache;
use super::wfm_client::{self, Api};
use crate::config::constants::WFM_CATALOG_TTL;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RivenWeapon {
    pub slug: String,
    pub name: String,
    pub game_ref: Option<String>,
    pub riven_type: Option<String>,
    pub disposition: Option<f64>,
}

#[derive(Default)]
pub struct RivenWeapons {
    pub weapons: Vec<RivenWeapon>,
    by_game_ref: HashMap<String, usize>,
}

impl RivenWeapons {
    pub fn by_game_ref(&self, unique: &str) -> Option<&RivenWeapon> {
        self.by_game_ref.get(&unique.to_lowercase()).map(|&i| &self.weapons[i])
    }

    pub fn search(&self, q: &str, limit: usize) -> Vec<&RivenWeapon> {
        let q = q.trim().to_lowercase();
        if q.is_empty() {
            return Vec::new();
        }
        let mut hits: Vec<_> = self.weapons.iter().filter(|w| w.name.to_lowercase().contains(&q)).collect();
        hits.sort_by_key(|w| (!w.name.to_lowercase().starts_with(&q), w.name.len()));
        hits.truncate(limit);
        hits
    }
}

pub fn load_weapons() -> crate::Result<RivenWeapons> {
    let text = json_cache::fetch_cached("wfm/riven-weapons.json", WFM_CATALOG_TTL, || {
        Ok(wfm_client::get(Api::V2, "/riven/weapons")?.to_string())
    })?;
    let data = wfm_client::unwrap_v2(serde_json::from_str(&text)?)?;
    let weapons: Vec<RivenWeapon> = data
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|w| {
                    Some(RivenWeapon {
                        slug: w.get("slug")?.as_str()?.to_string(),
                        name: w.pointer("/i18n/en/name")?.as_str()?.to_string(),
                        game_ref: w.get("gameRef").and_then(Value::as_str).map(str::to_string),
                        riven_type: w.get("rivenType").and_then(Value::as_str).map(str::to_string),
                        disposition: w.get("disposition").and_then(Value::as_f64),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    let by_game_ref = weapons
        .iter()
        .enumerate()
        .filter_map(|(i, w)| Some((w.game_ref.as_ref()?.to_lowercase(), i)))
        .collect();
    Ok(RivenWeapons { weapons, by_game_ref })
}

#[derive(Debug, Clone)]
pub struct RivenAuction {
    pub id: String,
    pub buyout: Option<u32>,
    pub starting: Option<u32>,
    pub owner: String,
    pub owner_status: String,
    pub name: String,
    pub rerolls: u32,
    pub mastery: u32,
    pub polarity: String,
    /// (warframe.market `url_name`, value, positive)
    pub attributes: Vec<(String, f64, bool)>,
    /// Fixed-price sale rather than a bidding auction.
    pub direct_sell: bool,
    pub weapon_slug: String,
    pub mod_rank: u32,
    /// Highest bid so far (auctions).
    pub top_bid: Option<u32>,
    pub min_reputation: u32,
    pub note: String,
    /// Shown in search (the owner can hide it).
    pub visible: bool,
    pub private: bool,
    pub closed: bool,
}

/// Stats a riven search can filter on: warframe.market name and label, one per
/// market name (Damage and Melee Damage share one), by label (original:
/// `getRivenStatOptions`).
pub fn stat_options() -> Vec<(&'static str, String)> {
    let mut out: Vec<(&'static str, String)> = Vec::new();
    for tag in crate::config::game_tables::RIVEN_STAT_TAGS {
        if let Some(name) = wfm_attribute(tag)
            && !out.iter().any(|(n, _)| *n == name)
        {
            out.push((name, crate::config::game_tables::riven_stat_label(tag, false)));
        }
    }
    out.sort_by(|a, b| a.1.cmp(&b.1));
    out
}

/// warframe.market's riven attribute name for a DE upgrade tag
/// (original: `config/shared/wfmRivenVocabulary.ts`).
pub fn wfm_attribute(tag: &str) -> Option<&'static str> {
    Some(match tag {
        "WeaponCritChanceMod" => "critical_chance",
        "WeaponCritDamageMod" => "critical_damage",
        "WeaponFireIterationsMod" => "multishot",
        "WeaponFireRateMod" => "fire_rate_/_attack_speed",
        "WeaponDamageAmountMod" | "WeaponMeleeDamageMod" => "base_damage_/_melee_damage",
        "WeaponReloadSpeedMod" => "reload_speed",
        "WeaponStunChanceMod" => "status_chance",
        "WeaponProcTimeMod" => "status_duration",
        "WeaponPunctureDepthMod" => "punch_through",
        "WeaponClipMaxMod" => "magazine_capacity",
        "WeaponAmmoMaxMod" => "ammo_maximum",
        "WeaponRecoilReductionMod" => "recoil",
        "WeaponZoomFovMod" => "zoom",
        "WeaponProjectileSpeedMod" => "projectile_speed",
        "WeaponImpactDamageMod" => "impact_damage",
        "WeaponArmorPiercingDamageMod" => "puncture_damage",
        "WeaponSlashDamageMod" => "slash_damage",
        "WeaponFreezeDamageMod" => "cold_damage",
        "WeaponFireDamageMod" => "heat_damage",
        "WeaponElectricityDamageMod" => "electric_damage",
        "WeaponToxinDamageMod" => "toxin_damage",
        "WeaponFactionDamageGrineer" | "WeaponMeleeFactionDamageGrineer" => "damage_vs_grineer",
        "WeaponFactionDamageCorpus" | "WeaponMeleeFactionDamageCorpus" => "damage_vs_corpus",
        "WeaponFactionDamageInfested" | "WeaponMeleeFactionDamageInfested" => "damage_vs_infested",
        "WeaponMeleeRangeIncMod" => "range",
        "ComboDurationMod" => "combo_duration",
        "SlideAttackCritChanceMod" => "critical_chance_on_slide_attack",
        "WeaponMeleeFinisherDamageMod" => "finisher_damage",
        "WeaponMeleeComboEfficiencyMod" => "channeling_efficiency",
        "WeaponMeleeComboInitialBonusMod" => "channeling_damage",
        "WeaponMeleeComboPointsOnHitMod" => "chance_to_gain_combo_count",
        "WeaponMeleeComboBonusOnHitMod" => "chance_to_gain_extra_combo_count",
        "WeaponBlastDamageMod" => "blast",
        "WeaponCorrosiveDamageMod" => "corrosive",
        "WeaponGasDamageMod" => "gas",
        "WeaponMagneticDamageMod" => "magnetic",
        "WeaponRadiationDamageMod" => "radiation",
        "WeaponViralDamageMod" => "viral",
        "WeaponFactionDamageOrokin" => "damage_to_orokin",
        "WeaponFactionDamageScaldra" => "damage_to_scaldra",
        "WeaponFactionDamageTechrot" => "damage_to_techrot",
        "WeaponAmmoEfficiency" => "ammo_efficiency",
        "WeaponStatusDamage" => "status_damage",
        "WeaponWeakpointDamage" => "weak_point_damage",
        "WeaponWeakpointCriticalChance" => "weak_point_critical_chance",
        "WeaponMagazineReloadHolstered" => "magazine_reloaded_s_when_holstered",
        "WeaponMeleeHeavyAttackChargeMod" => "heavy_attack_wind_up_speed",
        "WeaponMeleeHeavyAttackDamageMod" => "melee_damage_on_heavy_attack",
        "WeaponMeleeSlamDamageMod" => "slam_attack_damage",
        "WeaponMeleeParryAngleMod" => "parry_angle",
        _ => return None,
    })
}

impl RivenAuction {
    /// Search results can arrive before the player's contracts have loaded.
    pub fn is_mine(&self, player: Option<&str>, contracts: &[Self]) -> bool {
        if !self.id.is_empty() && contracts.iter().any(|a| a.id == self.id) {
            return true;
        }
        let owner = self.owner.trim();
        player.is_some_and(|name| {
            let name = name.trim();
            !name.is_empty() && owner != "?" && (owner.eq_ignore_ascii_case(name)
                || name.split_once('#').is_some_and(|(base, _)| !base.is_empty() && owner.eq_ignore_ascii_case(base)))
        })
    }


    pub fn url(&self) -> String {
        format!("https://warframe.market/auction/{}", self.id)
    }
    pub fn price(&self) -> Option<u32> {
        self.buyout.or(self.starting)
    }

    /// `/w <owner> Hi! I want to buy: "<Weapon> <Riven>" riven for <plat> platinum. (warframe.market via FluffyFrame)`,
    /// in the words of an item order's whisper (`Order::whisper`). Only for a
    /// direct sale: an auction's price is settled by bidding on the site.
    pub fn whisper(&self, weapon_name: &str) -> Option<String> {
        if !self.direct_sell || self.owner == "?" {
            return None;
        }
        let price = self.price()?;
        let mut name = self.name.chars();
        let name: String = name.next().map(|f| f.to_uppercase().chain(name).collect()).unwrap_or_default();
        Some(format!("/w {} Hi! I want to buy: \"{weapon_name} {name}\" riven for {price} platinum. (warframe.market via FluffyFrame)", self.owner))
    }
}

/// One auction search: a weapon's live listings, cheapest first, only those
/// with every stat in `positive` as a buff and, when set, with `negative` as the
/// curse (a stat name, or `"has"` / `"none"` for any curse or none).
/// warframe.market returns at most 100 listings, so stat filters belong in the
/// search, not after it: for a popular weapon the 100 cheapest rarely include
/// the rolls asked for (issue #24).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct AuctionSearch {
    pub weapon_slug: String,
    pub positive: Vec<&'static str>,
    pub negative: Option<&'static str>,
}

impl AuctionSearch {
    /// Every listing for the weapon.
    pub fn weapon(weapon_slug: &str) -> Self {
        Self { weapon_slug: weapon_slug.to_string(), positive: Vec::new(), negative: None }
    }

    fn path(&self) -> String {
        let mut path = format!("/auctions/search?type=riven&weapon_url_name={}&sort_by=price_asc", self.weapon_slug);
        if !self.positive.is_empty() {
            path += &format!("&positive_stats={}", self.positive.join(","));
        }
        if let Some(negative) = self.negative {
            path += &format!("&negative_stats={negative}");
        }
        path
    }
}

pub fn search_auctions(search: &AuctionSearch) -> crate::Result<Vec<RivenAuction>> {
    Ok(parse_auctions(&wfm_client::get(Api::V1, &search.path())?))
}

/// A riven to find live listings like: its weapon and its stats as
/// warframe.market attribute names (stats the market doesn't list are left out).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SimilarQuery {
    pub weapon_slug: String,
    pub buffs: Vec<&'static str>,
    /// A riven has at most one.
    pub curse: Option<&'static str>,
}

impl SimilarQuery {
    /// From (DE upgrade tag, positive) pairs.
    pub fn new<'a>(weapon_slug: &str, stats: impl IntoIterator<Item = (&'a str, bool)>) -> Self {
        let (mut buffs, mut curse) = (Vec::new(), None);
        for (tag, positive) in stats {
            if let Some(name) = wfm_attribute(tag) {
                if positive { buffs.push(name) } else { curse = Some(name) }
            }
        }
        Self { weapon_slug: weapon_slug.to_string(), buffs, curse }
    }
}

/// Live listings to compare a riven with: besides the weapon-wide search, those
/// with all of the riven's buffs (with exactly its curse or lack of one, and
/// with any) and with all but one of them; each listing once.
pub fn search_similar(q: &SimilarQuery) -> crate::Result<Vec<RivenAuction>> {
    let with = |positive: Vec<&'static str>, negative| AuctionSearch { weapon_slug: q.weapon_slug.clone(), positive, negative };
    let mut searches = vec![AuctionSearch::weapon(&q.weapon_slug)];
    if !q.buffs.is_empty() {
        searches.push(with(q.buffs.clone(), Some(q.curse.unwrap_or("none"))));
        searches.push(with(q.buffs.clone(), None));
    }
    if q.buffs.len() > 1 {
        for skip in 0..q.buffs.len() {
            let rest = q.buffs.iter().enumerate().filter(|(i, _)| *i != skip).map(|(_, b)| *b).collect();
            searches.push(with(rest, None));
        }
    }
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for search in &searches {
        out.extend(search_auctions(search)?.into_iter().filter(|a| seen.insert(a.id.clone())));
    }
    Ok(out)
}

/// `payload.auctions` of a v1 auction listing.
fn parse_auctions(json: &Value) -> Vec<RivenAuction> {
    let list = json.pointer("/payload/auctions").and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[]);
    list.iter().filter_map(parse_auction).collect()
}

fn parse_auction(a: &Value) -> Option<RivenAuction> {
    let item = a.get("item")?;
    let num = |v: &Value, k: &str| v.get(k).and_then(Value::as_u64).map(|n| n as u32);
    let text = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    let flag = |k: &str, default: bool| a.get(k).and_then(Value::as_bool).unwrap_or(default);
    Some(RivenAuction {
        id: a.get("id")?.as_str()?.to_string(),
        buyout: num(a, "buyout_price"),
        starting: num(a, "starting_price"),
        owner: a.pointer("/owner/ingame_name").and_then(Value::as_str).unwrap_or("?").to_string(),
        owner_status: a.pointer("/owner/status").and_then(Value::as_str).unwrap_or("offline").to_string(),
        name: text(item, "name"),
        rerolls: num(item, "re_rolls").unwrap_or(0),
        mastery: num(item, "mastery_level").unwrap_or(0),
        polarity: text(item, "polarity"),
        direct_sell: flag("is_direct_sell", false),
        attributes: item
            .get("attributes")
            .and_then(Value::as_array)
            .map(|attrs| {
                attrs
                    .iter()
                    .filter_map(|x| {
                        Some((
                            x.get("url_name")?.as_str()?.to_string(),
                            x.get("value").and_then(Value::as_f64).unwrap_or(0.0),
                            x.get("positive").and_then(Value::as_bool).unwrap_or(true),
                        ))
                    })
                    .collect()
            })
            .unwrap_or_default(),
        weapon_slug: text(item, "weapon_url_name"),
        mod_rank: num(item, "mod_rank").unwrap_or(0),
        top_bid: num(a, "top_bid"),
        min_reputation: num(a, "minimal_reputation").unwrap_or(0),
        note: text(a, "note"),
        visible: flag("visible", true),
        private: flag("private", false),
        closed: flag("closed", false),
    })
}

/// The signed-in user's open riven listings ("contracts"). `profile` is their
/// warframe.market slug; signed-in requests also return private ones.
pub fn my_auctions(profile: &str) -> crate::Result<Vec<RivenAuction>> {
    let json = wfm_client::request(Api::V1, reqwest::Method::GET, &format!("/profile/{profile}/auctions"), None, true)?;
    Ok(parse_auctions(&json).into_iter().filter(|a| !a.closed).collect())
}

impl RivenAuction {
    /// `PUT /v1/auctions/entry/{id}` body: a new price (a direct sale's price, or
    /// an auction's starting bid) and visibility, keeping the rest as listed.
    pub fn update_body(&self, price: u32, visible: bool) -> Value {
        let (starting, buyout) = if self.direct_sell { (price, Some(price)) } else { (price, self.buyout) };
        serde_json::json!({
            "starting_price": starting,
            // Required: null means no buyout.
            "buyout_price": buyout.filter(|b| *b > 0),
            "minimal_reputation": self.min_reputation,
            "visible": visible,
            "note": self.note,
        })
    }
}

pub fn update_auction(auction: &RivenAuction, price: u32, visible: bool) -> crate::Result<()> {
    let path = format!("/auctions/entry/{}", auction.id);
    wfm_client::request(Api::V1, reqwest::Method::PUT, &path, Some(&auction.update_body(price, visible)), true)?;
    Ok(())
}

/// Removes a listing. warframe.market has no delete for auctions: its own
/// remove button closes them this way.
pub fn close_auction(id: &str) -> crate::Result<()> {
    wfm_client::request(Api::V1, reqwest::Method::PUT, &format!("/auctions/entry/{id}/close"), None, true)?;
    Ok(())
}

/// The contracts whose riven the user no longer has (sold, or rerolled to
/// another name). `owned`: each owned riven's weapon (DE unique name) and
/// generated name, both lowercase; a riven whose name couldn't be worked out
/// (`None`) keeps every contract on its weapon, and so does a weapon
/// warframe.market gives no game reference for.
pub fn unowned_auctions(auctions: &[RivenAuction], weapons: &RivenWeapons, owned: &[(String, Option<String>)]) -> Vec<RivenAuction> {
    auctions
        .iter()
        .filter(|a| {
            let Some(weapon) = weapons.weapons.iter().find(|w| w.slug == a.weapon_slug).and_then(|w| w.game_ref.as_deref()) else { return false };
            let (weapon, name) = (weapon.to_lowercase(), a.name.to_lowercase());
            !owned.iter().any(|(w, n)| *w == weapon && n.as_ref().is_none_or(|n| *n == name))
        })
        .cloned()
        .collect()
}

/// The contract for a riven a trade dialog names ("Soma Prime Crita-visicron"):
/// the one whose generated name ends it, if exactly one does.
pub fn traded_auction<'a>(auctions: &'a [RivenAuction], name: &str) -> Option<&'a RivenAuction> {
    let name = name.trim().to_lowercase();
    let names = [Some(name.as_str()), super::wfm_catalog::without_trailing_tag(&name)];
    let named = |a: &&RivenAuction| {
        let suffix = a.name.to_lowercase();
        !suffix.is_empty() && names.iter().flatten().any(|n| n.strip_suffix(suffix.as_str()).is_some_and(|rest| rest.is_empty() || rest.ends_with(' ')))
    };
    let mut hits = auctions.iter().filter(named);
    match (hits.next(), hits.next()) {
        (Some(a), None) => Some(a),
        _ => None,
    }
}

/// How a riven goes up for sale on warframe.market.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ListingKind {
    /// Fixed price: buyout-only (starting price and buyout are the same).
    Direct { price: u32 },
    /// Bidding from `starting`, optionally ending early at `buyout`.
    Auction { starting: u32, buyout: Option<u32>, min_reputation: u32 },
}

/// One of the user's rivens, ready to list.
#[derive(Debug, Clone)]
pub struct RivenListing {
    pub weapon_slug: String,
    /// Generated name only ("crita-visicron"), not the weapon.
    pub name: String,
    /// (stat tag, card value at `mod_rank`, positive).
    pub attributes: Vec<(String, f64, bool)>,
    pub rerolls: u32,
    pub mastery_level: u32,
    /// Game polarity (`AP_ATTACK`…).
    pub polarity: Option<String>,
    pub mod_rank: u32,
    pub kind: ListingKind,
    pub private: bool,
    pub note: String,
}

/// warframe.market's riven polarities; it rejects any other value, so an
/// unknown one becomes madurai (as the original does).
fn wfm_polarity(polarity: Option<&str>) -> &'static str {
    match polarity {
        Some("AP_DEFENSE") => "vazarin",
        Some("AP_TACTIC") => "naramon",
        _ => "madurai",
    }
}

impl RivenListing {
    /// `POST /v1/auctions/create` body (original: `createRivenAuction`). Fails on
    /// a stat warframe.market has no attribute for.
    pub fn body(&self) -> crate::Result<Value> {
        let attributes = self
            .attributes
            .iter()
            .map(|(tag, value, positive)| {
                let url_name = wfm_attribute(tag).ok_or_else(|| anyhow::anyhow!("warframe.market has no attribute for {tag}"))?;
                Ok(serde_json::json!({ "url_name": url_name, "value": value, "positive": positive }))
            })
            .collect::<crate::Result<Vec<Value>>>()?;
        let (starting, buyout, min_reputation) = match self.kind {
            ListingKind::Direct { price } => (price, Some(price), 0),
            ListingKind::Auction { starting, buyout, min_reputation } => (starting, buyout.filter(|b| *b > 0), min_reputation),
        };
        let mut body = serde_json::json!({
            "item": {
                "type": "riven",
                "name": self.name.to_lowercase(),
                "weapon_url_name": self.weapon_slug,
                "attributes": attributes,
                "re_rolls": self.rerolls,
                "mastery_level": self.mastery_level,
                "polarity": wfm_polarity(self.polarity.as_deref()),
                "mod_rank": self.mod_rank,
            },
            "starting_price": starting,
            // Required: null means no buyout.
            "buyout_price": buyout,
            "minimal_reputation": min_reputation,
            "private": self.private,
        });
        if !self.note.trim().is_empty() {
            body["note"] = Value::String(self.note.trim().to_string());
        }
        Ok(body)
    }
}

/// Lists a riven; returns the new auction's id.
pub fn create_auction(listing: &RivenListing) -> crate::Result<String> {
    let body = listing.body()?;
    log::info!("listing riven for {} ({} attributes)", listing.weapon_slug, listing.attributes.len());
    let data = wfm_client::request(Api::V1, reqwest::Method::POST, "/auctions/create", Some(&body), true)?;
    Ok(data.pointer("/payload/auction/id").and_then(Value::as_str).unwrap_or_default().to_string())
}

#[cfg(test)]
mod listing_tests {
    use super::*;

    fn listing(kind: ListingKind) -> RivenListing {
        RivenListing {
            weapon_slug: "soma".into(),
            name: "Crita-visicron".into(),
            attributes: vec![("WeaponCritChanceMod".into(), 164.3, true), ("WeaponRecoilReductionMod".into(), 74.5, false)],
            rerolls: 12,
            mastery_level: 16,
            polarity: Some("AP_TACTIC".into()),
            mod_rank: 8,
            kind,
            private: false,
            note: " ".into(),
        }
    }

    #[test]
    fn direct_sale_is_buyout_only() {
        let b = listing(ListingKind::Direct { price: 250 }).body().unwrap();
        assert_eq!((b["starting_price"].as_u64(), b["buyout_price"].as_u64()), (Some(250), Some(250)));
        assert_eq!(b["item"]["name"], "crita-visicron");
        assert_eq!(b["item"]["polarity"], "naramon");
        assert_eq!(b["item"]["attributes"][0]["url_name"], "critical_chance");
        assert_eq!(b["item"]["attributes"][1]["positive"], false);
        assert!(b.get("note").is_none());
    }

    #[test]
    fn auction_without_buyout_sends_null() {
        let b = listing(ListingKind::Auction { starting: 100, buyout: None, min_reputation: 5 }).body().unwrap();
        assert!(b["buyout_price"].is_null());
        assert_eq!(b["minimal_reputation"], 5);
    }

    #[test]
    fn parses_own_listings() {
        let json = serde_json::json!({ "payload": { "auctions": [
            { "id": "a1", "is_direct_sell": true, "buyout_price": 250, "starting_price": 250, "top_bid": null, "visible": false,
              "private": false, "closed": false, "minimal_reputation": 0, "note": "pm me",
              "item": { "name": "crita-visicron", "weapon_url_name": "soma", "mod_rank": 8, "re_rolls": 12, "mastery_level": 16,
                        "polarity": "naramon", "attributes": [{ "url_name": "critical_chance", "value": 164.3, "positive": true }] } },
            { "id": "a2", "closed": true, "item": { "weapon_url_name": "soma" } },
        ] } });
        let list = parse_auctions(&json);
        assert_eq!(list.len(), 2);
        let a = &list[0];
        assert!(a.direct_sell && !a.visible && a.top_bid.is_none());
        assert_eq!((a.weapon_slug.as_str(), a.mod_rank, a.note.as_str()), ("soma", 8, "pm me"));
        assert!(list[1].closed);
        // A direct sale keeps buyout = price; an auction keeps its buyout.
        let b = a.update_body(300, true);
        assert_eq!((b["starting_price"].as_u64(), b["buyout_price"].as_u64(), b["visible"].as_bool()), (Some(300), Some(300), Some(true)));
        let auction = RivenAuction { direct_sell: false, buyout: None, ..a.clone() };
        assert!(auction.update_body(90, false)["buyout_price"].is_null());

        let sale = RivenAuction { owner: "Seller".into(), ..a.clone() };
        assert_eq!(
            sale.whisper("Soma").as_deref(),
            Some("/w Seller Hi! I want to buy: \"Soma Crita-visicron\" riven for 250 platinum. (warframe.market via FluffyFrame)")
        );
        // Bidding auctions and listings without a known owner have no whisper.
        assert!(auction.whisper("Soma").is_none());
        assert!(a.whisper("Soma").is_none());
    }

    #[test]
    fn unknown_stat_is_refused() {
        let mut l = listing(ListingKind::Direct { price: 1 });
        l.attributes.push(("NotAStat".into(), 1.0, true));
        assert!(l.body().is_err());
    }

    fn auction(id: &str, weapon: &str, name: &str) -> RivenAuction {
        RivenAuction {
            id: id.into(),
            buyout: None,
            starting: Some(10),
            owner: String::new(),
            owner_status: String::new(),
            name: name.into(),
            rerolls: 0,
            mastery: 8,
            polarity: String::new(),
            attributes: Vec::new(),
            direct_sell: true,
            weapon_slug: weapon.into(),
            mod_rank: 0,
            top_bid: None,
            min_reputation: 0,
            note: String::new(),
            visible: true,
            private: false,
            closed: false,
        }
    }

    #[test]
    fn identifies_own_listings_by_contract_or_player_name() {
        let mut a = auction("1", "soma", "test");
        a.owner = "Seller".into();
        assert!(a.is_mine(Some("seller"), &[]));
        assert!(a.is_mine(Some("Seller#1234"), &[]));
        assert!(!a.is_mine(None, &[]));
        assert!(!a.is_mine(Some("Another"), &[auction("2", "soma", "test")]));
        a.owner = "?".into();
        assert!(a.is_mine(None, &[auction("1", "soma", "test")]));
        assert!(!a.is_mine(Some("?"), &[]));
    }

    #[test]
    fn compares_individual_buff_rolls_at_listing_rank() {
        use crate::services::{riven_data::RivenTables, rivens::*};
        use serde_json::json;
        let rifle = "/Lotus/Upgrades/Mods/Randomized/LotusRifleRandomModRare";
        let mut tables = RivenTables::default();
        tables.add_mods(&[json!({"uniqueName": rifle, "upgradeEntries": [
            {"tag": "WeaponCritChanceMod", "upgradeValues": [{"value": 0.016666, "locTag": "|val|% Critical Chance"}]},
            {"tag": "WeaponCritDamageMod", "upgradeValues": [{"value": 0.01, "locTag": "|val|% Critical Damage"}]}
        ]})]);
        let owned = parse_owned(&json!({
            "ItemType": rifle,
            "UpgradeFingerprint": r#"{"compat":"/W/Gun","lvl":8,"buffs":[{"Tag":"WeaponCritChanceMod","Value":0},{"Tag":"WeaponCritDamageMod","Value":0}],"curses":[{"Tag":"WeaponZoomFovMod","Value":0}]}"#
        })).unwrap();
        let mine = [("WeaponCritChanceMod", true), ("WeaponCritDamageMod", true), ("WeaponZoomFovMod", false)];
        let mut a = auction("1", "gun", "test");
        let score = |a: &RivenAuction| {
            let diff = compare_listing(&owned, DISPOSITION, &tables, a, GradeComparison::default()).grade_difference;
            diff.map(|d| similarity(&mine, &a.attributes, d).0)
        };
        let cx = StatContext { positive: true, buffs: 2, curses: 1, rank: a.mod_rank, disposition: DISPOSITION };
        let value = |tag, roll| card_value(tables.entry(rifle, tag), tag, roll, cx);
        a.attributes = vec![
            ("critical_chance".into(), value(mine[0].0, 0.0), true),
            ("critical_damage".into(), value(mine[1].0, 0.0), true),
            ("zoom".into(), -5.0, false),
        ];
        assert_eq!(score(&a), Some(100.0));
        let scale = |listing: &RivenAuction| compare_listing(&owned, DISPOSITION, &tables, listing, GradeComparison::default()).difference_scale;
        assert_eq!(scale(&a), Some(9.0));
        let mut other = a.clone();
        other.attributes.pop();
        assert_eq!(scale(&other), None);
        other.attributes.push(("multishot".into(), 10.0, true));
        assert_eq!(scale(&other), None);
        a.attributes[2].1 = -10.0;
        assert_eq!(score(&a), Some(100.0));
        a.attributes[0].1 = value(mine[0].0, 1.0);
        assert_eq!(score(&a), Some(95.0));
        a.attributes[1].1 = value(mine[1].0, 1.0);
        assert_eq!(score(&a), Some(90.0));
        a.attributes[0].1 = 9999.0;
        a.attributes[1].1 = 9999.0;
        assert_eq!(score(&a), None);

        // A rank-zero listing with both values entered at max rank.
        let max = StatContext { rank: MAX_RANK, ..cx };
        let max_value = |tag, roll| card_value(tables.entry(rifle, tag), tag, roll, max);
        a.attributes[0].1 = max_value(mine[0].0, 0.0);
        assert_eq!(score(&a), None);
        a.attributes[1].1 = max_value(mine[1].0, 0.0);
        assert_eq!(score(&a), Some(100.0));
        assert_eq!(scale(&a), Some(1.0));
        a.attributes[0].1 = max_value(mine[0].0, 0.04);
        let close = score(&a).unwrap();
        assert!(close < 100.0 && close.round() == 100.0);

        // Opposite extremes have identical averages but differ on both buffs.
        let mut swapped = owned.clone();
        swapped.buffs[1].roll = 1.0;
        a.attributes[0].1 = max_value(mine[0].0, 1.0);
        let diff = |mode| compare_listing(&swapped, DISPOSITION, &tables, &a, mode).grade_difference;
        assert_eq!(diff(GradeComparison::default()), Some(1.0));
        assert_eq!(diff(GradeComparison::AverageGrade), Some(0.0));
    }

    #[test]
    fn contracts_without_their_riven() {
        let weapon = |slug: &str, game_ref: Option<&str>| RivenWeapon {
            slug: slug.into(),
            name: slug.into(),
            game_ref: game_ref.map(str::to_string),
            riven_type: None,
            disposition: None,
        };
        let weapons = RivenWeapons {
            weapons: vec![weapon("soma", Some("/Lotus/Soma")), weapon("torid", Some("/Lotus/Torid")), weapon("odd", None)],
            ..Default::default()
        };
        let auctions = vec![
            auction("kept", "soma", "crita-visicron"),
            auction("sold", "soma", "acri-tron"),
            auction("unnamed", "torid", "vexi-tis"),
            auction("no-ref", "odd", "pura-dex"),
        ];
        let owned = vec![("/lotus/soma".to_string(), Some("crita-visicron".to_string())), ("/lotus/torid".to_string(), None)];
        let gone: Vec<_> = unowned_auctions(&auctions, &weapons, &owned).into_iter().map(|a| a.id).collect();
        assert_eq!(gone, vec!["sold"]);
    }

    #[test]
    fn finds_the_traded_riven_contract() {
        let auctions = vec![auction("a", "soma", "crita-visicron"), auction("b", "torid", "acri-tron"), auction("c", "lex", "acri-tron")];
        let found = |name: &str| traded_auction(&auctions, name).map(|a| a.id.as_str());
        assert_eq!(found("Soma Prime Crita-visicron"), Some("a"));
        assert_eq!(found("Soma Crita-visicron (Rank 8)"), Some("a"));
        assert_eq!(found("Torid Acri-tron"), None, "two contracts share the name");
        assert_eq!(found("Soma Visicron"), None);
    }
}
