//! The hero: its body, click-to-move over the terrain, and the clicks and keys that pick a fight.

use super::loot::{Loot, Looting};
use benilla_world::world_point::WorldPoint;
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;

use super::camera::CursorGround;
use super::combat::{HeroState, Target, MELEE_REACH};
use super::creatures::Creature;
use super::data::Zone;
use super::gather::{CraftingStation, GatherNode, Gathering};
use super::npcs::{Npc, TalkOrder, TALK_RANGE};
use super::units::{self, face, flat, wow_to_bevy};
use benilla_app::host::{move_flags, MovementState};

#[derive(Component)]
pub(super) struct Hero;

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

/// Makes the realm's player the hero: [super::realm] creates it as our own player, and the
/// client gives it its body and dresses it from what it wears.
pub(super) fn adopt(
    mut commands: Commands,
    zone: Res<Zone>,
    player: Query<Entity, (With<benilla_app::host::SelfPlayer>, Without<Hero>)>,
    hero: Query<(), With<Hero>>,
) {
    if !hero.is_empty() {
        return;
    }
    let Ok(e) = player.single() else {
        return;
    };
    commands.entity(e).insert((
        Hero,
        units::HmEntity,
        MovementState::default(),
        Transform::from_translation(hero_start(&zone)),
    ));
}
/// What a click landed on.
enum Pick {
    Creature(Entity),
    Npc(Entity),
    /// A corpse with loot on it.
    Corpse(Entity),
    /// A gathering node (e.g. Copper Vein).
    Node(Entity),
    /// A crafting station (e.g. Forge, Anvil).
    Station(Entity),
}

