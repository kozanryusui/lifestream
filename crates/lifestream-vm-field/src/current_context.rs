//! Per-opcode execution context for a scheduler step.
//!
//! [`CurrentContext`] keeps the currently executing entity, priority, opcode,
//! and pc explicit while a handler runs. It also owns the current step
//! control override and exposes dedicated helpers for reading and mutating the
//! current entity without repeating the current entity index at each call site.
//! This avoids storing temporary dispatch state inside entity runtime
//! structures and removes extra handler parameters for opcode and yield state.
//! Decoded operands borrow the field's immutable arena independently of mutable
//! execution state. Storage access goes through runtime owners; write and wait
//! helpers enforce their scheduling and compatibility contracts.

use crate::command::common::FieldRotation;
use crate::command::{
    AnimationCommand, BackgroundCommand, BattleCommand, EntityCommand, KawaiCommand, MapCommand,
    MovementCommand, MovieCommand, PartyCommand, SoundCommand, UiCommand,
};
use crate::entity::{EntityIndex, EntityPosition, EntitySlot};
use crate::host::FieldHost;
use crate::host_state::{HostInput, VmSignals};
use crate::opcode::{FieldOpcode, PartySlot};
use crate::runtime::{
    resolve_dialog_text, resolve_map_name_text, BackgroundState, CharacterBindings, DialogState,
    PartyChoreography, QuantizedPalette, RandomState, WindowTextParameters,
};
use crate::script::{ScriptIndex, ScriptPriority};
use crate::vm::ReadyVm;
use crate::wait_condition::{JumpWaitTarget, LocalWait, MoveWaitTarget, WaitCondition};
use lifestream_state::CountdownTimer;
use lifestream_types::{MovieId, WindowId};

use lifestream_formats::common::text::Character;
use lifestream_state::{BankId, FF7Memory};

/// Handler-controlled override for the current opcode's yield policy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum StepControl {
    /// Keep the static yield behavior from [`FieldOpcode::yields`].
    UseOpcodeDefault,
    /// Continue executing more opcodes this tick.
    Continue,
    /// Yield back to the scheduler after this opcode.
    Yield,
}

impl StepControl {
    /// Resolves a handler override against the opcode's static yield policy.
    pub(crate) fn resolve(self, opcode: &FieldOpcode) -> StepOutcome {
        match self {
            Self::UseOpcodeDefault if opcode.yields() => StepOutcome::Yield,
            Self::UseOpcodeDefault | Self::Continue => StepOutcome::Continue,
            Self::Yield => StepOutcome::Yield,
        }
    }
}

/// Scheduler-visible result of executing an opcode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum StepOutcome {
    /// The scheduler may continue with another opcode on this entity.
    Continue,
    /// The scheduler should stop executing this entity for now.
    Yield,
}

/// Mutable context for an opcode dispatch.
pub(crate) struct CurrentContext<'vm, 'step> {
    vm: &'step mut ReadyVm<'vm>,
    entity_idx: EntityIndex,
    priority: ScriptPriority,
    executing_pc: usize,
    opcode: &'step FieldOpcode,
    step_control: StepControl,
}

impl<'vm, 'step> CurrentContext<'vm, 'step> {
    /// Builds an execution context for the currently running opcode.
    pub(crate) fn new(
        vm: &'step mut ReadyVm<'vm>,
        entity_idx: EntityIndex,
        priority: ScriptPriority,
        executing_pc: usize,
        opcode: &'step FieldOpcode,
    ) -> Self {
        Self {
            vm,
            entity_idx,
            priority,
            executing_pc,
            opcode,
            step_control: StepControl::UseOpcodeDefault,
        }
    }

    /// Returns the current field name.
    pub(crate) fn field_name(&self) -> &str {
        self.vm.field_name()
    }

    /// Returns the current raw field id from `maplist`.
    pub(crate) fn current_field_id(&self) -> u16 {
        self.vm.current_field_id()
    }

