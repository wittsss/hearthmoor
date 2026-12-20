//! Switches for a run nobody plays, to check the game from its log and its pictures:
//!
//! - `HEARTHMOOR_AUTOFIGHT=1` engages the nearest creature whenever the hero stands idle, and
//!   drinks a carried healing potion below 40% health.
//! - `HEARTHMOOR_AUTOQUEST=1` plays the quests: talks, accepts, fights what each objective asks,
//!   rests when hurt, hands in. `HEARTHMOOR_EXIT_WHEN_DONE=1` quits once every quest is done.
//!   Without `HEARTHMOOR_AUTOCRAFT` it leaves the trades line (`trade_quests`) untaken and counts
//!   the chain done without it.
//!   It pulls one foe at a time: it weighs every idle foe's aggro reach (and stroll), starts a pull
//!   from the side of the target away from the rest, walks round their reach, waits a few seconds
//!   for a stroller to clear a pull, tops up health before a pull (more before a named foe or a
//!   crowd), never lets an area blow wake a foe that is not on the hero (outside the crowd quest)
//!   and rests only where no idle foe's reach lies, moving off first. Log lines: `bot: pulls ...`.
//! - `HEARTHMOOR_AUTOCRAFT=1` plays the trades, alone or with `HEARTHMOOR_AUTOQUEST=1`: buys a Mining
//!   Pick from a vendor once the purse allows (alone, it first fights and loots for the copper),
//!   mines the veins and gathers the herbs it passes through the real gathering cast, smelts the
//!   ore at the Forge and smiths the best recipe it knows at the Anvil (the panel's own
//!   `craft::craft_recipe`), buys Empty Vials from Brother Danil when it has herbs for a brew,
//!   brews potions and elixirs anywhere (healing potions first, keeping 2 in the pack, then
//!   elixirs), mends worn gear at the Anvil with bars when it has them and the Blacksmithing
//!   level (`craft::repair_at_anvil`; after a death), wears what it may through the stock bag,
//!   and sells the spares. In quest fights it
//!   drinks a healing potion below 40% health and uses an elixir before a named or elite fight.
//!   With the quest bot it takes a detour only in the gaps between the quest bot's own steps.
//!   Milestones (`Mining 5`, `Blacksmithing 10`, `Herbalism 5`, `Alchemy 5`, ...) are logged with
//!   the ore, herbs, bars, pieces and potions so far, and ride the balance CSV (below).
//!   Against an elite foe's mechanics (a heavy blow that winds up, a bandage) it answers them like
//!   a player who watches the bar: it Dazes a wind-up (keeping its Daze and the resource for it as
//!   the next one nears, and not caring whom a Thunder Clap wakes), holds its bleed (off cooldown, its cost
//!   saved) as a bandage nears and spoils the bandage as he binds, and cuts down the fighters the foe calls first.
//!   `HEARTHMOOR_NAIVE=1` is the same bot played without that, for measuring what the mechanics ask:
//!   against such a foe it mashes every ability that is ready and affordable in slot order and
//!   never turns on its called fighters; `HEARTHMOOR_NAIVE=2` mashes but still cuts the called
//!   fighters down first. A picture is taken of the first wind-up and the first bandage when
//!   `HEARTHMOOR_SHOTS` is set (`windup.png`, `bandage.png`).
//! - `HEARTHMOOR_TOUR=1` stands the hero beside each quest person in turn, logs whether they stand
//!   indoors, and takes a picture of each, then quits.
//! - `HEARTHMOOR_SPEED=<x>` runs game time `x` times as fast (0.1 to 16); the virtual clock's
//!   `max_delta` shrinks above 4x (`(1.0 / x).min(0.25)`) because Bevy clamps raw real frame time
//!   *before* multiplying by speed — keeping each hitch frame bounded to 1 game second.
//! - `HEARTHMOOR_SEED=<n>` seeds the game's random rolls (wander points, damage). Frame timing is
//!   still real, so a seeded run is similar to another, not identical.
//! - `HEARTHMOOR_SHOTS=<dir>` writes pictures there: the first offer, the first hand-in, every
//!   `HEARTHMOOR_SHOT_EVERY` seconds (default 90) and the end.
//! - `HEARTHMOOR_SHOT=<png>` writes one picture at `HEARTHMOOR_SHOT_AT` seconds (default 30) and
//!   quits two seconds later.
//! - `HEARTHMOOR_MAX_S=<s>` quits after that many real seconds.
//! - `HEARTHMOOR_DIE_AT=<s>[,<s>...]` drops the hero's health to nothing once at each of those
//!   real seconds in (`40,70,100` kills three times; a single number kills once).
//! - `HEARTHMOOR_OPEN=1` opens the stock bags and character window ten seconds in.
//! - `HEARTHMOOR_GIVE=<key>:<count>[,...]` adds items to the hero's backpack once the world is up
//!   (for example `minor_healing_potion:2,elixir_of_lions_strength:1`).
//! - `HEARTHMOOR_TIP=1` pictures the stock tooltips of the worn chest and legs (`tip_chest`,
//!   `tip_legs`, in `HEARTHMOOR_SHOTS`) a few seconds after an item set bonus comes on.
//! - `HEARTHMOOR_KIT=warrior|rogue` (default `warrior`) sets the hero's kit once the world is up,
//!   through the Skills panel's own swap (`HeroState::switch_kit`). The quest bot plays the kit's
//!   abilities from their data and swaps out of combat to another kit only while an open `use`
//!   objective names that kit's ability (the chain's Heroic Strike and Thunder Clap quests), then
//!   back. The balance CSVs gain the kit, damage and ability-use columns.
//! - `HEARTHMOOR_BALANCE=<dir>` (with `HEARTHMOOR_AUTOQUEST=1`) makes the run a balance probe: it
//!   writes `<dir>/<timestamp>-quests.csv`, one row per quest handed in (game and real seconds from
//!   accept to hand-in, deaths, kills, XP per skill, copper gained and spent in that span), and
//!   `<dir>/<timestamp>-run.csv`, one row for the run (totals, XP and deaths per game hour, final
//!   skill levels, the purse, copper spent on repairs). `1` means `target/balance/`; a relative
//!   `<dir>` is relative to the working directory; the timestamp is UTC, `YYYYMMDD-HHMMSS`, of
//!   the run clock's start. The run clock starts when the loading screen is down and the hero
//!   stands in the world, and stops when every quest is done (`completed` 1) or the run is cut off
//!   (`HEARTHMOOR_MAX_S`, a closed window: `completed` 0). A quest's span overlaps another's when
//!   both are taken at once; its columns count everything that happened inside it.
//!   `scripts/balance-run.ps1` plays several runs and `scripts/balance-report.py` reads them.
//!   With `HEARTHMOOR_AUTOCRAFT` the run file gains columns after `repair_copper`: `ore_mined`,
//!   `veins_mined`, `bars_smelted`, `items_crafted`, `items_equipped` (kinds of crafted piece
//!   worn), `pick_bought_s`, the game seconds from the run clock's start to `mining_5_s`,
//!   `mining_10_s`, `blacksmithing_5_s` and `blacksmithing_10_s`, then `herbs_gathered`,
//!   `herbalism_5_s`, `herbalism_10_s`, `potions_brewed`, `potions_drunk`, `alchemy_5_s` and
//!   `alchemy_10_s` (empty when not reached or off).

use super::abilities::{self, AbilityDef};
use super::craft::{self, CraftEvent, CraftPanel, KnownRecipes, RecipeBook, RecipeDef};
use super::gather::{self, CraftingStation, GatherEvent, GatherNode, Gathering};
use super::inventory::{Inventory, PACK_FIRST, SLOTS};
use super::loot::{Loot, LootRequests, Looting};
use super::realm::Belongings;
use super::vendor::{Shop, VendorRequests};
use benilla_app::host::{ClientCommand, OfflineLink, RepairTables};
use benilla_world::world_point::WorldPoint;
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use bevy::render::view::screenshot::{save_to_disk, Screenshot};

use super::combat::{self, HeroState, Target};
use super::creatures::{Creature, Mode};
use super::data::Zone;
use super::dialog::{self, Action, Dialog, Page};
use super::effects::{Afflictions, Effects};
use super::hero::{Hero, MoveOrder};
use super::npcs::{Npc, TalkOrder};
use super::quests::{AbilityLanded, Book, Killed, Objective, Quests};
use super::skills::{CombatStyle, Skill, Skills};
use super::ui::Chronicle;
use super::units::{flat, Fx};

fn env_on(key: &str) -> bool {
    std::env::var(key).as_deref() == Ok("1")
}

fn env_f32(key: &str) -> Option<f32> {
    std::env::var(key).ok().and_then(|v| v.parse().ok())
}

fn env_u64(key: &str) -> Option<u64> {
    std::env::var(key).ok().and_then(|v| v.trim().parse().ok())
}

/// Fastest `HEARTHMOOR_SPEED`.
const MAX_SPEED: f32 = 16.0;

/// `HEARTHMOOR_SPEED` clamped to `0.1..=MAX_SPEED`.
fn game_speed() -> Option<f32> {
    env_f32("HEARTHMOOR_SPEED").map(|s| s.clamp(0.1, MAX_SPEED))
}

/// The longest raw real frame the virtual clock counts before multiplying by `speed`. Bevy's
/// `Time<Virtual>` clamps raw delta first and scales second, so shrinking `max_delta` above 4x
/// keeps a shader-compile or disk hitch bounded to 1.0 game second (matching 4x at Bevy's 0.25 s
/// default) without throttling normal frames (>= `speed` FPS).
fn max_delta(speed: f32) -> std::time::Duration {
    std::time::Duration::from_secs_f32((1.0 / speed.max(0.1)).min(0.25))
}

/// A comma-separated list of seconds in `key` (`"40,70"`); unparsable entries are skipped.
fn env_secs(key: &str) -> Vec<f32> {
    std::env::var(key)
        .map(|v| v.split(',').filter_map(|s| s.trim().parse().ok()).collect())
        .unwrap_or_default()
}

pub(super) fn plugin(app: &mut App) {
    let after_input = benilla_world::schedule::WorldStage::Input;
    if env_on("HEARTHMOOR_AUTOFIGHT") {
        app.add_systems(Update, autofight.after(after_input));
    }
    let quest_bot = env_on("HEARTHMOOR_AUTOQUEST");
    let craft_bot = env_on("HEARTHMOOR_AUTOCRAFT");
    if quest_bot {
        app.init_resource::<Bot>().add_systems(
            Update,
            (autoquest.after(after_input), wear_rewards, log_gear),
        );
    }
    if craft_bot {
        // Before the quest bot, which holds still while a craft errand runs.
        app.init_resource::<Bot>()
            .insert_resource(CraftBot::new(quest_bot))
            .add_systems(Update, autocraft.after(after_input).before(autoquest));
        if !quest_bot {
            app.add_systems(Update, (wear_rewards, log_gear));
        }
    }
    if std::env::var("HEARTHMOOR_KIT").is_ok() {
        if quest_bot {
            app.add_systems(Update, start_kit.before(autoquest));
        } else {
            app.add_systems(Update, start_kit);
        }
    }
    if env_on("HEARTHMOOR_OPEN") {
        app.add_systems(Update, open_windows);
    }
    if env_on("HEARTHMOOR_TIP") {
        app.add_systems(Update, show_set_tip);
    }
    if let Ok(spec) = std::env::var("HEARTHMOOR_GIVE") {
        let items = parse_give(&spec);
        if !items.is_empty() {
            app.add_systems(
                Update,
                move |loading: Res<benilla_app::host::LoadingScreen>,
                      link: Option<Res<OfflineLink>>,
                      zone: Res<Zone>,
                      mut b: ResMut<Belongings>,
                      hero: Query<(), With<Hero>>,
                      mut done: Local<bool>| {
                    give_items(
                        &items,
                        &loading,
                        link.as_deref(),
                        &zone,
                        &mut b,
                        &hero,
                        &mut done,
                    );
                },
            );
        }
    }
    if env_on("HEARTHMOOR_TOUR") {
        app.add_systems(Update, tour.after(after_input));
    }
    let mut die_at = env_secs("HEARTHMOOR_DIE_AT");
    if !die_at.is_empty() {
        die_at.sort_by(f32::total_cmp);
        app.add_systems(
            Update,
            move |time: Res<Time<Real>>,
                  mut state: ResMut<super::combat::HeroState>,
                  mut next: Local<usize>| {
                if let Some(&at) = die_at.get(*next) {
                    if time.elapsed_secs() >= at {
                        *next += 1;
                        info!(
                            "hearthmoor: the hero drops dead (HEARTHMOOR_DIE_AT {}/{})",
                            *next,
                            die_at.len()
                        );
                        state.hp = 0.0;
                    }
                }
            },
        );
    }
    if let Some(speed) = game_speed() {
        app.add_systems(Startup, move |mut t: ResMut<Time<Virtual>>| {
            t.set_relative_speed(speed);
            t.set_max_delta(max_delta(speed));
        });
    }
    if let Some(seed) = env_u64("HEARTHMOOR_SEED") {
        // After the game's own `init_resource`, so this one wins.
        app.insert_resource(super::rng::Rng::seeded(seed));
    }
    app.init_resource::<Shots>()
        .add_systems(PostUpdate, (take_shots, deadline));
    if let Some(dir) = balance_dir() {
        if !quest_bot {
            warn!("balance: HEARTHMOOR_BALANCE without HEARTHMOOR_AUTOQUEST: nothing plays the quests");
        }
        app.insert_resource(Balance::new(dir)).add_systems(
            PostUpdate,
            // After the exits, so it sees a time limit asked for in the same frame.
            record_balance.after(take_shots).after(deadline),
        );
    }
    if std::env::var("HEARTHMOOR_SHOT").is_ok() {
        app.add_systems(Update, shoot_and_exit);
    }
}

/// Corpses with loot on them.
type Corpses<'w, 's> = Query<'w, 's, (Entity, &'static Transform), (With<Loot>, Without<Hero>)>;

/// Free pack slots at or under which the bot sells its junk.
const BOT_SELL_AT: usize = 1;

/// What the bot loots and sells with: the looting state, corpses with loot, the pack and purse,
/// the shop, and the two request queues it presses through.
type Trade<'w, 's> = (
    ResMut<'w, Looting>,
    Corpses<'w, 's>,
    Res<'w, Belongings>,
    ResMut<'w, LootRequests>,
    Res<'w, Shop>,
    ResMut<'w, VendorRequests>,
    Option<Res<'w, RepairTables>>,
);
/// Whether worn-out gear sends the bot to an armorer: only when the purse covers the bill or junk
/// can be sold toward it, since a vendor repairs nothing for a bill the purse cannot pay.
fn wants_repair_trip(worn_out: bool, bill: u32, money: u32, has_junk: bool) -> bool {
    worn_out && (bill <= money || has_junk)
}

/// How far the bot goes out of its way for a corpse with loot, yards.
const BOT_LOOT_RANGE: f32 = 15.0;
/// Pictures asked for, by name, and when to quit.
#[derive(Resource, Default)]
pub(super) struct Shots {
    queue: Vec<(f32, String)>,
    taken: std::collections::HashSet<String>,
    exit_at: Option<f32>,
}

impl Shots {
    /// One picture called `name` (once per name), `delay` seconds from `now`.
    fn ask(&mut self, now: f32, delay: f32, name: &str) {
        if self.taken.insert(name.to_string()) {
            self.queue.push((now + delay, name.to_string()));
        }
    }
}

fn take_shots(
    time: Res<Time<Real>>,
    mut shots: ResMut<Shots>,
    mut commands: Commands,
    mut exit: MessageWriter<AppExit>,
    mut last_periodic: Local<f32>,
) {
    let now = time.elapsed_secs();
    if let Ok(dir) = std::env::var("HEARTHMOOR_SHOTS") {
        let every = env_f32("HEARTHMOOR_SHOT_EVERY").unwrap_or(90.0);
        if now - *last_periodic >= every {
            *last_periodic = now;
            let name = format!("t{:04}", now as u32);
            shots.ask(now, 0.0, &name);
        }
        let due: Vec<String> = shots
            .queue
            .iter()
            .filter(|(t, _)| now >= *t)
            .map(|(_, n)| n.clone())
            .collect();
        shots.queue.retain(|(t, _)| now < *t);
        for name in due {
            let path = std::path::Path::new(&dir).join(format!("{name}.png"));
            info!("hearthmoor: picture {}", path.display());
            commands
                .spawn(Screenshot::primary_window())
                .observe(save_to_disk(path));
        }
    }
    if shots.exit_at.is_some_and(|t| now >= t) {
        exit.write(AppExit::Success);
    }
}

fn deadline(time: Res<Time<Real>>, mut exit: MessageWriter<AppExit>) {
    if env_f32("HEARTHMOOR_MAX_S").is_some_and(|m| time.elapsed_secs() >= m) {
        info!("hearthmoor: time limit reached");
        exit.write(AppExit::Success);
    }
}

/// Parses `HEARTHMOOR_GIVE=<key>:<count>[,...]`.
fn parse_give(spec: &str) -> Vec<(String, u32)> {
    let mut out = Vec::new();
    for part in spec.split(',') {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        let (key, count) = match part.split_once(':') {
            Some((k, c)) => match c.trim().parse::<u32>() {
                Ok(n) if n > 0 => (k.trim(), n),
                _ => {
                    warn!("hearthmoor: HEARTHMOOR_GIVE skipping invalid entry {part:?}");
                    continue;
                }
            },
            None => (part, 1),
        };
        if !key.is_empty() {
            out.push((key.to_string(), count));
        }
    }
    out
}

fn resolve_give_entry(key: &str) -> Option<u32> {
    super::consume::book()
        .client_item_id(key)
        .or_else(|| craft::book().item_entry(key))
        .or_else(|| key.parse::<u32>().ok())
}

/// Gives `HEARTHMOOR_GIVE` items to the hero once the world is up.
fn give_items(
    items: &[(String, u32)],
    loading: &benilla_app::host::LoadingScreen,
    link: Option<&OfflineLink>,
    zone: &Zone,
    b: &mut Belongings,
    hero: &Query<(), With<Hero>>,
    done: &mut bool,
) {
    if *done || loading.covering() || hero.is_empty() {
        return;
    }
    *done = true;
    let mut changed = false;
    for (key, count) in items {
        let Some(entry) = resolve_give_entry(key) else {
            warn!("hearthmoor: HEARTHMOOR_GIVE unknown item key {key:?}");
            continue;
        };
        match b.inv.add(&zone.0.item, entry, *count) {
            Ok(change) => {
                if let Some(link) = link {
                    for ev in super::realm::change_events(&change, b, zone) {
                        let _ = link.events.send(ev);
                    }
                }
                changed = true;
                info!("hearthmoor: HEARTHMOOR_GIVE gave {count}x {key} (entry {entry})");
            }
            Err(r) => {
                warn!(
                    "hearthmoor: HEARTHMOOR_GIVE could not add {count}x {key} (entry {entry}): code {}",
                    r.code
                );
            }
        }
    }
    if changed {
        b.dirty = true;
        b.rev += 1;
    }
}

/// With no fight and nowhere to go, engage the nearest live creature; drink a healing potion
/// below 40% health when one is carried and off cooldown.
#[allow(clippy::too_many_arguments)]
fn autofight(
    state: Res<HeroState>,
    order: Res<MoveOrder>,
    mut target: ResMut<Target>,
    b: Res<Belongings>,
    cooldowns: Res<super::consume::ConsumeCooldowns>,
    mut use_reqs: ResMut<super::consume::ConsumeRequests>,
    hero: Query<&Transform, With<Hero>>,
    creatures: Query<(Entity, &Transform, &Creature), Without<Hero>>,
) {
    if state.dead() {
        return;
    }
    if state.max_hp > 0.0 && state.hp / state.max_hp < 0.40 && use_reqs.0.is_empty() {
        if let Some(slot) = super::consume::find_ready_heal_slot(&b.inv, &cooldowns) {
            info!(
                "bot: autofight drinking potion in slot {slot} at {:.0}/{:.0} hp",
                state.hp, state.max_hp
            );
            use_reqs.0.push(ClientCommand::UseItem {
                bag_index: super::inventory::BAG_PLAYER,
                slot,
                spell_index: 0,
                target: benilla_protocol::messages::UseItemTarget::SelfImplicit,
            });
        }
    }
    if target.attacking || order.0.is_some() {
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

#[derive(Resource, Default)]
pub(super) struct Bot {
    /// Seconds the open window has been read for; the bot "reads" before it clicks.
    reading: f32,
    resting: bool,
    was_dead: bool,
    done_at: Option<f32>,
    /// When the open loot window was first seen.
    loot_window: Option<f32>,
    /// The corpse the bot last walked to loot, to detect loot left behind on a full pack.
    loot_target: Option<Entity>,
    /// The corpse just released from the loot window, checked next frame for leftover items.
    loot_check: Option<Entity>,
    /// Corpses that could not be emptied due to a full pack, skipped until the game second.
    skip_corpses: Vec<(Entity, f32)>,
    /// Pack space was refused (loot left on a corpse or quest hand-in blocked): make room.
    need_room: bool,
    /// Game second when the bot asked the open vendor to sell, to avoid double-sending sells.
    sell_asked: Option<f32>,
    /// Vendor trips started to free pack space during the run.
    make_room_trips: u32,
    /// Total vendor sell errands started during the run (including spare-selling trips).
    vendor_sell_trips: u32,
    /// Asked the open vendor for repairs already.
    repair_asked: bool,
    /// A log line once per decision, not per frame.
    said: String,
    /// A craft errand is under way (`autocraft`): the quest bot leaves the hero to it.
    craft_hold: bool,
    /// Potions and elixirs the bot drank during the run.
    potions_drunk: u32,
    /// What the bot's fights cost, for the balance probe's kit columns.
    stats: KitStats,
    /// The pull walk under way, if any.
    route: Option<Route>,
    /// Game seconds spent waiting for a strolling foe to clear a pull.
    pull_wait: f32,
    /// Where the bot is walking to rest out of every foe's reach.
    rest_spot: Option<Vec2>,
}

/// Per-foe fight sample tracked while the foe is in reach until it dies.
struct FightSample {
    entity: Entity,
    since: f32,
    low_hp_pct: f32,
    min_res: f32,
}

/// What the quest bot's fights did with the kit it plays (`HEARTHMOOR_KIT`), written into the run
/// file and the log.
#[derive(Default)]
struct KitStats {
    /// Kit swaps the bot made (to a kit an open `use` objective asks for, and back).
    swaps: u32,
    /// Game seconds spent in a kit other than the run's.
    off_kit_s: f32,
    /// Game seconds in reach of a foe in a fight, in the run's kit.
    fight_s: f32,
    /// Of those: seconds the bot held an ability it wanted because the kit lacked the resource.
    starved_s: f32,
    /// Of those: seconds with nothing worth pressing (cooldowns, no payoff).
    idle_s: f32,
    /// Abilities that landed, by key.
    lands: std::collections::BTreeMap<String, u32>,
    /// The foe in reach, when it first was, and the lowest hero HP % / resource seen in the fight.
    fight: Option<FightSample>,
}

/// The kit the run plays: `HEARTHMOOR_KIT` when it names a kit, else the hero's own.
fn run_kit() -> &'static str {
    static KIT: std::sync::OnceLock<&'static str> = std::sync::OnceLock::new();
    KIT.get_or_init(|| parse_kit(std::env::var("HEARTHMOOR_KIT").ok().as_deref()))
}

fn parse_kit(v: Option<&str>) -> &'static str {
    let Some(v) = v else {
        return abilities::HERO_KIT;
    };
    match abilities::book().kit(&v.trim().to_ascii_lowercase()) {
        Some(k) => k.id.as_str(),
        None => {
            warn!(
                "hearthmoor: HEARTHMOOR_KIT={v:?} is no kit ({}); keeping {}",
                abilities::book().kit_ids().join(", "),
                abilities::HERO_KIT
            );
            abilities::HERO_KIT
        }
    }
}

/// Sets the hero's kit once the world is up, through the swap the Skills panel's button makes.
fn start_kit(
    loading: Res<benilla_app::host::LoadingScreen>,
    skills: Res<Skills>,
    quests: Res<Quests>,
    mut state: ResMut<HeroState>,
    hero: Query<(), With<Hero>>,
    mut done: Local<bool>,
) {
    if *done || loading.covering() || hero.is_empty() {
        return;
    }
    *done = true;
    let want = run_kit();
    if state.kit.id != want {
        if let Some(kit) = abilities::book().kit(want) {
            state.switch_kit(kit, &skills, &quests);
        }
    }
    info!(
        "hearthmoor: hero kit {} ({})",
        state.kit.id,
        state.kit.resource.name()
    );
}

/// The kit an open `use` objective asks for, when the ability it names belongs to a kit: the
/// chain's Heroic Strike and Thunder Clap quests are warrior's, so a rogue must swap to finish
/// them.
fn kit_goal(quests: &Quests, skills: &Skills) -> Option<&'static str> {
    quests.active().find_map(|q| {
        q.objective.iter().enumerate().find_map(|(i, o)| match o {
            Objective::Use { ability, .. } if quests.have(q, i, skills) < o.need() => {
                abilities::book().ability(ability).map(|a| a.kit.as_str())
            }
            _ => None,
        })
    })
}

impl Bot {
    fn say(&mut self, what: String) {
        if self.said != what {
            info!("bot: {what}");
            self.said = what;
        }
    }

    fn is_corpse_skipped(&self, e: Entity, now: f32) -> bool {
        self.skip_corpses
            .iter()
            .any(|(s, until)| *s == e && *until > now)
    }

    fn note_room_made(&mut self) {
        self.need_room = false;
        self.skip_corpses.clear();
    }
}

// ---- Pulling one foe at a time, and resting out of sight ----
//
// A foe notices the hero inside its aggro radius (`creatures::aggro_radius`) while idle, so a pull
// chains when another idle foe stands, or strolls, within that radius of where the hero walks or
// fights. The bot weighs every idle foe as a `Threat` (a disk on the ground), starts a pull from a
// point beside the target on the side away from the others, walks round the disks on the way, and
// rests only where no disk reaches.

/// Yards past a foe's aggro radius the bot keeps clear of it.
const PULL_MARGIN: f32 = 1.0;
/// The share of a foe's stroll radius counted as ground it may walk onto while the hero is near.
const PATROL_SHARE: f32 = 0.5;
/// How far from its target a pull starts, yards: inside the target's own aggro so it comes to the
/// hero, but never far enough to be a long run at it.
const PULL_RING_MIN: f32 = 3.5;
const PULL_RING_MAX: f32 = 6.5;
/// Foes weighed per decision, nearest first.
const PULL_CANDIDATES: usize = 10;
/// Game seconds the bot waits for a strolling foe to move off a pull before it takes the least bad.
const PULL_WAIT_S: f32 = 6.0;
/// Within this of a waypoint the bot has arrived, yards.
const WAYPOINT_NEAR: f32 = 1.2;
/// Off the walk's line by this much (an errand took the hero away), the walk is planned again.
const ROUTE_STRAY: f32 = 4.0;
/// Game seconds a pull walk may take before the bot drops it.
const ROUTE_LIMIT_S: f32 = 45.0;
/// Health share a foe is pulled at, and a named or elite one or a crowd: the bot tops up first.
const PULL_HP: f32 = 0.8;
const BOSS_PULL_HP: f32 = 0.9;

fn xz(v: Vec3) -> Vec2 {
    Vec2::new(v.x, v.z)
}

/// The ground an idle foe covers: where it would notice the hero, plus its stroll and a margin.
#[derive(Clone, Copy, Debug)]
struct Threat {
    at: Vec2,
    radius: f32,
    /// It strolls, so the disk may be gone in a few seconds.
    roams: bool,
}

impl Threat {
    /// How far inside this disk `p` is, yards; 0 outside it.
    fn depth(&self, p: Vec2) -> f32 {
        (self.radius - p.distance(self.at)).max(0.0)
    }
}

/// The threat an idle (or homeward) creature makes for a hero of `hero_level`.
fn threat_of(zone: &Zone, c: &Creature, hero_level: u32) -> Option<Threat> {
    if !matches!(c.mode, Mode::Idle | Mode::Return) {
        return None;
    }
    let wander = zone.0.spawn.get(c.spawn).map_or(0.0, |s| s.wander);
    Some(Threat {
        at: xz(c.home),
        radius: super::creatures::aggro_radius(hero_level, c.level)
            + PATROL_SHARE * wander
            + PULL_MARGIN,
        roams: wander > 0.5,
    })
}

fn dist_to_segment(p: Vec2, a: Vec2, b: Vec2) -> f32 {
    let ab = b - a;
    let len2 = ab.length_squared();
    if len2 < 1e-6 {
        return p.distance(a);
    }
    p.distance(a + ab * ((p - a).dot(ab) / len2).clamp(0.0, 1.0))
}

/// Whether walking `a` to `b` keeps out of every threat, or at least goes no deeper into one `a`
/// already stands in.
fn leg_clear(a: Vec2, b: Vec2, threats: &[Threat]) -> bool {
    threats
        .iter()
        .all(|t| dist_to_segment(t.at, a, b) >= t.radius.min(a.distance(t.at)) - 0.05)
}

/// The deepest any threat reaches onto the walk `a` to `b`, yards.
fn leg_depth(a: Vec2, b: Vec2, threats: &[Threat]) -> f32 {
    threats
        .iter()
        .map(|t| (t.radius - dist_to_segment(t.at, a, b)).max(0.0))
        .fold(0.0, f32::max)
}

fn path_len(from: Vec2, points: &[Vec2]) -> f32 {
    points
        .iter()
        .fold((from, 0.0), |(at, sum), p| (*p, sum + at.distance(*p)))
        .1
}

/// The shortest walk from `from` to `to`, as waypoints ending at `to`, that keeps clear of
/// `threats`: straight, else round the foes in the way by one waypoint, else by two. `None` when
/// the foes leave no way.
fn clear_path(from: Vec2, to: Vec2, threats: &[Threat]) -> Option<Vec<Vec2>> {
    if leg_clear(from, to, threats) {
        return Some(vec![to]);
    }
    let mut blockers: Vec<&Threat> = threats
        .iter()
        .filter(|t| dist_to_segment(t.at, from, to) < t.radius)
        .collect();
    blockers.sort_by(|a, b| {
        dist_to_segment(a.at, from, to).total_cmp(&dist_to_segment(b.at, from, to))
    });
    blockers.truncate(3);
    let ring: Vec<Vec2> = blockers
        .iter()
        .flat_map(|t| {
            (0..16).map(move |k| {
                let a = k as f32 * std::f32::consts::TAU / 16.0;
                t.at + Vec2::new(a.cos(), a.sin()) * (t.radius + 1.5)
            })
        })
        .collect();
    let one = ring
        .iter()
        .filter(|w| leg_clear(from, **w, threats) && leg_clear(**w, to, threats))
        .min_by(|a, b| path_len(from, &[**a, to]).total_cmp(&path_len(from, &[**b, to])));
    if let Some(w) = one {
        return Some(vec![*w, to]);
    }
    let mut best: Option<(f32, [Vec2; 3])> = None;
    for w1 in ring.iter().filter(|w| leg_clear(from, **w, threats)) {
        for w2 in &ring {
            if w1 == w2 || !leg_clear(*w1, *w2, threats) || !leg_clear(*w2, to, threats) {
                continue;
            }
            let len = path_len(from, &[*w1, *w2, to]);
            if best.as_ref().is_none_or(|(l, _)| len < *l) {
                best = Some((len, [*w1, *w2, to]));
            }
        }
    }
    best.map(|(_, p)| p.to_vec())
}

/// How the bot will start a pull.
#[derive(Clone, Debug)]
struct Pull {
    /// Waypoints, the last the pull point; empty when the hero pulls from where it stands.
    path: Vec<Vec2>,
    /// Yards walked before the pull.
    len: f32,
    /// How deep another foe's reach lies on the way or on the fight, yards; 0 is a clean pull.
    depth: f32,
    /// Something in the way strolls, so waiting may clear it.
    roams: bool,
}

