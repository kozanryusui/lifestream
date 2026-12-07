import lifestream_ui::clip::clip::{Vertex, VertexOutput};
import lifestream_ui::clip::clip as ui_clip;
@if(SRGB_OUTPUT)
import bevy_render::color_operations::linear_to_srgb;

struct UiGlyphMaterial {
    params: vec4<f32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(0)
var atlas_texture: texture_2d<u32>;

@group(constants::MATERIAL_BIND_GROUP) @binding(1)
var palette_texture: texture_2d<f32>;

@group(constants::MATERIAL_BIND_GROUP) @binding(2)
var<uniform> material: UiGlyphMaterial;

@group(constants::MATERIAL_BIND_GROUP) @binding(3)
var<uniform> clip_rect: vec4<f32>;

fn palette_color(index: u32, palette_row: u32) -> vec4<f32> {
    let palette_dimensions = textureDimensions(palette_texture);
    let palette_x = min(index, palette_dimensions.x - 1u);
    let palette_y = min(palette_row, palette_dimensions.y - 1u);
    return textureLoad(
        palette_texture,
        vec2<i32>(i32(palette_x), i32(palette_y)),
        0,
    );
}

fn atlas_color(pixel: vec2<i32>, palette_row: u32) -> vec4<f32> {
    let atlas_dimensions = textureDimensions(atlas_texture);
    let x = clamp(pixel.x, 0, i32(atlas_dimensions.x) - 1);
    let y = clamp(pixel.y, 0, i32(atlas_dimensions.y) - 1);
    let index = textureLoad(atlas_texture, vec2<i32>(x, y), 0).r;
    return palette_color(index, palette_row);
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
    if material.params.y > 0.5 && (
        mesh.world_position.x < clip_rect.x ||
        mesh.world_position.x > clip_rect.y ||
        mesh.world_position.y < clip_rect.z ||
        mesh.world_position.y > clip_rect.w
    ) {
        discard;
    }
    let atlas_dimensions = textureDimensions(atlas_texture);
    let palette_row = u32(floor(max(material.params.x, 0.0)));
    let atlas_size = vec2<f32>(f32(atlas_dimensions.x), f32(atlas_dimensions.y));
    let atlas_coord = clamp(
        mesh.uv * atlas_size - vec2<f32>(0.5, 0.5),
        vec2<f32>(0.0, 0.0),
        atlas_size - vec2<f32>(1.0, 1.0),
    );
    let base = vec2<i32>(i32(floor(atlas_coord.x)), i32(floor(atlas_coord.y)));
    let frac = fract(atlas_coord);

    let c00 = atlas_color(base, palette_row);
    let c10 = atlas_color(base + vec2<i32>(1, 0), palette_row);
    let c01 = atlas_color(base + vec2<i32>(0, 1), palette_row);
    let c11 = atlas_color(base + vec2<i32>(1, 1), palette_row);
    let top = mix(c00, c10, frac.x);
    let bottom = mix(c01, c11, frac.x);
    let color = mix(top, bottom, frac.y);

    if color.a <= 0.0 {
        discard;
    }

    @if(SRGB_OUTPUT)
    return vec4<f32>(linear_to_srgb(color.rgb), color.a);
    @if(!SRGB_OUTPUT)
    return color;
}
