//! Item sets, Hearthmoor's own (`content/sets.toml`, built into the binary): gear worth more worn
//! together. A set is a list of `item_template` entries, and its bonuses depend on the hero's kit,
//! so the same pair of pieces helps a Warrior and a Rogue in their own way. A bonus is on while
//! enough pieces are worn and whole (a broken piece gives nothing, as it does for armor), and it
//! follows the kit when the hero swaps.
//!
//! A bonus may only make a pressed ability or the kit's resource better ([`BonusEffect`] has no
//! way to fire anything): [`Active::cost`] is what an ability costs, [`Active::damage_mult`] how
//! much harder it hits.
//!
//! The client's own set block reads `ItemSet.dbc` and a spell per bonus, neither of which a
//! Hearthmoor-only set has, so the item tooltip carries the set as text instead: [`describe`]
//! appends it to the item's description in the query answer, and [`sync_bonuses`] answers the
//! query again whenever the worn pieces or the kit change, so a tooltip is always current.

use std::sync::LazyLock;

use benilla_app::host::OfflineLink;
use benilla_protocol::{ItemInfo, SessionEvent};
use bevy::prelude::*;
use serde::Deserialize;

use super::abilities::{self, AbilityDef};
use super::combat::HeroState;
use super::data::{ItemDef, Zone};
use super::effects::{Effect, Effects};
use super::inventory::{self, Inventory};
use super::realm::Belongings;
use super::ui::Chronicle;

const DATA: &str = include_str!("content/sets.toml");

/// Chronicle colour of a set bonus coming on (the uncommon green).
const COLOR_ON: u32 = 0x6BE04F;
/// Chronicle colour of a set bonus going off.
const COLOR_OFF: u32 = 0x9A8F80;

/// One thing a set bonus does. Every kind is a better pressed ability or a cheaper one: nothing
/// here can fire by itself.
#[derive(Deserialize, Debug, Clone, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(super) enum BonusEffect {
    /// The ability costs `amount` less of its kit's resource.
    CostCut { ability: String, amount: f32 },
    /// The ability hits a target that has `effect` `mult` times as hard.
    DamageVs {
        ability: String,
        effect: Effect,
        mult: f32,
    },
}

impl BonusEffect {
    fn ability(&self) -> &str {
        match self {
            BonusEffect::CostCut { ability, .. } | BonusEffect::DamageVs { ability, .. } => ability,
        }
    }
}

/// What a set gives the kit `kit` while `pieces` of it are worn.
#[derive(Deserialize, Debug, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub(super) struct BonusDef {
    pub(super) kit: String,
    pub(super) pieces: usize,
    pub(super) effects: Vec<BonusEffect>,
}

/// A whole number without its `.0`.
fn num(v: f32) -> String {
    if v.fract() == 0.0 {
        format!("{}", v as i64)
    } else {
        format!("{v}")
    }
}

impl BonusDef {
    /// The bonus in words, made from its effects: "Heroic Strike costs 3 less rage and deals 10%
    /// more damage to a Dazed target".
    pub(super) fn text(&self) -> String {
        let book = abilities::book();
        let mut groups: Vec<(&str, Vec<String>)> = Vec::new();
        for e in &self.effects {
            let clause = match e {
                BonusEffect::CostCut { ability, amount } => {
                    let resource = book
                        .ability(ability)
                        .and_then(|a| book.kit(&a.kit))
                        .map_or("resource", |k| k.resource.name());
                    format!("costs {} less {resource}", num(*amount))
                }
                BonusEffect::DamageVs { effect, mult, .. } => format!(
                    "deals {}% more damage to a {} target",
                    num(((mult - 1.0) * 100.0).round()),
                    effect.name()
                ),
            };
            match groups.iter_mut().find(|(a, _)| *a == e.ability()) {
                Some((_, clauses)) => clauses.push(clause),
                None => groups.push((e.ability(), vec![clause])),
            }
        }
        groups
            .into_iter()
            .map(|(ability, clauses)| {
                let name = book.ability(ability).map_or(ability, |a| a.name.as_str());
                format!("{name} {}", clauses.join(" and "))
            })
            .collect::<Vec<_>>()
            .join("; ")
    }
}

