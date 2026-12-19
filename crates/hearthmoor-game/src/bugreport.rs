//! The F12 bug report. Pressing F12 writes a folder
//! `benilla-config/hearthmoor/bug-reports/<UTC yyyymmdd-hhmmss>/` (through
//! [`benilla_app::config_dir`], so it follows `BENILLA_HOME`) holding what a bug needs to be
//! reproduced, and says where in the Chronicle:
//!
//! - `screenshot.png`: the frame, written by the renderer a frame or two after the folder appears;
//! - `save.toml`: the game as the autosave would write it this instant, not as it was last written;
//! - `log.txt`: the log ring's last [`benilla_world::log_ring::CAPACITY`] lines, the same ones a
//!   crash report carries;
//! - `info.txt`: the build stamp, UTC time, uptime, zone, window, hero position and health, and
//!   the quests taken with their progress.
//!
//! A panic needs no key: the client's own hook ([`benilla_app`]'s crash report) writes
//! `benilla-config/Diagnostics/crash-<unix>.txt` with the backtrace and the same log lines.
//!
//! Test switches, read here:
//!
//! - `HEARTHMOOR_BUGREPORT_AT=<s>` makes one bug report that many real seconds into the run, as if
//!   F12 were pressed.
//! - `HEARTHMOOR_PANIC_AT=<s>` panics on purpose at that many real seconds, to prove the crash
//!   report. The run ends there: it is the point.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use benilla_world::build_id::BuildId;
use bevy::ecs::system::{EntityCommands, SystemParam};
use bevy::prelude::*;
use bevy::render::view::screenshot::{save_to_disk, Screenshot};
use bevy::window::PrimaryWindow;

use super::combat::HeroState;
use super::data::Zone;
use super::hero::Hero;
use super::quests::Quests;
use super::realm::Belongings;
use super::save::{self, SaveFile};
use super::skills::Skills;
use super::ui::Chronicle;

/// The key that takes a report. F12 is bound by nothing in the game and by no stock 1.12 default.
const KEY: KeyCode = KeyCode::F12;

/// A Chronicle line's colour: the log's grey-blue.
pub(super) const SAID: u32 = 0xA8C8F0;

pub(super) fn env_f32(key: &str) -> Option<f32> {
    std::env::var(key).ok().and_then(|v| v.parse().ok())
}

/// Spawns a primary-window screenshot request so callers share the capture path.
pub(super) fn spawn_screenshot<'a>(commands: &'a mut Commands) -> EntityCommands<'a> {
    commands.spawn(Screenshot::primary_window())
}

/// One quest's state in a live snapshot.
#[derive(Clone, Debug)]
pub(super) struct QuestEntry {
    pub(super) id: String,
    pub(super) done: bool,
    pub(super) progress: Vec<u32>,
}

/// Live game snapshot shared by the F12 bug report and the dev-only F1 note chat.
pub(super) struct Snapshot {
    pub(super) build: BuildId,
    pub(super) unix: u64,
    pub(super) zone: String,
    pub(super) window: Option<(u32, u32)>,
    /// WoW coordinates.
    pub(super) hero_at: Option<[f32; 3]>,
    pub(super) hp: f32,
    pub(super) max_hp: f32,
    pub(super) quests: Vec<QuestEntry>,
    pub(super) log: Vec<String>,
}

/// Queries and resources needed to capture a [`Snapshot`].
#[derive(SystemParam)]
pub(super) struct SnapshotParams<'w, 's> {
    build: Res<'w, BuildId>,
    zone: Res<'w, Zone>,
    state: Res<'w, HeroState>,
    quests: Res<'w, Quests>,
    window: Query<'w, 's, &'static Window, With<PrimaryWindow>>,
    hero: Query<'w, 's, &'static Transform, With<Hero>>,
}

impl SnapshotParams<'_, '_> {
    pub(super) fn capture(&self) -> Snapshot {
        let mut qsave = SaveFile::default();
        self.quests.write_save(&mut qsave);
        let quests = qsave
            .quests
            .into_iter()
            .map(|(id, q)| QuestEntry {
                id,
                done: q.done,
                progress: q.progress,
            })
            .collect();
        Snapshot {
            build: *self.build,
            unix: unix_now(),
            zone: self.zone.0.name.clone(),
            window: self.window.single().ok().map(|w| {
                (
                    w.resolution.physical_width(),
                    w.resolution.physical_height(),
                )
            }),
            hero_at: self.hero.single().ok().map(|t| {
                // The inverse of `units::wow_to_bevy`.
                let p = t.translation;
                [-p.z, -p.x, p.y]
            }),
            hp: self.state.hp,
            max_hp: self.state.max_hp,
            quests,
            log: benilla_world::log_ring::recent(),
        }
    }
}

