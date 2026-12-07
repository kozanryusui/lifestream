//! KAWAI (0x28) variable-length opcode parsing.
//!
//! `KAWAI` is the only variable-length field opcode. Its first byte after the
//! 0x28 magic is the total length (including the magic and length bytes
//! themselves, hence the minimum of 3). The next byte is a sub-opcode
//! selector, and the remaining bytes are sub-opcode-specific payload data.
//!
//! KAWAI operations control character model graphics effects such as ambient
//! lighting, transparency, texture animation, and shallow-water splashes.

use super::table::kawai;
use super::types::BinarySwitch;

use binrw::{BinRead, BinResult, Endian};
use std::io::{Cursor, Read, Seek};

/// Minimum signed KAWAI RGB channel offset in 8-bit color-channel units.
const KAWAI_RGB_OFFSET_MIN: i16 = -255;
/// Maximum signed KAWAI RGB channel offset in 8-bit color-channel units.
const KAWAI_RGB_OFFSET_MAX: i16 = 255;

/// Eye texture selector used by `KAWAI/00`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EyeTextureSelector {
    /// Selector `1`: use the model's default open-eye texture.
    Open,
    /// Selector `2`: use the loaded closed-eye texture.
    Closed,
}

impl EyeTextureSelector {
    /// Converts a raw script selector byte into a texture-applying [`EyeTextureSelector`].
    fn from_raw(raw: u8) -> Option<Self> {
        match raw {
            1 => Some(Self::Open),
            2 => Some(Self::Closed),
            _ => None,
        }
    }
}

/// Texture-changing command for `KAWAI/00` EYETX.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KawaiEyeTextureCommand {
    /// Payload prefix `[1, 1, 0]`: reset the automatic blink countdown.
    ResetAutoBlink,
    /// Script-controlled eye texture selectors for the first two eye slots.
    Set {
        /// Selector for the first eye material slot.
        first: EyeTextureSelector,
        /// Selector for the second eye material slot.
        second: EyeTextureSelector,
    },
}

/// Script-facing operation for `KAWAI/00` EYETX.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KawaiEyeTextureOperation {
    /// Payload prefix `[1, 1, 0]`: re-enable auto-blink and reset the countdown.
    ResetAutoBlink,
    /// Script-controlled eye texture selectors for the first two eye slots.
    Set {
        /// Selector for the first eye material slot.
        first: EyeTextureSelector,
        /// Selector for the second eye material slot.
        second: EyeTextureSelector,
    },
    /// Payload with a selector outside `1..=2`: disable auto-blink without changing textures.
    DisableAutoBlink {
        /// Raw selector byte for the first eye material slot.
        first_raw: u8,
        /// Raw selector byte for the second eye material slot.
        second_raw: u8,
    },
}

/// Signed RGB channel offset used by `KAWAI/02` and `KAWAI/06`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KawaiRgbOffset {
    /// Red channel offset in signed 8-bit color-channel units.
    pub red: i16,
    /// Green channel offset in signed 8-bit color-channel units.
    pub green: i16,
    /// Blue channel offset in signed 8-bit color-channel units.
    pub blue: i16,
}

/// Visibility assignment for a field-model sub-object.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KawaiSubObjectMaskPair {
    /// Flat render-object index in joint, RSD, and mesh order.
    pub index: usize,
    /// Visibility flag from the script payload.
    pub visible: bool,
}

/// Raw light color matrix used by `KAWAI/03` and `KAWAI/07`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KawaiLightColorMatrix {
    /// Color channels by row (red, green, blue) and lights by column, in byte
    /// units where `0x100` is full intensity.
    ///
    /// The payload stores the RGB color of light 0, 1 and 2 at bytes `3..=5`,
    /// `6..=8` and `9..=11`.
    pub rows: [[u8; 3]; 3],
}

/// Raw light direction matrix used by `KAWAI/03` and `KAWAI/07`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KawaiLightDirectionMatrix {
    /// Light vectors by row in Q4.12 field model units, each of length
    /// `0x1000`.
    pub rows: [[i16; 3]; 3],
}

/// Script-provided custom lighting matrix used by `KAWAI/03` and `KAWAI/07`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KawaiLightMatrix {
    /// Ambient RGB color in byte units, added to every lit vertex.
    pub ambient: [u8; 3],
    /// Light colors in byte units.
    pub color: KawaiLightColorMatrix,
    /// Light directions in Q4.12 units.
    pub direction: KawaiLightDirectionMatrix,
}

