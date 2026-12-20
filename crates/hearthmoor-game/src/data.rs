//! The zone files: the creatures of a zone and where they stand, exported from a VMaNGOS world
//! database by `scripts/hearthmoor-export.ps1` (the zones are `scripts/zones.psd1`) into
//! `hearthmoor-data/<zone>.toml`. The data stays out of the repository (it is VMaNGOS's, GPL); a
//! dev build reads it from the project folder, a player build from beside the binary. Every
//! `.toml` in the folder that holds the start zone loads, merged into one [`ZoneFile`].

use std::collections::{BTreeMap, HashMap};
use std::hash::Hash;
use std::path::{Path, PathBuf};

use bevy::prelude::*;
use serde::Deserialize;

use super::quests::{Book, RefKind};

/// The zone a fresh game starts in.
const START_ZONE: &str = "northshire";

#[derive(Deserialize, Clone)]
pub(super) struct ZoneFile {
    pub(super) name: String,
    pub(super) map: u32,
    /// Where the hero starts, WoW coordinates.
    pub(super) start: [f32; 3],
    #[serde(default)]
    pub(super) creature: Vec<CreatureDef>,
    #[serde(default)]
    pub(super) spawn: Vec<SpawnDef>,
    #[serde(default)]
    pub(super) npc: Vec<NpcDef>,
    #[serde(default)]
    pub(super) item: Vec<ItemDef>,
    #[serde(default)]
    pub(super) loot: Vec<LootDef>,
    #[serde(default)]
    pub(super) vendor: Vec<VendorDef>,
    /// Game-object templates: Copper Vein, forges, anvils. Absent from a file exported before them.
    /// Read by the mining and smithing step that places them; until then only the tests read it.
    #[serde(default)]
    #[allow(dead_code)]
    pub(super) gameobject: Vec<GameObjectDef>,
    #[serde(default)]
    #[allow(dead_code)]
    pub(super) go_spawn: Vec<GoSpawnDef>,
}

/// A game-object template (`gameobject_template`): what every spawn of `entry` looks like.
#[derive(Deserialize, Clone, Debug, PartialEq)]
pub(super) struct GameObjectDef {
    pub(super) entry: u32,
    /// `GameobjectTypes`: 3 chest (a vein), 8 spell focus (a forge or an anvil).
    #[serde(rename = "type")]
    pub(super) kind: u32,
    /// `GameObjectDisplayInfo` id.
    pub(super) display: u32,
    pub(super) name: String,
    #[serde(default = "unit_size")]
    pub(super) size: f32,
    /// The template's first data field: the lock id of a chest, the `SpellFocusObject` id of a
    /// spell focus.
    #[serde(default)]
    pub(super) data0: i32,
}

fn unit_size() -> f32 {
    1.0
}

/// One placed game object (`gameobject`).
#[derive(Deserialize, Clone, Debug, PartialEq)]
pub(super) struct GoSpawnDef {
    /// The database guid, unique among the zone's game objects.
    pub(super) id: u32,
    pub(super) entry: u32,
    /// WoW coordinates.
    pub(super) pos: [f32; 3],
    /// WoW orientation, radians.
    pub(super) facing: f32,
    /// The rotation quaternion the database stores (rotation0..3).
    #[serde(default)]
    pub(super) rotation: [f32; 4],
    #[serde(default)]
    pub(super) respawn_s: u32,
}

/// A vendor's stock (`npc_vendor`): unlimited, in the order the window lists it.
#[derive(Deserialize, Clone, Debug, PartialEq)]
pub(super) struct VendorDef {
    /// The person's `creature_template` entry.
    pub(super) npc: u32,
    pub(super) items: Vec<u32>,
    /// Mends gear, for its vanilla price.
    #[serde(default)]
    pub(super) repair: bool,
}

/// One row of a creature's loot table (`creature_loot_template`): rolled on its own at every
/// death; when it hits, one of `items`, picked evenly, drops in a count within `count`.
#[derive(Deserialize, Clone, Debug, PartialEq)]
pub(super) struct LootDef {
    /// The `creature_template` entry it drops from.
    pub(super) creature: u32,
    /// Percent.
    pub(super) chance: f32,
    #[serde(default = "one_each")]
    pub(super) count: [u32; 2],
    pub(super) items: Vec<u32>,
}

fn one_each() -> [u32; 2] {
    [1, 1]
}