/// A set: its pieces and what wearing them gives each kit.
#[derive(Deserialize, Debug, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub(super) struct SetDef {
    pub(super) key: String,
    pub(super) name: String,
    /// `item_template` entries.
    pub(super) pieces: Vec<u32>,
    #[serde(default)]
    pub(super) bonus: Vec<BonusDef>,
}

#[derive(Deserialize, Debug, Default)]
#[serde(deny_unknown_fields)]
pub(super) struct SetBook {
    #[serde(default)]
    set: Vec<SetDef>,
}

/// How an item of a set stands on the hero.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Piece {
    /// Not worn (in the pack, or not owned).
    Off,
    Worn,
    /// Worn but at 0 durability: it counts for nothing.
    Broken,
}

impl SetBook {
    pub(super) fn parse(text: &str) -> Result<Self, String> {
        toml::from_str(text).map_err(|e| e.to_string())
    }

    /// The set `entry` is a piece of.
    pub(super) fn of_item(&self, entry: u32) -> Option<&SetDef> {
        self.set.iter().find(|s| s.pieces.contains(&entry))
    }

    /// Every item that belongs to a set.
    fn pieces(&self) -> impl Iterator<Item = u32> + '_ {
        self.set.iter().flat_map(|s| s.pieces.iter().copied())
    }

    /// The bonuses on for the kit `kit` with these entries worn and whole.
    pub(super) fn active<'a>(&'a self, worn: &[u32], kit: &str) -> Active<'a> {
        let mut on = Vec::new();
        for set in &self.set {
            let n = set.pieces.iter().filter(|p| worn.contains(p)).count();
            on.extend(
                set.bonus
                    .iter()
                    .filter(|b| b.kit == kit && n >= b.pieces)
                    .map(|b| (set, b)),
            );
        }
        Active { on }
    }

    /// What is wrong with the data that parsing alone does not catch; with a `zone`, also the
    /// pieces it has no item for.
    pub(super) fn problems(&self, zone: Option<&Zone>) -> Vec<String> {
        let abilities = abilities::book();
        let mut out = Vec::new();
        for (i, set) in self.set.iter().enumerate() {
            let at = format!("set `{}`", set.key);
            if self.set[..i].iter().any(|o| o.key == set.key) {
                out.push(format!("{at}: key used twice"));
            }
            if set.name.trim().is_empty() {
                out.push(format!("{at}: no name"));
            }
            if set.pieces.len() < 2 {
                out.push(format!("{at}: a set is two pieces or more"));
            }
            for (j, p) in set.pieces.iter().enumerate() {
                if set.pieces[..j].contains(p) {
                    out.push(format!("{at}: piece {p} listed twice"));
                }
                if self.set[..i].iter().any(|o| o.pieces.contains(p)) {
                    out.push(format!("{at}: piece {p} is in another set"));
                }
                if let Some(zone) = zone {
                    match zone.item(*p) {
                        None => out.push(format!("{at}: piece {p} is in no zone file")),
                        Some(d) if d.inventory_type == 0 => {
                            out.push(format!("{at}: piece {p} ({}) cannot be worn", d.name));
                        }
                        Some(_) => {}
                    }
                }
            }
            for (j, b) in set.bonus.iter().enumerate() {
                let at = format!("{at}, bonus {}", j + 1);
                if abilities.kit(&b.kit).is_none() {
                    out.push(format!("{at}: no kit `{}`", b.kit));
                }
                if !(1..=set.pieces.len()).contains(&b.pieces) {
                    out.push(format!(
                        "{at}: {} pieces of a set of {}",
                        b.pieces,
                        set.pieces.len()
                    ));
                }
                if set.bonus[..j]
                    .iter()
                    .any(|o| o.kit == b.kit && o.pieces == b.pieces)
                {
                    out.push(format!(
                        "{at}: a second bonus for {} at {} pieces",
                        b.kit, b.pieces
                    ));
                }
                if b.effects.is_empty() {
                    out.push(format!("{at}: it does nothing"));
                }
                for e in &b.effects {
                    let Some(def) = abilities.ability(e.ability()) else {
                        out.push(format!("{at}: no ability `{}`", e.ability()));
                        continue;
                    };
                    if def.kit != b.kit {
                        out.push(format!("{at}: {} is not a {} ability", def.key, b.kit));
                    }
                    match e {
                        BonusEffect::CostCut { amount, .. } => {
                            if !(*amount > 0.0 && *amount < def.cost) {
                                out.push(format!(
                                    "{at}: {} cannot be cut by {amount} (it costs {})",
                                    def.key, def.cost
                                ));
                            }
                        }
                        BonusEffect::DamageVs { mult, .. } => {
                            if !(*mult > 1.0 && *mult <= 3.0) {
                                out.push(format!("{at}: damage x{mult} is not in (1, 3]"));
                            }
                        }
                    }
                }
            }
        }
        out
    }
}

