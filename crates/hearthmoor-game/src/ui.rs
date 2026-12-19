//! The interface, in Hearthmoor's dark-and-gold style and the client's own font: the skills
//! panel, the hero's health and action bar, the target frame and the chronicle.

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;

use super::combat::{HeroState, Target};
use super::creatures::Creature;
use super::data::Zone;
use super::effects::Afflictions;
use super::skills::{CombatStyle, Skill, Skills};

const PANEL: u32 = 0x18110B;
const PANEL_ALPHA: f32 = 0.86;
const EDGE: u32 = 0x8A6A3A;
pub(super) const GOLD: u32 = 0xF2CF6B;
pub(super) const TEXT: u32 = 0xE8DFCF;
pub(super) const DIM: u32 = 0x9A8F80;
const BAR_BG: u32 = 0x0B0806;
const HEALTH: u32 = 0x3FB04A;
const ENEMY_HEALTH: u32 = 0xC8382E;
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

/// Hands the frame's sounds to the client's `PlaySoundByName` path.
pub(super) fn play_cues(
    mut chronicle: ResMut<Chronicle>,
    sounds: Option<Res<benilla_app::host::MessageSounds>>,
) {
    if chronicle.cues.is_empty() {
        return;
    }
    let cues = std::mem::take(&mut chronicle.cues);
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
pub(super) struct SlotCooldown(usize);
#[derive(Component)]
pub(super) struct SlotCooldownText(usize);
#[derive(Component)]
pub(super) struct SlotLevel(usize);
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

pub(super) fn setup(
    mut commands: Commands,
    assets: Res<AssetServer>,
    zone: Res<Zone>,
    state: Res<HeroState>,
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

    // Skills panel, left: compact vertical spacing so all 5 skills stay clear of the bottom bar
    // even at smaller window heights.
    let mut skills_panel = commands.spawn((
        panel(Node {
            position_type: PositionType::Absolute,
            left: Val::Px(14.0),
            top: Val::Px(70.0),
            width: Val::Px(250.0),
            padding: UiRect::axes(Val::Px(12.0), Val::Px(10.0)),
            row_gap: Val::Px(7.0),
            flex_direction: FlexDirection::Column,
            ..default()
        }),
        GlobalZIndex(300),
    ));
    skills_panel.with_children(|p| {
        p.spawn(text(f, "SKILLS", 16.0, GOLD));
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
                            l.spawn(text(f, format!("[{}]", a.def.slot), 13.0, DIM));
                            l.spawn((text(f, "", 13.0, GOLD), SlotCooldownText(i)));
                        });
                        s.spawn(text(f, a.def.name.clone(), 12.0, TEXT));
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
) {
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
                "Health {} / {}",
                state.hp.ceil() as u32,
                state.max_hp as u32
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

/// Duration of the target-frame hit flash, seconds.
const TARGET_FLASH_S: f32 = 0.12;

#[allow(clippy::type_complexity)] // one Bevy system's disjoint UI queries
pub(super) fn refresh_target(
    time: Res<Time>,
    target: Res<Target>,
    creatures: Query<&Creature>,
    mut root: Query<(&mut Node, &mut BorderColor), With<TargetRoot>>,
    mut name: Query<&mut Text, With<TargetName>>,
    mut hp: Query<&mut Text, (With<TargetHp>, Without<TargetName>)>,
    mut fill: Query<&mut Node, (With<TargetFill>, Without<TargetRoot>)>,
    mut flash: Local<(Option<Entity>, f32, f32)>,
) {
    let c = target.entity.and_then(|e| creatures.get(e).ok());
    let hp_now = c.map_or(0.0, |c| c.hp);
    if flash.0 == target.entity && target.entity.is_some() && hp_now < flash.1 {
        flash.2 = TARGET_FLASH_S;
    } else if flash.0 != target.entity {
        flash.2 = 0.0;
    } else {
        flash.2 = (flash.2 - time.delta_secs()).max(0.0);
    }
    flash.0 = target.entity;
    flash.1 = hp_now;
    let border = if flash.2 > 0.0 {
        rgb(0xFF6A5A)
    } else {
        rgb(EDGE)
    };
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
