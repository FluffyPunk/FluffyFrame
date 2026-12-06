//! Values views derive from the inventory, game data and catalog, computed
//! once per change of those instead of every frame. A view keeps a
//! [`Derived`] per value; the inventory, item database and catalog are each
//! replaced (never mutated) on refresh, so `Arc` identity tells when to
//! recompute. The key holds its `Arc`s, so a freed one's address can't be
//! reused by its replacement and pass for it.

use std::sync::Arc;

use fluffyframe_core::services::inventory::Inventory;
use fluffyframe_core::services::item_database::ItemDb;
use fluffyframe_core::services::wfm_catalog::Catalog;

use super::AppState;

/// The shared data a value was computed from, plus the view's own input (a
/// filter flag).
#[derive(Clone)]
pub struct DataKey {
    inventory: Option<Arc<Inventory>>,
    db: Option<Arc<ItemDb>>,
    catalog: Option<Arc<Catalog>>,
    extra: u64,
}

fn same<T>(a: &Option<Arc<T>>, b: &Option<Arc<T>>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => Arc::ptr_eq(a, b),
        (None, None) => true,
        _ => false,
    }
}

impl PartialEq for DataKey {
    fn eq(&self, o: &Self) -> bool {
        same(&self.inventory, &o.inventory) && same(&self.db, &o.db) && same(&self.catalog, &o.catalog) && self.extra == o.extra
    }
}

impl DataKey {
    pub fn of(state: &AppState) -> Self {
        Self { inventory: state.inventory.clone(), db: state.db.clone(), catalog: state.catalog.clone(), extra: 0 }
    }

    pub fn with(self, extra: u64) -> Self {
        Self { extra, ..self }
    }
}

/// One cached value and the key it was computed for.
pub struct Derived<T> {
    cached: Option<(DataKey, Arc<T>)>,
}

impl<T> Default for Derived<T> {
    fn default() -> Self {
        Self { cached: None }
    }
}

impl<T> Derived<T> {
    /// The value for `key`, computing it only when the key changed.
    pub fn get(&mut self, key: DataKey, compute: impl FnOnce() -> T) -> Arc<T> {
        match &self.cached {
            Some((k, v)) if *k == key => v.clone(),
            _ => {
                let v = Arc::new(compute());
                self.cached = Some((key, v.clone()));
                v
            }
        }
    }
}
