//! Consumable items: potions and elixirs used from the stock bags.
//!
//! Rules are data-driven in `content/consumables.toml` (semantic item keys, effect numbers, and
//! cooldown / exclusivity groups); WoW 1.12.1 item and spell ids live only in its `[client]`
//! tables. Right-clicking a usable item in the bags (with no vendor window open) sends
//! `ClientCommand::UseItem`, which [`super::realm::serve`] queues in [`ConsumeRequests`] and
//! [`serve_consumables`] applies. Only player (or autofight bot) uses fire consumables; nothing
//! drinks automatically.

use std::collections::{BTreeMap, HashMap};
use std::sync::OnceLock;

use benilla_app::host::{ClientCommand, OfflineLink};
use benilla_protocol::messages::{ItemSpellEntry, ItemUseSpell};
use benilla_protocol::{ItemInfo, SessionEvent};
use bevy::prelude::*;
use serde::Deserialize;

use super::combat::HeroState;
use super::data::Zone;
use super::effects::{Effect, Effects};
use super::hero::Hero;
use super::inventory::{Change, Inventory, BAG_PLAYER, PACK_FIRST, SLOTS};
use super::realm::{self, Belongings};
use super::rng::Rng;
use super::ui::Chronicle;
use super::units::{self, Fx};
use super::vendor::Shop;

const CONSUMABLES_TOML: &str = include_str!("content/consumables.toml");

/// Floating-text color for healing numbers (0xAARRGGBB).
const COLOR_HEAL: u32 = 0xFF4C_E65A;
/// `SPELL_FAILED_NOT_READY` (1.12.1 `SpellCastResult`).
const SPELL_FAILED_NOT_READY: u8 = 0x52;
/// `SPELL_FAILED_DEAD` (1.12.1 `SpellCastResult`).
const SPELL_FAILED_DEAD: u8 = 0x13;

const EPS: f32 = 1e-4;

/// WoW 1.12.1 adapter tables: semantic consumable keys to client item and spell ids.
#[derive(Deserialize, Default, Clone, Debug)]
#[serde(deny_unknown_fields)]
struct ClientAdapter {
    #[serde(default)]
    items: BTreeMap<String, u32>,
    #[serde(default)]
    use_spells: BTreeMap<String, u32>,
}

/// What using a consumable does.
#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(super) enum ConsumableEffect {
    /// Restores a uniform roll in `[min, max]` health immediately, clamped at `max_hp`.
    Heal { min: f32, max: f32 },
    /// Applies a timed hero buff in the consumable's exclusivity group.
    Buff {
        buff: Effect,
        duration_secs: f32,
        amount: f32,
    },
}

/// One consumable definition from `content/consumables.toml`.
#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub(super) struct ConsumableDef {
    pub(super) key: String,
    pub(super) name: String,
    /// Shared cooldown group (for potions) or exclusivity group (for elixirs).
    pub(super) group: String,
    #[serde(default)]
    pub(super) cooldown_secs: f32,
    pub(super) effect: ConsumableEffect,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawConsumables {
    #[serde(default)]
    client: ClientAdapter,
    #[serde(default)]
    consumable: Vec<ConsumableDef>,
}

/// The loaded consumable catalog.
pub(super) struct ConsumableBook {
    client: ClientAdapter,
    consumables: Vec<ConsumableDef>,
    by_client_item: HashMap<u32, usize>,
}

impl ConsumableBook {
    pub(super) fn parse(text: &str) -> Result<Self, String> {
        let raw: RawConsumables = toml::from_str(text).map_err(|e| e.to_string())?;
        let mut by_key = HashMap::new();
        for (i, c) in raw.consumable.iter().enumerate() {
            by_key.insert(c.key.as_str(), i);
        }
        let mut by_client_item = HashMap::new();
        for (key, &entry) in &raw.client.items {
            if let Some(&idx) = by_key.get(key.as_str()) {
                by_client_item.insert(entry, idx);
            }
        }
        Ok(Self {
            client: raw.client,
            consumables: raw.consumable,
            by_client_item,
        })
    }

    pub(super) fn by_client_item(&self, entry: u32) -> Option<&ConsumableDef> {
        self.by_client_item
            .get(&entry)
            .map(|&i| &self.consumables[i])
    }

    pub(super) fn client_item_id(&self, key: &str) -> Option<u32> {
        self.client.items.get(key).copied()
    }

    pub(super) fn client_use_spell(&self, key: &str) -> Option<u32> {
        self.client.use_spells.get(key).copied()
    }

