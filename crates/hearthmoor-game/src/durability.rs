//! Durability: the price of dying. Each death takes 10% of its maximum durability from every worn
//! item that has any, as vanilla's `DurabilityLossAll(0.10)` does; an item worn down to nothing
//! is broken and adds no armor or damage until it is mended. An armorer or weaponsmith mends it
//! for vanilla's price: the points lost × the item level's cost for its weapon or armor type
//! (`DurabilityCosts.dbc`) × its quality's multiplier (`DurabilityQuality.dbc`), the same bill
//! the merchant window's repair button shows. [`super::vendor`] takes the repair requests.
//!
//! A Blacksmith has a second road: at an anvil the hero mends its worn gear with metal bars
//! instead of money (`content/repair.toml`). The bars are the vanilla price over a ratio, the gate
//! is a Blacksmithing level from the item's level and kind, and every bar trains Blacksmithing.
//! [`anvil_repair`] does it; the crafting panel's Repair tab and the bot press it.

use std::sync::LazyLock;

use benilla_app::host::{OfflineLink, RepairTables};
use benilla_protocol::SessionEvent;
use bevy::prelude::*;
use serde::Deserialize;

use super::combat::HeroState;
use super::data::{ItemDef, Zone};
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

const REPAIR_DATA: &str = include_str!("content/repair.toml");

/// Extra Blacksmithing levels a kind of item asks of the anvil repair (`[[kind]]` rows).
#[derive(Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(super) struct Kind {
    pub(super) name: String,
    pub(super) class: u32,
    /// `None` matches every subclass of the class.
    #[serde(default)]
    pub(super) subclass: Option<u32>,
    pub(super) extra: u32,
}

/// How a Blacksmith repairs worn gear at an anvil, from `content/repair.toml`: the bars the
/// vanilla repair price turns into, the Blacksmithing level the item asks and the XP it pays.
#[derive(Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(deny_unknown_fields)]
pub(super) struct RepairRules {
    /// The semantic key of the bar spent (an `[item_map]` key in `recipes.toml`).
    pub(super) bar: String,
    /// Copper of vanilla repair price one bar pays for.
    pub(super) copper_per_bar: u32,
    /// Blacksmithing XP for every bar spent.
    pub(super) xp_per_bar: f32,
    /// Item levels that add one level to the Blacksmithing the repair asks for.
    pub(super) item_levels_per_skill: u32,
    #[serde(default)]
    pub(super) kind: Vec<Kind>,
}

impl RepairRules {
    /// The bars a repair worth `copper` of vanilla price costs: one for every `copper_per_bar`,
    /// rounded up, and never fewer than one.
    pub(super) fn bars_for(&self, copper: u32) -> u32 {
        copper.div_ceil(self.copper_per_bar.max(1)).max(1)
    }

    /// The Blacksmithing level repairing `d` asks: its item level over `item_levels_per_skill`,
    /// rounded up and at least 1, plus its kind's `extra`.
    pub(super) fn min_skill(&self, d: &ItemDef) -> u32 {
        let base = d
            .item_level
            .div_ceil(self.item_levels_per_skill.max(1))
            .max(1);
        let extra = self
            .kind
            .iter()
            .find(|k| k.class == d.class && k.subclass.is_none_or(|s| s == d.subclass))
            .map_or(0, |k| k.extra);
        base + extra
    }

    /// The Blacksmithing XP `bars` spent on repairs train.
    pub(super) fn xp(&self, bars: u32) -> f32 {
        self.xp_per_bar * bars as f32
    }

    /// Everything wrong with the data that parsing alone does not catch.
    pub(super) fn problems(&self) -> Vec<String> {
        let mut out = Vec::new();
        if super::craft::book().item_entry(&self.bar).is_none() {
            out.push(format!(
                "bar `{}` is not in recipes.toml's item_map",
                self.bar
            ));
        }
        if self.copper_per_bar == 0 {
            out.push("copper_per_bar must be at least 1".into());
        }
        if !self.xp_per_bar.is_finite() || self.xp_per_bar < 0.0 {
            out.push(format!("invalid xp_per_bar {}", self.xp_per_bar));
        }
        if self.item_levels_per_skill == 0 {
            out.push("item_levels_per_skill must be at least 1".into());
        }
        out
    }
}

