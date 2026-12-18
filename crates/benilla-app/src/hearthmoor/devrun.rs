//! Switches for a run nobody plays, to check the game from its log and a picture:
//!
//! - `HEARTHMOOR_AUTOFIGHT=1` presses Tab whenever the hero stands idle, so the run fights.
//! - `HEARTHMOOR_SHOT=<png>` writes one frame at `HEARTHMOOR_SHOT_AT` seconds (default 30) and
//!   exits two seconds later.

use bevy::prelude::*;

use super::combat::{HeroState, Target};
use super::creatures::Creature;
use super::hero::{Hero, MoveOrder};
use super::units::flat;

pub(super) fn plugin(app: &mut App) {
    if std::env::var("HEARTHMOOR_AUTOFIGHT").as_deref() == Ok("1") {
        app.add_systems(
            Update,
            autofight.after(benilla_world::schedule::WorldStage::Input),
        );
    }
    if std::env::var("HEARTHMOOR_SHOT").is_ok() {
        app.add_systems(Update, shoot_and_exit);
    }
}

/// With no fight and nowhere to go, engage the nearest live creature.
fn autofight(
    state: Res<HeroState>,
    order: Res<MoveOrder>,
    mut target: ResMut<Target>,
    hero: Query<&Transform, With<Hero>>,
    creatures: Query<(Entity, &Transform, &Creature), Without<Hero>>,
) {
    if state.dead() || target.attacking || order.0.is_some() {
        return;
    }
    let Ok(me) = hero.single() else { return };
    let nearest = creatures
        .iter()
        .filter(|(_, _, c)| c.alive())
        .map(|(e, tf, _)| (e, flat(tf.translation - me.translation).length()))
        .filter(|(_, d)| *d < 60.0)
        .min_by(|a, b| a.1.total_cmp(&b.1));
    if let Some((e, _)) = nearest {
        target.engage(e);
    }
}

fn shoot_and_exit(
    time: Res<Time<Real>>,
    mut commands: Commands,
    mut fired_at: Local<Option<f32>>,
    mut exit: MessageWriter<AppExit>,
) {
    let at = std::env::var("HEARTHMOOR_SHOT_AT")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(30.0);
    match *fired_at {
        None if time.elapsed_secs() >= at => {
            let path = std::env::var("HEARTHMOOR_SHOT").unwrap_or_default();
            info!("hearthmoor: writing {path}");
            commands
                .spawn(bevy::render::view::screenshot::Screenshot::primary_window())
                .observe(bevy::render::view::screenshot::save_to_disk(path));
            *fired_at = Some(time.elapsed_secs());
        }
        Some(t) if time.elapsed_secs() >= t + 2.0 => {
            exit.write(AppExit::Success);
        }
        _ => {}
    }
}