/// Plans the pull of the foe at `foe` (body radius `radius`, noticing at `aggro`) for a hero at
/// `me`, with `others` the other idle foes: the cleanest start, from a point on the far side of the
/// foe from the rest, reached by a walk that keeps out of their reach, and fought where no other
/// foe's reach lies. When no start is clean, the one that reaches least into another foe.
fn plan_pull(me: Vec2, foe: Vec2, radius: f32, aggro: f32, others: &[Threat]) -> Pull {
    let ring = (aggro - 1.0).clamp(PULL_RING_MIN, PULL_RING_MAX);
    let stance = combat::MELEE_REACH + radius;
    let mut starts = Vec::with_capacity(25);
    if me.distance(foe) <= ring + 1.5 {
        starts.push(me);
    }
    for k in 0..24 {
        let a = k as f32 * std::f32::consts::TAU / 24.0;
        starts.push(foe + Vec2::new(a.cos(), a.sin()) * ring);
    }
    let mut clean: Option<Pull> = None;
    let mut least: Option<Pull> = None;
    for p in starts {
        let toward = (p - foe).try_normalize().unwrap_or(Vec2::X);
        // The hero ends up about a stance from the foe, on this side of it.
        let fight = foe + toward * stance.min(p.distance(foe));
        let stretch_depth = leg_depth(p, fight, others);
        let walk = if p == me {
            Some(Vec::new())
        } else {
            clear_path(me, p, others)
        };
        let roams_at = |a: Vec2, b: Vec2| {
            others
                .iter()
                .any(|t| t.roams && dist_to_segment(t.at, a, b) < t.radius)
        };
        match (walk, stretch_depth <= 0.0) {
            (Some(path), true) => {
                let len = path_len(me, &path);
                if clean.as_ref().is_none_or(|c| len < c.len) {
                    clean = Some(Pull {
                        path,
                        len,
                        depth: 0.0,
                        roams: false,
                    });
                }
            }
            (walk, _) => {
                let path = walk.unwrap_or_else(|| vec![p]);
                let depth = stretch_depth.max(leg_depth(me, p, others));
                let len = path_len(me, &path);
                if least.as_ref().is_none_or(|l| {
                    depth < l.depth - 0.01 || (depth < l.depth + 0.01 && len < l.len)
                }) {
                    least = Some(Pull {
                        path,
                        len,
                        depth,
                        roams: roams_at(p, fight) || roams_at(me, p),
                    });
                }
            }
        }
    }
    clean.or(least).unwrap_or(Pull {
        path: Vec::new(),
        len: 0.0,
        depth: 0.0,
        roams: false,
    })
}

/// A spot near `at` where no idle foe is in reach or strolls into it: `None` when `at` is one
/// already, or no spot within 35 yards is.
fn calm_spot(at: Vec2, threats: &[Threat]) -> Option<Vec2> {
    let calm = |p: Vec2| threats.iter().all(|t| t.depth(p) <= 0.0);
    if calm(at) {
        return None;
    }
    let margin = |p: Vec2| {
        threats
            .iter()
            .map(|t| p.distance(t.at) - t.radius)
            .fold(f32::MAX, f32::min)
    };
    [3.0, 5.0, 8.0, 11.0, 15.0, 20.0, 27.0, 35.0]
        .into_iter()
        .find_map(|r| {
            (0..24)
                .map(|k| {
                    let a = k as f32 * std::f32::consts::TAU / 24.0;
                    at + Vec2::new(a.cos(), a.sin()) * r
                })
                .filter(|p| calm(*p) && leg_clear(at, *p, threats))
                .max_by(|a, b| margin(*a).total_cmp(&margin(*b)))
        })
}

/// A pull walk under way: the foe, the waypoints, and where the walk's current leg began.
struct Route {
    foe: Entity,
    points: Vec<Vec3>,
    next: usize,
    from: Vec2,
    since: f32,
}

/// The open crowd objective's foe count, if the hero is working on one.
fn crowd_goal(quests: &Quests, skills: &Skills) -> Option<u32> {
    quests.active().find_map(|q| {
        q.objective.iter().enumerate().find_map(|(i, o)| match o {
            Objective::Use {
                ability,
                min_targets,
                ..
            } if ability == "thunder_clap"
                && *min_targets > 1
                && quests.have(q, i, skills) < o.need() =>
            {
                Some(*min_targets)
            }
            _ => None,
        })
    })
}

/// The combat style that trains the skill an open level objective asks for, if there is one.
fn style_goal(quests: &Quests, skills: &Skills) -> Option<CombatStyle> {
    quests.active().find_map(|q| {
        q.objective.iter().enumerate().find_map(|(i, o)| match o {
            Objective::Level { skill, .. } if quests.have(q, i, skills) < o.need() => {
                CombatStyle::ALL
                    .into_iter()
                    .find(|s| s.skill().key() == skill)
            }
            _ => None,
        })
    })
}

/// What the bot does about its abilities this frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Plan {
    /// Press this slot now.
    Press(usize),
    /// This slot is what the bot wants next and it is off cooldown, but the kit cannot pay for it
    /// yet: hold the resource for it rather than spend it on something less.
    Pool(usize),
    /// Nothing is worth pressing: cooldowns, or no payoff in sight.
    Idle,
    /// A press is already queued; it fires this frame or the next.
    Queued,
}

/// Whether `def` is a finisher: a blow that spends (consumes) what other abilities built up.
fn finisher(def: &AbilityDef) -> bool {
    def.hit.is_some() && !def.consumes.is_empty()
}

/// Whether a finisher has enough to spend: three stacks of an effect it consumes, or two on a
/// target that also has an effect the finisher hits harder against.
fn finisher_ready(def: &AbilityDef, fx: &Effects) -> bool {
    def.consumes.iter().any(|&e| {
        let stacks = fx.stacks(e);
        stacks >= 3
            || (stacks >= 2
                && def
                    .bonus_vs
                    .iter()
                    .any(|b| b.effect != e && fx.has(b.effect)))
    })
}

/// Picks the ability for the bot to press, at most one at a time so a setup lands before its
/// payoff, and says when it is saving up the resource for one. Uses only each ability's data,
/// never a kit's names:
/// 1. A reactive payoff whose required effect is on the hero (e.g. Revenge during an Opening).
/// 2. An area ability when enough foes are near (2+, or the open crowd quest's count).
/// 3. A single-target setup that applies an effect the target lacks: pure setups (no blow of their
///    own, e.g. Rend, Rupture) first, then setups with no payoff bonus of their own (e.g. Gouge),
///    then builders that also pay off effects (e.g. Sinister Strike).
/// 4. An area setup on a single foe in reach when no crowd quest is holding it and it sets a new
///    effect (e.g. Thunder Clap to Daze before Heroic Strike).
/// 5. A finisher once its target has the stacks to spend (e.g. Eviscerate on three Sundered).
/// 6. A payoff ability whose target effect is up (e.g. Heroic Strike on a Dazed or Bleeding foe).
/// 7. The kit's plain blow in reach (its quickest cooldown: Heroic Strike, Sinister Strike).
///
/// The first of these that is off cooldown is what the bot wants; when the kit cannot pay for it
/// yet it waits ([`Plan::Pool`]) instead of spending on a lesser one.
#[cfg(test)]
fn plan_ability(
    state: &HeroState,
    target_fx: Option<&Effects>,
    in_reach: bool,
    in_fight: bool,
    near_within: impl Fn(f32) -> u32,
    idle_within: impl Fn(f32) -> u32,
    crowd: Option<u32>,
) -> Plan {
    plan_held(
        state,
        target_fx,
        in_reach,
        in_fight,
        near_within,
        idle_within,
        crowd,
        Hold::default(),
    )
}

/// What the bot keeps back for a foe's mechanics: slots it does not press (a bit per slot) and
/// resource it does not spend, so a Daze is ready and affordable when the wind-up comes.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Hold {
    slots: u32,
    reserve: f32,
}

/// [`plan_ability`] with some slots and resource held back: the bot keeps them for later.
#[allow(clippy::too_many_arguments)]
fn plan_held(
    state: &HeroState,
    target_fx: Option<&Effects>,
    in_reach: bool,
    in_fight: bool,
    near_within: impl Fn(f32) -> u32,
    idle_within: impl Fn(f32) -> u32,
    crowd: Option<u32>,
    hold: Hold,
) -> Plan {
    if state.abilities.iter().any(|a| a.pressed) {
        return Plan::Queued;
    }
    match wanted_ability(
        state,
        target_fx,
        in_reach,
        in_fight,
        near_within,
        idle_within,
        crowd,
        hold.slots,
    ) {
        None => Plan::Idle,
        Some(i) if state.resource >= state.abilities[i].def.cost + hold.reserve => Plan::Press(i),
        Some(i) => Plan::Pool(i),
    }
}

/// What the bot reads off a foe with mechanics (a telegraphed heavy blow, a bandage) that it
/// answers: only what a player sees, the wind-up and the bandage on the bar, the health bar, and
/// the rhythm of the blows it has watched.
#[derive(Clone, Copy, Debug)]
struct FoeCx {
    /// A heavy blow is winding up.
    winding: bool,
    /// A bandage is being bound.
    bandaging: bool,
    /// Seconds until the next wind-up begins, for a foe that has heavy blows.
    strike_in: Option<f32>,
    /// Its health share, and the share below which its next bandage starts.
    share: f32,
    bandage_below: Option<f32>,
}

fn foe_cx(c: &Creature) -> Option<FoeCx> {
    let strike_in = c.strike_in();
    let bandage_below = c.next_bandage_below();
    if strike_in.is_none() && bandage_below.is_none() && !c.is_bandaging() {
        return None;
    }
    let act = c.act();
    Some(FoeCx {
        winding: act.is_some_and(|a| a.blow),
        bandaging: c.is_bandaging(),
        strike_in,
        share: c.hp / c.max_hp.max(1.0),
        bandage_below,
    })
}

/// Health share above a bandage's mark from which the bot stops pressing its bleed and keeps it
/// (and what it costs) ready: the bandage clears any bleed as it starts, so the bleed that spoils
/// it is the one laid on while he binds (a bleed's cooldown is about ten seconds of the fight).
const BLEED_LEAD: f32 = 0.14;

/// Whether `i` can be pressed now: unlocked, off cooldown and its requirement met. Against a foe
/// winding up a blow, an area Daze is worth waking a neighbour for.
fn usable(state: &HeroState, i: usize) -> bool {
    let a = &state.abilities[i];
    a.unlocked && a.left == 0.0 && a.def.missing(&state.effects).is_none()
}

fn sets(state: &HeroState, i: usize, effect: super::effects::Effect) -> bool {
    state.abilities[i]
        .def
        .applies
        .iter()
        .any(|ap| ap.effect == effect)
}

/// What a player answering a foe's mechanics presses, ahead of the usual rotation:
/// 1. a bandage under way and the foe not bleeding: a bleed spoils it;
/// 2. a heavy blow winding up and the foe not Dazed: Daze it, and it stumbles;
fn mechanics_pick(state: &HeroState, target_fx: Option<&Effects>, foe: &FoeCx) -> Option<usize> {
    use super::effects::Effect;
    let dazed = target_fx.is_some_and(|f| f.has(Effect::Dazed));
    let bleed_left = target_fx.map_or(0.0, |f| f.left(Effect::Bleeding));
    let pick = |effect: Effect| {
        (0..state.abilities.len())
            .filter(|&i| sets(state, i, effect) && usable(state, i))
            .min_by(|&a, &b| {
                state.abilities[a]
                    .def
                    .cost
                    .total_cmp(&state.abilities[b].def.cost)
            })
    };
    if foe.bandaging && bleed_left <= 0.0 {
        return pick(Effect::Bleeding);
    }
    if foe.winding && !dazed {
        return pick(Effect::Dazed);
    }
    None
}

/// Whether a bleed can be laid on now: one is unlocked, off cooldown and affordable.
fn bleed_ready(state: &HeroState) -> bool {
    (0..state.abilities.len()).any(|i| {
        sets(state, i, super::effects::Effect::Bleeding)
            && usable(state, i)
            && state.resource >= state.abilities[i].def.cost
    })
}

/// Whether a bandage is about to start: its mark is near (within [`BLEED_LEAD`]) or just passed
/// and he has not yet begun it (a blow winding up goes first).
fn bandage_soon(foe: &FoeCx) -> bool {
    foe.bandage_below
        .is_some_and(|mark| foe.share <= mark + BLEED_LEAD)
}

/// What the bot holds back against a foe's mechanics: a plain Daze is kept for the wind-up when
/// the next one begins before it would be off cooldown again, and while the foe is already Dazed
/// through a wind-up (a reactive blow such as Revenge is never held: it is a payoff); and in the
/// seconds before a wind-up the resource for that Daze, so it can be pressed the moment it shows.
fn held_for(state: &HeroState, target_fx: Option<&Effects>, foe: &FoeCx) -> Hold {
    use super::effects::Effect;
    let mut hold = Hold::default();
    // A bandage is near and clears any bleed as it starts: the bleed is kept off cooldown, and its
    // cost saved, for the moment he binds.
    if bandage_soon(foe) {
        for (i, a) in state.abilities.iter().enumerate() {
            if a.unlocked && sets(state, i, Effect::Bleeding) {
                hold.slots |= 1 << i;
                hold.reserve += a.def.cost;
            }
        }
    }
    let Some(next) = foe.strike_in else {
        return hold;
    };
    let dazed = target_fx.is_some_and(|f| f.has(Effect::Dazed));
    let dazed_left = target_fx.map_or(0.0, |f| f.left(Effect::Dazed));
    for (i, a) in state.abilities.iter().enumerate() {
        if a.def.requires_effect.is_some() || !sets(state, i, Effect::Dazed) {
            continue;
        }
        let keep = if foe.winding {
            dazed
        } else {
            next < a.def.cooldown + 0.5
        };
        if keep {
            hold.slots |= 1 << i;
        }
        // Soon to be needed, ready, and the foe not already Dazed for it: save the resource.
        if !foe.winding
            && next <= RESERVE_LEAD_S
            && a.unlocked
            && a.left == 0.0
            && !(dazed && dazed_left > next + 2.5)
        {
            hold.reserve += a.def.cost;
        }
    }
    hold
}

/// Seconds before a wind-up from which the bot saves the resource for its Daze.
const RESERVE_LEAD_S: f32 = 3.0;

/// The mash of an untrained player (`HEARTHMOOR_NAIVE=1`, for measuring what the mechanics ask):
/// every ability that is off cooldown, in reach of its target and affordable is pressed, in slot
/// order, whatever is on the foe. It never holds a resource back.
fn naive_plan(state: &HeroState, in_reach: bool) -> Plan {
    if state.abilities.iter().any(|a| a.pressed) {
        return Plan::Queued;
    }
    if !in_reach {
        return Plan::Idle;
    }
    (0..state.abilities.len())
        .find(|&i| {
            let a = &state.abilities[i];
            a.unlocked
                && a.left == 0.0
                && a.def.missing(&state.effects).is_none()
                && state.resource >= a.def.cost
        })
        .map_or(Plan::Idle, Plan::Press)
}

/// How untrained the bot plays an elite foe's mechanics (`HEARTHMOOR_NAIVE`): `1` mashes its
/// abilities and also ignores the fighters the foe calls, `2` mashes but still cuts them down first.
fn naive_level() -> u8 {
    static NAIVE: std::sync::OnceLock<u8> = std::sync::OnceLock::new();
    *NAIVE.get_or_init(|| match std::env::var("HEARTHMOOR_NAIVE").as_deref() {
        Ok("1") => 1,
        Ok("2") => 2,
        _ => 0,
    })
}

/// Whether the bot plays foes' mechanics the way an untrained player would.
fn naive() -> bool {
    naive_level() > 0
}

/// The ability the bot wants next, whatever it costs: see [`plan_ability`].
#[allow(clippy::too_many_arguments)]
fn wanted_ability(
    state: &HeroState,
    target_fx: Option<&Effects>,
    in_reach: bool,
    in_fight: bool,
    near_within: impl Fn(f32) -> u32,
    idle_within: impl Fn(f32) -> u32,
    crowd: Option<u32>,
    held: u32,
) -> Option<usize> {
    let all = 0..state.abilities.len();
    let def = |i: usize| state.abilities[i].def;
    let free = |i: usize| {
        let a = &state.abilities[i];
        a.unlocked && a.left == 0.0 && held & (1 << i) == 0
    };
    let sets_new = |def: &AbilityDef| {
        !def.applies.is_empty()
            && def
                .applies
                .iter()
                .any(|ap| target_fx.is_none_or(|fx| !fx.has(ap.effect)))
    };

    // 1. Reactive payoff (needs an effect on the hero, e.g. Revenge during an Opening).
    if in_reach {
        if let Some(i) = all.clone().find(|&i| {
            free(i) && def(i).requires_effect.is_some() && def(i).missing(&state.effects).is_none()
        }) {
            return Some(i);
        }
    }
    // 2. Area ability on a group (2+, or the open crowd quest's count).
    let need = crowd.unwrap_or(2);
    if crowd.is_some() || in_fight {
        if let Some(i) = all.clone().find(|&i| {
            free(i)
                && def(i).requires_effect.is_none()
                && def(i).radius.is_some_and(|r| {
                    // Outside a crowd quest, an area blow never wakes a foe that is not on the hero.
                    near_within(r) >= need && (crowd.is_some() || idle_within(r) == 0)
                })
        }) {
            return Some(i);
        }
    }
    if !in_reach {
        return None;
    }
    // 3. Single-target setup that puts a new effect on the target: a pure setup (no blow of its
    //    own) first, then a setup with no payoff bonus (e.g. Gouge to Daze before Sinister Strike),
    //    then a builder that also pays off effects.
    if let Some(i) = all
        .clone()
        .filter(|&i| {
            free(i)
                && def(i).requires_effect.is_none()
                && def(i).radius.is_none()
                && !finisher(def(i))
                && sets_new(def(i))
        })
        .min_by_key(|&i| (def(i).hit.is_some(), !def(i).bonus_vs.is_empty(), i))
    {
        return Some(i);
    }
    // 4. Area setup on one foe when no crowd quest is saving it (e.g. Thunder Clap to Daze).
    if crowd.is_none() {
        if let Some(i) = all.clone().find(|&i| {
            free(i)
                && def(i).requires_effect.is_none()
                && def(i).radius.is_some_and(|r| idle_within(r) == 0)
                && sets_new(def(i))
        }) {
            return Some(i);
        }
    }
    // 5. Finisher once the target has the stacks to spend.
    if let Some(i) = all.clone().find(|&i| {
        free(i)
            && def(i).requires_effect.is_none()
            && def(i).radius.is_none()
            && finisher(def(i))
            && target_fx.is_some_and(|fx| finisher_ready(def(i), fx))
    }) {
        return Some(i);
    }
    // 6. Payoff whose target effect is up (e.g. Heroic Strike on Dazed or Bleeding).
    if let Some(i) = all.clone().find(|&i| {
        free(i)
            && def(i).requires_effect.is_none()
            && def(i).radius.is_none()
            && !finisher(def(i))
            && def(i).payoff(&state.effects, target_fx)
    }) {
        return Some(i);
    }
    // 7. The plain blow: the unlocked blow with the quickest cooldown, when it is ready; its
    //    slower cousins (a setup that already did its work) do not stand in for it.
    all.clone()
        .filter(|&i| {
            state.abilities[i].unlocked
                && def(i).requires_effect.is_none()
                && def(i).radius.is_none()
                && def(i).hit.is_some()
                && !finisher(def(i))
        })
        .min_by(|&a, &b| def(a).cooldown.total_cmp(&def(b).cooldown))
        .filter(|&i| free(i))
}

/// Logs the worn gear's durability and the purse whenever either changes (a death, a repair, a
/// sale, loot), so a run's wear and repair bills can be read from its log.
fn log_gear(zone: Res<Zone>, b: Res<Belongings>, mut last: Local<String>) {
    let worn: Vec<String> = b
        .inv
        .equipped()
        .filter_map(|(_, st)| {
            let d = zone.item(st.entry).filter(|d| d.max_durability > 0)?;
            Some(format!(
                "{} {}/{}",
                d.name,
                d.max_durability.saturating_sub(st.lost),
                d.max_durability
            ))
        })
        .collect();
    let now = format!("{} | {}c", worn.join(", "), b.money);
    if *last != now {
        info!(
            "bot: gear [{}] purse {} ({}c)",
            worn.join(", "),
            super::loot::coins(b.money),
            b.money
        );
        *last = now;
    }
}

/// Opens the bags and the character window once, ten seconds in, for a picture of what is worn.
fn open_windows(
    real: Res<Time<Real>>,
    mut calls: ResMut<super::stockui::StockCalls>,
    mut done: Local<bool>,
) {
    if !*done && real.elapsed_secs() >= 10.0 {
        *done = true;
        calls
            .0
            .push("OpenAllBags() ToggleCharacter(\"PaperDollFrame\")".into());
    }
}
/// `HEARTHMOOR_TIP=1`: a few seconds after a set bonus comes on, shows the stock tooltip of the
/// worn chest, then legs, centred on the screen, and pictures each.
fn show_set_tip(
    real: Res<Time<Real>>,
    state: Res<HeroState>,
    mut calls: ResMut<super::stockui::StockCalls>,
    mut shots: ResMut<Shots>,
    mut since: Local<Option<f32>>,
    mut step: Local<u8>,
) {
    if state.set_bonus.is_empty() {
        return;
    }
    let now = real.elapsed_secs();
    let t0 = *since.get_or_insert(now);
    let show = |slot: u8| {
        format!(
            "GameTooltip:SetOwner(UIParent, \"ANCHOR_NONE\") GameTooltip:ClearAllPoints() \
             GameTooltip:SetPoint(\"CENTER\", UIParent, \"CENTER\", 0, 0) \
             GameTooltip:SetInventoryItem(\"player\", {slot}) GameTooltip:Show()"
        )
    };
    match *step {
        0 if now >= t0 + 2.0 => {
            calls.0.push(show(5));
            shots.ask(now, 1.0, "tip_chest");
            *step = 1;
        }
        1 if now >= t0 + 5.0 => {
            calls.0.push(format!("GameTooltip:Hide() {}", show(7)));
            shots.ask(now, 1.0, "tip_legs");
            *step = 2;
        }
        2 if now >= t0 + 8.0 => {
            calls.0.push("GameTooltip:Hide()".into());
            *step = 3;
        }
        _ => {}
    }
}

/// Clicks Okay on the stock "binds when equipped" question, as a player would.
const CONFIRM_BIND: &str = "for i = 1, 4 do local f = getglobal(\"StaticPopup\" .. i) \
    if f and f:IsShown() and (f.which == \"AUTOEQUIP_BIND\" or f.which == \"EQUIP_BIND\") then \
    StaticPopup_OnClick(f, 1) end end";

/// The bot wears what it is given, as a player would: each new piece in the pack is right-clicked
/// through the stock bag's own call, and the bags and character window are pictured open. A piece
/// once worn is not put back on when a newer one sends it to the pack.
fn wear_rewards(
    real: Res<Time<Real>>,
    zone: Res<Zone>,
    skills: Res<Skills>,
    b: Res<super::realm::Belongings>,
    mut calls: ResMut<super::stockui::StockCalls>,
    mut shots: ResMut<Shots>,
    mut seen: Local<u32>,
    mut wait: Local<Option<(f32, u32)>>,
    mut known: Local<std::collections::HashSet<u32>>,
    mut tried: Local<std::collections::HashMap<u32, (u8, f32)>>,
    mut later: Local<Vec<(f32, String)>>,
    mut held: Local<bool>,
) {
    let now = real.elapsed_secs();
    // The clicks wait for the client to have the new item in its bag, as a player's would.
    later.retain(|(t, call)| {
        let due = now >= *t;
        if due {
            calls.0.push(call.clone());
        }
        !due
    });
    // A piece held back by the spacing below is looked at again, bag change or none.
    if *seen == b.rev && !*held {
        // Close the windows a little after they were pictured.
        if let Some((t, rev)) = *wait {
            if now >= t {
                *wait = None;
                calls
                    .0
                    .push("CloseAllBags() HideUIPanel(CharacterFrame)".into());
                info!("bot: closed the bags (rev {rev})");
            }
        }
        return;
    }
    *seen = b.rev;
    *held = false;
    known.extend(
        b.inv
            .items()
            .filter(|(slot, _)| *slot < super::inventory::EQUIP_END)
            .map(|(_, s)| s.entry),
    );
    // A piece that took is no failure: only tries that left it in the pack count.
    tried.retain(|entry, _| !b.inv.equipped().any(|(_, s)| s.entry == *entry));
    let wearable: Vec<u8> = b
        .inv
        .items()
        .filter(|(slot, s)| {
            *slot >= super::inventory::PACK_FIRST
                && zone.item(s.entry).is_some_and(|d| {
                    // A tool (the Mining Pick, class 2 subclass 14) is carried, not wielded.
                    d.inventory_type != 0
                        && !(d.class == 2 && d.subclass == 14)
                        && super::inventory::meets_requirement(d, &skills).is_ok()
                })
                // A set piece is worn when it beats what is on or completes the set, whenever
                // that becomes so (its partner may drop later); anything else once, as it came.
                && match super::sets::bot_wants(super::sets::book(), s.entry, &b.inv, &zone) {
                    // One click at a time (a second before the first lands would put the old
                    // piece back on), and five tries at most, should the stock bag keep refusing.
                    Some(wants) => {
                        let (n, last) = tried.entry(s.entry).or_insert((0, f32::MIN));
                        let go = wants && *n < 5 && now - *last >= 6.0;
                        *held |= wants && *n < 5 && !go;
                        if go {
                            (*n, *last) = (*n + 1, now);
                        }
                        go
                    }
                    None => known.insert(s.entry),
                }
        })
        .map(|(slot, _)| slot)
        .collect();
    if wearable.is_empty() {
        return;
    }
    calls
        .0
        .push("OpenAllBags() ToggleCharacter(\"PaperDollFrame\")".into());
    shots.ask(now, 1.0, &format!("bags_r{}", b.rev));
    for slot in wearable {
        let n = slot - super::inventory::PACK_FIRST + 1;
        info!("bot: wearing the piece in backpack slot {n}");
        later.push((now + 1.2, format!("UseContainerItem(0, {n})")));
        // Binds when equipped: the stock bag asks first, and the bot answers Okay as a player would.
        if b.inv
            .get(slot)
            .and_then(|st| zone.item(st.entry))
            .is_some_and(|d| d.bonding == 2)
        {
            later.push((now + 1.8, CONFIRM_BIND.to_string()));
        }
    }
    shots.ask(now, 2.2, &format!("worn_r{}", b.rev));
    *wait = Some((now + 3.0, b.rev));
}

/// While a loot window is open: reads it a second, then takes everything and closes it. `true`
/// while one is open (the bot does nothing else meanwhile).
fn loot_window(
    bot: &mut Bot,
    looting: &Looting,
    requests: &mut LootRequests,
    shots: &mut Shots,
    now: f32,
    game_now: f32,
) -> bool {
    if !looting.is_open() {
        bot.loot_window = None;
        return false;
    }
    let opened = *bot.loot_window.get_or_insert(game_now);
    shots.ask(now, 0.4, "loot_window");
    if game_now - opened > 1.0 {
        requests.0.push(ClientCommand::LootMoney);
        for slot in 0..16 {
            requests.0.push(ClientCommand::AutostoreLootItem { slot });
        }
        requests.0.push(ClientCommand::LootRelease { guid: 0 });
        bot.loot_window = None;
        bot.loot_check = bot.loot_target.take();
    }
    true
}

/// Checks whether the corpse just released from the loot window still carries unlootable items
/// (pack full). When it does, skips that corpse and marks `bot.need_room` so the bot goes to a
/// vendor instead of re-opening the corpse every second.
fn check_loot_leftover(bot: &mut Bot, corpses: &Corpses, game_now: f32) {
    bot.skip_corpses.retain(|(_, until)| *until > game_now);
    if let Some(e) = bot.loot_check.take() {
        if corpses.get(e).is_ok() {
            bot.skip_corpses.push((e, game_now + SKIP_CORPSE_S));
            bot.need_room = true;
            info!("bot: loot refused for pack space; will make room");
        }
    }
}

/// Movement, talk, combat stance, afflictions, landed abilities and consumables read by
/// [`autoquest`].
type FightState<'w, 's> = (
    ResMut<'w, TalkOrder>,
    ResMut<'w, MoveOrder>,
    ResMut<'w, CombatStyle>,
    Res<'w, Afflictions>,
    MessageReader<'w, 's, AbilityLanded>,
    Res<'w, super::consume::ConsumeCooldowns>,
    ResMut<'w, super::consume::ConsumeRequests>,
);

/// Whether `c` is a named (unique single-spawn) or elite/boss (`rank > 0`) creature in `zone`.
fn is_named_or_elite(zone: &Zone, c: &Creature) -> bool {
    zone.creature(c.entry).is_some_and(|d| d.rank > 0) || zone.spawn_count(c.entry) == 1
}

/// First backpack slot holding an elixir whose buff is not yet active on the hero and whose
/// cooldown group is ready.
fn find_ready_elixir_slot(
    inv: &Inventory,
    effects: &Effects,
    cooldowns: &super::consume::ConsumeCooldowns,
) -> Option<(u8, &'static str)> {
    let catalog = super::consume::book();
    (PACK_FIRST..SLOTS as u8).find_map(|slot| {
        let st = inv.get(slot)?;
        let def = catalog.by_client_item(st.entry)?;
        match def.effect {
            super::consume::ConsumableEffect::Buff { buff, .. }
                if !effects.has(buff) && cooldowns.ready(&def.group) =>
            {
                Some((slot, def.name.as_str()))
            }
            _ => None,
        }
    })
}

/// Queues drinking a ready healing potion from the pack when the hero is below 40% health.
fn try_drink_heal(
    zone: &Zone,
    state: &HeroState,
    inv: &Inventory,
    cooldowns: &super::consume::ConsumeCooldowns,
    use_reqs: &mut super::consume::ConsumeRequests,
    bot: &mut Bot,
) -> bool {
    if state.dead()
        || state.max_hp <= 0.0
        || state.hp / state.max_hp >= 0.40
        || !use_reqs.0.is_empty()
    {
        return false;
    }
    let Some(slot) = super::consume::find_ready_heal_slot(inv, cooldowns) else {
        return false;
    };
    let name = inv
        .get(slot)
        .and_then(|st| zone.item(st.entry))
        .map_or("healing potion", |d| d.name.as_str());
    info!(
        "bot: drinking {name} in slot {slot} at {:.0}/{:.0} hp",
        state.hp, state.max_hp
    );
    use_reqs.0.push(ClientCommand::UseItem {
        bag_index: super::inventory::BAG_PLAYER,
        slot,
        spell_index: 0,
        target: benilla_protocol::messages::UseItemTarget::SelfImplicit,
    });
    bot.potions_drunk += 1;
    true
}

/// Queues drinking a ready elixir from the pack before or during a named/elite fight.
fn try_drink_elixir(
    foe_name: &str,
    state: &HeroState,
    inv: &Inventory,
    cooldowns: &super::consume::ConsumeCooldowns,
    use_reqs: &mut super::consume::ConsumeRequests,
    bot: &mut Bot,
) -> bool {
    if state.dead() || !use_reqs.0.is_empty() {
        return false;
    }
    let Some((slot, name)) = find_ready_elixir_slot(inv, &state.effects, cooldowns) else {
        return false;
    };
    info!("bot: drinking {name} in slot {slot} for {foe_name:?}");
    use_reqs.0.push(ClientCommand::UseItem {
        bag_index: super::inventory::BAG_PLAYER,
        slot,
        spell_index: 0,
        target: benilla_protocol::messages::UseItemTarget::SelfImplicit,
    });
    bot.potions_drunk += 1;
    true
}

/// Empty slots currently free in the 16-slot backpack.
fn free_pack_slots(inv: &Inventory) -> usize {
    (PACK_FIRST..SLOTS as u8)
        .filter(|s| inv.get(*s).is_none())
        .count()
}

/// Whether `d` is non-tool armor or a one-handed weapon already outclassed by what the hero wears.
fn is_outclassed_gear(inv: &Inventory, zone: &Zone, d: &super::data::ItemDef) -> bool {
    if d.inventory_type == 0 || (d.class == 2 && (d.subclass == 14 || d.inventory_type == 17)) {
        return false;
    }
    let slots = super::inventory::slots_for(d.inventory_type);
    !slots.is_empty()
        && slots.iter().all(|&eq| {
            inv.get(eq)
                .and_then(|w| zone.item(w.entry))
                .is_some_and(|w| match d.class {
                    4 => w.armor >= d.armor,
                    2 => w.dmg_min + w.dmg_max >= d.dmg_min + d.dmg_max,
                    _ => false,
                })
        })
}

/// Carried items the bot may always sell at a vendor: grey junk, non-potion food/drink,
/// unusable pouches, non-recipe white trade goods, and white armor/one-handers already outclassed
/// by what the hero wears. Tools, recipe trade goods, potions/elixirs, and unequipped upgrades
/// are kept.
fn sellable_junk(inv: &Inventory, zone: &Zone) -> Vec<u64> {
    let consumables = super::consume::book();
    let recipes = craft::book();
    inv.items()
        .filter(|(slot, st)| {
            if *slot < PACK_FIRST {
                return false;
            }
            let Some(d) = zone.item(st.entry) else {
                return false;
            };
            if d.sell_price == 0 {
                return false;
            }
            if d.quality == 0 {
                return true;
            }
            if d.quality != 1 {
                return false;
            }
            if d.class == 0 && consumables.by_client_item(d.entry).is_none() {
                return true;
            }
            // Containers (pouches) cannot be equipped beyond the 16-slot backpack.
            if d.class == 1 {
                return true;
            }
            // White trade goods that no recipe uses (e.g. Rough Stone, Iron Ore, Clam Meat).
            if d.class == 7 && !recipes.item_map.values().any(|&e| e == d.entry) {
                return true;
            }
            is_outclassed_gear(inv, zone, d)
        })
        .map(|(_, st)| st.guid)
        .collect()
}

