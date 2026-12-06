//! An item's price history on warframe.market, for the statistics charts (no
//! original: WFHelper linked to the site's statistics page instead).
//!
//! The v1 statistics endpoint (v2 has none) holds four series: closed trades and
//! live listings, each per hour over the last 48 hours and per day over the last
//! 90 days. A row is one bucket of one pool: a rank for mods and arcanes, a
//! refinement for relics, and for live listings also a side (buy or sell).

use chrono::{DateTime, Utc};
use serde::{Deserialize, Deserializer};

use super::wfm_client::{self, Api};
use super::wfm_orders::OrderType;
use super::wfm_stats_price::{Variant, relic_subtype};

/// One bucket (an hour or a day) of one pool.
#[derive(Debug, Clone, Deserialize)]
pub struct Bucket {
    #[serde(rename = "datetime")]
    pub time: DateTime<Utc>,
    /// Items traded (closed) or listed (live) in the bucket.
    #[serde(default, deserialize_with = "zero_if_null")]
    pub volume: f64,
    #[serde(rename = "min_price", default, deserialize_with = "zero_if_null")]
    pub min: f64,
    #[serde(rename = "max_price", default, deserialize_with = "zero_if_null")]
    pub max: f64,
    /// Closed trades only: the bucket's first and last trade price.
    #[serde(rename = "open_price", default)]
    pub open: Option<f64>,
    #[serde(rename = "closed_price", default)]
    pub close: Option<f64>,
    #[serde(rename = "avg_price", default, deserialize_with = "zero_if_null")]
    pub average: f64,
    /// Volume-weighted average: what the site's "Average" line shows.
    #[serde(rename = "wa_price", default, deserialize_with = "zero_if_null")]
    pub weighted_average: f64,
    #[serde(default, deserialize_with = "zero_if_null")]
    pub median: f64,
    /// Closed trades only: the site's moving average and Donchian channel.
    #[serde(default)]
    pub moving_avg: Option<f64>,
    #[serde(default)]
    pub donch_top: Option<f64>,
    #[serde(default)]
    pub donch_bot: Option<f64>,
    #[serde(default, alias = "rank")]
    pub mod_rank: Option<u32>,
    #[serde(default)]
    pub subtype: Option<String>,
    /// Live listings only.
    #[serde(default)]
    pub order_type: Option<OrderType>,
}

fn zero_if_null<'de, D: Deserializer<'de>>(d: D) -> Result<f64, D::Error> {
    Ok(Option::<f64>::deserialize(d)?.unwrap_or(0.0))
}

impl Bucket {
    /// Whether the bucket belongs to `variant`'s pool, as the price average counts
    /// them: a plain item's pool also takes rank 0 rows.
    pub fn in_pool(&self, variant: Variant) -> bool {
        match variant {
            Variant::Subtype(want) => self.subtype.as_deref() == Some(want),
            Variant::Rank(want) => self.mod_rank == Some(want),
            Variant::Base => self.mod_rank.is_none_or(|r| r == 0),
        }
    }
}

#[derive(Debug, Default, Deserialize)]
struct Ranges {
    #[serde(rename = "48hours", default)]
    hours: Vec<Bucket>,
    #[serde(rename = "90days", default)]
    days: Vec<Bucket>,
}

#[derive(Debug, Default, Deserialize)]
struct Payload {
    #[serde(default)]
    statistics_closed: Ranges,
    #[serde(default)]
    statistics_live: Ranges,
}

/// An item's whole statistics response, every pool included, oldest bucket first.
#[derive(Debug, Default)]
pub struct Statistics {
    pub closed_48h: Vec<Bucket>,
    pub closed_90d: Vec<Bucket>,
    pub live_48h: Vec<Bucket>,
    pub live_90d: Vec<Bucket>,
    /// Unix seconds when it was fetched.
    pub fetched_at: i64,
}

impl Statistics {
    pub fn from_json(json: serde_json::Value) -> crate::Result<Self> {
        let payload: Payload = serde_json::from_value(json.get("payload").cloned().unwrap_or_default())?;
        let sorted = |mut v: Vec<Bucket>| {
            v.sort_by_key(|b| b.time);
            v
        };
        Ok(Self {
            closed_48h: sorted(payload.statistics_closed.hours),
            closed_90d: sorted(payload.statistics_closed.days),
            live_48h: sorted(payload.statistics_live.hours),
            live_90d: sorted(payload.statistics_live.days),
            fetched_at: Utc::now().timestamp(),
        })
    }

