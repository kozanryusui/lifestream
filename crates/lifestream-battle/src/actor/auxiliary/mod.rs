//! Loads named auxiliary models and runs their finite actor streams.
//!
//! Effect owners retain registered packages and own spawned hierarchies. Auxiliary
//! placements publish model points through the actor pipeline. Their stream clocks
//! pause with the battle and their lifetime cap removes held or looping models.
//! Stream visibility requests own tint fades until completion or model teardown.
//! Caller shading samples replace stream and closing-fade shading at their ages.
//! Caller hidden windows hide the body or selected polygon groups by model age.

pub(crate) mod placement;
mod visibility;

use crate::effect::runtime::result::LastSample;
pub(crate) use visibility::{AuxiliaryGroups, AuxiliaryHide};
use visibility::{AuxiliaryHiding, AuxiliaryVisibility};

use super::{
    appearance::{self, ActorDisplay, ActorTint, TintPass},
    assets::{self, ModelAssets},
    instance, model,
    motion::{ActorMotion, MotionClock, MotionPause, MotionPlayback},
    placement::ActorRole,
    points::ModelPoints,
    program::{
        binding,
        state::{ActorWait, MotionPhase, ProgramCursor, ProgramPhase, WaitPreset},
        step::{self, ProgramYield},
    },
};
use crate::{
    presentation::{
        appearance::{ModelVisibilityFade, VisibilityDirection},
        fault::PresentationFault,
        TransformSamples,
    },
    turn::clock::TimerHolds,
};
use lifestream_app::vfs::VFS;
use lifestream_render::model::ModelMaterial;

use anyhow::{bail, ensure, Context as ContextExt, Result};
use bevy::prelude::*;
use lifestream_formats::battle::ActorPresentation;
use log::error;
use std::num::NonZeroU8;
use std::ops::Range;
use std::sync::Arc;

/// Owns a decoded named package until render asset registration.
pub(crate) struct AuxiliaryAssets {
    /// Package-owned geometry, skeleton, textures and motion bank.
    model: model::ActorModel,
}

impl AuxiliaryAssets {
    /// Loads split members at a VFS prefix without its member suffix.
    ///
    /// A package without an actor program plays its initial body motion once
    /// and holds the last pose (the `KNIGHTnn` summon packages).
    pub fn load(vfs: &VFS, prefix: &str) -> Result<Self> {
        let model = model::auxiliary(vfs, prefix)?;
        Ok(Self { model })
    }

    /// Transfers package assets into the caller's Bevy asset stores.
    pub fn register(
        self,
        images: &mut Assets<Image>,
        meshes: &mut Assets<Mesh>,
        materials: &mut Assets<ModelMaterial>,
        motions: &mut Assets<ActorMotion>,
    ) -> Arc<ModelAssets> {
        Arc::new(assets::register(
            self.model, images, meshes, materials, motions,
        ))
    }
}

/// Binds an auxiliary placement to its package and motion player until teardown.
#[derive(Component)]
pub(crate) struct AuxiliaryModel {
    /// Owner-retained package containing this instance's motion bank.
    pub model: Arc<ModelAssets>,
    /// Instance-owned animation root consumed by actor motion advancement.
    pub player: Entity,
}

/// Bounds auxiliary presentation independently of stream completion.
#[derive(Component)]
pub(crate) struct AuxiliaryLifetime {
    /// Scene root supplying the authoritative explicit pause state.
    root: Entity,
    /// Number of eligible battle frames already consumed by this instance.
    pub age: u16,
    /// Caller-owned maximum number of battle frames, in `1..=4096`.
    pub ticks: u16,
    /// Caller-owned disappear-fade duration ending at expiry, below `ticks`.
    vanish: Option<NonZeroU8>,
    /// Caller-owned model-age windows, start inclusive and end exclusive, that hold the motion frame.
    frozen: Arc<[Range<u16>]>,
}

