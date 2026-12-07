//! Produces effect-owned images from frozen geometry or composed stage history.
//!
//! Fixed births capture source handles, material values and the selected view.
//! Isolated cameras draw these snapshots before battle cameras each render.
//! History copies freeze logical pixel regions before the stage main pass of
//! the first render after the next battle frame boundary, so they hold the
//! stage rendered for their birth battle frame.
//! Receivers retain image handles; resource children retire when visual tails
//! drain or the finite rendering cap expires. Owner removal cancels the hierarchy.

mod actor;
mod binding;
/// Supplies image bindings and captured viewport metadata to receiver births.
pub(crate) use binding::{CaptureBindings, CaptureImage};
pub(crate) mod history;
mod view;
/// Projects world points to logical viewport pixels for screen-placed receivers.
pub(crate) use view::viewport_point;

use crate::{
    actor::{ModelPoints, PointBindings},
    arena::StageGeometry,
    camera::{
        scene::{BattleCamera, CameraPose, CameraRig},
        words::WordCamera,
    },
    effect::{
        asset::script::EffectTexture,
        recipe::{CaptureRecipe, CaptureSlot, HISTORY_SIZE},
        runtime::{
            completion::{EffectResource, EffectVisualsDrained},
            deadline::EffectOverdue,
        },
    },
    presentation::{action::PlaybackFault, fault::PresentationFault},
    turn::clock::TimerHolds,
};
use history::{HistoryCopy, StageHistory};
use lifestream_render::layer::{display_compositing, SceneLayer, CAPTURE_FIRST_LAYER};
use lifestream_render::model::ModelMaterial;
use view::CaptureViewSample;

use anyhow::{bail, ensure, Context as ContextExt, Result};
use bevy::{
    camera::{
        visibility::{NoFrustumCulling, RenderLayers},
        RenderTarget,
    },
    core_pipeline::tonemapping::Tonemapping,
    ecs::system::SystemParam,
    prelude::*,
    render::render_resource::{TextureFormat, TextureUsages},
};
use log::{error, warn};
use std::collections::BTreeMap;

/// Maximum simultaneous frozen source cameras across battle effects.
const MAX_SOURCES: usize = 16;

/// Reserves isolated source layers until their source entities disappear.
///
/// Battle startup initializes the pool. [`CaptureInputs::spawn`] reserves layers;
/// [`advance`] releases reservations after controller or owner removal.
#[derive(Resource, Default)]
pub(crate) struct CaptureLayers {
    /// Controller-owned layer indices, released after hierarchy cancellation.
    used: BTreeMap<Entity, usize>,
}

/// Marks an isolated camera whose image target belongs to its capture controller.
///
/// Capture births insert this until owner teardown. Inspection preserves these
/// targets when redirecting scene and UI cameras to the screenshot image.
#[derive(Component)]
pub(crate) struct CaptureCamera;

/// Retains a source renderer until visual drainage or its finite cap.
///
/// [`CaptureInputs::spawn`] inserts this under the invocation owner. [`advance`]
/// consumes eligible fixed ticks and retires the hierarchy. Frozen inputs stay
/// authoritative through rendering until removal.
#[derive(Component)]
pub(crate) struct CaptureSource {
    /// Scene root supplying pause and fault state.
    root: Entity,
    /// Effect owner supplying the visual drainage latch.
    owner: Entity,
    /// Controller-owned source renderer or scene history handle.
    pub driver: CaptureDriver,
    /// Controller-owned render target retained while source rendering is active.
    image: Handle<Image>,
    /// Eligible battle frames consumed since birth.
    pub age: u16,
    /// Definition-owned rendering cap in battle frames.
    ticks: u16,
}

/// Retains the renderer required by a finite capture source.
pub(crate) enum CaptureDriver {
    /// Draws frozen geometry through an isolated camera.
    Camera(
        /// Controller-owned camera entity, valid until hierarchy cancellation.
        Entity,
    ),
    /// Freezes a GPU image without an isolated camera.
    History {
        /// Scene-owned stage image whose handle remains valid through capture submission.
        image: Handle<Image>,
        /// Region copy that waits for the first battle frame after birth.
        ///
        /// [`advance`] submits it at that boundary, so the copy reads the stage
        /// rendered for the birth battle frame. It is `None` after submission.
        pending: Option<HistoryCopy>,
    },
}

