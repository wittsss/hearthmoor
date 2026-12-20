//! Loot: what a creature drops when it dies, and the stand-in server's side of looting it. The
//! drops are vanilla's, from the zone file's loot tables ([`super::data::LootDef`]) and each
//! creature's copper range. A corpse with something on it sparkles (`UNIT_DYNFLAG_LOOTABLE`) and
//! stays until it is emptied or its time runs out.
//!
//! Click a corpse to walk to it and open the stock loot window; Shift-click takes everything
//! without the window. The window's requests (`CMSG_AUTOSTORE_LOOT_ITEM`, `CMSG_LOOT_MONEY`,
//! `CMSG_LOOT_RELEASE`, and `CMSG_LOOT` from the client's own right-click) arrive through
//! [`super::realm::serve`] as [`LootRequests`], and are answered as vmangos would.

use benilla_app::host::{ClientCommand, Guid, ObjectStore, OfflineLink};
use benilla_protocol::messages::{loot_error, loot_type, slot_type, ItemPushResult, LootItem};
use benilla_protocol::{ObjectFields, SessionEvent};
use bevy::prelude::*;

use super::creatures::Creature;
use super::data::Zone;
use super::hero::{Hero, MoveOrder};
use super::inventory::BAG_PLAYER;
use super::realm::{self, Belongings, PLAYER_GUID};
use super::rng::Rng;
use super::ui::Chronicle;
use super::units::flat;

/// `UNIT_DYNAMIC_FLAGS`, and its lootable bit: the corpse sparkles and the cursor turns to a bag.
const FIELD_DYNAMIC_FLAGS: u16 = 143;
const DYNFLAG_LOOTABLE: u32 = 0x1;

/// How near the hero must be to loot, yards (vmangos `INTERACTION_DISTANCE`).
pub(super) const LOOT_REACH: f32 = 5.0;

/// What is left on one corpse. Rows keep their wire slot, so a taken one leaves a gap.
#[derive(Component, Debug, Default, Clone, PartialEq)]
pub(super) struct Loot {
    /// Copper.
    pub(super) money: u32,
    /// `(entry, count)` by wire slot; `None` once taken.
    pub(super) items: Vec<Option<(u32, u32)>>,
}

impl Loot {
    pub(super) fn is_empty(&self) -> bool {
        self.money == 0 && self.items.iter().all(Option::is_none)
    }
}

/// Marks a corpse whose loot was rolled, so it is rolled once.
#[derive(Component)]
pub(super) struct Rolled;

/// Rolls a creature's drops: its copper, then every loot row on its own.
pub(super) fn roll(zone: &Zone, creature: u32, rng: &mut Rng) -> Loot {
    let mut loot = Loot::default();
    if let Some(def) = zone.creature(creature) {
        let [lo, hi] = def.money;
        if hi > 0 {
            loot.money = lo + (rng.unit() * (hi.saturating_sub(lo) + 1) as f32) as u32;
            loot.money = loot.money.min(hi);
        }
    }
    for row in zone.loot(creature) {
        if rng.unit() * 100.0 >= row.chance {
            continue;
        }
        // Only items the zone file describes: the client could not show the rest.
        let known: Vec<u32> = row
            .items
            .iter()
            .copied()
            .filter(|e| zone.item(*e).is_some())
            .collect();
        let Some(&entry) = rng.pick(&known) else {
            continue;
        };
        let [lo, hi] = row.count;
        let n = lo.max(1) + (rng.unit() * (hi.saturating_sub(lo.max(1)) + 1) as f32) as u32;
        loot.items.push(Some((entry, n.min(hi.max(1)))));
    }
    loot
}

/// Rolls an elite foe's own drops: each one on its own against its chance, and only an item the
/// zone file describes (the client could not show the rest). Returns the items that fell.
pub(super) fn roll_elite_drops(
    zone: &Zone,
    drops: &[super::creatures::Drop],
    rng: &mut Rng,
) -> Vec<u32> {
    drops
        .iter()
        .filter(|d| zone.item(d.item).is_some() && rng.unit() < d.chance)
        .map(|d| d.item)
        .collect()
}

