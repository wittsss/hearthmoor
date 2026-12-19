//! Dev-only in-game developer note chat (`F1`). Compiled only when the `dev` cargo feature is on;
//! player builds (`--no-default-features`) contain none of it.
//!
//! Pressing `F1` first captures the current primary-window frame (`Screenshot::primary_window()`,
//! via [`super::bugreport::spawn_screenshot`]) while the chat panel remains hidden. Only after
//! [`ScreenshotCaptured`] arrives does the panel open with a thumbnail of that capture, a
//! single-line text field, and a Send button.
//!
//! While the chat is open, [`process_keyboard`] runs in `PreUpdate` after
//! `bevy::ui::UiSystems::Focus` to consume this frame's `KeyboardInput` events into the note
//! buffer, neutralize every `WindowEvent::KeyboardInput` in place (so `benilla-app`'s input
//! records and stock 1.12 bindings never see them without re-delivering non-keyboard window events
//! to `bevy_picking`), and swallow `ButtonInput<KeyCode>` and `ButtonInput<Key>` (so no
//! `hearthmoor-game` system reacts to typing, movement, camera, Tab, abilities, crafting, or
//! dialog keys). Keys that open or close the chat (`F1`, `Enter`, `Escape`) stay suppressed until
//! their release arrives.
//!
//! Sending (Enter or the Send button) writes `<UTC yyyymmdd-hhmmss>.png` and `<same>.json` under
//! `HEARTHMOOR_DEVNOTES_DIR` (default `<repo root>/.devnotes/`). Escape discards the note without
//! writing anything.
//!
//! Test switches (dev builds only):
//! - `HEARTHMOOR_DEVNOTES_DIR=<dir>`: overrides the output directory.
//! - `HEARTHMOOR_DEVNOTE_AT=<s>`: injects F1, types `HEARTHMOOR_DEVNOTE_TEXT` (default
//!   `"devchat test wwww"`), then presses Enter at that many real seconds in-world.
//! - `HEARTHMOOR_DEVNOTE_TEXT=<text>`: text typed by `HEARTHMOOR_DEVNOTE_AT`.
//! - `HEARTHMOOR_DEVNOTE_ESC_AT=<s>`: injects F1, then Escape, and logs whether stock
//!   `GameMenuFrame` is shown afterward.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use benilla_app::host::{HostedVm, LoadingScreen};
use bevy::asset::RenderAssetUsages;
use bevy::diagnostic::FrameCount;
use bevy::ecs::message::MessageCursor;
use bevy::input::keyboard::{Key, KeyCode, KeyboardInput, NativeKey, NativeKeyCode};
use bevy::input::ButtonState;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use bevy::render::view::screenshot::ScreenshotCaptured;
use bevy::window::WindowEvent;
use serde::Serialize;

use super::bugreport::{self, Snapshot, SnapshotParams};
use super::hero::Hero;
use super::settings::SettingsMenu;
use super::ui::{self, Chronicle};

/// The key that opens the dev note chat. Cleared from stock 1.12 (`TARGETSELF`) in `stockui.rs`
/// under `#[cfg(feature = "dev")]`.
const OPEN_KEY: KeyCode = KeyCode::F1;

/// Maximum characters kept in a single-line note buffer.
const MAX_NOTE_CHARS: usize = 500;

/// Default output folder in dev builds (gitignored: screenshots contain Blizzard art).
const DEFAULT_DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../.devnotes");

pub(super) fn plugin(app: &mut App) {
    app.init_resource::<DevChat>()
        .add_systems(Startup, setup_ui)
        .add_systems(
            PreUpdate,
            process_keyboard.after(bevy::ui::UiSystems::Focus),
        )
        .add_systems(Update, (handle_actions, sync_ui).chain());

    let note_at = bugreport::env_f32("HEARTHMOOR_DEVNOTE_AT");
    let esc_at = bugreport::env_f32("HEARTHMOOR_DEVNOTE_ESC_AT");
    if note_at.is_some() || esc_at.is_some() {
        let note_text = std::env::var("HEARTHMOOR_DEVNOTE_TEXT")
            .ok()
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "devchat test wwww".to_owned());
        app.insert_resource(TestDriver::new(note_at, note_text, esc_at))
            .add_systems(
                PreUpdate,
                inject_test_input
                    .after(bevy::ui::UiSystems::Focus)
                    .before(process_keyboard)
                    .run_if(benilla_app::host::ingame_ui_up),
            )
            .add_systems(
                Update,
                check_esc_menu
                    .after(handle_actions)
                    .run_if(benilla_app::host::ingame_ui_up),
            );
    }
}

struct PendingNote {
    text: String,
    snap: Snapshot,
    image: image::RgbImage,
    thumbnail: Handle<Image>,
    requested_frame: u32,
    opened_frame: u32,
}

