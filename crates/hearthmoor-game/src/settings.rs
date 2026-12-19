//! Player settings (`benilla-config/hearthmoor/settings.toml`): video resolution and fullscreen
//! mode, audio volumes, and the four ability keybinds. Loaded once at startup, applied live on
//! change, and written atomically when saved.

use std::path::{Path, PathBuf};

use bevy::prelude::*;
use bevy::window::{MonitorSelection, PrimaryWindow, WindowMode};
use serde::{Deserialize, Serialize};

pub(super) const ABILITY_SLOTS: usize = 4;

pub(super) const DEFAULT_WIDTH: u32 = 1280;
pub(super) const DEFAULT_HEIGHT: u32 = 720;
const MIN_WIDTH: u32 = 640;
const MAX_WIDTH: u32 = 7680;
const MIN_HEIGHT: u32 = 480;
const MAX_HEIGHT: u32 = 4320;

pub(super) const RESOLUTIONS: &[(u32, u32)] =
    &[(1280, 720), (1600, 900), (1920, 1080), (2560, 1440)];

pub(super) const DEFAULT_MASTER: f32 = 1.0;
pub(super) const DEFAULT_MUSIC: f32 = 0.4;
pub(super) const DEFAULT_EFFECTS: f32 = 1.0;

pub(super) const VOLUME_STEP: f32 = 0.1;

const DEFAULT_KEYCODES: [KeyCode; ABILITY_SLOTS] = [
    KeyCode::Digit1,
    KeyCode::Digit2,
    KeyCode::Digit3,
    KeyCode::Digit4,
];

/// Supported ability keybinds: canonical TOML/HUD label paired with its Bevy [`KeyCode`].
const SUPPORTED_KEYS: &[(&str, KeyCode)] = &[
    ("1", KeyCode::Digit1),
    ("2", KeyCode::Digit2),
    ("3", KeyCode::Digit3),
    ("4", KeyCode::Digit4),
    ("5", KeyCode::Digit5),
    ("6", KeyCode::Digit6),
    ("7", KeyCode::Digit7),
    ("8", KeyCode::Digit8),
    ("9", KeyCode::Digit9),
    ("0", KeyCode::Digit0),
    ("Q", KeyCode::KeyQ),
    ("W", KeyCode::KeyW),
    ("E", KeyCode::KeyE),
    ("R", KeyCode::KeyR),
    ("T", KeyCode::KeyT),
    ("Y", KeyCode::KeyY),
    ("U", KeyCode::KeyU),
    ("I", KeyCode::KeyI),
    ("O", KeyCode::KeyO),
    ("P", KeyCode::KeyP),
    ("A", KeyCode::KeyA),
    ("S", KeyCode::KeyS),
    ("D", KeyCode::KeyD),
    ("F", KeyCode::KeyF),
    ("G", KeyCode::KeyG),
    ("H", KeyCode::KeyH),
    ("J", KeyCode::KeyJ),
    ("K", KeyCode::KeyK),
    ("L", KeyCode::KeyL),
    ("Z", KeyCode::KeyZ),
    ("X", KeyCode::KeyX),
    ("C", KeyCode::KeyC),
    ("V", KeyCode::KeyV),
    ("B", KeyCode::KeyB),
    ("N", KeyCode::KeyN),
    ("M", KeyCode::KeyM),
    ("F1", KeyCode::F1),
    ("F2", KeyCode::F2),
    ("F3", KeyCode::F3),
    ("F4", KeyCode::F4),
    ("F5", KeyCode::F5),
    ("F6", KeyCode::F6),
    ("F7", KeyCode::F7),
    ("F8", KeyCode::F8),
    ("F9", KeyCode::F9),
    ("F10", KeyCode::F10),
    ("F11", KeyCode::F11),
    ("F12", KeyCode::F12),
];

/// Which audio slider a UI control adjusts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum AudioChannel {
    Master,
    Music,
    Effects,
}

impl AudioChannel {
    pub(super) const ALL: [Self; 3] = [Self::Master, Self::Music, Self::Effects];

    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Master => "Master",
            Self::Music => "Music",
            Self::Effects => "Effects",
        }
    }
}