impl KawaiRgbOffset {
    /// Creates a [`KawaiRgbOffset`] when all channels are within the KAWAI range.
    fn new(red: i16, green: i16, blue: i16) -> BinResult<Self> {
        if !Self::channel_is_valid(red)
            || !Self::channel_is_valid(green)
            || !Self::channel_is_valid(blue)
        {
            return kawai_error("RGB offsets must be within -255..=255");
        }

        Ok(Self { red, green, blue })
    }

    /// Returns whether a channel is in the signed KAWAI color-channel offset range.
    fn channel_is_valid(channel: i16) -> bool {
        (KAWAI_RGB_OFFSET_MIN..=KAWAI_RGB_OFFSET_MAX).contains(&channel)
    }
}

/// Script-facing command for `KAWAI/06` LIGHT.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KawaiLightCommand {
    /// Payload state `0`: initializes the per-entity RGB offset tween.
    Setup {
        /// Starting RGB channel offset in signed 8-bit color-channel units.
        start: KawaiRgbOffset,
        /// Target RGB channel offset in signed 8-bit color-channel units.
        target: KawaiRgbOffset,
        /// Per-tick red channel delta in signed 8-bit color-channel units.
        delta_red: i16,
        /// Per-tick green channel delta in signed 8-bit color-channel units.
        delta_green: i16,
        /// Per-tick blue channel delta in signed 8-bit color-channel units.
        delta_blue: i16,
    },
    /// Payload state `1`: applies and advances the stored RGB offset tween.
    Step,
}

/// Script-facing command for `KAWAI/03` LTMAT and `KAWAI/07` LTMATP.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KawaiLightMatrixCommand {
    /// `KAWAI/03`: applies the custom lighting matrix for the current render pass.
    ApplyOnce {
        /// Custom lighting matrix in raw script units.
        matrix: KawaiLightMatrix,
    },
    /// `KAWAI/07` state `0`: stores the custom lighting matrix without applying it.
    SetupPersistent {
        /// Custom lighting matrix in raw script units.
        matrix: KawaiLightMatrix,
    },
    /// `KAWAI/07` state `1`: reapplies the stored custom lighting matrix.
    StepPersistent,
}

/// Applies the `KAWAI/06` negative-target delta correction.
fn corrected_light_delta(target: i16, delta: i16) -> i16 {
    if target < 0 && delta > 0 {
        -delta
    } else {
        delta
    }
}

/// Script-facing command for `KAWAI/0D` SHINE.
///
/// The first payload byte selects the command. The second byte in the
/// initialize and reset forms is ignored by the PC executable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KawaiShineCommand {
    /// Payload `[0, 0]`: initialize the effect.
    Initialize,
    /// Payload `[1]`: keep stepping the effect.
    Step,
    /// Payload `[2, 0]`: reset the effect.
    Reset,
}

/// Selects which shallow-water splash sub-opcode supplied the command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KawaiWaterSplashKind {
    /// `KAWAI/08`: long setup payload form used by field-specific splash scripts.
    Long,
    /// `KAWAI/09`: short setup payload form used by field-specific splash scripts.
    Short,
}

/// Script-facing command for `KAWAI/08` and `KAWAI/09` shallow-water splashes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KawaiWaterSplashCommand {
    /// Payload state `0`: stores splash tint and threshold parameters for later steps.
    Setup {
        /// KAWAI scratch slot index in script units.
        slot_index: u8,
        /// Field-specific signed threshold parameter in native field units.
        threshold: i16,
        /// Signed RGB offsets applied to model pixels below the water threshold.
        tint: KawaiRgbOffset,
        /// Tints by projected height instead of projected depth (control bit `0x04`).
        tint_by_height: bool,
    },
    /// Payload state `1`: reapplies the stored splash tint and emits splash quads.
    Step,
}

