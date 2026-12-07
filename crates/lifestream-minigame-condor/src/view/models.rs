//! Draws the unit, projectile, marker and shop models.
//!
//! Each unit draws the model frame of its animation. A pool of mesh entities
//! takes the mesh parts of the tick's draws in order. Dying units draw in a
//! flat red that fades with their death counter; the range markers draw in a
//! flat dark red.
//!
//! # Coordinate space
//!
//! Draws place models in camera space: X right, Y down, Z forward, with the
//! focal length as the unit depth. Units stand at their walk position minus
//! the scroll plus `(0x60, 0x198)`, which projects them onto their map
//! pixel. Camera-space X then shifts by the distance between the game view
//! center and the center of the [`ViewFrame`]. The Bevy camera looks down -Z
//! with Y up, so camera space converts as `(x, -y, -z)`; rotations
//! `Rx * Ry * Rz` of native angles become `Quat::from_euler(XYZ, x, -y, -z)`.
//!
//! The heading turn about Y takes the opposite sign of that mapping: with the
//! mapping a unit walking right faces left. Which part of the original draw
//! path flips the turn is not identified.

use super::{scene_entity, scene_layer, ViewFrame};
use crate::{
    assets::CondorAssets,
    sim::{
        hud::{CURSOR_MARKER, FACING_MARKER, RANGE_MARKER},
        shop::{STRENGTH_SLOTS, WHEEL_SLOT},
        unit::Unit,
        CondorSim, UiMode,
    },
};
use lifestream_fixed::Q12;
use lifestream_render::model::{ModelLightingMode, ModelMaterial};

use bevy::{camera::visibility::NoFrustumCulling, prelude::*};
use lifestream_formats::minigame::condor::UnitKind;
use std::{collections::HashMap, f32::consts::TAU};

/// Offset of camera-space units from walk positions minus the scroll.
const VIEW_OFFSET: [f32; 2] = [96.0, 408.0];
/// Rows of the view in which units draw.
const VIEW_ROWS: i16 = 0xf0;
/// Half width of the game view in pixels.
const GAME_HALF_WIDTH: f32 = 160.0;
/// Flat color of the range markers.
const MARKER_RED: [u8; 3] = [0x80, 0, 0];
/// Strength model positions by strength row and slot: visible, X and Y.
const STRENGTH_TABLE: [[(bool, i16, i16); 3]; 3] = [
    [(true, 0x22, 0x15), (true, 0xc, 0x15), (false, 0, 0)],
    [(true, 0xc, 0x15), (false, 0, 0), (true, 0x22, 0x18)],
    [(false, 0, 0), (true, 0x22, 0x15), (true, 0xc, 0x18)],
];

/// Holds a model draw.
struct ModelDraw {
    /// Unit type.
    kind: usize,
    /// Model frame.
    frame: usize,
    /// Transform in Bevy axes.
    transform: Transform,
    /// Flat color: red, green and blue.
    tint: Option<[u8; 3]>,
}

/// Marks a pooled model entity.
#[derive(Component)]
pub(crate) struct ModelEntity;

/// Holds the model entities and the flat color materials.
#[derive(Resource, Default)]
pub(crate) struct ModelView {
    /// Pooled entities.
    entities: Vec<Entity>,
    /// Flat color materials by color.
    tints: HashMap<[u8; 3], Handle<ModelMaterial>>,
}

/// Returns radians of an angle in `0x1000` units per turn.
fn radians(angle: i32) -> f32 {
    angle as f32 * TAU / 4096.0
}

/// Returns the Bevy rotation of the native marker angles: the X tilt first,
/// then the Y and Z turns, `Rz(z) * Ry(y) * Rx(-x)`.
///
/// The tilt lays the marker models on the ground before their turn, so the
/// range marker turns on the ground with the facing of its unit.
fn marker_rotation(angles: [i32; 3]) -> Quat {
    Quat::from_euler(
        EulerRot::ZYX,
        radians(angles[2]),
        radians(angles[1]),
        -radians(angles[0]),
    )
}

/// Returns the Bevy rotation of native `Rx * Ry * Rz` angles.
fn rotation(angles: [i32; 3]) -> Quat {
    Quat::from_euler(
        EulerRot::XYZ,
        radians(angles[0]),
        -radians(angles[1]),
        -radians(angles[2]),
    )
}

/// Returns the Bevy translation of a camera-space position.
fn to_bevy(position: Vec3) -> Vec3 {
    Vec3::new(position.x, -position.y, -position.z)
}