/// Plays the quest chain.
#[allow(clippy::too_many_arguments)]
/// The trades line: quests whose every objective is a delivery, a craft or a trade skill's level,
/// and every quest that needs one of them. Only the craft bot (`HEARTHMOOR_AUTOCRAFT`) makes what
/// they ask for, so the quest bot alone leaves them untaken.
fn trade_quests(book: &Book) -> Vec<String> {
    let trade_skill = |s: &str| {
        matches!(
            Skill::from_key(s),
            Some(Skill::Mining | Skill::Blacksmithing | Skill::Herbalism | Skill::Alchemy)
        )
    };
    let mut out: Vec<String> = Vec::new();
    for q in &book.quest {
        let trade = !q.objective.is_empty()
            && q.objective.iter().all(|o| match o {
                Objective::Deliver { .. } | Objective::Craft { .. } => true,
                Objective::Level { skill, .. } => trade_skill(skill),
                _ => false,
            });
        // The book lists a quest after what it requires, so one pass sees every chain.
        if trade || q.requires.iter().any(|r| out.contains(r)) {
            out.push(q.id.clone());
        }
    }
    out
}

fn autoquest(
    (real, game): (Res<Time<Real>>, Res<Time>),
    zone: Res<Zone>,
    mut bot: ResMut<Bot>,
    mut shots: ResMut<Shots>,
    mut dialog: ResMut<Dialog>,
    mut quests: ResMut<Quests>,
    mut skills: ResMut<Skills>,
    mut fx: Fx,
    mut chronicle: ResMut<Chronicle>,
    mut state: ResMut<HeroState>,
    mut target: ResMut<Target>,
    (mut talk, mut order, mut style, afflictions, mut landed, cooldowns, mut use_reqs): FightState,
    hero: Query<(Entity, &Transform), With<Hero>>,
    npcs: Query<(Entity, &Npc, &Transform), Without<Hero>>,
    creatures: Query<(Entity, &Transform, &Creature), Without<Hero>>,
    (mut looting, corpses, purse, mut requests, shop, mut sales, tables): Trade,
) {
    let now = real.elapsed_secs();
    let game_now = game.elapsed_secs();
    for l in landed.read() {
        *bot.stats.lands.entry(l.ability.clone()).or_default() += 1;
        if l.bonus {
            info!("bot: payoff {} as {}", l.ability, state.kit.id);
        }
    }
    // Without the craft bot nothing mines, smelts, smiths or brews, so the trades line is left alone.
    let skipped = if env_on("HEARTHMOOR_AUTOCRAFT") {
        Vec::new()
    } else {
        trade_quests(&quests.book)
    };
    let finished = quests.all_done()
        || (!skipped.is_empty()
            && quests
                .book
                .quest
                .iter()
                .all(|q| quests.is_done(&q.id) || skipped.contains(&q.id)));
    if finished {
        if bot.done_at.is_none() {
            bot.done_at = Some(now);
            info!("bot: every quest is done");
            info!(
                "bot: purse {}, pack {} stacks, make-room trips {} (vendor sells {})",
                super::loot::coins(purse.money),
                purse.inv.items().count(),
                bot.make_room_trips,
                bot.vendor_sell_trips
            );
            shots.ask(now, 1.5, "done");
            if env_on("HEARTHMOOR_EXIT_WHEN_DONE") {
                shots.exit_at = Some(now + 4.0);
            }
        }
        if dialog.open.is_some() {
            dialog.close();
        }
        return;
    }
    let Ok((hero_e, me)) = hero.single() else {
        return;
    };
    if state.dead() {
        if !bot.was_dead {
            bot.was_dead = true;
            let on: Vec<String> = creatures
                .iter()
                .filter(|(_, _, c)| c.mode == Mode::Chase)
                .map(|(_, _, c)| format!("{} {}", c.name, c.level))
                .collect();
            info!("bot: slain with {} on it: {}", on.len(), on.join(", "));
        }
        bot.resting = false;
        bot.stats.fight = None;
        return;
    }
    bot.was_dead = false;
    // The craft bot has the hero out mining, smelting or trading: its errand first.
    if bot.craft_hold {
        return;
    }

    // A window open: read it, then press what a player would. Uses game time so higher
    // HEARTHMOOR_SPEED does not inflate quest times with fixed real-second pauses.
    if let Some(open) = &dialog.open {
        bot.reading += game.delta_secs();
        if bot.reading < 1.2 {
            return;
        }
        bot.reading = 0.0;
        let action = match &open.page {
            Page::Menu => dialog::options(&quests, &skills, open.entry)
                .into_iter()
                .find(|p| match p {
                    Page::Progress(_) => false,
                    Page::Offer(id) => !skipped.contains(id),
                    _ => true,
                })
                .map_or(Action::Close, Action::Show),
            Page::Offer(id) if skipped.contains(id) => Action::Close,
            Page::Offer(id) => {
                shots.ask(now, 0.0, "offer");
                Action::Accept(id.clone())
            }
            Page::Complete(id) => {
                let wants = quests
                    .book
                    .quest(id)
                    .map_or(0, |q| q.reward.items.len() as u32);
                if wants > quests.pack_room {
                    bot.need_room = true;
                    Action::Close
                } else {
                    shots.ask(now, 0.0, "complete");
                    Action::Complete(id.clone())
                }
            }
            Page::Progress(_) => Action::Close,
        };
        bot.say(format!("presses {}", describe(&action)));
        dialog::run(
            action,
            &zone,
            &mut dialog,
            &mut quests,
            &mut skills,
            &mut fx,
            &mut chronicle,
            Some(hero_e),
        );
        return;
    }
    bot.reading = 0.0;
    // The stance a level objective needs (Strength 5 is trained Aggressive); once that lesson is
    // done, keep Attack and Strength balanced as a player using both stances would.
    let wanted = style_goal(&quests, &skills).unwrap_or_else(|| {
        if quests.is_done("thunder") && skills.xp(Skill::Strength) < skills.xp(Skill::Attack) {
            CombatStyle::Aggressive
        } else {
            CombatStyle::Accurate
        }
    });
    if *style != wanted {
        *style = wanted;
    }

    // Abilities: pressed in linked order, one at a time, so setups land before payoffs.
    let crowd = crowd_goal(&quests, &skills);
    let hunted = creatures
        .iter()
        .any(|(_, _, c)| c.alive() && c.mode == Mode::Chase);
    let in_fight = target.attacking || hunted;

    // Consumables in quest fights: drink a healing potion below 40% HP, and drink any carried
    // elixir before or while facing a named/elite creature.
    if !shop.is_open() {
        let drank_heal = in_fight
            && try_drink_heal(
                &zone,
                &state,
                &purse.inv,
                &cooldowns,
                &mut use_reqs,
                &mut bot,
            );
        if !drank_heal {
            let boss_name = target
                .entity
                .filter(|_| target.attacking)
                .and_then(|e| creatures.get(e).ok())
                .filter(|(_, _, c)| c.alive() && is_named_or_elite(&zone, c))
                .map(|(_, _, c)| c.name.as_str())
                .or_else(|| {
                    creatures
                        .iter()
                        .find(|(_, _, c)| {
                            c.alive() && c.mode == Mode::Chase && is_named_or_elite(&zone, c)
                        })
                        .map(|(_, _, c)| c.name.as_str())
                });
            if let Some(name) = boss_name {
                try_drink_elixir(
                    name,
                    &state,
                    &purse.inv,
                    &cooldowns,
                    &mut use_reqs,
                    &mut bot,
                );
            }
        }
    }

    // The kit: the run's, but an open `use` objective naming another kit's ability asks for that
    // kit until it is done. A swap is the Skills panel's: alive and out of combat only.
    let dt = game.delta_secs();
    let want_kit = kit_goal(&quests, &skills).unwrap_or_else(run_kit);
    if state.kit.id != want_kit {
        let in_combat = state.in_combat() || hunted;
        if abilities::can_swap_kit(in_combat, state.dead()).is_ok() {
            if let Some(kit) = abilities::book().kit(want_kit) {
                state.switch_kit(kit, &skills, &quests);
                bot.stats.swaps += 1;
                info!("bot: swaps kit to {} ({})", kit.name, kit.resource.name());
            }
        }
    }
    let on_run_kit = state.kit.id == run_kit();
    if !on_run_kit {
        bot.stats.off_kit_s += dt;
    }
    if !bot.resting {
        let in_reach = target.attacking
            && target
                .entity
                .and_then(|e| creatures.get(e).ok())
                .is_some_and(|(_, tf, c)| {
                    flat(tf.translation - me.translation).length() - c.radius <= combat::MELEE_REACH
                });
        let target_fx = target.entity.and_then(|e| afflictions.get(e));
        let near_within = |r: f32| {
            let reach = (r - 0.5).max(0.0);
            creatures
                .iter()
                .filter(|(_, tf, c)| {
                    c.alive() && flat(tf.translation - me.translation).length() - c.radius <= reach
                })
                .count() as u32
        };
        // Foes asleep (not on the hero) within an area blow's reach: it would wake them.
        let idle_within = |r: f32| {
            let reach = (r - 0.5).max(0.0);
            creatures
                .iter()
                .filter(|(_, tf, c)| {
                    matches!(c.mode, Mode::Idle | Mode::Return)
                        && flat(tf.translation - me.translation).length() - c.radius <= reach
                })
                .count() as u32
        };
        // A foe with mechanics (a heavy blow winding up, a bandage) as the target in reach: the
        // bot answers them, or, with `HEARTHMOOR_NAIVE`, mashes its abilities and does not.
        let foe = target
            .entity
            .filter(|_| in_reach)
            .and_then(|e| creatures.get(e).ok())
            .filter(|(_, _, c)| c.alive())
            .and_then(|(_, _, c)| foe_cx(c));
        // A picture of the first wind-up and the first bandage, with the bar showing.
        if let Some(f) = foe {
            if f.winding {
                shots.ask(now, 0.5, "windup");
            } else if f.bandaging {
                shots.ask(now, 0.5, "bandage");
            }
        }
        let plan = match foe {
            Some(_) if naive() => naive_plan(&state, in_reach),
            Some(foe) => {
                let forced = mechanics_pick(&state, target_fx, &foe)
                    .filter(|_| !state.abilities.iter().any(|a| a.pressed));
                match forced {
                    Some(i) if state.resource >= state.abilities[i].def.cost => Plan::Press(i),
                    Some(i) => Plan::Pool(i),
                    // Against such a foe a neighbour woken is the lesser trouble: an area Daze
                    // is worth its full use, so no sleeper holds it back.
                    None => plan_held(
                        &state,
                        target_fx,
                        in_reach,
                        target.attacking || hunted,
                        near_within,
                        |_| 0,
                        crowd,
                        held_for(&state, target_fx, &foe),
                    ),
                }
            }
            None => plan_held(
                &state,
                target_fx,
                in_reach,
                target.attacking || hunted,
                near_within,
                idle_within,
                crowd,
                Hold::default(),
            ),
        };
        // What the fight costs the run's kit: time in reach, and how much of it the bot held an
        // ability for want of the resource, or had nothing to press.
        if on_run_kit && in_reach && plan != Plan::Queued {
            bot.stats.fight_s += dt;
            match plan {
                Plan::Pool(_) => bot.stats.starved_s += dt,
                Plan::Idle => bot.stats.idle_s += dt,
                _ => {}
            }
        }
        // How long each foe stood against the hero from the first moment it was in reach, and how
        // low hero health and resource dipped during the fight.
        let hp_pct = (state.hp / state.max_hp.max(1.0) * 100.0).clamp(0.0, 100.0);
        let cur = if in_reach { target.entity } else { None };
        let start_sample = |entity| FightSample {
            entity,
            since: game_now,
            low_hp_pct: hp_pct,
            min_res: state.resource,
        };
        if let Some(f) = bot.stats.fight.as_mut() {
            f.low_hp_pct = f.low_hp_pct.min(hp_pct);
            f.min_res = f.min_res.min(state.resource);
        }
        match &bot.stats.fight {
            Some(f) => match creatures.get(f.entity) {
                Ok((_, _, c)) if !c.alive() => {
                    info!(
                        "bot: kill {:?} level {} in {:.1}s as {} (low_hp {:.0}%, min_res {:.0})",
                        c.name,
                        c.level,
                        game_now - f.since,
                        state.kit.id,
                        f.low_hp_pct,
                        f.min_res
                    );
                    bot.stats.fight = None;
                }
                Err(_) => bot.stats.fight = None,
                Ok(_) if cur.is_some_and(|t| t != f.entity) => {
                    bot.stats.fight = cur.map(start_sample);
                }
                Ok(_) => {}
            },
            None => bot.stats.fight = cur.map(start_sample),
        }
        if let Plan::Press(i) = plan {
            let def = state.abilities[i].def;
            if let Some(r) = def.radius {
                info!("bot: presses {} ({} near)", def.name, near_within(r));
            } else {
                info!("bot: presses {}", def.name);
            }
            state.abilities[i].pressed = true;
        }
    }

    // Rest when hurt and nothing is on the hero.
    if !hunted && state.hp < state.max_hp * 0.65 {
        bot.resting = true;
    }
    if bot.resting {
        if hunted {
            bot.resting = false;
            if bot.rest_spot.take().is_some() {
                order.0 = None;
            }
        } else if state.hp >= state.max_hp * 0.95 {
            bot.resting = false;
            if bot.rest_spot.take().is_some() {
                order.0 = None;
            }
            // Yield one calm frame so `autocraft` can gather/brew before the next pull.
            return;
        } else {
            bot.route = None;
            target.attacking = false;
            // Rest where no idle foe is in reach or strolls into it: move off first.
            let here = xz(me.translation);
            let threats: Vec<Threat> = creatures
                .iter()
                .filter(|(_, _, c)| c.alive())
                .filter_map(|(_, _, c)| threat_of(&zone, c, skills.combat_level()))
                .collect();
            let spot = bot
                .rest_spot
                .filter(|s| s.distance(here) > WAYPOINT_NEAR)
                .filter(|s| threats.iter().all(|t| t.depth(*s) <= 0.0))
                .or_else(|| calm_spot(here, &threats));
            bot.rest_spot = spot;
            if let Some(spot) = spot {
                bot.say("moves off to rest out of the foes' reach".into());
                talk.0 = None;
                order.0 = Some(Vec3::new(spot.x, me.translation.y, spot.y));
            } else {
                bot.say("rests".into());
                order.0 = None;
            }
            return;
        }
    }

    // Busy: walking to someone, a shop about to open, or in a fight.
    if talk.0.is_some() || dialog.trade.is_some() {
        return;
    }
    // Fighters an elite foe called to its side (a spawned add) are cut down first: each falls in
    // a few seconds, and left alone they would pile onto the hero while it works at the elite.
    let on_add = target
        .entity
        .and_then(|e| creatures.get(e).ok())
        .is_some_and(|(_, _, c)| c.add && c.alive());
    // A bandage being bound (or about to be) on the target with a bleed in hand: the bleed goes on
    // first (it is three seconds' work) and the called fighters wait for it. The naive bot does not look.
    let spoiling = !naive()
        && target
            .entity
            .and_then(|e| creatures.get(e).ok().map(|(_, _, c)| (e, c)))
            .is_some_and(|(e, c)| {
                c.alive()
                    && (c.is_bandaging()
                        || c
                            .next_bandage_below()
                            .is_some_and(|mark| c.hp / c.max_hp.max(1.0) < mark))
                    && !afflictions
                        .get(e)
                        .is_some_and(|f| f.has(super::effects::Effect::Bleeding))
                    && bleed_ready(&state)
            });
    // The naive bot (`HEARTHMOOR_NAIVE=1`) never turns on the fighters an elite foe calls.
    if !on_add && !spoiling && naive_level() != 1 {
        let add = creatures
            .iter()
            .filter(|(_, _, c)| c.add && c.alive() && c.mode == Mode::Chase)
            .map(|(e, tf, _)| (e, flat(tf.translation - me.translation).length()))
            .min_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((e, d)) = add {
            if let Ok((_, _, c)) = creatures.get(e) {
                bot.say(format!(
                    "cuts down {} {} called to the fight, {d:.0} yd",
                    c.name, c.level
                ));
            }
            bot.route = None;
            target.engage(e);
            order.0 = None;
            return;
        }
    }
    let fighting = target
        .entity
        .filter(|_| target.attacking)
        .and_then(|e| creatures.get(e).ok())
        .is_some_and(|(_, _, c)| c.alive());
    if fighting {
        return;
    }
    // Foes already on the hero come first: fight the nearest, whatever else was in hand.
    if hunted {
        let chaser = creatures
            .iter()
            .filter(|(_, _, c)| c.alive() && c.mode == Mode::Chase)
            .map(|(e, tf, _)| (e, flat(tf.translation - me.translation).length()))
            .min_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((e, d)) = chaser {
            if let Ok((_, _, c)) = creatures.get(e) {
                bot.say(format!("fights {} {} at {d:.0} yd on it", c.name, c.level));
            }
            bot.route = None;
            target.engage(e);
            order.0 = None;
            return;
        }
    }

    // Loot what lies near through the stock loot window: open it, look, then take everything
    // with the window's own requests and close it (timed in game seconds so speed does not drift).
    if loot_window(&mut bot, &looting, &mut requests, &mut shots, now, game_now) {
        return;
    }
    if looting.walk_to.is_some() {
        return;
    }
    check_loot_leftover(&mut bot, &corpses, game_now);

    // A pack nearly full or blocked on space goes to the nearest vendor: sell junk (grey items,
    // food/drink, pouches, non-recipe trade goods, obsolete gear) and, when still tight, surplus
    // trade goods/consumables beyond what open quests, repairs and kept potions need.
    let free = free_pack_slots(&purse.inv);
    let ready_needs_room = quests
        .active()
        .any(|q| quests.ready(q, &skills) && q.reward.items.len() as u32 > quests.pack_room);
    let need_room = free == 0 || bot.need_room || ready_needs_room;
    let no_worn = std::collections::HashSet::new();
    let to_sell = if need_room {
        make_room_sales(&MakeRoomCx {
            inv: &purse.inv,
            zone: &zone,
            quests: &quests,
            skills: &skills,
            tables: tables.as_deref(),
            known: None,
            crafted: &[],
            worn_ever: &no_worn,
            urgent: true,
        })
    } else {
        sellable_junk(&purse.inv, &zone)
            .into_iter()
            .filter_map(|g| {
                let (_, st) = purse.inv.items().find(|(_, s)| s.guid == g)?;
                let d = zone.item(st.entry)?;
                Some((g, 0u8, d.sell_price.saturating_mul(st.count)))
            })
            .collect()
    };
    // Worn gear half gone (or broken) wants an armorer.
    let worn_out = purse.inv.equipped().any(|(_, st)| {
        zone.item(st.entry)
            .is_some_and(|d| d.max_durability > 0 && st.lost * 2 >= d.max_durability)
    });
    if !shop.is_open() {
        bot.repair_asked = false;
        bot.sell_asked = None;
    }
    // What mending everything worn or carried costs now.
    let bill: u32 = super::durability::to_mend(&purse.inv, 0)
        .iter()
        .map(|(_, st)| super::durability::cost(tables.as_deref(), &zone, st))
        .sum();
    // A repair trip needs the purse to cover the bill, or junk to sell for it; a vendor refuses
    // a bill the purse cannot pay, so a broke hero would walk back and forth for nothing.
    let repair_trip = wants_repair_trip(worn_out, bill, purse.money, !to_sell.is_empty());
    if shop.is_open() {
        // Opening: the stock goes out next frame.
        if shop.guid().is_none() {
            return;
        }
        // Junk / surplus first, so room is made and the bill is paid from what it fetches.
        if bot.sell_asked.is_none() && !to_sell.is_empty() {
            if free <= BOT_SELL_AT || need_room {
                bot.make_room_trips += 1;
                bot.vendor_sell_trips += 1;
                info!(
                    "bot: make-room trip #{} completed (free_slots={free}, selling {})",
                    bot.make_room_trips,
                    to_sell.len()
                );
            }
            bot.say(format!("sells {} junk", to_sell.len()));
            if let Some(vendor) = shop.guid() {
                for &(g, count, _) in &to_sell {
                    sales.0.push(ClientCommand::SellItem {
                        vendor,
                        item_guid: g,
                        count,
                    });
                }
            }
            bot.sell_asked = Some(game_now);
            return;
        }
        if let Some(at) = bot.sell_asked {
            if game_now - at < 0.5 {
                return;
            }
            bot.note_room_made();
        }
        let repairs = shop
            .npc()
            .and_then(|n| zone.vendor(n))
            .is_some_and(|v| v.repair);
        if repairs && bill > 0 && !bot.repair_asked {
            bot.repair_asked = true;
            if bill > purse.money {
                bot.say(format!(
                    "cannot pay the repair bill ({} of {})",
                    super::loot::coins(purse.money),
                    super::loot::coins(bill)
                ));
            } else {
                bot.say(format!(
                    "repairs (bill {}, purse {})",
                    super::loot::coins(bill),
                    super::loot::coins(purse.money)
                ));
                if let Some(vendor) = shop.guid() {
                    sales.0.push(ClientCommand::RepairItem {
                        vendor,
                        item_guid: 0,
                    });
                }
            }
            return;
        }
    } else if ((free <= BOT_SELL_AT || need_room) && !to_sell.is_empty()) || repair_trip {
        let vendor = npcs
            .iter()
            .filter(|(_, n, _)| {
                zone.vendor(n.entry)
                    .is_some_and(|v| v.repair || !repair_trip)
                    && dialog::options(&quests, &skills, n.entry).is_empty()
            })
            .map(|(e, _, tf)| (e, flat(tf.translation - me.translation).length()))
            .min_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((e, _)) = vendor {
            bot.say(if repair_trip {
                "takes its worn gear to an armorer".into()
            } else {
                "takes its junk to a vendor".into()
            });
            talk.0 = Some(e);
            return;
        }
    }
    let corpse = corpses
        .iter()
        .filter(|(e, _)| !bot.is_corpse_skipped(*e, game_now))
        .map(|(e, tf)| (e, flat(tf.translation - me.translation).length()))
        .filter(|(_, d)| *d < BOT_LOOT_RANGE)
        .min_by(|a, b| a.1.total_cmp(&b.1));
    if let Some((e, _)) = corpse {
        bot.loot_target = Some(e);
        looting.go(e, false);
        return;
    }

    let person = |entry: u32| {
        npcs.iter()
            .find(|(_, n, _)| n.entry == entry)
            .map(|(e, ..)| e)
    };
    // Hand in what is ready.
    let ready = quests
        .active()
        .find(|q| quests.ready(q, &skills))
        .map(|q| (q.ender, q.title.clone()));
    if let Some((ender, title)) = ready {
        if let Some(e) = person(ender) {
            bot.say(format!("hands in {title}"));
            talk.0 = Some(e);
            return;
        }
    }
    // Take what is offered.
    let offer = quests
        .book
        .quest
        .iter()
        .find(|q| quests.available(q) && !skipped.contains(&q.id) && person(q.giver).is_some())
        .map(|q| (q.giver, q.title.clone()));
    if let Some((giver, title)) = offer {
        if let Some(e) = person(giver) {
            bot.say(format!("goes to take {title}"));
            talk.0 = Some(e);
            return;
        }
    }
    // Work on the first objective still open.
    let mut want: Option<Vec<u32>> = None;
    let mut doing = String::new();
    'quests: for q in quests.active() {
        for (i, o) in q.objective.iter().enumerate() {
            let have = quests.have(q, i, &skills);
            if have >= o.need() {
                continue;
            }
            want = Some(o.foes().to_vec());
            doing = format!("works on {}: {}", q.title, o.describe(have));
            break 'quests;
        }
    }
    let Some(foes) = want else { return };
    bot.say(doing);
    // A kit swap waits for the hero to be out of combat: take no new foe until it has.
    if state.kit.id != want_kit {
        bot.say(format!("waits to swap kit to {want_kit}"));
        return;
    }
    // A pull walk under way: on to its next waypoint, then the fight.
    if let Some(route) = bot.route.as_mut() {
        let here = xz(me.translation);
        let foe_ok = creatures
            .get(route.foe)
            .is_ok_and(|(_, _, c)| c.alive() && c.mode != Mode::Chase);
        let strayed = dist_to_segment(here, route.from, xz(route.points[route.next])) > ROUTE_STRAY;
        if !foe_ok || strayed || game_now - route.since > ROUTE_LIMIT_S {
            bot.route = None;
            order.0 = None;
        } else if flat(route.points[route.next] - me.translation).length() <= WAYPOINT_NEAR {
            route.from = xz(route.points[route.next]);
            route.next += 1;
            if route.next >= route.points.len() {
                let foe = route.foe;
                bot.route = None;
                target.engage(foe);
                order.0 = None;
            } else {
                order.0 = Some(route.points[route.next]);
                target.attacking = false;
            }
            return;
        } else {
            order.0 = Some(route.points[route.next]);
            target.attacking = false;
            return;
        }
    }
    let hero_level = skills.combat_level();
    let wanted_foes: Vec<(Entity, f32)> = creatures
        .iter()
        .filter(|(_, _, c)| {
            c.alive() && c.mode != Mode::Chase && (foes.is_empty() || foes.contains(&c.entry))
        })
        .map(|(e, tf, _)| (e, flat(tf.translation - me.translation).length()))
        .collect();
    // For a crowd, a small cluster (enough for the objective, not a lethal mob pile) as it is;
    // otherwise one foe at a time, pulled clear of the rest.
    let (pick, pull) = if let Some(need) = crowd {
        let pick = wanted_foes
            .iter()
            .map(|&(e, d)| {
                let at = creatures
                    .get(e)
                    .map_or(Vec3::ZERO, |(_, tf, _)| tf.translation);
                let nearby = creatures
                    .iter()
                    .filter(|(_, o, c)| c.alive() && flat(o.translation - at).length() < 9.0)
                    .count() as u32;
                let score = if nearby >= need && nearby <= need + 1 {
                    d - 50.0
                } else if nearby >= need {
                    d - 20.0 + (nearby - need) as f32 * 15.0
                } else {
                    d
                };
                (e, score)
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(e, _)| e);
        (pick, None)
    } else {
        let mut near = wanted_foes;
        near.sort_by(|a, b| a.1.total_cmp(&b.1));
        near.truncate(PULL_CANDIDATES);
        let threats: Vec<(Entity, Threat)> = creatures
            .iter()
            .filter(|(_, _, c)| c.alive())
            .filter_map(|(e, _, c)| threat_of(&zone, c, hero_level).map(|t| (e, t)))
            .collect();
        let here = xz(me.translation);
        let mut plans: Vec<(Entity, Pull)> = near
            .iter()
            .filter_map(|&(e, _)| {
                let (_, tf, c) = creatures.get(e).ok()?;
                let at = xz(tf.translation);
                // Only the foes near the walk and the fight can chain it.
                let others: Vec<Threat> = threats
                    .iter()
                    .filter(|(o, t)| *o != e && dist_to_segment(t.at, here, at) < 45.0)
                    .map(|(_, t)| *t)
                    .collect();
                let aggro = super::creatures::aggro_radius(hero_level, c.level);
                Some((e, plan_pull(here, at, c.radius, aggro, &others)))
            })
            .collect();
        let best = |plans: &mut Vec<(Entity, Pull)>| {
            plans.sort_by(|a, b| {
                (a.1.depth, a.1.len)
                    .partial_cmp(&(b.1.depth, b.1.len))
                    .unwrap_or(std::cmp::Ordering::Equal)
            });
            plans.first().cloned()
        };
        let chosen = best(&mut plans);
        match chosen {
            Some((_, p)) if p.depth > 0.0 && p.roams && bot.pull_wait < PULL_WAIT_S => {
                // Every pull would chain, but a stroller is the cause: give it a moment.
                bot.pull_wait += dt;
                bot.say("waits for a clear pull".into());
                return;
            }
            Some((e, p)) => (Some(e), Some(p)),
            None => (None, None),
        }
    };
    if let Some(e) = pick {
        let Ok((_, _, c)) = creatures.get(e) else {
            return;
        };
        let named = is_named_or_elite(&zone, c);
        // A foe is pulled with health to spare; a named or elite one, or a crowd, with more.
        let pull_hp = if named || crowd.is_some() {
            BOSS_PULL_HP
        } else {
            PULL_HP
        };
        if state.hp < state.max_hp * pull_hp {
            bot.resting = true;
            return;
        }
        if named && !shop.is_open() {
            try_drink_elixir(
                &c.name,
                &state,
                &purse.inv,
                &cooldowns,
                &mut use_reqs,
                &mut bot,
            );
        }
        bot.pull_wait = 0.0;
        order.0 = None;
        match pull {
            Some(p) if !p.path.is_empty() => {
                info!(
                    "bot: pulls {} {} at ({:.0},{:.0}) from {} waypoint(s) ending ({:.0},{:.0}), {:.0} yd, {}",
                    c.name,
                    c.level,
                    c.home.x,
                    c.home.z,
                    p.path.len(),
                    p.path.last().map_or(0.0, |w| w.x),
                    p.path.last().map_or(0.0, |w| w.y),
                    p.len,
                    if p.depth > 0.0 {
                        format!("chained {:.1} yd deep", p.depth)
                    } else {
                        "clear".to_string()
                    }
                );
                let y = me.translation.y;
                let points: Vec<Vec3> = p.path.iter().map(|w| Vec3::new(w.x, y, w.y)).collect();
                order.0 = Some(points[0]);
                target.attacking = false;
                bot.route = Some(Route {
                    foe: e,
                    points,
                    next: 0,
                    from: xz(me.translation),
                    since: game_now,
                });
            }
            Some(p) => {
                info!(
                    "bot: pulls {} {} from here, {}",
                    c.name,
                    c.level,
                    if p.depth > 0.0 {
                        format!("chained {:.1} yd deep", p.depth)
                    } else {
                        "clear".to_string()
                    }
                );
                target.engage(e);
            }
            None => target.engage(e),
        }
    }
}

fn describe(a: &Action) -> String {
    match a {
        Action::Show(p) => format!("{p:?}"),
        Action::Accept(id) => format!("Accept {id}"),
        Action::Complete(id) => format!("Complete {id}"),
        Action::Trade => "Browse goods".into(),
        Action::Close => "Goodbye".into(),
    }
}

/// Stands the hero beside each quest person in turn and takes a picture.
#[allow(clippy::too_many_arguments)]
fn tour(
    real: Res<Time<Real>>,
    loading: Res<benilla_app::host::LoadingScreen>,
    world: WorldPoint,
    quests: Res<Quests>,
    mut shots: ResMut<Shots>,
    mut step: Local<Option<(usize, f32)>>,
    mut hero: Query<&mut Transform, With<Hero>>,
    npcs: Query<(&Transform, &Npc), Without<Hero>>,
    mut exit: MessageWriter<AppExit>,
) {
    if loading.covering() {
        return;
    }
    let now = real.elapsed_secs();
    let mut people: Vec<u32> = quests.book.quest_npcs().collect();
    people.sort_unstable();
    people.dedup();
    let (i, since) = step.get_or_insert((0, now + 4.0));
    if now < *since {
        return;
    }
    let Some(&entry) = people.get(*i) else {
        exit.write(AppExit::Success);
        return;
    };
    let Some((tf, npc)) = npcs.iter().find(|(_, n)| n.entry == entry) else {
        if now > *since + 8.0 {
            warn!("tour: {entry} not spawned");
            *i += 1;
            *since = now;
        }
        return;
    };
    let Ok(mut me) = hero.single_mut() else {
        return;
    };
    let spot = tf.translation + Vec3::new(3.0, 0.0, 3.0);
    if flat(me.translation - spot).length() > 0.5 {
        me.translation = spot;
        *since = now;
        return;
    }
    if now - *since < 4.0 {
        return;
    }
    let feet = tf.translation;
    info!(
        "tour: {} ({entry}) at wow [{:.1}, {:.1}, {:.2}]: indoors={} terrain={:?}",
        npc.name,
        -feet.z,
        -feet.x,
        feet.y,
        world.indoors_at(feet),
        world.terrain_height_under(feet),
    );
    shots.ask(now, 0.0, &format!("tour-{entry}"));
    *i += 1;
    *since = now + 1.0;
}

fn shoot_and_exit(
    time: Res<Time<Real>>,
    mut commands: Commands,
    mut fired_at: Local<Option<f32>>,
    mut exit: MessageWriter<AppExit>,
) {
    let at = env_f32("HEARTHMOOR_SHOT_AT").unwrap_or(30.0);
    match *fired_at {
        None if time.elapsed_secs() >= at => {
            let path = std::env::var("HEARTHMOOR_SHOT").unwrap_or_default();
            info!("hearthmoor: writing {path}");
            commands
                .spawn(Screenshot::primary_window())
                .observe(save_to_disk(path));
            *fired_at = Some(time.elapsed_secs());
        }
        Some(t) if time.elapsed_secs() >= t + 2.0 => {
            exit.write(AppExit::Success);
        }
        _ => {}
    }
}

