//! Camera opcode handlers.
//!
//! This module handles camera movement and camera-related state:
//!
//! - **Shake**: `SHAKE` applies scripted camera shake parameters.
//! - **Scroll targets**: `SCRLO`/`SCRLC`/`SCRLA`/`SCRCC`/`SCRLP` scroll
//!   toward entities, the current PC, or party members.
//! - **2D scroll paths**: `SCR2D`/`SCR2DC`/`SCR2DL` scroll to coordinates.
//! - **Wait and offsets**: `SCRLW` waits for scroll completion. `VWOFT`
//!   applies a view-height offset before playable-character projection.
//! - **Movie camera lock**: `MVCAM` toggles whether `MOVIE` forwards `.cam` playback.

use crate::command::{
    CameraBoundsBehavior, CameraCommand, CameraFollowMode, CameraMovement, CameraShake,
    CameraTarget,
};

use crate::current_context::CurrentContext;
use crate::handler_macros::{handlers, warn_state};
use crate::host::{FieldOperation, OperationStatus};
use crate::opcode::*;
use crate::wait_condition::WaitCondition;
use lifestream_types::FrameDuration;

impl<'vm, 'step> CurrentContext<'vm, 'step> {
    /// Sends a camera move to the host.
    ///
    /// The host reports the scroll as running from this request on, so
    /// `SCRLW` waits for this move only.
    fn push_camera_move(
        &mut self,
        target: CameraTarget,
        movement: CameraMovement,
        bounds: CameraBoundsBehavior,
    ) {
        self.host().camera(CameraCommand::MoveCamera {
            target,
            movement,
            bounds,
        });
    }
}

