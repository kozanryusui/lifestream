//! Host-facing input and notification types for [`crate::FieldVM`].
//!
//! These types keep the public [`crate::FieldVM`] API free from raw bitfields and
//! unchecked selector integers. Internal execution code still stores compact
//! numeric state, but the host interacts with the VM through typed
//! values that match field-script concepts such as input keys, background bits,
//! and window corners.

use crate::command::{
    AnimationCommand, BackgroundCommand, BattleCommand, CameraCommand, EntityCommand, FadeCommand,
    FieldRotation, KawaiCommand, MapCommand, MovementCommand, MovieCommand, OperationCommand,
    PartyCommand, QuirkCommand, SoundCommand, UiCommand,
};
use crate::entity::{EntityIndex, EntityPoses, EntityPosition};
use crate::trigger::TriggerRequest;
use lifestream_types::WindowId;
use std::collections::HashMap;
use std::sync::Arc;

/// A field input key used by `IFKEY`-family opcodes.
///
/// The variant names are functional and platform-neutral. They intentionally
/// avoid PlayStation button labels even when the original FF7 documentation
/// describes the same bits in controller-specific terms.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldKey {
    /// Cycle camera modes.
    Camera,
    /// Lock on or target.
    Target,
    /// Move one page up in UI contexts.
    PageUp,
    /// Move one page down in UI contexts.
    PageDown,
    /// Open or close the menu.
    Menu,
    /// Confirm the current selection.
    Confirm,
    /// Cancel the current selection.
    Cancel,
    /// Switch the active character or context.
    Switch,
    /// Open the assist/help function.
    Assist,
    /// Open the pause/start function.
    Start,
    /// Hold the up direction.
    Up,
    /// Hold the left direction.
    Left,
    /// Hold the down direction.
    Down,
    /// Hold the right direction.
    Right,
}

impl FieldKey {
    /// Returns the raw `IFKEY` bit mask for this input.
    ///
    /// Bit assignments match the original binary's bitmask builder at
    /// `0x006499f7`. Bits 9 and 10 are not real buttons: bit 9 is the
    /// IFKEY alternate-state selector, bit 10 has no input source.
    pub(crate) const fn mask(&self) -> u16 {
        match self {
            Self::Camera => 0x0001,
            Self::Target => 0x0002,
            Self::PageUp => 0x0004,
            Self::PageDown => 0x0008,
            Self::Menu => 0x0010,
            Self::Confirm => 0x0020,
            Self::Cancel => 0x0040,
            Self::Switch => 0x0080,
            Self::Assist => 0x0100,
            Self::Start => 0x0800,
            Self::Up => 0x1000,
            Self::Right => 0x2000,
            Self::Down => 0x4000,
            Self::Left => 0x8000,
        }
    }
}

/// Host-facing set of keys held during the current frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct HeldFieldKeys {
    bits: u16,
}

impl HeldFieldKeys {
    /// Builds an empty held-key set.
    pub fn empty() -> Self {
        Self::default()
    }

    /// Starts a builder for a held-key set.
    pub fn builder() -> HeldFieldKeysBuilder {
        HeldFieldKeysBuilder::new()
    }

    /// Returns the raw `IFKEY` bit mask used internally by the VM.
    pub(crate) const fn bits(&self) -> u16 {
        self.bits
    }
}

/// Builder for [`HeldFieldKeys`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct HeldFieldKeysBuilder {
    bits: u16,
}

impl HeldFieldKeysBuilder {
    /// Builds an empty builder.
    pub fn new() -> Self {
        Self::default()
    }

    /// Marks a key as held in the final set.
    pub fn hold(mut self, key: FieldKey) -> Self {
        self.bits |= key.mask();
        self
    }

    /// Finalizes the held-key set.
    pub fn build(self) -> HeldFieldKeys {
        HeldFieldKeys { bits: self.bits }
    }
}

/// A background-state byte identifier.
///
/// All `u8` values are valid because field background state stores `256` bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BackgroundStateId(u8);

