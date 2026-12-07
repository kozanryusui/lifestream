//! Plays the Barrier, Magic Barrier and Reflect defense meshes on recipients.
//!
//! Preparation loads the `JO_BA`, `JO_MBA` and `JO_RIF` meshes before battle
//! acceptance. Registration retains the definitions and their bindings on the
//! scene root. Result delivery requests a mesh when it reveals a hit that a
//! barrier halved or that the recipient reflected; the effect executor owns the
//! visual tail, which does not hold action continuation.
//!
//! Magic Barrier draws with request flags `0xa8` and Barrier and Reflect with
//! `0x88`. The mesh submission does not read bit `0x20`, so the three meshes
//! use the same additive material.
//!
//! # Mesh timeline
//!
//! | Age | Black mix weight |
//! | --- | --- |
//! | 0..=3 | Falls from `1` by `1/4` per tick. |
//! | 4..=11 | `0`, fully lit. |
//! | 12..=15 | Rises from `0` by `1/4` per tick. |
//!
//! Four copies draw at once: unmirrored, mirrored in X, mirrored in X and Y,
//! and mirrored in Y.

use crate::{
    action::result::DefenseShield,
    catalog::BATTLE_SCALE,
    effect::{
        asset::{
            blend::{EffectBlend, MeshBlend},
            mesh::{self, MeshAssets, MeshMaterialPolicy},
        },
        behavior::{EffectBehavior, EffectContext, Flow},
        recipe::{
            EffectAnchor, EffectOperation, FrameHeading, FrameReach, FrameRecipe, FrameSlot,
            MeshAnimation, MeshAssetId, MeshRecipe, MeshSample, PointSelection,
        },
        runtime::{
            binding::EffectInputs,
            completion::EffectDrained,
            invocation::{self, Effect, EffectBindings, EffectFault, EffectPlacement},
        },
        schema::{EffectDefinition, EffectEntry},
        sprite::Billboard,
    },
    presentation::{
        action::{ActionPlayback, PlaybackFault},
        reveal::ResultDefense,
    },
};
use lifestream_app::vfs::VFS;
use lifestream_render::model::ModelDepth;

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use log::error;
use std::{collections::BTreeMap, mem, sync::Arc};

/// Lists each defense with its mesh descriptor and native descriptor multiplier.
///
/// The multipliers `0x32`, `0x32` and `0x19` scale native geometry before
/// battle-to-world conversion. Mesh binding indices follow this order.
const DEFENSES: [(DefenseShield, &str, &str, f32); 3] = [
    (
        DefenseShield::Barrier,
        "defense/barrier",
        "ff7/data/battle/jo_ba.rsd",
        50.0,
    ),
    (
        DefenseShield::MagicBarrier,
        "defense/magic-barrier",
        "ff7/data/battle/magic/mbaria/jo_mba.rsd",
        50.0,
    ),
    (
        DefenseShield::Reflect,
        "defense/reflect",
        "ff7/data/battle/jo_rif.rsd",
        25.0,
    ),
];

/// Holds the defense meshes until scene registration consumes them.
pub(crate) struct PreparedDefense {
    /// Preparation-owned geometry in [`DEFENSES`] order; registration takes it.
    meshes: Vec<MeshAssets>,
}

/// Retains the defense definitions and their bindings throughout the battle scene.
///
/// [`register`] inserts this on the scene root. [`spawn`] starts the entry that
/// each delivered request selects; invocations borrow the bindings through their tails.
#[derive(Component)]
pub(crate) struct DefenseCatalog {
    /// Scene-owned definitions with their mesh bindings, one per [`DefenseShield`].
    pub entries: Vec<(DefenseShield, Effect)>,
}

/// Marks a cosmetic defense invocation until its mesh tail drains.
///
/// [`spawn`] inserts this at birth. [`retire`] removes the owner after drainage
/// or failure; action scope teardown also cancels it.
#[derive(Component)]
pub(crate) struct DefensePlayback;

/// Plays four mirrored copies of a defense mesh in front of the bound actor.
#[derive(Clone)]
struct Shield {
    /// Definition-owned mesh binding of the selected defense.
    mesh: MeshAssetId,
}

/// Identifies the frame in front of the actor that holds every copy.
const FRAME: usize = 0;

/// Defines the frame in front of the shielded actor.
///
/// The game moves the first attachment point by the model extent plus native
/// `100` along the actor's facing; the limit only bounds malformed extents.
const SHIELD_FRAME: FrameRecipe = FrameRecipe {
    slot: FrameSlot(FRAME),
    origin: EffectAnchor::actor(0, PointSelection::Attachment(0)),
    axes: Vec3::ONE,
    heading: FrameHeading::Facing,
    offset: Vec3::ZERO,
    reach: Some(FrameReach {
        padding: 100.0 * BATTLE_SCALE,
        limit: 32767.0 * BATTLE_SCALE,
    }),
    floor: false,
};

/// Defines the X/Y mirror scales of the four copies in draw order.
const MIRRORS: [Vec3; 4] = [
    Vec3::new(1.0, 1.0, 1.0),
    Vec3::new(-1.0, 1.0, 1.0),
    Vec3::new(-1.0, -1.0, 1.0),
    Vec3::new(1.0, -1.0, 1.0),
];

