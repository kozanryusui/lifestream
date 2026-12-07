//! Owns the dialog slots of the active scene and advances them on the fixed tick.
//!
//! Scene script hosts change [`DialogHost`] synchronously: they configure,
//! move and restyle slots, request messages and choices and request closures.
//! The phase of a slot is authoritative for script waits; rendering never
//! changes it. [`DialogSlot::phase`] derives it from the pending request, the
//! close latch and the size stage of the slot's window.
//!
//! A scene adapter chains the fixed systems:
//!
//! | System | Work |
//! | --- | --- |
//! | [`ui_reset_dialog_windows`] | removes every window at once after a script reset request |
//! | [`ui_apply_dialog_config`] | moves and restyles visible windows after script changes |
//! | [`ui_accept_dialog_requests`] | spawns or reuses the window of each requested slot and shows its first size step |
//! | [`ui_advance_dialog_windows`] | grows and shrinks windows by one frame, ends closures |
//!
//! The advance must run before the accept of the same tick, so a new window
//! does not step twice. Text playback runs before the advance when a confirm
//! must start the shrink in its own tick (fields) and after the accept
//! otherwise (worlds). Field windows take the frames of the original integer
//! size steps (a 74-pixel side opens in 5 frames); world windows take 4.
//! [`ui_interpolate_dialog_reveal`] runs in `Update` and interpolates the
//! window size between the last two fixed ticks. The adapter drains
//! [`DialogHost::take_closures`] and [`DialogHost::take_reset_windows`] after
//! the advance and gives windows its scene cleanup marker. The reset runs
//! first in the tick, before text playback.

use super::{AskState, DialogContent, DialogWindow, DialogWindowConfig, PendingClose, TextRules};
use crate::{
    animation::{UiWindowReveal, WindowPhase},
    clock::{ClockRequest, WindowNumber},
    geometry::UiRectCoordinates,
    gradient::UiGradientMaterial,
    resources::{GuiResources, TextFont},
    text::{
        layout::dialog_size,
        stream::{PendingText, ScrollSpeed},
    },
    window::{
        clamp_window_position, move_window, restyle_window, spawn_window, UiWindow,
        UiWindowBackground, UiWindowBorderPiece, UiWindowId, UiWindowInitialPhase,
    },
    LifestreamUi, UiRectLowRes,
};
use lifestream_app::{game::GameMemory, interpolation::Interpolated};

use bevy::prelude::*;
use lifestream_formats::common::text::{names::resolve_names, Character};
use lifestream_state::FF7Memory;
use lifestream_types::{WindowId, WindowMode};
use log::debug;
use std::{array, mem};

/// Frames that a world window takes to grow to full size or shrink to zero.
const WORLD_REVEAL_FRAMES: u8 = 4;

/// Upper bound for the simulated size steps of a field window.
const MAX_REVEAL_FRAMES: u8 = 64;

/// Returns the frames a field window side of `size` logical UI pixels takes to open.
///
/// The side starts at `max(size / 4, 8)` in the accept frame and grows by
/// `size / 4` per frame, clamped to `8..=size`. It is open in the frame in
/// which it reaches `size`; a 74-pixel side opens in its fifth frame.
fn open_frames(size: u16) -> u8 {
    let step = size / 4;
    let mut current = step.max(8);
    let mut frames = 1;
    while frames < MAX_REVEAL_FRAMES {
        frames += 1;
        current = current.saturating_add(step).max(8).min(size);
        if current == size {
            break;
        }
    }
    frames
}

/// Returns the frames a field window side of `size` logical UI pixels takes to close.
///
/// The side shrinks by `size / 4` per frame and stays at least `8`. The window
/// is free in the frame in which the side is below `9`.
fn close_frames(size: u16) -> u8 {
    let step = size / 4;
    let mut current = size;
    let mut frames = 0;
    while frames < MAX_REVEAL_FRAMES {
        frames += 1;
        current = if current < 8 {
            8
        } else {
            current.saturating_sub(step)
        };
        if current < 9 {
            break;
        }
    }
    frames
}

/// Identifies the lifetime of a dialog slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DialogPhase {
    /// No request is pending and no window is visible.
    Idle,
    /// A request is accepted and its window grows.
    Opening,
    /// The window is open, including text playback and input waits.
    Open,
    /// A closure is requested or the window shrinks.
    Closing,
}

