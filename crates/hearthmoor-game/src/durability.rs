//! Durability: the price of dying. Each death takes 10% of its maximum durability from every worn
//! item that has any, as vanilla's `DurabilityLossAll(0.10)` does; an item worn down to nothing
//! is broken and adds no armor or damage until it is mended. An armorer or weaponsmith mends it
//! for vanilla's price: the points lost × the item level's cost for its weapon or armor type
//! (`DurabilityCosts.dbc`) × its quality's multiplier (`DurabilityQuality.dbc`), the same bill
//! the merchant window's repair button shows. [`super::vendor`] takes the repair requests.

use benilla_app::host::{OfflineLink, RepairTables};
use benilla_protocol::SessionEvent;
use bevy::prelude::*;

use super::combat::HeroState;
use super::data::Zone;
use super::inventory::{self, Inventory, Stack};
use super::realm::{self, Belongings};
use super::ui::Chronicle;

/// The share of maximum durability a death costs every worn item.
const DEATH_WEAR: f32 = 0.10;

/// On the frame the hero dies, wears down what it wears.
pub(super) fn wear_on_death(
    link: Option<Res<OfflineLink>>,
    zone: Res<Zone>,
    state: Res<HeroState>,
    mut b: ResMut<Belongings>,
    mut chronicle: ResMut<Chronicle>,
    mut was_dead: Local<bool>,
) {
    let dead = state.dead();
    if dead == *was_dead {
        return;
    }
    *was_dead = dead;
    if !dead {
        return;
    }
    let worn = b.inv.wear(&zone.0.item, DEATH_WEAR);
    if worn.is_empty() {
        return;
    }
    if let Some(link) = &link {
        for st in &worn {
            let _ = link.events.send(realm::durability_event(st, &zone));
        }
        let _ = link.events.send(SessionEvent::ObjectUpdateEnd);
    }
    b.dirty = true;
    b.rev += 1;
    let broke: Vec<&str> = worn
        .iter()
        .filter_map(|st| zone.item(st.entry).filter(|d| inventory::broken(st, d)))
        .map(|d| d.name.as_str())
        .collect();
    chronicle.say(
        "Your equipment has been damaged (10% durability).",
        0xFF6A5A,
    );
    if !broke.is_empty() {
        chronicle.say(
            format!(
                "Broken: {}. It does nothing until an armorer or weaponsmith repairs it.",
                broke.join(", ")
            ),
            0xFF6A5A,
        );
    }
}

/// What mending one item costs, in copper; 0 when it needs none or cannot be mended.
pub(super) fn cost(tables: Option<&RepairTables>, zone: &Zone, st: &Stack) -> u32 {
    let (Some(tables), Some(d)) = (tables, zone.item(st.entry)) else {
        return 0;
    };
    tables.0.repair_cost(
        st.lost.min(d.max_durability),
        d.item_level,
        d.quality,
        d.class,
        d.subclass,
        0.0,
    )
}

/// The items a repair request covers, by slot: one item, or (`item_guid` 0) everything worn and
/// carried that has lost durability, as vmangos `DurabilityRepairAll` sweeps.
pub(super) fn to_mend(inv: &Inventory, item_guid: u64) -> Vec<(u8, Stack)> {
    inv.items()
        .filter(|(_, st)| st.lost > 0 && (item_guid == 0 || st.guid == item_guid))
        .collect()
}

/// Mends what the request covers if the purse holds the whole bill; the bill, or `None` when it
/// could not be paid (vmangos repairs nothing then).
pub(super) fn repair(
    tables: Option<&RepairTables>,
    zone: &Zone,
    b: &mut Belongings,
    item_guid: u64,
) -> Result<(u32, Vec<Stack>), u32> {
    let items = to_mend(&b.inv, item_guid);
    let bill: u32 = items.iter().map(|(_, st)| cost(tables, zone, st)).sum();
    if bill > b.money {
        return Err(bill);
    }
    let mended: Vec<Stack> = items
        .iter()
        .filter_map(|(slot, _)| b.inv.mend(*slot))
        .collect();
    b.money -= bill;
    if !mended.is_empty() {
        b.dirty = true;
        b.rev += 1;
    }
    Ok((bill, mended))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inventory::MAIN_HAND;

    fn zone() -> Zone {
        let text = r#"
name = "Test"
map = 0
start = [0, 0, 0]

[[item]]
entry = 25
name = "Worn Shortsword"
class = 2
subclass = 7
display = 1542
quality = 1
inventory_type = 21
item_level = 2
max_durability = 20
dmg_min = 1
dmg_max = 3
"#;
        Zone(toml::from_str(text).unwrap())
    }

    /// Level 2, one-handed sword column 7 costs 3 a point; the common-quality multiplier is 1.
    fn tables() -> RepairTables {
        let mut row = vec![0; 29];
        row[7] = 3;
        RepairTables(benilla_formats::DurabilityTables::from_rows(
            [(2, row)],
            [1.0, 1.0, 1.0, 1.0, 1.0],
        ))
    }

    fn hero() -> Belongings {
        let mut inv = Inventory::default();
        inv.place(MAIN_HAND, 25, 1);
        Belongings::new(inv, "T".into(), 100)
    }

    #[test]
    fn deaths_wear_gear_down_until_it_breaks() {
        let zone = zone();
        let mut b = hero();
        for _ in 0..9 {
            b.inv.wear(&zone.0.item, DEATH_WEAR);
        }
        assert_eq!(b.inv.get(MAIN_HAND).unwrap().lost, 18);
        assert!(b.inv.weapon_damage(&zone.0.item) > 0.0);
        b.inv.wear(&zone.0.item, DEATH_WEAR);
        // Broken: the sword swings as bare hands.
        assert_eq!(b.inv.get(MAIN_HAND).unwrap().lost, 20);
        assert_eq!(b.inv.weapon_damage(&zone.0.item), 0.0);
        // Already broken: no further loss, nothing reported.
        assert!(b.inv.wear(&zone.0.item, DEATH_WEAR).is_empty());
    }

    #[test]
    fn a_repair_costs_the_points_lost_at_the_items_rate() {
        let zone = zone();
        let tables = tables();
        let mut b = hero();
        b.inv.wear(&zone.0.item, DEATH_WEAR);
        b.inv.wear(&zone.0.item, DEATH_WEAR);
        let (bill, mended) = repair(Some(&tables), &zone, &mut b, 0).unwrap();
        // 4 points at 3 copper each.
        assert_eq!((bill, mended.len(), b.money), (12, 1, 88));
        assert_eq!(b.inv.get(MAIN_HAND).unwrap().lost, 0);
        // Nothing left to mend: free.
        assert_eq!(repair(Some(&tables), &zone, &mut b, 0).unwrap().0, 0);
    }

    #[test]
    fn a_repair_the_purse_cannot_cover_mends_nothing() {
        let zone = zone();
        let tables = tables();
        let mut b = hero();
        b.money = 5;
        b.inv.wear(&zone.0.item, DEATH_WEAR);
        b.inv.wear(&zone.0.item, DEATH_WEAR);
        assert_eq!(repair(Some(&tables), &zone, &mut b, 0), Err(12));
        assert_eq!((b.inv.get(MAIN_HAND).unwrap().lost, b.money), (4, 5));
    }
}
