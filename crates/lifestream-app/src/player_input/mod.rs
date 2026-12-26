//! Global semantic player input lives here.
//!
//! This module owns the translation from Bevy keyboard and gamepad input into
//! semantic input buttons. Variable-frame systems read [`PlayerInput`], while
//! fixed-frame gameplay systems read a latched snapshot, so neither depends on
//! physical keys or controller buttons.
//!
//! # Scheduling
//!
//! Sampling runs during [`PreUpdate`] after Bevy updates physical input. It
//! publishes variable-frame edges and accumulates fixed-frame edges. A
//! [`FixedPreUpdate`] system transfers the accumulated edges before gameplay
//! systems consume them in [`FixedUpdate`].

mod bindings;

use std::{
    collections::{HashMap, HashSet},
    hash::Hash,
    mem,
    time::Duration,
};

use bevy::{input::InputSystems, prelude::*};
use serde::{Deserialize, Serialize};
pub mod customize;
mod pad;
mod serialization;

/// Semantic player button used by gameplay systems.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum InputButton {
    /// Moves selection or field movement upward.
    Up,
    /// Moves selection or field movement downward.
    Down,
    /// Moves selection or field movement leftward.
    Left,
    /// Moves selection or field movement rightward.
    Right,
    /// Moves a paged menu toward earlier entries.
    PagePrevious,
    /// Moves a paged menu toward later entries.
    PageNext,
    /// Confirms the current selection or interaction.
    Ok,
    /// Cancels the current selection or interaction.
    Cancel,
    /// Opens the menu.
    Menu,
    /// Multiple uses.
    Switch,
    /// Pause.
    Start,
    /// Changes the battle camera.
    Camera,
    /// Shows battle targets.
    Target,
    /// Shows contextual help.
    Assist,
    /// Turns random battles off and on in randomizer games with the option.
    Encounters,
}

/// Semantic debug input command.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DebugInput {
    /// Toggles the walkmesh debug overlay.
    Walkmesh,
    /// Toggles field exit trigger visibility.
    Exits,
    /// Toggles background trigger visibility.
    BackgroundTriggers,
    /// Toggles background layer visibility.
    BackgroundLayer,
    /// Toggles field layer 1 visibility.
    FieldLayer1,
    /// Toggles field layer 2 visibility.
    FieldLayer2,
    /// Toggles field layer 3 visibility.
    FieldLayer3,
    /// Cycles the background tile-id overlay.
    TileIds,
    /// Toggles the VM entity debug menu.
    EntityMenu,
    /// Toggles the field-model entity debug menu.
    ModelEntityMenu,
    /// Toggles the game-moment debug display.
    GameMoment,
    /// Sets the party gil amount to a debug value.
    SetGil,
    /// Resets the field camera debug offset in logical field pixels.
    CameraOffsetReset,
    /// Moves the field camera debug offset upward in logical field pixels.
    CameraOffsetUp,
    /// Moves the field camera debug offset downward in logical field pixels.
    CameraOffsetDown,
    /// Moves the field camera debug offset leftward in logical field pixels.
    CameraOffsetLeft,
    /// Moves the field camera debug offset rightward in logical field pixels.
    CameraOffsetRight,
}

/// Axis direction that turns an analog axis into a semantic button.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AxisDirection {
    /// The button is held while the axis value is greater than the dead zone.
    Positive,
    /// The button is held while the axis value is less than the negated dead zone.
    Negative,
}

/// Physical input source owned by [`InputButtonConfig`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum PhysicalInput {
    /// Keyboard key source.
    Key {
        /// Bevy keyboard key code.
        #[serde(with = "serialization")]
        key_code: KeyCode,
    },
    /// Gamepad digital button source.
    GamepadButton {
        /// Bevy gamepad button code.
        #[serde(with = "serialization")]
        button: GamepadButton,
    },
    /// Gamepad analog axis source interpreted through a dead zone.
    GamepadAxis {
        /// Bevy gamepad axis code.
        #[serde(with = "serialization")]
        axis: GamepadAxis,
        /// Axis side that activates the target semantic button.
        direction: AxisDirection,
    },
}