/// Holds a source polygon group frozen before capture submission.
struct CapturePart {
    /// Scene-owned immutable geometry in Bevy source-local units.
    mesh: Handle<Mesh>,
    /// Birth-cloned material retaining source texture handles.
    material: ModelMaterial,
    /// Birth-captured pose converting source-local coordinates to Bevy world units.
    pose: Transform,
}

/// Supplies a source selection bound by invocation execution.
pub(crate) enum CaptureSelection {
    /// Selects a scene member's immutable geometry.
    Arena(
        /// Birth-bound zero-based arena member index.
        usize,
    ),
    /// Selects a live model's fixed pose and visible material state.
    Actor(
        /// Birth-bound actor placement entity with published model points.
        Entity,
    ),
    /// Selects pixels from the last composed stage image.
    History(
        /// Birth-bound region placement.
        HistoryPlacement,
    ),
}

/// Places a history region bound by invocation execution.
pub(crate) enum HistoryPlacement {
    /// Uses a top-left source origin in logical viewport pixels.
    Fixed(
        /// Definition-owned origin within the logical viewport.
        UVec2,
    ),
    /// Centers the region on the clamped projection of a world point.
    Point {
        /// Birth-bound world point in Bevy world units.
        position: Vec3,
        /// Definition-owned inclusive clamp range in logical viewport pixels, X right and Y down.
        bounds: Rect,
    },
}

/// Holds the source view and assets selected by a fixed capture birth.
pub(crate) struct CaptureBirth {
    /// Definition-owned image allocation and lifetime inputs.
    recipe: CaptureRecipe,
    /// Birth-captured geometry view or scene image region.
    content: CaptureContent,
}

/// Holds the inputs latched by a capture birth until renderer submission.
enum CaptureContent {
    /// Renders frozen source groups through an isolated view.
    Geometry {
        /// Birth-cloned source groups with their fixed poses.
        parts: Vec<CapturePart>,
        /// Birth-frozen camera placement, projection and optional pixel crop.
        view: CaptureViewSample,
        /// Color of the image pixels that no source group covers.
        clear: Color,
    },
    /// Copies pixels from the stage rendered for the birth battle frame.
    History {
        /// Scene-owned image selected at birth; before the first stage render, the copy waits for it.
        source: Handle<Image>,
        /// Birth-bound top-left origin in logical viewport pixels.
        origin: UVec2,
    },
}

/// Supplies typed source queries and image allocation to invocation execution.
#[derive(SystemParam)]
pub(crate) struct CaptureInputs<'w, 's> {
    /// Scene-owned source groups and fixed view, read only at capture birth.
    roots: Query<'w, 's, (&'static CameraRig, Option<&'static StageGeometry>)>,
    /// Scene-owned stage history whose image a history capture copies.
    histories: Query<'w, 's, &'static StageHistory>,
    /// Actor-owned point bindings and fixed poses, latched when a capture starts.
    actors: Query<'w, 's, (&'static PointBindings, &'static ModelPoints)>,
    /// Visible polygon groups whose parent point identifies body or weapon geometry.
    parts: Query<
        'w,
        's,
        (
            &'static Mesh3d,
            &'static MeshMaterial3d<ModelMaterial>,
            &'static ChildOf,
            &'static Transform,
        ),
    >,
    /// Scene camera projections selected by their root ownership.
    cameras: Query<'w, 's, (&'static Projection, &'static ChildOf), With<BattleCamera>>,
    /// Effect-owned word cameras whose fixed-tick views replace the scene view.
    word_cameras: Query<'w, 's, &'static WordCamera>,
    /// Invocation-owned image slots read by receiver births.
    bindings: Query<'w, 's, &'static mut CaptureBindings>,
    /// Renderer-owned images registered when a capture is submitted.
    images: ResMut<'w, Assets<Image>>,
    /// Scene-wide bounded source layer reservations.
    layers: ResMut<'w, CaptureLayers>,
}

