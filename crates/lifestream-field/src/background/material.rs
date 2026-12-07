//! Custom background materials for orthographic field rendering.
//!
//! These materials use Bevy's normal 3D mesh phases. The custom vertex shader
//! replaces perspective foreshortening in `x/y` with the field viewport
//! mapping. Depth comes from the submitted transformed renderer value in each
//! tile-data row, so background meshes compare against field models in
//! reverse-Z depth space without losing the field renderer depth.
//! The CPU supplies a unit quad plus a tile-data texture for field-space
//! rectangles, texture-space rectangles, color selectors, and submitted depth.
//! Overlay tile entities use [`bevy::mesh::MeshTag`] to select their tile-data
//! row in the shader, which lets Bevy automatically instance entities that
//! share mesh and material handles. The shader reconstructs the rectangle in
//! view space and loads exact source texels from the source texture.
//! Background materials also resolve palette indices through the active palette
//! texture in the fragment shader. The composed base background uses the same
//! material with a tagged hybrid texture that can contain transparent,
//! paletted, and direct RGB pixels.

use bevy::{
    asset::{embedded_asset, AssetPath},
    ecs::system::SystemParam,
    mesh::MeshVertexBufferLayoutRef,
    pbr::{Material, MaterialPipeline, MaterialPipelineKey, MaterialPlugin},
    prelude::*,
    reflect::Reflect,
    render::render_resource::{
        AsBindGroup, BlendComponent, BlendFactor, BlendOperation, BlendState,
        RenderPipelineDescriptor, SpecializedMeshPipelineError,
    },
    shader::ShaderRef,
};
use std::marker::PhantomData;

/// Number of `Rgba32Float` texels stored for each background tile.
pub(super) const FIELD_BACKGROUND_TILE_DATA_ROWS_PER_TILE: usize = 4;

/// Number of bytes stored by each `Rgba32Float` tile-data texel.
const FIELD_BACKGROUND_TILE_DATA_BYTES_PER_ROW: usize = 16;

/// Material that converts indexed or tagged hybrid background pixels.
#[derive(Asset, AsBindGroup, Reflect, Debug, Clone)]
#[bind_group_data(FieldBackgroundMaterialKey)]
pub struct FieldBackgroundMaterial {
    /// Source texture for paletted overlay pixels or tagged hybrid pixels.
    ///
    /// Overlay texture pages use R-only indexed data and select the active
    /// palette row through [`Self::tile_data_texture`]. Direct-color overlay pages
    /// and the composed base image use `Rgba8Uint` tagged pixels: A `0` is
    /// transparent, A `1` stores palette index in R and active palette row in
    /// G, and A `2` stores direct RGB in R, G, and B.
    #[texture(0, sample_type = "u_int")]
    pub source_texture: Handle<Image>,
    /// Active palette texture with palette index on X and active palette slot on Y.
    #[texture(1)]
    pub palette_texture: Handle<Image>,
    /// Per-tile shader data stored as `Rgba32Float` texels.
    ///
    /// Each tile uses four texels. The first stores the field rectangle, the
    /// second stores the source rectangle, the third stores color and palette
    /// selectors, and the fourth stores submitted transformed renderer depth.
    #[texture(2, sample_type = "float", filterable = false)]
    pub tile_data_texture: Handle<Image>,
    /// Packed shader parameters.
    ///
    /// X is camera zoom in field projection units. Y is the number of tiles
    /// addressable through [`bevy::mesh::MeshTag`].
    #[uniform(3)]
    pub tile_projection_params: Vec4,
    /// Bevy render alpha mode selected for the background surface.
    pub alpha_mode: AlphaMode,
    /// Subtracts the shader's additive output from the target color.
    ///
    /// Alternate-page tiles with blend selector 2 use it: field `kuro_7`
    /// darkens its entrances with grey shadow masks.
    pub subtractive: bool,
}

/// Material pipeline key for the background blend state.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct FieldBackgroundMaterialKey {
    /// Reverse-subtract blending from [`FieldBackgroundMaterial::subtractive`].
    subtractive: bool,
}

impl From<&FieldBackgroundMaterial> for FieldBackgroundMaterialKey {
    /// Builds the pipeline key from the material blend state.
    fn from(material: &FieldBackgroundMaterial) -> Self {
        Self {
            subtractive: material.subtractive,
        }
    }
}

