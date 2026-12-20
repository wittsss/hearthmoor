//! The interface, in Hearthmoor's dark-and-gold style and the client's own font: the skills
//! panel, the hero's health and action bar, the target frame and the chronicle.

use benilla_app::host::HitFlash;
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;

use super::combat::{HeroState, Target};
use super::creatures::Creature;
use super::data::Zone;
use super::effects::Afflictions;
use super::settings::{AudioChannel, Settings, SettingsMenu, RESOLUTIONS, VOLUME_STEP};
use super::skills::{CombatStyle, Skill, Skills};

const PANEL: u32 = 0x18110B;
const PANEL_ALPHA: f32 = 0.86;
pub(super) const EDGE: u32 = 0x8A6A3A;
pub(super) const GOLD: u32 = 0xF2CF6B;
pub(super) const TEXT: u32 = 0xE8DFCF;
pub(super) const DIM: u32 = 0x9A8F80;
pub(super) const BAR_BG: u32 = 0x0B0806;
const HEALTH: u32 = 0x3FB04A;
const ENEMY_HEALTH: u32 = 0xC8382E;
/// A foe's heavy blow winding up, and its bandage being bound.
const CAST_BLOW: u32 = 0xE8841C;
const CAST_BANDAGE: u32 = 0x6FBF73;
/// An ability button whose payoff is ready: a bright edge over a warm fill.
const GLOW: u32 = 0xFFE680;
const GLOW_FILL: u32 = 0x4A3510;
/// Lines the chronicle keeps on screen.
const CHRONICLE_LINES: usize = 10;

