//! Numeric counter window content rendering.
//!
//! A dialog slot can show a decimal counter with the clock digit glyphs. The
//! script host writes the counter state into [`DialogHost`];
//! [`ui_update_number_windows`] rebuilds the digit glyphs of a visible window
//! when that state or the window size changes. The counter appears whenever
//! the slot has a window, so it can be set before the window opens.

use super::*;

/// Upper bound for the shown digit count.
const MAX_DIGITS: u8 = 8;

/// Counter state of a dialog slot.
///
/// Scripts set the position, value and digit count independently. A window
/// restore resets the position and digit count and keeps the value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WindowNumber {
    /// Top-left corner of the first digit in window-local logical UI pixels,
    /// or [`None`] when the slot shows no counter.
    pub position: Option<(u8, u8)>,
    /// Counter value; the window shows its last [`WindowNumber::digits`]
    /// decimal digits with leading zeros.
    pub value: u32,
    /// Shown digit count. Counts above 8 show 8 digits; 0 shows none.
    pub digits: u8,
}

impl Default for WindowNumber {
    /// Returns a hidden counter with value 0 and 6 digits.
    fn default() -> Self {
        Self {
            position: None,
            value: 0,
            digits: 6,
        }
    }
}

/// Marker component for a counter digit glyph.
#[derive(Component, Debug)]
pub struct NumberGlyph {
    /// Window root entity that owns the glyph.
    root: Entity,
}

/// Counter layout that the glyphs of a window root show.
#[derive(Component, Debug, PartialEq, Eq)]
pub struct NumberShown {
    /// Counter state at glyph construction.
    number: WindowNumber,
    /// Window width in logical UI pixels at glyph construction.
    width: u16,
    /// Window height in logical UI pixels at glyph construction.
    height: u16,
}

/// Rebuilds the counter glyphs of every dialog window whose counter state changed.
///
/// Runs in `Update` after the fixed tick applied the script commands. Each
/// digit is a clock digit glyph; digits stand 16 logical UI pixels apart.
pub fn ui_update_number_windows(
    mut commands: Commands,
    host: Res<DialogHost>,
    gui: Res<GuiResources>,
    mut meshes: ResMut<Assets<Mesh>>,
    windows: Query<(
        Entity,
        &DialogWindow,
        &DialogContent,
        Option<&Children>,
        Option<&NumberShown>,
    )>,
    content_roots: Query<(), With<UiWindowContentRoot>>,
    glyphs: Query<(Entity, &NumberGlyph)>,
) {
    for (root, dialog_window, content, children, shown) in &windows {
        let number = &host.slot(&dialog_window.window).number;
        let wanted = NumberShown {
            number: *number,
            width: content.width,
            height: content.height,
        };
        if shown == Some(&wanted) {
            continue;
        }

        for (entity, glyph) in &glyphs {
            if glyph.root == root {
                commands.entity(entity).despawn();
            }
        }
        commands.entity(root).insert(wanted);

        let Some((x, y)) = number.position else {
            continue;
        };
        let Some(content_root) = find_content_root(children, &content_roots) else {
            warn!(
                "Counter skipped because window {:?} has no content root",
                dialog_window.window
            );
            continue;
        };
        let digit_width = gui.clock.digits[0].width;
        let mut cursor_x = -(f32::from(content.width) / 2.0) + f32::from(x);
        let top_y = f32::from(content.height) / 2.0 - f32::from(y);
        // Counter glyphs draw on the camera of the dialog window that holds them.
        let layer = UiWindowId::FieldDialog(dialog_window.window).render_layers();
        let digits = number.digits.min(MAX_DIGITS);

        commands.entity(content_root).with_children(|parent| {
            for place in (0..digits).rev() {
                let digit = (number.value / 10u32.pow(u32::from(place))) % 10;
                let glyph = gui.clock.glyph_for_digit(digit as u8);
                parent.spawn((
                    NumberGlyph { root },
                    Mesh2d(meshes.add(glyph.build_quad_mesh())),
                    MeshMaterial2d::<UiGlyphMaterial>(gui.clock.material.clone()),
                    Transform::from_xyz(
                        cursor_x + digit_width / 2.0,
                        top_y - glyph.height / 2.0,
                        0.0,
                    ),
                    Visibility::Inherited,
                    layer.clone(),
                ));
                cursor_x += digit_width;
            }
        });
    }
}
