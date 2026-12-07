//! Order books and the user's own listings (original: `services/wfmOrders.ts`).

use reqwest::Method;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::wfm_client::{self, Api};
use super::wfm_stats_price::Variant;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OrderType {
    Sell,
    Buy,
}

impl OrderType {
    pub fn label(self) -> &'static str {
        match self {
            OrderType::Sell => "WTS",
            OrderType::Buy => "WTB",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Order {
    pub id: String,
    pub item_id: String,
    pub order_type: OrderType,
    pub platinum: u32,
    pub quantity: u32,
    pub rank: Option<u32>,
    pub visible: bool,
    pub user_name: Option<String>,
    /// warframe.market profile slug.
    pub user_slug: Option<String>,
    pub user_status: Option<String>,
    pub reputation: Option<i64>,
    /// Bulk items trade in batches: `platinum` buys this many units.
    pub per_trade: u32,
    /// Relic refinement ("radiant") for relic orders.
    pub subtype: Option<String>,
}

impl Order {
    /// Market pool of this order (rank or relic refinement).
    pub fn variant(&self) -> Variant {
        match self.subtype.as_deref().and_then(super::wfm_stats_price::relic_subtype) {
            Some(s) => Variant::Subtype(s),
            None => Variant::rank(self.rank),
        }
    }

    /// Platinum per single unit (bulk orders price a whole batch).
    pub fn unit_price(&self) -> f64 {
        self.platinum as f64 / self.per_trade.max(1) as f64
    }

    /// "3p", or "3p / 6" for a batch.
    pub fn price_text(&self) -> String {
        if self.per_trade > 1 { format!("{}p / {}", self.platinum, self.per_trade) } else { format!("{}p", self.platinum) }
    }

    pub fn profile_url(&self) -> Option<String> {
        self.user_slug.as_ref().map(|s| format!("https://warframe.market/profile/{s}"))
    }

    /// `/w <name> Hi! I want to buy: "<item>" for <plat> platinum. (warframe.market)`
    pub fn whisper(&self, item_name: &str) -> Option<String> {
        let name = self.user_name.as_deref()?;
        let verb = match self.order_type {
            OrderType::Sell => "buy",
            OrderType::Buy => "sell",
        };
        // A bulk order's price covers the whole batch, so say how many.
        let batch = if self.per_trade > 1 { format!(" x{}", self.per_trade) } else { String::new() };
        Some(format!(
            "/w {name} Hi! I want to {verb}: \"{item_name}\"{batch} for {} platinum. (warframe.market via FluffyFrame)",
            self.platinum
        ))
    }
}

fn parse_order(v: &Value) -> Option<Order> {
    let user = v.get("user");
    Some(Order {
        id: v.get("id")?.as_str()?.to_string(),
        item_id: v.get("itemId").and_then(Value::as_str).unwrap_or_default().to_string(),
        order_type: match v.get("type")?.as_str()? {
            "buy" => OrderType::Buy,
            _ => OrderType::Sell,
        },
        platinum: v.get("platinum").and_then(Value::as_u64).unwrap_or(0) as u32,
        quantity: v.get("quantity").and_then(Value::as_u64).unwrap_or(1) as u32,
        rank: v.get("rank").and_then(Value::as_u64).map(|r| r as u32),
        visible: v.get("visible").and_then(Value::as_bool).unwrap_or(true),
        user_name: user.and_then(|u| u.get("ingameName")).and_then(Value::as_str).map(str::to_string),
        user_slug: user.and_then(|u| u.get("slug")).and_then(Value::as_str).map(str::to_string),
        user_status: user.and_then(|u| u.get("status")).and_then(Value::as_str).map(str::to_string),
        reputation: user.and_then(|u| u.get("reputation")).and_then(Value::as_i64),
        per_trade: v.get("perTrade").and_then(Value::as_u64).unwrap_or(1).max(1) as u32,
        subtype: v.get("subtype").and_then(Value::as_str).map(str::to_string),
    })
}

fn parse_list(v: &Value) -> Vec<Order> {
    v.as_array().map(|a| a.iter().filter_map(parse_order).collect()).unwrap_or_default()
}

#[derive(Debug, Clone, Default)]
pub struct TopOrders {
    pub sell: Vec<Order>,
    pub buy: Vec<Order>,
}

/// Best online orders for an item (v2 `/orders/item/{slug}/top`).
pub fn top_orders(slug: &str, variant: Variant) -> crate::Result<TopOrders> {
    let path = format!("/orders/item/{slug}/top{}", variant.query());
    let data = wfm_client::unwrap_v2(wfm_client::get(Api::V2, &path)?)?;
    Ok(TopOrders {
        sell: parse_list(data.get("sell").unwrap_or(&Value::Null)),
        buy: parse_list(data.get("buy").unwrap_or(&Value::Null)),
    })
}

/// Every order for an item, as warframe.market's item page lists them (v2
/// `/orders/item/{slug}`: any status; `/top` has online users only). That
/// endpoint ignores rank and refinement, so the pool is picked out here
/// (`None`: every rank, as the site's "All" rank filter).
pub fn all_orders(slug: &str, variant: Option<Variant>) -> crate::Result<TopOrders> {
    let data = wfm_client::unwrap_v2(wfm_client::get(Api::V2, &format!("/orders/item/{slug}"))?)?;
    Ok(order_book(parse_list(&data), variant))
}

/// Where a user's status sorts: in game, online, then offline.
pub fn status_rank(order: &Order) -> u8 {
    match order.user_status.as_deref() {
        Some("ingame") => 0,
        Some("online") => 1,
        _ => 2,
    }
}

/// The visible orders of `variant` (`None`: of any pool), by status and then price: cheapest sells
/// and highest buys first.
fn order_book(orders: Vec<Order>, variant: Option<Variant>) -> TopOrders {
    let (mut sell, mut buy): (Vec<Order>, Vec<Order>) =
        orders.into_iter().filter(|o| o.visible && variant.is_none_or(|v| o.variant() == v)).partition(|o| o.order_type == OrderType::Sell);
    sell.sort_by(|a, b| status_rank(a).cmp(&status_rank(b)).then(a.unit_price().total_cmp(&b.unit_price())));
    buy.sort_by(|a, b| status_rank(a).cmp(&status_rank(b)).then(b.unit_price().total_cmp(&a.unit_price())));
    TopOrders { sell, buy }
}

pub fn my_orders() -> crate::Result<Vec<Order>> {
    let data = wfm_client::unwrap_v2(wfm_client::request(Api::V2, Method::GET, "/orders/my", None, true)?)?;
    Ok(parse_list(&data))
}

#[derive(Debug, Clone)]
pub struct NewOrder {
    pub item_id: String,
    pub order_type: OrderType,
    pub platinum: u32,
    pub quantity: u32,
    pub variant: Variant,
    pub visible: bool,
    /// Units per trade. warframe.market rejects (400) a listing of a bulk-tradable item
    /// without it, so set it for those (`CatalogItem::bulk_tradable`) and only those.
    pub per_trade: Option<u32>,
}

pub fn create_order(order: &NewOrder) -> crate::Result<Order> {
    let mut body = json!({
        "itemId": order.item_id,
        "type": order.order_type,
        "platinum": order.platinum,
        "quantity": order.quantity.max(1),
        "visible": order.visible,
    });
    match order.variant {
        Variant::Base => {}
        Variant::Rank(rank) => body["rank"] = json!(rank),
        Variant::Subtype(subtype) => body["subtype"] = json!(subtype),
    }
    if let Some(per_trade) = order.per_trade {
        body["perTrade"] = json!(per_trade.max(1));
    }
    let data = wfm_client::unwrap_v2(wfm_client::request(Api::V2, Method::POST, "/order", Some(&body), true)?)?;
    parse_order(&data).ok_or_else(|| anyhow::anyhow!("unexpected order response"))
}

/// `per_trade` as in [`NewOrder::per_trade`]: `Some` for bulk-tradable items only.
pub fn update_order(id: &str, platinum: u32, quantity: u32, per_trade: Option<u32>, visible: bool) -> crate::Result<()> {
    let mut body = json!({ "platinum": platinum, "quantity": quantity.max(1), "visible": visible });
    if let Some(per_trade) = per_trade {
        body["perTrade"] = json!(per_trade.max(1));
    }
    wfm_client::request(Api::V2, Method::PATCH, &format!("/order/{id}"), Some(&body), true)?;
    Ok(())
}

pub fn delete_order(id: &str) -> crate::Result<()> {
    wfm_client::request(Api::V2, Method::DELETE, &format!("/order/{id}"), None, true)?;
    Ok(())
}

#[cfg(test)]
mod best_orders_tests {
    use super::*;

    fn order(kind: OrderType, platinum: u32, rank: Option<u32>, status: &str) -> Order {
        Order {
            id: format!("{platinum}"),
            item_id: String::new(),
            order_type: kind,
            platinum,
            quantity: 1,
            rank,
            visible: true,
            user_name: None,
            user_slug: None,
            user_status: Some(status.into()),
            reputation: None,
            per_trade: 1,
            subtype: None,
        }
    }

    #[test]
    fn lists_every_order_of_the_variant_by_status_then_price() {
        let mut orders: Vec<Order> = (1..=8).map(|p| order(OrderType::Sell, 10 + p, Some(5), "offline")).collect();
        orders.push(order(OrderType::Sell, 1, Some(0), "ingame")); // other rank
        orders.push(order(OrderType::Sell, 30, Some(5), "online"));
        orders.push(order(OrderType::Sell, 40, Some(5), "ingame"));
        orders.push(order(OrderType::Sell, 35, Some(5), "ingame"));
        orders.push(order(OrderType::Buy, 9, Some(5), "online"));
        orders.push(order(OrderType::Buy, 12, Some(5), "offline"));
        orders.push(order(OrderType::Buy, 7, Some(5), "ingame"));
        let mut hidden = order(OrderType::Sell, 2, Some(5), "ingame");
        hidden.visible = false;
        orders.push(hidden);
        let prices = |o: &[Order]| o.iter().map(|o| o.platinum).collect::<Vec<_>>();
        let all = order_book(orders.clone(), None);
        assert_eq!(prices(&all.sell), vec![1, 35, 40, 30, 11, 12, 13, 14, 15, 16, 17, 18]);
        let book = order_book(orders, Some(Variant::Rank(5)));
        assert_eq!(prices(&book.sell), vec![35, 40, 30, 11, 12, 13, 14, 15, 16, 17, 18]);
        assert_eq!(prices(&book.buy), vec![7, 9, 12]);
    }
}
