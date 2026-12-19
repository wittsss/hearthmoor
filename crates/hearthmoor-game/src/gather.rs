//! Gathering nodes (Mining veins, Herbalism herbs), outdoor crafting stations (Forge, Anvil),
//! and the timed gathering cast state machine.
//!
//! All gameplay rules live in `content/nodes.toml` under semantic keys (`"copper_vein"`,
//! `"peacebloom"`, `"mining_pick"`, `"copper_ore"`, `"forge"`, `"anvil"`). WoW 1.12.1 entry,
//! display, lock, spell-focus, and cast-spell ids are isolated in the TOML client-adapter fields
//! and translated at the boundary (`units::spawn_gameobject`, `realm::*`).

use std::collections::BTreeMap;
use std::sync::LazyLock;

use benilla_app::host::OfflineLink;
use benilla_protocol::messages::ItemPushResult;
use benilla_protocol::SessionEvent;
use benilla_world::world_point::WorldPoint;
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use serde::Deserialize;

use super::combat::{HeroState, Target};
use super::data::Zone;
use super::hero::{Hero, MoveOrder};
use super::inventory::{self, Inventory, BAG_PLAYER};
use super::loot::Looting;
use super::npcs::TalkOrder;
use super::realm::{self, Belongings, PLAYER_GUID};
use super::rng::Rng;
use super::skills::Skill;
use super::ui::Chronicle;
use super::units::{self, flat, wow_to_bevy, GameObjectSpec};

const DATA: &str = include_str!("content/nodes.toml");

/// Guid serial namespaces for gathering nodes and crafting stations, apart from creatures/NPCs.
const NODE_SERIAL_BASE: u64 = 0x1000_0000;
const STATION_SERIAL_BASE: u64 = 0x2000_0000;
/// First `spawn_id` of a `[[node_spawn]]` row; the zone file's `go_spawn` ids stay well below.
const NODE_SPAWN_ID_BASE: u32 = 0x0010_0000;

/// Horizontal displacement beyond which a moving hero cancels an active gathering swing, yards.
const MOVE_CANCEL_DIST: f32 = 0.25;
/// Seconds before a refusal line (missing pick, pack full) may repeat in the chronicle.
const REFUSAL_QUIET_S: f32 = 1.0;

fn default_interact_range() -> f32 {
    5.0
}

fn default_chest_type() -> u32 {
    3
}

fn default_focus_type() -> u32 {
    8
}

fn default_scale() -> f32 {
    1.0
}

/// Client-adapter mapping from Hearthmoor's semantic item keys to 1.12.1 `item_template` entries.
#[derive(Deserialize, Debug, Clone, Default)]
#[serde(deny_unknown_fields)]
pub struct ClientAdapter {
    #[serde(default)]
    pub items: BTreeMap<String, u32>,
}

/// One gathering node type from `content/nodes.toml`.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct NodeDef {
    pub key: String,
    pub name: String,
    /// Semantic skill key trained by this node (e.g. `"mining"`, `"herbalism"`).
    pub skill: String,
    /// Semantic item key for the required gathering tool (e.g. `"mining_pick"`), or `None` when
    /// no tool is required (wild herbs).
    #[serde(default)]
    pub tool_item: Option<String>,
    /// Duration of one gathering swing, seconds.
    pub swing_secs: f32,
    /// Semantic item key yielded on completion (e.g. `"copper_ore"`).
    pub yield_item: String,
    pub yield_min: u32,
    pub yield_max: u32,
    /// Seconds before a depleted node returns.
    pub respawn_secs: f32,
    /// Skill XP awarded per item yielded.
    pub xp_per_item: f32,
    /// Maximum horizontal distance from hero to node to gather, yards.
    #[serde(default = "default_interact_range")]
    pub interact_range: f32,
    // WoW 1.12.1 client-adapter fields:
    pub client_go_entry: u32,
    pub client_cast_spell: u32,
    #[serde(default = "default_chest_type")]
    pub client_go_type: u32,
    #[serde(default)]
    pub client_display: u32,
    #[serde(default = "default_scale")]
    pub client_scale: f32,
    #[serde(default)]
    pub client_lock_id: i32,
}

/// Semantic kind of a crafting station.
#[derive(Deserialize, Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum StationKind {
    Forge,
    Anvil,
}

impl StationKind {
    /// Semantic TOML key for this station kind (used by 2b-craft integration).
    #[allow(dead_code)]
    pub fn key(self) -> &'static str {
        match self {
            StationKind::Forge => "forge",
            StationKind::Anvil => "anvil",
        }
    }

    /// Display name for this station kind (used by 2b-craft integration).
    #[allow(dead_code)]
    pub fn name(self) -> &'static str {
        match self {
            StationKind::Forge => "Forge",
            StationKind::Anvil => "Anvil",
        }
    }

    /// Parses a semantic key (`"forge"`, `"anvil"`) into a [`StationKind`] (used by 2b-craft).
    #[allow(dead_code)]
    pub fn from_key(key: &str) -> Option<Self> {
        match key {
            "forge" => Some(StationKind::Forge),
            "anvil" => Some(StationKind::Anvil),
            _ => None,
        }
    }
}

/// One crafting station definition from `content/nodes.toml`.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct StationDef {
    pub key: String,
    pub name: String,
    pub kind: StationKind,
    #[serde(default = "default_interact_range")]
    pub interact_range: f32,
    // WoW 1.12.1 client-adapter fields:
    pub client_go_entry: u32,
    #[serde(default = "default_focus_type")]
    pub client_go_type: u32,
    #[serde(default)]
    pub client_display: u32,
    #[serde(default = "default_scale")]
    pub client_scale: f32,
    #[serde(default)]
    pub client_focus_id: i32,
}

/// Outdoor crafting station placement in WoW coordinates.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct StationSpawnDef {
    pub station: String,
    pub pos: [f32; 3],
    #[serde(default)]
    pub facing: f32,
}

/// A gathering node placement in WoW coordinates, for veins the zone file does not carry.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct NodeSpawnDef {
    pub node: String,
    pub pos: [f32; 3],
    #[serde(default)]
    pub facing: f32,
}

/// All gathering node and crafting station definitions from `content/nodes.toml`.
#[derive(Deserialize, Debug, Clone, Default)]
#[serde(deny_unknown_fields)]
pub struct NodeBook {
    #[serde(default)]
    pub client: ClientAdapter,
    #[serde(default)]
    pub node: Vec<NodeDef>,
    #[serde(default)]
    pub node_spawn: Vec<NodeSpawnDef>,
    #[serde(default)]
    pub station: Vec<StationDef>,
    #[serde(default)]
    pub station_spawn: Vec<StationSpawnDef>,
}

impl NodeBook {
    /// Parses and validates a `nodes.toml` string.
    pub fn parse(src: &str) -> Result<Self, String> {
        let book: Self = toml::from_str(src).map_err(|e| format!("nodes.toml parse error: {e}"))?;
        book.validate()?;
        Ok(book)
    }