/// An item template, as `item_template` has it: what the client's item query answer carries
/// ([`ItemDef::info`]) and what Hearthmoor's own rules read.
#[derive(Deserialize, Clone, Debug, PartialEq)]
pub(super) struct ItemDef {
    pub(super) entry: u32,
    pub(super) name: String,
    pub(super) class: u32,
    pub(super) subclass: u32,
    /// `ItemDisplayInfo` id: the icon, and the model or textures it is worn as.
    pub(super) display: u32,
    pub(super) quality: u32,
    #[serde(default)]
    pub(super) flags: u32,
    #[serde(default)]
    pub(super) buy_price: u32,
    #[serde(default)]
    pub(super) sell_price: u32,
    /// `InventoryType`: which equipment slot it goes in; 0 for none.
    pub(super) inventory_type: u32,
    #[serde(default)]
    pub(super) item_level: u32,
    #[serde(default)]
    pub(super) required_level: u32,
    #[serde(default)]
    pub(super) max_count: u32,
    #[serde(default = "one")]
    pub(super) stackable: u32,
    #[serde(default)]
    pub(super) armor: u32,
    #[serde(default)]
    pub(super) dmg_min: f32,
    #[serde(default)]
    pub(super) dmg_max: f32,
    #[serde(default)]
    pub(super) dmg_type: u32,
    #[serde(default)]
    pub(super) delay_ms: u32,
    #[serde(default)]
    pub(super) block: u32,
    #[serde(default)]
    pub(super) bonding: u32,
    /// `Material`: -1 for consumables, which the wire carries as the same 32 bits.
    #[serde(default)]
    pub(super) material: i32,
    #[serde(default)]
    pub(super) sheath: u32,
    #[serde(default)]
    pub(super) max_durability: u32,
    #[serde(default)]
    pub(super) container_slots: u32,
    #[serde(default)]
    pub(super) description: String,
    /// `(ItemModType, value)` pairs.
    #[serde(default)]
    pub(super) stats: Vec<(u32, i32)>,
    /// How many one purchase gives, for `buy_price`.
    #[serde(default = "one")]
    pub(super) buy_count: u32,
}

fn one() -> u32 {
    1
}

impl ItemDef {
    /// The template as `SMSG_ITEM_QUERY_SINGLE_RESPONSE` would carry it; what the template has no
    /// column for here is the query's own zero, and no class or race is barred.
    pub(super) fn info(&self) -> benilla_protocol::ItemInfo {
        let damages = if self.dmg_max > 0.0 {
            vec![benilla_protocol::messages::ItemDamage {
                min: self.dmg_min,
                max: self.dmg_max,
                school: self.dmg_type,
            }]
        } else {
            Vec::new()
        };
        let req = super::inventory::requirement(self);
        let description = match (self.description.as_str(), req) {
            ("", Some(r)) => format!("Requires {} {}", r.skill.name(), r.level),
            (d, Some(r)) => format!("{d}\nRequires {} {}", r.skill.name(), r.level),
            (d, None) => d.to_string(),
        };
        let required_level = if req.is_some() {
            0
        } else {
            self.required_level
        };
        benilla_protocol::ItemInfo {
            class: self.class,
            subclass: self.subclass,
            name: self.name.clone(),
            display_info_id: self.display,
            quality: self.quality,
            flags: self.flags,
            buy_price: self.buy_price,
            sell_price: self.sell_price,
            inventory_type: self.inventory_type,
            allowable_class: -1,
            allowable_race: -1,
            item_level: self.item_level,
            required_level,
            required_skill: 0,
            required_skill_rank: 0,
            required_spell: 0,
            required_honor_rank: 0,
            required_city_rank: 0,
            required_rep_faction: 0,
            required_rep_rank: 0,
            max_count: self.max_count,
            stackable: self.stackable.max(1),
            container_slots: self.container_slots,
            stats: self.stats.clone(),
            damages,
            dmg_min: self.dmg_min,
            dmg_max: self.dmg_max,
            dmg_type: self.dmg_type,
            armor: self.armor,
            resistances: [0; 6],
            delay_ms: self.delay_ms,
            ammo_type: 0,
            ranged_mod_range: 0.0,
            spells: Vec::new(),
            spell_charges_0: 0,
            use_spell: None,
            bonding: self.bonding,
            description,
            page_text: 0,
            language_id: 0,
            page_material: 0,
            start_quest: 0,
            lock_id: 0,
            material: self.material as u32,
            sheath: self.sheath,
            random_property: 0,
            block: self.block,
            item_set: 0,
            max_durability: self.max_durability,
            area: 0,
            map: 0,
            bag_family: 0,
        }
    }
}

/// A friendly person of the zone: quest givers, trainers, guards and townsfolk.
#[derive(Deserialize, Clone, Debug, PartialEq)]
pub(super) struct NpcDef {
    pub(super) entry: u32,
    pub(super) name: String,
    /// The title under the name, such as "Warrior Trainer"; empty when none.
    #[serde(default)]
    pub(super) subname: String,
    pub(super) display: u32,
    /// The template's display scale; `0` keeps the model's own.
    #[serde(default)]
    pub(super) scale: f32,
    /// WoW coordinates.
    pub(super) pos: [f32; 3],
    pub(super) facing: f32,
    /// Held items: slot, `ItemDisplayInfo`, class, subclass, material, inventory type, sheath.
    #[serde(default)]
    pub(super) weapons: Vec<[u32; 7]>,
}

