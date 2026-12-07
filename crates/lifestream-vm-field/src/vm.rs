//! Field VM lifecycle transitions.
//!
//! [`UninitializedFieldVM`] keeps parsed field state before init scripts run.
//! [`FieldVM`] owns initialized runtime state between ticks. Opcode execution
//! uses [`ReadyVm`], a borrowed execution context that holds mutable access to
//! [`FF7Memory`] only while init scripts or a frame tick are running.
//!
//! ```text
//! UninitializedFieldVM  ──.init(memory)──►  Result<(FieldVM, Vec<HostCall>)>
//! FieldVM              ──.tick(memory, host)
//! ```
//!
//! - [`UninitializedFieldVM`]: Scripts are parsed but init scripts have not run yet.
//! - [`FieldVM`]: Between ticks. The host writes notification state after
//!   init scripts have run.
//! - [`ReadyVm`]: During init or a tick. Holds temporary mutable borrows of
//!   [`FF7Memory`] and the [`FieldHost`] for opcode handlers. Init scripts read
//!   an empty host: no keys, no movie and no music.

use crate::command::{
    AnimationCommand, BackgroundCommand, BattleCommand, EntityCommand, KawaiCommand, MapCommand,
    MovementCommand, MovieCommand, OperationCommand, PartyCommand, SoundCommand, UiCommand,
};

use crate::entity::{
    EntityIndex, EntitySlot, DEFAULT_ANIMATION_SPEED_BASE, FIELD_ENTRY_PLAYABLE_COLLISION_RADIUS,
    FIELD_ENTRY_PLAYABLE_MOVEMENT_SPEED,
};
use crate::host::{
    AskSelection, BackgroundStateBit, BackgroundStateId, EntityCompletion, EntityCompletionKind,
    FieldHost, HostCall, InitHost, ScriptAnswers, VmSignal, WindowTextParameterIndex,
    WindowTextParameterValue,
};
use crate::host_state::HostInput;
use crate::quirks;
use crate::runtime::{EntityTable, FieldRuntime, PaletteState, RandomState};
use crate::script::ParsedArena;
use lifestream_state::CountdownTimer;
use lifestream_types::SoundChannel;

use anyhow::{anyhow, Result};
use lifestream_formats::common::image::Color;
use lifestream_formats::common::text::{Field, Text};
use lifestream_formats::fld::ENTITY_SCRIPT_COUNT;
use lifestream_formats::FLD;
use lifestream_state::{BankId, FF7Memory};
use lifestream_types::WindowId;
use std::ops::{Deref, DerefMut};

/// Number of entries in an FF7 palette.
pub const PALETTE_ENTRY_COUNT: usize = 256;
/// Number of field palette slots available in field memory.
pub const FIELD_PALETTE_SLOT_COUNT: usize = 64;
/// Number of active palette slots available in runtime memory.
pub const ACTIVE_PALETTE_SLOT_COUNT: usize = 21;
/// Number of active palettes used directly by tile rendering.
pub const DRAW_ACTIVE_PALETTE_SLOT_COUNT: usize = 16;
/// Number of background-state bytes used for tile visibility masks.
pub const BACKGROUND_STATE_COUNT: usize = 256;

/// Name used for the trailing dummy entity slot.
const DUMMY_ENTITY_NAME: &str = "__dummy_entity__";

/// A palette with [`PALETTE_ENTRY_COUNT`] BGRA colors.
///
/// FF7 palette lookups always use a byte index, so palette reads can expose
/// a typed `u8` accessor instead of returning an optional value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Palette([Color; PALETTE_ENTRY_COUNT]);

impl Palette {
    /// Returns the color at an FF7 palette index.
    pub fn get_color(&self, index: u8) -> &Color {
        &self.0[usize::from(index)]
    }

    /// Returns a zeroed palette.
    pub(crate) fn zero() -> Self {
        Self(std::array::from_fn(|_| Color {
            b: 0,
            g: 0,
            r: 0,
            a: 0,
        }))
    }
}

