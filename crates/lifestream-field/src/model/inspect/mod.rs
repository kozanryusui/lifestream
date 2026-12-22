//! Captures frozen field models through production loading and lighting.
//!
//! The inspector owns an offscreen app. It selects a model and pose, frames its
//! rendered bounds, and preserves field camera orientation and lighting inputs.
//! Field scripts, background compositing, and gameplay are outside this fixture.

mod view;

use super::{animation, lighting, loader, transparency, FieldCast};
use crate::{camera::FieldCamera, Field, FieldPhase};
use anyhow::{anyhow, ensure, Context as ContextExt, Result};
use bevy::{
    audio::AudioPlugin, ecs::system::RunSystemOnce, gilrs::GilrsPlugin, prelude::*,
    render::RenderPlugin, transform::TransformSystems, window::ExitCondition, winit::WinitPlugin,
};
use clap::Parser;
use lifestream_app::preferences::Preferences;
use lifestream_app::state::AppState;
use lifestream_app::vfs::{VFSPlugin, VFSRequestLoad, VFS};
use lifestream_formats::FLD;
use lifestream_render::{camera_passes::CameraPassPlugin, capture, model::ModelMaterialPlugin};
use std::path::PathBuf;

/// Selects a frozen model pose and output file for offscreen inspection.
#[derive(Parser)]
pub struct Options {
    /// Installation or extracted data root.
    #[arg(long, default_value = "./ff7")]
    data_path: PathBuf,
    /// Field archive supplying model and lighting definitions.
    #[arg(long, default_value = "md1stin")]
    field: String,
    /// Model-table index within the field.
    #[arg(long, default_value_t = 0)]
    model: usize,
    /// Animation-list index on the selected model.
    #[arg(long, default_value_t = 0)]
    animation: usize,
    /// Fractional authored pose at 30 poses per second.
    #[arg(long, default_value_t = 0.0)]
    frame: f32,
    /// Draws the models half transparent, as `KAWAI/01` does.
    #[arg(long)]
    transparent: bool,
    /// Turns the view about the model's vertical axis, in degrees; 180 views the model from behind.
    #[arg(long, default_value_t = 0.0)]
    yaw: f32,
    /// Destination PNG path.
    #[arg(long)]
    output: PathBuf,
}

/// Loads a field model, freezes its pose, and captures its lit render output.
pub fn run(options: Options) -> Result<()> {
    ensure!(
        options.frame.is_finite() && options.frame >= 0.0 && options.yaw.is_finite(),
        "invalid pose"
    );
    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .set(WindowPlugin {
                primary_window: None,
                exit_condition: ExitCondition::DontExit,
                ..default()
            })
            .set(RenderPlugin {
                synchronous_pipeline_compilation: true,
                ..default()
            })
            .disable::<WinitPlugin>()
            .disable::<AudioPlugin>()
            .disable::<GilrsPlugin>(),
    );
    app.init_resource::<Preferences>()
        .init_state::<AppState>()
        .init_state::<FieldPhase>()
        .add_plugins((VFSPlugin, ModelMaterialPlugin, CameraPassPlugin))
        .add_plugins(transparency::register_material)
        .add_systems(
            PostUpdate,
            lighting::field_model_update_lighting
                .after(TransformSystems::Propagate)
                .run_if(resource_exists::<FieldCamera>),
        );
    app.finish();
    app.cleanup();
    app.world_mut().write_message(VFSRequestLoad {
        path: Some(options.data_path),
    });
    app.update();
    let (field, payloads) = {
        let vfs = app.world().get_resource::<VFS>().context("missing VFS")?;
        let field = vfs.get_parsed::<FLD>(&format!("ff7/data/field/{}", options.field))?;
        ensure!(
            options.model < field.models.len(),
            "model index outside field table"
        );
        let payloads = loader::prepare_field_models(vfs, &field, &FieldCast::default())?;
        (field, payloads)
    };
    app.world_mut().insert_resource(FieldCamera::new(&field, 0));
    app.world_mut().insert_resource(Field {
        fld: field,
        models: payloads,
        cast: FieldCast::default(),
    });
    app.world_mut()
        .run_system_once(loader::field_models_load)
        .map_err(|error| anyhow!("field model loading: {error:?}"))?;
    app.world_mut()
        .run_system_once(animation::field_models_load_animations)
        .map_err(|error| anyhow!("field animation loading: {error:?}"))?;
    if options.transparent {
        app.world_mut()
            .run_system_once(transparency::enable_all)
            .map_err(|error| anyhow!("field model transparency: {error:?}"))?;
    }
    let target = view::prepare(
        &mut app,
        options.model,
        options.animation,
        options.frame,
        options.yaw,
    )?;
    capture::save(
        &mut app,
        capture::CaptureTarget::Camera(target),
        &options.output,
    )
}
