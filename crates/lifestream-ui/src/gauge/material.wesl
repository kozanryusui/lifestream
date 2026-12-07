// Palette-indexed framed menu gauge shader.
//
// Direct3D 2 interpolates and blends menu vertex colors in display-color
// space. This shader completes that composition before converting the result
// to linear RGB and applying Bevy's active output transform.

import bevy_sprite_render::mesh2d::view_bindings::view;
import lifestream_ui::clip::clip::{Vertex, VertexOutput};
import lifestream_ui::clip::clip as ui_clip;
import bevy_render::color_operations::{linear_to_srgb, srgb_to_linear_rgb};
@if(TONEMAP_IN_SHADER)
import bevy_core_pipeline::tonemapping;
@if(OKLAB_OUTPUT)
import bevy_render::color_operations::linear_rgb_to_oklab;

@group(constants::MATERIAL_BIND_GROUP) @binding(0)
var atlas_texture: texture_2d<u32>;

@group(constants::MATERIAL_BIND_GROUP) @binding(1)
var palette_texture: texture_2d<f32>;

@group(constants::MATERIAL_BIND_GROUP) @binding(2)
var<uniform> frame_rect: vec4<f32>;

@group(constants::MATERIAL_BIND_GROUP) @binding(3)
var<uniform> geometry: vec4<f32>;

@group(constants::MATERIAL_BIND_GROUP) @binding(4)
var<uniform> fill_color: vec4<f32>;

@group(constants::MATERIAL_BIND_GROUP) @binding(5)
var<uniform> fill_top: f32;

fn palette_color(index: u32, palette_row: u32) -> vec4<f32> {
    let dimensions = textureDimensions(palette_texture);
    let x = min(index, dimensions.x - 1u);
    let y = min(palette_row, dimensions.y - 1u);
    return textureLoad(palette_texture, vec2<i32>(i32(x), i32(y)), 0);
}

fn atlas_color(
    pixel: vec2<i32>,
    minimum_pixel: vec2<i32>,
    maximum_pixel: vec2<i32>,
    palette_row: u32,
) -> vec4<f32> {
    let dimensions = textureDimensions(atlas_texture);
    let atlas_maximum = vec2<i32>(i32(dimensions.x) - 1, i32(dimensions.y) - 1);
    let bounded_minimum = clamp(minimum_pixel, vec2<i32>(0), atlas_maximum);
    let bounded_maximum = clamp(maximum_pixel, bounded_minimum, atlas_maximum);
    let bounded_pixel = clamp(pixel, bounded_minimum, bounded_maximum);
    let index = textureLoad(atlas_texture, bounded_pixel, 0).r;
    return palette_color(index, palette_row);
}

fn sample_frame(uv: vec2<f32>, palette_row: u32) -> vec4<f32> {
    let dimensions = textureDimensions(atlas_texture);
    let size = vec2<f32>(f32(dimensions.x), f32(dimensions.y));
    let minimum_pixel = vec2<i32>(frame_rect.xy);
    let maximum_pixel = vec2<i32>(frame_rect.xy + frame_rect.zw - vec2<f32>(1.0));
    let coordinate = clamp(
        uv * size - vec2<f32>(0.5, 0.5),
        vec2<f32>(minimum_pixel),
        vec2<f32>(maximum_pixel),
    );
    let base = vec2<i32>(i32(floor(coordinate.x)), i32(floor(coordinate.y)));
    let fraction = fract(coordinate);
    let upper = mix(
        atlas_color(base, minimum_pixel, maximum_pixel, palette_row),
        atlas_color(
            base + vec2<i32>(1, 0),
            minimum_pixel,
            maximum_pixel,
            palette_row,
        ),
        fraction.x,
    );
    let lower = mix(
        atlas_color(
            base + vec2<i32>(0, 1),
            minimum_pixel,
            maximum_pixel,
            palette_row,
        ),
        atlas_color(
            base + vec2<i32>(1, 1),
            minimum_pixel,
            maximum_pixel,
            palette_row,
        ),
        fraction.x,
    );
    return mix(upper, lower, fraction.y);
}

fn gauge_gradient(local_y: f32) -> vec4<f32> {
    let midpoint = geometry.w * 0.5;
    if local_y < midpoint {
        return mix(vec4<f32>(0.0, 0.0, 0.0, fill_color.a), fill_color, local_y / midpoint);
    }
    return mix(
        vec4<f32>(0.5, 0.5, 0.5, fill_color.a),
        fill_color,
        (local_y - midpoint) / midpoint,
    );
}

@vertex
fn vertex(vertex: Vertex) -> VertexOutput {
    return ui_clip::vertex(vertex);
}

@fragment
fn fragment(mesh: VertexOutput) -> @location(0) vec4<f32> {
    if ui_clip::outside(mesh) {
        discard;
    }
    let palette_row = u32(floor(max(geometry.x, 0.0)));
    let frame_linear = sample_frame(mesh.uv, palette_row);
    var result_srgb = linear_to_srgb(frame_linear.rgb);
    var result_alpha = frame_linear.a;

    let atlas_dimensions = textureDimensions(atlas_texture);
    let atlas_size = vec2<f32>(f32(atlas_dimensions.x), f32(atlas_dimensions.y));
    let local = mesh.uv * atlas_size - frame_rect.xy;
    let fill_start = geometry.z;
    let fill_end = fill_start + geometry.y;
    if geometry.y > 0.0
        && local.x >= fill_start
        && local.x < fill_end
        && local.y >= fill_top
        && local.y < fill_top + geometry.w
    {
        let fill = gauge_gradient(local.y - fill_top);
        result_srgb = clamp(result_srgb + fill.rgb, vec3<f32>(0.0), vec3<f32>(1.0));
        result_alpha = max(result_alpha, fill.a);
    }

    if result_alpha <= 0.0 {
        discard;
    }
    var output_color = vec4<f32>(srgb_to_linear_rgb(result_srgb), 1.0);
    @if(TONEMAP_IN_SHADER)
    output_color = tonemapping::tone_mapping(output_color, view.color_grading);
    @if(SRGB_OUTPUT)
    output_color = vec4<f32>(linear_to_srgb(output_color.rgb), output_color.a);
    @if(OKLAB_OUTPUT)
    output_color = vec4<f32>(linear_rgb_to_oklab(output_color.rgb), output_color.a);
    return output_color;
}