impl Deref for Palette {
    type Target = [Color; PALETTE_ENTRY_COUNT];

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for Palette {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

/// VM execution context during init scripts or a frame tick.
pub(crate) struct ReadyVm<'a> {
    /// Field identifier loaded from the script section.
    pub(crate) field_name: &'a str,
    /// Raw field id.
    pub(crate) current_field_id: u16,
    /// Music track ids resolved from raw field AKAO table slots.
    pub(crate) akao_music_track_ids: &'a [Option<u16>],
    /// Immutable parsed script arena.
    pub(crate) arena: &'a ParsedArena,
    /// Answers of the `QUERY` opcode.
    pub(crate) script_answers: &'a ScriptAnswers,
    /// Mutable runtime state.
    pub(crate) runtime: &'a mut FieldRuntime,
    /// Mutable script memory for the current execution pass.
    pub(crate) memory: &'a mut FF7Memory,
    /// Host state that scripts read during the pass.
    pub(crate) host: &'a mut dyn FieldHost,
}

/// Field VM before init scripts have executed.
#[derive(Debug)]
pub struct UninitializedFieldVM {
    /// Field VM that becomes tickable after init scripts run.
    vm: FieldVM,
}

impl UninitializedFieldVM {
    /// Runs init scripts and returns an initialized [`FieldVM`] with the recorded host calls.
    ///
    /// Init scripts are the portion of each entity's script slot 0 before the
    /// first `RET` opcode. They run to completion during field loading and are
    /// used to set up initial entity state (position, visibility, model, etc.).
    /// Failure leaves the caller's memory unchanged and records no calls.
    /// The host replays the recorded [`HostCall`] values when the field loads.
    ///
    /// `music_locked` is the music lock of the previous field. A map jump keeps
    /// it while the init scripts run, so a lock set before the jump blocks the
    /// destination's init music requests. The lock is clear after
    /// initialization, also when an init script set it.
    ///
    /// `random_seed` seeds the generator of the `RANDOM` opcode. The host draws
    /// it from its application generator on every field load, so a script that
    /// rolls a chance on entry, such as the GP seller of field `gldst`, rolls
    /// again on each visit.
    ///
    /// `script_answers` answers the `QUERY` opcodes of the init scripts and
    /// stays with the VM until the host replaces it.
    pub fn init(
        mut self,
        memory: &mut FF7Memory,
        music_locked: bool,
        random_seed: u32,
        script_answers: ScriptAnswers,
    ) -> Result<(FieldVM, Vec<HostCall>)> {
        *self.vm.runtime.random_state_mut() = RandomState::new(random_seed);
        self.vm.script_answers = script_answers;
        let mut candidate_memory = memory.clone();
        // Clear temporary field memory to account for map transitions.
        candidate_memory.reset_field_temp();
        // Every field starts with PHS and Save disabled; save points enable Save.
        candidate_memory.apply_field_menu_entry_policy();

        let mut host = InitHost::default();
        self.vm.runtime.set_music_locked(music_locked);
        {
            let mut ready_vm = self.vm.ready_vm(&mut candidate_memory, &mut host);

            if quirks::music::stops_sound_effects_on_init(ready_vm.field_name()) {
                for channel in SoundChannel::sound_effect_channels() {
                    ready_vm.send_sound(SoundCommand::StopSound { channel });
                }
            }

            ready_vm.initialize_quirks();
            ready_vm.sync_countdown_timer_from_memory();
            ready_vm.run_init_scripts()?;
            ready_vm.restore_field_entry_playable_defaults();
            ready_vm.sync_countdown_timer_from_memory();
        }
        self.vm.runtime.set_music_locked(false);

        *memory = candidate_memory;
        Ok((self.vm, host.calls))
    }
}

/// FF7 field script virtual machine between ticks.
#[derive(Debug)]
pub struct FieldVM {
    /// Field identifier loaded from the script section.
    pub(crate) field_name: String,
    /// Raw field id from `maplist`.
    pub(crate) current_field_id: u16,
    /// Music track ids resolved from raw field AKAO table slots.
    ///
    /// Each entry preserves the script section's raw AKAO pointer-table slot.
    /// Non-music tutorial slots and invalid header ids resolve to [`None`].
    pub(crate) akao_music_track_ids: Vec<Option<u16>>,
    /// Immutable parsed script arena.
    pub(crate) arena: ParsedArena,
    /// Mutable runtime state.
    pub(crate) runtime: FieldRuntime,
    /// Answers of the `QUERY` opcode; the host replaces them when they change.
    pub script_answers: ScriptAnswers,
}

impl FieldVM {
    /// Returns the loaded field name.
    pub fn field_name(&self) -> &str {
        &self.field_name
    }

