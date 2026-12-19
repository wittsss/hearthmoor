//! Hearthmoor's stand-in for a server, for the hero and its items only: it speaks the decoded
//! protocol over [`benilla_app::host::OfflineLink`], so the client builds, dresses and shows them exactly
//! as it does a live server's. The hero is created as our own player with its items, the item and
//! name queries are answered from the zone file, and the stock bags' and character window's
//! requests are applied by [`super::inventory`]'s rules and streamed back as values blocks, as
//! vmangos would. Creatures, combat and quests stay Hearthmoor's own.

use benilla_protocol::{EntityKind, ObjectFields, SessionEvent};
use bevy::prelude::*;

use super::combat::HeroState;
use super::data::Zone;
use super::inventory::{
    self, Change, Inventory, Refused, Stack, BAG_PLAYER, EQUIP_END, PACK_FIRST,
};
use super::quests::Quests;
use super::skills::Skills;
use super::ui::Chronicle;
use benilla_app::host::{ClientCommand, OfflineLink};

/// Our player's guid: `HIGHGUID_PLAYER` and the first low guid.
pub(super) const PLAYER_GUID: u64 = 1;

/// The hero's look: a human warrior. `CreatureDisplayInfo` 49 is the human male body; the bytes
/// are `CharSections` indices, as a fresh character's are.
const DISPLAY: u32 = 49;
const RACE: u8 = 1;
const CLASS: u8 = 1;
const GENDER: u8 = 0;
const SKIN: u8 = 1;
const FACE: u8 = 2;
const HAIR_STYLE: u8 = 3;
const HAIR_COLOR: u8 = 1;
const FACIAL_HAIR: u8 = 2;
/// `FactionTemplate` 1, the human player faction.
const FACTION: u32 = 1;

/// 1.12.1 field indices this module writes (`UpdateFields.h` at 5875).
mod f {
    pub(super) const TYPE: u16 = 2;
    pub(super) const ENTRY: u16 = 3;
    pub(super) const SCALE: u16 = 4;
    pub(super) const ITEM_OWNER: u16 = 6;
    pub(super) const ITEM_CONTAINED: u16 = 8;
    pub(super) const ITEM_STACK_COUNT: u16 = 14;
    pub(super) const ITEM_DURABILITY: u16 = 46;
    pub(super) const ITEM_MAX_DURABILITY: u16 = 47;
    pub(super) const HEALTH: u16 = 22;
    pub(super) const POWER2: u16 = 24;
    pub(super) const MAX_HEALTH: u16 = 28;
    pub(super) const MAX_POWER2: u16 = 30;
    pub(super) const LEVEL: u16 = 34;
    pub(super) const FACTION: u16 = 35;
    pub(super) const BYTES_0: u16 = 36;
    pub(super) const UNIT_FLAGS: u16 = 46;
    pub(super) const BASE_ATTACK_TIME: u16 = 126;
    pub(super) const BOUNDING_RADIUS: u16 = 129;
    pub(super) const COMBAT_REACH: u16 = 130;
    pub(super) const DISPLAY_ID: u16 = 131;
    pub(super) const NATIVE_DISPLAY_ID: u16 = 132;
    pub(super) const MIN_DAMAGE: u16 = 134;
    pub(super) const MAX_DAMAGE: u16 = 135;
    pub(super) const BYTES_1: u16 = 138;
    pub(super) const STAT0: u16 = 150;
    pub(super) const RESISTANCES: u16 = 155;
    pub(super) const BASE_HEALTH: u16 = 163;
    pub(super) const BYTES_2: u16 = 164;
    pub(super) const ATTACK_POWER: u16 = 165;
    pub(super) const PLAYER_BYTES: u16 = 193;
    pub(super) const PLAYER_BYTES_2: u16 = 194;
    pub(super) const VISIBLE_ITEM_ENTRY: u16 = 260;
    pub(super) const VISIBLE_ITEM_STRIDE: u16 = 12;
    pub(super) const INV_SLOT_HEAD: u16 = 486;
    pub(super) const NEXT_LEVEL_XP: u16 = 717;
    pub(super) const COINAGE: u16 = 1176;
    pub(super) const PLAYER_FIELD_BYTES_2: u16 = 1260;
}

