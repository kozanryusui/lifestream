//! Runs the Fort Condor battle without the engine.
//!
//! [`CondorSim`] holds the whole battle: the setup, the unit slots, the
//! cursor and scroll, the UI mode, the shop, the effects and the HUD sprite
//! table. [`CondorSim::tick`] runs a 60 Hz tick: it reads the pad, runs the
//! input of the UI mode, the battle frame and the HUD, and queues the sound
//! requests. The view reads the state after each tick.
//!
//! # Tick order
//!
//! 1. [`CondorSim::handle_input`] returns the frame code.
//! 2. The frame code runs the battle frame (code `0`) or resets the battle.
//! 3. The battle frame advances the clocks, spawns waves, updates the units
//!    and projectiles, tests the end and builds the HUD draws.
//!
//! # Coordinate space
//!
//! Positions use map pixels of the 512 by 1024 battlefield with Y pointing
//! down. The view shows 320 by 220 pixels from the scroll position; screen
//! sprites add 10 rows for the frame border.

mod battle;
pub(crate) mod behaviour;
mod classes;
mod control;
pub(crate) mod geometry;
mod group;
pub(crate) mod hud;
pub(crate) mod input;
pub(crate) mod melee;
mod movement;
pub(crate) mod projectile;
pub(crate) mod shop;
pub(crate) mod sound;
pub(crate) mod unit;

use crate::data::SPRITES;
use group::{GroupChoice, GroupStep};
use hud::Hud;
use sound::SoundRequest;
use unit::{Unit, SLOT_COUNT};

use lifestream_formats::minigame::condor::{CondorData, UnitKind, WalkTriangle};
use lifestream_state::CondorShopUnlocks;
use rand::rngs::SmallRng;

/// Selects how a battle starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Setup {
    /// Raw `0`: a battle with the start units of the data; only the debug
    /// setup toggle selects it.
    StartUnits,
    /// Raw `1`: the preparation, where the player buys and places units.
    Preparation,
    /// Raw `2`: a battle with the units saved at the end of the preparation.
    SavedBattle,
}

/// Selects the frame code of a tick: the battle frame or a restart.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum Phase {
    /// Raw `0`: runs the battle frame.
    #[default]
    Running,
    /// Raw `1`: restarts the battle, after a changed battle number or the restart combination.
    Restart,
    /// Raw `2`: switches between the preparation and the start units and restarts (debug).
    ToggleSetup,
    /// Raw `3`: ends the preparation, saves the units and starts the battle.
    StartBattle,
    /// Raw `4`: ends the module with a defeat.
    Defeat,
    /// Raw `5`: ends the module with a victory.
    Victory,
}

/// Records how the battle ended before its end screen shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BattleEnd {
    /// The Commander fell or every enemy is defeated.
    Victory,
    /// An enemy reached the fort, or no units and too little gil remain.
    Defeat,
}

/// Selects the map brightness of a fade.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum MapFade {
    /// No fade has started; the map shows at normal brightness.
    #[default]
    Unset,
    /// Fades to normal brightness `0x80`.
    Normal,
    /// Fades to dim brightness `0x50`.
    Dim,
    /// Fades to dark brightness `0x30`.
    Dark,
}
/// Gil below which a battle without player units is lost.
const MINIMUM_GIL: i32 = 400;
/// Divisor of the focal length that gives the model scale.
const DEPTH_DIVISOR: u16 = 10;

/// Names the UI modes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum UiMode {
    /// Battle with the cursor.
    #[default]
    Field,
    /// Scrolls to the event unit.
    ScrollToEvent,
    /// Scrolls back to the cursor.
    ScrollToCursor,
    /// Intro: fade in and scroll down.
    Intro,
    /// Melee attack of an event.
    MeleeAttack,
    /// Melee counter attack of an event.
    MeleeCounter,
    /// Shop wheel.
    Shop,
    /// Facing of a bought shooter.
    Facing,
    /// Pause menu.
    Pause,
    /// Start prompt of the preparation.
    StartPrompt,
    /// Defeat screen.
    Defeat,
    /// Victory screen.
    Victory,
    /// Help image.
    Help,
    /// Group select.
    Group,
    /// Turn command.
    Turn,
    /// Banner slides in.
    Banner,
}

