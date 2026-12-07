// Sky gradient colors are display-space bytes; TEX images arrive as linear samples.

import bevy_sprite_render::mesh2d::vertex_output::VertexOutput;
import bevy_render::color_operations::srgb_to_linear_rgb;
@if(TONEMAP_IN_SHADER)
import bevy_core_pipeline::tonemapping;
@if(TONEMAP_IN_SHADER)
import bevy_sprite_render::mesh2d::view_bindings::view;
@if(SRGB_OUTPUT)
import bevy_render::color_operations::linear_to_srgb;
@if(OKLAB_OUTPUT)
import bevy_render::color_operations::linear_rgb_to_oklab;

struct SkyMaterial {
    tint: vec4<f32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> material: SkyMaterial;
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var sky_image: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var sky_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(3) var<uniform> uv_rect: vec4<f32>;

@fragment
fn fragment(mesh: VertexOutput) -> @location(0) vec4<f32> {
    @if(SKY_GRADIENT)
    var color = vec4<f32>(srgb_to_linear_rgb(mesh.color.rgb), 1.0);
    @if(!SKY_GRADIENT)
    var color = textureSample(sky_image, sky_sampler, uv_rect.xy + mesh.uv * uv_rect.zw) * material.tint;
    @if(TONEMAP_IN_SHADER)
    color = tonemapping::tone_mapping(color, view.color_grading);
    @if(SRGB_OUTPUT)
    color = vec4<f32>(linear_to_srgb(color.rgb), color.a);
    @if(OKLAB_OUTPUT)
    color = vec4<f32>(linear_rgb_to_oklab(color.rgb), color.a);
    return color;
}