/// A human warrior's base stats at level 1 (`player_levelstats`): strength, agility, stamina,
/// intellect, spirit.
const BASE_STATS: [u32; 5] = [23, 20, 22, 20, 21];

/// The hero's belongings and the stand-in server's state.
#[derive(Resource)]
pub(super) struct Belongings {
    pub(super) inv: Inventory,
    /// The hero's name, shown on its character window.
    pub(super) name: String,
    /// Copper in the purse.
    pub(super) money: u32,
    /// Changed since the save last took it.
    pub(super) dirty: bool,
    /// Bumped by every change, for readers that recompute from what is worn.
    pub(super) rev: u32,
    /// The player and its items are created.
    entered: bool,
}

impl Belongings {
    pub(super) fn new(inv: Inventory, name: String, money: u32) -> Self {
        Self {
            inv,
            name,
            money,
            dirty: false,
            rev: 1,
            entered: false,
        }
    }
}

/// An item a quest gives: added to the pack and announced.
#[derive(Clone, Copy, Debug)]
struct Grant {
    entry: u32,
    count: u32,
}

/// The roster row the UI's `"player"` is seated from before the descriptor streams in: what a
/// server's character list would have said of the hero.
pub(super) fn roster(name: &str) -> benilla_app::host::Roster {
    let mut r = benilla_app::host::Roster::default();
    r.chars = vec![benilla_protocol::Character {
        guid: PLAYER_GUID,
        name: name.to_string(),
        race: RACE,
        class: CLASS,
        gender: GENDER,
        skin: SKIN,
        face: FACE,
        hair_style: HAIR_STYLE,
        hair_color: HAIR_COLOR,
        facial_hair: FACIAL_HAIR,
        level: 1,
        new_character: false,
        zone: 9,
        map: 0,
        position: benilla_protocol::wire::Vector3d {
            x: 0.0,
            y: 0.0,
            z: 0.0,
        },
        guild_id: 0,
        flags: 0,
        equipment: Default::default(),
        pet_display_id: 0,
        pet_level: 0,
        pet_family: 0,
    }];
    r.pending_pick = Some(PLAYER_GUID);
    r
}

fn guid_pair(index: u16, guid: u64) -> [(u16, u32); 2] {
    [(index, guid as u32), (index + 1, (guid >> 32) as u32)]
}

/// The player array and the visible items: every slot, empty ones as zero, so a values block
/// built from it clears what moved away.
fn inventory_fields(inv: &Inventory) -> Vec<(u16, u32)> {
    let mut pairs = Vec::new();
    for slot in 0..inventory::SLOTS as u8 {
        let guid = inv.get(slot).map_or(0, |s| s.guid);
        pairs.extend(guid_pair(f::INV_SLOT_HEAD + 2 * u16::from(slot), guid));
    }
    for slot in 0..EQUIP_END {
        let entry = inv.get(slot).map_or(0, |s| s.entry);
        pairs.push((
            f::VISIBLE_ITEM_ENTRY + f::VISIBLE_ITEM_STRIDE * u16::from(slot),
            entry,
        ));
    }
    pairs
}

/// What the character window's stat block reads: Hearthmoor's own numbers, as fields.
fn stat_fields(hero: &HeroState, skills: &Skills, zone: &Zone, inv: &Inventory) -> Vec<(u16, u32)> {
    let (lo, hi) = super::combat::swing_range(skills, inv.weapon_damage(&zone.0.item));
    let mut pairs = vec![
        (f::HEALTH, hero.hp.max(0.0).ceil() as u32),
        (f::MAX_HEALTH, hero.max_hp.max(1.0) as u32),
        (f::LEVEL, skills.combat_level()),
        (f::BASE_ATTACK_TIME, super::combat::SWING_MS),
        (f::MIN_DAMAGE, lo.to_bits()),
        (f::MAX_DAMAGE, hi.to_bits()),
        (f::RESISTANCES, inv.armor(&zone.0.item)),
    ];
    for (i, v) in BASE_STATS.iter().enumerate() {
        pairs.push((f::STAT0 + i as u16, *v));
    }
    pairs
}