enum Phase {
    Closed,
    Capturing { requested_frame: u32 },
    Open(Box<PendingNote>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PendingAction {
    Send,
    Cancel,
}

#[derive(Resource)]
struct DevChat {
    phase: Phase,
    pending_capture: bool,
    pending_action: Option<PendingAction>,
    /// Keys that opened or closed the chat stay neutralized until their release arrives.
    suppress_until_release: HashSet<KeyCode>,
    ui_dirty: bool,
}

impl Default for DevChat {
    fn default() -> Self {
        Self {
            phase: Phase::Closed,
            pending_capture: false,
            pending_action: None,
            suppress_until_release: HashSet::new(),
            ui_dirty: false,
        }
    }
}

impl DevChat {
    fn is_open(&self) -> bool {
        matches!(self.phase, Phase::Open(_))
    }

    fn is_closed(&self) -> bool {
        matches!(self.phase, Phase::Closed)
    }
}

#[derive(Component)]
struct DevChatRoot;
#[derive(Component)]
struct DevChatThumb;
#[derive(Component)]
struct DevChatInputText;
#[derive(Component, Clone, Copy)]
enum DevChatAction {
    Send,
    Cancel,
}

fn setup_ui(mut commands: Commands, assets: Res<AssetServer>) {
    let font: Handle<Font> = assets.load("mpq://Fonts/FRIZQT__.TTF");
    let f = &font;

    commands
        .spawn((
            ui::panel(Node {
                position_type: PositionType::Absolute,
                top: Val::Px(120.0),
                left: Val::Percent(50.0),
                margin: UiRect::left(Val::Px(-240.0)),
                width: Val::Px(480.0),
                padding: UiRect::all(Val::Px(12.0)),
                row_gap: Val::Px(10.0),
                flex_direction: FlexDirection::Column,
                display: Display::None,
                ..default()
            }),
            GlobalZIndex(600),
            DevChatRoot,
        ))
        .with_children(|p| {
            // Header row.
            p.spawn(Node {
                justify_content: JustifyContent::SpaceBetween,
                align_items: AlignItems::Center,
                ..default()
            })
            .with_children(|hdr| {
                hdr.spawn(Node {
                    column_gap: Val::Px(10.0),
                    align_items: AlignItems::Baseline,
                    ..default()
                })
                .with_children(|left| {
                    left.spawn(ui::text(f, "DEV NOTE", 17.0, ui::GOLD));
                    left.spawn(ui::text(f, "Enter: send   Esc: cancel", 11.0, ui::DIM));
                });
                hdr.spawn((
                    Button,
                    ui::panel(Node {
                        padding: UiRect::axes(Val::Px(9.0), Val::Px(2.0)),
                        ..default()
                    }),
                    DevChatAction::Cancel,
                ))
                .with_children(|b| {
                    b.spawn(ui::text(f, "X", 13.0, ui::TEXT));
                });
            });

            // Screenshot thumbnail.
            p.spawn(Node {
                width: Val::Percent(100.0),
                justify_content: JustifyContent::Center,
                ..default()
            })
            .with_children(|wrap| {
                wrap.spawn((
                    Node {
                        width: Val::Px(240.0),
                        height: Val::Px(135.0),
                        border: UiRect::all(Val::Px(1.0)),
                        ..default()
                    },
                    BorderColor::all(ui::rgb(ui::EDGE)),
                    BackgroundColor(ui::rgb(ui::BAR_BG)),
                    ImageNode::default(),
                    DevChatThumb,
                ));
            });

            // Single-line input box and Send button.
            p.spawn(Node {
                width: Val::Percent(100.0),
                column_gap: Val::Px(8.0),
                align_items: AlignItems::Center,
                ..default()
            })
            .with_children(|row| {
                row.spawn((
                    Node {
                        flex_grow: 1.0,
                        flex_basis: Val::Px(0.0),
                        height: Val::Px(32.0),
                        padding: UiRect::axes(Val::Px(8.0), Val::Px(4.0)),
                        border: UiRect::all(Val::Px(1.0)),
                        align_items: AlignItems::Center,
                        overflow: Overflow::clip(),
                        ..default()
                    },
                    BackgroundColor(ui::rgb(ui::BAR_BG)),
                    BorderColor::all(ui::rgb(ui::EDGE)),
                ))
                .with_children(|field| {
                    field.spawn((
                        ui::text(f, "Type a dev note...", 13.0, ui::DIM),
                        DevChatInputText,
                    ));
                });

                row.spawn((
                    Button,
                    ui::panel(Node {
                        height: Val::Px(32.0),
                        padding: UiRect::axes(Val::Px(14.0), Val::Px(4.0)),
                        justify_content: JustifyContent::Center,
                        align_items: AlignItems::Center,
                        ..default()
                    }),
                    DevChatAction::Send,
                ))
                .with_children(|b| {
                    b.spawn(ui::text(f, "Send", 13.0, ui::GOLD));
                });
            });
        });
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EditOutcome {
    None,
    Changed,
    Submit,
    Cancel,
}

fn apply_key_event(buf: &mut String, ev: &KeyboardInput) -> EditOutcome {
    if ev.state != ButtonState::Pressed {
        return EditOutcome::None;
    }
    match ev.key_code {
        KeyCode::Escape => return EditOutcome::Cancel,
        KeyCode::Enter | KeyCode::NumpadEnter => return EditOutcome::Submit,
        KeyCode::Backspace => {
            return if buf.pop().is_some() {
                EditOutcome::Changed
            } else {
                EditOutcome::None
            };
        }
        KeyCode::Tab => return EditOutcome::None,
        _ => {}
    }
    let text = match ev.text.as_deref() {
        Some(t) => Some(t),
        None => match &ev.logical_key {
            Key::Character(s) => Some(s.as_str()),
            Key::Space => Some(" "),
            _ => None,
        },
    };
    let Some(text) = text else {
        return EditOutcome::None;
    };
    let mut changed = false;
    let mut len = buf.chars().count();
    for ch in text.chars() {
        if ch.is_control() || len >= MAX_NOTE_CHARS {
            continue;
        }
        buf.push(ch);
        len += 1;
        changed = true;
    }
    if changed {
        EditOutcome::Changed
    } else {
        EditOutcome::None
    }
}

fn swallow_button_input<T>(input: &mut ButtonInput<T>)
where
    T: Clone + Eq + std::hash::Hash + Send + Sync + 'static,
{
    let arrived: Vec<T> = input.get_just_pressed().cloned().collect();
    for key in arrived {
        input.reset(key);
    }
    input.release_all();
}

fn neutralize_key_event(ev: &mut KeyboardInput) {
    ev.key_code = KeyCode::Unidentified(NativeKeyCode::Unidentified);
    ev.logical_key = Key::Unidentified(NativeKey::Unidentified);
    ev.state = ButtonState::Released;
    ev.text = None;
    ev.repeat = false;
}

/// Single keyboard gate for the dev chat. Runs in `PreUpdate` after `UiSystems::Focus` so
/// Alt+F4 and loading-cover handling stay intact, and mouse clicks still reach the Send button.
fn process_keyboard(
    mut chat: ResMut<DevChat>,
    mut cursor: Local<MessageCursor<KeyboardInput>>,
    mut keyboard_events: ResMut<Messages<KeyboardInput>>,
    mut window_events: MessageMutator<WindowEvent>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut logical_keys: ResMut<ButtonInput<Key>>,
    loading: Option<Res<LoadingScreen>>,
    settings_menu: Option<Res<SettingsMenu>>,
) {
    let incoming: Vec<KeyboardInput> = cursor.read(&keyboard_events).cloned().collect();
    let can_open = loading.as_deref().is_none_or(|l| !l.covering())
        && settings_menu
            .as_deref()
            .is_none_or(|m| m.capturing.is_none());

    if chat.is_open() {
        let mut closing = false;
        let mut to_unsuppress = Vec::new();
        for ev in &incoming {
            if ev.state == ButtonState::Released {
                to_unsuppress.push(ev.key_code);
                continue;
            }
            if closing {
                continue;
            }
            let outcome = match &mut chat.phase {
                Phase::Open(note) => apply_key_event(&mut note.text, ev),
                _ => EditOutcome::None,
            };
            match outcome {
                EditOutcome::None => {}
                EditOutcome::Changed => chat.ui_dirty = true,
                EditOutcome::Submit => {
                    chat.pending_action = Some(PendingAction::Send);
                    chat.suppress_until_release.insert(ev.key_code);
                    closing = true;
                }
                EditOutcome::Cancel => {
                    chat.pending_action = Some(PendingAction::Cancel);
                    chat.suppress_until_release.insert(ev.key_code);
                    closing = true;
                }
            }
        }
        keyboard_events.clear();
        for event in window_events.read() {
            if let WindowEvent::KeyboardInput(ev) = event {
                neutralize_key_event(ev);
            }
        }
        swallow_button_input(&mut keys);
        swallow_button_input(&mut logical_keys);
        for code in to_unsuppress {
            chat.suppress_until_release.remove(&code);
        }
        return;
    }

    let mut to_unsuppress = Vec::new();
    let mut trigger_capture = false;
    for ev in &incoming {
        if ev.state == ButtonState::Released {
            to_unsuppress.push(ev.key_code);
        } else if ev.state == ButtonState::Pressed
            && !ev.repeat
            && ev.key_code == OPEN_KEY
            && chat.is_closed()
            && can_open
        {
            trigger_capture = true;
            chat.suppress_until_release.insert(OPEN_KEY);
        }
    }
    if trigger_capture {
        chat.pending_capture = true;
    }

    // Drain every frame so the mutator cursor never lags into stale frames.
    for event in window_events.read() {
        if let WindowEvent::KeyboardInput(ev) = event {
            if chat.suppress_until_release.contains(&ev.key_code) {
                neutralize_key_event(ev);
            }
        }
    }
    let suppressed: Vec<KeyCode> = chat.suppress_until_release.iter().copied().collect();
    for code in suppressed {
        keys.reset(code);
    }
    for code in to_unsuppress {
        chat.suppress_until_release.remove(&code);
    }
}

fn on_screenshot_captured(
    captured: On<ScreenshotCaptured>,
    mut chat: ResMut<DevChat>,
    snapshot: SnapshotParams,
    mut images: ResMut<Assets<Image>>,
    frame: Res<FrameCount>,
    mut chronicle: ResMut<Chronicle>,
) {
    let requested_frame = match chat.phase {
        Phase::Capturing { requested_frame } => requested_frame,
        _ => return,
    };
    let dynamic = match captured.image.clone().try_into_dynamic() {
        Ok(img) => img,
        Err(e) => {
            warn!("devchat: screenshot decode failed: {e}");
            chronicle.say(
                format!("Dev note cancelled: screenshot failed ({e})."),
                bugreport::SAID,
            );
            chat.phase = Phase::Closed;
            chat.ui_dirty = true;
            return;
        }
    };
    // Drop alpha: on an HDR target it carries brightness, not opacity.
    let rgb = dynamic.to_rgb8();
    let thumbnail = images.add(rgb_to_thumbnail(&rgb));
    let snap = snapshot.capture();
    let opened_frame = frame.0;
    info!(
        "devchat: chat opened requested_frame={requested_frame} opened_frame={opened_frame} size={}x{}",
        rgb.width(),
        rgb.height()
    );
    chat.phase = Phase::Open(Box::new(PendingNote {
        text: String::new(),
        snap,
        image: rgb,
        thumbnail,
        requested_frame,
        opened_frame,
    }));
    chat.ui_dirty = true;
}

fn rgb_to_thumbnail(rgb: &image::RgbImage) -> Image {
    let (w, h) = rgb.dimensions();
    let mut rgba = Vec::with_capacity((w as usize) * (h as usize) * 4);
    for px in rgb.pixels() {
        rgba.extend_from_slice(&[px[0], px[1], px[2], 255]);
    }
    Image::new(
        Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        rgba,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    )
}

fn devnotes_dir() -> PathBuf {
    match std::env::var_os("HEARTHMOOR_DEVNOTES_DIR") {
        Some(dir) if !dir.is_empty() => PathBuf::from(dir),
        _ => PathBuf::from(DEFAULT_DIR),
    }
}

#[derive(Serialize)]
struct BuildJson {
    summary: String,
    version: &'static str,
    describe: &'static str,
    sha: &'static str,
    short: &'static str,
    date: &'static str,
    profile: &'static str,
    extended: bool,
}

#[derive(Serialize)]
struct PosJson {
    x: f32,
    y: f32,
    z: f32,
}

#[derive(Serialize)]
struct HealthJson {
    current: f32,
    max: f32,
}

#[derive(Serialize)]
struct QuestJson {
    id: String,
    done: bool,
    progress: Vec<u32>,
}

#[derive(Serialize)]
struct WindowJson {
    width: u32,
    height: u32,
}

#[derive(Serialize)]
struct DevNoteJson {
    note: String,
    status: &'static str,
    created_utc: String,
    build: BuildJson,
    zone: String,
    hero_position: Option<PosJson>,
    hero_health: HealthJson,
    quests: Vec<QuestJson>,
    window: Option<WindowJson>,
    screenshot: String,
    recent_errors: Vec<String>,
}

fn write_note_pair(
    dir: &Path,
    note: &str,
    snap: &Snapshot,
    image: &image::RgbImage,
) -> std::io::Result<(PathBuf, PathBuf)> {
    let base = bugreport::folder_stamp(snap.unix);
    let stem = bugreport::free_name(&base, |n| {
        dir.join(format!("{n}.json")).exists() || dir.join(format!("{n}.png")).exists()
    });
    std::fs::create_dir_all(dir)?;
    let png_name = format!("{stem}.png");
    let png_path = dir.join(&png_name);
    let json_path = dir.join(format!("{stem}.json"));
    image
        .save_with_format(&png_path, image::ImageFormat::Png)
        .map_err(std::io::Error::other)?;
    let b = &snap.build;
    let payload = DevNoteJson {
        note: note.to_owned(),
        status: "new",
        created_utc: bugreport::utc_rfc3339(snap.unix),
        build: BuildJson {
            summary: b.summary(),
            version: b.version,
            describe: b.describe,
            sha: b.sha,
            short: b.short,
            date: b.date,
            profile: b.profile,
            extended: b.extended,
        },
        zone: snap.zone.clone(),
        hero_position: snap.hero_at.map(|[x, y, z]| PosJson { x, y, z }),
        hero_health: HealthJson {
            current: snap.hp,
            max: snap.max_hp,
        },
        quests: snap
            .quests
            .iter()
            .map(|q| QuestJson {
                id: q.id.clone(),
                done: q.done,
                progress: q.progress.clone(),
            })
            .collect(),
        window: snap
            .window
            .map(|(width, height)| WindowJson { width, height }),
        screenshot: png_name,
        recent_errors: bugreport::recent_errors(&snap.log),
    };
    let json = serde_json::to_string_pretty(&payload).map_err(std::io::Error::other)?;
    std::fs::write(&json_path, json + "\n")?;
    Ok((json_path, png_path))
}

fn handle_actions(
    mut commands: Commands,
    mut chat: ResMut<DevChat>,
    buttons: Query<(&Interaction, &DevChatAction), Changed<Interaction>>,
    mut images: ResMut<Assets<Image>>,
    frame: Res<FrameCount>,
    mut chronicle: ResMut<Chronicle>,
) {
    if chat.pending_capture {
        chat.pending_capture = false;
        if chat.is_closed() {
            let requested_frame = frame.0;
            info!("devchat: screenshot requested frame={requested_frame}");
            chat.phase = Phase::Capturing { requested_frame };
            bugreport::spawn_screenshot(&mut commands).observe(on_screenshot_captured);
        }
    }

    let mut action = chat.pending_action.take();
    if action.is_none() && chat.is_open() {
        action = buttons
            .iter()
            .find(|(i, _)| **i == Interaction::Pressed)
            .map(|(_, a)| match a {
                DevChatAction::Send => PendingAction::Send,
                DevChatAction::Cancel => PendingAction::Cancel,
            });
    }

    let Some(action) = action else { return };
    let old = std::mem::replace(&mut chat.phase, Phase::Closed);
    chat.ui_dirty = true;
    let Phase::Open(note) = old else { return };
    images.remove(note.thumbnail.id());

    match action {
        PendingAction::Cancel => {
            info!(
                "devchat: cancelled without saving requested_frame={} opened_frame={} frame={}",
                note.requested_frame, note.opened_frame, frame.0
            );
        }
        PendingAction::Send => {
            let dir = devnotes_dir();
            match write_note_pair(&dir, &note.text, &note.snap, &note.image) {
                Ok((json_path, png_path)) => {
                    info!(
                        "devchat: saved note json={} png={} requested_frame={} opened_frame={} saved_frame={}",
                        json_path.display(),
                        png_path.display(),
                        note.requested_frame,
                        note.opened_frame,
                        frame.0
                    );
                    chronicle.say(
                        format!("Dev note saved to {}", json_path.display()),
                        bugreport::SAID,
                    );
                }
                Err(e) => {
                    warn!("devchat: failed to save note under {}: {e}", dir.display());
                    chronicle.say(format!("Dev note not saved: {e}"), bugreport::SAID);
                }
            }
        }
    }
}

fn sync_ui(
    mut chat: ResMut<DevChat>,
    mut root: Query<&mut Node, With<DevChatRoot>>,
    mut thumb: Query<&mut ImageNode, With<DevChatThumb>>,
    mut input_text: Query<(&mut Text, &mut TextColor), With<DevChatInputText>>,
) {
    if !chat.ui_dirty {
        return;
    }
    chat.ui_dirty = false;
    match &chat.phase {
        Phase::Open(note) => {
            if let Ok(mut node) = root.single_mut() {
                node.display = Display::Flex;
            }
            if let Ok(mut img) = thumb.single_mut() {
                img.image = note.thumbnail.clone();
            }
            if let Ok((mut text, mut color)) = input_text.single_mut() {
                if note.text.is_empty() {
                    text.0 = "|  Type a dev note...".to_owned();
                    color.0 = ui::rgb(ui::DIM);
                } else {
                    text.0 = format!("{}|", note.text);
                    color.0 = ui::rgb(ui::TEXT);
                }
            }
        }
        Phase::Closed | Phase::Capturing { .. } => {
            if let Ok(mut node) = root.single_mut() {
                node.display = Display::None;
            }
            if let Ok(mut img) = thumb.single_mut() {
                img.image = Handle::default();
            }
            if let Ok((mut text, mut color)) = input_text.single_mut() {
                text.0 = "Type a dev note...".to_owned();
                color.0 = ui::rgb(ui::DIM);
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Unattended test driver (HEARTHMOOR_DEVNOTE_AT / HEARTHMOOR_DEVNOTE_ESC_AT)
// ---------------------------------------------------------------------------

enum NoteStep {
    WaitStart,
    ReleaseF1,
    WaitOpen,
    TypeChar { index: usize, pressed: bool },
    SettleAfterTyping { frames: u8 },
    PressEnter,
    ReleaseEnter,
    Done,
}

enum EscStep {
    WaitStart,
    ReleaseF1,
    WaitOpen,
    ReleaseEsc,
    WaitMenuFrames { frames: u8 },
    Done,
}

#[derive(Resource)]
struct TestDriver {
    note_at: Option<f32>,
    note_chars: Vec<char>,
    note_step: NoteStep,
    esc_at: Option<f32>,
    esc_step: EscStep,
    check_esc_menu: bool,
}

impl TestDriver {
    fn new(note_at: Option<f32>, note_text: String, esc_at: Option<f32>) -> Self {
        let note_step = if note_at.is_some() {
            NoteStep::WaitStart
        } else {
            NoteStep::Done
        };
        let esc_step = if esc_at.is_some() {
            EscStep::WaitStart
        } else {
            EscStep::Done
        };
        Self {
            note_at,
            note_chars: note_text.chars().collect(),
            note_step,
            esc_at,
            esc_step,
            check_esc_menu: false,
        }
    }
}

fn test_key_of_char(c: char) -> KeyCode {
    const LETTERS: [KeyCode; 26] = [
        KeyCode::KeyA,
        KeyCode::KeyB,
        KeyCode::KeyC,
        KeyCode::KeyD,
        KeyCode::KeyE,
        KeyCode::KeyF,
        KeyCode::KeyG,
        KeyCode::KeyH,
        KeyCode::KeyI,
        KeyCode::KeyJ,
        KeyCode::KeyK,
        KeyCode::KeyL,
        KeyCode::KeyM,
        KeyCode::KeyN,
        KeyCode::KeyO,
        KeyCode::KeyP,
        KeyCode::KeyQ,
        KeyCode::KeyR,
        KeyCode::KeyS,
        KeyCode::KeyT,
        KeyCode::KeyU,
        KeyCode::KeyV,
        KeyCode::KeyW,
        KeyCode::KeyX,
        KeyCode::KeyY,
        KeyCode::KeyZ,
    ];
    const DIGITS: [KeyCode; 10] = [
        KeyCode::Digit0,
        KeyCode::Digit1,
        KeyCode::Digit2,
        KeyCode::Digit3,
        KeyCode::Digit4,
        KeyCode::Digit5,
        KeyCode::Digit6,
        KeyCode::Digit7,
        KeyCode::Digit8,
        KeyCode::Digit9,
    ];
    match c.to_ascii_uppercase() {
        u @ 'A'..='Z' => LETTERS[u as usize - 'A' as usize],
        d @ '0'..='9' => DIGITS[d as usize - '0' as usize],
        ' ' => KeyCode::Space,
        _ => KeyCode::Unidentified(NativeKeyCode::Unidentified),
    }
}

fn inject_key(
    keys: &mut ButtonInput<KeyCode>,
    kbd: &mut MessageWriter<KeyboardInput>,
    win: &mut MessageWriter<WindowEvent>,
    key_code: KeyCode,
    logical_key: Key,
    text: Option<String>,
    pressed: bool,
) {
    if pressed {
        keys.press(key_code);
    } else {
        keys.release(key_code);
    }
    let ev = KeyboardInput {
        key_code,
        logical_key,
        state: if pressed {
            ButtonState::Pressed
        } else {
            ButtonState::Released
        },
        text: text.map(Into::into),
        repeat: false,
        window: Entity::PLACEHOLDER,
    };
    kbd.write(ev.clone());
    win.write(WindowEvent::KeyboardInput(ev));
}

fn hero_wow_pos(hero: &Query<&Transform, With<Hero>>) -> Option<[f32; 3]> {
    hero.single().ok().map(|t| {
        let p = t.translation;
        [-p.z, -p.x, p.y]
    })
}

fn inject_test_input(
    mut driver: ResMut<TestDriver>,
    chat: Res<DevChat>,
    time: Res<Time<Real>>,
    frame: Res<FrameCount>,
    loading: Option<Res<LoadingScreen>>,
    hero: Query<&Transform, With<Hero>>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut kbd: MessageWriter<KeyboardInput>,
    mut win: MessageWriter<WindowEvent>,
) {
    let ready = loading.as_deref().is_none_or(|l| !l.covering()) && hero.single().is_ok();
    let now = time.elapsed_secs();

    match driver.note_step {
        NoteStep::WaitStart => {
            if ready && chat.is_closed() && driver.note_at.is_some_and(|at| now >= at) {
                info!(
                    "devchat-test: injecting F1 for note at {now:.2}s frame={}",
                    frame.0
                );
                inject_key(
                    &mut keys,
                    &mut kbd,
                    &mut win,
                    KeyCode::F1,
                    Key::F1,
                    None,
                    true,
                );
                driver.note_step = NoteStep::ReleaseF1;
            }
            return;
        }
        NoteStep::ReleaseF1 => {
            inject_key(
                &mut keys,
                &mut kbd,
                &mut win,
                KeyCode::F1,
                Key::F1,
                None,
                false,
            );
            driver.note_step = NoteStep::WaitOpen;
            return;
        }
        NoteStep::WaitOpen => {
            if chat.is_open() {
                if let Some([x, y, z]) = hero_wow_pos(&hero) {
                    info!(
                        "devchat-test: hero before typing: ({x:.3}, {y:.3}, {z:.3}) frame={}",
                        frame.0
                    );
                }
                driver.note_step = if driver.note_chars.is_empty() {
                    NoteStep::SettleAfterTyping { frames: 2 }
                } else {
                    NoteStep::TypeChar {
                        index: 0,
                        pressed: false,
                    }
                };
            }
            return;
        }
        NoteStep::TypeChar { index, pressed } => {
            let c = driver.note_chars[index];
            let code = test_key_of_char(c);
            let s = c.to_string();
            if !pressed {
                inject_key(
                    &mut keys,
                    &mut kbd,
                    &mut win,
                    code,
                    Key::Character(s.clone().into()),
                    Some(s),
                    true,
                );
                driver.note_step = NoteStep::TypeChar {
                    index,
                    pressed: true,
                };
            } else {
                inject_key(
                    &mut keys,
                    &mut kbd,
                    &mut win,
                    code,
                    Key::Character(s.into()),
                    None,
                    false,
                );
                if index + 1 < driver.note_chars.len() {
                    driver.note_step = NoteStep::TypeChar {
                        index: index + 1,
                        pressed: false,
                    };
                } else {
                    driver.note_step = NoteStep::SettleAfterTyping { frames: 2 };
                }
            }
            return;
        }
        NoteStep::SettleAfterTyping { frames } => {
            if frames > 0 {
                driver.note_step = NoteStep::SettleAfterTyping { frames: frames - 1 };
                return;
            }
            if let Some([x, y, z]) = hero_wow_pos(&hero) {
                info!(
                    "devchat-test: hero after typing: ({x:.3}, {y:.3}, {z:.3}) frame={}",
                    frame.0
                );
            }
            driver.note_step = NoteStep::PressEnter;
            return;
        }
        NoteStep::PressEnter => {
            inject_key(
                &mut keys,
                &mut kbd,
                &mut win,
                KeyCode::Enter,
                Key::Enter,
                None,
                true,
            );
            driver.note_step = NoteStep::ReleaseEnter;
            return;
        }
        NoteStep::ReleaseEnter => {
            inject_key(
                &mut keys,
                &mut kbd,
                &mut win,
                KeyCode::Enter,
                Key::Enter,
                None,
                false,
            );
            driver.note_step = NoteStep::Done;
            return;
        }
        NoteStep::Done => {}
    }

    match driver.esc_step {
        EscStep::WaitStart => {
            if ready && chat.is_closed() && driver.esc_at.is_some_and(|at| now >= at) {
                info!(
                    "devchat-test: injecting F1 for esc test at {now:.2}s frame={}",
                    frame.0
                );
                inject_key(
                    &mut keys,
                    &mut kbd,
                    &mut win,
                    KeyCode::F1,
                    Key::F1,
                    None,
                    true,
                );
                driver.esc_step = EscStep::ReleaseF1;
            }
        }
        EscStep::ReleaseF1 => {
            inject_key(
                &mut keys,
                &mut kbd,
                &mut win,
                KeyCode::F1,
                Key::F1,
                None,
                false,
            );
            driver.esc_step = EscStep::WaitOpen;
        }
        EscStep::WaitOpen => {
            if chat.is_open() {
                info!("devchat-test: injecting Esc frame={}", frame.0);
                inject_key(
                    &mut keys,
                    &mut kbd,
                    &mut win,
                    KeyCode::Escape,
                    Key::Escape,
                    None,
                    true,
                );
                driver.esc_step = EscStep::ReleaseEsc;
            }
        }
        EscStep::ReleaseEsc => {
            inject_key(
                &mut keys,
                &mut kbd,
                &mut win,
                KeyCode::Escape,
                Key::Escape,
                None,
                false,
            );
            driver.esc_step = EscStep::WaitMenuFrames { frames: 2 };
        }
        EscStep::WaitMenuFrames { frames } => {
            if frames > 0 {
                driver.esc_step = EscStep::WaitMenuFrames { frames: frames - 1 };
            } else {
                driver.check_esc_menu = true;
                driver.esc_step = EscStep::Done;
            }
        }
        EscStep::Done => {}
    }
}

fn check_esc_menu(mut driver: ResMut<TestDriver>, mut vm: HostedVm, frame: Res<FrameCount>) {
    if !driver.check_esc_menu {
        return;
    }
    driver.check_esc_menu = false;
    vm.run(|s| {
        let Some(s) = s else {
            warn!(
                "devchat-test: after Esc no Lua VM available frame={}",
                frame.0
            );
            return;
        };
        let exists = s
            .eval::<bool>("return GameMenuFrame ~= nil")
            .unwrap_or(false);
        let shown = s
            .eval::<bool>("return GameMenuFrame ~= nil and GameMenuFrame:IsShown() ~= nil")
            .unwrap_or(false);
        info!(
            "devchat-test: after Esc GameMenuFrame exists={exists} shown={shown} frame={}",
            frame.0
        );
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use benilla_world::build_id::BuildId;

    const BUILD: BuildId = BuildId {
        version: "0.3.1",
        describe: "v0.3.1-2-gabcdef0",
        sha: "abcdef0123456789abcdef0123456789abcdef01",
        short: "abcdef0",
        date: "2026-12-19",
        profile: "debug",
        project_dir: "",
        extended: true,
    };

    fn key_ev(
        key_code: KeyCode,
        logical_key: Key,
        state: ButtonState,
        text: Option<&str>,
        repeat: bool,
    ) -> KeyboardInput {
        KeyboardInput {
            key_code,
            logical_key,
            state,
            text: text.map(Into::into),
            repeat,
            window: Entity::PLACEHOLDER,
        }
    }

    fn test_snapshot(log: Vec<String>) -> Snapshot {
        Snapshot {
            build: BUILD,
            unix: 1_797_599_109,
            zone: "Northshire Valley".into(),
            window: Some((1280, 720)),
            hero_at: Some([-8913.25, -133.5, 82.3]),
            hp: 45.0,
            max_hp: 60.0,
            quests: vec![bugreport::QuestEntry {
                id: "wolves".into(),
                done: false,
                progress: vec![2, 6],
            }],
            log,
        }
    }

    fn test_image() -> image::RgbImage {
        image::RgbImage::from_fn(4, 3, |x, y| image::Rgb([x as u8 * 40, y as u8 * 60, 128]))
    }

    #[test]
    fn text_editing_handles_typing_backspace_control_and_actions() {
        let mut buf = String::new();
        assert_eq!(
            apply_key_event(
                &mut buf,
                &key_ev(
                    KeyCode::KeyA,
                    Key::Character("a".into()),
                    ButtonState::Pressed,
                    Some("a"),
                    false
                )
            ),
            EditOutcome::Changed
        );
        // Released events never edit.
        assert_eq!(
            apply_key_event(
                &mut buf,
                &key_ev(
                    KeyCode::KeyB,
                    Key::Character("b".into()),
                    ButtonState::Released,
                    Some("b"),
                    false
                )
            ),
            EditOutcome::None
        );
        // Fallback to Key::Character / Key::Space when ev.text is None.
        assert_eq!(
            apply_key_event(
                &mut buf,
                &key_ev(
                    KeyCode::Space,
                    Key::Space,
                    ButtonState::Pressed,
                    None,
                    false
                )
            ),
            EditOutcome::Changed
        );
        assert_eq!(
            apply_key_event(
                &mut buf,
                &key_ev(
                    KeyCode::KeyE,
                    Key::Character("é".into()),
                    ButtonState::Pressed,
                    None,
                    true
                )
            ),
            EditOutcome::Changed
        );
        assert_eq!(buf, "a é");

        // Control chars and Tab are ignored.
        assert_eq!(
            apply_key_event(
                &mut buf,
                &key_ev(
                    KeyCode::KeyC,
                    Key::Character("\x03".into()),
                    ButtonState::Pressed,
                    Some("\x03"),
                    false
                )
            ),
            EditOutcome::None
        );
        assert_eq!(
            apply_key_event(
                &mut buf,
                &key_ev(
                    KeyCode::Tab,
                    Key::Tab,
                    ButtonState::Pressed,
                    Some("\t"),
                    false
                )
            ),
            EditOutcome::None
        );
        assert_eq!(buf, "a é");

        // Backspace pops whole multi-byte char, and does nothing when empty.
        assert_eq!(
            apply_key_event(
                &mut buf,
                &key_ev(
                    KeyCode::Backspace,
                    Key::Backspace,
                    ButtonState::Pressed,
                    None,
                    false
                )
            ),
            EditOutcome::Changed
        );
        assert_eq!(buf, "a ");
        buf.clear();
        assert_eq!(
            apply_key_event(
                &mut buf,
                &key_ev(
                    KeyCode::Backspace,
                    Key::Backspace,
                    ButtonState::Pressed,
                    None,
                    false
                )
            ),
            EditOutcome::None
        );

        assert_eq!(
            apply_key_event(
                &mut buf,
                &key_ev(
                    KeyCode::Enter,
                    Key::Enter,
                    ButtonState::Pressed,
                    None,
                    false
                )
            ),
            EditOutcome::Submit
        );
        assert_eq!(
            apply_key_event(
                &mut buf,
                &key_ev(
                    KeyCode::Escape,
                    Key::Escape,
                    ButtonState::Pressed,
                    None,
                    false
                )
            ),
            EditOutcome::Cancel
        );
    }

    #[test]
    fn recent_errors_filters_only_warn_and_error_log_ring_lines() {
        let log = vec![
            "+    0.123s INFO  hearthmoor: WARN in message body".to_owned(),
            "+    1.234s WARN  hearthmoor: careful".to_owned(),
            "+12345.678s ERROR benilla_app: boom".to_owned(),
            "+   10.000s DEBUG benilla_app: quiet".to_owned(),
            "not a ring line WARN  no prefix".to_owned(),
        ];
        assert_eq!(
            bugreport::recent_errors(&log),
            vec![
                "+    1.234s WARN  hearthmoor: careful".to_owned(),
                "+12345.678s ERROR benilla_app: boom".to_owned(),
            ]
        );
        assert!(bugreport::recent_errors(&[]).is_empty());
    }

    #[test]
    fn write_note_pair_writes_valid_json_png_and_avoids_collisions() {
        let dir = std::env::temp_dir().join(format!("hearthmoor-devchat-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let img = test_image();
        let snap1 = test_snapshot(vec!["+    1.000s INFO  hearthmoor: fine".to_owned()]);
        let snap2 = test_snapshot(vec!["+    2.000s ERROR hearthmoor: oops".to_owned()]);

        let (j1, p1) = write_note_pair(&dir, "first note wwww", &snap1, &img).unwrap();
        let (j2, p2) = write_note_pair(&dir, "second note", &snap2, &img).unwrap();
        assert_eq!(j1.file_name().unwrap(), "20261218-130509.json");
        assert_eq!(p1.file_name().unwrap(), "20261218-130509.png");
        assert_eq!(j2.file_name().unwrap(), "20261218-130509-2.json");
        assert_eq!(p2.file_name().unwrap(), "20261218-130509-2.png");

        let v1: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&j1).unwrap()).unwrap();
        assert_eq!(v1["note"], "first note wwww");
        assert_eq!(v1["status"], "new");
        assert_eq!(v1["created_utc"], "2026-12-18T13:05:09Z");
        assert_eq!(v1["build"]["short"], "abcdef0");
        assert_eq!(v1["zone"], "Northshire Valley");
        assert_eq!(v1["hero_position"]["x"], -8913.25);
        assert_eq!(v1["hero_health"]["current"], 45.0);
        assert_eq!(v1["quests"][0]["id"], "wolves");
        assert_eq!(v1["quests"][0]["progress"], serde_json::json!([2, 6]));
        assert_eq!(v1["window"]["width"], 1280);
        assert_eq!(v1["window"]["height"], 720);
        assert_eq!(v1["screenshot"], "20261218-130509.png");
        assert_eq!(v1["recent_errors"], serde_json::json!([]));

        let v2: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&j2).unwrap()).unwrap();
        assert_eq!(
            v2["recent_errors"],
            serde_json::json!(["+    2.000s ERROR hearthmoor: oops"])
        );

        let decoded = image::open(&p1).expect("saved png decodes");
        assert_eq!((decoded.width(), decoded.height()), (4, 3));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn process_keyboard_consumes_input_preserves_mouse_and_suppresses_closing_release() {
        let mut app = App::new();
        app.init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<ButtonInput<Key>>()
            .add_message::<KeyboardInput>()
            .add_message::<WindowEvent>()
            .init_resource::<DevChat>()
            .add_systems(PreUpdate, process_keyboard);

        let mut images = Assets::<Image>::default();
        let img = test_image();
        let thumbnail = images.add(rgb_to_thumbnail(&img));
        app.world_mut().resource_mut::<DevChat>().phase = Phase::Open(Box::new(PendingNote {
            text: String::new(),
            snap: test_snapshot(Vec::new()),
            image: img,
            thumbnail,
            requested_frame: 1,
            opened_frame: 2,
        }));

        // Frame 1: W pressed + CursorMoved + Escape pressed while open.
        let w = key_ev(
            KeyCode::KeyW,
            Key::Character("w".into()),
            ButtonState::Pressed,
            Some("w"),
            false,
        );
        let esc_down = key_ev(
            KeyCode::Escape,
            Key::Escape,
            ButtonState::Pressed,
            None,
            false,
        );
        let cursor_moved = WindowEvent::CursorMoved(bevy::window::CursorMoved {
            window: Entity::PLACEHOLDER,
            position: Vec2::new(100.0, 200.0),
            delta: None,
        });
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::KeyW);
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::Escape);
        app.world_mut().write_message(w.clone());
        app.world_mut().write_message(esc_down.clone());
        app.world_mut().write_message(WindowEvent::KeyboardInput(w));
        app.world_mut().write_message(cursor_moved.clone());
        app.world_mut()
            .write_message(WindowEvent::KeyboardInput(esc_down));
        app.update();

        let chat = app.world().resource::<DevChat>();
        match &chat.phase {
            Phase::Open(note) => assert_eq!(note.text, "w"),
            _ => panic!("expected chat still Open until handle_actions runs"),
        }
        assert_eq!(chat.pending_action, Some(PendingAction::Cancel));
        assert!(chat.suppress_until_release.contains(&KeyCode::Escape));
        assert!(!app
            .world()
            .resource::<ButtonInput<KeyCode>>()
            .pressed(KeyCode::KeyW));
        assert!(!app
            .world()
            .resource::<ButtonInput<KeyCode>>()
            .just_pressed(KeyCode::KeyW));
        assert!(app.world().resource::<Messages<KeyboardInput>>().is_empty());

        let mut win_cursor = MessageCursor::<WindowEvent>::default();
        let win_events: Vec<WindowEvent> = win_cursor
            .read(app.world().resource::<Messages<WindowEvent>>())
            .cloned()
            .collect();
        let mut saw_cursor = false;
        let mut neutralized_keys = 0;
        for ev in win_events {
            match ev {
                WindowEvent::KeyboardInput(k) => {
                    assert_eq!(
                        k.key_code,
                        KeyCode::Unidentified(NativeKeyCode::Unidentified)
                    );
                    assert_eq!(k.state, ButtonState::Released);
                    neutralized_keys += 1;
                }
                WindowEvent::CursorMoved(m) => {
                    saw_cursor = m.position == Vec2::new(100.0, 200.0);
                }
                _ => {}
            }
        }
        assert!(saw_cursor, "CursorMoved must survive neutralization");
        assert_eq!(
            neutralized_keys, 2,
            "both W and Escape keyboard events must be neutralized"
        );

        // Close chat as handle_actions would, then send Escape release on frame 2.
        app.world_mut().resource_mut::<DevChat>().phase = Phase::Closed;
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .clear();
        let esc_up = key_ev(
            KeyCode::Escape,
            Key::Escape,
            ButtonState::Released,
            None,
            false,
        );
        app.world_mut().write_message(esc_up.clone());
        app.world_mut()
            .write_message(WindowEvent::KeyboardInput(esc_up));
        app.update();

        assert!(
            !app.world()
                .resource::<DevChat>()
                .suppress_until_release
                .contains(&KeyCode::Escape),
            "Escape suppression clears after its release arrives"
        );
        let mut neutralized_release = 0;
        for ev in win_cursor.read(app.world().resource::<Messages<WindowEvent>>()) {
            if let WindowEvent::KeyboardInput(k) = ev {
                assert_eq!(
                    k.key_code,
                    KeyCode::Unidentified(NativeKeyCode::Unidentified),
                    "closing Escape release must remain neutralized"
                );
                assert_eq!(k.state, ButtonState::Released);
                neutralized_release += 1;
            }
        }
        assert_eq!(
            neutralized_release, 1,
            "closing Escape release must be neutralized in WindowEvent"
        );
    }
}
