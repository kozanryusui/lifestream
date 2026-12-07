//! Draws the Sleep and Silence icons and the Death Sentence and Numb countdowns above actors.
//!
//! Every combat actor receives three hidden quads under the battle root: an
//! icon and two countdown digits. Projection runs every render frame after
//! presented model points publish and shows at most one marker per actor:
//!
//! | Priority | Condition | Marker |
//! | --- | --- | --- |
//! | 1 | Settled status Death Sentence | Its remaining countdown units |
//! | 2 | Settled status Numb | Its remaining countdown units |
//! | 3 | Hit-level status Sleep, combat timers unpaused | Sleep icon |
//! | 4 | Hit-level status Silence, combat timers unpaused | Silence icon |
//!
//! Settled statuses ([`DisplayedActor::settled`]) change at action boundaries;
//! hit-level statuses ([`DisplayedActor::snapshot`]) change at the hit cue, so
//! a Sleep icon appears when the sleeping hit lands. A countdown subtracts the whole units that elapsed during the current action
//! but count against the duration only at the next boundary.
//!
//! A hidden actor shows no marker. Countdowns show the value modulo 100 with a
//! leading zero; a value of `0xff` shows nothing. The icons cycle through four
//! frames: every unpaused battle frame adds the number of shown icons to the
//! scene's icon phase, and the frame is `(phase >> 3) & 3`. Several icons
//! therefore cycle faster, as in the original.
//!
//! # Coordinate space
//!
//! The anchor is the X/Z of the actor's presented root point and the Y of
//! [`MarkerHeights::status`], in the frame of the stage track that carries the
//! actor. The markers therefore move with the model and its track, but keep
//! the package height when the model rises. Each quad lies in a plane parallel
//! to the screen through the anchor:
//!
//! | Quad | Camera-space extent in native units (X right, Y down) |
//! | --- | --- |
//! | Icon | X `-64..64`, Y `-64..64` |
//! | Tens digit | X `-64..0`, Y `-64..0` |
//! | Ones digit | X `0..64`, Y `-64..0` |
//!
//! Projected sizes have a minimum, given here in logical pixels (half the
//! high-resolution pixels of the original):
//!
//! - An icon narrower than 15.5 grows to the left to 15.5; an icon lower than
//!   15.5 grows upward to 15.5.
//! - A digit narrower than 8 becomes 7 wide, the tens digit growing to the
//!   left and the ones digit to the right; a digit lower than 8 grows upward
//!   to 8.
//!
//! When a marker grows in width and in height, it samples the taller source
//! rectangle of [`StatusMarkerSprites`]. Lifestream draws the markers below
//! the menu windows.

use crate::{
    actor::{
        placement::{ActorRole, MarkerHeights},
        ModelPoints,
    },
    arena::{carry::StageCarriers, motion::StageMotion},
    art::{MarkerGlyph, StatusMarkerSprites},
    catalog::BATTLE_SCALE,
    combatant::status::{StatusSet, StatusState},
    presentation::{self, resources::DisplayedActor},
    state::BattleSceneRoot,
    status::StatusTimers,
    turn::clock::TimerHolds,
};
use lifestream_render::layer::{SceneLayer, UiPlane};
use lifestream_ui::{
    atlas::UiGlyphMaterial,
    camera::{UiFrame, UI_HEIGHT},
};

use bevy::{camera::visibility::RenderLayers, prelude::*};
use lifestream_formats::StatusEffect;

/// Depth of the markers in the UI pass, below the battle windows.
const DEPTH: f32 = UiPlane::WINDOW_Z - 10.0;

/// Half the icon edge in native units.
const HALF: f32 = 64.0;

/// Smallest icon edge in logical pixels: 31 high-resolution pixels.
const ICON_MIN: f32 = 15.5;

/// Digit edge below which a digit grows, in logical pixels: 16 high-resolution pixels.
const DIGIT_MIN: f32 = 8.0;