/// A creature template: what every spawn of `entry` looks like and fights with.
#[derive(Deserialize, Clone, Debug, PartialEq)]
pub(super) struct CreatureDef {
    pub(super) entry: u32,
    pub(super) name: String,
    pub(super) level_min: u8,
    pub(super) level_max: u8,
    /// `CreatureDisplayInfo` ids, one picked per spawn.
    pub(super) displays: Vec<u32>,
    /// The template's display scale; `0` keeps the model's own.
    pub(super) scale: f32,
    pub(super) attack_ms: u32,
    /// Health per level, `level_min` first.
    pub(super) health: Vec<u32>,
    /// One swing's damage per level, `level_min` first.
    pub(super) damage: Vec<f32>,
    pub(super) speed_walk: f32,
    pub(super) speed_run: f32,
    /// Copper dropped, rolled evenly between the two; `[0, 0]` for beasts.
    #[serde(default)]
    pub(super) money: [u32; 2],
    /// VMaNGOS `creature_template.rank`: 0 normal, 1+ elite/rare/boss.
    #[serde(default)]
    pub(super) rank: u8,
}

impl CreatureDef {
    /// The health and swing damage at `level`, clamped into the template's range.
    pub(super) fn stats_at(&self, level: u8) -> (f32, f32) {
        let i = usize::from(level.saturating_sub(self.level_min));
        let hp = self
            .health
            .get(i)
            .or(self.health.last())
            .copied()
            .unwrap_or(40);
        let dmg = self
            .damage
            .get(i)
            .or(self.damage.last())
            .copied()
            .unwrap_or(5.0);
        (hp.max(1) as f32, dmg.max(1.0))
    }
}

/// One placed creature.
#[derive(Deserialize, Clone, Debug, PartialEq)]
pub(super) struct SpawnDef {
    /// The database guid, unique across zones.
    pub(super) id: u32,
    pub(super) entry: u32,
    /// WoW coordinates.
    pub(super) pos: [f32; 3],
    /// WoW orientation, radians.
    pub(super) facing: f32,
    /// How far it strolls from its spot, yards.
    pub(super) wander: f32,
    pub(super) respawn_s: u32,
}

impl ZoneFile {
    /// Every zone file of the first folder that holds the start zone, merged: see
    /// [`Self::merged`].
    pub(super) fn load() -> Result<Self, String> {
        Self::load_with_notes().map(|(zone, _)| zone)
    }

    /// [`Self::load`], and what the merge found worth a warning.
    fn load_with_notes() -> Result<(Self, Vec<String>), String> {
        let mut tried = Vec::new();
        for dir in data_dirs() {
            match load_dir(&dir) {
                Some(loaded) => return loaded,
                None => tried.push(dir.join(start_file()).display().to_string()),
            }
        }
        Err(format!(
            "no zone file; run scripts/hearthmoor-export.ps1 (looked in {})",
            tried.join(", ")
        ))
    }

    /// The zone files' texts (`source`, `text`), the start zone first, as one zone. The start zone
    /// names the zone and gives its map and start point; a later file that does not read, or is
    /// on another map, is left out with a note. A row of a later file that an earlier file has
    /// is dropped: creatures and items by entry, spawns by guid, people by entry and spot (the
    /// export gives them no guid), loot by creature and items, vendors by person, game objects by
    /// entry and their spawns by guid. When the two
    /// differ the first stays, with a note.
    fn merged(texts: &[(String, String)]) -> Result<(Self, Vec<String>), String> {
        let mut files = texts.iter();
        let (source, text) = files.next().ok_or("no zone file")?;
        let mut zone: Self = toml::from_str(text).map_err(|e| format!("{source}: {e}"))?;
        let mut notes = Vec::new();
        for (source, text) in files {
            match toml::from_str::<Self>(text) {
                Ok(other) if other.map != zone.map => notes.push(format!(
                    "{source}: {} is on map {}, not {}; left out",
                    other.name, other.map, zone.map
                )),
                Ok(other) => zone.absorb(other, source, &mut notes),
                Err(e) => notes.push(format!("{source}: {e}; left out")),
            }
        }
        Ok((zone, notes))
    }

