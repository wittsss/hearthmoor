//! The save game, `benilla-config/hearthmoor/save.toml`: the hero's name, skill XP, quest progress
//! and belongings. Read once at start, written a few seconds after a skill changes, at once after a
//! quest step or an item move, and on exit.
//!
//! Every save carries a `version`. A save from an older build is upgraded on load, one step of
//! [`MIGRATIONS`] at a time, after a copy of it is kept as `save.toml.v<N>.bak`. A save from a newer
//! build is never overwritten: the game runs without saving instead.

use std::collections::BTreeMap;

use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use super::quests::Quests;
use super::realm::Belongings;
use super::skills::Skills;

/// Seconds a skill change may wait before it is written.
const SKILL_SAVE_EVERY: f32 = 10.0;

/// One step up the save format: `MIGRATIONS[n]` turns a version `n` save into version `n + 1`. It
/// works on the raw TOML, so it can rename or reshape what the current [`SaveFile`] no longer reads.
/// A new format adds a step at the end; old steps never change.
type Migration = fn(&mut toml::Table);

const MIGRATIONS: &[Migration] = &[
    // 0 -> 1: the format as it was before saves were versioned; only the stamp is new.
    |_| {},
    // 1 -> 2: the purse. A save from before it has none, which reads as 0.
    |_| {},
    // 2 -> 3: durability lost per item. A save from before it has gear as new.
    |_| {},
];

/// The version this build writes.
pub(super) const CURRENT: u32 = MIGRATIONS.len() as u32;

#[derive(Serialize, Deserialize, Default, Debug, PartialEq)]
pub(super) struct SaveFile {
    /// The format version; 0 in a save from before versions.
    #[serde(default)]
    pub(super) version: u32,
    /// The hero's name; "Recruit" when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) name: Option<String>,
    /// Copper in the purse.
    #[serde(default)]
    pub(super) money: u32,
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
    /// Durability points lost.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub(super) lost: u32,
}

fn is_zero(n: &u32) -> bool {
    *n == 0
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
    benilla_app::config_dir().map(|h| h.join("hearthmoor").join("save.toml"))
}

/// Whether the save on disk may be written. False when it came from a newer build, which this one
/// must not overwrite.
#[derive(Resource, Debug, Clone, Copy, PartialEq)]
pub(super) struct SaveLock {
    pub(super) writable: bool,
}

#[derive(Debug, PartialEq)]
enum Parsed {
    /// Read, and if it was older, upgraded; `from` is the version on disk.
    Ok {
        save: SaveFile,
        from: u32,
    },
    /// From a build newer than this one.
    Newer(u32),
    Unreadable(String),
}

/// Reads a save's text, upgrading it to [`CURRENT`].
fn parse(text: &str) -> Parsed {
    let mut table: toml::Table = match toml::from_str(text) {
        Ok(t) => t,
        Err(e) => return Parsed::Unreadable(e.to_string()),
    };
    let from = match table.get("version") {
        None => 0,
        Some(toml::Value::Integer(v)) if *v >= 0 => *v as u32,
        Some(v) => return Parsed::Unreadable(format!("version is {v}, not a whole number")),
    };
    if from > CURRENT {
        return Parsed::Newer(from);
    }
    for step in &MIGRATIONS[from as usize..] {
        step(&mut table);
    }
    table.insert("version".into(), toml::Value::Integer(CURRENT.into()));
    match toml::Value::Table(table).try_into() {
        Ok(save) => Parsed::Ok { save, from },
        Err(e) => Parsed::Unreadable(e.to_string()),
    }
}