/// Owns the auxiliary stream's byte cursor and immediate control state.
#[derive(Component)]
pub(crate) struct AuxiliaryProgram {
    /// Package-relative stream cursor retained through motion waits.
    cursor: ProgramCursor,
    /// Stream-owned remaining wait in battle frames.
    wait: ActorWait,
    /// Stream-owned pre-advancement count in 15 Hz frames.
    preset: MotionPhase,
    /// Instance-owned deterministic phase counter used by motion selection.
    phase: ProgramPhase,
    /// Instance-owned configured wait duration in battle frames.
    wait_preset: WaitPreset,
    /// Stream terminal latch retaining the final pose until lifetime expiry.
    held: bool,
}

/// Selects an auxiliary stream, world placement and finite lifetime.
pub(crate) struct AuxiliaryPlayback {
    /// Caller-owned selector within the package's eight-slot stream table.
    pub stream: u8,
    /// Caller-owned maximum number of eligible battle frames, in `1..=4096`.
    pub ticks: u16,
    /// Caller-owned Bevy world poses at 15 Hz, holding the final pose through expiry.
    ///
    /// With `view` set, the poses are camera-local offsets and rotations instead.
    pub samples: Arc<[Transform]>,
    /// Caller-owned choice to compose `samples` with the fixed camera view on every battle frame.
    pub view: bool,
    /// Caller-owned disappear-fade duration in battle frames ending at expiry; absence keeps the model visible.
    pub vanish: Option<NonZeroU8>,
    /// Caller-owned shading indexed by model age, holding the final sample through expiry; empty leaves shading to the stream.
    pub shades: Arc<[AuxiliaryShade]>,
    /// Caller-owned model-age windows hiding body groups; empty keeps every group visible.
    pub hidden: Arc<[AuxiliaryHide]>,
    /// Caller-owned model-age windows that hold the motion frame; empty advances every age.
    pub frozen: Arc<[Range<u16>]>,
}

/// Defines an auxiliary model's color mix and blend for a model age.
#[derive(Clone)]
pub(crate) struct AuxiliaryShade {
    /// Caller-owned normalized target RGB and mix weight, each in `0..=1`.
    pub tint: Vec4,
    /// Draws the body additively when set.
    pub additive: bool,
}

/// Holds caller shading samples for an auxiliary model's lifetime.
#[derive(Component)]
pub(crate) struct AuxiliaryShading {
    /// Birth-owned samples indexed by model age; the final sample holds until removal.
    samples: Arc<[AuxiliaryShade]>,
}