/// Mapping from a physical input source to a gameplay button.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InputButtonBinding {
    /// Semantic target produced while [`Self::source`] is active.
    pub target: InputButton,
    /// Physical input source sampled by [`PlayerInputPlugin`].
    pub source: PhysicalInput,
}

/// Mapping from a physical input source to a debug command.
#[derive(Debug, Clone, PartialEq)]
pub struct DebugInputBinding {
    /// Semantic debug target produced while [`Self::source`] is active.
    pub target: DebugInput,
    /// Physical input source sampled by [`PlayerInputPlugin`].
    pub source: PhysicalInput,
}

/// Kind of input device that the player used last.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum InputDevice {
    /// Keyboard, the device that [`ActiveInputDevice`] starts with.
    #[default]
    Keyboard,
    /// Gamepad other than a PlayStation pad.
    Xbox,
    /// Gamepad with the Sony USB vendor id.
    PlayStation,
}

/// Holds the input device that the player pressed a button on last.
///
/// [`PlayerInputPlugin`] writes it during input sampling. Text rendering reads
/// it to select button images. The value starts at [`InputDevice::Keyboard`] and
/// stays authoritative until the next press on another device.
#[derive(Resource, Debug, Clone, Default, PartialEq, Eq)]
pub struct ActiveInputDevice(pub InputDevice);

/// Sony USB vendor id.
const SONY_VENDOR_ID: u16 = 0x054c;

/// Configures physical keyboard and gamepad inputs for semantic buttons.
#[derive(Resource, Debug, Clone, PartialEq)]
pub struct InputButtonConfig {
    /// Gameplay button bindings in priority-independent order.
    pub buttons: Vec<InputButtonBinding>,
    /// Debug command bindings in priority-independent order.
    pub debug_buttons: Vec<DebugInputBinding>,
    /// Absolute analog threshold used for gamepad axes.
    pub axis_dead_zone: f32,
    /// Radial dead zone of the left stick vector in normalized stick units.
    ///
    /// Must be in `0..1`. [`AnalogStick::magnitude`] rises from `0` at this
    /// radius to `1` at full tilt.
    pub stick_dead_zone: f32,
}

/// Left stick tilt outside the radial dead zone.
///
/// Field and world movement read it to move at stick-accurate angles. The
/// stick also drives the direction buttons through the axis bindings, so
/// systems that only need four directions keep reading buttons.
#[derive(Debug, Clone, PartialEq)]
pub struct AnalogStick {
    /// Tilt direction in screen space, with positive X right and positive Y up.
    pub direction: Dir2,
    /// Tilt strength in `(0, 1]`, rescaled so that the dead-zone edge is `0`.
    pub magnitude: f32,
}

/// Stores held and edge-triggered state for a semantic button type.
///
/// `T` identifies either gameplay buttons or debug commands. Pressed and
/// released sets describe the schedule interval owned by the containing
/// resource.
#[derive(Debug, Clone)]
struct ButtonState<T> {
    /// Buttons held by the latest physical sample.
    held: HashSet<T>,
    /// Buttons pressed during the containing resource's schedule interval.
    pressed: HashSet<T>,
    /// Buttons released during the containing resource's schedule interval.
    released: HashSet<T>,
    /// Buttons that reached a repeat deadline during the containing schedule interval.
    repeated: HashSet<T>,
    /// Whether the shared repeat pulse fired during the containing schedule interval.
    ///
    /// Gameplay buttons only; see [`InputRepeatState::shared`].
    pulsed: bool,
}

impl<T> Default for ButtonState<T> {
    /// Creates an input state with no held or edge-triggered buttons.
    fn default() -> Self {
        Self {
            held: HashSet::new(),
            pressed: HashSet::new(),
            released: HashSet::new(),
            repeated: HashSet::new(),
            pulsed: false,
        }
    }
}

