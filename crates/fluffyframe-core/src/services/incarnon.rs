//! Incarnon Genesis tracker: which Genesis adapters the inventory holds right now,
//! installed on an owned weapon or still waiting as an item.
//!
//! An unused adapter is a `MiscItems` stack; an installed one is the Genesis
//! `Features` flag on the weapon. The flag doesn't name the adapter, so weapons are
//! matched by name: the adapter is "<base> Incarnon Genesis" and fits every variant
//! of that base (Boltor Prime, Prisma Angstrum, MK1-Paris…), so one adapter can be
//! installed on several weapons of the family.
//!
//! An adapter installed on a weapon since sold is missing: nothing of it is left.
//! DE's `EvolutionProgress` outlives the weapon, so it is deliberately not a trace.

use std::collections::HashMap;

use super::inventory::Inventory;
use super::item_database::{ItemDb, ItemKind};

/// Folder of the adapters, then `Primary/`, `Secondary/` or `Melee/`.
const ADAPTER_PREFIX: &str = "/Lotus/Types/Items/MiscItems/IncarnonAdapters/";
const NAME_SUFFIX: &str = " Incarnon Genesis";
const VARIANT_PREFIXES: &[&str] = &["Prisma ", "MK1-", "Rakta ", "Sancti ", "Secura ", "Synoid ", "Telos ", "Vaykor ", "Dex "];
const VARIANT_SUFFIXES: &[&str] = &[" Prime", " Vandal", " Wraith"];

#[derive(Debug, Clone)]
pub struct IncarnonRow {
    /// The adapter's uniqueName.
    pub unique_name: String,
    /// The adapter's name ("Torid Incarnon Genesis").
    pub name: String,
    pub kind: ItemKind,
    /// Adapters in the inventory, not installed yet.
    pub unused: u64,
    /// Owned weapons with this Genesis installed (several of one family can have it).
    pub installed_on: Vec<String>,
}

impl IncarnonRow {
    /// In the inventory now: installed on an owned weapon or unused.
    pub fn acquired(&self) -> bool {
        !self.installed_on.is_empty() || self.unused > 0
    }
}

/// "Boltor Prime" / "Prisma Angstrum" → the base the adapter is named after.
fn base_name(mut name: &str) -> &str {
    for p in VARIANT_PREFIXES {
        name = name.strip_prefix(p).unwrap_or(name);
    }
    for s in VARIANT_SUFFIXES {
        name = name.strip_suffix(s).unwrap_or(name);
    }
    name
}

/// Every Genesis adapter in the game data, Primary, Secondary then Melee, by name.
pub fn rows(inv: &Inventory, db: &ItemDb) -> Vec<IncarnonRow> {
    let mut rows: Vec<IncarnonRow> = db
        .items
        .values()
        .filter_map(|i| {
            let kind = match i.unique_name.strip_prefix(ADAPTER_PREFIX)?.split('/').next()? {
                "Primary" => ItemKind::Primary,
                "Secondary" => ItemKind::Secondary,
                "Melee" => ItemKind::Melee,
                _ => return None,
            };
            Some(IncarnonRow {
                unique_name: i.unique_name.clone(),
                name: i.name.clone(),
                kind,
                unused: inv.count_of(&i.unique_name),
                installed_on: Vec::new(),
            })
        })
        .collect();
    let order = |k: ItemKind| [ItemKind::Primary, ItemKind::Secondary, ItemKind::Melee].iter().position(|&x| x == k);
    rows.sort_by(|a, b| order(a.kind).cmp(&order(b.kind)).then(a.name.cmp(&b.name)));

    let by_base: HashMap<String, usize> =
        rows.iter().enumerate().map(|(i, r)| (r.name.strip_suffix(NAME_SUFFIX).unwrap_or(&r.name).to_string(), i)).collect();
    let row_of = |weapon: &str| by_base.get(base_name(&db.name(weapon))).copied();
    for e in inv.equipment.iter().filter(|e| e.incarnon) {
        // Zariman weapons are Incarnon without an adapter; their names match none.
        if let Some(i) = row_of(&e.unique_name) {
            rows[i].installed_on.push(e.unique_name.clone());
        }
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::inventory::OwnedEquipment;
    use crate::services::item_database::ItemInfo;

    fn info(unique: &str, name: &str, kind: ItemKind) -> ItemInfo {
        ItemInfo {
            unique_name: unique.into(),
            name: name.into(),
            description: String::new(),
            kind,
            product_category: None,
            mastery_req: 0,
            ducats: None,
            texture: None,
            max_rank: None,
            rarity: None,
            polarity: None,
            base_drain: None,
            mod_type: None,
            compat_name: None,
            masterable: true,
            max_level: 30,
            vaulted: false,
        }
    }

    fn weapon(unique: &str, incarnon: bool) -> OwnedEquipment {
        OwnedEquipment {
            unique_name: unique.into(),
            collection: "LongGuns".into(),
            xp: 0,
            item_id: None,
            favorite: false,
            shard_slots: vec![],
            modular_parts: vec![],
            incarnon,
        }
    }

    #[test]
    fn only_installed_or_unused_adapters_are_acquired() {
        let mut db = ItemDb::default();
        let adapter = |leaf: &str| format!("{ADAPTER_PREFIX}{leaf}IncarnonUnlocker");
        for (u, n, k) in [
            (adapter("Primary/Boltor"), "Boltor Incarnon Genesis", ItemKind::Resource),
            (adapter("Primary/Torid"), "Torid Incarnon Genesis", ItemKind::Resource),
            (adapter("Secondary/Angstrum"), "Angstrum Incarnon Genesis", ItemKind::Resource),
            (adapter("Melee/Skana"), "Skana Incarnon Genesis", ItemKind::Resource),
            ("/PrimeBoltor".into(), "Boltor Prime", ItemKind::Primary),
            ("/TelosBoltor".into(), "Telos Boltor", ItemKind::Primary),
            ("/Angstrum".into(), "Angstrum", ItemKind::Secondary),
            ("/Skana".into(), "Skana", ItemKind::Melee),
            ("/Laetum".into(), "Laetum", ItemKind::Secondary),
        ] {
            db.items.insert(u.clone(), info(&u, n, k));
        }
        let mut inv = Inventory::default();
        inv.items.push(crate::services::inventory::OwnedItem {
            unique_name: adapter("Primary/Torid"),
            count: 2,
            rank: None,
            collection: "MiscItems".into(),
        });
        inv.equipment.push(weapon("/PrimeBoltor", true));
        inv.equipment.push(weapon("/TelosBoltor", true));
        inv.equipment.push(weapon("/Laetum", true));
        // Owned, but no Genesis installed: no trace.
        inv.equipment.push(weapon("/Skana", false));

        let rows = rows(&inv, &db);
        let by = |n: &str| rows.iter().find(|r| r.name.starts_with(n)).unwrap();
        assert_eq!(rows.iter().map(|r| r.kind).collect::<Vec<_>>(), [ItemKind::Primary, ItemKind::Primary, ItemKind::Secondary, ItemKind::Melee]);
        assert_eq!(by("Boltor").installed_on, ["/PrimeBoltor", "/TelosBoltor"]);
        assert!(by("Torid").acquired() && by("Torid").installed_on.is_empty());
        assert_eq!(by("Torid").unused, 2);
        assert!(!by("Angstrum").acquired());
        assert!(!by("Skana").acquired());
    }
}