    /// Validates all cross-references and value invariants.
    pub fn validate(&self) -> Result<(), String> {
        let mut node_keys = std::collections::HashSet::new();
        for n in &self.node {
            if n.key.is_empty() {
                return Err("node key must not be empty".into());
            }
            if !node_keys.insert(n.key.as_str()) {
                return Err(format!("duplicate node key {:?}", n.key));
            }
            if Skill::from_key(&n.skill).is_none() {
                return Err(format!("node {:?}: unknown skill {:?}", n.key, n.skill));
            }
            if let Some(tool) = &n.tool_item {
                if self.item_entry(tool).is_none_or(|e| e == 0) {
                    return Err(format!(
                        "node {:?}: tool_item {:?} missing in [client.items]",
                        n.key, tool
                    ));
                }
            }
            if self.item_entry(&n.yield_item).is_none_or(|e| e == 0) {
                return Err(format!(
                    "node {:?}: yield_item {:?} missing in [client.items]",
                    n.key, n.yield_item
                ));
            }
            if n.swing_secs <= 0.0 || !n.swing_secs.is_finite() {
                return Err(format!("node {:?}: swing_secs must be positive", n.key));
            }
            if n.yield_min == 0 || n.yield_min > n.yield_max {
                return Err(format!(
                    "node {:?}: invalid yield bounds {}..={}",
                    n.key, n.yield_min, n.yield_max
                ));
            }
            if n.respawn_secs <= 0.0 || !n.respawn_secs.is_finite() {
                return Err(format!("node {:?}: respawn_secs must be positive", n.key));
            }
            if n.xp_per_item < 0.0 || !n.xp_per_item.is_finite() {
                return Err(format!(
                    "node {:?}: xp_per_item must be non-negative",
                    n.key
                ));
            }
            if n.interact_range <= 0.0 || !n.interact_range.is_finite() {
                return Err(format!("node {:?}: interact_range must be positive", n.key));
            }
            if n.client_go_entry == 0 {
                return Err(format!(
                    "node {:?}: client_go_entry must be non-zero",
                    n.key
                ));
            }
            if n.client_cast_spell == 0 {
                return Err(format!(
                    "node {:?}: client_cast_spell must be non-zero",
                    n.key
                ));
            }
        }
        for sp in &self.node_spawn {
            if !node_keys.contains(sp.node.as_str()) {
                return Err(format!("node_spawn references unknown node {:?}", sp.node));
            }
            if sp.pos.iter().any(|c| !c.is_finite()) {
                return Err(format!("node_spawn {:?}: non-finite position", sp.node));
            }
        }
        let mut station_keys = std::collections::HashSet::new();
        for s in &self.station {
            if s.key.is_empty() {
                return Err("station key must not be empty".into());
            }
            if !station_keys.insert(s.key.as_str()) {
                return Err(format!("duplicate station key {:?}", s.key));
            }
            if s.interact_range <= 0.0 || !s.interact_range.is_finite() {
                return Err(format!(
                    "station {:?}: interact_range must be positive",
                    s.key
                ));
            }
            if s.client_go_entry == 0 {
                return Err(format!(
                    "station {:?}: client_go_entry must be non-zero",
                    s.key
                ));
            }
        }
        for sp in &self.station_spawn {
            if !station_keys.contains(sp.station.as_str()) {
                return Err(format!(
                    "station_spawn references unknown station {:?}",
                    sp.station
                ));
            }
        }
        Ok(())
    }

    /// Resolves a semantic item key (e.g. `"mining_pick"`) to its client `item_template` entry.
    pub fn item_entry(&self, key: &str) -> Option<u32> {
        self.client.items.get(key).copied()
    }

    /// Looks up a gathering node definition by semantic key.
    pub fn node(&self, key: &str) -> Option<&NodeDef> {
        self.node.iter().find(|n| n.key == key)
    }

    /// Looks up a crafting station definition by semantic key.
    pub fn station(&self, key: &str) -> Option<&StationDef> {
        self.station.iter().find(|s| s.key == key)
    }

    /// Client template metadata `(go_type, display_id, name, data0)` for `realm.rs` when `Zone`
    /// has no `[[gameobject]]` row for `entry` (e.g. outdoor stations).
    pub(super) fn go_template_info(&self, entry: u32) -> Option<(u32, u32, String, i32)> {
        if let Some(n) = self.node.iter().find(|n| n.client_go_entry == entry) {
            return Some((
                n.client_go_type,
                n.client_display,
                n.name.clone(),
                n.client_lock_id,
            ));
        }
        if let Some(s) = self.station.iter().find(|s| s.client_go_entry == entry) {
            return Some((
                s.client_go_type,
                s.client_display,
                s.name.clone(),
                s.client_focus_id,
            ));
        }
        None
    }

    /// All `(entry, go_type, display_id, name, data0)` templates defined by `nodes.toml`, for
    /// proactive client cache warm-up on world enter.
    pub(super) fn all_go_templates(&self) -> Vec<(u32, u32, u32, String, i32)> {
        let mut out = Vec::with_capacity(self.node.len() + self.station.len());
        for n in &self.node {
            out.push((
                n.client_go_entry,
                n.client_go_type,
                n.client_display,
                n.name.clone(),
                n.client_lock_id,
            ));
        }
        for s in &self.station {
            out.push((
                s.client_go_entry,
                s.client_go_type,
                s.client_display,
                s.name.clone(),
                s.client_focus_id,
            ));
        }
        out
    }
}

static BOOK: LazyLock<NodeBook> = LazyLock::new(|| match NodeBook::parse(DATA) {
    Ok(book) => book,
    Err(e) => {
        error!("hearthmoor: {e}");
        NodeBook::default()
    }
});

/// The built-in gathering node and crafting station book from `content/nodes.toml`.
pub fn book() -> &'static NodeBook {
    &BOOK
}

/// Emitted when a gathering cast finishes and the yielded items are added to the pack.
/// Wire a `MessageReader<GatherEvent>` to award XP to `Skill::from_key(&ev.skill)`.
#[derive(Message, Clone, Debug, PartialEq)]
pub struct GatherEvent {
    pub node_key: String,
    pub skill: String,
    pub item_entry: u32,
    pub count: u32,
    pub xp: f32,
}

/// Emitted when the hero clicks a crafting station and reaches its interaction range.
#[derive(Message, Clone, Debug, PartialEq, Eq)]
pub struct StationClicked {
    pub entity: Entity,
    pub station_key: String,
    pub kind: StationKind,
}

/// World component on a live, harvestable gathering node (e.g. a Copper Vein).
#[derive(Component, Clone, Debug)]
pub struct GatherNode {
    pub key: String,
    pub spawn_id: u32,
    pub wow_pos: [f32; 3],
    pub facing: f32,
    pub rotation: [f32; 4],
    pub interact_range: f32,
    grounded: bool,
}

/// World component on a crafting station (Forge or Anvil).
#[derive(Component, Clone, Debug)]
pub struct CraftingStation {
    pub key: String,
    #[allow(dead_code)]
    pub name: String,
    pub kind: StationKind,
    pub interact_range: f32,
    grounded: bool,
}

/// Whether `hero_pos` is within interaction range (horizontal distance) of any
/// [`CraftingStation`] matching `station_kind` (exposed for 2b-craft integration).
#[allow(dead_code)]
pub fn near_station<'a>(
    hero_pos: Vec3,
    station_kind: StationKind,
    stations: impl IntoIterator<Item = (&'a Transform, &'a CraftingStation)>,
) -> bool {
    stations.into_iter().any(|(tf, st)| {
        st.kind == station_kind && flat(tf.translation - hero_pos).length() <= st.interact_range
    })
}

/// What the hero is walking over to interact with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum WalkGoal {
    Node(Entity),
    Station(Entity),
}

/// An in-progress timed gathering swing (e.g. 3.0 s Copper Vein mining).
#[derive(Clone, Debug)]
pub(super) struct ActiveSwing {
    pub(super) node: Entity,
    pub(super) node_key: String,
    pub(super) spell_id: u32,
    pub(super) elapsed: f32,
    pub(super) duration: f32,
    pub(super) start_pos: Vec3,
    pub(super) last_hp: f32,
}