/// The world entities a click can target, grouped so [`read_input`] stays within Bevy's 16-param
/// system parameter limit.
#[derive(SystemParam)]
#[allow(clippy::type_complexity)]
pub(super) struct Pickables<'w, 's> {
    creatures: Query<'w, 's, (Entity, &'static Transform, &'static Creature), Without<Hero>>,
    npcs: Query<'w, 's, (Entity, &'static Transform), (With<Npc>, Without<Hero>)>,
    corpses: Query<'w, 's, (Entity, &'static Transform), (With<Loot>, Without<Hero>)>,
    nodes: Query<'w, 's, (Entity, &'static Transform), (With<GatherNode>, Without<Hero>)>,
    stations: Query<'w, 's, (Entity, &'static Transform), (With<CraftingStation>, Without<Hero>)>,
}

/// The live creature, person, node or station the cursor is on: the engine's mesh pick when it
/// has one of ours, else the nearest body to the cursor's ground point.
fn under_cursor(
    hovered: Option<&benilla_app::host::Hovered>,
    ground: Option<Vec3>,
    pickables: &Pickables,
) -> Option<Pick> {
    if let Some(e) = hovered.and_then(|h| h.target) {
        if pickables.creatures.get(e).is_ok_and(|(_, _, c)| c.alive()) {
            return Some(Pick::Creature(e));
        }
        if pickables.corpses.contains(e) {
            return Some(Pick::Corpse(e));
        }
        if pickables.npcs.contains(e) {
            return Some(Pick::Npc(e));
        }
    }
    let ground = ground?;
    let foe = pickables
        .creatures
        .iter()
        .filter(|(_, _, c)| c.alive())
        .map(|(e, tf, c)| {
            (
                Pick::Creature(e),
                flat(tf.translation - ground).length() - c.radius,
            )
        })
        .filter(|(_, d)| *d < CLICK_SLOP)
        .min_by(|a, b| a.1.total_cmp(&b.1));
    let person = pickables
        .npcs
        .iter()
        .map(|(e, tf)| {
            (
                Pick::Npc(e),
                flat(tf.translation - ground).length() - NPC_RADIUS,
            )
        })
        .filter(|(_, d)| *d < CLICK_SLOP)
        .min_by(|a, b| a.1.total_cmp(&b.1));
    let node = pickables
        .nodes
        .iter()
        .map(|(e, tf)| {
            (
                Pick::Node(e),
                flat(tf.translation - ground).length() - GO_RADIUS,
            )
        })
        .filter(|(_, d)| *d < CLICK_SLOP)
        .min_by(|a, b| a.1.total_cmp(&b.1));
    let station = pickables
        .stations
        .iter()
        .map(|(e, tf)| {
            (
                Pick::Station(e),
                flat(tf.translation - ground).length() - GO_RADIUS,
            )
        })
        .filter(|(_, d)| *d < CLICK_SLOP)
        .min_by(|a, b| a.1.total_cmp(&b.1));
    if let Some((pick, _)) = [foe, person, node, station]
        .into_iter()
        .flatten()
        .min_by(|a, b| a.1.total_cmp(&b.1))
    {
        return Some(pick);
    }
    pickables
        .corpses
        .iter()
        .map(|(e, tf)| (e, flat(tf.translation - ground).length()))
        .filter(|(_, d)| *d < CLICK_SLOP)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(e, _)| Pick::Corpse(e))
}

/// A person's body radius for clicks, yards.
const NPC_RADIUS: f32 = 0.6;
/// A gathering node or crafting station's footprint radius for clicks, yards.
const GO_RADIUS: f32 = 0.9;

/// Left click: a creature is a fight, a person a talk, a sparkling corpse a loot (Shift: take it
/// all), the ground a walk. Right click on a creature fights too. Tab picks the nearest fight,
/// Escape stands down.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(super) fn read_input(
    mouse: Res<ButtonInput<MouseButton>>,
    keys: Res<ButtonInput<KeyCode>>,
    over_ui: super::ui::OverUi,
    ground: Res<CursorGround>,
    hovered: Option<Res<benilla_app::host::Hovered>>,
    state: Res<HeroState>,
    hero: Query<&Transform, With<Hero>>,
    pickables: Pickables,
    mut target: ResMut<Target>,
    mut order: ResMut<MoveOrder>,
    mut talk: ResMut<TalkOrder>,
    mut looting: ResMut<Looting>,
    mut gather: ResMut<Gathering>,
    mut chronicle: ResMut<super::ui::Chronicle>,
) {
    if state.dead() {
        return;
    }
    let before = target.entity;
    let clicked_left = mouse.just_pressed(MouseButton::Left);
    let clicked_right = mouse.just_pressed(MouseButton::Right);
    if (clicked_left || clicked_right) && !over_ui.any() {
        let pick = under_cursor(hovered.as_deref(), ground.0, &pickables);
        if !matches!(pick, Some(Pick::Corpse(_))) {
            looting.walk_to = None;
        }
        match pick {
            Some(Pick::Creature(e)) => {
                target.engage(e);
                order.0 = None;
                talk.0 = None;
                gather.cancel_intent();
            }
            Some(Pick::Corpse(e)) => {
                let shift = keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]);
                looting.go(e, shift);
                talk.0 = None;
                target.attacking = false;
                gather.cancel_intent();
            }
            Some(Pick::Npc(e)) => {
                talk.0 = Some(e);
                order.0 = None;
                target.attacking = false;
                gather.cancel_intent();
            }
            Some(Pick::Node(e)) => {
                gather.click_node(e);
                order.0 = None;
                talk.0 = None;
                target.attacking = false;
            }
            Some(Pick::Station(e)) => {
                gather.click_station(e);
                order.0 = None;
                talk.0 = None;
                target.attacking = false;
            }
            None if clicked_left => {
                if let Some(p) = ground.0 {
                    order.0 = Some(p);
                    talk.0 = None;
                    gather.cancel_intent();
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
            let next = pickables
                .creatures
                .iter()
                .filter(|(e, _, c)| c.alive() && Some(*e) != current)
                .map(|(e, tf, _)| (e, flat(tf.translation - me.translation).length()))
                .filter(|(_, d)| *d < TAB_RANGE)
                .min_by(|a, b| a.1.total_cmp(&b.1));
            if let Some((e, _)) = next {
                target.engage(e);
                order.0 = None;
                talk.0 = None;
                gather.cancel_intent();
            }
        }
    }
    if keys.just_pressed(KeyCode::Escape) {
        target.clear();
        order.0 = None;
        talk.0 = None;
        gather.cancel_intent();
    }
    if target.entity.is_some() && target.entity != before {
        chronicle.cue(super::sounds::SELECT_FOE);
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
/// Runs the hero toward the click or into reach of the fight, over the terrain, and keeps the
/// world streaming around it.
pub(super) fn drive_hero(
    time: Res<Time>,
    zone: Res<Zone>,
    world: WorldPoint,
    state: Res<HeroState>,
    target: Res<Target>,
    talk: Res<TalkOrder>,
    gather: Res<Gathering>,
    mut order: ResMut<MoveOrder>,
    mut player: ResMut<benilla_app::host::Player>,
    mut hero: Query<(&mut Transform, &mut MovementState), With<Hero>>,
    creatures: Query<(&Transform, &Creature), Without<Hero>>,
    npcs: Query<&Transform, (With<Npc>, Without<Hero>)>,
    nodes: Query<(&Transform, &GatherNode), Without<Hero>>,
    stations: Query<(&Transform, &CraftingStation), Without<Hero>>,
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
            let gather_to = gather.walk_target(&nodes, &stations);
            // A fight in reach holds the hero still; out of reach it closes in. A talk or gather
            // walks up to the target.
            let dest = if state.dead() {
                None
            } else if let Some((at, radius)) = fight {
                let gap = flat(at - pos).length() - radius;
                (gap > MELEE_REACH).then_some(at)
            } else if let Some(at) = talk_to {
                (flat(at - pos).length() > TALK_RANGE * 0.6).then_some(at)
            } else if let Some((at, range)) = gather_to {
                (flat(at - pos).length() > range * 0.6).then_some(at)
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
                } else if let Some((_, range)) = gather_to {
                    range * 0.6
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
                } else if let Some(node_e) = gather.active_swing_node() {
                    if let Ok((ntf, _)) = nodes.get(node_e) {
                        face(&mut tf, ntf.translation - pos, dt);
                    }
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
