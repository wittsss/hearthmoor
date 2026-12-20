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
    // 4 -> 5: learned crafting recipes and Mining/Blacksmithing skills; finishing "Scrap for the
    // Forge" grants the copper_dagger recipe.
    v4_recipes,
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

/// 4 -> 5: seeds `"copper_dagger"` into `recipes` when `quests.scrap.done == true`; otherwise
/// leaves `recipes` absent so it reads as empty.
fn v4_recipes(save: &mut toml::Table) {
    let scrap_done = save
        .get("quests")
        .and_then(toml::Value::as_table)
        .and_then(|q| q.get("scrap"))
        .and_then(toml::Value::as_table)
        .and_then(|s| s.get("done"))
        .and_then(toml::Value::as_bool)
        .unwrap_or(false);
    if !scrap_done {
        return;
    }
    let entry = save
        .entry("recipes")
        .or_insert_with(|| toml::Value::Array(Vec::new()));
    if let toml::Value::Array(recipes) = entry {
        if !recipes.iter().any(|v| v.as_str() == Some("copper_dagger")) {
            recipes.push(toml::Value::String("copper_dagger".into()));
        }
    }
}

/// Serializes exact whole XP values as TOML integers and fractional XP as TOML floats, while
/// accepting either on load and rejecting negative or non-finite values.
mod xp_map {
    use std::collections::BTreeMap;

    use serde::de::{self, Deserialize, Deserializer, Visitor};
    use serde::ser::{self, SerializeMap, Serializer};

    /// `2^63`, exact in `f64`; any whole number in `0.0..I64_EXCLUSIVE_UPPER` fits in `i64`.
    const I64_EXCLUSIVE_UPPER: f64 = 9_223_372_036_854_775_808.0;

    struct XpValue(f64);

    impl<'de> serde::Deserialize<'de> for XpValue {
        fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
            struct XpVisitor;

            impl Visitor<'_> for XpVisitor {
                type Value = XpValue;

                fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                    f.write_str("a non-negative finite number")
                }

                fn visit_i64<E: de::Error>(self, v: i64) -> Result<Self::Value, E> {
                    if v < 0 {
                        return Err(E::custom("xp cannot be negative"));
                    }
                    Ok(XpValue(v as f64))
                }

                fn visit_u64<E: de::Error>(self, v: u64) -> Result<Self::Value, E> {
                    Ok(XpValue(v as f64))
                }

                fn visit_f64<E: de::Error>(self, v: f64) -> Result<Self::Value, E> {
                    if !v.is_finite() || v < 0.0 {
                        return Err(E::custom("xp must be finite and non-negative"));
                    }
                    Ok(XpValue(if v == 0.0 { 0.0 } else { v }))
                }
            }

            deserializer.deserialize_any(XpVisitor)
        }
    }

    pub(super) fn serialize<S: Serializer>(
        map: &BTreeMap<String, f64>,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        let mut s = serializer.serialize_map(Some(map.len()))?;
        for (k, &v) in map {
            if !v.is_finite() || v < 0.0 {
                return Err(ser::Error::custom(format!(
                    "xp for {k} must be finite and non-negative"
                )));
            }
            if v.fract() == 0.0 && v < I64_EXCLUSIVE_UPPER {
                s.serialize_entry(k, &(v as i64))?;
            } else {
                s.serialize_entry(k, &v)?;
            }
        }
        s.end()
    }

    pub(super) fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<BTreeMap<String, f64>, D::Error> {
        let raw = BTreeMap::<String, XpValue>::deserialize(deserializer)?;
        Ok(raw.into_iter().map(|(k, v)| (k, v.0)).collect())
    }
}