#[derive(Resource)]
struct TimedReport(Option<f32>);

pub(super) fn plugin(app: &mut App) {
    app.insert_resource(TimedReport(env_f32("HEARTHMOOR_BUGREPORT_AT")))
        .add_systems(Update, report);
    if let Some(at) = env_f32("HEARTHMOOR_PANIC_AT") {
        app.add_systems(Update, move |time: Res<Time<Real>>| {
            if time.elapsed_secs() >= at {
                panic!(
                    "hearthmoor: HEARTHMOOR_PANIC_AT={at}: a deliberate panic to prove the crash report"
                );
            }
        });
    }
}

/// Everything `info.txt` says, gathered so formatting is pure.
struct Info<'a> {
    snap: &'a Snapshot,
    uptime_s: f32,
    purse: u32,
    save_version: u32,
    /// When the save on disk was last written, if there is one.
    disk_save_unix: Option<u64>,
}

fn info_text(i: &Info<'_>) -> String {
    let mut out = String::new();
    let s = i.snap;
    let b = &s.build;
    let _ = writeln!(out, "hearthmoor bug report");
    let _ = writeln!(out, "build:    {}", b.summary());
    let _ = writeln!(out, "version:  {}", b.version);
    let _ = writeln!(
        out,
        "describe: {}",
        if b.describe.is_empty() {
            "(none)"
        } else {
            b.describe
        }
    );
    let _ = writeln!(
        out,
        "sha:      {}",
        if b.sha.is_empty() { "(unknown)" } else { b.sha }
    );
    let _ = writeln!(out, "date:     {}", b.date);
    let _ = writeln!(out, "profile:  {}", b.profile);
    let _ = writeln!(out, "time:     {} UTC", utc_iso(s.unix));
    let _ = writeln!(out, "uptime:   {:.1} s", i.uptime_s);
    let _ = writeln!(out, "zone:     {}", s.zone);
    if let Some((w, h)) = s.window {
        let _ = writeln!(out, "window:   {w}x{h}");
    }
    match s.hero_at {
        Some([x, y, z]) => {
            let _ = writeln!(out, "hero at:  {x:.1}, {y:.1}, {z:.1} (WoW x, y, z)");
        }
        None => {
            let _ = writeln!(out, "hero at:  (no hero in the world)");
        }
    }
    let _ = writeln!(out, "health:   {:.0} / {:.0}", s.hp, s.max_hp);
    let _ = writeln!(
        out,
        "purse:    {} copper; save version {}",
        i.purse, i.save_version
    );
    match i.disk_save_unix {
        Some(t) => {
            let _ = writeln!(
                out,
                "disk save: written {} UTC (save.toml here is the state now)",
                utc_iso(t)
            );
        }
        None => {
            let _ = writeln!(out, "disk save: none yet (save.toml here is the state now)");
        }
    }
    let active: Vec<_> = s.quests.iter().filter(|q| !q.done).collect();
    let done = s.quests.iter().filter(|q| q.done).count();
    let _ = writeln!(out, "quests:   {} active, {done} done", active.len());
    for q in active {
        let _ = writeln!(out, "  {}: active, progress {:?}", q.id, q.progress);
    }
    out
}

/// `YYYYMMDD-HHMMSS` in UTC, the folder's name.
pub(super) fn folder_stamp(unix: u64) -> String {
    let (y, mo, d, h, mi, s) = civil(unix);
    format!("{y:04}{mo:02}{d:02}-{h:02}{mi:02}{s:02}")
}

/// `YYYY-MM-DD HH:MM:SS` in UTC.
pub(super) fn utc_iso(unix: u64) -> String {
    let (y, mo, d, h, mi, s) = civil(unix);
    format!("{y:04}-{mo:02}-{d:02} {h:02}:{mi:02}:{s:02}")
}

/// `YYYY-MM-DDTHH:MM:SSZ` in UTC (RFC 3339).
#[cfg(feature = "dev")]
pub(super) fn utc_rfc3339(unix: u64) -> String {
    let (y, mo, d, h, mi, s) = civil(unix);
    format!("{y:04}-{mo:02}-{d:02}T{h:02}:{mi:02}:{s:02}Z")
}