impl BackgroundStateId {
    /// Builds a background-state identifier.
    pub const fn new(id: u8) -> Self {
        Self(id)
    }

    /// Returns the raw background-state byte id.
    pub(crate) const fn as_u8(&self) -> u8 {
        self.0
    }
}

/// A bit position inside a background-state byte.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BackgroundStateBit(u8);

impl BackgroundStateBit {
    /// Tries to build a background-state bit identifier.
    ///
    /// Valid values are `0..=7`.
    pub fn new(bit: u8) -> Option<Self> {
        if bit < 8 {
            return Some(Self(bit));
        }

        None
    }

    /// Returns the raw bit index.
    pub const fn as_u8(&self) -> u8 {
        self.0
    }

    /// Returns the single-bit mask for this bit index.
    pub(crate) const fn mask(&self) -> u8 {
        1u8 << self.0
    }
}

/// A window corner used by `GWCOL`.
///
/// The raw values match the opcode operand values used by FF7.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowCorner {
    /// Upper-left window corner (`0`).
    UpperLeft,
    /// Upper-right window corner (`1`).
    UpperRight,
    /// Lower-left window corner (`2`).
    LowerLeft,
    /// Lower-right window corner (`3`).
    LowerRight,
}

impl WindowCorner {
    /// Tries to build a corner from its raw opcode value.
    pub fn from_raw(raw: u8) -> Option<Self> {
        match raw {
            0 => Some(Self::UpperLeft),
            1 => Some(Self::UpperRight),
            2 => Some(Self::LowerLeft),
            3 => Some(Self::LowerRight),
            _ => None,
        }
    }

    /// Returns the raw opcode value for this corner.
    pub const fn as_u8(&self) -> u8 {
        match self {
            Self::UpperLeft => 0,
            Self::UpperRight => 1,
            Self::LowerLeft => 2,
            Self::LowerRight => 3,
        }
    }

    /// Returns the storage index for this corner.
    pub(crate) const fn as_index(&self) -> usize {
        self.as_u8() as usize
    }
}

/// A dialog text parameter slot index used by `MPARA` and `MPRA2`.
///
/// Field windows expose eight parameter slots (`0..=7`). Dialog text is
/// expected to consume these slots in increasing index order for subsequent
/// variable substitutions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WindowTextParameterIndex(u8);

impl WindowTextParameterIndex {
    /// Number of text parameter slots per field window.
    pub(crate) const COUNT: usize = 8;

    /// Tries to build a text parameter index.
    ///
    /// Valid values are `0..=7`.
    pub fn new(index: u8) -> Option<Self> {
        if usize::from(index) < Self::COUNT {
            return Some(Self(index));
        }

        None
    }

    /// Returns the raw slot index.
    pub const fn as_u8(&self) -> u8 {
        self.0
    }

    /// Returns the storage index for this slot.
    pub(crate) const fn as_index(&self) -> usize {
        self.0 as usize
    }
}

/// A stored window text parameter value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowTextParameterValue {
    /// 8-bit parameter value stored by `MPARA`.
    Byte(u8),
    /// 16-bit parameter value stored by `MPRA2`.
    Word(u16),
}

/// A resolved selection from an `ASK` dialog.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AskSelection {
    /// Window that owned the `ASK` dialog.
    pub window: WindowId,
    /// Raw selection value that should be written back to VM memory.
    pub selection: u8,
}

/// Per-entity completion notification kind accepted by the initialized [`crate::FieldVM`] API.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntityCompletionKind {
    /// Movement finished for this entity.
    Movement,
    /// Display-offset movement finished for this entity.
    DisplayOffset,
    /// Ladder movement finished for this entity.
    Ladder,
    /// Turning finished for this entity.
    Turn,
    /// Animation playback finished for this entity.
    Animation,
    /// KAWAI animation or effect finished for this entity.
    Kawai,
}

/// An entity operation that the host finished since the previous VM tick.
///
/// The host records it; the VM pulls the records through
/// [`FieldHost::entity_completions`] at the start of each tick.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntityCompletion {
    /// Script entity whose operation finished.
    pub entity: EntityIndex,
    /// Operation that finished.
    pub kind: EntityCompletionKind,
}