// ---- The craft bot: HEARTHMOOR_AUTOCRAFT mines, smelts, smiths, wears and sells. ----

/// Ore and bars in the pack worth a walk to the stations from afar.
const CRAFT_BATCH: u32 = 8;
/// Ore and bars worth smelting and smithing when the hero is already near the stations.
const CRAFT_NEAR_BATCH: u32 = 2;
/// Yards from a station that count as near it.
const STATION_NEAR: f32 = 45.0;
/// How far, yards, the bot leaves its quest for a node, and how far it looks when it has no quest.
const MINE_REACH_QUEST: f32 = 45.0;
const MINE_REACH_ALONE: f32 = 400.0;
/// Spare pieces in the pack that are worth a trip to a vendor.
const SPARE_SELL_AT: usize = 4;
/// Free pack slots at or under which any spare piece is sold.
const PACK_TIGHT: usize = 1;
/// Minimum free backpack slots aimed for when selling surplus items to make room.
const MAKE_ROOM_TARGET_FREE: usize = 2;
/// Game seconds a refused craft or failed purchase backs off before retrying (cleared on a sale).
const CRAFT_REFUSE_BACKOFF_S: f32 = 15.0;
/// Game seconds a failed vendor trip backs off before retrying.
const SELL_ABORT_BACKOFF_S: f32 = 10.0;
/// Game seconds an unlootable corpse (pack full) is skipped before retrying (cleared on a sale).
const SKIP_CORPSE_S: f32 = 120.0;
/// Game seconds `autocraft` yields to a combat quest transit after a vendor/station detour (reset
/// immediately when any quest objective makes progress), preventing stray aggro from ping-ponging
/// the hero back to the Abbey stations before reaching distant quest mobs.
const DETOUR_COOLDOWN_S: f32 = 45.0;
/// Game seconds an errand may take before the bot gives it up.
const ERRAND_LIMIT_S: f32 = 60.0;
/// Game seconds a node the bot gave up on stays off its list (shorter when a mob chased it).
const SKIP_VEIN_S: f32 = 90.0;
const SKIP_AGGRO_S: f32 = 20.0;
/// How far, yards, the bot goes for a herb a taken quest's deliver goal is still short of.
const OWED_REACH: f32 = 120.0;
/// Yards around a gathering node within which live creatures count as guarding it.
const NODE_GUARD_RADIUS: f32 = 10.0;
/// Minimum healing potions kept in the pack before preferring elixirs (and never sold below).
const KEEP_HEAL_POTIONS: u32 = 2;
/// Minimum of each elixir kept in the pack for named/elite fights (and never sold below).
const KEEP_ELIXIRS: u32 = 1;
/// The skill level pairs the bot reports reaching, in the order the CSV lists them.
const MILESTONES: [(Skill, u32); 8] = [
    (Skill::Mining, 5),
    (Skill::Mining, 10),
    (Skill::Blacksmithing, 5),
    (Skill::Blacksmithing, 10),
    (Skill::Herbalism, 5),
    (Skill::Herbalism, 10),
    (Skill::Alchemy, 5),
    (Skill::Alchemy, 10),
];

/// What the craft bot does next, by priority.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CraftStep {
    /// Walk to a vendor that stocks the pick and buy one.
    BuyPick,
    /// Alone and short of the pick's price: fight and loot for the copper.
    Earn,
    /// Brew potions or elixirs anywhere (no station needed).
    Brew,
    /// Walk to a vendor that stocks Empty Vials (Brother Danil) and buy a stack.
    BuyVials,
    /// Walk to a vendor and sell the spare pieces and junk.
    Sell,
    /// Smith the best recipe at the Anvil.
    Smith,
    /// Mend the worn gear at the Anvil with bars (after a death), when the bars and the skill allow.
    Repair,
    /// Smelt ore at the Forge.
    Smelt,
    /// Gather the nearest usable node (vein or herb).
    Gather,
    /// Nothing worth leaving the quest for.
    Idle,
}

/// What the choice of a [`CraftStep`] reads, apart from the world.
#[derive(Clone, Debug, Default)]
struct CraftView {
    /// The quest bot is playing, so copper comes from its quests and the bot does not hunt.
    quest_mode: bool,
    has_pick: bool,
    money: u32,
    /// Copper the pick costs at the vendor.
    pick_price: u32,
    /// A vendor with the pick in stock and nothing else to say stands in the zone.
    pick_vendor: bool,
    /// Empty Vials currently in the pack.
    vials: u32,
    /// Copper one lot of Empty Vials costs at the vendor.
    vial_price: u32,
    /// A vendor with Empty Vials in stock and nothing else to say stands in the zone.
    vial_vendor: bool,
    /// How many Alchemy brews the pack's current herbs can make (ignoring Empty Vials).
    herbs_for_brews: u32,
    /// An Alchemy recipe the current herbs, vials, level and pack space allow right now.
    brewable: bool,
    /// Any such vendor buys (and Sell is not backed off).
    vendor: bool,
    /// Spare pieces, junk, and (when full/tight) surplus items a vendor pays for, and what it pays.
    spare_count: usize,
    spare_value: u32,
    /// Pack space was refused (craft/loot/turn-in) or pack is full: make room before crafting.
    need_room: bool,
    ore: u32,
    bars: u32,
    /// Smelting cannot run right now (no pack room for the bar, or recently refused and backed off).
    smelt_blocked: bool,
    /// A recipe the bars, level and pack room allow (and Smith is not backed off).
    smithable: bool,
    /// A taken quest's craft goal wants a Blacksmithing recipe the pack and the level allow now.
    quest_smith: bool,
    /// A taken quest's deliver goal wants more Copper Bars than the pack holds, and ore can smelt.
    quest_smelt: bool,
    /// Worn gear needs mending and the bars and the Blacksmithing level allow it at the Anvil.
    repairable: bool,
    free_slots: usize,
    /// The zone has a Forge and an Anvil.
    stations: bool,
    near_stations: bool,
    /// A Mining vein within the bot's reach, not given up on.
    vein_in_reach: bool,
    /// A wild herb within the bot's reach, not given up on (needs no tool).
    herb_in_reach: bool,
}

/// The next thing for the bot to do, by priority: Anvil repairs first (they only consume bars),
/// then making room at a vendor when the pack is full or a space refusal occurred, then a pick
/// (gathering herbs along the quest path while waiting to afford it), then brewing anywhere once
/// reagents and vials are in hand, then selling spares, then buying Empty Vials when herbs await
/// brewing, then the stations once the load is worth the walk (or the hero stands by them), then
/// the nearest vein or herb.
fn choose_step(v: &CraftView) -> CraftStep {
    if v.stations && v.repairable {
        return CraftStep::Repair;
    }
    if v.vendor && v.spare_count > 0 && (v.free_slots == 0 || v.need_room) {
        return CraftStep::Sell;
    }
    if !v.has_pick {
        if v.pick_vendor && v.money >= v.pick_price && v.free_slots > 0 {
            return CraftStep::BuyPick;
        }
        if v.pick_vendor && v.spare_count > 0 && v.money + v.spare_value >= v.pick_price {
            return CraftStep::Sell;
        }
        if !v.quest_mode {
            return CraftStep::Earn;
        }
        if v.brewable {
            return CraftStep::Brew;
        }
        return if v.herb_in_reach && v.free_slots > 0 {
            CraftStep::Gather
        } else {
            CraftStep::Idle
        };
    }
    if v.brewable {
        return CraftStep::Brew;
    }
    // What a taken quest asks for comes before the stations' usual batch.
    if v.stations && v.quest_smith {
        return CraftStep::Smith;
    }
    if v.stations && v.quest_smelt && !v.smelt_blocked {
        return CraftStep::Smelt;
    }
    if v.vendor
        && v.spare_count > 0
        && (v.spare_count >= SPARE_SELL_AT || v.free_slots <= PACK_TIGHT)
    {
        return CraftStep::Sell;
    }
    if v.vial_vendor && v.herbs_for_brews > 0 && v.vials == 0 && v.free_slots > 0 {
        if v.money >= v.vial_price {
            return CraftStep::BuyVials;
        }
        if v.vendor && v.spare_count > 0 && v.money + v.spare_value >= v.vial_price {
            return CraftStep::Sell;
        }
    }
    let load = v.ore + v.bars;
    let worth =
        load >= if v.near_stations {
            CRAFT_NEAR_BATCH
        } else {
            CRAFT_BATCH
        } || (load > 0 && (v.free_slots <= PACK_TIGHT || (!v.vein_in_reach && !v.herb_in_reach)));
    if v.stations && worth {
        if v.ore > 0 && !v.smelt_blocked {
            return CraftStep::Smelt;
        }
        if v.smithable {
            return CraftStep::Smith;
        }
    }
    if (v.vein_in_reach || v.herb_in_reach) && v.free_slots > 0 {
        return CraftStep::Gather;
    }
    CraftStep::Idle
}

/// Copper Bars a recipe eats.
fn bars_needed(r: &RecipeDef) -> u32 {
    r.inputs
        .iter()
        .filter(|i| i.item == "copper_bar")
        .map(|i| i.count)
        .sum()
}

/// The pack as the craft bot may spend it: what taken quests will take at their turn-in (a
/// deliver goal's bars or herbs) is held back, so the bot neither smiths the bars away nor brews
/// the herbs.
fn spendable(inv: &Inventory, quests: &Quests) -> Inventory {
    let mut free = inv.clone();
    for (entry, count) in quests.deliveries() {
        craft::consume_from_pack(&mut free, entry, count);
    }
    free
}

/// The recipe of `skill` a taken quest's craft goal still wants, when `spend` holds its reagents
/// and `real_inv` has pack room for its output: made ahead of the XP-best pick so the goal fills.
#[allow(clippy::too_many_arguments)]
fn quest_recipe<'a>(
    book: &'a RecipeBook,
    quests: &Quests,
    known: &KnownRecipes,
    skills: &Skills,
    spend: &Inventory,
    real_inv: &Inventory,
    defs: &[super::data::ItemDef],
    skill: Skill,
) -> Option<&'a RecipeDef> {
    let count_in_inv = |k: &str| {
        book.item_entry(k)
            .map_or(0, |e| craft::pack_count(spend, e))
    };
    quests
        .open_crafts(skills)
        .into_iter()
        .filter_map(|key| book.recipe(key))
        .filter(|r| r.skill == skill.key())
        .find(|r| {
            craft::can_craft(
                r,
                known.knows(&r.key),
                skills.level(skill),
                r.station,
                count_in_inv,
                craft::has_pack_room(book, r, real_inv, defs),
            )
            .is_ok()
        })
}

/// The Blacksmithing recipe to smith from `spend` (checking pack room against `real_inv`): a
/// quest's, else [`best_smith_fitting`] on its bars.
fn smith_pick<'a>(
    book: &'a RecipeBook,
    quests: &Quests,
    known: &KnownRecipes,
    skills: &Skills,
    spend: &Inventory,
    real_inv: &Inventory,
    defs: &[super::data::ItemDef],
) -> Option<&'a RecipeDef> {
    quest_recipe(
        book,
        quests,
        known,
        skills,
        spend,
        real_inv,
        defs,
        Skill::Blacksmithing,
    )
    .or_else(|| {
        let bars = book
            .item_entry("copper_bar")
            .map_or(0, |b| spend.count_of(b));
        best_smith_fitting(book, known, skills.level(Skill::Blacksmithing), bars, |r| {
            craft::has_pack_room(book, r, real_inv, defs)
        })
    })
}

/// The Alchemy recipe to brew from `spend` (checking pack room against `real_inv`): a quest's,
/// else [`best_brew_for_pack`].
fn brew_pick<'a>(
    book: &'a RecipeBook,
    quests: &Quests,
    known: &KnownRecipes,
    skills: &Skills,
    spend: &Inventory,
    real_inv: &Inventory,
    defs: &[super::data::ItemDef],
) -> Option<&'a RecipeDef> {
    quest_recipe(
        book,
        quests,
        known,
        skills,
        spend,
        real_inv,
        defs,
        Skill::Alchemy,
    )
    .or_else(|| {
        best_brew_for_pack(
            book,
            known,
            skills.level(Skill::Alchemy),
            spend,
            real_inv,
            defs,
        )
    })
}

/// The Blacksmithing recipe to smith with `bars` at `level`: the best XP per bar among those known,
/// open at the level and paid for by the bars (the higher level on a tie).
fn best_smith<'a>(
    book: &'a RecipeBook,
    known: &KnownRecipes,
    level: u32,
    bars: u32,
) -> Option<&'a RecipeDef> {
    best_smith_fitting(book, known, level, bars, |_| true)
}

/// Like [`best_smith`], keeping only recipes for which `fits` returns `true` (pack room check).
fn best_smith_fitting<'a>(
    book: &'a RecipeBook,
    known: &KnownRecipes,
    level: u32,
    bars: u32,
    fits: impl Fn(&RecipeDef) -> bool,
) -> Option<&'a RecipeDef> {
    let per_bar = |r: &RecipeDef| r.xp / bars_needed(r).max(1) as f32;
    book.recipe
        .iter()
        .filter(|r| {
            r.skill == "blacksmithing"
                && r.station == Some(craft::StationKind::Anvil)
                && known.knows(&r.key)
                && r.level <= level
                && (1..=bars).contains(&bars_needed(r))
                && r.inputs.iter().all(|i| i.item == "copper_bar")
                && fits(r)
        })
        .max_by(|a, b| {
            per_bar(a)
                .total_cmp(&per_bar(b))
                .then(a.level.cmp(&b.level))
        })
}

/// Whether `r` outputs a healing consumable (e.g. Minor Healing Potion).
fn is_healing_recipe(book: &RecipeBook, r: &RecipeDef) -> bool {
    book.item_entry(&r.output.item)
        .and_then(|e| super::consume::book().by_client_item(e))
        .is_some_and(|c| matches!(c.effect, super::consume::ConsumableEffect::Heal { .. }))
}

/// Total healing potions currently carried in the backpack.
fn heal_potions_in_pack(inv: &Inventory) -> u32 {
    let catalog = super::consume::book();
    inv.items()
        .filter(|(slot, _)| *slot >= PACK_FIRST)
        .filter(|(_, st)| {
            catalog
                .by_client_item(st.entry)
                .is_some_and(|c| matches!(c.effect, super::consume::ConsumableEffect::Heal { .. }))
        })
        .map(|(_, st)| st.count)
        .sum()
}

/// Total elixirs (any buff consumable) currently carried in the backpack.
fn elixirs_in_pack(inv: &Inventory) -> u32 {
    let catalog = super::consume::book();
    inv.items()
        .filter(|(slot, _)| *slot >= PACK_FIRST)
        .filter(|(_, st)| {
            catalog
                .by_client_item(st.entry)
                .is_some_and(|c| matches!(c.effect, super::consume::ConsumableEffect::Buff { .. }))
        })
        .map(|(_, st)| st.count)
        .sum()
}

/// How many Silverleaf a recipe eats (the shared reagent across starter alchemy recipes).
fn silverleaf_cost(r: &RecipeDef) -> u32 {
    r.inputs
        .iter()
        .filter(|i| i.item == "silverleaf")
        .map(|i| i.count)
        .sum()
}

/// The best station-less Alchemy recipe craftable right now: healing potions first until the pack
/// holds [`KEEP_HEAL_POTIONS`], then single-Silverleaf elixirs (e.g. Lion's Strength), then one
/// backup elixir if none is carried yet, then extra healing potions, and double-Silverleaf elixirs
/// last so scarce Silverleaf is not spent twice when Peacebloom or Earthroot can pair with it.
#[cfg(test)]
fn best_brew<'a>(
    book: &'a RecipeBook,
    known: &KnownRecipes,
    level: u32,
    inv: &Inventory,
    defs: &[super::data::ItemDef],
) -> Option<&'a RecipeDef> {
    best_brew_for_pack(book, known, level, inv, inv, defs)
}

/// Like [`best_brew`], checking reagent counts in `spend` and pack room against `real_inv`.
fn best_brew_for_pack<'a>(
    book: &'a RecipeBook,
    known: &KnownRecipes,
    level: u32,
    spend: &Inventory,
    real_inv: &Inventory,
    defs: &[super::data::ItemDef],
) -> Option<&'a RecipeDef> {
    let need_heal = heal_potions_in_pack(real_inv) < KEEP_HEAL_POTIONS;
    let need_any_elixir = elixirs_in_pack(real_inv) == 0;
    let count_in_inv = |k: &str| {
        book.item_entry(k)
            .map_or(0, |e| craft::pack_count(spend, e))
    };
    let tier = |r: &RecipeDef| -> u8 {
        let heal = is_healing_recipe(book, r);
        if need_heal {
            if heal {
                4
            } else if silverleaf_cost(r) <= 1 {
                3
            } else {
                1
            }
        } else if !heal && silverleaf_cost(r) <= 1 {
            4
        } else if !heal && need_any_elixir {
            3
        } else if heal {
            2
        } else {
            1
        }
    };
    book.recipe
        .iter()
        .filter(|r| {
            r.skill == "alchemy"
                && r.station.is_none()
                && known.knows(&r.key)
                && r.level <= level
                && craft::can_craft(
                    r,
                    true,
                    level,
                    None,
                    count_in_inv,
                    craft::has_pack_room(book, r, real_inv, defs),
                )
                .is_ok()
        })
        .max_by(|a, b| {
            tier(a)
                .cmp(&tier(b))
                .then(a.xp.total_cmp(&b.xp))
                .then(a.level.cmp(&b.level))
                .then(a.key.cmp(&b.key))
        })
}

/// How many station-less Alchemy brews the pack's current herbs can make (ignoring Empty Vials),
/// plus the total reagents (herbs and Empty Vials) those brews consume.
fn planned_brew_plan(
    book: &RecipeBook,
    known: &KnownRecipes,
    level: u32,
    inv: &Inventory,
) -> (u32, std::collections::BTreeMap<u32, u32>) {
    let mut herbs: std::collections::BTreeMap<&str, u32> = std::collections::BTreeMap::new();
    let mut recipes: Vec<&RecipeDef> = book
        .recipe
        .iter()
        .filter(|r| {
            r.skill == "alchemy" && r.station.is_none() && known.knows(&r.key) && r.level <= level
        })
        .collect();
    for r in &recipes {
        for input in &r.inputs {
            if input.item != "empty_vial" {
                herbs.entry(input.item.as_str()).or_insert_with(|| {
                    book.item_entry(&input.item)
                        .map_or(0, |e| craft::pack_count(inv, e))
                });
            }
        }
    }
    let mut heal_have = heal_potions_in_pack(inv);
    let mut count = 0;
    let mut used: std::collections::BTreeMap<u32, u32> = std::collections::BTreeMap::new();
    loop {
        let need_heal = heal_have < KEEP_HEAL_POTIONS;
        recipes.sort_by(|a, b| {
            let ta = if need_heal {
                u8::from(is_healing_recipe(book, a))
            } else {
                u8::from(!is_healing_recipe(book, a))
            };
            let tb = if need_heal {
                u8::from(is_healing_recipe(book, b))
            } else {
                u8::from(!is_healing_recipe(book, b))
            };
            tb.cmp(&ta)
                .then(b.xp.total_cmp(&a.xp))
                .then(b.level.cmp(&a.level))
        });
        let picked = recipes.iter().copied().find(|r| {
            r.inputs
                .iter()
                .filter(|i| i.item != "empty_vial")
                .all(|i| herbs.get(i.item.as_str()).copied().unwrap_or(0) >= i.count)
        });
        let Some(r) = picked else {
            break;
        };
        for input in &r.inputs {
            if let Some(entry) = book.item_entry(&input.item) {
                *used.entry(entry).or_default() += input.count;
            }
            if input.item != "empty_vial" {
                if let Some(have) = herbs.get_mut(input.item.as_str()) {
                    *have -= input.count;
                }
            }
        }
        if is_healing_recipe(book, r) {
            heal_have += r.output.count;
        }
        count += 1;
    }
    (count, used)
}

/// How many station-less Alchemy brews the pack's current herbs can make (ignoring Empty Vials).
fn brews_from_herbs(book: &RecipeBook, known: &KnownRecipes, level: u32, inv: &Inventory) -> u32 {
    planned_brew_plan(book, known, level, inv).0
}

/// Item entries the book's Blacksmithing recipes make.
fn crafted_entries(book: &RecipeBook) -> Vec<u32> {
    book.recipe
        .iter()
        .filter(|r| r.skill == "blacksmithing")
        .filter_map(|r| book.item_entry(&r.output.item))
        .collect()
}

/// The pack's spare items a vendor buys, as `(guid, sell_count, copper)`: everything
/// [`sellable_junk`] marks (grey junk, non-potion food/drink, pouches, non-recipe white trade
/// goods, outclassed white gear), crafted blacksmithing pieces beyond the one kept to wear (a
/// kind already worn, previously worn, or outclassed by worn gear keeps none), replaced gear
/// previously worn, healing potions beyond [`KEEP_HEAL_POTIONS`], and elixirs beyond
/// [`KEEP_ELIXIRS`] of each kind. `sell_count == 0` sells the whole stack.
fn spare_items(
    inv: &Inventory,
    zone: &Zone,
    crafted: &[u32],
    worn_ever: &std::collections::HashSet<u32>,
) -> Vec<(u64, u8, u32)> {
    let mut kept: std::collections::HashSet<u32> = inv
        .equipped()
        .map(|(_, st)| st.entry)
        .filter(|e| crafted.contains(e))
        .collect();
    let worn = kept.clone();
    let junk: std::collections::HashSet<u64> = sellable_junk(inv, zone).into_iter().collect();
    let catalog = super::consume::book();
    let mut kept_heal = 0u32;
    let mut kept_elixir: std::collections::HashMap<u32, u32> = std::collections::HashMap::new();
    let mut out = Vec::new();
    for (_, st) in inv.items().filter(|(slot, _)| *slot >= PACK_FIRST) {
        let Some(d) = zone.item(st.entry).filter(|d| d.sell_price > 0) else {
            continue;
        };
        if crafted.contains(&st.entry) {
            if worn.contains(&st.entry)
                || worn_ever.contains(&st.entry)
                || is_outclassed_gear(inv, zone, d)
                || !kept.insert(st.entry)
            {
                out.push((st.guid, 0, d.sell_price.saturating_mul(st.count)));
            }
        } else if let Some(c) = catalog.by_client_item(st.entry) {
            let keep = match c.effect {
                super::consume::ConsumableEffect::Heal { .. } => {
                    let rem = KEEP_HEAL_POTIONS.saturating_sub(kept_heal);
                    let take = st.count.min(rem);
                    kept_heal += take;
                    take
                }
                super::consume::ConsumableEffect::Buff { .. } => {
                    let already = kept_elixir.entry(st.entry).or_insert(0);
                    let rem = KEEP_ELIXIRS.saturating_sub(*already);
                    let take = st.count.min(rem);
                    *already += take;
                    take
                }
            };
            let sell_n = st.count.saturating_sub(keep);
            if sell_n > 0 {
                let count = if sell_n == st.count { 0 } else { sell_n as u8 };
                out.push((st.guid, count, d.sell_price.saturating_mul(sell_n)));
            }
        } else if junk.contains(&st.guid)
            || (d.inventory_type != 0
                && !(d.class == 2 && d.subclass == 14)
                && worn_ever.contains(&st.entry))
        {
            out.push((st.guid, 0, d.sell_price.saturating_mul(st.count)));
        }
    }
    out
}

/// Inputs to [`make_room_sales`]: pack, zone, quests, skills, repair tables, known recipes and
/// whether the pack is full or blocked on space.
struct MakeRoomCx<'a> {
    inv: &'a Inventory,
    zone: &'a Zone,
    quests: &'a Quests,
    skills: &'a Skills,
    tables: Option<&'a RepairTables>,
    known: Option<&'a KnownRecipes>,
    crafted: &'a [u32],
    worn_ever: &'a std::collections::HashSet<u32>,
    /// True when the pack is full or a craft/loot/turn-in was refused for space.
    urgent: bool,
}

/// Items to sell at a vendor, as `(guid, sell_count, copper)`: starts with [`spare_items`] (which
/// reuses [`sellable_junk`]), and when the pack is full or space-blocked (`urgent`) and those
/// sales still leave fewer than [`MAKE_ROOM_TARGET_FREE`] free slots, adds whole surplus stacks of
/// trade goods (and, if still 0 free slots, unworn non-tool gear) beyond what open quest
/// deliveries, open craft quests, Anvil repairs, kept potions/elixirs and planned crafts need.
/// Never destroys items and never sells tools, quest delivery items, repair bars, or kept potions.
fn make_room_sales(cx: &MakeRoomCx<'_>) -> Vec<(u64, u8, u32)> {
    let out = spare_items(cx.inv, cx.zone, cx.crafted, cx.worn_ever);
    let free_now = free_pack_slots(cx.inv);
    let projected_free = free_now + out.iter().filter(|&&(_, cnt, _)| cnt == 0).count();
    if (!cx.urgent && free_now > 0) || projected_free >= MAKE_ROOM_TARGET_FREE {
        return out;
    }

    let book = craft::book();
    let catalog = super::consume::book();

    // Minimum counts per item entry that must stay in the pack: open quest deliveries, open quest
    // craft objectives, Anvil repair bars, and Copper Ore needed to smelt any bar shortfall.
    let mut hard_keep: std::collections::BTreeMap<u32, u32> = std::collections::BTreeMap::new();
    for (entry, count) in cx.quests.deliveries() {
        *hard_keep.entry(entry).or_default() += count;
    }
    for q in cx.quests.active() {
        for (i, o) in q.objective.iter().enumerate() {
            if let Objective::Craft { recipe, count, .. } = o {
                let rem = count.saturating_sub(cx.quests.have(q, i, cx.skills));
                if rem > 0 {
                    if let Some(r) = book.recipe(recipe) {
                        for input in &r.inputs {
                            if let Some(e) = book.item_entry(&input.item) {
                                *hard_keep.entry(e).or_default() += input.count * rem;
                            }
                        }
                    }
                }
            }
        }
    }
    let rules = super::durability::rules();
    let repair_quotes = super::durability::quotes(rules, cx.tables, cx.zone, cx.inv);
    if !repair_quotes.is_empty() {
        if let Some(bar_entry) = book.item_entry(&rules.bar) {
            *hard_keep.entry(bar_entry).or_default() +=
                super::durability::batch_bars(rules, &repair_quotes);
        }
    }
    if let (Some(bar_entry), Some(ore_entry)) =
        (book.item_entry("copper_bar"), book.item_entry("copper_ore"))
    {
        let bars_need = hard_keep.get(&bar_entry).copied().unwrap_or(0);
        let bars_have = craft::pack_count(cx.inv, bar_entry);
        if bars_need > bars_have {
            *hard_keep.entry(ore_entry).or_default() += bars_need - bars_have;
        }
    }

    // Reagents needed for optional planned crafts right now (kept in Pass 2, relaxed in Pass 3).
    let mut planned_keep: std::collections::BTreeMap<u32, u32> = std::collections::BTreeMap::new();
    if let Some(known) = cx.known {
        let spend = spendable(cx.inv, cx.quests);
        let (_, brew_used) =
            planned_brew_plan(book, known, cx.skills.level(Skill::Alchemy), &spend);
        for (e, c) in brew_used {
            *planned_keep.entry(e).or_default() += c;
        }
        if let Some(bar_entry) = book.item_entry("copper_bar") {
            let spend_bars = craft::pack_count(&spend, bar_entry);
            if let Some(r) = best_smith(
                book,
                known,
                cx.skills.level(Skill::Blacksmithing),
                spend_bars,
            ) {
                *planned_keep.entry(bar_entry).or_default() += bars_needed(r);
            }
        }
        if let Some(ore_entry) = book.item_entry("copper_ore") {
            let spend_ore = craft::pack_count(&spend, ore_entry);
            let stack_cap = cx.zone.item(ore_entry).map_or(10, |d| d.stackable.max(1));
            if spend_ore > 0 {
                *planned_keep.entry(ore_entry).or_default() += spend_ore.min(stack_cap);
            }
        }
    }

    struct SurplusPicker {
        out: Vec<(u64, u8, u32)>,
        sold: std::collections::HashSet<u64>,
        rem_count: std::collections::BTreeMap<u32, u32>,
        stack_counts: std::collections::BTreeMap<u32, usize>,
        projected_free: usize,
    }
    impl SurplusPicker {
        fn try_sell(&mut self, guid: u64, entry: u32, count: u32, price: u32, min_keep: u32) {
            if self.sold.contains(&guid) {
                return;
            }
            let have = self.rem_count.get(&entry).copied().unwrap_or(0);
            if have.saturating_sub(count) < min_keep {
                return;
            }
            self.sold.insert(guid);
            if let Some(r) = self.rem_count.get_mut(&entry) {
                *r = r.saturating_sub(count);
            }
            if let Some(sc) = self.stack_counts.get_mut(&entry) {
                *sc = sc.saturating_sub(1);
            }
            self.out.push((guid, 0, price.saturating_mul(count)));
            self.projected_free += 1;
        }
    }

    let mut picker = SurplusPicker {
        sold: out.iter().map(|&(g, _, _)| g).collect(),
        out,
        rem_count: std::collections::BTreeMap::new(),
        stack_counts: std::collections::BTreeMap::new(),
        projected_free,
    };
    let mut candidates: Vec<(u64, u32, u32, u32, u32, u32, u32)> = Vec::new();
    // (guid, entry, count, sell_price, class, subclass, inventory_type)
    for (_, st) in cx.inv.items().filter(|(slot, _)| *slot >= PACK_FIRST) {
        if picker.sold.contains(&st.guid) {
            continue;
        }
        *picker.rem_count.entry(st.entry).or_default() += st.count;
        *picker.stack_counts.entry(st.entry).or_default() += 1;
        let Some(d) = cx.zone.item(st.entry).filter(|d| d.sell_price > 0) else {
            continue;
        };
        // Never sell tools (Mining Pick) or kept potions/elixirs.
        if (d.class == 2 && d.subclass == 14) || catalog.by_client_item(st.entry).is_some() {
            continue;
        }
        candidates.push((
            st.guid,
            st.entry,
            st.count,
            d.sell_price,
            d.class,
            d.subclass,
            d.inventory_type,
        ));
    }

    let vial_entry = book.item_entry("empty_vial").unwrap_or(0);
    let herb_entries: Vec<u32> = ["peacebloom", "silverleaf", "earthroot"]
        .into_iter()
        .filter_map(|k| book.item_entry(k))
        .collect();
    let is_recipe_item = |entry: u32| book.item_map.values().any(|&e| e == entry);

    // Pass 1: non-recipe trade goods of any quality (e.g. Small Lustrous Pearl).
    for &(guid, entry, count, price, class, _, _) in &candidates {
        if picker.projected_free >= MAKE_ROOM_TARGET_FREE {
            return picker.out;
        }
        if class == 7 && !is_recipe_item(entry) {
            let keep = hard_keep.get(&entry).copied().unwrap_or(0);
            picker.try_sell(guid, entry, count, price, keep);
        }
    }

    // Pass 2: surplus trade-good stacks beyond open quests, repairs, and planned crafts
    // (duplicate stacks first, then idle Empty Vials, then unpaired herbs, smallest stack first).
    let mut trade_cands: Vec<(u64, u32, u32, u32)> = candidates
        .iter()
        .filter(|c| c.4 == 7)
        .map(|&(g, e, n, p, ..)| (g, e, n, p))
        .collect();
    trade_cands.sort_by_key(|&(_, entry, count, _)| {
        let dup = picker.stack_counts.get(&entry).copied().unwrap_or(0) <= 1;
        let not_vial = entry != vial_entry;
        let not_herb = !herb_entries.contains(&entry);
        (dup, not_vial, not_herb, count, entry)
    });
    for &(guid, entry, count, price) in &trade_cands {
        if picker.projected_free >= MAKE_ROOM_TARGET_FREE {
            return picker.out;
        }
        let keep = hard_keep.get(&entry).copied().unwrap_or(0)
            + planned_keep.get(&entry).copied().unwrap_or(0);
        picker.try_sell(guid, entry, count, price, keep);
    }

    // Pass 3: still short of room — relax optional planned crafts, strictly keeping open quest
    // deliveries, open craft quests, and repair bars (vials first, then herbs, then ore/bars).
    trade_cands.sort_by_key(|&(_, entry, count, _)| {
        let not_vial = entry != vial_entry;
        let not_herb = !herb_entries.contains(&entry);
        (not_vial, not_herb, count, entry)
    });
    for &(guid, entry, count, price) in &trade_cands {
        if picker.projected_free >= MAKE_ROOM_TARGET_FREE {
            return picker.out;
        }
        let keep = hard_keep.get(&entry).copied().unwrap_or(0);
        picker.try_sell(guid, entry, count, price, keep);
    }

    // Pass 4: emergency — pack would still have 0 free slots; sell unworn non-tool gear in pack.
    if picker.projected_free == 0 {
        for &(guid, entry, count, price, _, _, inv_type) in &candidates {
            if picker.projected_free >= 1 {
                break;
            }
            if inv_type != 0 {
                let keep = hard_keep.get(&entry).copied().unwrap_or(0);
                picker.try_sell(guid, entry, count, price, keep);
            }
        }
    }

    picker.out
}

