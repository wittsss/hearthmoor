//! The save game, `benilla-config/hearthmoor/save.toml`: skill XP and quest progress. Read once at
//! start, written a few seconds after a skill changes, at once after a quest step, and on exit.

use std::collections::BTreeMap;

use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use super::quests::Quests;
use super::skills::Skills;

/// Seconds a skill change may wait before it is written.
const SKILL_SAVE_EVERY: f32 = 10.0;

#[derive(Serialize, Deserialize, Default, Debug, PartialEq)]
pub(super) struct SaveFile {
    /// XP by skill key.
    #[serde(default)]
    pub(super) xp: BTreeMap<String, u64>,
    /// Quests taken, by id.
    #[serde(default)]
    pub(super) quests: BTreeMap<String, QuestSave>,
}

#[derive(Serialize, Deserialize, Default, Debug, PartialEq, Clone)]
pub(super) struct QuestSave {
    #[serde(default)]
    pub(super) done: bool,
    /// Per objective, in the quest's order.
    #[serde(default)]
    pub(super) progress: Vec<u32>,
}

fn save_path() -> Option<std::path::PathBuf> {
    crate::local_state::home().map(|h| h.join("hearthmoor").join("save.toml"))
}

/// The save on disk, or a fresh game.
pub(super) fn read() -> SaveFile {
    let Some(path) = save_path() else {
        return SaveFile::default();
    };
    let Ok(text) = std::fs::read_to_string(&path) else {
        return SaveFile::default();
    };
    match toml::from_str(&text) {
        Ok(save) => {
            info!("hearthmoor: loaded {}", path.display());
            save
        }
        Err(e) => {
            // Kept aside rather than overwritten, so a bad edit never costs the game.
            let aside = path.with_extension("toml.unreadable");
            let _ = std::fs::copy(&path, &aside);
            warn!(
                "hearthmoor: {} unreadable, starting fresh (copied to {}): {e}",
                path.display(),
                aside.display()
            );
            SaveFile::default()
        }
    }
}

fn write(save: &SaveFile) {
    let Some(path) = save_path() else { return };
    let Ok(text) = toml::to_string(save) else {
        return;
    };
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    // Written beside, then renamed over, so a crash mid-write never leaves half a save.
    let tmp = path.with_extension("toml.tmp");
    if std::fs::write(&tmp, text).is_ok() {
        let _ = std::fs::rename(&tmp, &path);
    }
}

fn snapshot(skills: &Skills, quests: &Quests) -> SaveFile {
    let mut save = SaveFile::default();
    skills.write_save(&mut save);
    quests.write_save(&mut save);
    save
}

/// Writes the game when a quest moved, a while after a skill did, and on the way out.
pub(super) fn autosave(
    time: Res<Time<Real>>,
    mut since: Local<f32>,
    mut exits: MessageReader<AppExit>,
    mut skills: ResMut<Skills>,
    mut quests: ResMut<Quests>,
) {
    *since += time.delta_secs();
    let exiting = exits.read().count() > 0;
    let due = quests.dirty || (skills.dirty && *since >= SKILL_SAVE_EVERY);
    if !(due || exiting && (skills.dirty || quests.dirty)) {
        return;
    }
    write(&snapshot(&skills, &quests));
    skills.dirty = false;
    quests.dirty = false;
    *since = 0.0;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_old_skills_only_save_still_reads() {
        let save: SaveFile = toml::from_str("[xp]\nmelee = 12\n").unwrap();
        assert_eq!(save.xp["melee"], 12);
        assert!(save.quests.is_empty());
    }

    #[test]
    fn a_save_round_trips() {
        let mut save = SaveFile::default();
        save.xp.insert("defence".into(), 77);
        save.quests.insert(
            "wolves".into(),
            QuestSave {
                done: false,
                progress: vec![3],
            },
        );
        let text = toml::to_string(&save).unwrap();
        assert_eq!(toml::from_str::<SaveFile>(&text).unwrap(), save);
    }
}