fn player_create(b: &Belongings, hero: &HeroState, skills: &Skills, zone: &Zone) -> SessionEvent {
    let mut pairs = vec![
        (f::TYPE, 0x19), // object, unit, player
        (f::SCALE, 1.0f32.to_bits()),
        (f::POWER2, 0),
        (f::MAX_POWER2, 1000),
        (f::FACTION, FACTION),
        (
            f::BYTES_0,
            u32::from(RACE) | u32::from(CLASS) << 8 | u32::from(GENDER) << 16 | 1 << 24,
        ),
        // `UNIT_FLAG_PLAYER_CONTROLLED`, which every player carries.
        (f::UNIT_FLAGS, 0x8),
        (f::BOUNDING_RADIUS, 0.306f32.to_bits()),
        (f::COMBAT_REACH, 1.5f32.to_bits()),
        (f::DISPLAY_ID, DISPLAY),
        (f::NATIVE_DISPLAY_ID, DISPLAY),
        (f::BYTES_1, 0),
        (f::BASE_HEALTH, 60),
        // The melee weapon drawn.
        (f::BYTES_2, 1),
        (f::ATTACK_POWER, 0),
        (
            f::PLAYER_BYTES,
            u32::from(SKIN)
                | u32::from(FACE) << 8
                | u32::from(HAIR_STYLE) << 16
                | u32::from(HAIR_COLOR) << 24,
        ),
        // Byte 3 is the rest state: 2, normal, as a server sends; 0 has no Exhaustion row and the
        // stock experience bar's tick compares its nil.
        (f::PLAYER_BYTES_2, u32::from(FACIAL_HAIR) | 2 << 24),
        (f::NEXT_LEVEL_XP, 400),
        (f::PLAYER_FIELD_BYTES_2, 0),
        (f::COINAGE, b.money),
    ];
    pairs.extend(guid_pair(0, PLAYER_GUID));
    pairs.extend(inventory_fields(&b.inv));
    pairs.extend(stat_fields(hero, skills, zone, &b.inv));
    let start = zone.0.start;
    SessionEvent::ObjectCreate {
        guid: PLAYER_GUID,
        kind: EntityKind::Player,
        display_id: Some(DISPLAY),
        position: start,
        orientation: 0.0,
        scale: 1.0,
        speeds: Some(benilla_protocol::MoveSpeeds {
            walk: 2.5,
            run: 7.0,
            run_back: 4.5,
            swim: 4.722,
            swim_back: 2.5,
            turn_rate: std::f32::consts::PI,
        }),
        mover: None,
        transport_progress: None,
        transport: None,
        spline: None,
        fields: ObjectFields::from_pairs(&pairs),
    }
}

fn item_create(st: Stack, zone: &Zone) -> SessionEvent {
    let max = zone.item(st.entry).map_or(0, |d| d.max_durability);
    let durability = max.saturating_sub(st.lost);
    let mut pairs = vec![
        (f::TYPE, 0x3), // object, item
        (f::ENTRY, st.entry),
        (f::SCALE, 1.0f32.to_bits()),
        (f::ITEM_STACK_COUNT, st.count),
        (f::ITEM_DURABILITY, durability),
        (f::ITEM_MAX_DURABILITY, max),
    ];
    pairs.extend(guid_pair(0, st.guid));
    pairs.extend(guid_pair(f::ITEM_OWNER, PLAYER_GUID));
    pairs.extend(guid_pair(f::ITEM_CONTAINED, PLAYER_GUID));
    SessionEvent::ItemCreate {
        guid: st.guid,
        container: false,
        fields: ObjectFields::from_pairs(&pairs),
    }
}

/// The events a change makes: new items' creates, recounts, the player array, then the gone ones.
/// An item's durability now, as its tooltip and the repair bill read it.
pub(super) fn durability_event(st: &Stack, zone: &Zone) -> SessionEvent {
    let max = zone.item(st.entry).map_or(0, |d| d.max_durability);
    SessionEvent::ObjectValues {
        guid: st.guid,
        fields: ObjectFields::from_pairs(&[(f::ITEM_DURABILITY, max.saturating_sub(st.lost))]),
    }
}