/// The anvil repair rules, parsed once.
pub(super) fn rules() -> &'static RepairRules {
    static RULES: LazyLock<RepairRules> =
        LazyLock::new(|| match toml::from_str::<RepairRules>(REPAIR_DATA) {
            Ok(r) => {
                for problem in r.problems() {
                    error!("hearthmoor: repair data: {problem}");
                }
                r
            }
            Err(e) => {
                error!("hearthmoor: repair data unreadable: {e}");
                RepairRules::default()
            }
        });
    &RULES
}

/// What repairing one worn item at the anvil takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Quote {
    pub(super) slot: u8,
    pub(super) entry: u32,
    /// The vanilla repair price, in copper, the bars stand in for.
    pub(super) copper: u32,
    pub(super) bars: u32,
    /// The Blacksmithing level it asks.
    pub(super) need_skill: u32,
}

/// The bars a batch of repairs costs: their vanilla prices summed, then turned into bars once, so
/// a repair-all of many lightly worn pieces costs what their copper adds up to, not a bar apiece.
pub(super) fn batch_bars(rules: &RepairRules, quotes: &[Quote]) -> u32 {
    rules.bars_for(quotes.iter().map(|q| q.copper).sum())
}

/// A quote for every worn item that has lost durability, by slot.
pub(super) fn quotes(
    rules: &RepairRules,
    tables: Option<&RepairTables>,
    zone: &Zone,
    inv: &Inventory,
) -> Vec<Quote> {
    inv.equipped()
        .filter(|(_, st)| st.lost > 0)
        .filter_map(|(slot, st)| {
            let d = zone.item(st.entry).filter(|d| d.max_durability > 0)?;
            let copper = cost(tables, zone, &st);
            Some(Quote {
                slot,
                entry: st.entry,
                copper,
                bars: rules.bars_for(copper),
                need_skill: rules.min_skill(d),
            })
        })
        .collect()
}

/// Why an anvil repair was not done.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum AnvilRefusal {
    /// Nothing worn has lost durability (or the slot asked for is not such an item).
    NothingToRepair,
    SkillTooLow {
        required: u32,
        current: u32,
    },
    MissingBars {
        have: u32,
        need: u32,
    },
}

/// A repair done at the anvil.
#[derive(Debug)]
pub(super) struct AnvilRepair {
    /// The items as they now are.
    pub(super) mended: Vec<Stack>,
    pub(super) bars: u32,
    /// Blacksmithing XP earned.
    pub(super) xp: f32,
    /// What spending the bars did to the pack.
    pub(super) change: inventory::Change,
    /// Worn items that needed mending but ask more Blacksmithing than the hero has.
    pub(super) skipped: Vec<Quote>,
}

/// Whether an anvil repair of everything the smith's `skill` allows would go through now: some
/// worn item needs mending, the level suffices for it and the pack holds the bars.
pub(super) fn anvil_ready(
    rules: &RepairRules,
    tables: Option<&RepairTables>,
    zone: &Zone,
    inv: &Inventory,
    skill: u32,
) -> bool {
    let doable: Vec<Quote> = quotes(rules, tables, zone, inv)
        .into_iter()
        .filter(|q| q.need_skill <= skill)
        .collect();
    let need = batch_bars(rules, &doable);
    let have = super::craft::book()
        .item_entry(&rules.bar)
        .map_or(0, |e| super::craft::pack_count(inv, e));
    !doable.is_empty() && have >= need
}