/// VM-wide signal that the host reports through [`FieldHost::signals`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VmSignal {
    /// A dialog window has been closed.
    DialogClosed(WindowId),
    /// A window reset removed the dialog window at once.
    ///
    /// `MESSAGE` and `ASK` opcodes that wait for the window run again and
    /// show their text anew; other waits for the window end.
    WindowReset(WindowId),
    /// An `ASK` dialog has returned a raw selection value.
    AskSelection(AskSelection),
    /// The active movie playback has completed.
    MovieComplete,
    /// The active menu request has completed.
    MenuComplete,
    /// The active battle request has returned to the field.
    BattleComplete,
}

/// Names an operation whose completion a script can wait for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldOperation {
    /// The latest camera move request.
    CameraScroll,
    /// The latest script fade request.
    Fade,
}

/// Reports whether a host operation still runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OperationStatus {
    /// The operation runs; a waiting script stays blocked.
    Running,
    /// The operation finished, or none was requested.
    Done,
}

/// Executes the field operations of scripts and supplies the host state they read.
///
/// The VM calls the host while opcodes run. A request takes effect before the
/// next instruction, but accepting a request never means it has finished:
/// scripts that wait ask [`FieldHost::status`] on later ticks.
pub trait FieldHost {
    /// Returns the keys held during the current VM tick.
    ///
    /// The VM reads it once at the start of each tick and derives pressed and
    /// released keys against the previous tick.
    fn held_keys(&mut self) -> HeldFieldKeys;
    /// Returns the movie frame shown on screen, counted from the movie start.
    fn movie_frame(&mut self) -> u16;
    /// Returns whether field music is playing.
    fn music_playing(&mut self) -> bool;
    /// Applies a camera command.
    ///
    /// A move request marks [`FieldOperation::CameraScroll`] as running until
    /// the camera reaches its target. When several moves arrive in one tick,
    /// the last one applies.
    fn camera(&mut self, command: CameraCommand);
    /// Starts a script fade.
    ///
    /// The request marks [`FieldOperation::Fade`] as running until the fade
    /// reaches its end.
    fn fade(&mut self, command: FadeCommand);
    /// Applies a movement command: placement, motion, turns, ladders,
    /// jumps, collision and player control. Completion of motions arrives
    /// through [`FieldHost::entity_completions`].
    fn movement(&mut self, command: MovementCommand);
    /// Pauses, resumes or cancels an entity operation.
    fn operation(&mut self, command: OperationCommand);
    /// Applies a battle command: battle requests, battle settings and game over.
    fn battle(&mut self, command: BattleCommand);
    /// Applies a movie command: playback and the movie skip setting.
    fn movie(&mut self, command: MovieCommand);
    /// Applies a party command: membership changes and recovery requests.
    fn party(&mut self, command: PartyCommand);
    /// Applies a compatibility quirk command.
    fn quirk(&mut self, command: QuirkCommand);
    /// Applies a map command: map jumps, exit control and the map display mode.
    fn map(&mut self, command: MapCommand);
    /// Applies a window, dialog, menu or tutorial command.
    fn ui(&mut self, command: UiCommand);
    /// Applies a sound command: music, sound effects and channel volume, pan and tempo.
    fn sound(&mut self, command: SoundCommand);
    /// Applies a background command: layer visibility, palette changes, layer depth and scrolling.
    fn background(&mut self, command: BackgroundCommand);
    /// Applies an entity command: model binding, visibility, talk and contact ranges and line triggers.
    fn entity(&mut self, command: EntityCommand);
    /// Applies a model effect command: colors, eye textures, transparency, shine, sub-object masks and the water splash.
    fn kawai(&mut self, command: KawaiCommand);
    /// Applies an animation command: playback, speed, stop and the character animation map.
    fn animation(&mut self, command: AnimationCommand);
    /// Reports whether an operation still runs.
    fn status(&mut self, operation: FieldOperation) -> OperationStatus;
    /// Returns and forgets the entity operations that finished since the previous tick.
    ///
    /// The VM calls it once at the start of each tick.
    fn entity_completions(&mut self) -> Vec<EntityCompletion>;
    /// Returns and forgets the VM-wide signals that the host reported since the previous tick.
    ///
    /// The VM calls it once at the start of each tick.
    fn signals(&mut self) -> Vec<VmSignal>;
    /// Returns and forgets the trigger conditions that the host detected since the previous tick.
    ///
    /// The VM calls it once at the start of each tick, after the signals.
    fn triggers(&mut self) -> Vec<TriggerRequest>;
    /// Returns the position of an entity, or `None` for an entity that has
    /// neither a model nor a placement.
    ///
    /// The result includes the placements of earlier opcodes in the same tick.
    fn entity_position(&self, entity: &EntityIndex) -> Option<EntityPosition>;
    /// Returns the facing of an entity, or `0` for an entity that has neither
    /// a model nor a direction command.
    ///
    /// The result includes the direction commands of earlier opcodes in the
    /// same tick.
    fn entity_direction(&self, entity: &EntityIndex) -> FieldRotation;
    /// Reports a `SIGNAL` of a patched script; the script continues at once.
    fn script_signal(&mut self, signal: ScriptSignal);
}

