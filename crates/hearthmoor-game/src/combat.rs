//! The fight: the hero's auto-attack on its target (the white swings, the only thing that fires on
//! its own), the abilities the player presses, the creatures' swings back, dodges and blocks, the
//! effects that run on, deaths, and the XP every blow trains.

use bevy::prelude::*;

use super::abilities::{self, AbilityDef, Kit};
use super::creatures::{Creature, Mode, Respawns};
use super::data::Zone;
use super::effects::{Afflictions, Effect, Effects};
use super::hero::{hero_start, Hero, MoveOrder};
use super::quests::{AbilityLanded, Killed, Quests};
use super::realm::Belongings;
use super::rng::Rng;
use super::settings::{Settings, SettingsMenu};
use super::skills::{CombatStyle, Skill, Skills};
use super::ui::Chronicle;
use super::units::{self, flat, Fx};
use benilla_app::host::{Guid, HitFlash, ObjectStore, OfflineLink, SwingLanded};
use bevy::ecs::system::SystemParam;

/// Melee reach from the hero's centre to a body's edge, yards.
pub(super) const MELEE_REACH: f32 = 2.6;
/// The hero's swing timer, seconds, and as the character window's attack time.
const HERO_SWING_S: f32 = 2.0;
pub(super) const SWING_MS: u32 = 2000;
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
/// A creature dodges this share of the hero's white swings and abilities.
const DODGE_CHANCE: f32 = 0.05;
/// The hero blocks this share of creature hits while a shield is worn.
const BLOCK_CHANCE: f32 = 0.05;
/// `InventoryType` of a shield.
const INV_SHIELD: u32 = 14;
/// Seconds before a refused press may say so again.
const REFUSAL_QUIET_S: f32 = 1.0;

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

/// One action-bar slot: an ability's data and its timers.
pub(super) struct Ability {
    pub(super) def: &'static AbilityDef,
    pub(super) key: KeyCode,
    /// Seconds until it is ready.
    pub(super) left: f32,
    /// Pressed this frame, waiting for [`cast_abilities`].
    pub(super) pressed: bool,
    /// Seconds left on a buffered press (up to [`INPUT_BUFFER_S`]).
    buffer_t: f32,
    /// Seconds before a refusal may be told again.
    quiet_t: f32,
    /// The skill level and the quest that teaches it are both there ([`sync_unlocks`]).
    pub(super) unlocked: bool,
}

impl Ability {
    pub(super) fn new(def: &'static AbilityDef) -> Self {
        Self {
            def,
            key: slot_key(def.slot),
            left: 0.0,
            pressed: false,
            buffer_t: 0.0,
            quiet_t: 0.0,
            unlocked: false,
        }
    }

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
        self.quiet_t = (self.quiet_t - dt).max(0.0);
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

    /// Tells the chronicle why a press did nothing, once a second at most.
    fn refuse(&mut self, chronicle: &mut Chronicle, why: String) {
        if self.quiet_t <= 0.0 {
            self.quiet_t = REFUSAL_QUIET_S;
            chronicle.say(why, 0x9A8F80);
        }
    }
}

