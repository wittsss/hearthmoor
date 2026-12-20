//! The zone's creatures: spawned where the database places them, strolling near their spot,
//! closing on the hero when it comes near or strikes, leashing home, and coming back after death.

use std::sync::LazyLock;

use benilla_world::world_point::WorldPoint;
use bevy::prelude::*;
use serde::Deserialize;

use super::combat::{HeroState, MELEE_REACH};
use super::data::{CreatureDef, Zone};
use super::effects::{Afflictions, Effect, Effects};
use super::hero::{Hero, RUN_SPEED};
use super::quests::{Book, Quests};
use super::rng::Rng;
use super::units::{self, face, flat, wow_to_bevy, UnitSpec};
use benilla_app::host::{move_flags, MovementState};
use benilla_app::host::{Guid, ObjectStore};

const TUNING_DATA: &str = include_str!("content/creatures.toml");

#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum CreatureTier {
    Normal,
    Boss,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct StatMult {
    hp: f32,
    damage: f32,
}

impl Default for StatMult {
    fn default() -> Self {
        Self {
            hp: 1.0,
            damage: 1.0,
        }
    }
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct TierTable {
    #[serde(default)]
    normal: StatMult,
    #[serde(default)]
    boss: StatMult,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct LevelMult {
    level: u8,
    hp: f32,
    damage: f32,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct TierOverride {
    name: String,
    tier: CreatureTier,
}

/// One creature's own tuning, on top of its tier and level rows: an elite foe, or just its drops.
/// It applies to every spawn of `entry` while `when_quest` is taken (or always, with none), and a
/// creature already standing at full health picks it up the moment it turns on ([`elite_sync`]).
/// An entry may have several, for different quests: the first listed whose quest is taken wins,
/// so the one for the later quest comes first and the plain one after it.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Override {
    /// The `creature_template` entry it applies to.
    entry: u32,
    /// The quest that turns it on, once taken (in the log or handed in).
    #[serde(default)]
    when_quest: Option<String>,
    /// Replaces the tier the creature would have.
    #[serde(default)]
    tier: Option<CreatureTier>,
    /// Multiplies the HP the tier and level rows give.
    #[serde(default = "unit")]
    hp_mult: f32,
    /// Multiplies the damage of each swing.
    #[serde(default = "unit")]
    damage_mult: f32,
    /// Multiplies how often it swings (1.3: a swing every 1/1.3 of the usual wait).
    #[serde(default = "unit")]
    attack_speed_mult: f32,
    /// Items it drops on top of its loot table, each rolled on its own against its `chance`.
    #[serde(default)]
    drops: Vec<Drop>,
    /// What happens as its health falls, each once per fight.
    #[serde(default)]
    phase: Vec<Phase>,
    /// A telegraphed heavy blow every so often, which a Dazed foe stumbles through.
    #[serde(default)]
    strike: Option<Strike>,
    /// Stops to bandage as its health falls, once per row per fight; a bleed laid on it while it binds spoils it.
    #[serde(default)]
    bandage: Vec<Bandage>,
}

impl Override {
    /// It changes nothing about the fight (stats, swing rate, phases, strikes, bandages): it is
    /// only a row of drops, which a plain creature carries without being an elite.
    fn drops_only(&self) -> bool {
        self.tier.is_none()
            && self.hp_mult == 1.0
            && self.damage_mult == 1.0
            && self.attack_speed_mult == 1.0
            && self.phase.is_empty()
            && self.strike.is_none()
            && self.bandage.is_empty()
    }
}

/// A heavy blow the foe winds up for, in plain sight: it says so, the target frame shows a bar
/// that fills over `windup_s`, and the blow lands when it is full. A foe that is Dazed at that
/// moment stumbles: the blow does `stumble_mult` of its damage and the hero gets an Opening.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Strike {
    /// Shown on the bar.
    #[serde(default = "default_strike_name")]
    name: String,
    /// Seconds between one blow landing and the next wind-up beginning.
    every_s: f32,
    /// Seconds before the first wind-up of a fight (`every_s` when left out).
    #[serde(default)]
    first_s: Option<f32>,
    /// Seconds the wind-up takes.
    windup_s: f32,
    /// The blow's damage, as a multiple of one swing.
    damage_mult: f32,
    /// What a Dazed foe's blow does, as a share of that.
    stumble_mult: f32,
    /// Told as the wind-up begins.
    say: String,
    /// Told when a Dazed foe stumbles through it.
    stumble_say: String,
}

fn default_strike_name() -> String {
    "Heavy strike".into()
}

/// One bandage: below `below_hp` of its maximum the foe stops swinging and binds its wounds,
/// healing `heal` of its maximum over `over_s`. Damage does not interrupt it. It tears off the old
/// wrapping as it starts, which clears any bleed on it; a bleed laid on it while it binds soaks the
/// bandage through.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Bandage {
    below_hp: f32,
    /// A share of its maximum health, healed evenly over `over_s`.
    heal: f32,
    over_s: f32,
    /// Told as it begins.
    say: String,
    /// Told when a bleed spoils it.
    fail_say: String,
}

/// One of an elite foe's own drops: an `item_template` entry and the chance it falls, rolled once
/// per kill and independent of every other drop.
#[derive(Debug, Deserialize, Clone, Copy, PartialEq)]
#[serde(deny_unknown_fields)]
pub(super) struct Drop {
    pub(super) item: u32,
    /// In (0, 1]; 1 always drops.
    #[serde(default = "unit")]
    pub(super) chance: f32,
}

/// A step of an elite fight: when health falls below `below_hp` (a share of its maximum) the foe
/// speaks, calls help and/or swings faster, once, until it is whole again at home.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Phase {
    below_hp: f32,
    /// Told in the chronicle.
    #[serde(default)]
    say: Option<String>,
    /// Fighters that join from beside it.
    #[serde(default)]
    call: Option<Call>,
    /// Multiplies its swing rate from here on (an enrage).
    #[serde(default = "unit")]
    attack_speed_mult: f32,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Call {
    /// The `creature_template` entry that arrives, as an ordinary spawn of it would be.
    entry: u32,
    count: u32,
}

