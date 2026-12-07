//! Drives a running game through a line-based TCP control channel.
//!
//! The executable inserts [`ControlChannel`] from `--control <PORT>`. The
//! channel listens on `127.0.0.1` and serves one client at a time; it accepts
//! the next client after a disconnect. An [`Update`] system polls the
//! non-blocking sockets once per frame, so the game never waits for the client.
//!
//! # Protocol
//!
//! The client sends one command per line. Each command gets exactly one
//! response line, `ok ...` or `error <reason>`. The channel reads the next
//! command only after the response of the previous command.
//!
//! | Command | Response |
//! | --- | --- |
//! | `press <button>`, `hold <button>`, `release <button>` | `ok tick=<tick>` |
//! | `wait <ticks>` | `ok tick=<tick>` after `<ticks>` fixed ticks |
//! | `screenshot <path>` | `ok <path>` after the PNG file is written |
//! | `state` | `ok <key>=<value> ...`, see below |
//! | `field <name> <x> <y> <triangle> [direction]` | `ok field=<name> map=<id>` |
//! | `place <x> <y> <triangle> [direction]` | `ok x=<x> y=<y> triangle=<triangle> direction=<direction>` |
//! | `give <key>` | `ok item=<key>` |
//! | `item <id> [count]` | `ok item=<id> count=<count>` |
//! | `materia <id> [ap\|max]` | `ok materia=<id>` |
//! | `bit <bank> <address> <bit> [on\|off]` | `ok value=<0\|1>` |
//! | `byte <bank> <address> [value]` | `ok value=<value>` |
//! | `max` | `ok` |
//! | `party <c1> <c2> <c3>` | `ok party=<c1>,<c2>,<c3>` |
//! | `quit` | `ok`, then the application exits |
//!
//! Buttons and actions are those of the input scripts in
//! [`automation`](crate::automation); the commands queue steps into the same
//! [`Automation`] resource. A `press` holds the button for two fixed ticks.
//! Ticks count 30 Hz fixed updates since startup. Relative screenshot paths
//! resolve against the working directory of the game. A disconnect drops the
//! unanswered command and the commands that were not read yet.
//!
//! # Game state commands
//!
//! The game state commands respond in the frame after the request; see
//! the `game` module for the scenes in which each command is valid.
//!
//! - `field` leaves for a `maplist` field through the field transition: from
//!   a ready field with the map jump fade, from the world map with the field
//!   entry that minigame returns use. The field reloads and its init scripts
//!   run; the position applies after them. From the world map it applies
//!   only when the init scripts enable movement control.
//! - `place` moves the player model in the ready field without a reload.
//! - Positions are field units with the walkmesh triangle; Z is projected on
//!   the triangle. The raw facing (`0..=255`) defaults to `0`.
//! - `give` sends a randomizer item by its definition key from the sender
//!   `Control`; the session delivers it in the field or on the world map.
//! - `item` adds `1..=99` units, default `1`. `materia` adds a materia with
//!   the AP, default `0`, or mastered with `max`; Enemy Skill takes no AP.
//! - `bit` and `byte` read the field bank `1..=5` with 8-bit addressing, and
//!   write it first when a value is given. The response holds the value after
//!   the command.
//! - `max` sets level 99, base stats 255, 9999 HP and 999 MP on every
//!   character record.
//! - `party` takes `cloud`, `barret`, `tifa`, `aerith`, `red_xiii`, `yuffie`,
//!   `cait_sith`, `vincent`, `cid` or `empty`. The field shows the new
//!   leader after the next field load.
//!
//! # State keys
//!
//! The `state` response lists these keys in this order:
//!
//! | Key | Value |
//! | --- | --- |
//! | `tick` | fixed ticks since startup |
//! | `scene` | active [`Scene`], `Boot` before the scene stack exists |
//! | `suspended` | comma-separated scenes below the active scene, or `-` |
//! | `field` | field name while a field is on the scene stack, else `-` |
//! | `x`, `y`, `triangle`, `direction` | player position in field units, walkmesh triangle and raw facing (`0..=255`); present with `field` when a single player model exists |
//! | `x`, `y`, `z` | controlled world map actor position in world units, rounded; Y is the height; present while the world map is the active scene |
//! | `battle` | `none`, `formation:<id>` with the last requested formation, or `running` |
//! | `moment` | game moment variable |
//! | `dialog<slot>` | quoted text of an open dialog window in slot `0..=3`, with Rust string escapes; one pair per open window |
//!
//! The `dialog<slot>` text shows control codes in braces, such as `{Tab}`.

