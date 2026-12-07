//! Gauge drawing methods live here.

use super::*;

impl LifestreamUi<'_, '_> {
    /// Draws a framed gauge with a fill of `fill_height` logical pixels and retained mutable values.
    ///
    /// The frame uses half-texel-inset atlas UVs supplied by common sprite loading.
    /// Fill offsets measure from its top-left corner in logical UI pixels. Missing
    /// palette material or non-finite frame geometry leaves the gauge absent.
    pub fn framed_gauge<Target, Point>(
        &mut self,
        commands: &mut Commands,
        target: &Target,
        frame: &UiPaletteSprite,
        fill: UiGaugeFill,
        point: Point,
        fill_offset: UiPointLowRes,
        fill_height: f32,
        z: f32,
    ) -> Option<Entity>
    where
        Target: UiDrawTarget,
        Point: UiPointCoordinates,
    {
        let source = self.glyph_materials.get(&frame.material)?;
        let atlas = &self.gui.atlas;
        let uv = &frame.sprite.uv;
        let rectangle = Vec4::new(
            (uv.u_min * atlas.width() as f32 - 0.5).round(),
            (uv.v_min * atlas.height() as f32 - 0.5).round(),
            ((uv.u_max - uv.u_min) * atlas.width() as f32 + 1.0).round(),
            ((uv.v_max - uv.v_min) * atlas.height() as f32 + 1.0).round(),
        );
        if !rectangle.is_finite()
            || rectangle.z <= 0.0
            || rectangle.w <= 0.0
            || !frame.sprite.width.is_finite()
            || frame.sprite.width <= 0.0
            || !frame.sprite.height.is_finite()
            || frame.sprite.height <= 0.0
        {
            return None;
        }
        let scale = rectangle.z / frame.sprite.width;
        if !scale.is_finite() {
            return None;
        }
        let offset = fill_offset.logical_point();
        let top = offset.y * rectangle.w / frame.sprite.height;
        let height = fill_height * rectangle.w / frame.sprite.height;
        if !offset.x.is_finite() || !top.is_finite() || !height.is_finite() {
            return None;
        }
        let mut material = UiGaugeMaterial::new(
            source.atlas_texture.clone(),
            source.palette_texture.clone(),
            rectangle,
            source.params.x.max(0.0) as usize,
            0.0,
            offset.x * scale,
            Vec4::from_array(argb_channels(fill.argb)),
        );
        material.fill_top = top;
        material.geometry.w = height;
        material.native_scale = scale;
        let point = point.logical_point();
        let entity = commands
            .spawn((
                fill,
                Mesh2d(self.meshes.add(frame.sprite.build_quad_mesh())),
                MeshMaterial2d(self.gauge_materials.add(material)),
                Transform::from_translation(target.top_left_position(
                    LogicalUiPoint {
                        x: point.x + frame.sprite.width / 2.0,
                        y: point.y + frame.sprite.height / 2.0,
                    },
                    z,
                )),
                target.render_layers().clone(),
            ))
            .id();
        if let Some(parent) = target.parent_entity() {
            commands.entity(parent).add_child(entity);
        }
        Some(entity)
    }

    /// Draws a left-aligned horizontal gauge from an authored UI point.
    ///
    /// The gauge carries a [`UiGaugeFill`], so callers can change its fill width
    /// in logical UI pixels later. Returns `None` when the atlas has no gauge palette.
    pub fn horizontal_gauge<Target, Point>(
        &mut self,
        commands: &mut Commands,
        target: &Target,
        point: Point,
        maximum_width: f32,
        fill_width: f32,
        style: &UiGaugeStyle,
        z: f32,
    ) -> Option<Entity>
    where
        Target: UiDrawTarget,
        Point: UiPointCoordinates,
    {
        let point = point.logical_point();
        let width = maximum_width.max(0.0);
        let inset = style.fill_inset();
        let fill = fill_width.clamp(0.0, width);
        let atlas = &self.gui.atlas;
        let palette_row = atlas.battle_window_palette_row(7)?;
        let frame_y = atlas.battle_window_y_offset() as f32 + 16.0;
        let frame = UiAtlasSprite {
            uv: UiAtlasUv::from_rect(
                16.0,
                frame_y,
                128.0,
                16.0,
                atlas.width() as f32,
                atlas.height() as f32,
            ),
            width: 64.0,
            height: 8.0,
        };
        let mesh = self.meshes.add(frame.build_quad_mesh());
        let material = self.gauge_materials.add(UiGaugeMaterial::new(
            atlas.atlas_texture.clone(),
            atlas.palette_texture.clone(),
            Vec4::new(16.0, frame_y, 128.0, 16.0),
            palette_row,
            fill * 2.0,
            inset * 2.0,
            style.color(),
        ));
        let center = LogicalUiPoint {
            x: point.x + 32.0,
            y: point.y + 4.0,
        };
        let mut entity_commands = commands.spawn((
            UiGaugeFill {
                width: fill,
                argb: style.argb(),
            },
            Mesh2d(mesh),
            MeshMaterial2d(material),
            Transform::from_translation(target.top_left_position(center, z)),
            target.render_layers().clone(),
        ));
        if matches!(style, UiGaugeStyle::LimitFull) {
            entity_commands.insert(UiGaugeColorCycle);
        }
        let entity = entity_commands.id();
        if let Some(parent) = target.parent_entity() {
            commands.entity(parent).add_child(entity);
        }
        Some(entity)
    }

    /// Draws a proportional character-stat underbar from an authored UI point.
    pub fn stat_underbar<Target, Point>(
        &mut self,
        commands: &mut Commands,
        target: &Target,
        point: Point,
        current: u16,
        maximum: u16,
        style: &UiStatUnderbarStyle,
        z: f32,
    ) where
        Target: UiDrawTarget,
        Point: UiPointCoordinates,
    {
        const WIDTH: f32 = 52.5;
        if maximum == 0 {
            return;
        }
        let fill = (WIDTH * f32::from(current) / f32::from(maximum)).clamp(0.0, WIDTH);
        let rects = [
            UiGradientRect::new(
                0.0,
                0.0,
                WIDTH,
                2.0,
                UiGradientCorners::from_argb(0x80500000, 0x80500000, 0x80000000, 0x80000000),
            ),
            UiGradientRect::new(
                0.0,
                0.0,
                fill,
                1.0,
                UiGradientCorners::from_argb(style.argb(), 0x80c8c8c8, style.argb(), 0x80c8c8c8),
            ),
        ];
        self.gradient_rects(
            commands,
            target,
            &rects,
            UiGradientBlendMode::Opaque,
            point,
            z,
        );
    }

    /// Draws the fixed slash sprite used between character stat values.
    pub fn stat_value_slash<Target, Point>(
        &mut self,
        commands: &mut Commands,
        target: &Target,
        point: Point,
        z: f32,
    ) where
        Target: UiDrawTarget,
        Point: UiPointCoordinates,
    {
        let atlas = &self.gui.atlas;
        let Some(material) = atlas.material_for_battle_window_palette(1).cloned() else {
            return;
        };
        let slash = UiPaletteSprite {
            sprite: UiAtlasSprite {
                uv: UiAtlasUv::from_rect(
                    176.0,
                    atlas.battle_window_y_offset() as f32,
                    8.0,
                    16.0,
                    atlas.width() as f32,
                    atlas.height() as f32,
                ),
                width: 4.0,
                height: 8.0,
            },
            material,
        };
        self.atlas_sprite(commands, target, &slash, point, z);
    }
}
