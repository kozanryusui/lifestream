//! Converts script operands into physical entity mutations.
//!
//! The host receives native units after the command's byte/word narrowing and
//! angle masking. No physical state is retained by this conversion.

use crate::{host::entity::EntityCommand, opcode::native::entity::EntityOpcode};

/// Lowers commands that only mutate the selected entity's physical state.
pub(in crate::execute) fn lower(opcode: &EntityOpcode, [a, b, _, _]: [i32; 4]) -> EntityCommand {
    match opcode {
        EntityOpcode::SetSpeed | EntityOpcode::SetSpeed16 => EntityCommand::Speed {
            value: a as u8,
            times_sixteen: *opcode == EntityOpcode::SetSpeed16,
        },
        EntityOpcode::SetFacing => EntityCommand::Facing(((a & 0xff) << 4) as u16),
        EntityOpcode::SetMesh => EntityCommand::Mesh { x: a, z: b },
        EntityOpcode::SetPosition => EntityCommand::Local {
            x: (a & 0x1fff) as u16,
            z: (b & 0x1fff) as u16,
        },
        EntityOpcode::SetOffsetStep => EntityCommand::OffsetStep(a as i8),
        EntityOpcode::SetOffset => EntityCommand::Offset(a as i16),
        EntityOpcode::RestorePosition => EntityCommand::RestorePosition,
        EntityOpcode::SetAnimation => EntityCommand::Animation {
            clip: a as i8,
            repeat: b != 0,
        },
        EntityOpcode::FaceZone => EntityCommand::FaceZone(a),
        EntityOpcode::MoveDirection => EntityCommand::Direction(((a & 0xff) << 4) as u16),
        EntityOpcode::Show | EntityOpcode::Hide => {
            EntityCommand::Hidden(*opcode == EntityOpcode::Hide)
        }
        EntityOpcode::SetAltitudeStep => EntityCommand::AltitudeStep(a as i8),
        EntityOpcode::SetAltitude => EntityCommand::Altitude(a),
    }
}