    /// The pools the item trades in, for the pool picker: its ranks (lowest
    /// first), its relic refinements (Intact to Radiant), or just [`Variant::Base`].
    pub fn pools(&self) -> Vec<Variant> {
        let all = || self.closed_90d.iter().chain(&self.live_90d);
        let mut ranks: Vec<u32> = all().filter_map(|b| b.mod_rank).collect();
        ranks.sort_unstable();
        ranks.dedup();
        if !ranks.is_empty() {
            return ranks.into_iter().map(Variant::Rank).collect();
        }
        let subtypes: Vec<Variant> = ["intact", "exceptional", "flawless", "radiant"]
            .into_iter()
            .filter(|s| all().any(|b| b.subtype.as_deref() == Some(*s)))
            .filter_map(|s| relic_subtype(s).map(Variant::Subtype))
            .collect();
        if subtypes.is_empty() { vec![Variant::Base] } else { subtypes }
    }
}

pub fn fetch(slug: &str) -> crate::Result<Statistics> {
    Statistics::from_json(wfm_client::get(Api::V1, &format!("/items/{slug}/statistics"))?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_pools_and_sides() {
        let json = serde_json::json!({ "payload": {
            "statistics_closed": {
                "48hours": [
                    { "datetime": "2026-12-06T21:00:00.000+00:00", "volume": 1, "min_price": 30.0, "max_price": 30.0,
                      "open_price": 30.0, "closed_price": 30.0, "avg_price": 30.0, "wa_price": 30.0, "median": 30.0,
                      "moving_avg": 28.2, "donch_top": 30.0, "donch_bot": 20.0, "mod_rank": 0 },
                    { "datetime": "2026-12-06T20:00:00.000+00:00", "volume": 2, "min_price": 40, "max_price": 45,
                      "avg_price": 42.5, "wa_price": 43.0, "median": null, "mod_rank": 10 }
                ],
                "90days": []
            },
            "statistics_live": {
                "48hours": [
                    { "datetime": "2026-12-06T21:00:00.000+00:00", "volume": 11, "min_price": 42, "max_price": 45,
                      "avg_price": 43.5, "wa_price": 44.7, "median": 45.0, "order_type": "buy", "mod_rank": 10 }
                ],
                "90days": [
                    { "datetime": "2026-12-05T00:00:00.000+00:00", "volume": 9, "min_price": 8, "max_price": 20,
                      "avg_price": 14.0, "wa_price": 14.0, "median": 15.0, "order_type": "sell", "mod_rank": 0 },
                    { "datetime": "2026-12-05T00:00:00.000+00:00", "volume": 3, "min_price": 40, "max_price": 50,
                      "avg_price": 45.0, "wa_price": 45.0, "median": 45.0, "order_type": "sell", "mod_rank": 10 }
                ]
            }
        }});
        let stats = Statistics::from_json(json).unwrap();
        // Oldest first, whatever order the response had.
        assert_eq!(stats.closed_48h[0].mod_rank, Some(10));
        assert_eq!(stats.closed_48h[0].median, 0.0);
        assert_eq!(stats.closed_48h[1].donch_bot, Some(20.0));
        assert_eq!(stats.live_48h[0].order_type, Some(OrderType::Buy));
        assert_eq!(stats.pools(), vec![Variant::Rank(0), Variant::Rank(10)]);
        assert!(stats.closed_48h[1].in_pool(Variant::Rank(0)));
        assert!(stats.closed_48h[1].in_pool(Variant::Base));
        assert!(!stats.closed_48h[0].in_pool(Variant::Base));
    }

    #[test]
    fn relic_refinements_in_game_order() {
        let row = |s: &str| serde_json::json!({ "datetime": "2026-12-05T00:00:00Z", "volume": 1, "subtype": s });
        let json = serde_json::json!({ "payload": {
            "statistics_closed": { "48hours": [], "90days": [row("radiant"), row("intact")] },
            "statistics_live": { "48hours": [], "90days": [] }
        }});
        let stats = Statistics::from_json(json).unwrap();
        assert_eq!(stats.pools(), vec![Variant::Subtype("intact"), Variant::Subtype("radiant")]);
        assert_eq!(Statistics::default().pools(), vec![Variant::Base]);
    }
}