/// The purse's new total, as the bags' money line reads it.
pub(super) fn money_event(copper: u32) -> SessionEvent {
    SessionEvent::ObjectValues {
        guid: PLAYER_GUID,
        fields: ObjectFields::from_pairs(&[(f::COINAGE, copper)]),
    }
}

/// `SMSG_GAMEOBJECT_QUERY_RESPONSE` for a template entry from `Zone` (falling back to `nodes.toml`
/// for outdoor crafting stations), or `GameObjectUnknown` when absent.
pub(super) fn gameobject_info_event(entry: u32, zone: &Zone) -> SessionEvent {
    if let Some(def) = zone.gameobject(entry) {
        let mut data = [0i32; 24];
        data[0] = def.data0;
        return SessionEvent::GameObjectInfo {
            entry,
            type_id: def.kind,
            display_id: def.display,
            name: def.name.clone(),
            data,
        };
    }
    if let Some((type_id, display_id, name, data0)) = super::gather::book().go_template_info(entry)
    {
        let mut data = [0i32; 24];
        data[0] = data0;
        return SessionEvent::GameObjectInfo {
            entry,
            type_id,
            display_id,
            name,
            data,
        };
    }
    SessionEvent::GameObjectUnknown { entry }
}

/// `SMSG_SPELL_START` for a timed hero cast (e.g. the 3.0 s mining swing cast bar).
pub(super) fn spell_start_event(spell_id: u32, cast_time_ms: u32) -> SessionEvent {
    SessionEvent::SpellStart {
        caster: PLAYER_GUID,
        spell_id,
        cast_flags: 0,
        cast_time_ms,
        target: None,
        ammo_display_id: None,
    }
}

/// `SMSG_CAST_RESULT` (success) and `SMSG_SPELL_GO` for a completed timed hero cast.
/// `go_target` is kept `None` so `benilla-app` does not arm a chest loot-kneel latch while
/// Hearthmoor deposits gathered ore directly into the backpack.
pub(super) fn spell_complete_events(spell_id: u32) -> [SessionEvent; 2] {
    [
        SessionEvent::CastResult {
            spell_id,
            success: true,
            reason: None,
            arg: None,
        },
        SessionEvent::SpellGo {
            caster: PLAYER_GUID,
            spell_id,
            cast_flags: 0x100,
            hits: Vec::new(),
            misses: Vec::new(),
            target: None,
            go_target: None,
            target_mask: 0,
            source: None,
            dest: None,
            ammo_display_id: None,
            item_caster: None,
            unit_caster: PLAYER_GUID,
        },
    ]
}

/// `SMSG_CAST_RESULT` (failure, reason `0x23` `SPELL_FAILED_INTERRUPTED`) to abort an active
/// cast bar cleanly on move, combat/damage, Escape, or death.
pub(super) fn spell_cancel_event(spell_id: u32) -> SessionEvent {
    SessionEvent::CastResult {
        spell_id,
        success: false,
        reason: Some(0x23),
        arg: None,
    }
}

pub(super) fn send_spell_start(link: Option<&OfflineLink>, spell_id: u32, cast_time_ms: u32) {
    if let Some(link) = link {
        let _ = link.events.send(spell_start_event(spell_id, cast_time_ms));
    }
}

pub(super) fn send_spell_complete(link: Option<&OfflineLink>, spell_id: u32) {
    if let Some(link) = link {
        for ev in spell_complete_events(spell_id) {
            let _ = link.events.send(ev);
        }
    }
}

pub(super) fn send_spell_cancel(link: Option<&OfflineLink>, spell_id: u32) {
    if let Some(link) = link {
        let _ = link.events.send(spell_cancel_event(spell_id));
    }
}

pub(super) fn change_events(change: &Change, b: &Belongings, zone: &Zone) -> Vec<SessionEvent> {
    let mut out: Vec<SessionEvent> = change
        .created
        .iter()
        .map(|(_, st)| item_create(*st, zone))
        .collect();
    for st in &change.recounted {
        out.push(SessionEvent::ObjectValues {
            guid: st.guid,
            fields: ObjectFields::from_pairs(&[(f::ITEM_STACK_COUNT, st.count)]),
        });
    }
    out.push(SessionEvent::ObjectValues {
        guid: PLAYER_GUID,
        fields: ObjectFields::from_pairs(&inventory_fields(&b.inv)),
    });
    out.push(SessionEvent::ObjectUpdateEnd);
    out.extend(
        change
            .destroyed
            .iter()
            .map(|g| SessionEvent::ObjectDestroyed(*g)),
    );
    out
}

