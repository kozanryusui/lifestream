//! Field VM integration for the Bevy field runtime.
//!
//! The module owns the field VM resource, script command routing, and fixed-frame
//! VM input. It borrows persistent [`GameMemory`] initialized by the game module
//! and advances the VM once per authoritative 30 Hz field frame after state update.

mod host;
mod script;
#[cfg(feature = "dev-tools")]
mod trace;

#[cfg(feature = "dev-tools")]
pub use trace::VmTrace;

pub(crate) use script::FieldScript;

use crate::{field_running, FieldDataLoadedSystems, FieldPhase, FieldVmSystems};
pub(crate) use host::{
    field_vm_apply_memory_menus, field_vm_apply_party_recoveries, field_vm_publish_palettes,
    FieldHostParams,
};
use lifestream_app::game::{GameMemory, GameRandom};
use lifestream_formats::common::text::{Field as FieldText, Text};
use lifestream_formats::MateriaId;
use lifestream_media::audio::AudioCommandMessage;

use bevy::prelude::*;
use lifestream_state::CountdownTimer;
use lifestream_state::FF7Memory;
use lifestream_vm_field::{FieldVM, HostCall, ScriptAnswers, ScriptSignal, UninitializedFieldVM};
use log::error;
use rand::RngExt;
use std::collections::HashSet;
use std::mem;

/// Holds the destination VM validated before a field transition is accepted.
#[derive(Resource)]
pub(super) struct PendingFieldVm {
    /// Destination VM consumed by data-loaded initialization; absent after consumption.
    pub(super) vm: Option<UninitializedFieldVM>,
    /// Optional startup memory committed only after destination initialization succeeds.
    pub(super) memory: Option<FF7Memory>,
}

/// Holds a destination VM already initialized against the accepted world snapshot.
#[derive(Resource)]
pub(crate) struct ReadyFieldVm {
    /// Initialized VM consumed during data-loaded setup; absent after consumption.
    pub vm: Option<FieldVM>,
    /// Recorded host calls of init scripts, replayed during the field data-loaded startup pass.
    pub calls: Vec<HostCall>,
}

/// Holds the host calls that init scripts recorded until they replay.
///
/// Initialization inserts it; [`field_vm_replay_init_calls`] consumes it in
/// [`FieldDataLoadedSystems::VmDispatch`], after the field entities exist.
#[derive(Resource)]
struct FieldInitCalls(
    /// Calls in the order the scripts made them.
    Vec<HostCall>,
);

/// Permits destination setup after its VM has replaced the previous field's VM.
///
/// Load acceptance removes this marker. Initialization installs it before content
/// setup, and finalization requires it before entering [`FieldPhase::Ready`].
#[derive(Resource)]
pub(super) struct FieldVmInitialized;

/// Resource that stores the initialized [`FieldVM`] between gameplay ticks.
#[derive(Resource)]
pub struct FieldVmResource {
    /// The loaded and initialized field VM.
    pub(crate) vm: FieldVM,
    /// Whether the VM has run a gameplay tick on this field.
    ///
    /// Starts `false` at field load and latches `true` after the first tick.
    pub(crate) ticked: bool,
}

impl FieldVmResource {
    /// Returns the name of the loaded field.
    ///
    /// This is the name inside the field file, which differs from the
    /// `maplist` name in some fields, such as `5tower` for `tower5`.
    pub fn field_name(&self) -> &str {
        self.vm.field_name()
    }

    /// Returns the `maplist` id of the loaded field.
    pub fn field_id(&self) -> u16 {
        self.vm.current_field_id()
    }

    /// Replaces the text of dialog `id` of the loaded field.
    ///
    /// The next `MESSAGE` or `ASK` of `id` shows the new text. An `id` out of
    /// range has no effect. The change lasts until the next field loads.
    pub fn replace_dialog(&mut self, id: u8, text: Text<FieldText>) {
        self.vm.replace_dialog(id, text);
    }

    /// Returns the VM-owned countdown timer snapshot for UI display.
    pub(crate) fn countdown_timer(&self) -> &CountdownTimer {
        self.vm.countdown_timer()
    }
}

/// Holds the answers of the `QUERY` opcode of patched field scripts.
///
/// The owner of the patches fills it; the default is empty. Field init passes
/// it to the init scripts, and each VM tick reads the current value, so a
/// change applies from the next tick.
#[derive(Resource, Default)]
pub struct FieldScriptAnswers(pub ScriptAnswers);

/// Selects which materia the field check of the magic, summon and command
/// materia sets counts.
///
/// The owner of the patches sets it; the field VM host reads it when a
/// script checks a set. The Bahamut set always counts materia at any AP, and
/// the set reward stays the same in both variants.
#[derive(Resource, Default, Debug, Clone, PartialEq, Eq)]
pub enum FieldMasterMateriaCheck {
    /// Counts mastered materia only, as in the original.
    #[default]
    Mastered,
    /// Counts owned materia at any AP and the materia that the player ever
    /// received, which the variant holds.
    Received(HashSet<MateriaId>),
}

/// Reports a `SIGNAL` opcode of a patched field script.
///
/// The field VM host writes it during the VM tick and in the init call replay
/// at field load. The owner of the patches reads it; nothing reads it for
/// unpatched fields, which contain no `SIGNAL`.
#[derive(Message, Debug, Clone)]
pub struct FieldScriptSignal(pub ScriptSignal);

/// Plugin that owns field VM state and advances it at 30 fps.
pub struct FieldVmPlugin;

