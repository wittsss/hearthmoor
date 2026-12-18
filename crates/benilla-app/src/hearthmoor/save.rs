//! The save game, `benilla-config/hearthmoor/save.toml`: the hero's name, skill XP, quest progress
//! and belongings. Read once at start, written a few seconds after a skill changes, at once after a
//! quest step or an item move, and on exit.

use std::collections::BTreeMap;

use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use super::quests::Quests;
use super::realm::Belongings;
use super::skills::Skills;

/// Seconds a skill change may wait before it is written.
const SKILL_SAVE_EVERY: f32 = 10.0;

#[derive(Serialize, Deserialize, Default, Debug, PartialEq)]
pub(super) struct SaveFile {
    /// The hero's name; "Recruit" when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) name: Option<String>,
    /// XP by skill key.
    #[serde(default)]
    pub(super) xp: BTreeMap<String, u64>,
    /// Quests taken, by id.
    #[serde(default)]
    pub(super) quests: BTreeMap<String, QuestSave>,
    /// Everything the hero carries and wears, by player slot; `None` in a save from before items,
    /// which starts from the kit and the rewards of the quests it had done.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) items: Option<Vec<ItemSave>>,
}

#[derive(Serialize, Deserialize, Default, Debug, PartialEq, Clone, Copy)]
pub(super) struct ItemSave {
    /// Player array slot: 0-18 worn, 23-38 the backpack.
    pub(super) slot: u8,
    pub(super) entry: u32,
    #[serde(default = "one")]
    pub(super) count: u32,
}

fn one() -> u32 {
    1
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

fn snapshot(skills: &Skills, quests: &Quests, b: &Belongings) -> SaveFile {
    let mut save = SaveFile::default();
    skills.write_save(&mut save);
    quests.write_save(&mut save);
    save.name = Some(b.name.clone());
    save.items = Some(
        b.inv
            .items()
            .map(|(slot, s)| ItemSave {
                slot,
                entry: s.entry,
                count: s.count,
            })
            .collect(),
    );
    save
}

/// The hero's belongings from the save: its items where it left them, or for a save from before
/// items, the starting kit with the items of every quest it had handed in.
pub(super) fn belongings(
    save: &SaveFile,
    book: &super::quests::Book,
    zone: &super::data::Zone,
) -> Belongings {
    let name = save
        .name
        .clone()
        .filter(|n| !n.trim().is_empty())
        .unwrap_or_else(|| "Recruit".to_string());
    let inv = match &save.items {
        Some(items) => {
            let mut inv = super::inventory::Inventory::default();
            for i in items {
                if inv.place(i.slot, i.entry, i.count).is_none() {
                    warn!(
                        "hearthmoor: save: item {} has no room at slot {}",
                        i.entry, i.slot
                    );
                }
            }
            inv
        }
        None => {
            let mut inv = super::realm::starting_kit();
            for q in &book.quest {
                if save.quests.get(&q.id).is_some_and(|s| s.done) {
                    for e in &q.reward.items {
                        let _ = inv.add(&zone.0.item, *e, 1);
                    }
                }
            }
            inv
        }
    };
    Belongings::new(inv, name)
}

/// Writes the game when a quest moved, a while after a skill did, and on the way out.
pub(super) fn autosave(
    time: Res<Time<Real>>,
    mut since: Local<f32>,
    mut exits: MessageReader<AppExit>,
    mut skills: ResMut<Skills>,
    mut quests: ResMut<Quests>,
    mut b: ResMut<Belongings>,
) {
    *since += time.delta_secs();
    let exiting = exits.read().count() > 0;
    let due = quests.dirty || b.dirty || (skills.dirty && *since >= SKILL_SAVE_EVERY);
    if !(due || exiting && skills.dirty) {
        return;
    }
    write(&snapshot(&skills, &quests, &b));
    skills.dirty = false;
    quests.dirty = false;
    b.dirty = false;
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
        save.name = Some("Aldric".into());
        save.items = Some(vec![
            ItemSave {
                slot: 15,
                entry: 25,
                count: 1,
            },
            ItemSave {
                slot: 23,
                entry: 6070,
                count: 1,
            },
        ]);
        let text = toml::to_string(&save).unwrap();
        assert_eq!(toml::from_str::<SaveFile>(&text).unwrap(), save);
    }

    #[test]
    fn a_save_from_before_items_gets_the_kit_and_its_rewards() {
        let book = super::super::quests::Book::northshire();
        let zone = super::super::data::Zone::load_or_empty();
        let mut save = SaveFile::default();
        save.quests.insert(
            "wolves".into(),
            QuestSave {
                done: true,
                progress: vec![6],
            },
        );
        let b = belongings(&save, &book, &zone);
        assert_eq!(b.name, "Recruit");
        assert_eq!(b.inv.get(15).map(|s| s.entry), Some(25));
        // The bracers come only with the zone file's item rows, which a clone without data lacks.
        if zone.item(6070).is_some() {
            assert!(b.inv.holds(6070));
        }
        let fresh = belongings(&SaveFile::default(), &book, &zone);
        assert!(!fresh.inv.holds(6070));
    }
}
