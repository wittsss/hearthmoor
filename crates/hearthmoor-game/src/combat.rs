//! The fight: the hero's auto-attack on its target (the white swings, the only thing that fires on
//! its own), the abilities the player presses, the creatures' swings back, deaths, and the XP every
//! blow trains.

use bevy::prelude::*;

use super::creatures::{Creature, Mode, Respawns};
use super::data::Zone;
use super::hero::{hero_start, Hero, MoveOrder};
use super::quests::{AbilityLanded, Killed, Quests};
use super::realm::Belongings;
use super::rng::Rng;
use super::skills::{Skill, Skills};
use super::ui::Chronicle;
use super::units::{self, flat, Fx};
use benilla_app::host::{Guid, HitFlash, ObjectStore, OfflineLink, SwingLanded};
use bevy::ecs::system::SystemParam;

/// Melee reach from the hero's centre to a body's edge, yards.
pub(super) const MELEE_REACH: f32 = 2.6;
/// The hero's swing timer, seconds, and as the character window's attack time.
const HERO_SWING_S: f32 = 2.0;
pub(super) const SWING_MS: u32 = 2000;
/// XP per point of damage dealt or taken. One keeps Northshire's skills near level 6-8 by the
/// end of its quests, the zone's 1-6 range.
const XP_PER_DAMAGE: f32 = 1.0;
/// The most of a blow Defence and a shield together turn aside.
const MITIGATION_CAP: f32 = 0.6;
/// Seconds out of combat before health comes back, and how fast (share of max per second).
const REGEN_DELAY: f32 = 4.0;
const REGEN_RATE: f32 = 0.05;
/// A corpse lingers this long before it is cleared away.
const CORPSE_S: f32 = 8.0;
/// How long a corpse with loot on it waits to be looted, seconds.
const LOOT_CORPSE_S: f32 = 120.0;
/// Seconds before an ability cooldown ends that a press is buffered to fire when ready.
pub(super) const INPUT_BUFFER_S: f32 = 0.2;
/// The hero lies dead this long before rising at the zone's start.
const DEATH_S: f32 = 5.0;
const CRIT_CHANCE: f32 = 0.05;

/// The hero's selection, and whether it is swinging at it.
#[derive(Resource, Default)]
pub(super) struct Target {
    pub(super) entity: Option<Entity>,
    pub(super) attacking: bool,
}

impl Target {
    pub(super) fn engage(&mut self, e: Entity) {
        self.entity = Some(e);
        self.attacking = true;
    }

    pub(super) fn clear(&mut self) {
        self.entity = None;
        self.attacking = false;
    }
}

/// One action-bar ability.
pub(super) struct Ability {
    pub(super) skill: Skill,
    /// The `Spell.dbc` id whose visuals it plays.
    pub(super) spell: u32,
    pub(super) key: KeyCode,
    pub(super) key_label: &'static str,
    pub(super) cooldown: f32,
    /// Seconds until it is ready.
    pub(super) left: f32,
    /// Pressed this frame, waiting for [`cast_abilities`].
    pub(super) pressed: bool,
    /// Seconds left on a buffered press (up to [`INPUT_BUFFER_S`]).
    buffer_t: f32,
    /// Learned from a quest ([`sync_unlocks`]).
    pub(super) unlocked: bool,
}

impl Ability {
    /// Records a player press (key or button click), latching it for [`INPUT_BUFFER_S`] seconds.
    pub(super) fn press(&mut self) {
        self.pressed = true;
        if self.unlocked {
            self.buffer_t = INPUT_BUFFER_S;
        }
    }

    /// Advances cooldown and input buffer by `dt`. Returns `(should_fire, was_pressed_now)`.
    /// A press up to [`INPUT_BUFFER_S`] seconds before cooldown ends fires on the frame it ends.
    pub(super) fn step(&mut self, dt: f32, dead: bool) -> (bool, bool) {
        const EPS: f32 = 1e-5;
        let was_pressed = std::mem::take(&mut self.pressed);
        if was_pressed && self.unlocked {
            self.buffer_t = INPUT_BUFFER_S;
        }
        let prev_left = self.left;
        self.left = (self.left - dt).max(0.0);
        if self.left <= EPS {
            self.left = 0.0;
        }
        if dead || !self.unlocked {
            self.buffer_t = 0.0;
            return (false, was_pressed);
        }
        let ready_now = self.left == 0.0;
        let fire_from_buffer = ready_now && self.buffer_t > 0.0 && self.buffer_t + EPS >= prev_left;
        if ready_now && (was_pressed || fire_from_buffer) {
            self.buffer_t = 0.0;
            return (true, was_pressed);
        }
        if self.buffer_t > 0.0 {
            self.buffer_t = (self.buffer_t - dt).max(0.0);
            if self.buffer_t <= EPS {
                self.buffer_t = 0.0;
            }
        }
        (false, was_pressed)
    }

