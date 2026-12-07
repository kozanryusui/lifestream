//! Records the composed stage with Bevy's fullscreen blit pipeline.
//!
//! Pipeline preparation selects the source compositing space. The stage camera
//! renders into its normal target; a later pass scales its color image into the
//! scene-owned logical history image. Missing GPU assets leave availability unset.
//! Region copies read the previous stage image; before the history is ready
//! they read the current stage image after recording.

use super::{HistoryCopy, StageHistory, READY_RECORDS};

use bevy::{
    core_pipeline::blit::{BlitPipeline, BlitPipelineKey},
    prelude::*,
    render::{
        render_asset::RenderAssets,
        render_resource::{
            CachedRenderPipelineId, Extent3d, LoadOp, Operations, Origin3d, PipelineCache,
            RenderPassColorAttachment, RenderPassDescriptor, SpecializedRenderPipelines, StoreOp,
            TexelCopyTextureInfo, TextureAspect, TextureFormat, TextureId,
        },
        renderer::{RenderContext, ViewQuery},
        texture::GpuImage,
        view::{ResolvedCompositingSpace, ViewTarget},
    },
};
use std::sync::atomic::Ordering;

/// Identifies the destination GPU allocation already populated by a history copy.
#[derive(Component)]
pub(super) struct CopiedImage(
    /// Render-owned texture identity; allocation changes require another copy.
    TextureId,
);

/// Freezes pending regions before the stage main pass can draw their receivers.
///
/// The source still contains the previous presented stage. A history that is not
/// ready leaves its requests to [`record`]. Missing GPU images defer
/// cosmetic submission without holding fixed ticks or result delivery.
pub(super) fn snapshot(
    view: ViewQuery<&StageHistory>,
    mut commands: Commands,
    requests: Query<(Entity, &HistoryCopy, Option<&CopiedImage>)>,
    images: Res<RenderAssets<GpuImage>>,
    mut context: RenderContext,
) {
    let history = view.into_inner();
    if history.ready() {
        copy(history, &mut commands, &requests, &images, &mut context);
    }
}

/// Copies each request of `history` whose destination allocation has no copy yet.
fn copy(
    history: &StageHistory,
    commands: &mut Commands,
    requests: &Query<(Entity, &HistoryCopy, Option<&CopiedImage>)>,
    images: &RenderAssets<GpuImage>,
    context: &mut RenderContext,
) {
    for (entity, request, copied) in requests {
        if request.source != history.image {
            continue;
        }
        let Some(source) = images.get(&request.source) else {
            continue;
        };
        let Some(target) = images.get(&request.target) else {
            continue;
        };
        if copied.is_some_and(|copied| copied.0 == target.texture.id()) {
            continue;
        }
        context.command_encoder().copy_texture_to_texture(
            TexelCopyTextureInfo {
                texture: &source.texture,
                mip_level: 0,
                origin: Origin3d {
                    x: request.origin.x,
                    y: request.origin.y,
                    z: 0,
                },
                aspect: TextureAspect::All,
            },
            TexelCopyTextureInfo {
                texture: &target.texture,
                mip_level: 0,
                origin: Origin3d::ZERO,
                aspect: TextureAspect::All,
            },
            Extent3d {
                width: request.size.x,
                height: request.size.y,
                depth_or_array_layers: 1,
            },
        );
        commands
            .entity(entity)
            .insert(CopiedImage(target.texture.id()));
    }
}

/// Retains the specialized blit selected during render preparation.
#[derive(Component)]
pub(super) struct HistoryPipeline(
    /// Render-owned pipeline cache entry for this view's source compositing space.
    CachedRenderPipelineId,
);

/// Specializes blits after view targets exist and before camera render schedules run.
pub(super) fn prepare(
    mut commands: Commands,
    views: Query<(Entity, &ViewTarget, Option<&ResolvedCompositingSpace>), With<StageHistory>>,
    pipeline: Res<BlitPipeline>,
    mut pipelines: ResMut<SpecializedRenderPipelines<BlitPipeline>>,
    cache: Res<PipelineCache>,
) {
    for (entity, _, compositing) in &views {
        let id = pipelines.specialize(
            &cache,
            &pipeline,
            BlitPipelineKey {
                target_format: TextureFormat::Rgba8UnormSrgb,
                blend_state: None,
                samples: 1,
                source_space: ResolvedCompositingSpace::space(compositing),
            },
        );
        commands.entity(entity).insert(HistoryPipeline(id));
    }
}

/// Records the final stage color after post-processing and before UI camera passes.
///
/// Each successful submission replaces the logical image and counts toward the
/// availability latch. The blit samples GPU pixels; image readiness never holds
/// a fixed tick. Requests that [`snapshot`] left because the history was not
/// ready copy in the frame that makes it ready.
pub(super) fn record(
    view: ViewQuery<(&ViewTarget, &StageHistory, &HistoryPipeline)>,
    mut commands: Commands,
    requests: Query<(Entity, &HistoryCopy, Option<&CopiedImage>)>,
    images: Res<RenderAssets<GpuImage>>,
    cache: Res<PipelineCache>,
    blit: Res<BlitPipeline>,
    mut context: RenderContext,
) {
    let (target, history, id) = view.into_inner();
    let Some(image) = images.get(&history.image) else {
        return;
    };
    let Some(pipeline) = cache.get_render_pipeline(id.0) else {
        return;
    };
    let bindings =
        blit.create_bind_group(context.render_device(), target.main_texture_view(), &cache);
    {
        let mut pass = context
            .command_encoder()
            .begin_render_pass(&RenderPassDescriptor {
                label: Some("battle stage history"),
                color_attachments: &[Some(RenderPassColorAttachment {
                    view: &image.texture_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: Operations {
                        load: LoadOp::Clear(default()),
                        store: StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &bindings, &[]);
        pass.draw(0..3, 0..1);
    }
    let recorded =
        match history
            .recorded
            .fetch_update(Ordering::AcqRel, Ordering::Acquire, |count| {
                Some(count.saturating_add(1))
            }) {
            Ok(previous) | Err(previous) => previous.saturating_add(1),
        };
    // The screen always holds a presented image when an effect captures it.
    // Before the stage history becomes ready, the current stage frame takes its
    // place. Later requests copy in the next snapshot, before receivers draw.
    if recorded == READY_RECORDS {
        copy(history, &mut commands, &requests, &images, &mut context);
    }
}
