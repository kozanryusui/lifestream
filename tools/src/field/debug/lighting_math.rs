//! Calculates field-model lighting in mesh-local coordinates.

use lifestream_formats::fld::ModelData;

/// Field name that receives the hardcoded chocobo ambient-floor override.
const FARM_FIELD_NAME: &str = "farm";

/// Field-model indices patched by the field instantiation path on [`FARM_FIELD_NAME`].
const FARM_CHOCOBO_MODEL_INDICES: [usize; 4] = [3, 4, 5, 7];

/// RGB byte triplet used by the field `"farm"` chocobo ambient-floor override.
const FARM_CHOCOBO_AMBIENT_FLOOR: [u8; 3] = [128, 100, 0];

/// Formats RGB channels as a decimal triplet.
pub(super) fn color_triplet(r: u8, g: u8, b: u8) -> String {
    format!("({}, {}, {})", r, g, b)
}

/// Returns the ambient-floor bytes used for one field model.
pub(super) fn ambient_floor_for_model(
    field_name: &str,
    model_index: usize,
    model: &ModelData,
) -> [u8; 3] {
    if field_name == FARM_FIELD_NAME && FARM_CHOCOBO_MODEL_INDICES.contains(&model_index) {
        return FARM_CHOCOBO_AMBIENT_FLOOR;
    }

    [
        model.ambient_color.r,
        model.ambient_color.g,
        model.ambient_color.b,
    ]
}

/// Converts one model light vector to the current Bevy mesh-local lighting space.
pub(super) fn light_direction_to_bevy_mesh_space(raw_x: i16, raw_y: i16, raw_z: i16) -> [f32; 3] {
    [
        -f32::from(raw_x) / 4096.0,
        f32::from(raw_z) / 4096.0,
        -f32::from(raw_y) / 4096.0,
    ]
}

/// Builds the static RGB light matrix used by the current renderer.
pub(super) fn build_static_light_matrix(model: &ModelData) -> Option<LightMatrix> {
    let [light_0, light_1, light_2] = model.lights.as_slice() else {
        return None;
    };
    let direction_0 = light_direction_to_bevy_mesh_space(
        light_0.position.x,
        light_0.position.y,
        light_0.position.z,
    );
    let direction_1 = light_direction_to_bevy_mesh_space(
        light_1.position.x,
        light_1.position.y,
        light_1.position.z,
    );
    let direction_2 = light_direction_to_bevy_mesh_space(
        light_2.position.x,
        light_2.position.y,
        light_2.position.z,
    );
    let directions = LightMatrix {
        rows: [
            [direction_0[0], direction_0[1], direction_0[2]],
            [direction_1[0], direction_1[1], direction_1[2]],
            [direction_2[0], direction_2[1], direction_2[2]],
        ],
    };
    let colors = LightMatrix {
        rows: [
            [
                f32::from(light_0.color.r) / 255.0,
                f32::from(light_1.color.r) / 255.0,
                f32::from(light_2.color.r) / 255.0,
            ],
            [
                f32::from(light_0.color.g) / 255.0,
                f32::from(light_1.color.g) / 255.0,
                f32::from(light_2.color.g) / 255.0,
            ],
            [
                f32::from(light_0.color.b) / 255.0,
                f32::from(light_1.color.b) / 255.0,
                f32::from(light_2.color.b) / 255.0,
            ],
        ],
    };

    Some(colors.mul_matrix(&directions))
}

/// Applies the current minimum-channel lighting formula.
pub(super) fn lit_channel(source: u8, light: f32, ambient_floor: u8) -> u8 {
    let floor = f32::from(ambient_floor) / 255.0;
    let value = f32::from(source) * light.max(floor);
    value.round().clamp(0.0, 255.0) as u8
}

/// Returns the Euclidean length of one vector.
pub(super) fn vector_len(vector: [f32; 3]) -> f32 {
    (vector[0] * vector[0] + vector[1] * vector[1] + vector[2] * vector[2]).sqrt()
}

/// Stores a row-major 3x3 matrix for diagnostic lighting calculations.
pub(super) struct LightMatrix {
    /// Row-major matrix entries in RGB or vector space.
    pub(super) rows: [[f32; 3]; 3],
}

impl LightMatrix {
    /// Multiplies this matrix by another row-major 3x3 matrix.
    fn mul_matrix(&self, rhs: &Self) -> Self {
        let mut rows = [[0.0; 3]; 3];
        for row in 0..3 {
            for column in 0..3 {
                rows[row][column] = self.rows[row][0] * rhs.rows[0][column]
                    + self.rows[row][1] * rhs.rows[1][column]
                    + self.rows[row][2] * rhs.rows[2][column];
            }
        }
        Self { rows }
    }

    /// Multiplies this matrix by a 3-component vector.
    pub(super) fn mul_vec3(&self, rhs: [f32; 3]) -> [f32; 3] {
        [
            self.rows[0][0] * rhs[0] + self.rows[0][1] * rhs[1] + self.rows[0][2] * rhs[2],
            self.rows[1][0] * rhs[0] + self.rows[1][1] * rhs[1] + self.rows[1][2] * rhs[2],
            self.rows[2][0] * rhs[0] + self.rows[2][1] * rhs[1] + self.rows[2][2] * rhs[2],
        ]
    }
}