impl CaptureInputs<'_, '_> {
    /// Resolves a recipient image slot with fallback to the invocation's global slot.
    pub(crate) fn resolve(
        &self,
        owner: Entity,
        recipient: Option<usize>,
        slot: &CaptureSlot,
    ) -> Result<&CaptureImage> {
        let captures = self
            .bindings
            .get(owner)
            .context("effect capture binding storage is absent")?;
        captures
            .images
            .get(&(recipient, *slot))
            .or_else(|| captures.images.get(&(None, *slot)))
            .context("effect capture slot is absent; receiver births require a fixed-tick boundary")
    }

    /// Returns the scene camera rig, its geometry, its projection and the view the screen shows.
    ///
    /// A word camera replaces the scene view on screen; a yielding lane keeps the scene's lane.
    fn shown_view(
        &self,
        root: Entity,
    ) -> Result<(&CameraRig, Option<&StageGeometry>, Projection, CameraPose)> {
        let (rig, geometry) = self
            .roots
            .get(root)
            .context("capture camera rig is absent")?;
        let projection = self
            .cameras
            .iter()
            .find(|(_, parent)| parent.parent() == root)
            .map(|(projection, _)| projection.clone())
            .context("capture source camera projection is absent")?;
        let shown = self
            .word_cameras
            .iter()
            .find(|camera| camera.root == root)
            .map(|camera| CameraPose {
                eye: if camera.eye_yields {
                    rig.pose.eye
                } else {
                    camera.current.eye
                },
                focus: if camera.focus_yields {
                    rig.pose.focus
                } else {
                    camera.current.focus
                },
            })
            .unwrap_or_else(|| rig.pose.clone());
        Ok((rig, geometry, projection, shown))
    }

    /// Freezes selected geometry or stage-history inputs without creating render entities.
    ///
    /// `origin` is the birth-bound anchor in Bevy world units for an explicit view.
    /// Scene views and history regions ignore it. Projection clipping planes come
    /// from the scene camera. A history region copies the stage image rendered
    /// for the birth battle frame, or the first stage image when no stage has
    /// rendered before the copy.
    pub(crate) fn sample(
        &self,
        root: Entity,
        recipe: CaptureRecipe,
        selection: CaptureSelection,
        origin: Vec3,
        meshes: &Assets<Mesh>,
        materials: &Assets<ModelMaterial>,
    ) -> Result<CaptureBirth> {
        if let CaptureSelection::History(placement) = selection {
            let history = self
                .histories
                .get(root)
                .context("stage history is absent")?;
            let origin = match placement {
                HistoryPlacement::Fixed(origin) => origin,
                HistoryPlacement::Point { position, bounds } => {
                    let (_, _, projection, shown) = self.shown_view(root)?;
                    let Projection::Perspective(mut perspective) = projection else {
                        bail!("history point capture requires a perspective scene projection");
                    };
                    perspective.aspect_ratio = HISTORY_SIZE.x as f32 / HISTORY_SIZE.y as f32;
                    let pose = shown.transform()?;
                    let center = view::viewport_point(
                        pose.translation,
                        pose.rotation,
                        &perspective,
                        position,
                    )?
                    .clamp(bounds.min, bounds.max)
                    .floor();
                    // The region keeps `size / 2` pixels left of and above the center pixel.
                    let half = (recipe.size / 2).as_vec2();
                    let limit = HISTORY_SIZE.saturating_sub(recipe.size).as_vec2();
                    (center - half).clamp(Vec2::ZERO, limit).as_uvec2()
                }
            };
            return Ok(CaptureBirth {
                recipe,
                content: CaptureContent::History {
                    source: history.image.clone(),
                    origin,
                },
            });
        }
        let (rig, geometry, projection, shown) = self.shown_view(root)?;
        let view = view::sample(rig, projection, &shown, &recipe.view, origin, recipe.size)?;
        // Actor images and keyed requests key the cleared background, so
        // receivers show only the subject.
        let clear = if recipe.key || matches!(selection, CaptureSelection::Actor(_)) {
            Color::NONE
        } else {
            Color::BLACK
        };
        let parts = match selection {
            CaptureSelection::Arena(member) => {
                let geometry = geometry.context("capture arena is absent")?;
                let mut parts = Vec::new();
                for group in geometry
                    .groups
                    .iter()
                    .filter(|group| group.member == member)
                {
                    ensure!(
                        meshes.get(&group.mesh).is_some(),
                        "capture source mesh is absent"
                    );
                    parts.push(CapturePart {
                        mesh: group.mesh.clone(),
                        material: materials
                            .get(&group.material)
                            .context("capture source material is absent")?
                            .clone(),
                        pose: Transform::default(),
                    });
                }
                ensure!(!parts.is_empty(), "capture arena member {member} is absent");
                parts
            }
            CaptureSelection::Actor(entity) => {
                actor::sample(entity, &self.actors, &self.parts, meshes, materials)?
            }
            CaptureSelection::History(_) => bail!("history capture reached geometry sampling"),
        };
        Ok(CaptureBirth {
            recipe,
            content: CaptureContent::Geometry { parts, view, clear },
        })
    }

