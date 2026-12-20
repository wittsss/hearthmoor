//! The way-finder: one gold label on the nearest thing the quest log wants: a foe to fight, or
//! the person to hand a finished quest to, or, with nothing taken, someone with a quest to give.
//! Over it while it is in view; pinned to the screen's edge, pointing, while it is not.

use bevy::prelude::*;
use bevy::window::PrimaryWindow;

use benilla_world::view::WorldCamera;

use super::creatures::{Creature, Mode};
use super::hero::Hero;
use super::npcs::Npc;
use super::quests::Quests;
use super::skills::Skills;
use super::ui::{text, GOLD};
use super::units::flat;

/// The label's box, px; the text is centred in it.
const W: f32 = 260.0;
const H: f32 = 22.0;
/// Kept this far in from the screen's edge, px.
const EDGE: f32 = 36.0;
/// Nearer than this, yards, the thing needs no pointing out: a person's own label and marker
/// show, and a foe is in reach.
const CLOSE: f32 = 9.0;

#[derive(Component)]
pub(super) struct GuideLabel;

pub(super) fn setup(mut commands: Commands, assets: Res<AssetServer>) {
    commands.spawn((
        GuideLabel,
        Node {
            position_type: PositionType::Absolute,
            width: Val::Px(W),
            height: Val::Px(H),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            display: Display::None,
            ..default()
        },
        bevy::ui::FocusPolicy::Pass,
        GlobalZIndex(5),
        children![text(
            &assets.load("mpq://Fonts/FRIZQT__.TTF"),
            "",
            15.0,
            GOLD
        )],
    ));
}

/// Where the log points: a name and a place.
struct Goal {
    name: String,
    at: Vec3,
}

/// The nearest of what the active quests still want, from `me`.
fn goal(
    me: Vec3,
    quests: &Quests,
    skills: &Skills,
    creatures: &Query<(&Transform, &Creature)>,
    npcs: &Query<(&Transform, &Npc)>,
) -> Option<Goal> {
    let mut foes: Vec<u32> = Vec::new();
    let mut people: Vec<u32> = Vec::new();
    let mut any = false;
    for q in quests.active() {
        any = true;
        if quests.ready(q, skills) {
            people.push(q.ender);
            continue;
        }
        for (i, o) in q.objective.iter().enumerate() {
            if quests.have(q, i, skills) < o.need() {
                foes.extend_from_slice(o.foes());
            }
        }
    }
    if !any {
        people.extend(
            npcs.iter()
                .map(|(_, n)| n.entry)
                .filter(|e| !quests.offers_at(*e).is_empty()),
        );
    }
    let near = |at: Vec3| flat(at - me).length();
    let person = npcs
        .iter()
        .filter(|(_, n)| people.contains(&n.entry))
        .map(|(t, n)| (near(t.translation), n.name.clone(), t.translation));
    let foe = creatures
        .iter()
        .filter(|(_, c)| c.mode != Mode::Dead && foes.contains(&c.entry))
        .map(|(t, c)| (near(t.translation), c.name.clone(), t.translation));
    person
        .chain(foe)
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, name, at)| Goal { name, at })
}

/// Where on a `size` screen the label for a point projected to `p` goes, and the pointer it
/// wears: over the point while it is in from the edges, else pinned to the edge along the line
/// from the centre.
fn place(p: Option<Vec2>, toward: Vec2, size: Vec2) -> (Vec2, &'static str, &'static str) {
    let lo = Vec2::new(EDGE + W / 2.0, EDGE + H / 2.0);
    let hi = size - lo;
    if let Some(p) = p {
        if p.x >= lo.x && p.x <= hi.x && p.y >= lo.y && p.y <= hi.y {
            return (p, "", "");
        }
    }
    // Off screen (or behind the camera): the direction on screen, scaled out to the edge box.
    let c = size / 2.0;
    let d = match p {
        Some(p) if (p - c).length_squared() > 1.0 => p - c,
        _ => toward,
    };
    let d = if d.length_squared() < 1e-6 {
        Vec2::Y
    } else {
        d
    };
    let half = (hi - lo) / 2.0;
    let k = (half.x / d.x.abs().max(1e-6)).min(half.y / d.y.abs().max(1e-6));
    let at = c + d * k;
    let side = if (at.x - lo.x).abs() < 1.0 {
        ("« ", "")
    } else if (at.x - hi.x).abs() < 1.0 {
        ("", " »")
    } else if (at.y - lo.y).abs() < 1.0 {
        ("^ ", "")
    } else {
        ("v ", "")
    };
    (at, side.0, side.1)
}