/// Sorts and deduplicates recipe keys so saved files stay canonical.
pub(super) fn normalize_recipes(recipes: &mut Vec<String>) {
    recipes.sort();
    recipes.dedup();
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
    /// XP by skill key (supports exact fractional XP such as 17.5).
    #[serde(default, with = "xp_map")]
    pub(super) xp: BTreeMap<String, f64>,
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
    /// Learned crafting recipes, by semantic key (sorted and deduplicated).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(super) recipes: Vec<String>,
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

/// Whether the save on disk may be written, plus the recipes loaded from disk so autosave
/// preserves them until a crafting resource owns them.
#[derive(Resource, Debug, Clone, PartialEq)]
pub(super) struct SaveLock {
    pub(super) writable: bool,
    pub(super) preserved_recipes: Vec<String>,
}

impl SaveLock {
    fn new(writable: bool, mut recipes: Vec<String>) -> Self {
        normalize_recipes(&mut recipes);
        Self {
            writable,
            preserved_recipes: recipes,
        }
    }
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
    match toml::Value::Table(table).try_into::<SaveFile>() {
        Ok(mut save) => {
            normalize_recipes(&mut save.recipes);
            Parsed::Ok { save, from }
        }
        Err(e) => Parsed::Unreadable(e.to_string()),
    }
}

/// The save on disk, or a fresh game, and whether it may be written back.
pub(super) fn read() -> (SaveFile, SaveLock) {
    let fresh = (SaveFile::default(), SaveLock::new(true, Vec::new()));
    let Some(path) = save_path() else {
        return fresh;
    };
    let Ok(text) = std::fs::read_to_string(&path) else {
        return fresh;
    };
    match parse(&text) {
        Parsed::Ok { save, from } => {
            let recipes = save.recipes.clone();
            if from < CURRENT {
                // The old file, as it was, before the first write replaces it.
                let bak = path.with_extension(format!("toml.v{from}.bak"));
                if let Err(e) = std::fs::copy(&path, &bak) {
                    warn!(
                        "hearthmoor: couldn't back up the save to {}: {e}",
                        bak.display()
                    );
                    return (save, SaveLock::new(false, recipes));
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
            (save, SaveLock::new(true, recipes))
        }
        Parsed::Newer(v) => {
            warn!(
                "hearthmoor: {} is save version {v}, from a newer build than this one ({CURRENT}). \
                 Playing without saving, so it is left as it is.",
                path.display()
            );
            (SaveFile::default(), SaveLock::new(false, Vec::new()))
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

pub(super) fn snapshot(
    skills: &Skills,
    style: CombatStyle,
    quests: &Quests,
    b: &Belongings,
    recipes: &[String],
) -> SaveFile {
    let mut recipes = recipes.to_vec();
    normalize_recipes(&mut recipes);
    let mut save = SaveFile {
        version: CURRENT,
        style: Some(style_key(style)),
        recipes,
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

/// Writes the game when a quest, recipe list, or style moved, a while after a skill did, and on
/// the way out.
#[allow(clippy::too_many_arguments)]
pub(super) fn autosave(
    time: Res<Time<Real>>,
    mut since: Local<f32>,
    mut saved_style: Local<Option<CombatStyle>>,
    mut saved_recipes_rev: Local<Option<u32>>,
    mut exits: MessageReader<AppExit>,
    lock: Res<SaveLock>,
    style: Res<CombatStyle>,
    recipes: Res<super::craft::KnownRecipes>,
    mut skills: ResMut<Skills>,
    mut quests: ResMut<Quests>,
    mut b: ResMut<Belongings>,
) {
    *since += time.delta_secs();
    // The style and recipes as loaded count as saved, so a start alone writes nothing.
    let style_moved = *saved_style.get_or_insert(*style) != *style;
    let recipes_moved = *saved_recipes_rev.get_or_insert(recipes.rev) != recipes.rev;
    let exiting = exits.read().count() > 0;
    let due = quests.dirty
        || b.dirty
        || style_moved
        || recipes_moved
        || (skills.dirty && *since >= SKILL_SAVE_EVERY);
    if !(due || exiting && skills.dirty) {
        return;
    }
    if lock.writable {
        let mut combined = lock.preserved_recipes.clone();
        combined.extend(recipes.to_saved());
        write(&snapshot(&skills, *style, &quests, &b, &combined));
    }
    *saved_style = Some(*style);
    *saved_recipes_rev = Some(recipes.rev);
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

    /// A version 4 save, the last before crafting recipes and Mining/Blacksmithing: Attack 7,
    /// Strength 7, Defence 3, Aggressive style, and "Scrap for the Forge" handed in.
    const V4_SAVE: &str = include_str!("../fixtures/save-v4.toml");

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
        assert_eq!((save.xp["attack"], save.xp["strength"]), (24.0, 24.0));
        assert!(!save.xp.contains_key("melee"));
        assert!(save.quests.is_empty());
        assert!(save.recipes.is_empty());
        assert_eq!(save.style(), CombatStyle::Accurate);
    }

    /// Converted by level: Attack and Strength from Melee, Defence from Defence, each the same
    /// share of the way to its next level; the ability skills dropped; quests and the rest kept.
    #[test]
    fn a_version_3_save_converts_its_skills_by_level() {
        let Parsed::Ok { save, from } = parse(V3_SAVE) else {
            panic!("didn't read");
        };
        assert_eq!((from, save.version), (3, CURRENT));
        // Melee 2,477: 416 of the 832 from 7 to 8. New 7 is 650 and 8 is 801: 650 + 416·151/832.
        // Defence 184, exactly level 3, is the new level 3's 174.
        let want: BTreeMap<String, f64> =
            [("attack", 725.0), ("defence", 174.0), ("strength", 725.0)]
                .into_iter()
                .map(|(k, v)| (k.to_string(), v))
                .collect();
        assert_eq!(save.xp, want, "no old keys left");
        assert!(save.recipes.is_empty());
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
        assert_eq!(save.xp["attack"], (650 + 239 * 151 / 832) as f64);
        assert_eq!(save.xp["strength"], save.xp["attack"]);
        assert_eq!(save.xp["defence"], (174 + 226 * 102 / 264) as f64);
        assert!(save.quests["wolves"].done);
        assert_eq!(save.quests["discipline"].progress, vec![2]);
        assert!(save.recipes.is_empty());
        let items = save.items.unwrap();
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].count, 1);
    }

    #[test]
    fn a_version_4_save_seeds_copper_dagger_when_scrap_is_done() {
        let Parsed::Ok { save, from } = parse(V4_SAVE) else {
            panic!("didn't read");
        };
        assert_eq!((from, save.version), (4, CURRENT));
        assert_eq!(save.recipes, vec!["copper_dagger".to_string()]);
        assert_eq!(save.style(), CombatStyle::Aggressive);
        assert_eq!(save.xp["attack"], 725.0);
        assert_eq!(save.xp["strength"], 725.0);
        assert_eq!(save.xp["defence"], 174.0);
        let skills = Skills::from_save(&save);
        assert_eq!(skills.level(Skill::Attack), 7);
        assert_eq!(skills.level(Skill::Mining), 1);
        assert_eq!(skills.level(Skill::Blacksmithing), 1);
    }

    #[test]
    fn a_version_4_save_without_scrap_done_leaves_recipes_empty() {
        let v4_no_scrap = r#"
version = 4
name = "Aldric"
[xp]
attack = 120
[quests.scrap]
done = false
progress = [3]
"#;
        let Parsed::Ok { save, from } = parse(v4_no_scrap) else {
            panic!("didn't read");
        };
        assert_eq!((from, save.version), (4, CURRENT));
        assert!(save.recipes.is_empty());
    }

    #[test]
    fn every_version_upgrades_to_the_current_one() {
        for v in 0..=CURRENT {
            let Parsed::Ok { save, from } = parse(&format!("version = {v}\n[xp]\ndefence = 184\n"))
            else {
                panic!("version {v} didn't read");
            };
            // 184 is the old curve's level 3, which is 174 on the new one; a version 4+ save
            // already holds new XP, so it is kept as it is.
            let want = if v < 4 { 174.0 } else { 184.0 };
            assert_eq!((from, save.version, save.xp["defence"]), (v, CURRENT, want));
        }
    }

    #[test]
    fn a_save_from_a_newer_build_is_refused() {
        assert_eq!(CURRENT, 5);
        assert_eq!(parse("version = 6\n"), Parsed::Newer(6));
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
        assert!(matches!(
            parse("version = 5\n[xp]\nmining = -1\n"),
            Parsed::Unreadable(_)
        ));
        assert!(matches!(
            parse("version = 5\n[xp]\nmining = -0.5\n"),
            Parsed::Unreadable(_)
        ));
        assert!(matches!(
            parse("version = 5\n[xp]\nmining = nan\n"),
            Parsed::Unreadable(_)
        ));
        assert!(matches!(
            parse("version = 5\n[xp]\nmining = inf\n"),
            Parsed::Unreadable(_)
        ));
    }

    #[test]
    fn a_save_round_trips() {
        let mut save = SaveFile::default();
        save.xp.insert("attack".into(), 725.0);
        save.xp.insert("defence".into(), 77.0);
        save.xp.insert("mining".into(), 17.5);
        save.xp.insert("blacksmithing".into(), 25.0);
        save.style = Some(style_key(CombatStyle::Aggressive));
        save.quests.insert(
            "wolves".into(),
            QuestSave {
                done: false,
                progress: vec![3],
            },
        );
        save.name = Some("Aldric".into());
        save.recipes = vec![
            "smelt_copper".into(),
            "copper_dagger".into(),
            "smelt_copper".into(),
        ];
        normalize_recipes(&mut save.recipes);
        assert_eq!(
            save.recipes,
            vec!["copper_dagger".to_string(), "smelt_copper".to_string()]
        );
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
        assert!(text.contains("attack = 725\n"), "{text}");
        assert!(text.contains("mining = 17.5\n"), "{text}");
        assert!(text.contains("blacksmithing = 25\n"), "{text}");
        let Parsed::Ok { save: back, from } = parse(&text) else {
            panic!("didn't read");
        };
        assert_eq!(from, CURRENT);
        assert_eq!(back.style(), CombatStyle::Aggressive);
        assert_eq!(back, save);

        let skills = Skills::from_save(&back);
        assert_eq!(skills.xp(Skill::Attack), 725);
        assert_eq!(skills.xp(Skill::Mining), 17);
        assert_eq!(skills.xp_exact(Skill::Mining), 17.5);
        assert_eq!(skills.xp(Skill::Blacksmithing), 25);
        assert_eq!(skills.xp_exact(Skill::Blacksmithing), 25.0);
    }

    #[test]
    fn snapshot_preserves_and_normalizes_recipes() {
        let book = super::super::quests::Book::northshire();
        let zone = super::super::data::Zone::load_or_empty();
        let Parsed::Ok { save: upgraded, .. } = parse(V4_SAVE) else {
            panic!("didn't read v4");
        };
        let lock = SaveLock::new(true, upgraded.recipes.clone());
        let skills = Skills::from_save(&upgraded);
        let quests = Quests::new(book, &upgraded);
        let b = belongings(&upgraded, &quests.book, &zone);
        let snap = snapshot(
            &skills,
            upgraded.style(),
            &quests,
            &b,
            &lock.preserved_recipes,
        );
        assert_eq!(snap.version, CURRENT);
        assert_eq!(snap.recipes, vec!["copper_dagger".to_string()]);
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