/// The save on disk, or a fresh game, and whether it may be written back.
pub(super) fn read() -> (SaveFile, SaveLock) {
    let fresh = (SaveFile::default(), SaveLock { writable: true });
    let Some(path) = save_path() else {
        return fresh;
    };
    let Ok(text) = std::fs::read_to_string(&path) else {
        return fresh;
    };
    match parse(&text) {
        Parsed::Ok { save, from } => {
            if from < CURRENT {
                // The old file, as it was, before the first write replaces it.
                let bak = path.with_extension(format!("toml.v{from}.bak"));
                if let Err(e) = std::fs::copy(&path, &bak) {
                    warn!(
                        "hearthmoor: couldn't back up the save to {}: {e}",
                        bak.display()
                    );
                    return (save, SaveLock { writable: false });
                }
                write(&save);
                info!(
                    "hearthmoor: upgraded {} from version {from} to {CURRENT} (old copy {})",
                    path.display(),
                    bak.display()
                );
            } else {
                info!("hearthmoor: loaded {}", path.display());
            }
            (save, SaveLock { writable: true })
        }
        Parsed::Newer(v) => {
            warn!(
                "hearthmoor: {} is save version {v}, from a newer build than this one ({CURRENT}). \
                 Playing without saving, so it is left as it is.",
                path.display()
            );
            (SaveFile::default(), SaveLock { writable: false })
        }
        Parsed::Unreadable(e) => {
            // Kept aside rather than overwritten, so a bad edit never costs the game.
            let aside = path.with_extension("toml.unreadable");
            let _ = std::fs::copy(&path, &aside);
            warn!(
                "hearthmoor: {} unreadable, starting fresh (copied to {}): {e}",
                path.display(),
                aside.display()
            );
            fresh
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
    let mut save = SaveFile {
        version: CURRENT,
        ..default()
    };
    skills.write_save(&mut save);
    quests.write_save(&mut save);
    save.name = Some(b.name.clone());
    save.money = b.money;
    save.items = Some(
        b.inv
            .items()
            .map(|(slot, s)| ItemSave {
                slot,
                entry: s.entry,
                count: s.count,
                lost: s.lost,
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
                } else {
                    inv.set_lost(i.slot, i.lost);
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
    Belongings::new(inv, name, save.money)
}

/// Writes the game when a quest moved, a while after a skill did, and on the way out.
pub(super) fn autosave(
    time: Res<Time<Real>>,
    mut since: Local<f32>,
    mut exits: MessageReader<AppExit>,
    lock: Res<SaveLock>,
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
    if lock.writable {
        write(&snapshot(&skills, &quests, &b));
    }
    skills.dirty = false;
    quests.dirty = false;
    b.dirty = false;
    *since = 0.0;
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A save written before versions, as the game wrote it on 2026-12-18.
    const V0_SAVE: &str = r#"
name = "Aldric"

[xp]
defence = 410
heroic_strike = 120
melee = 2300

[quests.wolves]
done = true
progress = [6]

[quests.discipline]
progress = [2]

[[items]]
slot = 15
entry = 25

[[items]]
slot = 23
entry = 6070
count = 1
"#;

    #[test]
    fn an_old_skills_only_save_still_reads() {
        let Parsed::Ok { save, from } = parse("[xp]\nmelee = 12\n") else {
            panic!("didn't read");
        };
        assert_eq!(from, 0);
        assert_eq!(save.xp["melee"], 12);
        assert!(save.quests.is_empty());
    }

    #[test]
    fn a_save_from_before_versions_upgrades_with_everything_kept() {
        let Parsed::Ok { save, from } = parse(V0_SAVE) else {
            panic!("didn't read");
        };
        assert_eq!(from, 0);
        assert_eq!(save.version, CURRENT);
        assert_eq!(save.name.as_deref(), Some("Aldric"));
        assert_eq!(save.xp["melee"], 2300);
        assert_eq!(save.xp["heroic_strike"], 120);
        assert!(save.quests["wolves"].done);
        assert_eq!(save.quests["discipline"].progress, vec![2]);
        let items = save.items.unwrap();
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].count, 1);
    }

    #[test]
    fn every_version_upgrades_to_the_current_one() {
        for v in 0..=CURRENT {
            let Parsed::Ok { save, from } = parse(&format!("version = {v}\n[xp]\nmelee = 5\n"))
            else {
                panic!("version {v} didn't read");
            };
            assert_eq!((from, save.version, save.xp["melee"]), (v, CURRENT, 5));
        }
    }

    #[test]
    fn a_save_from_a_newer_build_is_refused() {
        assert_eq!(
            parse(&format!("version = {}\n", CURRENT + 1)),
            Parsed::Newer(CURRENT + 1)
        );
    }

    #[test]
    fn a_broken_save_is_unreadable() {
        assert!(matches!(parse("xp = ["), Parsed::Unreadable(_)));
        assert!(matches!(parse("version = -1"), Parsed::Unreadable(_)));
        assert!(matches!(parse("version = \"two\""), Parsed::Unreadable(_)));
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
                lost: 4,
            },
            ItemSave {
                slot: 23,
                entry: 6070,
                count: 1,
                lost: 0,
            },
        ]);
        save.version = CURRENT;
        let text = toml::to_string(&save).unwrap();
        assert!(text.starts_with(&format!("version = {CURRENT}")));
        assert_eq!(
            parse(&text),
            Parsed::Ok {
                save,
                from: CURRENT
            }
        );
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
