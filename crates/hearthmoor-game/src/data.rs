//! The zone file: the creatures of a zone and where they stand, exported from a VMaNGOS world
//! database by `scripts/hearthmoor-export.ps1` into `hearthmoor-data/<zone>.toml`. The data stays
//! out of the repository (it is VMaNGOS's, GPL); a dev build reads it from the project folder, a
//! player build from beside the binary.

use bevy::prelude::*;
use serde::Deserialize;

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
            required_level: self.required_level,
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
            description: self.description.clone(),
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
#[derive(Deserialize, Clone)]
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
#[derive(Deserialize, Clone)]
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
#[derive(Deserialize, Clone)]
pub(super) struct SpawnDef {
    /// The database guid, unique within the zone.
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
    /// The start zone's file, from the first folder that holds it.
    pub(super) fn load() -> Result<Self, String> {
        let name = format!("{START_ZONE}.toml");
        let mut tried = Vec::new();
        for dir in data_dirs() {
            let path = dir.join(&name);
            match std::fs::read_to_string(&path) {
                Ok(text) => {
                    return toml::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))
                }
                Err(_) => tried.push(path.display().to_string()),
            }
        }
        Err(format!(
            "no zone file; run scripts/hearthmoor-export.ps1 (looked in {})",
            tried.join(", ")
        ))
    }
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
    /// The start zone, or an empty Northshire with nothing in it when the file is missing, which
    /// the chronicle reports.
    pub(super) fn load_or_empty() -> Self {
        match ZoneFile::load() {
            Ok(z) => {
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

    /// What a person sells, if they sell.
    pub(super) fn vendor(&self, npc: u32) -> Option<&VendorDef> {
        self.0.vendor.iter().find(|v| v.npc == npc)
    }

    /// The loot table of a creature entry.
    pub(super) fn loot(&self, creature: u32) -> impl Iterator<Item = &LootDef> + '_ {
        self.0.loot.iter().filter(move |l| l.creature == creature)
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
}