mod game;

use crate::automation::{script_steps, Automation, AutomationClock};
use game::GameRequests;
use lifestream_app::{
    game::GameMemory,
    scene::{Scene, SceneStack},
};
use lifestream_battle::{BattleSession, EncounterRequest};
use lifestream_field::{save::FieldSaveCapture, Field};
use lifestream_types::WindowId;
use lifestream_ui::{dialog::DialogWindow, text::stream::PendingText};
use lifestream_worldmap::WorldSimulation;

use anyhow::{Context as ContextExt, Result};
use bevy::{
    ecs::system::SystemParam,
    prelude::*,
    render::view::screenshot::{save_to_disk, Screenshot, ScreenshotCaptured},
};
use log::{info, warn};
use std::{
    fs,
    io::{ErrorKind, Read, Write},
    net::{TcpListener, TcpStream},
    path::PathBuf,
};

/// Holds the control socket, the connected client and the latched game state.
///
/// [`ControlChannel::bind`] creates it before the app runs. [`ControlPlugin`]
/// polls it every frame for the whole run.
#[derive(Resource)]
pub struct ControlChannel {
    /// Non-blocking listener on `127.0.0.1`.
    listener: TcpListener,
    /// Non-blocking stream of the connected client.
    client: Option<TcpStream>,
    /// Received bytes that do not form a complete line yet, or lines that
    /// wait for the unanswered command.
    buffer: Vec<u8>,
    /// Command that waits for its response.
    pending: Option<Pending>,
    /// Number of screenshots requested so far; identifies the next request.
    screenshots: u32,
    /// Identifier of the screenshot that the capture observer saved last.
    saved: Option<u32>,
    /// Formation of the last encounter request.
    formation: Option<u16>,
    /// Window root and text of the last text that each dialog slot received.
    dialogs: [Option<(Entity, String)>; WindowId::COUNT],
}

impl ControlChannel {
    /// Opens the listener on `127.0.0.1:<port>`.
    ///
    /// Returns an error when the port cannot be bound.
    pub fn bind(port: u16) -> Result<Self> {
        let listener = TcpListener::bind(("127.0.0.1", port))
            .with_context(|| format!("control port {port} cannot be bound"))?;
        listener
            .set_nonblocking(true)
            .context("control listener cannot become non-blocking")?;
        info!("Control channel listens on 127.0.0.1:{port}");
        Ok(Self {
            listener,
            client: None,
            buffer: Vec::new(),
            pending: None,
            screenshots: 0,
            saved: None,
            formation: None,
            dialogs: Default::default(),
        })
    }

    /// Writes a response line, or drops the client when the write fails.
    fn respond(&mut self, line: &str) {
        let Some(client) = &mut self.client else {
            return;
        };
        if let Err(error) = writeln!(client, "{line}") {
            warn!("Control client write failed: {error}");
            self.disconnect();
        }
    }

    /// Drops the client and the commands that it sent.
    fn disconnect(&mut self) {
        self.client = None;
        self.buffer.clear();
        self.pending = None;
    }
}

/// Selects a command that responds in a later frame.
enum Pending {
    /// Responds once the fixed tick count reaches `until`.
    Wait {
        /// Fixed tick at which the response is sent.
        until: u32,
    },
    /// Responds once the capture observer saved the screenshot `id`.
    Screenshot {
        /// Identifier of the requested screenshot.
        id: u32,
        /// Output path of the PNG file.
        path: PathBuf,
    },
    /// Responds once [`game::handle`] stored the response of the game request.
    Game,
}

/// Registers the polling system, the game request system and the dialog
/// text observer.
///
/// Requires [`ControlChannel`] and the
/// [`AutomationPlugin`](crate::automation::AutomationPlugin).
pub struct ControlPlugin;

impl Plugin for ControlPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<GameRequests>()
            .add_systems(Update, (poll, game::handle.after(poll)))
            .add_observer(latch_dialog_text);
    }
}

/// Reads the game state that `state` reports.
#[derive(SystemParam)]
struct StateView<'w, 's> {
    stack: Option<Res<'w, State<SceneStack>>>,
    field: Option<Res<'w, Field>>,
    player: FieldSaveCapture<'w, 's>,
    memory: Option<Res<'w, GameMemory>>,
    battle: Option<Res<'w, BattleSession>>,
    world: Option<Res<'w, WorldSimulation>>,
    windows: Query<'w, 's, (), With<DialogWindow>>,
}