    /// Data validation problems, empty when the catalog is consistent.
    #[cfg(test)]
    pub(super) fn problems(&self) -> Vec<String> {
        let mut out = Vec::new();
        let mut seen = std::collections::HashSet::new();
        for c in &self.consumables {
            if !seen.insert(&c.key) {
                out.push(format!("duplicate consumable key {}", c.key));
            }
            if c.group.trim().is_empty() {
                out.push(format!("consumable {} has an empty group", c.key));
            }
            if c.cooldown_secs < 0.0 {
                out.push(format!("consumable {} has negative cooldown", c.key));
            }
            if self.client_item_id(&c.key).is_none() {
                out.push(format!(
                    "consumable {} missing [client.items] mapping",
                    c.key
                ));
            }
            if self.client_use_spell(&c.key).is_none() {
                out.push(format!(
                    "consumable {} missing [client.use_spells] mapping",
                    c.key
                ));
            }
            match c.effect {
                ConsumableEffect::Heal { min, max } => {
                    if min <= 0.0 || max < min {
                        out.push(format!("consumable {} has invalid heal range", c.key));
                    }
                }
                ConsumableEffect::Buff {
                    duration_secs,
                    amount,
                    ..
                } => {
                    if duration_secs <= 0.0 || amount <= 0.0 {
                        out.push(format!("consumable {} has invalid buff parameters", c.key));
                    }
                }
            }
        }
        out
    }
}

pub(super) fn book() -> &'static ConsumableBook {
    static BOOK: OnceLock<ConsumableBook> = OnceLock::new();
    BOOK.get_or_init(|| {
        ConsumableBook::parse(CONSUMABLES_TOML).expect("embedded consumables.toml must parse")
    })
}

/// Populates the client's on-use spell block on `ItemInfo` for known consumables so right-clicking
/// the item in the stock backpack sends `ClientCommand::UseItem`. Cooldown fields stay zero on the
/// wire so Hearthmoor remains authoritative for group cooldowns and chronicle refusal messages.
pub(super) fn enrich_item_info(entry: u32, info: &mut ItemInfo) {
    let Some(def) = book().by_client_item(entry) else {
        return;
    };
    let Some(spell_id) = book().client_use_spell(&def.key) else {
        return;
    };
    info.use_spell = Some(ItemUseSpell {
        spell_id,
        cooldown_ms: 0,
        category: 0,
        category_cooldown_ms: 0,
    });
    info.spells = vec![ItemSpellEntry {
        index: 0,
        spell_id,
        trigger: 0,
        charges: -1,
        cooldown_ms: 0,
        category: 0,
        category_cooldown_ms: 0,
    }];
    info.spell_charges_0 = -1;
}

/// `ClientCommand::UseItem` requests queued by [`super::realm::serve`] for [`serve_consumables`].
#[derive(Resource, Default)]
pub(super) struct ConsumeRequests(pub(super) Vec<ClientCommand>);

/// Active shared cooldowns, keyed by consumable `group` (e.g. `"potion"`).
#[derive(Resource, Default, Debug)]
pub(super) struct ConsumeCooldowns {
    by_group: HashMap<String, f32>,
}

impl ConsumeCooldowns {
    pub(super) fn remaining(&self, group: &str) -> f32 {
        self.by_group.get(group).copied().unwrap_or(0.0)
    }

    pub(super) fn ready(&self, group: &str) -> bool {
        self.remaining(group) <= EPS
    }

    pub(super) fn start(&mut self, group: &str, secs: f32) {
        if secs > EPS {
            self.by_group.insert(group.to_string(), secs);
        }
    }

    pub(super) fn tick(&mut self, dt: f32) {
        for rem in self.by_group.values_mut() {
            *rem -= dt;
        }
        self.by_group.retain(|_, rem| *rem > EPS);
    }
}

/// First backpack slot holding a healing consumable whose cooldown group is ready.
pub(super) fn find_ready_heal_slot(inv: &Inventory, cooldowns: &ConsumeCooldowns) -> Option<u8> {
    let catalog = book();
    (PACK_FIRST..SLOTS as u8).find(|&slot| {
        let Some(st) = inv.get(slot) else {
            return false;
        };
        let Some(def) = catalog.by_client_item(st.entry) else {
            return false;
        };
        matches!(def.effect, ConsumableEffect::Heal { .. }) && cooldowns.ready(&def.group)
    })
}

/// Outcome of a successful consumable use.
#[derive(Debug, PartialEq)]
pub(super) enum UseOutcome {
    Healed {
        def_key: String,
        item_name: String,
        spell_id: u32,
        healed: f32,
        change: Change,
    },
    Buffed {
        def_key: String,
        item_name: String,
        spell_id: u32,
        buff: Effect,
        duration_secs: f32,
        amount: f32,
        change: Change,
    },
}

/// Why a consumable use was refused (nothing is consumed).
#[derive(Debug, PartialEq)]
pub(super) enum UseRefusal {
    NotUsable,
    VendorOpen,
    Dead {
        spell_id: u32,
    },
    OnCooldown {
        item_name: String,
        spell_id: u32,
        remaining: f32,
    },
}