#[derive(Serialize, Deserialize, Default, Debug, Clone, PartialEq)]
#[serde(default)]
pub(super) struct SettingsFile {
    pub(super) video: VideoSettings,
    pub(super) audio: AudioSettings,
    pub(super) keybinds: KeybindSettings,
}

#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(default)]
pub(super) struct VideoSettings {
    pub(super) width: u32,
    pub(super) height: u32,
    pub(super) fullscreen: bool,
}

impl Default for VideoSettings {
    fn default() -> Self {
        Self {
            width: DEFAULT_WIDTH,
            height: DEFAULT_HEIGHT,
            fullscreen: false,
        }
    }
}

#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq)]
#[serde(default)]
pub(super) struct AudioSettings {
    pub(super) master: f32,
    pub(super) music: f32,
    pub(super) effects: f32,
}

impl Default for AudioSettings {
    fn default() -> Self {
        Self {
            master: DEFAULT_MASTER,
            music: DEFAULT_MUSIC,
            effects: DEFAULT_EFFECTS,
        }
    }
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
#[serde(default)]
pub(super) struct KeybindSettings {
    pub(super) abilities: Vec<String>,
}

impl Default for KeybindSettings {
    fn default() -> Self {
        Self {
            abilities: DEFAULT_KEYCODES
                .iter()
                .map(|&k| key_name(k).unwrap_or("1").to_string())
                .collect(),
        }
    }
}

/// Validated, in-memory settings held by [`Settings`].
#[derive(Debug, Clone, PartialEq)]
pub(super) struct SettingsData {
    pub(super) video: VideoSettings,
    pub(super) audio: AudioSettings,
    pub(super) keybinds: [KeyCode; ABILITY_SLOTS],
}

impl Default for SettingsData {
    fn default() -> Self {
        Self {
            video: VideoSettings::default(),
            audio: AudioSettings::default(),
            keybinds: DEFAULT_KEYCODES,
        }
    }
}

impl SettingsData {
    pub(super) fn from_file(file: SettingsFile) -> Self {
        Self {
            video: VideoSettings {
                width: validate_dimension(file.video.width, MIN_WIDTH, MAX_WIDTH, DEFAULT_WIDTH),
                height: validate_dimension(
                    file.video.height,
                    MIN_HEIGHT,
                    MAX_HEIGHT,
                    DEFAULT_HEIGHT,
                ),
                fullscreen: file.video.fullscreen,
            },
            audio: AudioSettings {
                master: clamp_volume(file.audio.master, DEFAULT_MASTER),
                music: clamp_volume(file.audio.music, DEFAULT_MUSIC),
                effects: clamp_volume(file.audio.effects, DEFAULT_EFFECTS),
            },
            keybinds: sanitize_keybinds(&file.keybinds.abilities),
        }
    }

    pub(super) fn to_file(&self) -> SettingsFile {
        SettingsFile {
            video: self.video,
            audio: self.audio,
            keybinds: KeybindSettings {
                abilities: self
                    .keybinds
                    .iter()
                    .map(|&k| key_name(k).unwrap_or("1").to_string())
                    .collect(),
            },
        }
    }

    pub(super) fn labels(&self) -> [&'static str; ABILITY_SLOTS] {
        std::array::from_fn(|i| key_name(self.keybinds[i]).unwrap_or("?"))
    }

    pub(super) fn volume(&self, channel: AudioChannel) -> f32 {
        match channel {
            AudioChannel::Master => self.audio.master,
            AudioChannel::Music => self.audio.music,
            AudioChannel::Effects => self.audio.effects,
        }
    }
}

/// Live player settings resource.
#[derive(Resource, Debug, Clone)]
pub(super) struct Settings {
    pub(super) data: SettingsData,
    /// Incremented whenever settings are changed or explicitly re-applied.
    pub(super) rev: u32,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            data: SettingsData::default(),
            rev: 1,
        }
    }
}

impl Settings {
    pub(super) fn load() -> Self {
        let data = match settings_path() {
            Some(path) => read_from(&path),
            None => {
                warn!("hearthmoor: config directory unavailable, using default settings");
                SettingsData::default()
            }
        };
        info!(
            "hearthmoor: settings active ({}x{} {}, master={:.0}% music={:.0}% effects={:.0}%, keys={:?})",
            data.video.width,
            data.video.height,
            if data.video.fullscreen {
                "fullscreen"
            } else {
                "windowed"
            },
            data.audio.master * 100.0,
            data.audio.music * 100.0,
            data.audio.effects * 100.0,
            data.labels(),
        );
        Self { data, rev: 1 }
    }

