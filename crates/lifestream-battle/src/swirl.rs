//! Plays the battle swirl between a field or world encounter and battle acceptance.
//!
//! Encounter forwarding starts [`BattleSwirl`]. The swirl captures the
//! [`GameArea`] of the window and draws the capture each 60 Hz call as a turned
//! and zoomed 10 by 8 quad grid. The grid covers the visible part of the
//! interface frame, so it keeps the place and size of the source scene. The screen is not cleared between calls: every
//! grid draw blends at alpha `0x40 / 0xff` (about 25 %) over the preceding
//! screen, so earlier poses stay visible and smear into a trail. Black capture
//! pixels are transparent while the grid turns. After the last update the swirl
//! forwards the encounter to battle preparation and holds a black screen until
//! the frame after battle acceptance, or until the encounter fails. The battle
//! scene is built in [`Last`] of the acceptance frame, after the entry wipe's
//! draw in [`Update`] has run, so the wipe draws its first bands in the next
//! frame. The acceptance frame stays black, and the first visible battle frame
//! shows the wipe.
//!
//! The caller of [`start`] pushes the battle scene, so the source stops at
//! once. The swirl holds the source scene's cameras with
//! [`SceneCameraHold`] at the start, so they draw until the capture arrives,
//! and releases them when it arrives: no source frame can show between the
//! swirl and the first battle frame. The battle return or a failed encounter
//! pops the battle scene, and the source cameras draw again. A failure before
//! the capture also releases the hold.
//!
//! # Timeline
//!
//! The swirl advances two calls per 30 Hz fixed tick after the capture arrives,
//! so its 82 calls last 41 ticks (about 1.37 s). The original runs one call per
//! presented frame without a frame limiter, which is 60 Hz on a 60 Hz display.
//!
//! | Call | Behavior |
//! | --- | --- |
//! | 0..=2 | Draws the capture with zoom `0x1040` and no turn; black pixels draw. |
//! | 3 | Plays sound `0x2b` and runs update 1. |
//! | 3..=80 | Runs updates 1..=78: each update draws the preceding turn and zoom, then turns by `-(3 * update / 4 + 5)` angle units and adds the zoom speed to the zoom. The zoom speed starts at 4 and grows by `update / 10 + 8`. From update 47 the brightness falls by 4 from `0x80`. Black pixels are transparent. |
//! | 81 | Runs update 79, which forwards the encounter and shows black. |
//!
//! Angles use `4096` units per turn. Zoom is Q12 with the initial value
//! `0x1040`, so `0x1040 / 0x1000 = 1.015625`. The image turns and zooms around
//! logical pixel `(185, 145)` from the top-left: the screen center plus 25
//! pixels on each axis.
//!
//! # Screen feedback
//!
//! Two window-sized target images hold the screen. Each rendered frame with
//! pending calls draws the latest screen image opaque into the other target and
//! then the grid of every pending call in call order, so each call blends over
//! the result of the preceding call. The UI layer shows the latest screen image.
//! The screen image starts as the capture.
//!
//! Each grid draw blends over the screen of the preceding call. On a
//! double-buffered display the original draws over the back buffer, whose age
//! depends on the presentation backend and is not defined by the game; Lifestream
//! uses the preceding call's screen.

use crate::arena::wipe::EntryWipe;
use lifestream_fixed::{Angle, Q12};

use crate::state::{BattleSession, EncounterFailed, EncounterRequest};
use lifestream_app::game::encounter::EncounterRules;
use lifestream_media::audio::{PlaySound, SoundEffect};
use lifestream_render::layer::{display_compositing, UiPlane};
use lifestream_ui::{
    camera::{GameArea, UiFrame, UI_HEIGHT, UI_WIDTH},
    color::UiColorMaterial,
};