/// Applies one consumable use from `(bag_index, slot)` against Hearthmoor's rules.
#[allow(clippy::too_many_arguments)]
pub(super) fn use_slot(
    catalog: &ConsumableBook,
    zone: &Zone,
    bag_index: u8,
    slot: u8,
    vendor_open: bool,
    b: &mut Belongings,
    hero: &mut HeroState,
    cooldowns: &mut ConsumeCooldowns,
    rng: &mut Rng,
) -> Result<UseOutcome, UseRefusal> {
    if vendor_open {
        return Err(UseRefusal::VendorOpen);
    }
    if bag_index != BAG_PLAYER || !(PACK_FIRST..SLOTS as u8).contains(&slot) {
        return Err(UseRefusal::NotUsable);
    }
    let st = b.inv.get(slot).ok_or(UseRefusal::NotUsable)?;
    let def = catalog
        .by_client_item(st.entry)
        .ok_or(UseRefusal::NotUsable)?;
    let item_name = zone
        .item(st.entry)
        .map_or_else(|| def.name.clone(), |d| d.name.clone());
    let spell_id = catalog.client_use_spell(&def.key).unwrap_or(0);
    if hero.dead() || hero.hp <= 0.0 {
        return Err(UseRefusal::Dead { spell_id });
    }
    let rem = cooldowns.remaining(&def.group);
    if rem > EPS {
        return Err(UseRefusal::OnCooldown {
            item_name,
            spell_id,
            remaining: rem,
        });
    }
    let (_, change) = b.inv.consume_one(slot).map_err(|_| UseRefusal::NotUsable)?;
    b.dirty = true;
    b.rev += 1;
    if def.cooldown_secs > EPS {
        cooldowns.start(&def.group, def.cooldown_secs);
    }
    match def.effect {
        ConsumableEffect::Heal { min, max } => {
            let rolled = if max > min {
                rng.range(min, max).round()
            } else {
                min.round()
            };
            let before = hero.hp;
            hero.hp = (hero.hp + rolled).min(hero.max_hp);
            let healed = (hero.hp - before).max(0.0);
            Ok(UseOutcome::Healed {
                def_key: def.key.clone(),
                item_name,
                spell_id,
                healed,
                change,
            })
        }
        ConsumableEffect::Buff {
            buff,
            duration_secs,
            amount,
        } => {
            hero.effects
                .apply_buff(buff, &def.group, duration_secs, amount);
            Ok(UseOutcome::Buffed {
                def_key: def.key.clone(),
                item_name,
                spell_id,
                buff,
                duration_secs,
                amount,
                change,
            })
        }
    }
}

fn buff_summary(buff: Effect, amount: f32) -> String {
    let pct = (amount * 100.0).round() as u32;
    match buff {
        Effect::Might => format!("+{pct}% damage"),
        Effect::Fortified => format!("-{pct}% damage taken"),
        _ => format!("{pct}%"),
    }
}

