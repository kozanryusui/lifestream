// Display-space UI gradient shader.
//
// Vertex colors are stored as normalized display-space bytes so the rasterizer
// interpolates window and gauge gradients before the fragment shader converts
// the result to linear RGB for Bevy's output conversion.

import bevy_sprite_render::mesh2d::view_bindings::view;
import lifestream_ui::clip::clip::{Vertex, VertexOutput};
import lifestream_ui::clip::clip as ui_clip;
import bevy_render::color_operations::srgb_to_linear_rgb;
@if(TONEMAP_IN_SHADER)
import bevy_core_pipeline::tonemapping;
@if(SRGB_OUTPUT)
import bevy_render::color_operations::linear_to_srgb;
@if(OKLAB_OUTPUT)
import bevy_render::color_operations::linear_rgb_to_oklab;

struct UiWindowBackgroundMaterial {
    params: vec4<f32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(0)
var<uniform> material: UiWindowBackgroundMaterial;

@vertex
fn vertex(vertex: Vertex) -> VertexOutput {
    return ui_clip::vertex(vertex);
}

@fragment
fn fragment(mesh: VertexOutput) -> @location(0) vec4<f32> {
    if ui_clip::outside(mesh) {
        discard;
    }
    let interpolated_srgb = clamp(
        mesh.color.rgb,
        vec3<f32>(0.0, 0.0, 0.0),
        vec3<f32>(1.0, 1.0, 1.0),
    );
    @if(UI_GRADIENT_OPAQUE)
    let alpha = 1.0;
    @if(!UI_GRADIENT_OPAQUE)
    let alpha = clamp(material.params.x, 0.0, 1.0) * mesh.color.a;
    var output_color = vec4<f32>(srgb_to_linear_rgb(interpolated_srgb), alpha);

    @if(TONEMAP_IN_SHADER)
    output_color = tonemapping::tone_mapping(output_color, view.color_grading);
    @if(SRGB_OUTPUT)
    output_color = vec4(linear_to_srgb(output_color.rgb), output_color.a);
    @if(OKLAB_OUTPUT)
    output_color = vec4(linear_rgb_to_oklab(output_color.rgb), output_color.a);
    return output_color;
}
