//! Registers arena meshes, transform tracks and cameras after scene acceptance.
//!
//! Construction owns the scene root and its asset handles. Motion tracks supply
//! parent transforms to mesh instances. Lifecycle tears down the hierarchy when
//! the battle session returns to its source.

use super::{
    carry::StageCarriers, wipe::EntryWipe, AuxiliaryStageParent, PreparedStage, StageGeometry,
    StageGroup, StageInstance, StageTracks,
};
use crate::{
    actor::placement::FormationArrangement,
    camera::{
        frame,
        scene::{BattleCamera, CameraRig},
        CameraContinuation,
    },
    catalog::BATTLE_SCALE,
    effect::capture::history::StageHistory,
    presentation::TransformSamples,
    shadow::ShadowGeometry,
    state::BattleSceneRoot,
};
use lifestream_app::scene::{Scene, SceneCamera};
use lifestream_render::layer::{display_compositing, SceneLayer};
use lifestream_render::model::{ModelDepth, ModelLightingMode, ModelMaterial};

use bevy::{camera::visibility::RenderLayers, core_pipeline::tonemapping::Tonemapping, prelude::*};
use log::warn;

/// Registers the prepared stage and returns the new scene root.
///
/// Scene construction runs it in [`Last`] after lifecycle accepts battle
/// ownership. The root carries [`BattleSceneRoot`] until lifecycle tears it down.
pub(crate) fn spawn(
    In(mut stage): In<PreparedStage>,
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<ModelMaterial>>,
) -> Entity {
    let camera = stage.view;
    let root = commands
        .spawn((
            BattleSceneRoot,
            Transform::default(),
            Visibility::default(),
            FormationArrangement {
                layout: stage.arrangement,
                escapable: stage.escapable,
                victory_pose: stage.victory_pose,
            },
            stage.camera.catalog.clone(),
            CameraRig {
                previous_distance: stage
                    .camera
                    .initial
                    .eye
                    .distance(stage.camera.initial.focus),
                pose: stage.camera.initial.clone(),
                samples: TransformSamples {
                    previous: camera,
                    current: camera,
                },
                formation: 0,
                scope: None,
                entered: false,
            },
            // The pre-battle preset camera opens the battle until an action camera replaces it.
            CameraContinuation::Preset {
                selector: stage.camera.opening,
            },
        ))
        .id();
    commands.spawn((
        EntryWipe {
            step: 0,
            started: false,
        },
        Transform::default(),
        Visibility::default(),
        ChildOf(root),
    ));
    let textures: Vec<_> = stage
        .textures
        .drain(..)
        .map(|image| images.add(image))
        .collect();
    // The native +10 Y shift is world-space, so it stays above rotating tracks.
    let geometry_root = commands
        .spawn((
            Transform::from_xyz(0.0, -10.0 * BATTLE_SCALE, 0.0),
            Visibility::default(),
            ChildOf(root),
        ))
        .id();
    let tracks: Vec<_> = stage
        .layout
        .tracks
        .drain(..)
        .map(|motion| {
            let pose = motion.pose();
            commands
                .spawn((
                    motion,
                    TransformSamples {
                        previous: pose,
                        current: pose,
                    },
                    pose,
                    Visibility::default(),
                    ChildOf(geometry_root),
                ))
                .id()
        })
        .collect();
    let mut geometry = StageGeometry {
        groups: Vec::new(),
        instances: geometry_root,
        meshes: Vec::new(),
        backdrop: Entity::PLACEHOLDER,
        backdrop_material: Handle::default(),
        screen: Entity::PLACEHOLDER,
        screen_material: Handle::default(),
    };
    for mut part in stage.parts.drain(..) {
        part.material
            .set_texture(part.texture.and_then(|index| textures.get(index).cloned()));
        let layer = if part.background {
            SceneLayer::BattleBackground.id()
        } else {
            SceneLayer::Battle.id()
        };
        geometry.groups.push(StageGroup {
            member: part.member,
            mesh: meshes.add(part.mesh),
            material: materials.add(part.material),
            layer,
        });
    }
    let mut instances = Vec::new();
    for draw in &stage.layout.draws {
        let Some(track) = tracks.get(draw.track) else {
            warn!("Prepared stage has a missing draw track {}", draw.track);
            continue;
        };
        for group in geometry
            .groups
            .iter()
            .filter(|group| group.member == draw.member)
        {
            let instance = commands
                .spawn((
                    Mesh3d(group.mesh.clone()),
                    MeshMaterial3d(group.material.clone()),
                    Transform::default(),
                    Visibility::default(),
                    RenderLayers::layer(group.layer),
                    ChildOf(*track),
                ))
                .id();
            instances.push(StageInstance {
                member: draw.member,
                sky: draw.sky,
                entity: instance,
            });
        }
    }
    geometry.meshes = instances;
    commands.entity(root).insert(StageTracks(tracks.clone()));
    let projection = Projection::Perspective(PerspectiveProjection {
        // Battle starts with focal length 0x200 on a 240-pixel-high viewport, so the
        // vertical field of view is 2 * atan(120 / 512), about 26.4 degrees.
        fov: 2.0 * (120.0_f32 / 512.0).atan(),
        // Native clipping planes 250 and 64000 become Bevy battle world units.
        near: 250.0 * BATTLE_SCALE,
        far: 64000.0 * BATTLE_SCALE,
        ..default()
    });
    let history = StageHistory::new(&mut images);
    commands.entity(root).insert(history.clone());
    let background = commands
        .spawn((
            Camera3d::default(),
            BattleCamera,
            battle_scene_camera(),
            Camera {
                order: SceneLayer::BattleBackground.order(),
                clear_color: ClearColorConfig::Custom(Color::BLACK),
                ..default()
            },
            projection.clone(),
            camera,
            RenderLayers::layer(SceneLayer::BattleBackground.id()),
            display_compositing(),
            Tonemapping::Linear,
            ChildOf(root),
        ))
        .id();
    // The backdrop draws first in the background pass without depth, so every
    // battle-layer model and effect draws over it.
    let mut material = ModelMaterial::new(AlphaMode::Opaque, 1.0, 0.0, None);
    material.set_lighting_mode(ModelLightingMode::Unlit);
    material.depth = ModelDepth::Disabled;
    let backdrop_material = materials.add(material);
    let mut quad = Mesh::from(Rectangle::default());
    quad.insert_attribute(Mesh::ATTRIBUTE_COLOR, vec![[1.0_f32; 4]; 4]);
    geometry.backdrop = commands
        .spawn((
            Mesh3d(meshes.add(quad)),
            MeshMaterial3d(backdrop_material.clone()),
            Transform::default(),
            Visibility::Hidden,
            RenderLayers::layer(SceneLayer::BattleBackground.id()),
            ChildOf(background),
        ))
        .id();
    geometry.backdrop_material = backdrop_material;
    let battle = commands
        .spawn((
            Camera3d::default(),
            BattleCamera,
            battle_scene_camera(),
            history,
            Camera {
                order: SceneLayer::Battle.order(),
                clear_color: ClearColorConfig::None,
                ..default()
            },
            projection,
            camera,
            RenderLayers::layer(SceneLayer::Battle.id()),
            display_compositing(),
            Tonemapping::Linear,
            ChildOf(root),
        ))
        .id();
    // The depth backdrop tests and writes depth in the battle pass, so stage
    // geometry, models and effects beyond its distance stay hidden behind it.
    let mut material = ModelMaterial::new(AlphaMode::Opaque, 1.0, 0.0, None);
    material.set_lighting_mode(ModelLightingMode::Unlit);
    material.depth = ModelDepth::TestAndWrite;
    let screen_material = materials.add(material);
    let mut quad = Mesh::from(Rectangle::default());
    quad.insert_attribute(Mesh::ATTRIBUTE_COLOR, vec![[1.0_f32; 4]; 4]);
    geometry.screen = commands
        .spawn((
            Mesh3d(meshes.add(quad)),
            MeshMaterial3d(screen_material.clone()),
            Transform::default(),
            Visibility::Hidden,
            RenderLayers::layer(SceneLayer::Battle.id()),
            ChildOf(battle),
        ))
        .id();
    geometry.screen_material = screen_material;
    commands.spawn((frame::ui_camera(), battle_scene_camera(), ChildOf(root)));
    commands.entity(root).insert((
        geometry,
        ShadowGeometry {
            mesh: meshes.add(stage.shadow.clone()),
            ground: stage.ground,
        },
    ));
    // Party models draw through track 0. The scrolling pairs draw enemies and
    // auxiliary models through track 1; other styles draw enemies through track 0
    // and auxiliary models through the view.
    let carried = if stage.layout.auxiliary_on_stage {
        1
    } else {
        0
    };
    match (tracks.first(), tracks.get(carried)) {
        (Some(party), Some(enemy)) => {
            commands.entity(root).insert(StageCarriers {
                party: *party,
                enemy: *enemy,
                auxiliary: stage.layout.auxiliary_on_stage.then_some(*enemy),
            });
        }
        _ => warn!("Prepared stage has no carrier tracks"),
    }
    if stage.layout.auxiliary_on_stage {
        commands.entity(root).insert(AuxiliaryStageParent);
    }
    root
}

/// Marks a battle scene camera that waits for the first entry wipe frame.
///
/// [`crate::arena::wipe::advance`] marks it ready when the first battle frame
/// runs, so the camera draws only once the stage, the actors and the wipe's
/// first step exist.
fn battle_scene_camera() -> SceneCamera {
    SceneCamera {
        scene: Scene::Battle,
        ready: false,
    }
}
