import bevy_pbr::render::forward_io::VertexOutput;

@group(constants::MATERIAL_BIND_GROUP) @binding(0)
var base_color_texture: texture_2d<f32>;

@group(constants::MATERIAL_BIND_GROUP) @binding(1)
var base_color_sampler: sampler;

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    @if(VERTEX_UVS_A)
    let alpha = textureSample(base_color_texture, base_color_sampler, in.uv).a;
    @if(VERTEX_UVS_A)
    if alpha < 0.5 {
        discard;
    }

    return vec4<f32>(0.0, 0.0, 0.0, 0.0);
}