    /// Returns whether music changes are locked; a map jump passes it to the destination's [`UninitializedFieldVM::init`].
    pub fn music_locked(&self) -> bool {
        self.runtime.music_locked()
    }

    /// Returns the raw field id from `maplist`.
    pub fn current_field_id(&self) -> u16 {
        self.current_field_id
    }

    /// Returns whether a script of `entity` waits in a blocking one-shot animation opcode.
    ///
    /// `ANIME1`, `CANIM2`, `ANIM!2` and `CANM!2` keep the wait after their clip
    /// completes until the script runs again. A script that a higher-priority
    /// script of the same entity suspended keeps it while that script runs.
    pub fn waits_in_one_shot_animation(&self, entity: &EntityIndex) -> bool {
        self.runtime
            .entities()
            .slot(entity)
            .waits_in_one_shot_animation()
    }

    /// Returns mutable host-provided input.
    pub(crate) fn host_input_mut(&mut self) -> &mut HostInput {
        self.runtime.host_input_mut()
    }

    /// Returns an active palette when the slot id is valid.
    pub fn active_palette(&self, slot: usize) -> Result<&Palette> {
        if slot >= ACTIVE_PALETTE_SLOT_COUNT {
            return Err(anyhow!(
                "active palette slot {} is out of range 0..{}",
                slot,
                ACTIVE_PALETTE_SLOT_COUNT.saturating_sub(1)
            ));
        }

        Ok(self.runtime.palettes().active_palette(slot))
    }

    /// Creates an uninitialized VM from parsed field data.
    ///
    /// The shared script arena is parsed once into internal typed opcode
    /// storage. Each entity gets validated entrypoints and script-0 init/main
    /// splitting. After regular entities are loaded, one trailing dummy slot
    /// is appended with all entrypoints mapped to the fallback `RET` pc. Jump
    /// targets are validated once on the shared arena.
    pub fn from_field(field: &FLD, field_id: u16) -> Result<UninitializedFieldVM> {
        let arena = ParsedArena::from_entities_and_bytecode(&field.entities, &field.script_arena)?;
        arena.validate_jump_targets()?;
        let akao_music_track_ids = field
            .akao_entries
            .iter()
            .map(|entry| entry.music_track())
            .collect();

        let mut entity_slots =
            Vec::<EntitySlot>::with_capacity(field.entities.len().saturating_add(1));
        for entity in &field.entities {
            let entrypoints = arena.build_entrypoints(&field.name, entity)?;
            entity_slots.push(EntitySlot::new(entity.name.clone(), entrypoints, &arena)?);
        }

        let dummy_entrypoint = arena.fallback_ret_pc();
        let dummy_entrypoints = [dummy_entrypoint; ENTITY_SCRIPT_COUNT];
        let dummy_index = entity_slots.len();
        entity_slots.push(EntitySlot::new(
            String::from(DUMMY_ENTITY_NAME),
            dummy_entrypoints,
            &arena,
        )?);

        let palettes = PaletteState::from_field(field);

        let model_animation_speed_factors: Vec<Vec<u16>> = field
            .models
            .iter()
            .map(|model| {
                model
                    .animations
                    .iter()
                    .map(|anim| anim.speed_factor)
                    .collect()
            })
            .collect();

        Ok(UninitializedFieldVM {
            vm: FieldVM {
                field_name: field.name.clone(),
                current_field_id: field_id,
                akao_music_track_ids,
                arena,
                script_answers: ScriptAnswers::default(),
                runtime: FieldRuntime::new(
                    field.coordinate_scale,
                    EntityTable::new(entity_slots, dummy_index),
                    palettes,
                    field.dialogs.clone(),
                    model_animation_speed_factors,
                ),
            },
        })
    }

    /// Borrows VM runtime state and script memory for opcode execution.
    pub(crate) fn ready_vm<'a>(
        &'a mut self,
        memory: &'a mut FF7Memory,
        host: &'a mut dyn FieldHost,
    ) -> ReadyVm<'a> {
        ReadyVm {
            field_name: &self.field_name,
            current_field_id: self.current_field_id,
            akao_music_track_ids: &self.akao_music_track_ids,
            arena: &self.arena,
            script_answers: &self.script_answers,
            runtime: &mut self.runtime,
            memory,
            host,
        }
    }
}

