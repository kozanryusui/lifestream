//! Defines actor responses whose instructions belong to the engine.
//!
//! Stream selection chooses these static instructions before model-table lookup.
//! Execution uses the actor's motion and placement owners, then returns to its
//! model-defined idle stream. The definitions contain typed operations.

use crate::actor::placement::ActorRole;

use lifestream_formats::battle::{
    ActorControl, ActorInstruction, ActorMovement, ActorPresentation,
};

/// Selects an instruction executed by an engine-defined actor response.
#[derive(Clone)]
pub(crate) enum InternalInstruction {
    /// Executes motion, placement or control through the ordinary actor driver.
    Actor(
        /// Immutable operation supplied by the response definition.
        ActorInstruction,
    ),
    /// Copies the executing actor's displayed horizontal position into its home.
    LatchHome,
    /// Makes the executing actor's model eligible for display again.
    RestoreDisplay,
}

/// Publishes an enemy death snapshot and starts its model-selected disappearance.
///
/// The wait lets result delivery publish statuses before disappearance eligibility is checked.
static ENEMY_DEATH: &[InternalInstruction] = &[
    InternalInstruction::Actor(ActorInstruction::Presentation {
        operation: ActorPresentation::ResultSnapshot { delay: 0 },
    }),
    InternalInstruction::Actor(ActorInstruction::Control {
        operation: ActorControl::SetWait { duration: 1 },
    }),
    InternalInstruction::Actor(ActorInstruction::Control {
        operation: ActorControl::Wait,
    }),
    InternalInstruction::Actor(ActorInstruction::Presentation {
        operation: ActorPresentation::EligibleFormationVisual,
    }),
    InternalInstruction::Actor(ActorInstruction::Control {
        operation: ActorControl::ReturnIdle,
    }),
];

/// Publishes self-target Poison damage and releases the actor after result delivery.
static POISON: &[InternalInstruction] = &[
    InternalInstruction::Actor(ActorInstruction::Presentation {
        operation: ActorPresentation::ResultSnapshot { delay: 0 },
    }),
    InternalInstruction::Actor(ActorInstruction::Control {
        operation: ActorControl::SetWait { duration: 1 },
    }),
    InternalInstruction::Actor(ActorInstruction::Control {
        operation: ActorControl::Wait,
    }),
    InternalInstruction::Actor(ActorInstruction::Control {
        operation: ActorControl::ReturnIdle,
    }),
];

/// Prepares and starts Death Sentence's effect before returning to idle.
static DEATH_SENTENCE: &[InternalInstruction] = &[
    InternalInstruction::Actor(ActorInstruction::Control {
        operation: ActorControl::PrepareEffect,
    }),
    InternalInstruction::Actor(ActorInstruction::Control {
        operation: ActorControl::LoopAnchor,
    }),
    InternalInstruction::Actor(ActorInstruction::Control {
        operation: ActorControl::SetWait { duration: 1 },
    }),
    InternalInstruction::Actor(ActorInstruction::Control {
        operation: ActorControl::Wait,
    }),
    InternalInstruction::Actor(ActorInstruction::Control {
        operation: ActorControl::RetryPreparation,
    }),
    InternalInstruction::Actor(ActorInstruction::Control {
        operation: ActorControl::StartEffect,
    }),
    InternalInstruction::Actor(ActorInstruction::Control {
        operation: ActorControl::ReturnIdle,
    }),
];

/// Releases a party status response after a facing update and a 15 Hz wait.
static PARTY_STATUS: &[InternalInstruction] = &[
    InternalInstruction::Actor(ActorInstruction::Movement {
        operation: ActorMovement::FaceArrangement,
    }),
    InternalInstruction::Actor(ActorInstruction::Control {
        operation: ActorControl::SetWait { duration: 1 },
    }),
    InternalInstruction::Actor(ActorInstruction::Control {
        operation: ActorControl::Wait,
    }),
    InternalInstruction::Actor(ActorInstruction::Control {
        operation: ActorControl::ReturnIdle,
    }),
];