/// A parsed KAWAI sub-operation plus its raw payload bytes.
///
/// The known sub-opcode meanings are modeled as dedicated variants when their
/// payloads parse successfully. Invalid payloads for known sub-opcodes are
/// parser errors.
///
/// Explicit `UnknownXX` variants exist only for sub-opcodes that occur in FF7
/// field data but are not covered by the currently available opcode docs.
/// Any sub-opcode not listed here is captured by the [`Fallback`] variant so
/// dispatch can warn and skip execution.
///
/// [`Fallback`]: KawaiOperation::Fallback
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KawaiOperation {
    /// `KAWAI/00`: eye texture control.
    EyeTx {
        /// Script-facing EYETX operation.
        operation: KawaiEyeTextureOperation,
    },
    /// `KAWAI/01`: half-transparency control on the current entity.
    Trnsp { setting: BinarySwitch },
    /// `KAWAI/02`: ambient light control.
    Ambnt {
        /// Additive RGB channel offset in signed 8-bit color-channel units.
        offset: KawaiRgbOffset,
    },
    /// `KAWAI/03` LTMAT: immediate custom lighting matrix override.
    LightMatrix {
        /// Script-facing custom lighting command.
        command: KawaiLightMatrixCommand,
    },
    /// `KAWAI/04` NOOP04: accepted no-op.
    NoOp04 { data: Vec<u8> },
    /// `KAWAI/05` SHNFR: internal SHINE frame render helper.
    /// Not used directly from field scripts.
    ShineFrame { data: Vec<u8> },
    /// `KAWAI/06`: light control.
    Light {
        /// Script-facing LIGHT command.
        command: KawaiLightCommand,
    },
    /// `KAWAI/07` LTMATP: persistent custom lighting matrix override.
    PersistentLightMatrix {
        /// Script-facing custom lighting command.
        command: KawaiLightMatrixCommand,
    },
    /// `KAWAI/08`: shallow-water splash effect using the long setup payload form.
    WaterSplashA {
        /// Script-facing shallow-water splash command.
        command: KawaiWaterSplashCommand,
    },
    /// `KAWAI/09`: shallow-water splash effect using the short setup payload form.
    WaterSplashB {
        /// Script-facing shallow-water splash command.
        command: KawaiWaterSplashCommand,
    },
    /// `KAWAI/0A`: sub-object control.
    SbObj {
        /// Sub-object visibility assignments.
        pairs: Vec<KawaiSubObjectMaskPair>,
    },
    /// `KAWAI/0B` NOOP0B: PC no-op.
    NoOp0B { data: Vec<u8> },
    /// `KAWAI/0C` NOOP0C: PC no-op.
    NoOp0C { data: Vec<u8> },
    /// `KAWAI/0D`: shine control.
    Shine { command: KawaiShineCommand },
    /// `KAWAI/FF`: reset effect state.
    Reset,
    /// Unrecognized sub-opcode. Captures the raw payload so the parser
    /// does not fail on valid scripts containing sub-opcodes we have not
    /// yet identified.
    Fallback { sub_opcode: u8, data: Vec<u8> },
}

impl BinRead for KawaiOperation {
    type Args<'a> = ();

    fn read_options<R: Read + Seek>(
        reader: &mut R,
        endian: Endian,
        (): Self::Args<'_>,
    ) -> BinResult<Self> {
        let length = u8::read_options(reader, endian, ())?;
        if length < 3 {
            let position = reader.stream_position().unwrap_or_default();
            return Err(binrw::Error::AssertFail {
                pos: position,
                message: format!("invalid KAWAI opcode length: {length}"),
            });
        }

        let sub_opcode = u8::read_options(reader, endian, ())?;
        let payload_len = usize::from(length - 3);
        let mut data = vec![0; payload_len];
        reader.read_exact(&mut data)?;

        let operation = match sub_opcode {
            kawai::EYETX => Self::eye_texture_command(&data)?,
            kawai::TRNSP => Self::transparency_command(&data, endian)?,
            kawai::AMBNT => Self::ambient_command(&data)?,
            kawai::LTMAT => Self::light_matrix_command(&data)?,
            kawai::NOOP04 => Self::NoOp04 { data },
            kawai::SHNFR => Self::ShineFrame { data },
            kawai::LIGHT => Self::light_command(&data)?,
            kawai::LTMATP => Self::persistent_light_matrix_command(&data)?,
            kawai::WSPLSA => Self::water_splash_command(KawaiWaterSplashKind::Long, &data)?,
            kawai::WSPLSB => Self::water_splash_command(KawaiWaterSplashKind::Short, &data)?,
            kawai::SBOBJ => Self::sub_object_mask_command(&data)?,
            kawai::NOOP0B => Self::NoOp0B { data },
            kawai::NOOP0C => Self::NoOp0C { data },
            kawai::SHINE => Self::shine_command(&data)?,
            kawai::RESET => Self::reset_command(&data)?,
            _ => Self::Fallback { sub_opcode, data },
        };

        Ok(operation)
    }
}