/// Reports a `SIGNAL` opcode of a patched field script.
///
/// Only Lifestream patches contain `SIGNAL`. The id names what the patch
/// reports, for example a location; the other fields identify the opcode for
/// diagnostics.
#[derive(Debug, Clone)]
pub struct ScriptSignal {
    /// Signal id from the opcode operand.
    pub id: u16,
    /// Field id from `maplist`.
    pub field_id: u16,
    /// Entity that ran the opcode.
    pub entity: EntityIndex,
    /// Byte offset of the opcode in the script section.
    pub offset: usize,
}

/// Holds the answers of the `QUERY` opcode by query id.
///
/// The host owns the answers and replaces them when they change. The VM reads
/// them when a `QUERY` runs, also in init scripts. A query without an answer
/// writes 0 and logs an error. Vanilla data never runs `QUERY`, so the default
/// is empty.
#[derive(Debug, Clone, Default)]
pub struct ScriptAnswers(pub Arc<HashMap<u16, u8>>);

/// A host call that init scripts made while the field loads.
///
/// Init scripts run before the host can execute host calls. The host
/// replays the recorded calls through its host at field load, in call order.
#[derive(Debug, Clone)]
pub enum HostCall {
    /// A [`FieldHost::camera`] call.
    Camera(CameraCommand),
    /// A [`FieldHost::fade`] call.
    Fade(FadeCommand),
    /// A [`FieldHost::movement`] call.
    Movement(MovementCommand),
    /// A [`FieldHost::operation`] call.
    Operation(OperationCommand),
    /// A [`FieldHost::battle`] call.
    Battle(BattleCommand),
    /// A [`FieldHost::movie`] call.
    Movie(MovieCommand),
    /// A [`FieldHost::party`] call.
    Party(PartyCommand),
    /// A [`FieldHost::quirk`] call.
    Quirk(QuirkCommand),
    /// A [`FieldHost::map`] call.
    Map(MapCommand),
    /// A [`FieldHost::ui`] call.
    Ui(UiCommand),
    /// A [`FieldHost::sound`] call.
    Sound(SoundCommand),
    /// A [`FieldHost::background`] call.
    Background(BackgroundCommand),
    /// A [`FieldHost::entity`] call.
    Entity(EntityCommand),
    /// A [`FieldHost::kawai`] call.
    Kawai(KawaiCommand),
    /// A [`FieldHost::animation`] call.
    Animation(AnimationCommand),
    /// A [`FieldHost::script_signal`] call.
    ScriptSignal(ScriptSignal),
}