/// Spawns a named model beneath its effect owner and returns its lifetime handle.
///
/// Poses use Bevy battle world axes relative to the owner, whose transform must
/// be identity. The selected stream must exist when the package has an actor
/// program. The model stays outside the combat roster and is removed after
/// `ticks` eligible updates or an execution fault.
/// A closing fade spans the final `vanish` eligible updates. Shading samples
/// replace stream and closing-fade shading at their ages. Hidden windows end
/// at or before `ticks`.
pub(crate) fn spawn(
    commands: &mut Commands,
    root: Entity,
    owner: Entity,
    model: Arc<ModelAssets>,
    playback: AuxiliaryPlayback,
    motions: &Assets<ActorMotion>,
    materials: &mut Assets<ModelMaterial>,
) -> Result<Entity> {
    let AuxiliaryPlayback {
        stream,
        ticks,
        samples,
        view,
        vanish,
        shades,
        hidden,
        frozen,
    } = playback;
    ensure!((1..=4096).contains(&ticks), "auxiliary lifetime is invalid");
    ensure!(
        vanish.is_none_or(|vanish| u16::from(vanish.get()) < ticks),
        "auxiliary fade exceeds its lifetime"
    );
    ensure!(
        samples.len() <= usize::from(ticks)
            && samples.iter().all(|pose| {
                pose.translation.is_finite()
                    && pose.rotation.is_finite()
                    && (pose.rotation.length_squared() - 1.0).abs() < 0.001
                    && pose.scale.is_finite()
            }),
        "auxiliary placement is invalid"
    );
    ensure!(
        hidden
            .iter()
            .all(|hide| hide.ages.start < hide.ages.end && hide.ages.end <= ticks),
        "auxiliary hidden window is invalid"
    );
    let pose = *samples.first().context("auxiliary placement is empty")?;
    // A package without an actor program ignores `stream`: its initial body
    // motion plays once from frame zero and the held stream never executes.
    let (entry, clock, held) = match model.animation.program.as_ref() {
        Some(scripts) => (
            step::stream_entry(scripts, stream)?,
            MotionClock::Held,
            false,
        ),
        None => (
            0,
            MotionClock::Once {
                next_frame: 0,
                finished: false,
            },
            true,
        ),
    };
    // The first presentation precedes the first stream update, but the
    // original runs the stream before it draws the model. The leading display
    // instructions therefore apply here, on a scratch cursor; the stream runs
    // them again on its first update. The Life angel and the Death Sentence
    // skull start with `e7 00`, which hides the mesh until their appear fade.
    let mut display = ActorDisplay {
        eligible: true,
        suppressed: false,
    };
    if let (Some(scripts), false) = (model.animation.program.as_ref(), held) {
        let mut cursor = ProgramCursor {
            stream,
            entry,
            internal: None,
            pc: 0,
            continuation: None,
        };
        let mut wait = ActorWait::default();
        let mut wait_preset = WaitPreset::default();
        let mut preset = MotionPhase::default();
        let mut phase = ProgramPhase::default();
        for _ in 0..256 {
            match step::execute(
                scripts,
                &mut cursor,
                &mut wait,
                &mut wait_preset,
                &mut preset,
                &mut phase,
                0,
                false,
                false,
            )? {
                ProgramYield::Continue | ProgramYield::Release => {}
                ProgramYield::Presentation { operation }
                    if appearance::apply_display(&mut display, &operation) => {}
                _ => break,
            }
        }
    }
    // Birth age zero shades the model before the first fixed update shows it.
    let tint = shades
        .first()
        .map_or_else(ActorTint::default, |shade| ActorTint {
            previous: shade.tint,
            current: shade.tint,
            pass: if shade.additive {
                TintPass::Fade
            } else {
                TintPass::Darken
            },
        });
    let actor = commands
        .spawn((
            pose,
            // Display publication shows the model on its first battle frame.
            Visibility::Hidden,
            ChildOf(owner),
            TransformSamples {
                previous: pose,
                current: pose,
            },
            placement::AuxiliaryPlacement { samples },
            ModelPoints::default(),
            tint,
            AuxiliaryVisibility::default(),
            display,
        ))
        .id();
    if view {
        commands.entity(actor).insert(placement::ViewPlacement);
    }
    let instance = match instance::spawn(commands, actor, &model, motions, materials, clock) {
        Ok(instance) => instance,
        Err(error) => {
            commands.entity(actor).despawn();
            return Err(error);
        }
    };
    commands
        .entity(instance.player)
        .insert(MotionPause { paused: false });
    let hiding = (!hidden.is_empty()).then(|| {
        let mut ordinal = 0;
        let groups = instance
            .groups
            .iter()
            .zip(&model.parts)
            .map(|(entity, part)| {
                let textured = part.texture.is_some().then(|| {
                    ordinal += 1;
                    ordinal - 1
                });
                (*entity, textured)
            })
            .collect::<Vec<_>>();
        AuxiliaryHiding {
            windows: hidden,
            groups,
        }
    });
    // Birth age zero applies before the first fixed update shows the model.
    for (entity, ordinal) in hiding.iter().flat_map(|hiding| &hiding.groups) {
        if hiding
            .as_ref()
            .is_some_and(|hiding| hiding.hides(0, ordinal.as_ref()))
        {
            commands.entity(*entity).insert(Visibility::Hidden);
        }
    }
    commands.entity(actor).insert((
        instance.bindings,
        instance.materials,
        AuxiliaryModel {
            model,
            player: instance.player,
        },
        AuxiliaryLifetime {
            root,
            age: 0,
            ticks,
            vanish,
            frozen,
        },
        AuxiliaryProgram {
            cursor: ProgramCursor {
                stream,
                entry,
                internal: None,
                pc: 0,
                continuation: None,
            },
            wait: ActorWait::default(),
            preset: MotionPhase::default(),
            phase: ProgramPhase::default(),
            wait_preset: WaitPreset::default(),
            held,
        },
    ));
    if let Some(hiding) = hiding {
        commands.entity(actor).insert(hiding);
    }
    if !shades.is_empty() {
        commands
            .entity(actor)
            .insert(AuxiliaryShading { samples: shades });
    }
    Ok(actor)
}