    /// Whether a player press is currently buffered waiting for the cooldown to end.
    pub(super) fn is_buffered(&self) -> bool {
        self.unlocked && self.left > 0.0 && self.buffer_t > 0.0
    }
}

#[derive(Resource)]
pub(super) struct HeroState {
    pub(super) hp: f32,
    pub(super) max_hp: f32,
    swing_t: f32,
    /// Seconds since the hero last struck or was struck.
    calm_t: f32,
    dead_t: Option<f32>,
    pub(super) abilities: [Ability; 2],
}

impl Default for HeroState {
    fn default() -> Self {
        Self {
            hp: max_hp(1),
            max_hp: max_hp(1),
            swing_t: 0.0,
            calm_t: REGEN_DELAY,
            dead_t: None,
            abilities: [
                Ability {
                    skill: Skill::HeroicStrike,
                    spell: 78,
                    key: KeyCode::Digit1,
                    key_label: "1",
                    cooldown: 6.0,
                    left: 0.0,
                    pressed: false,
                    buffer_t: 0.0,
                    unlocked: false,
                },
                Ability {
                    skill: Skill::ThunderClap,
                    spell: 6343,
                    key: KeyCode::Digit2,
                    key_label: "2",
                    cooldown: 10.0,
                    left: 0.0,
                    pressed: false,
                    buffer_t: 0.0,
                    unlocked: false,
                },
            ],
        }
    }
}

impl HeroState {
    pub(super) fn dead(&self) -> bool {
        self.dead_t.is_some()
    }
}

const THUNDER_CLAP_RADIUS: f32 = 8.0;

/// Health grows with Defence. Enough at the start to take on two or three of Northshire's
/// kobolds at once, as their crowded fields ask.
fn max_hp(defence: u32) -> f32 {
    100.0 + 14.0 * defence as f32
}

/// The weapon damage the base swing already counts: the Worn Shortsword's average, so the
/// starting blade adds nothing and a better one adds its difference.
const BASE_WEAPON: f32 = 2.0;

/// An auto-attack swing grows with Melee and the main-hand weapon's average damage.
fn swing_damage(melee: u32, weapon: f32) -> f32 {
    (6.0 + 2.2 * melee as f32 + weapon - BASE_WEAPON).max(1.0)
}

/// A swing's spread around its middle, for the character window's damage line.
pub(super) fn swing_range(skills: &Skills, weapon: f32) -> (f32, f32) {
    let mid = swing_damage(skills.level(Skill::Melee), weapon);
    (mid * 0.8, mid * 1.2)
}

/// Blows land softer with Defence, 1 % per level, and with armor as 1.12 reduces physical damage:
/// `armor / (armor + 400 + 85 * attacker level)` (vmangos `Unit::CalcArmorReducedDamage`).
fn mitigation(defence: u32, armor: u32, attacker_level: u8) -> f32 {
    let armor = armor as f32;
    let reduced = armor / (armor + 400.0 + 85.0 * f32::from(attacker_level));
    (defence as f32 * 0.01 + reduced).min(MITIGATION_CAP)
}

/// What the hero wears, as the fight reads it.
#[derive(SystemParam)]
pub(super) struct Worn<'w> {
    belongings: Res<'w, Belongings>,
    zone: Res<'w, Zone>,
}

impl Worn<'_> {
    fn weapon(&self) -> f32 {
        self.belongings.inv.weapon_damage(&self.zone.0.item)
    }

    fn armor(&self) -> u32 {
        self.belongings.inv.armor(&self.zone.0.item)
    }
}

/// Trains `skill`, announcing a level reached.
fn train(
    skills: &mut Skills,
    fx: &mut Fx,
    chronicle: &mut Chronicle,
    hero: Entity,
    skill: Skill,
    damage: f32,
) {
    if let Some(level) = skills.add(skill, damage * XP_PER_DAMAGE) {
        fx.word(
            hero,
            format!("{} {level}!", skill.name()),
            units::COLOR_LEVEL,
        );
        chronicle.say(format!("{} reached level {level}!", skill.name()), 0xF2CF6B);
        chronicle.cue(super::sounds::LEVEL_UP);
    }
}