/// Plugin that registers the field background material type.
///
/// Registers the embedded background WESL shader and Bevy
/// [`MaterialPlugin`] used by base and overlay background meshes.
pub struct FieldBackgroundMaterialPlugin;

impl Plugin for FieldBackgroundMaterialPlugin {
    /// Registers the embedded shader and background material asset pipeline.
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "field_background_material.wesl");
        app.add_plugins(MaterialPlugin::<FieldBackgroundMaterial>::default());
    }
}

impl FieldBackgroundMaterial {
    /// Creates a material for a background texture and render state.
    pub(super) fn new(params: FieldBackgroundMaterialParams) -> Self {
        Self {
            source_texture: params.source_texture,
            palette_texture: params.palette_texture,
            tile_data_texture: params.tile_data_texture,
            tile_projection_params: Vec4::new(params.zoom, params.tile_count as f32, 0.0, 0.0),
            alpha_mode: params.alpha_mode,
            subtractive: params.subtractive,
        }
    }
}

/// Parameters used to create a [`FieldBackgroundMaterial`].
pub(super) struct FieldBackgroundMaterialParams {
    /// Source texture asset for paletted or tagged hybrid pixels.
    pub(super) source_texture: Handle<Image>,
    /// Active palette texture asset used by paletted source pixels.
    pub(super) palette_texture: Handle<Image>,
    /// Tile-data texture asset used by shader tile lookup.
    pub(super) tile_data_texture: Handle<Image>,
    /// Active field camera zoom in field projection units.
    pub(super) zoom: f32,
    /// Number of tile-data rows addressable through [`bevy::mesh::MeshTag`].
    pub(super) tile_count: u32,
    /// Bevy render alpha mode for this surface.
    pub(super) alpha_mode: AlphaMode,
    /// Subtracts the additive output from the target color.
    pub(super) subtractive: bool,
}

/// Parameters stored in a background tile-data texture.
pub(super) struct FieldBackgroundTileDataParams {
    /// Field-space rectangle projected by the vertex shader.
    pub(super) field_rect: FieldBackgroundFieldRect,
    /// Texture-space source rectangle loaded by the fragment shader.
    pub(super) source_rect: FieldBackgroundTextureRect,
    /// Shader-side color operation applied before alpha output.
    pub(super) color_operation: BackgroundColorOperation,
    /// Alpha multiplier applied before output operation selection.
    pub(super) alpha_multiplier: f32,
    /// Shader-side output operation for cutout, additive, or blended output.
    pub(super) output_operation: BackgroundOutputOperation,
    /// Palette source used by the fragment shader.
    pub(super) palette_source: BackgroundPaletteSource,
    /// Submitted transformed renderer depth in normalized `[0, 1]` units.
    pub(super) submitted_renderer_depth: f32,
}

/// Field-space rectangle projected by the background shader.
#[derive(Debug, Clone, Copy)]
pub(super) struct FieldBackgroundFieldRect {
    /// Center X in field pixels with positive right.
    pub(super) center_x: f32,
    /// Center Y in Bevy local field pixels with positive upward.
    pub(super) center_y: f32,
    /// Width in field pixels.
    pub(super) width: f32,
    /// Height in field pixels.
    pub(super) height: f32,
}

impl FieldBackgroundFieldRect {
    /// Returns shader tile-data values for the field-space rectangle.
    pub(super) fn to_tile_data(self) -> [f32; 4] {
        [self.center_x, self.center_y, self.width, self.height]
    }
}

/// Texture-space rectangle sampled by the background shader.
pub(super) struct FieldBackgroundTextureRect {
    /// Left source texel in texture pixels.
    pub(super) x: u32,
    /// Top source texel in texture pixels.
    pub(super) y: u32,
    /// Width in texture pixels.
    pub(super) width: u32,
    /// Height in texture pixels.
    pub(super) height: u32,
}

impl FieldBackgroundTextureRect {
    /// Returns shader tile-data values for the texture-space rectangle.
    fn to_tile_data(&self) -> [f32; 4] {
        [
            self.x as f32,
            self.y as f32,
            self.width as f32,
            self.height as f32,
        ]
    }
}