/// Advances auxiliary streams before actor pose sampling in [`FixedUpdate`].
///
/// Motion completion permits the next instruction on the following tick. Pause
/// holds lifetime, pose and visibility clocks. Shading samples apply after the
/// stream's instruction pass, so they replace its tint requests at their ages.
/// Hidden windows write group visibility for the new age. Missing players, unsupported operations
/// and an exhausted immediate-instruction budget log and remove the hierarchy.
pub(crate) fn advance(
    mut commands: Commands,
    holds: Query<&TimerHolds>,
    motions: Res<Assets<ActorMotion>>,
    mut actors: Query<(
        Entity,
        &ChildOf,
        &AuxiliaryModel,
        &mut AuxiliaryLifetime,
        &mut AuxiliaryProgram,
        &mut ActorDisplay,
        &mut ActorTint,
        &mut AuxiliaryVisibility,
        Option<&AuxiliaryShading>,
        Option<&AuxiliaryHiding>,
    )>,
    mut players: Query<(&mut MotionPlayback, &mut MotionPause)>,
    mut groups: Query<&mut Visibility, Without<AuxiliaryModel>>,
) {
    for (
        actor,
        parent,
        binding,
        mut lifetime,
        mut program,
        mut display,
        mut tint,
        mut visibility,
        shading,
        hiding,
    ) in &mut actors
    {
        let Ok((mut player, mut pause)) = players.get_mut(binding.player) else {
            error!("Battle auxiliary model aborted: motion player is absent");
            commands.entity(parent.parent()).insert(PresentationFault {
                description: "auxiliary motion player is absent".to_owned(),
            });
            commands.entity(actor).despawn();
            continue;
        };
        pause.paused = holds.get(lifetime.root).is_ok_and(|holds| holds.paused);
        if pause.paused {
            continue;
        }
        if lifetime.age >= lifetime.ticks {
            commands.entity(actor).despawn();
            continue;
        }
        lifetime.age += 1;
        // A frozen age keeps the motion frame while lifetime, placement and shading advance.
        pause.paused = lifetime
            .frozen
            .iter()
            .any(|ages| ages.contains(&lifetime.age));
        // The closing fade replaces any stream fade so its final update suppresses the mesh at expiry.
        if let Some(vanish) = lifetime.vanish {
            if lifetime.ticks - lifetime.age + 1 == u16::from(vanish.get()) {
                visibility.fade = Some(ModelVisibilityFade::new(
                    actor,
                    VisibilityDirection::Disappear,
                    vanish,
                    &mut tint,
                    &mut display,
                ));
            }
        }
        if visibility
            .fade
            .as_mut()
            .is_some_and(|fade| fade.step(&mut tint, &mut display))
        {
            visibility.fade = None;
        }
        if let Err(error) = execute(
            actor,
            &binding.model,
            &mut program,
            &mut player,
            &motions,
            &mut display,
            &mut tint,
            &mut visibility,
        ) {
            error!("Battle auxiliary model aborted: {error:#}");
            commands.entity(parent.parent()).insert(PresentationFault {
                description: format!("{error:#}"),
            });
            commands.entity(actor).despawn();
            continue;
        }
        if let Some(shading) = shading {
            // The final sample holds until expiry, but a running closing fade
            // keeps its own shading.
            let shade = shading.samples.get(usize::from(lifetime.age)).or_else(|| {
                visibility
                    .fade
                    .is_none()
                    .then(|| shading.samples.last())
                    .flatten()
            });
            if let Some(shade) = shade {
                tint.current = shade.tint;
                tint.pass = if shade.additive {
                    TintPass::Fade
                } else {
                    TintPass::Darken
                };
            }
        }
        if let Some(hiding) = hiding {
            hiding.apply(lifetime.age, &mut groups);
        }
    }
}