impl<T> ButtonState<T>
where
    T: Clone + Eq + Hash,
{
    /// Replaces the state with edges derived from the latest physical sample.
    fn update_sample(&mut self, sampled_held: HashSet<T>) {
        self.pressed.clear();
        self.released.clear();
        self.repeated.clear();
        self.pulsed = false;
        for button in &sampled_held {
            if !self.held.contains(button) {
                self.pressed.insert(button.clone());
            }
        }
        for button in &self.held {
            if !sampled_held.contains(button) {
                self.released.insert(button.clone());
            }
        }
        self.held = sampled_held;
    }

    /// Accumulates sampled edges and replaces held state with the latest sample.
    fn accumulate(&mut self, sample: &Self) {
        self.held.clone_from(&sample.held);
        self.pressed.extend(sample.pressed.iter().cloned());
        self.released.extend(sample.released.iter().cloned());
        self.repeated.extend(sample.repeated.iter().cloned());
        self.pulsed |= sample.pulsed;
    }

    /// Transfers accumulated edges into a fixed-frame snapshot.
    fn latch(&mut self, accumulated: &mut Self) {
        self.held.clone_from(&accumulated.held);
        self.pressed = mem::take(&mut accumulated.pressed);
        self.released = mem::take(&mut accumulated.released);
        self.repeated = mem::take(&mut accumulated.repeated);
        self.pulsed = mem::take(&mut accumulated.pulsed);
    }
}

/// Configures repeat timing for held semantic menu buttons.
#[derive(Resource, Debug, Clone)]
pub struct InputRepeatConfig {
    /// Delay in real seconds from a press edge to its first repeat edge.
    pub delay: Duration,
    /// Interval in real seconds between later repeat edges.
    pub interval: Duration,
    /// Semantic buttons that produce repeat edges while held.
    pub buttons: HashSet<InputButton>,
}

impl Default for InputRepeatConfig {
    /// Builds the menu repeat cadence.
    fn default() -> Self {
        Self {
            delay: Duration::from_millis(200),
            interval: Duration::from_millis(50),
            buttons: [
                InputButton::Up,
                InputButton::Down,
                InputButton::Left,
                InputButton::Right,
                InputButton::PagePrevious,
                InputButton::PageNext,
            ]
            .into_iter()
            .collect(),
        }
    }
}

/// Stores the next repeat deadline for each held semantic button and for the shared pulse.
#[derive(Resource, Debug, Default)]
struct InputRepeatState {
    /// Real-time deadlines keyed by semantic gameplay button.
    deadlines: HashMap<InputButton, Duration>,
    /// Real-time deadline of the shared repeat pulse while any gameplay button is held.
    ///
    /// The pulse fires on every new press of any button, then after
    /// [`InputRepeatConfig::delay`] and every [`InputRepeatConfig::interval`] while
    /// any button stays held. A new press restarts the delay. Every held button
    /// counts as repeated on a pulse, so held buttons fire together.
    shared: Option<Duration>,
}

/// Semantic gameplay and debug input sampled for the current variable frame.
///
/// The input sampler produces this resource during [`PreUpdate`]. Variable-frame
/// menu, UI, and debug systems consume it until the next sample.
#[derive(Resource, Debug, Default, Clone)]
pub struct PlayerInput {
    /// Gameplay button state owned by the current variable frame.
    gameplay: ButtonState<InputButton>,
    /// Debug command state owned by the current variable frame.
    debug: ButtonState<DebugInput>,
}

impl PlayerInput {
    /// Creates a pressed and held semantic pulse without physical repeat or debug input.
    pub fn pulse(button: InputButton) -> Self {
        let mut input = Self::default();
        input.gameplay.pressed.insert(button);
        input.gameplay.held.insert(button);
        input.gameplay.pulsed = true;
        input
    }

    /// Reports a physical semantic press for acknowledgement-driven overlays.
    pub fn any_pressed(&self) -> bool {
        !self.gameplay.pressed.is_empty()
    }

    /// Returns whether the semantic gameplay button is held.
    pub fn is_held(&self, button: InputButton) -> bool {
        self.gameplay.held.contains(&button)
    }

    /// Returns whether the semantic gameplay button was pressed.
    pub fn was_pressed(&self, button: InputButton) -> bool {
        self.gameplay.pressed.contains(&button)
    }

    /// Returns whether the semantic gameplay button was released.
    pub fn was_released(&self, button: InputButton) -> bool {
        self.gameplay.released.contains(&button)
    }

    /// Returns whether the semantic gameplay button repeated while held.
    pub fn was_repeated(&self, button: InputButton) -> bool {
        self.gameplay.repeated.contains(&button)
    }