/// Selects the target icon of the target cursor and the order it gives.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum TargetIcon {
    /// Icon row 0: an enemy; attack order.
    #[default]
    Enemy,
    /// Icon row 2: a player unit under a Repairer's cursor; repair order.
    Ally,
    /// Icon row 3: the ground or a player unit; move order.
    Ground,
    /// Icon row 4: the selected unit itself; stop order.
    Itself,
}

impl TargetIcon {
    /// Returns the texel row of the icon in the HUD sheet.
    pub(crate) fn texel_row(&self) -> u16 {
        match self {
            Self::Enemy => 0,
            Self::Ally => 0x20,
            Self::Ground => 0x30,
            Self::Itself => 0x40,
        }
    }

    /// Reports whether the icon points at a unit, so a crowd opens the group select.
    pub(crate) fn picks_unit(&self) -> bool {
        matches!(self, Self::Enemy | Self::Ally)
    }
}

/// Holds the scroll path of the camera moves.
#[derive(Debug, Clone, Default)]
pub(crate) struct ScrollPath {
    /// Step vector in 1/256 pixels per step.
    pub step: [i32; 2],
    /// Fractions of X and Y.
    pub fraction: [i32; 2],
    /// Remaining whole pixels of X and Y.
    pub remaining: [i32; 2],
    /// Whether X and Y move toward negative values.
    pub negative: [bool; 2],
    /// Steps per tick.
    pub speed: i32,
    /// Maximum steps per tick.
    pub speed_limit: i32,
}

/// Holds the map fade.
#[derive(Debug, Clone, Default)]
pub(crate) struct Fade {
    /// Target brightness of the fade.
    pub mode: MapFade,
    /// Brightness value `0..=0x80` of the intro; the module start sets `0`
    /// and resets keep it.
    pub brightness: i32,
    /// Brightness step of the intro; resets keep it.
    pub intro_step: i32,
}

/// Holds a digit row of a HUD panel.
#[derive(Debug, Clone, Default)]
pub(crate) struct DigitRow {
    /// Glyph codes: digits below `0x10`, other glyphs above.
    pub glyphs: Vec<u8>,
    /// Whether the row draws.
    pub active: bool,
}

/// Holds a damage number.
#[derive(Debug, Clone, Default)]
pub(crate) struct Popup {
    /// Age in ticks; bit `0x8000` marks a repair; `0` free.
    pub age: u16,
    /// Map position.
    pub position: [i16; 2],
    /// Tens and ones digit.
    pub digits: [usize; 2],
}

/// Holds an explosion.
#[derive(Debug, Clone, Default)]
pub(crate) struct Explosion {
    /// Walk position.
    pub position: [i16; 3],
    /// Frame `0..=0x40`; `0xff` free.
    pub frame: u8,
    /// Ticks until the next frame.
    pub hold: u8,
    /// Sprite cell of the frame: bits `0..=1` column, bit `2` row.
    pub cell: u8,
    /// Attack value of the hit.
    pub attack: u8,
    /// Damage row of the hit; `7` selects the frost table.
    pub damage_row: u8,
    /// Draw of the current frame: sprite size, cell texel origin, sheet and
    /// shade; `None` hides it.
    pub draw: Option<hud::ExplosionDraw>,
}

/// Holds an entry of the group select.
#[derive(Debug, Clone, Default)]
pub(crate) struct GroupEntry {
    /// Walk position of the entry as it slides toward [`Self::grid`].
    pub position: [i16; 2],
    /// Original map position and depth.
    pub origin: [i16; 3],
    /// Grid position.
    pub grid: [i16; 2],
    /// Unit slot.
    pub slot: usize,
    /// Original X rotation.
    pub rotation: i16,
    /// Original heading.
    pub heading: u16,
    /// Step vector.
    pub step: [i16; 2],
    /// Fractions of X and Y.
    pub fraction: [u8; 2],
}

