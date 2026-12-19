//! The save game, `benilla-config/hearthmoor/save.toml`: the hero's name, skill XP, combat style,
//! quest progress and belongings. Read once at start, written a few seconds after a skill changes,
//! at once after a quest step, an item move or a style change, and on exit.
//!
//! Every save carries a `version`. A save from an older build is upgraded on load, one step of
//! [`MIGRATIONS`] at a time, after a copy of it is kept as `save.toml.v<N>.bak`. A save from a newer
//! build is never overwritten: the game runs without saving instead.

use std::collections::BTreeMap;

use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use super::quests::Quests;
use super::realm::Belongings;
use super::skills::{self, CombatStyle, Skills};

/// Seconds a skill change may wait before it is written.
const SKILL_SAVE_EVERY: f32 = 10.0;

/// One step up the save format: `MIGRATIONS[n]` turns a version `n` save into version `n + 1`. It
/// works on the raw TOML, so it can rename or reshape what the current [`SaveFile`] no longer reads.
///
/// How to change the save format: add a step at the end, which bumps [`CURRENT`]; old steps never
/// change. A field that reads as its default when absent needs only an empty step for the stamp. A
/// step that needs a rule the game has since changed keeps its own copy of the old rule here, as
/// 3 -> 4 does the old XP curve, and a change to the XP curve [`skills::xp_for_level`] freezes the
/// current one here first, for the step that converts from it. Add a test that a save of the last
/// version upgrades as intended, and keep the oldest fixture upgrading all the way.
type Migration = fn(&mut toml::Table);

const MIGRATIONS: &[Migration] = &[
    // 0 -> 1: the format as it was before saves were versioned; only the stamp is new.
    |_| {},
    // 1 -> 2: the purse. A save from before it has none, which reads as 0.
    |_| {},
    // 2 -> 3: durability lost per item. A save from before it has gear as new.
    |_| {},
    // 3 -> 4: Attack, Strength and Defence on RuneScape's curve replace Melee, Defence, Heroic
    // Strike and Thunder Clap; the combat style is new and reads as Accurate.
    v3_combat_skills,
];

/// Version 3's skill curve, Hearthmoor's own: `40 · (level − 1)^2.2` XP to reach a level, capped at
/// 99.
fn v3_xp_for_level(level: u32) -> u64 {
    if level <= 1 {
        return 0;
    }
    (40.0 * f64::from(level - 1).powf(2.2)).round() as u64
}

fn v3_level_for_xp(xp: u64) -> u32 {
    let mut l = 1;
    while l < skills::MAX_LEVEL && xp >= v3_xp_for_level(l + 1) {
        l += 1;
    }
    l
}

/// Version 3 XP as version 4 XP: the same level, and the same share of the way to the next one, on
/// [`skills::xp_for_level`]. Level 99 is version 4's level 99.
fn v4_xp_from_v3(xp: u64) -> u64 {
    let l = v3_level_for_xp(xp);
    if l >= skills::MAX_LEVEL {
        return skills::xp_for_level(l);
    }
    let (a, b) = (v3_xp_for_level(l), v3_xp_for_level(l + 1));
    let (na, nb) = (skills::xp_for_level(l), skills::xp_for_level(l + 1));
    let into = u128::from(xp - a) * u128::from(nb - na) / u128::from(b - a);
    na + into as u64
}

/// 3 -> 4, converting by level: Attack and Strength take the old Melee level, Defence keeps its own,
/// and the ability skills go, since abilities no longer level. Quests are untouched, so the quest
/// that taught Thunder Clap stays done; it asked for Melee 5, which is now Strength 5.
fn v3_combat_skills(save: &mut toml::Table) {
    let Some(toml::Value::Table(xp)) = save.get_mut("xp") else {
        return;
    };
    let old = |xp: &mut toml::Table, key: &str| match xp.remove(key) {
        Some(toml::Value::Integer(v)) => Some(v.max(0) as u64),
        _ => None,
    };
    let melee = old(xp, "melee");
    let defence = old(xp, "defence");
    for gone in ["heroic_strike", "thunder_clap"] {
        xp.remove(gone);
    }
    let new = |v: u64| toml::Value::Integer(v4_xp_from_v3(v).min(i64::MAX as u64) as i64);
    if let Some(m) = melee {
        xp.insert("attack".into(), new(m));
        xp.insert("strength".into(), new(m));
    }
    if let Some(d) = defence {
        xp.insert("defence".into(), new(d));
    }
}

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
    /// The combat style by name, lower case; Accurate when absent or unknown.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) style: Option<String>,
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