/// Accepts clients, reads commands and sends due responses.
///
/// Runs in [`Update`], after the fixed ticks of the frame, so `wait` and the
/// tick in responses see the current tick count. Input commands queue steps
/// at the current tick; the input injection applies them in the next frame.
/// Game state commands go to [`GameRequests`]; their response follows in the
/// next frame.
fn poll(
    mut channel: ResMut<ControlChannel>,
    mut requests: ResMut<GameRequests>,
    mut automation: ResMut<Automation>,
    clock: Res<AutomationClock>,
    mut encounters: MessageReader<EncounterRequest>,
    mut commands: Commands,
    mut exits: MessageWriter<AppExit>,
    view: StateView,
) {
    if let Some(request) = encounters.read().last() {
        channel.formation = Some(request.formation);
    }
    if channel.client.is_none() {
        match channel.listener.accept() {
            Ok((stream, address)) => match stream.set_nonblocking(true) {
                Ok(()) => {
                    info!("Control client {address} connected");
                    channel.client = Some(stream);
                }
                Err(error) => warn!("Control client cannot become non-blocking: {error}"),
            },
            Err(error) if error.kind() == ErrorKind::WouldBlock => {}
            Err(error) => warn!("Control accept failed: {error}"),
        }
    }
    receive(&mut channel);

    match &channel.pending {
        Some(Pending::Wait { until }) if clock.ticks >= *until => {
            channel.pending = None;
            channel.respond(&format!("ok tick={}", clock.ticks));
        }
        Some(Pending::Screenshot { id, path }) if channel.saved == Some(*id) => {
            let line = if path.is_file() {
                format!("ok {}", path.display())
            } else {
                format!("error screenshot {} was not written", path.display())
            };
            channel.pending = None;
            channel.respond(&line);
        }
        Some(Pending::Game) => {
            if let Some(line) = requests.response.take() {
                channel.pending = None;
                channel.respond(&line);
            }
        }
        _ => {}
    }

    while channel.pending.is_none() {
        let Some(end) = channel.buffer.iter().position(|byte| *byte == b'\n') else {
            break;
        };
        let line: Vec<u8> = channel.buffer.drain(..=end).collect();
        let line = String::from_utf8_lossy(&line).trim().to_string();
        if line.is_empty() {
            continue;
        }
        let mut parts = line.split_whitespace();
        let Some(command) = parts.next() else {
            continue;
        };
        let args: Vec<&str> = parts.clone().collect();
        if let Some(request) = game::parse(command, &args) {
            match request {
                Ok(request) => {
                    requests.request = Some(request);
                    channel.pending = Some(Pending::Game);
                }
                Err(error) => channel.respond(&format!("error {error:#}")),
            }
            continue;
        }
        let response = match (command, parts.next(), parts.next()) {
            ("press" | "hold" | "release", Some(button), None) => {
                match script_steps(clock.ticks, command, button) {
                    Ok(steps) => {
                        automation.queue(&clock, steps);
                        format!("ok tick={}", clock.ticks)
                    }
                    Err(error) => format!("error {error}"),
                }
            }
            ("wait", Some(ticks), None) => match ticks.parse::<u32>() {
                Ok(ticks) => {
                    channel.pending = Some(Pending::Wait {
                        until: clock.ticks.saturating_add(ticks),
                    });
                    continue;
                }
                Err(error) => format!("error invalid tick count {ticks}: {error}"),
            },
            // Paths may contain spaces, so the path is the rest of the line.
            ("screenshot", Some(_), _) => match line.split_once(char::is_whitespace) {
                Some((_, path)) => {
                    let path = PathBuf::from(path.trim());
                    match request_screenshot(&mut channel, &mut commands, path) {
                        Ok(()) => continue,
                        Err(error) => format!("error {error:#}"),
                    }
                }
                None => "error screenshot needs a path".to_string(),
            },
            ("state", None, None) => state_line(clock.ticks, &channel, &view),
            ("quit", None, None) => {
                info!("Control client requested exit");
                exits.write(AppExit::Success);
                "ok".to_string()
            }
            _ => format!("error unknown command `{line}`"),
        };
        channel.respond(&response);
    }
}

