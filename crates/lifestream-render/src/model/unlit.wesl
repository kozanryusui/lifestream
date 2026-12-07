// Unlit effect material shader.
//
// The output is the display-space material color times the optional texture
// and the vertex colors, written as display values for the display-space
// window cameras. Additive materials output their color scaled by alpha.

import bevy_pbr::render::forward_io::VertexOutput;
import bevy_render::color_operations::linear_to_srgb;

struct UnlitMaterial {
    color: vec4<f32>,
    flags: u32,
    alpha_cutoff: f32,
    additive: f32,
};

const FLAG_TEXTURE: u32 = 1u;
const FLAG_MASK: u32 = 2u;
const FLAG_OPAQUE: u32 = 4u;

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> material: UnlitMaterial;
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var base_color_texture: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var base_color_sampler: sampler;

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    var color = material.color;
    // Mesh vertex colors are linear; the product uses display values.
    @if(VERTEX_COLORS)
    color = color * vec4<f32>(linear_to_srgb(in.color.rgb), in.color.a);
    @if(VERTEX_UVS_A)
    if (material.flags & FLAG_TEXTURE) != 0u {
        // sRGB texture samples arrive linear.
        let texel = textureSample(base_color_texture, base_color_sampler, in.uv);
        color = color * vec4<f32>(linear_to_srgb(texel.rgb), texel.a);
    }
    if (material.flags & FLAG_OPAQUE) != 0u {
        color.a = 1.0;
    } else if (material.flags & FLAG_MASK) != 0u {
        if color.a < material.alpha_cutoff {
            discard;
        }
        color.a = 1.0;
    }
    if material.additive > 0.5 {
        return vec4<f32>(color.rgb * color.a, 0.0);
    }
    return color;
}