/// The bonuses that are on now.
#[derive(Debug, Default, Clone, PartialEq)]
pub(super) struct Active<'a> {
    on: Vec<(&'a SetDef, &'a BonusDef)>,
}

impl Active<'_> {
    pub(super) fn is_empty(&self) -> bool {
        self.on.is_empty()
    }

    fn effects(&self) -> impl Iterator<Item = &BonusEffect> {
        self.on.iter().flat_map(|(_, b)| b.effects.iter())
    }

    /// What `def` costs its kit's resource with the bonuses on; an ability that is free stays so.
    pub(super) fn cost(&self, def: &AbilityDef) -> f32 {
        let cut: f32 = self
            .effects()
            .filter_map(|e| match e {
                BonusEffect::CostCut { ability, amount } if *ability == def.key => Some(*amount),
                _ => None,
            })
            .sum();
        (def.cost - cut).max(0.0)
    }

    /// How many times harder `def` hits `target` with the bonuses on, on top of its own bonus.
    pub(super) fn damage_mult(&self, def: &AbilityDef, target: &Effects) -> f32 {
        self.effects()
            .filter_map(|e| match e {
                BonusEffect::DamageVs {
                    ability,
                    effect,
                    mult,
                } if *ability == def.key && target.has(*effect) => Some(*mult),
                _ => None,
            })
            .product()
    }
}

/// The sets, parsed once.
pub(super) fn book() -> &'static SetBook {
    static BOOK: LazyLock<SetBook> = LazyLock::new(|| match SetBook::parse(DATA) {
        Ok(book) => {
            for problem in book.problems(None) {
                error!("hearthmoor: item sets: {problem}");
            }
            book
        }
        Err(e) => {
            error!("hearthmoor: item sets unreadable: {e}");
            SetBook::default()
        }
    });
    &BOOK
}

/// What is wrong with the sets against the loaded zone, for the startup log.
pub(super) fn problems(zone: &Zone) -> Vec<String> {
    book().problems(Some(zone))
}

/// The entries worn and whole: a broken piece gives nothing.
pub(super) fn worn_whole(inv: &Inventory, zone: &Zone) -> Vec<u32> {
    inv.equipped()
        .filter(|(_, s)| zone.item(s.entry).is_some_and(|d| !inventory::broken(s, d)))
        .map(|(_, s)| s.entry)
        .collect()
}

fn piece_state(inv: &Inventory, zone: &Zone, entry: u32) -> Piece {
    match inv.equipped().find(|(_, s)| s.entry == entry) {
        Some((_, s)) if zone.item(entry).is_some_and(|d| inventory::broken(&s, d)) => Piece::Broken,
        Some(_) => Piece::Worn,
        None => Piece::Off,
    }
}

