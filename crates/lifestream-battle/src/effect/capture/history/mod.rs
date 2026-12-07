//! Retains the last rendered battle stage in a GPU image.
//!
//! Arena construction owns the image through the scene root and final stage
//! camera. Rendering records the composed stage before UI cameras. Fixed effect
//! execution never waits for an image; rendering never advances gameplay clocks.

mod render;

pub(crate) use crate::effect::recipe::HISTORY_SIZE;

use bevy::{
    core_pipeline::{upscaling::upscaling, Core3d, Core3dSystems},
    prelude::*,
    render::{
        extract_component::{ExtractComponent, ExtractComponentPlugin},
        render_resource::{TextureFormat, TextureUsages},
        Render, RenderApp, RenderSystems,
    },
};
use std::sync::{
    atomic::{AtomicU8, Ordering},
    Arc,
};

/// Recorded stage frames after which the stage history holds a complete stage image.
///
/// The first frame after scene construction or after a time without rendering
/// can miss draws whose GPU preparation completes in the next frame.
const READY_RECORDS: u8 = 2;

/// Retains the stage image and its render-submission availability latch.
///
/// Arena construction inserts this on the root and final stage camera. The
/// renderer replaces image pixels after each stage pass and counts the recorded
/// frames. The handle remains authoritative until scene teardown;
/// consecutive fixed ticks between renders observe the same stage image.
#[derive(Component, Clone, ExtractComponent)]
#[extract_app(RenderApp)]
pub(crate) struct StageHistory {
    /// Scene-owned GPU image at [`HISTORY_SIZE`], updated before battle UI rendering.
    pub image: Handle<Image>,
    /// Render-owned count of submitted blits, saturating at `u8::MAX`.
    recorded: Arc<AtomicU8>,
}

impl StageHistory {
    /// Allocates a scene-owned image whose dimensions remain stable across window resize.
    pub(crate) fn new(images: &mut Assets<Image>) -> Self {
        let mut image = Image::new_target_texture(
            HISTORY_SIZE.x,
            HISTORY_SIZE.y,
            TextureFormat::Rgba8UnormSrgb,
            None,
        );
        image.texture_descriptor.usage |= TextureUsages::COPY_SRC;
        Self {
            image: images.add(image),
            recorded: Arc::new(AtomicU8::new(0)),
        }
    }

    /// Reports whether the image holds a complete recorded stage frame.
    ///
    /// The latch sets after [`READY_RECORDS`] recorded frames and stays set
    /// until scene teardown.
    pub(crate) fn ready(&self) -> bool {
        self.recorded.load(Ordering::Acquire) >= READY_RECORDS
    }
}

/// Copies a stage-history region into an effect-owned image before receiver drawing.
///
/// Capture births hold this in their source driver; capture advance inserts it
/// on the source entity at the first battle frame after birth. The renderer
/// copies once per target GPU allocation; hierarchy removal cancels pending
/// copies. The request never holds fixed execution while GPU assets become available.
#[derive(Component, Clone, ExtractComponent)]
#[extract_app(RenderApp)]
pub(crate) struct HistoryCopy {
    /// Scene-owned composed stage image selected at capture birth.
    pub source: Handle<Image>,
    /// Capture-owned RGBA8 sRGB destination retained by receiver bindings.
    pub target: Handle<Image>,
    /// Definition-owned top-left source origin in logical viewport pixels.
    pub origin: UVec2,
    /// Definition-owned copy extent in logical viewport pixels, within [`HISTORY_SIZE`].
    pub size: UVec2,
}

/// Registers stage-history extraction, region copying and post-process recording.
///
/// Startup installs render systems when [`RenderApp`] exists. Recording follows
/// [`Core3dSystems::PostProcess`] and precedes upscaling and later UI cameras.
/// Region copies precede [`Core3dSystems::MainPass`] to populate receiver images.
pub(crate) struct StageHistoryPlugin;

impl Plugin for StageHistoryPlugin {
    /// Installs extraction and ordered GPU systems for cameras carrying [`StageHistory`].
    fn build(&self, app: &mut App) {
        app.add_plugins((
            ExtractComponentPlugin::<StageHistory>::default(),
            ExtractComponentPlugin::<HistoryCopy>::default(),
        ));
        if let Some(render_app) = app.get_sub_app_mut(RenderApp) {
            render_app
                .add_systems(
                    Render,
                    render::prepare.in_set(RenderSystems::PrepareResources),
                )
                .add_systems(
                    Core3d,
                    (
                        render::snapshot.before(Core3dSystems::MainPass),
                        render::record
                            .after(Core3dSystems::PostProcess)
                            .before(upscaling),
                    ),
                );
        }
    }
}