/// Color operation selector for background shader input.
pub(super) enum BackgroundColorOperation {
    /// Keeps RGB unchanged.
    Unchanged,
    /// Scales RGB by 25 percent before additive output.
    Quarter,
}

impl BackgroundColorOperation {
    /// Returns the shader selector for this color operation.
    fn to_shader_value(&self) -> f32 {
        match self {
            Self::Unchanged => 0.0,
            Self::Quarter => 2.0,
        }
    }
}

/// Output operation selector for background shader alpha output.
pub(super) enum BackgroundOutputOperation {
    /// Masks transparent pixels and writes cutout output.
    Cutout,
    /// Emits premultiplied-style additive output.
    Additive,
    /// Emits alpha-blended output.
    Blend,
}

impl BackgroundOutputOperation {
    /// Returns the shader selector for this output operation.
    fn to_shader_value(&self) -> f32 {
        match self {
            Self::Cutout => 0.0,
            Self::Additive => 1.0,
            Self::Blend => 2.0,
        }
    }
}

/// Palette source used by background shader sampling.
pub(super) enum BackgroundPaletteSource {
    /// Uses a fixed active palette texture row.
    ActiveRow {
        /// Active palette texture row.
        palette_row: u8,
    },
    /// Reads palette row and direct-color tags from the source texture.
    TaggedHybrid,
}

impl BackgroundPaletteSource {
    /// Returns the shader selector for this palette source.
    fn to_shader_value(&self) -> f32 {
        match self {
            Self::ActiveRow { palette_row } => f32::from(*palette_row),
            Self::TaggedHybrid => -1.0,
        }
    }
}

/// Creates a centered unit quad used by background materials.
pub(super) fn field_background_mesh() -> Mesh {
    Mesh::from(Rectangle::new(1.0, 1.0))
}

/// Creates tile-data bytes for a background tile.
pub(super) fn field_background_tile_data(params: FieldBackgroundTileDataParams) -> Vec<u8> {
    let mut data = Vec::with_capacity(
        FIELD_BACKGROUND_TILE_DATA_ROWS_PER_TILE * FIELD_BACKGROUND_TILE_DATA_BYTES_PER_ROW,
    );
    append_field_background_tile_data(&mut data, params);
    data
}

/// Appends tile-data bytes for a background tile to an existing buffer.
pub(super) fn append_field_background_tile_data(
    data: &mut Vec<u8>,
    params: FieldBackgroundTileDataParams,
) {
    push_tile_data_row(data, params.field_rect.to_tile_data());
    push_tile_data_row(data, params.source_rect.to_tile_data());
    push_tile_data_row(
        data,
        [
            params.color_operation.to_shader_value(),
            params.alpha_multiplier,
            params.output_operation.to_shader_value(),
            params.palette_source.to_shader_value(),
        ],
    );
    push_tile_data_row(data, [params.submitted_renderer_depth, 0.0, 0.0, 0.0]);
}

/// Writes a field rectangle to an existing tile-data image row.
pub(super) fn write_field_background_tile_rect(
    image: &mut Image,
    tile_index: usize,
    field_rect: &FieldBackgroundFieldRect,
) -> Result<(), String> {
    let Some(data) = image.data.as_mut() else {
        return Err("background tile-data image has no CPU data".to_string());
    };
    let row_index = tile_index * FIELD_BACKGROUND_TILE_DATA_ROWS_PER_TILE;
    let start = row_index * FIELD_BACKGROUND_TILE_DATA_BYTES_PER_ROW;
    let end = start + FIELD_BACKGROUND_TILE_DATA_BYTES_PER_ROW;
    let Some(row) = data.get_mut(start..end) else {
        return Err("background tile-data row is outside the image".to_string());
    };
    write_tile_data_row(row, field_rect.to_tile_data());
    Ok(())
}

/// Writes submitted transformed renderer depth to an existing tile-data image row.
///
/// `submitted_renderer_depth` is normalized transformed renderer depth in
/// `[0, 1]` units.
pub(super) fn write_field_background_tile_depth(
    image: &mut Image,
    tile_index: usize,
    submitted_renderer_depth: f32,
) -> Result<(), String> {
    let Some(data) = image.data.as_mut() else {
        return Err("background tile-data image has no CPU data".to_string());
    };
    let row_index = tile_index * FIELD_BACKGROUND_TILE_DATA_ROWS_PER_TILE + 3;
    let start = row_index * FIELD_BACKGROUND_TILE_DATA_BYTES_PER_ROW;
    let end = start + FIELD_BACKGROUND_TILE_DATA_BYTES_PER_ROW;
    let Some(row) = data.get_mut(start..end) else {
        return Err("background tile-data depth row is outside the image".to_string());
    };
    write_tile_data_row(row, [submitted_renderer_depth, 0.0, 0.0, 0.0]);
    Ok(())
}