/// Digit width after growth in logical pixels: 14 high-resolution pixels.
const DIGIT_GROWN_WIDTH: f32 = 7.0;

/// Selects the role of a marker quad.
#[derive(PartialEq)]
enum QuadSlot {
    /// Sleep or Silence icon.
    Icon,
    /// Countdown tens digit.
    Tens,
    /// Countdown ones digit.
    Ones,
}

/// Binds a marker quad to the actor it marks.
#[derive(Component)]
pub(crate) struct StatusMarkerQuad {
    /// Marked actor; the quad despawns when the actor no longer exists.
    actor: Entity,
    /// Role of the quad in the marker.
    slot: QuadSlot,
}

/// Counts shown icons on the battle root to select the icon frame.
///
/// [`spawn`] inserts it; [`advance`] adds the shown icons of each unpaused
/// battle frame, and [`project`] reads it.
#[derive(Component, Default)]
pub(crate) struct StatusIconPhase {
    /// Shown icons since battle start, wrapping.
    count: u32,
}

/// Selects the marker of an actor.
enum Marker {
    /// Death Sentence or Numb countdown with its remaining units.
    Countdown(u8),
    /// Sleep icon.
    Sleep,
    /// Silence icon.
    Silence,
}

/// Selects the glyph source of a shown quad.
enum QuadGlyph<'a> {
    /// Frames of the Sleep or Silence icon.
    Icon(&'a [MarkerGlyph; 4]),
    /// Countdown digit 0 through 9.
    Digit(u8),
}

/// Returns the marker that an actor shows; `None` shows no marker.
///
/// Countdowns follow the statuses settled at the last action boundary; the
/// icons follow the hit-level statuses.
fn marker(
    visible: bool,
    displayed: &DisplayedActor,
    settled: &StatusSet,
    timers: &StatusTimers,
    paused: bool,
) -> Option<Marker> {
    if !visible {
        return None;
    }
    for effect in [StatusEffect::DeathSentence, StatusEffect::Numb] {
        if settled.contains(&effect) {
            return match timers.shown_for(&effect) {
                0xff => None,
                units => Some(Marker::Countdown(units)),
            };
        }
    }
    // The icons draw only in unpaused frames.
    if paused {
        None
    } else if displayed.snapshot.statuses.contains(&StatusEffect::Sleep) {
        Some(Marker::Sleep)
    } else if displayed.snapshot.statuses.contains(&StatusEffect::Silence) {
        Some(Marker::Silence)
    } else {
        None
    }
}

/// Creates the quads of new combat actors and removes the quads of retired actors in [`Update`].
pub(crate) fn spawn(
    mut commands: Commands,
    sprites: Option<Res<StatusMarkerSprites>>,
    roots: Query<(Entity, Has<StatusIconPhase>), With<BattleSceneRoot>>,
    actors: Query<Entity, With<DisplayedActor>>,
    quads: Query<(Entity, &StatusMarkerQuad)>,
) {
    let (Some(sprites), Ok((root, phased))) = (sprites, roots.single()) else {
        return;
    };
    if !phased {
        commands.entity(root).insert(StatusIconPhase::default());
    }
    for (quad, marker) in &quads {
        if actors.get(marker.actor).is_err() {
            commands.entity(quad).despawn();
        }
    }
    for actor in &actors {
        if quads.iter().any(|(_, quad)| quad.actor == actor) {
            continue;
        }
        for (slot, material) in [
            (QuadSlot::Icon, &sprites.icon_material),
            (QuadSlot::Tens, &sprites.digit_material),
            (QuadSlot::Ones, &sprites.digit_material),
        ] {
            commands.spawn((
                StatusMarkerQuad { actor, slot },
                Mesh2d(sprites.digits[0].projected.clone()),
                MeshMaterial2d::<UiGlyphMaterial>(material.clone()),
                Transform::default(),
                Visibility::Hidden,
                RenderLayers::layer(UiPlane::Battle.id()),
                ChildOf(root),
            ));
        }
    }
}