    /// Returns whether the semantic gameplay button was pressed or repeated.
    pub fn was_pressed_or_repeated(&self, button: InputButton) -> bool {
        self.was_pressed(button) || self.was_repeated(button)
    }

    /// Returns whether the semantic gameplay button is held while the shared repeat pulse fires.
    ///
    /// The pulse also fires on a new press of any button, so a button held
    /// before that press fires with it. See [`InputRepeatState::shared`].
    pub fn was_pulsed(&self, button: InputButton) -> bool {
        self.gameplay.pulsed && self.is_held(button)
    }

    /// Returns whether the semantic debug command is held.
    pub fn is_debug_held(&self, button: DebugInput) -> bool {
        self.debug.held.contains(&button)
    }

    /// Returns whether the semantic debug command was pressed.
    pub fn was_debug_pressed(&self, button: DebugInput) -> bool {
        self.debug.pressed.contains(&button)
    }

    /// Returns whether the semantic debug command was released.
    pub fn was_debug_released(&self, button: DebugInput) -> bool {
        self.debug.released.contains(&button)
    }
}

/// Semantic gameplay input latched for the current fixed gameplay frame.
///
/// [`player_input_latch_fixed`] produces this resource during
/// [`FixedPreUpdate`]. Active field, world or battle systems consume it during [`FixedUpdate`], and the
/// next fixed frame replaces its pressed and released edges.
#[derive(Resource, Debug, Default)]
pub struct FixedPlayerInput {
    /// Gameplay button state owned by the current fixed gameplay frame.
    gameplay: ButtonState<InputButton>,
    /// Left stick tilt from the latest physical sample, or `None` inside the dead zone.
    pub stick: Option<AnalogStick>,
    /// Whether movement reads opposite directions; copied from [`MovementReversal`].
    movement_reversed: bool,
}

/// Swaps the movement directions of the field and the world map while `active`.
///
/// The owner sets it, for example a randomizer trap. Movement systems read
/// the directions through [`FixedPlayerInput::is_movement_held`] and
/// [`FixedPlayerInput::movement_stick`]; menus, battles and scripts keep the
/// original directions.
#[derive(Resource, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct MovementReversal {
    /// Whether movement directions are swapped: Up with Down, Left with Right.
    pub active: bool,
}

impl FixedPlayerInput {
    /// Creates fixed input whose given buttons are pressed and held during this fixed frame.
    ///
    /// Development harnesses use it to drive gameplay systems without physical input.
    pub fn pressed(buttons: impl IntoIterator<Item = InputButton>) -> Self {
        let pressed: HashSet<_> = buttons.into_iter().collect();
        Self {
            gameplay: ButtonState {
                held: pressed.clone(),
                pulsed: !pressed.is_empty(),
                pressed,
                ..default()
            },
            stick: None,
            movement_reversed: false,
        }
    }

    /// Returns whether a movement direction is held, after [`MovementReversal`].
    ///
    /// While the reversal is active, Up reads Down, Left reads Right and the
    /// other way round. Other buttons read as [`Self::is_held`].
    pub fn is_movement_held(&self, button: InputButton) -> bool {
        let button = match (self.movement_reversed, button) {
            (false, button) => button,
            (true, InputButton::Up) => InputButton::Down,
            (true, InputButton::Down) => InputButton::Up,
            (true, InputButton::Left) => InputButton::Right,
            (true, InputButton::Right) => InputButton::Left,
            (true, button) => button,
        };
        self.is_held(button)
    }

    /// Returns the stick tilt for movement, pointing the other way while
    /// [`MovementReversal`] is active.
    pub fn movement_stick(&self) -> Option<AnalogStick> {
        self.stick.as_ref().map(|stick| AnalogStick {
            direction: if self.movement_reversed {
                -stick.direction
            } else {
                stick.direction
            },
            magnitude: stick.magnitude,
        })
    }

    /// Returns whether the semantic gameplay button is held.
    pub fn is_held(&self, button: InputButton) -> bool {
        self.gameplay.held.contains(&button)
    }

    /// Returns whether the semantic gameplay button was pressed.
    pub fn was_pressed(&self, button: InputButton) -> bool {
        self.gameplay.pressed.contains(&button)
    }