fn unit() -> f32 {
    1.0
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct CreatureTuning {
    #[serde(default)]
    tier: TierTable,
    #[serde(default)]
    level: Vec<LevelMult>,
    #[serde(default)]
    tier_override: Vec<TierOverride>,
    #[serde(default)]
    creature_override: Vec<Override>,
}

/// The most phases an override may have: they are fired from a bit mask.
const MAX_PHASES: usize = 32;
/// The most fighters a phase may call.
const MAX_CALL: u32 = 8;

impl CreatureTuning {
    fn tier_for(&self, def: &CreatureDef, spawn_count: usize) -> CreatureTier {
        if let Some(ov) = self
            .tier_override
            .iter()
            .find(|o| o.name.eq_ignore_ascii_case(&def.name))
        {
            return ov.tier;
        }
        if def.rank > 0 || spawn_count == 1 {
            CreatureTier::Boss
        } else {
            CreatureTier::Normal
        }
    }

    fn level_mult(&self, level: u8) -> StatMult {
        let mut best: Option<&LevelMult> = None;
        for row in &self.level {
            if row.level <= level && best.is_none_or(|b| row.level >= b.level) {
                best = Some(row);
            }
        }
        best.or_else(|| self.level.iter().min_by_key(|r| r.level))
            .map_or(StatMult::default(), |r| StatMult {
                hp: r.hp,
                damage: r.damage,
            })
    }

    fn scale(&self, def: &CreatureDef, spawn_count: usize, level: u8) -> (f32, f32) {
        self.scale_with(def, spawn_count, level, None)
    }

    /// HP and swing damage at `level`, with the elite override `ov` over the tier and level rows.
    fn scale_with(
        &self,
        def: &CreatureDef,
        spawn_count: usize,
        level: u8,
        ov: Option<&Override>,
    ) -> (f32, f32) {
        let (base_hp, base_dmg) = def.stats_at(level);
        let tier = match ov
            .and_then(|o| o.tier)
            .unwrap_or_else(|| self.tier_for(def, spawn_count))
        {
            CreatureTier::Normal => self.tier.normal,
            CreatureTier::Boss => self.tier.boss,
        };
        let lvl = self.level_mult(level);
        let (hp_mult, dmg_mult) = ov.map_or((1.0, 1.0), |o| (o.hp_mult, o.damage_mult));
        let hp = (base_hp * lvl.hp * tier.hp * hp_mult).round().max(1.0);
        let dmg = (base_dmg * lvl.damage * tier.damage * dmg_mult).max(1.0);
        (hp, dmg)
    }

    /// The override that applies to `entry` now: the one for it whose quest is taken (or has none).
    fn active_override(&self, entry: u32, quests: &Quests) -> Option<usize> {
        self.creature_override.iter().position(|o| {
            o.entry == entry && o.when_quest.as_deref().is_none_or(|q| quests.is_taken(q))
        })
    }

    /// What is wrong with the overrides: a number that cannot be right, or a name no zone file or
    /// quest defines. Empty when the content is sound.
    fn problems(&self, zone: &Zone, book: &Book) -> Vec<String> {
        let mut out = Vec::new();
        let positive = |v: f32| v.is_finite() && v > 0.0 && v <= 20.0;
        for (i, o) in self.creature_override.iter().enumerate() {
            let at = format!("creature_override {} (entry {})", i + 1, o.entry);
            // One per entry and quest, and none after one that always applies.
            let earlier = || {
                self.creature_override[..i]
                    .iter()
                    .filter(|p| p.entry == o.entry)
            };
            if earlier().any(|p| p.when_quest == o.when_quest) {
                out.push(format!(
                    "{at}: a second override for the same creature and quest"
                ));
            } else if earlier().any(|p| p.when_quest.is_none()) {
                out.push(format!(
                    "{at}: an earlier override of the creature always applies, so this one never does"
                ));
            }
            if zone.creature(o.entry).is_none() {
                out.push(format!("{at}: creature {} is in no zone file", o.entry));
            }
            if let Some(q) = &o.when_quest {
                if book.quest(q).is_none() {
                    out.push(format!("{at}: no quest `{q}`"));
                }
            }
            for (what, v) in [
                ("hp_mult", o.hp_mult),
                ("damage_mult", o.damage_mult),
                ("attack_speed_mult", o.attack_speed_mult),
            ] {
                if !positive(v) {
                    out.push(format!("{at}: {what} {v} is not in (0, 20]"));
                }
            }
            for (j, d) in o.drops.iter().enumerate() {
                if zone.item(d.item).is_none() {
                    out.push(format!("{at}: drop item {} is in no zone file", d.item));
                }
                if !(d.chance > 0.0 && d.chance <= 1.0) {
                    out.push(format!(
                        "{at}: drop item {} chance {} is not in (0, 1]",
                        d.item, d.chance
                    ));
                }
                if o.drops[..j].iter().any(|p| p.item == d.item) {
                    out.push(format!("{at}: drop item {} is listed twice", d.item));
                }
            }
            if o.phase.len() > MAX_PHASES {
                out.push(format!("{at}: more than {MAX_PHASES} phases"));
            }
            for (j, p) in o.phase.iter().enumerate() {
                let at = format!("{at}, phase {}", j + 1);
                if !(p.below_hp > 0.0 && p.below_hp < 1.0) {
                    out.push(format!("{at}: below_hp {} is not in (0, 1)", p.below_hp));
                }
                if !positive(p.attack_speed_mult) {
                    out.push(format!(
                        "{at}: attack_speed_mult {} is not in (0, 20]",
                        p.attack_speed_mult
                    ));
                }
                if p.say.is_none() && p.call.is_none() && p.attack_speed_mult == 1.0 {
                    out.push(format!("{at}: it does nothing"));
                }
                if o.phase[..j].iter().any(|q| q.below_hp == p.below_hp) {
                    out.push(format!("{at}: below_hp {} is used twice", p.below_hp));
                }
                if let Some(c) = &p.call {
                    if c.count == 0 || c.count > MAX_CALL {
                        out.push(format!("{at}: calls {} (1..={MAX_CALL})", c.count));
                    }
                    if zone.creature(c.entry).is_none() {
                        out.push(format!("{at}: calls creature {}, in no zone file", c.entry));
                    }
                }
            }
            if let Some(s) = &o.strike {
                let at = format!("{at}, strike");
                let secs = |v: f32| v.is_finite() && v > 0.0 && v <= 120.0;
                for (what, v) in [("every_s", s.every_s), ("windup_s", s.windup_s)] {
                    if !secs(v) {
                        out.push(format!("{at}: {what} {v} is not in (0, 120]"));
                    }
                }
                if let Some(v) = s.first_s.filter(|&v| !secs(v)) {
                    out.push(format!("{at}: first_s {v} is not in (0, 120]"));
                }
                if !positive(s.damage_mult) {
                    out.push(format!(
                        "{at}: damage_mult {} is not in (0, 20]",
                        s.damage_mult
                    ));
                }
                if !(s.stumble_mult.is_finite() && (0.0..=1.0).contains(&s.stumble_mult)) {
                    out.push(format!(
                        "{at}: stumble_mult {} is not in [0, 1]",
                        s.stumble_mult
                    ));
                }
                if s.say.trim().is_empty() || s.stumble_say.trim().is_empty() {
                    out.push(format!("{at}: it needs a say and a stumble_say"));
                }
            }
            if o.bandage.len() > MAX_PHASES {
                out.push(format!("{at}: more than {MAX_PHASES} bandages"));
            }
            for (j, b) in o.bandage.iter().enumerate() {
                let at = format!("{at}, bandage {}", j + 1);
                if !(b.below_hp > 0.0 && b.below_hp < 1.0) {
                    out.push(format!("{at}: below_hp {} is not in (0, 1)", b.below_hp));
                }
                if !(b.heal > 0.0 && b.heal <= 1.0) {
                    out.push(format!("{at}: heal {} is not in (0, 1]", b.heal));
                }
                if !(b.over_s.is_finite() && b.over_s > 0.0 && b.over_s <= 60.0) {
                    out.push(format!("{at}: over_s {} is not in (0, 60]", b.over_s));
                }
                if b.say.trim().is_empty() || b.fail_say.trim().is_empty() {
                    out.push(format!("{at}: it needs a say and a fail_say"));
                }
                if o.bandage[..j].iter().any(|q| q.below_hp == b.below_hp) {
                    out.push(format!("{at}: below_hp {} is used twice", b.below_hp));
                }
            }
        }
        out
    }
}

/// What is wrong with the elite overrides against the loaded zone and the quest content, for the
/// startup log.
pub(super) fn problems(zone: &Zone, book: &Book) -> Vec<String> {
    tuning().problems(zone, book)
}

fn tuning() -> &'static CreatureTuning {
    static TUNING: LazyLock<CreatureTuning> =
        LazyLock::new(|| match toml::from_str::<CreatureTuning>(TUNING_DATA) {
            Ok(t) => t,
            Err(e) => {
                error!("hearthmoor: creature tuning unreadable: {e}");
                CreatureTuning::default()
            }
        });
    &TUNING
}

/// How near the hero walks before a creature of its own level notices it, yards. As in 1.12 the
/// radius shrinks a yard per level the hero has over the creature (grows per level under), within
/// [`AGGRO_MIN`, `AGGRO_MAX`]; the hero's level here is its combat level.
const AGGRO_RADIUS: f32 = 7.5;
const AGGRO_MIN: f32 = 3.0;
const AGGRO_MAX: f32 = 12.0;

pub(super) fn aggro_radius(hero_level: u32, creature_level: u8) -> f32 {
    let gap = hero_level as f32 - f32::from(creature_level);
    (AGGRO_RADIUS - gap).clamp(AGGRO_MIN, AGGRO_MAX)
}
/// How far from its spot a chase may run before the creature gives up and goes home.
const LEASH: f32 = 38.0;
/// A walking creature's pace, yards per second at speed 1.
const WALK_SPEED: f32 = 2.5;
/// A spawn this far under the terrain stands in a tunnel: the camera, above ground, cannot see
/// it, so it is left out.
const BURIED: f32 = 4.0;
/// The longest a corpse waits to come back, whatever the database says; Northshire's 3 minutes
/// is long for a single hero.
const RESPAWN_CAP_S: f32 = 45.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Mode {
    Idle,
    Chase,
    Return,
    Dead,
}

#[derive(Component)]
pub(super) struct Creature {
    /// Its row in the zone's spawn list, for the respawn.
    pub(super) spawn: usize,
    /// Its `creature_template` entry, which quests count by.
    pub(super) entry: u32,
    pub(super) name: String,
    pub(super) level: u8,
    pub(super) hp: f32,
    pub(super) max_hp: f32,
    /// One swing's damage.
    pub(super) damage: f32,
    pub(super) attack_s: f32,
    /// The wait between swings the database gives, before an elite override speeds it.
    base_attack_s: f32,
    /// Seconds until the next swing may land.
    pub(super) swing_t: f32,
    pub(super) home: Vec3,
    wander: f32,
    /// Body radius, yards, which melee reach is measured from.
    pub(super) radius: f32,
    walk: f32,
    run: f32,
    pub(super) mode: Mode,
    goal: Option<Vec3>,
    idle_t: f32,
    /// Seconds since death.
    pub(super) dead_t: f32,
    pub(super) respawn_s: f32,
    /// Its spot was checked against the terrain (`think`).
    grounded: bool,
    /// Its elite override, an index into the tuning's `creature_override`.
    elite: Option<usize>,
    /// The elite phases fired this fight, one bit each.
    fired: u32,
    /// Seconds until its next heavy-strike wind-up begins (counted while no other act is under way).
    strike_t: f32,
    /// Seconds left of the heavy strike's wind-up, while one is under way.
    windup: Option<f32>,
    /// A heavy strike wound up and waiting to land: whether the foe was Dazed, so it stumbles.
    strike_due: Option<bool>,
    /// The bandage rows begun or spoiled this fight, one bit each.
    bandaged: u32,
    /// The bandage under way.
    bandaging: Option<Bandaging>,
    /// Called to a fight by another creature: no spawn row, no respawn, gone when the chase ends.
    pub(super) add: bool,
}

/// A bandage being bound: which row of the override, and how long is left.
#[derive(Clone, Copy, Debug)]
pub(super) struct Bandaging {
    row: usize,
    left: f32,
}

/// What an elite is doing that the hero can see and answer: the bar on the target frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Act {
    /// The name on the bar.
    pub(super) label: &'static str,
    /// How full the bar is, 0 to 1.
    pub(super) frac: f32,
    /// A blow winding up (the hero may Daze it), not a bandage being bound.
    pub(super) blow: bool,
}

impl Creature {
    pub(super) fn alive(&self) -> bool {
        self.mode != Mode::Dead
    }

    /// Struck or noticed: it fights back.
    pub(super) fn provoke(&mut self) {
        if self.alive() && self.mode != Mode::Chase {
            self.mode = Mode::Chase;
            // The first swing comes a beat after it turns, not on the same frame.
            self.swing_t = self.swing_t.max(0.6);
        }
    }

    /// The wait between swings now: the database's, over the override's rate and every enrage the
    /// fight has reached.
    fn refresh_swing(&mut self) {
        let mut rate = 1.0;
        if let Some(o) = self.elite.and_then(|i| tuning().creature_override.get(i)) {
            rate = o.attack_speed_mult;
            for (j, p) in o.phase.iter().enumerate() {
                if self.fired & (1 << j) != 0 {
                    rate *= p.attack_speed_mult;
                }
            }
        }
        self.attack_s = self.base_attack_s / rate;
    }