    /// Registers a frozen source and publishes its image for later receiver births.
    ///
    /// Rendering stays active until visual drainage so delayed GPU pipeline
    /// creation cannot leave a snapshot permanently empty. Call after batch
    /// sampling; receivers in a later fixed batch can observe the image binding.
    pub(crate) fn spawn(
        &mut self,
        commands: &mut Commands,
        materials: &mut Assets<ModelMaterial>,
        root: Entity,
        owner: Entity,
        recipient: Option<usize>,
        birth: CaptureBirth,
    ) -> Result<()> {
        let layer = if matches!(birth.content, CaptureContent::Geometry { .. }) {
            Some(
                (CAPTURE_FIRST_LAYER..CAPTURE_FIRST_LAYER + MAX_SOURCES)
                    .find(|layer| !self.layers.used.values().any(|used| used == layer))
                    .context("effect capture source capacity is exhausted")?,
            )
        } else {
            None
        };
        let mut bindings = self
            .bindings
            .get_mut(owner)
            .context("effect capture binding storage is absent")?;
        let mut target = Image::new_target_texture(
            birth.recipe.size.x,
            birth.recipe.size.y,
            TextureFormat::Rgba8UnormSrgb,
            None,
        );
        // Source image inspection reads GPU pixels from this target.
        target.texture_descriptor.usage |= TextureUsages::COPY_SRC;
        let image = self.images.add(target);
        let source = commands
            .spawn((
                EffectResource,
                Transform::default(),
                Visibility::Inherited,
                ChildOf(owner),
            ))
            .id();
        let (driver, center) = match birth.content {
            CaptureContent::History {
                source: history,
                origin,
            } => {
                let copy = HistoryCopy {
                    source: history.clone(),
                    target: image.clone(),
                    origin,
                    size: birth.recipe.size,
                };
                (
                    CaptureDriver::History {
                        image: history,
                        pending: Some(copy),
                    },
                    Some(origin.as_vec2() + birth.recipe.size.as_vec2() * 0.5),
                )
            }
            CaptureContent::Geometry { parts, view, clear } => {
                let layer = layer.context("geometry capture layer is absent")?;
                // Snapshot layers extend beyond the inline layer bitset.
                let visibility_layers = RenderLayers::from_layers(&[layer]);
                let camera = commands
                    .spawn((
                        CaptureCamera,
                        Camera3d::default(),
                        Camera {
                            order: SceneLayer::BattleBackground.order() - 1,
                            clear_color: ClearColorConfig::Custom(clear),
                            sub_camera_view: view.sub_view,
                            ..default()
                        },
                        RenderTarget::Image(image.clone().into()),
                        view.projection,
                        view.pose,
                        visibility_layers.clone(),
                        display_compositing(),
                        Tonemapping::Linear,
                        ChildOf(source),
                    ))
                    .id();
                for part in parts {
                    commands.spawn((
                        Mesh3d(part.mesh),
                        MeshMaterial3d(materials.add(part.material)),
                        part.pose,
                        visibility_layers.clone(),
                        NoFrustumCulling,
                        ChildOf(source),
                    ));
                }
                self.layers.used.insert(source, layer);
                (
                    CaptureDriver::Camera(camera),
                    view.sub_view
                        .map(|sub_view| sub_view.offset + sub_view.size.as_vec2() * 0.5),
                )
            }
        };
        commands.entity(source).insert(CaptureSource {
            root,
            owner,
            driver,
            image: image.clone(),
            age: 0,
            ticks: birth.recipe.ticks,
        });
        bindings.images.insert(
            (recipient, birth.recipe.slot),
            CaptureImage {
                texture: EffectTexture {
                    image,
                    size: birth.recipe.size,
                },
                center,
            },
        );
        Ok(())
    }
}