use bevy::{
    asset::RenderAssetUsages,
    camera::{visibility::RenderLayers, RenderTarget, ScalingMode},
    core_pipeline::tonemapping::Tonemapping,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
    render::{
        render_resource::{Extent3d, TextureDimension, TextureFormat, TextureUsages},
        view::screenshot::{Screenshot, ScreenshotCaptured},
    },
    sprite_render::{AlphaMode2d, MeshMaterial2d},
};
use lifestream_app::scene::{Scene, SceneCameraHold, SceneRequest};
use lifestream_types::{SoundChannel, SoundPan};
use log::{info, warn};
use std::mem;

/// Calls per 30 Hz fixed tick; the swirl runs at 60 Hz.
const CALLS_PER_TICK: u8 = 2;

/// Grid quads per row.
const COLUMNS: u32 = 10;

/// Grid quad rows.
const ROWS: u32 = 8;

/// Edge length of a grid quad in logical pixels of the 320 by 240 frame.
///
/// A larger visible area stretches the quads by its size over the frame size.
const CELL: f32 = 32.0;

/// Width of each captured screen half in logical pixels; the grid samples
/// columns 0..=4 from the left half and 5..=9 from the right half.
const HALF_WIDTH: f32 = 160.0;

/// Turn and zoom center in logical pixels from the top-left corner.
const PIVOT: Vec2 = Vec2::new(UI_WIDTH / 2.0 + 25.0, UI_HEIGHT / 2.0 + 25.0);

/// Calls that draw the capture before the first update.
const STILL_CALLS: u32 = 3;

/// Update after which the brightness starts to fall.
const FADE_AFTER: u32 = 46;

/// Update after which the swirl forwards the encounter.
const LAST_UPDATE: u32 = 78;

/// Initial Q12 zoom, `0x1040 / 0x1000 = 1.015625`.
const INITIAL_ZOOM: i32 = 0x1040;

/// Initial zoom speed in Q12 units per update.
const INITIAL_ZOOM_SPEED: i32 = 4;

/// Initial brightness byte.
const FULL_BRIGHTNESS: i32 = 0x80;

/// Grid draw alpha, `0x40 / 0xff`.
const GRID_ALPHA: f32 = 64.0 / 255.0;

/// Swirl sound effect.
const SWIRL_SOUND: u16 = 0x2b;

/// Depth of the swirl in the UI pass, above the menu overlay fade at `500`.
const SWIRL_Z: f32 = 600.0;

/// Selects the swirl's current stage.
enum SwirlPhase {
    /// Waits for the window capture.
    Capturing,
    /// Draws the grid; `call` counts calls since the capture arrived.
    Playing {
        /// Calls since the capture arrived, at 60 Hz.
        call: u32,
    },
    /// Shows black until the battle session is accepted or the encounter fails.
    Holding,
}

/// Turn, zoom and brightness of the swirl grid at an update.
#[derive(Clone, Copy, Default)]
struct SwirlPose {
    /// Turn in `4096` units per full turn; decreasing values turn counterclockwise on screen.
    angle: i32,
    /// Q12 zoom.
    zoom: i32,
    /// Brightness byte where `0x80` and above leave the capture unchanged.
    brightness: i32,
}

/// Grid draw of a call that waits for the next rendered frame.
struct SwirlDraw {
    /// Pose drawn by the call.
    pose: SwirlPose,
    /// Whether black capture pixels are transparent; set for update calls.
    keyed: bool,
}

/// Grid entity with its own mesh and material for a draw within a frame.
struct GridSlot {
    /// Grid entity on [`UiPlane::SwirlFeedback`].
    entity: Entity,
    /// Grid mesh rewritten for the draw.
    mesh: Handle<Mesh>,
    /// Grid material that carries the capture, brightness and alpha.
    material: Handle<UiColorMaterial>,
}