#[allow(clippy::too_many_arguments)]
pub(super) fn point_the_way(
    quests: Res<Quests>,
    skills: Res<Skills>,
    window: Query<&Window, With<PrimaryWindow>>,
    cams: Query<(&Camera, &Transform), With<WorldCamera>>,
    hero: Query<&Transform, (With<Hero>, Without<WorldCamera>)>,
    creatures: Query<(&Transform, &Creature)>,
    npcs: Query<(&Transform, &Npc)>,
    mut label: Query<(&mut Node, &Children), With<GuideLabel>>,
    mut texts: Query<&mut Text>,
) {
    let Ok((mut node, kids)) = label.single_mut() else {
        return;
    };
    let hide = |node: &mut Node| {
        if node.display != Display::None {
            node.display = Display::None;
        }
    };
    let (Ok(win), Ok(me), Some((cam, ct))) = (
        window.single(),
        hero.single(),
        cams.iter().find(|(c, _)| c.is_active),
    ) else {
        hide(&mut node);
        return;
    };
    let me = me.translation;
    let Some(g) = goal(me, &quests, &skills, &creatures, &npcs) else {
        hide(&mut node);
        return;
    };
    let yd = flat(g.at - me).length();
    if yd < CLOSE {
        hide(&mut node);
        return;
    }
    let gt = GlobalTransform::from(*ct);
    let p = cam
        .world_to_viewport(&gt, g.at + Vec3::Y * 3.2)
        .ok()
        .filter(|_| (g.at - ct.translation).dot(*ct.forward()) > 0.0);
    // The heading on screen without the projection, for a point behind the camera: the hero's
    // own projection to one step toward the goal.
    let toward = cam
        .world_to_viewport(&gt, me)
        .ok()
        .zip(
            cam.world_to_viewport(&gt, me + flat(g.at - me).normalize_or_zero())
                .ok(),
        )
        .map_or(Vec2::Y, |(a, b)| b - a);
    let (at, pre, post) = place(p, toward, win.size());
    node.display = Display::Flex;
    node.left = Val::Px(at.x - W / 2.0);
    node.top = Val::Px(at.y - H / 2.0);
    if let Some(mut t) = kids.first().and_then(|k| texts.get_mut(*k).ok()) {
        let line = format!("{pre}{}  {:.0} yd{post}", g.name, yd);
        if t.0 != line {
            t.0 = line;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: Vec2 = Vec2::new(1280.0, 720.0);

    #[test]
    fn in_view_it_sits_over_the_goal() {
        let (at, pre, post) = place(Some(Vec2::new(500.0, 300.0)), Vec2::Y, SCREEN);
        assert_eq!(at, Vec2::new(500.0, 300.0));
        assert_eq!((pre, post), ("", ""));
    }

    #[test]
    fn out_of_view_it_pins_to_the_edge_and_points() {
        let (at, _, post) = place(Some(Vec2::new(5000.0, 360.0)), Vec2::Y, SCREEN);
        assert!((at.x - (SCREEN.x - EDGE - W / 2.0)).abs() < 0.5);
        assert!((at.y - 360.0).abs() < 0.5);
        assert_eq!(post, " »");
        let (at, pre, _) = place(Some(Vec2::new(640.0, -900.0)), Vec2::Y, SCREEN);
        assert!((at.y - (EDGE + H / 2.0)).abs() < 0.5);
        assert_eq!(pre, "^ ");
    }

    #[test]
    fn behind_the_camera_it_follows_the_heading() {
        let (at, pre, _) = place(None, Vec2::new(-1.0, 0.0), SCREEN);
        assert!((at.x - (EDGE + W / 2.0)).abs() < 0.5);
        assert_eq!(pre, "« ");
    }
}