/// Slots 1 to 4 are the number keys.
fn slot_key(slot: u8) -> KeyCode {
    match slot {
        2 => KeyCode::Digit2,
        3 => KeyCode::Digit3,
        4 => KeyCode::Digit4,
        _ => KeyCode::Digit1,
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
    /// What the hero's class spends, and how much it has: rage for a warrior.
    pub(super) kit: &'static Kit,
    pub(super) resource: f32,
    /// What is on the hero: the Opening a dodge or a block makes.
    pub(super) effects: Effects,
    /// The action bar, in slot order.
    pub(super) abilities: Vec<Ability>,
    /// The item set bonuses on for this kit with what is worn ([`super::sets::sync_bonuses`]).
    pub(super) set_bonus: super::sets::Active<'static>,
    /// Every point of damage the hero has dealt (swings, abilities and its bleeds, capped at the
    /// foe's health left), for the balance probe's damage per minute.
    pub(super) damage_done: f64,
}

impl Default for HeroState {
    fn default() -> Self {
        Self {
            hp: max_hp(1),
            max_hp: max_hp(1),
            swing_t: 0.0,
            calm_t: REGEN_DELAY,
            dead_t: None,
            kit: abilities::hero_kit(),
            resource: 0.0,
            effects: Effects::default(),
            abilities: abilities::book()
                .abilities_of(abilities::HERO_KIT)
                .into_iter()
                .map(Ability::new)
                .collect(),
            set_bonus: super::sets::Active::default(),
            damage_done: 0.0,
        }
    }
}

impl HeroState {
    pub(super) fn dead(&self) -> bool {
        self.dead_t.is_some()
    }

    /// True while the hero has recently dealt or taken damage.
    pub(super) fn in_combat(&self) -> bool {
        self.calm_t < REGEN_DELAY
    }

    /// Switches to `kit`, resetting resource to its resting level, clearing hero effects, and
    /// rebuilding the action bar with current unlocks applied.
    pub(super) fn switch_kit(&mut self, kit: &'static Kit, skills: &Skills, quests: &Quests) {
        self.kit = kit;
        self.resource = kit.resting_resource();
        self.effects.clear();
        self.abilities = abilities::book()
            .abilities_of(&kit.id)
            .into_iter()
            .map(|def| {
                let mut a = Ability::new(def);
                a.unlocked =
                    def.unlocked_at(skills.level(def.unlock.skill)) && quests.unlocked(&def.key);
                a
            })
            .collect();
    }

    /// The hero's blow landed `damage`: counted toward DPM, and the kit's resource builds when
    /// `builds_resource` is true (white swings, bleeds and zero-cost abilities; spenders do not
    /// refund their own resource).
    fn dealt(&mut self, damage: f32, builds_resource: bool) {
        self.damage_done += f64::from(damage);
        if builds_resource {
            self.resource = self.kit.after_dealt(self.resource, damage);
        }
    }

    /// Damage the hero's effects dealt (a bleed): combat, so health stays put and rage holds; a
    /// dead hero gains nothing from a wound still running on a foe.
    fn bled(&mut self, damage: f32) {
        if self.dead() {
            return;
        }
        self.calm_t = 0.0;
        self.dealt(damage, true);
    }

    /// What `def` costs the hero now: its own cost, less what a worn set takes off.
    pub(super) fn cost_of(&self, def: &AbilityDef) -> f32 {
        self.set_bonus.cost(def)
    }

    /// Whether slot `i`'s button glows: it is ready, affordable, and what it pays off is there.
    pub(super) fn glows(&self, i: usize, target: Option<&Effects>) -> bool {
        self.abilities.get(i).is_some_and(|a| {
            a.unlocked
                && a.left == 0.0
                && self.resource >= self.cost_of(a.def)
                && a.def.payoff(&self.effects, target)
        })
    }

    /// The hero took `damage`.
    fn took(&mut self, damage: f32) {
        self.resource = self.kit.after_taken(self.resource, damage);
    }
}

/// Health grows with Defence. Enough at the start to take on two or three of Northshire's
/// kobolds at once, as their crowded fields ask.
fn max_hp(defence: u32) -> f32 {
    100.0 + 14.0 * defence as f32
}

/// The weapon damage the base swing already counts: the Worn Shortsword's average, so the
/// starting blade adds nothing and a better one adds its difference.
const BASE_WEAPON: f32 = 2.0;

/// An auto-attack swing grows with Strength, the max hit, and the main-hand weapon's average
/// damage.
fn swing_damage(strength: u32, weapon: f32) -> f32 {
    (6.0 + 2.2 * strength as f32 + weapon - BASE_WEAPON).max(1.0)
}

/// A swing's spread around its middle, for the character window's damage line.
pub(super) fn swing_range(skills: &Skills, weapon: f32) -> (f32, f32) {
    let mid = swing_damage(skills.level(Skill::Strength), weapon);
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

    /// Whether a shield is worn and whole.
    fn shield(&self) -> bool {
        self.belongings.inv.equipped().any(|(_, s)| {
            self.zone
                .item(s.entry)
                .is_some_and(|d| d.inventory_type == INV_SHIELD && !super::inventory::broken(&s, d))
        })
    }
}

/// Announces a level a skill reached.
fn announce_level(
    reached: Option<(Skill, u32)>,
    fx: &mut Fx,
    chronicle: &mut Chronicle,
    hero: Entity,
) {
    if let Some((skill, level)) = reached {
        fx.word(
            hero,
            format!("{} {level}!", skill.name()),
            units::COLOR_LEVEL,
        );
        chronicle.say(format!("{} reached level {level}!", skill.name()), 0xF2CF6B);
        chronicle.cue(super::sounds::LEVEL_UP);
    }
}

/// Rolls a creature's dodge against a blow of the hero's; a dodge opens the hero's window to answer.
fn creature_dodges(roll: f32, hero: &mut Effects) -> bool {
    let dodged = roll < DODGE_CHANCE;
    if dodged {
        hero.apply(Effect::Opening, 0.0);
    }
    dodged
}

/// Rolls the hero's block of a creature's hit, with a shield worn; a block opens the window too.
fn hero_blocks(roll: f32, shield: bool, hero: &mut Effects) -> bool {
    let blocked = shield && roll < BLOCK_CHANCE;
    if blocked {
        hero.apply(Effect::Opening, 0.0);
    }
    blocked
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

/// Configured ability keys (default 1 to 4) press the abilities. Nothing but the white swing
/// fires on its own, and ability keys pause while a keybind is being captured.
pub(super) fn ability_keys(
    keys: Res<ButtonInput<KeyCode>>,
    settings: Res<Settings>,
    menu: Res<SettingsMenu>,
    mut state: ResMut<HeroState>,
) {
    if menu.blocks_abilities() {
        return;
    }
    for (i, a) in state.abilities.iter_mut().enumerate() {
        let key = settings.ability_key(i).unwrap_or(a.key);
        if a.key != key {
            a.key = key;
        }
        if keys.just_pressed(key) {
            a.press();
        }
    }
}

/// An ability is usable once its skill has the level and any quest that teaches it is done.
pub(super) fn sync_unlocks(
    quests: Res<Quests>,
    skills: Res<Skills>,
    settings: Option<Res<Settings>>,
    mut state: ResMut<HeroState>,
    mut chronicle: ResMut<Chronicle>,
    mut synced: Local<bool>,
) {
    if !quests.is_changed() && !skills.is_changed() && !state.is_added() {
        return;
    }
    // What the save already held is not news; every ability unlocked after that is told once.
    let tell = *synced;
    for (i, a) in state.abilities.iter_mut().enumerate() {
        let def = a.def;
        let now = def.unlocked_at(skills.level(def.unlock.skill)) && quests.unlocked(&def.key);
        if now && !a.unlocked && tell {
            let bind = settings
                .as_deref()
                .and_then(|s| s.ability_label(i))
                .map_or_else(|| def.slot.to_string(), str::to_string);
            chronicle.say(
                format!("You can now use {} (press {})!", def.name, bind),
                0xA8C8F0,
            );
            chronicle.cue(super::sounds::LEVEL_UP);
        }
        if a.unlocked != now {
            a.unlocked = now;
        }
    }
    *synced = true;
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
    style: Res<CombatStyle>,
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
    state.swing_t = HERO_SWING_S;
    state.calm_t = 0.0;
    benilla_app::host::index_local(&mut commands, c_guid.0, e);
    if creature_dodges(rng.unit(), &mut state.effects) {
        fx.avoid(e, "Dodge");
        c.provoke();
        return;
    }
    let (dmg, crit) = roll(
        &mut rng,
        swing_damage(skills.level(Skill::Strength), worn.weapon())
            * state.effects.damage_dealt_mult(),
    );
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
    state.dealt(landed, true);
    let reached = skills.train_dealt(*style, landed);
    announce_level(reached, &mut fx, &mut chronicle, hero_e);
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
    style: Res<CombatStyle>,
    mut afflictions: ResMut<Afflictions>,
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
        let def = state.abilities[i].def;
        if !state.abilities[i].unlocked {
            if was_pressed {
                let why = if def.unlocked_at(skills.level(def.unlock.skill)) {
                    format!("You haven't learned {} yet.", def.name)
                } else {
                    format!("{} needs {}.", def.name, def.needs())
                };
                state.abilities[i].refuse(&mut chronicle, why);
            }
            continue;
        }
        if !should_fire {
            continue;
        }
        let Some((hero_e, me_pos)) = hero_info else {
            continue;
        };
        if let Some(need) = def.missing(&state.effects) {
            let why = format!("{}: needs {}.", def.name, need.name());
            state.abilities[i].refuse(&mut chronicle, why);
            continue;
        }
        let cost = state.cost_of(def);
        if state.resource < cost {
            let why = format!("{}: not enough {}.", def.name, state.kit.resource.name());
            state.abilities[i].refuse(&mut chronicle, why);
            continue;
        }
        // Who it lands on.
        let area;
        let one;
        let hits: &[Entity] = if def.radius.is_some() {
            let foes: Vec<(Entity, f32)> = creatures
                .iter()
                .filter(|(_, _, _, c, _)| c.alive())
                .map(|(e, _, tf, c, _)| (e, flat(tf.translation - me_pos).length() - c.radius))
                .collect();
            area = def.pick(&foes, target.entity, MELEE_REACH);
            &area
        } else if let Some((e, ..)) =
            target
                .entity
                .and_then(|e| creatures.get(e).ok())
                .filter(|(_, _, tf, c, _)| {
                    c.alive() && flat(tf.translation - me_pos).length() - c.radius <= MELEE_REACH
                })
        {
            one = [e];
            &one
        } else {
            &[]
        };
        if hits.is_empty() {
            let why = format!("{}: nothing in reach.", def.name);
            state.abilities[i].refuse(&mut chronicle, why);
            continue;
        }
        state.abilities[i].left = def.cooldown;
        state.resource = (state.resource - cost).max(0.0);
        state.calm_t = 0.0;
        if cost != def.cost {
            info!(
                "hearthmoor: set bonus: {} costs {} {} (base {})",
                def.name,
                cost,
                state.kit.resource.name(),
                def.cost
            );
        }
        fx.cast(hero_e, def.spell, hits);
        let swing = swing_damage(skills.level(Skill::Strength), weapon);
        let level = skills.levels();
        let mut dealt = 0.0;
        let mut connected = 0;
        let mut bonus = false;
        for &e in hits {
            let Ok((_, c_guid, _, mut c, mut store)) = creatures.get_mut(e) else {
                continue;
            };
            benilla_app::host::index_local(&mut commands, c_guid.0, e);
            if creature_dodges(rng.unit(), &mut state.effects) {
                fx.avoid(e, "Dodge");
                c.provoke();
                continue;
            }
            connected += 1;
            // The bonus reads the target as it stands, before this ability sets anything on it.
            let base_mult = def.damage_mult(afflictions.on(e));
            if base_mult > 1.0 {
                bonus = true;
            }
            // A worn set may make it hit harder still.
            let set_mult = state.set_bonus.damage_mult(def, afflictions.on(e));
            let mult = base_mult * set_mult;
            let result = def.land(afflictions.on(e), swing, level);
            for effect in &result.applied {
                fx.word(e, effect.name().to_string(), units::COLOR_EFFECT);
            }
            match def.hit_damage(swing, level) {
                Some(base) => {
                    let (dmg, crit) =
                        roll(&mut rng, base * mult * state.effects.damage_dealt_mult());
                    if set_mult != 1.0 {
                        info!(
                            "hearthmoor: set bonus: {} hit x{set_mult:.2} harder, {dmg:.0} damage (x{mult:.2} in all)",
                            def.name
                        );
                    }
                    fx.damage(e, dmg, crit);
                    flash(&mut commands, e, time.elapsed_secs());
                    dealt += dmg.min(c.hp);
                    if strike(&mut c, c_guid.0, &mut store, fx.link(), dmg) {
                        defeated(&c, &mut chronicle, &mut kills);
                        if target.entity == Some(e) {
                            target.attacking = false;
                        }
                    }
                }
                None => c.provoke(),
            }
        }
        if connected > 0 {
            landed.write(AbilityLanded {
                ability: def.key.clone(),
                targets: connected,
                bonus,
            });
        }
        // An ability with nothing selected picks a fight with what it hit.
        if target.entity.is_none() {
            if let Some((e, ..)) = creatures
                .iter()
                .find(|(_, _, _, c, _)| c.alive() && c.mode == Mode::Chase)
            {
                target.engage(e);
            }
        }
        state.dealt(dealt, def.cost == 0.0);
        let reached = skills.train_dealt(*style, dealt);
        announce_level(reached, &mut fx, &mut chronicle, hero_e);
    }
}

/// Runs the effects on: the hero's, and the creatures' bleeds, whose damage is the hero's.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(super) fn tick_effects(
    time: Res<Time>,
    mut state: ResMut<HeroState>,
    mut target: ResMut<Target>,
    mut skills: ResMut<Skills>,
    style: Res<CombatStyle>,
    mut afflictions: ResMut<Afflictions>,
    mut fx: Fx,
    mut chronicle: ResMut<Chronicle>,
    mut kills: MessageWriter<Killed>,
    hero: Query<Entity, With<Hero>>,
    mut creatures: Query<(&Guid, &mut Creature, &mut ObjectStore), Without<Hero>>,
) {
    let dt = time.delta_secs();
    state.effects.tick(dt);
    afflictions.retain(|e| creatures.get(e).is_ok_and(|(_, c, _)| c.alive()));
    let Ok(hero_e) = hero.single() else { return };
    for (e, dmg) in afflictions.tick(dt) {
        let Ok((c_guid, mut c, mut store)) = creatures.get_mut(e) else {
            continue;
        };
        let landed = dmg.min(c.hp);
        fx.number(e, dmg, false, units::COLOR_BLEED);
        if strike(&mut c, c_guid.0, &mut store, fx.link(), dmg) {
            defeated(&c, &mut chronicle, &mut kills);
            if target.entity == Some(e) {
                target.attacking = false;
            }
        }
        state.bled(landed);
        let reached = skills.train_dealt(*style, landed);
        announce_level(reached, &mut fx, &mut chronicle, hero_e);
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
    let (defence, armor, shield) = (skills.level(Skill::Defence), worn.armor(), worn.shield());
    for (e, c_guid, tf, mut c) in &mut creatures {
        if c.mode != Mode::Chase {
            continue;
        }
        c.swing_t = (c.swing_t - dt).max(0.0);
        // Winding up a heavy blow or binding a wound, it swings no ordinary blows.
        if c.busy() {
            continue;
        }
        let gap = flat(tf.translation - me.translation).length() - c.radius;
        // A heavy blow that has wound up lands the moment it is in reach, ahead of the swing timer.
        if gap > MELEE_REACH || (c.swing_t > 0.0 && !c.strike_waits()) {
            continue;
        }
        let heavy = c.take_strike();
        c.swing_t = c.attack_s;
        state.calm_t = 0.0;
        benilla_app::host::index_local(&mut commands, c_guid.0, e);
        let blocked = hero_blocks(rng.unit(), shield, &mut state.effects);
        if blocked {
            fx.avoid(hero_e, "Block");
        } else {
            let (raw, crit) = roll(&mut rng, c.damage * heavy.unwrap_or(1.0));
            let dmg = (raw
                * (1.0 - mitigation(defence, armor, c.level))
                * state.effects.damage_taken_mult())
            .max(1.0);
            if let Some(mult) = heavy {
                info!(
                    "hearthmoor: {} heavy strike (x{mult:.2} a swing) hits for {dmg:.0}",
                    c.name
                );
            }
            state.hp -= dmg;
            fx.melee_swing(e, c_guid.0, hero_e, hero_guid.0, dmg, crit);
            // Over the link the number waits for the impact ([`land_swings`]).
            if fx.link().is_none() {
                fx.number(hero_e, dmg, crit, units::COLOR_HURT);
                flash(&mut commands, hero_e, time.elapsed_secs());
            }
            state.took(dmg);
            let reached = skills.train_taken(dmg);
            announce_level(reached, &mut fx, &mut chronicle, hero_e);
        }
        // Auto-retaliate: with nothing to fight and nowhere to go, fight back.
        if target.entity.is_none() || (!target.attacking && order.0.is_none()) {
            target.engage(e);
            order.0 = None;
        }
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
            // The respawn counts from when an unlooted corpse would have gone; a foe called to a
            // fight has no spawn row and does not come back.
            if !c.add {
                let waited = c.dead_t - CORPSE_S;
                respawns
                    .pending
                    .push((c.spawn, (c.respawn_s - waited).max(1.0)));
            }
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
            state.resource = state.kit.resting_resource();
            state.calm_t = REGEN_DELAY;
            tf.translation = hero_start(&zone);
            chronicle.say("You rise again at the abbey.", 0xA8C8F0);
            units::signal_revive(link.as_deref(), guid.0, &mut store, state.hp, state.max_hp);
        }
    } else if state.hp <= 0.0 {
        state.hp = 0.0;
        state.dead_t = Some(0.0);
        state.resource = 0.0;
        state.effects.clear();
        target.clear();
        order.0 = None;
        chronicle.say("You have been slain.", 0xFF6A5A);
        units::signal_death(link.as_deref(), guid.0, &mut store, state.max_hp);
    } else {
        state.calm_t += dt;
        let (kit, calm) = (state.kit, state.calm_t >= REGEN_DELAY);
        state.resource = kit.after_time(state.resource, dt, calm);
        if state.calm_t >= REGEN_DELAY && state.hp < state.max_hp {
            state.hp = (state.hp + state.max_hp * REGEN_RATE * dt).min(state.max_hp);
        }
        units::set_health(&mut store, state.hp, state.max_hp);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unlocked_ability(left: f32) -> Ability {
        let mut a = Ability::new(abilities::book().ability("heroic_strike").unwrap());
        a.left = left;
        a.unlocked = true;
        a
    }

    #[test]
    fn the_bar_holds_four_abilities_on_keys_one_to_four() {
        let state = HeroState::default();
        let keys: Vec<_> = state.abilities.iter().map(|a| a.key).collect();
        assert_eq!(
            keys,
            [
                KeyCode::Digit1,
                KeyCode::Digit2,
                KeyCode::Digit3,
                KeyCode::Digit4
            ]
        );
        assert!(state.abilities.iter().all(|a| !a.unlocked && a.left == 0.0));
    }

    #[test]
    fn switch_kit_rebuilds_bar_and_resets_resource_to_resting() {
        let mut state = HeroState::default();
        let skills = Skills::from_save(&super::super::save::SaveFile::default());
        let quests = Quests::new(
            super::super::quests::Book::northshire(),
            &super::super::save::SaveFile::default(),
        );
        state.effects.apply(Effect::Opening, 0.0);
        let rogue = abilities::book().next_kit(&state.kit.id).unwrap();
        assert_eq!(rogue.id, "rogue");
        state.switch_kit(rogue, &skills, &quests);
        assert_eq!(state.kit.id, "rogue");
        assert_eq!(state.resource, 100.0);
        assert!(!state.effects.has(Effect::Opening));
        assert_eq!(state.abilities.len(), 4);
        assert_eq!(state.abilities[0].def.key, "sinister_strike");
        assert!(!state.abilities[0].unlocked, "gated behind trainer quest");
        assert!(!state.abilities[1].unlocked);

        // Switching back to warrior resets resource to 0 rage.
        let warrior = abilities::book().next_kit(&state.kit.id).unwrap();
        state.switch_kit(warrior, &skills, &quests);
        assert_eq!(state.kit.id, "warrior");
        assert_eq!(state.resource, 0.0);
        assert_eq!(state.abilities[0].def.key, "heroic_strike");
    }

    #[test]
    fn ready_ability_fires_immediately_on_press() {
        let mut a = unlocked_ability(0.0);
        a.press();
        assert_eq!(a.step(0.016, false), (true, true));
        assert!(!a.is_buffered());
    }

    #[test]
    fn buffered_press_within_window_fires_when_cooldown_ends() {
        let mut a = unlocked_ability(0.15);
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
        let mut a = unlocked_ability(INPUT_BUFFER_S);
        a.press();
        assert_eq!(a.step(0.05, false), (false, true));
        assert_eq!(a.step(0.05, false), (false, false));
        assert_eq!(a.step(0.05, false), (false, false));
        assert_eq!(a.step(0.05, false), (true, false));
    }

    #[test]
    fn press_before_buffer_window_expires_without_firing() {
        let mut a = unlocked_ability(0.25);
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
        let mut a = unlocked_ability(0.18);
        a.press();
        assert_eq!(a.step(0.25, false), (true, true));
    }

    #[test]
    fn unpressed_ability_never_fires_on_its_own() {
        let mut a = unlocked_ability(0.1);
        for _ in 0..10 {
            assert_eq!(a.step(0.05, false), (false, false));
        }
        // Not even a ready one: only a press fires an ability.
        for _ in 0..10 {
            assert_eq!(a.step(0.05, false), (false, false));
        }
    }

    #[test]
    fn locked_or_dead_clears_buffer_without_firing() {
        let mut locked = unlocked_ability(0.05);
        locked.unlocked = false;
        locked.press();
        assert_eq!(locked.step(0.05, false), (false, true));
        assert!(!locked.is_buffered());

        let mut dying = unlocked_ability(0.1);
        dying.press();
        assert_eq!(dying.step(0.05, true), (false, true));
        assert!(!dying.is_buffered());
        assert_eq!(dying.step(0.05, false), (false, false));
    }

    #[test]
    fn a_refusal_is_told_once_a_second() {
        let mut a = unlocked_ability(0.0);
        let mut chronicle = Chronicle::default();
        a.refuse(&mut chronicle, "once".into());
        a.refuse(&mut chronicle, "twice".into());
        assert_eq!(a.quiet_t, REFUSAL_QUIET_S);
        a.step(REFUSAL_QUIET_S + 0.1, false);
        assert_eq!(a.quiet_t, 0.0);
    }

    /// A dodge by the creature and a block by the hero each open the window Revenge needs.
    #[test]
    fn a_dodge_or_a_block_opens_the_window() {
        let revenge = abilities::book().ability("revenge").unwrap();

        let mut hero = Effects::default();
        assert!(!creature_dodges(0.5, &mut hero), "a hit does not");
        assert_eq!(revenge.missing(&hero), Some(Effect::Opening));
        assert!(creature_dodges(0.0, &mut hero));
        assert_eq!(revenge.missing(&hero), None, "the dodge opened it");
        hero.tick(crate::effects::OPENING_S + 0.1);
        assert_eq!(
            revenge.missing(&hero),
            Some(Effect::Opening),
            "and it closed"
        );

        assert!(!hero_blocks(0.0, false, &mut hero), "no shield, no block");
        assert_eq!(revenge.missing(&hero), Some(Effect::Opening));
        assert!(!hero_blocks(0.9, true, &mut hero), "a hit gets through");
        assert!(hero_blocks(0.0, true, &mut hero));
        assert_eq!(revenge.missing(&hero), None, "the block opened it");
    }

    #[test]
    fn dodge_and_block_are_five_percent() {
        assert_eq!(DODGE_CHANCE, 0.05);
        assert_eq!(BLOCK_CHANCE, 0.05);
        let mut rng = Rng::seeded(7);
        let mut hero = Effects::default();
        let n = 20_000;
        let dodges = (0..n)
            .filter(|_| creature_dodges(rng.unit(), &mut hero))
            .count();
        assert!((dodges as f32 / n as f32 - 0.05).abs() < 0.01, "{dodges}");
    }

    /// A bleed the hero set is the hero's combat: it holds off regeneration, and it feeds the
    /// kit's resource, but never while the hero lies dead.
    #[test]
    fn a_bleed_tick_is_combat_and_grants_nothing_to_the_dead() {
        let mut hero = HeroState {
            calm_t: REGEN_DELAY,
            ..Default::default()
        };
        hero.bled(10.0);
        assert_eq!(hero.calm_t, 0.0, "a foe bleeding is a fight");
        assert_eq!(hero.resource, hero.kit.after_dealt(0.0, 10.0));
        assert!(hero.resource > 0.0);

        let mut dead = HeroState {
            dead_t: Some(1.0),
            calm_t: 3.0,
            ..Default::default()
        };
        dead.bled(10.0);
        assert_eq!(dead.resource, 0.0, "nothing is granted to the dead");
        assert_eq!(dead.calm_t, 3.0);
    }

    fn leaked_ability(cost: f32) -> &'static AbilityDef {
        let def: AbilityDef = toml::from_str(&format!(
            r#"
            key = "probe"
            name = "Probe"
            kit = "{}"
            spell = 1
            slot = 1
            unlock = {{ skill = "attack", level = 1 }}
            cooldown = 1.0
            cost = {cost}
            hit = {{ flat = 1.0, level_skill = "attack" }}
            bonus_vs = [{{ effect = "dazed", mult = 1.5 }}]
            "#,
            abilities::HERO_KIT
        ))
        .expect("a probe ability parses");
        Box::leak(Box::new(def))
    }

    /// A button glows only for an ability that is ready, paid for, and has its payoff up.
    #[test]
    fn a_button_glows_only_while_it_can_be_afforded() {
        let mut dazed = Effects::default();
        dazed.apply(Effect::Dazed, 0.0);
        let mut hero = HeroState::default();
        hero.abilities[0] = Ability::new(leaked_ability(30.0));
        hero.abilities[0].unlocked = true;

        hero.resource = 10.0;
        assert!(
            !hero.glows(0, Some(&dazed)),
            "the payoff is there but it costs 30"
        );
        hero.resource = 30.0;
        assert!(hero.glows(0, Some(&dazed)), "paid for");
        assert!(!hero.glows(0, Some(&Effects::default())), "no payoff");
        assert!(!hero.glows(0, None), "no target");
        hero.abilities[0].left = 1.0;
        assert!(!hero.glows(0, Some(&dazed)), "cooling down");
        hero.abilities[0].left = 0.0;
        hero.abilities[0].unlocked = false;
        assert!(!hero.glows(0, Some(&dazed)), "locked");
        assert!(!hero.glows(9, Some(&dazed)), "no such slot");
    }

    /// An ability that unlocks by skill level alone is told when it does, even on the frame a quest
    /// moves too, and each only once.
    #[test]
    fn a_level_unlock_is_told_once_whatever_else_changed() {
        use crate::save::SaveFile;
        let save = SaveFile::default();
        let mut app = App::new();
        app.insert_resource(Quests::new(crate::quests::Book::northshire(), &save))
            .insert_resource(Skills::from_save(&save))
            .init_resource::<HeroState>()
            .init_resource::<Chronicle>()
            .add_systems(Update, sync_unlocks);
        let told = |app: &App| {
            app.world()
                .resource::<Chronicle>()
                .said()
                .iter()
                .filter(|l| l.contains("You can now use Rend"))
                .count()
        };
        app.update();
        assert_eq!(told(&app), 0, "what the save held is not news");
        let rend = |app: &App| app.world().resource::<HeroState>().abilities[2].unlocked;
        assert!(!rend(&app));

        // Attack reaches 10 on the very frame a quest changes.
        let xp = crate::skills::xp_for_level(10) as f32;
        app.world_mut()
            .resource_mut::<Skills>()
            .add(Skill::Attack, xp);
        app.world_mut().resource_mut::<Quests>().set_changed();
        app.update();
        assert!(rend(&app));
        assert_eq!(told(&app), 1);

        app.world_mut().resource_mut::<Quests>().set_changed();
        app.update();
        app.update();
        assert_eq!(told(&app), 1, "once");
    }

    #[test]
    fn strength_sets_the_swing() {
        let (low, high) = (swing_damage(1, BASE_WEAPON), swing_damage(10, BASE_WEAPON));
        assert!(
            (low - 8.2).abs() < 1e-4,
            "today's first swing is kept: {low}"
        );
        assert!(high > low);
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

    #[test]
    fn ability_keys_follow_live_settings_and_pause_while_rebinding() {
        let mut app = App::new();
        let mut settings = Settings::default();
        assert!(settings.rebind(0, KeyCode::KeyQ));
        app.init_resource::<ButtonInput<KeyCode>>()
            .insert_resource(settings)
            .init_resource::<SettingsMenu>()
            .init_resource::<HeroState>()
            .add_systems(Update, ability_keys);

        // Old key (1) no longer triggers slot 0.
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::Digit1);
        app.update();
        assert!(!app.world().resource::<HeroState>().abilities[0].pressed);
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .reset_all();

        // While capturing a keybind, pressing the bound key (Q) does not fire.
        app.world_mut().resource_mut::<SettingsMenu>().capturing = Some(1);
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::KeyQ);
        app.update();
        assert!(!app.world().resource::<HeroState>().abilities[0].pressed);
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .reset_all();

        // Once capture ends, pressing Q fires slot 0.
        app.world_mut().resource_mut::<SettingsMenu>().capturing = None;
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::KeyQ);
        app.update();
        assert!(app.world().resource::<HeroState>().abilities[0].pressed);
        assert_eq!(
            app.world().resource::<HeroState>().abilities[0].key,
            KeyCode::KeyQ
        );
    }
}