/// Holds the whole battle state.
pub(crate) struct CondorSim {
    /// Tables of `data.bin`.
    pub tables: CondorData,
    /// Walkmesh triangles.
    pub walkmesh: Vec<WalkTriangle>,
    /// Focal length and unit depth.
    pub focal: i16,
    /// Divisor of the focal length that gives the model scale.
    pub depth_divisor: u16,
    /// Unit slots.
    pub units: Vec<Unit>,
    /// Next serial number per unit type.
    pub serials: [u8; 32],
    /// How the battle starts.
    pub setup: Setup,
    /// Frame code of the next tick; values other than [`Phase::Running`] end the frame.
    pub phase: Phase,
    /// Battle number `0..=6`.
    pub battle: u8,
    /// Shop units that the story has unlocked.
    pub unlocks: CondorShopUnlocks,
    /// Party gil available for unit purchases; it starts at the savemap gil.
    pub gil: i32,
    /// Price of the shown unit type.
    pub price: i32,
    /// UI mode.
    pub mode: UiMode,
    /// Whether a group select, an order or an event blocks the battle clock
    /// and the input.
    pub busy: bool,
    /// Command level: `1` cursor, `2` command menu, `3` target select.
    pub level: u8,
    /// Pending event message plus one; `0` none.
    pub event: u16,
    /// Ticks of the event or the end screen.
    pub event_timer: i32,
    /// Unit slot of the event.
    pub event_unit: i16,
    /// Banner Y offset.
    pub banner: i16,
    /// Banner Y offset at rest.
    pub banner_rest: i16,
    /// Queued message; `-1` none.
    pub queued_message: i16,
    /// Message the banner shows; `-1` none.
    pub banner_message: i32,
    /// Unit type the stats panel shows.
    pub stats_type: Option<UnitKind>,
    /// Selected unit slot; `-1` none.
    pub selected: i16,
    /// Cursor in map pixels.
    pub cursor: [i16; 2],
    /// Target cursor in map pixels.
    pub target: [i16; 2],
    /// Unit under the target cursor; `-1` none.
    pub target_unit: i16,
    /// Target icon of the target cursor, which selects the order.
    pub target_icon: TargetIcon,
    /// Scroll in map pixels.
    pub scroll: [i16; 2],
    /// Speed `1..=4`.
    pub speed: i32,
    /// Battle clock in ticks, wrapping at `0xe10`.
    pub clock: i32,
    /// Minutes of the battle clock.
    pub minutes: i32,
    /// Wave clock in ticks times the speed.
    pub wave_clock: i32,
    /// Wave clock in seconds.
    pub wave_seconds: i32,
    /// Spawn time of the next wave record.
    pub next_wave: u16,
    /// Player units alive.
    pub units_alive: i32,
    /// Enemy units alive; zero outside the preparation ends the battle in victory.
    pub enemies_alive: i32,
    /// Wave records spawned in the battle; it indexes the next record of the wave list.
    pub enemies_spawned: i32,
    /// How the battle ended, before its end screen starts.
    pub end_state: Option<BattleEnd>,
    /// Tick counter of the frame.
    pub ticks: u32,
    /// Blink counter.
    pub blink: u16,
    /// Blink counter of the danger warning, `0..=0x10`.
    pub warning_blink: i32,
    /// Shake ticks of the cursor.
    pub cursor_shake: u16,
    /// Whether the cursor stands on placeable ground.
    pub placeable: bool,
    /// Shop request count of the tick.
    pub shop_request: i16,
    /// Deploy zone flash intensity.
    pub deploy_flash: i32,
    /// Lowest Y of the deploy zone in map pixels.
    pub deploy_limit: i32,
    /// Danger gauge `0..=0x60`.
    pub danger: i16,
    /// Map fade.
    pub fade: Fade,
    /// Whether the cursor snaps to the unit under it.
    pub snap: bool,
    /// Cursor acceleration ticks.
    pub cursor_accel: i32,
    /// Pad bits of the last tick.
    pub previous_pad: u32,
    /// Pad bits of the tick.
    pub pad: u32,
    /// New pad bits of the tick.
    pub pressed: u32,
    /// Repeat bits of the tick.
    pub repeat: u32,
    /// Repeat countdown.
    pub repeat_timer: i32,
    /// Scroll path of the camera moves.
    pub scroll_path: ScrollPath,
    /// Whether the scroll to the event came from square; a melee then skips
    /// the event menu.
    pub event_square: bool,
    /// Units under the cursor or in range: slot list of the last search.
    pub group: Vec<usize>,
    /// Entries of the group select.
    pub group_entries: Vec<GroupEntry>,
    /// Chosen entry of the group select.
    pub group_index: usize,
    /// How the player left the last group select; it stays after the select
    /// for the order and the target confirmation that follow it.
    pub group_result: Option<GroupChoice>,
    /// Step of the group select.
    pub group_state: GroupStep,
    /// What follows the group select.
    pub group_purpose: group::GroupPurpose,
    /// Group frame: position, width and height.
    pub group_frame: ([i16; 2], [i16; 2]),
    /// Selection before the group select.
    pub group_previous: i16,
    /// Command menu entries: command per row.
    pub menu: [u8; 3],
    /// Command menu row count.
    pub menu_rows: u8,
    /// Command menu row.
    pub menu_row: u16,
    /// Command menu cursor Y.
    pub menu_y: i16,
    /// Melee attacker of the event.
    pub attacker: i16,
    /// Side of the selected unit for the panel palette: `0` player, `1` enemy.
    pub side: u8,
    /// Panel anchor in map pixels.
    pub panel: [i16; 2],
    /// Dying unit slot and whether its death runs.
    pub dying: Option<usize>,
    /// Damage numbers.
    pub popups: [Popup; 16],
    /// Explosion slots; a frame of `0xff` marks a free slot.
    pub explosions: [Explosion; 8],
    /// Shop state.
    pub shop: shop::Shop,
    /// Pause state: whether the pause toggles back.
    pub pause_toggle: bool,
    /// Battle number when the pause opened.
    pub pause_battle: u8,
    /// Cursor offset from the scroll when the pause opened.
    pub pause_cursor: [i16; 2],
    /// Scroll before the help image.
    pub help_scroll: [i16; 2],
    /// Player units saved at the end of the preparation: map X, Y counted up,
    /// type and heading.
    pub saved_units: Vec<([i16; 2], UnitKind, u16)>,
    /// Digit rows: gil, price, HP, attack, range.
    pub rows: [DigitRow; 5],
    /// Right alignment offsets of the attack and HP rows.
    pub row_offsets: [i16; 2],
    /// Unit count digits: players and enemies, tens and ones.
    pub counts: [[usize; 2]; 2],
    /// Info box: unit type and serial digits; `None` hides it.
    pub info: Option<(usize, [usize; 2])>,
    /// HUD sprite table and the draws of the tick.
    pub hud: Hud,
    /// Sound requests of the tick.
    pub sounds: Vec<SoundRequest>,
    /// Position of the acting unit at the start of its action.
    pub saved: behaviour::SavedPosition,
}

