//! The hero: its body, click-to-move over the terrain, and the clicks and keys that pick a fight.

use benilla_world::world_point::WorldPoint;
use bevy::prelude::*;

use super::camera::CursorGround;
use super::combat::{HeroState, Target, MELEE_REACH};
use super::creatures::Creature;
use super::data::Zone;
use super::units::{self, face, flat, wow_to_bevy, UnitSpec, Weapon};
use crate::creature_anim::{move_flags, MovementState};

#[derive(Component)]
pub(super) struct Hero;

/// The guid serial the hero takes; creature serials sit far above it.
const HERO_SERIAL: u64 = 1;

/// The Northshire Guard's look (`CreatureDisplayInfo` 3167) with its longsword and Stormwind
/// shield (`ItemDisplayInfo` 7483 and 2080), weapons drawn.
const HERO_DISPLAY: u32 = 3167;
const HERO_WEAPONS: &[Weapon] = &[(0, 7483, 2, 7, 1, 13, 3), (1, 2080, 4, 6, 1, 14, 4)];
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

pub(super) fn spawn_hero(mut commands: Commands, zone: Res<Zone>, state: Res<HeroState>) {
    let e = units::spawn_unit(
        &mut commands,
        &UnitSpec {
            serial: HERO_SERIAL,
            display: HERO_DISPLAY,
            scale: 1.0,
            level: 1,
            faction: units::FACTION_FRIENDLY,
            bytes0: HERO_BYTES0,
            weapons: HERO_WEAPONS,
            sheath: 1,
            health: state.max_hp as u32,
        },
        hero_start(&zone),
        0.0,
    );
    commands.entity(e).insert(Hero);
}

/// The live creature the cursor is on: the engine's mesh pick when it has one of ours, else the
/// nearest body to the cursor's ground point.
fn creature_under_cursor(
    hovered: Option<&crate::target::Hovered>,
    ground: Option<Vec3>,
    creatures: &Query<(Entity, &Transform, &Creature), Without<Hero>>,
) -> Option<Entity> {
    if let Some(e) = hovered.and_then(|h| h.target) {
        if creatures.get(e).is_ok_and(|(_, _, c)| c.alive()) {
            return Some(e);
        }
    }
    let ground = ground?;
    creatures
        .iter()
        .filter(|(_, _, c)| c.alive())
        .map(|(e, tf, c)| (e, flat(tf.translation - ground).length() - c.radius))
        .filter(|(_, d)| *d < CLICK_SLOP)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(e, _)| e)
}

/// Left click: a creature is a fight, the ground a walk. Right click on a creature fights too.
/// Tab picks the nearest fight, Escape stands down.
pub(super) fn read_input(
    mouse: Res<ButtonInput<MouseButton>>,
    keys: Res<ButtonInput<KeyCode>>,
    over_ui: super::ui::OverUi,
    ground: Res<CursorGround>,
    hovered: Option<Res<crate::target::Hovered>>,
    state: Res<HeroState>,
    hero: Query<&Transform, With<Hero>>,
    creatures: Query<(Entity, &Transform, &Creature), Without<Hero>>,
    mut target: ResMut<Target>,
    mut order: ResMut<MoveOrder>,
) {
    if state.dead() {
        return;
    }
    let clicked_left = mouse.just_pressed(MouseButton::Left);
    let clicked_right = mouse.just_pressed(MouseButton::Right);
    if (clicked_left || clicked_right) && !over_ui.any() {
        match creature_under_cursor(hovered.as_deref(), ground.0, &creatures) {
            Some(e) => {
                target.engage(e);
                order.0 = None;
            }
            None if clicked_left => {
                if let Some(p) = ground.0 {
                    order.0 = Some(p);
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
            }
        }
    }
    if keys.just_pressed(KeyCode::Escape) {
        target.clear();
        order.0 = None;
    }
}

/// Runs the hero toward the click or into reach of the fight, over the terrain, and keeps the
/// world streaming around it.
pub(super) fn drive_hero(
    time: Res<Time>,
    zone: Res<Zone>,
    world: WorldPoint,
    state: Res<HeroState>,
    target: Res<Target>,
    mut order: ResMut<MoveOrder>,
    mut player: ResMut<crate::player::Player>,
    mut hero: Query<(&mut Transform, &mut MovementState), With<Hero>>,
    creatures: Query<(&Transform, &Creature), Without<Hero>>,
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
            // A fight in reach holds the hero still; out of reach it closes in.
            let dest = if state.dead() {
                None
            } else if let Some((at, radius)) = fight {
                let gap = flat(at - pos).length() - radius;
                (gap > MELEE_REACH).then_some(at)
            } else {
                order.0
            };
            let mut moving = false;
            if let Some(dest) = dest {
                let to = flat(dest - pos);
                let dist = to.length();
                let stop_at = if fight.is_some() {
                    MELEE_REACH * 0.8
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