    /// Adds the rows of `other`, read from `source`, that `self` lacks.
    fn absorb(&mut self, other: Self, source: &str, notes: &mut Vec<String>) {
        let mut into = Absorb { source, notes };
        into.rows(
            "creature",
            &mut self.creature,
            other.creature,
            |c| c.entry,
            |c| format!("{} {}", c.entry, c.name),
        );
        into.rows(
            "spawn",
            &mut self.spawn,
            other.spawn,
            |s| s.id,
            |s| format!("guid {}", s.id),
        );
        into.rows(
            "person",
            &mut self.npc,
            other.npc,
            |n| (n.entry, n.pos.map(f32::to_bits)),
            |n| format!("{} {}", n.entry, n.name),
        );
        into.rows(
            "item",
            &mut self.item,
            other.item,
            |i| i.entry,
            |i| format!("{} {}", i.entry, i.name),
        );
        into.rows(
            "loot row",
            &mut self.loot,
            other.loot,
            |l| (l.creature, l.items.clone()),
            |l| format!("of creature {}", l.creature),
        );
        into.rows(
            "vendor",
            &mut self.vendor,
            other.vendor,
            |v| v.npc,
            |v| format!("person {}", v.npc),
        );
        into.rows(
            "game object",
            &mut self.gameobject,
            other.gameobject,
            |g| g.entry,
            |g| format!("{} {}", g.entry, g.name),
        );
        into.rows(
            "object spawn",
            &mut self.go_spawn,
            other.go_spawn,
            |s| s.id,
            |s| format!("guid {}", s.id),
        );
    }
}

/// Rows being merged in from one zone file, and where the notes about them go.
struct Absorb<'a> {
    source: &'a str,
    notes: &'a mut Vec<String>,
}

impl Absorb<'_> {
    /// Appends each of `theirs` whose `key` none of `mine` has. A row whose key `mine` has and
    /// whose contents differ from all of those is dropped with a note; an identical one is dropped
    /// quietly. `theirs` are not held against each other: a file keeps all its own rows.
    fn rows<T: PartialEq, K: Hash + Eq>(
        &mut self,
        kind: &str,
        mine: &mut Vec<T>,
        theirs: Vec<T>,
        key: impl Fn(&T) -> K,
        describe: impl Fn(&T) -> String,
    ) {
        let mut earlier: HashMap<K, Vec<usize>> = HashMap::new();
        for (i, row) in mine.iter().enumerate() {
            earlier.entry(key(row)).or_default().push(i);
        }
        for row in theirs {
            match earlier.get(&key(&row)) {
                None => mine.push(row),
                Some(same) if same.iter().any(|&i| mine[i] == row) => {}
                Some(_) => self.notes.push(format!(
                    "{}: {kind} {} differs from an earlier zone file's; kept the first",
                    self.source,
                    describe(&row)
                )),
            }
        }
    }
}

/// The start zone's file name.
fn start_file() -> String {
    format!("{START_ZONE}.toml")
}

/// The zone files of `dir`, merged, when `dir` holds the start zone; `None` when it does not. The
/// start zone goes first, then the rest in file name order, so the result is the same every run.
fn load_dir(dir: &Path) -> Option<Result<(ZoneFile, Vec<String>), String>> {
    let start = dir.join(start_file());
    let text = std::fs::read_to_string(&start).ok()?;
    let mut texts = vec![(start.display().to_string(), text)];
    let mut notes = Vec::new();
    let mut others: Vec<PathBuf> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|p| {
            p.extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("toml"))
        })
        .filter(|p| p.file_name() != start.file_name())
        .collect();
    others.sort();
    for path in others {
        match std::fs::read_to_string(&path) {
            Ok(text) => texts.push((path.display().to_string(), text)),
            Err(e) => notes.push(format!("{}: {e}; left out", path.display())),
        }
    }
    Some(ZoneFile::merged(&texts).map(|(zone, more)| {
        notes.extend(more);
        (zone, notes)
    }))
}

/// Where a zone file may be: the project folder's `hearthmoor-data/` on a dev build, then beside
/// the binary.
fn data_dirs() -> Vec<std::path::PathBuf> {
    let mut dirs = Vec::new();
    if let Some(root) = benilla_formats::project_folder() {
        dirs.push(root.join("hearthmoor-data"));
    }
    if let Some(exe_dir) = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(std::path::Path::to_path_buf))
    {
        dirs.push(exe_dir.join("hearthmoor-data"));
    }
    dirs
}

/// The loaded zone.
#[derive(Resource)]
pub(super) struct Zone(pub(super) ZoneFile);

impl Zone {
    /// The loaded zones as one, or an empty Northshire with nothing in it when the start zone's
    /// file is missing, which the chronicle reports.
    pub(super) fn load_or_empty() -> Self {
        match ZoneFile::load_with_notes() {
            Ok((z, notes)) => {
                for note in notes {
                    warn!("hearthmoor: zone files: {note}");
                }
                info!(
                    "hearthmoor: zone {} — {} creature types, {} spawns, {} people",
                    z.name,
                    z.creature.len(),
                    z.spawn.len(),
                    z.npc.len()
                );
                Self(z)
            }
            Err(e) => {
                error!("hearthmoor: {e}");
                Self(ZoneFile {
                    name: "Northshire Valley".into(),
                    map: 0,
                    start: [-8949.95, -132.49, 83.53],
                    creature: Vec::new(),
                    spawn: Vec::new(),
                    npc: Vec::new(),
                    item: Vec::new(),
                    loot: Vec::new(),
                    vendor: Vec::new(),
                    gameobject: Vec::new(),
                    go_spawn: Vec::new(),
                })
            }
        }
    }