/// Adds the icons shown in this frame to the icon phase in unpaused battle frames of [`FixedUpdate`].
pub(crate) fn advance(
    mut roots: Query<(&TimerHolds, &mut StatusIconPhase)>,
    actors: Query<(&Visibility, &DisplayedActor, &StatusState, &StatusTimers)>,
) {
    let Ok((holds, mut phase)) = roots.single_mut() else {
        return;
    };
    if holds.paused {
        return;
    }
    let shown = actors
        .iter()
        .filter(|(visibility, displayed, statuses, timers)| {
            matches!(
                marker(
                    **visibility != Visibility::Hidden,
                    displayed,
                    &statuses.settled,
                    timers,
                    false
                ),
                Some(Marker::Sleep | Marker::Silence)
            )
        })
        .count();
    phase.count = phase.count.wrapping_add(shown as u32);
}

/// Projects the marker quads in [`PostUpdate`] after presented model points publish.
///
/// Runs before visibility propagation, so camera, actor and marker movement
/// appear in the same frame. A marker whose anchor or corners do not project
/// in front of the camera hides for that frame.
pub(crate) fn project(
    sprites: Option<Res<StatusMarkerSprites>>,
    roots: Query<(&TimerHolds, &StatusIconPhase, Option<&StageCarriers>)>,
    tracks: Query<&Transform, With<StageMotion>>,
    actors: Query<(
        &Visibility,
        &DisplayedActor,
        &StatusState,
        &StatusTimers,
        &ModelPoints,
        &ActorRole,
        &MarkerHeights,
        &ChildOf,
    )>,
    parents: Query<&GlobalTransform, Without<StatusMarkerQuad>>,
    cameras: Query<(&Camera, &GlobalTransform, &RenderLayers), With<Camera3d>>,
    mut quads: Query<
        (
            &StatusMarkerQuad,
            &mut Mesh2d,
            &mut Transform,
            &mut GlobalTransform,
            &mut Visibility,
        ),
        (
            Without<Camera3d>,
            Without<StageMotion>,
            Without<DisplayedActor>,
        ),
    >,
) {
    let (Some(sprites), Ok((holds, phase, carriers))) = (sprites, roots.single()) else {
        return;
    };
    let battle_layer = RenderLayers::layer(SceneLayer::Battle.id());
    let camera = cameras
        .iter()
        .find(|(camera, _, layers)| camera.is_active && layers.intersects(&battle_layer));
    for (quad, mut mesh, mut local, mut global, mut visibility) in &mut quads {
        let placed = (|| {
            let (shown, displayed, statuses, timers, points, role, heights, parent) =
                actors.get(quad.actor).ok()?;
            let marker = marker(
                *shown != Visibility::Hidden,
                displayed,
                &statuses.settled,
                timers,
                holds.paused,
            )?;
            let source = match (&marker, &quad.slot) {
                (Marker::Sleep, QuadSlot::Icon) => QuadGlyph::Icon(&sprites.sleep),
                (Marker::Silence, QuadSlot::Icon) => QuadGlyph::Icon(&sprites.silence),
                (Marker::Countdown(units), QuadSlot::Tens) => QuadGlyph::Digit(units / 10 % 10),
                (Marker::Countdown(units), QuadSlot::Ones) => QuadGlyph::Digit(units % 10),
                _ => return None,
            };
            // The marker frame is the carrier track composed with the actor's parent.
            let parent = parents.get(parent.parent()).ok()?;
            let track = carriers
                .map(|carriers| match role {
                    ActorRole::Party => carriers.party,
                    ActorRole::Enemy => carriers.enemy,
                })
                .and_then(|track| tracks.get(track).ok());
            let frame = match track {
                Some(track) => parent.mul_transform(*track),
                None => *parent,
            };
            let root = points.presented.as_ref()?.first()?.translation();
            let mut local_root = frame.affine().inverse().transform_point3(root);
            local_root.y = heights.status(role);
            let anchor = frame.transform_point(local_root);
            let (camera, view, _) = camera?;
            let viewport = camera.logical_viewport_rect()?;
            let ui = UiFrame::new(viewport.size())?;
            // Native camera-space offsets: X right, Y down.
            let corner = |x: f32, y: f32| -> Option<Vec2> {
                let world =
                    anchor + view.right() * (x * BATTLE_SCALE) + view.up() * (-y * BATTLE_SCALE);
                let position = camera.world_to_viewport(view, world).ok()?;
                let position = ui.to_frame(position - viewport.min);
                position.is_finite().then_some(position)
            };
            // Edges in logical pixels with Y down: left, top, right, bottom.
            let (rect, expanded, glyph) = match source {
                QuadGlyph::Icon(glyphs) => {
                    let top_left = corner(-HALF, -HALF)?;
                    let bottom_right = corner(HALF, HALF)?;
                    let (mut left, mut top) = (top_left.x, top_left.y);
                    let wide = bottom_right.x - left < ICON_MIN;
                    if wide {
                        left = bottom_right.x - ICON_MIN;
                    }
                    let tall = bottom_right.y - top < ICON_MIN;
                    if tall {
                        top = bottom_right.y - ICON_MIN;
                    }
                    let frame = ((phase.count >> 3) & 3) as usize;
                    (
                        Vec4::new(left, top, bottom_right.x, bottom_right.y),
                        wide && tall,
                        glyphs.get(frame)?,
                    )
                }
                QuadGlyph::Digit(value) => {
                    let mut grown_wide = false;
                    let mut grown_tall = false;
                    let mut rects = [Vec4::ZERO; 2];
                    for (index, (x0, x1)) in [(-HALF, 0.0), (0.0, HALF)].into_iter().enumerate() {
                        let top_left = corner(x0, -HALF)?;
                        let bottom_right = corner(x1, 0.0)?;
                        let mut rect =
                            Vec4::new(top_left.x, top_left.y, bottom_right.x, bottom_right.y);
                        if rect.z - rect.x < DIGIT_MIN {
                            if index == 0 {
                                rect.x = rect.z - DIGIT_GROWN_WIDTH;
                            } else {
                                rect.z = rect.x + DIGIT_GROWN_WIDTH;
                            }
                            grown_wide = true;
                        }
                        if rect.w - rect.y < DIGIT_MIN {
                            rect.y = rect.w - DIGIT_MIN;
                            grown_tall = true;
                        }
                        if let Some(slot) = rects.get_mut(index) {
                            *slot = rect;
                        }
                    }
                    let index = usize::from(quad.slot == QuadSlot::Ones);
                    (
                        *rects.get(index)?,
                        grown_wide && grown_tall,
                        sprites.digits.get(usize::from(value))?,
                    )
                }
            };
            let handle = if expanded {
                &glyph.expanded
            } else {
                &glyph.projected
            };
            Some((rect, handle.clone()))
        })();
        let Some((rect, handle)) = placed else {
            visibility.set_if_neq(Visibility::Hidden);
            continue;
        };
        if mesh.0 != handle {
            mesh.0 = handle;
        }
        // UI space has Y up from the bottom edge; unit quads are centered on their position.
        *local = Transform {
            translation: Vec3::new(
                (rect.x + rect.z) / 2.0,
                UI_HEIGHT - (rect.y + rect.w) / 2.0,
                DEPTH,
            ),
            rotation: Quat::IDENTITY,
            scale: Vec3::new(rect.z - rect.x, rect.w - rect.y, 1.0),
        };
        *global = GlobalTransform::from(*local);
        visibility.set_if_neq(presentation::shown(true));
    }
}