/// Appends an `Rgba32Float` tile-data texel to a byte buffer.
fn push_tile_data_row(data: &mut Vec<u8>, values: [f32; 4]) {
    for value in values {
        data.extend_from_slice(&value.to_le_bytes());
    }
}

/// Writes an `Rgba32Float` tile-data texel into an existing byte row.
fn write_tile_data_row(row: &mut [u8], values: [f32; 4]) {
    for (chunk, value) in row.chunks_exact_mut(4).zip(values) {
        chunk.copy_from_slice(&value.to_le_bytes());
    }
}

/// System parameter that marks background materials dirty after image data changes.
#[derive(SystemParam)]
pub(super) struct FieldBackgroundMaterialRefresh<'w, 's> {
    /// Background material assets that Bevy extracts into render resources.
    materials: ResMut<'w, Assets<FieldBackgroundMaterial>>,
    /// Marker for the system-param lifetime.
    _marker: PhantomData<&'s ()>,
}

impl FieldBackgroundMaterialRefresh<'_, '_> {
    /// Touches the material so Bevy refreshes texture-backed render data.
    pub(super) fn touch(&mut self, material_handle: &Handle<FieldBackgroundMaterial>) {
        let _material = self.materials.get_mut(material_handle);
    }

    /// Touches materials that use the active palette texture.
    pub(super) fn touch_palette_users(&mut self, palette_texture: &Handle<Image>) {
        for (_, material) in self.materials.iter_mut() {
            if material.palette_texture != *palette_texture {
                continue;
            }

            let _material = material;
        }
    }
}

impl Material for FieldBackgroundMaterial {
    /// Returns the Bevy alpha mode selected by the material owner.
    fn alpha_mode(&self) -> AlphaMode {
        self.alpha_mode
    }

    /// Returns the embedded background vertex shader.
    fn vertex_shader() -> ShaderRef {
        ShaderRef::Path(
            AssetPath::from_path_buf(bevy::asset::embedded_path!(
                "field_background_material.wesl"
            ))
            .with_source("embedded"),
        )
    }

    /// Returns the embedded background fragment shader.
    fn fragment_shader() -> ShaderRef {
        ShaderRef::Path(
            AssetPath::from_path_buf(bevy::asset::embedded_path!(
                "field_background_material.wesl"
            ))
            .with_source("embedded"),
        )
    }

    /// Disables prepass rendering for background material instances.
    fn enable_prepass() -> bool {
        false
    }

    /// Disables shadow casting for background material instances.
    fn enable_shadows() -> bool {
        false
    }

    /// Selects the vertex attributes consumed by the background shader and the subtractive blend.
    fn specialize(
        _pipeline: &MaterialPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        layout: &MeshVertexBufferLayoutRef,
        key: MaterialPipelineKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        if key.bind_group_data.subtractive {
            if let Some(target) = descriptor
                .fragment
                .as_mut()
                .and_then(|fragment| fragment.targets.get_mut(0))
                .and_then(Option::as_mut)
            {
                // The additive output is subtracted from the target; its alpha stays.
                target.blend = Some(BlendState {
                    color: BlendComponent {
                        src_factor: BlendFactor::One,
                        dst_factor: BlendFactor::One,
                        operation: BlendOperation::ReverseSubtract,
                    },
                    alpha: BlendComponent {
                        src_factor: BlendFactor::Zero,
                        dst_factor: BlendFactor::One,
                        operation: BlendOperation::Add,
                    },
                });
            }
        }
        let vertex_layout = layout.0.get_layout(&[
            Mesh::ATTRIBUTE_POSITION.at_shader_location(0),
            Mesh::ATTRIBUTE_UV_0.at_shader_location(1),
        ])?;
        descriptor.vertex.buffers = vec![vertex_layout];
        Ok(())
    }
}
