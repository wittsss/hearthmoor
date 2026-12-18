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
                })
            }
        }
    }

    pub(super) fn creature(&self, entry: u32) -> Option<&CreatureDef> {
        self.0.creature.iter().find(|c| c.entry == entry)
    }
}