handlers!(
    self;
    /// Instantly center on the current playable character (party leader).
    ScrCc {}  {
        self.push_camera_move(
            CameraTarget::PlayableCharacter {
                follow_mode: CameraFollowMode::FollowTarget,
            },
            CameraMovement::Instant,
            CameraBoundsBehavior::ClampToFieldBounds,
        );
    },

    /// Snap the camera to an entity.
    /// Unused in FF7. Correct behavior is unknown.
    ScrlO {entity: u8}  {
        warn_state!(self, "unused opcode executed");
        self.push_camera_move(
            CameraTarget::Entity {
                entity: self.to_entity_index(usize::from(*entity)),
                follow_mode: CameraFollowMode::FollowTarget,
            },
            CameraMovement::Instant,
            CameraBoundsBehavior::ClampToFieldBounds,
        );
    },

    /// Scroll to the current playable character (party leader) using a
    /// scripted movement style.
    ScrlC {bank: Bank, speed: u16, scroll_type: CameraScrollType}  {
        let speed = self.memory().read_u16(bank.id(), *speed);
        let movement = match scroll_type {
            CameraScrollType::Instant => CameraMovement::Instant,
            CameraScrollType::Linear => CameraMovement::Linear {
                duration: FrameDuration(speed),
            },
            CameraScrollType::Cosine => CameraMovement::Cosine {
                duration: FrameDuration(speed),
            },
        };

        let Some(entity) = self.current_playable_entity().cloned() else {
            warn_state!(self, "current playable entity is not set");
            return;
        };

        self.push_camera_move(
            CameraTarget::Entity {
                entity,
                follow_mode: CameraFollowMode::FollowTarget,
            },
            movement,
            CameraBoundsBehavior::ClampToFieldBounds,
        );
    },

    /// Scroll to a party-member slot using a scripted movement style.
    ///
    /// Resolves the party slot to a concrete entity in the VM so the
    /// host only deals with entity indices.
    ScrlP {bank: Bank, speed: u16, party_slot: PartySlot, scroll_type: CameraScrollType}  {
        let speed = self.memory().read_u16(bank.id(), *speed);
        let movement = match scroll_type {
            CameraScrollType::Instant => CameraMovement::Instant,
            CameraScrollType::Linear => CameraMovement::Linear {
                duration: FrameDuration(speed),
            },
            CameraScrollType::Cosine => CameraMovement::Cosine {
                duration: FrameDuration(speed),
            },
        };

        let Some(entity) = self.party_entity_from_slot(party_slot) else {
            warn_state!(self, "party slot {:?} has no entity", party_slot);
            return;
        };

        self.push_camera_move(
            CameraTarget::Entity {
                entity,
                follow_mode: CameraFollowMode::FollowTarget,
            },
            movement,
            CameraBoundsBehavior::ClampToFieldBounds,
        );
    },

    /// Scroll to an entity using a scripted movement style.
    ScrlA {bank: Bank, speed: u16, entity: u8, scroll_type: CameraScrollType}  {
        let speed = self.memory().read_u16(bank.id(), *speed);
        let movement = match scroll_type {
            CameraScrollType::Instant => CameraMovement::Instant,
            CameraScrollType::Linear => CameraMovement::Linear {
                duration: FrameDuration(speed),
            },
            CameraScrollType::Cosine => CameraMovement::Cosine {
                duration: FrameDuration(speed),
            },
        };

        self.push_camera_move(
            CameraTarget::Entity {
                entity: self.to_entity_index(usize::from(*entity)),
                follow_mode: CameraFollowMode::FollowTarget,
            },
            movement,
            CameraBoundsBehavior::ClampToFieldBounds,
        );
    },

    /// Instantly scroll to explicit coordinates.
    Scr2D {banks: BankPair, target_x: i16, target_y: i16}  {
        let target_x = self.memory().read_i16(banks.high(), *target_x);
        let target_y = self.memory().read_i16(banks.low(), *target_y);

        self.push_camera_move(
            CameraTarget::Coordinates {
                x: target_x,
                y: target_y,
            },
            CameraMovement::Instant,
            CameraBoundsBehavior::AllowOutOfBounds,
        );
    },

    /// Linearly scroll to explicit coordinates.
    Scr2Dl {xy_banks: BankPair, speed_bank: LowNibbleBank, x: i16, y: i16, speed: u16}  {
        let x = self.memory().read_i16(xy_banks.high(), *x);
        let y = self.memory().read_i16(xy_banks.low(), *y);
        let speed = self.memory().read_u16(speed_bank.id(), *speed);

        self.push_camera_move(
            CameraTarget::Coordinates {
                x,
                y,
            },
            CameraMovement::Linear {
                duration: FrameDuration(speed),
            },
            CameraBoundsBehavior::AllowOutOfBounds,
        );
    },

    /// Scroll to explicit coordinates with cosine ease-in/ease-out.
    Scr2Dc {xy_banks: BankPair, speed_bank: LowNibbleBank, x: i16, y: i16, speed: u16}  {
        let x = self.memory().read_i16(xy_banks.high(), *x);
        let y = self.memory().read_i16(xy_banks.low(), *y);
        let speed = self.memory().read_u16(speed_bank.id(), *speed);

        self.push_camera_move(
            CameraTarget::Coordinates {
                x,
                y,
            },
            CameraMovement::Cosine {
                duration: FrameDuration(speed),
            },
            CameraBoundsBehavior::AllowOutOfBounds,
        );
    },

    /// Block until the current camera scroll completes.
    ScrlW {}  {
        if self.host().status(FieldOperation::CameraScroll) == OperationStatus::Running {
            self.wait(WaitCondition::scroll());
        }
    },

    /// Shake the camera in x and y direction over a certain duration.
    ///
    /// We assume each of the first two operands is a packed bank pair: one for
    /// the X-axis values and one for the Y-axis values.
    ///
    /// For each pair, the high nibble resolves amplitude and the low nibble
    /// resolves frame count.
    Shake {x_banks: BankPair, y_banks: BankPair, shake_type: ShakeType, x_amplitude: u8, x_frames: u8, y_amplitude: u8, y_frames: u8}  {
        let x_amplitude = self.memory().read_u8(x_banks.high(), *x_amplitude);
        let x_frames = self.memory().read_u8(x_banks.low(), *x_frames);
        let y_amplitude = self.memory().read_u8(y_banks.high(), *y_amplitude);
        let y_frames = self.memory().read_u8(y_banks.low(), *y_frames);

        let shake = match shake_type {
            ShakeType::Stop => CameraShake::Stop,
            ShakeType::XAxis => CameraShake::X {
                amplitude: x_amplitude,
                duration: FrameDuration(u16::from(x_frames)),
            },
            ShakeType::YAxis => CameraShake::Y {
                amplitude: y_amplitude,
                duration: FrameDuration(u16::from(y_frames)),
            },
            ShakeType::BothAxes => CameraShake::XY {
                x_amplitude,
                x_duration: FrameDuration(u16::from(x_frames)),
                y_amplitude,
                y_duration: FrameDuration(u16::from(y_frames)),
            },
        };

        self.host().camera(CameraCommand::ShakeCamera { shake });
    },

    /// Enable or disable camera control by the FMV movie.
    MvCam {setting: MovieCameraPlayback}  {
        self.set_movie_camera_enabled(setting.enabled());
    },

    /// Set a scalar camera view-height offset that is added to the current
    /// playable character's Z before camera follow projection.
    ///
    /// Mode `0` applies the offset immediately. Mode `1` interpolates
    /// linearly from the current offset to the target. Mode `2` uses
    /// cosine ease-in/ease-out interpolation. The duration operand is
    /// truncated to its low byte, matching the original 8-bit frame count
    /// stored in the camera state block.
    VwOft {banks: BankPair, z_offset: u16, duration: u16, mode: u8}  {
        let z_offset = self.memory().read_i16(banks.high(), *z_offset as i16);
        let duration_raw = self.memory().read_u16(banks.low(), *duration) as u8;
        let transition = match mode {
            1 => CameraMovement::Linear {
                duration: FrameDuration(u16::from(duration_raw)),
            },
            2 => CameraMovement::Cosine {
                duration: FrameDuration(u16::from(duration_raw)),
            },
            _ => CameraMovement::Instant,
        };

        self.host()
            .camera(CameraCommand::SetViewHeightOffset { z_offset, transition });
    },
);