/// Mends worn gear at an anvil for bars: the item in `slot`, or (`None`) every worn item the
/// hero's Blacksmithing `skill` allows, priced as one batch (`batch_bars`). All or nothing: if the pack lacks the bars for the whole
/// request, nothing is mended and no bar is spent.
pub(super) fn anvil_repair(
    rules: &RepairRules,
    tables: Option<&RepairTables>,
    zone: &Zone,
    b: &mut Belongings,
    skill: u32,
    slot: Option<u8>,
) -> Result<AnvilRepair, AnvilRefusal> {
    let all = quotes(rules, tables, zone, &b.inv);
    let asked: Vec<Quote> = all
        .into_iter()
        .filter(|q| slot.is_none_or(|s| s == q.slot))
        .collect();
    if asked.is_empty() {
        return Err(AnvilRefusal::NothingToRepair);
    }
    let (doable, skipped): (Vec<Quote>, Vec<Quote>) =
        asked.into_iter().partition(|q| q.need_skill <= skill);
    if doable.is_empty() {
        let required = skipped.iter().map(|q| q.need_skill).min().unwrap_or(1);
        return Err(AnvilRefusal::SkillTooLow {
            required,
            current: skill,
        });
    }
    let need = batch_bars(rules, &doable);
    let bar = super::craft::book().item_entry(&rules.bar);
    let have = bar.map_or(0, |e| super::craft::pack_count(&b.inv, e));
    let Some(bar) = bar.filter(|_| have >= need) else {
        return Err(AnvilRefusal::MissingBars { have, need });
    };
    let change = super::craft::consume_from_pack(&mut b.inv, bar, need);
    let mended: Vec<Stack> = doable.iter().filter_map(|q| b.inv.mend(q.slot)).collect();
    b.dirty = true;
    b.rev += 1;
    Ok(AnvilRepair {
        mended,
        bars: need,
        xp: rules.xp(need),
        change,
        skipped,
    })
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

    /// The test zone's items for the anvil: a heavy axe, a cloth robe, a plate helm and the bar.
    fn anvil_zone() -> Zone {
        let mut z = zone();
        let extra = r#"
[[item]]
entry = 26
name = "Heavy Axe"
class = 2
subclass = 1
display = 1
quality = 1
inventory_type = 17
item_level = 9
max_durability = 40

[[item]]
entry = 27
name = "Cloth Robe"
class = 4
subclass = 1
display = 1
quality = 1
inventory_type = 5
item_level = 9
max_durability = 40

[[item]]
entry = 28
name = "Plate Helm"
class = 4
subclass = 4
display = 1
quality = 1
inventory_type = 1
item_level = 9
max_durability = 40

[[item]]
entry = 2840
name = "Copper Bar"
class = 7
subclass = 0
display = 1
quality = 1
inventory_type = 0
stackable = 20
"#;
        let more: crate::data::ZoneFile = toml::from_str(&format!(
            "name = \"T\"\nmap = 0\nstart = [0, 0, 0]\n{extra}"
        ))
        .unwrap();
        z.0.item.extend(more.item);
        z
    }

    /// One bar per 5 copper; Blacksmithing for every 2 item levels, weapons and plate +2 and +3.
    fn smith_rules() -> RepairRules {
        RepairRules {
            bar: "copper_bar".into(),
            copper_per_bar: 5,
            xp_per_bar: 8.0,
            item_levels_per_skill: 2,
            kind: vec![
                Kind {
                    name: "weapon".into(),
                    class: 2,
                    subclass: None,
                    extra: 2,
                },
                Kind {
                    name: "plate".into(),
                    class: 4,
                    subclass: Some(4),
                    extra: 3,
                },
            ],
        }
    }

    /// The hero in a worn shortsword (level 2, 20 durability) with `bars` Copper Bars in the pack.
    fn smith(zone: &Zone, bars: u32) -> Belongings {
        let mut b = hero();
        if bars > 0 {
            b.inv.add(&zone.0.item, 2840, bars).unwrap();
        }
        b
    }

    fn bars_in(b: &Belongings) -> u32 {
        b.inv.count_of(2840)
    }

    #[test]
    fn the_bar_cost_is_the_repair_price_over_the_ratio_rounded_up_and_at_least_one() {
        let rules = smith_rules();
        assert_eq!(rules.bars_for(0), 1);
        assert_eq!(rules.bars_for(1), 1);
        assert_eq!(rules.bars_for(5), 1);
        assert_eq!(rules.bars_for(6), 2);
        assert_eq!(rules.bars_for(12), 3);
        assert_eq!(rules.bars_for(100), 20);

        // Four points lost on the shortsword is 12 copper at the armorer: 3 bars at 5 copper each.
        let zone = anvil_zone();
        let tables = tables();
        let mut b = smith(&zone, 0);
        b.inv.wear(&zone.0.item, DEATH_WEAR);
        b.inv.wear(&zone.0.item, DEATH_WEAR);
        let q = quotes(&rules, Some(&tables), &zone, &b.inv);
        assert_eq!(q.len(), 1);
        assert_eq!((q[0].slot, q[0].copper, q[0].bars), (MAIN_HAND, 12, 3));
        // Without the price tables the repair still costs one bar.
        assert_eq!(quotes(&rules, None, &zone, &b.inv)[0].bars, 1);
        // Nothing lost, nothing to quote.
        assert!(quotes(&rules, Some(&tables), &zone, &hero().inv).is_empty());
    }

    #[test]
    fn the_blacksmithing_gate_rises_with_item_level_and_with_heavy_kinds() {
        let rules = smith_rules();
        let zone = anvil_zone();
        let by = |entry| zone.item(entry).unwrap();
        // Level 2 weapon: ceil(2 / 2) + 2.
        assert_eq!(rules.min_skill(by(25)), 3);
        // Level 9: ceil(9 / 2) = 5; a robe adds nothing, an axe 2, a plate helm 3.
        assert_eq!(rules.min_skill(by(27)), 5);
        assert_eq!(rules.min_skill(by(26)), 7);
        assert_eq!(rules.min_skill(by(28)), 8);
        // A level 0 item still asks Blacksmithing 1.
        let mut d = by(27).clone();
        d.item_level = 0;
        assert_eq!(rules.min_skill(&d), 1);
        // The shipped rules keep plate, mail and weapons above cloth and leather of one level.
        let shipped = super::rules();
        let robe = by(27);
        assert!(shipped.min_skill(by(28)) > shipped.min_skill(robe));
        assert!(shipped.min_skill(by(26)) > shipped.min_skill(robe));
    }

    #[test]
    fn a_smith_too_green_for_the_item_mends_nothing_and_spends_nothing() {
        let rules = smith_rules();
        let zone = anvil_zone();
        let tables = tables();
        let mut b = smith(&zone, 10);
        b.inv.wear(&zone.0.item, DEATH_WEAR);
        let lost = b.inv.get(MAIN_HAND).unwrap().lost;
        // The shortsword asks Blacksmithing 3.
        assert_eq!(
            anvil_repair(&rules, Some(&tables), &zone, &mut b, 2, None).unwrap_err(),
            AnvilRefusal::SkillTooLow {
                required: 3,
                current: 2
            }
        );
        assert_eq!(
            anvil_repair(&rules, Some(&tables), &zone, &mut b, 2, Some(MAIN_HAND)).unwrap_err(),
            AnvilRefusal::SkillTooLow {
                required: 3,
                current: 2
            }
        );
        assert_eq!(
            (b.inv.get(MAIN_HAND).unwrap().lost, bars_in(&b)),
            (lost, 10)
        );
        // At the level it goes through.
        assert!(anvil_repair(&rules, Some(&tables), &zone, &mut b, 3, None).is_ok());
        assert_eq!(b.inv.get(MAIN_HAND).unwrap().lost, 0);
    }

    #[test]
    fn an_anvil_repair_spends_the_bars_not_the_purse_and_trains_the_smith() {
        let rules = smith_rules();
        let zone = anvil_zone();
        let tables = tables();
        let mut b = smith(&zone, 10);
        b.inv.wear(&zone.0.item, DEATH_WEAR);
        b.inv.wear(&zone.0.item, DEATH_WEAR);
        let done = anvil_repair(&rules, Some(&tables), &zone, &mut b, 3, None).unwrap();
        // 12 copper at 5 a bar: 3 bars, 8 XP each.
        assert_eq!((done.bars, done.xp), (3, 24.0));
        assert_eq!(done.xp, rules.xp(done.bars));
        assert_eq!(done.mended.len(), 1);
        assert_eq!(done.mended[0].lost, 0);
        assert!(done.skipped.is_empty());
        assert_eq!(bars_in(&b), 7);
        assert_eq!(b.inv.get(MAIN_HAND).unwrap().lost, 0);
        // The purse is untouched.
        assert_eq!(b.money, 100);
        // Mended: nothing left to repair.
        assert_eq!(
            anvil_repair(&rules, Some(&tables), &zone, &mut b, 3, None).unwrap_err(),
            AnvilRefusal::NothingToRepair
        );
    }

    #[test]
    fn short_of_bars_nothing_is_mended() {
        let rules = smith_rules();
        let zone = anvil_zone();
        let tables = tables();
        let mut b = smith(&zone, 2);
        b.inv.wear(&zone.0.item, DEATH_WEAR);
        b.inv.wear(&zone.0.item, DEATH_WEAR);
        assert_eq!(
            anvil_repair(&rules, Some(&tables), &zone, &mut b, 3, None).unwrap_err(),
            AnvilRefusal::MissingBars { have: 2, need: 3 }
        );
        assert_eq!((b.inv.get(MAIN_HAND).unwrap().lost, bars_in(&b)), (4, 2));
        // The bot's check agrees: not with 2 bars, not at Blacksmithing 2, yes with 3 at 3.
        assert!(!anvil_ready(&rules, Some(&tables), &zone, &b.inv, 3));
        b.inv.add(&zone.0.item, 2840, 1).unwrap();
        assert!(!anvil_ready(&rules, Some(&tables), &zone, &b.inv, 2));
        assert!(anvil_ready(&rules, Some(&tables), &zone, &b.inv, 3));
        // No bars at all.
        let mut bare = smith(&zone, 0);
        bare.inv.wear(&zone.0.item, DEATH_WEAR);
        assert_eq!(
            anvil_repair(&rules, Some(&tables), &zone, &mut bare, 3, None).unwrap_err(),
            // One death is 2 points, 6 copper: 2 bars at 5 copper a bar.
            AnvilRefusal::MissingBars { have: 0, need: 2 }
        );
    }

    #[test]
    fn repairing_all_skips_what_the_smith_cannot_and_one_slot_mends_only_that_item() {
        let rules = smith_rules();
        let zone = anvil_zone();
        let tables = tables();
        let mut b = smith(&zone, 10);
        b.inv.place(0, 28, 1).unwrap();
        b.inv.place(4, 27, 1).unwrap();
        b.inv.wear(&zone.0.item, DEATH_WEAR);
        // Blacksmithing 5: the sword (3) and the robe (5) yes, the plate helm (8) no.
        let one = anvil_repair(&rules, Some(&tables), &zone, &mut b, 5, Some(4)).unwrap();
        assert_eq!(one.mended.len(), 1);
        assert_eq!(b.inv.get(4).unwrap().lost, 0);
        assert!(b.inv.get(MAIN_HAND).unwrap().lost > 0);
        let all = anvil_repair(&rules, Some(&tables), &zone, &mut b, 5, None).unwrap();
        assert_eq!(all.mended.len(), 1);
        assert_eq!(all.skipped.len(), 1);
        assert_eq!(all.skipped[0].entry, 28);
        assert_eq!(b.inv.get(MAIN_HAND).unwrap().lost, 0);
        assert!(b.inv.get(0).unwrap().lost > 0);
    }

    #[test]
    fn repairing_all_prices_the_summed_copper_not_a_bar_apiece() {
        let rules = smith_rules();
        let zone = anvil_zone();
        let tables = tables();
        let mut b = smith(&zone, 10);
        b.inv.place(4, 27, 1).unwrap();
        b.inv.wear(&zone.0.item, DEATH_WEAR);
        let doable: Vec<Quote> = quotes(&rules, Some(&tables), &zone, &b.inv)
            .into_iter()
            .filter(|q| q.need_skill <= 5)
            .collect();
        assert_eq!(doable.len(), 2);
        let copper: u32 = doable.iter().map(|q| q.copper).sum();
        let apiece: u32 = doable.iter().map(|q| q.bars).sum();
        assert_eq!(batch_bars(&rules, &doable), rules.bars_for(copper));
        assert!(batch_bars(&rules, &doable) <= apiece);
        let all = anvil_repair(&rules, Some(&tables), &zone, &mut b, 5, None).unwrap();
        assert_eq!(all.bars, rules.bars_for(copper));
    }

    #[test]
    fn the_shipped_repair_rules_are_clean_and_leave_the_armorer_unchanged() {
        let r: RepairRules = toml::from_str(REPAIR_DATA).expect("repair.toml parses");
        assert_eq!(r.problems(), Vec::<String>::new());
        assert_eq!(&r, rules());
        assert_eq!(r.bar, "copper_bar");
        // Repair pays less than smithing does per bar (16 or more).
        assert!(r.xp_per_bar > 0.0 && r.xp_per_bar < 16.0);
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