/// Selects the UI plane, window identity and text rules of the host's windows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DialogPlane {
    /// Field dialogs, drawn on the field UI plane.
    Field,
    /// World dialogs, drawn on the world UI plane.
    World,
}

/// Holds a request until the fixed accept applies it.
#[derive(Debug)]
enum DialogRequest {
    /// Shows text in the slot's window.
    Text {
        /// Message characters; name controls expand at acceptance.
        text: Vec<Character>,
        /// Inclusive first and last choice lines, or `None` for a message.
        choices: Option<[u8; 2]>,
    },
    /// Opens an empty window at full size for clock content.
    Open,
}

/// Holds the window of a dialog slot.
#[derive(Debug)]
enum SlotWindow {
    /// The slot has no window.
    Hidden,
    /// The slot shows a window.
    Shown {
        /// Window root.
        entity: Entity,
        /// Size animation stage that [`ui_advance_dialog_windows`] advances.
        stage: WindowStage,
    },
}

/// Names the size animation stage of a slot window.
#[derive(Debug, PartialEq, Eq)]
enum WindowStage {
    /// The window grows.
    Opening,
    /// The window is full size.
    Open,
    /// The window shrinks; the stage ends when the window is removed.
    Closing,
}

/// Holds the configuration and lifetime of a dialog slot.
#[derive(Debug)]
pub struct DialogSlot {
    /// Geometry and playback options for the next window of the slot.
    pub config: DialogWindowConfig,
    /// Request that the next fixed accept applies.
    request: Option<DialogRequest>,
    /// Whether a script requested the closure of the slot's window.
    close: bool,
    /// Whether a script moved the slot since the last fixed tick.
    moved: bool,
    /// Whether a script changed the mode or interaction since the last fixed tick.
    restyled: bool,
    /// Window of the slot and its size stage.
    window: SlotWindow,
    /// Counter that every window of the slot shows.
    pub number: WindowNumber,
    /// Window-local top-left corner of the clock in logical UI pixels, or
    /// [`None`] when the slot shows no clock.
    ///
    /// Every window of the slot shows the clock until a script clears it.
    pub clock: Option<(u8, u8)>,
}

impl DialogSlot {
    /// Returns an idle slot with the default geometry of slot `index`.
    fn new(index: usize) -> Self {
        Self {
            config: DialogWindowConfig::wrest_default(index),
            request: None,
            close: false,
            moved: false,
            restyled: false,
            window: SlotWindow::Hidden,
            number: WindowNumber::default(),
            clock: None,
        }
    }

    /// Returns the authoritative lifetime that script waits read.
    ///
    /// | Slot state | Phase |
    /// |---|---|
    /// | text request, no window or a shrinking window | [`DialogPhase::Opening`] |
    /// | empty-window request, no window | [`DialogPhase::Open`] |
    /// | close latch set | [`DialogPhase::Closing`] |
    /// | window shown | the window's size stage |
    /// | otherwise | [`DialogPhase::Idle`] |
    pub fn phase(&self) -> DialogPhase {
        let hidden_or_closing = match &self.window {
            SlotWindow::Hidden => true,
            SlotWindow::Shown { stage, .. } => *stage == WindowStage::Closing,
        };
        match (&self.request, &self.window) {
            (Some(DialogRequest::Text { .. }), _) if hidden_or_closing => DialogPhase::Opening,
            (Some(DialogRequest::Open), SlotWindow::Hidden) => DialogPhase::Open,
            _ if self.close => DialogPhase::Closing,
            (_, SlotWindow::Shown { stage, .. }) => match stage {
                WindowStage::Opening => DialogPhase::Opening,
                WindowStage::Open => DialogPhase::Open,
                WindowStage::Closing => DialogPhase::Closing,
            },
            (_, SlotWindow::Hidden) => DialogPhase::Idle,
        }
    }

    /// Returns the window root while the slot shows a window.
    fn entity(&self) -> Option<Entity> {
        match &self.window {
            SlotWindow::Hidden => None,
            SlotWindow::Shown { entity, .. } => Some(*entity),
        }
    }