/// WARN and ERROR lines from a log-ring slice (`+{:9.3}s {:5} target: msg`).
#[cfg(feature = "dev")]
pub(super) fn recent_errors(log: &[String]) -> Vec<String> {
    log.iter()
        .filter(|line| is_warn_or_error(line))
        .cloned()
        .collect()
}

#[cfg(feature = "dev")]
fn is_warn_or_error(line: &str) -> bool {
    let Some(rest) = line.strip_prefix('+') else {
        return false;
    };
    let Some((_, after_time)) = rest.split_once("s ") else {
        return false;
    };
    let level = after_time.trim_start();
    level.starts_with("WARN ") || level.starts_with("ERROR ")
}

/// A Unix time as year, month, day, hour, minute, second in UTC (Hinnant's civil-from-days).
fn civil(unix: u64) -> (i64, i64, i64, u64, u64, u64) {
    let days = (unix / 86_400) as i64;
    let rem = unix % 86_400;
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    (year, month, day, rem / 3600, rem % 3600 / 60, rem % 60)
}

/// The first of `base`, `base-2`, `base-3`... that `taken` says is free, so two reports in one
/// second keep both.
pub(super) fn free_name(base: &str, taken: impl Fn(&str) -> bool) -> String {
    if !taken(base) {
        return base.to_owned();
    }
    (2u32..)
        .map(|n| format!("{base}-{n}"))
        .find(|name| !taken(name))
        .expect("a free name")
}

/// The game as the autosave would write it now: the same pieces `save::snapshot` gathers, which
/// is private to `save`.
fn live_save(skills: &Skills, quests: &Quests, b: &Belongings) -> SaveFile {
    let mut save = SaveFile {
        version: save::CURRENT,
        ..default()
    };
    skills.write_save(&mut save);
    quests.write_save(&mut save);
    save.name = Some(b.name.clone());
    save.money = b.money;
    save.items = Some(
        b.inv
            .items()
            .map(|(slot, s)| super::save::ItemSave {
                slot,
                entry: s.entry,
                count: s.count,
                lost: s.lost,
            })
            .collect(),
    );
    save
}

fn bug_reports_dir() -> Option<PathBuf> {
    benilla_app::config_dir().map(|h| h.join("hearthmoor").join("bug-reports"))
}

pub(super) fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Writes the three text files into a fresh folder under `root`; returns the folder.
fn write_folder(
    root: &Path,
    unix: u64,
    save_text: &str,
    log: &[String],
    info: &str,
) -> std::io::Result<PathBuf> {
    let name = free_name(&folder_stamp(unix), |n| root.join(n).exists());
    let dir = root.join(name);
    std::fs::create_dir_all(&dir)?;
    std::fs::write(dir.join("save.toml"), save_text)?;
    std::fs::write(dir.join("log.txt"), log.join("\n") + "\n")?;
    std::fs::write(dir.join("info.txt"), info)?;
    Ok(dir)
}

#[allow(clippy::too_many_arguments)]
fn report(
    keys: Res<ButtonInput<KeyCode>>,
    time: Res<Time<Real>>,
    mut timed_at: ResMut<TimedReport>,
    snapshot: SnapshotParams,
    skills: Res<Skills>,
    b: Res<Belongings>,
    mut chronicle: ResMut<Chronicle>,
    mut commands: Commands,
) {
    let uptime = time.elapsed_secs();
    let timed = timed_at.0.is_some_and(|at| uptime >= at);
    if !(keys.just_pressed(KEY) || timed) {
        return;
    }
    if timed {
        timed_at.0 = None;
    }
    let Some(root) = bugreports_dir_or_say(&mut chronicle) else {
        return;
    };
    // Capture before the Chronicle line below adds its own to the ring.
    let snap = snapshot.capture();
    let save = live_save(&skills, &snapshot.quests, &b);
    let Ok(save_text) = toml::to_string(&save) else {
        chronicle.say("Bug report not saved: the game would not serialize.", SAID);
        return;
    };
    let disk_save_unix = save_disk_time();
    let info = info_text(&Info {
        snap: &snap,
        uptime_s: uptime,
        purse: save.money,
        save_version: save.version,
        disk_save_unix,
    });
    match write_folder(&root, snap.unix, &save_text, &snap.log, &info) {
        Ok(dir) => {
            spawn_screenshot(&mut commands).observe(save_to_disk(dir.join("screenshot.png")));
            chronicle.say(format!("Bug report saved to {}", dir.display()), SAID);
        }
        Err(e) => {
            warn!(
                "hearthmoor: bug report not saved under {}: {e}",
                root.display()
            );
            chronicle.say(format!("Bug report not saved: {e}"), SAID);
        }
    }
}

