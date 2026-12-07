//! Draws the selection pointer above the actor whose command window is open.
//!
//! The pointer is the `MARK.DAT` pyramid, loaded at boot. Each battle root
//! receives a pointer entity. Battle frames select its actor from the menu
//! windows; interpolation, stage-track carry and rendering present it.
//!
//! | Window state | Pointer actor |
//! | --- | --- |
//! | Command window fully open | The window's owner |
//! | Manipulate list fully open | The enemy that the list's owner controls |
//! | Otherwise | None; the pointer hides |
//!
//! The pointer also hides while its actor is hidden or while an effect holds
//! the actor (display bit `0x01` in the original):
//!
//! | Hold | Effects |
//! | --- | --- |
//! | [`PointerHold`] lease | Shadow Flare, Life2 and Angel Whisper, DEADSEF |
//! | Staged sample with [`StageShadow::HiddenWithPointer`](crate::effect::recipe::StageShadow::HiddenWithPointer) | Finishing Touch, Meteodrive, Meteor Strike, Final Heaven, WEAPON4's target throw |
//!
//! # Coordinate space
//!
//! The pointer origin is the actor's fixed placement X/Z and the absolute Y
//! of [`MarkerHeights::pointer`], in the frame of the stage track that carries
//! the actor. The origin does not follow the actor's own Y, so a lifted actor
//! keeps its pointer at the package height. The mesh tip is 970 native units
//! above the origin. Native vertices `(x, y, z)` become Bevy
//! `(x, -y, -z) * BATTLE_SCALE`.
//!
//! # Timing
//!
//! Every unpaused battle frame adds `0x80` to the selected actor's yaw and
//! subtracts `0x1000` when the yaw exceeds `0x1000`, so the pointer turns once
//! in 32 frames. Each actor keeps its own yaw from zero at battle start.

use super::{FocusWindow, WindowMotion, WindowPhase};
use crate::{
    action::manipulate::Manipulation,
    actor::{
        placement::MarkerHeights,
        staging::{pose::StageViews, PointerHold},
        ModelPoints,
    },
    catalog::BATTLE_SCALE,
    combatant::{ActorId, ActorIdentity},
    menu::state::{CommandChoice, MenuState},
    presentation::{self, TransformSamples},
    state::BattleSceneRoot,
    turn::clock::TimerHolds,
};
use lifestream_app::vfs::VFS;
use lifestream_fixed::Angle;
use lifestream_render::layer::SceneLayer;
use lifestream_render::model::{geometry::Geometry, ModelLightingMode, ModelMaterial};

use anyhow::{anyhow, Context as ContextExt};
use bevy::{camera::visibility::RenderLayers, prelude::*};
use lifestream_formats::battle::LmdMesh;
use std::collections::BTreeMap;

/// Yaw added per unpaused battle frame, in native angle units (`0x1000` per turn).
const YAW_STEP: u16 = 0x80;

/// Native angle units per turn.
const TURN: u16 = 0x1000;

/// Holds the pointer mesh and material from boot until shutdown.
#[derive(Resource)]
pub(crate) struct PointerAssets {
    /// `MARK.DAT` triangles in Bevy model-local battle units with source vertex colors.
    mesh: Handle<Mesh>,
    /// Unlit opaque vertex-color material.
    material: Handle<ModelMaterial>,
}

/// Binds the scene's pointer to its selected actor and the yaw of every actor.
///
/// [`spawn`] creates it beneath the battle root; [`advance`] owns the fields.
#[derive(Component, Default)]
pub(crate) struct SelectionPointer {
    /// Actor that the pointer marks in the latest battle frame; `None` hides the pointer.
    pub actor: Option<Entity>,
    /// Pointer yaw of each actor that the pointer has marked, in native angle units.
    yaws: BTreeMap<Entity, u16>,
}

/// Marks battle roots whose pointer exists.
#[derive(Component)]
pub(crate) struct PointerReady;

/// Loads the `MARK.DAT` pointer mesh at boot.
///
/// Runs during
/// [`AppLoadSystems::DerivedResources`](lifestream_app::state::AppLoadSystems::DerivedResources).
/// The mesh holds four Gouraud triangles without texture.
pub(crate) fn load(
    mut commands: Commands,
    vfs: Res<VFS>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<ModelMaterial>>,
) -> Result {
    let source: LmdMesh = vfs
        .get_parsed("ff7/data/battle/mark.dat")
        .context("selection pointer mesh")?;
    if !(source.quads.is_empty()
        && source.textured_triangles.is_empty()
        && source.textured_quads.is_empty())
    {
        return Err(
            anyhow!("selection pointer mesh has faces other than untextured triangles").into(),
        );
    }
    let mut geometry = Geometry {
        positions: Vec::new(),
        normals: Vec::new(),
        colors: Vec::new(),
        uvs: None,
    };
    for face in &source.triangles {
        for (index, color) in face.vertices.iter().zip(&face.colors) {
            let [x, y, z] = source
                .vertices
                .get(*index)
                .context("selection pointer vertex index")?;
            // Native Y and Z point opposite to Bevy Y and Z.
            geometry
                .positions
                .push(Vec3::new(f32::from(*x), -f32::from(*y), -f32::from(*z)) * BATTLE_SCALE);
            // The unlit material ignores normals.
            geometry.normals.push(Vec3::Y);
            geometry
                .colors
                .push([color.rgb[0], color.rgb[1], color.rgb[2], 0xff]);
        }
    }
    let mut material = ModelMaterial::new(AlphaMode::Opaque, 1.0, 0.0, None);
    material.set_lighting_mode(ModelLightingMode::Unlit);
    commands.insert_resource(PointerAssets {
        mesh: meshes.add(geometry.mesh()?),
        material: materials.add(material),
    });
    Ok(())
}