/// Returns the model scale of Q12 scale values.
fn scale(unit: &Unit) -> Vec3 {
    Vec3::new(
        unit.scale[0] as f32,
        unit.scale[1] as f32,
        unit.scale[2] as f32,
    ) / 4096.0
}

/// Returns the camera-space position of a unit's walk position with the
/// view frame shift.
fn view_position(unit: &Unit, scroll: [i16; 2], shift: f32) -> Vec3 {
    Vec3::new(
        f32::from(unit.walk[0].wrapping_sub(scroll[0])) + VIEW_OFFSET[0] + shift,
        f32::from(unit.walk[1].wrapping_sub(scroll[1])) + VIEW_OFFSET[1],
        f32::from(unit.walk[2]),
    )
}

/// Returns a draw of a unit at a camera-space position with native angles
/// and the heading turn about Y that the module passes.
fn draw(unit: &Unit, position: Vec3, turn: Quat, heading: i32, tint: Option<[u8; 3]>) -> ModelDraw {
    ModelDraw {
        kind: unit.kind.index(),
        frame: usize::from(unit.frame),
        transform: Transform {
            translation: to_bevy(position),
            rotation: turn * rotation([0, -heading, 0]),
            scale: scale(unit),
        },
        tint,
    }
}

/// Returns the model draws of the tick.
fn draws(sim: &CondorSim, frame: &ViewFrame) -> Vec<ModelDraw> {
    let mut list = Vec::new();
    let scroll = sim.scroll;
    let shift = frame.game_offset(scroll[0]) + GAME_HALF_WIDTH - frame.width / 2.0;
    let columns = frame.left..=frame.left + frame.width;
    for (slot, unit) in sim.units.iter().enumerate().take(40) {
        if !unit.active() {
            continue;
        }
        let [x, y] = [unit.position[0], unit.position[1]];
        // Units draw in the rows the module draws and the columns of the view.
        if y > scroll[1] + VIEW_ROWS || y < scroll[1] || !columns.contains(&f32::from(x)) {
            continue;
        }
        let angles = [
            i32::from(unit.rotation[0]),
            i32::from(unit.rotation[1]),
            i32::from(unit.rotation[2]),
        ];
        let x_angle = if slot < 20 { -angles[0] } else { angles[0] };
        let tint = (unit.death != 0 && sim.dying == Some(slot))
            .then(|| [unit.death.wrapping_mul(2), 0, 0]);
        list.push(draw(
            unit,
            view_position(unit, scroll, shift),
            rotation([x_angle, -angles[1], angles[2]]),
            -i32::from(unit.draw_heading as i16),
            tint,
        ));
    }
    for unit in sim.units.iter().take(0x34).skip(40) {
        if !unit.active() {
            continue;
        }
        let [rx, ry, rz] = unit.rotation.map(i32::from);
        let y_angle = if unit.kind == UnitKind::Shot && !(0x401..=0xbff).contains(&ry) {
            -ry
        } else {
            ry
        };
        list.push(draw(
            unit,
            view_position(unit, scroll, shift),
            rotation([-rx, y_angle, rz]),
            -i32::from(unit.draw_heading as i16),
            None,
        ));
    }
    for slot in [FACING_MARKER, RANGE_MARKER, CURSOR_MARKER] {
        let Some(unit) = sim.units.get(slot).filter(|unit| unit.active()) else {
            continue;
        };
        let [rx, ry, rz] = unit.rotation.map(i32::from);
        // The range marker takes its Y and Z angles swapped.
        let angles = if slot == RANGE_MARKER {
            [-rx, -rz, -ry]
        } else {
            [-rx, ry, -rz]
        };
        let tint = (slot != CURSOR_MARKER).then_some(MARKER_RED);
        list.push(draw(
            unit,
            view_position(unit, scroll, shift),
            marker_rotation(angles),
            i32::from(unit.draw_heading as i16),
            tint,
        ));
    }
    if sim.mode == UiMode::Shop {
        // The shop screen stays centered in the view.
        shop_draws(sim, &mut list);
    }
    list
}

