//! Retains script-requested work in invocation order.
//!
//! AI host operations append accepted actions and text. Command
//! admission and presentation consume these outputs on the fixed clock. The scene
//! root owns pending outputs until consumption or teardown.

use crate::turn::command::SchedulingClass;

use bevy::prelude::*;
use lifestream_vm_battle::host::{ActionRequest, TextRequest};
use std::collections::VecDeque;

/// Selects a deferred side effect requested by an AI invocation.
#[derive(Debug)]
pub(crate) enum AiOutput {
    /// Requests battle mechanics with invocation-time targets and operands.
    Action(
        /// Host-accepted actor, target lanes, command and actual attack identity.
        ActionRequest,
    ),
    /// Requests encoded battle text in action order.
    Text {
        /// Host-accepted actor and encoded text after parameter substitution.
        request: TextRequest,
        /// Host-assigned zero-through-sixty-three argument exposed to command hooks.
        argument: u8,
    },
}

/// Retains an accepted output together with its scheduling priority.
#[derive(Debug)]
pub(crate) struct ScheduledOutput {
    /// Invocation-owned priority preserved until command or presentation admission.
    pub class: SchedulingClass,
    /// Accepted host request with its invocation-time values.
    pub output: AiOutput,
}

/// Retains outputs accepted by script execution until their consumers run.
#[derive(Component, Default)]
pub(crate) struct AiOutputs {
    /// Host-produced requests in acceptance order; consumers remove accepted entries.
    pub pending: VecDeque<ScheduledOutput>,
    /// Host-owned next message argument; accepted text advances modulo 64.
    pub(super) next_text_argument: u8,
}