/// Applies immediate stream requests until a motion, wait or final hold yields.
fn execute(
    actor: Entity,
    model: &ModelAssets,
    program: &mut AuxiliaryProgram,
    player: &mut MotionPlayback,
    motions: &Assets<ActorMotion>,
    display: &mut ActorDisplay,
    tint: &mut ActorTint,
    visibility: &mut AuxiliaryVisibility,
) -> Result<()> {
    if program.held {
        return Ok(());
    }
    if !matches!(
        player.clock,
        MotionClock::Held | MotionClock::Once { finished: true, .. }
    ) {
        program.preset.preset = program.preset.preset.wrapping_add(1);
        return Ok(());
    }
    let scripts = model
        .animation
        .program
        .as_ref()
        .context("auxiliary program is absent")?;
    for _ in 0..256 {
        match step::execute(
            scripts,
            &mut program.cursor,
            &mut program.wait,
            &mut program.wait_preset,
            &mut program.preset,
            &mut program.phase,
            0,
            false,
            false,
        )? {
            ProgramYield::Continue | ProgramYield::Release => {}
            ProgramYield::Motion { selection, .. } => {
                binding::select(
                    &model.animation,
                    &ActorRole::Enemy,
                    &selection,
                    motions,
                    player,
                    None,
                    None,
                )?;
                return Ok(());
            }
            ProgramYield::Wait | ProgramYield::Ready => {
                player.clock = MotionClock::Held;
                return Ok(());
            }
            ProgramYield::Hold | ProgramYield::End => {
                program.held = true;
                player.clock = MotionClock::Held;
                return Ok(());
            }
            ProgramYield::Presentation { operation }
                if appearance::apply_display(display, &operation) => {}
            ProgramYield::Presentation {
                operation: operation @ (ActorPresentation::Appear | ActorPresentation::Disappear),
            } => {
                let duration = NonZeroU8::new(program.wait_preset.duration)
                    .context("auxiliary visibility duration is zero")?;
                visibility.fade = Some(ModelVisibilityFade::new(
                    actor,
                    if matches!(operation, ActorPresentation::Appear) {
                        VisibilityDirection::Appear
                    } else {
                        VisibilityDirection::Disappear
                    },
                    duration,
                    tint,
                    display,
                ));
            }
            ProgramYield::Presentation { operation } => {
                bail!("auxiliary presentation {operation:?} requires its runtime owner")
            }
            ProgramYield::Movement { operation } => {
                bail!("auxiliary movement {operation:?} requires its runtime owner")
            }
            ProgramYield::LatchHome => {
                bail!("auxiliary placement has no combat home")
            }
            ProgramYield::RestoreDisplay => {
                bail!("auxiliary display restoration requires its runtime owner")
            }
            ProgramYield::Control { operation } => {
                bail!("auxiliary control {operation:?} requires its runtime owner")
            }
            ProgramYield::RenderStream { .. } => {
                bail!("auxiliary actors have no render substreams")
            }
        }
    }
    bail!("auxiliary stream exceeds its immediate instruction budget")
}

impl LastSample for AuxiliaryLifetime {
    fn last_sample(&self) -> bool {
        self.age >= self.ticks
    }
}