    /// Returns whether the semantic gameplay button repeated during this fixed frame.
    pub fn was_repeated(&self, button: InputButton) -> bool {
        self.gameplay.repeated.contains(&button)
    }

    /// Returns whether the semantic gameplay button was pressed or repeated.
    pub fn was_pressed_or_repeated(&self, button: InputButton) -> bool {
        self.was_pressed(button) || self.was_repeated(button)
    }

    /// Returns whether the semantic gameplay button is held while the shared repeat pulse fires.
    ///
    /// See [`PlayerInput::was_pulsed`].
    pub fn was_pulsed(&self, button: InputButton) -> bool {
        self.gameplay.pulsed && self.is_held(button)
    }
}

/// Accumulates gameplay edges between fixed gameplay frames.
///
/// [`player_input_sample`] updates this resource during [`PreUpdate`], and
/// [`player_input_latch_fixed`] drains its edges during [`FixedPreUpdate`]. Held
/// state remains authoritative across fixed frames without a new sample.
#[derive(Resource, Debug, Default)]
struct FixedPlayerInputAccumulator {
    /// Gameplay buttons accumulated for the next fixed gameplay frame.
    gameplay: ButtonState<InputButton>,
    /// Left stick tilt from the latest physical sample.
    stick: Option<AnalogStick>,
}

/// Clears input edges at a scene handoff while preserving held buttons.
///
/// Scene owners produce this message in [`Last`]. Input sampling consumes it in
/// [`PreUpdate`] before gameplay can observe edges belonging to the old scene.
#[derive(Message)]
pub struct ClearInputEdges;

/// Discards handoff edges after physical sampling and before fixed input latching.
fn clear_handoff_edges(
    mut messages: MessageReader<ClearInputEdges>,
    mut input: ResMut<PlayerInput>,
    mut fixed: ResMut<FixedPlayerInput>,
    mut accumulator: ResMut<FixedPlayerInputAccumulator>,
    mut repeats: ResMut<InputRepeatState>,
) {
    if messages.read().next().is_none() {
        return;
    }
    messages.clear();
    for state in [
        &mut input.gameplay,
        &mut fixed.gameplay,
        &mut accumulator.gameplay,
    ] {
        state.pressed.clear();
        state.released.clear();
        state.repeated.clear();
        state.pulsed = false;
    }
    repeats.deadlines.clear();
    repeats.shared = None;
}

/// Plugin that samples physical input into [`PlayerInput`].
pub struct PlayerInputPlugin;

impl Plugin for PlayerInputPlugin {
    /// Registers semantic input resources and sampling systems.
    fn build(&self, app: &mut App) {
        crate::preferences::register(app);
        app.add_message::<ClearInputEdges>()
            .init_resource::<InputButtonConfig>()
            .init_resource::<ActiveInputDevice>()
            .init_resource::<customize::BindingCapture>()
            .init_resource::<InputRepeatConfig>()
            .init_resource::<InputRepeatState>()
            .init_resource::<PlayerInput>()
            .init_resource::<FixedPlayerInput>()
            .init_resource::<FixedPlayerInputAccumulator>()
            .init_resource::<MovementReversal>()
            .add_systems(
                PreUpdate,
                (customize::apply, player_input_sample, clear_handoff_edges)
                    .chain()
                    .in_set(PlayerInputSystems)
                    .after(InputSystems),
            )
            .add_systems(FixedPreUpdate, player_input_latch_fixed);
    }
}

/// Orders semantic input sampling in [`PreUpdate`] after Bevy's input systems.
///
/// Systems that change physical key state for the current frame run before this set.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PlayerInputSystems;

/// Marks that a screen reads typed text from the keyboard.
///
/// A text entry screen inserts it while it is open and removes it when it
/// closes. While it exists, keyboard bindings of keys that type text, Enter
/// and Backspace produce no buttons, so letters do not act as game buttons.
/// Other keys and gamepads keep their bindings.
#[derive(Resource, Debug, Default)]
pub struct KeyboardTextInput;