/// Retires source resources before births and propagates fatal capture failures.
///
/// Run before effect fault handling in the fixed schedule. Visual drainage and
/// owner cancellation release sources even during pause. Eligible updates consume
/// the rendering cap; a missing source or target aborts the owning effect. A
/// source that passes its cap before its owner drains ends and marks the owner
/// [`EffectOverdue`], so the deadline force-completes the effect.
pub(crate) fn advance(
    mut commands: Commands,
    mut layers: ResMut<CaptureLayers>,
    images: Res<Assets<Image>>,
    roots: Query<(Option<&TimerHolds>, Option<&PlaybackFault>)>,
    owners: Query<Option<&EffectVisualsDrained>>,
    cameras: Query<&RenderTarget, With<Camera>>,
    mut sources: Query<(Entity, &mut CaptureSource)>,
) {
    layers.used.retain(|entity, _| sources.contains(*entity));
    for (entity, mut source) in &mut sources {
        let owner = owners.get(source.owner);
        let root = roots.get(source.root);
        if owner.is_err() || owner.is_ok_and(|drained| drained.is_some()) || root.is_err() {
            commands.entity(entity).despawn();
            layers.used.remove(&entity);
            continue;
        }
        let source_exists = match &source.driver {
            CaptureDriver::Camera(camera) => cameras.get(*camera).is_ok_and(|target| {
                matches!(target, RenderTarget::Image(image) if image.handle == source.image)
            }),
            CaptureDriver::History { image, .. } => images.get(image).is_some(),
        };
        // Births run later in the battle frame than this system, so the first
        // visit is the next battle frame boundary. The render after it reads the
        // stage image of the last render before the boundary, which presents
        // the birth battle frame. Pause does not delay the copy, because a
        // paused stage keeps presenting the same battle frame.
        if let CaptureDriver::History { pending, .. } = &mut source.driver {
            if let Some(copy) = pending.take() {
                commands.entity(entity).insert(copy);
            }
        }
        let failure = if !source_exists || images.get(&source.image).is_none() {
            Some("effect capture camera or image is absent")
        } else {
            if root.is_ok_and(|(holds, fault)| {
                fault.is_none() && !holds.is_some_and(|holds| holds.paused)
            }) {
                source.age = source.age.saturating_add(1);
            }
            // Visual drainage latches later in the fixed pass than this check. The
            // frame that reaches the cap still lets the owner return and drain, so
            // a cap equal to the return age releases the source without failure.
            if source.age > source.ticks {
                warn!("Battle capture outlived its rendering cap before visual drainage; forcing its effect to complete");
                commands.entity(source.owner).insert(EffectOverdue);
                commands.entity(entity).despawn();
                layers.used.remove(&entity);
                continue;
            }
            None
        };
        if let Some(description) = failure {
            error!("Battle capture aborted: {description}");
            commands.entity(source.owner).insert(PresentationFault {
                description: description.to_owned(),
            });
            commands.entity(entity).despawn();
            layers.used.remove(&entity);
        }
    }
}