    pub(super) fn bump(&mut self) {
        self.rev = self.rev.wrapping_add(1);
    }

    pub(super) fn set_resolution(&mut self, width: u32, height: u32) {
        self.data.video.width = validate_dimension(width, MIN_WIDTH, MAX_WIDTH, DEFAULT_WIDTH);
        self.data.video.height = validate_dimension(height, MIN_HEIGHT, MAX_HEIGHT, DEFAULT_HEIGHT);
        self.bump();
    }

    pub(super) fn toggle_fullscreen(&mut self) {
        self.data.video.fullscreen = !self.data.video.fullscreen;
        self.bump();
    }

    pub(super) fn step_volume(&mut self, channel: AudioChannel, delta: f32) {
        let target = match channel {
            AudioChannel::Master => &mut self.data.audio.master,
            AudioChannel::Music => &mut self.data.audio.music,
            AudioChannel::Effects => &mut self.data.audio.effects,
        };
        let next = ((*target + delta) * 10.0).round() / 10.0;
        *target = clamp_volume(next, 0.0);
        self.bump();
    }

    pub(super) fn rebind(&mut self, slot: usize, new_key: KeyCode) -> bool {
        let changed = rebind_slot(&mut self.data.keybinds, slot, new_key);
        if changed {
            self.bump();
        }
        changed
    }

    pub(super) fn reset_defaults(&mut self) {
        self.data = SettingsData::default();
        self.bump();
    }

    pub(super) fn ability_key(&self, slot: usize) -> Option<KeyCode> {
        self.data.keybinds.get(slot).copied()
    }

    pub(super) fn ability_label(&self, slot: usize) -> Option<&'static str> {
        self.ability_key(slot).and_then(key_name)
    }

    pub(super) fn save(&self) -> bool {
        let Some(path) = settings_path() else {
            warn!("hearthmoor: couldn't save settings (config directory unavailable)");
            return false;
        };
        match write_to(&path, &self.data) {
            Ok(()) => {
                info!("hearthmoor: saved {}", path.display());
                true
            }
            Err(e) => {
                warn!("hearthmoor: couldn't save {}: {e}", path.display());
                false
            }
        }
    }
}

/// UI state of the Settings menu overlay.
#[derive(Resource, Default, Debug)]
pub(super) struct SettingsMenu {
    pub(super) open: bool,
    /// Slot index (`0..4`) currently waiting for a keypress.
    pub(super) capturing: Option<usize>,
    /// True when live edits haven't been persisted to `settings.toml` yet.
    pub(super) dirty: bool,
    /// Short feedback line shown at the bottom of the Settings panel.
    pub(super) status: String,
    /// Suppresses ability firing for the frame a keybind capture finishes.
    block_abilities_this_frame: bool,
}

impl SettingsMenu {
    pub(super) fn blocks_abilities(&self) -> bool {
        self.capturing.is_some() || self.block_abilities_this_frame
    }

    pub(super) fn toggle(&mut self) {
        self.open = !self.open;
        if !self.open {
            self.capturing = None;
        }
    }

    pub(super) fn close(&mut self) {
        self.open = false;
        self.capturing = None;
    }
}

pub(super) fn key_name(code: KeyCode) -> Option<&'static str> {
    SUPPORTED_KEYS
        .iter()
        .find_map(|&(name, k)| (k == code).then_some(name))
}

pub(super) fn parse_key(name: &str) -> Option<KeyCode> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return None;
    }
    SUPPORTED_KEYS
        .iter()
        .find_map(|&(label, k)| label.eq_ignore_ascii_case(trimmed).then_some(k))
}

fn validate_dimension(value: u32, min: u32, max: u32, default: u32) -> u32 {
    if value == 0 {
        default
    } else {
        value.clamp(min, max)
    }
}

pub(super) fn clamp_volume(value: f32, default: f32) -> f32 {
    if value.is_nan() {
        default
    } else {
        value.clamp(0.0, 1.0)
    }
}