/// Returns whether a key types text or ends or edits a typed text.
fn types_text(key: &KeyCode) -> bool {
    matches!(
        key,
        KeyCode::KeyA
            | KeyCode::KeyB
            | KeyCode::KeyC
            | KeyCode::KeyD
            | KeyCode::KeyE
            | KeyCode::KeyF
            | KeyCode::KeyG
            | KeyCode::KeyH
            | KeyCode::KeyI
            | KeyCode::KeyJ
            | KeyCode::KeyK
            | KeyCode::KeyL
            | KeyCode::KeyM
            | KeyCode::KeyN
            | KeyCode::KeyO
            | KeyCode::KeyP
            | KeyCode::KeyQ
            | KeyCode::KeyR
            | KeyCode::KeyS
            | KeyCode::KeyT
            | KeyCode::KeyU
            | KeyCode::KeyV
            | KeyCode::KeyW
            | KeyCode::KeyX
            | KeyCode::KeyY
            | KeyCode::KeyZ
            | KeyCode::Digit0
            | KeyCode::Digit1
            | KeyCode::Digit2
            | KeyCode::Digit3
            | KeyCode::Digit4
            | KeyCode::Digit5
            | KeyCode::Digit6
            | KeyCode::Digit7
            | KeyCode::Digit8
            | KeyCode::Digit9
            | KeyCode::Space
            | KeyCode::Minus
            | KeyCode::Equal
            | KeyCode::BracketLeft
            | KeyCode::BracketRight
            | KeyCode::Backslash
            | KeyCode::Semicolon
            | KeyCode::Quote
            | KeyCode::Comma
            | KeyCode::Period
            | KeyCode::Slash
            | KeyCode::Backquote
            | KeyCode::Enter
            | KeyCode::NumpadEnter
            | KeyCode::Backspace
    )
}

/// Returns the connected gamepads while a game window has the focus.
///
/// Gamepads report their state also while the window is unfocused, so the
/// game ignores them then. The keyboard needs no gate: the window receives
/// key events only while it has the focus, and the control channel writes
/// keyboard state.
fn focused_gamepads<'a>(
    windows: &Query<&Window>,
    gamepads: &'a Query<&Gamepad>,
) -> Vec<&'a Gamepad> {
    if windows.iter().any(|window| window.focused) {
        gamepads.iter().collect()
    } else {
        Vec::new()
    }
}

/// Samples keyboard and gamepad state into semantic input state.
///
/// Gamepads count only while a game window has the focus; held gamepad
/// buttons release when the focus goes.
fn player_input_sample(
    keyboard: Res<ButtonInput<KeyCode>>,
    config: Res<InputButtonConfig>,
    repeat_config: Res<InputRepeatConfig>,
    time: Res<Time<Real>>,
    windows: Query<&Window>,
    gamepads: Query<&Gamepad>,
    mut input: ResMut<PlayerInput>,
    mut repeat_state: ResMut<InputRepeatState>,
    mut fixed_accumulator: ResMut<FixedPlayerInputAccumulator>,
    capture: Res<customize::BindingCapture>,
    mut device: ResMut<ActiveInputDevice>,
    text_input: Option<Res<KeyboardTextInput>>,
) {
    let gamepads = focused_gamepads(&windows, &gamepads);
    if keyboard.get_just_pressed().next().is_some() {
        device.set_if_neq(ActiveInputDevice(InputDevice::Keyboard));
    }
    if let Some(gamepad) = gamepads
        .iter()
        .find(|gamepad| gamepad.get_just_pressed().next().is_some())
    {
        device.set_if_neq(ActiveInputDevice(match gamepad.vendor_id() {
            Some(SONY_VENDOR_ID) => InputDevice::PlayStation,
            _ => InputDevice::Xbox,
        }));
    }

    if capture.suppress {
        *input = PlayerInput::default();
        *repeat_state = InputRepeatState::default();
        *fixed_accumulator = FixedPlayerInputAccumulator::default();
        return;
    }

    let mut held = HashSet::new();
    for binding in &config.buttons {
        if text_input.is_some()
            && matches!(&binding.source, PhysicalInput::Key { key_code } if types_text(key_code))
        {
            continue;
        }
        if physical_input_active(&binding.source, &keyboard, &gamepads, config.axis_dead_zone) {
            held.insert(binding.target);
        }
    }

    let mut debug_held = HashSet::new();
    for binding in &config.debug_buttons {
        if physical_input_active(&binding.source, &keyboard, &gamepads, config.axis_dead_zone) {
            debug_held.insert(binding.target);
        }
    }

    input.gameplay.update_sample(held);
    update_repeats(
        &mut input.gameplay,
        &mut repeat_state,
        &repeat_config,
        time.elapsed(),
    );
    input.debug.update_sample(debug_held);
    fixed_accumulator.gameplay.accumulate(&input.gameplay);
    fixed_accumulator.stick = gamepads
        .iter()
        .find_map(|gamepad| analog_stick(gamepad.left_stick(), config.stick_dead_zone));
}