impl CondorSim {
    /// Builds a battle in the preparation setup.
    ///
    /// The flash phases of the starting units draw from `rng`.
    pub(crate) fn new(
        tables: CondorData,
        walkmesh: Vec<WalkTriangle>,
        focal: i16,
        battle: u8,
        unlocks: CondorShopUnlocks,
        gil: u32,
        rng: &mut SmallRng,
    ) -> Self {
        let mut sim = Self {
            tables,
            walkmesh,
            focal,
            depth_divisor: DEPTH_DIVISOR,
            units: vec![Unit::default(); SLOT_COUNT],
            serials: [1; 32],
            setup: Setup::Preparation,
            phase: Phase::Running,
            battle: if battle > 6 { 0 } else { battle },
            unlocks,
            gil: i32::try_from(gil).unwrap_or(i32::MAX),
            price: 0,
            mode: UiMode::Intro,
            busy: false,
            level: 1,
            event: 0,
            event_timer: 0,
            event_unit: 0,
            banner: 0x60,
            banner_rest: 0,
            queued_message: -1,
            banner_message: -1,
            stats_type: None,
            selected: -1,
            cursor: [0; 2],
            target: [0; 2],
            target_unit: -1,
            target_icon: TargetIcon::Enemy,
            scroll: [0; 2],
            speed: 2,
            clock: 0,
            minutes: 0,
            wave_clock: 0,
            wave_seconds: 0,
            next_wave: 0,
            units_alive: 0,
            enemies_alive: 0,
            enemies_spawned: 0,
            end_state: None,
            ticks: 0,
            blink: 0,
            warning_blink: 0,
            cursor_shake: 0,
            placeable: false,
            shop_request: 0,
            deploy_flash: 0,
            deploy_limit: 0,
            danger: 0,
            fade: Fade::default(),
            snap: false,
            cursor_accel: 0,
            previous_pad: 0,
            pad: 0,
            pressed: 0,
            repeat: 0,
            repeat_timer: 10,
            scroll_path: ScrollPath::default(),
            event_square: false,
            group: Vec::new(),
            group_entries: Vec::new(),
            group_index: 0,
            group_result: None,
            group_state: GroupStep::Idle,
            group_purpose: group::GroupPurpose::Select,
            group_frame: ([0; 2], [0; 2]),
            group_previous: -1,
            menu: [0; 3],
            menu_rows: 0,
            menu_row: 0,
            menu_y: 0,
            attacker: 0,
            side: 0,
            panel: [0; 2],
            dying: None,
            popups: Default::default(),
            explosions: Default::default(),
            shop: shop::Shop::default(),
            pause_toggle: false,
            pause_battle: 0,
            pause_cursor: [0; 2],
            help_scroll: [0; 2],
            saved_units: Vec::new(),
            rows: Default::default(),
            row_offsets: [0; 2],
            counts: [[0; 2]; 2],
            info: None,
            hud: Hud::new(&SPRITES),
            sounds: Vec::new(),
            saved: behaviour::SavedPosition::default(),
        };
        sim.reset(rng);
        sim.play_music(0x14);
        sim
    }

