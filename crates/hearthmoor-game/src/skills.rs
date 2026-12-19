//! Skills that level 1–99 by use, RuneScape-style: Attack, Strength, Defence, Mining,
//! Blacksmithing, Herbalism and Alchemy, on RuneScape's XP curve. Abilities do not level; they
//! unlock at skill levels ([`super::abilities`]). Saved with the rest of the game by
//! [`super::save`].

use std::sync::LazyLock;

use bevy::prelude::*;
use serde::Deserialize;

use super::save::SaveFile;

pub(super) const MAX_LEVEL: u32 = 99;

/// Maximum exact integer XP representable in `f64` (`2^53`), far above level 99.
const MAX_XP: f64 = 9_007_199_254_740_992.0;

/// XP per point of damage, dealt or taken.
pub(super) const XP_PER_DAMAGE: f32 = 0.22;

/// Room for further skills: a new variant goes in [`Skill::ALL`], with its key, name and colour;
/// the XP array, the save and the skills window follow the list.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Skill {
    /// Accuracy; later, weapon unlocks.
    Attack,
    /// Maximum hit.
    Strength,
    /// Damage taken; later, armour unlocks.
    Defence,
    /// Gathering ore from veins.
    Mining,
    /// Smelting bars and forging gear.
    Blacksmithing,
    /// Gathering wild herbs.
    Herbalism,
    /// Brewing potions and elixirs from herbs.
    Alchemy,
}

impl Skill {
    pub(super) const ALL: [Skill; 7] = [
        Skill::Attack,
        Skill::Strength,
        Skill::Defence,
        Skill::Mining,
        Skill::Blacksmithing,
        Skill::Herbalism,
        Skill::Alchemy,
    ];

    pub(super) const COMBAT: [Skill; 3] = [Skill::Attack, Skill::Strength, Skill::Defence];

    pub(super) fn name(self) -> &'static str {
        match self {
            Skill::Attack => "Attack",
            Skill::Strength => "Strength",
            Skill::Defence => "Defence",
            Skill::Mining => "Mining",
            Skill::Blacksmithing => "Blacksmithing",
            Skill::Herbalism => "Herbalism",
            Skill::Alchemy => "Alchemy",
        }
    }

    /// The key the save file, the quest content and the ability data name it by.
    pub(super) fn key(self) -> &'static str {
        match self {
            Skill::Attack => "attack",
            Skill::Strength => "strength",
            Skill::Defence => "defence",
            Skill::Mining => "mining",
            Skill::Blacksmithing => "blacksmithing",
            Skill::Herbalism => "herbalism",
            Skill::Alchemy => "alchemy",
        }
    }

    pub(super) fn from_key(key: &str) -> Option<Skill> {
        Self::ALL.into_iter().find(|s| s.key() == key)
    }

    /// The bar colour, 0xRRGGBB.
    pub(super) fn color(self) -> u32 {
        match self {
            Skill::Attack => 0xE05A4C,
            Skill::Strength => 0xF2A53A,
            Skill::Defence => 0x5C9BE0,
            Skill::Mining => 0x4EC2B0,
            Skill::Blacksmithing => 0xC282D6,
            Skill::Herbalism => 0x6CC95B,
            Skill::Alchemy => 0xE07CB8,
        }
    }

    fn index(self) -> usize {
        Self::ALL.iter().position(|s| *s == self).unwrap_or(0)
    }
}

/// The stance the hero fights in, which decides the skill that damage dealt trains.
#[derive(Resource, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(super) enum CombatStyle {
    #[default]
    Accurate,
    Aggressive,
    Defensive,
}

impl CombatStyle {
    pub(super) const ALL: [CombatStyle; 3] = [
        CombatStyle::Accurate,
        CombatStyle::Aggressive,
        CombatStyle::Defensive,
    ];

    pub(super) fn name(self) -> &'static str {
        match self {
            CombatStyle::Accurate => "Accurate",
            CombatStyle::Aggressive => "Aggressive",
            CombatStyle::Defensive => "Defensive",
        }
    }

    /// The skill damage dealt in this style trains.
    pub(super) fn skill(self) -> Skill {
        match self {
            CombatStyle::Accurate => Skill::Attack,
            CombatStyle::Aggressive => Skill::Strength,
            CombatStyle::Defensive => Skill::Defence,
        }
    }
}