impl Plugin for FieldVmPlugin {
    fn build(&self, app: &mut App) {
        script::register(app);
        app.init_resource::<FieldScriptAnswers>()
            .init_resource::<FieldMasterMateriaCheck>()
            .add_message::<FieldScriptSignal>();
        app.add_systems(
            OnEnter(FieldPhase::Load),
            field_vm_initialize.in_set(FieldDataLoadedSystems::VmInit),
        )
        .add_systems(
            OnEnter(FieldPhase::Load),
            (
                field_vm_replay_init_calls,
                field_vm_publish_palettes,
                field_vm_apply_memory_menus,
                field_vm_apply_party_recoveries,
            )
                .chain()
                .in_set(FieldDataLoadedSystems::VmDispatch),
        )
        .add_systems(
            FixedUpdate,
            (
                field_vm_tick,
                field_vm_publish_palettes,
                field_vm_apply_memory_menus,
                field_vm_apply_party_recoveries,
                #[cfg(feature = "dev-tools")]
                trace::field_vm_trace.run_if(resource_exists::<VmTrace>),
            )
                .chain()
                .in_set(FieldVmSystems::VmTick)
                .run_if(field_running),
        );
    }
}

/// Creates a fresh [`FieldVM`] after field data has loaded.
///
/// [`GameMemory`] is created after VFS load so startup save loading
/// can apply saved values before the first field VM runs. Field loads keep the
/// existing [`lifestream_state::FF7Memory`] and run the new field's init scripts against it so
/// save-backed state survives map jumps.
///
/// The battle and post-battle tracks of the previous field are cleared before
/// the recorded init script calls of the new field can store new ones. A map
/// jump passes the music lock of the previous field's VM to the init scripts.
fn field_vm_initialize(
    mut commands: Commands,
    ready: Option<ResMut<ReadyFieldVm>>,
    pending: Option<ResMut<PendingFieldVm>>,
    mut memory: ResMut<GameMemory>,
    mut random: ResMut<GameRandom>,
    answers: Res<FieldScriptAnswers>,
    previous: Option<Res<FieldVmResource>>,
    mut next: ResMut<NextState<FieldPhase>>,
    mut audio: MessageWriter<AudioCommandMessage>,
) {
    audio.write(AudioCommandMessage::ClearBattleMusic);
    commands.remove_resource::<FieldVmInitialized>();
    commands.remove_resource::<FieldVmResource>();
    commands.remove_resource::<ReadyFieldVm>();
    commands.remove_resource::<PendingFieldVm>();
    if let Some(mut ready) = ready {
        let Some(vm) = ready.vm.take() else {
            error!("Field destination VM has already been consumed");
            next.set(FieldPhase::Failed);
            return;
        };
        commands.insert_resource(FieldInitCalls(mem::take(&mut ready.calls)));
        commands.insert_resource(FieldVmResource { vm, ticked: false });
        commands.insert_resource(FieldVmInitialized);
        return;
    }
    let Some(mut pending) = pending else {
        error!("Field setup has no destination VM");
        next.set(FieldPhase::Failed);
        return;
    };
    let Some(vm) = pending.vm.take() else {
        error!("Field destination VM has already been consumed");
        next.set(FieldPhase::Failed);
        return;
    };
    // A map jump keeps the music lock through the destination's init scripts.
    // Startup save memory begins without a lock.
    let (initialization_memory, music_locked) = match &mut pending.memory {
        Some(snapshot) => (snapshot, false),
        None => (
            &mut memory.memory,
            previous.is_some_and(|previous| previous.vm.music_locked()),
        ),
    };
    let (vm, calls) = match vm.init(
        initialization_memory,
        music_locked,
        random.rng.random(),
        answers.0.clone(),
    ) {
        Ok(initialized) => initialized,
        Err(error) => {
            error!("Destination VM initialization failed: {error:#}");
            next.set(FieldPhase::Failed);
            return;
        }
    };
    if let Some(snapshot) = pending.memory.take() {
        memory.replace_memory(snapshot);
    }
    commands.insert_resource(FieldInitCalls(calls));
    commands.insert_resource(FieldVmResource { vm, ticked: false });
    commands.insert_resource(FieldVmInitialized);
}

/// Replays the host calls of init scripts in the data-loaded dispatch pass.
fn field_vm_replay_init_calls(
    mut commands: Commands,
    calls: Option<ResMut<FieldInitCalls>>,
    mut host: FieldHostParams,
) {
    let Some(mut calls) = calls else {
        return;
    };
    for call in mem::take(&mut calls.0) {
        call.replay(&mut host);
    }
    commands.remove_resource::<FieldInitCalls>();
}

/// Advances the field VM once per authoritative 30 Hz field frame.
///
/// Scripts read engine state and send requests through [`FieldHostParams`]
/// while they run.
fn field_vm_tick(
    mut field_vm: ResMut<FieldVmResource>,
    mut field_memory: ResMut<GameMemory>,
    answers: Res<FieldScriptAnswers>,
    mut host: FieldHostParams,
) {
    field_vm.vm.script_answers = answers.0.clone();
    host.begin_tick();
    field_vm.vm.tick(&mut field_memory.memory, &mut host);
    field_vm.ticked = true;
}

/// Returns whether the field VM has run a gameplay tick on the loaded field.
///
/// Field triggers wait for this, because the scripts of the first frame run
/// before the trigger checks. Field `ithos`, entity 0 disables the return line
/// of entity 12 in its first frame. A trigger check before that frame finds the
/// scripted spawn inside the line range and sends the player back to `itown1a`.
pub(crate) fn field_vm_ticked(field_vm: Option<Res<FieldVmResource>>) -> bool {
    field_vm.is_some_and(|field_vm| field_vm.ticked)
}
