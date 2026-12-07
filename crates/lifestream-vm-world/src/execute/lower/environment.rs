//! Converts camera and environmental script arguments to host intent.
//!
//! Simulation owns cadence and interpolation. This conversion preserves native
//! signed step values while narrowing colors and packed mode selectors.

use crate::{
    host::presentation::{
        camera::{CameraAutomation, CameraCommand, CameraMode, MinimapMode},
        environment::{ChocoboColor, EnvironmentCommand, SubmarineColor, TerrainStage},
        PresentationCommand,
    },
    opcode::native::environment::EnvironmentOpcode,
};
use anyhow::Result;

/// Lowers camera, zone, palette, and terrain-presentation changes.
pub(in crate::execute) fn lower(
    opcode: &EnvironmentOpcode,
    [a, b, c, _]: [i32; 4],
) -> Result<PresentationCommand> {
    Ok(match opcode {
        EnvironmentOpcode::CameraModes => PresentationCommand::Camera(CameraCommand::Modes {
            camera: CameraMode::from_raw((a & 3) as u8)?,
            minimap: MinimapMode::from_raw(((a >> 2) & 3) as u8)?,
        }),
        EnvironmentOpcode::CameraAutomation => {
            PresentationCommand::Camera(CameraCommand::Automation(CameraAutomation::from_raw(a)?))
        }
        EnvironmentOpcode::CameraYaw | EnvironmentOpcode::CameraSnap => {
            PresentationCommand::Camera(CameraCommand::Yaw {
                angle: (a.wrapping_shl(4) & 0xfff) as u16,
                snap: *opcode == EnvironmentOpcode::CameraSnap,
            })
        }
        EnvironmentOpcode::CameraYawSpeed => PresentationCommand::Camera(CameraCommand::YawStep(a)),
        EnvironmentOpcode::CameraTiltSpeed => {
            PresentationCommand::Camera(CameraCommand::TiltStep(a))
        }
        EnvironmentOpcode::CameraDistanceSpeed => {
            PresentationCommand::Camera(CameraCommand::DistanceStep(a))
        }
        EnvironmentOpcode::Shake => PresentationCommand::Camera(CameraCommand::Shake(a != 0)),
        EnvironmentOpcode::SelectZone => {
            PresentationCommand::Environment(EnvironmentCommand::SelectZone {
                zone: a,
                active: (b != -1).then_some(b != 0),
            })
        }
        EnvironmentOpcode::ZoneMesh => {
            PresentationCommand::Environment(EnvironmentCommand::ZoneMesh { x: a, z: b })
        }
        EnvironmentOpcode::ZonePosition => {
            PresentationCommand::Environment(EnvironmentCommand::ZoneLocal {
                x: (a & 0x1fff) as u16,
                z: (b & 0x1fff) as u16,
            })
        }
        EnvironmentOpcode::ZoneLight => {
            PresentationCommand::Environment(EnvironmentCommand::Light([a as u8, b as u8, c as u8]))
        }
        EnvironmentOpcode::ZoneRadii => {
            PresentationCommand::Environment(EnvironmentCommand::Radii { width: a, inner: b })
        }
        EnvironmentOpcode::ZoneSky1 | EnvironmentOpcode::ZoneSky2 => {
            PresentationCommand::Environment(EnvironmentCommand::Sky {
                upper: *opcode == EnvironmentOpcode::ZoneSky1,
                color: [a as u8, b as u8, c as u8],
            })
        }
        EnvironmentOpcode::TerrainReplacement => PresentationCommand::Environment(
            EnvironmentCommand::TerrainStage(TerrainStage::from_raw(u8::try_from(a)?)),
        ),
        EnvironmentOpcode::ChocoboColor => PresentationCommand::Environment(
            EnvironmentCommand::ChocoboColor(ChocoboColor::from_raw(a)?),
        ),
        EnvironmentOpcode::SubmarineColor => PresentationCommand::Environment(
            EnvironmentCommand::SubmarineColor(SubmarineColor::from_raw(a)?),
        ),
        EnvironmentOpcode::EnvironmentState => {
            PresentationCommand::Environment(EnvironmentCommand::Meteor(a != 0))
        }
    })
}