impl FieldVM {
    /// Returns a stored window text parameter value.
    ///
    /// Dialog text is expected to consume parameter slots in increasing index
    /// order as subsequent text variable substitutions are encountered.
    pub fn window_text_parameter(
        &self,
        window: WindowId,
        index: WindowTextParameterIndex,
    ) -> Option<&WindowTextParameterValue> {
        self.runtime.window_text_parameters().get(&window, index)
    }

    /// Replaces the text of dialog `id` of the loaded field.
    ///
    /// The next `MESSAGE` or `ASK` of `id` shows the new text. An `id` out of
    /// range has no effect. The change lasts until the next field loads.
    pub fn replace_dialog(&mut self, id: u8, text: Text<Field>) {
        self.runtime.dialog_state_mut().replace_dialog(id, text);
    }

    /// Returns the latest countdown timer state used for host display.
    pub fn countdown_timer(&self) -> &CountdownTimer {
        self.runtime.countdown_timer()
    }

    /// Stores an host completion in the entity's completion flags.
    ///
    /// Display-offset, animation, and KAWAI completion stay latched until the
    /// next matching request resets them. Movement, ladder, and turn
    /// completion are consumed by the wait system when the corresponding
    /// wait transitions to ready, and cleared when a new wait of the same
    /// kind is armed. A completion for an entity of another VM is ignored.
    pub(crate) fn apply_entity_completion(&mut self, completion: EntityCompletion) {
        let EntityCompletion { entity, kind } = completion;
        let entities = self.runtime.entities();
        if entity.as_usize() > entities.regular_count()
            || entities.index(entity.as_usize()) != entity
        {
            return;
        }
        let slot = self.runtime.entities_mut().slot_mut(&entity);
        let c = &mut slot.runtime.completion;
        match kind {
            EntityCompletionKind::Movement => c.movement_complete = true,
            EntityCompletionKind::DisplayOffset => c.display_offset_complete = true,
            EntityCompletionKind::Ladder => c.ladder_complete = true,
            EntityCompletionKind::Turn => c.turn_complete = true,
            EntityCompletionKind::Animation => c.animation_complete = true,
            EntityCompletionKind::Kawai => c.kawai_complete = true,
        }
    }

    /// Stores a VM-wide signal that the host reported.
    ///
    /// Movie, menu and battle completion stay latched until a later request
    /// resets them. An `ASK` selection stays until its wait takes it. Dialog
    /// close and `ASK` selection also close the VM-owned window slot tracked by
    /// [`crate::runtime::DialogState`].
    pub(crate) fn apply_signal(&mut self, signal: VmSignal) {
        match signal {
            VmSignal::DialogClosed(window) => {
                self.runtime.dialog_state_mut().mark_window_closed(&window);
            }
            VmSignal::WindowReset(window) => {
                self.runtime.dialog_state_mut().mark_window_closed(&window);
                self.runtime.signals_mut().ask_selections[window.as_index()] = None;
                let entities: Vec<EntityIndex> =
                    self.runtime.entities().regular_indices().collect();
                for entity in entities {
                    self.runtime
                        .entities_mut()
                        .slot_mut(&entity)
                        .restart_dialog_waits(&window);
                }
            }
            VmSignal::AskSelection(AskSelection { window, selection }) => {
                self.runtime.dialog_state_mut().mark_window_closed(&window);
                self.runtime.signals_mut().ask_selections[window.as_index()] = Some(selection);
            }
            VmSignal::MovieComplete => {
                self.runtime.signals_mut().movie_complete = true;
            }
            VmSignal::MenuComplete => {
                self.runtime.signals_mut().menu_complete = true;
            }
            VmSignal::BattleComplete => {
                self.runtime.signals_mut().battle_complete = true;
            }
        }
    }

    /// Reads a background-state bit.
    pub fn read_background_state_bit(
        &self,
        background_state_id: BackgroundStateId,
        background_state_bit: BackgroundStateBit,
    ) -> bool {
        let state_value = self
            .runtime
            .background_state()
            .read(background_state_id.as_u8());

        (state_value & background_state_bit.mask()) != 0
    }

