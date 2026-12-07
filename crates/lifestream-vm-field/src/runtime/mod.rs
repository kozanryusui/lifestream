//! Mutable runtime components owned by `FieldVM`.

mod background_state;
mod character_bindings;
mod dialog_state;
mod entity_table;
mod palette_state;
mod party_choreography;
mod random_state;
mod text_resolve;
mod window_text_parameters;

pub use background_state::BackgroundState;
pub use character_bindings::CharacterBindings;
pub use dialog_state::DialogState;
pub use entity_table::EntityTable;
pub(crate) use palette_state::{PaletteColor, PaletteState, QuantizedPalette};
pub(crate) use party_choreography::{
    FollowerTurn, JoinChoreography, JoinFollower, PartyChoreography, PartyChoreographyKind,
    PartyChoreographyShared, SplitChoreography, SplitFollower,
};
pub use random_state::RandomState;
pub use text_resolve::{resolve_dialog_text, resolve_map_name_text};
pub use window_text_parameters::WindowTextParameters;

use crate::entity::EntityIndex;
use crate::host_state::{HostInput, VmSignals};
use crate::trigger::PendingTrigger;
use lifestream_formats::common::text::{Field, Text};
use lifestream_state::CountdownTimer;
use lifestream_types::MovieId;

/// Aggregates mutable VM-owned runtime state.
#[derive(Debug)]
pub struct FieldRuntime {
    /// Field coordinate scale factor, pre-divided from the FLD header value.
    /// The raw header value is stored in 512ths; this field holds the
    /// resolved `f32` quotient (`raw_scale / 512.0`) so dispatchers can
    /// multiply directly without repeated conversion.
    field_scale: f32,
    /// Entity slots and dummy-slot ownership.
    entities: EntityTable,
    /// Host-fed input snapshot for the current tick.
    host_input: HostInput,
    /// VM-owned completion signals reported by the host.
    signals: VmSignals,
    /// Palette storage for field and active palettes.
    palettes: PaletteState,
    /// Background visibility and scroll state.
    background_state: BackgroundState,
    /// Character-id to entity binding table.
    character_bindings: CharacterBindings,
    /// Entity selected as the current playable actor by the first `Char`, `PC`, `CC`, or party updates.
    current_playable_entity: Option<EntityIndex>,
    /// Field VM random-number state, seeded by the host when init scripts run.
    random_state: RandomState,
    /// Loaded dialog text and dialog-window state.
    dialog_state: DialogState,
    /// Per-window text parameter slots.
    window_text_parameters: WindowTextParameters,
    /// Active SPLIT/JOIN-style party choreography.
    party_choreography: Option<PartyChoreography>,
    /// Whether MUSIC changes are blocked.
    music_locked: bool,
    /// Whether player movement input is enabled.
    movement_control_enabled: bool,
    /// Last setting of [`crate::opcode::FieldOpcode::UC`].
    ///
    /// `ASK`, `SPLIT` and `JOIN` disable movement while they run and enable it
    /// again from this setting when they finish, so a `UC` that runs meanwhile
    /// decides the result.
    user_control_enabled: bool,
    /// Whether automatic exit-line transitions may start.
    exit_triggers_enabled: bool,
    /// Whether [`crate::opcode::FieldOpcode::Movie`] forwards selected `.cam` packet playback to the host.
    movie_camera_enabled: bool,
    /// Movie selected by the last valid `PMVIE` opcode.
    selected_movie: Option<MovieId>,
    /// Countdown timer state written to bank 1 offsets `0x14..=0x17`.
    /// The VM owns this snapshot so the host can display clock windows
    /// without borrowing [`lifestream_state::FF7Memory`].
    countdown_timer: CountdownTimer,
    /// Last observed rain-line trigger state from bank 5 address `0x83` bit `7`.
    /// The VM quirk write hook owns this latch and compares it with script
    /// memory after writes to decide whether an host command is required.
    rain_lines_enabled: bool,
    /// Whether field graphics setup requests a movement-control reset after the first VM tick.
    first_tick_movement_control_reset_pending: bool,
    /// Pending trigger requests queued by the host between ticks.
    /// At most one entry per entity; higher-arbitration-rank triggers
    /// replace lower-rank ones for the same entity. Drained at the
    /// start of each tick.
    pending_triggers: Vec<PendingTrigger>,
    /// Per-model, per-animation speed factors from the FLD model section.
    /// Outer index is the model id, inner index is the animation id.
    /// Used by the ANIME/ANIM! opcode speed calculation.
    model_animation_speed_factors: Vec<Vec<u16>>,
}