/// Spawns a hidden pointer under each new battle root in [`Last`].
pub(crate) fn spawn(
    mut commands: Commands,
    assets: Option<Res<PointerAssets>>,
    roots: Query<Entity, (With<BattleSceneRoot>, Without<PointerReady>)>,
) {
    let Some(assets) = assets else {
        return;
    };
    for root in &roots {
        commands.entity(root).insert(PointerReady);
        commands.spawn((
            SelectionPointer::default(),
            TransformSamples {
                previous: Transform::default(),
                current: Transform::default(),
            },
            Transform::default(),
            Visibility::Hidden,
            Mesh3d(assets.mesh.clone()),
            MeshMaterial3d(assets.material.clone()),
            RenderLayers::layer(SceneLayer::Battle.id()),
            ChildOf(root),
        ));
    }
}

/// Selects the pointer actor and turns the pointer in battle frames of [`FixedUpdate`].
///
/// Runs after window motion advances, so a window that opened in this tick
/// shows the pointer in the same frame. A changed actor starts without
/// interpolation from the previous actor.
pub(crate) fn advance(
    roots: Query<(&MenuState, &TimerHolds)>,
    windows: Query<(&FocusWindow, &WindowMotion)>,
    actors: Query<(
        Entity,
        &ActorIdentity,
        &ModelPoints,
        &Visibility,
        Option<&MarkerHeights>,
        Option<&Manipulation>,
    )>,
    leases: Query<&PointerHold>,
    staging: StageViews,
    mut pointers: Query<
        (
            &mut SelectionPointer,
            &mut TransformSamples,
            &mut Visibility,
        ),
        Without<ActorIdentity>,
    >,
) {
    let Ok((state, holds)) = roots.single() else {
        return;
    };
    let entity = |id: &ActorId| {
        actors
            .iter()
            .find(|(_, identity, ..)| identity.id == *id)
            .map(|(entity, ..)| entity)
    };
    let open = |wanted: fn(&FocusWindow) -> bool| {
        windows
            .iter()
            .find(|(window, motion)| wanted(window) && motion.phase == WindowPhase::Open)
            .and_then(|(_, motion)| motion.owner)
    };
    let controlling = matches!(
        state,
        MenuState::List { action, .. } | MenuState::Targets { action, .. }
            if action.choice() == CommandChoice::Control
    );
    let selected = if let Some(owner) = open(|window| matches!(window, FocusWindow::Commands)) {
        entity(&owner)
    } else if controlling {
        // The controlled enemy's attacks list in the Item window.
        open(|window| {
            matches!(
                window,
                FocusWindow::List {
                    choice: CommandChoice::Item
                }
            )
        })
        .and_then(|owner| entity(&owner))
        .and_then(|owner| actors.get(owner).ok())
        .and_then(|(.., manipulation)| manipulation)
        .and_then(|manipulation| entity(&manipulation.target))
    } else {
        None
    };
    for (mut pointer, mut samples, mut visibility) in &mut pointers {
        let shown = selected.and_then(|actor| {
            let (_, _, points, actor_visibility, heights, _) = actors.get(actor).ok()?;
            if *actor_visibility == Visibility::Hidden
                || staging.hides_pointer(actor)
                || leases.iter().any(|lease| lease.actors.contains(&actor))
            {
                return None;
            }
            let placement = points.placement_fixed.as_ref()?.translation();
            Some((actor, Vec3::new(placement.x, heights?.pointer, placement.z)))
        });
        let Some((actor, origin)) = shown else {
            pointer.actor = None;
            visibility.set_if_neq(Visibility::Hidden);
            continue;
        };
        let yaw = pointer.yaws.entry(actor).or_insert(0);
        if !holds.paused {
            *yaw += YAW_STEP;
            if *yaw > TURN {
                *yaw -= TURN;
            }
        }
        // Angles about native Y change sign about Bevy Y.
        let current = Transform::from_translation(origin)
            .with_rotation(Quat::from_rotation_y(-Angle::from(*yaw).radians()));
        samples.previous = if pointer.actor == Some(actor) {
            samples.current
        } else {
            current
        };
        samples.current = current;
        pointer.actor = Some(actor);
        visibility.set_if_neq(presentation::shown(true));
    }
}
