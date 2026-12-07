//! Plays startup and ending movies over the credits frame.
//!
//! The player decodes a WebM movie of `movies/`, uploads each due frame into
//! three plane textures of a [`MovieMaterial`] quad and plays the movie audio.
//! A perspective camera on [`SceneLayer::CreditsMovie`] draws the quad; the
//! material places it at a screen rectangle. As with field movies, the movie
//! spans the 320 frame columns, keeps its aspect ratio and starts at frame
//! row 0, so a `640x448` movie covers rows `0..224`.
//!
//! While the movie audio plays, its position times the video; before the
//! audio starts the first frame holds, and without audio real time runs.

use lifestream_app::vfs::VFS;
use lifestream_media::{
    audio::{AudioCommandMessage, MovieAudioClip, MovieAudioClock, MovieAudioPlayback},
    movie::{MovieDecoder, MovieMaterial, MovieYuv420Dimensions},
};
use lifestream_render::layer::{display_compositing, SceneLayer};
use lifestream_ui::camera::{GameArea, UiFrame, UI_WIDTH};

use anyhow::{bail, Result};
use bevy::{
    asset::RenderAssetUsages,
    camera::visibility::{NoFrustumCulling, RenderLayers},
    image::ImageSampler,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};
use lifestream_app::scene::{Scene, SceneCamera};
use lifestream_types::movie_path;
use log::warn;
use std::{sync::Arc, time::Duration};

/// Limited-range BT.601 luma byte for black.
const BLACK_LUMA: u8 = 16;
/// Limited-range BT.601 chroma byte for neutral colour.
const NEUTRAL_CHROMA: u8 = 128;
/// Distance of the movie quad in front of the movie camera; the material
/// only needs a depth inside the clip range.
const QUAD_DEPTH: f32 = 1.0;

/// Marks the camera and the quad of a movie.
#[derive(Component)]
pub(crate) struct CreditsMovieEntity;

/// Marks the movie quad, whose material [`place`] positions.
#[derive(Component)]
pub(crate) struct CreditsMovieQuad {
    /// Movie height in frame rows for a movie that spans 320 frame columns.
    frame_height: f32,
}

/// A movie that plays until its video ends.
pub(crate) struct CreditsMovie {
    /// Movie file name for log messages.
    name: &'static str,
    /// Video decoder.
    decoder: MovieDecoder,
    /// Plane sizes that every decoded frame must match.
    dimensions: MovieYuv420Dimensions,
    /// Luma, chroma-blue and chroma-red plane textures of the quad.
    planes: [Handle<Image>; 3],
    /// Material that draws the planes.
    material: Handle<MovieMaterial>,
    /// Whether the movie has audio that times the video.
    timed_by_audio: bool,
    /// Playback time since the start in seconds, driven by movie audio or elapsed frame time.
    elapsed: Duration,
    /// Displayed video frame number, counted from zero, consumed by the title reveal.
    frame: u16,
    /// Video-frame position between the displayed frame and its next frame, driven by playback time.
    pub(crate) fractional_frame: f32,
    /// Presentation time of the displayed frame in seconds since playback started.
    frame_time: Duration,
    /// Whether this player ended because a video packet failed to decode; attract exits on failure.
    pub(crate) failed: bool,
}

impl CreditsMovie {
    /// Opens the movie file `name`, spawns its camera and quad and starts its audio.
    ///
    /// The camera draws while `scene` is the active scene.
    pub fn start(
        name: &'static str,
        scene: Scene,
        vfs: &VFS,
        commands: &mut Commands,
        images: &mut Assets<Image>,
        materials: &mut Assets<MovieMaterial>,
        meshes: &mut Assets<Mesh>,
        audio: &mut MessageWriter<AudioCommandMessage>,
    ) -> Result<Self> {
        let path = movie_path(name);
        if !vfs.file_exists(&path) {
            bail!("{path} is not part of the game data");
        }
        let bytes = Arc::<[u8]>::from(vfs.get(&path)?);
        let decoder = MovieDecoder::open(bytes.clone(), &path)?;
        let dimensions = MovieYuv420Dimensions::new(
            decoder.metadata.video.width,
            decoder.metadata.video.height,
        )?;
        let planes = [
            images.add(plane_image(
                dimensions.width,
                dimensions.height,
                dimensions.y_byte_len,
                BLACK_LUMA,
            )),
            images.add(plane_image(
                dimensions.chroma_width,
                dimensions.chroma_height,
                dimensions.chroma_byte_len,
                NEUTRAL_CHROMA,
            )),
            images.add(plane_image(
                dimensions.chroma_width,
                dimensions.chroma_height,
                dimensions.chroma_byte_len,
                NEUTRAL_CHROMA,
            )),
        ];
        let [y, u, v] = planes.clone();
        let material = materials.add(MovieMaterial::new(y, u, v));
        let layer = RenderLayers::layer(SceneLayer::CreditsMovie.id());
        commands.spawn((
            CreditsMovieEntity,
            Camera3d::default(),
            SceneCamera { scene, ready: true },
            Camera {
                order: SceneLayer::CreditsMovie.order(),
                clear_color: ClearColorConfig::None,
                ..default()
            },
            layer.clone(),
            display_compositing(),
        ));
        commands.spawn((
            CreditsMovieEntity,
            CreditsMovieQuad {
                frame_height: UI_WIDTH * dimensions.height as f32 / dimensions.width.max(1) as f32,
            },
            Mesh3d(meshes.add(unit_quad())),
            MeshMaterial3d(material.clone()),
            NoFrustumCulling,
            Transform::from_xyz(0.0, 0.0, -QUAD_DEPTH),
            layer,
        ));
        let timed_by_audio = match MovieAudioClip::from_webm(bytes, MovieAudioPlayback::Once) {
            Ok(Some(clip)) => {
                audio.write(AudioCommandMessage::PlayMovieAudio { clip });
                true
            }
            Ok(None) => false,
            Err(error) => {
                warn!("Movie audio of {name} does not open: {error:#}");
                false
            }
        };
        Ok(Self {
            name,
            decoder,
            dimensions,
            planes,
            material,
            timed_by_audio,
            elapsed: Duration::ZERO,
            frame: 0,
            fractional_frame: 0.0,
            frame_time: Duration::ZERO,
            failed: false,
        })
    }