/// "1g 2s 3c", as vanilla writes money, with only the coins there are.
pub(super) fn coins(copper: u32) -> String {
    let (g, s, c) = (copper / 10_000, copper / 100 % 100, copper % 100);
    let mut parts = Vec::new();
    if g > 0 {
        parts.push(format!("{g} Gold"));
    }
    if s > 0 {
        parts.push(format!("{s} Silver"));
    }
    if c > 0 || parts.is_empty() {
        parts.push(format!("{c} Copper"));
    }
    parts.join(", ")
}

/// Loot requests from the client, queued by [`super::realm::serve`] for [`serve_loot`].
#[derive(Resource, Default)]
pub(super) struct LootRequests(pub(super) Vec<ClientCommand>);

/// The corpse being walked to or looted.
#[derive(Resource, Default)]
pub(super) struct Looting {
    /// Walking to this corpse; `auto` takes everything there.
    pub(super) walk_to: Option<(Entity, bool)>,
    /// The corpse listed in the client's object index with its latch armed, its window to open
    /// next frame, once those have applied.
    opening: Option<(Entity, u64)>,
    /// The corpse whose window is open, and its guid.
    open: Option<(Entity, u64)>,
}

impl Looting {
    /// Heads for a corpse: its window opens on arrival, or with `auto` everything is taken.
    pub(super) fn go(&mut self, corpse: Entity, auto: bool) {
        self.walk_to = Some((corpse, auto));
    }

    /// A loot window is open, or opening.
    pub(super) fn is_open(&self) -> bool {
        self.open.is_some() || self.opening.is_some()
    }

    /// Ends the corpse's window and takes it back out of the client's index.
    fn end(&mut self, commands: &mut Commands) -> Option<Entity> {
        let (e, guid) = self.open.take()?;
        benilla_app::host::forget_local(commands, guid, e);
        Some(e)
    }
}

/// Rolls the loot of every creature that just died, and makes a corpse with any sparkle.
pub(super) fn roll_deaths(
    mut commands: Commands,
    zone: Res<Zone>,
    mut rng: ResMut<Rng>,
    mut dead: Query<(Entity, &Creature, &mut ObjectStore), Without<Rolled>>,
) {
    for (e, c, mut store) in &mut dead {
        if c.alive() {
            continue;
        }
        let mut loot = roll(&zone, c.entry, &mut rng);
        // An elite foe's own drops come on top of its table, each at its own chance.
        for entry in roll_elite_drops(&zone, super::creatures::elite_drops(c), &mut rng) {
            info!(
                "hearthmoor: elite drop: {} fell from {}",
                zone.item(entry).map_or("an item", |d| d.name.as_str()),
                zone.creature(c.entry).map_or("a foe", |d| d.name.as_str())
            );
            loot.items.push(Some((entry, 1)));
        }
        let mut ent = commands.entity(e);
        ent.insert(Rolled);
        if !loot.is_empty() {
            set_lootable(&mut store, true);
            ent.insert(loot);
        }
    }
}

fn set_lootable(store: &mut ObjectStore, on: bool) {
    let flags = if on { DYNFLAG_LOOTABLE } else { 0 };
    store
        .0
        .merge(ObjectFields::from_pairs(&[(FIELD_DYNAMIC_FLAGS, flags)]));
}