/// Lands `damage` on a creature; true when it dies of it.
fn strike(
    c: &mut Creature,
    guid: u64,
    store: &mut ObjectStore,
    link: Option<&OfflineLink>,
    damage: f32,
) -> bool {
    c.hp = (c.hp - damage).max(0.0);
    c.provoke();
    if c.hp <= 0.0 {
        c.mode = Mode::Dead;
        c.dead_t = 0.0;
        units::signal_death(link, guid, store, c.max_hp);
        return true;
    }
    units::set_health(store, c.hp, c.max_hp);
    false
}

/// A roll around `base`: ±15 %, and a crit doubles it.
fn roll(rng: &mut Rng, base: f32) -> (f32, bool) {
    let crit = rng.unit() < CRIT_CHANCE;
    let d = base * rng.range(0.85, 1.15) * if crit { 2.0 } else { 1.0 };
    (d.max(1.0), crit)
}

/// 1 and 2 press the abilities. Nothing but the white swing fires on its own.
pub(super) fn ability_keys(keys: Res<ButtonInput<KeyCode>>, mut state: ResMut<HeroState>) {
    for a in &mut state.abilities {
        if keys.just_pressed(a.key) {
            a.press();
        }
    }
}

/// An ability is usable once a quest taught it.
pub(super) fn sync_unlocks(quests: Res<Quests>, mut state: ResMut<HeroState>) {
    if !quests.is_changed() && !state.is_added() {
        return;
    }
    for a in &mut state.abilities {
        a.unlocked = quests.unlocked(a.skill);
    }
}

/// Tells the quests a creature died, and the chronicle.
fn defeated(c: &Creature, chronicle: &mut Chronicle, kills: &mut MessageWriter<Killed>) {
    chronicle.say(
        format!("You defeated {} (level {}).", c.name, c.level),
        0xD8D0C0,
    );
    kills.write(Killed { entry: c.entry });
}

/// Brightens a struck unit's model for the hit flash, as long as the target frame's.
fn flash(commands: &mut Commands, e: Entity, now: f32) {
    commands.entity(e).try_insert(HitFlash {
        until: now + super::ui::TARGET_FLASH_S,
    });
}

/// A melee hit's floating number and flashes, the moment the client lands it ([`SwingLanded`],
/// one per swing [`Fx::melee_swing`] routed through the offline link). It runs in the input
/// stage, the frame after the impact key: ahead of the client's animation driver, which arms the
/// victim's flinch that frame, and of the floating-text append, so number, flashes and flinch all
/// land on one frame. Damage, health and XP were settled when the swing was computed.
pub(super) fn land_swings(
    time: Res<Time>,
    mut commands: Commands,
    mut landed: MessageReader<SwingLanded>,
    mut fx: Fx,
    hero: Query<(), With<Hero>>,
    creatures: Query<&Creature>,
) {
    let now = time.elapsed_secs();
    for l in landed.read() {
        let Some(victim) = l.victim else { continue };
        let crit = l.hit_info & units::HITINFO_CRITICAL != 0;
        let damage = l.damage as f32;
        if hero.contains(victim) {
            fx.number(victim, damage, crit, units::COLOR_HURT);
        } else if creatures.get(victim).is_ok_and(Creature::alive) {
            fx.damage(victim, damage, crit);
        } else {
            // A killing blow's number went up when it was computed (`hero_attacks`), and skipping
            // dead creatures prevents a later flush or non-lootable impact from duplicating it.
            continue;
        }
        if !l.text_only {
            flash(&mut commands, victim, now);
        }
    }
}