/// Releases an enemy status response after eligible disappearance and a 15 Hz wait.
static ENEMY_STATUS: &[InternalInstruction] = &[
    InternalInstruction::Actor(ActorInstruction::Movement {
        operation: ActorMovement::FaceArrangement,
    }),
    InternalInstruction::Actor(ActorInstruction::Presentation {
        operation: ActorPresentation::EligibleFormationVisual,
    }),
    InternalInstruction::Actor(ActorInstruction::Movement {
        operation: ActorMovement::FaceArrangement,
    }),
    InternalInstruction::Actor(ActorInstruction::Control {
        operation: ActorControl::SetWait { duration: 1 },
    }),
    InternalInstruction::Actor(ActorInstruction::Control {
        operation: ActorControl::Wait,
    }),
    InternalInstruction::Actor(ActorInstruction::Control {
        operation: ActorControl::ReturnIdle,
    }),
];

/// Moves a recipient backward by six updates of 0x56 native Z units.
static BACK_ROW: &[InternalInstruction] = &[
    InternalInstruction::Actor(ActorInstruction::Movement {
        operation: ActorMovement::FaceArrangement,
    }),
    InternalInstruction::Actor(ActorInstruction::Movement {
        operation: ActorMovement::MoveXZ {
            x: 0,
            z: 0x56,
            duration: 6,
        },
    }),
    InternalInstruction::Actor(ActorInstruction::PlayMotion { motion: 6 }),
    InternalInstruction::Actor(ActorInstruction::Control {
        operation: ActorControl::SetWait { duration: 6 },
    }),
    InternalInstruction::Actor(ActorInstruction::Control {
        operation: ActorControl::Wait,
    }),
    InternalInstruction::LatchHome,
    InternalInstruction::Actor(ActorInstruction::Control {
        operation: ActorControl::ReturnIdle,
    }),
];

/// Moves a recipient forward by six updates of -0x56 native Z units.
static FRONT_ROW: &[InternalInstruction] = &[
    InternalInstruction::Actor(ActorInstruction::Movement {
        operation: ActorMovement::FaceArrangement,
    }),
    InternalInstruction::Actor(ActorInstruction::Movement {
        operation: ActorMovement::MoveXZ {
            x: 0,
            z: -0x56,
            duration: 6,
        },
    }),
    InternalInstruction::Actor(ActorInstruction::PlayMotion { motion: 6 }),
    InternalInstruction::Actor(ActorInstruction::Control {
        operation: ActorControl::SetWait { duration: 6 },
    }),
    InternalInstruction::Actor(ActorInstruction::Control {
        operation: ActorControl::Wait,
    }),
    InternalInstruction::LatchHome,
    InternalInstruction::Actor(ActorInstruction::Control {
        operation: ActorControl::ReturnIdle,
    }),
];

/// Builds a casting failure: the actor faces the target, steps in, flashes an aura,
/// shows the action label, plays its failure motions and returns home.
macro_rules! casting_failure {
    ($aura:ident) => {
        &[
            InternalInstruction::Actor(ActorInstruction::Movement {
                operation: ActorMovement::FaceTarget,
            }),
            InternalInstruction::Actor(ActorInstruction::PlayMotion { motion: 3 }),
            InternalInstruction::Actor(ActorInstruction::Movement {
                operation: ActorMovement::StepForwardDouble,
            }),
            InternalInstruction::Actor(ActorInstruction::Presentation {
                operation: ActorPresentation::$aura,
            }),
            InternalInstruction::Actor(ActorInstruction::Presentation {
                operation: ActorPresentation::DefaultActionMessage,
            }),
            InternalInstruction::Actor(ActorInstruction::PlayMotion { motion: 0x0c }),
            InternalInstruction::Actor(ActorInstruction::PlayMotion { motion: 0x0d }),
            InternalInstruction::Actor(ActorInstruction::PlayMotion { motion: 0x0e }),
            InternalInstruction::Actor(ActorInstruction::PlayMotion { motion: 0x04 }),
            InternalInstruction::Actor(ActorInstruction::Movement {
                operation: ActorMovement::RestorePosition,
            }),
            InternalInstruction::Actor(ActorInstruction::Movement {
                operation: ActorMovement::FaceArrangement,
            }),
            InternalInstruction::Actor(ActorInstruction::Control {
                operation: ActorControl::ReturnIdle,
            }),
        ]
    };
}

/// Plays a failed Magic cast with the expanding aura.
static MAGIC_FAILURE: &[InternalInstruction] = casting_failure!(ExpandingAura);

/// Plays a failed Enemy Skill cast with the contracting aura.
static ENEMY_SKILL_FAILURE: &[InternalInstruction] = casting_failure!(ContractingAura);

