// Colored and textured UI quad shader with window clipping.
//
// The output is the material color times the optional texture and the vertex
// colors. Opaque materials ignore alpha; masked materials discard fragments
// below their cutoff.

import bevy_sprite_render::mesh2d::view_bindings::view;
import lifestream_ui::clip::clip::{Vertex, VertexOutput};
import lifestream_ui::clip::clip as ui_clip;
@if(TONEMAP_IN_SHADER)
import bevy_core_pipeline::tonemapping;
@if(SRGB_OUTPUT)
import bevy_render::color_operations::linear_to_srgb;
@if(OKLAB_OUTPUT)
import bevy_render::color_operations::linear_rgb_to_oklab;

struct UiColorMaterial {
    color: vec4<f32>,
    flags: u32,
    alpha_cutoff: f32,
    clip_rect: vec4<f32>,
};

const FLAG_TEXTURE: u32 = 1u;
const FLAG_OPAQUE: u32 = 2u;
const FLAG_MASK: u32 = 4u;
const FLAG_CLIP: u32 = 8u;

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> material: UiColorMaterial;
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var texture: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var texture_sampler: sampler;

@vertex
fn vertex(vertex: Vertex) -> VertexOutput {
    return ui_clip::vertex(vertex);
}

@fragment
fn fragment(mesh: VertexOutput) -> @location(0) vec4<f32> {
    if ui_clip::outside(mesh) {
        discard;
    }
    if (material.flags & FLAG_CLIP) != 0u && (
        mesh.world_position.x < material.clip_rect.x ||
        mesh.world_position.x > material.clip_rect.y ||
        mesh.world_position.y < material.clip_rect.z ||
        mesh.world_position.y > material.clip_rect.w
    ) {
        discard;
    }
    var output_color = material.color;
    @if(VERTEX_COLORS)
    output_color = output_color * mesh.color;
    if (material.flags & FLAG_TEXTURE) != 0u {
        output_color = output_color * textureSample(texture, texture_sampler, mesh.uv);
    }
    if (material.flags & FLAG_OPAQUE) != 0u {
        output_color.a = 1.0;
    } else if (material.flags & FLAG_MASK) != 0u {
        if output_color.a < material.alpha_cutoff {
            discard;
        }
        output_color.a = 1.0;
    }
    @if(TONEMAP_IN_SHADER)
    output_color = tonemapping::tone_mapping(output_color, view.color_grading);
    @if(SRGB_OUTPUT)
    output_color = vec4(linear_to_srgb(output_color.rgb), output_color.a);
    @if(OKLAB_OUTPUT)
    output_color = vec4(linear_rgb_to_oklab(output_color.rgb), output_color.a);
    return output_color;
}