/// Walks to the corpse asked for and opens it, then answers the loot window.
#[allow(clippy::too_many_arguments)]
pub(super) fn serve_loot(
    mut commands: Commands,
    link: Option<Res<OfflineLink>>,
    zone: Res<Zone>,
    mut requests: ResMut<LootRequests>,
    mut looting: ResMut<Looting>,
    mut b: ResMut<Belongings>,
    mut order: ResMut<MoveOrder>,
    mut chronicle: ResMut<Chronicle>,
    hero: Query<&Transform, With<Hero>>,
    mut corpses: Query<(Entity, &Guid, &Transform, &mut Loot, &mut ObjectStore)>,
) {
    let send = |ev: SessionEvent| {
        if let Some(link) = &link {
            let _ = link.events.send(ev);
        }
    };
    let me = hero.single().ok().map(|t| t.translation);
    let in_reach = |at: Vec3| me.is_some_and(|m| flat(at - m).length() <= LOOT_REACH);

    for cmd in std::mem::take(&mut requests.0) {
        match cmd {
            // The client's own right-click on a sparkling corpse.
            ClientCommand::Loot { guid } => match corpses.iter().find(|(_, g, ..)| g.0 == guid) {
                Some((e, ..)) => looting.go(e, false),
                None => send(SessionEvent::LootError {
                    guid,
                    error: loot_error::DIDNT_KILL,
                }),
            },
            ClientCommand::AutostoreLootItem { slot } => {
                if let Some(Ok((_, _, _, mut loot, _))) =
                    looting.open.map(|(e, _)| corpses.get_mut(e))
                {
                    take_item(&mut loot, slot, &zone, &mut b, &mut chronicle, &send);
                }
            }
            ClientCommand::LootMoney => {
                if let Some(Ok((_, _, _, mut loot, _))) =
                    looting.open.map(|(e, _)| corpses.get_mut(e))
                {
                    take_money(&mut loot, &mut b, &mut chronicle, &send);
                }
            }
            // A release for no window of ours (the client refusing one) changes nothing.
            ClientCommand::LootRelease { guid }
                if looting.open.is_some_and(|(_, g)| guid == 0 || g == guid) =>
            {
                debug!("hearthmoor: loot: the client released {guid:#x}");
                if let Some(e) = looting.end(&mut commands) {
                    close(&mut commands, e, &mut corpses, &send);
                }
            }
            _ => {}
        }
    }

    // A window left open closes when the hero walks off or the corpse is gone.
    if let Some((e, _)) = looting.open {
        let near = corpses
            .get(e)
            .is_ok_and(|(_, _, tf, ..)| in_reach(tf.translation));
        if !near {
            debug!("hearthmoor: loot: the hero left the corpse");
            looting.end(&mut commands);
            close(&mut commands, e, &mut corpses, &send);
        }
    }

    // The corpse readied last frame: its window opens now.
    if let Some((e, guid)) = looting.opening.take() {
        match corpses.get(e) {
            Ok((_, _, _, loot, _)) => {
                send(response(guid, loot, &zone));
                looting.open = Some((e, guid));
            }
            Err(_) => benilla_app::host::forget_local(&mut commands, guid, e),
        }
    }

    let Some((e, auto)) = looting.walk_to else {
        return;
    };
    let Ok((_, _, tf, ..)) = corpses.get(e) else {
        looting.walk_to = None;
        return;
    };
    if !in_reach(tf.translation) {
        order.0 = Some(tf.translation);
        return;
    }
    looting.walk_to = None;
    order.0 = None;
    // Already open, or opening: nothing more to do.
    if looting.open.is_some_and(|(o, _)| o == e) || looting.opening.is_some_and(|(o, _)| o == e) {
        return;
    }
    if let Some(prev) = looting.end(&mut commands) {
        close(&mut commands, prev, &mut corpses, &send);
    }
    if auto {
        let Ok((_, _, _, mut loot, _)) = corpses.get_mut(e) else {
            return;
        };
        take_money(&mut loot, &mut b, &mut chronicle, &send);
        for slot in 0..loot.items.len() as u8 {
            take_item(&mut loot, slot, &zone, &mut b, &mut chronicle, &send);
        }
        if loot.is_empty() {
            empty(&mut commands, e, &mut corpses);
        }
        return;
    }
    let Ok((_, guid, ..)) = corpses.get(e) else {
        return;
    };
    // What the client's own `CMSG_LOOT` would have done before the answer: the corpse in its
    // object index and the latch on it.
    benilla_app::host::index_local(&mut commands, guid.0, e);
    benilla_app::host::arm_loot(&mut commands, guid.0);
    looting.opening = Some((e, guid.0));
}

/// `SMSG_LOOT_RESPONSE` for what is left on a corpse.
fn response(guid: u64, loot: &Loot, zone: &Zone) -> SessionEvent {
    SessionEvent::LootResponse {
        guid,
        loot_type: loot_type::CORPSE,
        gold: loot.money,
        items: loot
            .items
            .iter()
            .enumerate()
            .filter_map(|(i, row)| {
                let (entry, count) = (*row)?;
                Some(LootItem {
                    slot: i as u8,
                    item_id: entry,
                    count,
                    display_info_id: zone.item(entry).map_or(0, |d| d.display),
                    random_property_id: 0,
                    slot_type: slot_type::ALLOW_LOOT,
                })
            })
            .collect(),
    }
}

