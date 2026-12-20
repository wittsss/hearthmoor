//! Hearthmoor: a top-down RPG on the benilla world, started by [`run`]. There is no server: the
//! hero and the zone's creatures are local units dressed by the same attach, animation and
//! spell-visual systems a streamed unit gets, with the player controller and FrameXML off
//! ([`benilla_app::host::CaptureMode`]). It reaches into the client only through
//! [`benilla_app::host`], so a change here rebuilds this crate alone.
//!
//! Click the ground to walk, click a creature (or Tab) to fight it until it falls, click a person
//! to talk, 1 to 4 for the abilities once their skills reach the level ([`abilities`]). Attack,
//! Strength and Defence level 1–99 by use, RuneScape-style ([`skills`]); Northshire's quests
//! ([`quests`]) are the tutorial.

mod abilities;
mod bugreport;
mod camera;
mod combat;
mod consume;
mod craft;
mod creatures;
mod data;
#[cfg(feature = "dev")]
mod devchat;
mod devrun;
mod dialog;
mod durability;
mod effects;
mod gather;
mod guide;
mod hero;
mod inventory;
mod loot;
mod npcs;
mod quests;
mod realm;
mod rng;
mod save;
mod sets;
mod settings;
mod skills;
mod sounds;
mod stockui;
mod ui;
mod units;
mod vendor;

use benilla_world::schedule::WorldStage;
use bevy::prelude::*;

/// Boots the client with no server straight into Hearthmoor's zone, called by the `hearthmoor`
/// launcher with its build stamp.
pub fn run(build: benilla_app::BuildId) -> benilla_app::AppExit {
    benilla_app::run_offline(
        build,
        benilla_app::Offline {
            title: "Hearthmoor",
            map: start_map(),
        },
        |app| {
            app.add_plugins(HearthmoorPlugin);
        },
    )
}

/// The `Map.dbc` id the zone file names, read before the app builds; Azeroth when it is missing.
fn start_map() -> u32 {
    data::ZoneFile::load().map_or(0, |z| z.map)
}

/// Midday, whatever the clock says.
const MINUTE_OF_DAY: u32 = 780;

struct HearthmoorPlugin;