/// Plays a failed Summon with the orbiting aura.
static SUMMON_FAILURE: &[InternalInstruction] = casting_failure!(OrbitingAura);

/// Plays a failed Limit: a rising aura, a 25-update wait and a return home.
static LIMIT_FAILURE: &[InternalInstruction] = &[
    InternalInstruction::Actor(ActorInstruction::PlayMotion { motion: 0 }),
    InternalInstruction::Actor(ActorInstruction::Presentation {
        operation: ActorPresentation::RisingAura,
    }),
    InternalInstruction::Actor(ActorInstruction::Control {
        operation: ActorControl::SetWait { duration: 0x19 },
    }),
    InternalInstruction::Actor(ActorInstruction::Control {
        operation: ActorControl::Wait,
    }),
    InternalInstruction::Actor(ActorInstruction::Movement {
        operation: ActorMovement::RestorePosition,
    }),
    InternalInstruction::Actor(ActorInstruction::Movement {
        operation: ActorMovement::FaceArrangement,
    }),
    InternalInstruction::Actor(ActorInstruction::Control {
        operation: ActorControl::ReturnIdle,
    }),
];

/// Restores a hidden actor's display, fades its model in and returns to idle after motion zero.
///
/// The wait uses the scene wait preset, `0x0e` updates unless a stream changed it.
static REAPPEAR: &[InternalInstruction] = &[
    InternalInstruction::RestoreDisplay,
    InternalInstruction::Actor(ActorInstruction::Presentation {
        operation: ActorPresentation::Visibility { value: 0 },
    }),
    InternalInstruction::Actor(ActorInstruction::Presentation {
        operation: ActorPresentation::Appear,
    }),
    InternalInstruction::Actor(ActorInstruction::Control {
        operation: ActorControl::WaitPreset,
    }),
    InternalInstruction::Actor(ActorInstruction::Control {
        operation: ActorControl::Wait,
    }),
    InternalInstruction::Actor(ActorInstruction::PlayMotion { motion: 0 }),
    InternalInstruction::Actor(ActorInstruction::Control {
        operation: ActorControl::ReturnIdle,
    }),
];

/// Returns to idle at once.
static RETURN_IDLE: &[InternalInstruction] =
    &[InternalInstruction::Actor(ActorInstruction::Control {
        operation: ActorControl::ReturnIdle,
    })];

/// Plays motion zero and returns to idle.
static IDLE_MOTION: &[InternalInstruction] = &[
    InternalInstruction::Actor(ActorInstruction::PlayMotion { motion: 0 }),
    InternalInstruction::Actor(ActorInstruction::Control {
        operation: ActorControl::ReturnIdle,
    }),
];

/// Resolves the engine-defined responses.
///
/// | Stream | Response |
/// | --- | --- |
/// | `0x2e` | Poison, or enemy death |
/// | `0x2f` | Enemy death |
/// | `0x30` | Status change |
/// | `0x31`, `0x32` | Back and front row moves |
/// | `0x34` | Death Sentence |
/// | `0x35`..=`0x38` | Limit, Summon, Enemy Skill and Magic casting failures |
/// | `0x39` | Reappearance of a hidden model |
/// | `0x3a`, `0x3b` | Immediate idle, and motion zero before idle |
pub(in crate::actor) fn select(
    stream: u8,
    role: &ActorRole,
) -> Option<&'static [InternalInstruction]> {
    match stream {
        0x2e => Some(if matches!(role, ActorRole::Enemy) {
            ENEMY_DEATH
        } else {
            POISON
        }),
        0x2f if matches!(role, ActorRole::Enemy) => Some(ENEMY_DEATH),
        0x30 => Some(if matches!(role, ActorRole::Enemy) {
            ENEMY_STATUS
        } else {
            PARTY_STATUS
        }),
        0x31 => Some(BACK_ROW),
        0x32 => Some(FRONT_ROW),
        0x34 => Some(DEATH_SENTENCE),
        0x35 => Some(LIMIT_FAILURE),
        0x36 => Some(SUMMON_FAILURE),
        0x37 => Some(ENEMY_SKILL_FAILURE),
        0x38 => Some(MAGIC_FAILURE),
        0x39 => Some(REAPPEAR),
        0x3a => Some(RETURN_IDLE),
        0x3b => Some(IDLE_MOTION),
        _ => None,
    }
}