/// Whether the quest bot is between steps: nothing fought, looted, said, walked to, waited for or
/// rested for.
#[derive(Clone, Copy, Debug, Default)]
struct Calm {
    attacking: bool,
    talking: bool,
    window: bool,
    looting: bool,
    corpse: bool,
    hunted: bool,
    walking: bool,
    waiting: bool,
    resting: bool,
    hurt: bool,
}

impl Calm {
    fn idle(&self) -> bool {
        !(self.attacking
            || self.talking
            || self.window
            || self.looting
            || self.corpse
            || self.hunted
            || self.walking
            || self.waiting
            || self.resting
            || self.hurt)
    }
}

/// The skill levels the bot reports, each once.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Milestones {
    at: [Option<f64>; MILESTONES.len()],
}

impl Milestones {
    /// Records `clock` against each milestone `level_of` now meets; the indexes newly reached.
    fn observe(&mut self, clock: f64, level_of: impl Fn(Skill) -> u32) -> Vec<usize> {
        let mut reached = Vec::new();
        for (i, (skill, level)) in MILESTONES.iter().enumerate() {
            if self.at[i].is_none() && level_of(*skill) >= *level {
                self.at[i] = Some(clock);
                reached.push(i);
            }
        }
        reached
    }
}

/// What the craft bot did, for the log and the balance CSV.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct CraftReport {
    ore_mined: u32,
    veins_mined: u32,
    herbs_gathered: u32,
    bars_smelted: u32,
    items_crafted: u32,
    items_equipped: u32,
    potions_brewed: u32,
    potions_drunk: u32,
    pick_bought_s: Option<f64>,
    milestones: Milestones,
}

/// One errand: what it is, whom or what it is for, and its timers.
#[derive(Clone, Copy, Debug)]
struct Errand {
    step: CraftStep,
    /// The vein, the station or the vendor.
    target: Option<Entity>,
    /// The vendor's creature entry, for a purchase that needs one stock.
    npc: Option<u32>,
    since: f32,
    /// When the hero was last sent to the target.
    sent: f32,
    tries: u8,
    asked_buy: bool,
    /// Empty Vials carried before a `BuyVials` purchase, to detect when the buy lands.
    vials_before: u32,
    /// When the sales were asked for.
    asked_sell: Option<f32>,
    /// True when this `Sell` errand was triggered by pack pressure (`free <= PACK_TIGHT` or `need_room`).
    make_room: bool,
}

/// The craft bot's state.
#[derive(Resource, Default)]
pub(super) struct CraftBot {
    /// The quest bot is playing too.
    quest_mode: bool,
    /// Game seconds at which the run's clock started: the world loaded, the hero standing in it.
    start: Option<f64>,
    errand: Option<Errand>,
    report: CraftReport,
    /// Item entries the Blacksmithing recipes make, and the kinds of them worn so far.
    crafted: Vec<u32>,
    worn: std::collections::HashSet<u32>,
    /// All gear entries ever seen equipped on the hero, so replaced starter/quest gear sells.
    worn_ever: std::collections::HashSet<u32>,
    /// Veins given up on, until the game second.
    skip: Vec<(Entity, f32)>,
    /// Pack space was refused during a craft/purchase: make room before retrying.
    need_room: bool,
    /// Steps recently refused/failed, backed off until the game second (cleared after a sale).
    backoff: Vec<(CraftStep, f32)>,
    /// Until this game second, suppress non-urgent detours in quest mode while a combat quest is
    /// in transit (reset immediately when quest progress advances).
    detour_cooldown_until: f32,
    /// Snapshot of `(done_quests, active_objective_progress)` to detect quest progress.
    last_quest_progress: (usize, u32),
    /// No station stands in the zone: smelting and smithing are off.
    no_stations: bool,
    resting: bool,
    said: String,
}

impl CraftBot {
    fn new(quest_mode: bool) -> Self {
        Self {
            quest_mode,
            ..default()
        }
    }

    fn say(&mut self, what: String) {
        if self.said != what {
            info!("bot: craft: {what}");
            self.said = what;
        }
    }

    fn is_backed_off(&self, step: CraftStep, now: f32) -> bool {
        self.backoff
            .iter()
            .any(|(s, until)| *s == step && *until > now)
    }

    fn set_backoff(&mut self, step: CraftStep, until: f32) {
        if let Some((_, u)) = self.backoff.iter_mut().find(|(s, _)| *s == step) {
            *u = (*u).max(until);
        } else {
            self.backoff.push((step, until));
        }
    }

    fn clear_backoffs(&mut self) {
        self.backoff.clear();
    }
}

/// What the craft bot reads and drives.
#[derive(SystemParam)]
struct CraftCx<'w, 's> {
    time: Res<'w, Time>,
    loading: Res<'w, benilla_app::host::LoadingScreen>,
    zone: Res<'w, Zone>,
    skills: Res<'w, Skills>,
    known: Res<'w, KnownRecipes>,
    quests: Res<'w, Quests>,
    state: Res<'w, HeroState>,
    link: Option<Res<'w, OfflineLink>>,
    belongings: ResMut<'w, Belongings>,
    chronicle: ResMut<'w, Chronicle>,
    gather: ResMut<'w, Gathering>,
    panel: ResMut<'w, CraftPanel>,
    target: ResMut<'w, Target>,
    order: ResMut<'w, MoveOrder>,
    talk: ResMut<'w, TalkOrder>,
    dialog: ResMut<'w, Dialog>,
    looting: ResMut<'w, Looting>,
    loot_requests: ResMut<'w, LootRequests>,
    shop: Res<'w, Shop>,
    sales: ResMut<'w, VendorRequests>,
    cooldowns: Res<'w, super::consume::ConsumeCooldowns>,
    use_reqs: ResMut<'w, super::consume::ConsumeRequests>,
    craft_events: MessageWriter<'w, CraftEvent>,
    tables: Option<Res<'w, RepairTables>>,
    gather_events: MessageReader<'w, 's, GatherEvent>,
    hero: Query<'w, 's, (Entity, &'static Transform), With<Hero>>,
    nodes: Query<'w, 's, (Entity, &'static Transform, &'static GatherNode), Without<Hero>>,
    stations: Query<'w, 's, (Entity, &'static Transform, &'static CraftingStation), Without<Hero>>,
    npcs: Query<'w, 's, (Entity, &'static Npc, &'static Transform), Without<Hero>>,
    creatures: Query<'w, 's, (Entity, &'static Transform, &'static Creature), Without<Hero>>,
    corpses: Corpses<'w, 's>,
}

/// How an errand stands after its frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Progress {
    Active,
    Done,
    /// Given up, and why: whatever it was for stays as it was.
    Abort(&'static str),
}

/// The mining, smelting and smithing bot. Each frame it counts what the gathering swing brought,
/// reports skill milestones, and either carries on its errand or picks the next from
/// [`choose_step`]. With the quest bot it starts an errand only between that bot's steps and
/// holds the quest bot still while one runs; alone it also fights and loots for its first pick.
fn autocraft(
    mut cx: CraftCx,
    mut bot: ResMut<Bot>,
    mut craft: ResMut<CraftBot>,
    mut shots: ResMut<Shots>,
    real: Res<Time<Real>>,
) {
    let gathered: Vec<(String, u32)> = cx
        .gather_events
        .read()
        .map(|e| (e.skill.clone(), e.count))
        .collect();
    if cx.loading.covering() {
        return;
    }
    let Ok((_, hero_tf)) = cx.hero.single() else {
        return;
    };
    let me = hero_tf.translation;
    let game_now = cx.time.elapsed_secs();
    let clock_now = cx.time.elapsed_secs_f64();
    let clock = clock_now - *craft.start.get_or_insert(clock_now);
    for (skill, count) in &gathered {
        match skill.as_str() {
            "mining" => {
                craft.report.veins_mined += 1;
                craft.report.ore_mined += *count;
            }
            "herbalism" => {
                craft.report.herbs_gathered += *count;
            }
            _ => {}
        }
    }
    if craft.crafted.is_empty() {
        craft.crafted = crafted_entries(craft::book());
    }

    // Milestones, worn pieces, the pick.
    let levels = cx.skills.levels();
    for i in craft.report.milestones.observe(clock, levels) {
        let (skill, level) = MILESTONES[i];
        info!(
            "bot: milestone {} {level} at {clock:.0} game s ({} ore mined from {} veins, {} herbs gathered, {} bars smelted, {} pieces crafted, {} potions brewed)",
            skill.name(),
            craft.report.ore_mined,
            craft.report.veins_mined,
            craft.report.herbs_gathered,
            craft.report.bars_smelted,
            craft.report.items_crafted,
            craft.report.potions_brewed
        );
    }
    for (_, st) in cx.belongings.inv.equipped() {
        craft.worn_ever.insert(st.entry);
    }
    let worn_now: Vec<u32> = cx
        .belongings
        .inv
        .equipped()
        .map(|(_, st)| st.entry)
        .filter(|e| craft.crafted.contains(e))
        .collect();
    for e in worn_now {
        if craft.worn.insert(e) {
            let name = cx.zone.item(e).map_or("a piece", |d| d.name.as_str());
            info!("bot: craft: wears {name} it made");
        }
    }
    craft.report.items_equipped = craft.worn.len() as u32;
    let pick = gather::book().item_entry("mining_pick").unwrap_or(0);
    let has_pick = gather::has_tool(&cx.belongings.inv, pick);
    if has_pick && craft.report.pick_bought_s.is_none() {
        craft.report.pick_bought_s = Some(clock);
        info!("bot: craft: has the Mining Pick at {clock:.0} game s");
    }

    if cx.state.dead() {
        end_errand(&mut cx, &mut craft, &mut bot, Some("the hero is dead"));
        return;
    }
    craft.skip.retain(|(_, until)| *until > game_now);
    craft.backoff.retain(|(_, until)| *until > game_now);
    bot.skip_corpses.retain(|(_, until)| *until > game_now);

    let quest_progress = (
        cx.quests.done_ids().count(),
        cx.quests
            .active()
            .map(|q| {
                q.objective
                    .iter()
                    .enumerate()
                    .map(|(i, _)| cx.quests.have(q, i, &cx.skills))
                    .sum::<u32>()
            })
            .sum::<u32>(),
    );
    if quest_progress != craft.last_quest_progress {
        craft.last_quest_progress = quest_progress;
        craft.detour_cooldown_until = 0.0;
    }

    let hunted = cx
        .creatures
        .iter()
        .any(|(_, _, c)| c.alive() && c.mode == Mode::Chase);
    let hp_frac = cx.state.hp / cx.state.max_hp.max(1.0);

    // An errand under way.
    if let Some(mut errand) = craft.errand {
        let progress = if hunted {
            Progress::Abort("something chases the hero")
        } else if hp_frac < 0.5 {
            Progress::Abort("the hero is hurt")
        } else {
            run_errand(&mut cx, &mut craft, &mut bot, &mut errand, game_now, me)
        };
        match progress {
            Progress::Active => {
                craft.errand = Some(errand);
                bot.craft_hold = true;
                return;
            }
            Progress::Done => end_errand(&mut cx, &mut craft, &mut bot, None),
            Progress::Abort(why) => end_errand(&mut cx, &mut craft, &mut bot, Some(why)),
        }
    }
    bot.craft_hold = false;

    // Between steps? With the quest bot, only then does the bot leave its quest.
    let corpse = cx
        .corpses
        .iter()
        .filter(|(e, _)| !bot.is_corpse_skipped(*e, game_now))
        .any(|(_, tf)| flat(tf.translation - me).length() < BOT_LOOT_RANGE);
    let calm = Calm {
        attacking: cx.target.attacking,
        talking: cx.talk.0.is_some()
            || cx.dialog.open.is_some()
            || cx.dialog.trade.is_some()
            || cx.shop.is_open(),
        window: cx.looting.is_open(),
        looting: cx.looting.walk_to.is_some(),
        corpse,
        hunted,
        walking: cx.order.0.is_some(),
        waiting: craft.quest_mode && bot.pull_wait > 0.0,
        resting: if craft.quest_mode {
            bot.resting
        } else {
            craft.resting
        },
        hurt: hp_frac < if craft.quest_mode { 0.7 } else { 0.5 },
    };
    let step = if calm.idle() {
        choose_step(&craft_view(&cx, &craft, &bot, has_pick, pick, me))
    } else if craft.quest_mode {
        return;
    } else {
        CraftStep::Idle
    };
    match step {
        CraftStep::Earn | CraftStep::Idle if !craft.quest_mode => {
            let hunt = step == CraftStep::Earn;
            fend_for_itself(
                &mut cx,
                &mut craft,
                &mut bot,
                &mut shots,
                real.elapsed_secs(),
                game_now,
                me,
                hunt,
            );
        }
        CraftStep::Earn | CraftStep::Idle => {}
        _ => {
            if let Some(errand) = begin_errand(&mut cx, &mut craft, &mut bot, step, game_now, me) {
                craft.say(format!("{:?}", errand.step));
                craft.errand = Some(errand);
                bot.craft_hold = true;
            }
        }
    }
}

/// Everything [`choose_step`] reads, from the world.
fn craft_view(
    cx: &CraftCx,
    craft: &CraftBot,
    bot: &Bot,
    has_pick: bool,
    pick: u32,
    me: Vec3,
) -> CraftView {
    let book = craft::book();
    let inv = &cx.belongings.inv;
    let now = cx.time.elapsed_secs();
    let spend = spendable(inv, &cx.quests);
    let ore = book
        .item_entry("copper_ore")
        .map_or(0, |e| spend.count_of(e));
    let bar_entry = book.item_entry("copper_bar").unwrap_or(0);
    let bars = spend.count_of(bar_entry);
    let owed = owed_items(&cx.quests, inv);
    let owed_bars: u32 = cx
        .quests
        .deliveries()
        .iter()
        .filter(|(e, _)| *e == bar_entry)
        .map(|(_, c)| *c)
        .sum();
    let vial = book.item_entry("empty_vial").unwrap_or(0);
    let vials = if vial != 0 {
        craft::pack_count(inv, vial)
    } else {
        0
    };
    let vendors = vendors(cx);
    let free_slots = free_pack_slots(inv);
    let need_room = craft.need_room || bot.need_room || free_slots == 0;
    let spare = make_room_sales(&MakeRoomCx {
        inv,
        zone: &cx.zone,
        quests: &cx.quests,
        skills: &cx.skills,
        tables: cx.tables.as_deref(),
        known: Some(&cx.known),
        crafted: &craft.crafted,
        worn_ever: &craft.worn_ever,
        urgent: need_room,
    });
    let near = |kind: gather::StationKind| {
        cx.stations.iter().any(|(_, tf, st)| {
            st.kind == kind && flat(tf.translation - me).length() <= STATION_NEAR
        })
    };
    let reach = if craft.quest_mode {
        MINE_REACH_QUEST
    } else {
        MINE_REACH_ALONE
    };
    let smith_level = cx.skills.level(Skill::Blacksmithing);
    let alch_level = cx.skills.level(Skill::Alchemy);
    let smelt_has_room = book
        .recipe("smelt_copper")
        .is_some_and(|r| craft::has_pack_room(book, r, inv, &cx.zone.0.item));
    let near_stations = near(gather::StationKind::Forge) || near(gather::StationKind::Anvil);
    let has_combat_goal = cx.quests.active().any(|q| {
        q.objective
            .iter()
            .enumerate()
            .any(|(i, o)| !o.foes().is_empty() && cx.quests.have(q, i, &cx.skills) < o.need())
    });
    let has_trade_quest = cx.quests.active().any(|q| {
        q.objective.iter().enumerate().any(|(i, o)| {
            cx.quests.have(q, i, &cx.skills) < o.need()
                && match o {
                    Objective::Deliver { .. } | Objective::Craft { .. } => true,
                    Objective::Level { skill, .. } => matches!(
                        skill.as_str(),
                        "mining" | "blacksmithing" | "herbalism" | "alchemy"
                    ),
                    _ => false,
                }
        })
    });
    let detour_cooling = craft.quest_mode
        && has_combat_goal
        && !has_trade_quest
        && now < craft.detour_cooldown_until;
    let smelt_blocked = !smelt_has_room || craft.is_backed_off(CraftStep::Smelt, now);
    let smith_backed_off = craft.is_backed_off(CraftStep::Smith, now);
    let brew_backed_off = craft.is_backed_off(CraftStep::Brew, now);
    let sell_allowed = !craft.is_backed_off(CraftStep::Sell, now)
        && !vendors.is_empty()
        && (!detour_cooling || need_room || free_slots <= PACK_TIGHT);
    let ore_for_batch = if detour_cooling && !near_stations {
        0
    } else {
        ore
    };
    let bars_for_batch = if detour_cooling && !near_stations {
        0
    } else {
        bars
    };
    CraftView {
        quest_mode: craft.quest_mode,
        has_pick,
        money: cx.belongings.money,
        pick_price: cx.zone.item(pick).map_or(u32::MAX, |d| d.buy_price),
        pick_vendor: !craft.is_backed_off(CraftStep::BuyPick, now)
            && vendors.iter().any(|v| v.sells_pick),
        vials,
        vial_price: cx.zone.item(vial).map_or(u32::MAX, |d| d.buy_price),
        vial_vendor: !detour_cooling
            && !craft.is_backed_off(CraftStep::BuyVials, now)
            && vendors.iter().any(|v| v.sells_vial),
        herbs_for_brews: brews_from_herbs(book, &cx.known, alch_level, &spend),
        brewable: !brew_backed_off
            && brew_pick(
                book,
                &cx.quests,
                &cx.known,
                &cx.skills,
                &spend,
                inv,
                &cx.zone.0.item,
            )
            .is_some(),
        vendor: sell_allowed,
        spare_count: spare.len(),
        spare_value: spare.iter().map(|(_, _, v)| *v).sum(),
        need_room,
        ore: ore_for_batch,
        bars: bars_for_batch,
        smelt_blocked,
        smithable: !smith_backed_off
            && (!detour_cooling || near_stations)
            && smith_pick(
                book,
                &cx.quests,
                &cx.known,
                &cx.skills,
                &spend,
                inv,
                &cx.zone.0.item,
            )
            .is_some(),
        quest_smith: !smith_backed_off
            && quest_recipe(
                book,
                &cx.quests,
                &cx.known,
                &cx.skills,
                &spend,
                inv,
                &cx.zone.0.item,
                Skill::Blacksmithing,
            )
            .is_some(),
        quest_smelt: !smelt_blocked && owed_bars > inv.count_of(bar_entry) && ore > 0,
        repairable: !craft.is_backed_off(CraftStep::Repair, now)
            && super::durability::anvil_ready(
                super::durability::rules(),
                cx.tables.as_deref(),
                &cx.zone,
                inv,
                smith_level,
            ),
        free_slots,
        stations: !craft.no_stations
            && cx
                .stations
                .iter()
                .any(|(_, _, s)| s.kind == gather::StationKind::Forge)
            && cx
                .stations
                .iter()
                .any(|(_, _, s)| s.kind == gather::StationKind::Anvil),
        near_stations,
        vein_in_reach: !detour_cooling
            && nearest_node(cx, craft, me, reach, now, Some("mining"), &[]).is_some(),
        herb_in_reach: (!detour_cooling
            && nearest_node(cx, craft, me, reach, now, Some("herbalism"), &[]).is_some())
            || (!owed.is_empty()
                && nearest_node(cx, craft, me, OWED_REACH, now, Some("herbalism"), &owed)
                    .is_some()),
    }
}

/// Whether the hero has whatever tool `node` requires (or none is required).
fn node_usable(node: &GatherNode, inv: &Inventory) -> bool {
    let Some(def) = gather::book().node(&node.key) else {
        return false;
    };
    match &def.tool_item {
        None => true,
        Some(tool) => gather::book()
            .item_entry(tool)
            .is_some_and(|e| gather::has_tool(inv, e)),
    }
}

struct VendorInfo {
    entity: Entity,
    entry: u32,
    sells_pick: bool,
    sells_vial: bool,
}

/// The people who trade and have nothing else to say.
fn vendors(cx: &CraftCx) -> Vec<VendorInfo> {
    let pick = gather::book().item_entry("mining_pick").unwrap_or(0);
    let vial = craft::book().item_entry("empty_vial").unwrap_or(0);
    cx.npcs
        .iter()
        .filter_map(|(e, n, _)| {
            let v = cx.zone.vendor(n.entry)?;
            dialog::options(&cx.quests, &cx.skills, n.entry)
                .is_empty()
                .then_some(VendorInfo {
                    entity: e,
                    entry: n.entry,
                    sells_pick: v.items.contains(&pick),
                    sells_vial: vial != 0 && v.items.contains(&vial),
                })
        })
        .collect()
}

/// The items (by entry) that taken quests will take from the pack and it does not yet hold enough of.
fn owed_items(quests: &Quests, inv: &Inventory) -> Vec<u32> {
    let mut want: std::collections::BTreeMap<u32, u32> = std::collections::BTreeMap::new();
    for (entry, count) in quests.deliveries() {
        *want.entry(entry).or_default() += count;
    }
    want.into_iter()
        .filter(|(entry, count)| inv.count_of(*entry) < *count)
        .map(|(entry, _)| entry)
        .collect()
}

/// The nearest live, usable gathering node within `reach` yards that the bot has not given up on
/// and that is not guarded by a multi-mob pack (optionally filtered to one skill key such as
/// `"mining"` or `"herbalism"`, and, when `owed` is not empty, to nodes yielding one of those
/// item entries).
fn nearest_node(
    cx: &CraftCx,
    craft: &CraftBot,
    me: Vec3,
    reach: f32,
    now: f32,
    skill: Option<&str>,
    owed: &[u32],
) -> Option<(Entity, f32)> {
    let inv = &cx.belongings.inv;
    cx.nodes
        .iter()
        .filter(|(e, tf, node)| {
            !craft.skip.iter().any(|(s, until)| s == e && *until > now)
                && node_usable(node, inv)
                && skill.is_none_or(|want| {
                    gather::book()
                        .node(&node.key)
                        .is_some_and(|def| def.skill == want)
                })
                && (owed.is_empty()
                    || gather::book()
                        .node(&node.key)
                        .and_then(|def| gather::book().item_entry(&def.yield_item))
                        .is_some_and(|e| owed.contains(&e)))
                && cx
                    .creatures
                    .iter()
                    .filter(|(_, ctf, c)| {
                        c.alive()
                            && flat(ctf.translation - tf.translation).length() <= NODE_GUARD_RADIUS
                    })
                    .count()
                    < 2
        })
        .map(|(e, tf, _)| (e, flat(tf.translation - me).length()))
        .filter(|(_, d)| *d <= reach)
        .min_by(|a, b| a.1.total_cmp(&b.1))
}

/// Starts the errand for `step`, if its target exists.
fn begin_errand(
    cx: &mut CraftCx,
    craft: &mut CraftBot,
    bot: &mut Bot,
    step: CraftStep,
    now: f32,
    me: Vec3,
) -> Option<Errand> {
    let mut errand = Errand {
        step,
        target: None,
        npc: None,
        since: now,
        sent: f32::NEG_INFINITY,
        tries: 0,
        asked_buy: false,
        vials_before: 0,
        asked_sell: None,
        make_room: false,
    };
    match step {
        CraftStep::Brew => {}
        CraftStep::Gather => {
            let reach = if craft.quest_mode {
                MINE_REACH_QUEST
            } else {
                MINE_REACH_ALONE
            };
            // A herb a taken quest is short of comes first, from further off.
            let owed = owed_items(&cx.quests, &cx.belongings.inv);
            let wanted = if owed.is_empty() {
                None
            } else {
                nearest_node(cx, craft, me, OWED_REACH, now, None, &owed)
            };
            errand.target = Some(
                wanted
                    .or_else(|| nearest_node(cx, craft, me, reach, now, None, &[]))?
                    .0,
            );
        }
        CraftStep::Smelt | CraftStep::Smith | CraftStep::Repair => {
            let kind = if step == CraftStep::Smelt {
                gather::StationKind::Forge
            } else {
                gather::StationKind::Anvil
            };
            let nearest = cx
                .stations
                .iter()
                .filter(|(_, _, s)| s.kind == kind)
                .map(|(e, tf, _)| (e, flat(tf.translation - me).length()))
                .min_by(|a, b| a.1.total_cmp(&b.1));
            let Some((e, _)) = nearest else {
                craft.no_stations = true;
                return None;
            };
            errand.target = Some(e);
        }
        CraftStep::BuyPick | CraftStep::BuyVials | CraftStep::Sell => {
            let pick = vendors(cx)
                .into_iter()
                .filter(|v| match step {
                    CraftStep::BuyPick => v.sells_pick,
                    CraftStep::BuyVials => v.sells_vial,
                    _ => true,
                })
                .filter_map(|v| {
                    let (_, _, tf) = cx.npcs.get(v.entity).ok()?;
                    Some((v.entity, v.entry, flat(tf.translation - me).length()))
                })
                .min_by(|a, b| a.2.total_cmp(&b.2))?;
            errand.target = Some(pick.0);
            errand.npc = Some(pick.1);
            if step == CraftStep::BuyVials {
                errand.vials_before = craft::book()
                    .item_entry("empty_vial")
                    .map_or(0, |e| craft::pack_count(&cx.belongings.inv, e));
            }
            if step == CraftStep::Sell {
                let free = free_pack_slots(&cx.belongings.inv);
                errand.make_room = free <= PACK_TIGHT || craft.need_room || bot.need_room;
            }
        }
        CraftStep::Earn | CraftStep::Idle => return None,
    }
    Some(errand)
}

/// Ends the errand and puts the hero's orders down, so nothing it set keeps running. `gave_up`
/// says why it was given up, `None` when it finished.
fn end_errand(cx: &mut CraftCx, craft: &mut CraftBot, bot: &mut Bot, gave_up: Option<&str>) {
    let Some(errand) = craft.errand.take() else {
        bot.craft_hold = false;
        return;
    };
    bot.craft_hold = false;
    cx.gather.cancel_intent();
    if cx.talk.0.is_some() && errand.step != CraftStep::Gather {
        cx.talk.0 = None;
    }
    if matches!(
        errand.step,
        CraftStep::Smelt | CraftStep::Smith | CraftStep::Repair
    ) {
        cx.panel.close();
    }
    let now = cx.time.elapsed_secs();
    if let Some(why) = gave_up {
        let interrupted = matches!(
            why,
            "something chases the hero" | "the hero is hurt" | "the hero is dead"
        );
        if errand.step == CraftStep::Gather {
            if let Some(e) = errand.target {
                let dur = if interrupted {
                    SKIP_AGGRO_S
                } else {
                    SKIP_VEIN_S
                };
                craft.skip.push((e, now + dur));
            }
        } else if !interrupted {
            let dur = if errand.step == CraftStep::Sell {
                SELL_ABORT_BACKOFF_S
            } else {
                CRAFT_REFUSE_BACKOFF_S
            };
            craft.set_backoff(errand.step, now + dur);
        }
    } else if matches!(
        errand.step,
        CraftStep::Sell | CraftStep::BuyPick | CraftStep::BuyVials
    ) {
        if errand.step == CraftStep::Sell {
            bot.vendor_sell_trips += 1;
            if errand.make_room {
                bot.make_room_trips += 1;
                info!(
                    "bot: craft: make-room trip #{} completed",
                    bot.make_room_trips
                );
            }
        }
        craft.need_room = false;
        bot.note_room_made();
        craft.clear_backoffs();
        if craft.quest_mode {
            craft.detour_cooldown_until = now + DETOUR_COOLDOWN_S;
        }
    } else if craft.quest_mode && errand.step == CraftStep::Smith {
        craft.detour_cooldown_until = now + DETOUR_COOLDOWN_S;
    }
    craft.say(match gave_up {
        None => format!("{:?} done", errand.step),
        Some(why) => format!("{:?} given up: {why}", errand.step),
    });
}

/// One frame of an errand.
fn run_errand(
    cx: &mut CraftCx,
    craft: &mut CraftBot,
    bot: &mut Bot,
    e: &mut Errand,
    now: f32,
    me: Vec3,
) -> Progress {
    if now - e.since > ERRAND_LIMIT_S {
        return Progress::Abort("it took too long");
    }
    match e.step {
        CraftStep::Brew => {
            let book = craft::book();
            let spend = spendable(&cx.belongings.inv, &cx.quests);
            let Some(recipe) = brew_pick(
                book,
                &cx.quests,
                &cx.known,
                &cx.skills,
                &spend,
                &cx.belongings.inv,
                &cx.zone.0.item,
            ) else {
                return Progress::Done;
            };
            let crafted = craft::craft_recipe(
                recipe,
                None,
                cx.link.as_deref(),
                &cx.zone,
                &cx.skills,
                &cx.known,
                &mut cx.belongings,
                &mut cx.chronicle,
                &mut cx.craft_events,
            );
            if !crafted {
                if free_pack_slots(&cx.belongings.inv) == 0
                    || !craft::has_pack_room(book, recipe, &cx.belongings.inv, &cx.zone.0.item)
                {
                    craft.need_room = true;
                }
                return Progress::Abort("the brew was refused");
            }
            craft.report.potions_brewed += recipe.output.count;
            Progress::Active
        }
        CraftStep::Gather => {
            let Some(node) = e.target else {
                return Progress::Abort("no node");
            };
            // The node gone: this gather finished (or somebody else's did).
            if cx.nodes.get(node).is_err() {
                return Progress::Done;
            }
            if cx.gather.walk_to.is_none() && cx.gather.swing.is_none() && now - e.sent >= 1.0 {
                if e.tries >= 3 {
                    return Progress::Abort("the gather keeps breaking off");
                }
                e.tries += 1;
                e.sent = now;
                cx.target.attacking = false;
                cx.order.0 = None;
                cx.talk.0 = None;
                cx.gather.click_node(node);
            }
            Progress::Active
        }
        CraftStep::Smelt | CraftStep::Smith | CraftStep::Repair => {
            let (kind, gkind) = if e.step == CraftStep::Smelt {
                (craft::StationKind::Forge, gather::StationKind::Forge)
            } else {
                (craft::StationKind::Anvil, gather::StationKind::Anvil)
            };
            let near =
                gather::near_station(me, gkind, cx.stations.iter().map(|(_, tf, st)| (tf, st)));
            if !near {
                let Some(station) = e.target.filter(|s| cx.stations.get(*s).is_ok()) else {
                    return Progress::Abort("no station");
                };
                if cx.gather.walk_to.is_none() && now - e.sent >= 1.0 {
                    if e.tries >= 3 {
                        return Progress::Abort("cannot reach the station");
                    }
                    e.tries += 1;
                    e.sent = now;
                    cx.target.attacking = false;
                    cx.order.0 = None;
                    cx.talk.0 = None;
                    cx.gather.click_station(station);
                }
                return Progress::Active;
            }
            // At the Anvil: mend the worn gear through the panel's own path, once.
            if e.step == CraftStep::Repair {
                let before = cx.skills.xp_exact(Skill::Blacksmithing);
                let done = craft::repair_at_anvil(
                    cx.link.as_deref(),
                    cx.tables.as_deref(),
                    &cx.zone,
                    &cx.skills,
                    &mut cx.belongings,
                    &mut cx.chronicle,
                    &mut cx.craft_events,
                    None,
                );
                return match done {
                    Some(d) => {
                        let left = craft::book()
                            .item_entry(&super::durability::rules().bar)
                            .map_or(0, |e| craft::pack_count(&cx.belongings.inv, e));
                        info!(
                            "bot: craft: anvil repair: {} pieces for {} bars ({left} left), Blacksmithing XP {before:.1} -> {:.1} (+{:.1} awarded)",
                            d.mended.len(),
                            d.bars,
                            before + f64::from(d.xp),
                            d.xp
                        );
                        Progress::Done
                    }
                    None => Progress::Abort("the repair was refused"),
                };
            }
            // At the station: one craft a frame through the panel's own path.
            let book = craft::book();
            let recipe = if e.step == CraftStep::Smelt {
                book.recipe("smelt_copper")
            } else {
                let spend = spendable(&cx.belongings.inv, &cx.quests);
                smith_pick(
                    book,
                    &cx.quests,
                    &cx.known,
                    &cx.skills,
                    &spend,
                    &cx.belongings.inv,
                    &cx.zone.0.item,
                )
            };
            let Some(recipe) = recipe else {
                return Progress::Done;
            };
            let needs = if e.step == CraftStep::Smelt {
                book.item_entry("copper_ore")
                    .map_or(0, |o| cx.belongings.inv.count_of(o))
            } else {
                1
            };
            if needs == 0 {
                return Progress::Done;
            }
            if !craft::has_pack_room(book, recipe, &cx.belongings.inv, &cx.zone.0.item) {
                craft.need_room = true;
                return Progress::Abort("pack is full");
            }
            let crafted = craft::craft_recipe(
                recipe,
                Some(kind),
                cx.link.as_deref(),
                &cx.zone,
                &cx.skills,
                &cx.known,
                &mut cx.belongings,
                &mut cx.chronicle,
                &mut cx.craft_events,
            );
            if !crafted {
                if free_pack_slots(&cx.belongings.inv) == 0
                    || !craft::has_pack_room(book, recipe, &cx.belongings.inv, &cx.zone.0.item)
                {
                    craft.need_room = true;
                }
                return Progress::Abort("the craft was refused");
            }
            if e.step == CraftStep::Smelt {
                craft.report.bars_smelted += recipe.output.count;
            } else {
                craft.report.items_crafted += recipe.output.count;
            }
            Progress::Active
        }
        CraftStep::BuyPick | CraftStep::BuyVials | CraftStep::Sell => {
            let Some(vendor) = e.target.filter(|v| cx.npcs.get(*v).is_ok()) else {
                return Progress::Abort("no vendor");
            };
            let ready = cx.shop.guid().is_some() && e.npc.is_none_or(|n| cx.shop.npc() == Some(n));
            if !ready {
                // Walk over and let the stock window open (a vendor with nothing else to say).
                if cx.talk.0.is_none() && !cx.shop.is_open() && now - e.sent >= 4.0 {
                    if e.tries >= 3 {
                        return Progress::Abort("the shop never opened");
                    }
                    e.tries += 1;
                    e.sent = now;
                    cx.gather.cancel_intent();
                    cx.target.attacking = false;
                    cx.order.0 = None;
                    cx.talk.0 = Some(vendor);
                } else if cx.shop.is_open()
                    && cx.shop.guid().is_some()
                    && cx.talk.0.is_none()
                    && now - e.sent >= 4.0
                {
                    // A window of someone else's is open: ask for this one's.
                    e.tries += 1;
                    e.sent = now;
                    cx.talk.0 = Some(vendor);
                }
                return Progress::Active;
            }
            let Some(guid) = cx.shop.guid() else {
                return Progress::Active;
            };
            if e.step == CraftStep::BuyPick {
                let pick = gather::book().item_entry("mining_pick").unwrap_or(0);
                let has_pick = gather::has_tool(&cx.belongings.inv, pick);
                let price = cx.zone.item(pick).map_or(u32::MAX, |d| d.buy_price);
                if !has_pick {
                    if !e.asked_buy && cx.belongings.money >= price {
                        e.asked_buy = true;
                        cx.sales.0.push(ClientCommand::BuyItem {
                            vendor: guid,
                            entry: pick,
                            count: 1,
                        });
                        return Progress::Active;
                    }
                    if e.asked_buy {
                        // Wait for the purchase to land.
                        return if now - e.sent > 8.0 {
                            if free_pack_slots(&cx.belongings.inv) == 0 {
                                craft.need_room = true;
                            }
                            Progress::Abort("the purchase never landed")
                        } else {
                            Progress::Active
                        };
                    }
                    return Progress::Abort("not enough copper for the pick");
                }
            } else if e.step == CraftStep::BuyVials {
                let book = craft::book();
                let vial = book.item_entry("empty_vial").unwrap_or(0);
                let vials_now = if vial != 0 {
                    craft::pack_count(&cx.belongings.inv, vial)
                } else {
                    0
                };
                if vials_now <= e.vials_before {
                    let Some(def) = cx.zone.item(vial) else {
                        return Progress::Abort("no empty vial item");
                    };
                    let price = def.buy_price.max(1);
                    let buy_count = def.buy_count.max(1);
                    if !e.asked_buy && cx.belongings.money >= price {
                        let needed = brews_from_herbs(
                            book,
                            &cx.known,
                            cx.skills.level(Skill::Alchemy),
                            &cx.belongings.inv,
                        )
                        .max(1);
                        let want_lots = needed.div_ceil(buy_count).max(1);
                        let max_afford = cx.belongings.money / price;
                        let lots = want_lots.min(max_afford).clamp(1, 2) as u8;
                        e.asked_buy = true;
                        cx.sales.0.push(ClientCommand::BuyItem {
                            vendor: guid,
                            entry: vial,
                            count: lots,
                        });
                        return Progress::Active;
                    }
                    if e.asked_buy {
                        return if now - e.sent > 8.0 {
                            if free_pack_slots(&cx.belongings.inv) == 0 {
                                craft.need_room = true;
                            }
                            Progress::Abort("the vial purchase never landed")
                        } else {
                            Progress::Active
                        };
                    }
                    return Progress::Abort("not enough copper for empty vials");
                }
            }
            // Sell the spares (and surplus when making room) once, then wait for the vendor reply.
            match e.asked_sell {
                None => {
                    let urgent = free_pack_slots(&cx.belongings.inv) <= PACK_TIGHT
                        || craft.need_room
                        || bot.need_room;
                    for (item_guid, count, _) in make_room_sales(&MakeRoomCx {
                        inv: &cx.belongings.inv,
                        zone: &cx.zone,
                        quests: &cx.quests,
                        skills: &cx.skills,
                        tables: cx.tables.as_deref(),
                        known: Some(&cx.known),
                        crafted: &craft.crafted,
                        worn_ever: &craft.worn_ever,
                        urgent,
                    }) {
                        cx.sales.0.push(ClientCommand::SellItem {
                            vendor: guid,
                            item_guid,
                            count,
                        });
                    }
                    e.asked_sell = Some(now);
                    Progress::Active
                }
                Some(at) if now - at >= 0.5 => Progress::Done,
                Some(_) => Progress::Active,
            }
        }
        CraftStep::Earn | CraftStep::Idle => Progress::Done,
    }
}

/// Alone: fights what chases it, loots, rests, and, when `hunt`, goes after the nearest creature
/// it can take for its copper.
#[allow(clippy::too_many_arguments)]
fn fend_for_itself(
    cx: &mut CraftCx,
    craft: &mut CraftBot,
    bot: &mut Bot,
    shots: &mut Shots,
    now: f32,
    game_now: f32,
    me: Vec3,
    hunt: bool,
) {
    if loot_window(
        bot,
        &cx.looting,
        &mut cx.loot_requests,
        shots,
        now,
        game_now,
    ) {
        return;
    }
    if cx.looting.walk_to.is_some() {
        return;
    }
    check_loot_leftover(bot, &cx.corpses, game_now);
    let chasers: Vec<(Entity, f32)> = cx
        .creatures
        .iter()
        .filter(|(_, _, c)| c.alive() && c.mode == Mode::Chase)
        .map(|(e, tf, _)| (e, flat(tf.translation - me).length()))
        .collect();
    let hp = cx.state.hp / cx.state.max_hp.max(1.0);
    if craft.resting {
        if !chasers.is_empty() || hp >= 0.95 {
            craft.resting = false;
        } else {
            craft.say("rests".into());
            cx.target.attacking = false;
            cx.order.0 = None;
            return;
        }
    } else if chasers.is_empty() && hp < 0.5 {
        craft.resting = true;
        return;
    }
    let fighting = cx
        .target
        .entity
        .filter(|_| cx.target.attacking)
        .and_then(|e| cx.creatures.get(e).ok())
        .is_some_and(|(_, _, c)| c.alive());
    if (fighting || !chasers.is_empty()) && !cx.shop.is_open() {
        try_drink_heal(
            &cx.zone,
            &cx.state,
            &cx.belongings.inv,
            &cx.cooldowns,
            &mut cx.use_reqs,
            bot,
        );
    }
    if fighting {
        return;
    }
    let corpse = cx
        .corpses
        .iter()
        .filter(|(e, _)| !bot.is_corpse_skipped(*e, game_now))
        .map(|(e, tf)| (e, flat(tf.translation - me).length()))
        .filter(|(_, d)| *d < BOT_LOOT_RANGE)
        .min_by(|a, b| a.1.total_cmp(&b.1));
    if let Some((e, _)) = corpse {
        bot.loot_target = Some(e);
        cx.looting.go(e, false);
        return;
    }
    if let Some((e, _)) = chasers.iter().min_by(|a, b| a.1.total_cmp(&b.1)) {
        cx.target.engage(*e);
        cx.order.0 = None;
        return;
    }
    if !hunt {
        return;
    }
    // The nearest creature a hero of this combat level takes, those that drop copper first.
    let level = cx.skills.combat_level() + 1;
    let prey = cx
        .creatures
        .iter()
        .filter(|(_, _, c)| c.alive() && u32::from(c.level) <= level)
        .map(|(e, tf, c)| {
            let pays = cx.zone.creature(c.entry).is_some_and(|d| d.money[1] > 0);
            let d = flat(tf.translation - me).length();
            (e, if pays { d } else { d + 150.0 })
        })
        .min_by(|a, b| a.1.total_cmp(&b.1));
    if let Some((e, _)) = prey {
        craft.say("hunts for copper".into());
        cx.target.engage(e);
        cx.order.0 = None;
    }
}

// ---- The balance probe: what a run of the quest chain cost, as CSV. ----

/// Where `HEARTHMOOR_BALANCE` says to write: `1` is `target/balance`, unset, empty or `0` is off.
fn balance_dir() -> Option<std::path::PathBuf> {
    let v = std::env::var("HEARTHMOOR_BALANCE").ok()?;
    match v.trim() {
        "" | "0" => None,
        "1" => Some("target/balance".into()),
        dir => Some(dir.into()),
    }
}

/// Everything a span of the run cost, counted from the run clock's start.
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
struct Tally {
    deaths: u32,
    kills: u32,
    /// XP gained per skill, in `Skill::ALL` order.
    xp: [u64; SKILL_COUNT],
    /// Copper that came in (loot, sales, rewards).
    gained: u64,
    /// Copper that went out: the repair bills, and the Mining Pick when `HEARTHMOOR_AUTOCRAFT`
    /// buys one.
    spent: u64,
    /// Damage the hero dealt, whole points.
    damage: u64,
}

impl Tally {
    /// What happened after `start`.
    fn since(&self, start: &Tally) -> Tally {
        Tally {
            damage: self.damage.saturating_sub(start.damage),
            deaths: self.deaths.saturating_sub(start.deaths),
            kills: self.kills.saturating_sub(start.kills),
            xp: std::array::from_fn(|i| self.xp[i].saturating_sub(start.xp[i])),
            gained: self.gained.saturating_sub(start.gained),
            spent: self.spent.saturating_sub(start.spent),
        }
    }