/// A depleted node waiting for its respawn timer.
#[derive(Clone, Debug)]
pub(super) struct PendingNodeRespawn {
    pub(super) node_key: String,
    pub(super) spawn_id: u32,
    pub(super) wow_pos: [f32; 3],
    pub(super) facing: f32,
    pub(super) rotation: [f32; 4],
    pub(super) left: f32,
}

/// Runtime state for gathering walks, active swings, and depleted node respawns.
#[derive(Resource, Default, Debug)]
pub(super) struct Gathering {
    pub(super) walk_to: Option<WalkGoal>,
    pub(super) swing: Option<ActiveSwing>,
    pub(super) cancel_requested: bool,
    pub(super) respawns: Vec<PendingNodeRespawn>,
    generation: u64,
    quiet_t: f32,
}

impl Gathering {
    /// Player clicked a gathering node: walk into range and begin gathering.
    pub(super) fn click_node(&mut self, entity: Entity) {
        if self.swing.as_ref().is_some_and(|s| s.node == entity) {
            return;
        }
        if self.swing.is_some() {
            self.cancel_requested = true;
        }
        self.walk_to = Some(WalkGoal::Node(entity));
    }

    /// Player clicked a crafting station: walk into range and emit [`StationClicked`].
    pub(super) fn click_station(&mut self, entity: Entity) {
        if self.swing.is_some() {
            self.cancel_requested = true;
        }
        self.walk_to = Some(WalkGoal::Station(entity));
    }

    /// Player issued another move/combat/escape order: abort walk-to-interact and any active swing.
    pub(super) fn cancel_intent(&mut self) {
        self.walk_to = None;
        if self.swing.is_some() {
            self.cancel_requested = true;
        }
    }

    /// Position and interaction range of the current walk-to-interact target, for `hero::drive_hero`.
    #[allow(clippy::type_complexity)]
    pub(super) fn walk_target(
        &self,
        nodes: &Query<(&Transform, &GatherNode), Without<Hero>>,
        stations: &Query<(&Transform, &CraftingStation), Without<Hero>>,
    ) -> Option<(Vec3, f32)> {
        match self.walk_to? {
            WalkGoal::Node(e) => nodes
                .get(e)
                .ok()
                .map(|(tf, n)| (tf.translation, n.interact_range)),
            WalkGoal::Station(e) => stations
                .get(e)
                .ok()
                .map(|(tf, s)| (tf.translation, s.interact_range)),
        }
    }

    /// The node entity currently being mined, so `hero::drive_hero` turns to face it.
    pub(super) fn active_swing_node(&self) -> Option<Entity> {
        self.swing.as_ref().map(|s| s.node)
    }

    fn next_generation(&mut self) -> u64 {
        self.generation += 1;
        self.generation
    }
}

/// Checks whether the hero carries or wears the required tool item (`Belongings.inv.items()`).
pub(super) fn has_tool(inv: &Inventory, tool_entry: u32) -> bool {
    inv.items().any(|(_, st)| st.entry == tool_entry)
}

/// Rolls an inclusive integer yield in `min..=max` using [`Rng`].
pub(super) fn roll_yield(rng: &mut Rng, min: u32, max: u32) -> u32 {
    let lo = min.max(1);
    let hi = max.max(lo);
    let span = hi - lo + 1;
    (lo + (rng.unit() * span as f32).floor() as u32).min(hi)
}

fn spawn_node(
    commands: &mut Commands,
    world: Option<&WorldPoint>,
    zone: &Zone,
    gather: &mut Gathering,
    def: &NodeDef,
    spawn_id: u32,
    wow_pos: [f32; 3],
    facing: f32,
    rotation: [f32; 4],
) -> Entity {
    let tmpl = zone.gameobject(def.client_go_entry);
    let go_type = tmpl.map_or(def.client_go_type, |t| t.kind);
    let display = tmpl.map_or(def.client_display, |t| t.display);
    let scale = tmpl
        .map(|t| t.size)
        .filter(|&s| s > 0.0)
        .unwrap_or(def.client_scale);
    let gen = gather.next_generation();
    let serial = NODE_SERIAL_BASE | ((gen & 0xFFF) << 24) | u64::from(spawn_id & 0x00FF_FFFF);
    let e = units::spawn_gameobject(
        commands,
        world,
        &GameObjectSpec {
            serial,
            entry: def.client_go_entry,
            go_type,
            display,
            scale,
            rotation,
        },
        wow_pos,
        facing,
    );
    commands.entity(e).insert(GatherNode {
        key: def.key.clone(),
        spawn_id,
        wow_pos,
        facing,
        rotation,
        interact_range: def.interact_range,
        grounded: false,
    });
    e
}

fn spawn_station(
    commands: &mut Commands,
    world: Option<&WorldPoint>,
    zone: &Zone,
    def: &StationDef,
    serial_index: u64,
    wow_pos: [f32; 3],
    facing: f32,
    rotation: [f32; 4],
) -> Entity {
    let tmpl = zone.gameobject(def.client_go_entry);
    let go_type = tmpl.map_or(def.client_go_type, |t| t.kind);
    let display = tmpl.map_or(def.client_display, |t| t.display);
    let scale = tmpl
        .map(|t| t.size)
        .filter(|&s| s > 0.0)
        .unwrap_or(def.client_scale);
    let serial = STATION_SERIAL_BASE | serial_index;
    let e = units::spawn_gameobject(
        commands,
        world,
        &GameObjectSpec {
            serial,
            entry: def.client_go_entry,
            go_type,
            display,
            scale,
            rotation,
        },
        wow_pos,
        facing,
    );
    commands.entity(e).insert(CraftingStation {
        key: def.key.clone(),
        name: def.name.clone(),
        kind: def.kind,
        interact_range: def.interact_range,
        grounded: false,
    });
    e
}

/// Spawns gathering nodes from `Zone`'s `go_spawn` entries (gracefully skipping when absent) and
/// outdoor crafting stations from `content/nodes.toml` once the world is open.
pub(super) fn spawn_world_objects(
    mut done: Local<bool>,
    mut commands: Commands,
    world: WorldPoint,
    zone: Res<Zone>,
    mut gather: ResMut<Gathering>,
) {
    if *done {
        return;
    }
    *done = true;
    spawn_world_objects_inner(&mut commands, Some(&world), &zone, &mut gather);
}

fn spawn_world_objects_inner(
    commands: &mut Commands,
    world: Option<&WorldPoint>,
    zone: &Zone,
    gather: &mut Gathering,
) {
    let b = book();
    let mut node_count = 0usize;
    for node_def in &b.node {
        for sp in zone.go_spawns(node_def.client_go_entry) {
            spawn_node(
                commands,
                world,
                zone,
                gather,
                node_def,
                sp.id,
                sp.pos,
                sp.facing,
                sp.rotation,
            );
            node_count += 1;
        }
    }
    // Data-driven placements beside the zone file's own: spawn ids past any the zone file uses.
    for (i, sp) in b.node_spawn.iter().enumerate() {
        let Some(node_def) = b.node(&sp.node) else {
            continue;
        };
        spawn_node(
            commands,
            world,
            zone,
            gather,
            node_def,
            NODE_SPAWN_ID_BASE + i as u32,
            sp.pos,
            sp.facing,
            [0.0; 4],
        );
        node_count += 1;
    }
    let mut station_positions: Vec<Vec3> = Vec::new();
    let mut station_serial = 1u64;
    for sp in &b.station_spawn {
        let Some(st_def) = b.station(&sp.station) else {
            continue;
        };
        spawn_station(
            commands,
            world,
            zone,
            st_def,
            station_serial,
            sp.pos,
            sp.facing,
            [0.0; 4],
        );
        station_positions.push(wow_to_bevy(sp.pos));
        station_serial += 1;
    }
    // Also spawn any zone-exported stations not already covered by outdoor placements.
    for st_def in &b.station {
        for sp in zone.go_spawns(st_def.client_go_entry) {
            let p = wow_to_bevy(sp.pos);
            if station_positions
                .iter()
                .any(|&existing| flat(existing - p).length() < 2.0)
            {
                continue;
            }
            spawn_station(
                commands,
                world,
                zone,
                st_def,
                station_serial,
                sp.pos,
                sp.facing,
                sp.rotation,
            );
            station_positions.push(p);
            station_serial += 1;
        }
    }
    info!(
        "hearthmoor: spawned {} gathering nodes and {} crafting stations",
        node_count,
        station_positions.len()
    );
}