    /// Advances playback by `delta` and uploads the frame that is due.
    ///
    /// Returns `true` when the video has ended or fails to decode.
    pub fn advance(
        &mut self,
        delta: Duration,
        clock: &MovieAudioClock,
        images: &mut Assets<Image>,
        materials: &mut Assets<MovieMaterial>,
    ) -> bool {
        self.elapsed = match (self.timed_by_audio, clock) {
            (true, MovieAudioClock::Starting) => self.elapsed,
            (true, MovieAudioClock::Playing { position }) => self.elapsed.max(*position),
            _ => self.elapsed.saturating_add(delta),
        };
        let frame = match self.decoder.decode_due_frame(self.elapsed) {
            Ok(frame) => frame,
            Err(error) => {
                self.failed = true;
                warn!("Movie {} stops after a decode error: {error:#}", self.name);
                return true;
            }
        };
        if let Some(frame) = frame {
            let planes = frame.planes;
            if planes.dimensions != self.dimensions {
                warn!("Movie {} frame has other plane sizes; skipped", self.name);
                return self.decoder.is_finished();
            }
            self.frame = frame.number;
            self.frame_time = frame.presentation_time;
            for (handle, data) in self.planes.iter().zip([planes.y, planes.u, planes.v]) {
                if let Some(mut image) = images.get_mut(handle) {
                    image.data = Some(data);
                }
            }
            // Touching the material makes the renderer pick up the new planes.
            let _ = materials.get_mut(&self.material);
        }
        let fraction = self
            .decoder
            .metadata
            .video
            .frame_duration
            .filter(|duration| !duration.is_zero())
            .map_or(0.0, |duration| {
                (self.elapsed.saturating_sub(self.frame_time).as_secs_f32()
                    / duration.as_secs_f32())
                .clamp(0.0, 1.0)
            });
        self.fractional_frame = f32::from(self.frame) + fraction;
        self.decoder.is_finished()
    }
}

/// Places every movie quad at its rectangle of the credits frame.
///
/// Runs in [`PostUpdate`] after the camera updates, so window resizes apply
/// in the frame they happen.
pub(crate) fn place(
    area: Res<GameArea>,
    quads: Query<(&CreditsMovieQuad, &MeshMaterial3d<MovieMaterial>)>,
    mut materials: ResMut<Assets<MovieMaterial>>,
) {
    // The movie camera draws inside the game area, so its coordinates span that area.
    let size = area.size.as_vec2();
    let Some(frame) = UiFrame::new(size) else {
        return;
    };
    for (quad, handle) in &quads {
        // Game area pixels from the top-left corner, Y down.
        let origin = Vec2::new(frame.left(), frame.top);
        let top_left = (Vec2::ZERO - origin) * frame.scale;
        let bottom_right = (Vec2::new(UI_WIDTH, quad.frame_height) - origin) * frame.scale;
        // Normalized device coordinates span -1..=1 across the game area with Y up.
        let to_ndc = |pixel: Vec2| {
            let unit = pixel / size;
            Vec2::new(unit.x * 2.0 - 1.0, 1.0 - unit.y * 2.0)
        };
        let min = to_ndc(Vec2::new(top_left.x, bottom_right.y));
        let max = to_ndc(Vec2::new(bottom_right.x, top_left.y));
        let rect = Vec4::new(min.x, min.y, max.x, max.y);
        if materials
            .get(&handle.0)
            .is_some_and(|material| material.screen_rect == rect)
        {
            continue;
        }
        if let Some(mut material) = materials.get_mut(&handle.0) {
            material.screen_rect = rect;
        }
    }
}

/// Creates a single-channel plane image filled with `fill`.
fn plane_image(width: u32, height: u32, byte_len: usize, fill: u8) -> Image {
    let mut image = Image::new(
        Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        vec![fill; byte_len],
        TextureFormat::R8Unorm,
        RenderAssetUsages::all(),
    );
    image.sampler = ImageSampler::linear();
    image
}

/// Builds the unit quad whose corners the material maps to the screen rectangle.
fn unit_quad() -> Mesh {
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(
        Mesh::ATTRIBUTE_POSITION,
        vec![
            [-0.5, -0.5, 0.0],
            [0.5, -0.5, 0.0],
            [0.5, 0.5, 0.0],
            [-0.5, 0.5, 0.0],
        ],
    )
    .with_inserted_attribute(
        Mesh::ATTRIBUTE_UV_0,
        vec![[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]],
    )
    .with_inserted_indices(Indices::U32(vec![0, 1, 2, 0, 2, 3]))
}