    fn xp_total(&self) -> u64 {
        self.xp.iter().sum()
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Status {
    /// Not taken.
    Open,
    Active,
    Done,
}

/// One quest as the recorder sees it this frame.
struct QuestView<'a> {
    /// Its place in the chain, from 1.
    n: usize,
    id: &'a str,
    title: &'a str,
    status: Status,
}

/// One frame's readings.
struct Obs<'a> {
    game_s: f64,
    real_s: f64,
    xp: [u64; SKILL_COUNT],
    money: u32,
    dead: bool,
    /// Creatures the hero killed this frame.
    kills: u32,
    /// Damage the hero has dealt so far, whole points.
    damage: u64,
    /// The kit the hero plays this frame.
    kit: &'a str,
    quests: &'a [QuestView<'a>],
}

/// A quest handed in: the span from its accept to its hand-in.
#[derive(Clone, Debug, PartialEq)]
struct QuestRow {
    n: usize,
    id: String,
    title: String,
    /// Game seconds from the run clock's start to the accept.
    accepted_s: f64,
    game_s: f64,
    real_s: f64,
    tally: Tally,
    /// The kits the hero played inside the span, `+`-joined, e.g. `rogue+warrior`.
    kits: String,
}

/// A quest taken, waiting for its hand-in.
struct Taken {
    id: String,
    title: String,
    game_s: f64,
    real_s: f64,
    at: Tally,
    kits: std::collections::BTreeSet<String>,
}

#[derive(Clone, Copy)]
struct Start {
    game_s: f64,
    real_s: f64,
    xp: [u64; SKILL_COUNT],
    damage: u64,
}

#[derive(Clone, Copy)]
struct End {
    game_s: f64,
    real_s: f64,
    completed: bool,
}

/// Turns frame readings into per-quest rows and run totals. No Bevy in it, so it is tested alone.
#[derive(Default)]
struct Tracker {
    start: Option<Start>,
    end: Option<End>,
    totals: Tally,
    money: u32,
    dead: bool,
    open: std::collections::BTreeMap<usize, Taken>,
    rows: Vec<QuestRow>,
}

impl Tracker {
    fn begun(&self) -> bool {
        self.start.is_some()
    }

    /// Starts the run clock; quests already taken count as taken now.
    fn begin(&mut self, o: &Obs) {
        self.start = Some(Start {
            game_s: o.game_s,
            real_s: o.real_s,
            xp: o.xp,
            damage: o.damage,
        });
        self.money = o.money;
        self.dead = o.dead;
        for q in o.quests.iter().filter(|q| q.status == Status::Active) {
            self.take(q, o);
        }
    }

    fn take(&mut self, q: &QuestView, o: &Obs) {
        let at = self.totals;
        self.open.entry(q.n).or_insert_with(|| Taken {
            id: q.id.to_string(),
            title: q.title.to_string(),
            game_s: o.game_s,
            real_s: o.real_s,
            at,
            kits: std::iter::once(o.kit.to_string()).collect(),
        });
    }

    /// Reads one frame; the quests handed in during it.
    fn observe(&mut self, o: &Obs) -> Vec<QuestRow> {
        let (Some(start), None) = (self.start, self.end) else {
            return Vec::new();
        };
        if o.dead && !self.dead {
            self.totals.deaths += 1;
        }
        self.dead = o.dead;
        self.totals.kills += o.kills;
        self.totals.damage = o.damage.saturating_sub(start.damage);
        for t in self.open.values_mut() {
            if !t.kits.contains(o.kit) {
                t.kits.insert(o.kit.to_string());
            }
        }
        for (total, (now, base)) in self.totals.xp.iter_mut().zip(o.xp.iter().zip(start.xp)) {
            *total = now.saturating_sub(base);
        }
        match o.money.cmp(&self.money) {
            std::cmp::Ordering::Greater => self.totals.gained += u64::from(o.money - self.money),
            std::cmp::Ordering::Less => self.totals.spent += u64::from(self.money - o.money),
            std::cmp::Ordering::Equal => {}
        }
        self.money = o.money;
        let mut closed = Vec::new();
        for q in o.quests {
            match q.status {
                Status::Active => self.take(q, o),
                Status::Done => {
                    if let Some(t) = self.open.remove(&q.n) {
                        let row = QuestRow {
                            n: q.n,
                            id: t.id,
                            title: t.title,
                            accepted_s: t.game_s - start.game_s,
                            game_s: o.game_s - t.game_s,
                            real_s: o.real_s - t.real_s,
                            tally: self.totals.since(&t.at),
                            kits: t.kits.into_iter().collect::<Vec<_>>().join("+"),
                        };
                        self.rows.push(row.clone());
                        closed.push(row);
                    }
                }
                Status::Open => {}
            }
        }
        closed
    }

    /// Stops the run clock (once).
    fn finish(&mut self, o: &Obs, completed: bool) {
        if self.start.is_some() && self.end.is_none() {
            self.end = Some(End {
                game_s: o.game_s,
                real_s: o.real_s,
                completed,
            });
        }
    }

    /// The run's row, once it has started and stopped.
    fn run_row(&self, run: &str, extra: RunExtra) -> Option<RunRow> {
        let (start, end) = (self.start?, self.end?);
        Some(RunRow {
            run: run.to_string(),
            completed: end.completed,
            speed: extra.speed,
            load_real_s: extra.load_real_s,
            game_s: end.game_s - start.game_s,
            real_s: end.real_s - start.real_s,
            quests_done: self.rows.len(),
            totals: self.totals,
            levels: extra.levels,
            copper_end: extra.copper_end,
            craft: extra.craft,
            kit: extra.kit,
        })
    }
}

/// What the tracker cannot see: the settings and the end state of the hero.
struct RunExtra {
    speed: f32,
    load_real_s: f64,
    levels: [u32; SKILL_COUNT],
    copper_end: u32,
    /// What the craft bot did, when `HEARTHMOOR_AUTOCRAFT` ran.
    craft: Option<CraftReport>,
    /// What the kit did.
    kit: KitReport,
}

/// What the run's kit did, from the quest bot's own counts.
#[derive(Clone, Debug, Default, PartialEq)]
struct KitReport {
    /// The kit the run plays (`HEARTHMOOR_KIT`).
    kit: String,
    swaps: u32,
    off_kit_s: f32,
    fight_s: f32,
    starved_s: f32,
    idle_s: f32,
    /// Every ability's key and how often it landed, in the book's order.
    lands: Vec<(String, u32)>,
}

impl KitReport {
    fn new(kit: &str, stats: &KitStats) -> Self {
        Self {
            kit: kit.to_string(),
            swaps: stats.swaps,
            off_kit_s: stats.off_kit_s,
            fight_s: stats.fight_s,
            starved_s: stats.starved_s,
            idle_s: stats.idle_s,
            lands: ability_keys()
                .into_iter()
                .map(|k| {
                    let n = stats.lands.get(&k).copied().unwrap_or(0);
                    (k, n)
                })
                .collect(),
        }
    }
}

/// Every ability's key, kit by kit in the book's order.
fn ability_keys() -> Vec<String> {
    let book = abilities::book();
    book.kit_ids()
        .into_iter()
        .flat_map(|k| book.abilities_of(k))
        .map(|a| a.key.clone())
        .collect()
}

/// One run.
#[derive(Debug, PartialEq)]
struct RunRow {
    run: String,
    completed: bool,
    speed: f32,
    /// Real seconds from launch to the run clock's start.
    load_real_s: f64,
    game_s: f64,
    real_s: f64,
    quests_done: usize,
    totals: Tally,
    levels: [u32; SKILL_COUNT],
    copper_end: u32,
    craft: Option<CraftReport>,
    kit: KitReport,
}

impl RunRow {
    fn per_game_hour(&self, n: f64) -> f64 {
        if self.game_s > 0.0 {
            n * 3600.0 / self.game_s
        } else {
            0.0
        }
    }
}

/// How many skills a tally and a run row count.
const SKILL_COUNT: usize = Skill::ALL.len();

const QUEST_HEADER: [&str; 22] = [
    "run",
    "n",
    "quest_id",
    "title",
    "accepted_s",
    "game_s",
    "real_s",
    "deaths",
    "kills",
    "xp_attack",
    "xp_strength",
    "xp_defence",
    "xp_mining",
    "xp_blacksmithing",
    "xp_herbalism",
    "xp_alchemy",
    "xp_total",
    "copper_gained",
    "copper_spent",
    "overlaps",
    "damage",
    "kits",
];

const RUN_HEADER: [&str; 39] = [
    "run",
    "completed",
    "speed",
    "load_real_s",
    "game_s",
    "real_s",
    "quests_done",
    "deaths",
    "kills",
    "xp_total",
    "xp_per_game_hour",
    "deaths_per_game_hour",
    "level_attack",
    "level_strength",
    "level_defence",
    "level_mining",
    "level_blacksmithing",
    "level_herbalism",
    "level_alchemy",
    "copper_end",
    "copper_gained",
    "repair_copper",
    "ore_mined",
    "veins_mined",
    "bars_smelted",
    "items_crafted",
    "items_equipped",
    "pick_bought_s",
    "mining_5_s",
    "mining_10_s",
    "blacksmithing_5_s",
    "blacksmithing_10_s",
    "herbs_gathered",
    "herbalism_5_s",
    "herbalism_10_s",
    "potions_brewed",
    "potions_drunk",
    "alchemy_5_s",
    "alchemy_10_s",
];

/// What the kit adds to the run file, after the crafting columns, before one `lands_<ability>`
/// column per ability.
const KIT_HEADER: [&str; 8] = [
    "kit",
    "damage",
    "damage_per_min",
    "kit_swaps",
    "off_kit_s",
    "fight_s",
    "starved_s",
    "idle_s",
];

/// The run file's header: the run's columns, the crafting ones, then the kit's.
fn run_header() -> Vec<String> {
    RUN_HEADER
        .iter()
        .map(|h| h.to_string())
        .chain(KIT_HEADER.iter().map(|h| h.to_string()))
        .chain(ability_keys().into_iter().map(|k| format!("lands_{k}")))
        .collect()
}

/// A CSV field, quoted when it holds a comma, a quote or a line break.
fn csv_field(s: &str) -> String {
    if s.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

fn csv_line<S: AsRef<str>>(fields: &[S]) -> String {
    let mut line = fields
        .iter()
        .map(|f| csv_field(f.as_ref()))
        .collect::<Vec<_>>()
        .join(",");
    line.push('\n');
    line
}

/// Whether two quests' spans overlap in game time (`accepted_s` to `accepted_s + game_s`).
fn overlaps(a: &QuestRow, b: &QuestRow) -> bool {
    a.accepted_s < b.accepted_s + b.game_s && b.accepted_s < a.accepted_s + a.game_s
}

/// The per-quest file: a header and a row per quest handed in, in hand-in order.
fn quests_csv(run: &str, rows: &[QuestRow]) -> String {
    let mut out = csv_line(&QUEST_HEADER);
    for r in rows {
        let t = &r.tally;
        let overlapping: Vec<String> = rows
            .iter()
            .filter(|o| o.n != r.n && overlaps(r, o))
            .map(|o| o.n.to_string())
            .collect();
        out.push_str(&csv_line(&[
            run.to_string(),
            r.n.to_string(),
            r.id.clone(),
            r.title.clone(),
            format!("{:.1}", r.accepted_s),
            format!("{:.1}", r.game_s),
            format!("{:.1}", r.real_s),
            t.deaths.to_string(),
            t.kills.to_string(),
            t.xp[0].to_string(),
            t.xp[1].to_string(),
            t.xp[2].to_string(),
            t.xp[3].to_string(),
            t.xp[4].to_string(),
            t.xp[5].to_string(),
            t.xp[6].to_string(),
            t.xp_total().to_string(),
            t.gained.to_string(),
            t.spent.to_string(),
            overlapping.join(" "),
            t.damage.to_string(),
            r.kits.clone(),
        ]));
    }
    out
}

/// The craft bot's columns of the run file; empty when it did not run, and for a time not reached.
fn craft_fields(c: Option<&CraftReport>) -> [String; 17] {
    let secs = |t: Option<f64>| t.map_or(String::new(), |t| format!("{t:.1}"));
    let Some(c) = c else {
        return std::array::from_fn(|_| String::new());
    };
    let m = &c.milestones.at;
    [
        c.ore_mined.to_string(),
        c.veins_mined.to_string(),
        c.bars_smelted.to_string(),
        c.items_crafted.to_string(),
        c.items_equipped.to_string(),
        secs(c.pick_bought_s),
        secs(m[0]),
        secs(m[1]),
        secs(m[2]),
        secs(m[3]),
        c.herbs_gathered.to_string(),
        secs(m[4]),
        secs(m[5]),
        c.potions_brewed.to_string(),
        c.potions_drunk.to_string(),
        secs(m[6]),
        secs(m[7]),
    ]
}

/// The per-run file: a header and the run's one row.
fn run_csv(r: &RunRow) -> String {
    let mut out = csv_line(&run_header());
    let craft = craft_fields(r.craft.as_ref());
    let per_min = if r.game_s > 0.0 {
        r.totals.damage as f64 * 60.0 / r.game_s
    } else {
        0.0
    };
    let k = &r.kit;
    let mut row = vec![
        r.run.clone(),
        u8::from(r.completed).to_string(),
        r.speed.to_string(),
        format!("{:.1}", r.load_real_s),
        format!("{:.1}", r.game_s),
        format!("{:.1}", r.real_s),
        r.quests_done.to_string(),
        r.totals.deaths.to_string(),
        r.totals.kills.to_string(),
        r.totals.xp_total().to_string(),
        format!("{:.1}", r.per_game_hour(r.totals.xp_total() as f64)),
        format!("{:.2}", r.per_game_hour(f64::from(r.totals.deaths))),
        r.levels[0].to_string(),
        r.levels[1].to_string(),
        r.levels[2].to_string(),
        r.levels[3].to_string(),
        r.levels[4].to_string(),
        r.levels[5].to_string(),
        r.levels[6].to_string(),
        r.copper_end.to_string(),
        r.totals.gained.to_string(),
        r.totals.spent.to_string(),
    ];
    row.extend(craft);
    row.extend([
        k.kit.clone(),
        r.totals.damage.to_string(),
        format!("{per_min:.1}"),
        k.swaps.to_string(),
        format!("{:.1}", k.off_kit_s),
        format!("{:.1}", k.fight_s),
        format!("{:.1}", k.starved_s),
        format!("{:.1}", k.idle_s),
    ]);
    row.extend(k.lands.iter().map(|(_, n)| n.to_string()));
    out.push_str(&csv_line(&row));
    out
}

/// The stamp for a run starting at `unix`, with its run file reserved in `dir`: runs started in
/// the same second (several at once, `scripts/balance-run.ps1 -Parallel`) take the next free
/// second, so no two share file names. The stamp may be a few seconds late; it only names files.
fn claim_stamp(dir: &std::path::Path, unix: u64) -> String {
    if std::fs::create_dir_all(dir).is_err() {
        return utc_stamp(unix);
    }
    for at in unix..unix + 600 {
        let stamp = utc_stamp(at);
        let claimed = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(dir.join(format!("{stamp}-run.csv")));
        match claimed {
            Ok(_) => return stamp,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(_) => break,
        }
    }
    utc_stamp(unix)
}

/// `YYYYMMDD-HHMMSS` in UTC for a Unix time (Hinnant's civil-from-days).
fn utc_stamp(unix_s: u64) -> String {
    let days = (unix_s / 86_400) as i64;
    let rem = unix_s % 86_400;
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}{month:02}{day:02}-{:02}{:02}{:02}",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60
    )
}

/// The probe's state for the run in progress.
#[derive(Resource)]
struct Balance {
    dir: std::path::PathBuf,
    /// The UTC time the run clock started, which names the files.
    stamp: String,
    load_real_s: f64,
    tracker: Tracker,
    written: bool,
}

impl Balance {
    fn new(dir: std::path::PathBuf) -> Self {
        Self {
            dir,
            stamp: String::new(),
            load_real_s: 0.0,
            tracker: Tracker::default(),
            written: false,
        }
    }

    /// Writes the two files; the run is over either way.
    fn write(&mut self, extra: RunExtra) {
        self.written = true;
        let Some(run) = self.tracker.run_row(&self.stamp, extra) else {
            return;
        };
        let quests = self.dir.join(format!("{}-quests.csv", self.stamp));
        let run_file = self.dir.join(format!("{}-run.csv", self.stamp));
        let result = std::fs::create_dir_all(&self.dir)
            .and_then(|()| std::fs::write(&quests, quests_csv(&self.stamp, &self.tracker.rows)))
            .and_then(|()| std::fs::write(&run_file, run_csv(&run)));
        match result {
            Ok(()) => info!(
                "balance: wrote {} and {} (completed {}, {:.0} game s, {:.0} real s, {} deaths)",
                quests.display(),
                run_file.display(),
                run.completed,
                run.game_s,
                run.real_s,
                run.totals.deaths
            ),
            Err(e) => warn!("balance: could not write into {}: {e}", self.dir.display()),
        }
    }
}