/// The hero swings at its target while it is in reach.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(super) fn hero_attacks(
    time: Res<Time>,
    mut commands: Commands,
    mut rng: ResMut<Rng>,
    mut state: ResMut<HeroState>,
    mut target: ResMut<Target>,
    mut skills: ResMut<Skills>,
    mut fx: Fx,
    mut chronicle: ResMut<Chronicle>,
    mut kills: MessageWriter<Killed>,
    worn: Worn,
    hero: Query<(Entity, &Guid, &Transform), With<Hero>>,
    mut creatures: Query<(&Guid, &Transform, &mut Creature, &mut ObjectStore), Without<Hero>>,
) {
    let dt = time.delta_secs();
    state.swing_t = (state.swing_t - dt).max(0.0);
    let Ok((hero_e, hero_guid, me)) = hero.single() else {
        return;
    };
    if state.dead() || !target.attacking {
        return;
    }
    let Some(e) = target.entity else { return };
    let Ok((c_guid, tf, mut c, mut store)) = creatures.get_mut(e) else {
        target.clear();
        return;
    };
    if !c.alive() {
        target.attacking = false;
        return;
    }
    let gap = flat(tf.translation - me.translation).length() - c.radius;
    if gap > MELEE_REACH || state.swing_t > 0.0 {
        return;
    }
    let (dmg, crit) = roll(
        &mut rng,
        swing_damage(skills.level(Skill::Melee), worn.weapon()),
    );
    state.swing_t = HERO_SWING_S;
    state.calm_t = 0.0;
    benilla_app::host::index_local(&mut commands, c_guid.0, e);
    fx.melee_swing(hero_e, hero_guid.0, e, c_guid.0, dmg, crit);
    let landed = dmg.min(c.hp);
    let killed = strike(&mut c, c_guid.0, &mut store, fx.link(), dmg);
    // Over the link the number waits for the impact ([`land_swings`]), but a killing blow's
    // shows now: its corpse may turn lootable first, and `0x624552` shows nothing on one.
    if fx.link().is_none() || killed {
        fx.damage(e, dmg, crit);
        flash(&mut commands, e, time.elapsed_secs());
    }
    if killed {
        defeated(&c, &mut chronicle, &mut kills);
        target.attacking = false;
    }
    train(
        &mut skills,
        &mut fx,
        &mut chronicle,
        hero_e,
        Skill::Melee,
        landed,
    );
}

/// Fires the abilities that were pressed (including presses buffered up to [`INPUT_BUFFER_S`]).
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(super) fn cast_abilities(
    time: Res<Time>,
    mut commands: Commands,
    mut rng: ResMut<Rng>,
    mut state: ResMut<HeroState>,
    mut target: ResMut<Target>,
    mut skills: ResMut<Skills>,
    mut fx: Fx,
    mut chronicle: ResMut<Chronicle>,
    mut kills: MessageWriter<Killed>,
    mut landed: MessageWriter<AbilityLanded>,
    worn: Worn,
    hero: Query<(Entity, &Transform), With<Hero>>,
    mut creatures: Query<
        (Entity, &Guid, &Transform, &mut Creature, &mut ObjectStore),
        Without<Hero>,
    >,
) {
    let dt = time.delta_secs();
    let dead = state.dead();
    let weapon = worn.weapon();
    let hero_info = hero.single().ok().map(|(e, tf)| (e, tf.translation));
    for i in 0..state.abilities.len() {
        let (should_fire, was_pressed) = state.abilities[i].step(dt, dead);
        let (skill, spell, cooldown, unlocked) = {
            let a = &state.abilities[i];
            (a.skill, a.spell, a.cooldown, a.unlocked)
        };
        if !unlocked {
            if was_pressed {
                chronicle.say(
                    format!("You haven't learned {} yet.", skill.name()),
                    0x9A8F80,
                );
            }
            continue;
        }
        if !should_fire {
            continue;
        }
        let Some((hero_e, me_pos)) = hero_info else {
            continue;
        };
        let level = skills.level(skill);
        // Who it lands on.
        let hits: Vec<Entity> = match skill {
            Skill::ThunderClap => creatures
                .iter()
                .filter(|(_, _, tf, c, _)| {
                    c.alive()
                        && flat(tf.translation - me_pos).length() - c.radius <= THUNDER_CLAP_RADIUS
                })
                .map(|(e, ..)| e)
                .collect(),
            _ => target
                .entity
                .filter(|e| {
                    creatures.get(*e).is_ok_and(|(_, _, tf, c, _)| {
                        c.alive()
                            && flat(tf.translation - me_pos).length() - c.radius <= MELEE_REACH
                    })
                })
                .into_iter()
                .collect(),
        };
        if hits.is_empty() {
            chronicle.say(format!("{}: nothing in reach.", skill.name()), 0x9A8F80);
            continue;
        }
        state.abilities[i].left = cooldown;
        state.calm_t = 0.0;
        fx.cast(hero_e, spell, &hits);
        let base = match skill {
            Skill::ThunderClap => 5.0 + 2.5 * level as f32,
            _ => swing_damage(skills.level(Skill::Melee), weapon) * 1.4 + 4.0 * level as f32,
        };
        landed.write(AbilityLanded {
            skill,
            targets: hits.len() as u32,
        });
        let mut trained = 0.0;
        for e in hits {
            let Ok((_, c_guid, _, mut c, mut store)) = creatures.get_mut(e) else {
                continue;
            };
            let (dmg, crit) = roll(&mut rng, base);
            fx.damage(e, dmg, crit);
            flash(&mut commands, e, time.elapsed_secs());
            trained += dmg.min(c.hp);
            benilla_app::host::index_local(&mut commands, c_guid.0, e);
            if strike(&mut c, c_guid.0, &mut store, fx.link(), dmg) {
                defeated(&c, &mut chronicle, &mut kills);
                if target.entity == Some(e) {
                    target.attacking = false;
                }
            }
        }
        // A clap with nothing selected picks a fight with what it hit.
        if target.entity.is_none() {
            if let Some((e, ..)) = creatures
                .iter()
                .find(|(_, _, _, c, _)| c.alive() && c.mode == Mode::Chase)
            {
                target.engage(e);
            }
        }
        train(&mut skills, &mut fx, &mut chronicle, hero_e, skill, trained);
    }
}