impl HostCall {
    /// Executes the recorded call on `host`.
    pub fn replay(self, host: &mut dyn FieldHost) {
        match self {
            Self::Camera(command) => host.camera(command),
            Self::Fade(command) => host.fade(command),
            Self::Movement(command) => host.movement(command),
            Self::Operation(command) => host.operation(command),
            Self::Battle(command) => host.battle(command),
            Self::Movie(command) => host.movie(command),
            Self::Party(command) => host.party(command),
            Self::Quirk(command) => host.quirk(command),
            Self::Map(command) => host.map(command),
            Self::Ui(command) => host.ui(command),
            Self::Sound(command) => host.sound(command),
            Self::Background(command) => host.background(command),
            Self::Entity(command) => host.entity(command),
            Self::ScriptSignal(signal) => host.script_signal(signal),
            Self::Kawai(command) => host.kawai(command),
            Self::Animation(command) => host.animation(command),
        }
    }
}

/// Records the host calls of init scripts and answers their reads.
///
/// No keys are held, no movie runs and no music plays before the field starts.
/// Every operation reports [`OperationStatus::Done`], because init scripts do
/// not wait.
#[derive(Default)]
pub(crate) struct InitHost {
    /// Calls in the order the scripts made them.
    pub(crate) calls: Vec<HostCall>,
    /// Placements and facings of init scripts, read by later init opcodes.
    poses: EntityPoses,
}

impl FieldHost for InitHost {
    fn held_keys(&mut self) -> HeldFieldKeys {
        HeldFieldKeys::empty()
    }

    fn movie_frame(&mut self) -> u16 {
        0
    }

    fn music_playing(&mut self) -> bool {
        false
    }

    fn camera(&mut self, command: CameraCommand) {
        self.calls.push(HostCall::Camera(command));
    }

    fn fade(&mut self, command: FadeCommand) {
        self.calls.push(HostCall::Fade(command));
    }

    fn movement(&mut self, command: MovementCommand) {
        self.poses.record(&command);
        self.calls.push(HostCall::Movement(command));
    }

    fn operation(&mut self, command: OperationCommand) {
        self.calls.push(HostCall::Operation(command));
    }

    fn battle(&mut self, command: BattleCommand) {
        self.calls.push(HostCall::Battle(command));
    }

    fn movie(&mut self, command: MovieCommand) {
        self.calls.push(HostCall::Movie(command));
    }

    fn party(&mut self, command: PartyCommand) {
        self.calls.push(HostCall::Party(command));
    }

    fn quirk(&mut self, command: QuirkCommand) {
        self.calls.push(HostCall::Quirk(command));
    }

    fn map(&mut self, command: MapCommand) {
        self.calls.push(HostCall::Map(command));
    }

    fn ui(&mut self, command: UiCommand) {
        self.calls.push(HostCall::Ui(command));
    }

    fn sound(&mut self, command: SoundCommand) {
        self.calls.push(HostCall::Sound(command));
    }

    fn background(&mut self, command: BackgroundCommand) {
        self.calls.push(HostCall::Background(command));
    }

    fn entity(&mut self, command: EntityCommand) {
        self.calls.push(HostCall::Entity(command));
    }

    fn kawai(&mut self, command: KawaiCommand) {
        self.calls.push(HostCall::Kawai(command));
    }

    fn animation(&mut self, command: AnimationCommand) {
        self.calls.push(HostCall::Animation(command));
    }

    fn status(&mut self, _operation: FieldOperation) -> OperationStatus {
        OperationStatus::Done
    }

    fn entity_completions(&mut self) -> Vec<EntityCompletion> {
        Vec::new()
    }

    fn signals(&mut self) -> Vec<VmSignal> {
        Vec::new()
    }

    fn triggers(&mut self) -> Vec<TriggerRequest> {
        Vec::new()
    }

    fn entity_position(&self, entity: &EntityIndex) -> Option<EntityPosition> {
        self.poses.position(entity)
    }

    fn entity_direction(&self, entity: &EntityIndex) -> FieldRotation {
        self.poses.direction(entity)
    }

    fn script_signal(&mut self, signal: ScriptSignal) {
        self.calls.push(HostCall::ScriptSignal(signal));
    }
}