    /// Sets the size stage of the slot's window, if the slot shows one.
    fn set_stage(&mut self, next: WindowStage) {
        if let SlotWindow::Shown { stage, .. } = &mut self.window {
            *stage = next;
        }
    }
}

/// Reports a window that finished its closure.
#[derive(Debug, Clone)]
pub struct DialogClosure {
    /// Slot of the closed window.
    pub window: WindowId,
    /// Selected choice line, or `None` when the window showed no choice.
    pub selection: Option<u8>,
}

/// Stores the dialog slots of the active scene.
///
/// A scene adapter resets the host at scene load. Scripts change it
/// synchronously; the fixed systems of this module advance the phases. The
/// closures stay queued until the adapter takes them.
#[derive(Resource, Debug)]
pub struct DialogHost {
    /// UI plane of windows spawned by the host.
    plane: DialogPlane,
    /// Slots indexed by [`WindowId::as_index`].
    slots: [DialogSlot; WindowId::COUNT],
    /// Font and names of the loaded field, recorded at field load. `None` on other planes.
    pub field_text: Option<FieldDialogText>,
    /// Closures that the scene adapter has not taken yet.
    closures: Vec<DialogClosure>,
    /// Clock requests that the clock system has not applied yet.
    clock_requests: Vec<ClockRequest>,
    /// Whether a script requested the removal of every window.
    reset_requested: bool,
    /// Slots whose window the last reset removed, until the adapter takes them.
    reset_windows: Vec<WindowId>,
}

/// Language-dependent text state of a loaded field.
///
/// The field scene records it at field load and the host keeps it until the next
/// reset. A field keeps the dialogs that it loaded across a language change, so
/// while [`Self::font`] differs from the font of the active language, its dialogs
/// draw in [`Self::font`] and expand [`Self::names`]. These names do not follow
/// renames after the field load.
#[derive(Debug, Clone)]
pub struct FieldDialogText {
    /// Font of the language that the field loaded in.
    pub font: TextFont,
    /// Character names at field load in the encoding of [`Self::font`].
    pub names: [[u8; 12]; 9],
}

impl FieldDialogText {
    /// Records the font of the active language and the names in `memory`.
    pub fn record(gui: &GuiResources, memory: &FF7Memory) -> Self {
        Self {
            font: gui.font,
            names: character_names(memory),
        }
    }
}

/// Returns the name bytes of the first nine character records.
fn character_names(memory: &FF7Memory) -> [[u8; 12]; 9] {
    array::from_fn(|index| {
        memory
            .savemap()
            .character_records
            .get(index)
            .map_or([0xff; 12], |record| record.name)
    })
}

impl Default for DialogHost {
    /// Starts with idle field slots.
    fn default() -> Self {
        Self {
            plane: DialogPlane::Field,
            slots: array::from_fn(DialogSlot::new),
            field_text: None,
            closures: Vec::new(),
            clock_requests: Vec::new(),
            reset_requested: false,
            reset_windows: Vec::new(),
        }
    }
}

impl DialogHost {
    /// Resets every slot to idle defaults for a scene on `plane`.
    ///
    /// Windows of the previous scene stay with their scene cleanup; the host
    /// no longer advances them.
    pub fn reset(&mut self, plane: DialogPlane) {
        *self = Self {
            plane,
            ..Default::default()
        };
    }

    /// Returns the slot of `window`.
    pub fn slot(&self, window: &WindowId) -> &DialogSlot {
        &self.slots[window.as_index()]
    }

    /// Returns the configuration of `window` for change.
    ///
    /// Changes apply to the next window of the slot.
    pub fn config_mut(&mut self, window: &WindowId) -> &mut DialogWindowConfig {
        &mut self.slots[window.as_index()].config
    }

    /// Sets the geometry of the next window of the slot, in logical UI pixels.
    ///
    /// The position clamps so that the window stays 8 pixels inside the screen.
    /// A visible window keeps its geometry.
    pub fn place(&mut self, window: &WindowId, x: i16, y: i16, w: u16, h: u16) {
        let (x, y) = clamp_window_position(x, y, w, h);
        let config = self.config_mut(window);
        config.x = x;
        config.y = y;
        config.w = w;
        config.h = h;
    }