impl KawaiOperation {
    /// Builds a [`KawaiOperation::EyeTx`] operation from a raw payload.
    fn eye_texture_command(data: &[u8]) -> BinResult<Self> {
        let operation = match data {
            [1, 1, 0, _] => KawaiEyeTextureOperation::ResetAutoBlink,
            [first, second, _, _] => {
                match (
                    EyeTextureSelector::from_raw(*first),
                    EyeTextureSelector::from_raw(*second),
                ) {
                    (Some(first), Some(second)) => KawaiEyeTextureOperation::Set { first, second },
                    _ => KawaiEyeTextureOperation::DisableAutoBlink {
                        first_raw: *first,
                        second_raw: *second,
                    },
                }
            }
            _ => {
                return kawai_error("eye texture payload must be 4 bytes");
            }
        };

        Ok(Self::EyeTx { operation })
    }

    /// Builds a [`KawaiOperation::Trnsp`] operation from a raw payload.
    fn transparency_command(data: &[u8], endian: Endian) -> BinResult<Self> {
        match data {
            [raw] => {
                let mut cursor = Cursor::new([*raw]);
                let setting = BinarySwitch::read_options(&mut cursor, endian, ())?;
                Ok(Self::Trnsp { setting })
            }
            _ => kawai_error("invalid transparency payload"),
        }
    }

    /// Builds a [`KawaiOperation::Ambnt`] operation from a raw payload.
    fn ambient_command(data: &[u8]) -> BinResult<Self> {
        if data.len() != 7 {
            return kawai_error("ambient payload must be 7 bytes");
        }

        let red = i16::from_le_bytes([data[0], data[1]]);
        let green = i16::from_le_bytes([data[2], data[3]]);
        let blue = i16::from_le_bytes([data[4], data[5]]);
        let offset = KawaiRgbOffset::new(red, green, blue)?;

        Ok(Self::Ambnt { offset })
    }

    /// Builds a [`KawaiOperation::LightMatrix`] operation from a raw payload.
    fn light_matrix_command(data: &[u8]) -> BinResult<Self> {
        Ok(Self::LightMatrix {
            command: KawaiLightMatrixCommand::ApplyOnce {
                matrix: light_matrix_from_payload(data)?,
            },
        })
    }

    /// Builds a [`KawaiOperation::Light`] operation from a raw payload.
    fn light_command(data: &[u8]) -> BinResult<Self> {
        let Some(state) = data.first() else {
            return kawai_error("light payload must include a state byte");
        };

        let command = match state {
            0 => {
                if data.len() != 21 {
                    return kawai_error("light setup payload must be 21 bytes");
                }

                let start_red = i16::from_le_bytes([data[2], data[3]]);
                let start_green = i16::from_le_bytes([data[4], data[5]]);
                let start_blue = i16::from_le_bytes([data[6], data[7]]);
                let start = KawaiRgbOffset::new(start_red, start_green, start_blue)?;

                let target_red = i16::from_le_bytes([data[8], data[9]]);
                let target_green = i16::from_le_bytes([data[10], data[11]]);
                let target_blue = i16::from_le_bytes([data[12], data[13]]);
                let target = KawaiRgbOffset::new(target_red, target_green, target_blue)?;

                let raw_delta_red = i16::from_le_bytes([data[14], data[15]]);
                let raw_delta_green = i16::from_le_bytes([data[16], data[17]]);
                let raw_delta_blue = i16::from_le_bytes([data[18], data[19]]);
                let delta_red = corrected_light_delta(target.red, raw_delta_red);
                let delta_green = corrected_light_delta(target.green, raw_delta_green);
                let delta_blue = corrected_light_delta(target.blue, raw_delta_blue);

                KawaiLightCommand::Setup {
                    start,
                    target,
                    delta_red,
                    delta_green,
                    delta_blue,
                }
            }
            1 => KawaiLightCommand::Step,
            _ => {
                return kawai_error("light state byte must be 0 or 1");
            }
        };

        Ok(Self::Light { command })
    }

    /// Builds a [`KawaiOperation::PersistentLightMatrix`] operation from a raw payload.
    fn persistent_light_matrix_command(data: &[u8]) -> BinResult<Self> {
        let Some(state) = data.first() else {
            return kawai_error("persistent light-matrix payload must include a state byte");
        };

        let command = match state {
            0 => {
                if data.len() != 32 {
                    return kawai_error("persistent light-matrix setup payload must be 32 bytes");
                }

                KawaiLightMatrixCommand::SetupPersistent {
                    matrix: light_matrix_from_payload(&data[2..])?,
                }
            }
            1 => KawaiLightMatrixCommand::StepPersistent,
            _ => {
                return kawai_error("persistent light-matrix state byte must be 0 or 1");
            }
        };

        Ok(Self::PersistentLightMatrix { command })
    }