/// One request applied to the inventory: the rules' verdict.
fn apply(
    cmd: &ClientCommand,
    inv: &mut Inventory,
    zone: &Zone,
    skills: &Skills,
) -> Option<(Result<Change, Refused>, u64, u64)> {
    let defs = &zone.0.item;
    let own = |bag: u8| bag == BAG_PLAYER;
    let guid_at = |inv: &Inventory, slot: u8| inv.get(slot).map_or(0, |s| s.guid);
    let foreign = || Err(Refused::code(inventory::err::NOT_FOUND));
    Some(match *cmd {
        ClientCommand::AutoEquipItem { bag_index, slot } => {
            let g = guid_at(inv, slot);
            let r = if own(bag_index) {
                inv.auto_equip(defs, slot, skills)
            } else {
                foreign()
            };
            (r, g, 0)
        }
        ClientCommand::SwapInvItem { src_slot, dst_slot } => {
            let (g1, g2) = (guid_at(inv, src_slot), guid_at(inv, dst_slot));
            (inv.swap(defs, src_slot, dst_slot, skills), g1, g2)
        }
        ClientCommand::SwapItem {
            dst_bag,
            dst_slot,
            src_bag,
            src_slot,
        } => {
            let (g1, g2) = (guid_at(inv, src_slot), guid_at(inv, dst_slot));
            let r = if own(src_bag) && own(dst_bag) {
                inv.swap(defs, src_slot, dst_slot, skills)
            } else {
                foreign()
            };
            (r, g1, g2)
        }
        ClientCommand::AutoStoreBagItem {
            src_bag,
            src_slot,
            dst_bag,
        } => {
            let g = guid_at(inv, src_slot);
            // The backpack is the player array's own bag; Hearthmoor has no others.
            let r = if own(src_bag) && (own(dst_bag) || dst_bag == 0) {
                inv.auto_store(src_slot)
            } else {
                foreign()
            };
            (r, g, 0)
        }
        ClientCommand::SplitItem {
            src_bag,
            src_slot,
            dst_bag,
            dst_slot,
            count,
        } => {
            let g = guid_at(inv, src_slot);
            let r = if own(src_bag) && own(dst_bag) {
                inv.split(src_slot, dst_slot, u32::from(count))
            } else {
                foreign()
            };
            (r, g, 0)
        }
        ClientCommand::DestroyItem {
            bag_index,
            slot,
            count,
        } => {
            let g = guid_at(inv, slot);
            let r = if own(bag_index) {
                inv.destroy(slot, u32::from(count))
            } else {
                foreign()
            };
            (r, g, 0)
        }
        _ => return None,
    })
}