    /// Runs a tick with the held and the new engine buttons as pad bits.
    ///
    /// Units spawned during the tick draw their flash phases from `rng`.
    pub(crate) fn tick(&mut self, held: u32, pressed: u32, rng: &mut SmallRng) {
        self.hud.draws.clear();
        let code = self.handle_input(held, pressed, rng);
        self.dispatch_code(code, rng);
    }

    /// Runs the frame code of the tick.
    fn dispatch_code(&mut self, code: Phase, rng: &mut SmallRng) {
        match code {
            Phase::Running => self.frame(rng),
            Phase::Restart => {
                self.stop_music();
                self.reset(rng);
                self.play_music(if self.setup == Setup::Preparation {
                    0
                } else {
                    0x14
                });
            }
            Phase::ToggleSetup => {
                self.stop_music();
                self.setup = if self.setup == Setup::Preparation {
                    Setup::StartUnits
                } else {
                    Setup::Preparation
                };
                self.reset(rng);
                self.play_music(if self.setup == Setup::Preparation {
                    0x14
                } else {
                    0
                });
                self.queued_message = 0xc;
            }
            Phase::StartBattle => {
                self.stop_music();
                self.save_player_units();
                self.play_music(0);
                self.reset(rng);
                self.play_music(0);
            }
            Phase::Defeat | Phase::Victory => self.stop_music(),
        }
    }

    /// Returns whether the module ends with a defeat or a victory.
    pub(crate) fn finished(&self) -> bool {
        matches!(self.phase, Phase::Defeat | Phase::Victory)
    }

    /// Returns whether the module ends with a defeat.
    pub(crate) fn defeat(&self) -> bool {
        self.phase == Phase::Defeat
    }