/// The creatures in reach swing back; the hero fights whatever hits it when it has no target.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(super) fn creature_attacks(
    time: Res<Time>,
    mut commands: Commands,
    mut rng: ResMut<Rng>,
    mut state: ResMut<HeroState>,
    mut target: ResMut<Target>,
    mut order: ResMut<MoveOrder>,
    mut skills: ResMut<Skills>,
    mut fx: Fx,
    mut chronicle: ResMut<Chronicle>,
    worn: Worn,
    hero: Query<(Entity, &Guid, &Transform), With<Hero>>,
    mut creatures: Query<(Entity, &Guid, &Transform, &mut Creature), Without<Hero>>,
) {
    let dt = time.delta_secs();
    let Ok((hero_e, hero_guid, me)) = hero.single() else {
        return;
    };
    if state.dead() {
        return;
    }
    let (defence, armor) = (skills.level(Skill::Defence), worn.armor());
    for (e, c_guid, tf, mut c) in &mut creatures {
        if c.mode != Mode::Chase {
            continue;
        }
        c.swing_t = (c.swing_t - dt).max(0.0);
        let gap = flat(tf.translation - me.translation).length() - c.radius;
        if gap > MELEE_REACH || c.swing_t > 0.0 {
            continue;
        }
        c.swing_t = c.attack_s;
        let (raw, crit) = roll(&mut rng, c.damage);
        let dmg = (raw * (1.0 - mitigation(defence, armor, c.level))).max(1.0);
        state.hp -= dmg;
        state.calm_t = 0.0;
        benilla_app::host::index_local(&mut commands, c_guid.0, e);
        fx.melee_swing(e, c_guid.0, hero_e, hero_guid.0, dmg, crit);
        // Over the link the number waits for the impact ([`land_swings`]).
        if fx.link().is_none() {
            fx.number(hero_e, dmg, crit, units::COLOR_HURT);
            flash(&mut commands, hero_e, time.elapsed_secs());
        }
        // Auto-retaliate: with nothing to fight and nowhere to go, fight back.
        if target.entity.is_none() || (!target.attacking && order.0.is_none()) {
            target.engage(e);
            order.0 = None;
        }
        train(
            &mut skills,
            &mut fx,
            &mut chronicle,
            hero_e,
            Skill::Defence,
            dmg,
        );
        if state.hp <= 0.0 {
            break;
        }
    }
}

/// Clears corpses away and queues their return; drops a target that is gone.
pub(super) fn reap(
    time: Res<Time>,
    mut commands: Commands,
    mut target: ResMut<Target>,
    mut respawns: ResMut<Respawns>,
    mut creatures: Query<(Entity, &Guid, &mut Creature, Has<super::loot::Loot>)>,
) {
    let dt = time.delta_secs();
    for (e, guid, mut c, loot) in &mut creatures {
        if c.alive() {
            continue;
        }
        c.dead_t += dt;
        let stay = if loot { LOOT_CORPSE_S } else { CORPSE_S };
        if c.dead_t >= stay {
            // The respawn counts from when an unlooted corpse would have gone.
            let waited = c.dead_t - CORPSE_S;
            respawns
                .pending
                .push((c.spawn, (c.respawn_s - waited).max(1.0)));
            benilla_app::host::forget_local(&mut commands, guid.0, e);
            commands.entity(e).despawn();
            if target.entity == Some(e) {
                target.clear();
            }
        }
    }
    if let Some(e) = target.entity {
        if creatures.get(e).is_err() {
            target.clear();
        }
    }
}

