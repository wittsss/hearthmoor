//! Switches for a run nobody plays, to check the game from its log and its pictures:
//!
//! - `HEARTHMOOR_AUTOFIGHT=1` engages the nearest creature whenever the hero stands idle.
//! - `HEARTHMOOR_AUTOQUEST=1` plays the quests: talks, accepts, fights what each objective asks,
//!   rests when hurt, hands in. `HEARTHMOOR_EXIT_WHEN_DONE=1` quits once every quest is done.
//! - `HEARTHMOOR_TOUR=1` stands the hero beside each quest person in turn, logs whether they stand
//!   indoors, and takes a picture of each, then quits.
//! - `HEARTHMOOR_SPEED=<x>` runs game time `x` times as fast.
//! - `HEARTHMOOR_SHOTS=<dir>` writes pictures there: the first offer, the first hand-in, every
//!   `HEARTHMOOR_SHOT_EVERY` seconds (default 90) and the end.
//! - `HEARTHMOOR_SHOT=<png>` writes one picture at `HEARTHMOOR_SHOT_AT` seconds (default 30) and
//!   quits two seconds later.
//! - `HEARTHMOOR_MAX_S=<s>` quits after that many real seconds.
//! - `HEARTHMOOR_DIE_AT=<s>[,<s>...]` drops the hero's health to nothing once at each of those
//!   real seconds in (`40,70,100` kills three times; a single number kills once).
//! - `HEARTHMOOR_OPEN=1` opens the stock bags and character window ten seconds in.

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
use super::hero::{Hero, MoveOrder};
use super::npcs::{Npc, TalkOrder};
use super::quests::{Objective, Quests};
use super::skills::{Skill, Skills};
use super::ui::Chronicle;
use super::units::{flat, Fx};

fn env_on(key: &str) -> bool {
    std::env::var(key).as_deref() == Ok("1")
}

fn env_f32(key: &str) -> Option<f32> {
    std::env::var(key).ok().and_then(|v| v.parse().ok())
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
    if let Some(speed) = env_f32("HEARTHMOOR_SPEED") {
        app.add_systems(Startup, move |mut t: ResMut<Time<Virtual>>| {
            t.set_relative_speed(speed.clamp(0.1, 8.0));
        });
    }
    app.init_resource::<Shots>()
        .add_systems(PostUpdate, (take_shots, deadline));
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
                skill, min_targets, ..
            } if Skill::from_key(skill) == Some(Skill::ThunderClap)
                && *min_targets > 1
                && quests.have(q, i, skills) < o.need() =>
            {
                Some(*min_targets)
            }
            _ => None,
        })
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
                && zone.item(s.entry).is_some_and(|d| d.inventory_type != 0)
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
    real: Res<Time<Real>>,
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
    (mut talk, mut order): (ResMut<TalkOrder>, ResMut<MoveOrder>),
    hero: Query<(Entity, &Transform), With<Hero>>,
    npcs: Query<(Entity, &Npc, &Transform), Without<Hero>>,
    creatures: Query<(Entity, &Transform, &Creature), Without<Hero>>,
    (mut looting, corpses, purse, mut requests, shop, mut sales, tables): Trade,
) {
    let now = real.elapsed_secs();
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

    // A window open: read it, then press what a player would.
    if let Some(open) = &dialog.open {
        bot.reading += real.delta_secs();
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

    // Abilities: pressed as a player would, the moment each is ready and a fight is on; a crowd
    // clap waits for the crowd.
    let crowd = crowd_goal(&quests, &skills);
    let near = creatures
        .iter()
        .filter(|(_, tf, c)| c.alive() && flat(tf.translation - me.translation).length() < 7.5)
        .count() as u32;
    // A single-target ability waits until the target is in swing reach, as a player's press would.
    let in_reach = target.attacking
        && target
            .entity
            .and_then(|e| creatures.get(e).ok())
            .is_some_and(|(_, tf, c)| {
                flat(tf.translation - me.translation).length() - c.radius <= combat::MELEE_REACH
            });
    for a in &mut state.abilities {
        if !a.unlocked || a.left > 0.0 {
            continue;
        }
        match (a.skill, crowd) {
            (Skill::ThunderClap, Some(n)) => {
                if near >= n {
                    a.pressed = true;
                }
            }
            _ => {
                if in_reach {
                    a.pressed = true;
                }
            }
        }
    }

    // Rest when hurt and nothing is on the hero.
    let hunted = creatures.iter().any(|(_, _, c)| c.mode == Mode::Chase);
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
    // with the window's own requests and close it.
    if looting.is_open() {
        let opened = *bot.loot_window.get_or_insert(now);
        shots.ask(now, 0.4, "loot_window");
        if now - opened > 1.0 {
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

#[cfg(test)]
mod tests {
    use super::*;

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
}