    /// Whole again at home: the fight's phases, strikes and bandages are to be fought afresh.
    fn reset_fight(&mut self) {
        self.fired = 0;
        self.bandaged = 0;
        self.bandaging = None;
        self.windup = None;
        self.strike_due = None;
        self.strike_t = self
            .elite_override()
            .and_then(|o| o.strike.as_ref())
            .map_or(0.0, |s| s.first_s.unwrap_or(s.every_s));
        self.refresh_swing();
    }

    /// Its elite override, if it has one.
    fn elite_override(&self) -> Option<&'static Override> {
        self.elite.and_then(|i| tuning().creature_override.get(i))
    }

    /// What it is doing that shows on the bar: a heavy blow winding up, or a bandage being bound.
    pub(super) fn act(&self) -> Option<Act> {
        let o = self.elite_override()?;
        if let (Some(left), Some(s)) = (self.windup, o.strike.as_ref()) {
            return Some(Act {
                label: &s.name,
                frac: (1.0 - left / s.windup_s).clamp(0.0, 1.0),
                blow: true,
            });
        }
        let b = self.bandaging?;
        let row = o.bandage.get(b.row)?;
        Some(Act {
            label: "Bandaging",
            frac: (1.0 - b.left / row.over_s).clamp(0.0, 1.0),
            blow: false,
        })
    }

    /// Seconds until a heavy strike's wind-up begins (0 once one is under way or due); `None`
    /// for a foe with no heavy strike.
    pub(super) fn strike_in(&self) -> Option<f32> {
        self.elite_override()?.strike.as_ref()?;
        Some(if self.windup.is_some() || self.strike_due.is_some() {
            0.0
        } else {
            self.strike_t.max(0.0)
        })
    }

    /// The health share below which its next unspent bandage starts, if any is left.
    pub(super) fn next_bandage_below(&self) -> Option<f32> {
        let o = self.elite_override()?;
        o.bandage
            .iter()
            .enumerate()
            .filter(|(j, _)| self.bandaged & (1 << j) == 0)
            .map(|(_, b)| b.below_hp)
            .max_by(f32::total_cmp)
    }

    /// Whether a bandage is being bound.
    pub(super) fn is_bandaging(&self) -> bool {
        self.bandaging.is_some()
    }

    /// How hard the heavy blow that is due lands, as a multiple of a swing.
    fn strike_mult(&self) -> Option<f32> {
        let stumbled = self.strike_due?;
        let s = self.elite_override()?.strike.as_ref()?;
        Some(s.damage_mult * if stumbled { s.stumble_mult } else { 1.0 })
    }

    /// Takes the due heavy blow's damage multiple (a swing's worth), when it is in reach to land.
    pub(super) fn take_strike(&mut self) -> Option<f32> {
        let mult = self.strike_mult()?;
        self.strike_due = None;
        Some(mult)
    }

    /// Whether the foe is busy with a blow or a bandage and swings no ordinary blows.
    pub(super) fn busy(&self) -> bool {
        self.windup.is_some() || self.bandaging.is_some()
    }

    /// A heavy blow wound up and waiting to land.
    pub(super) fn strike_waits(&self) -> bool {
        self.strike_due.is_some()
    }

    #[cfg(test)]
    pub(super) fn test_dummy(mode: Mode) -> Self {
        Self {
            spawn: 0,
            entry: 1,
            name: "Wolf".into(),
            level: 1,
            hp: if mode == Mode::Dead { 0.0 } else { 42.0 },
            max_hp: 42.0,
            damage: 5.0,
            attack_s: 2.0,
            base_attack_s: 2.0,
            swing_t: 0.0,
            home: Vec3::ZERO,
            wander: 0.0,
            radius: 1.0,
            walk: 1.0,
            run: 1.0,
            mode,
            goal: None,
            idle_t: 0.0,
            dead_t: 0.0,
            respawn_s: 30.0,
            grounded: true,
            elite: None,
            fired: 0,
            strike_t: 0.0,
            windup: None,
            strike_due: None,
            bandaged: 0,
            bandaging: None,
            add: false,
        }
    }
}

/// The items an elite foe drops on top of its table, with their chances, from its override.
pub(super) fn elite_drops(c: &Creature) -> &'static [Drop] {
    c.elite
        .and_then(|i| tuning().creature_override.get(i))
        .map_or(&[], |o| o.drops.as_slice())
}

/// The items the override for `entry` drops, for the tests that tie it to the item sets.
#[cfg(test)]
pub(super) fn elite_drop_items(entry: u32) -> Option<Vec<u32>> {
    tuning()
        .creature_override
        .iter()
        .find(|o| o.entry == entry)
        .map(|o| o.drops.iter().map(|d| d.item).collect())
}

/// Corpses waiting to come back: their spawn row and seconds left.
#[derive(Resource, Default)]
pub(super) struct Respawns {
    pub(super) pending: Vec<(usize, f32)>,
    /// Bumped per spawn so every body gets a fresh guid.
    generation: u64,
}

fn spawn_creature(
    commands: &mut Commands,
    zone: &Zone,
    rng: &mut Rng,
    respawns: &mut Respawns,
    index: usize,
) {
    let Some(spawn) = zone.0.spawn.get(index) else {
        return;
    };
    let Some(def) = zone.creature(spawn.entry) else {
        return;
    };
    let home = wow_to_bevy(spawn.pos);
    spawn_body(
        commands,
        zone,
        rng,
        respawns,
        def,
        Body {
            row: index,
            serial_id: spawn.id,
            home,
            facing: spawn.facing,
            wander: spawn.wander,
            respawn_s: spawn.respawn_s as f32,
            add: false,
        },
    );
}

/// Where and how one body of a creature entry stands.
struct Body {
    /// Its row in the zone's spawn list (meaningless for an add).
    row: usize,
    serial_id: u32,
    home: Vec3,
    facing: f32,
    wander: f32,
    respawn_s: f32,
    add: bool,
}

fn spawn_body(
    commands: &mut Commands,
    zone: &Zone,
    rng: &mut Rng,
    respawns: &mut Respawns,
    def: &CreatureDef,
    body: Body,
) -> Option<Entity> {
    let &display = rng.pick(&def.displays)?;
    let span = f32::from(def.level_max.saturating_sub(def.level_min)) + 1.0;
    let level = def.level_min + (rng.unit() * span).floor().min(span - 1.0) as u8;
    let (hp, damage) = tuning().scale(def, zone.spawn_count(def.entry), level);
    let scale = if def.scale > 0.0 { def.scale } else { 1.0 };
    respawns.generation += 1;
    let serial = (respawns.generation << 32) | u64::from(body.serial_id);
    let e = units::spawn_unit(
        commands,
        &UnitSpec {
            serial,
            display,
            scale,
            level: u32::from(level),
            faction: units::FACTION_MONSTER,
            bytes0: 0,
            weapons: &[],
            sheath: 0,
            health: hp as u32,
            npc_flags: 0,
        },
        body.home,
        // WoW's orientation is the Bevy yaw: facing (cos o, sin o) maps to yaw o.
        body.facing,
    );
    let attack_s = def.attack_ms as f32 / 1000.0;
    commands.entity(e).insert(Creature {
        spawn: body.row,
        entry: def.entry,
        name: def.name.clone(),
        level,
        hp,
        max_hp: hp,
        damage,
        attack_s,
        base_attack_s: attack_s,
        // Called to a fight, it is already in it, a beat from its first swing.
        swing_t: if body.add { 0.6 } else { 0.0 },
        home: body.home,
        wander: body.wander,
        radius: 0.6 + 0.4 * scale,
        walk: def.speed_walk.max(0.2),
        run: def.speed_run.max(0.2),
        mode: if body.add { Mode::Chase } else { Mode::Idle },
        goal: None,
        idle_t: rng.range(0.5, 6.0),
        dead_t: 0.0,
        respawn_s: body.respawn_s.min(RESPAWN_CAP_S),
        grounded: false,
        elite: None,
        fired: 0,
        strike_t: 0.0,
        windup: None,
        strike_due: None,
        bandaged: 0,
        bandaging: None,
        add: body.add,
    });
    Some(e)
}

/// Fills the zone once, the first frame the world is in.
pub(super) fn spawn_zone(
    mut done: Local<bool>,
    mut commands: Commands,
    zone: Res<Zone>,
    mut rng: ResMut<Rng>,
    mut respawns: ResMut<Respawns>,
    mut chronicle: ResMut<super::ui::Chronicle>,
) {
    if *done {
        return;
    }
    *done = true;
    for i in 0..zone.0.spawn.len() {
        spawn_creature(&mut commands, &zone, &mut rng, &mut respawns, i);
    }
    if zone.0.spawn.is_empty() {
        chronicle.say(
            "No creatures: the zone file is missing. Run scripts/hearthmoor-export.ps1.",
            0xFF6A5A,
        );
    } else {
        chronicle.say(format!("You arrive in {}.", zone.0.name), 0xF2CF6B);
    }
}

/// Brings corpses back when their time is up.
pub(super) fn respawn(
    time: Res<Time>,
    mut commands: Commands,
    zone: Res<Zone>,
    mut rng: ResMut<Rng>,
    mut respawns: ResMut<Respawns>,
) {
    let dt = time.delta_secs();
    let mut due = Vec::new();
    respawns.pending.retain_mut(|(index, left)| {
        *left -= dt;
        if *left <= 0.0 {
            due.push(*index);
            false
        } else {
            true
        }
    });
    for index in due {
        spawn_creature(&mut commands, &zone, &mut rng, &mut respawns, index);
    }
}

/// How far a creature at `speed` yards a second moves in `dt`, without overshooting `dist`.
fn step_length(speed: f32, dt: f32, dist: f32) -> f32 {
    (speed * dt).min(dist)
}