/// The set block of an item's tooltip: the set's name and how many pieces are worn, each piece
/// (worn and broken ones marked), and the bonus the kit `kit` gets, lit when it is on. The stock
/// tooltip's own colours for a set: yellow name, pale yellow worn pieces, grey the rest, green a
/// bonus that is on. `None` for an item that is in no set.
pub(super) fn describe(
    book: &SetBook,
    entry: u32,
    inv: &Inventory,
    zone: &Zone,
    kit: &str,
) -> Option<String> {
    let set = book.of_item(entry)?;
    let states: Vec<Piece> = set
        .pieces
        .iter()
        .map(|&p| piece_state(inv, zone, p))
        .collect();
    let worn = states.iter().filter(|s| **s == Piece::Worn).count();
    let mut lines = vec![format!(
        "|cffffd100{} ({worn}/{})|r",
        set.name,
        set.pieces.len()
    )];
    for (&p, state) in set.pieces.iter().zip(&states) {
        let name = zone.item(p).map_or("an unknown piece", |d| d.name.as_str());
        lines.push(match state {
            Piece::Worn => format!("|cffffff98  {name} (worn)|r"),
            Piece::Broken => format!("|cffff5050  {name} (broken)|r"),
            Piece::Off => format!("|cff808080  {name}|r"),
        });
    }
    for b in set.bonus.iter().filter(|b| b.kit == kit) {
        let colour = if worn >= b.pieces {
            "ff1eff00"
        } else {
            "ff808080"
        };
        lines.push(format!("|c{colour}({}) Set: {}|r", b.pieces, b.text()));
    }
    Some(lines.join("\n"))
}

/// Puts the set block on the description of a set piece's query answer.
pub(super) fn enrich_item_info(
    entry: u32,
    info: &mut ItemInfo,
    inv: &Inventory,
    zone: &Zone,
    kit: &str,
) {
    let Some(block) = describe(book(), entry, inv, zone, kit) else {
        return;
    };
    info.description = if info.description.is_empty() {
        block
    } else {
        format!("{}\n\n{block}", info.description)
    };
}

/// A piece's power for comparing it with what is worn in its slot.
fn power(d: &ItemDef) -> f32 {
    if d.class == 4 {
        d.armor as f32
    } else {
        d.dmg_min + d.dmg_max
    }
}

/// Whether the quest bot should wear the set piece `entry` now it is in the pack: when it beats
/// what is worn in its slot, or when wearing it completes the set (every other piece is worn or
/// carried). `None` for an item that is in no set, which the bot treats as it always has.
pub(super) fn bot_wants(book: &SetBook, entry: u32, inv: &Inventory, zone: &Zone) -> Option<bool> {
    let set = book.of_item(entry)?;
    let d = zone.item(entry)?;
    let completes = set
        .pieces
        .iter()
        .filter(|&&p| p != entry)
        .all(|&p| inv.items().any(|(_, s)| s.entry == p));
    let upgrade = inventory::slots_for(d.inventory_type).iter().any(|&slot| {
        inv.get(slot)
            .and_then(|w| zone.item(w.entry))
            .is_none_or(|w| power(w) < power(d))
    });
    Some(completes || upgrade)
}

/// The item query answer for `entry` as the hero stands now: the zone's template, the on-use
/// spell of a consumable, and the set block of a set piece.
pub(super) fn item_info(entry: u32, zone: &Zone, inv: &Inventory, kit: &str) -> Option<ItemInfo> {
    zone.item(entry).map(|d| {
        let mut info = d.info();
        super::consume::enrich_item_info(entry, &mut info);
        enrich_item_info(entry, &mut info, inv, zone, kit);
        info
    })
}

/// What [`sync_bonuses`] last saw: the kit and how each set piece stands.
#[derive(Debug, PartialEq)]
pub(super) struct Seen {
    kit: &'static str,
    marks: Vec<Piece>,
}

