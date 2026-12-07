//! Parses battle assets and projects action mechanics and presentation choices.
//!
//! Parsers retain native units and typed resource roles. Scene loaders select the
//! appropriate container layout and convert coordinates when creating runtime assets.

pub mod action;

mod camera;

pub use camera::{
    CameraActor, CameraBank, CameraBankImage, CameraInstruction, CameraLane, CameraPoint,
    CameraScript, CameraScriptEntry, CameraScriptPair, CameraStarts, CameraWordDuration,
    CameraWordEasing, CameraWordEntry, CameraWordInstruction, CameraWordOperation,
    CameraWordProgram, CameraWordSchema,
};

mod ai_arena;

pub use ai_arena::{AiArenaLayout, AiGroupScripts, AiScriptArena, AiScriptEntry, AiScriptGroup};

mod actor;

pub use actor::{
    ActorCameraAnchor, ActorCameraSettings, ActorModelSettings, ActorScriptLayout,
    ActorScriptMetadata, ActorScripts, ActorShadow, ActorShadowOffset, Disappearance, ModelClass,
    StreamSlot,
};

mod actor_program;

pub use actor_program::{
    actor_byte, decode_actor_instruction, scan_actor_marker, ActorControl, ActorInstruction,
    ActorInstructionEntry, ActorMotion, ActorMovement, ActorPresentation, GunfireWindow,
};

mod descriptor;
mod direct;
mod direct_file;

pub use direct::DirectEnemy;
pub use direct_file::{DirectFile, DirectJoint, DirectJoints};

mod stage_package;

pub use stage_package::{DirectStage, IndexedTim};

mod lmd;

pub use lmd::{LmdColor, LmdDisplacement, LmdFace, LmdMesh, LmdTexturedFace};

mod motion;

pub use motion::{
    ForcedDelta, MotionBank, MotionEncoding, MotionPayload, MotionPose, PackedMotion, RecordStream,
};

mod sprite;
mod stage;

pub use sprite::{SpriteFlip, SpriteGroup, SpriteRecord, SpriteTable, SpriteVersion};

pub use descriptor::{DescriptorFile, JointParent, JointRecord, ModelDescriptor, ModelJoint};
pub use stage::{StageDrawStyle, StagePresentation};