impl Plugin for HearthmoorPlugin {
    fn build(&self, app: &mut App) {
        let zone = data::Zone::load_or_empty();
        let (save, save_lock) = save::read();
        let settings = settings::Settings::load();
        let book = quests::Book::northshire();
        for missing in zone.unknown_references(&book) {
            warn!("hearthmoor: quest content: {missing}");
        }
        for problem in creatures::problems(&zone, &book) {
            warn!("hearthmoor: creature tuning: {problem}");
        }
        for problem in sets::problems(&zone) {
            warn!("hearthmoor: item sets: {problem}");
        }
        let zone_items = data::Zone(zone.0.clone());
        let name = save.name.clone().unwrap_or_else(|| "Recruit".into());
        let belongings = save::belongings(&save, &book, &zone_items);
        let quests = quests::Quests::new(book, &save);
        let mut known_recipes = craft::KnownRecipes::from_saved(&save.recipes);
        known_recipes.sync_from_quests(&quests);
        // Present before `OnEnter(InWorld)`, where the UI lifecycle decides not to load FrameXML.
        app.insert_resource(benilla_app::host::CaptureMode)
            .insert_resource(zone)
            .init_resource::<rng::Rng>()
            .init_resource::<camera::CamRig>()
            .init_resource::<camera::CursorGround>()
            .init_resource::<hero::MoveOrder>()
            .init_resource::<npcs::TalkOrder>()
            .init_resource::<gather::Gathering>()
            .init_resource::<dialog::Dialog>()
            .init_resource::<combat::Target>()
            .init_resource::<loot::LootRequests>()
            .init_resource::<loot::Looting>()
            .init_resource::<vendor::VendorRequests>()
            .init_resource::<vendor::Shop>()
            .init_resource::<consume::ConsumeRequests>()
            .init_resource::<consume::ConsumeCooldowns>()
            .init_resource::<combat::HeroState>()
            .insert_resource(save.style())
            .init_resource::<effects::Afflictions>()
            .init_resource::<creatures::Respawns>()
            .init_resource::<ui::Chronicle>()
            .insert_resource(save_lock)
            .insert_resource(settings)
            .init_resource::<settings::SettingsMenu>()
            .insert_resource(skills::Skills::from_save(&save))
            .insert_resource(belongings)
            .insert_resource(realm::roster(&name))
            .init_resource::<stockui::StockCalls>()
            .init_resource::<craft::CraftPanel>()
            .insert_resource(known_recipes)
            .insert_resource(quests)
            .add_message::<quests::Killed>()
            .add_message::<quests::AbilityLanded>()
            .add_message::<gather::GatherEvent>()
            .add_message::<gather::StationClicked>()
            .add_message::<craft::CraftEvent>()
            .add_message::<craft::OpenCraftPanel>()
            .add_plugins(devrun::plugin)
            .add_plugins(bugreport::plugin);
        #[cfg(feature = "dev")]
        app.add_plugins(devchat::plugin);
        app.add_systems(
            Startup,
            (
                ui::setup,
                consume::setup_hud,
                dialog::setup,
                craft::setup,
                guide::setup,
            )
                .chain(),
        )
        .add_systems(Update, daylight)
        .add_systems(
            Update,
            stockui::trim.run_if(benilla_app::host::ingame_ui_up),
        )
        // Last, so it sees an exit asked for anywhere in the frame and applies settings after
        // engine CVar startup sync.
        .add_systems(Last, (save::autosave, settings::apply_live, ui::play_cues))
        .add_systems(
            Update,
            (
                camera::cursor_ground,
                npcs::label_clicks,
                settings::handle_input,
                hero::read_input,
                combat::ability_keys,
                // Here, the frame after a swing's impact key, so its number, both flashes and
                // the client's flinch (armed by its animation driver after this stage) land on
                // one frame.
                combat::land_swings,
                hero::drive_hero,
                camera::place_camera,
            )
                .chain()
                .in_set(WorldStage::Input),
        )
        .add_systems(
            Update,
            (
                realm::serve,
                hero::adopt,
                (
                    creatures::spawn_zone,
                    npcs::spawn_npcs,
                    gather::spawn_world_objects,
                )
                    .chain(),
                (creatures::respawn, gather::respawn_nodes).chain(),
                (
                    creatures::think,
                    creatures::elite_sync,
                    creatures::tidy_adds,
                )
                    .chain(),
                (npcs::settle, gather::settle_objects).chain(),
                npcs::reach_talk,
                combat::sync_unlocks,
                combat::hero_attacks,
                (
                    sets::sync_bonuses,
                    combat::cast_abilities,
                    combat::tick_effects,
                    creatures::phases,
                )
                    .chain(),
                combat::creature_attacks,
                loot::roll_deaths,
                loot::serve_loot,
                (vendor::serve_shop, consume::serve_consumables).chain(),
                combat::reap,
                combat::hero_vitals,
                durability::wear_on_death,
                gather::tick_gathering,
                dialog::track,
                realm::sync_stats,
            )
                .chain()
                .after(WorldStage::Input)
                .run_if(|l: Res<benilla_app::host::LoadingScreen>| !l.covering()),
        )
        .add_systems(
            Update,
            (
                ui::action_clicks,
                ui::style_clicks,
                ui::kit_clicks,
                ui::settings_clicks,
                ui::refresh_style,
                ui::refresh_kit,
                ui::refresh_settings,
                dialog::dialog_actions,
                ui::refresh_skills,
                ui::refresh_bar,
                consume::refresh_hud,
                ui::refresh_target,
                ui::refresh_cast,
                ui::refresh_chronicle,
                dialog::draw_dialog,
                dialog::draw_tracker,
                (
                    craft::sync_quest_recipes,
                    craft::panel_input,
                    craft::panel_actions,
                    craft::apply_profession_xp,
                    craft::draw_panel,
                )
                    .chain(),
                npcs::place_labels,
                guide::point_the_way,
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