/// Ticks consumable group cooldowns and answers queued `ClientCommand::UseItem` requests.
#[allow(clippy::too_many_arguments)]
pub(super) fn serve_consumables(
    time: Res<Time>,
    link: Option<Res<OfflineLink>>,
    zone: Res<Zone>,
    shop: Res<Shop>,
    mut requests: ResMut<ConsumeRequests>,
    mut cooldowns: ResMut<ConsumeCooldowns>,
    mut b: ResMut<Belongings>,
    mut hero_state: ResMut<HeroState>,
    mut rng: ResMut<Rng>,
    mut fx: Fx,
    mut chronicle: ResMut<Chronicle>,
    hero: Query<Entity, With<Hero>>,
) {
    cooldowns.tick(time.delta_secs());
    let hero_e = hero.single().ok();
    for cmd in std::mem::take(&mut requests.0) {
        let ClientCommand::UseItem {
            bag_index, slot, ..
        } = cmd
        else {
            continue;
        };
        match use_slot(
            book(),
            &zone,
            bag_index,
            slot,
            shop.is_open(),
            &mut b,
            &mut hero_state,
            &mut cooldowns,
            &mut rng,
        ) {
            Ok(UseOutcome::Healed {
                def_key,
                item_name,
                spell_id,
                healed,
                change,
            }) => {
                if let Some(link) = &link {
                    for ev in realm::change_events(&change, &b, &zone) {
                        let _ = link.events.send(ev);
                    }
                }
                if spell_id != 0 {
                    realm::send_spell_complete(link.as_deref(), spell_id);
                }
                let shown = healed.round() as u32;
                if let Some(e) = hero_e {
                    fx.word(e, format!("+{shown}"), COLOR_HEAL);
                }
                chronicle.say(
                    format!("You drink {item_name} and recover {shown} health."),
                    0x6EE06A,
                );
                info!(
                    "hearthmoor: used {def_key} (+{shown} hp, now {:.0}/{:.0})",
                    hero_state.hp, hero_state.max_hp
                );
            }
            Ok(UseOutcome::Buffed {
                def_key,
                item_name,
                spell_id,
                buff,
                duration_secs,
                amount,
                change,
            }) => {
                if let Some(link) = &link {
                    for ev in realm::change_events(&change, &b, &zone) {
                        let _ = link.events.send(ev);
                    }
                }
                if spell_id != 0 {
                    realm::send_spell_complete(link.as_deref(), spell_id);
                }
                if let Some(e) = hero_e {
                    fx.word(e, buff.name().to_string(), units::COLOR_EFFECT);
                }
                chronicle.say(
                    format!(
                        "You drink {item_name}: {} ({} for {} s).",
                        buff.name(),
                        buff_summary(buff, amount),
                        duration_secs.round() as u32,
                    ),
                    0xA8C8F0,
                );
                info!(
                    "hearthmoor: used {def_key} ({} for {:.0} s)",
                    buff.name(),
                    duration_secs
                );
            }
            Err(UseRefusal::OnCooldown {
                item_name,
                spell_id,
                remaining,
            }) => {
                let secs = remaining.ceil().max(1.0) as u32;
                chronicle.say(
                    format!("{item_name} is not ready yet ({secs} s remaining)."),
                    0xE06A5A,
                );
                if spell_id != 0 {
                    if let Some(link) = &link {
                        let _ = link.events.send(SessionEvent::CastResult {
                            spell_id,
                            success: false,
                            reason: Some(SPELL_FAILED_NOT_READY),
                            arg: None,
                        });
                    }
                }
            }
            Err(UseRefusal::Dead { spell_id }) => {
                chronicle.say("You cannot use items while dead.", 0xE06A5A);
                if spell_id != 0 {
                    if let Some(link) = &link {
                        let _ = link.events.send(SessionEvent::CastResult {
                            spell_id,
                            success: false,
                            reason: Some(SPELL_FAILED_DEAD),
                            arg: None,
                        });
                    }
                }
            }
            Err(UseRefusal::VendorOpen | UseRefusal::NotUsable) => {}
        }
    }
}

/// Small HUD line under the health bar showing active consumable buffs and their remaining time.
#[derive(Component)]
pub(super) struct BuffBarText;

/// Attaches the buff-timer line directly inside the health bar panel, right beneath `HpText`.
pub(super) fn setup_hud(
    mut commands: Commands,
    assets: Res<AssetServer>,
    hp_text: Query<&ChildOf, With<super::ui::HpText>>,
) {
    let Ok(parent) = hp_text.single() else {
        return;
    };
    let font: Handle<Font> = assets.load("mpq://Fonts/FRIZQT__.TTF");
    commands.entity(parent.parent()).with_children(|hp| {
        hp.spawn((
            super::ui::text(&font, "", 11.0, super::ui::GOLD),
            Node {
                display: Display::None,
                ..default()
            },
            BuffBarText,
        ));
    });
}

fn format_duration(secs: f32) -> String {
    let total = secs.ceil().max(0.0) as u32;
    if total >= 60 {
        format!("{}:{:02}", total / 60, total % 60)
    } else {
        format!("{total}s")
    }
}

/// Formats active hero buffs as a compact HUD line (empty when none are active).
pub(super) fn format_buff_line(effects: &Effects) -> String {
    effects
        .buffs()
        .map(|(effect, left)| format!("{} {}", effect.name(), format_duration(left)))
        .collect::<Vec<_>>()
        .join("  ·  ")
}