    pub(super) fn item(&self, entry: u32) -> Option<&ItemDef> {
        self.0.item.iter().find(|i| i.entry == entry)
    }

    pub(super) fn creature(&self, entry: u32) -> Option<&CreatureDef> {
        self.0.creature.iter().find(|c| c.entry == entry)
    }

    /// How many placed spawns belong to `entry` in the loaded zone(s).
    pub(super) fn spawn_count(&self, entry: u32) -> usize {
        self.0.spawn.iter().filter(|s| s.entry == entry).count()
    }

    /// What a person sells, if they sell.
    pub(super) fn vendor(&self, npc: u32) -> Option<&VendorDef> {
        self.0.vendor.iter().find(|v| v.npc == npc)
    }

    /// The loot table of a creature entry.
    pub(super) fn loot(&self, creature: u32) -> impl Iterator<Item = &LootDef> + '_ {
        self.0.loot.iter().filter(move |l| l.creature == creature)
    }

    /// A game-object template by entry.
    #[allow(dead_code)]
    pub(super) fn gameobject(&self, entry: u32) -> Option<&GameObjectDef> {
        self.0.gameobject.iter().find(|g| g.entry == entry)
    }

    /// Every placed game object of a template entry.
    #[allow(dead_code)]
    pub(super) fn go_spawns(&self, entry: u32) -> impl Iterator<Item = &GoSpawnDef> + '_ {
        self.0.go_spawn.iter().filter(move |s| s.entry == entry)
    }

    /// What the quest content names that no loaded zone defines, one line for each person,
    /// creature or item with the places that name it. Only a report: nothing here fails a load.
    pub(super) fn unknown_references(&self, book: &Book) -> Vec<String> {
        let mut missing: BTreeMap<(RefKind, u32), Vec<String>> = BTreeMap::new();
        for r in book.references() {
            let known = match r.kind {
                RefKind::Npc => self.0.npc.iter().any(|n| n.entry == r.entry),
                RefKind::Creature => self.creature(r.entry).is_some(),
                RefKind::Item => self.item(r.entry).is_some(),
            };
            if !known {
                let by = missing.entry((r.kind, r.entry)).or_default();
                if !by.contains(&r.by) {
                    by.push(r.by);
                }
            }
        }
        missing
            .into_iter()
            .map(|((kind, entry), by)| {
                let what = match kind {
                    RefKind::Npc => "person",
                    RefKind::Creature => "creature",
                    RefKind::Item => "item",
                };
                format!(
                    "{what} {entry} is in no zone file (named by {})",
                    by.join(", ")
                )
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A zone file that is there must read: a broken one would start the game in an empty world.
    /// A clone without the exported data skips this.
    #[test]
    fn the_exported_zone_file_reads() {
        match ZoneFile::load() {
            Ok(z) => {
                assert!(!z.creature.is_empty() && !z.item.is_empty());
                for l in &z.loot {
                    assert!(
                        z.creature.iter().any(|c| c.entry == l.creature),
                        "loot for unknown creature {}",
                        l.creature
                    );
                }
            }
            Err(e) => assert!(e.starts_with("no zone file"), "{e}"),
        }
    }

    /// What `scripts/hearthmoor-export.ps1` writes for game objects, in its own shape.
    const WITH_OBJECTS: &str = r#"
name = "Test Valley"
map = 0
start = [1.0, 2.0, 3.0]

[[gameobject]]
entry = 1731
type = 3
display = 311
name = "Copper Vein"
size = 1
data0 = 43

[[gameobject]]
entry = 1685
type = 8
display = 411
name = "Forge"
size = 1.5
data0 = 3

[[go_spawn]]
id = 4001
entry = 1731
pos = [-8800.5, -100.25, 90]
facing = 1.57
rotation = [0, 0, 0.707, 0.707]
respawn_s = 300

[[go_spawn]]
id = 4002
entry = 1731
pos = [-8810, -110, 91]
facing = 0

[[go_spawn]]
id = 4003
entry = 1685
pos = [-8900, -120, 85]
facing = 3.14
rotation = [0, 0, 1, 0]
respawn_s = 180
"#;

    fn zone_from(text: &str) -> Zone {
        Zone(toml::from_str(text).expect("zone file parses"))
    }

    #[test]
    fn game_objects_and_their_spawns_parse() {
        let zone = zone_from(WITH_OBJECTS);
        assert_eq!(zone.0.gameobject.len(), 2);
        assert_eq!(zone.0.go_spawn.len(), 3);

        let vein = zone.gameobject(1731).expect("copper vein");
        assert_eq!((vein.kind, vein.display, vein.data0), (3, 311, 43));
        assert_eq!((vein.name.as_str(), vein.size), ("Copper Vein", 1.0));
        assert_eq!(zone.gameobject(1685).map(|g| g.size), Some(1.5));
        assert!(zone.gameobject(9999).is_none());

        let veins: Vec<_> = zone.go_spawns(1731).collect();
        assert_eq!(veins.len(), 2);
        assert_eq!(veins[0].id, 4001);
        assert_eq!(veins[0].pos, [-8800.5, -100.25, 90.0]);
        assert_eq!(veins[0].rotation, [0.0, 0.0, 0.707, 0.707]);
        assert_eq!(veins[0].respawn_s, 300);
        // A spawn without a rotation or respawn reads with the defaults.
        assert_eq!((veins[1].rotation, veins[1].respawn_s), ([0.0; 4], 0));
        assert_eq!(zone.go_spawns(1685).count(), 1);
        assert_eq!(zone.go_spawns(9999).count(), 0);
    }

    /// A zone file exported before game objects existed still loads, with none of them.
    #[test]
    fn a_zone_file_from_before_game_objects_still_parses() {
        let zone = zone_from(
            r#"
name = "Old Valley"
map = 0
start = [0.0, 0.0, 0.0]

[[spawn]]
id = 1
entry = 6
pos = [1.0, 2.0, 3.0]
facing = 0.5
wander = 5
respawn_s = 120

[[vendor]]
npc = 152
items = [159, 4540]
"#,
        );
        assert_eq!(zone.0.spawn.len(), 1);
        assert_eq!(zone.vendor(152).map(|v| v.items.len()), Some(2));
        assert!(zone.0.gameobject.is_empty() && zone.0.go_spawn.is_empty());
        assert!(zone.gameobject(1731).is_none());
        assert_eq!(zone.go_spawns(1731).count(), 0);
    }

    // Small hand-written rows: the tests never touch the exported data.

    fn header(name: &str, map: u32, start_x: f32) -> String {
        format!("name = \"{name}\"\nmap = {map}\nstart = [{start_x}, 2.0, 3.0]\n\n")
    }

    fn creature(entry: u32, name: &str) -> String {
        format!(
            "[[creature]]\nentry = {entry}\nname = \"{name}\"\nlevel_min = 1\nlevel_max = 1\n\
             displays = [1]\nscale = 0\nattack_ms = 2000\nhealth = [10]\ndamage = [1.0]\n\
             speed_walk = 1\nspeed_run = 1\n\n"
        )
    }

    fn spawn(id: u32, entry: u32, x: f32) -> String {
        format!(
            "[[spawn]]\nid = {id}\nentry = {entry}\npos = [{x}, 0.0, 0.0]\nfacing = 0\n\
             wander = 0\nrespawn_s = 30\n\n"
        )
    }

    fn npc(entry: u32, name: &str, x: f32) -> String {
        format!(
            "[[npc]]\nentry = {entry}\nname = \"{name}\"\ndisplay = 1\npos = [{x}, 0.0, 0.0]\n\
             facing = 0\n\n"
        )
    }

    fn item(entry: u32, name: &str) -> String {
        format!(
            "[[item]]\nentry = {entry}\nname = \"{name}\"\nclass = 4\nsubclass = 0\ndisplay = 1\n\
             quality = 1\ninventory_type = 1\n\n"
        )
    }

    fn loot(creature: u32, chance: f32, items: &[u32]) -> String {
        format!("[[loot]]\ncreature = {creature}\nchance = {chance}\nitems = {items:?}\n\n")
    }

    fn vendor(npc: u32, items: &[u32]) -> String {
        format!("[[vendor]]\nnpc = {npc}\nitems = {items:?}\n\n")
    }

    fn texts(files: &[(&str, String)]) -> Vec<(String, String)> {
        files
            .iter()
            .map(|(name, text)| (name.to_string(), text.clone()))
            .collect()
    }

    /// The start zone: two creatures, two spawns, a person, an item, its loot and a vendor.
    fn start_zone() -> String {
        [
            header("Start Valley", 0, 1.0),
            creature(6, "Rat"),
            creature(299, "Wolf"),
            spawn(1, 6, 10.0),
            spawn(2, 299, 20.0),
            npc(823, "Willem", 5.0),
            item(25, "Shirt"),
            loot(6, 50.0, &[25]),
            vendor(78, &[25]),
        ]
        .concat()
    }

    /// Zones overlap, so a vein or forge can be in two files: it is kept once, and a later file's
    /// own objects are added.
    #[test]
    fn overlapping_game_objects_merge_by_entry_and_guid() {
        let objects = |vein_name: &str, spawns: &[(u32, u32)]| {
            let mut text = format!(
                "[[gameobject]]\nentry = 1731\ntype = 3\ndisplay = 311\nname = \"{vein_name}\"\n\n\
                 [[gameobject]]\nentry = 1685\ntype = 8\ndisplay = 411\nname = \"Forge\"\n\n"
            );
            for (id, entry) in spawns {
                text += &format!(
                    "[[go_spawn]]\nid = {id}\nentry = {entry}\npos = [0.0, 0.0, 0.0]\nfacing = 0\n\n"
                );
            }
            text
        };
        let start = [start_zone(), objects("Copper Vein", &[(4001, 1731)])].concat();
        let outer = [
            header("Outer Forest", 0, 99.0),
            objects("Copper Vein", &[(4001, 1731), (4002, 1731), (4003, 1685)]),
            "[[gameobject]]\nentry = 1736\ntype = 3\ndisplay = 312\nname = \"Tin Vein\"\n\n".into(),
        ]
        .concat();
        let (zone, notes) =
            ZoneFile::merged(&texts(&[("start", start), ("outer", outer)])).unwrap();
        assert!(notes.is_empty(), "{notes:?}");
        assert_eq!(
            zone.gameobject.iter().map(|g| g.entry).collect::<Vec<_>>(),
            [1731, 1685, 1736]
        );
        assert_eq!(
            zone.go_spawn.iter().map(|s| s.id).collect::<Vec<_>>(),
            [4001, 4002, 4003]
        );
        // A conflicting template keeps the first, with a note.
        let renamed = [header("Outer Forest", 0, 99.0), objects("Big Vein", &[])].concat();
        let (zone, notes) = ZoneFile::merged(&texts(&[
            (
                "start",
                [start_zone(), objects("Copper Vein", &[])].concat(),
            ),
            ("outer", renamed),
        ]))
        .unwrap();
        assert_eq!(zone.gameobject[0].name, "Copper Vein");
        assert_eq!(notes.len(), 1, "{notes:?}");
        assert!(notes[0].contains("game object 1731 Big Vein"), "{notes:?}");
    }

    #[test]
    fn overlapping_zone_files_merge_with_duplicates_dropped() {
        // The second zone lies around the first: it has the same rat, wolf, guid 2, Willem, shirt,
        // loot row and vendor, and adds a boar, guid 3, a second Willem elsewhere, a belt, the
        // boar's loot and a vendor of its own.
        let outer = [
            header("Outer Forest", 0, 99.0),
            creature(6, "Rat"),
            creature(100, "Boar"),
            spawn(2, 299, 20.0),
            spawn(3, 100, 30.0),
            npc(823, "Willem", 5.0),
            npc(823, "Willem", 50.0),
            item(25, "Shirt"),
            item(26, "Belt"),
            loot(6, 50.0, &[25]),
            loot(100, 10.0, &[26]),
            vendor(78, &[25]),
            vendor(79, &[26]),
        ]
        .concat();
        let (zone, notes) =
            ZoneFile::merged(&texts(&[("start", start_zone()), ("outer", outer)])).unwrap();
        assert!(notes.is_empty(), "{notes:?}");
        assert_eq!(
            zone.creature.iter().map(|c| c.entry).collect::<Vec<_>>(),
            [6, 299, 100]
        );
        assert_eq!(
            zone.spawn.iter().map(|s| s.id).collect::<Vec<_>>(),
            [1, 2, 3]
        );
        // The same person at the same spot is one; at another spot, another.
        assert_eq!(
            zone.npc.iter().map(|n| n.pos[0]).collect::<Vec<_>>(),
            [5.0, 50.0]
        );
        assert_eq!(
            zone.item.iter().map(|i| i.entry).collect::<Vec<_>>(),
            [25, 26]
        );
        assert_eq!(
            zone.loot.iter().map(|l| l.creature).collect::<Vec<_>>(),
            [6, 100]
        );
        assert_eq!(
            zone.vendor.iter().map(|v| v.npc).collect::<Vec<_>>(),
            [78, 79]
        );
    }

    #[test]
    fn the_start_zone_names_the_zone() {
        let other = header("Outer Forest", 0, 99.0);
        let (zone, notes) =
            ZoneFile::merged(&texts(&[("start", start_zone()), ("outer", other)])).unwrap();
        assert!(notes.is_empty(), "{notes:?}");
        assert_eq!(zone.name, "Start Valley");
        assert_eq!(zone.map, 0);
        assert_eq!(zone.start, [1.0, 2.0, 3.0]);
    }

    #[test]
    fn a_conflicting_duplicate_keeps_the_first_and_warns() {
        let other = [
            header("Outer Forest", 0, 99.0),
            creature(6, "Big Rat"),
            spawn(1, 6, 99.0),
            item(25, "Fancy Shirt"),
            loot(6, 75.0, &[25]),
            vendor(78, &[25, 26]),
        ]
        .concat();
        let (zone, notes) =
            ZoneFile::merged(&texts(&[("start", start_zone()), ("outer", other)])).unwrap();
        assert_eq!(zone.creature.len(), 2);
        assert_eq!(zone.creature[0].name, "Rat");
        assert_eq!(zone.spawn[0].pos[0], 10.0);
        assert_eq!(zone.item[0].name, "Shirt");
        assert_eq!(zone.loot.len(), 1);
        assert_eq!(zone.loot[0].chance, 50.0);
        assert_eq!(zone.vendor[0].items, [25]);
        // One note each, naming the file that lost.
        assert_eq!(notes.len(), 5, "{notes:?}");
        assert!(notes.iter().all(|n| n.starts_with("outer: ")), "{notes:?}");
        assert!(notes[0].contains("creature 6 Big Rat"), "{notes:?}");
    }

    #[test]
    fn a_later_file_that_will_not_load_is_left_out() {
        let other_map = [header("Dungeon", 33, 0.0), creature(100, "Boar")].concat();
        let (zone, notes) = ZoneFile::merged(&texts(&[
            ("start", start_zone()),
            ("broken", "this is not toml".into()),
            ("dungeon", other_map),
        ]))
        .unwrap();
        assert_eq!(zone.creature.len(), 2);
        assert_eq!(notes.len(), 2, "{notes:?}");
        assert!(notes[0].starts_with("broken: "), "{notes:?}");
        assert!(notes[1].starts_with("dungeon: "), "{notes:?}");
        // The start zone itself must read.
        let err = ZoneFile::merged(&texts(&[("start", "nope".into())])).err();
        assert!(err.is_some_and(|e| e.starts_with("start: ")));
    }

    #[test]
    fn every_toml_of_the_folder_loads_start_zone_first() {
        let dir = std::env::temp_dir().join(format!("hearthmoor-zones-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let write = |name: &str, text: String| std::fs::write(dir.join(name), text).unwrap();
        write("northshire.toml", start_zone());
        // `a` and `z` both claim creature 6 and each has a creature of its own; the start zone's
        // rat beats both, and `a` beats `z` for creature 7.
        write(
            "a-zone.toml",
            [
                header("A", 0, 0.0),
                creature(6, "A Rat"),
                creature(7, "A Imp"),
            ]
            .concat(),
        );
        write(
            "z-zone.toml",
            [
                header("Z", 0, 0.0),
                creature(6, "Z Rat"),
                creature(7, "Z Imp"),
                creature(8, "Z Bat"),
            ]
            .concat(),
        );
        write("notes.txt", "not a zone".into());
        let loaded = load_dir(&dir);
        std::fs::remove_dir_all(&dir).unwrap();
        let (zone, notes) = loaded.unwrap().unwrap();
        let names: Vec<_> = zone.creature.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, ["Rat", "Wolf", "A Imp", "Z Bat"]);
        assert_eq!(notes.len(), 3, "{notes:?}");
        assert!(load_dir(&dir).is_none());
    }

    fn book(text: &str) -> Book {
        toml::from_str(&format!("zone_done = \"done\"\n{text}")).unwrap()
    }

    const QUESTS: &str = r#"
[[npc_place]]
entry = 998
pos = [0.0, 0.0, 0.0]
facing = 0.0

[[greeting]]
entry = 823
text = "Hello."

[[quest]]
id = "rats"
title = "Rats"
giver = 823
ender = 999
level = 1
text = "t"
progress = "p"
complete = "c"
objective = [
  { kind = "kill", entry = 6, count = 2, label = "Rat" },
  { kind = "kill", entry = 555, count = 2, label = "Ghost" },
  { kind = "collect", item = "Tail", count = 1, from = [299, 556], chance = 0.5 },
]
reward = { items = [25, 777] }

[[quest]]
id = "more"
title = "More"
giver = 823
ender = 823
level = 1
text = "t"
progress = "p"
complete = "c"
objective = [{ kind = "kill", entry = 555, count = 1, label = "Ghost" }]
reward = { items = [777] }
"#;

    #[test]
    fn validation_reports_what_no_zone_defines() {
        let (zone, _) = ZoneFile::merged(&texts(&[("start", start_zone())])).unwrap();
        let zone = Zone(zone);
        let report = zone.unknown_references(&book(QUESTS));
        assert_eq!(
            report,
            [
                "person 998 is in no zone file (named by npc_place 998)",
                "person 999 is in no zone file (named by quest rats turn-in)",
                "creature 555 is in no zone file (named by quest rats foes, quest more foes)",
                "creature 556 is in no zone file (named by quest rats foes)",
                "item 777 is in no zone file (named by quest rats reward, quest more reward)",
            ]
        );
    }

    #[test]
    fn validation_is_quiet_when_every_reference_is_defined() {
        let text = [
            start_zone(),
            npc(998, "Placed", 1.0),
            npc(999, "Ender", 2.0),
            creature(555, "Ghost"),
            creature(556, "Wisp"),
            item(777, "Ring"),
        ]
        .concat();
        let (zone, _) = ZoneFile::merged(&texts(&[("start", text)])).unwrap();
        assert!(Zone(zone).unknown_references(&book(QUESTS)).is_empty());
    }
}