/// Adds the shop wheel and strength model draws.
fn shop_draws(sim: &CondorSim, list: &mut Vec<ModelDraw>) {
    let view = rotation(sim.shop.view_rotation.map(i32::from));
    let view_scale = Q12(i32::from(sim.focal)).to_f32();
    for unit in sim.units.iter().take(0x3f).skip(WHEEL_SLOT) {
        if !unit.active() {
            continue;
        }
        let walk = Vec3::new(
            f32::from(unit.walk[0]),
            f32::from(unit.walk[1]),
            f32::from(unit.walk[2]),
        );
        // The wheel position turns with the shop view in Bevy axes.
        let turned = view * (to_bevy(walk) * view_scale);
        let translation = turned + to_bevy(Vec3::new(0.0, 0.0, sim.shop.view_depth as f32));
        let [rx, ry, rz] = unit.rotation.map(i32::from);
        list.push(ModelDraw {
            kind: unit.kind.index(),
            frame: usize::from(unit.frame),
            transform: Transform {
                translation,
                rotation: rotation([-rx, -ry, rz])
                    * rotation([0, i32::from(unit.draw_heading as i16), 0]),
                scale: scale(unit),
            },
            tint: None,
        });
    }
    let Some(row) = usize::from(sim.shop.strength_row)
        .checked_sub(1)
        .and_then(|row| STRENGTH_TABLE.get(row))
    else {
        return;
    };
    for (slot, (visible, x, y)) in STRENGTH_SLOTS.iter().zip(row) {
        let Some(unit) = sim
            .units
            .get(*slot)
            .filter(|unit| unit.active() && *visible)
        else {
            continue;
        };
        let position = Vec3::new(
            f32::from(*x) * 2.0,
            f32::from(*y) * 2.0 + 10.0,
            f32::from(unit.walk[2]) + 2010.0,
        );
        let [rx, ry, rz] = unit.rotation.map(i32::from);
        list.push(draw(unit, position, rotation([rx, -ry, rz]), 0, None));
        if let Some(last) = list.last_mut() {
            last.transform.rotation *= rotation([0, 0, i32::from(unit.draw_heading as i16)]);
        }
    }
}

/// Copies the model draws of the tick into the pooled entities.
pub(crate) fn sync(
    commands: &mut Commands,
    view: &mut ModelView,
    sim: &CondorSim,
    frame: &ViewFrame,
    assets: &CondorAssets,
    materials: &mut Assets<ModelMaterial>,
    entities: &mut Query<
        (
            &mut Visibility,
            &mut Transform,
            &mut Mesh3d,
            &mut MeshMaterial3d<ModelMaterial>,
        ),
        With<ModelEntity>,
    >,
) {
    let mut index = 0;
    for model in draws(sim, frame) {
        let Some(parts) = assets
            .models
            .get(model.kind)
            .and_then(|frames| frames.get(model.frame))
        else {
            continue;
        };
        for part in parts {
            let material = match model.tint {
                Some(color) => tint_material(view, materials, color),
                None => part.material.clone(),
            };
            while view.entities.len() <= index {
                let entity = commands
                    .spawn((
                        ModelEntity,
                        Mesh3d(part.mesh.clone()),
                        MeshMaterial3d(material.clone()),
                        Transform::default(),
                        Visibility::Hidden,
                        NoFrustumCulling,
                        scene_layer(),
                        scene_entity(),
                    ))
                    .id();
                view.entities.push(entity);
            }
            if let Some(entity) = view.entities.get(index) {
                if let Ok((mut visibility, mut transform, mut mesh, mut handle)) =
                    entities.get_mut(*entity)
                {
                    *visibility = Visibility::Inherited;
                    *transform = model.transform;
                    if mesh.0 != part.mesh {
                        mesh.0 = part.mesh.clone();
                    }
                    if handle.0 != material {
                        handle.0 = material.clone();
                    }
                }
            }
            index += 1;
        }
    }
    for entity in view.entities.iter().skip(index) {
        if let Ok((mut visibility, _, _, _)) = entities.get_mut(*entity) {
            *visibility = Visibility::Hidden;
        }
    }
}

/// Returns the flat color material of a color.
fn tint_material(
    view: &mut ModelView,
    materials: &mut Assets<ModelMaterial>,
    color: [u8; 3],
) -> Handle<ModelMaterial> {
    view.tints
        .entry(color)
        .or_insert_with(|| {
            let mut material = ModelMaterial::new(AlphaMode::Opaque, 1.0, 0.0, None);
            material.set_lighting_mode(ModelLightingMode::Unlit);
            let [r, g, b] = color.map(|channel| f32::from(channel) / 255.0);
            material.uniform.display_mix = Vec4::new(r, g, b, 1.0);
            materials.add(material)
        })
        .clone()
}