    /// Moves the slot by signed `x`, `y` in logical UI pixels, without clamping.
    ///
    /// A visible window follows at the next fixed tick.
    pub fn move_by(&mut self, window: &WindowId, x: i16, y: i16) {
        let slot = &mut self.slots[window.as_index()];
        slot.config.x = slot.config.x.saturating_add(x);
        slot.config.y = slot.config.y.saturating_add(y);
        slot.moved = true;
    }

    /// Sets the display mode and interaction of the slot.
    ///
    /// A visible window follows at the next fixed tick.
    pub fn set_mode(&mut self, window: &WindowId, mode: WindowMode, interactable: bool) {
        let slot = &mut self.slots[window.as_index()];
        slot.config.mode = mode;
        slot.config.interactable = interactable;
        slot.restyled = true;
    }

    /// Restores the defaults of the slot and closes its window.
    ///
    /// The counter loses its position and digit count and keeps its value.
    /// The clock leaves the slot.
    pub fn restore(&mut self, window: &WindowId) {
        let slot = &mut self.slots[window.as_index()];
        slot.config = DialogWindowConfig::wrest_default(window.as_index());
        slot.number = WindowNumber {
            value: slot.number.value,
            ..WindowNumber::default()
        };
        slot.clock = None;
        self.close(window);
    }

    /// Shows the slot's counter with its first digit at `x`, `y`.
    ///
    /// `x` and `y` are window-local logical UI pixels from the top-left
    /// corner. The counter shows in the current and every later window of the
    /// slot until [`DialogHost::hide_number`] or [`DialogHost::restore`].
    pub fn show_number(&mut self, window: &WindowId, x: u8, y: u8) {
        self.slots[window.as_index()].number.position = Some((x, y));
    }

    /// Hides the slot's counter and keeps its value and digit count.
    pub fn hide_number(&mut self, window: &WindowId) {
        self.slots[window.as_index()].number.position = None;
    }

    /// Sets the value and shown digit count of the slot's counter.
    pub fn set_number(&mut self, window: &WindowId, value: u32, digits: u8) {
        let number = &mut self.slots[window.as_index()].number;
        number.value = value;
        number.digits = digits;
    }

    /// Requests a window with `text` and optional inclusive choice lines.
    ///
    /// An idle or closing slot enters [`DialogPhase::Opening`] and gets a new
    /// window. An opening or open window takes the text at the next fixed tick
    /// unless its closure started.
    pub fn show(&mut self, window: &WindowId, text: Vec<Character>, choices: Option<[u8; 2]>) {
        let slot = &mut self.slots[window.as_index()];
        slot.request = Some(DialogRequest::Text { text, choices });
        slot.close = false;
    }

    /// Requests an empty window at full size for clock content.
    ///
    /// A slot with a visible or requested window ignores it.
    pub fn open(&mut self, window: &WindowId) {
        let slot = &mut self.slots[window.as_index()];
        if slot.request.is_none() && matches!(slot.window, SlotWindow::Hidden) {
            slot.request = Some(DialogRequest::Open);
        }
    }

    /// Requests the closure of the slot's window. An idle slot ignores it.
    pub fn close(&mut self, window: &WindowId) {
        let slot = &mut self.slots[window.as_index()];
        if slot.phase() != DialogPhase::Idle {
            slot.close = true;
        }
    }

    /// Opens the slot's window at full size and shows a clock at `x`, `y`.
    ///
    /// `x` and `y` are window-local logical UI pixels from the top-left corner.
    /// Later windows of the slot show the clock as well.
    pub fn show_clock(&mut self, window: &WindowId, x: u8, y: u8) {
        self.open(window);
        self.slots[window.as_index()].clock = Some((x, y));
        self.clock_requests.push(ClockRequest::Show {
            window: *window,
            x,
            y,
        });
    }

    /// Removes the clock from the slot's window and its later windows.
    pub fn clear_clock(&mut self, window: &WindowId) {
        self.slots[window.as_index()].clock = None;
        self.clock_requests
            .push(ClockRequest::Clear { window: *window });
    }

    /// Takes the clock requests queued since the last call.
    pub fn take_clock_requests(&mut self) -> Vec<ClockRequest> {
        mem::take(&mut self.clock_requests)
    }

