//! Mutable bitmap text components live here.
//!
//! Menu systems update component values on stable text roots. The shared
//! update system replaces only glyph descendants when a value changes. Plain
//! text uses normal layout, while glyph strips preserve fixed slot advances.
//! Rainbow and flash glyphs receive the markers the text effect systems animate.

use super::{
    effects::{FlashGlyph, RainbowGlyph, UiRainbowRate, DIALOG_RAINBOW_RATE},
    layout::{layout_plain_text, GlyphEffect},
    visual::glyph_visual,
    UiTextStyle,
};
use crate::resources::{FontColor, GuiResources, UiArtSet};

use bevy::camera::visibility::RenderLayers;
use bevy::prelude::*;
use lifestream_formats::common::text::{Field as FieldText, Text};
use std::slice;

/// Mutable proportional bitmap text stored on a stable root entity.
#[derive(Component, Debug, Clone)]
pub struct UiTextRun {
    /// Printable field-text value owned by this run.
    pub text: Text<FieldText>,
    /// Font color and kerning used by glyph layout.
    pub style: UiTextStyle,
    /// Draw context that selects the glyph widths.
    pub art: UiArtSet,
}

/// Limits the width of a [`UiTextRun`] in logical UI pixels.
///
/// Owners insert it on the root before the text is laid out. A wider run narrows
/// evenly and keeps its height, for labels in columns that the original fixes.
#[derive(Component, Debug, Clone, Copy)]
pub struct UiTextFit {
    /// Widest run in logical UI pixels.
    pub max_width: f32,
}

/// Mutable fixed-advance bitmap glyph bytes stored on a stable root entity.
#[derive(Component, Debug, Clone)]
pub struct UiGlyphStrip {
    /// Printable menu-text bytes; each character fills a slot, also one of two bytes.
    pub bytes: Vec<u8>,
    /// Horizontal slot advance in logical UI pixels.
    pub advance: f32,
    /// Font palette used by every visible glyph.
    pub color: FontColor,
    /// Draw context that selects the glyph widths.
    pub art: UiArtSet,
}

/// Marks a glyph child produced and replaced by [`ui_update_mutable_text`].
///
/// The marker remains authoritative until the glyph or its text root
/// is despawned. Unmarked children under the root survive text updates.
#[derive(Component)]
pub struct UiMutableGlyph;

/// Rebuilds changed text-run glyph descendants during runtime [`Update`].
pub fn ui_update_mutable_text(
    mut commands: Commands,
    gui: Res<GuiResources>,
    mut meshes: ResMut<Assets<Mesh>>,
    text_runs: Query<
        (
            Entity,
            &UiTextRun,
            &RenderLayers,
            Option<&Children>,
            Option<&UiRainbowRate>,
            Option<&UiTextFit>,
        ),
        Changed<UiTextRun>,
    >,
    glyph_strips: Query<
        (Entity, &UiGlyphStrip, &RenderLayers, Option<&Children>),
        Changed<UiGlyphStrip>,
    >,
    glyph_children: Query<(), With<UiMutableGlyph>>,
) {
    for (root, run, layer, children, rainbow, fit) in &text_runs {
        despawn_glyph_children(&mut commands, children, &glyph_children);
        let mut glyphs = layout_plain_text(
            &run.text.text,
            &gui,
            &run.style.color,
            run.style.kerning,
            &run.art,
        );
        if let Some(fit) = fit {
            let width = glyphs
                .iter()
                .map(|glyph| glyph.x + glyph.width)
                .fold(0.0_f32, f32::max);
            if width > fit.max_width {
                let narrowing = fit.max_width / width;
                for glyph in &mut glyphs {
                    glyph.x *= narrowing;
                    glyph.width *= narrowing;
                }
            }
        }
        let rainbow = rainbow.map_or(DIALOG_RAINBOW_RATE, |rate| rate.steps_per_second);
        spawn_layout_glyphs(
            &mut commands,
            &mut meshes,
            &gui,
            layer,
            root,
            glyphs,
            0.0,
            rainbow,
        );
    }

    for (root, strip, layer, children) in &glyph_strips {
        despawn_glyph_children(&mut commands, children, &glyph_children);
        // A character can span two bytes, so the slots follow the parsed characters.
        let mut bytes = strip.bytes.clone();
        bytes.push(0xFF);
        let Ok(text) = Text::<FieldText>::parse(&bytes) else {
            continue;
        };
        for (slot, character) in text.text.iter().enumerate() {
            let glyphs = layout_plain_text(
                slice::from_ref(character),
                &gui,
                &strip.color,
                super::TextKerning::Normal,
                &strip.art,
            );
            spawn_layout_glyphs(
                &mut commands,
                &mut meshes,
                &gui,
                layer,
                root,
                glyphs,
                slot as f32 * strip.advance,
                DIALOG_RAINBOW_RATE,
            );
        }
    }
}

/// Removes glyph children owned by a text root.
fn despawn_glyph_children(
    commands: &mut Commands,
    children: Option<&Children>,
    glyph_children: &Query<(), With<UiMutableGlyph>>,
) {
    let Some(children) = children else {
        return;
    };
    for child in children.iter() {
        if glyph_children.get(child).is_ok() {
            commands.entity(child).despawn();
        }
    }
}

/// Spawns laid-out glyph quads beneath a text root.
///
/// Rainbow glyphs step through the font colors at `rainbow` steps per second.
fn spawn_layout_glyphs(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    gui: &GuiResources,
    layer: &RenderLayers,
    root: Entity,
    glyphs: Vec<super::layout::GlyphData>,
    x_offset: f32,
    rainbow: f32,
) {
    for glyph in glyphs {
        let Some((uv, material)) = glyph_visual(&glyph, gui) else {
            continue;
        };
        let mesh = meshes.add(uv.build_quad_mesh(glyph.width, glyph.height));
        let mut child = commands.spawn((
            UiMutableGlyph,
            Mesh2d(mesh),
            Transform::from_xyz(
                x_offset + glyph.x + glyph.width / 2.0,
                -glyph.y - glyph.height / 2.0,
                0.0,
            ),
            layer.clone(),
        ));
        material.insert(&mut child);
        let child = child.id();
        match &glyph.effect {
            GlyphEffect::Rainbow { char_index } => {
                commands.entity(child).insert(RainbowGlyph {
                    char_index: *char_index,
                    steps_per_second: rainbow,
                });
            }
            GlyphEffect::Flash => {
                commands.entity(child).insert(FlashGlyph);
            }
            GlyphEffect::None => {}
        }
        commands.entity(root).add_child(child);
    }
}