    /// Returns the pre-divided field coordinate scale factor.
    /// The raw FLD header value is in 512ths; this returns `raw / 512.0`.
    pub(crate) fn field_scale(&self) -> f32 {
        self.vm.runtime.field_scale()
    }

    /// Returns per-animation speed factors for a field model.
    pub(crate) fn model_animation_speed_factors(&self, model_id: usize) -> &[u16] {
        self.vm.runtime.model_animation_speed_factors(model_id)
    }

    /// Returns the byte offset of the opcode being dispatched.
    pub(crate) fn executing_offset(&self) -> usize {
        self.vm
            .arena()
            .get(self.executing_pc)
            .map_or(0, |(offset, _)| *offset)
    }

    /// Returns the host answer of a `QUERY` id, or `None` when the host has none.
    pub(crate) fn script_answer(&self, query: u16) -> Option<u8> {
        self.vm.script_answer(query)
    }

    /// Returns the current entity index.
    pub(crate) fn entity_idx(&self) -> EntityIndex {
        self.entity_idx.clone()
    }

    /// Returns the priority currently executing the opcode.
    pub(crate) fn priority(&self) -> ScriptPriority {
        self.priority
    }

    /// Returns the opcode pc being dispatched.
    pub(crate) fn executing_pc(&self) -> usize {
        self.executing_pc
    }

