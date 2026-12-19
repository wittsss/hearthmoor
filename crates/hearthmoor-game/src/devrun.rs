//! Switches for a run nobody plays, to check the game from its log and its pictures:
//!
//! - `HEARTHMOOR_AUTOFIGHT=1` engages the nearest creature whenever the hero stands idle.
//! - `HEARTHMOOR_AUTOQUEST=1` plays the quests: talks, accepts, fights what each objective asks,
//!   rests when hurt, hands in. `HEARTHMOOR_EXIT_WHEN_DONE=1` quits once every quest is done.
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

use super::inventory::{PACK_FIRST, SLOTS};
use super::loot::{Loot, LootRequests, Looting};
use super::realm::Belongings;
use super::vendor::{Shop, VendorRequests};
use benilla_app::host::{ClientCommand, RepairTables};
use benilla_world::world_point::WorldPoint;
use bevy::prelude::*;
use bevy::render::view::screenshot::{save_to_disk, Screenshot};

use super::combat::{self, HeroState, Target};
use super::creatures::{Creature, Mode};
use super::data::Zone;
use super::dialog::{self, Action, Dialog, Page};
use super::effects::{Afflictions, Effects};
use super::hero::{Hero, MoveOrder};
use super::npcs::{Npc, TalkOrder};
use super::quests::{Killed, Objective, Quests};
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
    if env_on("HEARTHMOOR_AUTOQUEST") {
        app.init_resource::<Bot>().add_systems(
            Update,
            (autoquest.after(after_input), wear_rewards, log_gear),
        );
    }
    if env_on("HEARTHMOOR_OPEN") {
        app.add_systems(Update, open_windows);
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
        if !env_on("HEARTHMOOR_AUTOQUEST") {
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
const BOT_SELL_AT: usize = 3;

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

#[derive(Resource, Default)]
pub(super) struct Bot {
    /// Seconds the open window has been read for; the bot "reads" before it clicks.
    reading: f32,
    resting: bool,
    was_dead: bool,
    done_at: Option<f32>,
    /// When the open loot window was first seen.
    loot_window: Option<f32>,
    /// Asked the open vendor for repairs already.
    repair_asked: bool,
    /// A log line once per decision, not per frame.
    said: String,
}

impl Bot {
    fn say(&mut self, what: String) {
        if self.said != what {
            info!("bot: {what}");
            self.said = what;
        }
    }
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

/// Picks the next ability for the bot to press, at most one at a time so a setup lands before its
/// payoff. Uses only each ability's data, never a kit's names:
/// 1. A reactive payoff whose required effect is on the hero (e.g. Revenge during an Opening).
/// 2. An area ability when enough foes are near (2+, or the open crowd quest's count).
/// 3. A single-target ability that applies an effect the target lacks (e.g. Rend when not bleeding).
/// 4. An area setup on a single foe in reach when no crowd quest is holding it and it sets a new
///    effect (e.g. Thunder Clap to Daze before Heroic Strike).
/// 5. A payoff ability whose target effect is up (e.g. Heroic Strike on a Dazed or Bleeding foe).
/// 6. Any plain single-target blow in reach (e.g. Heroic Strike before setups unlock or while they
///    cool).
fn choose_ability(
    state: &HeroState,
    target_fx: Option<&Effects>,
    in_reach: bool,
    in_fight: bool,
    near_within: impl Fn(f32) -> u32,
    crowd: Option<u32>,
) -> Option<usize> {
    if state.abilities.iter().any(|a| a.pressed) {
        return None;
    }
    let ready = |i: usize| {
        let a = &state.abilities[i];
        a.unlocked && a.left == 0.0 && state.resource >= a.def.cost
    };
    let sets_new = |def: &super::abilities::AbilityDef| {
        !def.applies.is_empty()
            && def
                .applies
                .iter()
                .any(|ap| target_fx.is_none_or(|fx| !fx.has(ap.effect)))
    };

    // 1. Reactive payoff (needs an effect on the hero, e.g. Revenge during an Opening).
    if in_reach {
        if let Some(i) = (0..state.abilities.len()).find(|&i| {
            let def = state.abilities[i].def;
            ready(i) && def.requires_effect.is_some() && def.missing(&state.effects).is_none()
        }) {
            return Some(i);
        }
    }
    // 2. Area ability on a group (2+, or the open crowd quest's count).
    let need = crowd.unwrap_or(2);
    if crowd.is_some() || in_fight {
        if let Some(i) = (0..state.abilities.len()).find(|&i| {
            let def = state.abilities[i].def;
            ready(i)
                && def.requires_effect.is_none()
                && def.radius.is_some_and(|r| near_within(r) >= need)
        }) {
            return Some(i);
        }
    }
    if !in_reach {
        return None;
    }
    // 3. Single-target setup that puts a new effect on the target (e.g. Rend when not bleeding).
    if let Some(i) = (0..state.abilities.len()).find(|&i| {
        let def = state.abilities[i].def;
        ready(i) && def.requires_effect.is_none() && def.radius.is_none() && sets_new(def)
    }) {
        return Some(i);
    }
    // 4. Area setup on one foe when no crowd quest is saving it (e.g. Thunder Clap to Daze).
    if crowd.is_none() {
        if let Some(i) = (0..state.abilities.len()).find(|&i| {
            let def = state.abilities[i].def;
            ready(i) && def.requires_effect.is_none() && def.radius.is_some() && sets_new(def)
        }) {
            return Some(i);
        }
    }
    // 5. Payoff whose target effect is up (e.g. Heroic Strike on Dazed or Bleeding).
    if let Some(i) = (0..state.abilities.len()).find(|&i| {
        let def = state.abilities[i].def;
        ready(i)
            && def.requires_effect.is_none()
            && def.radius.is_none()
            && def.payoff(&state.effects, target_fx)
    }) {
        return Some(i);
    }
    // 6. Fallback plain blow (e.g. Heroic Strike before setups unlock or while they cool).
    (0..state.abilities.len()).find(|&i| {
        let def = state.abilities[i].def;
        ready(i) && def.requires_effect.is_none() && def.radius.is_none() && def.hit.is_some()
    })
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
    mut later: Local<Vec<(f32, String)>>,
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
    if *seen == b.rev {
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
    known.extend(
        b.inv
            .items()
            .filter(|(slot, _)| *slot < super::inventory::EQUIP_END)
            .map(|(_, s)| s.entry),
    );
    let wearable: Vec<u8> = b
        .inv
        .items()
        .filter(|(slot, s)| {
            *slot >= super::inventory::PACK_FIRST
                && zone.item(s.entry).is_some_and(|d| {
                    d.inventory_type != 0 && super::inventory::meets_requirement(d, &skills).is_ok()
                })
                && known.insert(s.entry)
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
    }
    shots.ask(now, 2.2, &format!("worn_r{}", b.rev));
    *wait = Some((now + 3.0, b.rev));
}

/// Plays the quest chain.
#[allow(clippy::too_many_arguments)]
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
    (mut talk, mut order, mut style, afflictions): (
        ResMut<TalkOrder>,
        ResMut<MoveOrder>,
        ResMut<CombatStyle>,
        Res<Afflictions>,
    ),
    hero: Query<(Entity, &Transform), With<Hero>>,
    npcs: Query<(Entity, &Npc, &Transform), Without<Hero>>,
    creatures: Query<(Entity, &Transform, &Creature), Without<Hero>>,
    (mut looting, corpses, purse, mut requests, shop, mut sales, tables): Trade,
) {
    let now = real.elapsed_secs();
    let game_now = game.elapsed_secs();
    if quests.all_done() {
        if bot.done_at.is_none() {
            bot.done_at = Some(now);
            info!("bot: every quest is done");
            info!(
                "bot: purse {}, pack {} stacks",
                super::loot::coins(purse.money),
                purse.inv.items().count()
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
        return;
    }
    bot.was_dead = false;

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
                .find(|p| !matches!(p, Page::Progress(_)))
                .map_or(Action::Close, Action::Show),
            Page::Offer(id) => {
                shots.ask(now, 0.0, "offer");
                Action::Accept(id.clone())
            }
            Page::Complete(id) => {
                shots.ask(now, 0.0, "complete");
                Action::Complete(id.clone())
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

    // The stance a level objective needs (Strength 5 is trained Aggressive), else Accurate.
    let wanted = style_goal(&quests, &skills).unwrap_or_default();
    if *style != wanted {
        *style = wanted;
    }

    // Abilities: pressed in linked order, one at a time, so setups land before payoffs.
    let crowd = crowd_goal(&quests, &skills);
    let hunted = creatures.iter().any(|(_, _, c)| c.mode == Mode::Chase);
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
        if let Some(i) = choose_ability(
            &state,
            target_fx,
            in_reach,
            target.attacking || hunted,
            near_within,
            crowd,
        ) {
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
    if !hunted && state.hp < state.max_hp * 0.5 {
        bot.resting = true;
    }
    if bot.resting {
        if hunted || state.hp >= state.max_hp * 0.95 {
            bot.resting = false;
        } else {
            bot.say("rests".into());
            target.attacking = false;
            order.0 = None;
            return;
        }
    }

    // Busy: walking to someone, a shop about to open, or in a fight.
    if talk.0.is_some() || dialog.trade.is_some() {
        return;
    }
    let fighting = target
        .entity
        .filter(|_| target.attacking)
        .and_then(|e| creatures.get(e).ok())
        .is_some_and(|(_, _, c)| c.alive());
    if fighting {
        return;
    }

    // Loot what lies near through the stock loot window: open it, look, then take everything
    // with the window's own requests and close it (timed in game seconds so speed does not drift).
    if looting.is_open() {
        let opened = *bot.loot_window.get_or_insert(game_now);
        shots.ask(now, 0.4, "loot_window");
        if game_now - opened > 1.0 {
            requests.0.push(ClientCommand::LootMoney);
            for slot in 0..16 {
                requests.0.push(ClientCommand::AutostoreLootItem { slot });
            }
            requests.0.push(ClientCommand::LootRelease { guid: 0 });
            bot.loot_window = None;
        }
        return;
    }
    bot.loot_window = None;
    if looting.walk_to.is_some() {
        return;
    }

    // A pack nearly full of junk goes to the nearest vendor: sell every grey item, then move on.
    let free = (PACK_FIRST..SLOTS as u8)
        .filter(|s| purse.inv.get(*s).is_none())
        .count();
    let junk: Vec<u64> = purse
        .inv
        .items()
        .filter(|(slot, st)| {
            *slot >= PACK_FIRST
                && zone
                    .item(st.entry)
                    .is_some_and(|d| d.quality == 0 && d.sell_price > 0)
        })
        .map(|(_, st)| st.guid)
        .collect();
    // Worn gear half gone (or broken) wants an armorer.
    let worn_out = purse.inv.equipped().any(|(_, st)| {
        zone.item(st.entry)
            .is_some_and(|d| d.max_durability > 0 && st.lost * 2 >= d.max_durability)
    });
    if !shop.is_open() {
        bot.repair_asked = false;
    }
    // What mending everything worn or carried costs now.
    let bill: u32 = super::durability::to_mend(&purse.inv, 0)
        .iter()
        .map(|(_, st)| super::durability::cost(tables.as_deref(), &zone, st))
        .sum();
    // A repair trip needs the purse to cover the bill, or junk to sell for it; a vendor refuses
    // a bill the purse cannot pay, so a broke hero would walk back and forth for nothing.
    let repair_trip = wants_repair_trip(worn_out, bill, purse.money, !junk.is_empty());
    if shop.is_open() {
        // Opening: the stock goes out next frame.
        if shop.guid().is_none() {
            return;
        }
        // Junk first, so the bill is paid from what it fetches.
        if !junk.is_empty() {
            bot.say(format!("sells {} junk", junk.len()));
            if let Some(vendor) = shop.guid() {
                for g in junk {
                    sales.0.push(ClientCommand::SellItem {
                        vendor,
                        item_guid: g,
                        count: 0,
                    });
                }
            }
            return;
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
    } else if (free <= BOT_SELL_AT && !junk.is_empty()) || repair_trip {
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
        .map(|(e, tf)| (e, flat(tf.translation - me.translation).length()))
        .filter(|(_, d)| *d < BOT_LOOT_RANGE)
        .min_by(|a, b| a.1.total_cmp(&b.1));
    if let Some((e, _)) = corpse {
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
        .find(|q| quests.available(q) && person(q.giver).is_some())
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
    // The nearest fitting foe; for a crowd, one standing among others.
    let pick = creatures
        .iter()
        .filter(|(_, _, c)| c.alive() && (foes.is_empty() || foes.contains(&c.entry)))
        .map(|(e, tf, _)| {
            let d = flat(tf.translation - me.translation).length();
            let company = if crowd.is_some() {
                creatures
                    .iter()
                    .filter(|(_, o, c)| {
                        c.alive() && flat(o.translation - tf.translation).length() < 9.0
                    })
                    .count() as f32
            } else {
                0.0
            };
            (e, d - company * 25.0)
        })
        .min_by(|a, b| a.1.total_cmp(&b.1));
    if let Some((e, _)) = pick {
        target.engage(e);
        order.0 = None;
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
    /// Copper that went out. The bot buys nothing, so this is its repair bills.
    spent: u64,
}

impl Tally {
    /// What happened after `start`.
    fn since(&self, start: &Tally) -> Tally {
        Tally {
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
}

/// A quest taken, waiting for its hand-in.
struct Taken {
    id: String,
    title: String,
    game_s: f64,
    real_s: f64,
    at: Tally,
}

#[derive(Clone, Copy)]
struct Start {
    game_s: f64,
    real_s: f64,
    xp: [u64; SKILL_COUNT],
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
        })
    }
}

/// What the tracker cannot see: the settings and the end state of the hero.
struct RunExtra {
    speed: f32,
    load_real_s: f64,
    levels: [u32; SKILL_COUNT],
    copper_end: u32,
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

const QUEST_HEADER: [&str; 18] = [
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
    "xp_total",
    "copper_gained",
    "copper_spent",
    "overlaps",
];

const RUN_HEADER: [&str; 20] = [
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
    "copper_end",
    "copper_gained",
    "repair_copper",
];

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
            t.xp_total().to_string(),
            t.gained.to_string(),
            t.spent.to_string(),
            overlapping.join(" "),
        ]));
    }
    out
}

/// The per-run file: a header and the run's one row.
fn run_csv(r: &RunRow) -> String {
    let mut out = csv_line(&RUN_HEADER);
    out.push_str(&csv_line(&[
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
        r.copper_end.to_string(),
        r.totals.gained.to_string(),
        r.totals.spent.to_string(),
    ]));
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
            "balance: quest {} {:?} handed in: {:.1} game s, {:.1} real s, {} deaths, {} kills, {} xp, +{}c",
            r.n,
            r.title,
            r.game_s,
            r.real_s,
            r.tally.deaths,
            r.tally.kills,
            r.tally.xp_total(),
            r.tally.gained
        );
    }
    let done = quests.all_done();
    if done || exiting {
        bal.tracker.finish(&obs, done);
        let extra = RunExtra {
            speed: game_speed().unwrap_or(1.0),
            load_real_s: bal.load_real_s,
            levels: Skill::ALL.map(|s| skills.level(s)),
            copper_end: purse.money,
        };
        bal.write(extra);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
            quests,
        }
    }

    #[test]
    fn a_quest_row_counts_what_happened_between_its_accept_and_its_hand_in() {
        use Status::{Active, Done, Open};
        let mut t = Tracker::default();
        t.begin(&obs(
            10.0,
            [100, 0, 0, 0, 0],
            50,
            false,
            0,
            &[view(1, "a", Open)],
        ));
        // Quest 1 taken, a kill, a win of 30c.
        let q = [view(1, "a", Active), view(2, "b", Open)];
        assert!(t
            .observe(&obs(20.0, [100, 0, 0, 0, 0], 50, false, 0, &q))
            .is_empty());
        assert!(t
            .observe(&obs(30.0, [140, 5, 0, 17, 0], 80, false, 1, &q))
            .is_empty());
        // A death, then a repair bill of 20c, then the hand-in with a reward of 10 XP.
        assert!(t
            .observe(&obs(40.0, [140, 5, 0, 17, 0], 80, true, 0, &q))
            .is_empty());
        assert!(t
            .observe(&obs(50.0, [140, 5, 0, 17, 0], 60, false, 0, &q))
            .is_empty());
        let q = [view(1, "a", Done), view(2, "b", Active)];
        let closed = t.observe(&obs(60.0, [150, 5, 0, 17, 0], 60, false, 0, &q));
        assert_eq!(closed.len(), 1);
        let r = &closed[0];
        assert_eq!((r.n, r.id.as_str()), (1, "a"));
        assert_eq!((r.accepted_s, r.game_s, r.real_s), (10.0, 40.0, 20.0));
        assert_eq!(
            r.tally,
            Tally {
                deaths: 1,
                kills: 1,
                xp: [50, 5, 0, 17, 0],
                gained: 30,
                spent: 20
            }
        );
        // Quest 2 starts from a fresh baseline: nothing of quest 1 leaks into it.
        let q = [view(1, "a", Done), view(2, "b", Done)];
        let closed = t.observe(&obs(70.0, [150, 9, 0, 17, 12], 61, false, 2, &q));
        assert_eq!(closed[0].tally.xp, [0, 4, 0, 0, 12]);
        assert_eq!((closed[0].tally.kills, closed[0].tally.gained), (2, 1));
        assert_eq!(closed[0].tally.deaths, 0);
        // A done quest is not recorded twice.
        assert!(t
            .observe(&obs(80.0, [150, 9, 0, 17, 12], 61, false, 0, &q))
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
        t.observe(&obs(1900.0, [900, 90, 0, 0, 0], 120, false, 4, &q));
        t.finish(&obs(1900.0, [900, 90, 0, 0, 0], 120, false, 0, &q), true);
        // After the end nothing counts.
        t.observe(&obs(2500.0, [9000, 90, 0, 50, 50], 0, true, 40, &q));
        let extra = RunExtra {
            speed: 3.0,
            load_real_s: 12.5,
            levels: [7, 3, 2, 4, 2],
            copper_end: 120,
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
        assert_eq!(lines[0].split(',').count(), RUN_HEADER.len());
        assert_eq!(lines[1].split(',').count(), RUN_HEADER.len());
        assert_eq!(
            lines[1],
            "20261218-120000,1,3,12.5,1800.0,900.0,1,0,4,990,1980.0,0.00,7,3,2,4,2,120,120,0"
        );
        // No end, no row.
        let mut t = Tracker::default();
        t.begin(&obs(0.0, [0; SKILL_COUNT], 0, false, 0, &[]));
        let extra = RunExtra {
            speed: 1.0,
            load_real_s: 0.0,
            levels: [1; SKILL_COUNT],
            copper_end: 0,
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
                xp: [10, 20, 4, 17, 12],
                gained: 33,
                spent: 7,
            },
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
            "r,1,q1,Plain,0.0,100.0,33.3,1,6,10,20,4,17,12,63,33,7,2"
        );
        // A quoted title keeps its comma and doubles its quote; quests 1 and 2 overlap in time.
        assert_eq!(
            lines[2],
            "r,2,q2,\"Say \"\"Hi\"\", Marshal\",50.0,100.0,33.3,1,6,10,20,4,17,12,63,33,7,1"
        );
        assert_eq!(
            lines[3],
            "r,3,q3,Later,200.0,10.0,3.3,1,6,10,20,4,17,12,63,33,7,"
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
}