/// Images and entities of the screen feedback, created when the capture arrives.
struct Feedback {
    /// Capture with every pixel opaque.
    plain: Handle<Image>,
    /// Capture where black pixels have zero alpha.
    keyed: Handle<Image>,
    /// Render targets that alternate as the screen image.
    targets: [Handle<Image>; 2],
    /// Target that the next frame with pending draws renders into.
    next_target: usize,
    /// Camera that renders the feedback layer into a target.
    camera: Entity,
    /// Opaque quad that copies the latest screen image into the target.
    base_material: Handle<UiColorMaterial>,
    /// Grid entities; the first `n` draw the `n` pending calls of a frame.
    grids: Vec<GridSlot>,
    /// Visible interface frame at the capture, which the grid covers.
    frame: UiFrame,
}

/// Owns the swirl from encounter forwarding until battle acceptance or failure.
///
/// [`start`] inserts it and freezes the source. [`advance`] owns the timeline
/// and queues a grid draw per call; [`present`] renders the queued draws
/// into the screen image once per rendered frame. [`finish`] removes it. Battle
/// acceptance reads [`Self::source`] to accept the frozen source.
#[derive(Resource)]
pub struct BattleSwirl {
    /// Scene that requested the encounter and stays frozen during the swirl.
    pub source: Scene,
    /// Encounter forwarded to battle preparation after the last update.
    encounter: Option<(u16, EncounterRules)>,
    /// Current stage.
    phase: SwirlPhase,
    /// Zoom speed in Q12 units per update.
    zoom_speed: i32,
    /// Pose that the next update draws.
    next: SwirlPose,
    /// Grid draws of calls since the last rendered frame, in call order.
    draws: Vec<SwirlDraw>,
    /// Screen feedback; absent until the capture arrives.
    feedback: Option<Feedback>,
    /// Overlay root holding the screen display and the feedback entities.
    root: Entity,
    /// UI material that shows the latest screen image, or black while holding.
    display: Handle<UiColorMaterial>,
}

/// Spawns the swirl overlay for an encounter and requests the window capture.
///
/// Holds the source scene's cameras with [`SceneCameraHold`], so they draw
/// until the capture arrives. The caller inserts the returned resource and
/// pushes the battle scene with [`SceneRequest::Push`].
pub fn start(
    commands: &mut Commands,
    materials: &mut Assets<UiColorMaterial>,
    source: Scene,
    formation: u16,
    rules: EncounterRules,
) -> BattleSwirl {
    commands.insert_resource(SceneCameraHold(source.clone()));
    let display = materials.add(UiColorMaterial {
        color: Color::BLACK,
        alpha_mode: AlphaMode2d::Opaque,
        ..default()
    });
    let layer = RenderLayers::layer(UiPlane::Global.id());
    let root = commands
        .spawn((
            Transform::from_xyz(0.0, 0.0, SWIRL_Z),
            // The overlay stays hidden until the capture arrives, so the capture shows the source.
            Visibility::Hidden,
            layer,
        ))
        .id();
    commands
        .spawn(Screenshot::primary_window())
        .observe(captured);
    BattleSwirl {
        source,
        encounter: Some((formation, rules)),
        phase: SwirlPhase::Capturing,
        zoom_speed: INITIAL_ZOOM_SPEED,
        next: SwirlPose {
            angle: 0,
            zoom: INITIAL_ZOOM,
            brightness: FULL_BRIGHTNESS,
        },
        draws: Vec::new(),
        feedback: None,
        root,
        display,
    }
}

