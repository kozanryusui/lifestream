//! Draws `TARGET` labels above targetable enemies while the saved setting is on.
//!
//! The Target button toggles the setting in [`crate::menu::step`]; the setting
//! persists in the save. Each enemy actor receives a label entity under the
//! battle root. Projection runs every render frame after presented model points
//! publish and shows a label when all of these hold:
//!
//! | Condition | Source |
//! | --- | --- |
//! | Setting on | [`lifestream_state::FF7Memory::battle_target_labels`] |
//! | Combat runs | [`TimerHolds::phase`] is clear: no entry, wave change or outcome |
//! | No battle lock | [`TimerHolds::battle_locked`] is clear |
//! | No actor presentation | [`LabelHold::active`] is clear |
//! | Enemy targetable | Actor flag `8` was set at the last mask refresh ([`FormationMasks`](crate::action::target::FormationMasks)) |
//! | Anchor projects | The enemy's first attachment point projects in front of the camera |
//!
//! # Coordinate space
//!
//! The original draws the 96 by 32 high-resolution quad with its top-left at
//! `(x + 3, y - 14)` from the projected attachment on the 640 by 480 screen.
//! At half scale on the 320 by 240 logical canvas this is a 48 by 16 sprite at
//! `(x + 1.5, y - 7)`.

use crate::art::BattleResultGlyphs;
use crate::{
    action::target::{FormationMasks, TargetingPolicy},
    actor::{ActorAttachments, ModelPoints},
    combatant::{
        state::{ActorFlags, AiActor},
        ActorIdentity, ActorSource,
    },
    presentation,
    turn::clock::TimerHolds,
};
use lifestream_app::game::GameMemory;
use lifestream_render::layer::{SceneLayer, UiPlane};
use lifestream_ui::{
    camera::{UiFrame, UI_HEIGHT},
    canvas::UiCanvas,
    LifestreamUi, UiPointLowRes,
};

use bevy::{camera::visibility::RenderLayers, prelude::*};

/// Top-left of the label relative to the projected anchor in logical UI pixels,
/// Y downward: the high-resolution offset `(3, -14)` at half scale.
const OFFSET: Vec2 = Vec2::new(1.5, -7.0);

/// Hides target labels while an actor stream presentation runs.
///
/// Menu screen construction inserts it on the battle root. Actor opcode `0x8e`
/// sets [`Self::active`] once per battle and latches [`Self::used`]; opcode
/// `0x8f` clears [`Self::active`]. Heli Gunner, Motor Ball and Safer Sephiroth
/// use the pair. Label projection reads it every render frame.
#[derive(Component, Default)]
pub(crate) struct LabelHold {
    /// Hides every label until opcode `0x8f` clears it.
    pub active: bool,
    /// Records that opcode `0x8e` has run; later `0x8e` opcodes in the battle have no effect.
    pub used: bool,
}

/// Binds a label entity to the enemy it marks.
#[derive(Component)]
pub(crate) struct TargetLabel {
    /// Marked enemy actor; the label despawns when the actor no longer exists.
    actor: Entity,
}

/// Creates a hidden label for every enemy actor without one in [`Update`].
///
/// Labels belong to the battle root and despawn with the scene. Labels whose
/// enemy no longer exists despawn here.
pub(crate) fn spawn(
    mut commands: Commands,
    mut ui: LifestreamUi,
    glyphs: Res<BattleResultGlyphs>,
    roots: Query<Entity, With<LabelHold>>,
    enemies: Query<(Entity, &ActorIdentity), With<ActorFlags>>,
    labels: Query<(Entity, &TargetLabel)>,
) {
    let Ok(root) = roots.single() else {
        return;
    };
    for (label, target) in &labels {
        if enemies.get(target.actor).is_err() {
            commands.entity(label).despawn();
        }
    }
    for (actor, identity) in &enemies {
        if !matches!(identity.source, ActorSource::Enemy { .. })
            || labels.iter().any(|(_, label)| label.actor == actor)
        {
            continue;
        }
        let label = commands
            .spawn((
                TargetLabel { actor },
                Transform::default(),
                Visibility::Hidden,
                ChildOf(root),
            ))
            .id();
        let canvas =
            UiCanvas::new_child(RenderLayers::layer(UiPlane::Battle.id()), UI_HEIGHT, label);
        ui.atlas_sprite(
            &mut commands,
            &canvas,
            &glyphs.target,
            UiPointLowRes::new(OFFSET.x, OFFSET.y),
            UiPlane::CONTENT_Z,
        );
    }
}