    /// Requests the removal of every window before the next script tick.
    ///
    /// [`ui_reset_dialog_windows`] removes the windows without a close
    /// animation. Geometry, mode, clock and counter state stay.
    pub fn request_reset(&mut self) {
        self.reset_requested = true;
    }

    /// Takes the slots whose window the last reset removed.
    pub fn take_reset_windows(&mut self) -> Vec<WindowId> {
        mem::take(&mut self.reset_windows)
    }

    /// Takes the closures that finished since the last call.
    pub fn take_closures(&mut self) -> Vec<DialogClosure> {
        mem::take(&mut self.closures)
    }
}

/// Holds the fixed-tick window size of a host window for interpolation.
#[derive(Component, Debug, Default)]
pub struct DialogReveal {
    /// Frames since the window began to grow or shrink, counting the accept frame.
    frames: u8,
    /// Frames from the accept frame until the window is full size.
    open_frames: u8,
    /// Frames from the first shrink step until the window is free.
    close_frames: u8,
    /// Revealed fraction of the full size after the last two fixed ticks.
    size: Interpolated<f32>,
}

/// Moves and restyles visible windows after script changes in the scene's late fixed phase.
///
/// Runs before [`ui_accept_dialog_requests`], so a window that a script
/// requests in the same tick spawns with the new configuration.
pub fn ui_apply_dialog_config(
    mut host: ResMut<DialogHost>,
    mut windows: Query<(
        &mut Transform,
        &mut UiWindow,
        &mut DialogContent,
        Option<&Children>,
    )>,
    mut backgrounds: Query<
        (&mut Visibility, &MeshMaterial2d<UiGradientMaterial>),
        (With<UiWindowBackground>, Without<UiWindowBorderPiece>),
    >,
    mut borders: Query<&mut Visibility, (With<UiWindowBorderPiece>, Without<UiWindowBackground>)>,
    mut materials: ResMut<Assets<UiGradientMaterial>>,
) {
    for slot in &mut host.slots {
        let (moved, restyled) = (mem::take(&mut slot.moved), mem::take(&mut slot.restyled));
        let Some(entity) = slot.entity() else {
            continue;
        };
        let Ok((mut transform, mut window, mut content, children)) = windows.get_mut(entity) else {
            continue;
        };
        if moved {
            move_window(&mut transform, &window, slot.config.x, slot.config.y);
        }
        if restyled {
            content.mode = slot.config.mode;
            content.interactable = slot.config.interactable;
            restyle_window(
                &mut window,
                children,
                &mut backgrounds,
                &mut borders,
                &mut materials,
                &slot.config.mode,
            );
        }
    }
}