/// Wandering, chasing and going home.
pub(super) fn think(
    time: Res<Time>,
    world: WorldPoint,
    state: Res<HeroState>,
    skills: Res<super::skills::Skills>,
    afflictions: Res<Afflictions>,
    mut rng: ResMut<Rng>,
    mut commands: Commands,
    hero: Query<&Transform, With<Hero>>,
    mut creatures: Query<
        (
            Entity,
            &mut Transform,
            &mut MovementState,
            &mut Creature,
            &mut ObjectStore,
        ),
        Without<Hero>,
    >,
) {
    let dt = time.delta_secs();
    let hero_level = skills.combat_level();
    let hero_pos = hero
        .single()
        .ok()
        .map(|t| t.translation)
        .filter(|_| !state.dead());
    for (e, mut tf, mut mv, mut c, mut store) in &mut creatures {
        if !c.grounded {
            if let Some(h) = world.terrain_height_under(c.home) {
                c.grounded = true;
                if h > c.home.y + BURIED {
                    debug!(
                        "hearthmoor: {} spawn {} is underground; left out",
                        c.name, c.spawn
                    );
                    commands.entity(e).despawn();
                    continue;
                }
            }
        }
        if !c.alive() {
            if mv.speed != 0.0 || mv.flags != 0 {
                mv.speed = 0.0;
                mv.flags = 0;
            }
            continue;
        }
        let pos = tf.translation;
        // Notice the hero.
        if c.mode == Mode::Idle {
            if let Some(h) = hero_pos {
                if flat(h - pos).length() < aggro_radius(hero_level, c.level) {
                    c.provoke();
                }
            }
        }
        let pace = afflictions.speed(e);
        let (dest, speed, walking) = match c.mode {
            Mode::Chase => match hero_pos {
                Some(h) if flat(pos - c.home).length() < LEASH => {
                    let gap = flat(h - pos).length() - c.radius;
                    if gap > MELEE_REACH * 0.7 {
                        (Some(h), RUN_SPEED * c.run, false)
                    } else {
                        face(&mut tf, h - pos, dt);
                        (None, 0.0, false)
                    }
                }
                _ => {
                    c.mode = Mode::Return;
                    (Some(c.home), RUN_SPEED * c.run, false)
                }
            },
            Mode::Return => (Some(c.home), RUN_SPEED * c.run, false),
            Mode::Idle => {
                c.idle_t -= dt;
                if c.idle_t <= 0.0 {
                    c.idle_t = rng.range(4.0, 11.0);
                    if c.wander > 0.5 {
                        let a = rng.range(0.0, std::f32::consts::TAU);
                        let r = c.wander * rng.unit().sqrt();
                        c.goal = Some(c.home + Vec3::new(a.cos() * r, 0.0, a.sin() * r));
                    }
                }
                (c.goal, WALK_SPEED * c.walk, true)
            }
            Mode::Dead => (None, 0.0, false),
        };
        // Dazed and the like scale the pace itself, so the step and the animation speed agree.
        let speed = speed * pace;

        let mut moved = false;
        let mut new_pos = pos;
        if let Some(dest) = dest {
            let to = flat(dest - pos);
            let dist = to.length();
            if dist > 0.3 {
                let step = step_length(speed, dt, dist);
                new_pos += to / dist * step;
                face(&mut tf, to, dt);
                moved = true;
            } else {
                match c.mode {
                    Mode::Return => {
                        // Home again, whole again.
                        c.mode = Mode::Idle;
                        c.hp = c.max_hp;
                        c.reset_fight();
                        units::set_health(&mut store, c.hp, c.max_hp);
                    }
                    Mode::Idle => c.goal = None,
                    _ => {}
                }
            }
        }
        if moved {
            mv.speed = speed;
            mv.flags = if walking {
                move_flags::FORWARD | move_flags::WALK_MODE
            } else {
                move_flags::FORWARD
            };
        } else if mv.speed != 0.0 || mv.flags != 0 {
            mv.speed = 0.0;
            mv.flags = 0;
        }
        if let Some(h) = world.terrain_height_under(new_pos) {
            new_pos.y = h;
        }
        if tf.translation != new_pos {
            tf.translation = new_pos;
        }
    }
}

/// Puts an override on a creature that is standing whole when its quest is taken: the stats it
/// spawned with are re-scaled and its health refilled, so Garrick Padfoot is the elite from the
/// moment `bounty_padfoot` is accepted, and again after every respawn. A creature that carries
/// the override of an earlier quest changes to this one when the quest of a first-listed one is
/// taken and it stands whole again.
pub(super) fn elite_sync(
    quests: Res<Quests>,
    zone: Res<Zone>,
    mut creatures: Query<(&mut Creature, &mut ObjectStore)>,
) {
    let t = tuning();
    if t.creature_override.is_empty() {
        return;
    }
    for (mut c, mut store) in &mut creatures {
        if !c.alive() || c.add || c.hp < c.max_hp {
            continue;
        }
        let Some(i) = t.active_override(c.entry, &quests) else {
            continue;
        };
        if c.elite == Some(i) {
            continue;
        }
        let Some(def) = zone.creature(c.entry) else {
            continue;
        };
        let ov = &t.creature_override[i];
        let (hp, damage) = t.scale_with(def, zone.spawn_count(c.entry), c.level, Some(ov));
        c.elite = Some(i);
        c.hp = hp;
        c.max_hp = hp;
        c.damage = damage;
        c.reset_fight();
        units::set_health(&mut store, hp, hp);
        if ov.drops_only() {
            info!(
                "hearthmoor: {} carries drops: {:?}",
                c.name,
                ov.drops
                    .iter()
                    .map(|d| (d.item, d.chance))
                    .collect::<Vec<_>>()
            );
        } else {
            info!(
                "hearthmoor: elite {}: {hp:.0} hp, {damage:.1} a swing every {:.2}s",
                c.name, c.attack_s
            );
        }
    }
}

/// One elite fight, measured for the log: when it began and how low the hero's health fell.
#[derive(Default)]
pub(super) struct EliteFight {
    entity: Option<Entity>,
    t: f32,
    hero_low_pct: f32,
    called: u32,
    enraged: bool,
    /// Heavy blows that landed on a foe that was Dazed (it stumbled) and on one that was not.
    windups_dazed: u32,
    windups_undazed: u32,
    /// Bandages bound to the end, and bandages a bleed spoiled.
    bandages_healed: u32,
    bandages_failed: u32,
}

impl EliteFight {
    /// The fight's line for the log, `what` saying how it ended.
    fn summary(&self, name: &str, what: &str) -> String {
        format!(
            "hearthmoor: elite fight: {name} {what} after {:.1}s; hero low {:.0}%; called {}; enraged {}; \
             wind-ups dazed {} undazed {}; bandages healed {} failed {}",
            self.t,
            self.hero_low_pct,
            self.called,
            self.enraged,
            self.windups_dazed,
            self.windups_undazed,
            self.bandages_healed,
            self.bandages_failed
        )
    }
}

/// The elite phases: below each phase's health the foe speaks, calls its help and swings faster,
/// once a fight. Its heavy strikes wind up and come due, and its bandages are bound or spoiled
/// (see [`mechanics`]). Logs the fight's length and the hero's lowest health when it ends.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(super) fn phases(
    time: Res<Time>,
    mut state: ResMut<HeroState>,
    zone: Res<Zone>,
    mut afflictions: ResMut<Afflictions>,
    mut fight: Local<EliteFight>,
    mut commands: Commands,
    mut rng: ResMut<Rng>,
    mut respawns: ResMut<Respawns>,
    mut chronicle: ResMut<super::ui::Chronicle>,
    mut creatures: Query<(Entity, &Transform, &mut Creature, &mut ObjectStore)>,
) {
    let dt = time.delta_secs();
    let t = tuning();
    let mut calls: Vec<(Vec3, u32, u32)> = Vec::new();
    for (e, tf, mut c, mut store) in &mut creatures {
        let Some(ov) = c
            .elite
            .and_then(|i| t.creature_override.get(i))
            .filter(|o| !o.drops_only())
        else {
            continue;
        };
        if fight.entity == Some(e) {
            fight.t += dt;
            let pct = (state.hp / state.max_hp.max(1.0) * 100.0).clamp(0.0, 100.0);
            fight.hero_low_pct = fight.hero_low_pct.min(pct);
            if !c.alive() || c.mode != Mode::Chase || state.dead() {
                let what = if state.dead() {
                    "was lost, the hero fell,"
                } else if c.alive() {
                    "reset"
                } else {
                    "fell"
                };
                // A foe that only stood a moment (a leash, a hero risen beside it) is not a fight.
                if fight.t >= 5.0 || !c.alive() || state.dead() {
                    info!("{}", fight.summary(&c.name, what));
                }
                *fight = EliteFight::default();
            }
        }
        if !c.alive() || c.mode != Mode::Chase {
            continue;
        }
        if fight.entity.is_none() && !state.dead() && state.hp > 0.0 {
            *fight = EliteFight {
                entity: Some(e),
                hero_low_pct: 100.0,
                ..default()
            };
        }
        mechanics(
            ov,
            &mut c,
            &mut store,
            afflictions.get_mut(e),
            &mut state,
            &mut fight,
            &mut chronicle,
            dt,
        );
        let share = c.hp / c.max_hp.max(1.0);
        for (j, p) in ov.phase.iter().enumerate().take(MAX_PHASES) {
            if c.fired & (1 << j) != 0 || share >= p.below_hp {
                continue;
            }
            c.fired |= 1 << j;
            if p.attack_speed_mult != 1.0 {
                fight.enraged = true;
            }
            c.refresh_swing();
            if let Some(say) = &p.say {
                chronicle.say(say.clone(), 0xFF6A5A);
            }
            if let Some(call) = &p.call {
                calls.push((tf.translation, call.entry, call.count));
                fight.called += call.count;
            }
            info!(
                "hearthmoor: elite {} below {:.0}% ({:.0}/{:.0}): calls {}, swing every {:.2}s",
                c.name,
                p.below_hp * 100.0,
                c.hp,
                c.max_hp,
                p.call.as_ref().map_or(0, |c| c.count),
                c.attack_s
            );
        }
    }
    for (at, entry, count) in calls {
        let Some(def) = zone.creature(entry) else {
            continue;
        };
        for _ in 0..count {
            // Beside the caller, a few yards off, on the ground it stands on.
            let a = rng.range(0.0, std::f32::consts::TAU);
            let r = rng.range(2.5, 4.5);
            let home = at + Vec3::new(a.cos() * r, 0.0, a.sin() * r);
            spawn_body(
                &mut commands,
                &zone,
                &mut rng,
                &mut respawns,
                def,
                Body {
                    row: usize::MAX,
                    serial_id: 0xADD,
                    home,
                    facing: a + std::f32::consts::PI,
                    wander: 0.0,
                    respawn_s: 0.0,
                    add: true,
                },
            );
        }
    }
}