/// Projects target labels in [`PostUpdate`] after presented model points publish.
///
/// Runs before visibility propagation, so camera and actor movement and the
/// label appear in the same frame. A label stays hidden for a frame in which a
/// condition of the module table fails.
pub(crate) fn project(
    game: Option<Res<GameMemory>>,
    roots: Query<(&TimerHolds, &LabelHold, &TargetingPolicy)>,
    actors: Query<(&AiActor, &ActorAttachments, &ModelPoints)>,
    cameras: Query<(&Camera, &GlobalTransform, &RenderLayers), With<Camera3d>>,
    mut labels: Query<
        (
            &TargetLabel,
            &mut Transform,
            &mut GlobalTransform,
            &mut Visibility,
            &Children,
        ),
        Without<Camera3d>,
    >,
    mut sprites: Query<
        (&Transform, &mut GlobalTransform),
        (Without<TargetLabel>, Without<Camera3d>),
    >,
) {
    let shown = game
        .as_deref()
        .is_some_and(|game| game.memory.battle_target_labels())
        && roots.single().is_ok_and(|(holds, hold, _)| {
            !holds.phase.any() && !holds.battle_locked() && !hold.active
        });
    let active = roots
        .single()
        .ok()
        .and_then(|(_, _, policy)| policy.masks.as_ref().map(|masks| masks.active));
    let battle_layer = RenderLayers::layer(SceneLayer::Battle.id());
    let camera = cameras
        .iter()
        .find(|(camera, _, layers)| camera.is_active && layers.intersects(&battle_layer));
    for (label, mut local, mut global, mut visibility, children) in &mut labels {
        let placed = 'place: {
            if !shown {
                break 'place false;
            }
            let position = (|| {
                let (ai, attachments, points) = actors.get(label.actor).ok()?;
                // Labels follow the targeting flags sampled at the last action boundary.
                if !active.is_some_and(|active| FormationMasks::has(active, usize::from(&ai.slot)))
                {
                    return None;
                }
                let selector = attachments
                    .selectors
                    .first()
                    .and_then(|selector| *selector)?;
                let anchor = points.presented.as_ref()?.get(selector)?.translation();
                let (camera, transform, _) = camera?;
                let affine = transform.affine();
                let determinant = affine.matrix3.determinant();
                if !anchor.is_finite()
                    || !affine.is_finite()
                    || !determinant.is_finite()
                    || determinant.abs() <= f32::EPSILON
                    || !camera.clip_from_view().is_finite()
                {
                    return None;
                }
                let viewport = camera.logical_viewport_rect()?;
                let size = viewport.size();
                if !size.is_finite() || size.x <= 0.0 || size.y <= 0.0 {
                    return None;
                }
                let frame = UiFrame::new(size)?;
                let position = camera.world_to_viewport(transform, anchor).ok()?;
                let position = frame.to_frame(position - viewport.min);
                position.is_finite().then_some(position)
            })();
            let Some(position) = position else {
                break 'place false;
            };
            // Sprite-local Y already includes the canvas height; the label supplies
            // its negative screen offset.
            local.translation = Vec3::new(position.x, -position.y, 0.0);
            *global = GlobalTransform::from(*local);
            for child in children.iter() {
                if let Ok((sprite, mut sprite_global)) = sprites.get_mut(child) {
                    *sprite_global = global.mul_transform(*sprite);
                }
            }
            true
        };
        visibility.set_if_neq(presentation::shown(placed));
    }
}
