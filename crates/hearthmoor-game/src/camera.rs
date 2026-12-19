//! The top-down camera that follows the hero, and the ground point under the cursor that clicks
//! walk to.

use benilla_world::view::WorldCamera;
use benilla_world::world_point::WorldPoint;
use bevy::input::mouse::{AccumulatedMouseMotion, MouseScrollUnit, MouseWheel};
use bevy::prelude::*;

use super::hero::Hero;

/// Wheel zoom range, yards from the hero.
const ZOOM_MIN: f32 = 8.0;
const ZOOM_MAX: f32 = 60.0;
/// Tilt range, radians above the horizon.
const PITCH_MIN: f32 = 0.45;
const PITCH_MAX: f32 = 1.4;
/// Radians per raw mouse unit while middle-dragging, and per second for Q/E.
const DRAG_RATE: f32 = 0.006;
const KEY_RATE: f32 = 1.8;

#[derive(Resource)]
pub(super) struct CamRig {
    pub(super) dist: f32,
    /// Azimuth around the hero, radians.
    pub(super) yaw: f32,
    /// Elevation above the horizon, radians.
    pub(super) pitch: f32,
}

impl Default for CamRig {
    fn default() -> Self {
        Self {
            dist: 26.0,
            yaw: 0.0,
            pitch: 0.95,
        }
    }
}

/// The ground under the cursor this frame, `None` off the window or over the sky.
#[derive(Resource, Default)]
pub(super) struct CursorGround(pub(super) Option<Vec3>);

/// The camera ray meets the plane at the hero's height, then the terrain height there, a few times
/// over, which settles on hills within a frame.
pub(super) fn cursor_ground(
    windows: Query<&Window, With<bevy::window::PrimaryWindow>>,
    cams: Query<(&Camera, &Transform), With<WorldCamera>>,
    hero: Query<&Transform, (With<Hero>, Without<WorldCamera>)>,
    world: WorldPoint,
    mut out: ResMut<CursorGround>,
) {
    let point = (|| {
        let cursor = windows.single().ok()?.cursor_position()?;
        let (cam, tf) = cams.iter().find(|(c, _)| c.is_active)?;
        let ray = cam
            .viewport_to_world(&GlobalTransform::from(*tf), cursor)
            .ok()?;
        let mut y = hero.single().ok()?.translation.y;
        let mut at = None;
        for _ in 0..5 {
            if ray.direction.y.abs() < 1e-4 {
                break;
            }
            let t = (y - ray.origin.y) / ray.direction.y;
            if t <= 0.0 {
                break;
            }
            let p = ray.origin + *ray.direction * t;
            at = Some(p);
            match world.terrain_height_under(p) {
                Some(h) if (h - y).abs() > 0.05 => y = h,
                _ => break,
            }
        }
        at
    })();
    out.0 = point;
}

/// Follows the hero from above; the wheel zooms, a middle drag or Q/E swings it round.
pub(super) fn place_camera(
    time: Res<Time<Real>>,
    mut rig: ResMut<CamRig>,
    mut wheel: MessageReader<MouseWheel>,
    mouse: Res<ButtonInput<MouseButton>>,
    keys: Res<ButtonInput<KeyCode>>,
    motion: Res<AccumulatedMouseMotion>,
    over_ui: super::ui::OverUi,
    player: Res<benilla_app::host::Player>,
    world: WorldPoint,
    hero: Query<&Transform, (With<Hero>, Without<WorldCamera>)>,
    mut cams: Query<&mut Transform, With<WorldCamera>>,
) {
    let blocked = over_ui.any();
    for w in wheel.read() {
        if blocked {
            continue;
        }
        let notches = match w.unit {
            MouseScrollUnit::Line => w.y,
            MouseScrollUnit::Pixel => w.y * 0.02,
        };
        rig.dist = (rig.dist * (1.0 - 0.1 * notches).clamp(0.5, 1.5)).clamp(ZOOM_MIN, ZOOM_MAX);
    }
    if mouse.pressed(MouseButton::Middle) {
        rig.yaw -= motion.delta.x * DRAG_RATE;
        rig.pitch = (rig.pitch + motion.delta.y * DRAG_RATE).clamp(PITCH_MIN, PITCH_MAX);
    }
    let dt = time.delta_secs();
    if keys.pressed(KeyCode::KeyQ) {
        rig.yaw += KEY_RATE * dt;
    }
    if keys.pressed(KeyCode::KeyE) {
        rig.yaw -= KEY_RATE * dt;
    }

    let focus = hero.single().map_or(player.pos, |t| t.translation);
    let (sy, cy) = rig.yaw.sin_cos();
    let (sp, cp) = rig.pitch.sin_cos();
    let look = focus + Vec3::Y * 1.2;
    let mut eye = look + Vec3::new(cp * sy, sp, cp * cy) * rig.dist;
    // Never under the ground on a slope.
    if let Some(h) = world.terrain_height_under(eye) {
        eye.y = eye.y.max(h + 1.0);
    }
    let placed = Transform::from_translation(eye).looking_at(look, Vec3::Y);
    for mut cam in &mut cams {
        *cam = placed;
    }
}