/// Takes one row into the pack: the item, its push line, and the row gone from the window.
fn take_item(
    loot: &mut Loot,
    slot: u8,
    zone: &Zone,
    b: &mut Belongings,
    chronicle: &mut Chronicle,
    send: &impl Fn(SessionEvent),
) {
    let Some(Some((entry, count))) = loot.items.get(usize::from(slot)).copied() else {
        return;
    };
    let name = zone
        .item(entry)
        .map_or_else(|| format!("item {entry}"), |d| d.name.clone());
    match b.inv.add(&zone.0.item, entry, count) {
        Ok(change) => {
            let at = change.created.first().map(|(s, _)| *s).or_else(|| {
                change
                    .recounted
                    .first()
                    .and_then(|st| b.inv.slot_of(st.guid))
            });
            for ev in realm::change_events(&change, b, zone) {
                send(ev);
            }
            send(SessionEvent::ItemPushResult(ItemPushResult {
                player_guid: PLAYER_GUID,
                from_npc: false,
                created: false,
                show_in_chat: true,
                bag_slot: BAG_PLAYER,
                item_slot: at.map_or(0, u32::from),
                item_entry: entry,
                suffix_factor: 0,
                random_property_id: 0,
                count,
            }));
            send(SessionEvent::LootRemoved { slot });
            loot.items[usize::from(slot)] = None;
            let what = if count > 1 {
                format!("{name} x{count}")
            } else {
                name
            };
            chronicle.say(format!("You loot: {what}."), 0x7CDB6A);
            b.dirty = true;
            b.rev += 1;
        }
        Err(_) => chronicle.say(
            format!("Your pack is full: {name} stays on the corpse."),
            0xFF6A5A,
        ),
    }
}

/// Takes the copper into the purse.
fn take_money(
    loot: &mut Loot,
    b: &mut Belongings,
    chronicle: &mut Chronicle,
    send: &impl Fn(SessionEvent),
) {
    if loot.money == 0 {
        return;
    }
    let got = std::mem::take(&mut loot.money);
    b.money = b.money.saturating_add(got);
    b.dirty = true;
    send(realm::money_event(b.money));
    send(SessionEvent::ObjectUpdateEnd);
    send(SessionEvent::LootClearMoney);
    chronicle.say(format!("You loot {}.", coins(got)), 0xF2CF6B);
    chronicle.cue(super::sounds::LOOT);
}

/// Closes a corpse's window; an emptied corpse stops sparkling and is left to fade.
fn close(
    commands: &mut Commands,
    e: Entity,
    corpses: &mut Query<(Entity, &Guid, &Transform, &mut Loot, &mut ObjectStore)>,
    send: &impl Fn(SessionEvent),
) {
    let Ok((_, guid, _, loot, _)) = corpses.get(e) else {
        return;
    };
    send(SessionEvent::LootReleaseResponse {
        guid: guid.0,
        result: 1,
    });
    if loot.is_empty() {
        empty(commands, e, corpses);
    }
}