/// Parses and deduplicates up to 4 ability keybinds into valid distinct keys.
pub(super) fn sanitize_keybinds(raw: &[String]) -> [KeyCode; ABILITY_SLOTS] {
    let mut out: [Option<KeyCode>; ABILITY_SLOTS] = [None; ABILITY_SLOTS];
    for i in 0..ABILITY_SLOTS {
        if let Some(code) = raw.get(i).and_then(|s| parse_key(s)) {
            if !out.contains(&Some(code)) {
                out[i] = Some(code);
            }
        }
    }
    for i in 0..ABILITY_SLOTS {
        if out[i].is_some() {
            continue;
        }
        let preferred = DEFAULT_KEYCODES[i];
        if !out.contains(&Some(preferred)) {
            out[i] = Some(preferred);
            continue;
        }
        let fallback = DEFAULT_KEYCODES
            .iter()
            .copied()
            .chain(SUPPORTED_KEYS.iter().map(|&(_, k)| k))
            .find(|k| !out.contains(&Some(*k)))
            .unwrap_or(preferred);
        out[i] = Some(fallback);
    }
    std::array::from_fn(|i| out[i].unwrap_or(DEFAULT_KEYCODES[i]))
}

/// Rebinds `slot` to `new_key`, swapping with any other slot that already held `new_key`.
/// Returns `true` when the binding changed.
pub(super) fn rebind_slot(
    keys: &mut [KeyCode; ABILITY_SLOTS],
    slot: usize,
    new_key: KeyCode,
) -> bool {
    if slot >= ABILITY_SLOTS || key_name(new_key).is_none() || keys[slot] == new_key {
        return false;
    }
    if let Some(other) = keys.iter().position(|&k| k == new_key) {
        keys.swap(slot, other);
    } else {
        keys[slot] = new_key;
    }
    true
}

pub(super) fn parse_toml(text: &str) -> Result<SettingsData, toml::de::Error> {
    let file: SettingsFile = toml::from_str(text)?;
    Ok(SettingsData::from_file(file))
}

pub(super) fn to_toml(data: &SettingsData) -> Result<String, toml::ser::Error> {
    toml::to_string_pretty(&data.to_file())
}

fn settings_path() -> Option<PathBuf> {
    benilla_app::config_dir().map(|h| h.join("hearthmoor").join("settings.toml"))
}

pub(super) fn read_from(path: &Path) -> SettingsData {
    match std::fs::read_to_string(path) {
        Ok(text) => match parse_toml(&text) {
            Ok(data) => {
                info!("hearthmoor: loaded {}", path.display());
                data
            }
            Err(e) => {
                warn!(
                    "hearthmoor: {} unreadable, using default settings: {e}",
                    path.display()
                );
                SettingsData::default()
            }
        },
        Err(e) => {
            warn!(
                "hearthmoor: {} missing or unreadable, using default settings: {e}",
                path.display()
            );
            SettingsData::default()
        }
    }
}

pub(super) fn write_to(path: &Path, data: &SettingsData) -> std::io::Result<()> {
    let text = to_toml(data).map_err(std::io::Error::other)?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("toml.tmp");
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, path)
}

/// Handles keybind capture and Escape while the Settings menu is open.
/// Runs ahead of `hero::read_input` and `combat::ability_keys` so consumed keys never leak.
pub(super) fn handle_input(
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut settings: ResMut<Settings>,
    mut menu: ResMut<SettingsMenu>,
) {
    menu.block_abilities_this_frame = false;
    if !menu.open {
        menu.capturing = None;
        return;
    }
    if let Some(slot) = menu.capturing {
        menu.block_abilities_this_frame = true;
        if keys.clear_just_pressed(KeyCode::Escape) {
            menu.capturing = None;
            menu.status = "Rebind cancelled.".into();
            return;
        }
        // Prevent Tab from changing targets while waiting for a keybind press.
        let _ = keys.clear_just_pressed(KeyCode::Tab);
        for &(name, code) in SUPPORTED_KEYS {
            if keys.clear_just_pressed(code) {
                if settings.rebind(slot, code) {
                    menu.dirty = true;
                    menu.status = format!("Slot {} bound to [{name}].", slot + 1);
                } else {
                    menu.status = format!("Slot {} is already [{name}].", slot + 1);
                }
                menu.capturing = None;
                return;
            }
        }
        return;
    }
    if keys.clear_just_pressed(KeyCode::Escape) {
        menu.close();
    }
}