/// Snaps gathering nodes and crafting stations onto streamed terrain once their chunk loads.
pub(super) fn settle_objects(
    world: WorldPoint,
    mut nodes: Query<(&mut Transform, &mut GatherNode)>,
    mut stations: Query<(&mut Transform, &mut CraftingStation), Without<GatherNode>>,
) {
    for (mut tf, mut node) in &mut nodes {
        if !node.grounded {
            if let Some(h) = world.terrain_height_under(tf.translation) {
                tf.translation.y = h;
                node.grounded = true;
            }
        }
    }
    for (mut tf, mut station) in &mut stations {
        if !station.grounded {
            if let Some(h) = world.terrain_height_under(tf.translation) {
                tf.translation.y = h;
                station.grounded = true;
            }
        }
    }
}

/// Advances depleted node respawn timers and spawns fresh nodes when due.
pub(super) fn respawn_nodes(
    time: Res<Time>,
    mut commands: Commands,
    world: WorldPoint,
    zone: Res<Zone>,
    mut gather: ResMut<Gathering>,
) {
    respawn_nodes_inner(
        time.delta_secs(),
        &mut commands,
        Some(&world),
        &zone,
        &mut gather,
    );
}

fn respawn_nodes_inner(
    dt: f32,
    commands: &mut Commands,
    world: Option<&WorldPoint>,
    zone: &Zone,
    gather: &mut Gathering,
) {
    let mut due = Vec::new();
    gather.respawns.retain_mut(|entry| {
        entry.left -= dt;
        if entry.left <= 0.0 {
            due.push(entry.clone());
            false
        } else {
            true
        }
    });
    for entry in due {
        let Some(def) = book().node(&entry.node_key) else {
            continue;
        };
        spawn_node(
            commands,
            world,
            zone,
            gather,
            def,
            entry.spawn_id,
            entry.wow_pos,
            entry.facing,
            entry.rotation,
        );
    }
}

/// External hero states that interrupt a walk-to-interact or active gathering swing, grouped so
/// [`tick_gathering`] stays within Bevy's 16-param system parameter limit.
#[derive(SystemParam)]
pub(super) struct GatherInterrupts<'w> {
    hero_state: Res<'w, HeroState>,
    target: Res<'w, Target>,
    order: Res<'w, MoveOrder>,
    talk: Res<'w, TalkOrder>,
    looting: Res<'w, Looting>,
}

