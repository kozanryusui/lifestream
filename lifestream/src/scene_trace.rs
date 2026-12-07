//! Writes the scene stack and the camera states of each frame to a file.
//!
//! The executable inserts [`SceneTrace`] from `--scene-trace`. After the
//! backdrop decision in [`CameraFinalize`], every frame whose state differs
//! from the previous frame appends a block to the file: the frame number, the
//! active [`Scene`], the [`SceneStack`] and one line per camera with its order,
//! activity, target, computed target size and clear color. The trace shows
//! which cameras can draw in each frame of a scene transition.

use lifestream_app::scene::{Scene, SceneStack};
use lifestream_render::camera_passes::{BackdropSystems, CameraFinalize};

use anyhow::{Context as ContextExt, Result};
use bevy::{camera::RenderTarget, diagnostic::FrameCount, prelude::*};
use log::error;
use std::{
    fs::File,
    io::{BufWriter, Write},
    path::Path,
};

/// Holds the trace file and the state written last.
#[derive(Resource)]
pub struct SceneTrace {
    /// Buffered trace file, flushed after each written block.
    file: BufWriter<File>,
    /// State text of the last written block, without the frame number.
    last: String,
}

impl SceneTrace {
    /// Creates the trace file at `path`, replacing an existing file.
    pub fn create(path: &Path) -> Result<Self> {
        let file = File::create(path)
            .with_context(|| format!("scene trace {} cannot be created", path.display()))?;
        Ok(Self {
            file: BufWriter::new(file),
            last: String::new(),
        })
    }
}

/// Registers the trace system in [`CameraFinalize`] after the backdrop decision.
pub struct SceneTracePlugin;

impl Plugin for SceneTracePlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            CameraFinalize,
            write_trace
                .after(BackdropSystems)
                .run_if(resource_exists::<SceneTrace>),
        );
    }
}

/// Appends the frame's state when it differs from the last written state.
fn write_trace(
    mut trace: ResMut<SceneTrace>,
    frame: Res<FrameCount>,
    scene: Option<Res<State<Scene>>>,
    stack: Option<Res<State<SceneStack>>>,
    cameras: Query<(Entity, &Camera, &RenderTarget, Option<&Name>)>,
) {
    let mut lines = vec![format!(
        "scene {:?} stack {:?}",
        scene.as_ref().map(|scene| scene.get()),
        stack.as_deref()
    )];
    let mut sorted: Vec<_> = cameras.iter().collect();
    sorted.sort_by_key(|(entity, camera, ..)| (camera.order, *entity));
    for (entity, camera, target, name) in sorted {
        let target = match target {
            RenderTarget::Window(_) => "window",
            RenderTarget::Image(_) => "image",
            _ => "other",
        };
        lines.push(format!(
            "  {entity} {:?} order {} active {} target {target} size {:?} clear {:?}",
            name.map(Name::as_str),
            camera.order,
            camera.is_active,
            camera.physical_target_size(),
            camera.clear_color,
        ));
    }
    let state = lines.join("\n");
    if state == trace.last {
        return;
    }
    let block = format!("frame {}\n{state}\n", frame.0);
    if let Err(failure) = trace
        .file
        .write_all(block.as_bytes())
        .and_then(|_| trace.file.flush())
    {
        error!("Scene trace write failed: {failure}");
    }
    trace.last = state;
}
