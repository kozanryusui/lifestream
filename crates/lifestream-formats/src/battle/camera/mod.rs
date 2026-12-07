//! Reads file-backed battle camera banks and typed eye/focus instructions.
//!
//! Banks own three lane pairs for each ordinary camera and a result-camera pair.
//! Parsing checks virtual pointers and decodes each script through its terminal
//! hold or stop. Runtime consumers bind actors, durations and native coordinates.

mod bank;
mod instruction;
mod words;

pub use bank::{
    CameraBank, CameraBankImage, CameraScript, CameraScriptEntry, CameraScriptPair, CameraStarts,
};
pub use instruction::{CameraActor, CameraInstruction, CameraLane, CameraPoint};
pub use words::{
    CameraWordDuration, CameraWordEasing, CameraWordEntry, CameraWordInstruction,
    CameraWordOperation, CameraWordProgram, CameraWordSchema,
};