impl SaveFile {
    /// The combat style the hero last fought in.
    pub(super) fn style(&self) -> CombatStyle {
        self.style
            .as_deref()
            .and_then(|key| CombatStyle::ALL.into_iter().find(|s| style_key(*s) == key))
            .unwrap_or_default()
    }
}

/// The key a combat style is saved by: its name in lower case.
fn style_key(style: CombatStyle) -> String {
    style.name().to_ascii_lowercase()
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

fn snapshot(skills: &Skills, style: CombatStyle, quests: &Quests, b: &Belongings) -> SaveFile {
    let mut save = SaveFile {
        version: CURRENT,
        style: Some(style_key(style)),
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

/// Writes the game when a quest or the style moved, a while after a skill did, and on the way out.
#[allow(clippy::too_many_arguments)]
pub(super) fn autosave(
    time: Res<Time<Real>>,
    mut since: Local<f32>,
    mut saved_style: Local<Option<CombatStyle>>,
    mut exits: MessageReader<AppExit>,
    lock: Res<SaveLock>,
    style: Res<CombatStyle>,
    mut skills: ResMut<Skills>,
    mut quests: ResMut<Quests>,
    mut b: ResMut<Belongings>,
) {
    *since += time.delta_secs();
    // The style as loaded counts as saved, so a start alone writes nothing.
    let style_moved = *saved_style.get_or_insert(*style) != *style;
    let exiting = exits.read().count() > 0;
    let due =
        quests.dirty || b.dirty || style_moved || (skills.dirty && *since >= SKILL_SAVE_EVERY);
    if !(due || exiting && skills.dirty) {
        return;
    }
    if lock.writable {
        write(&snapshot(&skills, *style, &quests, &b));
    }
    *saved_style = Some(*style);
    skills.dirty = false;
    quests.dirty = false;
    b.dirty = false;
    *since = 0.0;
}

#[cfg(test)]
mod tests {
    use super::super::skills::{Skill, MAX_LEVEL};
    use super::*;

    /// A version 3 save, the last before Attack and Strength: Melee 7 halfway to 8, Defence 3,
    /// Heroic Strike 5, Thunder Clap 2, and the Thunder Clap quest handed in.
    const V3_SAVE: &str = include_str!("../fixtures/save-v3.toml");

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
        // Melee 1, 12 of the 40 to level 2: Attack and Strength 1, 12/40 of the 83.
        assert_eq!((save.xp["attack"], save.xp["strength"]), (24, 24));
        assert!(!save.xp.contains_key("melee"));
        assert!(save.quests.is_empty());
        assert_eq!(save.style(), CombatStyle::Accurate);
    }

    /// Converted by level: Attack and Strength from Melee, Defence from Defence, each the same
    /// share of the way to its next level; the ability skills dropped; quests and the rest kept.
    #[test]
    fn a_version_3_save_converts_its_skills_by_level() {
        let Parsed::Ok { save, from } = parse(V3_SAVE) else {
            panic!("didn't read");
        };
        assert_eq!((from, save.version), (3, 4));
        // Melee 2,477: 416 of the 832 from 7 to 8. New 7 is 650 and 8 is 801: 650 + 416·151/832.
        // Defence 184, exactly level 3, is the new level 3's 174.
        let want: BTreeMap<String, u64> = [("attack", 725), ("defence", 174), ("strength", 725)]
            .into_iter()
            .map(|(k, v)| (k.to_string(), v))
            .collect();
        assert_eq!(save.xp, want, "no old keys left");
        let skills = Skills::from_save(&save);
        for (skill, level) in [
            (Skill::Attack, 7),
            (Skill::Strength, 7),
            (Skill::Defence, 3),
        ] {
            assert_eq!(skills.level(skill), level, "{skill:?}");
        }
        for skill in [Skill::Attack, Skill::Strength] {
            assert!((skills.progress(skill) - 0.5).abs() < 0.01, "{skill:?}");
        }
        assert_eq!(skills.progress(Skill::Defence), 0.0);
        // Thunder Clap stays taught: its quest is still done, and Strength 7 meets its level 5.
        assert!(save.quests["thunder"].done);
        let quests = Quests::new(super::super::quests::Book::northshire(), &save);
        assert!(quests.unlocked("thunder_clap"));
        let clap = super::super::abilities::book()
            .ability("thunder_clap")
            .unwrap();
        assert!(clap.unlocked_at(skills.level(clap.unlock.skill)));
        assert_eq!((save.name.as_deref(), save.money), (Some("Aldric"), 245));
        assert_eq!(
            save.items.as_ref().map(|i| (i.len(), i[0].lost)),
            Some((2, 4))
        );
        assert_eq!(save.style(), CombatStyle::Accurate);
    }

    /// Every old level lands on the same new level, and progress within it never runs backwards.
    #[test]
    fn the_conversion_keeps_every_level() {
        let mut last = 0;
        for xp in (0..v3_xp_for_level(MAX_LEVEL) + 50).step_by(97) {
            let new = v4_xp_from_v3(xp);
            assert_eq!(
                skills::level_for_xp(new),
                v3_level_for_xp(xp),
                "old XP {xp}"
            );
            assert!(new >= last, "old XP {xp}");
            last = new;
        }
        for level in 1..=MAX_LEVEL {
            assert_eq!(
                v4_xp_from_v3(v3_xp_for_level(level)),
                skills::xp_for_level(level),
                "level {level}"
            );
        }
        assert_eq!(v4_xp_from_v3(u64::MAX), skills::xp_for_level(MAX_LEVEL));
    }

    #[test]
    fn a_save_from_before_versions_upgrades_with_everything_kept() {
        let Parsed::Ok { save, from } = parse(V0_SAVE) else {
            panic!("didn't read");
        };
        assert_eq!(from, 0);
        assert_eq!(save.version, CURRENT);
        assert_eq!(save.name.as_deref(), Some("Aldric"));
        // Melee 2,300 is level 7, 239 of 832 into it; Defence 410 is level 3, 226 of 264.
        assert_eq!(save.xp.len(), 3);
        assert_eq!(save.xp["attack"], 650 + 239 * 151 / 832);
        assert_eq!(save.xp["strength"], save.xp["attack"]);
        assert_eq!(save.xp["defence"], 174 + 226 * 102 / 264);
        assert!(save.quests["wolves"].done);
        assert_eq!(save.quests["discipline"].progress, vec![2]);
        let items = save.items.unwrap();
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].count, 1);
    }

    #[test]
    fn every_version_upgrades_to_the_current_one() {
        for v in 0..=CURRENT {
            let Parsed::Ok { save, from } = parse(&format!("version = {v}\n[xp]\ndefence = 184\n"))
            else {
                panic!("version {v} didn't read");
            };
            // 184 is the old curve's level 3, which is 174 on the new one; a version 4 save
            // already holds new XP, so it is kept as it is.
            let want = if v < 4 { 174 } else { 184 };
            assert_eq!((from, save.version, save.xp["defence"]), (v, CURRENT, want));
        }
    }

    #[test]
    fn a_save_from_a_newer_build_is_refused() {
        assert_eq!(CURRENT, 4);
        assert_eq!(parse("version = 5\n"), Parsed::Newer(5));
        assert_eq!(
            parse(&format!("version = {}\n", CURRENT + 1)),
            Parsed::Newer(CURRENT + 1)
        );
    }

    #[test]
    fn the_style_reads_back_and_an_unknown_one_is_accurate() {
        for style in CombatStyle::ALL {
            let save = SaveFile {
                style: Some(style_key(style)),
                ..default()
            };
            assert_eq!(save.style(), style);
        }
        let odd = SaveFile {
            style: Some("berserk".into()),
            ..default()
        };
        assert_eq!(odd.style(), CombatStyle::Accurate);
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
        save.xp.insert("attack".into(), 725);
        save.xp.insert("defence".into(), 77);
        save.style = Some(style_key(CombatStyle::Aggressive));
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
        assert!(text.contains("style = \"aggressive\""), "{text}");
        let Parsed::Ok { save: back, from } = parse(&text) else {
            panic!("didn't read");
        };
        assert_eq!(from, CURRENT);
        assert_eq!(back.style(), CombatStyle::Aggressive);
        assert_eq!(back, save);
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
