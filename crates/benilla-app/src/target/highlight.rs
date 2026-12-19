//! The mouseover and target model brighten, the reference's per-model highlight emissive.
//!
//! The reference sets it on a change, not per frame: `SetHighlight 0x614550` and `ClearHighlight
//! 0x6144f0` keep a per-object reason mask (bit 0 target, bit 1 mouseover), and the glow drops when
//! the last reason clears. `SetHighlight` samples the scene's committed ambient (`[0xce9cd8]`,
//! `0x614576`..`0x6145bd`) into the model, and every batch adds it before the final clamp (`c29`),
//! lit or unlit, attachments included; `0xff404040` is only the fallback before a map's light
//! loads.
//!
//! benilla carries the flag in bit 31 of the per-instance `MeshTag` (`benilla_world::mesh_tag`),
//! and `wow_model.wgsl` adds the scene ambient when it is set.
//!
//! Deviation: a game's [`HitFlash`] is one more reason beyond 1.12.1's hover and target bits
//! (`SetHighlight` `0x614550`), because a game built on the client needs a brief hit flash on
//! struck models without a second `MeshTag` writer; no client code adds one, so without a game
//! the lit set is the reference's.

use bevy::mesh::MeshTag;
use bevy::prelude::*;

use benilla_world::mesh_tag::HIGHLIGHT_BIT;

use super::{go_is_nearest, Hovered, HoveredObject, Selection};

/// A brief brighten on a struck unit's model: while `until` (seconds of [`Time`]'s elapsed clock)
/// is ahead, [`apply_highlight`] also lights the root this sits on, attachments included. It only
/// adds that reason: a hovered or targeted unit stays lit after it expires. Nothing in the client
/// inserts this, so it is inert unless a game built on [`crate::host`] does.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct HitFlash {
    pub until: f32,
}

/// The bit's only writer: ORs [`HIGHLIGHT_BIT`] onto every part of the hovered and targeted roots
/// and clears it on roots that left the set, the reason mask collapsed to set membership. Runs in
/// PostUpdate, after the Update writers that overwrite the whole tag. The mouseover reason covers
/// any hoverable object, so a GameObject lights like a unit, through the click's nearer-pick. A
/// root carrying an unexpired [`HitFlash`] is lit too.
#[allow(clippy::too_many_arguments)] // one Bevy system: the reasons, the tree and the tags
pub(super) fn apply_highlight(
    hovered: Res<Hovered>,
    hovered_go: Res<HoveredObject>,
    selection: Res<Selection>,
    stores: Query<&crate::net::ObjectStore>,
    children: Query<&Children>,
    mut tags: Query<&mut MeshTag>,
    flashes: Query<(Entity, &HitFlash)>,
    time: Res<Time>,
    mut was_lit: Local<Vec<Entity>>,
) {
    // `any`, not `target`: a hovered corpse also holds the brighten off a farther GameObject.
    let go = hovered_go
        .target
        .filter(|_| hovered.any().is_none() || go_is_nearest(&hovered, &hovered_go));
    let unit_hover = hovered.target.filter(|_| go.is_none());
    // A hovered corpse brightens too: the mouseover brighten (`0x49295e → 0x4945e0`) runs before
    // the publisher's type switch. Gated like its name plate: a bone pile with nothing to take
    // publishes no mouseover.
    let corpse_hover = hovered
        .corpse
        .filter(|_| go.is_none())
        .filter(|e| stores.get(*e).is_ok_and(super::corpse_mouseover_eligible));
    let mut want: Vec<Entity> = Vec::new();
    // The target reason is the object `SetSelection` lit (`0x493701`), not one that streamed in
    // under the selected guid since.
    let now = time.elapsed_secs();
    let flashed = flashes
        .iter()
        .filter(|(_, f)| f.until > now)
        .map(|(e, _)| e);
    for root in [unit_hover, corpse_hover, go, selection.lit]
        .into_iter()
        .flatten()
        .chain(flashed)
    {
        if !want.contains(&root) {
            want.push(root);
        }
    }
    for &root in was_lit.iter() {
        if !want.contains(&root) {
            set_bit(root, false, &children, &mut tags);
        }
    }
    // Every frame, not on change: the Update writers overwrite the whole tag without the bit.
    for &root in &want {
        set_bit(root, true, &children, &mut tags);
    }
    *was_lit = want;
}