/// One frame of an elite's heavy strike and bandages, which only act on one at a time: a bandage
/// binds while no blow is winding up, and a wind-up begins only while no bandage is.
///
/// A wind-up runs `windup_s`; when it ends the blow is *due* (`Creature::strike_due`) and
/// `combat::creature_attacks` lands it that frame. A Dazed foe at that moment stumbles: the due
/// blow is weaker and the hero gets an Opening. A bandage begins by clearing any bleed on the foe
/// (the old wrapping), heals evenly over its time and fails the moment a bleed is laid on it while
/// it binds; damage never interrupts it.
#[allow(clippy::too_many_arguments)]
fn mechanics(
    ov: &'static Override,
    c: &mut Creature,
    store: &mut ObjectStore,
    fx: Option<&mut Effects>,
    state: &mut HeroState,
    fight: &mut EliteFight,
    chronicle: &mut super::ui::Chronicle,
    dt: f32,
) {
    let bleeding = fx.as_ref().is_some_and(|f| f.has(Effect::Bleeding));
    // A bandage under way: bound to the end, or soaked through by a bleed.
    if let Some(mut b) = c.bandaging {
        let row = &ov.bandage[b.row];
        if bleeding {
            c.bandaging = None;
            c.swing_t = c.swing_t.max(0.6);
            fight.bandages_failed += 1;
            chronicle.say(row.fail_say.clone(), 0xFF6A5A);
            info!(
                "hearthmoor: elite {} bandage failed (bleeding) at {:.0}/{:.0}",
                c.name, c.hp, c.max_hp
            );
        } else {
            let step = dt.min(b.left);
            c.hp = (c.hp + row.heal * c.max_hp * step / row.over_s).min(c.max_hp);
            units::set_health(store, c.hp, c.max_hp);
            b.left -= dt;
            if b.left <= 0.0 {
                c.bandaging = None;
                c.swing_t = c.swing_t.max(0.6);
                fight.bandages_healed += 1;
                info!(
                    "hearthmoor: elite {} bandage healed to {:.0}/{:.0}",
                    c.name, c.hp, c.max_hp
                );
            } else {
                c.bandaging = Some(b);
            }
        }
        return;
    }
    // A heavy strike winding up lands when its time is out.
    if let (Some(left), Some(s)) = (c.windup, ov.strike.as_ref()) {
        if left > dt {
            c.windup = Some(left - dt);
            return;
        }
        c.windup = None;
        c.strike_t = s.every_s;
        let dazed = fx.as_ref().is_some_and(|f| f.has(Effect::Dazed));
        c.strike_due = Some(dazed);
        if dazed {
            fight.windups_dazed += 1;
            state.effects.apply(Effect::Opening, 0.0);
            chronicle.say(s.stumble_say.clone(), 0xA8C8F0);
        } else {
            fight.windups_undazed += 1;
        }
        info!(
            "hearthmoor: elite {} {}: its {} lands{}",
            c.name,
            if dazed { "stumbles" } else { "stands firm" },
            s.name,
            if dazed { " at half strength" } else { "" }
        );
        return;
    }
    if c.strike_due.is_some() {
        return;
    }
    // A bandage starts once health passes its row, the next one only when this is done.
    let share = c.hp / c.max_hp.max(1.0);
    if let Some((j, row)) = ov
        .bandage
        .iter()
        .enumerate()
        .take(MAX_PHASES)
        .filter(|(j, row)| c.bandaged & (1 << j) == 0 && share < row.below_hp)
        .max_by(|a, b| a.1.below_hp.total_cmp(&b.1.below_hp))
    {
        c.bandaged |= 1 << j;
        // He tears off the old wrapping first: whatever bled him is gone, and only a bleed laid on
        // while he binds soaks the new one through.
        if bleeding {
            if let Some(f) = fx {
                f.remove(Effect::Bleeding);
            }
        }
        c.bandaging = Some(Bandaging {
            row: j,
            left: row.over_s,
        });
        chronicle.say(row.say.clone(), 0xFF6A5A);
        info!(
            "hearthmoor: elite {} stops to bandage at {:.0}/{:.0}{}",
            c.name,
            c.hp,
            c.max_hp,
            if bleeding { " (old wrapping off)" } else { "" }
        );
        return;
    }
    // Otherwise the next heavy strike's clock runs, and its wind-up begins when it is out.
    if let Some(s) = &ov.strike {
        c.strike_t -= dt;
        if c.strike_t <= 0.0 {
            c.windup = Some(s.windup_s);
            chronicle.say(s.say.clone(), 0xFF6A5A);
            info!(
                "hearthmoor: elite {} winds up its {} ({:.1}s)",
                c.name, s.name, s.windup_s
            );
        }
    }
}

