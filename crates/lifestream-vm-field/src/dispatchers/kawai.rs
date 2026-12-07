//! KAWAI graphics-effect opcode handlers.
//!
//! `KAWAI`/`KAWIW` use a dedicated completion latch, separate from regular
//! animation completion, because their host-side execution model differs from
//! model animation playback. Known payload layouts emit typed commands, while
//! unknown sub-operations warn and complete without host work.

use crate::command::{KawaiCommand, MovementCommand};
use crate::handler_macros::{handlers, warn_state};
use crate::opcode::*;
use crate::wait_condition::WaitCondition;

handlers!(
    self;
    /// Start a KAWAI graphics operation.
    ///
    /// KAWAI completion is tracked with a dedicated ratchet so `KAWIW` only
    /// waits for the latest request.
    Kawai {op: KawaiOperation}  {
        self.current_entity_mut().runtime.completion.kawai_complete = false;
        match op {
            KawaiOperation::EyeTx { operation } => {
                match operation {
                    KawaiEyeTextureOperation::ResetAutoBlink => {
                        self.send_movement(MovementCommand::SetBlinkState {
                            entity: self.entity_idx(),
                            enabled: true,
                        });
                        self.send_kawai(KawaiCommand::ApplyEntityEyeTexture {
                            entity: self.entity_idx(),
                            command: KawaiEyeTextureCommand::ResetAutoBlink,
                        });
                    }
                    KawaiEyeTextureOperation::Set { first, second } => {
                        self.send_movement(MovementCommand::SetBlinkState {
                            entity: self.entity_idx(),
                            enabled: false,
                        });
                        self.send_kawai(KawaiCommand::ApplyEntityEyeTexture {
                            entity: self.entity_idx(),
                            command: KawaiEyeTextureCommand::Set {
                                first: *first,
                                second: *second,
                            },
                        });
                    }
                    KawaiEyeTextureOperation::DisableAutoBlink { .. } => {
                        self.send_movement(MovementCommand::SetBlinkState {
                            entity: self.entity_idx(),
                            enabled: false,
                        });
                    }
                }
                self.current_entity_mut().runtime.completion.kawai_complete = true;
            }
            KawaiOperation::Trnsp { setting } => {
                self.send_kawai(KawaiCommand::SetEntityHalfTransparency {
                    entity: self.entity_idx(),
                    enabled: setting.enabled(),
                });
                self.current_entity_mut().runtime.completion.kawai_complete = true;
            }
            KawaiOperation::Ambnt { offset } => {
                self.send_kawai(KawaiCommand::ApplyEntityAmbientColorOffset {
                    entity: self.entity_idx(),
                    offset: *offset,
                });
                self.current_entity_mut().runtime.completion.kawai_complete = true;
            }
            KawaiOperation::Light { command } => {
                self.send_kawai(KawaiCommand::ApplyEntityLight {
                    entity: self.entity_idx(),
                    command: command.clone(),
                });
                if matches!(command, KawaiLightCommand::Setup { .. }) {
                    self.current_entity_mut().runtime.completion.kawai_complete = true;
                }
            }
            KawaiOperation::LightMatrix { command } => {
                self.send_kawai(KawaiCommand::ApplyEntityLightMatrix {
                    entity: self.entity_idx(),
                    command: command.clone(),
                });
                self.current_entity_mut().runtime.completion.kawai_complete = true;
            }
            KawaiOperation::PersistentLightMatrix { command } => {
                self.send_kawai(KawaiCommand::ApplyEntityLightMatrix {
                    entity: self.entity_idx(),
                    command: command.clone(),
                });
                if matches!(command, KawaiLightMatrixCommand::SetupPersistent { .. }) {
                    self.current_entity_mut().runtime.completion.kawai_complete = true;
                }
            }
            KawaiOperation::Shine { command } => {
                self.send_kawai(KawaiCommand::ApplyEntityShine {
                    entity: self.entity_idx(),
                    command: *command,
                });
            }
            KawaiOperation::WaterSplashA { command } => {
                self.send_kawai(KawaiCommand::ApplyEntityWaterSplash {
                    entity: self.entity_idx(),
                    command: command.clone(),
                });
            }
            KawaiOperation::WaterSplashB { command } => {
                self.send_kawai(KawaiCommand::ApplyEntityWaterSplash {
                    entity: self.entity_idx(),
                    command: command.clone(),
                });
            }
            KawaiOperation::SbObj { pairs } => {
                self.send_kawai(KawaiCommand::ApplyEntitySubObjectMask {
                    entity: self.entity_idx(),
                    pairs: pairs.clone(),
                });
                self.current_entity_mut().runtime.completion.kawai_complete = true;
            }
            KawaiOperation::Reset => {
                self.send_kawai(KawaiCommand::ResetEntityKawaiEffects {
                    entity: self.entity_idx(),
                });
            }
            KawaiOperation::Fallback { sub_opcode, data } => {
                warn_state!(self, "unsupported KAWAI operation"; sub_opcode, data);
                self.current_entity_mut().runtime.completion.kawai_complete = true;
            }
            _ => {
                self.current_entity_mut().runtime.completion.kawai_complete = true;
            }
        }
    },

    /// Block until the current KAWAI graphics effect finishes.
    KawaiWait {}  {
    if !self.current_entity().runtime.completion.kawai_complete {
            self.wait(WaitCondition::kawai_animation());
        }
    },
);