/// Health from Defence, regeneration out of combat, death and rising again.
#[allow(clippy::too_many_arguments)]
pub(super) fn hero_vitals(
    time: Res<Time>,
    zone: Res<Zone>,
    skills: Res<Skills>,
    link: Option<Res<OfflineLink>>,
    mut state: ResMut<HeroState>,
    mut target: ResMut<Target>,
    mut order: ResMut<MoveOrder>,
    mut chronicle: ResMut<Chronicle>,
    mut hero: Query<(&Guid, &mut Transform, &mut ObjectStore), With<Hero>>,
) {
    let dt = time.delta_secs();
    let max = max_hp(skills.level(Skill::Defence));
    if (max - state.max_hp).abs() > f32::EPSILON {
        // A Defence level raises max health and heals the difference.
        state.hp += (max - state.max_hp).max(0.0);
        state.max_hp = max;
    }
    let Ok((guid, mut tf, mut store)) = hero.single_mut() else {
        return;
    };
    if let Some(t) = state.dead_t.as_mut() {
        *t += dt;
        if *t >= DEATH_S {
            state.dead_t = None;
            state.hp = state.max_hp;
            state.calm_t = REGEN_DELAY;
            tf.translation = hero_start(&zone);
            chronicle.say("You rise again at the abbey.", 0xA8C8F0);
            units::signal_revive(link.as_deref(), guid.0, &mut store, state.hp, state.max_hp);
        }
    } else if state.hp <= 0.0 {
        state.hp = 0.0;
        state.dead_t = Some(0.0);
        target.clear();
        order.0 = None;
        chronicle.say("You have been slain.", 0xFF6A5A);
        units::signal_death(link.as_deref(), guid.0, &mut store, state.max_hp);
    } else {
        state.calm_t += dt;
        if state.calm_t >= REGEN_DELAY && state.hp < state.max_hp {
            state.hp = (state.hp + state.max_hp * REGEN_RATE * dt).min(state.max_hp);
        }
        units::set_health(&mut store, state.hp, state.max_hp);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unlocked_ability(cooldown: f32, left: f32) -> Ability {
        Ability {
            skill: Skill::HeroicStrike,
            spell: 78,
            key: KeyCode::Digit1,
            key_label: "1",
            cooldown,
            left,
            pressed: false,
            buffer_t: 0.0,
            unlocked: true,
        }
    }

    #[test]
    fn ready_ability_fires_immediately_on_press() {
        let mut a = unlocked_ability(6.0, 0.0);
        a.press();
        assert_eq!(a.step(0.016, false), (true, true));
        assert!(!a.is_buffered());
    }

    #[test]
    fn buffered_press_within_window_fires_when_cooldown_ends() {
        let mut a = unlocked_ability(6.0, 0.15);
        a.press();
        assert_eq!(a.step(0.05, false), (false, true));
        assert!(a.is_buffered());
        assert_eq!(a.step(0.05, false), (false, false));
        assert!(a.is_buffered());
        assert_eq!(a.step(0.05, false), (true, false));
        assert!(!a.is_buffered());
    }

    #[test]
    fn buffered_press_at_exact_boundary_fires_when_cooldown_ends() {
        let mut a = unlocked_ability(6.0, INPUT_BUFFER_S);
        a.press();
        assert_eq!(a.step(0.05, false), (false, true));
        assert_eq!(a.step(0.05, false), (false, false));
        assert_eq!(a.step(0.05, false), (false, false));
        assert_eq!(a.step(0.05, false), (true, false));
    }

    #[test]
    fn press_before_buffer_window_expires_without_firing() {
        let mut a = unlocked_ability(6.0, 0.25);
        a.press();
        for _ in 0..4 {
            let (fire, _) = a.step(0.05, false);
            assert!(!fire);
        }
        assert!(!a.is_buffered());
        assert_eq!(a.step(0.05, false), (false, false));
    }

    #[test]
    fn hitch_frame_fires_buffered_press_when_crossing_zero() {
        let mut a = unlocked_ability(6.0, 0.18);
        a.press();
        assert_eq!(a.step(0.25, false), (true, true));
    }

    #[test]
    fn unpressed_ability_never_fires_on_its_own() {
        let mut a = unlocked_ability(6.0, 0.1);
        for _ in 0..10 {
            assert_eq!(a.step(0.05, false), (false, false));
        }
    }

    #[test]
    fn locked_or_dead_clears_buffer_without_firing() {
        let mut locked = unlocked_ability(6.0, 0.05);
        locked.unlocked = false;
        locked.press();
        assert_eq!(locked.step(0.05, false), (false, true));
        assert!(!locked.is_buffered());

        let mut dying = unlocked_ability(6.0, 0.1);
        dying.press();
        assert_eq!(dying.step(0.05, true), (false, true));
        assert!(!dying.is_buffered());
        assert_eq!(dying.step(0.05, false), (false, false));
    }

    #[test]
    fn land_swings_routes_numbers_and_flashes_by_victim_and_text_only() {
        use benilla_app::host::{
            CastEvent, CombatTextSpawn, PlaySeq, SpellGoTargets, SwingMessage, TextBody,
        };
        use bevy::ecs::message::{MessageCursor, Messages};

        let mut app = App::new();
        app.init_resource::<Time>()
            .init_resource::<PlaySeq>()
            .add_message::<CastEvent>()
            .add_message::<SpellGoTargets>()
            .add_message::<SwingMessage>()
            .add_message::<CombatTextSpawn>()
            .add_message::<SwingLanded>()
            .add_systems(Update, land_swings);
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(std::time::Duration::from_secs_f32(1.0));

        let hero = app.world_mut().spawn(Hero).id();
        let alive = app
            .world_mut()
            .spawn(Creature::test_dummy(Mode::Chase))
            .id();
        let dead = app.world_mut().spawn(Creature::test_dummy(Mode::Dead)).id();
        let flushed = app
            .world_mut()
            .spawn(Creature::test_dummy(Mode::Chase))
            .id();

        app.world_mut()
            .resource_mut::<Messages<SwingLanded>>()
            .write_batch([
                SwingLanded {
                    attacker: alive,
                    victim: Some(hero),
                    hit_info: 0x2 | units::HITINFO_CRITICAL,
                    damage: 14,
                    text_only: false,
                },
                SwingLanded {
                    attacker: hero,
                    victim: Some(alive),
                    hit_info: 0x2,
                    damage: 9,
                    text_only: false,
                },
                SwingLanded {
                    attacker: hero,
                    victim: Some(dead),
                    hit_info: 0x2,
                    damage: 12,
                    text_only: false,
                },
                SwingLanded {
                    attacker: hero,
                    victim: Some(flushed),
                    hit_info: 0x2,
                    damage: 7,
                    text_only: true,
                },
                SwingLanded {
                    attacker: hero,
                    victim: None,
                    hit_info: 0x2,
                    damage: 5,
                    text_only: false,
                },
            ]);
        app.update();

        let mut cursor = MessageCursor::<CombatTextSpawn>::default();
        let spawned: Vec<_> = cursor
            .read(app.world().resource::<Messages<CombatTextSpawn>>())
            .map(|s| {
                let text = match &s.text {
                    TextBody::Literal(t) => t.clone(),
                    _ => String::new(),
                };
                (s.anchor, text, s.category, s.color)
            })
            .collect();
        assert_eq!(
            spawned,
            vec![
                (hero, "14".into(), 2, Some(units::COLOR_HURT)),
                (alive, "9".into(), 0, Some(0xFFFFFFFF)),
                (flushed, "7".into(), 0, Some(0xFFFFFFFF)),
            ],
            "hero crit, alive creature, and text-only flush spawn numbers; dead and None do not"
        );
        assert_eq!(
            app.world().get::<HitFlash>(hero),
            Some(&HitFlash {
                until: 1.0 + crate::ui::TARGET_FLASH_S
            })
        );
        assert_eq!(
            app.world().get::<HitFlash>(alive),
            Some(&HitFlash {
                until: 1.0 + crate::ui::TARGET_FLASH_S
            })
        );
        assert!(
            app.world().get::<HitFlash>(dead).is_none(),
            "dead creature does not flash"
        );
        assert!(
            app.world().get::<HitFlash>(flushed).is_none(),
            "text-only flush does not flash"
        );
    }
}