/// Watches the run and writes its CSVs when the chain is done or the run is cut off.
#[allow(clippy::too_many_arguments)]
fn record_balance(
    real: Res<Time<Real>>,
    game: Res<Time<Virtual>>,
    loading: Res<benilla_app::host::LoadingScreen>,
    quests: Res<Quests>,
    skills: Res<Skills>,
    purse: Res<Belongings>,
    state: Res<HeroState>,
    hero: Query<(), With<Hero>>,
    mut killed: MessageReader<Killed>,
    mut exit: MessageReader<AppExit>,
    mut bal: ResMut<Balance>,
    craft: Option<Res<CraftBot>>,
    bot: Option<Res<Bot>>,
) {
    let kills = killed.read().count() as u32;
    let exiting = exit.read().count() > 0;
    if bal.written {
        return;
    }
    let views: Vec<QuestView> = quests
        .book
        .quest
        .iter()
        .enumerate()
        .map(|(i, q)| QuestView {
            n: i + 1,
            id: &q.id,
            title: &q.title,
            status: if quests.is_done(&q.id) {
                Status::Done
            } else if quests.active().any(|a| a.id == q.id) {
                Status::Active
            } else {
                Status::Open
            },
        })
        .collect();
    let obs = Obs {
        game_s: game.elapsed_secs_f64(),
        real_s: real.elapsed_secs_f64(),
        xp: Skill::ALL.map(|s| skills.xp(s)),
        money: purse.money,
        dead: state.dead(),
        kills,
        damage: state.damage_done as u64,
        kit: state.kit.id.as_str(),
        quests: &views,
    };
    if !bal.tracker.begun() {
        if loading.covering() || hero.is_empty() {
            if exiting {
                bal.written = true;
                warn!("balance: the run ended before the world loaded; nothing written");
            }
            return;
        }
        let unix = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        bal.stamp = claim_stamp(&bal.dir, unix);
        bal.load_real_s = obs.real_s;
        bal.tracker.begin(&obs);
        info!(
            "balance: run {} clock started at {:.1} real s",
            bal.stamp, obs.real_s
        );
        return;
    }
    for r in bal.tracker.observe(&obs) {
        info!(
            "balance: quest {} {:?} handed in: {:.1} game s, {:.1} real s, {} deaths, {} kills, {} xp, +{}c, {} damage as {}",
            r.n,
            r.title,
            r.game_s,
            r.real_s,
            r.tally.deaths,
            r.tally.kills,
            r.tally.xp_total(),
            r.tally.gained,
            r.tally.damage,
            r.kits
        );
    }
    // The quest bot sets `done_at` when its chain is done, the trades line left out without the craft bot.
    let done = quests.all_done() || bot.as_deref().is_some_and(|b| b.done_at.is_some());
    if done || exiting {
        bal.tracker.finish(&obs, done);
        let craft_report = craft.map(|c| {
            let mut r = c.report;
            if let Some(b) = bot.as_deref() {
                r.potions_drunk = b.potions_drunk;
            }
            r
        });
        if let Some(r) = craft_report {
            info!(
                "balance: craft: {} ore from {} veins, {} herbs gathered, {} bars smelted, {} pieces crafted, {} kinds worn, {} potions brewed, {} potions drunk; Mining {}, Blacksmithing {}, Herbalism {}, Alchemy {}",
                r.ore_mined,
                r.veins_mined,
                r.herbs_gathered,
                r.bars_smelted,
                r.items_crafted,
                r.items_equipped,
                r.potions_brewed,
                r.potions_drunk,
                skills.level(Skill::Mining),
                skills.level(Skill::Blacksmithing),
                skills.level(Skill::Herbalism),
                skills.level(Skill::Alchemy)
            );
        }
        let extra = RunExtra {
            speed: game_speed().unwrap_or(1.0),
            load_real_s: bal.load_real_s,
            levels: Skill::ALL.map(|s| skills.level(s)),
            copper_end: purse.money,
            craft: craft_report,
            kit: KitReport::new(
                run_kit(),
                bot.as_deref().map_or(&KitStats::default(), |b| &b.stats),
            ),
        };
        bal.write(extra);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The slot the bot presses now, if it presses one.
    fn choose_ability(
        state: &HeroState,
        target_fx: Option<&Effects>,
        in_reach: bool,
        in_fight: bool,
        near_within: impl Fn(f32) -> u32,
        crowd: Option<u32>,
    ) -> Option<usize> {
        match plan_ability(
            state,
            target_fx,
            in_reach,
            in_fight,
            near_within,
            |_| 0,
            crowd,
        ) {
            Plan::Press(i) => Some(i),
            _ => None,
        }
    }

    fn view(n: usize, id: &str, status: Status) -> QuestView<'_> {
        QuestView {
            n,
            id,
            title: id,
            status,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn obs<'a>(
        game_s: f64,
        xp: [u64; SKILL_COUNT],
        money: u32,
        dead: bool,
        kills: u32,
        quests: &'a [QuestView<'a>],
    ) -> Obs<'a> {
        Obs {
            game_s,
            real_s: game_s / 2.0,
            xp,
            money,
            dead,
            kills,
            damage: 0,
            kit: "warrior",
            quests,
        }
    }

    #[test]
    fn a_quest_row_counts_what_happened_between_its_accept_and_its_hand_in() {
        use Status::{Active, Done, Open};
        let mut t = Tracker::default();
        t.begin(&obs(
            10.0,
            [100, 0, 0, 0, 0, 0, 0],
            50,
            false,
            0,
            &[view(1, "a", Open)],
        ));
        // Quest 1 taken, a kill, a win of 30c.
        let q = [view(1, "a", Active), view(2, "b", Open)];
        assert!(t
            .observe(&obs(20.0, [100, 0, 0, 0, 0, 0, 0], 50, false, 0, &q))
            .is_empty());
        assert!(t
            .observe(&obs(30.0, [140, 5, 0, 17, 0, 12, 0], 80, false, 1, &q))
            .is_empty());
        // A death, then a repair bill of 20c, then the hand-in with a reward of 10 XP.
        assert!(t
            .observe(&obs(40.0, [140, 5, 0, 17, 0, 12, 0], 80, true, 0, &q))
            .is_empty());
        assert!(t
            .observe(&obs(50.0, [140, 5, 0, 17, 0, 12, 0], 60, false, 0, &q))
            .is_empty());
        let q = [view(1, "a", Done), view(2, "b", Active)];
        let closed = t.observe(&obs(60.0, [150, 5, 0, 17, 0, 12, 0], 60, false, 0, &q));
        assert_eq!(closed.len(), 1);
        let r = &closed[0];
        assert_eq!((r.n, r.id.as_str()), (1, "a"));
        assert_eq!((r.accepted_s, r.game_s, r.real_s), (10.0, 40.0, 20.0));
        assert_eq!(
            r.tally,
            Tally {
                deaths: 1,
                kills: 1,
                xp: [50, 5, 0, 17, 0, 12, 0],
                gained: 30,
                spent: 20,
                damage: 0
            }
        );
        // Quest 2 starts from a fresh baseline: nothing of quest 1 leaks into it.
        let q = [view(1, "a", Done), view(2, "b", Done)];
        let closed = t.observe(&obs(70.0, [150, 9, 0, 17, 12, 12, 5], 61, false, 2, &q));
        assert_eq!(closed[0].tally.xp, [0, 4, 0, 0, 12, 0, 5]);
        assert_eq!((closed[0].tally.kills, closed[0].tally.gained), (2, 1));
        assert_eq!(closed[0].tally.deaths, 0);
        // A done quest is not recorded twice.
        assert!(t
            .observe(&obs(80.0, [150, 9, 0, 17, 12, 12, 5], 61, false, 0, &q))
            .is_empty());
        assert_eq!(t.rows.len(), 2);
    }

    #[test]
    fn the_run_row_totals_the_whole_run_and_stops_at_the_end() {
        use Status::{Active, Done};
        let mut t = Tracker::default();
        t.begin(&obs(
            100.0,
            [0; SKILL_COUNT],
            0,
            false,
            0,
            &[view(1, "a", Active)],
        ));
        let q = [view(1, "a", Done)];
        t.observe(&obs(1900.0, [900, 90, 0, 0, 0, 0, 0], 120, false, 4, &q));
        t.finish(
            &obs(1900.0, [900, 90, 0, 0, 0, 0, 0], 120, false, 0, &q),
            true,
        );
        // After the end nothing counts.
        t.observe(&obs(2500.0, [9000, 90, 0, 50, 50, 50, 50], 0, true, 40, &q));
        let extra = RunExtra {
            speed: 3.0,
            load_real_s: 12.5,
            levels: [7, 3, 2, 4, 2, 3, 1],
            copper_end: 120,
            craft: None,
            kit: KitReport::new("warrior", &KitStats::default()),
        };
        let row = t.run_row("20261218-120000", extra).unwrap();
        assert!(row.completed);
        assert_eq!((row.game_s, row.real_s), (1800.0, 900.0));
        assert_eq!(row.totals.xp_total(), 990);
        // 990 XP in half a game hour; no deaths.
        assert_eq!(row.per_game_hour(row.totals.xp_total() as f64), 1980.0);
        let csv = run_csv(&row);
        let lines: Vec<&str> = csv.lines().collect();
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].split(',').count(), run_header().len());
        assert_eq!(lines[1].split(',').count(), run_header().len());
        assert_eq!(
            lines[1],
            "20261218-120000,1,3,12.5,1800.0,900.0,1,0,4,990,1980.0,0.00,7,3,2,4,2,3,1,120,120,0,,,,,,,,,,,,,,,,,,warrior,0,0.0,0,0.0,0.0,0.0,0.0,0,0,0,0,0,0,0,0"
        );
        // No end, no row.
        let mut t = Tracker::default();
        t.begin(&obs(0.0, [0; SKILL_COUNT], 0, false, 0, &[]));
        let extra = RunExtra {
            speed: 1.0,
            load_real_s: 0.0,
            levels: [1; SKILL_COUNT],
            copper_end: 0,
            craft: None,
            kit: KitReport::default(),
        };
        assert!(t.run_row("x", extra).is_none());
    }

    #[test]
    fn quest_rows_write_one_csv_line_each_with_quoted_titles() {
        let row = |n: usize, title: &str, accepted_s: f64, game_s: f64| QuestRow {
            n,
            id: format!("q{n}"),
            title: title.to_string(),
            accepted_s,
            game_s,
            real_s: game_s / 3.0,
            tally: Tally {
                deaths: 1,
                kills: 6,
                xp: [10, 20, 4, 17, 12, 13, 0],
                gained: 33,
                spent: 7,
                damage: 0,
            },
            kits: "warrior".into(),
        };
        let rows = [
            row(1, "Plain", 0.0, 100.0),
            row(2, "Say \"Hi\", Marshal", 50.0, 100.0),
            row(3, "Later", 200.0, 10.0),
        ];
        let csv = quests_csv("r", &rows);
        let lines: Vec<&str> = csv.lines().collect();
        assert_eq!(lines.len(), 4);
        assert_eq!(lines[0].split(',').count(), QUEST_HEADER.len());
        assert_eq!(
            lines[1],
            "r,1,q1,Plain,0.0,100.0,33.3,1,6,10,20,4,17,12,13,0,76,33,7,2,0,warrior"
        );
        // A quoted title keeps its comma and doubles its quote; quests 1 and 2 overlap in time.
        assert_eq!(
            lines[2],
            "r,2,q2,\"Say \"\"Hi\"\", Marshal\",50.0,100.0,33.3,1,6,10,20,4,17,12,13,0,76,33,7,1,0,warrior"
        );
        assert_eq!(
            lines[3],
            "r,3,q3,Later,200.0,10.0,3.3,1,6,10,20,4,17,12,13,0,76,33,7,,0,warrior"
        );
        assert_eq!(csv_field("plain"), "plain");
        assert_eq!(csv_field("a\nb"), "\"a\nb\"");
    }

    #[test]
    fn the_virtual_clock_hitch_cap_keeps_game_steps_bounded() {
        let ms = |x: f32| max_delta(x).as_millis();
        assert_eq!(ms(0.1), 250);
        assert_eq!(ms(4.0), 250);
        assert_eq!(ms(8.0), 125);
        assert_eq!(ms(16.0), 62);
    }

    #[test]
    fn runs_started_in_the_same_second_get_their_own_stamp() {
        let dir = std::env::temp_dir().join(format!("hm-stamp-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let a = claim_stamp(&dir, 1_000_000_000);
        let b = claim_stamp(&dir, 1_000_000_000);
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(a, "20010909-014640");
        assert_eq!(b, "20010909-014641");
    }

    #[test]
    fn the_file_stamp_is_utc() {
        assert_eq!(utc_stamp(0), "19700101-000000");
        assert_eq!(utc_stamp(1_000_000_000), "20010909-014640");
        assert_eq!(utc_stamp(1_709_208_000), "20240229-120000");
        assert_eq!(utc_stamp(1_709_251_199), "20240229-235959");
    }

    #[test]
    fn a_broke_bot_with_nothing_to_sell_stays_away_from_the_armorer() {
        // Purse short, no junk: no trip, so it keeps questing instead of pacing to the armorer.
        assert!(!wants_repair_trip(true, 40, 19, false));
        // Short but junk to sell, or the purse covers it: go.
        assert!(wants_repair_trip(true, 40, 19, true));
        assert!(wants_repair_trip(true, 40, 40, false));
        // Gear not worn out enough: no trip however rich.
        assert!(!wants_repair_trip(false, 40, 500, true));
    }

    #[test]
    fn the_die_at_list_parses_and_skips_junk() {
        std::env::set_var("HM_TEST_SECS", "40, 70,x,100");
        assert_eq!(env_secs("HM_TEST_SECS"), vec![40.0, 70.0, 100.0]);
        assert!(env_secs("HM_TEST_SECS_UNSET").is_empty());
    }

    #[test]
    fn the_bot_presses_abilities_in_linked_order() {
        use super::super::effects::Effect;
        let mut state = HeroState::default();
        for a in &mut state.abilities {
            a.unlocked = true;
        }
        // At 0 rage it pools for the first linked ability instead of pressing.
        assert_eq!(
            plan_ability(&state, None, true, true, |_| 2, |_| 0, None),
            Plan::Pool(1)
        );
        state.resource = state.kit.max;
        let key = |s: &HeroState, i: Option<usize>| i.map(|k| s.abilities[k].def.key.as_str());

        // Group of 2+: opens with Thunder Clap before Heroic Strike or Rend.
        assert_eq!(
            key(
                &state,
                choose_ability(&state, None, true, true, |_| 2, None)
            ),
            Some("thunder_clap")
        );
        // Once Thunder Clap cools and the target is Dazed, Rend still opens a bleed first, or
        // Heroic Strike pays off the Dazed target when Rend is already on cooldown.
        state.abilities[1].left = 5.0; // thunder_clap cooling
        let mut dazed = Effects::default();
        dazed.apply(Effect::Dazed, 0.0);
        assert_eq!(
            key(
                &state,
                choose_ability(&state, Some(&dazed), true, true, |_| 1, None)
            ),
            Some("rend")
        );
        // Target already Bleeding: Rend is skipped, Heroic Strike pays it off.
        let mut bleeding = Effects::default();
        bleeding.apply(Effect::Bleeding, 20.0);
        assert_eq!(
            key(
                &state,
                choose_ability(&state, Some(&bleeding), true, true, |_| 1, None)
            ),
            Some("heroic_strike")
        );
        // With Heroic Strike, Thunder Clap and Rend cooling, Revenge is NOT pressed without Opening.
        state.abilities[0].left = 3.0;
        state.abilities[2].left = 3.0;
        assert_eq!(
            key(
                &state,
                choose_ability(&state, Some(&bleeding), true, true, |_| 1, None)
            ),
            None
        );
        // During an Opening, Revenge fires first.
        state.effects.apply(Effect::Opening, 0.0);
        assert_eq!(
            key(
                &state,
                choose_ability(&state, Some(&bleeding), true, true, |_| 1, None)
            ),
            Some("revenge")
        );
    }

    #[test]
    fn an_area_blow_waits_while_a_foe_not_on_the_hero_stands_in_its_reach() {
        let mut state = HeroState::default();
        for a in &mut state.abilities {
            a.unlocked = true;
        }
        state.resource = state.kit.max;
        let key = |p: Plan| match p {
            Plan::Press(i) | Plan::Pool(i) => Some(state.abilities[i].def.key.as_str()),
            _ => None,
        };
        // Two foes in reach, one of them asleep: Thunder Clap would wake it, so something else.
        let held = plan_ability(&state, None, true, true, |_| 2, |_| 1, None);
        assert_ne!(key(held), Some("thunder_clap"), "{held:?}");
        // Nothing asleep in reach: it opens with Thunder Clap, as before.
        let free = plan_ability(&state, None, true, true, |_| 2, |_| 0, None);
        assert_eq!(key(free), Some("thunder_clap"));
        // The crowd quest wants the sleepers woken.
        let crowd = plan_ability(&state, None, true, true, |_| 2, |_| 1, Some(2));
        assert_eq!(key(crowd), Some("thunder_clap"));
        // One foe alone, an idle one beside it: no Thunder Clap to Daze it either.
        let single = plan_ability(&state, None, true, true, |_| 1, |_| 1, None);
        assert_ne!(key(single), Some("thunder_clap"), "{single:?}");
    }

    /// A rogue with every ability unlocked and `energy` to spend.
    fn rogue(energy: f32) -> HeroState {
        let kit = abilities::book().kit("rogue").unwrap();
        let mut state = HeroState::default();
        state.kit = kit;
        state.abilities = abilities::book()
            .abilities_of("rogue")
            .into_iter()
            .map(|def| {
                let mut a = combat::Ability::new(def);
                a.unlocked = true;
                a
            })
            .collect();
        state.resource = energy;
        state
    }

    fn plan(state: &HeroState, fx: &Effects) -> Plan {
        plan_ability(state, Some(fx), true, true, |_| 1, |_| 0, None)
    }

    fn watch(winding: bool, strike_in: Option<f32>, share: f32, below: Option<f32>) -> FoeCx {
        FoeCx {
            winding,
            bandaging: false,
            strike_in,
            share,
            bandage_below: below,
        }
    }

    fn ready(kit: &HeroState) -> HeroState {
        let mut state = HeroState::default();
        state.kit = kit.kit;
        state.abilities = kit
            .abilities
            .iter()
            .map(|a| combat::Ability::new(a.def))
            .collect();
        for a in &mut state.abilities {
            a.unlocked = true;
        }
        state.resource = state.kit.max;
        state
    }

    #[test]
    fn the_bot_dazes_a_wind_up_and_holds_its_daze_for_the_next_one() {
        use super::super::effects::Effect;
        for kit in [ready(&HeroState::default()), ready(&rogue(0.0))] {
            let key = |i: Option<usize>| i.map(|i| kit.abilities[i].def.key.as_str());
            let dazer = if kit.kit.id == "warrior" {
                "thunder_clap"
            } else {
                "gouge"
            };
            let winding = watch(true, Some(0.0), 0.9, Some(0.5));
            // A blow winding up on a foe that is not Dazed: Daze it, ahead of the rotation.
            assert_eq!(key(mechanics_pick(&kit, None, &winding)), Some(dazer));
            // Already Dazed: nothing to add, and the Daze is kept back, not pressed again.
            let mut dazed = Effects::default();
            dazed.apply(Effect::Dazed, 0.0);
            assert_eq!(mechanics_pick(&kit, Some(&dazed), &winding), None);
            assert_ne!(held_for(&kit, Some(&dazed), &winding).slots, 0);
            // No blow in sight: nothing forced.
            let calm = watch(false, Some(6.0), 0.9, Some(0.5));
            assert_eq!(mechanics_pick(&kit, None, &calm), None);
            // The next wind-up begins before the Daze would be ready again: it is kept for it.
            let cd = kit
                .abilities
                .iter()
                .find(|a| a.def.key == dazer)
                .unwrap()
                .def
                .cooldown;
            let near = watch(false, Some(cd - 1.0), 0.9, Some(0.5));
            let held = held_for(&kit, None, &near);
            let slot = kit
                .abilities
                .iter()
                .position(|a| a.def.key == dazer)
                .unwrap();
            assert_eq!(held.slots, 1 << slot, "{} held for the wind-up", dazer);
            assert_eq!(
                wanted_ability(&kit, None, true, false, |_| 1, |_| 0, None, held.slots)
                    .map(|i| kit.abilities[i].def.key.as_str())
                    .filter(|k| *k == dazer),
                None
            );
            // Far from the next one, the Daze is the rotation's to use.
            let far = watch(false, Some(cd + 5.0), 0.9, Some(0.5));
            assert_eq!(held_for(&kit, None, &far), Hold::default());
            // A foe with no heavy blow holds nothing.
            assert_eq!(
                held_for(&kit, None, &watch(false, None, 0.9, None)),
                Hold::default()
            );
            // Within a few seconds of a wind-up it saves what the Daze costs, and no sooner.
            let cost = kit.abilities[slot].def.cost;
            assert_eq!(
                held_for(&kit, None, &watch(false, Some(2.0), 0.9, None)).reserve,
                cost
            );
            assert_eq!(
                held_for(
                    &kit,
                    None,
                    &watch(false, Some(RESERVE_LEAD_S + 1.0), 0.9, None)
                )
                .reserve,
                0.0
            );
            // Already Dazed with time to carry through it: nothing to save for.
            let mut long = Effects::default();
            long.apply(Effect::Dazed, 0.0);
            assert_eq!(
                held_for(&kit, Some(&long), &watch(false, Some(1.0), 0.9, None)).reserve,
                0.0
            );
        }
    }

    #[test]
    fn the_bot_holds_its_bleed_for_a_bandage_and_spoils_it_as_he_binds() {
        use super::super::effects::Effect;
        for kit in [ready(&HeroState::default()), ready(&rogue(0.0))] {
            let key = |i: Option<usize>| i.map(|i| kit.abilities[i].def.key.as_str());
            let bleeder = if kit.kit.id == "warrior" {
                "rend"
            } else {
                "rupture"
            };
            let slot = kit
                .abilities
                .iter()
                .position(|a| a.def.key == bleeder)
                .unwrap();
            // Health still well above the mark: the bleed is the rotation's to use.
            let far = watch(false, None, 0.5 + BLEED_LEAD + 0.1, Some(0.5));
            assert_eq!(held_for(&kit, None, &far), Hold::default());
            assert_eq!(mechanics_pick(&kit, None, &far), None);
            // Within the lead of the mark: it is kept off cooldown and its cost saved, and nothing
            // is forced yet (an old bleed would only be torn off with the wrapping).
            let close = watch(false, None, 0.5 + BLEED_LEAD / 2.0, Some(0.5));
            let hold = held_for(&kit, None, &close);
            assert_eq!(hold.slots, 1 << slot, "{bleeder} held");
            assert_eq!(hold.reserve, kit.abilities[slot].def.cost);
            assert_eq!(mechanics_pick(&kit, None, &close), None);
            assert_eq!(
                wanted_ability(&kit, None, true, false, |_| 1, |_| 0, None, hold.slots)
                    .map(|i| kit.abilities[i].def.key.as_str())
                    .filter(|k| *k == bleeder),
                None,
                "not pressed while held"
            );
            // Past the mark with no bandage left to come: nothing to hold.
            assert_eq!(
                held_for(&kit, None, &watch(false, None, 0.4, None)),
                Hold::default()
            );
            // A bandage under way on a foe that is not bleeding: spoil it now.
            let mut binding = watch(false, None, 0.52, Some(0.25));
            binding.bandaging = true;
            assert_eq!(key(mechanics_pick(&kit, None, &binding)), Some(bleeder));
            let mut bleeding = Effects::default();
            bleeding.apply(Effect::Bleeding, 40.0);
            assert_eq!(mechanics_pick(&kit, Some(&bleeding), &binding), None);
        }
    }

    #[test]
    fn the_naive_bot_mashes_what_is_ready_in_slot_order_and_never_holds() {
        let kit = ready(&HeroState::default());
        let key = |p: Plan| match p {
            Plan::Press(i) => Some(kit.abilities[i].def.key.as_str()),
            _ => None,
        };
        // Slot order, whatever the foe has: Heroic Strike first (Revenge needs an Opening).
        assert_eq!(key(naive_plan(&kit, true)), Some("heroic_strike"));
        let mut kit2 = ready(&HeroState::default());
        kit2.abilities[0].left = 1.0;
        assert_eq!(
            key(naive_plan(&kit2, true)),
            Some("thunder_clap"),
            "the next that is ready"
        );
        kit2.abilities[1].left = 1.0;
        assert_eq!(key(naive_plan(&kit2, true)), Some("rend"));
        kit2.abilities[2].left = 1.0;
        assert_eq!(
            key(naive_plan(&kit2, true)),
            None,
            "Revenge needs its Opening"
        );
        kit2.effects
            .apply(super::super::effects::Effect::Opening, 0.0);
        assert_eq!(key(naive_plan(&kit2, true)), Some("revenge"));
        // Short of rage it presses the one it can pay for, and with none it waits.
        let mut poor = ready(&HeroState::default());
        poor.resource = 16.0;
        assert_eq!(key(naive_plan(&poor, true)), Some("thunder_clap"));
        poor.resource = 2.0;
        assert_eq!(naive_plan(&poor, true), Plan::Idle);
        assert_eq!(naive_plan(&kit, false), Plan::Idle, "out of reach");
    }

    fn named(state: &HeroState, p: Plan) -> Option<&str> {
        match p {
            Plan::Press(i) | Plan::Pool(i) => Some(state.abilities[i].def.key.as_str()),
            _ => None,
        }
    }

    #[test]
    fn the_bot_plays_a_rogue_from_its_data() {
        use super::super::effects::Effect::{Bleeding, Dazed, Sundered};
        let mut state = rogue(100.0);
        let mut fx = Effects::default();
        // Bleed first: Rupture has no blow of its own, and it is the one to keep up.
        let p = plan(&state, &fx);
        assert_eq!(
            (named(&state, p), matches!(p, Plan::Press(_))),
            (Some("rupture"), true)
        );
        fx.apply(Bleeding, 60.0);
        state.abilities[2].left = 12.0;
        // Then Gouge to Daze before Sinister Strike, so Sinister Strike gets the Dazed bonus.
        let p = plan(&state, &fx);
        assert_eq!(named(&state, p), Some("gouge"));
        fx.apply(Dazed, 0.0);
        state.abilities[1].left = 10.0;
        let p = plan(&state, &fx);
        assert_eq!(named(&state, p), Some("sinister_strike"));
        fx.apply(Sundered, 0.0);
        state.abilities[0].left = 2.5;
        // One stack is not enough to spend: with Sinister Strike cooling, it waits.
        assert_eq!(plan(&state, &fx), Plan::Idle);
        // Sinister Strike pays off into the Dazed, Bleeding foe, and stacks Sundered.
        state.abilities[0].left = 0.0;
        let p = plan(&state, &fx);
        assert_eq!(named(&state, p), Some("sinister_strike"));
        fx.apply(Sundered, 0.0);
        fx.apply(Sundered, 0.0);
        // Three stacks: Eviscerate, ahead of another Sinister Strike.
        let p = plan(&state, &fx);
        assert_eq!(
            (named(&state, p), matches!(p, Plan::Press(_))),
            (Some("eviscerate"), true)
        );
        // Short of its 30 Energy it saves up rather than spend on Sinister Strike.
        state.resource = 25.0;
        let p = plan(&state, &fx);
        assert!(matches!(p, Plan::Pool(_)), "{p:?}");
        assert_eq!(named(&state, p), Some("eviscerate"));
        // Two stacks do when the foe also has an effect Eviscerate hits harder against.
        let mut two = Effects::default();
        two.apply(Sundered, 0.0);
        two.apply(Sundered, 0.0);
        state.resource = 100.0;
        state.abilities[2].left = 12.0;
        state.abilities[1].left = 10.0;
        let p = plan(&state, &two);
        assert_eq!(
            named(&state, p),
            Some("sinister_strike"),
            "two bare stacks are not enough"
        );
        two.apply(Bleeding, 60.0);
        let p = plan(&state, &two);
        assert_eq!(
            named(&state, p),
            Some("eviscerate"),
            "two on a bleeding foe are"
        );
    }

    #[test]
    fn a_cooling_setup_does_not_stand_in_for_the_plain_blow() {
        use super::super::effects::Effect::{Bleeding, Dazed};
        let mut state = rogue(100.0);
        let mut fx = Effects::default();
        fx.apply(Dazed, 0.0);
        fx.apply(Bleeding, 60.0);
        // Sinister Strike cooling, Gouge ready on an already Dazed foe: nothing to press.
        state.abilities[0].left = 1.0;
        state.abilities[2].left = 8.0;
        assert_eq!(plan(&state, &fx), Plan::Idle);
    }

    #[test]
    fn the_kit_a_use_objective_asks_for_is_the_kit_of_its_ability() {
        let book = abilities::book();
        for (key, kit) in [
            ("heroic_strike", "warrior"),
            ("thunder_clap", "warrior"),
            ("sinister_strike", "rogue"),
        ] {
            assert_eq!(book.ability(key).map(|a| a.kit.as_str()), Some(kit));
        }
    }

    fn craft_zone() -> Zone {
        let toml = r#"
name = "Northshire Valley"
map = 0
start = [-8949.95, -132.49, 83.53]

[[item]]
entry = 2651
name = "Flimsy Chain Bracers"
class = 4
subclass = 3
display = 1
quality = 0
sell_price = 3
inventory_type = 9
stackable = 1

[[item]]
entry = 10421
name = "Rough Copper Vest"
class = 4
subclass = 3
display = 1
quality = 1
sell_price = 32
required_level = 2
inventory_type = 5
stackable = 1

[[item]]
entry = 7166
name = "Copper Dagger"
class = 2
subclass = 15
display = 1
quality = 1
sell_price = 194
required_level = 6
inventory_type = 13
stackable = 1

[[item]]
entry = 2840
name = "Copper Bar"
class = 7
subclass = 0
display = 1
quality = 1
sell_price = 10
inventory_type = 0
stackable = 20

[[item]]
entry = 4496
name = "Small Brown Pouch"
class = 1
subclass = 0
display = 1
quality = 0
sell_price = 5
inventory_type = 0
stackable = 1

[[item]]
entry = 2447
name = "Peacebloom"
class = 7
subclass = 0
display = 1
quality = 1
sell_price = 10
inventory_type = 0
stackable = 20

[[item]]
entry = 765
name = "Silverleaf"
class = 7
subclass = 0
display = 1
quality = 1
sell_price = 10
inventory_type = 0
stackable = 20

[[item]]
entry = 2449
name = "Earthroot"
class = 7
subclass = 0
display = 1
quality = 1
sell_price = 20
inventory_type = 0
stackable = 20

[[item]]
entry = 3371
name = "Empty Vial"
class = 7
subclass = 0
display = 1
quality = 1
buy_price = 20
sell_price = 1
buy_count = 5
inventory_type = 0
stackable = 20

[[item]]
entry = 118
name = "Minor Healing Potion"
class = 0
subclass = 0
display = 1
quality = 1
sell_price = 5
inventory_type = 0
stackable = 5

[[item]]
entry = 2454
name = "Elixir of Lion's Strength"
class = 0
subclass = 0
display = 1
quality = 1
sell_price = 20
inventory_type = 0
stackable = 5

[[item]]
entry = 5997
name = "Elixir of Minor Defense"
class = 0
subclass = 0
display = 1
quality = 1
sell_price = 5
inventory_type = 0
stackable = 5
"#;
        Zone(toml::from_str::<crate::data::ZoneFile>(toml).expect("test zone parses"))
    }

    fn base_view() -> CraftView {
        CraftView {
            quest_mode: true,
            has_pick: true,
            money: 0,
            pick_price: 81,
            pick_vendor: true,
            vendor: true,
            free_slots: 12,
            stations: true,
            ..default()
        }
    }

    #[test]
    fn worn_gear_the_bars_and_skill_can_mend_sends_the_craft_bot_to_the_anvil() {
        let mut v = CraftView {
            repairable: true,
            brewable: true,
            ..base_view()
        };
        // Mending comes before brewing, and before the pick is bought: it needs no pick.
        assert_eq!(choose_step(&v), CraftStep::Repair);
        v.has_pick = false;
        assert_eq!(choose_step(&v), CraftStep::Repair);
        v.has_pick = true;
        v.stations = false;
        assert_eq!(choose_step(&v), CraftStep::Brew);
        v.stations = true;
        v.repairable = false;
        assert_eq!(choose_step(&v), CraftStep::Brew);
    }

    #[test]
    fn the_craft_bot_buys_the_pick_first_and_hunts_for_it_only_alone() {
        // Questing and short of copper: the quest bot earns it, the craft bot waits — unless
        // a wild herb is within reach (needs no pick).
        let mut v = CraftView {
            has_pick: false,
            money: 40,
            ..base_view()
        };
        assert_eq!(choose_step(&v), CraftStep::Idle);
        v.herb_in_reach = true;
        assert_eq!(choose_step(&v), CraftStep::Gather);
        v.herb_in_reach = false;
        // Alone, the same purse sends it out to fight and loot.
        v.quest_mode = false;
        assert_eq!(choose_step(&v), CraftStep::Earn);
        // Junk that covers the difference is sold before any more hunting.
        v.spare_count = 3;
        v.spare_value = 41;
        assert_eq!(choose_step(&v), CraftStep::Sell);
        v.spare_value = 40;
        assert_eq!(choose_step(&v), CraftStep::Earn);
        // The price in the purse: buy, quest or no quest (even when a herb is near).
        v.money = 81;
        v.herb_in_reach = true;
        assert_eq!(choose_step(&v), CraftStep::BuyPick);
        v.quest_mode = true;
        assert_eq!(choose_step(&v), CraftStep::BuyPick);
        // No vendor stocks it: nothing to buy, and nothing to sell toward it.
        v.pick_vendor = false;
        v.herb_in_reach = false;
        assert_eq!(choose_step(&v), CraftStep::Idle);
    }

    #[test]
    fn with_the_pick_it_mines_until_the_load_is_worth_the_walk_then_smelts_then_smiths() {
        let mut v = CraftView {
            vein_in_reach: true,
            ore: 5,
            ..base_view()
        };
        // Five ore, far from the stations: keep gathering.
        assert_eq!(choose_step(&v), CraftStep::Gather);
        // A batch: walk to the forge.
        v.ore = CRAFT_BATCH;
        assert_eq!(choose_step(&v), CraftStep::Smelt);
        // Standing by the stations, two is enough.
        v.ore = CRAFT_NEAR_BATCH;
        assert_eq!(choose_step(&v), CraftStep::Gather);
        v.near_stations = true;
        assert_eq!(choose_step(&v), CraftStep::Smelt);
        // Ore smelted, the bars are smithed when a recipe takes them.
        v.ore = 0;
        v.bars = 2;
        v.smithable = true;
        assert_eq!(choose_step(&v), CraftStep::Smith);
        v.smithable = false;
        assert_eq!(choose_step(&v), CraftStep::Gather);
        // No vein left in reach, but a herb is right nearby: pick the herb before trekking back.
        v.vein_in_reach = false;
        v.near_stations = false;
        v.ore = 1;
        v.herb_in_reach = true;
        assert_eq!(choose_step(&v), CraftStep::Gather);
        // No node left in reach at all: process what there is.
        v.herb_in_reach = false;
        assert_eq!(choose_step(&v), CraftStep::Smelt);
        // A zone without a Forge and an Anvil cannot.
        v.stations = false;
        assert_eq!(choose_step(&v), CraftStep::Idle);
        // A herb in reach still gathers even with no vein and no stations.
        v.herb_in_reach = true;
        assert_eq!(choose_step(&v), CraftStep::Gather);
    }

    #[test]
    fn spare_pieces_and_a_tight_pack_send_it_to_a_vendor() {
        let mut v = CraftView {
            vein_in_reach: true,
            spare_count: 1,
            spare_value: 3,
            ..base_view()
        };
        assert_eq!(choose_step(&v), CraftStep::Gather);
        v.spare_count = SPARE_SELL_AT;
        assert_eq!(choose_step(&v), CraftStep::Sell);
        v.spare_count = 1;
        v.free_slots = PACK_TIGHT;
        assert_eq!(choose_step(&v), CraftStep::Sell);
        // Nobody to sell to.
        v.vendor = false;
        assert_ne!(choose_step(&v), CraftStep::Sell);
    }

    #[test]
    fn the_best_recipe_is_the_most_xp_per_bar_the_level_and_the_bars_allow() {
        let book = craft::book();
        let mut known = KnownRecipes::seeded(book);
        let key = |known: &KnownRecipes, level, bars| {
            best_smith(book, known, level, bars).map(|r| r.key.as_str())
        };
        // One bar: the bracers. Two: the vest, over the bracers. None: nothing.
        assert_eq!(key(&known, 1, 0), None);
        assert_eq!(key(&known, 1, 1), Some("flimsy_chain_bracers"));
        assert_eq!(key(&known, 1, 2), Some("rough_copper_vest"));
        assert_eq!(key(&known, 4, 40), Some("rough_copper_vest"));
        // The mace (Blacksmithing 5, 3 bars) beats the vest per bar; the chain vest (10) beats it.
        assert_eq!(key(&known, 5, 2), Some("rough_copper_vest"));
        assert_eq!(key(&known, 5, 3), Some("copper_mace"));
        assert_eq!(key(&known, 10, 4), Some("copper_chain_vest"));
        assert_eq!(key(&known, 10, 3), Some("copper_mace"));
        // The dagger is the `scrap` quest's, and ties the vest per bar: the vest is not displaced
        // until it is known, and then the higher level wins the tie (both are level 1: either).
        assert!(known.learn("copper_dagger"));
        assert!(matches!(
            key(&known, 1, 2),
            Some("rough_copper_vest" | "copper_dagger")
        ));
        assert_eq!(
            crafted_entries(book).len(),
            5,
            "bracers, vest, dagger, mace, chain vest"
        );
    }

    /// Walks the quest chain to `upto` (taken, with what each earlier quest asked done).
    fn quests_at(upto: &str, skills: &mut Skills) -> Quests {
        let mut q = Quests::new(
            super::super::quests::Book::northshire(),
            &super::super::save::SaveFile::default(),
        );
        let mut rng = super::super::rng::Rng::default();
        let ids: Vec<String> = q.book.quest.iter().map(|d| d.id.clone()).collect();
        for id in ids {
            q.accept(&id);
            if id == upto {
                break;
            }
            let objectives = q.book.quest(&id).unwrap().objective.clone();
            let wants: Vec<(u32, u32)> =
                objectives.iter().filter_map(Objective::delivery).collect();
            q.on_pack(
                |x| wants.iter().find(|(w, _)| *w == x).map_or(0, |(_, c)| *c),
                skills,
            );
            for o in objectives {
                match &o {
                    Objective::Kill { entry, count, .. } => {
                        for _ in 0..*count {
                            q.on_kill(*entry, &mut rng, skills);
                        }
                    }
                    Objective::Collect { from, .. } => {
                        for _ in 0..400 {
                            q.on_kill(from[0], &mut rng, skills);
                        }
                    }
                    Objective::Use {
                        ability,
                        count,
                        min_targets,
                        ..
                    } => {
                        for _ in 0..*count {
                            q.on_ability(ability, *min_targets, skills);
                        }
                    }
                    Objective::Level { skill, level } => {
                        let sk = Skill::from_key(skill).unwrap();
                        skills.add(sk, super::super::skills::xp_for_level(*level) as f32);
                    }
                    Objective::Deliver { .. } => {}
                    Objective::Craft { recipe, count, .. } => {
                        for _ in 0..*count {
                            q.on_craft(recipe, skills);
                        }
                    }
                }
            }
            assert!(q.complete(&id, skills), "{id} did not finish");
        }
        q
    }

    #[test]
    fn a_taken_deliver_goal_holds_its_bars_and_herbs_back_from_the_craft_bot() {
        let zone = craft_zone();
        let book = craft::book();
        let known = KnownRecipes::seeded(book);
        let mut skills = Skills::from_save(&super::super::save::SaveFile::default());
        let mut inv = Inventory::default();
        inv.add(&zone.0.item, 2840, 6).unwrap(); // 6 Copper Bars
        let q = quests_at("bars", &mut skills);
        // The bars quest is taken and asks for four: two bars are the bot's to smith.
        assert_eq!(spendable(&inv, &q).count_of(2840), 2);
        assert_eq!(
            smith_pick(
                book,
                &q,
                &known,
                &skills,
                &spendable(&inv, &q),
                &inv,
                &zone.0.item
            )
            .map(|r| r.key.as_str()),
            Some("rough_copper_vest")
        );
        inv.remove_entry(2840, 3);
        assert_eq!(spendable(&inv, &q).count_of(2840), 0);
        assert!(smith_pick(
            book,
            &q,
            &known,
            &skills,
            &spendable(&inv, &q),
            &inv,
            &zone.0.item
        )
        .is_none());
        // Herbs: the herbs quest holds three Peacebloom and two Silverleaf back, so no brew.
        let q = quests_at("herbs", &mut skills);
        let mut herbs = Inventory::default();
        herbs.add(&zone.0.item, 2447, 3).unwrap();
        herbs.add(&zone.0.item, 765, 2).unwrap();
        herbs.add(&zone.0.item, 3371, 5).unwrap();
        let spend = spendable(&herbs, &q);
        assert_eq!(spend.count_of(2447) + spend.count_of(765), 0);
        assert!(brew_pick(book, &q, &known, &skills, &spend, &herbs, &zone.0.item).is_none());
        herbs.add(&zone.0.item, 2447, 1).unwrap();
        herbs.add(&zone.0.item, 765, 1).unwrap();
        let spend = spendable(&herbs, &q);
        assert!(brew_pick(book, &q, &known, &skills, &spend, &herbs, &zone.0.item).is_some());
    }

    #[test]
    fn the_herbs_a_taken_quest_is_short_of_are_the_ones_the_bot_goes_for() {
        let zone = craft_zone();
        let mut skills = Skills::from_save(&super::super::save::SaveFile::default());
        let q = quests_at("herbs", &mut skills);
        let mut inv = Inventory::default();
        assert_eq!(owed_items(&q, &inv), [765, 2447], "both, in entry order");
        inv.add(&zone.0.item, 2447, 3).unwrap();
        assert_eq!(owed_items(&q, &inv), [765], "the Peacebloom is in");
        inv.add(&zone.0.item, 765, 2).unwrap();
        assert!(owed_items(&q, &inv).is_empty());
        let none = Quests::new(
            super::super::quests::Book::northshire(),
            &super::super::save::SaveFile::default(),
        );
        assert!(
            owed_items(&none, &Inventory::default()).is_empty(),
            "nothing taken"
        );
    }

    #[test]
    fn a_craft_goal_picks_its_recipe_over_the_best_xp_one() {
        let zone = craft_zone();
        let book = craft::book();
        let mut known = KnownRecipes::seeded(book);
        known.learn("copper_dagger");
        let mut skills = Skills::from_save(&super::super::save::SaveFile::default());
        let q = quests_at("dagger", &mut skills);
        let mut inv = Inventory::default();
        inv.add(&zone.0.item, 2840, 1).unwrap();
        // One bar: the dagger takes two, so the bracers are the pick.
        let key = |inv: &Inventory| {
            smith_pick(book, &q, &known, &skills, inv, inv, &zone.0.item).map(|r| r.key.clone())
        };
        assert_eq!(key(&inv).as_deref(), Some("flimsy_chain_bracers"));
        assert!(quest_recipe(
            book,
            &q,
            &known,
            &skills,
            &inv,
            &inv,
            &zone.0.item,
            Skill::Blacksmithing
        )
        .is_none());
        inv.add(&zone.0.item, 2840, 1).unwrap();
        // Two bars: the vest ties the dagger per bar, but the quest's recipe comes first.
        assert_eq!(key(&inv).as_deref(), Some("copper_dagger"));
        // Unknown recipe: no pick for the quest, whatever the pack holds.
        let unknown = KnownRecipes::seeded(book);
        assert!(quest_recipe(
            book,
            &q,
            &unknown,
            &skills,
            &inv,
            &inv,
            &zone.0.item,
            Skill::Blacksmithing
        )
        .is_none());
        // Once the dagger is made the goal is met and the usual pick returns.
        let mut q = q;
        q.on_craft("copper_dagger", &skills);
        assert!(quest_recipe(
            book,
            &q,
            &known,
            &skills,
            &inv,
            &inv,
            &zone.0.item,
            Skill::Blacksmithing
        )
        .is_none());
        // The brewing goal prefers the healing potion even with two elixirs' herbs in the pack.
        let q = quests_at("draught", &mut skills);
        let mut herbs = Inventory::default();
        for (e, n) in [(2447, 1), (765, 3), (2449, 1), (3371, 3)] {
            herbs.add(&zone.0.item, e, n).unwrap();
        }
        herbs.add(&zone.0.item, 118, 2).unwrap(); // the usual pick would now be an elixir
        assert_eq!(
            best_brew(book, &known, 1, &herbs, &zone.0.item).map(|r| r.key.as_str()),
            Some("elixir_of_lions_strength")
        );
        assert_eq!(
            brew_pick(book, &q, &known, &skills, &herbs, &herbs, &zone.0.item)
                .map(|r| r.key.as_str()),
            Some("minor_healing_potion")
        );
    }

    #[test]
    fn a_quests_smithing_or_bars_go_to_the_stations_before_the_usual_batch() {
        let mut v = CraftView {
            vein_in_reach: true,
            near_stations: false,
            ore: 1,
            ..base_view()
        };
        // One ore is not worth the walk from afar...
        assert_eq!(choose_step(&v), CraftStep::Gather);
        // ...until a deliver goal is owed bars, or a craft goal waits on the Anvil.
        v.quest_smelt = true;
        assert_eq!(choose_step(&v), CraftStep::Smelt);
        v.quest_smelt = false;
        v.bars = 2;
        v.smithable = true;
        v.quest_smith = true;
        assert_eq!(choose_step(&v), CraftStep::Smith);
        // Without stations there is nowhere to go.
        v.stations = false;
        assert_eq!(choose_step(&v), CraftStep::Gather);
    }

    #[test]
    fn the_spares_are_junk_and_every_crafted_piece_but_the_one_kept_to_wear() {
        let zone = craft_zone();
        let crafted = [2651, 10421];
        let mut inv = Inventory::default();
        // Two vests (one is kept to wear when Defence allows), a bar, a bracers worn and one spare,
        // a grey pouch.
        inv.add(&zone.0.item, 10421, 1).unwrap();
        inv.add(&zone.0.item, 10421, 1).unwrap();
        inv.add(&zone.0.item, 2840, 5).unwrap();
        inv.add(&zone.0.item, 2651, 1).unwrap();
        inv.add(&zone.0.item, 4496, 1).unwrap();
        inv.place(8, 2651, 1);
        let no_worn = std::collections::HashSet::new();
        let spare = spare_items(&inv, &zone, &crafted, &no_worn);
        // One vest (the second), the pack bracers (a pair is worn), the pouch: 32 + 3 + 5.
        assert_eq!(spare.len(), 3);
        assert_eq!(spare.iter().map(|(_, _, v)| *v).sum::<u32>(), 40);
        // Bars are never spare.
        let bar = inv
            .items()
            .find(|(_, st)| st.entry == 2840)
            .map(|(_, st)| st.guid)
            .unwrap();
        assert!(spare.iter().all(|(g, _, _)| *g != bar));

        // Healing potions keep 2 in the pack; elixirs keep 1 each; herbs and vials are never spare.
        inv.add(&zone.0.item, 118, 4).unwrap(); // 4 healing potions -> sell 2 (10c)
        inv.add(&zone.0.item, 2454, 2).unwrap(); // 2 lion's strength -> sell 1 (20c)
        inv.add(&zone.0.item, 5997, 1).unwrap(); // 1 minor defense -> keep all
        inv.add(&zone.0.item, 2447, 5).unwrap(); // Peacebloom -> never spare
        inv.add(&zone.0.item, 3371, 5).unwrap(); // Empty Vial -> never spare
        let spare2 = spare_items(&inv, &zone, &crafted, &no_worn);
        assert_eq!(spare2.len(), 5);
        assert_eq!(spare2.iter().map(|(_, _, v)| *v).sum::<u32>(), 70);
        let heal_guid = inv
            .items()
            .find(|(_, st)| st.entry == 118)
            .map(|(_, st)| st.guid)
            .unwrap();
        assert!(spare2
            .iter()
            .any(|&(g, cnt, val)| g == heal_guid && cnt == 2 && val == 10));
    }

    #[test]
    fn the_quest_bot_alone_skips_the_trades_line_and_only_it() {
        let book = Book::northshire();
        let skipped = trade_quests(&book);
        assert_eq!(skipped, ["bars", "dagger", "herbs", "draught", "craftsman"]);
    }

    #[test]
    fn the_craft_bot_goes_out_only_between_the_quest_bots_steps() {
        assert!(Calm::default().idle());
        for calm in [
            Calm {
                attacking: true,
                ..default()
            },
            Calm {
                talking: true,
                ..default()
            },
            Calm {
                window: true,
                ..default()
            },
            Calm {
                looting: true,
                ..default()
            },
            Calm {
                corpse: true,
                ..default()
            },
            Calm {
                hunted: true,
                ..default()
            },
            Calm {
                walking: true,
                ..default()
            },
            Calm {
                waiting: true,
                ..default()
            },
            Calm {
                resting: true,
                ..default()
            },
            Calm {
                hurt: true,
                ..default()
            },
        ] {
            assert!(!calm.idle(), "{calm:?}");
        }
    }

    #[test]
    fn each_milestone_is_reported_once_at_the_clock_it_was_reached() {
        let mut m = Milestones::default();
        let levels = |mining: u32, smith: u32, herb: u32, alch: u32| {
            move |s: Skill| match s {
                Skill::Mining => mining,
                Skill::Blacksmithing => smith,
                Skill::Herbalism => herb,
                Skill::Alchemy => alch,
                _ => 1,
            }
        };
        assert!(m.observe(10.0, levels(4, 1, 4, 4)).is_empty());
        assert_eq!(m.observe(20.0, levels(5, 1, 4, 4)), vec![0]);
        // Several milestones at once, and never again once reached.
        assert_eq!(m.observe(30.0, levels(10, 5, 5, 5)), vec![1, 2, 4, 6]);
        assert!(m.observe(40.0, levels(10, 5, 5, 5)).is_empty());
        assert_eq!(
            m.at,
            [
                Some(20.0),
                Some(30.0),
                Some(30.0),
                None,
                Some(30.0),
                None,
                Some(30.0),
                None
            ]
        );
    }

    #[test]
    fn the_run_file_keeps_its_old_columns_and_adds_the_crafting_ones() {
        let report = CraftReport {
            ore_mined: 31,
            veins_mined: 20,
            herbs_gathered: 28,
            bars_smelted: 28,
            items_crafted: 13,
            items_equipped: 2,
            potions_brewed: 11,
            potions_drunk: 3,
            pick_bought_s: Some(412.34),
            milestones: Milestones {
                at: [
                    Some(520.0),
                    None,
                    Some(1380.5),
                    None,
                    Some(1100.25),
                    None,
                    Some(1290.75),
                    None,
                ],
            },
        };
        let mut t = Tracker::default();
        t.begin(&obs(0.0, [0; SKILL_COUNT], 0, false, 0, &[]));
        t.finish(&obs(1800.0, [0; SKILL_COUNT], 0, false, 0, &[]), true);
        let extra = |craft| RunExtra {
            speed: 16.0,
            load_real_s: 9.0,
            levels: [4, 3, 2, 6, 5, 5, 5],
            copper_end: 77,
            craft,
            kit: KitReport {
                kit: "rogue".into(),
                swaps: 4,
                off_kit_s: 61.25,
                fight_s: 300.0,
                starved_s: 12.5,
                idle_s: 80.0,
                lands: ability_keys().into_iter().zip(1..).collect(),
            },
        };
        let csv = run_csv(&t.run_row("r", extra(Some(report))).unwrap());
        let (header, row) = csv.split_once('\n').unwrap();
        let header: Vec<&str> = header.split(',').collect();
        let row: Vec<&str> = row.trim_end().split(',').collect();
        assert_eq!(header.len(), run_header().len());
        assert_eq!(row.len(), header.len());
        // The columns `scripts/balance-report.py` reads sit where they were.
        assert_eq!(&header[..4], ["run", "completed", "speed", "load_real_s"]);
        assert_eq!(header[21], "repair_copper");
        assert_eq!(header[19], "copper_end");
        let col = |name: &str| row[header.iter().position(|h| *h == name).unwrap()];
        assert_eq!(col("level_mining"), "6");
        assert_eq!(col("level_blacksmithing"), "5");
        assert_eq!(col("level_herbalism"), "5");
        assert_eq!(col("level_alchemy"), "5");
        assert_eq!(col("ore_mined"), "31");
        assert_eq!(col("veins_mined"), "20");
        assert_eq!(col("bars_smelted"), "28");
        assert_eq!(col("items_crafted"), "13");
        assert_eq!(col("items_equipped"), "2");
        assert_eq!(col("pick_bought_s"), "412.3");
        assert_eq!(col("mining_5_s"), "520.0");
        assert_eq!(col("mining_10_s"), "");
        assert_eq!(col("blacksmithing_5_s"), "1380.5");
        assert_eq!(col("blacksmithing_10_s"), "");
        assert_eq!(col("herbs_gathered"), "28");
        assert_eq!(col("herbalism_5_s"), "1100.2");
        assert_eq!(col("herbalism_10_s"), "");
        assert_eq!(col("potions_brewed"), "11");
        assert_eq!(col("potions_drunk"), "3");
        assert_eq!(col("alchemy_5_s"), "1290.8");
        assert_eq!(col("alchemy_10_s"), "");
        // Without the craft bot the crafting columns are present and empty.
        let csv = run_csv(&t.run_row("r", extra(None)).unwrap());
        let (header, row) = csv.split_once('\n').unwrap();
        let header: Vec<&str> = header.split(',').collect();
        let row: Vec<&str> = row.trim_end().split(',').collect();
        assert_eq!(row.len(), header.len());
        let first = header.iter().position(|h| *h == "ore_mined").unwrap();
        assert!(
            row[first..first + 17].iter().all(|f| f.is_empty()),
            "{row:?}"
        );
    }

    #[test]
    fn alchemy_bot_buys_vials_brews_healing_potions_first_and_then_elixirs() {
        let zone = craft_zone();
        let book = craft::book();
        let known = KnownRecipes::seeded(book);

        // With herbs for a brew and no vials: buy vials once pick is owned and copper suffices.
        let mut v = CraftView {
            vial_vendor: true,
            vial_price: 20,
            herbs_for_brews: 2,
            vials: 0,
            money: 20,
            ..base_view()
        };
        assert_eq!(choose_step(&v), CraftStep::BuyVials);
        // Once vials and herbs allow a brew, brewing happens anywhere immediately.
        v.vials = 5;
        v.brewable = true;
        assert_eq!(choose_step(&v), CraftStep::Brew);

        // Brewing order: healing potions first until the pack holds 2, then elixirs (highest XP).
        let mut inv = Inventory::default();
        inv.add(&zone.0.item, 2447, 2).unwrap(); // 2 Peacebloom
        inv.add(&zone.0.item, 765, 3).unwrap(); // 3 Silverleaf
        inv.add(&zone.0.item, 2449, 1).unwrap(); // 1 Earthroot
        assert_eq!(brews_from_herbs(book, &known, 1, &inv), 3);

        inv.add(&zone.0.item, 3371, 5).unwrap(); // 5 Empty Vials
        let first = best_brew(book, &known, 1, &inv, &zone.0.item).unwrap();
        assert_eq!(first.key, "minor_healing_potion");

        // With 2 healing potions already in the pack, prefer the highest-XP elixir (Lion's Strength).
        inv.add(&zone.0.item, 118, 2).unwrap();
        let after_two = best_brew(book, &known, 1, &inv, &zone.0.item).unwrap();
        assert_eq!(after_two.key, "elixir_of_lions_strength");

        // Elixir slot selection skips already-active buffs and finds the next distinct elixir.
        let mut elixir_inv = Inventory::default();
        elixir_inv.add(&zone.0.item, 2454, 1).unwrap();
        elixir_inv.add(&zone.0.item, 5997, 1).unwrap();
        let cd = super::super::consume::ConsumeCooldowns::default();
        let mut fx = Effects::default();
        assert_eq!(
            find_ready_elixir_slot(&elixir_inv, &fx, &cd).map(|(_, n)| n),
            Some("Elixir of Lion's Strength")
        );
        fx.apply_buff(
            super::super::effects::Effect::Might,
            "battle_elixir",
            300.0,
            0.10,
        );
        assert_eq!(
            find_ready_elixir_slot(&elixir_inv, &fx, &cd).map(|(_, n)| n),
            Some("Elixir of Minor Defense")
        );
        fx.apply_buff(
            super::super::effects::Effect::Fortified,
            "guardian_elixir",
            300.0,
            0.10,
        );
        assert_eq!(find_ready_elixir_slot(&elixir_inv, &fx, &cd), None);
    }

    #[test]
    fn the_run_file_names_its_kit_and_counts_what_landed() {
        let mut t = Tracker::default();
        t.begin(&obs(0.0, [0; SKILL_COUNT], 0, false, 0, &[]));
        let mut end = obs(120.0, [0; SKILL_COUNT], 0, false, 0, &[]);
        end.damage = 900;
        t.observe(&end);
        t.finish(&end, true);
        let keys = ability_keys();
        assert_eq!(keys.len(), 8, "two kits of four");
        let report = KitReport {
            kit: "rogue".into(),
            swaps: 2,
            off_kit_s: 30.0,
            fight_s: 200.0,
            starved_s: 8.5,
            idle_s: 60.0,
            lands: keys.iter().cloned().zip(0..).collect(),
        };
        let row = t
            .run_row(
                "r",
                RunExtra {
                    speed: 16.0,
                    load_real_s: 1.0,
                    levels: [1; SKILL_COUNT],
                    copper_end: 0,
                    craft: None,
                    kit: report,
                },
            )
            .unwrap();
        let csv = run_csv(&row);
        let (header, line) = csv.split_once('\n').unwrap();
        let header: Vec<&str> = header.split(',').collect();
        let line: Vec<&str> = line.trim_end().split(',').collect();
        let col = |name: &str| line[header.iter().position(|h| *h == name).unwrap()];
        assert_eq!(col("kit"), "rogue");
        assert_eq!(col("damage"), "900");
        assert_eq!(col("damage_per_min"), "450.0");
        assert_eq!(col("kit_swaps"), "2");
        assert_eq!(col("off_kit_s"), "30.0");
        assert_eq!(col("fight_s"), "200.0");
        assert_eq!(col("starved_s"), "8.5");
        assert_eq!(col("idle_s"), "60.0");
        assert_eq!(col("lands_heroic_strike"), "0");
        assert_eq!(col("lands_eviscerate"), "7");
        assert!(keys.contains(&"sinister_strike".to_string()));
    }

    #[test]
    fn a_quest_row_names_the_kits_played_inside_its_span() {
        use Status::{Active, Done};
        let mut t = Tracker::default();
        t.begin(&obs(0.0, [0; SKILL_COUNT], 0, false, 0, &[]));
        let active = [view(1, "q", Active)];
        let mut o = obs(10.0, [0; SKILL_COUNT], 0, false, 0, &active);
        o.kit = "rogue";
        t.observe(&o);
        o.game_s = 20.0;
        o.kit = "warrior";
        t.observe(&o);
        let done = [view(1, "q", Done)];
        let mut o = obs(30.0, [0; SKILL_COUNT], 0, false, 0, &done);
        o.damage = 50;
        let rows = t.observe(&o);
        assert_eq!(rows[0].kits, "rogue+warrior");
        assert_eq!(rows[0].tally.damage, 50);
    }

    #[test]
    fn a_kit_name_is_read_from_the_book_or_falls_back() {
        assert_eq!(parse_kit(None), abilities::HERO_KIT);
        assert_eq!(parse_kit(Some(" Rogue ")), "rogue");
        assert_eq!(parse_kit(Some("warrior")), "warrior");
        assert_eq!(parse_kit(Some("mage")), abilities::HERO_KIT);
    }

    #[test]
    fn give_switch_parses_pairs_and_resolves_consumable_keys() {
        assert_eq!(
            parse_give("minor_healing_potion:2, elixir_of_lions_strength:1, bad:0"),
            vec![
                ("minor_healing_potion".into(), 2),
                ("elixir_of_lions_strength".into(), 1),
            ]
        );
        assert_eq!(resolve_give_entry("minor_healing_potion"), Some(118));
        assert_eq!(resolve_give_entry("elixir_of_lions_strength"), Some(2454));
        assert_eq!(resolve_give_entry("elixir_of_minor_defense"), Some(5997));
    }

    fn foe(x: f32, y: f32, radius: f32) -> Threat {
        Threat {
            at: Vec2::new(x, y),
            radius,
            roams: false,
        }
    }

    #[test]
    fn a_walk_may_leave_a_reach_it_stands_in_but_not_go_deeper() {
        let t = [foe(0.0, 0.0, 8.0)];
        assert!(leg_clear(Vec2::new(5.0, 0.0), Vec2::new(12.0, 0.0), &t));
        assert!(!leg_clear(Vec2::new(5.0, 0.0), Vec2::ZERO, &t));
        assert!(!leg_clear(Vec2::new(-20.0, 0.0), Vec2::new(20.0, 0.0), &t));
    }

    #[test]
    fn a_walk_goes_round_a_foe_in_the_way() {
        let t = [foe(0.0, 0.0, 7.0)];
        let from = Vec2::new(-20.0, 0.0);
        let to = Vec2::new(20.0, 0.0);
        let path = clear_path(from, to, &t).expect("a way round");
        assert!(path.len() >= 2);
        assert_eq!(*path.last().unwrap(), to);
        let mut at = from;
        for w in &path {
            assert!(leg_clear(at, *w, &t));
            at = *w;
        }
    }

    #[test]
    fn a_pull_starts_on_the_side_away_from_the_foe_beside_it() {
        // Padfoot (5.1 yards from a thug whose reach is 7.5): the pull comes from the far side.
        let thug = Threat {
            at: Vec2::new(5.1, 0.0),
            radius: 7.5,
            roams: false,
        };
        let me = Vec2::new(-30.0, 3.0);
        let pull = plan_pull(me, Vec2::ZERO, 1.0, 7.5, &[thug]);
        assert_eq!(pull.depth, 0.0, "{pull:?}");
        let start = *pull.path.last().expect("a start point");
        assert!(start.x < 0.0, "pulls from the thug's side: {start:?}");
        assert!(thug.depth(start) <= 0.0);
        // The fight, a stance from the foe on that side, stays out of the thug's reach too.
        let fight = Vec2::ZERO + (start - Vec2::ZERO).normalize() * (combat::MELEE_REACH + 1.0);
        assert!(thug.depth(fight) <= 0.0);
    }

    #[test]
    fn a_pull_with_no_clean_start_reaches_least_into_the_others() {
        // Foes all round the target, each reaching onto it: none is clean, and the plan says so.
        let ring: Vec<Threat> = (0..8)
            .map(|k| {
                let a = k as f32 * std::f32::consts::TAU / 8.0;
                foe(a.cos() * 4.0, a.sin() * 4.0, 7.0)
            })
            .collect();
        let pull = plan_pull(Vec2::new(-30.0, 0.0), Vec2::ZERO, 1.0, 7.5, &ring);
        assert!(pull.depth > 0.0);
    }

    #[test]
    fn rest_moves_out_of_a_foes_reach_and_stays_where_none_reaches() {
        let t = [foe(0.0, 0.0, 8.0)];
        let spot = calm_spot(Vec2::new(2.0, 0.0), &t).expect("a calm spot");
        assert!(t[0].depth(spot) <= 0.0);
        assert!(calm_spot(Vec2::new(30.0, 0.0), &t).is_none());
    }

    #[test]
    fn full_pack_or_space_refusal_chooses_make_room_instead_of_crafting() {
        // Full 16-slot pack with ore waiting to smelt, a quest smelt/smith and a brew ready:
        // making room at a vendor comes before crafting so the bot never loops on a full bag.
        let mut v = CraftView {
            free_slots: 0,
            ore: 8,
            bars: 4,
            smelt_blocked: true,
            quest_smelt: true,
            quest_smith: true,
            smithable: true,
            brewable: true,
            spare_count: 2,
            spare_value: 20,
            ..base_view()
        };
        assert_eq!(choose_step(&v), CraftStep::Sell);

        // Even with 1 free slot, a space refusal (need_room) sends the bot to make room first.
        v.free_slots = 1;
        v.need_room = true;
        assert_eq!(choose_step(&v), CraftStep::Sell);

        // With nothing sellable and smelt blocked (backed off / no room), it yields Idle instead
        // of looping on Smelt every frame.
        let blocked = CraftView {
            free_slots: 0,
            ore: 8,
            smelt_blocked: true,
            quest_smelt: true,
            spare_count: 0,
            ..base_view()
        };
        assert_eq!(choose_step(&blocked), CraftStep::Idle);

        // Even before buying the Mining Pick, a full pack sells to make room instead of trying
        // to buy into 0 free slots.
        let pick_full = CraftView {
            has_pick: false,
            money: 100,
            free_slots: 0,
            spare_count: 1,
            spare_value: 10,
            ..base_view()
        };
        assert_eq!(choose_step(&pick_full), CraftStep::Sell);
    }

    #[test]
    fn make_room_sells_surplus_trade_goods_while_keeping_quest_deliveries_and_potions() {
        let toml = r#"
name = "Northshire Valley"
map = 0
start = [-8949.95, -132.49, 83.53]

[[item]]
entry = 2901
name = "Mining Pick"
class = 2
subclass = 14
display = 1
quality = 1
sell_price = 16
inventory_type = 13
stackable = 1

[[item]]
entry = 2770
name = "Copper Ore"
class = 7
subclass = 0
display = 1
quality = 1
sell_price = 5
inventory_type = 0
stackable = 10

[[item]]
entry = 2840
name = "Copper Bar"
class = 7
subclass = 0
display = 1
quality = 1
sell_price = 10
inventory_type = 0
stackable = 20

[[item]]
entry = 2447
name = "Peacebloom"
class = 7
subclass = 0
display = 1
quality = 1
sell_price = 10
inventory_type = 0
stackable = 20

[[item]]
entry = 765
name = "Silverleaf"
class = 7
subclass = 0
display = 1
quality = 1
sell_price = 10
inventory_type = 0
stackable = 20

[[item]]
entry = 2449
name = "Earthroot"
class = 7
subclass = 0
display = 1
quality = 1
sell_price = 20
inventory_type = 0
stackable = 20

[[item]]
entry = 3371
name = "Empty Vial"
class = 7
subclass = 0
display = 1
quality = 1
sell_price = 1
inventory_type = 0
stackable = 20

[[item]]
entry = 118
name = "Minor Healing Potion"
class = 0
subclass = 0
display = 1
quality = 1
sell_price = 5
inventory_type = 0
stackable = 5

[[item]]
entry = 2454
name = "Elixir of Lion's Strength"
class = 0
subclass = 0
display = 1
quality = 1
sell_price = 20
inventory_type = 0
stackable = 5

[[item]]
entry = 10421
name = "Rough Copper Vest"
class = 4
subclass = 3
display = 1
quality = 1
sell_price = 32
inventory_type = 5
stackable = 1
"#;
        let zone = Zone(toml::from_str::<crate::data::ZoneFile>(toml).expect("test zone parses"));
        let book = craft::book();
        let known = KnownRecipes::seeded(book);
        let mut skills = Skills::from_save(&super::super::save::SaveFile::default());
        // Active deliver quest: `bars` (needs 4 Copper Bars).
        let q = quests_at("bars", &mut skills);

        // Fill all 16 backpack slots with NO grey junk: pick, 2 stacks of ore, 4 bars (deliver),
        // unpaired Peacebloom & Earthroot (no Silverleaf), Empty Vials, kept potions, and 8 vests
        // (1 kept, 7 duplicates -> wait: use 1 vest and fill remaining with extra ore stacks so
        // Tier 1 spares alone are empty!).
        let mut inv = Inventory::default();
        inv.add(&zone.0.item, 2901, 1).unwrap(); // 1: Mining Pick (tool)
        inv.add(&zone.0.item, 2840, 4).unwrap(); // 2: Copper Bar x4 (deliver quest!)
        inv.add(&zone.0.item, 118, 2).unwrap(); // 3: Minor Healing Potion x2 (kept)
        inv.add(&zone.0.item, 2454, 1).unwrap(); // 4: Elixir of Lion's Strength x1 (kept)
        inv.add(&zone.0.item, 2447, 5).unwrap(); // 5: Peacebloom x5 (unpaired, no Silverleaf)
        inv.add(&zone.0.item, 2449, 4).unwrap(); // 6: Earthroot x4 (unpaired)
        inv.add(&zone.0.item, 3371, 5).unwrap(); // 7: Empty Vial x5 (idle, 0 brews)
        inv.add(&zone.0.item, 10421, 1).unwrap(); // 8: Rough Copper Vest (1 unworn kept)
                                                  // 8 stacks of Copper Ore (80 total) -> pack is 16/16 full.
        for _ in 0..8 {
            inv.add(&zone.0.item, 2770, 10).unwrap();
        }
        assert_eq!(free_pack_slots(&inv), 0);

        let crafted = crafted_entries(book);
        let no_worn = std::collections::HashSet::new();
        // Normal spares alone find nothing (no grey junk, no duplicate vests, potions at keep cap).
        assert!(spare_items(&inv, &zone, &crafted, &no_worn).is_empty());

        // Urgent make-room sells surplus trade goods to reach MAKE_ROOM_TARGET_FREE (2) slots,
        // never selling the Mining Pick, the 4 Copper Bars owed to the quest, or the kept potions.
        let sales = make_room_sales(&MakeRoomCx {
            inv: &inv,
            zone: &zone,
            quests: &q,
            skills: &skills,
            tables: None,
            known: Some(&known),
            crafted: &crafted,
            worn_ever: &no_worn,
            urgent: true,
        });
        assert_eq!(
            sales.iter().filter(|&&(_, cnt, _)| cnt == 0).count(),
            MAKE_ROOM_TARGET_FREE
        );
        let sold_entries: Vec<u32> = sales
            .iter()
            .filter_map(|&(g, _, _)| {
                inv.items()
                    .find(|(_, st)| st.guid == g)
                    .map(|(_, st)| st.entry)
            })
            .collect();
        assert!(!sold_entries.contains(&2901), "must keep Mining Pick");
        assert!(
            !sold_entries.contains(&2840),
            "must keep deliver Copper Bars"
        );
        assert!(!sold_entries.contains(&118), "must keep healing potions");
        assert!(!sold_entries.contains(&2454), "must keep elixir");

        // Also check real-inventory pack room check: when 6 bars sit in a full pack and `bars`
        // holds 4 back (2 spendable), smithing a 2-bar vest leaves 4 bars in the real pack and
        // has no slot for the vest, so `smith_pick` must return None instead of attempting it.
        let mut full_bars = inv.clone();
        full_bars.add(&zone.0.item, 2840, 2).unwrap(); // now 6 Copper Bars in same slot, still 0 free
        assert_eq!(free_pack_slots(&full_bars), 0);
        let spend = spendable(&full_bars, &q);
        assert_eq!(spend.count_of(2840), 2);
        assert!(
            smith_pick(book, &q, &known, &skills, &spend, &full_bars, &zone.0.item).is_none(),
            "smith_pick must check room against the real pack, not the shrunk spendable clone"
        );
    }
}