fn bugreports_dir_or_say(chronicle: &mut Chronicle) -> Option<PathBuf> {
    let dir = bug_reports_dir();
    if dir.is_none() {
        chronicle.say("Bug report not saved: this run keeps no local state.", SAID);
    }
    dir
}

/// When the save file on disk was last written.
fn save_disk_time() -> Option<u64> {
    let path = benilla_app::config_dir()?
        .join("hearthmoor")
        .join("save.toml");
    let modified = std::fs::metadata(path).ok()?.modified().ok()?;
    modified
        .duration_since(UNIX_EPOCH)
        .ok()
        .map(|d| d.as_secs())
}

#[cfg(test)]
mod tests {
    use super::*;

    const BUILD: BuildId = BuildId {
        version: "0.2.0",
        describe: "v0.2.0-3-g0123456",
        sha: "0123456789abcdef0123456789abcdef01234567",
        short: "0123456",
        date: "2026-09-16",
        profile: "debug",
        project_dir: "",
        extended: true,
    };

    #[test]
    fn the_folder_is_named_by_the_utc_time() {
        assert_eq!(folder_stamp(0), "19700101-000000");
        // 2026-12-18 13:05:09 UTC.
        assert_eq!(folder_stamp(1_797_599_109), "20261218-130509");
        assert_eq!(utc_iso(1_797_599_109), "2026-12-18 13:05:09");
        // A leap day.
        assert_eq!(folder_stamp(1_709_164_800), "20240229-000000");
    }

    #[test]
    fn two_reports_in_one_second_keep_both() {
        let taken = ["a", "a-2"];
        assert_eq!(free_name("a", |n| taken.contains(&n)), "a-3");
        assert_eq!(free_name("b", |n| taken.contains(&n)), "b");
    }

    #[test]
    fn info_says_the_build_the_place_the_hero_and_the_open_quests() {
        let snap = Snapshot {
            build: BUILD,
            unix: 1_797_599_109,
            zone: "northshire".into(),
            window: Some((1280, 720)),
            hero_at: Some([-8913.2, -133.5, 82.3]),
            hp: 40.0,
            max_hp: 55.0,
            quests: vec![
                QuestEntry {
                    id: "wolves".into(),
                    done: false,
                    progress: vec![3],
                },
                QuestEntry {
                    id: "intro".into(),
                    done: true,
                    progress: vec![],
                },
            ],
            log: Vec::new(),
        };
        let text = info_text(&Info {
            snap: &snap,
            uptime_s: 30.04,
            purse: 42,
            save_version: save::CURRENT,
            disk_save_unix: None,
        });
        for needle in [
            "build:    0.2.0+3 · 0123456 · 2026-09-16 · debug · extended",
            "version:  0.2.0",
            "describe: v0.2.0-3-g0123456",
            "sha:      0123456789abcdef0123456789abcdef01234567",
            "date:     2026-09-16",
            "profile:  debug",
            "time:     2026-12-18 13:05:09 UTC",
            "uptime:   30.0 s",
            "zone:     northshire",
            "window:   1280x720",
            "hero at:  -8913.2, -133.5, 82.3",
            "health:   40 / 55",
            "purse:    42 copper",
            "disk save: none yet",
            "quests:   1 active, 1 done",
            "  wolves: active, progress [3]",
        ] {
            assert!(text.contains(needle), "missing {needle:?} in:\n{text}");
        }
        assert!(!text.contains("intro:"), "a finished quest is only counted");
    }

    #[test]
    fn the_folder_holds_the_files_and_never_overwrites() {
        let root =
            std::env::temp_dir().join(format!("hearthmoor-bugreport-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let log = vec!["+ 1.0s INFO hearthmoor: a".to_owned(), "b".to_owned()];
        let one = write_folder(&root, 1_797_599_109, "version = 3\n", &log, "info\n").unwrap();
        let two = write_folder(&root, 1_797_599_109, "version = 3\n", &log, "info\n").unwrap();
        assert_eq!(one.file_name().unwrap(), "20261218-130509");
        assert_eq!(two.file_name().unwrap(), "20261218-130509-2");
        assert_eq!(
            std::fs::read_to_string(one.join("log.txt")).unwrap(),
            "+ 1.0s INFO hearthmoor: a\nb\n"
        );
        assert_eq!(
            std::fs::read_to_string(one.join("save.toml")).unwrap(),
            "version = 3\n"
        );
        let _ = std::fs::remove_dir_all(&root);
    }
}