    /// Sets or clears a background-state bit.
    ///
    /// Returns the updated background-state byte value.
    pub fn set_background_state_bit(
        &mut self,
        background_state_id: BackgroundStateId,
        background_state_bit: BackgroundStateBit,
        enabled: bool,
    ) -> u8 {
        let bit_mask = background_state_bit.mask();
        let mut state_value = self
            .runtime
            .background_state()
            .read(background_state_id.as_u8());
        if enabled {
            state_value |= bit_mask;
        } else {
            state_value &= !bit_mask;
        }

        self.runtime
            .background_state_mut()
            .write(background_state_id.as_u8(), state_value)
    }
}

impl ReadyVm<'_> {
    /// Returns the loaded field name.
    pub(crate) fn field_name(&self) -> &str {
        self.field_name
    }

    /// Returns the raw field id from `maplist`.
    pub(crate) fn current_field_id(&self) -> u16 {
        self.current_field_id
    }

    /// Resolves a script-level AKAO table index to a track id.
    pub(crate) fn akao_music_track_id(&self, index: u8) -> Option<u16> {
        self.akao_music_track_ids
            .get(usize::from(index))
            .and_then(|track_id| *track_id)
    }

    /// Returns the shared parsed arena.
    pub(crate) fn arena(&self) -> &ParsedArena {
        self.arena
    }

    /// Returns the answer of a `QUERY` id, or `None` when the host has none.
    pub(crate) fn script_answer(&self, query: u16) -> Option<u8> {
        self.script_answers.0.get(&query).copied()
    }

    /// Sends a animation command to the host.
    pub(crate) fn send_animation(&mut self, command: AnimationCommand) {
        self.host.animation(command);
    }

    /// Sends a kawai command to the host.
    pub(crate) fn send_kawai(&mut self, command: KawaiCommand) {
        self.host.kawai(command);
    }

    /// Sends a entity command to the host.
    pub(crate) fn send_entity(&mut self, command: EntityCommand) {
        self.host.entity(command);
    }

    /// Sends a background command to the host.
    pub(crate) fn send_background(&mut self, command: BackgroundCommand) {
        self.host.background(command);
    }

    /// Sends a sound command to the host.
    pub(crate) fn send_sound(&mut self, command: SoundCommand) {
        self.host.sound(command);
    }

    /// Sends a ui command to the host.
    pub(crate) fn send_ui(&mut self, command: UiCommand) {
        self.host.ui(command);
    }

    /// Sends a map command to the host.
    pub(crate) fn send_map(&mut self, command: MapCommand) {
        self.host.map(command);
    }

    /// Sends a party command to the host.
    pub(crate) fn send_party(&mut self, command: PartyCommand) {
        self.host.party(command);
    }

    /// Sends a movie command to the host.
    pub(crate) fn send_movie(&mut self, command: MovieCommand) {
        self.host.movie(command);
    }

    /// Sends a battle command to the host.
    pub(crate) fn send_battle(&mut self, command: BattleCommand) {
        self.host.battle(command);
    }

    /// Sends a movement command to the host.
    pub(crate) fn send_movement(&mut self, command: MovementCommand) {
        self.host.movement(command);
    }

    /// Sends an operation command to the host.
    pub(crate) fn send_operation(&mut self, command: OperationCommand) {
        self.host.operation(command);
    }

    /// Returns mutable access to VM memory during a tick.
    pub(crate) fn memory(&mut self) -> &mut FF7Memory {
        self.memory
    }

    /// Initializes quirk runtime latches for the loaded field without emitting commands.
    fn initialize_quirks(&mut self) {
        quirks::rain_lines::initialize(self.runtime, self.memory);
        quirks::player_control::initialize(self.current_field_id, self.runtime);
    }

    /// Initializes countdown timer state from script memory bytes.
    pub(crate) fn sync_countdown_timer_from_memory(&mut self) {
        self.runtime
            .set_countdown_timer(CountdownTimer::from_memory(self.memory));
    }

    /// Applies field-entry playable defaults after init scripts.
    ///
    /// The current playable entity always becomes the controllable entity.
    /// Field `tunnel_2`, entity `8`, script `0` has no `PC` or `CC` opcode, so
    /// the first `Char` caller must still become the controllable entity before
    /// map-jump spawn placement runs.
    ///
    /// When the init scripts leave movement control enabled, the field setup
    /// path also applies raw radius `0x22`, raw movement speed `0x400` and
    /// animation step `0x10`. Field `mds7pb_1`, entity `18`, script `0` sets
    /// `SLIDR 0`, and this pass restores the playable radius before gameplay
    /// line triggers can run. When control stays disabled, the entity keeps its
    /// script radius: field `chorace` and field `games` start cutscenes whose
    /// `MOVE` targets lie closer to an edge or an entity than radius `0x22`
    /// allows.
    fn restore_field_entry_playable_defaults(&mut self) {
        let Some(entity) = self.runtime.current_playable_entity().cloned() else {
            return;
        };

        self.send_movement(MovementCommand::SetControllableEntity {
            entity: entity.clone(),
        });
        if !self.runtime.movement_control_enabled() {
            return;
        }

        let field_scale = self.runtime.field_scale();
        let entity_slot = self.runtime.entities_mut().slot_mut(&entity);
        entity_slot.set_collision_radius(FIELD_ENTRY_PLAYABLE_COLLISION_RADIUS);
        entity_slot.set_animation_speed_base(DEFAULT_ANIMATION_SPEED_BASE);

        self.send_movement(MovementCommand::SetCollisionRadius {
            entity: entity.clone(),
            radius: f32::from(FIELD_ENTRY_PLAYABLE_COLLISION_RADIUS) * field_scale,
        });
        self.send_movement(MovementCommand::SetMovementSpeed {
            entity: entity.clone(),
            speed: f32::from(FIELD_ENTRY_PLAYABLE_MOVEMENT_SPEED) * field_scale * (30.0 / 256.0),
        });
        self.send_animation(AnimationCommand::SetAnimationSpeed {
            entity,
            factor: 1.0,
        });
    }

    /// Advances the countdown timer by a VM frame and writes script memory bytes.
    pub(crate) fn tick_countdown_timer(&mut self) {
        // Memory is authoritative: the countdown also advances while the field is suspended.
        let mut timer = CountdownTimer::from_memory(self.memory);
        timer.tick();
        timer.write_to_memory(self.memory);
        self.runtime.set_countdown_timer(timer);
    }

    /// Writes an unsigned byte and checks quirk state after the write.
    pub(crate) fn write_u8(&mut self, bank: &BankId, address: u8, value: u8) {
        self.memory().write_u8(bank, address, value);
        self.check_quirks_after_memory_write();
    }

    /// Writes an unsigned 16-bit value and checks quirk state after the write.
    pub(crate) fn write_u16(&mut self, bank: &BankId, address: u8, value: u16) {
        self.memory().write_u16(bank, address, value);
        self.check_quirks_after_memory_write();
    }

    /// Writes a signed 16-bit value and checks quirk state after the write.
    pub(crate) fn write_i16(&mut self, bank: &BankId, address: u8, value: i16) {
        self.memory().write_i16(bank, address, value);
        self.check_quirks_after_memory_write();
    }

    /// Writes a bank slice and checks quirk state after the write.
    pub(crate) fn write_bank_slice(&mut self, bank: &BankId, offset: u8, data: &[u8]) {
        self.memory().write_bank_slice(bank, offset, data);
        self.check_quirks_after_memory_write();
    }

    /// Resets field banks and checks quirk state after the write.
    pub(crate) fn reset_field_banks(&mut self) {
        self.memory().reset_field_banks();
        self.check_quirks_after_memory_write();
    }

    /// Checks VM quirk state after a memory mutation.
    fn check_quirks_after_memory_write(&mut self) {
        quirks::rain_lines::check_after_memory_write(self.runtime, self.memory, &mut *self.host);
    }

    /// Returns an immutable reference to the entity at the given index.
    pub(crate) fn entity(&self, entity_idx: &EntityIndex) -> &EntitySlot {
        self.runtime.entities().slot(entity_idx)
    }

    /// Returns a mutable reference to the entity at the given index.
    pub(crate) fn entity_mut(&mut self, entity_idx: &EntityIndex) -> &mut EntitySlot {
        self.runtime.entities_mut().slot_mut(entity_idx)
    }

    /// Returns an iterator over valid entity indices, excluding the dummy slot.
    pub(crate) fn regular_entity_indices(&self) -> impl Iterator<Item = EntityIndex> + '_ {
        self.runtime.entities().regular_indices()
    }
}
