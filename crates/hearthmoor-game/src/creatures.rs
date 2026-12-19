//! The zone's creatures: spawned where the database places them, strolling near their spot,
//! closing on the hero when it comes near or strikes, leashing home, and coming back after death.

use std::sync::LazyLock;

use benilla_world::world_point::WorldPoint;
use bevy::prelude::*;
use serde::Deserialize;

use super::combat::{HeroState, MELEE_REACH};
use super::data::{CreatureDef, Zone};
use super::effects::Afflictions;
use super::hero::{Hero, RUN_SPEED};
use super::rng::Rng;
use super::units::{self, face, flat, wow_to_bevy, UnitSpec};
use benilla_app::host::ObjectStore;
use benilla_app::host::{move_flags, MovementState};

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

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct CreatureTuning {
    #[serde(default)]
    tier: TierTable,
    #[serde(default)]
    level: Vec<LevelMult>,
    #[serde(default)]
    tier_override: Vec<TierOverride>,
}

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
        let (base_hp, base_dmg) = def.stats_at(level);
        let tier = match self.tier_for(def, spawn_count) {
            CreatureTier::Normal => self.tier.normal,
            CreatureTier::Boss => self.tier.boss,
        };
        let lvl = self.level_mult(level);
        let hp = (base_hp * lvl.hp * tier.hp).round().max(1.0);
        let dmg = (base_dmg * lvl.damage * tier.damage).max(1.0);
        (hp, dmg)
    }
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
        }
    }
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
    let Some(&display) = rng.pick(&def.displays) else {
        return;
    };
    let span = f32::from(def.level_max.saturating_sub(def.level_min)) + 1.0;
    let level = def.level_min + (rng.unit() * span).floor().min(span - 1.0) as u8;
    let (hp, damage) = tuning().scale(def, zone.spawn_count(spawn.entry), level);
    let scale = if def.scale > 0.0 { def.scale } else { 1.0 };
    respawns.generation += 1;
    let serial = (respawns.generation << 32) | u64::from(spawn.id);
    let home = wow_to_bevy(spawn.pos);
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
        home,
        // WoW's orientation is the Bevy yaw: facing (cos o, sin o) maps to yaw o.
        spawn.facing,
    );
    commands.entity(e).insert(Creature {
        spawn: index,
        entry: spawn.entry,
        name: def.name.clone(),
        level,
        hp,
        max_hp: hp,
        damage,
        attack_s: def.attack_ms as f32 / 1000.0,
        swing_t: 0.0,
        home,
        wander: spawn.wander,
        radius: 0.6 + 0.4 * scale,
        walk: def.speed_walk.max(0.2),
        run: def.speed_run.max(0.2),
        mode: Mode::Idle,
        goal: None,
        idle_t: rng.range(0.5, 6.0),
        dead_t: 0.0,
        respawn_s: (spawn.respawn_s as f32).min(RESPAWN_CAP_S),
        grounded: false,
    });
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
}