fn empty(
    commands: &mut Commands,
    e: Entity,
    corpses: &mut Query<(Entity, &Guid, &Transform, &mut Loot, &mut ObjectStore)>,
) {
    if let Ok((_, _, _, _, mut store)) = corpses.get_mut(e) {
        set_lootable(&mut store, false);
    }
    commands.entity(e).remove::<Loot>();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn coins_read_like_vanilla() {
        assert_eq!(coins(0), "0 Copper");
        assert_eq!(coins(7), "7 Copper");
        assert_eq!(coins(250), "2 Silver, 50 Copper");
        assert_eq!(coins(10_300), "1 Gold, 3 Silver");
    }

    fn zone() -> Zone {
        let text = r#"
name = "Test"
map = 0
start = [0, 0, 0]

[[creature]]
entry = 6
name = "Kobold Vermin"
level_min = 1
level_max = 2
displays = [1]
scale = 0
attack_ms = 2000
health = [42, 55]
damage = [6.5, 8.3]
speed_walk = 1
speed_run = 1
money = [1, 4]

[[item]]
entry = 755
name = "Melted Candle"
class = 15
subclass = 0
display = 6418
quality = 0
inventory_type = 0
stackable = 5

[[loot]]
creature = 6
chance = 30
count = [1, 1]
items = [755]

[[loot]]
creature = 6
chance = 100
items = [99999]
"#;
        Zone(toml::from_str(text).unwrap())
    }

    #[test]
    fn drops_follow_the_table() {
        let zone = zone();
        let mut rng = Rng::seeded(7);
        let (mut candles, mut money) = (0, 0);
        for _ in 0..2000 {
            let loot = roll(&zone, 6, &mut rng);
            assert!((1..=4).contains(&loot.money));
            money += loot.money;
            // The unknown item never drops.
            for (entry, n) in loot.items.iter().flatten() {
                assert_eq!((*entry, *n), (755, 1));
                candles += 1;
            }
        }
        // 30% candles and 2.5 copper on average, within a loose margin.
        assert!((500..700).contains(&candles), "{candles} candles");
        assert!((4500..5500).contains(&money), "{money} copper");
        assert!(roll(&zone, 1, &mut rng).is_empty());
    }

    /// A zone with Garrick's three drops in it.
    fn elite_zone() -> Zone {
        let item = |entry: u32, name: &str| {
            format!(
                "[[item]]\nentry = {entry}\nname = \"{name}\"\nclass = 4\nsubclass = 2\n\
                 display = 1\nquality = 2\ninventory_type = 5\n\n"
            )
        };
        let text = format!(
            "name = \"T\"\nmap = 0\nstart = [0.0, 0.0, 0.0]\n\n{}{}{}",
            item(1917, "Jeweled Dagger"),
            item(2961, "Burnt Leather Vest"),
            item(2962, "Burnt Leather Breeches"),
        );
        Zone(toml::from_str(&text).expect("zone parses"))
    }

    fn garricks_drops() -> Vec<crate::creatures::Drop> {
        let d = |item, chance| crate::creatures::Drop { item, chance };
        vec![d(1917, 0.8), d(2961, 0.3), d(2962, 0.3)]
    }

    #[test]
    fn an_elites_drops_fall_at_their_own_chances_each_on_its_own() {
        let (zone, drops) = (elite_zone(), garricks_drops());
        let mut rng = Rng::seeded(42);
        const KILLS: u32 = 20_000;
        let (mut dagger, mut vest, mut breeches, mut both, mut none) = (0, 0, 0, 0, 0);
        for _ in 0..KILLS {
            let fell = roll_elite_drops(&zone, &drops, &mut rng);
            let has = |e| fell.contains(&e);
            dagger += u32::from(has(1917));
            vest += u32::from(has(2961));
            breeches += u32::from(has(2962));
            both += u32::from(has(2961) && has(2962));
            none += u32::from(fell.is_empty());
        }
        let share = |n: u32| f64::from(n) / f64::from(KILLS);
        assert!(
            (share(dagger) - 0.8).abs() < 0.01,
            "dagger {}",
            share(dagger)
        );
        assert!((share(vest) - 0.3).abs() < 0.01, "vest {}", share(vest));
        assert!(
            (share(breeches) - 0.3).abs() < 0.01,
            "breeches {}",
            share(breeches)
        );
        // Rolled apart: both pieces fall 0.3 x 0.3 of the time, not 0.3.
        assert!((share(both) - 0.09).abs() < 0.01, "both {}", share(both));
        assert!(
            (share(none) - 0.2 * 0.7 * 0.7).abs() < 0.01,
            "none {}",
            share(none)
        );
    }

    #[test]
    fn the_same_seed_drops_the_same_things_and_an_unknown_item_never_does() {
        let (zone, drops) = (elite_zone(), garricks_drops());
        let run = |seed| {
            let mut rng = Rng::seeded(seed);
            (0..200)
                .map(|_| roll_elite_drops(&zone, &drops, &mut rng))
                .collect::<Vec<_>>()
        };
        assert_eq!(run(7), run(7));
        assert_ne!(run(7), run(8));
        let lost = [crate::creatures::Drop {
            item: 99_999,
            chance: 1.0,
        }];
        assert!(roll_elite_drops(&zone, &lost, &mut Rng::seeded(1)).is_empty());
        // A chance of 1 always falls.
        let sure = [crate::creatures::Drop {
            item: 1917,
            chance: 1.0,
        }];
        assert!((0..500).all(|i| roll_elite_drops(&zone, &sure, &mut Rng::seeded(i)) == [1917]));
    }
}