/// Creates the hero once, then answers what the client sends and pays the items of each quest
/// handed in.
#[allow(clippy::too_many_arguments)]
pub(super) fn serve(
    link: Option<Res<OfflineLink>>,
    zone: Res<Zone>,
    skills: Res<Skills>,
    hero: Res<HeroState>,
    mut b: ResMut<Belongings>,
    mut quests: ResMut<Quests>,
    mut paid: Local<Option<(u32, std::collections::BTreeSet<String>)>>,
    mut chronicle: ResMut<Chronicle>,
    (mut loot, mut shop, mut consume): (
        ResMut<super::loot::LootRequests>,
        ResMut<super::vendor::VendorRequests>,
        ResMut<super::consume::ConsumeRequests>,
    ),
) {
    let Some(link) = link else {
        return;
    };
    let send = |ev: SessionEvent| {
        let _ = link.events.send(ev);
    };
    if !b.entered {
        b.entered = true;
        send(SessionEvent::PlayerName {
            guid: PLAYER_GUID,
            name: b.name.clone(),
            race: u32::from(RACE),
            gender: u32::from(GENDER),
            class: u32::from(CLASS),
        });
        send(SessionEvent::ActivePlayerCreate(PLAYER_GUID));
        send(player_create(&b, &hero, &skills, &zone));
        let items: Vec<Stack> = b.inv.items().map(|(_, s)| s).collect();
        for st in items {
            send(item_create(st, &zone));
        }
        send(SessionEvent::ObjectUpdateEnd);
        // Warm the client's GameObject template cache for local nodes and outdoor stations so
        // hover tooltips and the mining cursor work immediately.
        let mut sent_gos = std::collections::HashSet::new();
        for def in &zone.0.gameobject {
            if sent_gos.insert(def.entry) {
                send(gameobject_info_event(def.entry, &zone));
            }
        }
        for (entry, _, _, _, _) in super::gather::book().all_go_templates() {
            if sent_gos.insert(entry) {
                send(gameobject_info_event(entry, &zone));
            }
        }
        info!(
            "hearthmoor: realm created the hero with {} items",
            b.inv.items().count()
        );
    }
    let mut changed = false;
    for cmd in link.commands.try_iter() {
        match &cmd {
            ClientCommand::ItemQuery { entry, .. } => {
                send(SessionEvent::ItemTemplate {
                    entry: *entry,
                    info: zone.item(*entry).map(|d| {
                        let mut info = d.info();
                        super::consume::enrich_item_info(*entry, &mut info);
                        Box::new(info)
                    }),
                });
                continue;
            }
            ClientCommand::GameObjectQuery { entry, .. } => {
                send(gameobject_info_event(*entry, &zone));
                continue;
            }
            ClientCommand::NameQuery { guid } => {
                let known = *guid == PLAYER_GUID;
                send(SessionEvent::PlayerName {
                    guid: *guid,
                    name: if known { b.name.clone() } else { String::new() },
                    race: u32::from(RACE),
                    gender: u32::from(GENDER),
                    class: u32::from(CLASS),
                });
                continue;
            }
            ClientCommand::Loot { .. }
            | ClientCommand::AutostoreLootItem { .. }
            | ClientCommand::LootMoney
            | ClientCommand::LootRelease { .. } => {
                loot.0.push(cmd.clone());
                continue;
            }
            ClientCommand::BuyItem { .. }
            | ClientCommand::BuyItemInSlot { .. }
            | ClientCommand::SellItem { .. }
            | ClientCommand::RepairItem { .. } => {
                shop.0.push(cmd.clone());
                continue;
            }
            ClientCommand::UseItem { .. } => {
                consume.0.push(cmd.clone());
                continue;
            }
            _ => {}
        }
        let Some((verdict, g1, g2)) = apply(&cmd, &mut b.inv, &zone, &skills) else {
            continue;
        };
        match verdict {
            Ok(change) => {
                for ev in change_events(&change, &b, &zone) {
                    send(ev);
                }
                changed = true;
            }
            Err(r) => {
                debug!("hearthmoor: realm refused {cmd:?}: {}", r.code);
                if let Some(req) = r.required {
                    let item_name = [g1, g2]
                        .into_iter()
                        .filter(|&g| g != 0)
                        .filter_map(|g| b.inv.slot_of(g).and_then(|s| b.inv.get(s)))
                        .filter_map(|st| zone.item(st.entry))
                        .find(|d| inventory::meets_requirement(d, &skills).is_err())
                        .map(|d| d.name.as_str())
                        .unwrap_or("that item");
                    chronicle.say(
                        format!(
                            "Cannot wear {item_name}: needs {} {} (you have {}).",
                            req.skill.name(),
                            req.level,
                            skills.level(req.skill),
                        ),
                        0xE06A5A,
                    );
                }
                send(SessionEvent::InventoryFailure {
                    reason: r.code,
                    required_level: r.required_level,
                    item_guid: g1,
                    item2_guid: g2,
                    bag_slot: BAG_PLAYER,
                });
            }
        }
    }
    // The quests done when the game began were paid in an earlier session.
    let (seen_rev, paid) = paid.get_or_insert_with(|| (quests.rev, quests.done_ids().collect()));
    let mut grants = Vec::new();
    if *seen_rev != quests.rev {
        *seen_rev = quests.rev;
        for id in quests.done_ids().collect::<Vec<_>>() {
            if paid.insert(id.clone()) {
                if let Some(q) = quests.book.quest(&id) {
                    // The turn-in takes what the quest asked for from the pack.
                    let taken = super::quests::take_deliveries(&mut b.inv, q);
                    if !taken.is_empty() {
                        info!(
                            "hearthmoor: quest {id} took {} from the pack",
                            q.objective
                                .iter()
                                .filter(|o| o.delivery().is_some())
                                .map(|o| o.goal())
                                .collect::<Vec<_>>()
                                .join(", ")
                        );
                    }
                    for change in taken {
                        for ev in change_events(&change, &b, &zone) {
                            send(ev);
                        }
                        changed = true;
                    }
                    grants.extend(
                        q.reward
                            .items
                            .iter()
                            .map(|&entry| Grant { entry, count: 1 }),
                    );
                }
            }
        }
    }
    for g in grants {
        let name = zone
            .item(g.entry)
            .map_or_else(|| format!("item {}", g.entry), |d| d.name.clone());
        match b.inv.add(&zone.0.item, g.entry, g.count) {
            Ok(change) => {
                let slot = change.created.first().map(|(s, _)| *s).or_else(|| {
                    change
                        .recounted
                        .first()
                        .and_then(|st| b.inv.slot_of(st.guid))
                });
                for ev in change_events(&change, &b, &zone) {
                    send(ev);
                }
                send(SessionEvent::ItemPushResult(
                    benilla_protocol::messages::ItemPushResult {
                        player_guid: PLAYER_GUID,
                        from_npc: true,
                        created: false,
                        show_in_chat: true,
                        bag_slot: BAG_PLAYER,
                        item_slot: slot.map_or(0, u32::from),
                        item_entry: g.entry,
                        suffix_factor: 0,
                        random_property_id: 0,
                        count: g.count,
                    },
                ));
                chronicle.cue(super::sounds::LOOT);
                chronicle.say(
                    format!("You receive: {name}. Press B to see your pack."),
                    0x7CDB6A,
                );
                changed = true;
            }
            Err(_) => chronicle.say(format!("Your pack is full: {name} was lost."), 0xFF6A5A),
        }
    }
    if changed {
        b.dirty = true;
        b.rev += 1;
    }
    let room = (PACK_FIRST..inventory::SLOTS as u8)
        .filter(|s| b.inv.get(*s).is_none())
        .count() as u32;
    if quests.pack_room != room {
        quests.pack_room = room;
    }
}