    /// Resets the battle for the setup.
    pub(crate) fn reset(&mut self, rng: &mut SmallRng) {
        if self.phase == Phase::StartBattle {
            self.setup = Setup::SavedBattle;
        }
        self.wave_clock = 0;
        self.ticks = 0;
        self.blink = 0;
        self.clock = 0;
        self.minutes = 0;
        self.next_wave = 0;
        self.phase = Phase::Running;
        self.end_state = None;
        self.warning_blink = 0;
        self.cursor_shake = 0;
        self.speed = 2;
        self.dying = None;
        self.shop_request = 0;
        self.fade.mode = MapFade::Unset;
        self.queued_message = -1;
        self.cursor_accel = 0;
        self.enemies_spawned = 0;
        self.enemies_alive = 0;
        self.units_alive = 0;
        self.danger = 0;
        self.repeat_timer = 10;
        self.level = 1;
        self.event_timer = 0;
        self.event = 0;
        self.banner = 0x60;
        self.mode = UiMode::Intro;
        self.previous_pad = 0;
        self.busy = false;
        self.selected = -1;
        self.target_unit = -1;
        self.group_previous = -1;
        self.snap = false;
        self.event_square = false;
        self.deploy_flash = 0;
        self.placeable = false;
        self.shop.start = 0;
        self.serials = [1; 32];
        self.reset_scroll_and_slots();
        self.spawn_start_units(rng);
        // The sprite registration places the cursor in the view.
        self.cursor = [self.scroll[0] + 0x98, self.scroll[1] + 0x60];
        self.hud = Hud::new(&SPRITES);
        self.reset_markers(rng);
        self.queued_message = if self.setup == Setup::Preparation {
            0xc
        } else {
            1
        };
    }

    /// Clears the unit slots, explosions and damage numbers and sets the
    /// scroll to the map top.
    fn reset_scroll_and_slots(&mut self) {
        self.scroll = [0x60, 0];
        for unit in &mut self.units {
            unit.flags = 0;
        }
        for explosion in &mut self.explosions {
            explosion.frame = 0xff;
            explosion.hold = 0;
        }
        for popup in &mut self.popups {
            popup.age = 0;
        }
        self.deploy_flash = 0;
    }

    /// Spawns the start units: the data list for [`Setup::StartUnits`], the
    /// saved units for [`Setup::SavedBattle`].
    fn spawn_start_units(&mut self, rng: &mut SmallRng) {
        let spawns: Vec<unit::Spawn> = match self.setup {
            Setup::StartUnits => self
                .tables
                .start_units
                .iter()
                .map(unit::Spawn::from_record)
                .collect(),
            Setup::SavedBattle => self
                .saved_units
                .iter()
                .map(|(position, kind, _)| unit::Spawn::at(*kind, *position))
                .collect(),
            Setup::Preparation => Vec::new(),
        };
        let headings: Vec<u16> = self
            .saved_units
            .iter()
            .map(|(_, _, heading)| *heading)
            .collect();
        let mut slot = 0;
        for (index, spawn) in spawns.iter().enumerate() {
            if slot >= 20 {
                break;
            }
            if self.init_unit(slot, spawn, false, rng) {
                if self.setup == Setup::SavedBattle {
                    if let (Some(unit), Some(heading)) =
                        (self.units.get_mut(slot), headings.get(index))
                    {
                        unit.heading = *heading;
                        unit.draw_heading = *heading;
                    }
                }
                self.assign_serial(slot);
                self.units_alive += 1;
                slot += 1;
            }
        }
        self.update_unit_counts();
    }

    /// Stores the player units for the battle after the preparation.
    fn save_player_units(&mut self) {
        self.saved_units = self
            .units
            .iter()
            .take(20)
            .filter(|unit| unit.active())
            .map(|unit| {
                (
                    [
                        unit.position[0],
                        unit::MAP_HEIGHT.wrapping_sub(unit.position[1]),
                    ],
                    unit.kind,
                    unit.heading,
                )
            })
            .collect();
    }
}
