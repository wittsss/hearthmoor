//! The hero: its body, click-to-move over the terrain, and the clicks and keys that pick a fight.

use benilla_world::world_point::WorldPoint;
use bevy::prelude::*;

use super::camera::CursorGround;
use super::combat::{HeroState, Target, MELEE_REACH};
use super::creatures::Creature;
use super::data::Zone;
use super::gear;
use super::npcs::{Npc, TalkOrder, TALK_RANGE};
use super::quests::Quests;
use super::units::{self, face, flat, wow_to_bevy, UnitSpec};
use crate::creature_anim::{move_flags, MovementState};

#[derive(Component)]
pub(super) struct Hero;

/// The guid serial the hero's first body takes; people and creature serials sit far above it.
const HERO_SERIAL: u64 = 1;

/// The Northshire Guard's look (`CreatureDisplayInfo` 3167); what it holds is its gear tier
/// ([`gear`]), weapons drawn.
const HERO_DISPLAY: u32 = 3167;
/// Human (1), Warrior (1), male (0), rage (1).
const HERO_BYTES0: u32 = 1 | 1 << 8 | 1 << 24;

/// Run speed in yards per second, the reference's 7.0.
pub(super) const RUN_SPEED: f32 = 7.0;
/// How close to a clicked point counts as arrived.
const ARRIVE: f32 = 0.4;
/// How far from the cursor's ground point a creature still counts as clicked, yards.
const CLICK_SLOP: f32 = 2.2;
/// How far Tab looks for a fight.
const TAB_RANGE: f32 = 40.0;

/// Where a ground click sent the hero.
#[derive(Resource, Default)]
pub(super) struct MoveOrder(pub(super) Option<Vec3>);

pub(super) fn hero_start(zone: &Zone) -> Vec3 {
    wow_to_bevy(zone.0.start)
}

fn spawn_body(commands: &mut Commands, tier: u8, hp: f32, pos: Vec3, rotation: Quat) {
    let e = units::spawn_unit(
        commands,
        &UnitSpec {
            // A fresh guid per body, so the old one's teardown never touches the new.
            serial: HERO_SERIAL + u64::from(tier),
            display: HERO_DISPLAY,
            scale: 1.0,
            level: 1,
            faction: units::FACTION_FRIENDLY,
            bytes0: HERO_BYTES0,
            weapons: gear::worn(tier).items,
            sheath: 1,
            health: hp.max(1.0) as u32,
        },
        pos,
        0.0,
    );
    commands
        .entity(e)
        .insert((Hero, Worn(tier)))
        .insert(Transform::from_translation(pos).with_rotation(rotation));
}

/// The gear tier the hero's body was built with.
#[derive(Component)]
pub(super) struct Worn(u8);

pub(super) fn spawn_hero(
    mut commands: Commands,
    zone: Res<Zone>,
    state: Res<HeroState>,
    quests: Res<Quests>,
) {
    spawn_body(
        &mut commands,
        quests.gear_tier(),
        state.max_hp,
        hero_start(&zone),
        Quat::IDENTITY,
    );
}

/// New gear means a new body: the hero is rebuilt where it stands, holding what it earned.
pub(super) fn dress(
    mut commands: Commands,
    quests: Res<Quests>,
    state: Res<HeroState>,
    hero: Query<(Entity, &Transform, &Worn), With<Hero>>,
) {
    let tier = quests.gear_tier();
    let Ok((e, tf, worn)) = hero.single() else {
        return;
    };
    if worn.0 == tier {
        return;
    }
    commands.entity(e).despawn();
    spawn_body(&mut commands, tier, state.hp, tf.translation, tf.rotation);
}

/// What a click landed on.
enum Pick {
    Creature(Entity),
    Npc(Entity),
}

#[allow(clippy::type_complexity)] // two disjoint Bevy queries
/// The live creature or person the cursor is on: the engine's mesh pick when it has one of ours,
/// else the nearest body to the cursor's ground point.
fn under_cursor(
    hovered: Option<&crate::target::Hovered>,
    ground: Option<Vec3>,
    creatures: &Query<(Entity, &Transform, &Creature), Without<Hero>>,
    npcs: &Query<(Entity, &Transform), (With<Npc>, Without<Hero>)>,
) -> Option<Pick> {
    if let Some(e) = hovered.and_then(|h| h.target) {
        if creatures.get(e).is_ok_and(|(_, _, c)| c.alive()) {
            return Some(Pick::Creature(e));
        }
        if npcs.contains(e) {
            return Some(Pick::Npc(e));
        }
    }
    let ground = ground?;
    let foe = creatures
        .iter()
        .filter(|(_, _, c)| c.alive())
        .map(|(e, tf, c)| (e, flat(tf.translation - ground).length() - c.radius))
        .filter(|(_, d)| *d < CLICK_SLOP)
        .min_by(|a, b| a.1.total_cmp(&b.1));
    let person = npcs
        .iter()
        .map(|(e, tf)| (e, flat(tf.translation - ground).length() - NPC_RADIUS))
        .filter(|(_, d)| *d < CLICK_SLOP)
        .min_by(|a, b| a.1.total_cmp(&b.1));
    match (foe, person) {
        (Some(f), Some(p)) if p.1 < f.1 => Some(Pick::Npc(p.0)),
        (Some(f), _) => Some(Pick::Creature(f.0)),
        (None, Some(p)) => Some(Pick::Npc(p.0)),
        (None, None) => None,
    }
}

/// A person's body radius for clicks, yards.
const NPC_RADIUS: f32 = 0.6;