impl FieldRuntime {
    /// Builds a field runtime from loaded state.
    pub fn new(
        field_scale: u16,
        entities: EntityTable,
        palettes: PaletteState,
        dialogs: Vec<Text<Field>>,
        model_animation_speed_factors: Vec<Vec<u16>>,
    ) -> Self {
        Self {
            field_scale: f32::from(field_scale) / 512.0,
            entities,
            host_input: HostInput::new(),
            signals: VmSignals::new(),
            palettes,
            background_state: BackgroundState::new(),
            character_bindings: CharacterBindings::new(),
            current_playable_entity: None,
            random_state: RandomState::new(0),
            dialog_state: DialogState::new(dialogs),
            window_text_parameters: WindowTextParameters::new(),
            party_choreography: None,
            music_locked: false,
            movement_control_enabled: true,
            user_control_enabled: true,
            exit_triggers_enabled: true,
            movie_camera_enabled: true,
            selected_movie: None,
            countdown_timer: CountdownTimer::default(),
            rain_lines_enabled: false,
            first_tick_movement_control_reset_pending: false,
            pending_triggers: Vec::new(),
            model_animation_speed_factors,
        }
    }

    /// Returns the pre-divided field coordinate scale factor.
    /// The raw FLD header value is in 512ths; this returns `raw / 512.0`.
    pub fn field_scale(&self) -> f32 {
        self.field_scale
    }

    /// Returns entity storage.
    pub fn entities(&self) -> &EntityTable {
        &self.entities
    }

    /// Returns mutable entity storage.
    pub fn entities_mut(&mut self) -> &mut EntityTable {
        &mut self.entities
    }

    /// Returns host input.
    pub fn host_input(&self) -> &HostInput {
        &self.host_input
    }

    /// Returns mutable host input.
    pub fn host_input_mut(&mut self) -> &mut HostInput {
        &mut self.host_input
    }

    /// Returns VM-owned signals.
    pub fn signals(&self) -> &VmSignals {
        &self.signals
    }

    /// Returns mutable VM-owned signals.
    pub fn signals_mut(&mut self) -> &mut VmSignals {
        &mut self.signals
    }

    /// Returns palette storage.
    pub fn palettes(&self) -> &PaletteState {
        &self.palettes
    }

    /// Returns mutable palette storage.
    pub fn palettes_mut(&mut self) -> &mut PaletteState {
        &mut self.palettes
    }

    /// Returns background-state storage.
    pub fn background_state(&self) -> &BackgroundState {
        &self.background_state
    }

    /// Returns mutable background-state storage.
    pub fn background_state_mut(&mut self) -> &mut BackgroundState {
        &mut self.background_state
    }

    /// Returns character bindings.
    pub fn character_bindings(&self) -> &CharacterBindings {
        &self.character_bindings
    }

    /// Returns mutable character bindings.
    pub fn character_bindings_mut(&mut self) -> &mut CharacterBindings {
        &mut self.character_bindings
    }

    /// Returns the current playable entity selected by VM script state.
    pub fn current_playable_entity(&self) -> Option<&EntityIndex> {
        self.current_playable_entity.as_ref()
    }

    /// Stores the current playable entity selected by VM script state.
    pub fn set_current_playable_entity(&mut self, entity: Option<EntityIndex>) {
        self.current_playable_entity = entity;
    }

    /// Returns mutable random state.
    pub fn random_state_mut(&mut self) -> &mut RandomState {
        &mut self.random_state
    }

    /// Returns the last observed rain-line trigger state.
    pub fn rain_lines_enabled(&self) -> bool {
        self.rain_lines_enabled
    }

    /// Stores the last observed rain-line trigger state.
    pub fn set_rain_lines_enabled(&mut self, enabled: bool) {
        self.rain_lines_enabled = enabled;
    }

    /// Stores whether the next regular VM tick restores movement control.
    pub(crate) fn set_first_tick_movement_control_reset_pending(&mut self, pending: bool) {
        self.first_tick_movement_control_reset_pending = pending;
    }