/// Sets or clears the bit on `root` and every descendant `MeshTag`, attachments included.
fn set_bit(root: Entity, on: bool, children: &Query<&Children>, tags: &mut Query<&mut MeshTag>) {
    for e in std::iter::once(root).chain(children.iter_descendants(root)) {
        if let Ok(mut tag) = tags.get_mut(e) {
            let bits = if on {
                tag.0 | HIGHLIGHT_BIT
            } else {
                tag.0 & !HIGHLIGHT_BIT
            };
            if tag.0 != bits {
                tag.0 = bits;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app() -> App {
        let mut app = App::new();
        app.init_resource::<Hovered>()
            .init_resource::<HoveredObject>()
            .init_resource::<Selection>()
            .init_resource::<Time>()
            .add_systems(Update, apply_highlight);
        app
    }

    /// A root with one attached part, both tagged `bits`.
    fn model(app: &mut App, bits: u32) -> (Entity, Entity) {
        let part = app.world_mut().spawn(MeshTag(bits)).id();
        let root = app.world_mut().spawn(MeshTag(bits)).add_child(part).id();
        (root, part)
    }

    fn tag(app: &App, e: Entity) -> u32 {
        app.world().get::<MeshTag>(e).unwrap().0
    }

    fn advance(app: &mut App, secs: f32) {
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(std::time::Duration::from_secs_f32(secs));
    }

    #[test]
    fn hit_flash_lights_every_part_until_it_expires() {
        let mut app = app();
        let (root, part) = model(&mut app, 0x5);
        app.world_mut()
            .entity_mut(root)
            .insert(HitFlash { until: 0.12 });
        app.update();
        assert_eq!(tag(&app, root), 0x5 | HIGHLIGHT_BIT);
        assert_eq!(tag(&app, part), 0x5 | HIGHLIGHT_BIT, "attachments too");
        advance(&mut app, 0.2);
        app.update();
        assert_eq!(
            tag(&app, root),
            0x5,
            "cleared after expiry, other bits kept"
        );
        assert_eq!(tag(&app, part), 0x5);
    }

    #[test]
    fn an_expiring_flash_keeps_the_target_and_hover_lit() {
        let mut app = app();
        let (target, t_part) = model(&mut app, 0);
        let (hovered, h_part) = model(&mut app, 0);
        app.world_mut().resource_mut::<Selection>().lit = Some(target);
        app.world_mut().resource_mut::<Hovered>().target = Some(hovered);
        for e in [target, hovered] {
            app.world_mut()
                .entity_mut(e)
                .insert(HitFlash { until: 0.12 });
        }
        app.update();
        advance(&mut app, 0.2);
        app.update();
        for e in [target, t_part, hovered, h_part] {
            assert_eq!(tag(&app, e), HIGHLIGHT_BIT, "still lit by its own reason");
        }
    }

    #[test]
    fn without_a_hit_flash_tags_are_unchanged() {
        let mut app = app();
        let (root, part) = model(&mut app, 0x1234);
        let (other, _) = model(&mut app, 0x7);
        app.world_mut().resource_mut::<Selection>().lit = Some(other);
        app.update();
        app.update();
        assert_eq!(tag(&app, root), 0x1234);
        assert_eq!(tag(&app, part), 0x1234);
        assert_eq!(
            tag(&app, other),
            0x7 | HIGHLIGHT_BIT,
            "the target lights as before"
        );
    }

    #[test]
    fn expired_nan_extended_and_despawned_flashes_behave_safely() {
        let mut app = app();
        let (exact, _) = model(&mut app, 0x3);
        let (nan, _) = model(&mut app, 0x4);
        let (ext, _) = model(&mut app, 0x5);
        let (gone, _) = model(&mut app, 0x6);
        app.world_mut()
            .entity_mut(exact)
            .insert(HitFlash { until: 0.0 });
        app.world_mut()
            .entity_mut(nan)
            .insert(HitFlash { until: f32::NAN });
        app.world_mut()
            .entity_mut(ext)
            .insert(HitFlash { until: 0.12 });
        app.world_mut()
            .entity_mut(gone)
            .insert(HitFlash { until: 0.12 });
        app.update();
        assert_eq!(tag(&app, exact), 0x3, "until == now is not lit");
        assert_eq!(tag(&app, nan), 0x4, "NaN is not lit");
        assert_eq!(tag(&app, ext), 0x5 | HIGHLIGHT_BIT);
        assert_eq!(tag(&app, gone), 0x6 | HIGHLIGHT_BIT);

        // Extend `ext`, despawn `gone`, and advance past the original deadline.
        app.world_mut()
            .entity_mut(ext)
            .insert(HitFlash { until: 0.30 });
        app.world_mut().entity_mut(gone).despawn();
        advance(&mut app, 0.2);
        app.update();
        assert_eq!(tag(&app, ext), 0x5 | HIGHLIGHT_BIT, "extended flash holds");

        advance(&mut app, 0.2);
        app.update();
        assert_eq!(tag(&app, ext), 0x5, "clears once extended deadline passes");
    }
}