impl EffectBehavior for Shield {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let mut effect = context.branch(None, 0);
        effect.start(EffectOperation::CaptureFrame(SHIELD_FRAME))?;
        for mirror in MIRRORS {
            // Native Q12 fade `4096 - 1024 * age` on 0..=3 and `1024 * (age - 12)` on 12..=15.
            let samples: Vec<_> = (0..16_u16)
                .map(|age| {
                    let fade = match age {
                        0..=3 => 4 - age,
                        4..=11 => 0,
                        _ => age - 12,
                    };
                    MeshSample {
                        transform: Transform::from_scale(mirror),
                        display_mix: Vec4::new(0.0, 0.0, 0.0, f32::from(fade) / 4.0),
                        ..MeshSample::IDENTITY
                    }
                })
                .collect();
            effect.start(EffectOperation::Mesh(MeshRecipe {
                anchor: EffectAnchor::frame(FRAME, Vec3::ZERO),
                mesh: self.mesh,
                animation: MeshAnimation::Samples(samples.into()),
                ..MeshRecipe::DEFAULT
            }))?;
        }
        Ok(Flow::Return)
    }
}

/// Prepares the additive defense meshes before scene acceptance.
pub(crate) fn prepare(vfs: &VFS) -> Result<PreparedDefense> {
    let meshes = DEFENSES
        .iter()
        .map(|(_, _, descriptor, scale)| {
            mesh::load(
                vfs,
                descriptor,
                "ff7/data/battle",
                "ff7/data/battle",
                *scale,
                None,
                MeshMaterialPolicy {
                    blend: MeshBlend::Fixed(EffectBlend::Additive),
                    depth: ModelDepth::Automatic,
                    palette: 0,
                    cull: false,
                },
            )
        })
        .collect::<Result<_>>()?;
    Ok(PreparedDefense { meshes })
}

/// Registers the defense definitions on the scene root during scene construction in [`Last`].
///
/// Absent geometry logs an error and cancels registration.
pub(crate) fn register(
    In((root, mut prepared)): In<(Entity, PreparedDefense)>,
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
) {
    let assets = mem::take(&mut prepared.meshes);
    if assets.len() != DEFENSES.len() {
        error!("Battle defense registration aborted: defense meshes are absent");
        return;
    }
    let bindings = Arc::new(EffectBindings {
        joints: BTreeMap::new(),
        textures: BTreeMap::new(),
        models: BTreeMap::new(),
        meshes: assets
            .into_iter()
            .enumerate()
            .map(|(index, mesh)| (MeshAssetId(index), mesh.register(&mut meshes, &mut images)))
            .collect(),
        frames: BTreeMap::new(),
    });
    let entries = DEFENSES
        .iter()
        .enumerate()
        .map(|(index, (shield, name, ..))| {
            let definition = EffectDefinition::new(
                (*name).to_owned(),
                vec![EffectEntry {
                    name: "start",
                    behavior: Arc::new(Shield {
                        mesh: MeshAssetId(index),
                    }),
                }],
            )?;
            Ok((
                *shield,
                Effect::new(Arc::new(definition), bindings.clone())?,
            ))
        })
        .collect::<Result<Vec<_>>>();
    match entries {
        Ok(entries) => {
            commands.entity(root).insert(DefenseCatalog { entries });
        }
        Err(failure) => error!("Battle defense registration aborted: {failure:#}"),
    }
}

/// Starts delivered defense requests before effect execution in [`FixedUpdate`].
///
/// The mesh samples its actor when the effect executes, after model-point
/// publication. A missing catalog faults the owning action; a missing scope
/// drops the request.
pub(crate) fn spawn(
    mut commands: Commands,
    requests: Query<(Entity, &ResultDefense, &ChildOf)>,
    scopes: Query<(&ActionPlayback, &ChildOf)>,
    roots: Query<(&DefenseCatalog, Option<&PlaybackFault>)>,
) {
    for (entity, request, parent) in &requests {
        let scope = parent.parent();
        let Ok((action, root)) = scopes.get(scope) else {
            commands.entity(entity).despawn();
            continue;
        };
        let root = root.parent();
        let started = (|| -> Result<bool> {
            let (catalog, fault) = roots
                .get(root)
                .context("battle defense assets are absent")?;
            if fault.is_some() {
                return Ok(false);
            }
            let effect = catalog
                .entries
                .iter()
                .find_map(|(shield, effect)| (*shield == request.shield).then_some(effect))
                .context("battle defense definition is absent")?;
            let owner = invocation::spawn(
                &mut commands,
                root,
                scope,
                effect,
                "start",
                EffectInputs::Visual {
                    placement: EffectPlacement {
                        captured: Billboard {
                            anchor: Vec3::ZERO,
                            offset: Vec3::ZERO,
                            radial: 0.0,
                            roll: 0.0,
                            scale: Vec2::ONE,
                        },
                        actors: vec![request.target],
                        seed: entity.to_bits(),
                    },
                },
            )?;
            commands.entity(owner).insert(DefensePlayback);
            Ok(true)
        })();
        match started {
            Ok(true) => commands.entity(entity).despawn(),
            Ok(false) => {}
            Err(failure) => {
                let description = format!("battle defense failed: {failure:#}");
                error!("{description}");
                commands.entity(entity).despawn();
                commands.entity(root).insert(PlaybackFault {
                    action: action.resolved.id,
                    description,
                });
            }
        }
    }
}

/// Retires defense owners after fixed effect completion publishes terminal state.
pub(crate) fn retire(
    mut commands: Commands,
    owners: Query<
        Entity,
        (
            With<DefensePlayback>,
            Or<(With<EffectDrained>, With<EffectFault>)>,
        ),
    >,
) {
    for entity in &owners {
        commands.entity(entity).despawn();
    }
}