/// `xp_for_level(l)`: RuneScape's table. `points(L) = Σ floor(l + 300 · 2^(l/7))` for `l < L`, and
/// the XP for level `L` is `floor(points / 4)`: 83 for level 2, 1,154 for 10, 13,034,431 for 99.
static XP_TABLE: LazyLock<[u64; MAX_LEVEL as usize]> = LazyLock::new(|| {
    let mut table = [0; MAX_LEVEL as usize];
    let mut points = 0.0_f64;
    for level in 1..MAX_LEVEL {
        let l = f64::from(level);
        points += (l + 300.0 * (l / 7.0).exp2()).floor();
        table[level as usize] = (points / 4.0).floor() as u64;
    }
    table
});

/// XP needed to reach `level`.
pub(super) fn xp_for_level(level: u32) -> u64 {
    XP_TABLE[level.clamp(1, MAX_LEVEL) as usize - 1]
}

pub(super) fn level_for_xp(xp: u64) -> u32 {
    // The table's first entry is 0, so there is always a level.
    XP_TABLE.partition_point(|&needed| needed <= xp) as u32
}

#[derive(Resource)]
pub(super) struct Skills {
    xp: [f64; Skill::ALL.len()],
    /// Changed since the last save.
    pub(super) dirty: bool,
}

impl Skills {
    /// Whole XP accumulated for `s` (floored from exact fractional XP).
    pub(super) fn xp(&self, s: Skill) -> u64 {
        self.xp[s.index()].floor() as u64
    }

    /// Exact accumulated XP for `s`, preserving fractional awards such as 17.5 per ore.
    pub(super) fn xp_exact(&self, s: Skill) -> f64 {
        self.xp[s.index()]
    }

    pub(super) fn level(&self, s: Skill) -> u32 {
        level_for_xp(self.xp(s))
    }

    /// How far into the current level, 0..1; full at the cap.
    pub(super) fn progress(&self, s: Skill) -> f32 {
        let l = self.level(s);
        if l >= MAX_LEVEL {
            return 1.0;
        }
        let a = xp_for_level(l);
        let b = xp_for_level(l + 1);
        (self.xp(s) - a) as f32 / (b - a).max(1) as f32
    }

    /// The XP still needed for the next level.
    pub(super) fn to_next(&self, s: Skill) -> u64 {
        let l = self.level(s);
        if l >= MAX_LEVEL {
            return 0;
        }
        xp_for_level(l + 1).saturating_sub(self.xp(s))
    }

    /// The levels now, to read while the skills are trained.
    pub(super) fn levels(&self) -> impl Fn(Skill) -> u32 + Copy + use<> {
        let at = Skill::ALL.map(|s| self.level(s));
        move |s| at[s.index()]
    }

    pub(super) fn total_level(&self) -> u32 {
        Skill::ALL.iter().map(|s| self.level(*s)).sum()
    }

    /// The hero's combat level: the mean of the combat skills (Attack, Strength, Defence), which
    /// starts at 1 and tracks the creatures' levels as the zone's do.
    pub(super) fn combat_level(&self) -> u32 {
        let sum: u32 = Skill::COMBAT.iter().map(|s| self.level(*s)).sum();
        (sum / Skill::COMBAT.len() as u32).max(1)
    }

    /// Adds XP; the new level when it crossed one.
    pub(super) fn add(&mut self, s: Skill, amount: f32) -> Option<(Skill, u32)> {
        if !amount.is_finite() || amount <= 0.0 {
            return None;
        }
        let before = self.level(s);
        let i = s.index();
        self.xp[i] = (self.xp[i] + f64::from(amount)).clamp(0.0, MAX_XP);
        self.dirty = true;
        let after = self.level(s);
        (after > before).then_some((s, after))
    }

    /// Damage the hero dealt trains the style's skill (rounded per hit to match 2a combat XP).
    pub(super) fn train_dealt(&mut self, style: CombatStyle, damage: f32) -> Option<(Skill, u32)> {
        self.add(style.skill(), (damage * XP_PER_DAMAGE).round())
    }

    /// Damage the hero took trains Defence (rounded per hit to match 2a combat XP).
    pub(super) fn train_taken(&mut self, damage: f32) -> Option<(Skill, u32)> {
        self.add(Skill::Defence, (damage * XP_PER_DAMAGE).round())
    }