/// Keeps the buff-timer line under the health bar in sync with active hero buffs.
pub(super) fn refresh_hud(
    state: Res<HeroState>,
    mut labels: Query<(&mut Node, &mut Text), With<BuffBarText>>,
) {
    let line = format_buff_line(&state.effects);
    let want_display = if line.is_empty() {
        Display::None
    } else {
        Display::Flex
    };
    for (mut node, mut text) in &mut labels {
        if node.display != want_display {
            node.display = want_display;
        }
        if text.0 != line {
            text.0.clone_from(&line);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::combat::{self, Target};
    use crate::creatures::{Creature, Mode};
    use crate::effects::Afflictions;
    use crate::hero::MoveOrder;
    use crate::quests::{AbilityLanded, Killed};
    use crate::skills::{CombatStyle, Skills};
    use benilla_app::host::{
        CastEvent, CombatTextSpawn, Guid, ObjectStore, PlaySeq, SpellGoTargets, SwingMessage,
    };
    use benilla_protocol::ObjectFields;

    fn test_zone() -> Zone {
        let text = r#"
name = "Test"
map = 0
start = [0, 0, 0]

[[item]]
entry = 118
name = "Minor Healing Potion"
class = 0
subclass = 0
display = 100
quality = 1
inventory_type = 0
stackable = 5

[[item]]
entry = 2454
name = "Elixir of Lion's Strength"
class = 0
subclass = 0
display = 101
quality = 1
inventory_type = 0
stackable = 5

[[item]]
entry = 5997
name = "Elixir of Minor Defense"
class = 0
subclass = 0
display = 102
quality = 1
inventory_type = 0
stackable = 5

[[item]]
entry = 25
name = "Worn Shortsword"
class = 2
subclass = 7
display = 103
quality = 1
inventory_type = 21
dmg_min = 1.0
dmg_max = 3.0
"#;
        Zone(toml::from_str(text).expect("test zone parses"))
    }

    fn belongings_with(zone: &Zone, items: &[(u32, u32)]) -> Belongings {
        let mut inv = Inventory::default();
        for &(entry, count) in items {
            inv.add(&zone.0.item, entry, count).unwrap();
        }
        Belongings::new(inv, "Tester".into(), 0)
    }

    #[test]
    fn consumables_toml_parses_cleanly_with_no_problems() {
        let b = book();
        assert!(b.problems().is_empty(), "problems: {:?}", b.problems());
        assert_eq!(b.client_item_id("minor_healing_potion"), Some(118));
        assert_eq!(b.client_item_id("elixir_of_lions_strength"), Some(2454));
        assert_eq!(b.client_item_id("elixir_of_minor_defense"), Some(5997));
        assert!(b.by_client_item(118).is_some());
        assert!(b.by_client_item(2454).is_some());
        assert!(b.by_client_item(5997).is_some());
    }

    #[test]
    fn enrich_item_info_sets_on_use_spell_for_consumables_only() {
        let zone = test_zone();
        let mut potion = zone.item(118).unwrap().info();
        assert!(potion.use_spell.is_none());
        enrich_item_info(118, &mut potion);
        let use_spell = potion.use_spell.expect("potion gains use_spell");
        assert_eq!(use_spell.spell_id, 439);
        assert_eq!(use_spell.cooldown_ms, 0);
        assert_eq!(use_spell.category_cooldown_ms, 0);
        assert_eq!(potion.use_spell_index(), Some(0));
        assert!(potion.is_consumable());

        let mut sword = zone.item(25).unwrap().info();
        enrich_item_info(25, &mut sword);
        assert!(sword.use_spell.is_none());
        assert!(sword.spells.is_empty());
    }

    #[test]
    fn use_consumes_one_from_stack_and_removes_last() {
        let zone = test_zone();
        let mut b = belongings_with(&zone, &[(2454, 2)]);
        let mut hero = HeroState::default();
        let mut cd = ConsumeCooldowns::default();
        let mut rng = Rng::seeded(1);

        let first = use_slot(
            book(),
            &zone,
            BAG_PLAYER,
            PACK_FIRST,
            false,
            &mut b,
            &mut hero,
            &mut cd,
            &mut rng,
        )
        .unwrap();
        assert!(matches!(
            first,
            UseOutcome::Buffed {
                buff: Effect::Might,
                ..
            }
        ));
        assert_eq!(b.inv.get(PACK_FIRST).map(|s| s.count), Some(1));

        let second = use_slot(
            book(),
            &zone,
            BAG_PLAYER,
            PACK_FIRST,
            false,
            &mut b,
            &mut hero,
            &mut cd,
            &mut rng,
        )
        .unwrap();
        assert!(matches!(
            second,
            UseOutcome::Buffed {
                buff: Effect::Might,
                ..
            }
        ));
        assert!(
            b.inv.get(PACK_FIRST).is_none(),
            "last item in stack removed"
        );
    }

    #[test]
    fn potion_heal_rolls_in_range_and_clamps_at_max_health() {
        let zone = test_zone();
        let mut b = belongings_with(&zone, &[(118, 2)]);
        let mut hero = HeroState::default();
        hero.max_hp = 200.0;
        hero.hp = 50.0;
        let mut cd = ConsumeCooldowns::default();
        let mut rng = Rng::seeded(42);

        let out = use_slot(
            book(),
            &zone,
            BAG_PLAYER,
            PACK_FIRST,
            false,
            &mut b,
            &mut hero,
            &mut cd,
            &mut rng,
        )
        .unwrap();
        let UseOutcome::Healed { healed, .. } = out else {
            panic!("expected Healed");
        };
        assert!((70.0..=90.0).contains(&healed), "healed={healed}");
        assert!((hero.hp - (50.0 + healed)).abs() < 1e-4);

        // Cooldown expires, then heal clamps strictly at max_hp.
        cd.tick(61.0);
        hero.hp = 185.0;
        let clamped = use_slot(
            book(),
            &zone,
            BAG_PLAYER,
            PACK_FIRST,
            false,
            &mut b,
            &mut hero,
            &mut cd,
            &mut rng,
        )
        .unwrap();
        let UseOutcome::Healed { healed, .. } = clamped else {
            panic!("expected Healed");
        };
        assert!((hero.hp - 200.0).abs() < 1e-4);
        assert!((healed - 15.0).abs() < 1e-4);
    }

    #[test]
    fn potion_cooldown_refuses_use_without_consuming_item() {
        let zone = test_zone();
        let mut b = belongings_with(&zone, &[(118, 3)]);
        let mut hero = HeroState::default();
        hero.max_hp = 200.0;
        hero.hp = 40.0;
        let mut cd = ConsumeCooldowns::default();
        let mut rng = Rng::seeded(7);

        use_slot(
            book(),
            &zone,
            BAG_PLAYER,
            PACK_FIRST,
            false,
            &mut b,
            &mut hero,
            &mut cd,
            &mut rng,
        )
        .unwrap();
        assert_eq!(b.inv.get(PACK_FIRST).map(|s| s.count), Some(2));
        assert!((cd.remaining("potion") - 60.0).abs() < 1e-4);

        // Immediate retry is refused and does not consume the stack.
        let refused = use_slot(
            book(),
            &zone,
            BAG_PLAYER,
            PACK_FIRST,
            false,
            &mut b,
            &mut hero,
            &mut cd,
            &mut rng,
        );
        assert!(matches!(
            refused,
            Err(UseRefusal::OnCooldown { remaining, .. }) if remaining > 59.0
        ));
        assert_eq!(b.inv.get(PACK_FIRST).map(|s| s.count), Some(2));

        // After 60 s, the cooldown clears and the next potion succeeds.
        cd.tick(60.0);
        assert!(cd.ready("potion"));
        assert!(use_slot(
            book(),
            &zone,
            BAG_PLAYER,
            PACK_FIRST,
            false,
            &mut b,
            &mut hero,
            &mut cd,
            &mut rng,
        )
        .is_ok());
        assert_eq!(b.inv.get(PACK_FIRST).map(|s| s.count), Some(1));
    }

    #[test]
    fn elixir_replaces_earlier_elixir_in_its_group_without_disturbing_other_groups() {
        // Custom catalog with two distinct battle elixirs sharing group "battle_elixir", plus a
        // guardian elixir in "guardian_elixir".
        let custom = ConsumableBook::parse(
            r#"
[client.items]
lesser_battle = 2454
greater_battle = 3389
minor_defense = 5997

[client.use_spells]
lesser_battle = 2374
greater_battle = 3164
minor_defense = 673

[[consumable]]
key = "lesser_battle"
name = "Elixir of Lion's Strength"
group = "battle_elixir"
cooldown_secs = 0.0
effect = { kind = "buff", buff = "might", duration_secs = 300.0, amount = 0.10 }

[[consumable]]
key = "greater_battle"
name = "Elixir of Greater Might"
group = "battle_elixir"
cooldown_secs = 0.0
effect = { kind = "buff", buff = "might", duration_secs = 180.0, amount = 0.25 }

[[consumable]]
key = "minor_defense"
name = "Elixir of Minor Defense"
group = "guardian_elixir"
cooldown_secs = 0.0
effect = { kind = "buff", buff = "fortified", duration_secs = 300.0, amount = 0.10 }
"#,
        )
        .unwrap();

        let mut zone = test_zone();
        let mut greater = zone.item(2454).unwrap().clone();
        greater.entry = 3389;
        greater.name = "Elixir of Greater Might".into();
        zone.0.item.push(greater);

        let mut b = belongings_with(&zone, &[(2454, 1), (3389, 1), (5997, 1)]);
        let mut hero = HeroState::default();
        let mut cd = ConsumeCooldowns::default();
        let mut rng = Rng::seeded(3);

        // Drink lesser battle elixir and guardian elixir.
        use_slot(
            &custom, &zone, BAG_PLAYER, PACK_FIRST, false, &mut b, &mut hero, &mut cd, &mut rng,
        )
        .unwrap();
        use_slot(
            &custom,
            &zone,
            BAG_PLAYER,
            PACK_FIRST + 2,
            false,
            &mut b,
            &mut hero,
            &mut cd,
            &mut rng,
        )
        .unwrap();
        assert!((hero.effects.damage_dealt_mult() - 1.10).abs() < 1e-6);
        assert!((hero.effects.damage_taken_mult() - 0.90).abs() < 1e-6);

        hero.effects.tick(50.0);
        // Drink greater battle elixir: replaces the old battle_elixir, leaves guardian_elixir alone.
        use_slot(
            &custom,
            &zone,
            BAG_PLAYER,
            PACK_FIRST + 1,
            false,
            &mut b,
            &mut hero,
            &mut cd,
            &mut rng,
        )
        .unwrap();
        assert!((hero.effects.damage_dealt_mult() - 1.25).abs() < 1e-6);
        assert!((hero.effects.left(Effect::Might) - 180.0).abs() < 1e-4);
        assert!((hero.effects.damage_taken_mult() - 0.90).abs() < 1e-6);
        assert!((hero.effects.left(Effect::Fortified) - 250.0).abs() < 1e-4);
        assert_eq!(hero.effects.buffs().count(), 2);
    }

    #[test]
    fn vendor_open_refuses_item_use_without_consuming() {
        let zone = test_zone();
        let mut b = belongings_with(&zone, &[(118, 1)]);
        let mut hero = HeroState::default();
        hero.hp = 50.0;
        let mut cd = ConsumeCooldowns::default();
        let mut rng = Rng::seeded(1);

        let res = use_slot(
            book(),
            &zone,
            BAG_PLAYER,
            PACK_FIRST,
            true,
            &mut b,
            &mut hero,
            &mut cd,
            &mut rng,
        );
        assert_eq!(res, Err(UseRefusal::VendorOpen));
        assert_eq!(b.inv.get(PACK_FIRST).map(|s| s.count), Some(1));
    }

    fn combat_app(seed: u64, buff_entry: Option<u32>) -> (App, Entity, Entity) {
        let zone = test_zone();
        let mut b = belongings_with(&zone, &[(2454, 1), (5997, 1)]);
        let mut hero = HeroState::default();
        hero.max_hp = 500.0;
        hero.hp = 500.0;
        hero.resource = 100.0;
        for a in &mut hero.abilities {
            a.unlocked = true;
        }
        let mut cd = ConsumeCooldowns::default();
        let mut setup_rng = Rng::seeded(1);
        if let Some(entry) = buff_entry {
            let slot = (PACK_FIRST..SLOTS as u8)
                .find(|&s| b.inv.get(s).is_some_and(|st| st.entry == entry))
                .unwrap();
            use_slot(
                book(),
                &zone,
                BAG_PLAYER,
                slot,
                false,
                &mut b,
                &mut hero,
                &mut cd,
                &mut setup_rng,
            )
            .unwrap();
        }

        let mut app = App::new();
        app.insert_resource(Time::<()>::default())
            .insert_resource(zone)
            .insert_resource(Rng::seeded(seed))
            .insert_resource(hero)
            .insert_resource(Target::default())
            .insert_resource(MoveOrder::default())
            .insert_resource(Skills::from_save(&crate::save::SaveFile::default()))
            .insert_resource(CombatStyle::Accurate)
            .insert_resource(Afflictions::default())
            .insert_resource(Chronicle::default())
            .insert_resource(b)
            .insert_resource(PlaySeq::default())
            .add_message::<CastEvent>()
            .add_message::<SpellGoTargets>()
            .add_message::<SwingMessage>()
            .add_message::<CombatTextSpawn>()
            .add_message::<Killed>()
            .add_message::<AbilityLanded>();

        let hero_e = app
            .world_mut()
            .spawn((Hero, Guid(realm::PLAYER_GUID), Transform::default()))
            .id();
        let mut foe = Creature::test_dummy(Mode::Chase);
        foe.hp = 500.0;
        foe.max_hp = 500.0;
        foe.damage = 20.0;
        let foe_e = app
            .world_mut()
            .spawn((
                Guid(0xF130_0000_0000_0001),
                Transform::from_translation(Vec3::new(1.0, 0.0, 0.0)),
                ObjectStore(ObjectFields::default()),
                foe,
            ))
            .id();
        app.world_mut().resource_mut::<Target>().engage(foe_e);
        (app, hero_e, foe_e)
    }

    fn run_without_deferred<M>(
        app: &mut App,
        system: impl bevy::ecs::schedule::IntoScheduleConfigs<bevy::ecs::system::ScheduleSystem, M>,
    ) {
        let mut schedule = Schedule::default();
        schedule.set_apply_final_deferred(false);
        schedule.add_systems(system);
        schedule.run(app.world_mut());
    }

    #[test]
    fn might_and_fortified_change_combat_damage_by_exactly_10_percent() {
        // Both runs consume identical RNG draws, so the buffed-to-base ratio is exact 1.10 / 0.90.
        const SEED: u64 = 0x9E37_79B9_7F4A_7C15;

        // 1) Melee white swing: Might increases damage dealt by exactly +10%.
        let (mut base_app, _, base_foe) = combat_app(SEED, None);
        let (mut might_app, _, might_foe) = combat_app(SEED, Some(2454));
        run_without_deferred(&mut base_app, combat::hero_attacks);
        run_without_deferred(&mut might_app, combat::hero_attacks);
        let base_melee = 500.0 - base_app.world().get::<Creature>(base_foe).unwrap().hp;
        let might_melee = 500.0 - might_app.world().get::<Creature>(might_foe).unwrap().hp;
        assert!(base_melee > 0.0, "seed must land a hit");
        assert!(
            (might_melee / base_melee - 1.10).abs() < 1e-5,
            "melee: base={base_melee}, might={might_melee}, ratio={}",
            might_melee / base_melee
        );

        // 2) Ability hit (Heroic Strike): Might increases damage dealt by exactly +10%.
        let (mut base_app, _, base_foe) = combat_app(SEED, None);
        let (mut might_app, _, might_foe) = combat_app(SEED, Some(2454));
        base_app.world_mut().resource_mut::<HeroState>().abilities[0].press();
        might_app.world_mut().resource_mut::<HeroState>().abilities[0].press();
        run_without_deferred(&mut base_app, combat::cast_abilities);
        run_without_deferred(&mut might_app, combat::cast_abilities);
        let base_ability = 500.0 - base_app.world().get::<Creature>(base_foe).unwrap().hp;
        let might_ability = 500.0 - might_app.world().get::<Creature>(might_foe).unwrap().hp;
        assert!(base_ability > 0.0, "seed must land Heroic Strike");
        assert!(
            (might_ability / base_ability - 1.10).abs() < 1e-5,
            "ability: base={base_ability}, might={might_ability}, ratio={}",
            might_ability / base_ability
        );

        // 3) Incoming creature swing: Fortified reduces damage taken by exactly -10%.
        let (mut base_app, _, _) = combat_app(SEED, None);
        let (mut fort_app, _, _) = combat_app(SEED, Some(5997));
        run_without_deferred(&mut base_app, combat::creature_attacks);
        run_without_deferred(&mut fort_app, combat::creature_attacks);
        let base_taken = 500.0 - base_app.world().resource::<HeroState>().hp;
        let fort_taken = 500.0 - fort_app.world().resource::<HeroState>().hp;
        assert!(base_taken > 0.0, "creature must land a hit");
        assert!(
            (fort_taken / base_taken - 0.90).abs() < 1e-5,
            "taken: base={base_taken}, fort={fort_taken}, ratio={}",
            fort_taken / base_taken
        );
    }

    #[test]
    fn hud_buff_line_formats_active_buffs_and_hides_when_empty() {
        let mut fx = Effects::default();
        assert_eq!(format_buff_line(&fx), "");
        fx.apply_buff(Effect::Might, "battle_elixir", 298.2, 0.10);
        fx.apply_buff(Effect::Fortified, "guardian_elixir", 44.1, 0.10);
        assert_eq!(format_buff_line(&fx), "Might 4:59  ·  Fortified 45s");
    }

    #[test]
    fn serve_consumables_answers_use_item_with_chronicle_and_floating_text() {
        let zone = test_zone();
        let b = belongings_with(&zone, &[(118, 2), (2454, 1)]);
        let mut hero = HeroState::default();
        hero.max_hp = 200.0;
        hero.hp = 50.0;

        let mut app = App::new();
        app.insert_resource(Time::<()>::default())
            .insert_resource(zone)
            .insert_resource(Shop::default())
            .insert_resource(ConsumeRequests::default())
            .insert_resource(ConsumeCooldowns::default())
            .insert_resource(b)
            .insert_resource(hero)
            .insert_resource(Rng::seeded(9))
            .insert_resource(Chronicle::default())
            .insert_resource(PlaySeq::default())
            .add_message::<CastEvent>()
            .add_message::<SpellGoTargets>()
            .add_message::<SwingMessage>()
            .add_message::<CombatTextSpawn>()
            .add_systems(Update, serve_consumables);
        app.world_mut().spawn(Hero);

        let use_cmd = |slot: u8| ClientCommand::UseItem {
            bag_index: BAG_PLAYER,
            slot,
            spell_index: 0,
            target: benilla_protocol::messages::UseItemTarget::SelfImplicit,
        };

        // Drink potion, immediately retry on cooldown, then drink Might elixir.
        app.world_mut().resource_mut::<ConsumeRequests>().0.extend([
            use_cmd(PACK_FIRST),
            use_cmd(PACK_FIRST),
            use_cmd(PACK_FIRST + 1),
        ]);
        app.update();

        let b = app.world().resource::<Belongings>();
        assert_eq!(b.inv.get(PACK_FIRST).map(|s| s.count), Some(1));
        assert!(b.inv.get(PACK_FIRST + 1).is_none());

        let state = app.world().resource::<HeroState>();
        assert!(state.hp >= 120.0 && state.hp <= 140.0);
        assert!(state.effects.has(Effect::Might));

        let lines = app.world().resource::<Chronicle>().said();
        assert_eq!(lines.len(), 3, "lines: {lines:?}");
        assert!(lines[0].contains("Minor Healing Potion"), "{lines:?}");
        assert!(lines[1].contains("not ready yet"), "{lines:?}");
        assert!(lines[2].contains("Might"), "{lines:?}");
    }
}