/// An add that is no longer fighting (the hero fell or fled) is sent away: it has no home to keep.
pub(super) fn tidy_adds(mut commands: Commands, adds: Query<(Entity, &Guid, &Creature)>) {
    for (e, guid, c) in &adds {
        if c.add && c.alive() && c.mode != Mode::Chase {
            benilla_app::host::forget_local(&mut commands, guid.0, e);
            commands.entity(e).despawn();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aggro_shrinks_as_the_hero_outlevels() {
        assert_eq!(aggro_radius(3, 3), AGGRO_RADIUS);
        assert!(aggro_radius(5, 2) < aggro_radius(3, 2));
        assert!(aggro_radius(1, 5) > AGGRO_RADIUS);
        assert_eq!(aggro_radius(40, 1), AGGRO_MIN);
        assert_eq!(aggro_radius(1, 60), AGGRO_MAX);
    }

    #[test]
    fn a_dazed_creature_covers_half_the_ground() {
        use super::super::effects::Effect;
        let mut afflictions = Afflictions::default();
        let e = World::new().spawn_empty().id();
        let (run, dt) = (RUN_SPEED, 0.5);
        let free = step_length(run * afflictions.speed(e), dt, 100.0);
        afflictions.on(e).apply(Effect::Dazed, 0.0);
        let dazed = step_length(run * afflictions.speed(e), dt, 100.0);
        assert!((dazed - free * 0.5).abs() < 1e-5, "{dazed} vs {free}");
        // It still stops at its goal rather than overshooting.
        assert_eq!(step_length(run * afflictions.speed(e), dt, 0.1), 0.1);
    }

    #[test]
    fn creature_tuning_parses_and_scales_normal_and_boss_tiers() {
        let t: CreatureTuning = toml::from_str(TUNING_DATA).expect("creatures.toml parses");
        let make = |name: &str, level: u8, hp: u32, dmg: f32, rank: u8| CreatureDef {
            entry: 1,
            name: name.into(),
            level_min: level,
            level_max: level,
            displays: vec![1],
            scale: 1.0,
            attack_ms: 2000,
            health: vec![hp],
            damage: vec![dmg],
            speed_walk: 1.0,
            speed_run: 1.0,
            money: [0, 0],
            rank,
        };
        let thug = make("Defias Thug", 4, 86, 13.3, 0);
        let padfoot = make("Garrick Padfoot", 5, 102, 16.6, 0);
        let elite = make("Elite Guard", 4, 86, 13.3, 1);

        assert_eq!(t.tier_for(&thug, 20), CreatureTier::Normal);
        assert_eq!(t.tier_for(&padfoot, 1), CreatureTier::Boss);
        assert_eq!(t.tier_for(&elite, 10), CreatureTier::Boss);

        let (thug_hp, thug_dmg) = t.scale(&thug, 20, 4);
        assert!(thug_hp > 86.0 && thug_dmg > 13.3);
        let (boss_hp, boss_dmg) = t.scale(&padfoot, 1, 5);
        assert!(boss_hp > thug_hp * 2.5, "boss hp {boss_hp} vs {thug_hp}");
        assert!(
            boss_dmg > 10.0 && boss_dmg < thug_dmg,
            "boss dmg {boss_dmg} vs {thug_dmg}"
        );
    }
    /// A zone of the shape the override tests need: creatures 103 and 38, items 1 (green armor) and
    /// 2 (white junk).
    fn test_zone() -> Zone {
        let creature = |entry: u32, name: &str| {
            format!(
                "[[creature]]\nentry = {entry}\nname = \"{name}\"\nlevel_min = 4\nlevel_max = 4\n\
                 displays = [1]\nscale = 0\nattack_ms = 2000\nhealth = [100]\ndamage = [10.0]\n\
                 speed_walk = 1\nspeed_run = 1\n\n"
            )
        };
        let item = |entry: u32, quality: u32| {
            format!(
                "[[item]]\nentry = {entry}\nname = \"I{entry}\"\nclass = 4\nsubclass = 3\n\
                 display = 1\nquality = {quality}\ninventory_type = 5\n\n"
            )
        };
        let text = format!(
            "name = \"T\"\nmap = 0\nstart = [0.0, 0.0, 0.0]\n\n{}{}{}{}",
            creature(103, "Garrick Padfoot"),
            creature(38, "Defias Thug"),
            item(1, 2),
            item(2, 1)
        );
        Zone(toml::from_str(&text).expect("test zone parses"))
    }

    fn tuning_from(extra: &str) -> CreatureTuning {
        toml::from_str(&format!("{TUNING_DATA}\n{extra}")).expect("tuning parses")
    }

    #[test]
    fn the_shipped_overrides_parse_and_validate() {
        let t: CreatureTuning = toml::from_str(TUNING_DATA).expect("creatures.toml parses");
        let o = &t.creature_override[0];
        assert_eq!(
            (o.entry, o.when_quest.as_deref()),
            (103, Some("bounty_padfoot"))
        );
        assert_eq!(o.phase.len(), 2);
        let strike = o.strike.as_ref().expect("the capstone has a heavy strike");
        assert!(strike.windup_s > 0.0 && strike.stumble_mult < 1.0);
        assert_eq!(o.bandage.len(), 2);
        assert!(!o.drops_only());
        let book = Book::northshire();
        assert!(book.quest("bounty_padfoot").is_some());
        // Against a zone that holds Garrick, the thug and the drop, nothing is wrong.
        assert_eq!(
            t.problems(&test_zone_with_drop(&o.drops), &book),
            Vec::<String>::new()
        );
    }

    /// `test_zone` with the shipped drop's items in it.
    fn test_zone_with_drop(drops: &[Drop]) -> Zone {
        let mut zone = test_zone();
        let template = zone.0.item[0].clone();
        for d in drops {
            let entry = d.item;
            if zone.item(entry).is_none() {
                zone.0.item.push(crate::data::ItemDef {
                    entry,
                    ..template.clone()
                });
            }
        }
        zone
    }

    #[test]
    fn an_override_with_nonsense_is_reported() {
        let book = Book::northshire();
        let zone = test_zone();
        let bad = |extra: &str| {
            let t: CreatureTuning = toml::from_str(extra).expect("parses");
            t.problems(&zone, &book).join("\n")
        };
        let base = "[[creature_override]]\nentry = 103\n";
        assert_eq!(bad(base), "");
        assert!(bad("[[creature_override]]\nentry = 999\n").contains("999 is in no zone file"));
        assert!(bad(&format!("{base}when_quest = \"nope\"\n")).contains("no quest `nope`"));
        assert!(bad(&format!("{base}hp_mult = 0\n")).contains("hp_mult"));
        assert!(bad(&format!("{base}damage_mult = -1\n")).contains("damage_mult"));
        assert!(bad(&format!("{base}attack_speed_mult = 99\n")).contains("attack_speed_mult"));
        assert!(bad(&format!("{base}drops = [{{ item = 77 }}]\n")).contains("drop item 77"));
        let drop = |item: u32, chance: &str| {
            format!("{base}drops = [{{ item = {item}, chance = {chance} }}]\n")
        };
        assert_eq!(bad(&drop(1, "0.8")), "");
        assert!(bad(&drop(1, "0")).contains("chance 0 is not in (0, 1]"));
        assert!(bad(&drop(1, "1.5")).contains("chance 1.5 is not in (0, 1]"));
        assert!(bad(&format!(
            "{base}drops = [{{ item = 1 }}, {{ item = 1, chance = 0.5 }}]\n"
        ))
        .contains("listed twice"));
        assert!(bad(&format!("{base}{base}"))
            .contains("second override for the same creature and quest"));
        // Two quests may share a creature, but not after one that always applies.
        let quest = |q: &str| format!("{base}when_quest = \"{q}\"\n");
        assert_eq!(
            bad(&format!("{}{}", quest("bounty_padfoot"), quest("padfoot"))),
            ""
        );
        assert!(bad(&format!("{base}{}", quest("padfoot"))).contains("always applies"));
        let phase = |body: &str| format!("{base}[[creature_override.phase]]\n{body}\n");
        assert!(bad(&phase("below_hp = 1.5\nsay = \"x\"")).contains("below_hp 1.5"));
        assert!(bad(&phase("below_hp = 0.5")).contains("does nothing"));
        assert!(
            bad(&phase("below_hp = 0.5\ncall = { entry = 38, count = 0 }")).contains("calls 0")
        );
        assert!(
            bad(&phase("below_hp = 0.5\ncall = { entry = 38, count = 99 }")).contains("calls 99")
        );
        assert!(
            bad(&phase("below_hp = 0.5\ncall = { entry = 5, count = 1 }")).contains("creature 5")
        );
        let twice = format!(
            "{}[[creature_override.phase]]\nbelow_hp = 0.5\nsay = \"y\"\n",
            phase("below_hp = 0.5\nsay = \"x\"")
        );
        assert!(bad(&twice).contains("used twice"));
        // A table of `defaults` with the one `key = value` of `over` replacing or adding to them.
        let table = |defaults: &[(&str, &str)], over: &str| {
            let (key, value) = over.split_once(" = ").unwrap_or(("", ""));
            let mut rows: Vec<(String, String)> = defaults
                .iter()
                .map(|(k, v)| ((*k).into(), (*v).into()))
                .collect();
            match rows.iter_mut().find(|(k, _)| k == key) {
                Some(row) => row.1 = value.into(),
                None if !key.is_empty() => rows.push((key.into(), value.into())),
                None => {}
            }
            rows.iter()
                .map(|(k, v)| format!("{k} = {v}\n"))
                .collect::<String>()
        };
        let strike = |over: &str| {
            let rows = table(
                &[
                    ("every_s", "15"),
                    ("windup_s", "2"),
                    ("damage_mult", "3"),
                    ("stumble_mult", "0.5"),
                    ("say", "\"a\""),
                    ("stumble_say", "\"b\""),
                ],
                over,
            );
            format!("{base}[creature_override.strike]\n{rows}")
        };
        assert_eq!(bad(&strike("")), "");
        assert!(bad(&strike("first_s = 0")).contains("first_s 0"));
        assert!(bad(&strike("every_s = 0")).contains("every_s 0"));
        assert!(bad(&strike("windup_s = 500")).contains("windup_s 500"));
        assert!(bad(&strike("damage_mult = 0")).contains("damage_mult 0"));
        assert!(bad(&strike("stumble_mult = 1.5")).contains("stumble_mult 1.5"));
        assert!(bad(&strike("say = \" \"")).contains("needs a say"));
        let bandage = |over: &str| {
            let rows = table(
                &[
                    ("below_hp", "0.5"),
                    ("heal", "0.15"),
                    ("over_s", "3"),
                    ("say", "\"a\""),
                    ("fail_say", "\"b\""),
                ],
                over,
            );
            format!("{base}[[creature_override.bandage]]\n{rows}")
        };
        assert_eq!(bad(&bandage("")), "");
        assert!(bad(&bandage("heal = 0")).contains("heal 0"));
        assert!(bad(&bandage("heal = 1.5")).contains("heal 1.5"));
        assert!(bad(&bandage("over_s = 0")).contains("over_s 0"));
        assert!(bad(&bandage("below_hp = 1")).contains("below_hp 1"));
        assert!(bad(&bandage("fail_say = \"\"")).contains("needs a say"));
        let twice = format!(
            "{}[[creature_override.bandage]]\nbelow_hp = 0.5\nheal = 0.1\nover_s = 2\nsay = \"c\"\nfail_say = \"d\"\n",
            bandage("")
        );
        assert!(bad(&twice).contains("used twice"));
        // An unknown key is a parse error, not silently ignored.
        assert!(toml::from_str::<CreatureTuning>(&format!("{base}hp_mutl = 2\n")).is_err());
    }

    #[test]
    fn the_elite_is_tougher_than_the_boss_and_only_while_its_quest_is_taken() {
        let zone = test_zone();
        let t = tuning_from("");
        let def = zone.creature(103).unwrap();
        let (boss_hp, boss_dmg) = t.scale(def, 1, 5);
        let ov = &t.creature_override[0];
        let (hp, dmg) = t.scale_with(def, 1, 5, Some(ov));
        assert!(
            (hp / boss_hp - ov.hp_mult).abs() < 0.01,
            "{hp} vs {boss_hp}"
        );
        assert!(
            (dmg / boss_dmg - ov.damage_mult).abs() < 1e-3,
            "{dmg} vs {boss_dmg}"
        );

        let mut save = crate::save::SaveFile::default();
        let quests = Quests::new(Book::northshire(), &save);
        assert_eq!(t.active_override(103, &quests), None, "not taken yet");
        for done in [false, true] {
            save.quests.insert(
                "bounty_padfoot".into(),
                crate::save::QuestSave {
                    done,
                    progress: vec![0],
                },
            );
            let quests = Quests::new(Book::northshire(), &save);
            assert_eq!(
                t.active_override(103, &quests),
                Some(0),
                "taken (done {done})"
            );
            assert_eq!(
                t.active_override(38, &quests),
                None,
                "no override for thugs"
            );
        }
    }

    #[test]
    fn phases_fire_once_and_an_enrage_quickens_the_swing() {
        let t = tuning_from("");
        let ov = &t.creature_override[0];
        let enrage = ov
            .phase
            .iter()
            .position(|p| p.attack_speed_mult > 1.0)
            .unwrap();
        let mut c = Creature::test_dummy(Mode::Chase);
        c.base_attack_s = 2.0;
        c.attack_s = 2.0;
        c.elite = Some(0);
        c.refresh_swing();
        assert_eq!(c.attack_s, 2.0 / ov.attack_speed_mult);
        c.fired |= 1 << enrage;
        c.refresh_swing();
        let want = 2.0 / (ov.attack_speed_mult * ov.phase[enrage].attack_speed_mult);
        assert!((c.attack_s - want).abs() < 1e-6, "{} vs {want}", c.attack_s);
        c.reset_fight();
        assert_eq!(c.fired, 0);
        assert_eq!(c.attack_s, 2.0 / ov.attack_speed_mult);
        // Its drops are the override's, and a plain creature has none.
        assert_eq!(elite_drops(&c), ov.drops.as_slice());
        assert!(elite_drops(&Creature::test_dummy(Mode::Idle)).is_empty());
    }
    /// The exported zone file holds what the shipped overrides name, and the drop is an uncommon
    /// weapon or armor piece. A clone without the exported data skips this.
    #[test]
    fn the_exported_zone_satisfies_the_overrides() {
        let Ok(file) = crate::data::ZoneFile::load() else {
            return;
        };
        let zone = Zone(file);
        let t: CreatureTuning = toml::from_str(TUNING_DATA).expect("creatures.toml parses");
        assert_eq!(t.problems(&zone, &Book::northshire()), Vec::<String>::new());
        for o in &t.creature_override {
            for d in &o.drops {
                let item = zone.item(d.item).expect("checked above");
                assert_eq!(item.quality, 2, "{} is not uncommon", item.name);
                assert!(
                    matches!(item.class, 2 | 4),
                    "{} is not a weapon or armor",
                    item.name
                );
            }
        }
    }

    #[test]
    fn a_phase_fires_once_and_calls_its_help_into_the_fight() {
        let mut app = App::new();
        app.init_resource::<Time>()
            .init_resource::<HeroState>()
            .insert_resource(test_zone())
            .init_resource::<Rng>()
            .init_resource::<Respawns>()
            .init_resource::<Afflictions>()
            .init_resource::<crate::ui::Chronicle>()
            .add_systems(Update, phases);
        let mut boss = Creature::test_dummy(Mode::Chase);
        (boss.elite, boss.max_hp, boss.hp) = (Some(0), 1000.0, 600.0);
        let boss = app
            .world_mut()
            .spawn((Transform::default(), boss, ObjectStore::default()))
            .id();
        let adds = |app: &mut App| {
            let w = app.world_mut();
            w.query::<&Creature>().iter(w).filter(|c| c.add).count()
        };

        // Above the first phase's share: nothing is called.
        app.update();
        assert_eq!(adds(&mut app), 0);

        // Below it: the call comes once, as fighters already on the hero, with no respawn row.
        app.world_mut().get_mut::<Creature>(boss).unwrap().hp = 400.0;
        app.update();
        app.update();
        assert_eq!(adds(&mut app), 2);
        let w = app.world_mut();
        for c in w.query::<&Creature>().iter(w).filter(|c| c.add) {
            assert_eq!(
                (c.mode, c.entry, c.name.as_str()),
                (Mode::Chase, 38, "Defias Thug")
            );
        }
        let c = w.get::<Creature>(boss).unwrap();
        assert_eq!(c.fired.count_ones(), 1, "only the first phase is reached");

        // The enrage phase quickens the swing and calls no one.
        let before = c.attack_s;
        w.get_mut::<Creature>(boss).unwrap().hp = 200.0;
        app.update();
        assert_eq!(adds(&mut app), 2);
        let c = app.world().get::<Creature>(boss).unwrap();
        assert!(c.attack_s < before, "{} vs {before}", c.attack_s);
    }

    fn taken(ids: &[&str]) -> Quests {
        let mut save = crate::save::SaveFile::default();
        for id in ids {
            save.quests.insert(
                (*id).into(),
                crate::save::QuestSave {
                    done: false,
                    progress: vec![0],
                },
            );
        }
        Quests::new(Book::northshire(), &save)
    }

    #[test]
    fn the_plain_boss_keeps_his_stats_and_drops_the_dagger_at_fifteen_percent() {
        let t = tuning_from("");
        let zone = test_zone();
        let def = zone.creature(103).unwrap();
        let plain = &t.creature_override[1];
        assert_eq!(
            (plain.entry, plain.when_quest.as_deref()),
            (103, Some("padfoot"))
        );
        assert!(plain.drops_only() && !t.creature_override[0].drops_only());
        assert_eq!(
            plain.drops,
            [Drop {
                item: 1917,
                chance: 0.15
            }]
        );
        // His stats and swing are the tier's, exactly, with or without the override.
        assert_eq!(t.scale_with(def, 1, 5, Some(plain)), t.scale(def, 1, 5));
        let mut c = Creature::test_dummy(Mode::Chase);
        (c.base_attack_s, c.attack_s, c.elite) = (2.0, 2.0, Some(1));
        c.refresh_swing();
        assert_eq!(c.attack_s, 2.0);

        // His own row is 15% over many seeded kills, and the elite's the old 80%.
        let zone = test_zone_with_drop(&t.creature_override[0].drops);
        let share = |elite: usize| {
            let mut c = Creature::test_dummy(Mode::Dead);
            c.elite = Some(elite);
            let mut rng = Rng::seeded(42);
            let n = 20_000;
            let fell = (0..n)
                .filter(|_| {
                    !crate::loot::roll_elite_drops(&zone, elite_drops(&c), &mut rng).is_empty()
                })
                .count();
            fell as f64 / f64::from(n)
        };
        let plain_share = share(1);
        assert!(
            (plain_share - 0.15).abs() < 0.01,
            "plain boss {plain_share}"
        );
        let elite_dagger = {
            let mut c = Creature::test_dummy(Mode::Dead);
            c.elite = Some(0);
            let mut rng = Rng::seeded(42);
            (0..20_000)
                .filter(|_| {
                    crate::loot::roll_elite_drops(&zone, elite_drops(&c), &mut rng).contains(&1917)
                })
                .count() as f64
                / 20_000.0
        };
        assert!((elite_dagger - 0.8).abs() < 0.01, "elite {elite_dagger}");
        // Neither plain creatures nor the plain boss before `padfoot` carry anything.
        assert!(elite_drops(&Creature::test_dummy(Mode::Dead)).is_empty());
    }

    #[test]
    fn the_elite_wins_once_its_quest_is_taken() {
        let t = tuning_from("");
        assert_eq!(t.active_override(103, &taken(&[])), None);
        assert_eq!(t.active_override(103, &taken(&["padfoot"])), Some(1));
        assert_eq!(t.active_override(103, &taken(&["bounty_padfoot"])), Some(0));
        assert_eq!(
            t.active_override(103, &taken(&["padfoot", "bounty_padfoot"])),
            Some(0),
            "both taken: the elite is first"
        );
    }

    #[test]
    fn a_plain_boss_standing_whole_becomes_the_elite_when_the_bounty_is_taken() {
        let mut app = App::new();
        app.insert_resource(test_zone())
            .insert_resource(taken(&["padfoot"]))
            .add_systems(Update, elite_sync);
        let mut garrick = Creature::test_dummy(Mode::Idle);
        (garrick.entry, garrick.level, garrick.hp, garrick.max_hp) = (103, 4, 100.0, 100.0);
        let e = app
            .world_mut()
            .spawn((garrick, benilla_app::host::ObjectStore::default()))
            .id();
        let state = |app: &mut App| {
            let c = app.world().get::<Creature>(e).unwrap();
            (c.elite, c.max_hp)
        };
        let t = tuning_from("");
        let zone = test_zone();
        let def = zone.creature(103).unwrap();
        let spawns = zone.spawn_count(103);

        // The plain boss: his tier's HP, the dagger row on him, no elite.
        app.update();
        let (elite, hp) = state(&mut app);
        assert_eq!(elite, Some(1));
        assert_eq!(hp, t.scale(def, spawns, 4).0);
        // Quest 28 taken, and he is whole: the elite takes over at once.
        app.insert_resource(taken(&["padfoot", "bounty_padfoot"]));
        app.update();
        let (elite, hp) = state(&mut app);
        assert_eq!(elite, Some(0));
        let want = t
            .scale_with(def, spawns, 4, Some(&t.creature_override[0]))
            .0;
        assert_eq!(hp, want);
        assert!(hp > 5.0 * t.scale(def, spawns, 4).0 * 0.95, "{hp}");
        // Hurt, he keeps what he has.
        app.world_mut().get_mut::<Creature>(e).unwrap().elite = Some(1);
        app.world_mut().get_mut::<Creature>(e).unwrap().hp = 50.0;
        app.update();
        assert_eq!(state(&mut app).0, Some(1), "not changed mid-fight");
    }

    /// The shipped elite (override 0) as a creature in a fight, whole, with its clocks set.
    fn garrick() -> Creature {
        let mut c = Creature::test_dummy(Mode::Chase);
        (c.entry, c.elite, c.max_hp, c.hp) = (103, Some(0), 1000.0, 1000.0);
        c.reset_fight();
        c
    }

    fn step(
        c: &mut Creature,
        mut fx: Option<&mut Effects>,
        state: &mut HeroState,
        fight: &mut EliteFight,
        chronicle: &mut crate::ui::Chronicle,
        secs: f32,
    ) {
        let ov = c.elite_override().expect("an elite");
        let mut store = ObjectStore::default();
        let dt: f32 = 0.05;
        let mut left = secs;
        while left > 1e-4 {
            let d = dt.min(left);
            mechanics(
                ov,
                c,
                &mut store,
                fx.as_deref_mut(),
                state,
                fight,
                chronicle,
                d,
            );
            left -= d;
        }
    }

    fn with(effect: Effect, power: f32) -> Effects {
        let mut fx = Effects::default();
        fx.apply(effect, power);
        fx
    }

    #[test]
    fn a_heavy_strike_winds_up_in_plain_sight_and_lands_firm_or_stumbling() {
        let t = tuning_from("");
        let s = t.creature_override[0].strike.as_ref().unwrap();
        let (mut state, mut chronicle) = (HeroState::default(), crate::ui::Chronicle::default());
        for dazed in [false, true] {
            let mut c = garrick();
            let mut fight = EliteFight::default();
            let mut daze = with(Effect::Dazed, 0.0);
            let mut fx = dazed.then_some(&mut daze);
            assert_eq!(c.strike_in(), Some(s.first_s.unwrap()));
            assert_eq!(c.act(), None, "nothing to see before it winds up");
            // Just short of the first wind-up: nothing yet.
            step(
                &mut c,
                fx.as_deref_mut(),
                &mut state,
                &mut fight,
                &mut chronicle,
                s.first_s.unwrap() - 0.5,
            );
            assert!(!c.busy() && !c.strike_waits());
            // It begins: told, shown on the bar, and no ordinary swings meanwhile.
            step(
                &mut c,
                fx.as_deref_mut(),
                &mut state,
                &mut fight,
                &mut chronicle,
                0.6,
            );
            assert!(c.busy() && c.strike_in() == Some(0.0));
            assert!(chronicle
                .said()
                .last()
                .unwrap()
                .contains("draws back his blade"));
            let act = c.act().expect("the wind-up shows");
            assert!(
                act.blow && act.label == "Heavy strike" && act.frac < 0.2,
                "{act:?}"
            );
            step(
                &mut c,
                fx.as_deref_mut(),
                &mut state,
                &mut fight,
                &mut chronicle,
                s.windup_s / 2.0,
            );
            assert!((c.act().unwrap().frac - 0.5).abs() < 0.1);
            // It is out: the blow is due, firm or stumbling, and its clock restarts.
            step(
                &mut c,
                fx.as_deref_mut(),
                &mut state,
                &mut fight,
                &mut chronicle,
                s.windup_s,
            );
            assert!(!c.busy() && c.strike_waits());
            assert_eq!(c.strike_t, s.every_s);
            assert_eq!(
                state.effects.has(Effect::Opening),
                dazed,
                "a stumble opens the hero"
            );
            let want = s.damage_mult * if dazed { s.stumble_mult } else { 1.0 };
            assert_eq!(c.take_strike(), Some(want));
            assert!(
                !c.strike_waits() && c.take_strike().is_none(),
                "it lands once"
            );
            assert_eq!(
                (fight.windups_dazed, fight.windups_undazed),
                if dazed { (1, 0) } else { (0, 1) }
            );
            state.effects.clear();
            // And it comes round again after every_s.
            step(
                &mut c,
                fx.as_deref_mut(),
                &mut state,
                &mut fight,
                &mut chronicle,
                s.every_s - 0.5,
            );
            assert!(!c.busy());
            step(&mut c, fx, &mut state, &mut fight, &mut chronicle, 0.6);
            assert!(c.busy());
        }
    }

    #[test]
    fn a_firm_heavy_strike_is_a_real_chunk_and_a_stumble_is_half_of_it() {
        let t = tuning_from("");
        let s = t.creature_override[0].strike.as_ref().unwrap();
        assert!(
            (4.0..=6.0).contains(&s.damage_mult),
            "a firm blow is about five swings, not {}",
            s.damage_mult
        );
        assert_eq!(s.stumble_mult, 0.5, "a stumble is half of it");
        let mut c = garrick();
        c.strike_due = Some(false);
        assert_eq!(c.take_strike(), Some(s.damage_mult));
        c.strike_due = Some(true);
        assert_eq!(c.take_strike(), Some(s.damage_mult * 0.5));
    }

    #[test]
    fn a_bandage_heals_over_its_time_unless_a_bleed_spoils_it() {
        let t = tuning_from("");
        let rows = &t.creature_override[0].bandage;
        let (mut state, mut chronicle) = (HeroState::default(), crate::ui::Chronicle::default());
        let share = |c: &Creature| c.hp / c.max_hp;

        // Clean: below its mark it stops, binds for its time and heals its share, evenly.
        let mut c = garrick();
        let mut fight = EliteFight::default();
        c.hp = 480.0;
        step(&mut c, None, &mut state, &mut fight, &mut chronicle, 0.1);
        assert!(c.is_bandaging() && c.busy());
        assert_eq!(
            c.next_bandage_below(),
            Some(rows[1].below_hp),
            "one row is spent"
        );
        let act = c.act().unwrap();
        assert!(!act.blow && act.label == "Bandaging");
        // Damage does not interrupt it: the hero hits it for a bit mid-way.
        step(
            &mut c,
            None,
            &mut state,
            &mut fight,
            &mut chronicle,
            rows[0].over_s / 2.0,
        );
        let half = share(&c);
        assert!((half - (0.48 + rows[0].heal / 2.0)).abs() < 0.03, "{half}");
        c.hp -= 20.0;
        step(
            &mut c,
            None,
            &mut state,
            &mut fight,
            &mut chronicle,
            rows[0].over_s,
        );
        assert!(!c.is_bandaging());
        assert!(
            (share(&c) - (0.48 - 0.02 + rows[0].heal)).abs() < 0.03,
            "{}",
            share(&c)
        );
        assert_eq!((fight.bandages_healed, fight.bandages_failed), (1, 0));
        assert!(c.swing_t >= 0.6, "it takes a beat to swing again");

        // Bleeding as it would start: he tears off the old wrapping, which clears the bleed, and
        // binds clean to the end.
        let mut bleed = with(Effect::Bleeding, 50.0);
        let mut c = garrick();
        let mut fight = EliteFight::default();
        c.hp = 480.0;
        step(
            &mut c,
            Some(&mut bleed),
            &mut state,
            &mut fight,
            &mut chronicle,
            0.1,
        );
        assert!(c.is_bandaging(), "an old bleed does not stop it");
        assert!(!bleed.has(Effect::Bleeding), "the old wrapping is off");
        step(
            &mut c,
            Some(&mut bleed),
            &mut state,
            &mut fight,
            &mut chronicle,
            rows[0].over_s + 0.1,
        );
        assert!(!c.is_bandaging());
        assert_eq!((fight.bandages_healed, fight.bandages_failed), (1, 0));
        assert!(share(&c) > 0.48 + rows[0].heal - 0.02, "{}", share(&c));

        // A bleed laid on mid-bandage spoils it, keeping what was bound so far.
        let mut c = garrick();
        let mut fight = EliteFight::default();
        c.hp = 480.0;
        step(&mut c, None, &mut state, &mut fight, &mut chronicle, 1.0);
        assert!(c.is_bandaging());
        let mut bleed = with(Effect::Bleeding, 50.0);
        step(
            &mut c,
            Some(&mut bleed),
            &mut state,
            &mut fight,
            &mut chronicle,
            0.1,
        );
        assert!(!c.is_bandaging());
        assert_eq!((fight.bandages_healed, fight.bandages_failed), (0, 1));
        assert!(chronicle.said().last().unwrap().contains("soaks through"));
        let kept = share(&c);
        assert!(kept > 0.48 && kept < 0.48 + rows[0].heal, "{kept}");
        // The second row is still to come at its own mark.
        assert_eq!(c.next_bandage_below(), Some(rows[1].below_hp));
        c.hp = 240.0;
        step(&mut c, None, &mut state, &mut fight, &mut chronicle, 0.1);
        assert!(c.is_bandaging());
        assert_eq!(c.next_bandage_below(), None);
    }

    #[test]
    fn a_bandage_waits_for_a_wind_up_and_a_wind_up_for_a_bandage() {
        let t = tuning_from("");
        let s = t.creature_override[0].strike.as_ref().unwrap();
        let (mut state, mut chronicle) = (HeroState::default(), crate::ui::Chronicle::default());
        let mut c = garrick();
        let mut fight = EliteFight::default();
        // Winding up when health passes the mark: the blow first, then the bandage.
        step(
            &mut c,
            None,
            &mut state,
            &mut fight,
            &mut chronicle,
            s.first_s.unwrap() + 0.1,
        );
        assert!(c.act().is_some_and(|a| a.blow));
        c.hp = 400.0;
        step(
            &mut c,
            None,
            &mut state,
            &mut fight,
            &mut chronicle,
            s.windup_s - 0.5,
        );
        assert!(!c.is_bandaging(), "no bandage mid-blow");
        step(&mut c, None, &mut state, &mut fight, &mut chronicle, 0.6);
        assert!(c.strike_waits());
        step(&mut c, None, &mut state, &mut fight, &mut chronicle, 1.0);
        assert!(!c.is_bandaging(), "the due blow lands first");
        c.take_strike();
        step(&mut c, None, &mut state, &mut fight, &mut chronicle, 0.1);
        assert!(c.is_bandaging());
        // Bandaging, the heavy strike's clock stands still.
        let t0 = c.strike_t;
        step(&mut c, None, &mut state, &mut fight, &mut chronicle, 1.0);
        assert_eq!(c.strike_t, t0);
    }

    #[test]
    fn a_fight_that_starts_again_starts_the_mechanics_afresh() {
        let (mut state, mut chronicle) = (HeroState::default(), crate::ui::Chronicle::default());
        let mut c = garrick();
        let mut fight = EliteFight::default();
        c.hp = 400.0;
        step(&mut c, None, &mut state, &mut fight, &mut chronicle, 0.1);
        assert!(c.is_bandaging());
        c.reset_fight();
        assert!(!c.is_bandaging() && c.windup.is_none() && c.strike_due.is_none());
        assert_eq!(c.bandaged, 0);
        assert_eq!(c.strike_in(), Some(10.0));
        // A creature with no override has none of it.
        let plain = Creature::test_dummy(Mode::Chase);
        assert_eq!(plain.strike_in(), None);
        assert_eq!(plain.next_bandage_below(), None);
        assert!(!plain.busy() && plain.act().is_none());
    }

    #[test]
    fn the_fight_line_counts_the_blows_and_bandages() {
        let fight = EliteFight {
            t: 80.0,
            hero_low_pct: 23.0,
            called: 2,
            enraged: true,
            windups_dazed: 4,
            windups_undazed: 1,
            bandages_healed: 1,
            bandages_failed: 1,
            ..default()
        };
        let line = fight.summary("Garrick Padfoot", "fell");
        assert!(line.contains("fell after 80.0s; hero low 23%; called 2; enraged true"));
        assert!(line.contains("wind-ups dazed 4 undazed 1; bandages healed 1 failed 1"));
    }
}