pub(super) fn rgb(hex: u32) -> Color {
    Color::srgb_u8((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

fn panel_color() -> Color {
    rgb(PANEL).with_alpha(PANEL_ALPHA)
}

/// The running log on the right: kills, level-ups, deaths; and the interface sounds that go with
/// them ([`play_cues`]).
#[derive(Resource, Default)]
pub(super) struct Chronicle {
    lines: std::collections::VecDeque<(String, u32)>,
    changed: bool,
    cues: Vec<&'static str>,
}

impl Chronicle {
    pub(super) fn say(&mut self, text: impl Into<String>, color: u32) {
        let text = text.into();
        info!("chronicle: {text}");
        self.lines.push_back((text, color));
        while self.lines.len() > CHRONICLE_LINES {
            self.lines.pop_front();
        }
        self.changed = true;
    }

    /// The lines said so far, oldest first.
    #[cfg(test)]
    pub(super) fn said(&self) -> Vec<&str> {
        self.lines.iter().map(|(t, _)| t.as_str()).collect()
    }

    /// Plays an interface sound, a `SoundEntries` name ([`super::sounds`]).
    pub(super) fn cue(&mut self, name: &'static str) {
        if !self.cues.contains(&name) {
            self.cues.push(name);
        }
    }
}

/// Hands the frame's sounds to the client's `PlaySoundByName` path, unless muted by settings.
pub(super) fn play_cues(
    mut chronicle: ResMut<Chronicle>,
    settings: Option<Res<Settings>>,
    sounds: Option<Res<benilla_app::host::MessageSounds>>,
) {
    if chronicle.cues.is_empty() {
        return;
    }
    let cues = std::mem::take(&mut chronicle.cues);
    let audible = settings
        .as_deref()
        .is_none_or(|s| super::sounds::cues_audible(s.data.audio.master, s.data.audio.effects));
    if !audible {
        return;
    }
    if let Some(sounds) = sounds {
        for c in cues {
            sounds.push_cue(c);
        }
    }
}

/// A node the world must not take clicks through.
#[derive(Component)]
pub(super) struct Blocks;

/// Is the pointer over the interface? Clicks and the wheel there are the UI's, not the world's.
#[derive(SystemParam)]
pub(super) struct OverUi<'w, 's> {
    nodes: Query<'w, 's, &'static Interaction, With<Blocks>>,
    /// The stock windows (bags, character), as the client's own UI reports the pointer.
    stock: Option<Res<'w, benilla_app::host::PointerOverUi>>,
}

impl OverUi<'_, '_> {
    pub(super) fn any(&self) -> bool {
        self.stock.as_ref().is_some_and(|s| s.0)
            || self.nodes.iter().any(|i| *i != Interaction::None)
    }
}

#[derive(Component)]
pub(super) struct HeaderText;
#[derive(Component)]
pub(super) struct SkillLevel(usize);
#[derive(Component)]
pub(super) struct SkillFill(usize);
#[derive(Component)]
pub(super) struct SkillXp(usize);
#[derive(Component)]
pub(super) struct HpFill;
#[derive(Component)]
pub(super) struct HpText;
#[derive(Component)]
pub(super) struct SlotButton(usize);
#[derive(Component)]
pub(super) struct SlotKeyText(usize);
#[derive(Component)]
pub(super) struct SlotName(usize);
#[derive(Component)]
pub(super) struct SlotCooldown(usize);
#[derive(Component)]
pub(super) struct SlotCooldownText(usize);
#[derive(Component)]
pub(super) struct SlotLevel(usize);
#[derive(Component)]
pub(super) struct KitButton;
#[derive(Component)]
pub(super) struct KitLabel;
#[derive(Component)]
pub(super) struct KeybindSlotLabel(usize);
/// Interactive controls for the Settings HUD toggle and overlay panel.
#[derive(Component, Clone, Copy)]
pub(super) enum SettingsAction {
    Toggle,
    Close,
    Resolution(u32, u32),
    ToggleFullscreen,
    Volume(AudioChannel, i8),
    Rebind(usize),
    ApplySave,
    ResetDefaults,
}
#[derive(Component)]
pub(super) struct SettingsRoot;
#[derive(Component)]
pub(super) struct SettingsToggleButton;
#[derive(Component)]
pub(super) struct ResolutionButton(u32, u32);
#[derive(Component)]
pub(super) struct FullscreenButton;
#[derive(Component)]
pub(super) struct FullscreenText;
#[derive(Component)]
pub(super) struct VolumeFill(AudioChannel);
#[derive(Component)]
pub(super) struct VolumeText(AudioChannel);
#[derive(Component)]
pub(super) struct KeybindButton(usize);
#[derive(Component)]
pub(super) struct KeybindText(usize);
#[derive(Component)]
pub(super) struct SettingsStatusText;
/// One of the three combat-style buttons.
#[derive(Component)]
pub(super) struct StyleButton(CombatStyle);
#[derive(Component)]
pub(super) struct StyleLabel(CombatStyle);
#[derive(Component)]
pub(super) struct TargetRoot;
#[derive(Component)]
pub(super) struct TargetName;
#[derive(Component)]
pub(super) struct TargetFill;
#[derive(Component)]
pub(super) struct TargetHp;
/// The bar under the target frame that shows a foe's heavy blow winding up or its bandage.
#[derive(Component)]
pub(super) struct CastRoot;
#[derive(Component)]
pub(super) struct CastName;
#[derive(Component)]
pub(super) struct CastFill;
#[derive(Component)]
pub(super) struct ChronicleLine(usize);

pub(super) fn text(
    font: &Handle<Font>,
    s: impl Into<String>,
    size: f32,
    color: u32,
) -> impl Bundle {
    (
        Text::new(s),
        TextFont {
            font: font.clone(),
            font_size: size,
            ..default()
        },
        TextColor(rgb(color)),
        TextShadow {
            offset: Vec2::splat(1.0),
            color: Color::BLACK,
        },
    )
}

pub(super) fn panel(node: Node) -> impl Bundle {
    (
        Node {
            border: UiRect::all(Val::Px(1.0)),
            ..node
        },
        BackgroundColor(panel_color()),
        BorderColor::all(rgb(EDGE)),
        Interaction::default(),
        Blocks,
    )
}

/// A bar: a dark track holding a fill whose width is the share.
fn bar(height: f32, fill: u32, marker: impl Bundle) -> impl Bundle {
    (
        Node {
            width: Val::Percent(100.0),
            height: Val::Px(height),
            border: UiRect::all(Val::Px(1.0)),
            ..default()
        },
        BackgroundColor(rgb(BAR_BG)),
        BorderColor::all(rgb(EDGE).with_alpha(0.6)),
        children![(
            Node {
                width: Val::Percent(0.0),
                height: Val::Percent(100.0),
                ..default()
            },
            BackgroundColor(rgb(fill)),
            marker,
        )],
    )
}

/// Skills panel, left: compact vertical spacing so all 7 skills stay clear of the bottom bar
/// even at smaller window heights.
fn spawn_skills_panel(commands: &mut Commands, f: &Handle<Font>, kit_name: &str) {
    let mut skills_panel = commands.spawn((
        panel(Node {
            position_type: PositionType::Absolute,
            left: Val::Px(14.0),
            top: Val::Px(70.0),
            width: Val::Px(250.0),
            padding: UiRect::axes(Val::Px(12.0), Val::Px(8.0)),
            row_gap: Val::Px(5.0),
            flex_direction: FlexDirection::Column,
            ..default()
        }),
        GlobalZIndex(300),
    ));
    skills_panel.with_children(|p| {
        p.spawn(Node {
            justify_content: JustifyContent::SpaceBetween,
            align_items: AlignItems::Center,
            ..default()
        })
        .with_children(|hdr| {
            hdr.spawn(text(f, "SKILLS", 16.0, GOLD));
            hdr.spawn((
                Button,
                panel(Node {
                    padding: UiRect::axes(Val::Px(8.0), Val::Px(2.0)),
                    ..default()
                }),
                KitButton,
            ))
            .with_children(|b| {
                b.spawn((text(f, format!("Kit: {kit_name}"), 12.0, GOLD), KitLabel));
            });
        });
        for (i, skill) in Skill::ALL.iter().enumerate() {
            p.spawn(Node {
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(2.0),
                ..default()
            })
            .with_children(|row| {
                row.spawn(Node {
                    justify_content: JustifyContent::SpaceBetween,
                    ..default()
                })
                .with_children(|line| {
                    line.spawn(text(f, skill.name(), 14.0, TEXT));
                    line.spawn((text(f, "Lv 1", 14.0, GOLD), SkillLevel(i)));
                });
                row.spawn(bar(6.0, skill.color(), SkillFill(i)));
                row.spawn((text(f, "", 11.0, DIM), SkillXp(i)));
            });
        }
        p.spawn(text(
            f,
            "Click: walk / fight / talk   Tab: next foe\n1-4: abilities\nWheel: zoom   Q/E or middle-drag: turn",
            11.0,
            DIM,
        ));
    });
}

pub(super) fn setup(
    mut commands: Commands,
    assets: Res<AssetServer>,
    zone: Res<Zone>,
    state: Res<HeroState>,
    settings: Res<Settings>,
) {
    let font: Handle<Font> = assets.load("mpq://Fonts/FRIZQT__.TTF");
    let f = &font;
    info!(
        "hearthmoor: {} kit, {} ({} max), {} abilities on the bar",
        state.kit.name,
        state.kit.resource.name(),
        state.kit.max,
        state.abilities.len()
    );

    // Header, top left.
    commands.spawn((
        Node {
            position_type: PositionType::Absolute,
            left: Val::Px(16.0),
            top: Val::Px(10.0),
            flex_direction: FlexDirection::Column,
            ..default()
        },
        GlobalZIndex(300),
        children![
            text(f, "HEARTHMOOR", 28.0, GOLD),
            (text(f, zone.0.name.clone(), 15.0, DIM), HeaderText),
        ],
    ));

    spawn_skills_panel(&mut commands, f, &state.kit.name);

    // Health and action bar, bottom centre.
    let mut bottom = commands.spawn((
        Node {
            position_type: PositionType::Absolute,
            bottom: Val::Px(18.0),
            left: Val::Percent(50.0),
            margin: UiRect::left(Val::Px(-220.0)),
            width: Val::Px(440.0),
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::Center,
            row_gap: Val::Px(8.0),
            ..default()
        },
        GlobalZIndex(300),
    ));
    bottom.with_children(|p| {
        p.spawn(panel(Node {
            width: Val::Percent(100.0),
            padding: UiRect::all(Val::Px(6.0)),
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(3.0),
            ..default()
        }))
        .with_children(|hp| {
            hp.spawn(bar(14.0, HEALTH, HpFill));
            hp.spawn((text(f, "", 12.0, TEXT), HpText));
        });
        // The combat style: which skill the damage the hero deals trains.
        p.spawn(Node {
            width: Val::Percent(100.0),
            column_gap: Val::Px(4.0),
            ..default()
        })
        .with_children(|row| {
            for style in CombatStyle::ALL {
                row.spawn((
                    Button,
                    panel(Node {
                        flex_grow: 1.0,
                        flex_basis: Val::Px(0.0),
                        padding: UiRect::axes(Val::Px(4.0), Val::Px(3.0)),
                        justify_content: JustifyContent::Center,
                        ..default()
                    }),
                    StyleButton(style),
                ))
                .with_children(|b| {
                    b.spawn((
                        text(
                            f,
                            format!("{} ({})", style.name(), style.skill().name()),
                            12.0,
                            DIM,
                        ),
                        StyleLabel(style),
                    ));
                });
            }
        });
        p.spawn(Node {
            column_gap: Val::Px(8.0),
            ..default()
        })
        .with_children(|slots| {
            for (i, a) in state.abilities.iter().enumerate() {
                slots
                    .spawn((
                        Button,
                        panel(Node {
                            width: Val::Px(104.0),
                            height: Val::Px(58.0),
                            padding: UiRect::all(Val::Px(6.0)),
                            flex_direction: FlexDirection::Column,
                            justify_content: JustifyContent::SpaceBetween,
                            overflow: Overflow::clip(),
                            ..default()
                        }),
                        SlotButton(i),
                    ))
                    .with_children(|s| {
                        // The cooldown sweep: a shade that drains from the top.
                        s.spawn((
                            Node {
                                position_type: PositionType::Absolute,
                                left: Val::Px(0.0),
                                right: Val::Px(0.0),
                                bottom: Val::Px(0.0),
                                height: Val::Percent(0.0),
                                ..default()
                            },
                            BackgroundColor(Color::BLACK.with_alpha(0.62)),
                            SlotCooldown(i),
                        ));
                        s.spawn(Node {
                            justify_content: JustifyContent::SpaceBetween,
                            ..default()
                        })
                        .with_children(|l| {
                            let label = settings
                                .ability_label(i)
                                .map_or_else(|| a.def.slot.to_string(), str::to_string);
                            l.spawn((text(f, format!("[{label}]"), 13.0, DIM), SlotKeyText(i)));
                            l.spawn((text(f, "", 13.0, GOLD), SlotCooldownText(i)));
                        });
                        s.spawn((text(f, a.def.name.clone(), 12.0, TEXT), SlotName(i)));
                        s.spawn((text(f, "", 11.0, GOLD), SlotLevel(i)));
                    });
            }
        });
    });

    // Target frame, top centre.
    commands.spawn((
        panel(Node {
            position_type: PositionType::Absolute,
            top: Val::Px(14.0),
            left: Val::Percent(50.0),
            margin: UiRect::left(Val::Px(-150.0)),
            width: Val::Px(300.0),
            padding: UiRect::all(Val::Px(8.0)),
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(4.0),
            display: Display::None,
            ..default()
        }),
        GlobalZIndex(300),
        TargetRoot,
        children![
            (text(f, "", 16.0, GOLD), TargetName),
            bar(12.0, ENEMY_HEALTH, TargetFill),
            (text(f, "", 12.0, TEXT), TargetHp),
        ],
    ));

    // A foe's wind-up or bandage, just under the target frame: seen whoever is targeted.
    commands.spawn((
        panel(Node {
            position_type: PositionType::Absolute,
            top: Val::Px(96.0),
            left: Val::Percent(50.0),
            margin: UiRect::left(Val::Px(-150.0)),
            width: Val::Px(300.0),
            padding: UiRect::all(Val::Px(8.0)),
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(4.0),
            display: Display::None,
            ..default()
        }),
        GlobalZIndex(300),
        CastRoot,
        children![
            (text(f, "", 15.0, GOLD), CastName),
            bar(12.0, CAST_BLOW, CastFill),
        ],
    ));

    // Chronicle, right.
    let mut log = commands.spawn((
        panel(Node {
            position_type: PositionType::Absolute,
            right: Val::Px(14.0),
            bottom: Val::Px(18.0),
            width: Val::Px(320.0),
            padding: UiRect::all(Val::Px(12.0)),
            row_gap: Val::Px(4.0),
            flex_direction: FlexDirection::Column,
            ..default()
        }),
        GlobalZIndex(300),
    ));
    log.with_children(|p| {
        p.spawn(text(f, "CHRONICLE", 18.0, GOLD));
        for i in 0..CHRONICLE_LINES {
            p.spawn((text(f, "", 13.0, TEXT), ChronicleLine(i)));
        }
    });

    // Settings toggle button, bottom left (clear of skills, action bar, and chronicle).
    commands
        .spawn((
            Button,
            panel(Node {
                position_type: PositionType::Absolute,
                left: Val::Px(14.0),
                bottom: Val::Px(18.0),
                padding: UiRect::axes(Val::Px(14.0), Val::Px(7.0)),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            }),
            GlobalZIndex(300),
            SettingsToggleButton,
            SettingsAction::Toggle,
        ))
        .with_children(|b| {
            b.spawn(text(f, "Settings", 14.0, GOLD));
        });

    // Settings overlay panel, centred.
    let mut settings_panel = commands.spawn((
        panel(Node {
            position_type: PositionType::Absolute,
            top: Val::Px(64.0),
            left: Val::Percent(50.0),
            margin: UiRect::left(Val::Px(-230.0)),
            width: Val::Px(460.0),
            padding: UiRect::all(Val::Px(14.0)),
            row_gap: Val::Px(10.0),
            flex_direction: FlexDirection::Column,
            display: Display::None,
            ..default()
        }),
        GlobalZIndex(500),
        SettingsRoot,
    ));
    settings_panel.with_children(|p| {
        // Title row.
        p.spawn(Node {
            justify_content: JustifyContent::SpaceBetween,
            align_items: AlignItems::Center,
            ..default()
        })
        .with_children(|hdr| {
            hdr.spawn(text(f, "SETTINGS", 20.0, GOLD));
            hdr.spawn((
                Button,
                panel(Node {
                    padding: UiRect::axes(Val::Px(10.0), Val::Px(3.0)),
                    ..default()
                }),
                SettingsAction::Close,
            ))
            .with_children(|b| {
                b.spawn(text(f, "X", 14.0, TEXT));
            });
        });

        // Video section.
        p.spawn(text(f, "VIDEO", 14.0, GOLD));
        p.spawn(Node {
            column_gap: Val::Px(6.0),
            ..default()
        })
        .with_children(|row| {
            for &(w, h) in RESOLUTIONS {
                row.spawn((
                    Button,
                    panel(Node {
                        flex_grow: 1.0,
                        flex_basis: Val::Px(0.0),
                        padding: UiRect::axes(Val::Px(4.0), Val::Px(5.0)),
                        justify_content: JustifyContent::Center,
                        ..default()
                    }),
                    ResolutionButton(w, h),
                    SettingsAction::Resolution(w, h),
                ))
                .with_children(|b| {
                    b.spawn(text(f, format!("{w}x{h}"), 12.0, TEXT));
                });
            }
        });
        p.spawn(Node {
            justify_content: JustifyContent::SpaceBetween,
            align_items: AlignItems::Center,
            ..default()
        })
        .with_children(|row| {
            row.spawn(text(f, "Display Mode", 13.0, TEXT));
            row.spawn((
                Button,
                panel(Node {
                    width: Val::Px(140.0),
                    padding: UiRect::axes(Val::Px(10.0), Val::Px(5.0)),
                    justify_content: JustifyContent::Center,
                    ..default()
                }),
                FullscreenButton,
                SettingsAction::ToggleFullscreen,
            ))
            .with_children(|b| {
                b.spawn((text(f, "Windowed", 13.0, GOLD), FullscreenText));
            });
        });

        // Audio section.
        p.spawn(text(f, "AUDIO", 14.0, GOLD));
        for ch in AudioChannel::ALL {
            p.spawn(Node {
                column_gap: Val::Px(8.0),
                align_items: AlignItems::Center,
                ..default()
            })
            .with_children(|row| {
                row.spawn(Node {
                    width: Val::Px(62.0),
                    ..default()
                })
                .with_children(|lbl| {
                    lbl.spawn(text(f, ch.label(), 13.0, TEXT));
                });
                row.spawn((
                    Button,
                    panel(Node {
                        width: Val::Px(26.0),
                        padding: UiRect::axes(Val::Px(6.0), Val::Px(3.0)),
                        justify_content: JustifyContent::Center,
                        ..default()
                    }),
                    SettingsAction::Volume(ch, -1),
                ))
                .with_children(|b| {
                    b.spawn(text(f, "-", 14.0, GOLD));
                });
                row.spawn(Node {
                    flex_grow: 1.0,
                    ..default()
                })
                .with_children(|track| {
                    track.spawn(bar(10.0, GOLD, VolumeFill(ch)));
                });
                row.spawn((
                    Button,
                    panel(Node {
                        width: Val::Px(26.0),
                        padding: UiRect::axes(Val::Px(6.0), Val::Px(3.0)),
                        justify_content: JustifyContent::Center,
                        ..default()
                    }),
                    SettingsAction::Volume(ch, 1),
                ))
                .with_children(|b| {
                    b.spawn(text(f, "+", 14.0, GOLD));
                });
                row.spawn(Node {
                    width: Val::Px(42.0),
                    justify_content: JustifyContent::End,
                    ..default()
                })
                .with_children(|pct| {
                    pct.spawn((text(f, "100%", 12.0, DIM), VolumeText(ch)));
                });
            });
        }

        // Ability keybinds section.
        p.spawn(text(f, "ABILITY KEYBINDS", 14.0, GOLD));
        for (i, a) in state.abilities.iter().enumerate() {
            p.spawn(Node {
                justify_content: JustifyContent::SpaceBetween,
                align_items: AlignItems::Center,
                ..default()
            })
            .with_children(|row| {
                row.spawn((
                    text(f, format!("Slot {} · {}", i + 1, a.def.name), 13.0, TEXT),
                    KeybindSlotLabel(i),
                ));
                row.spawn((
                    Button,
                    panel(Node {
                        width: Val::Px(120.0),
                        padding: UiRect::axes(Val::Px(8.0), Val::Px(4.0)),
                        justify_content: JustifyContent::Center,
                        ..default()
                    }),
                    KeybindButton(i),
                    SettingsAction::Rebind(i),
                ))
                .with_children(|b| {
                    let label = settings
                        .ability_label(i)
                        .map_or_else(|| a.def.slot.to_string(), str::to_string);
                    b.spawn((text(f, format!("[{label}]"), 13.0, GOLD), KeybindText(i)));
                });
            });
        }

        // Status line & action footer.
        p.spawn((
            text(f, "Esc cancels rebind or closes.", 11.0, DIM),
            SettingsStatusText,
        ));
        p.spawn(Node {
            column_gap: Val::Px(8.0),
            margin: UiRect::top(Val::Px(2.0)),
            ..default()
        })
        .with_children(|row| {
            row.spawn((
                Button,
                Node {
                    flex_grow: 1.0,
                    padding: UiRect::axes(Val::Px(10.0), Val::Px(6.0)),
                    border: UiRect::all(Val::Px(1.0)),
                    justify_content: JustifyContent::Center,
                    ..default()
                },
                BackgroundColor(rgb(0x4A3214)),
                BorderColor::all(rgb(GOLD)),
                Interaction::default(),
                Blocks,
                SettingsAction::ApplySave,
            ))
            .with_children(|b| {
                b.spawn(text(f, "Apply & Save", 13.0, GOLD));
            });
            row.spawn((
                Button,
                panel(Node {
                    flex_grow: 1.0,
                    padding: UiRect::axes(Val::Px(10.0), Val::Px(6.0)),
                    justify_content: JustifyContent::Center,
                    ..default()
                }),
                SettingsAction::ResetDefaults,
            ))
            .with_children(|b| {
                b.spawn(text(f, "Reset Defaults", 13.0, TEXT));
            });
            row.spawn((
                Button,
                panel(Node {
                    padding: UiRect::axes(Val::Px(14.0), Val::Px(6.0)),
                    justify_content: JustifyContent::Center,
                    ..default()
                }),
                SettingsAction::Close,
            ))
            .with_children(|b| {
                b.spawn(text(f, "Close", 13.0, DIM));
            });
        });
    });
}

/// A left click presses an ability slot.
pub(super) fn action_clicks(
    mouse: Res<ButtonInput<MouseButton>>,
    slots: Query<(&Interaction, &SlotButton)>,
    mut state: ResMut<HeroState>,
) {
    for (interaction, slot) in &slots {
        if *interaction == Interaction::Pressed && mouse.just_pressed(MouseButton::Left) {
            if let Some(a) = state.abilities.get_mut(slot.0) {
                a.press();
            }
        }
    }
}

/// A left click picks the combat style.
pub(super) fn style_clicks(
    mouse: Res<ButtonInput<MouseButton>>,
    buttons: Query<(&Interaction, &StyleButton)>,
    mut style: ResMut<CombatStyle>,
    mut chronicle: ResMut<Chronicle>,
) {
    for (interaction, button) in &buttons {
        if *interaction == Interaction::Pressed
            && mouse.just_pressed(MouseButton::Left)
            && *style != button.0
        {
            *style = button.0;
            chronicle.say(
                format!(
                    "{}: the damage you deal trains {}.",
                    button.0.name(),
                    button.0.skill().name()
                ),
                0xC8BEA8,
            );
        }
    }
}

/// A left click cycles the active combat kit (Warrior <-> Rogue) when out of combat.
#[allow(clippy::too_many_arguments)]
pub(super) fn kit_clicks(
    mouse: Res<ButtonInput<MouseButton>>,
    buttons: Query<&Interaction, With<KitButton>>,
    skills: Res<Skills>,
    quests: Res<super::quests::Quests>,
    creatures: Query<&Creature>,
    mut state: ResMut<HeroState>,
    mut chronicle: ResMut<Chronicle>,
) {
    if !mouse.just_pressed(MouseButton::Left) {
        return;
    }
    if !buttons.iter().any(|i| *i == Interaction::Pressed) {
        return;
    }
    let in_combat = state.in_combat()
        || creatures
            .iter()
            .any(|c| c.alive() && c.mode == super::creatures::Mode::Chase);
    if let Err(why) = super::abilities::can_swap_kit(in_combat, state.dead()) {
        chronicle.say(why.to_string(), 0xE06A5A);
        return;
    }
    let Some(next) = super::abilities::book().next_kit(&state.kit.id) else {
        return;
    };
    state.switch_kit(next, &skills, &quests);
    chronicle.say(
        format!("Switched kit to {} ({}).", next.name, next.resource.name()),
        0xA8C8F0,
    );
}

/// Keeps the kit button and ability names in step whenever the active kit changes.
#[allow(clippy::type_complexity)]
pub(super) fn refresh_kit(
    state: Res<HeroState>,
    mut last_kit: Local<String>,
    mut kit_label: Query<&mut Text, With<KitLabel>>,
    mut slot_names: Query<(&mut Text, &SlotName), Without<KitLabel>>,
    mut bind_labels: Query<(&mut Text, &KeybindSlotLabel), (Without<KitLabel>, Without<SlotName>)>,
) {
    if *last_kit == state.kit.id {
        return;
    }
    *last_kit = state.kit.id.clone();
    for mut t in &mut kit_label {
        set_text(&mut t, format!("Kit: {}", state.kit.name));
    }
    for (mut t, s) in &mut slot_names {
        if let Some(a) = state.abilities.get(s.0) {
            set_text(&mut t, a.def.name.clone());
        }
    }
    for (mut t, b) in &mut bind_labels {
        if let Some(a) = state.abilities.get(b.0) {
            set_text(&mut t, format!("Slot {} · {}", b.0 + 1, a.def.name));
        }
    }
}

/// Lights the chosen style's button.
pub(super) fn refresh_style(
    style: Res<CombatStyle>,
    mut buttons: Query<(&mut BorderColor, &StyleButton)>,
    mut labels: Query<(&mut TextColor, &StyleLabel)>,
) {
    if !style.is_changed() {
        return;
    }
    for (mut border, b) in &mut buttons {
        *border = BorderColor::all(rgb(if b.0 == *style { GOLD } else { EDGE }));
    }
    for (mut color, l) in &mut labels {
        color.0 = rgb(if l.0 == *style { GOLD } else { DIM });
    }
}

fn thousands(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

#[allow(clippy::type_complexity)] // one Bevy system's disjoint text queries
pub(super) fn refresh_skills(
    skills: Res<Skills>,
    zone: Res<Zone>,
    mut header: Query<&mut Text, With<HeaderText>>,
    mut levels: Query<(&mut Text, &SkillLevel), Without<HeaderText>>,
    mut xps: Query<(&mut Text, &SkillXp), (Without<HeaderText>, Without<SkillLevel>)>,
    mut fills: Query<(&mut Node, &SkillFill)>,
) {
    if !skills.is_changed() {
        return;
    }
    for mut t in &mut header {
        t.0 = format!(
            "{}  ·  Combat level {}  ·  Total level {}",
            zone.0.name,
            skills.combat_level(),
            skills.total_level()
        );
    }
    for (mut t, l) in &mut levels {
        t.0 = format!("Lv {}", skills.level(Skill::ALL[l.0]));
    }
    for (mut t, x) in &mut xps {
        let s = Skill::ALL[x.0];
        t.0 = if skills.level(s) >= super::skills::MAX_LEVEL {
            format!("{} xp · max level", thousands(skills.xp(s)))
        } else {
            format!(
                "{} xp · {} to next",
                thousands(skills.xp(s)),
                thousands(skills.to_next(s))
            )
        };
    }
    for (mut n, fill) in &mut fills {
        n.width = Val::Percent(skills.progress(Skill::ALL[fill.0]) * 100.0);
    }
}

#[allow(clippy::type_complexity)] // one Bevy system's disjoint text queries
pub(super) fn refresh_bar(
    state: Res<HeroState>,
    skills: Res<Skills>,
    target: Res<Target>,
    afflictions: Res<Afflictions>,
    mut hp_fill: Query<&mut Node, With<HpFill>>,
    mut hp_text: Query<&mut Text, With<HpText>>,
    mut buttons: Query<(&mut BorderColor, &mut BackgroundColor, &SlotButton)>,
    mut sweeps: Query<(&mut Node, &SlotCooldown), Without<HpFill>>,
    mut cd_texts: Query<(&mut Text, &SlotCooldownText), Without<HpText>>,
    mut levels: Query<(&mut Text, &SlotLevel), (Without<HpText>, Without<SlotCooldownText>)>,
    mut shown: Local<[Option<LockState>; 4]>,
    mut shown_kit: Local<String>,
) {
    if *shown_kit != state.kit.id {
        *shown_kit = state.kit.id.clone();
        *shown = [None; 4];
    }
    let share = if state.max_hp > 0.0 {
        (state.hp / state.max_hp).clamp(0.0, 1.0)
    } else {
        0.0
    };
    for mut n in &mut hp_fill {
        n.width = Val::Percent(share * 100.0);
    }
    for mut t in &mut hp_text {
        let now = if state.dead() {
            "Dead".into()
        } else {
            format!(
                "Health {} / {}  ·  {} {} / {}",
                state.hp.ceil() as u32,
                state.max_hp as u32,
                state.kit.resource.name(),
                state.resource.floor() as u32,
                state.kit.max as u32,
            )
        };
        set_text(&mut t, now);
    }
    let target_fx = target.entity.and_then(|e| afflictions.get(e));
    for (mut border, mut fill, b) in &mut buttons {
        let a = &state.abilities[b.0];
        // Glows while it is ready, affordable, and what it pays off is there.
        let glowing = state.glows(b.0, target_fx);
        let (edge, back) = if glowing {
            (rgb(GLOW), rgb(GLOW_FILL).with_alpha(0.92))
        } else if a.is_buffered() {
            (rgb(GOLD), panel_color())
        } else {
            (rgb(EDGE), panel_color())
        };
        if border.top != edge {
            *border = BorderColor::all(edge);
        }
        if fill.0 != back {
            fill.0 = back;
        }
    }
    for (mut n, s) in &mut sweeps {
        let a = &state.abilities[s.0];
        // A locked slot stays shaded over.
        let share = if a.unlocked {
            (a.left / a.def.cooldown).clamp(0.0, 1.0)
        } else {
            1.0
        };
        n.height = Val::Percent(share * 100.0);
    }
    for (mut t, s) in &mut cd_texts {
        let a = &state.abilities[s.0];
        let now = if !(a.unlocked && a.left > 0.0) {
            String::new()
        } else if a.left < 2.0 {
            format!("{:.1}", a.left)
        } else {
            format!("{}", a.left.ceil() as u32)
        };
        set_text(&mut t, now);
    }
    // The lock label is built only when a slot's lock state changes, not every frame.
    for (mut t, s) in &mut levels {
        let a = &state.abilities[s.0];
        let lock = if a.unlocked {
            LockState::Open
        } else if a.def.unlocked_at(skills.level(a.def.unlock.skill)) {
            LockState::Untaught
        } else {
            LockState::NeedsLevel
        };
        if shown.get(s.0).is_some_and(|k| *k == Some(lock)) {
            continue;
        }
        let now = match lock {
            LockState::Open => String::new(),
            LockState::Untaught => "Not yet learned".into(),
            LockState::NeedsLevel => a.def.needs(),
        };
        set_text(&mut t, now);
        if let Some(k) = shown.get_mut(s.0) {
            *k = Some(lock);
        }
    }
}

/// Why an action-bar slot is locked, which is all its label depends on.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum LockState {
    Open,
    /// The skill level is there; the trainer's quest is not done.
    Untaught,
    NeedsLevel,
}

/// Writes `now` into `t` only when it differs, so an unchanged label is not flagged `Changed`
/// and re-shaped every frame.
fn set_text(t: &mut Mut<Text>, now: String) {
    if t.0 != now {
        t.0 = now;
    }
}

/// Duration of the hit flash, on the target frame and on the struck model, seconds.
pub(super) const TARGET_FLASH_S: f32 = 0.12;

#[allow(clippy::type_complexity)] // one Bevy system's disjoint UI queries
pub(super) fn refresh_target(
    time: Res<Time>,
    target: Res<Target>,
    creatures: Query<(&Creature, Option<&HitFlash>)>,
    mut root: Query<(&mut Node, &mut BorderColor), With<TargetRoot>>,
    mut name: Query<&mut Text, With<TargetName>>,
    mut hp: Query<&mut Text, (With<TargetHp>, Without<TargetName>)>,
    mut fill: Query<&mut Node, (With<TargetFill>, Without<TargetRoot>)>,
) {
    let hit = target.entity.and_then(|e| creatures.get(e).ok());
    let c = hit.map(|(c, _)| c);
    // The frame flashes with the target's model: the [`HitFlash`] a hit put on it lands with the
    // blow (`combat::land_swings`), not when its damage was computed.
    let flashing = hit
        .and_then(|(_, f)| f)
        .is_some_and(|f| f.until > time.elapsed_secs());
    let border = if flashing { rgb(0xFF6A5A) } else { rgb(EDGE) };
    for (mut n, mut b) in &mut root {
        let want = if c.is_some() {
            Display::Flex
        } else {
            Display::None
        };
        if n.display != want {
            n.display = want;
        }
        if b.top != border {
            *b = BorderColor::all(border);
        }
    }
    let Some(c) = c else { return };
    for mut t in &mut name {
        t.0 = format!("{}  ·  Level {}", c.name, c.level);
    }
    for mut t in &mut hp {
        t.0 = if c.alive() {
            format!("{} / {}", c.hp.ceil() as u32, c.max_hp as u32)
        } else {
            "Dead".into()
        };
    }
    for mut n in &mut fill {
        n.width = Val::Percent((c.hp / c.max_hp.max(1.0)).clamp(0.0, 1.0) * 100.0);
    }
}

/// Shows what a foe is doing that the hero can answer: the wind-up of a heavy blow (Daze it to make
/// it stumble) or a bandage being bound (a bleed spoils it). Whoever is targeted, the foe whose
/// act is furthest along is shown.
#[allow(clippy::type_complexity)] // one Bevy system's disjoint UI queries
pub(super) fn refresh_cast(
    creatures: Query<&Creature>,
    mut root: Query<&mut Node, (With<CastRoot>, Without<CastFill>)>,
    mut name: Query<&mut Text, With<CastName>>,
    mut fill: Query<(&mut Node, &mut BackgroundColor), (With<CastFill>, Without<CastRoot>)>,
) {
    let act = creatures
        .iter()
        .filter(|c| c.alive())
        .filter_map(|c| c.act().map(|a| (c, a)))
        .max_by(|a, b| a.1.frac.total_cmp(&b.1.frac));
    for mut n in &mut root {
        let want = if act.is_some() {
            Display::Flex
        } else {
            Display::None
        };
        if n.display != want {
            n.display = want;
        }
    }
    let Some((c, a)) = act else { return };
    for mut t in &mut name {
        let label = format!("{}: {}", c.name, a.label);
        if t.0 != label {
            t.0 = label;
        }
    }
    for (mut n, mut bg) in &mut fill {
        n.width = Val::Percent(a.frac * 100.0);
        let color = rgb(if a.blow { CAST_BLOW } else { CAST_BANDAGE });
        if bg.0 != color {
            bg.0 = color;
        }
    }
}

pub(super) fn refresh_chronicle(
    mut chronicle: ResMut<Chronicle>,
    mut lines: Query<(&mut Text, &mut TextColor, &ChronicleLine)>,
) {
    if !chronicle.changed {
        return;
    }
    chronicle.changed = false;
    for (mut t, mut color, line) in &mut lines {
        match chronicle.lines.get(line.0) {
            Some((s, c)) => {
                t.0.clone_from(s);
                color.0 = rgb(*c);
            }
            None => t.0.clear(),
        }
    }
}

/// Handles clicks on the HUD Settings button and every control inside the Settings overlay.
pub(super) fn settings_clicks(
    mouse: Res<ButtonInput<MouseButton>>,
    buttons: Query<(&Interaction, &SettingsAction)>,
    mut settings: ResMut<Settings>,
    mut menu: ResMut<SettingsMenu>,
    mut chronicle: ResMut<Chronicle>,
) {
    if !mouse.just_pressed(MouseButton::Left) {
        return;
    }
    for (interaction, action) in &buttons {
        if *interaction != Interaction::Pressed {
            continue;
        }
        match *action {
            SettingsAction::Toggle => {
                menu.toggle();
                if menu.open && menu.status.is_empty() {
                    menu.status = "Esc cancels rebind or closes.".into();
                }
            }
            SettingsAction::Close => menu.close(),
            SettingsAction::Resolution(w, h) => {
                menu.capturing = None;
                settings.set_resolution(w, h);
                menu.dirty = true;
                menu.status = format!("Resolution set to {w}x{h}.");
            }
            SettingsAction::ToggleFullscreen => {
                menu.capturing = None;
                settings.toggle_fullscreen();
                menu.dirty = true;
                menu.status = if settings.data.video.fullscreen {
                    "Display mode: Fullscreen.".into()
                } else {
                    "Display mode: Windowed.".into()
                };
            }
            SettingsAction::Volume(ch, dir) => {
                menu.capturing = None;
                settings.step_volume(ch, f32::from(dir) * VOLUME_STEP);
                menu.dirty = true;
                menu.status = format!(
                    "{} volume: {:.0}%.",
                    ch.label(),
                    settings.data.volume(ch) * 100.0
                );
            }
            SettingsAction::Rebind(slot) => {
                menu.capturing = Some(slot);
                menu.status = format!("Press a key for slot {} (Esc to cancel)...", slot + 1);
            }
            SettingsAction::ApplySave => {
                menu.capturing = None;
                settings.bump();
                if settings.save() {
                    menu.dirty = false;
                    menu.status = "Applied and saved to settings.toml.".into();
                    chronicle.say("Settings applied and saved.", 0xC8BEA8);
                } else {
                    menu.status = "Applied live (could not write settings.toml).".into();
                }
            }
            SettingsAction::ResetDefaults => {
                menu.capturing = None;
                settings.reset_defaults();
                if settings.save() {
                    menu.dirty = false;
                    menu.status = "Defaults restored and saved.".into();
                    chronicle.say("Settings reset to defaults.", 0xC8BEA8);
                } else {
                    menu.dirty = false;
                    menu.status = "Defaults restored live (could not write settings.toml).".into();
                }
            }
        }
        break;
    }
}

/// Syncs the Settings overlay controls and action-bar keybind labels whenever settings or menu
/// state change.
#[allow(clippy::type_complexity)]
pub(super) fn refresh_settings(
    settings: Res<Settings>,
    menu: Res<SettingsMenu>,
    mut nodes: ParamSet<(
        Query<&mut Node, With<SettingsRoot>>,
        Query<(&mut Node, &VolumeFill)>,
    )>,
    mut styles: ParamSet<(
        Query<&mut BorderColor, With<SettingsToggleButton>>,
        Query<(&mut BorderColor, &mut BackgroundColor, &ResolutionButton)>,
        Query<(&mut BorderColor, &mut BackgroundColor), With<FullscreenButton>>,
        Query<(&mut BorderColor, &mut BackgroundColor, &KeybindButton)>,
    )>,
    mut texts: ParamSet<(
        Query<&mut Text, With<FullscreenText>>,
        Query<(&mut Text, &VolumeText)>,
        Query<(&mut Text, &mut TextColor, &KeybindText)>,
        Query<(&mut Text, &SlotKeyText)>,
        Query<&mut Text, With<SettingsStatusText>>,
    )>,
) {
    if !settings.is_changed() && !menu.is_changed() {
        return;
    }

    for mut root in &mut nodes.p0() {
        let want = if menu.open {
            Display::Flex
        } else {
            Display::None
        };
        if root.display != want {
            root.display = want;
        }
    }
    for (mut fill, vol) in &mut nodes.p1() {
        fill.width = Val::Percent((settings.data.volume(vol.0) * 100.0).clamp(0.0, 100.0));
    }

    for mut border in &mut styles.p0() {
        *border = BorderColor::all(rgb(if menu.open { GOLD } else { EDGE }));
    }
    for (mut border, mut bg, res) in &mut styles.p1() {
        let active = settings.data.video.width == res.0 && settings.data.video.height == res.1;
        *border = BorderColor::all(rgb(if active { GOLD } else { EDGE }));
        bg.0 = if active {
            rgb(GLOW_FILL).with_alpha(0.92)
        } else {
            panel_color()
        };
    }
    for (mut border, mut bg) in &mut styles.p2() {
        let fs = settings.data.video.fullscreen;
        *border = BorderColor::all(rgb(if fs { GOLD } else { EDGE }));
        bg.0 = if fs {
            rgb(GLOW_FILL).with_alpha(0.92)
        } else {
            panel_color()
        };
    }
    for (mut border, mut bg, kb) in &mut styles.p3() {
        let capturing = menu.capturing == Some(kb.0);
        *border = BorderColor::all(rgb(if capturing { GLOW } else { EDGE }));
        bg.0 = if capturing {
            rgb(GLOW_FILL).with_alpha(0.92)
        } else {
            panel_color()
        };
    }

    for mut t in &mut texts.p0() {
        set_text(
            &mut t,
            if settings.data.video.fullscreen {
                "Fullscreen".into()
            } else {
                "Windowed".into()
            },
        );
    }
    for (mut t, vol) in &mut texts.p1() {
        set_text(
            &mut t,
            format!("{:.0}%", settings.data.volume(vol.0) * 100.0),
        );
    }
    for (mut t, mut color, kb) in &mut texts.p2() {
        if menu.capturing == Some(kb.0) {
            set_text(&mut t, "Press key...".into());
            color.0 = rgb(GLOW);
        } else {
            let label = settings.ability_label(kb.0).unwrap_or("?");
            set_text(&mut t, format!("[{label}]"));
            color.0 = rgb(GOLD);
        }
    }
    for (mut t, slot) in &mut texts.p3() {
        let label = settings.ability_label(slot.0).unwrap_or("?");
        set_text(&mut t, format!("[{label}]"));
    }
    for mut t in &mut texts.p4() {
        let status = if !menu.status.is_empty() {
            menu.status.clone()
        } else if menu.dirty {
            "Unsaved changes — click Apply & Save to persist.".into()
        } else {
            "Esc cancels rebind or closes.".into()
        };
        set_text(&mut t, status);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn play_cues_drains_without_sending_when_muted() {
        let mut app = App::new();
        let mut settings = Settings::default();
        settings.data.audio.effects = 0.0;
        app.insert_resource(settings)
            .init_resource::<Chronicle>()
            .init_resource::<benilla_app::host::MessageSounds>()
            .add_systems(Update, play_cues);

        app.world_mut()
            .resource_mut::<Chronicle>()
            .cue(super::super::sounds::LEVEL_UP);
        app.update();
        assert!(
            app.world().resource::<Chronicle>().cues.is_empty(),
            "muted cues are still drained"
        );
    }

    #[test]
    fn skills_panel_shows_and_refreshes_all_seven_skills() {
        use bevy::ecs::system::RunSystemOnce;

        let mut app = App::new();
        let mut skills = Skills::from_save(&super::super::save::SaveFile::default());
        skills.add(Skill::Herbalism, 100.0); // level 2 (83 XP)
        skills.add(Skill::Alchemy, 400.0); // level 5 (388 XP)
        app.insert_resource(skills);
        app.insert_resource(Zone(crate::data::ZoneFile {
            name: "Northshire Valley".into(),
            map: 0,
            start: [0.0; 3],
            creature: Vec::new(),
            spawn: Vec::new(),
            npc: Vec::new(),
            item: Vec::new(),
            loot: Vec::new(),
            vendor: Vec::new(),
            gameobject: Vec::new(),
            go_spawn: Vec::new(),
        }));
        let _ = app.world_mut().run_system_once(|mut commands: Commands| {
            spawn_skills_panel(&mut commands, &Handle::default(), "Warrior");
        });

        let level_rows: Vec<usize> = app
            .world_mut()
            .query::<&SkillLevel>()
            .iter(app.world())
            .map(|s| s.0)
            .collect();
        let fill_rows = app
            .world_mut()
            .query::<&SkillFill>()
            .iter(app.world())
            .count();
        let xp_rows = app
            .world_mut()
            .query::<&SkillXp>()
            .iter(app.world())
            .count();
        assert_eq!(Skill::ALL.len(), 7);
        assert_eq!(level_rows, vec![0, 1, 2, 3, 4, 5, 6]);
        assert_eq!(fill_rows, 7);
        assert_eq!(xp_rows, 7);

        // Every skill name appears on the panel.
        let labels: Vec<String> = app
            .world_mut()
            .query::<&Text>()
            .iter(app.world())
            .map(|t| t.0.clone())
            .collect();
        for skill in Skill::ALL {
            assert!(
                labels.iter().any(|l| l == skill.name()),
                "missing skill row for {}",
                skill.name()
            );
        }

        // Refreshing populates level and XP text for Herbalism and Alchemy too.
        let _ = app.world_mut().run_system_once(refresh_skills);
        let levels: std::collections::HashMap<usize, String> = app
            .world_mut()
            .query::<(&SkillLevel, &Text)>()
            .iter(app.world())
            .map(|(s, t)| (s.0, t.0.clone()))
            .collect();
        let xps: std::collections::HashMap<usize, String> = app
            .world_mut()
            .query::<(&SkillXp, &Text)>()
            .iter(app.world())
            .map(|(s, t)| (s.0, t.0.clone()))
            .collect();
        assert_eq!(levels.get(&5).map(String::as_str), Some("Lv 2"));
        assert_eq!(levels.get(&6).map(String::as_str), Some("Lv 5"));
        assert!(xps[&5].starts_with("100 xp"), "got {}", xps[&5]);
        assert!(xps[&6].starts_with("400 xp"), "got {}", xps[&6]);
    }
}
