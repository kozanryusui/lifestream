//! Commands that field scripts send to the host.
//!
//! Commands are grouped by domain. Each domain has a [`FieldHost`](crate::FieldHost)
//! method that receives its command enum.

pub mod animation;
pub mod background;
pub mod battle;
pub mod camera;
pub mod common;
pub mod entity;
pub mod entity_command;
pub mod fade;
pub mod kawai;
pub mod map;
pub mod movement;
pub mod movie;
pub mod operation;
pub mod party;
pub mod quirk;
pub mod sound;
pub mod ui;

pub use animation::AnimationCommand;
pub use background::BackgroundCommand;
pub use battle::BattleCommand;
pub use camera::{
    CameraBoundsBehavior, CameraCommand, CameraFollowMode, CameraMovement, CameraShake,
    CameraTarget,
};
pub use common::FieldRotation;
pub use entity::{
    AnimationCompletionMode, AnimationFrameSelection, AnimationPlaybackMode, InterpolationCurve,
    LadderKey, MoveTarget, MovementSpeed,
};
pub use entity_command::{EntityCommand, EntityModelDefaults, LineTriggerUpdate};
pub use fade::FadeCommand;
pub use kawai::{
    EyeTextureSelector, KawaiCommand, KawaiEyeTextureCommand, KawaiLightColorMatrix,
    KawaiLightCommand, KawaiLightDirectionMatrix, KawaiLightMatrix, KawaiLightMatrixCommand,
    KawaiRgbOffset, KawaiShineCommand, KawaiSubObjectMaskPair, KawaiWaterSplashCommand,
};
pub use map::{MapCommand, MapJumpSpawn};
pub use movement::MovementCommand;
pub use movie::MovieCommand;
pub use operation::{EntityOperationKind, OperationCommand};
pub use party::PartyCommand;
pub use quirk::QuirkCommand;
pub use sound::SoundCommand;
pub use ui::UiCommand;