    /// Takes the pending first-tick movement-control reset latch.
    pub(crate) fn take_first_tick_movement_control_reset_pending(&mut self) -> bool {
        std::mem::take(&mut self.first_tick_movement_control_reset_pending)
    }

    /// Returns dialog and map-name storage.
    pub fn dialog_state(&self) -> &DialogState {
        &self.dialog_state
    }

    /// Returns mutable dialog and map-name storage.
    pub fn dialog_state_mut(&mut self) -> &mut DialogState {
        &mut self.dialog_state
    }

    /// Returns window text parameter storage.
    pub fn window_text_parameters(&self) -> &WindowTextParameters {
        &self.window_text_parameters
    }

    /// Returns mutable window text parameter storage.
    pub fn window_text_parameters_mut(&mut self) -> &mut WindowTextParameters {
        &mut self.window_text_parameters
    }

    /// Takes the active party choreography state.
    pub(crate) fn take_party_choreography(&mut self) -> Option<PartyChoreography> {
        self.party_choreography.take()
    }

    /// Stores the active party choreography state.
    pub(crate) fn set_party_choreography(&mut self, choreography: PartyChoreography) {
        self.party_choreography = Some(choreography);
    }

    /// Returns whether player movement input is currently enabled.
    pub(crate) fn movement_control_enabled(&self) -> bool {
        self.movement_control_enabled
    }

    /// Stores whether player movement input is currently enabled.
    pub(crate) fn set_movement_control_enabled(&mut self, enabled: bool) {
        self.movement_control_enabled = enabled;
    }

    /// Returns the last [`crate::opcode::FieldOpcode::UC`] setting.
    pub(crate) fn user_control_enabled(&self) -> bool {
        self.user_control_enabled
    }

    /// Applies a [`crate::opcode::FieldOpcode::UC`] setting to movement input and stores it.
    pub(crate) fn apply_user_control(&mut self, enabled: bool) {
        self.movement_control_enabled = enabled;
        self.user_control_enabled = enabled;
    }

    /// Stores whether automatic exit-line transitions may start.
    /// The value represents the decoded `MPJPO` raw state byte `0x36`.
    pub(crate) fn set_exit_triggers_enabled(&mut self, enabled: bool) {
        self.exit_triggers_enabled = enabled;
    }

    /// Returns whether [`crate::opcode::FieldOpcode::Movie`] forwards selected `.cam` packet playback.
    pub(crate) fn movie_camera_enabled(&self) -> bool {
        self.movie_camera_enabled
    }

    /// Stores whether [`crate::opcode::FieldOpcode::Movie`] forwards selected `.cam` packet playback.
    pub(crate) fn set_movie_camera_enabled(&mut self, enabled: bool) {
        self.movie_camera_enabled = enabled;
    }

    /// Returns the movie selected by the last valid `PMVIE` opcode.
    pub(crate) fn selected_movie(&self) -> Option<&MovieId> {
        self.selected_movie.as_ref()
    }

    /// Stores the movie selected by `PMVIE`.
    pub(crate) fn set_selected_movie(&mut self, movie: MovieId) {
        self.selected_movie = Some(movie);
    }

    /// Returns whether music changes are currently locked.
    pub fn music_locked(&self) -> bool {
        self.music_locked
    }

    /// Stores whether music changes are currently locked.
    pub fn set_music_locked(&mut self, locked: bool) {
        self.music_locked = locked;
    }

    /// Returns the countdown timer state used for host display.
    pub fn countdown_timer(&self) -> &CountdownTimer {
        &self.countdown_timer
    }

    /// Stores the countdown timer state used for host display.
    pub fn set_countdown_timer(&mut self, timer: CountdownTimer) {
        self.countdown_timer = timer;
    }

    /// Returns per-animation speed factors for a model.
    /// Returns an empty slice when the model index is out of range.
    pub fn model_animation_speed_factors(&self, model_id: usize) -> &[u16] {
        self.model_animation_speed_factors
            .get(model_id)
            .map(|v| v.as_slice())
            .unwrap_or(&[])
    }

    /// Returns the mutable pending trigger queue.
    pub fn pending_triggers_mut(&mut self) -> &mut Vec<PendingTrigger> {
        &mut self.pending_triggers
    }
}