    pub(super) fn from_save(save: &SaveFile) -> Self {
        let mut xp = [0.0; Skill::ALL.len()];
        for s in Skill::ALL {
            let v = save.xp.get(s.key()).copied().unwrap_or(0.0);
            xp[s.index()] = if v.is_finite() && v > 0.0 {
                v.min(MAX_XP)
            } else {
                0.0
            };
        }
        Self { xp, dirty: false }
    }

    pub(super) fn write_save(&self, save: &mut SaveFile) {
        save.xp = Skill::ALL
            .iter()
            .map(|s| (s.key().to_string(), self.xp_exact(*s)))
            .collect();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn blank() -> Skills {
        Skills {
            xp: [0.0; Skill::ALL.len()],
            dirty: false,
        }
    }

    #[test]
    fn keys_round_trip() {
        for s in Skill::ALL {
            assert_eq!(Skill::from_key(s.key()), Some(s));
        }
        assert_eq!(Skill::from_key("fishing"), None);
        assert_eq!(Skill::from_key("melee"), None, "the old key is gone");
    }

    #[test]
    fn xp_survives_the_save_file() {
        let mut a = Skills::from_save(&SaveFile::default());
        a.add(Skill::Defence, 500.0);
        let mut save = SaveFile::default();
        a.write_save(&mut save);
        let b = Skills::from_save(&save);
        assert_eq!(b.xp(Skill::Defence), 500);
        assert_eq!(b.xp(Skill::Attack), 0);
    }

    /// RuneScape's table: the known values.
    #[test]
    fn the_xp_table_is_runescapes() {
        assert_eq!(xp_for_level(1), 0);
        assert_eq!(xp_for_level(2), 83);
        assert_eq!(xp_for_level(3), 174);
        assert_eq!(xp_for_level(5), 388);
        assert_eq!(xp_for_level(10), 1_154);
        assert_eq!(xp_for_level(50), 101_333);
        assert_eq!(xp_for_level(92), 6_517_253);
        assert_eq!(xp_for_level(99), 13_034_431);
    }

    #[test]
    fn the_curve_starts_at_one_and_caps_at_ninety_nine() {
        assert_eq!(level_for_xp(0), 1);
        assert_eq!(level_for_xp(82), 1);
        assert_eq!(level_for_xp(83), 2);
        assert_eq!(level_for_xp(13_034_430), 98);
        assert_eq!(level_for_xp(13_034_431), 99);
        assert_eq!(level_for_xp(u64::MAX / 2), MAX_LEVEL);
        // Strictly increasing, so every level is reachable.
        for l in 2..=MAX_LEVEL {
            assert!(xp_for_level(l) > xp_for_level(l - 1), "level {l}");
        }
    }

    #[test]
    fn adding_xp_reports_a_level_up_once() {
        let mut s = blank();
        assert_eq!(s.add(Skill::Attack, 10.0), None);
        assert_eq!(
            s.add(Skill::Attack, xp_for_level(3) as f32),
            Some((Skill::Attack, 3))
        );
        assert_eq!(s.level(Skill::Defence), 1, "other skills untouched");
        assert!(s.dirty);
    }

    /// Each style sends the damage it deals, `XP_PER_DAMAGE` per point, to its own skill and no other.
    #[test]
    fn a_style_routes_damage_xp_to_its_skill() {
        let want_xp = (100.0 * XP_PER_DAMAGE).round() as u64;
        for (style, skill) in [
            (CombatStyle::Accurate, Skill::Attack),
            (CombatStyle::Aggressive, Skill::Strength),
            (CombatStyle::Defensive, Skill::Defence),
        ] {
            assert_eq!(style.skill(), skill);
            let mut s = blank();
            s.train_dealt(style, 100.0);
            for other in Skill::ALL {
                let want = if other == skill { want_xp } else { 0 };
                assert_eq!(s.xp(other), want, "{style:?} -> {other:?}");
            }
        }
        assert_eq!(CombatStyle::default(), CombatStyle::Accurate);
    }

    #[test]
    fn damage_taken_trains_defence_whatever_the_style() {
        let mut s = blank();
        s.train_taken(40.0);
        assert_eq!(s.xp(Skill::Defence), (40.0 * XP_PER_DAMAGE).round() as u64);
        assert_eq!(s.xp(Skill::Attack) + s.xp(Skill::Strength), 0);
    }

    #[test]
    fn combat_training_rounds_per_hit_without_fractional_drift() {
        let mut s = blank();
        s.train_dealt(CombatStyle::Accurate, 15.0);
        s.train_taken(9.0);
        s.train_taken(0.5);
        assert_eq!(
            s.xp_exact(Skill::Attack),
            f64::from((15.0 * XP_PER_DAMAGE).round())
        );
        assert_eq!(
            s.xp_exact(Skill::Defence),
            f64::from((9.0 * XP_PER_DAMAGE).round() + (0.5 * XP_PER_DAMAGE).round())
        );
    }

    #[test]
    fn combat_level_starts_at_one() {
        let mut s = blank();
        assert_eq!(s.combat_level(), 1);
        for skill in Skill::COMBAT {
            s.add(skill, xp_for_level(6) as f32);
        }
        assert_eq!(s.combat_level(), 6);
    }

    #[test]
    fn gathering_and_crafting_skills_do_not_inflate_combat_level() {
        let mut s = blank();
        for skill in [
            Skill::Mining,
            Skill::Blacksmithing,
            Skill::Herbalism,
            Skill::Alchemy,
        ] {
            s.add(skill, xp_for_level(MAX_LEVEL) as f32);
            assert_eq!(s.level(skill), MAX_LEVEL);
        }
        assert_eq!(s.combat_level(), 1);
        assert_eq!(s.total_level(), 3 + 4 * MAX_LEVEL);
    }

    #[test]
    fn fractional_xp_accumulates_exactly_and_ignores_invalid_amounts() {
        let mut s = blank();
        assert_eq!(s.add(Skill::Mining, 0.0), None);
        assert_eq!(s.add(Skill::Mining, -5.0), None);
        assert_eq!(s.add(Skill::Mining, f32::NAN), None);
        assert_eq!(s.add(Skill::Mining, f32::INFINITY), None);
        assert!(!s.dirty);

        assert_eq!(s.add(Skill::Mining, 17.5), None);
        assert_eq!(s.xp(Skill::Mining), 17);
        assert_eq!(s.xp_exact(Skill::Mining), 17.5);
        assert!(s.dirty);

        assert_eq!(s.add(Skill::Mining, 17.5), None);
        assert_eq!(s.xp(Skill::Mining), 35);
        assert_eq!(s.xp_exact(Skill::Mining), 35.0);

        // Five ores (87.5 XP) crosses level 2 (83 XP).
        assert_eq!(s.add(Skill::Mining, 17.5), None);
        assert_eq!(s.add(Skill::Mining, 17.5), None);
        assert_eq!(s.add(Skill::Mining, 17.5), Some((Skill::Mining, 2)));
        assert_eq!(s.xp(Skill::Mining), 87);
        assert_eq!(s.xp_exact(Skill::Mining), 87.5);
    }

    #[test]
    fn fractional_xp_survives_save_round_trip() {
        let mut a = Skills::from_save(&SaveFile::default());
        a.add(Skill::Mining, 17.5);
        a.add(Skill::Blacksmithing, 12.5);
        a.add(Skill::Herbalism, 12.5);
        a.add(Skill::Alchemy, 25.0);
        let mut save = SaveFile::default();
        a.write_save(&mut save);
        let b = Skills::from_save(&save);
        assert_eq!(b.xp_exact(Skill::Mining), 17.5);
        assert_eq!(b.xp(Skill::Mining), 17);
        assert_eq!(b.xp_exact(Skill::Blacksmithing), 12.5);
        assert_eq!(b.xp(Skill::Blacksmithing), 12);
        assert_eq!(b.xp_exact(Skill::Herbalism), 12.5);
        assert_eq!(b.xp(Skill::Herbalism), 12);
        assert_eq!(b.xp_exact(Skill::Alchemy), 25.0);
        assert_eq!(b.xp(Skill::Alchemy), 25);

        // Saves from before Herbalism and Alchemy default those keys to 0 XP (level 1).
        save.xp.remove("herbalism");
        save.xp.remove("alchemy");
        let older = Skills::from_save(&save);
        assert_eq!(older.xp(Skill::Herbalism), 0);
        assert_eq!(older.level(Skill::Herbalism), 1);
        assert_eq!(older.xp(Skill::Alchemy), 0);
        assert_eq!(older.level(Skill::Alchemy), 1);
    }

    #[test]
    fn skill_colors_are_distinct() {
        let colors: Vec<u32> = Skill::ALL.iter().map(|s| s.color()).collect();
        for i in 0..colors.len() {
            for j in i + 1..colors.len() {
                assert_ne!(colors[i], colors[j]);
            }
        }
    }
}