/// Keeps the character window's health, level, damage and armor in step with Hearthmoor's.
pub(super) fn sync_stats(
    link: Option<Res<OfflineLink>>,
    zone: Res<Zone>,
    skills: Res<Skills>,
    hero: Res<HeroState>,
    b: Res<Belongings>,
    mut last: Local<Vec<(u16, u32)>>,
) {
    let Some(link) = link else { return };
    if !b.entered {
        return;
    }
    let now = stat_fields(&hero, &skills, &zone, &b.inv);
    if *last == now {
        return;
    }
    *last = now.clone();
    let _ = link.events.send(SessionEvent::ObjectValues {
        guid: PLAYER_GUID,
        fields: ObjectFields::from_pairs(&now),
    });
    let _ = link.events.send(SessionEvent::ObjectUpdateEnd);
}

/// A fresh hero's kit: a human warrior's starting items (`playercreateinfo_item`), worn.
pub(super) fn starting_kit() -> Inventory {
    let mut inv = Inventory::default();
    // Worn Shortsword, Worn Wooden Shield, Recruit's Shirt, Pants and Boots.
    for (slot, entry) in [(15, 25), (16, 2362), (3, 38), (6, 39), (7, 40)] {
        inv.place(slot, entry, 1);
    }
    inv
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_player_array_lists_every_slot_and_the_worn_entries() {
        let inv = starting_kit();
        let pairs = inventory_fields(&inv);
        assert_eq!(pairs.len(), inventory::SLOTS * 2 + usize::from(EQUIP_END));
        let get = |i: u16| pairs.iter().find(|(k, _)| *k == i).map(|(_, v)| *v);
        // The main hand's guid and its visible entry; an empty slot reads zero.
        let sword = inv.get(15).unwrap();
        assert_eq!(get(f::INV_SLOT_HEAD + 30), Some(sword.guid as u32));
        assert_eq!(get(f::INV_SLOT_HEAD + 31), Some((sword.guid >> 32) as u32));
        assert_eq!(get(f::VISIBLE_ITEM_ENTRY + 12 * 15), Some(25));
        assert_eq!(get(f::VISIBLE_ITEM_ENTRY), Some(0));
        let fields = ObjectFields::from_pairs(&pairs);
        assert_eq!(fields.player_visible_item_entry(15), Some(25));
        assert_eq!(fields.player_visible_item_entry(0), None);
    }

    #[test]
    fn requests_for_other_bags_are_refused() {
        let zone = Zone::load_or_empty();
        let skills = Skills::from_save(&super::super::save::SaveFile::default());
        let mut inv = starting_kit();
        let (r, g, _) = apply(
            &ClientCommand::SwapItem {
                dst_bag: 19,
                dst_slot: 0,
                src_bag: BAG_PLAYER,
                src_slot: 15,
            },
            &mut inv,
            &zone,
            &skills,
        )
        .unwrap();
        assert_eq!(r.unwrap_err().code, inventory::err::NOT_FOUND);
        assert_eq!(g, inv.get(15).unwrap().guid);
        assert!(apply(&ClientCommand::AttackStop, &mut inv, &zone, &skills).is_none());
    }

    #[test]
    fn the_roster_seats_the_hero() {
        let r = roster("Recruit");
        assert_eq!(r.pending_pick, Some(PLAYER_GUID));
        assert_eq!(r.chars[0].name, "Recruit");
    }

    #[test]
    fn gameobject_query_answers_from_zone_and_nodes_book() {
        let zone = Zone(
            toml::from_str(
                r#"
name = "Test"
map = 0
start = [0, 0, 0]

[[gameobject]]
entry = 1731
type = 3
display = 310
name = "Copper Vein"
size = 0.5
data0 = 38
"#,
            )
            .unwrap(),
        );
        match gameobject_info_event(1731, &zone) {
            SessionEvent::GameObjectInfo {
                entry,
                type_id,
                display_id,
                name,
                data,
            } => {
                assert_eq!((entry, type_id, display_id, data[0]), (1731, 3, 310, 38));
                assert_eq!(name, "Copper Vein");
            }
            other => panic!("expected GameObjectInfo, got {other:?}"),
        }
        // Outdoor Forge from nodes.toml when absent from zone file.
        match gameobject_info_event(1685, &zone) {
            SessionEvent::GameObjectInfo {
                entry,
                type_id,
                name,
                data,
                ..
            } => {
                assert_eq!((entry, type_id, data[0]), (1685, 8, 3));
                assert_eq!(name, "Forge");
            }
            other => panic!("expected GameObjectInfo for Forge, got {other:?}"),
        }
        assert!(matches!(
            gameobject_info_event(999_999, &zone),
            SessionEvent::GameObjectUnknown { entry: 999_999 }
        ));
    }

    #[test]
    fn mining_cast_events_carry_player_guid_and_spell_id() {
        assert!(matches!(
            spell_start_event(2575, 3000),
            SessionEvent::SpellStart {
                caster: PLAYER_GUID,
                spell_id: 2575,
                cast_time_ms: 3000,
                ..
            }
        ));
        let [res, go] = spell_complete_events(2575);
        assert!(matches!(
            res,
            SessionEvent::CastResult {
                spell_id: 2575,
                success: true,
                reason: None,
                arg: None
            }
        ));
        assert!(matches!(
            go,
            SessionEvent::SpellGo {
                caster: PLAYER_GUID,
                spell_id: 2575,
                go_target: None,
                ..
            }
        ));
        assert!(matches!(
            spell_cancel_event(2575),
            SessionEvent::CastResult {
                spell_id: 2575,
                success: false,
                reason: Some(0x23),
                arg: None
            }
        ));
    }
}
