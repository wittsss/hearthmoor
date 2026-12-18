//! Hearthmoor: a top-down RPG on the benilla world, started by [`crate::run_hearthmoor`]. There is
//! no server: the hero and the zone's creatures are local units dressed by the same attach,
//! animation and spell-visual systems a streamed unit gets, with the player controller and FrameXML
//! off ([`crate::run_mode::CaptureMode`]).
//!
//! Click the ground to walk, click a creature (or Tab) to fight it until it falls, 1 and 2 for the
//! abilities. Every skill levels 1–99 by use, RuneScape-style ([`skills`]).

mod camera;
mod combat;
mod creatures;
mod data;
mod devrun;
mod hero;
mod rng;
mod skills;
mod ui;
mod units;

use benilla_world::schedule::WorldStage;
use bevy::prelude::*;

/// Set by [`crate::run_hearthmoor`] before the app builds; `HEARTHMOOR=1` also turns it on.
pub(crate) static ACTIVE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub(crate) fn active() -> bool {
    ACTIVE.load(std::sync::atomic::Ordering::Relaxed)
        || std::env::var_os("HEARTHMOOR").is_some_and(|v| v == "1")
}

/// The `Map.dbc` id the zone file names, read before the app builds; Azeroth when it is missing.
pub(crate) fn start_map() -> u32 {
    data::ZoneFile::load().map_or(0, |z| z.map)
}

/// Midday, whatever the clock says.
const MINUTE_OF_DAY: u32 = 780;

pub(crate) struct HearthmoorPlugin;

impl Plugin for HearthmoorPlugin {
    fn build(&self, app: &mut App) {
        let zone = data::Zone::load_or_empty();
        // Present before `OnEnter(InWorld)`, where the UI lifecycle decides not to load FrameXML.
        app.insert_resource(crate::run_mode::CaptureMode)
            .insert_resource(zone)
            .init_resource::<rng::Rng>()
            .init_resource::<camera::CamRig>()
            .init_resource::<camera::CursorGround>()
            .init_resource::<hero::MoveOrder>()
            .init_resource::<combat::Target>()
            .init_resource::<combat::HeroState>()
            .init_resource::<creatures::Respawns>()
            .init_resource::<ui::Chronicle>()
            .insert_resource(skills::Skills::load())
            .add_plugins(devrun::plugin)
            .add_systems(Startup, (ui::setup, hero::spawn_hero))
            .add_systems(Update, daylight)
            .add_systems(
                Update,
                (
                    camera::cursor_ground,
                    hero::read_input,
                    combat::ability_keys,
                    hero::drive_hero,
                    camera::place_camera,
                )
                    .chain()
                    .in_set(WorldStage::Input),
            )
            .add_systems(
                Update,
                (
                    creatures::spawn_zone,
                    creatures::respawn,
                    creatures::think,
                    combat::hero_attacks,
                    combat::cast_abilities,
                    combat::creature_attacks,
                    combat::reap,
                    combat::hero_vitals,
                )
                    .chain()
                    .after(WorldStage::Input)
                    .run_if(|l: Res<crate::loading_screen::LoadingScreen>| !l.covering()),
            )
            .add_systems(
                Update,
                (
                    skills::autosave,
                    ui::action_clicks,
                    ui::refresh_skills,
                    ui::refresh_bar,
                    ui::refresh_target,
                    ui::refresh_chronicle,
                )
                    .after(WorldStage::Input),
            );
    }
}

/// Pins the sky to midday, as the server clock would otherwise drive it.
fn daylight(debug: Option<ResMut<benilla_world::dev_state::DebugState>>) {
    let Some(mut debug) = debug else { return };
    if debug.lighting.follow_server_time || debug.lighting.manual_minute != MINUTE_OF_DAY {
        debug.lighting.follow_server_time = false;
        debug.lighting.manual_minute = MINUTE_OF_DAY;
    }
}