/// Keeps the hero's set bonuses in step with what is worn and the kit: recomputes them when
/// either changes, tells the chronicle when one comes on or goes off, and answers the item query
/// again for the set's pieces so their tooltips show the new state.
pub(super) fn sync_bonuses(
    link: Option<Res<OfflineLink>>,
    zone: Res<Zone>,
    b: Res<Belongings>,
    mut state: ResMut<HeroState>,
    mut chronicle: ResMut<Chronicle>,
    mut seen: Local<Option<Seen>>,
) {
    let book = book();
    let kit: &'static str = state.kit.id.as_str();
    let marks: Vec<Piece> = book
        .pieces()
        .map(|p| piece_state(&b.inv, &zone, p))
        .collect();
    let now = Seen { kit, marks };
    if seen.as_ref() == Some(&now) {
        return;
    }
    let first = seen.is_none();
    let active = book.active(&worn_whole(&b.inv, &zone), kit);
    let before = std::mem::replace(&mut state.set_bonus, active);
    *seen = Some(now);
    if first {
        return;
    }
    for (set, bonus) in &state.set_bonus.on {
        if !before.on.contains(&(*set, *bonus)) {
            let text = format!(
                "Set bonus active: {} ({} pieces): {}.",
                set.name,
                bonus.pieces,
                bonus.text()
            );
            info!("hearthmoor: {text}");
            chronicle.say(text, COLOR_ON);
        }
    }
    // A bonus of this kit that went off: a piece was taken off or broke. A kit swap alone is no loss.
    for (set, bonus) in &before.on {
        if bonus.kit == kit && !state.set_bonus.on.contains(&(*set, *bonus)) {
            let text = format!("Set bonus lost: {} ({} pieces).", set.name, bonus.pieces);
            info!("hearthmoor: {text}");
            chronicle.say(text, COLOR_OFF);
        }
    }
    if let Some(link) = link {
        for entry in book.pieces() {
            let _ = link.events.send(SessionEvent::ItemTemplate {
                entry,
                info: item_info(entry, &zone, &b.inv, kit).map(Box::new),
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::combat::Ability;

    const VEST: u32 = 2961;
    const BREECHES: u32 = 2962;

    fn zone() -> Zone {
        let item = |entry: u32, name: &str, inv_type: u32, armor: u32| {
            format!(
                "[[item]]\nentry = {entry}\nname = \"{name}\"\nclass = 4\nsubclass = 2\n\
                 display = 1\nquality = 2\ninventory_type = {inv_type}\narmor = {armor}\n\
                 max_durability = 40\n\n"
            )
        };
        let text = format!(
            "name = \"T\"\nmap = 0\nstart = [0.0, 0.0, 0.0]\n\n{}{}{}",
            item(VEST, "Burnt Leather Vest", 5, 58),
            item(BREECHES, "Burnt Leather Breeches", 7, 48),
            item(3, "Plain Chain Vest", 5, 100),
        );
        Zone(toml::from_str(&text).expect("test zone parses"))
    }

    /// An inventory with `worn` entries in their slots (vest 4 chest... by `InventoryType`) and
    /// `lost` durability on the entries listed.
    fn dressed(worn: &[u32], pack: &[u32], broken: &[u32]) -> Inventory {
        let mut inv = Inventory::default();
        for &e in worn {
            let slot = match e {
                VEST | 3 => 4,
                _ => 6,
            };
            inv.place(slot, e, 1);
        }
        for (i, &e) in pack.iter().enumerate() {
            inv.place(inventory::PACK_FIRST + i as u8, e, 1);
        }
        for &e in broken {
            let slot = inv.equipped().find(|(_, s)| s.entry == e).unwrap().0;
            inv.set_lost(slot, 40);
        }
        inv
    }

    fn def(key: &str) -> &'static AbilityDef {
        abilities::book().ability(key).expect(key)
    }

    #[test]
    fn the_shipped_sets_are_sound() {
        let b = SetBook::parse(DATA).expect("sets.toml parses");
        assert_eq!(b.problems(Some(&zone())), Vec::<String>::new());
        let set = b.of_item(VEST).expect("the vest is in a set");
        assert_eq!(set.name, "Padfoot's Burnt Leathers");
        assert_eq!(set.pieces, [VEST, BREECHES]);
        assert!(b.of_item(3).is_none());
        // The bonuses are in words.
        let kits: Vec<_> = set
            .bonus
            .iter()
            .map(|b| (b.kit.as_str(), b.text()))
            .collect();
        assert_eq!(
            kits,
            [
                (
                    "warrior",
                    "Heroic Strike costs 3 less rage and deals 10% more damage to a Dazed target"
                        .to_string()
                ),
                ("rogue", "Sinister Strike costs 5 less energy".to_string()),
            ]
        );
    }

    #[test]
    fn nonsense_in_the_data_is_reported() {
        let bad = |extra: &str| {
            let b = SetBook::parse(&format!(
                "[[set]]\nkey = \"s\"\nname = \"S\"\npieces = [{VEST}, {BREECHES}]\n{extra}"
            ))
            .expect("parses");
            b.problems(Some(&zone())).join("\n")
        };
        let bonus = |kit: &str, pieces: u32, effects: &str| {
            format!("[[set.bonus]]\nkit = \"{kit}\"\npieces = {pieces}\neffects = [{effects}]\n")
        };
        let cut = |ability: &str, amount: f32| {
            format!("{{ kind = \"cost_cut\", ability = \"{ability}\", amount = {amount} }}")
        };
        assert_eq!(bad(&bonus("warrior", 2, &cut("heroic_strike", 3.0))), "");
        assert!(bad(&bonus("monk", 2, &cut("heroic_strike", 3.0))).contains("no kit `monk`"));
        assert!(bad(&bonus("warrior", 3, &cut("heroic_strike", 3.0)))
            .contains("3 pieces of a set of 2"));
        assert!(bad(&bonus("warrior", 2, &cut("thunder_blast", 3.0))).contains("no ability"));
        assert!(bad(&bonus("warrior", 2, &cut("sinister_strike", 3.0)))
            .contains("not a warrior ability"));
        assert!(bad(&bonus("warrior", 2, &cut("heroic_strike", 28.0))).contains("cannot be cut"));
        assert!(bad(&bonus("warrior", 2, &cut("heroic_strike", 0.0))).contains("cannot be cut"));
        assert!(bad(&bonus("warrior", 2, "")).contains("does nothing"));
        assert!(bad(&format!(
            "{}{}",
            bonus("warrior", 2, &cut("heroic_strike", 1.0)),
            bonus("warrior", 2, &cut("heroic_strike", 2.0))
        ))
        .contains("second bonus"));
        let weak =
            "{ kind = \"damage_vs\", ability = \"heroic_strike\", effect = \"dazed\", mult = 0.9 }";
        assert!(bad(&bonus("warrior", 2, weak)).contains("not in (1, 3]"));
        // A piece the zone lacks, or that cannot be worn.
        let text = "[[set]]\nkey = \"s\"\nname = \"S\"\npieces = [2961, 77]\n";
        assert!(SetBook::parse(text)
            .unwrap()
            .problems(Some(&zone()))
            .join("")
            .contains("piece 77 is in no zone file"));
        // A piece in two sets, a unknown key, an unknown effect kind.
        let twice = format!("{text}[[set]]\nkey = \"t\"\nname = \"T\"\npieces = [2961, 3]\n");
        assert!(SetBook::parse(&twice)
            .unwrap()
            .problems(None)
            .join("")
            .contains("is in another set"));
        assert!(SetBook::parse("[[set]]\nkey = \"s\"\nnme = \"S\"\npieces = []\n").is_err());
        let auto = bonus(
            "warrior",
            2,
            "{ kind = \"auto_cast\", ability = \"heroic_strike\" }",
        );
        assert!(SetBook::parse(&format!(
            "[[set]]\nkey = \"s\"\nname = \"S\"\npieces = [1, 2]\n{auto}"
        ))
        .is_err());
    }

    #[test]
    fn two_worn_pieces_cut_heroic_strike_for_a_warrior_and_hit_a_dazed_foe_harder() {
        let (b, zone) = (book(), zone());
        let hs = def("heroic_strike");
        let none = b.active(&worn_whole(&dressed(&[], &[], &[]), &zone), "warrior");
        assert!(none.is_empty());
        assert_eq!(none.cost(hs), 28.0);

        let inv = dressed(&[VEST, BREECHES], &[], &[]);
        let on = b.active(&worn_whole(&inv, &zone), "warrior");
        assert_eq!(on.cost(hs), 25.0, "3 less rage");
        let (mut plain, mut dazed) = (Effects::default(), Effects::default());
        dazed.apply(Effect::Dazed, 0.0);
        assert_eq!(
            on.damage_mult(hs, &plain),
            1.0,
            "no bonus on a foe not dazed"
        );
        assert!(
            (on.damage_mult(hs, &dazed) - 1.1).abs() < 1e-5,
            "+10% on a dazed foe"
        );
        plain.apply(Effect::Bleeding, 10.0);
        assert_eq!(on.damage_mult(hs, &plain), 1.0, "a bleed is no daze");
        // Only Heroic Strike: the warrior's other abilities are as they were.
        for key in ["thunder_clap", "rend", "revenge"] {
            let a = def(key);
            assert_eq!(on.cost(a), a.cost, "{key}");
            assert_eq!(on.damage_mult(a, &dazed), 1.0, "{key}");
        }
        // The cut stacks with the ability's own 1.5x on a dazed target, never replaces it.
        assert!((hs.damage_mult(&dazed) * on.damage_mult(hs, &dazed) - 1.65).abs() < 1e-5);
    }

    #[test]
    fn one_piece_gives_no_bonus() {
        let (b, zone) = (book(), zone());
        for only in [VEST, BREECHES] {
            let inv = dressed(&[only], &[VEST + BREECHES - only], &[]);
            let on = b.active(&worn_whole(&inv, &zone), "warrior");
            assert!(on.is_empty(), "{only} alone, the other in the pack");
        }
        // Another vest is no part of the set.
        let inv = dressed(&[3, BREECHES], &[], &[]);
        assert!(b.active(&worn_whole(&inv, &zone), "warrior").is_empty());
    }

    #[test]
    fn a_broken_piece_gives_nothing() {
        let (b, zone) = (book(), zone());
        let inv = dressed(&[VEST, BREECHES], &[], &[BREECHES]);
        assert_eq!(
            worn_whole(&inv, &zone),
            [VEST],
            "the broken one counts for nothing"
        );
        let on = b.active(&worn_whole(&inv, &zone), "warrior");
        assert!(on.is_empty());
        assert_eq!(on.cost(def("heroic_strike")), 28.0);
        // Mended, the bonus is back.
        let mended = dressed(&[VEST, BREECHES], &[], &[]);
        assert!(!b.active(&worn_whole(&mended, &zone), "warrior").is_empty());
    }

    #[test]
    fn the_bonus_follows_the_kit() {
        let (b, zone) = (book(), zone());
        let worn = worn_whole(&dressed(&[VEST, BREECHES], &[], &[]), &zone);
        let (hs, ss) = (def("heroic_strike"), def("sinister_strike"));
        let warrior = b.active(&worn, "warrior");
        assert_eq!((warrior.cost(hs), warrior.cost(ss)), (25.0, 40.0));
        let rogue = b.active(&worn, "rogue");
        assert_eq!(
            (rogue.cost(hs), rogue.cost(ss)),
            (28.0, 35.0),
            "5 less energy"
        );
        // The rogue's Sinister Strike gets no damage bonus: that is the warrior's.
        let mut dazed = Effects::default();
        dazed.apply(Effect::Dazed, 0.0);
        assert_eq!(rogue.damage_mult(ss, &dazed), 1.0);
        assert!(
            b.active(&worn, "druid").is_empty(),
            "a kit the set knows nothing of"
        );
    }

    #[test]
    fn a_cut_cost_is_what_the_hero_pays_and_what_makes_the_button_glow() {
        let (b, zone) = (book(), zone());
        let worn = worn_whole(&dressed(&[VEST, BREECHES], &[], &[]), &zone);
        let mut state = HeroState::default();
        state.abilities = abilities::book()
            .abilities_of("warrior")
            .into_iter()
            .map(|d| {
                let mut a = Ability::new(d);
                a.unlocked = true;
                a
            })
            .collect();
        let mut dazed = Effects::default();
        dazed.apply(Effect::Dazed, 0.0);
        state.resource = 25.0;
        assert!(!state.glows(0, Some(&dazed)), "25 rage is short of 28");
        state.set_bonus = b.active(&worn, "warrior");
        assert!(state.glows(0, Some(&dazed)), "25 rage pays for it now");
        state.resource = 24.9;
        assert!(!state.glows(0, Some(&dazed)));
        assert_eq!(state.cost_of(state.abilities[0].def), 25.0);
    }

    #[test]
    fn the_tooltip_block_marks_worn_and_broken_pieces_and_the_kits_bonus() {
        let (b, zone) = (book(), zone());
        let text = |inv: &Inventory, kit: &str| describe(b, VEST, inv, &zone, kit).unwrap();

        let bare = text(&dressed(&[], &[VEST, BREECHES], &[]), "warrior");
        assert!(bare.contains("Padfoot's Burnt Leathers (0/2)"), "{bare}");
        assert!(!bare.contains("(worn)"));
        assert!(
            bare.contains("|cff808080(2) Set: Heroic Strike costs 3 less rage"),
            "{bare}"
        );

        let one = text(&dressed(&[VEST], &[BREECHES], &[]), "warrior");
        assert!(one.contains("(1/2)"));
        assert!(one.contains("Burnt Leather Vest (worn)"));
        assert!(!one.contains("Burnt Leather Breeches (worn)"));

        let both = text(&dressed(&[VEST, BREECHES], &[], &[]), "warrior");
        assert!(both.contains("(2/2)"));
        assert!(both.contains("|cff1eff00(2) Set: Heroic Strike costs 3 less rage and deals 10% more damage to a Dazed target"), "{both}");
        assert!(!both.contains("Sinister"), "only the kit's own bonus");
        // The same piece for a rogue.
        let rogue = text(&dressed(&[VEST, BREECHES], &[], &[]), "rogue");
        assert!(rogue.contains("Sinister Strike costs 5 less energy") && !rogue.contains("Heroic"));
        // A broken piece is marked, and no longer counts.
        let broken = text(&dressed(&[VEST, BREECHES], &[], &[VEST]), "warrior");
        assert!(
            broken.contains("(1/2)") && broken.contains("Burnt Leather Vest (broken)"),
            "{broken}"
        );
        assert!(broken.contains("|cff808080(2) Set:"));
        // The block is the same whichever piece is looked at, and an outside item has none.
        assert_eq!(
            describe(
                b,
                BREECHES,
                &dressed(&[VEST, BREECHES], &[], &[]),
                &zone,
                "warrior"
            )
            .unwrap(),
            both
        );
        assert!(describe(b, 3, &dressed(&[], &[], &[]), &zone, "warrior").is_none());
    }

    #[test]
    fn the_query_answer_carries_the_set_after_the_requirement_line() {
        let zone = zone();
        let inv = dressed(&[VEST], &[BREECHES], &[]);
        let info = item_info(BREECHES, &zone, &inv, "warrior").unwrap();
        assert!(info.description.contains("Padfoot's Burnt Leathers (1/2)"));
        let plain = item_info(3, &zone, &inv, "warrior").unwrap();
        assert!(!plain.description.contains("Set:"));
        assert!(item_info(999, &zone, &inv, "warrior").is_none());
    }

    #[test]
    fn the_bot_wears_a_set_piece_that_is_an_upgrade_or_completes_the_set() {
        let (b, zone) = (book(), zone());
        // Wearing a plain chain vest (100 armor) the leather vest (58) is no upgrade, and its
        // partner is nowhere: left in the pack.
        let inv = dressed(&[3], &[VEST], &[]);
        assert_eq!(bot_wants(b, VEST, &inv, &zone), Some(false));
        // Breeches arrive: now the vest completes the set, and so do the breeches (bare legs).
        let inv = dressed(&[3], &[VEST, BREECHES], &[]);
        assert_eq!(bot_wants(b, VEST, &inv, &zone), Some(true));
        assert_eq!(bot_wants(b, BREECHES, &inv, &zone), Some(true));
        // The breeches over bare legs are an upgrade by themselves.
        let inv = dressed(&[], &[BREECHES], &[]);
        assert_eq!(bot_wants(b, BREECHES, &inv, &zone), Some(true));
        // Not a set piece: the bot's own rule.
        assert_eq!(bot_wants(b, 3, &inv, &zone), None);
    }

    /// The exported zone file holds the set's pieces as wearable uncommon armor, and the elite's
    /// drops name them. A clone without the exported data skips this.
    #[test]
    fn the_exported_zone_holds_the_set() {
        let Ok(file) = crate::data::ZoneFile::load() else {
            return;
        };
        let zone = Zone(file);
        assert_eq!(problems(&zone), Vec::<String>::new());
        let set = book().of_item(VEST).expect("the vest is in a set");
        for &p in &set.pieces {
            let d = zone.item(p).expect("checked above");
            assert_eq!((d.class, d.quality), (4, 2), "{} is uncommon armor", d.name);
        }
        let ov = crate::creatures::elite_drop_items(103).expect("Garrick is an elite");
        for p in &set.pieces {
            assert!(ov.contains(p), "Garrick drops {p}");
        }
    }
}