/// Returns the part of an RGBA8 window capture that `area` covers.
///
/// Returns the whole capture when the area has no size or leaves the capture.
fn crop(capture: Image, area: &GameArea) -> Image {
    let size = capture.size();
    let end = area.position + area.size;
    if area.size == size || area.size.min_element() == 0 || end.cmpgt(size).any() {
        return capture;
    }
    let Some(data) = &capture.data else {
        return capture;
    };
    let bytes = |pixels: u32| pixels as usize * 4;
    let cropped = data
        .chunks_exact(bytes(size.x))
        .skip(area.position.y as usize)
        .take(area.size.y as usize)
        .filter_map(|row| row.get(bytes(area.position.x)..bytes(end.x)))
        .flatten()
        .cloned()
        .collect();
    Image::new(
        Extent3d {
            width: area.size.x,
            height: area.size.y,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        cropped,
        TextureFormat::Rgba8UnormSrgb,
        capture.asset_usage,
    )
}

/// Stores the window capture, creates the screen feedback, shows the overlay and
/// releases the source scene cameras.
///
/// A capture in a format without an RGBA8 conversion leaves the screen black;
/// the timeline still runs and forwards the encounter.
fn captured(
    event: On<ScreenshotCaptured>,
    swirl: Option<ResMut<BattleSwirl>>,
    area: Res<GameArea>,
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<UiColorMaterial>>,
    mut visibilities: Query<&mut Visibility>,
) {
    let Some(mut swirl) = swirl else {
        return;
    };
    if !matches!(swirl.phase, SwirlPhase::Capturing) {
        return;
    }
    swirl.phase = SwirlPhase::Playing { call: 0 };
    if let Ok(mut visibility) = visibilities.get_mut(swirl.root) {
        *visibility = Visibility::Visible;
    }
    // The opaque overlay covers the window from this frame on, so the source
    // stops drawing in the same frame.
    commands.remove_resource::<SceneCameraHold>();
    let Some(frame) =
        UiFrame::new(area.logical_size()).or_else(|| UiFrame::new(Vec2::new(UI_WIDTH, UI_HEIGHT)))
    else {
        return;
    };
    // The global plane stretches the interface frame over the whole area.
    commands.spawn((
        Mesh2d(meshes.add(Rectangle::new(UI_WIDTH, UI_HEIGHT))),
        MeshMaterial2d(swirl.display.clone()),
        Transform::from_xyz(UI_WIDTH / 2.0, UI_HEIGHT / 2.0, 0.0),
        RenderLayers::layer(UiPlane::Global.id()),
        ChildOf(swirl.root),
    ));
    let Some(plain) = event.image.convert(TextureFormat::Rgba8UnormSrgb) else {
        warn!(
            "Battle swirl cannot convert the window capture format {:?}",
            event.image.texture_descriptor.format
        );
        return;
    };
    let mut plain = crop(plain, &area);
    plain.asset_usage = RenderAssetUsages::RENDER_WORLD;
    let mut keyed = plain.clone();
    if let Some(data) = &mut keyed.data {
        // Black pixels become transparent while the grid turns.
        for pixel in data.chunks_exact_mut(4) {
            if pixel[..3] == [0, 0, 0] {
                pixel[3] = 0;
            }
        }
    }
    let size = plain.size();
    let targets = [(); 2].map(|()| {
        let mut target =
            Image::new_target_texture(size.x, size.y, TextureFormat::Rgba8UnormSrgb, None);
        target.texture_descriptor.usage |= TextureUsages::TEXTURE_BINDING;
        images.add(target)
    });
    let plain = images.add(plain);
    let keyed = images.add(keyed);
    if let Some(mut display) = materials.get_mut(&swirl.display) {
        display.texture = Some(plain.clone());
        display.color = Color::WHITE;
    }
    let layer = RenderLayers::layer(UiPlane::SwirlFeedback.id());
    let quad = meshes.add(Rectangle::from_size(frame.size));
    let center = Vec2::new(frame.left(), frame.bottom_shift()) + frame.size / 2.0;
    let camera = commands
        .spawn((
            Camera2d,
            Camera {
                // The feedback renders before the UI camera shows its result.
                order: UiPlane::SwirlFeedback.order(),
                is_active: false,
                clear_color: ClearColorConfig::Custom(Color::BLACK),
                ..default()
            },
            RenderTarget::Image(targets[0].clone().into()),
            Projection::Orthographic(OrthographicProjection {
                scaling_mode: ScalingMode::Fixed {
                    width: frame.size.x,
                    height: frame.size.y,
                },
                ..OrthographicProjection::default_2d()
            }),
            Transform::from_translation(center.extend(0.0)),
            display_compositing(),
            Tonemapping::Linear,
            layer.clone(),
            ChildOf(swirl.root),
        ))
        .id();
    let base_material = materials.add(UiColorMaterial {
        texture: Some(plain.clone()),
        alpha_mode: AlphaMode2d::Opaque,
        ..default()
    });
    commands.spawn((
        Mesh2d(quad),
        MeshMaterial2d(base_material.clone()),
        Transform::from_translation(center.extend(0.0)),
        layer,
        ChildOf(swirl.root),
    ));
    info!("Battle swirl captured the window");
    swirl.feedback = Some(Feedback {
        plain,
        keyed,
        targets,
        next_target: 0,
        camera,
        base_material,
        grids: Vec::new(),
        frame,
    });
}

/// Advances the swirl timeline by [`CALLS_PER_TICK`] calls per fixed tick and queues each call's grid draw.
///
/// The last update forwards the stored encounter to battle preparation. Calls
/// before the capture arrives do nothing.
pub(crate) fn advance(
    swirl: Option<ResMut<BattleSwirl>>,
    mut encounters: MessageWriter<EncounterRequest>,
    mut sounds: MessageWriter<PlaySound>,
) {
    let Some(mut swirl) = swirl else {
        return;
    };
    for _ in 0..CALLS_PER_TICK {
        let SwirlPhase::Playing { call } = swirl.phase else {
            return;
        };
        if call < STILL_CALLS {
            let pose = swirl.next;
            swirl.draws.push(SwirlDraw { pose, keyed: false });
            swirl.phase = SwirlPhase::Playing { call: call + 1 };
            continue;
        }
        if call == STILL_CALLS {
            sounds.write(PlaySound {
                sound_id: SoundEffect::Id(SWIRL_SOUND),
                channel: SoundChannel::System,
                pan: SoundPan::center(),
            });
        }
        // Updates count from one at the fourth call.
        let update = call - STILL_CALLS + 1;
        let mut pose = swirl.next;
        if update > FADE_AFTER {
            pose.brightness = if pose.brightness < 0 {
                0
            } else {
                pose.brightness - 4
            };
        }
        if update > LAST_UPDATE {
            if let Some((formation, rules)) = swirl.encounter.take() {
                info!("Battle swirl forwards formation {formation}");
                encounters.write(EncounterRequest {
                    source: swirl.source.clone(),
                    formation,
                    rules,
                });
            }
            // The last update clears the screen to black after its draw.
            swirl.phase = SwirlPhase::Holding;
            swirl.draws.clear();
            return;
        }
        swirl.draws.push(SwirlDraw { pose, keyed: true });
        // The update draws the preceding turn and zoom, then advances them. The
        // original truncates `update * 0.75 + 5` and `update * 0.1 + 8`; both are
        // positive, so integer division gives the same values.
        let update = i32::try_from(update).unwrap_or(i32::MAX);
        pose.angle -= 3 * update / 4 + 5;
        let speed = swirl.zoom_speed;
        swirl.zoom_speed += update / 10 + 8;
        pose.zoom += speed;
        swirl.next = pose;
        swirl.phase = SwirlPhase::Playing { call: call + 1 };
    }
}

/// Renders the grid draws queued since the last frame into the screen image.
///
/// Runs in `Update` after the fixed ticks of the frame. Frames without queued
/// draws keep the screen image and leave the feedback camera inactive. While
/// holding, the display shows black. Logical pixel coordinates map to UI space
/// with Y up.
pub(crate) fn present(
    mut commands: Commands,
    swirl: Option<ResMut<BattleSwirl>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<UiColorMaterial>>,
    mut cameras: Query<&mut Camera>,
    mut visibilities: Query<&mut Visibility>,
) {
    let Some(mut swirl) = swirl else {
        return;
    };
    let swirl = &mut *swirl;
    let holding = matches!(swirl.phase, SwirlPhase::Holding);
    if holding {
        if let Some(mut display) = materials.get_mut(&swirl.display) {
            if display.texture.is_some() {
                display.texture = None;
                display.color = Color::BLACK;
            }
        }
    }
    let Some(feedback) = &mut swirl.feedback else {
        return;
    };
    let draws = mem::take(&mut swirl.draws);
    if let Ok(mut camera) = cameras.get_mut(feedback.camera) {
        camera.is_active = !draws.is_empty() && !holding;
    }
    for (index, slot) in feedback.grids.iter().enumerate() {
        if let Ok(mut visibility) = visibilities.get_mut(slot.entity) {
            *visibility = if index < draws.len() {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            };
        }
    }
    if draws.is_empty() || holding {
        return;
    }
    let layer = RenderLayers::layer(UiPlane::SwirlFeedback.id());
    while feedback.grids.len() < draws.len() {
        let mesh = meshes.add(grid_mesh(&feedback.frame));
        let material = materials.add(UiColorMaterial::default());
        // Later draws sit nearer to the camera, so they blend over earlier draws.
        let depth = feedback.grids.len() as f32 + 1.0;
        let entity = commands
            .spawn((
                Mesh2d(mesh.clone()),
                MeshMaterial2d(material.clone()),
                Transform::from_xyz(0.0, 0.0, depth),
                layer.clone(),
                ChildOf(swirl.root),
            ))
            .id();
        feedback.grids.push(GridSlot {
            entity,
            mesh,
            material,
        });
    }
    for (draw, slot) in draws.iter().zip(&feedback.grids) {
        if let Some(mut mesh) = meshes.get_mut(&slot.mesh) {
            mesh.insert_attribute(
                Mesh::ATTRIBUTE_POSITION,
                grid_positions(&draw.pose, &feedback.frame),
            );
        }
        // Textured quads modulate by `min(2 * byte, 0xff) / 0xff`, so `0x80` and
        // above leave the capture unchanged. The byte wraps like the original
        // write of the low byte.
        let byte = draw.pose.brightness.rem_euclid(0x100);
        let modulation = (2 * byte).min(0xff) as f32 / 255.0;
        if let Some(mut material) = materials.get_mut(&slot.material) {
            material.texture = Some(if draw.keyed {
                feedback.keyed.clone()
            } else {
                feedback.plain.clone()
            });
            material.color = Color::srgba(modulation, modulation, modulation, GRID_ALPHA);
        }
    }
    let target = feedback.targets[feedback.next_target].clone();
    let latest = materials
        .get(&swirl.display)
        .and_then(|display| display.texture.clone());
    if let Some(mut base) = materials.get_mut(&feedback.base_material) {
        base.texture = latest;
    }
    commands
        .entity(feedback.camera)
        .insert(RenderTarget::Image(target.clone().into()));
    if let Some(mut display) = materials.get_mut(&swirl.display) {
        display.texture = Some(target);
    }
    feedback.next_target = 1 - feedback.next_target;
}

/// Removes the swirl once the first battle frame has run, or at encounter failure.
///
/// The screen stays black until the entry wipe has started, so the battle shows
/// first with its opening camera and wipe step 0, never the scene's initial
/// view. A failure without a session pops the battle scene with
/// [`SceneRequest::Pop`], so the source resumes.
pub(crate) fn finish(
    mut commands: Commands,
    swirl: Option<Res<BattleSwirl>>,
    session: Option<Res<BattleSession>>,
    mut failures: MessageReader<EncounterFailed>,
    mut images: ResMut<Assets<Image>>,
    wipes: Query<&EntryWipe>,
    mut scenes: MessageWriter<SceneRequest>,
) {
    let failed = failures.read().count() > 0;
    let Some(swirl) = swirl else {
        return;
    };
    let shown = session.as_ref().is_some_and(|session| !session.is_added());
    let entered = wipes.iter().any(|wipe| wipe.started);
    if !failed && !(shown && entered && matches!(swirl.phase, SwirlPhase::Holding)) {
        return;
    }
    if let Some(feedback) = &swirl.feedback {
        images.remove(&feedback.plain);
        images.remove(&feedback.keyed);
        for target in &feedback.targets {
            images.remove(target);
        }
    }
    commands.entity(swirl.root).despawn();
    commands.remove_resource::<BattleSwirl>();
    commands.remove_resource::<SceneCameraHold>();
    if session.is_none() {
        scenes.write(SceneRequest::Pop);
    }
}

/// Lists the grid points over `frame` in frame coordinates with Y down, row by row.
fn grid_points(frame: &UiFrame) -> impl Iterator<Item = Vec2> {
    let origin = Vec2::new(frame.left(), frame.top);
    let cell = frame.size / Vec2::new(UI_WIDTH, UI_HEIGHT) * CELL;
    (0..=ROWS).flat_map(move |row| {
        (0..=COLUMNS).map(move |column| origin + cell * Vec2::new(column as f32, row as f32))
    })
}

/// Returns the four corners of every quad for a pose, in UI space with Y up.
///
/// Quads list their corners as top-left, top-right, bottom-left and
/// bottom-right, row by row.
fn grid_positions(pose: &SwirlPose, frame: &UiFrame) -> Vec<[f32; 3]> {
    let angle = Angle(pose.angle).radians();
    let zoom = Q12(pose.zoom).to_f32();
    let (sin, cos) = angle.sin_cos();
    let points: Vec<[f32; 3]> = grid_points(frame)
        .map(|point| {
            let offset = (point - PIVOT) * zoom;
            // Screen Y points down, so a positive angle turns clockwise on screen.
            let turned = Vec2::new(
                cos * offset.x - sin * offset.y,
                sin * offset.x + cos * offset.y,
            ) + PIVOT;
            [turned.x, UI_HEIGHT - turned.y, 0.0]
        })
        .collect();
    let stride = (COLUMNS + 1) as usize;
    let mut positions = Vec::with_capacity((COLUMNS * ROWS * 4) as usize);
    for row in 0..ROWS as usize {
        for column in 0..COLUMNS as usize {
            let top = row * stride + column;
            let bottom = top + stride;
            for index in [top, top + 1, bottom, bottom + 1] {
                positions.push(points.get(index).cloned().unwrap_or_default());
            }
        }
    }
    positions
}

/// Builds the grid mesh with four corners per quad and capture UVs.
///
/// Each quad samples texels `u..=u + 31` and `v..=v + 31` of its 32-pixel cell
/// in one of the two 160-pixel capture halves; the first quad of the right
/// half starts at texel 1. The bottom row reaches past the 240-pixel capture
/// and samples its clamped bottom edge.
fn grid_mesh(frame: &UiFrame) -> Mesh {
    let mut uvs = Vec::with_capacity((COLUMNS * ROWS * 4) as usize);
    let mut indices = Vec::with_capacity((COLUMNS * ROWS * 6) as usize);
    for row in 0..ROWS {
        for column in 0..COLUMNS {
            let half = if column < 5 { 0.0 } else { HALF_WIDTH };
            let cell = (column % 5) as f32 * CELL;
            let left = half + cell + if column == 5 { 1.0 } else { 0.0 };
            let right = half + cell + CELL - 1.0;
            let top = row as f32 * CELL;
            let bottom = top + CELL - 1.0;
            for (u, v) in [(left, top), (right, top), (left, bottom), (right, bottom)] {
                uvs.push([u / UI_WIDTH, v / UI_HEIGHT]);
            }
            let first = (row * COLUMNS + column) * 4;
            indices.extend_from_slice(&[
                first,
                first + 2,
                first + 1,
                first + 1,
                first + 2,
                first + 3,
            ]);
        }
    }
    let positions = grid_positions(
        &SwirlPose {
            angle: 0,
            zoom: INITIAL_ZOOM,
            brightness: FULL_BRIGHTNESS,
        },
        frame,
    );
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD | RenderAssetUsages::MAIN_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
    .with_inserted_indices(Indices::U32(indices))
}