/// Applies video and audio settings live on startup and whenever [`Settings::rev`] advances.
pub(super) fn apply_live(
    mut commands: Commands,
    settings: Res<Settings>,
    mut windows: Query<&mut Window, With<PrimaryWindow>>,
    mut applied_rev: Local<Option<u32>>,
) {
    if *applied_rev == Some(settings.rev) {
        return;
    }
    *applied_rev = Some(settings.rev);

    super::sounds::apply_volumes(
        &mut commands,
        settings.data.audio.master,
        settings.data.audio.music,
        settings.data.audio.effects,
    );

    if let Ok(mut window) = windows.single_mut() {
        let want_mode = if settings.data.video.fullscreen {
            WindowMode::BorderlessFullscreen(MonitorSelection::Current)
        } else {
            WindowMode::Windowed
        };
        if want_mode == WindowMode::Windowed {
            window.resolution.set(
                settings.data.video.width as f32,
                settings.data.video.height as f32,
            );
        }
        let same_mode = matches!(
            (&window.mode, &want_mode),
            (WindowMode::Windowed, WindowMode::Windowed)
                | (
                    WindowMode::BorderlessFullscreen(_),
                    WindowMode::BorderlessFullscreen(_)
                )
        );
        if !same_mode {
            window.mode = want_mode;
        }
    }

    info!(
        "hearthmoor: applied settings ({}x{} {}, master={:.0}% music={:.0}% effects={:.0}%, keys={:?})",
        settings.data.video.width,
        settings.data.video.height,
        if settings.data.video.fullscreen {
            "fullscreen"
        } else {
            "windowed"
        },
        settings.data.audio.master * 100.0,
        settings.data.audio.music * 100.0,
        settings.data.audio.effects * 100.0,
        settings.data.labels(),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_toml_round_trips() {
        let data = SettingsData {
            video: VideoSettings {
                width: 1920,
                height: 1080,
                fullscreen: true,
            },
            audio: AudioSettings {
                master: 0.8,
                music: 0.3,
                effects: 0.6,
            },
            keybinds: [KeyCode::KeyQ, KeyCode::KeyE, KeyCode::KeyR, KeyCode::KeyF],
        };
        let text = to_toml(&data).expect("serialize settings");
        assert!(text.contains("width = 1920"), "{text}");
        assert!(text.contains("fullscreen = true"), "{text}");
        assert!(text.contains("\"Q\""), "{text}");
        let back = parse_toml(&text).expect("parse settings");
        assert_eq!(back, data);
    }

    #[test]
    fn missing_and_corrupt_files_fall_back_to_defaults() {
        let dir =
            std::env::temp_dir().join(format!("hearthmoor-settings-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let missing = dir.join("missing.toml");
        assert_eq!(read_from(&missing), SettingsData::default());

        let corrupt = dir.join("corrupt.toml");
        std::fs::write(&corrupt, "[video\nwidth = \"not-a-number\"").unwrap();
        assert_eq!(read_from(&corrupt), SettingsData::default());

        // Atomic write and reload back.
        let custom = SettingsData {
            video: VideoSettings {
                width: 1600,
                height: 900,
                fullscreen: false,
            },
            audio: AudioSettings {
                master: 0.7,
                music: 0.2,
                effects: 0.9,
            },
            keybinds: [KeyCode::KeyQ, KeyCode::KeyE, KeyCode::KeyR, KeyCode::KeyF],
        };
        let saved = dir.join("settings.toml");
        write_to(&saved, &custom).unwrap();
        assert!(!saved.with_extension("toml.tmp").exists());
        assert_eq!(read_from(&saved), custom);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn volumes_and_dimensions_are_clamped_and_sanitized() {
        assert_eq!(clamp_volume(-0.5, 1.0), 0.0);
        assert_eq!(clamp_volume(1.8, 0.4), 1.0);
        assert_eq!(clamp_volume(f32::NAN, 0.4), 0.4);
        assert_eq!(clamp_volume(f32::INFINITY, 0.4), 1.0);
        assert_eq!(clamp_volume(f32::NEG_INFINITY, 0.4), 0.0);

        let parsed = parse_toml(
            r#"
            [video]
            width = 0
            height = 100

            [audio]
            master = -1.0
            music = 2.5
            effects = nan
            "#,
        )
        .expect("valid toml with out-of-range values");
        assert_eq!(parsed.video.width, DEFAULT_WIDTH);
        assert_eq!(parsed.video.height, MIN_HEIGHT);
        assert_eq!(parsed.audio.master, 0.0);
        assert_eq!(parsed.audio.music, 1.0);
        assert_eq!(parsed.audio.effects, DEFAULT_EFFECTS);
    }

    #[test]
    fn keybind_parsing_rebind_swap_and_load_dedup() {
        assert_eq!(parse_key("q"), Some(KeyCode::KeyQ));
        assert_eq!(parse_key(" F12 "), Some(KeyCode::F12));
        assert_eq!(parse_key("unknown"), None);
        assert_eq!(key_name(KeyCode::Digit1), Some("1"));
        assert_eq!(key_name(KeyCode::KeyR), Some("R"));
        assert_eq!(key_name(KeyCode::Escape), None);

        // Rebind swap on conflict.
        let mut keys = DEFAULT_KEYCODES;
        assert!(rebind_slot(&mut keys, 0, KeyCode::Digit3));
        assert_eq!(
            keys,
            [
                KeyCode::Digit3,
                KeyCode::Digit2,
                KeyCode::Digit1,
                KeyCode::Digit4,
            ]
        );
        // Rebinding to an unbound key replaces only that slot.
        assert!(rebind_slot(&mut keys, 1, KeyCode::KeyQ));
        assert_eq!(
            keys,
            [
                KeyCode::Digit3,
                KeyCode::KeyQ,
                KeyCode::Digit1,
                KeyCode::Digit4,
            ]
        );
        // Rebinding to an unsupported key or same key does nothing.
        assert!(!rebind_slot(&mut keys, 1, KeyCode::Escape));
        assert!(!rebind_slot(&mut keys, 1, KeyCode::KeyQ));

        // Load deduplication & invalid key fallback always yield 4 distinct valid keys.
        let deduped = sanitize_keybinds(&["Q".into(), "Q".into(), "NOT_A_KEY".into(), "q".into()]);
        assert_eq!(deduped[0], KeyCode::KeyQ);
        for i in 0..ABILITY_SLOTS {
            assert!(key_name(deduped[i]).is_some());
            for j in (i + 1)..ABILITY_SLOTS {
                assert_ne!(deduped[i], deduped[j], "duplicate key in {deduped:?}");
            }
        }
    }

    #[test]
    fn handle_input_captures_key_and_cancels_or_closes_on_escape() {
        let mut app = App::new();
        app.init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<Settings>()
            .init_resource::<SettingsMenu>()
            .add_systems(Update, handle_input);

        // Open menu and start capturing slot 0.
        {
            let mut menu = app.world_mut().resource_mut::<SettingsMenu>();
            menu.open = true;
            menu.capturing = Some(0);
        }
        // Escape cancels rebind without closing the menu and clears Escape just_pressed.
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::Escape);
        app.update();
        assert!(app.world().resource::<SettingsMenu>().open);
        assert_eq!(app.world().resource::<SettingsMenu>().capturing, None);
        assert!(app.world().resource::<SettingsMenu>().blocks_abilities());
        assert!(!app
            .world()
            .resource::<ButtonInput<KeyCode>>()
            .just_pressed(KeyCode::Escape));
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .reset_all();

        // Capture slot 0 -> press R -> binds slot 0 to R, clears just_pressed(KeyR), blocks abilities this frame.
        app.world_mut().resource_mut::<SettingsMenu>().capturing = Some(0);
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::KeyR);
        app.update();
        assert_eq!(
            app.world().resource::<Settings>().ability_key(0),
            Some(KeyCode::KeyR)
        );
        assert_eq!(app.world().resource::<SettingsMenu>().capturing, None);
        assert!(app.world().resource::<SettingsMenu>().blocks_abilities());
        assert!(!app
            .world()
            .resource::<ButtonInput<KeyCode>>()
            .just_pressed(KeyCode::KeyR));
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .reset_all();

        // Next frame without capture: Escape closes the open menu.
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::Escape);
        app.update();
        assert!(!app.world().resource::<SettingsMenu>().open);
        assert!(!app.world().resource::<SettingsMenu>().blocks_abilities());
    }
}