    /// Returns the opcode being dispatched.
    pub(crate) fn opcode(&self) -> &'step FieldOpcode {
        self.opcode
    }

    /// Returns mutable VM memory during the current tick.
    pub(crate) fn memory(&mut self) -> &mut FF7Memory {
        self.vm.memory()
    }

    /// Resolves a field-level AKAO table index to a track id.
    pub(crate) fn akao_music_track_id(&self, index: u8) -> Option<u16> {
        self.vm.akao_music_track_id(index)
    }

    /// Returns an entity slot by validated index.
    pub(crate) fn entity(&self, entity_idx: &EntityIndex) -> &EntitySlot {
        self.vm.entity(entity_idx)
    }

    /// Returns a mutable entity slot by validated index.
    pub(crate) fn entity_mut(&mut self, entity_idx: &EntityIndex) -> &mut EntitySlot {
        self.vm.entity_mut(entity_idx)
    }

    /// Returns the entity slot currently executing the opcode.
    pub(crate) fn current_entity(&self) -> &EntitySlot {
        self.vm.entity(&self.entity_idx)
    }

    /// Returns the mutable entity slot currently executing the opcode.
    pub(crate) fn current_entity_mut(&mut self) -> &mut EntitySlot {
        self.vm.entity_mut(&self.entity_idx)
    }

    /// Computes the facing angle from the current entity toward a target entity.
    ///
    /// Returns `None` when either entity has no known position or both entities
    /// share the same XY coordinates. The returned [`FieldRotation`] uses FF7's
    /// native 0..=255 representation.
    pub(crate) fn angle_toward(&self, target: EntityIndex) -> Option<FieldRotation> {
        let self_pos = self.entity_position(&self.entity_idx())?;
        let target_pos = self.entity_position(&target)?;
        let dx = i32::from(target_pos.x) - i32::from(self_pos.x);
        let dy = i32::from(target_pos.y) - i32::from(self_pos.y);
        FieldRotation::from_delta(dx, dy)
    }

    /// Returns host-fed input for this tick.
    pub(crate) fn host_input(&self) -> &HostInput {
        self.vm.runtime.host_input()
    }

    /// Sends a animation command to the host.
    pub(crate) fn send_animation(&mut self, command: AnimationCommand) {
        self.vm.send_animation(command);
    }

    /// Sends a kawai command to the host.
    pub(crate) fn send_kawai(&mut self, command: KawaiCommand) {
        self.vm.send_kawai(command);
    }

    /// Sends a entity command to the host.
    pub(crate) fn send_entity(&mut self, command: EntityCommand) {
        self.vm.send_entity(command);
    }

    /// Sends a background command to the host.
    pub(crate) fn send_background(&mut self, command: BackgroundCommand) {
        self.vm.send_background(command);
    }

    /// Sends a sound command to the host.
    pub(crate) fn send_sound(&mut self, command: SoundCommand) {
        self.vm.send_sound(command);
    }

    /// Sends a ui command to the host.
    pub(crate) fn send_ui(&mut self, command: UiCommand) {
        self.vm.send_ui(command);
    }

    /// Sends a map command to the host.
    pub(crate) fn send_map(&mut self, command: MapCommand) {
        self.vm.send_map(command);
    }

    /// Sends a party command to the host.
    pub(crate) fn send_party(&mut self, command: PartyCommand) {
        self.vm.send_party(command);
    }

    /// Sends a movie command to the host.
    pub(crate) fn send_movie(&mut self, command: MovieCommand) {
        self.vm.send_movie(command);
    }

    /// Sends a battle command to the host.
    pub(crate) fn send_battle(&mut self, command: BattleCommand) {
        self.vm.send_battle(command);
    }

    /// Sends a movement command to the host.
    pub(crate) fn send_movement(&mut self, command: MovementCommand) {
        self.vm.send_movement(command);
    }

    /// Returns the position of an entity as the host reports it.
    pub(crate) fn entity_position(&self, entity: &EntityIndex) -> Option<EntityPosition> {
        self.vm.host.entity_position(entity)
    }

    /// Returns the facing of an entity as the host reports it.
    pub(crate) fn entity_direction(&self, entity: &EntityIndex) -> FieldRotation {
        self.vm.host.entity_direction(entity)
    }

    /// Returns the host state that scripts read.
    pub(crate) fn host(&mut self) -> &mut dyn FieldHost {
        &mut *self.vm.host
    }

    /// Returns mutable VM-owned signal latches.
    pub(crate) fn signals_mut(&mut self) -> &mut VmSignals {
        self.vm.runtime.signals_mut()
    }

    /// Returns a field quantized palette by validated slot index.
    pub(crate) fn field_palette(&self, slot: usize) -> &QuantizedPalette {
        self.vm.runtime.palettes().field_palette(slot)
    }

    /// Returns a mutable field quantized palette by validated slot index.
    pub(crate) fn field_palette_mut(&mut self, slot: usize) -> &mut QuantizedPalette {
        self.vm.runtime.palettes_mut().field_palette_mut(slot)
    }

    /// Returns an active quantized palette by validated slot index.
    pub(crate) fn active_palette(&self, slot: usize) -> &QuantizedPalette {
        self.vm.runtime.palettes().active_palette_quantized(slot)
    }

    /// Returns a mutable active quantized palette by validated slot index.
    pub(crate) fn active_palette_mut(&mut self, slot: usize) -> &mut QuantizedPalette {
        self.vm
            .runtime
            .palettes_mut()
            .active_palette_quantized_mut(slot)
    }

    /// Rebuilds the public active palette view after a quantized mutation.
    pub(crate) fn rebuild_active_palette(&mut self, slot: usize) {
        self.vm.runtime.palettes_mut().rebuild_active_palette(slot);
    }

    /// Returns character bindings.
    pub(crate) fn character_bindings(&self) -> &CharacterBindings {
        self.vm.runtime.character_bindings()
    }

    /// Returns the entity selected as the current playable actor.
    pub(crate) fn current_playable_entity(&self) -> Option<&EntityIndex> {
        self.vm.runtime.current_playable_entity()
    }

    /// Returns mutable character bindings.
    pub(crate) fn character_bindings_mut(&mut self) -> &mut CharacterBindings {
        self.vm.runtime.character_bindings_mut()
    }

    /// Stores the entity selected as the current playable actor.
    pub(crate) fn set_current_playable_entity(&mut self, entity: Option<EntityIndex>) {
        self.vm.runtime.set_current_playable_entity(entity);
    }

    /// Returns background-state storage.
    pub(crate) fn background_state(&self) -> &BackgroundState {
        self.vm.runtime.background_state()
    }

    /// Returns mutable background-state storage.
    pub(crate) fn background_state_mut(&mut self) -> &mut BackgroundState {
        self.vm.runtime.background_state_mut()
    }

    /// Returns mutable RNG state.
    pub(crate) fn random_state_mut(&mut self) -> &mut RandomState {
        self.vm.runtime.random_state_mut()
    }

    /// Returns dialog and map-name storage.
    pub(crate) fn dialog_state(&self) -> &DialogState {
        self.vm.runtime.dialog_state()
    }

    /// Returns mutable dialog and map-name storage.
    pub(crate) fn dialog_state_mut(&mut self) -> &mut DialogState {
        self.vm.runtime.dialog_state_mut()
    }

    /// Returns window text parameter storage.
    pub(crate) fn window_text_parameters(&self) -> &WindowTextParameters {
        self.vm.runtime.window_text_parameters()
    }

    /// Returns mutable window text parameter storage.
    pub(crate) fn window_text_parameters_mut(&mut self) -> &mut WindowTextParameters {
        self.vm.runtime.window_text_parameters_mut()
    }

    /// Takes the active party choreography state.
    pub(crate) fn take_party_choreography(&mut self) -> Option<PartyChoreography> {
        self.vm.runtime.take_party_choreography()
    }

    /// Stores the active party choreography state.
    pub(crate) fn set_party_choreography(&mut self, choreography: PartyChoreography) {
        self.vm.runtime.set_party_choreography(choreography);
    }

    /// Stores whether player movement input is currently enabled.
    pub(crate) fn set_movement_control_enabled(&mut self, enabled: bool) {
        self.vm.runtime.set_movement_control_enabled(enabled);
    }

    /// Returns the last [`crate::opcode::FieldOpcode::UC`] setting.
    pub(crate) fn user_control_enabled(&self) -> bool {
        self.vm.runtime.user_control_enabled()
    }

    /// Applies a [`crate::opcode::FieldOpcode::UC`] setting to movement input and stores it.
    pub(crate) fn apply_user_control(&mut self, enabled: bool) {
        self.vm.runtime.apply_user_control(enabled);
    }

    /// Stores whether automatic exit-line transitions may start.
    /// The value represents the decoded `MPJPO` raw state byte `0x36`.
    pub(crate) fn set_exit_triggers_enabled(&mut self, enabled: bool) {
        self.vm.runtime.set_exit_triggers_enabled(enabled);
    }

    /// Returns whether [`crate::opcode::FieldOpcode::Movie`] forwards selected `.cam` packet playback.
    pub(crate) fn movie_camera_enabled(&self) -> bool {
        self.vm.runtime.movie_camera_enabled()
    }

    /// Stores whether [`crate::opcode::FieldOpcode::Movie`] forwards selected `.cam` packet playback.
    pub(crate) fn set_movie_camera_enabled(&mut self, enabled: bool) {
        self.vm.runtime.set_movie_camera_enabled(enabled);
    }

    /// Returns the movie selected by the last valid `PMVIE` opcode.
    pub(crate) fn selected_movie(&self) -> Option<&MovieId> {
        self.vm.runtime.selected_movie()
    }

    /// Stores the movie selected by `PMVIE`.
    pub(crate) fn set_selected_movie(&mut self, movie: MovieId) {
        self.vm.runtime.set_selected_movie(movie);
    }

    /// Returns whether music changes are currently locked.
    pub(crate) fn music_locked(&self) -> bool {
        self.vm.runtime.music_locked()
    }

    /// Stores whether music changes are currently locked.
    pub(crate) fn set_music_locked(&mut self, locked: bool) {
        self.vm.runtime.set_music_locked(locked);
    }

    /// Returns the raw dialog text speed value.
    pub(crate) fn text_speed(&self) -> u8 {
        self.vm.memory.config().settings.message_speed
    }

    /// Stores the raw dialog text speed value.
    pub(crate) fn set_text_speed(&mut self, speed: u8) {
        self.vm.memory.settings_mut().message_speed = speed;
    }

    /// Stores the countdown timer state used for host display.
    pub(crate) fn set_countdown_timer(&mut self, timer: CountdownTimer) {
        self.vm.runtime.set_countdown_timer(timer);
    }

    /// Writes an unsigned byte and emits quirk commands for observed state changes.
    pub(crate) fn write_u8(&mut self, bank: &BankId, address: u8, value: u8) {
        self.vm.write_u8(bank, address, value);
    }

    /// Writes an unsigned 16-bit value and emits quirk commands for observed state changes.
    pub(crate) fn write_u16(&mut self, bank: &BankId, address: u8, value: u16) {
        self.vm.write_u16(bank, address, value);
    }

    /// Writes a signed 16-bit value and emits quirk commands for observed state changes.
    pub(crate) fn write_i16(&mut self, bank: &BankId, address: u8, value: i16) {
        self.vm.write_i16(bank, address, value);
    }

    /// Writes a bank slice and emits quirk commands for observed state changes.
    pub(crate) fn write_bank_slice(&mut self, bank: &BankId, offset: u8, data: &[u8]) {
        self.vm.write_bank_slice(bank, offset, data);
    }

    /// Resets field banks and emits quirk commands for observed state changes.
    pub(crate) fn reset_field_banks(&mut self) {
        self.vm.reset_field_banks();
    }

    /// Arms the current entity priority with a wait.
    ///
    /// Transient completion flags (movement, ladder, turn) are cleared when
    /// arming the corresponding wait so a stale `true` from a previous
    /// completed command does not immediately satisfy the new wait.
    pub(crate) fn wait(&mut self, wait: WaitCondition) {
        let wait = match wait {
            WaitCondition::Local(LocalWait::Movement { target, retry_pc }) => {
                self.current_entity_mut()
                    .runtime
                    .completion
                    .movement_complete = false;
                WaitCondition::Local(LocalWait::Movement { target, retry_pc })
            }
            WaitCondition::Local(LocalWait::Jump { target, retry_pc }) => {
                self.current_entity_mut()
                    .runtime
                    .completion
                    .movement_complete = false;
                WaitCondition::Local(LocalWait::Jump { target, retry_pc })
            }
            WaitCondition::Local(LocalWait::Ladder { retry_pc }) => {
                self.current_entity_mut().runtime.completion.ladder_complete = false;
                WaitCondition::Local(LocalWait::Ladder { retry_pc })
            }
            WaitCondition::Local(LocalWait::Turn) => {
                self.current_entity_mut().runtime.completion.turn_complete = false;
                WaitCondition::Local(LocalWait::Turn)
            }
            wait => wait,
        };
        let priority = self.priority;
        self.current_entity_mut().set_wait_at(priority, Some(wait));
    }

    /// Arms a MOVE-family wait for the current opcode.
    pub(crate) fn wait_movement(&mut self, target: MoveWaitTarget) {
        self.wait(WaitCondition::movement(target, self.executing_pc));
    }

    /// Arms a JUMP wait for the current opcode.
    pub(crate) fn wait_jump(&mut self, target: JumpWaitTarget) {
        self.wait(WaitCondition::jump(target, self.executing_pc));
    }

    /// Arms a ladder wait for the current opcode.
    pub(crate) fn wait_ladder(&mut self) {
        self.wait(WaitCondition::ladder(self.executing_pc));
    }

    /// Retries the current opcode on the next scheduler pass.
    pub(crate) fn retry_current_opcode_and_yield(&mut self) {
        let priority = self.priority;
        let pc = self.executing_pc;
        self.current_entity_mut()
            .set_current_pc_at(priority, Some(pc));
        self.yield_now();
    }

    /// Ends the current entity priority context.
    pub(crate) fn end_script(&mut self) {
        let priority = self.priority;
        self.current_entity_mut().handle_script_end_at(priority);
    }

    /// Applies the parser-resolved jump target for the current opcode.
    pub(crate) fn apply_jump(&mut self) {
        if let Some(pc) = self.vm.arena().resolve_jump_target_pc(self.executing_pc) {
            let priority = self.priority;
            self.current_entity_mut()
                .set_current_pc_at(priority, Some(pc));
            return;
        }

        self.end_script();
    }

    /// Forces the current opcode to yield.
    pub(crate) fn yield_now(&mut self) {
        self.step_control = StepControl::Yield;
    }

    /// Forces the current opcode to continue without yielding.
    pub(crate) fn continue_now(&mut self) {
        self.step_control = StepControl::Continue;
    }

    /// Resolves the final scheduler outcome for the current opcode.
    pub(crate) fn step_outcome(&self) -> StepOutcome {
        self.step_control.resolve(self.opcode)
    }

    /// Converts a raw entity index to a validated [`EntityIndex`].
    pub(crate) fn to_entity_index(&self, raw_index: usize) -> EntityIndex {
        self.vm.to_entity_index(raw_index)
    }

    /// Resolves a field [`PartySlot`] through current memory and character bindings.
    ///
    /// Reads memory on each lookup so menu membership transfers and script-bank
    /// writes take effect without changing the selected playable entity.
    pub(crate) fn party_entity_from_slot(&self, slot: &PartySlot) -> Option<EntityIndex> {
        let index = match slot {
            PartySlot::First => 0,
            PartySlot::Second => 1,
            PartySlot::Third => 2,
        };

        let members = self.vm.memory.field_party_members();
        let character = members.get(index)?;
        let entity = self.character_bindings().lookup(character)?.clone();
        self.entity(&entity).runtime.model_id.as_ref()?;
        Some(entity)
    }

    /// Fetches a dialog by ID and resolves all placeholder control codes.
    ///
    /// `MPARA`/`MPRA2` variable placeholders and inline field bank data are
    /// replaced with their concrete character sequences. Name controls stay
    /// for the receiver of the text. Returns `None` when the dialog ID is out
    /// of range.
    pub(crate) fn resolve_dialog(
        &mut self,
        window: &WindowId,
        dialog_id: u8,
    ) -> Option<Vec<Character>> {
        // Clone the dialog characters while the borrow on dialog_state is short.
        let characters = self.dialog_state().dialog(dialog_id)?.text.clone();

        let text_params = self.window_text_parameters().clone();
        Some(resolve_dialog_text(
            &characters,
            &text_params,
            window,
            self.memory(),
        ))
    }

    /// Resolves name placeholders in map-name characters.
    ///
    /// Map-name text is not owned by a [`WindowId`] and therefore does
    /// not consume per-window text parameter slots.
    pub(crate) fn resolve_map_name(&mut self, characters: &[Character]) -> Vec<Character> {
        let (names, party_indices) = self.dialog_name_inputs();
        resolve_map_name_text(characters, &names, &party_indices)
    }

    /// Collects savemap name inputs used by map-name expansion.
    fn dialog_name_inputs(&mut self) -> ([[u8; 12]; 9], [Option<usize>; 3]) {
        let mut names = [[0xFFu8; 12]; 9];
        for (index, name) in names.iter_mut().enumerate() {
            if let Some(record) = self.memory().savemap().character_records.get(index) {
                *name = record.name;
            }
        }

        let party = self.memory().party_members();
        let party_indices = std::array::from_fn(|index| {
            let raw = party[index].to_raw() as usize;
            (raw < names.len()).then_some(raw)
        });

        (names, party_indices)
    }

    /// Attempts to start a remote request from the current entity.
    pub(crate) fn try_start_remote_request(
        &mut self,
        target_entity: EntityIndex,
        priority: ScriptPriority,
        script_slot: ScriptIndex,
    ) -> bool {
        self.vm.try_start_remote_request(
            target_entity,
            priority,
            script_slot,
            self.entity_idx.clone(),
        )
    }
}