/// Converts a raw stick vector into a tilt outside the radial dead zone.
///
/// `raw` is in normalized stick units with positive Y up. Returns `None` when
/// the tilt is inside `dead_zone`.
fn analog_stick(raw: Vec2, dead_zone: f32) -> Option<AnalogStick> {
    let length = raw.length();
    // A dead zone at or above full tilt would divide by zero or a negative span.
    if !(0.0..1.0).contains(&dead_zone) || length <= dead_zone {
        return None;
    }
    let direction = Dir2::new(raw).ok()?;
    Some(AnalogStick {
        direction,
        magnitude: ((length - dead_zone) / (1.0 - dead_zone)).min(1.0),
    })
}

/// Produces at most one repeat edge per held button and variable frame, and the shared pulse.
fn update_repeats(
    buttons: &mut ButtonState<InputButton>,
    state: &mut InputRepeatState,
    config: &InputRepeatConfig,
    elapsed: Duration,
) {
    for released in &buttons.released {
        state.deadlines.remove(released);
    }
    for pressed in &buttons.pressed {
        if config.buttons.contains(pressed) {
            state.deadlines.insert(*pressed, elapsed + config.delay);
        }
    }
    for held in &buttons.held {
        if buttons.pressed.contains(held) || !config.buttons.contains(held) {
            continue;
        }
        let Some(deadline) = state.deadlines.get_mut(held) else {
            state.deadlines.insert(*held, elapsed + config.delay);
            continue;
        };
        if elapsed >= *deadline {
            buttons.repeated.insert(*held);
            *deadline = elapsed + config.interval;
        }
    }
    // The shared pulse covers every gameplay button, also those outside `config.buttons`.
    if !buttons.pressed.is_empty() {
        buttons.pulsed = true;
        state.shared = Some(elapsed + config.delay);
    } else if buttons.held.is_empty() {
        state.shared = None;
    } else {
        match state.shared {
            Some(deadline) if elapsed >= deadline => {
                buttons.pulsed = true;
                state.shared = Some(elapsed + config.interval);
            }
            Some(_) => {}
            // Held buttons without a press edge follow a cleared handoff.
            None => state.shared = Some(elapsed + config.delay),
        }
    }
}

/// Latches accumulated gameplay input for the fixed field frame.
fn player_input_latch_fixed(
    mut input: ResMut<FixedPlayerInput>,
    mut accumulator: ResMut<FixedPlayerInputAccumulator>,
    reversal: Res<MovementReversal>,
) {
    input.gameplay.latch(&mut accumulator.gameplay);
    input.stick.clone_from(&accumulator.stick);
    input.movement_reversed = reversal.active;
}

/// Returns whether a physical input source is active in the latest Bevy input sample.
fn physical_input_active(
    source: &PhysicalInput,
    keyboard: &ButtonInput<KeyCode>,
    gamepads: &[&Gamepad],
    axis_dead_zone: f32,
) -> bool {
    match source {
        PhysicalInput::Key { key_code } => keyboard.pressed(*key_code),
        PhysicalInput::GamepadButton { button } => {
            gamepads.iter().any(|gamepad| gamepad.pressed(*button))
        }
        PhysicalInput::GamepadAxis { axis, direction } => gamepads.iter().any(|gamepad| {
            let Some(value) = gamepad.get(*axis) else {
                return false;
            };
            match direction {
                AxisDirection::Positive => value > axis_dead_zone,
                AxisDirection::Negative => value < -axis_dead_zone,
            }
        }),
    }
}