/// Runs the gathering state machine: walk-to-interact arrival, tool checks, 3.0 s mining cast bar
/// progression, cancellation on move/combat/damage/death, item deposit, node depletion, and
/// [`GatherEvent`] / [`StationClicked`] emission.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(super) fn tick_gathering(
    time: Res<Time>,
    mut commands: Commands,
    zone: Res<Zone>,
    link: Option<Res<OfflineLink>>,
    interrupts: GatherInterrupts,
    mut rng: ResMut<Rng>,
    mut belongings: ResMut<Belongings>,
    mut gather: ResMut<Gathering>,
    mut chronicle: ResMut<Chronicle>,
    mut gather_events: MessageWriter<GatherEvent>,
    mut station_events: MessageWriter<StationClicked>,
    hero: Query<&Transform, With<Hero>>,
    nodes: Query<(&Transform, &GatherNode), Without<Hero>>,
    stations: Query<(&Transform, &CraftingStation), Without<Hero>>,
) {
    let dt = time.delta_secs();
    gather.quiet_t = (gather.quiet_t - dt).max(0.0);

    let hero_pos = hero.single().ok().map(|t| t.translation);
    let busy_elsewhere = interrupts.hero_state.dead()
        || interrupts.target.attacking
        || interrupts.order.0.is_some()
        || interrupts.talk.0.is_some()
        || interrupts.looting.walk_to.is_some();

    if busy_elsewhere {
        gather.walk_to = None;
    }

    // 1. Advance or cancel an active timed swing.
    if let Some(swing_snapshot) = gather.swing.clone() {
        let node_ok = nodes.get(swing_snapshot.node).ok();
        let took_damage = interrupts.hero_state.hp < swing_snapshot.last_hp - 1e-3;
        let moved =
            hero_pos.is_none_or(|p| flat(p - swing_snapshot.start_pos).length() > MOVE_CANCEL_DIST);
        let out_of_range = match (hero_pos, node_ok) {
            (Some(hp), Some((ntf, n))) => {
                flat(ntf.translation - hp).length() > n.interact_range + 0.5
            }
            _ => true,
        };

        let cancelled =
            gather.cancel_requested || busy_elsewhere || took_damage || moved || out_of_range;
        if cancelled {
            let swing = gather.swing.take().expect("swing present");
            gather.cancel_requested = false;
            realm::send_spell_cancel(link.as_deref(), swing.spell_id);
            if took_damage || interrupts.target.attacking || interrupts.hero_state.dead() {
                let what = if book()
                    .node(&swing.node_key)
                    .is_some_and(|d| d.skill == "mining")
                {
                    "Mining"
                } else {
                    "Gathering"
                };
                chronicle.say(format!("{what} interrupted."), 0xFF6A5A);
            }
            return;
        }

        let completed = if let Some(swing) = gather.swing.as_mut() {
            swing.last_hp = interrupts.hero_state.hp;
            swing.elapsed += dt;
            swing.elapsed >= swing.duration
        } else {
            false
        };

        if completed {
            let swing = gather.swing.take().expect("swing present");
            complete_swing(
                &mut commands,
                &zone,
                link.as_deref(),
                &mut rng,
                &mut belongings,
                &mut gather,
                &mut chronicle,
                &mut gather_events,
                &nodes,
                swing,
            );
        }
        return;
    }

    gather.cancel_requested = false;

    // 2. Arrival check for walk-to-interact targets (node or station).
    if busy_elsewhere {
        return;
    }
    let Some(me) = hero_pos else {
        return;
    };
    let Some(goal) = gather.walk_to else {
        return;
    };

    match goal {
        WalkGoal::Node(node_e) => {
            let Ok((node_tf, node)) = nodes.get(node_e) else {
                gather.walk_to = None;
                return;
            };
            if flat(node_tf.translation - me).length() > node.interact_range {
                return;
            }
            gather.walk_to = None;
            let Some(def) = book().node(&node.key) else {
                return;
            };
            if let Some(tool_key) = &def.tool_item {
                let Some(tool_entry) = book().item_entry(tool_key) else {
                    return;
                };
                if !has_tool(&belongings.inv, tool_entry) {
                    if gather.quiet_t <= 0.0 {
                        gather.quiet_t = REFUSAL_QUIET_S;
                        let tool_name = zone
                            .item(tool_entry)
                            .map_or(tool_key.as_str(), |d| d.name.as_str());
                        chronicle.say(format!("Requires a {tool_name}."), 0xFF6A5A);
                    }
                    return;
                }
            }
            let cast_time_ms = (def.swing_secs * 1000.0).round() as u32;
            realm::send_spell_start(link.as_deref(), def.client_cast_spell, cast_time_ms);
            gather.swing = Some(ActiveSwing {
                node: node_e,
                node_key: node.key.clone(),
                spell_id: def.client_cast_spell,
                elapsed: 0.0,
                duration: def.swing_secs,
                start_pos: me,
                last_hp: interrupts.hero_state.hp,
            });
        }
        WalkGoal::Station(station_e) => {
            let Ok((st_tf, st)) = stations.get(station_e) else {
                gather.walk_to = None;
                return;
            };
            if flat(st_tf.translation - me).length() > st.interact_range {
                return;
            }
            gather.walk_to = None;
            station_events.write(StationClicked {
                entity: station_e,
                station_key: st.key.clone(),
                kind: st.kind,
            });
        }
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn complete_swing(
    commands: &mut Commands,
    zone: &Zone,
    link: Option<&OfflineLink>,
    rng: &mut Rng,
    belongings: &mut Belongings,
    gather: &mut Gathering,
    chronicle: &mut Chronicle,
    gather_events: &mut MessageWriter<GatherEvent>,
    nodes: &Query<(&Transform, &GatherNode), Without<Hero>>,
    swing: ActiveSwing,
) {
    let Ok((_, node)) = nodes.get(swing.node) else {
        realm::send_spell_cancel(link, swing.spell_id);
        return;
    };
    let Some(def) = book().node(&swing.node_key) else {
        realm::send_spell_cancel(link, swing.spell_id);
        return;
    };
    let Some(item_entry) = book().item_entry(&def.yield_item) else {
        realm::send_spell_cancel(link, swing.spell_id);
        return;
    };

    let count = roll_yield(rng, def.yield_min, def.yield_max);
    let item_name = zone
        .item(item_entry)
        .map_or_else(|| format!("item {item_entry}"), |d| d.name.clone());

    match belongings.inv.add(&zone.0.item, item_entry, count) {
        Ok(change) => {
            let slot = change.created.first().map(|(s, _)| *s).or_else(|| {
                change
                    .recounted
                    .first()
                    .and_then(|st| belongings.inv.slot_of(st.guid))
            });
            if let Some(link) = link {
                for ev in realm::change_events(&change, belongings, zone) {
                    let _ = link.events.send(ev);
                }
                let _ = link
                    .events
                    .send(SessionEvent::ItemPushResult(ItemPushResult {
                        player_guid: PLAYER_GUID,
                        from_npc: false,
                        created: false,
                        show_in_chat: true,
                        bag_slot: BAG_PLAYER,
                        item_slot: slot.map_or(0, u32::from),
                        item_entry,
                        suffix_factor: 0,
                        random_property_id: 0,
                        count,
                    }));
            }
            belongings.dirty = true;
            belongings.rev += 1;

            realm::send_spell_complete(link, swing.spell_id);

            // Deplete the node and queue its 60 s respawn.
            gather.respawns.push(PendingNodeRespawn {
                node_key: node.key.clone(),
                spawn_id: node.spawn_id,
                wow_pos: node.wow_pos,
                facing: node.facing,
                rotation: node.rotation,
                left: def.respawn_secs,
            });
            commands.entity(swing.node).despawn();

            let xp = def.xp_per_item * count as f32;
            gather_events.write(GatherEvent {
                node_key: def.key.clone(),
                skill: def.skill.clone(),
                item_entry,
                count,
                xp,
            });

            let what = if count > 1 {
                format!("{item_name} x{count}")
            } else {
                item_name
            };
            let verb = if def.skill == "mining" {
                "mine"
            } else {
                "gather"
            };
            chronicle.cue(super::sounds::LOOT);
            chronicle.say(format!("You {verb} {what}."), 0x7CDB6A);
        }
        Err(refused) => {
            realm::send_spell_cancel(link, swing.spell_id);
            if refused.code == inventory::err::INVENTORY_FULL {
                let verb = if def.skill == "mining" {
                    "mine"
                } else {
                    "gather"
                };
                chronicle.say(
                    format!("Your pack is full: cannot {verb} {item_name}."),
                    0xFF6A5A,
                );
            } else {
                chronicle.say(
                    format!("Cannot store {item_name}: item missing from zone data."),
                    0xFF6A5A,
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::ZoneFile;
    use bevy::ecs::system::RunSystemOnce;
    use std::time::Duration;

    fn test_zone_with_ore_and_vein() -> Zone {
        let toml = r#"
name = "Northshire Valley"
map = 0
start = [-8949.95, -132.49, 83.53]

[[item]]
entry = 2901
name = "Mining Pick"
class = 2
subclass = 14
display = 3741
quality = 1
inventory_type = 13
stackable = 1

[[item]]
entry = 2770
name = "Copper Ore"
class = 7
subclass = 7
display = 4681
quality = 1
inventory_type = 0
stackable = 20

[[item]]
entry = 6070
name = "Wolfskin Bracers"
class = 4
subclass = 2
display = 1
quality = 1
inventory_type = 9
stackable = 1

[[gameobject]]
entry = 1731
type = 3
display = 310
name = "Copper Vein"
size = 0.5
data0 = 38

[[go_spawn]]
id = 26722
entry = 1731
pos = [-9074.68, 25.989, 97.504]
facing = 0.646
rotation = [0, 0, 0.317, 0.948]
respawn_s = 300
"#;
        Zone(toml::from_str::<ZoneFile>(toml).expect("test zone parses"))
    }

    fn setup_test_app(zone: Zone, with_pick: bool, seed: u64) -> App {
        let mut app = App::new();
        app.insert_resource(zone);
        app.insert_resource(Time::<()>::default());
        app.insert_resource(Rng::seeded(seed));
        app.init_resource::<HeroState>();
        app.init_resource::<Target>();
        app.init_resource::<MoveOrder>();
        app.init_resource::<TalkOrder>();
        app.init_resource::<Looting>();
        app.init_resource::<Gathering>();
        app.init_resource::<Chronicle>();
        let mut inv = Inventory::default();
        if with_pick {
            inv.place(inventory::PACK_FIRST, 2901, 1);
        }
        app.insert_resource(Belongings::new(inv, "Recruit".into(), 0));
        app.add_message::<GatherEvent>();
        app.add_message::<StationClicked>();
        app
    }

    fn tick_once(app: &mut App, secs: f32) {
        app.world_mut()
            .resource_mut::<Time<()>>()
            .advance_by(Duration::from_secs_f32(secs));
        let _ = app.world_mut().run_system_once(tick_gathering);
    }

    #[test]
    fn nodes_toml_validates_cleanly() {
        let parsed = NodeBook::parse(DATA).expect("content/nodes.toml must validate");
        assert_eq!(parsed.item_entry("mining_pick"), Some(2901));
        assert_eq!(parsed.item_entry("copper_ore"), Some(2770));
        assert_eq!(parsed.item_entry("peacebloom"), Some(2447));
        assert_eq!(parsed.item_entry("silverleaf"), Some(765));
        assert_eq!(parsed.item_entry("earthroot"), Some(2449));

        let vein = parsed.node("copper_vein").expect("copper_vein defined");
        assert_eq!(vein.skill, "mining");
        assert_eq!(vein.tool_item.as_deref(), Some("mining_pick"));
        assert_eq!(vein.yield_item, "copper_ore");
        assert!((vein.swing_secs - 3.0).abs() < 1e-6);
        assert_eq!((vein.yield_min, vein.yield_max), (1, 2));
        assert!((vein.respawn_secs - 60.0).abs() < 1e-6);
        assert!((vein.xp_per_item - 17.5).abs() < 1e-6);
        assert_eq!(vein.client_go_entry, 1731);
        assert_eq!(vein.client_cast_spell, 2575);

        for (key, item, entry, display, lock, bounds) in [
            ("peacebloom", "peacebloom", 1618, 269, 29, (1, 1)),
            ("silverleaf", "silverleaf", 1617, 270, 29, (1, 1)),
            ("earthroot", "earthroot", 1619, 414, 30, (1, 2)),
        ] {
            let herb = parsed.node(key).expect(key);
            assert_eq!(herb.skill, "herbalism");
            assert_eq!(herb.tool_item, None, "{key} requires no tool");
            assert_eq!(herb.yield_item, item);
            assert!((herb.swing_secs - 2.0).abs() < 1e-6);
            assert_eq!((herb.yield_min, herb.yield_max), bounds);
            assert!((herb.respawn_secs - 60.0).abs() < 1e-6);
            assert!(herb.xp_per_item > 0.0);
            assert_eq!(herb.client_go_entry, entry);
            assert_eq!(herb.client_display, display);
            assert_eq!(herb.client_lock_id, lock);
            assert_eq!(herb.client_cast_spell, 2366);
        }

        let forge = parsed.station("forge").expect("forge defined");
        let anvil = parsed.station("anvil").expect("anvil defined");
        assert_eq!(forge.kind, StationKind::Forge);
        assert_eq!(anvil.kind, StationKind::Anvil);
        assert!(forge.interact_range >= 4.0 && anvil.interact_range >= 4.0);
        assert!(parsed.station_spawn.iter().any(|s| s.station == "forge"));
        assert!(parsed.station_spawn.iter().any(|s| s.station == "anvil"));
    }

    #[test]
    fn node_spawns_name_a_known_node_and_sit_inside_northshire() {
        let parsed = NodeBook::parse(DATA).expect("content/nodes.toml must validate");
        assert!(
            parsed.node_spawn.len() >= 6,
            "veins along the quest path: {}",
            parsed.node_spawn.len()
        );
        for sp in &parsed.node_spawn {
            assert!(parsed.node(&sp.node).is_some(), "{sp:?}");
            // Northshire Valley's WoW x/y box (the zone file's creatures stand inside it).
            assert!((-9160.0..-8560.0).contains(&sp.pos[0]), "{sp:?}");
            assert!((-470.0..40.0).contains(&sp.pos[1]), "{sp:?}");
        }
        let mut bad = parsed.clone();
        bad.node_spawn.push(NodeSpawnDef {
            node: "mithril_vein".into(),
            pos: [0.0; 3],
            facing: 0.0,
        });
        assert!(bad
            .validate()
            .unwrap_err()
            .contains("unknown node \"mithril_vein\""));
    }

    #[test]
    fn pick_is_required_to_mine() {
        let mut app = setup_test_app(test_zone_with_ore_and_vein(), false, 42);
        let node_pos = Vec3::new(10.0, 0.0, 10.0);
        app.world_mut()
            .spawn((Hero, Transform::from_translation(node_pos + Vec3::X * 2.0)));
        let node = app
            .world_mut()
            .spawn((
                GatherNode {
                    key: "copper_vein".into(),
                    spawn_id: 26722,
                    wow_pos: [-9074.68, 25.989, 97.504],
                    facing: 0.0,
                    rotation: [0.0; 4],
                    interact_range: 5.0,
                    grounded: true,
                },
                Transform::from_translation(node_pos),
            ))
            .id();

        app.world_mut().resource_mut::<Gathering>().click_node(node);
        tick_once(&mut app, 0.1);

        let g = app.world().resource::<Gathering>();
        assert!(g.swing.is_none(), "must not start mining without a pick");
        assert!(g.walk_to.is_none());
        let said = app.world().resource::<Chronicle>().said();
        assert!(
            said.iter().any(|line| line.contains("Mining Pick")),
            "expected pick-required refusal, got {said:?}"
        );
    }

    #[test]
    fn three_second_swing_completes_adds_ore_emits_xp_and_depletes_node() {
        let mut app = setup_test_app(test_zone_with_ore_and_vein(), true, 17);
        let node_pos = Vec3::new(10.0, 0.0, 10.0);
        app.world_mut()
            .spawn((Hero, Transform::from_translation(node_pos + Vec3::X * 2.0)));
        let node = app
            .world_mut()
            .spawn((
                GatherNode {
                    key: "copper_vein".into(),
                    spawn_id: 26722,
                    wow_pos: [-9074.68, 25.989, 97.504],
                    facing: 0.646,
                    rotation: [0.0, 0.0, 0.317, 0.948],
                    interact_range: 5.0,
                    grounded: true,
                },
                Transform::from_translation(node_pos),
            ))
            .id();

        // Click node in range -> starts 3.0 s swing.
        app.world_mut().resource_mut::<Gathering>().click_node(node);
        tick_once(&mut app, 0.016);
        assert!(app.world().resource::<Gathering>().swing.is_some());

        // Advance 2.9 s -> still swinging, not yet complete.
        tick_once(&mut app, 2.9);
        assert!(app.world().resource::<Gathering>().swing.is_some());
        assert!(app.world().get_entity(node).is_ok());

        // Advance past 3.0 s -> completes!
        tick_once(&mut app, 0.2);
        let g = app.world().resource::<Gathering>();
        assert!(g.swing.is_none());
        assert_eq!(g.respawns.len(), 1);
        assert!((g.respawns[0].left - 60.0).abs() < 1e-4);
        assert!(
            app.world().get_entity(node).is_err(),
            "depleted node should be despawned"
        );

        // Verify ore added to pack and GatherEvent emitted with 17.5 * count XP.
        let ore_count: u32 = app
            .world()
            .resource::<Belongings>()
            .inv
            .items()
            .filter(|(_, st)| st.entry == 2770)
            .map(|(_, st)| st.count)
            .sum();
        assert!(
            (1..=2).contains(&ore_count),
            "expected 1..=2 ore, got {ore_count}"
        );

        let messages = app.world().resource::<Messages<GatherEvent>>();
        let mut reader = messages.get_cursor();
        let events: Vec<&GatherEvent> = reader.read(messages).collect();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].node_key, "copper_vein");
        assert_eq!(events[0].skill, "mining");
        assert_eq!(events[0].item_entry, 2770);
        assert_eq!(events[0].count, ore_count);
        assert!((events[0].xp - 17.5 * ore_count as f32).abs() < 1e-5);
    }

    #[test]
    fn swing_cancels_cleanly_on_move_and_on_damage() {
        // Case 1: cancellation on move.
        let mut app = setup_test_app(test_zone_with_ore_and_vein(), true, 99);
        let node_pos = Vec3::new(0.0, 0.0, 0.0);
        let hero_e = app
            .world_mut()
            .spawn((Hero, Transform::from_translation(Vec3::new(2.0, 0.0, 0.0))))
            .id();
        let node = app
            .world_mut()
            .spawn((
                GatherNode {
                    key: "copper_vein".into(),
                    spawn_id: 26722,
                    wow_pos: [0.0, 0.0, 0.0],
                    facing: 0.0,
                    rotation: [0.0; 4],
                    interact_range: 5.0,
                    grounded: true,
                },
                Transform::from_translation(node_pos),
            ))
            .id();

        app.world_mut().resource_mut::<Gathering>().click_node(node);
        tick_once(&mut app, 0.016);
        assert!(app.world().resource::<Gathering>().swing.is_some());

        // Move hero 1 yard away -> cancels swing, node stays intact.
        app.world_mut()
            .get_mut::<Transform>(hero_e)
            .unwrap()
            .translation
            .x += 1.0;
        tick_once(&mut app, 0.1);
        assert!(app.world().resource::<Gathering>().swing.is_none());
        assert!(app.world().get_entity(node).is_ok());

        // Case 2: cancellation on taking damage.
        app.world_mut().resource_mut::<Gathering>().click_node(node);
        tick_once(&mut app, 0.016);
        assert!(app.world().resource::<Gathering>().swing.is_some());

        app.world_mut().resource_mut::<HeroState>().hp -= 12.0;
        tick_once(&mut app, 0.1);
        assert!(app.world().resource::<Gathering>().swing.is_none());
        assert!(app.world().get_entity(node).is_ok());
        assert!(app
            .world()
            .resource::<Chronicle>()
            .said()
            .iter()
            .any(|l| l.contains("interrupted")));
    }

    #[test]
    fn ore_yield_stays_within_one_to_two_bounds() {
        let mut rng = Rng::seeded(12345);
        let mut saw_one = false;
        let mut saw_two = false;
        for _ in 0..200 {
            let n = roll_yield(&mut rng, 1, 2);
            assert!((1..=2).contains(&n), "out of bounds yield: {n}");
            if n == 1 {
                saw_one = true;
            }
            if n == 2 {
                saw_two = true;
            }
        }
        assert!(saw_one && saw_two, "both 1 and 2 should occur across rolls");
    }

    #[test]
    fn full_pack_refuses_cleanly_without_depleting_node() {
        let mut app = setup_test_app(test_zone_with_ore_and_vein(), true, 7);
        // Fill the remaining 15 backpack slots with non-stackable bracers (entry 6070).
        {
            let zone = app.world().resource::<Zone>().0.item.clone();
            let mut b = app.world_mut().resource_mut::<Belongings>();
            for _ in 0..15 {
                b.inv.add(&zone, 6070, 1).expect("slot fits");
            }
        }
        let node_pos = Vec3::new(0.0, 0.0, 0.0);
        app.world_mut()
            .spawn((Hero, Transform::from_translation(Vec3::new(1.5, 0.0, 0.0))));
        let node = app
            .world_mut()
            .spawn((
                GatherNode {
                    key: "copper_vein".into(),
                    spawn_id: 26722,
                    wow_pos: [0.0, 0.0, 0.0],
                    facing: 0.0,
                    rotation: [0.0; 4],
                    interact_range: 5.0,
                    grounded: true,
                },
                Transform::from_translation(node_pos),
            ))
            .id();

        app.world_mut().resource_mut::<Gathering>().click_node(node);
        tick_once(&mut app, 0.016);
        tick_once(&mut app, 3.1);

        assert!(app.world().resource::<Gathering>().swing.is_none());
        assert!(
            app.world().get_entity(node).is_ok(),
            "node must NOT deplete when pack is full"
        );
        assert!(app.world().resource::<Gathering>().respawns.is_empty());
        let messages = app.world().resource::<Messages<GatherEvent>>();
        let mut reader = messages.get_cursor();
        assert_eq!(reader.read(messages).count(), 0);
        assert!(app
            .world()
            .resource::<Chronicle>()
            .said()
            .iter()
            .any(|l| l.contains("pack is full")));
    }

    #[test]
    fn depleted_node_respawns_after_sixty_seconds() {
        let mut app = setup_test_app(test_zone_with_ore_and_vein(), true, 5);
        app.world_mut()
            .resource_mut::<Gathering>()
            .respawns
            .push(PendingNodeRespawn {
                node_key: "copper_vein".into(),
                spawn_id: 26722,
                wow_pos: [-9074.68, 25.989, 97.504],
                facing: 0.646,
                rotation: [0.0, 0.0, 0.317, 0.948],
                left: 60.0,
            });

        let step = |world: &mut World, dt: f32| {
            let _ = world.run_system_once(
                move |mut commands: Commands, zone: Res<Zone>, mut gather: ResMut<Gathering>| {
                    respawn_nodes_inner(dt, &mut commands, None, &zone, &mut gather);
                },
            );
        };

        step(app.world_mut(), 59.5);
        assert_eq!(
            app.world_mut()
                .query::<&GatherNode>()
                .iter(app.world())
                .count(),
            0,
            "node must stay depleted before 60 s"
        );

        step(app.world_mut(), 0.6);
        let nodes: Vec<&GatherNode> = app
            .world_mut()
            .query::<&GatherNode>()
            .iter(app.world())
            .collect();
        assert_eq!(nodes.len(), 1, "node must respawn at 60 s");
        assert_eq!(nodes[0].key, "copper_vein");
        assert_eq!(nodes[0].spawn_id, 26722);
        assert!(app.world().resource::<Gathering>().respawns.is_empty());
    }

    #[test]
    fn station_proximity_and_station_clicked_work() {
        let forge_tf = Transform::from_translation(Vec3::new(10.0, 0.0, 10.0));
        let forge = CraftingStation {
            key: "forge".into(),
            name: "Forge".into(),
            kind: StationKind::Forge,
            interact_range: 5.0,
            grounded: true,
        };
        let anvil_tf = Transform::from_translation(Vec3::new(20.0, 0.0, 10.0));
        let anvil = CraftingStation {
            key: "anvil".into(),
            name: "Anvil".into(),
            kind: StationKind::Anvil,
            interact_range: 5.0,
            grounded: true,
        };
        let list = [(&forge_tf, &forge), (&anvil_tf, &anvil)];

        assert!(near_station(
            Vec3::new(13.0, 5.0, 10.0),
            StationKind::Forge,
            list
        ));
        assert!(!near_station(
            Vec3::new(13.0, 0.0, 10.0),
            StationKind::Anvil,
            list
        ));
        assert!(near_station(
            Vec3::new(24.9, 0.0, 10.0),
            StationKind::Anvil,
            list
        ));
        assert!(!near_station(
            Vec3::new(25.1, 0.0, 10.0),
            StationKind::Anvil,
            list
        ));

        // Clicking and arriving at a station emits StationClicked.
        let mut app = setup_test_app(test_zone_with_ore_and_vein(), false, 1);
        app.world_mut().spawn((
            Hero,
            Transform::from_translation(Vec3::new(12.0, 0.0, 10.0)),
        ));
        let station_e = app.world_mut().spawn((forge, forge_tf)).id();
        app.world_mut()
            .resource_mut::<Gathering>()
            .click_station(station_e);
        tick_once(&mut app, 0.016);

        let messages = app.world().resource::<Messages<StationClicked>>();
        let mut reader = messages.get_cursor();
        let clicked: Vec<&StationClicked> = reader.read(messages).collect();
        assert_eq!(clicked.len(), 1);
        assert_eq!(clicked[0].entity, station_e);
        assert_eq!(clicked[0].station_key, "forge");
        assert_eq!(clicked[0].kind, StationKind::Forge);
        assert_eq!(
            StationKind::from_key(StationKind::Forge.key()),
            Some(StationKind::Forge)
        );
        assert_eq!(
            StationKind::from_key(StationKind::Anvil.key()),
            Some(StationKind::Anvil)
        );
        assert_eq!(StationKind::Forge.name(), "Forge");
        assert_eq!(StationKind::Anvil.name(), "Anvil");
        assert_eq!(StationKind::from_key("unknown"), None);
    }

    #[test]
    fn spawning_handles_empty_zone_gracefully_and_still_places_outdoor_stations_and_veins() {
        let empty = Zone(ZoneFile {
            name: "Empty".into(),
            map: 0,
            start: [0.0; 3],
            creature: Vec::new(),
            spawn: Vec::new(),
            npc: Vec::new(),
            item: Vec::new(),
            loot: Vec::new(),
            vendor: Vec::new(),
            gameobject: Vec::new(),
            go_spawn: Vec::new(),
        });
        let mut app = setup_test_app(empty, false, 1);
        let _ = app.world_mut().run_system_once(
            |mut commands: Commands, zone: Res<Zone>, mut gather: ResMut<Gathering>| {
                spawn_world_objects_inner(&mut commands, None, &zone, &mut gather);
            },
        );
        // No `go_spawn` rows to place, so the veins are the data-driven `[[node_spawn]]` ones.
        assert_eq!(
            app.world_mut()
                .query::<&GatherNode>()
                .iter(app.world())
                .count(),
            book().node_spawn.len()
        );
        let stations: Vec<StationKind> = app
            .world_mut()
            .query::<&CraftingStation>()
            .iter(app.world())
            .map(|s| s.kind)
            .collect();
        assert!(stations.contains(&StationKind::Forge));
        assert!(stations.contains(&StationKind::Anvil));
    }

    fn test_zone_with_herbs() -> Zone {
        let toml = r#"
name = "Northshire Valley"
map = 0
start = [-8949.95, -132.49, 83.53]

[[item]]
entry = 2447
name = "Peacebloom"
class = 7
subclass = 0
display = 7396
quality = 1
inventory_type = 0
stackable = 20

[[item]]
entry = 765
name = "Silverleaf"
class = 7
subclass = 0
display = 18088
quality = 1
inventory_type = 0
stackable = 20

[[item]]
entry = 2449
name = "Earthroot"
class = 7
subclass = 0
display = 1464
quality = 1
inventory_type = 0
stackable = 20

[[gameobject]]
entry = 1618
type = 3
display = 269
name = "Peacebloom"
size = 0.5
data0 = 29

[[gameobject]]
entry = 1619
type = 3
display = 414
name = "Earthroot"
size = 0.4
data0 = 30
"#;
        Zone(toml::from_str::<ZoneFile>(toml).expect("herb test zone parses"))
    }

    #[test]
    fn herbs_gather_without_any_tool_and_emit_herbalism_xp() {
        let mut app = setup_test_app(test_zone_with_herbs(), false, 42);
        let node_pos = Vec3::new(10.0, 0.0, 10.0);
        app.world_mut()
            .spawn((Hero, Transform::from_translation(node_pos + Vec3::X * 2.0)));

        // Peacebloom: 2.0 s gather, always yields 1, no tool needed.
        let peacebloom = app
            .world_mut()
            .spawn((
                GatherNode {
                    key: "peacebloom".into(),
                    spawn_id: 1,
                    wow_pos: [-8922.0, -68.0, 88.8],
                    facing: 0.0,
                    rotation: [0.0; 4],
                    interact_range: 5.0,
                    grounded: true,
                },
                Transform::from_translation(node_pos),
            ))
            .id();

        app.world_mut()
            .resource_mut::<Gathering>()
            .click_node(peacebloom);
        tick_once(&mut app, 0.016);
        assert!(
            app.world().resource::<Gathering>().swing.is_some(),
            "herbs must start gathering with an empty pack (no tool)"
        );
        tick_once(&mut app, 1.9);
        assert!(
            app.world().resource::<Gathering>().swing.is_some(),
            "2.0 s cast must not finish at 1.9 s"
        );
        tick_once(&mut app, 0.2);
        assert!(app.world().resource::<Gathering>().swing.is_none());
        assert!(app.world().get_entity(peacebloom).is_err());

        // Earthroot: 2.0 s gather, yields 1..=2, no tool needed.
        let earthroot = app
            .world_mut()
            .spawn((
                GatherNode {
                    key: "earthroot".into(),
                    spawn_id: 2,
                    wow_pos: [-8754.0, -170.0, 85.0],
                    facing: 0.0,
                    rotation: [0.0; 4],
                    interact_range: 5.0,
                    grounded: true,
                },
                Transform::from_translation(node_pos),
            ))
            .id();

        app.world_mut()
            .resource_mut::<Gathering>()
            .click_node(earthroot);
        tick_once(&mut app, 0.016);
        tick_once(&mut app, 2.1);
        assert!(app.world().resource::<Gathering>().swing.is_none());
        assert!(app.world().get_entity(earthroot).is_err());

        let pb_xp = book().node("peacebloom").unwrap().xp_per_item;
        let er_xp = book().node("earthroot").unwrap().xp_per_item;
        let inv = &app.world().resource::<Belongings>().inv;
        assert_eq!(inv.count_of(2447), 1);
        let er_count = inv.count_of(2449);
        assert!((1..=2).contains(&er_count), "earthroot count {er_count}");

        let messages = app.world().resource::<Messages<GatherEvent>>();
        let mut reader = messages.get_cursor();
        let events: Vec<&GatherEvent> = reader.read(messages).collect();
        assert_eq!(events.len(), 2);
        assert_eq!(events[0].node_key, "peacebloom");
        assert_eq!(events[0].skill, "herbalism");
        assert_eq!(events[0].item_entry, 2447);
        assert_eq!(events[0].count, 1);
        assert!((events[0].xp - pb_xp).abs() < 1e-5);

        assert_eq!(events[1].node_key, "earthroot");
        assert_eq!(events[1].skill, "herbalism");
        assert_eq!(events[1].item_entry, 2449);
        assert_eq!(events[1].count, er_count);
        assert!((events[1].xp - er_xp * er_count as f32).abs() < 1e-5);
    }

    #[test]
    fn node_validation_rejects_unknown_skill_and_allows_optional_tool() {
        let mut parsed = NodeBook::parse(DATA).expect("nodes.toml valid");
        parsed.node[0].skill = "fishing".into();
        assert!(parsed
            .validate()
            .unwrap_err()
            .contains("unknown skill \"fishing\""));
    }

    #[test]
    fn client_dbc_matches_node_locks_and_cast_spells() {
        let data = benilla_formats::wow_data_or_skip!();
        let mut chain = benilla_formats::open_chain(&data).expect("open MPQ chain");
        let locks = benilla_formats::load_lock_catalog(&mut chain).expect("load Lock.dbc");
        let spells = benilla_formats::load_spell_catalog(&mut chain).expect("load Spell.dbc");
        let parsed = NodeBook::parse(DATA).expect("nodes.toml valid");

        for n in &parsed.node {
            let lock_id = u32::try_from(n.client_lock_id).expect("positive lock id");
            let slots = locks.slots(lock_id).expect("lock row in Lock.dbc");
            let spell = spells.get(n.client_cast_spell).expect("spell in Spell.dbc");
            let expected_lock_type = match n.skill.as_str() {
                "mining" => 3,
                "herbalism" => 2,
                other => panic!("unexpected gather skill {other}"),
            };
            assert_eq!(slots[0].key_type, benilla_formats::LOCK_KEY_SKILL);
            assert_eq!(
                slots[0].index, expected_lock_type,
                "{}: lock {lock_id} LockType",
                n.key
            );
            assert_eq!(
                spell.open_lock_type(),
                Some(expected_lock_type),
                "{}: cast spell {} opens LockType",
                n.key,
                n.client_cast_spell
            );
            if let Some(tool_key) = &n.tool_item {
                let tool = parsed.item_entry(tool_key).unwrap();
                assert!(
                    spell.totems.contains(&tool),
                    "{}: spell {} totems {:?} should contain {tool}",
                    n.key,
                    n.client_cast_spell,
                    spell.totems
                );
            } else {
                assert_eq!(
                    spell.totems,
                    [0, 0],
                    "{}: tool-less node spell {} should have no totems",
                    n.key,
                    n.client_cast_spell
                );
            }
        }
    }
}
