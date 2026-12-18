//! Skills that level 1–99 by use, RuneScape-style: every hit trains the skill that landed it. The
//! curve is Hearthmoor's, `40 · (level − 1)^2.2` XP to reach a level. Saved every few seconds to
//! `benilla-config/hearthmoor/save.toml`.

use bevy::prelude::*;
use serde::{Deserialize, Serialize};

pub(super) const MAX_LEVEL: u32 = 99;

/// Seconds between saves.
const SAVE_EVERY: f32 = 10.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Skill {
    /// Auto-attack swings.
    Melee,
    /// Blows taken.
    Defence,
    /// The Heroic Strike ability.
    HeroicStrike,
    /// The Thunder Clap ability.
    ThunderClap,
}

impl Skill {
    pub(super) const ALL: [Skill; 4] = [
        Skill::Melee,
        Skill::Defence,
        Skill::HeroicStrike,
        Skill::ThunderClap,
    ];

    pub(super) fn name(self) -> &'static str {
        match self {
            Skill::Melee => "Melee",
            Skill::Defence => "Defence",
            Skill::HeroicStrike => "Heroic Strike",
            Skill::ThunderClap => "Thunder Clap",
        }
    }

    /// The save file's key.
    fn key(self) -> &'static str {
        match self {
            Skill::Melee => "melee",
            Skill::Defence => "defence",
            Skill::HeroicStrike => "heroic_strike",
            Skill::ThunderClap => "thunder_clap",
        }
    }

    /// The bar colour, 0xRRGGBB.
    pub(super) fn color(self) -> u32 {
        match self {
            Skill::Melee => 0xE05A4C,
            Skill::Defence => 0x5C9BE0,
            Skill::HeroicStrike => 0xF2A53A,
            Skill::ThunderClap => 0x9C7CF0,
        }
    }

    fn index(self) -> usize {
        Self::ALL.iter().position(|s| *s == self).unwrap_or(0)
    }
}

/// XP needed to reach `level`.
pub(super) fn xp_for_level(level: u32) -> u64 {
    if level <= 1 {
        return 0;
    }
    (40.0 * f64::from(level - 1).powf(2.2)).round() as u64
}

pub(super) fn level_for_xp(xp: u64) -> u32 {
    let mut l = 1;
    while l < MAX_LEVEL && xp >= xp_for_level(l + 1) {
        l += 1;
    }
    l
}

#[derive(Resource)]
pub(super) struct Skills {
    xp: [u64; 4],
    dirty: bool,
    since_save: f32,
}

#[derive(Serialize, Deserialize, Default)]
struct SaveFile {
    #[serde(default)]
    xp: std::collections::BTreeMap<String, u64>,
}

impl Skills {
    pub(super) fn xp(&self, s: Skill) -> u64 {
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

    pub(super) fn total_level(&self) -> u32 {
        Skill::ALL.iter().map(|s| self.level(*s)).sum()
    }

    /// The hero's combat level: a weighted mix of the skills, as RuneScape's is.
    pub(super) fn combat_level(&self) -> u32 {
        let m = self.level(Skill::Melee) as f32;
        let d = self.level(Skill::Defence) as f32;
        let a = (self.level(Skill::HeroicStrike) + self.level(Skill::ThunderClap)) as f32;
        ((m + d) * 0.4 + a * 0.1).floor().max(1.0) as u32
    }

    /// Adds XP; the new level when it crossed one.
    pub(super) fn add(&mut self, s: Skill, amount: f32) -> Option<u32> {
        let amount = amount.round().max(0.0) as u64;
        if amount == 0 {
            return None;
        }
        let before = self.level(s);
        let i = s.index();
        self.xp[i] = self.xp[i].saturating_add(amount);
        self.dirty = true;
        let after = self.level(s);
        (after > before).then_some(after)
    }

    pub(super) fn load() -> Self {
        let mut skills = Self {
            xp: [0; 4],
            dirty: false,
            since_save: 0.0,
        };
        let Some(path) = save_path() else {
            return skills;
        };
        let Ok(text) = std::fs::read_to_string(&path) else {
            return skills;
        };
        match toml::from_str::<SaveFile>(&text) {
            Ok(save) => {
                for s in Skill::ALL {
                    skills.xp[s.index()] = save.xp.get(s.key()).copied().unwrap_or(0);
                }
                info!("hearthmoor: loaded {}", path.display());
            }
            Err(e) => warn!(
                "hearthmoor: {} unreadable, starting fresh: {e}",
                path.display()
            ),
        }
        skills
    }

    fn save(&self) {
        let Some(path) = save_path() else { return };
        let save = SaveFile {
            xp: Skill::ALL
                .iter()
                .map(|s| (s.key().to_string(), self.xp(*s)))
                .collect(),
        };
        let Ok(text) = toml::to_string(&save) else {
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
}

fn save_path() -> Option<std::path::PathBuf> {
    crate::local_state::home().map(|h| h.join("hearthmoor").join("save.toml"))
}

/// Saves the skills every [`SAVE_EVERY`] seconds while they changed.
pub(super) fn autosave(time: Res<Time<Real>>, mut skills: ResMut<Skills>) {
    skills.since_save += time.delta_secs();
    if skills.dirty && skills.since_save >= SAVE_EVERY {
        skills.save();
        skills.dirty = false;
        skills.since_save = 0.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_curve_starts_at_one_and_caps_at_ninety_nine() {
        assert_eq!(level_for_xp(0), 1);
        assert_eq!(level_for_xp(xp_for_level(2) - 1), 1);
        assert_eq!(level_for_xp(xp_for_level(2)), 2);
        assert_eq!(level_for_xp(u64::MAX / 2), MAX_LEVEL);
        // Strictly increasing, so every level is reachable.
        for l in 2..=MAX_LEVEL {
            assert!(xp_for_level(l) > xp_for_level(l - 1), "level {l}");
        }
    }

    #[test]
    fn adding_xp_reports_a_level_up_once() {
        let mut s = Skills {
            xp: [0; 4],
            dirty: false,
            since_save: 0.0,
        };
        assert_eq!(s.add(Skill::Melee, 10.0), None);
        assert_eq!(s.add(Skill::Melee, xp_for_level(3) as f32), Some(3));
        assert_eq!(s.level(Skill::Defence), 1, "other skills untouched");
        assert!(s.dirty);
    }
}