/// Appends the bytes that the client sent, and drops a closed client.
fn receive(channel: &mut ControlChannel) {
    let Some(client) = &mut channel.client else {
        return;
    };
    let mut chunk = [0u8; 1024];
    loop {
        match client.read(&mut chunk) {
            Ok(0) => {
                info!("Control client disconnected");
                channel.disconnect();
                return;
            }
            // A read never returns more bytes than the chunk holds.
            Ok(count) => channel.buffer.extend_from_slice(&chunk[..count]),
            Err(error) if error.kind() == ErrorKind::WouldBlock => return,
            Err(error) if error.kind() == ErrorKind::Interrupted => {}
            Err(error) => {
                warn!("Control client read failed: {error}");
                channel.disconnect();
                return;
            }
        }
    }
}

/// Removes an old file at `path` and requests a window screenshot to it.
///
/// The removal lets the response tell a written file from a failed save.
fn request_screenshot(
    channel: &mut ControlChannel,
    commands: &mut Commands,
    path: PathBuf,
) -> Result<()> {
    match fs::remove_file(&path) {
        Ok(()) => {}
        Err(error) if error.kind() == ErrorKind::NotFound => {}
        Err(error) => {
            return Err(error).with_context(|| format!("{} cannot be replaced", path.display()))
        }
    }
    let id = channel.screenshots;
    channel.screenshots = channel.screenshots.wrapping_add(1);
    info!("Saving screenshot {}", path.display());
    let mut save = save_to_disk(path.clone());
    commands.spawn(Screenshot::primary_window()).observe(
        move |captured: On<ScreenshotCaptured>, mut channel: ResMut<ControlChannel>| {
            save(captured);
            channel.saved = Some(id);
        },
    );
    channel.pending = Some(Pending::Screenshot { id, path });
    Ok(())
}

/// Records the text that a dialog window receives.
fn latch_dialog_text(
    insert: On<Insert<PendingText>>,
    windows: Query<(&DialogWindow, &PendingText)>,
    mut channel: ResMut<ControlChannel>,
) {
    let Ok((window, text)) = windows.get(insert.entity) else {
        return;
    };
    let text = text.characters.iter().map(ToString::to_string).collect();
    if let Some(slot) = channel.dialogs.get_mut(window.window.as_index()) {
        *slot = Some((insert.entity, text));
    }
}

/// Builds the `state` response with the keys of the module documentation.
fn state_line(tick: u32, channel: &ControlChannel, view: &StateView) -> String {
    let mut line = format!("ok tick={tick}");
    let (scene, suspended) = match &view.stack {
        Some(stack) => (stack.get().active.clone(), stack.get().suspended.as_slice()),
        None => (Scene::Boot, [].as_slice()),
    };
    line.push_str(&format!(" scene={scene:?}"));
    let in_field = scene == Scene::Field || suspended.contains(&Scene::Field);
    let suspended: Vec<String> = suspended.iter().map(|scene| format!("{scene:?}")).collect();
    if suspended.is_empty() {
        line.push_str(" suspended=-");
    } else {
        line.push_str(&format!(" suspended={}", suspended.join(",")));
    }
    match &view.field {
        Some(field) if in_field => {
            line.push_str(&format!(" field={}", field.fld.name));
            // Without a single controlled model (cutscenes, loading) the
            // position keys are left out.
            if let Ok((_, spawn)) = view.player.capture() {
                line.push_str(&format!(
                    " x={} y={} triangle={} direction={}",
                    spawn.x, spawn.y, spawn.walkmesh, spawn.direction
                ));
            }
        }
        _ => line.push_str(" field=-"),
    }
    if scene == Scene::World {
        let player = view.world.as_ref().and_then(|world| {
            world
                .controlled
                .as_ref()
                .and_then(|controlled| world.actors.get(controlled))
        });
        if let Some(player) = player {
            let position = player.position.round();
            line.push_str(&format!(
                " x={} y={} z={}",
                position.x, position.y, position.z
            ));
        }
    }
    let battle = match (&view.battle, channel.formation) {
        (None, _) => "none".to_string(),
        (Some(_), Some(formation)) => format!("formation:{formation}"),
        (Some(_), None) => "running".to_string(),
    };
    line.push_str(&format!(" battle={battle}"));
    if let Some(memory) = &view.memory {
        line.push_str(&format!(" moment={}", memory.memory.game_moment()));
    }
    for (slot, dialog) in channel.dialogs.iter().enumerate() {
        if let Some((entity, text)) = dialog {
            if view.windows.contains(*entity) {
                line.push_str(&format!(" dialog{slot}={text:?}"));
            }
        }
    }
    line
}