/// Spawns or reuses the window of each requested slot after the scene's script tick.
///
/// Text goes to the visible window of the slot unless its closure started;
/// otherwise a new window replaces it and shows its first size step in this
/// tick. Name controls expand at acceptance with the names in game memory, or with
/// the names of [`FieldDialogText`] while the field keeps another font. A new
/// text window takes its size from the text, unless it shows a clock or counter
/// at a script position: a Japanese window always, as the original does (measured
/// in field `shpin_3`), and a window of another font only when the text does not
/// fit the configured size, so the window only grows and stock text that fits
/// keeps the script's size. The size replaces the slot's configured
/// size, and the position clamps again so that the window stays 8 pixels inside the
/// screen.
/// The adapter must apply deferred commands before the next
/// [`ui_advance_dialog_windows`].
pub fn ui_accept_dialog_requests(
    mut commands: Commands,
    mut ui: LifestreamUi,
    memory: Res<GameMemory>,
    mut host: ResMut<DialogHost>,
    windows: Query<(&WindowPhase, Has<PendingClose>)>,
) {
    // A field in the font of another language keeps its own names, so a dialog needs one font.
    let (font, names) = match &host.field_text {
        Some(field) if field.font != ui.gui.font => (field.font, field.names),
        _ => (ui.gui.font, character_names(&memory.memory)),
    };
    let party = memory.memory.party_members().map(|id| {
        let index = usize::from(id.to_raw());
        (index < 9).then_some(index)
    });
    let plane = host.plane;
    for (index, slot) in host.slots.iter_mut().enumerate() {
        let Some(request) = slot.request.take() else {
            continue;
        };
        let Some(window) = u8::try_from(index).ok().and_then(WindowId::new) else {
            continue;
        };
        let live = slot.entity().filter(|entity| {
            windows
                .get(*entity)
                .is_ok_and(|(phase, closing)| !closing && !matches!(phase, WindowPhase::Closing))
        });
        let characters = match &request {
            DialogRequest::Text { text, .. } => Some(resolve_names(text, &names, &party)),
            DialogRequest::Open => None,
        };
        let root = match live {
            Some(root) => root,
            None => {
                if let Some(entity) = slot.entity() {
                    commands.entity(entity).despawn();
                }
                if slot.clock.is_none() && slot.number.position.is_none() {
                    let measured = characters
                        .as_deref()
                        .and_then(|text| dialog_size(text, &font, &ui.gui));
                    let size = match font {
                        TextFont::Japanese => measured,
                        _ => measured
                            .filter(|&(w, h)| w > slot.config.w || h > slot.config.h)
                            .map(|(w, h)| (w.max(slot.config.w), h.max(slot.config.h))),
                    };
                    if let Some((w, h)) =
                        size.filter(|&(w, h)| (w, h) != (slot.config.w, slot.config.h))
                    {
                        // The script clamped the position for its own size, so
                        // the measured size clamps it again to stay on screen.
                        let (x, y) = clamp_window_position(slot.config.x, slot.config.y, w, h);
                        slot.config.x = x;
                        slot.config.y = y;
                        slot.config.w = w;
                        slot.config.h = h;
                    }
                }
                let config = &slot.config;
                let rect = UiRectLowRes::new(config.x, config.y, config.w, config.h).logical_rect();
                let (id, rules) = match plane {
                    DialogPlane::Field => (UiWindowId::FieldDialog(window), TextRules::Field),
                    DialogPlane::World => (UiWindowId::WorldDialog, TextRules::World),
                };
                let open = matches!(request, DialogRequest::Open);
                let (open_frames, close_frames) = match plane {
                    DialogPlane::Field => (
                        open_frames(config.w).max(open_frames(config.h)),
                        close_frames(config.w).max(close_frames(config.h)),
                    ),
                    DialogPlane::World => (WORLD_REVEAL_FRAMES, WORLD_REVEAL_FRAMES),
                };
                // The accept frame shows the first size step.
                let start = if open {
                    1.0
                } else {
                    1.0 / f32::from(open_frames.max(1))
                };
                let reveal = DialogReveal {
                    frames: 1,
                    open_frames,
                    close_frames,
                    size: Interpolated::new(start),
                };
                let spawned = spawn_window(
                    &mut commands,
                    &ui.gui,
                    &mut ui.meshes,
                    &mut ui.gradient_materials,
                    id,
                    &rect,
                    config.mode,
                    if open {
                        UiWindowInitialPhase::Open
                    } else {
                        UiWindowInitialPhase::Opening
                    },
                );
                commands.entity(spawned.root).insert((
                    DialogWindow { window },
                    DialogContent {
                        width: config.w,
                        height: config.h,
                        mode: config.mode,
                        interactable: config.interactable,
                        rules,
                        immediate: config.immediate,
                    },
                    reveal,
                    ScrollSpeed(1.0),
                ));
                slot.window = SlotWindow::Shown {
                    entity: spawned.root,
                    stage: if open {
                        WindowStage::Open
                    } else {
                        WindowStage::Opening
                    },
                };
                spawned.root
            }
        };
        let (DialogRequest::Text { choices, .. }, Some(characters)) = (request, characters) else {
            continue;
        };
        debug!(
            "Dialog window {}: {}",
            window.as_u8(),
            characters.iter().map(|c| c.to_string()).collect::<String>()
        );
        commands.entity(root).insert(PendingText {
            characters,
            font,
            clock: slot.clock,
        });
        if let Some([first, last]) = choices {
            commands.entity(root).insert(AskState {
                first,
                last,
                selection: first,
            });
        }
    }
}