/// Left click: a creature is a fight, a person a talk, the ground a walk. Right click on a
/// creature fights too. Tab picks the nearest fight, Escape stands down.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(super) fn read_input(
    mouse: Res<ButtonInput<MouseButton>>,
    keys: Res<ButtonInput<KeyCode>>,
    over_ui: super::ui::OverUi,
    ground: Res<CursorGround>,
    hovered: Option<Res<crate::target::Hovered>>,
    state: Res<HeroState>,
    hero: Query<&Transform, With<Hero>>,
    creatures: Query<(Entity, &Transform, &Creature), Without<Hero>>,
    npcs: Query<(Entity, &Transform), (With<Npc>, Without<Hero>)>,
    mut target: ResMut<Target>,
    mut order: ResMut<MoveOrder>,
    mut talk: ResMut<TalkOrder>,
    mut chronicle: ResMut<super::ui::Chronicle>,
) {
    if state.dead() {
        return;
    }
    let before = target.entity;
    let clicked_left = mouse.just_pressed(MouseButton::Left);
    let clicked_right = mouse.just_pressed(MouseButton::Right);
    if (clicked_left || clicked_right) && !over_ui.any() {
        match under_cursor(hovered.as_deref(), ground.0, &creatures, &npcs) {
            Some(Pick::Creature(e)) => {
                target.engage(e);
                order.0 = None;
                talk.0 = None;
            }
            Some(Pick::Npc(e)) => {
                talk.0 = Some(e);
                order.0 = None;
                target.attacking = false;
            }
            None if clicked_left => {
                if let Some(p) = ground.0 {
                    order.0 = Some(p);
                    talk.0 = None;
                    // Walking away breaks off the swing but keeps the selection.
                    target.attacking = false;
                }
            }
            None => {}
        }
    }

    if keys.just_pressed(KeyCode::Tab) {
        if let Ok(me) = hero.single() {
            let current = target.entity;
            let next = creatures
                .iter()
                .filter(|(e, _, c)| c.alive() && Some(*e) != current)
                .map(|(e, tf, _)| (e, flat(tf.translation - me.translation).length()))
                .filter(|(_, d)| *d < TAB_RANGE)
                .min_by(|a, b| a.1.total_cmp(&b.1));
            if let Some((e, _)) = next {
                target.engage(e);
                order.0 = None;
                talk.0 = None;
            }
        }
    }
    if keys.just_pressed(KeyCode::Escape) {
        target.clear();
        order.0 = None;
        talk.0 = None;
    }
    if target.entity.is_some() && target.entity != before {
        chronicle.cue(super::sounds::SELECT_FOE);
    }
}

#[allow(clippy::too_many_arguments)]
/// Runs the hero toward the click or into reach of the fight, over the terrain, and keeps the
/// world streaming around it.
pub(super) fn drive_hero(
    time: Res<Time>,
    zone: Res<Zone>,
    world: WorldPoint,
    state: Res<HeroState>,
    target: Res<Target>,
    talk: Res<TalkOrder>,
    mut order: ResMut<MoveOrder>,
    mut player: ResMut<crate::player::Player>,
    mut hero: Query<(&mut Transform, &mut MovementState), With<Hero>>,
    creatures: Query<(&Transform, &Creature), Without<Hero>>,
    npcs: Query<&Transform, (With<Npc>, Without<Hero>)>,
) {
    let dt = time.delta_secs();
    let focus = match hero.single_mut() {
        Ok((mut tf, mut mv)) => {
            let mut pos = tf.translation;
            let fight = target
                .entity
                .filter(|_| target.attacking)
                .and_then(|e| creatures.get(e).ok())
                .filter(|(_, c)| c.alive())
                .map(|(t, c)| (t.translation, c.radius));
            let talk_to = talk.0.and_then(|e| npcs.get(e).ok()).map(|t| t.translation);
            // A fight in reach holds the hero still; out of reach it closes in. A talk walks
            // up to the person.
            let dest = if state.dead() {
                None
            } else if let Some((at, radius)) = fight {
                let gap = flat(at - pos).length() - radius;
                (gap > MELEE_REACH).then_some(at)
            } else if let Some(at) = talk_to {
                (flat(at - pos).length() > TALK_RANGE * 0.6).then_some(at)
            } else {
                order.0
            };
            let mut moving = false;
            if let Some(dest) = dest {
                let to = flat(dest - pos);
                let dist = to.length();
                let stop_at = if fight.is_some() {
                    MELEE_REACH * 0.8
                } else if talk_to.is_some() {
                    TALK_RANGE * 0.6
                } else {
                    ARRIVE
                };
                if dist > stop_at {
                    let step = (RUN_SPEED * dt).min(dist - stop_at * 0.5);
                    pos += to / dist * step;
                    face(&mut tf, to, dt);
                    moving = true;
                } else if fight.is_none() {
                    order.0 = None;
                }
            }
            if !moving {
                if let Some((at, _)) = fight {
                    face(&mut tf, at - pos, dt);
                }
            }
            if moving {
                mv.speed = RUN_SPEED;
                mv.flags = move_flags::FORWARD;
            } else if mv.speed != 0.0 || mv.flags != 0 {
                mv.speed = 0.0;
                mv.flags = 0;
            }
            if let Some(h) = world.terrain_height_under(pos) {
                pos.y = h;
            }
            if tf.translation != pos {
                tf.translation = pos;
            }
            pos
        }
        Err(_) => {
            let mut p = hero_start(&zone);
            if let Some(h) = world.terrain_height_under(p) {
                p.y = h;
            }
            p
        }
    };
    // The terrain streams, and the loading screen waits, on the ground under this.
    player.active = true;
    player.detached = false;
    player.settling = false;
    player.world_stale = false;
    player.pos = focus;
}