    /// Builds a [`KawaiOperation::WaterSplashA`] or [`KawaiOperation::WaterSplashB`] operation.
    fn water_splash_command(kind: KawaiWaterSplashKind, data: &[u8]) -> BinResult<Self> {
        let Some(state) = data.first() else {
            return kawai_error("water-splash payload must include a state byte");
        };

        let command = match state {
            0 => {
                let expected_len = match kind {
                    KawaiWaterSplashKind::Long => 27,
                    KawaiWaterSplashKind::Short => 11,
                };
                if data.len() != expected_len {
                    return kawai_error("water-splash setup payload length is invalid");
                }

                let threshold = i16::from_le_bytes([data[2], data[3]]);
                let red = i16::from_le_bytes([data[4], data[5]]);
                let green = i16::from_le_bytes([data[6], data[7]]);
                let blue = i16::from_le_bytes([data[8], data[9]]);
                let tint = KawaiRgbOffset::new(red, green, blue)?;

                KawaiWaterSplashCommand::Setup {
                    slot_index: data[1],
                    threshold,
                    tint,
                    tint_by_height: data[10] & 0x04 != 0,
                }
            }
            1 => {
                if data.len() != 1 {
                    return kawai_error("water-splash step payload must be [1]");
                }
                KawaiWaterSplashCommand::Step
            }
            _ => {
                return kawai_error("water-splash state byte must be 0 or 1");
            }
        };

        Ok(match kind {
            KawaiWaterSplashKind::Long => Self::WaterSplashA { command },
            KawaiWaterSplashKind::Short => Self::WaterSplashB { command },
        })
    }

    /// Builds a [`KawaiOperation::SbObj`] operation from a raw payload.
    fn sub_object_mask_command(data: &[u8]) -> BinResult<Self> {
        let Some(count) = data.first() else {
            return kawai_error("sub-object mask payload must include a pair count");
        };
        let expected_len = 1 + usize::from(*count) * 2;
        if data.len() != expected_len {
            return kawai_error("sub-object mask payload length must match its pair count");
        }

        let mut pairs = Vec::<KawaiSubObjectMaskPair>::with_capacity(usize::from(*count));
        for chunk in data[1..].chunks_exact(2) {
            let [index, value] = chunk else {
                return kawai_error("sub-object mask pair must be two bytes");
            };
            pairs.push(KawaiSubObjectMaskPair {
                index: usize::from(*index),
                visible: *value != 0,
            });
        }

        Ok(Self::SbObj { pairs })
    }

    /// Builds a [`KawaiOperation::Shine`] operation from a raw payload.
    fn shine_command(data: &[u8]) -> BinResult<Self> {
        let command = match data {
            [0, 0] => KawaiShineCommand::Initialize,
            [1] => KawaiShineCommand::Step,
            [2, 0] => KawaiShineCommand::Reset,
            _ => {
                return kawai_error("shine payload must be [0, 0], [1], or [2, 0]");
            }
        };

        Ok(Self::Shine { command })
    }

    /// Builds a [`KawaiOperation::Reset`] operation from a raw payload.
    fn reset_command(data: &[u8]) -> BinResult<Self> {
        match data {
            [] => Ok(Self::Reset),
            _ => kawai_error("invalid reset payload"),
        }
    }
}

/// Builds a custom lighting matrix from the 30-byte `KAWAI/03` payload body.
fn light_matrix_from_payload(data: &[u8]) -> BinResult<KawaiLightMatrix> {
    if data.len() != 30 {
        return kawai_error("light-matrix payload must be 30 bytes");
    }

    let ambient = [data[0], data[1], data[2]];
    let mut color_rows = [[0u8; 3]; 3];
    for (channel, row) in color_rows.iter_mut().enumerate() {
        for (light, value) in row.iter_mut().enumerate() {
            *value = data[3 + light * 3 + channel];
        }
    }

    let mut direction_rows = [[0i16; 3]; 3];
    for (index, chunk) in data[12..30].chunks_exact(2).enumerate() {
        let [low, high] = chunk else {
            return kawai_error("light-matrix direction entry must be two bytes");
        };
        direction_rows[index / 3][index % 3] = i16::from_le_bytes([*low, *high]);
    }

    Ok(KawaiLightMatrix {
        ambient,
        color: KawaiLightColorMatrix { rows: color_rows },
        direction: KawaiLightDirectionMatrix {
            rows: direction_rows,
        },
    })
}

/// Returns a parse failure for malformed payload data in a known KAWAI sub-opcode.
fn kawai_error<T>(message: &str) -> BinResult<T> {
    Err(binrw::Error::AssertFail {
        pos: 0,
        message: String::from(message),
    })
}
