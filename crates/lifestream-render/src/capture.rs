//! Captures the inspector through Bevy without a window server.
//!
//! The caller pumps bounded frames and waits for GPU readback. The capture
//! observer records completion and write failures for the executable's exit status.

use anyhow::{bail, ensure, Context as ContextExt, Result};
use bevy::{
    prelude::*,
    render::{
        gpu_readback::{Readback, ReadbackComplete},
        render_resource::{PollType, TextureFormat},
        renderer::RenderDevice,
        view::screenshot::{Screenshot, ScreenshotCaptured},
    },
};
use std::{
    fs,
    path::{Path, PathBuf},
};

/// Selects the inspector's camera attachment or GPU-written image for export.
pub enum CaptureTarget {
    /// Exports a camera image through Bevy's screenshot attachment.
    Camera(Handle<Image>),
    /// Reads an image written by a render pass without redirecting camera attachments.
    Texture(Handle<Image>),
}

/// Retains capture completion until the caller consumes the result.
#[derive(Resource)]
struct CaptureResult {
    /// Requested PNG path, owned by the inspector.
    path: PathBuf,
    /// File-write result after GPU readback; absent while the capture is pending.
    result: Option<Result<()>>,
}

/// Writes the captured image and records failure without aborting the renderer.
fn captured(event: On<ScreenshotCaptured>, mut state: ResMut<CaptureResult>) {
    state.result = Some(
        event
            .image
            .clone()
            .try_into_dynamic()
            .context("capture image conversion failed")
            .and_then(|image| image.save(&state.path).context("capture write failed")),
    );
}

/// Removes GPU row padding and writes the image after diagnostic readback completes.
fn texture_captured(
    event: On<ReadbackComplete>,
    requests: Query<&Readback>,
    images: Res<Assets<Image>>,
    mut commands: Commands,
    mut state: ResMut<CaptureResult>,
) {
    commands.entity(event.entity).despawn();
    state.result = Some((|| {
        let Readback::Texture(handle) = requests.get(event.entity)? else {
            bail!("texture capture received a buffer readback");
        };
        let mut image = images
            .get(handle)
            .context("capture image is absent")?
            .clone();
        ensure!(
            image.texture_descriptor.format == TextureFormat::Rgba8UnormSrgb
                && image.texture_descriptor.size.depth_or_array_layers == 1,
            "texture export requires a two-dimensional RGBA8 sRGB image"
        );
        let row_bytes = usize::try_from(image.width())?
            .checked_mul(4)
            .context("capture row size exceeds the address space")?;
        ensure!(row_bytes > 0, "capture image has no columns");
        let stride = RenderDevice::align_copy_bytes_per_row(row_bytes);
        let height = usize::try_from(image.height())?;
        let required = stride
            .checked_mul(height)
            .context("capture size exceeds the address space")?;
        ensure!(
            event.data.len() == required,
            "texture readback size differs from its image"
        );
        image.data = Some(
            event
                .data
                .chunks_exact(stride)
                .flat_map(|row| row.iter().take(row_bytes).cloned())
                .collect(),
        );
        image
            .try_into_dynamic()
            .context("capture image conversion failed")?
            .save(&state.path)
            .context("capture write failed")
    })());
}

/// Captures a render target after render assets and pipelines become ready.
pub fn save(app: &mut App, target: CaptureTarget, path: &Path) -> Result<()> {
    if let Some(parent) = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        fs::create_dir_all(parent)?;
    }
    app.world_mut().insert_resource(CaptureResult {
        path: path.to_owned(),
        result: None,
    });
    for frame in 0..120 {
        if frame == 30 {
            match &target {
                CaptureTarget::Camera(image) => {
                    app.world_mut()
                        .spawn(Screenshot::image(image.clone()))
                        .observe(captured);
                }
                CaptureTarget::Texture(image) => {
                    app.world_mut()
                        .spawn(Readback::texture(image.clone()))
                        .observe(texture_captured);
                }
            }
        }
        app.update();
        let device = app
            .world()
            .get_resource::<RenderDevice>()
            .context("render device unavailable")?;
        device
            .wgpu_device()
            .poll(PollType::Wait {
                submission_index: None,
                timeout: None,
            })
            .context("GPU poll failed")?;
        if let Some(mut state) = app.world_mut().get_resource_mut::<CaptureResult>() {
            if let Some(result) = state.result.take() {
                return result;
            }
        }
    }
    bail!("screenshot readback did not complete within 120 frames")
}