/// Grows or shrinks each host window by one frame.
///
/// A scripted closure or a confirmed text ([`PendingClose`]) starts the
/// shrink with its first step. When the window frees, the slot becomes idle
/// and a [`DialogClosure`] with the choice selection is queued.
pub fn ui_advance_dialog_windows(
    mut commands: Commands,
    mut host: ResMut<DialogHost>,
    mut windows: Query<(
        &mut DialogReveal,
        &mut WindowPhase,
        &DialogWindow,
        Option<&PendingClose>,
        Option<&AskState>,
    )>,
) {
    let host = &mut *host;
    for slot in &mut host.slots {
        let Some(entity) = slot.entity() else {
            continue;
        };
        let Ok((mut reveal, mut phase, dialog, pending, ask)) = windows.get_mut(entity) else {
            // A window that left without its closure releases the slot so
            // that scripts do not wait for it. A pending request keeps the
            // slot opening for the next accept.
            slot.window = SlotWindow::Hidden;
            slot.close = false;
            continue;
        };
        reveal.size.advance();
        // A confirmed text sets the closing phase itself, so the slot stage
        // decides when the shrink count starts.
        let close_requested =
            pending.is_some() || slot.close || matches!(*phase, WindowPhase::Closing);
        let closing = matches!(
            slot.window,
            SlotWindow::Shown {
                stage: WindowStage::Closing,
                ..
            }
        );
        if close_requested && !closing {
            *phase = WindowPhase::Closing;
            reveal.frames = 0;
            slot.set_stage(WindowStage::Closing);
        }
        match phase.as_mut() {
            WindowPhase::Opening => {
                reveal.frames += 1;
                reveal.size.current =
                    (f32::from(reveal.frames) / f32::from(reveal.open_frames.max(1))).min(1.0);
                if reveal.frames >= reveal.open_frames {
                    *phase = WindowPhase::Open;
                    slot.set_stage(WindowStage::Open);
                }
            }
            // Clock content can open a growing window at once.
            WindowPhase::Open => {
                reveal.size.current = 1.0;
                slot.set_stage(WindowStage::Open);
            }
            WindowPhase::Closing => {
                reveal.frames += 1;
                reveal.size.current = (1.0
                    - f32::from(reveal.frames) / f32::from(reveal.close_frames.max(1)))
                .max(0.0);
                if reveal.frames >= reveal.close_frames {
                    host.closures.push(DialogClosure {
                        window: dialog.window,
                        selection: pending
                            .and_then(|pending| pending.ask_selection)
                            .or_else(|| ask.map(|ask| ask.selection)),
                    });
                    slot.window = SlotWindow::Hidden;
                    slot.close = false;
                    commands.entity(entity).despawn();
                }
            }
        }
    }
}

/// Removes every window at once when a script requested a reset.
///
/// Runs on the fixed tick before text playback and the window advance, so
/// the scripts of the next tick find every slot idle. Windows that a script
/// requested in the reset tick are removed as well. Each slot that had a
/// window or a request is reported through [`DialogHost::take_reset_windows`]
/// instead of a [`DialogClosure`].
pub fn ui_reset_dialog_windows(mut commands: Commands, mut host: ResMut<DialogHost>) {
    if !mem::take(&mut host.reset_requested) {
        return;
    }
    let host = &mut *host;
    for (index, slot) in host.slots.iter_mut().enumerate() {
        if slot.phase() == DialogPhase::Idle {
            continue;
        }
        if let Some(entity) = slot.entity() {
            commands.entity(entity).despawn();
        }
        slot.window = SlotWindow::Hidden;
        slot.request = None;
        slot.close = false;
        if let Some(window) = u8::try_from(index).ok().and_then(WindowId::new) {
            host.reset_windows.push(window);
        }
    }
}

/// Interpolates host window sizes between the last two fixed ticks in `Update`.
///
/// A fully open window receives a final full reveal, which removes the reveal,
/// so its chrome is not rebuilt each frame afterwards.
pub fn ui_interpolate_dialog_reveal(
    mut commands: Commands,
    time: Res<Time<Fixed>>,
    windows: Query<(Entity, &DialogReveal, Has<UiWindowReveal>)>,
) {
    for (entity, reveal, revealing) in &windows {
        let open = reveal.size.previous >= 1.0 && reveal.size.current >= 1.0;
        if open && !revealing {
            continue;
        }
        let progress = if open {
            1.0
        } else {
            reveal.size.sample(time.overstep_fraction())
        };
        commands.entity(entity).insert(UiWindowReveal { progress });
    }
}
