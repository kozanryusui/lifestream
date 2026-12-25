//! Shows the Archipelago connection window of the main screen.
//!
//! Confirming the `ARCHIPELAGO` variant of the `NEW GAME` row opens an option
//! list with the server, the port, the slot name, the password and `Connect`.
//! The server takes host characters and the port digits only. Connect
//! writes [`ConnectArchipelago`]; the client starts the game when the slot
//! is accepted. The help text of `Connect` follows [`ArchipelagoStatus`], so
//! errors such as a refused slot show in the window. Closing the window
//! drops a connection that has not started a game yet.
//!
//! During an Archipelago game the options screen has a row that opens the same
//! window with the login of the game. The slot name is fixed there, and Connect
//! writes [`ChangeArchipelagoLogin`].

use crate::archipelago::{
    ArchipelagoLogin, ArchipelagoStatus, ChangeArchipelagoLogin, ConnectArchipelago, LinkState,
};
use crate::session::RandomizerSession;

use bevy::prelude::{
    Commands, DetectChangesMut, Local, MessageReader, MessageWriter, Res, ResMut, Resource, State,
};
use lifestream_app::scene::{Scene, SceneStack};
use lifestream_menu::actions::{OptionsExtraRow, OptionsExtraRowActivated};
use lifestream_menu::option_list::{
    OpenOptionList, OptionList, OptionListCancel, OptionListEvent, OptionListEventKind,
    OptionListLayout, OptionListPage, OptionListRow, OptionListValue, TextCharset,
};
use lifestream_menu::title::{MainScreenSelection, MainScreenSelectionMessage};

/// Id of the Archipelago variant of the `NEW GAME` row.
pub(crate) const ARCHIPELAGO_VARIANT: u16 = 2;
/// Owner id of the connection window.
pub(crate) const CONNECTION_OWNER: u16 = 2;
/// Server of a new window.
const DEFAULT_SERVER: &str = "archipelago.gg:38281";
/// Port of a server address without one.
const DEFAULT_PORT: &str = "38281";
/// Help text of `Connect` before a connection attempt.
const CONNECT_HELP: &str = "Connects to the slot and starts the game.";

/// Holds the login that the connection window starts with.
///
/// Development tools insert it, so that scene tests connect without typing.
#[derive(Resource, Debug, Clone)]
pub struct ArchipelagoLoginText(pub ArchipelagoLogin);

/// Returns a text row.
fn text_row(
    key: &str,
    label: &str,
    help: &str,
    value: &str,
    max_len: usize,
    charset: TextCharset,
) -> OptionListRow {
    OptionListRow::new(
        key,
        label,
        help,
        OptionListValue::Text {
            value: value.to_string(),
            max_len,
            charset,
        },
    )
}

/// Splits a server address into the host and the port; the port defaults to 38281.
fn host_and_port(server: &str) -> (&str, &str) {
    server.rsplit_once(':').unwrap_or((server, DEFAULT_PORT))
}

/// Returns the text that the status shows in the window and on the options row.
fn status_text(status: &ArchipelagoStatus) -> &str {
    match status.state {
        _ if !status.message.is_empty() => &status.message,
        LinkState::Connecting => "Connecting...",
        LinkState::Connected => "Connected.",
        LinkState::Disconnected => "Not connected.",
        LinkState::Off => CONNECT_HELP,
    }
}

/// Shows the Archipelago row on the options screen while an Archipelago game runs.
///
/// The session stays after the player quits to the title screen, where its
/// login has no use.
pub(crate) fn sync_options_row(
    mut commands: Commands,
    session: Option<Res<RandomizerSession>>,
    status: Res<ArchipelagoStatus>,
    stack: Res<State<SceneStack>>,
    row: Option<ResMut<OptionsExtraRow>>,
) {
    if stack.get().active == Scene::Title
        || session.is_none_or(|session| session.state.remote.is_none())
    {
        if row.is_some() {
            commands.remove_resource::<OptionsExtraRow>();
        }
        return;
    }
    let wanted = OptionsExtraRow {
        label: "Archipelago".to_string(),
        help: "Server, port and password of this game.".to_string(),
        value: match status.state {
            LinkState::Connected => "Connected",
            LinkState::Connecting => "Connecting...",
            LinkState::Disconnected | LinkState::Off => "Not connected",
        }
        .to_string(),
    };
    match row {
        Some(mut row) => {
            row.set_if_neq(wanted);
        }
        None => commands.insert_resource(wanted),
    }
}

/// Opens the connection window when the player confirms the Archipelago
/// variant, or the Archipelago row of the options screen during a game.
pub(crate) fn open_connection_window(
    mut selections: MessageReader<MainScreenSelectionMessage>,
    mut rows: MessageReader<OptionsExtraRowActivated>,
    mut lists: MessageWriter<OpenOptionList>,
    login: Option<Res<ArchipelagoLoginText>>,
    session: Option<Res<RandomizerSession>>,
    status: Res<ArchipelagoStatus>,
) {
    let new_game = selections
        .read()
        .any(|message| message.selection == MainScreenSelection::Extension(ARCHIPELAGO_VARIANT));
    let running = rows
        .read()
        .last()
        .and(session.as_ref())
        .and_then(|session| session.state.remote.as_ref());
    if let Some(remote) = running {
        let login = ArchipelagoLogin {
            server: remote.server.clone(),
            slot: remote.slot.clone(),
            password: remote.password.clone(),
        };
        // The checks of the game belong to its slot, so the slot is not editable.
        let slot = OptionListRow::new(
            "slot",
            "Slot name",
            "The slot of this game. It cannot change.",
            OptionListValue::Detail(login.slot.clone()),
        );
        lists.write(connection_window(&login, slot, status_text(&status)));
    } else if new_game {
        let login = login.map_or_else(
            || ArchipelagoLogin {
                server: DEFAULT_SERVER.to_string(),
                slot: String::new(),
                password: String::new(),
            },
            |login| login.0.clone(),
        );
        let slot = text_row(
            "slot",
            "Slot name",
            "Your slot name in the room.",
            &login.slot,
            16,
            TextCharset::Text,
        );
        lists.write(connection_window(&login, slot, CONNECT_HELP));
    }
}

/// Returns the window with the login, the row of the slot name and the help
/// text of `Connect`.
fn connection_window(
    login: &ArchipelagoLogin,
    slot: OptionListRow,
    connect_help: &str,
) -> OpenOptionList {
    let (host, port) = host_and_port(&login.server);
    OpenOptionList(OptionList {
        owner: CONNECTION_OWNER,
        title: "Archipelago".to_string(),
        pages: vec![OptionListPage {
            name: "Connection".to_string(),
            rows: vec![
                text_row(
                    "host",
                    "Server",
                    "Server address, such as archipelago.gg.",
                    host,
                    64,
                    TextCharset::Host,
                ),
                text_row(
                    "port",
                    "Port",
                    "Port of the room, such as 38281.",
                    port,
                    5,
                    TextCharset::Digits,
                ),
                slot,
                text_row(
                    "password",
                    "Password",
                    "Room password; empty for none.",
                    &login.password,
                    32,
                    TextCharset::Text,
                ),
                OptionListRow::new("connect", "Connect", connect_help, OptionListValue::Action),
            ],
        }],
        page: 0,
        row: 0,
        layout: OptionListLayout::Screen,
        cancel: OptionListCancel::Close,
    })
}

/// Returns the text of a text row, or an empty text.
fn text_value(list: &OptionList, key: &str) -> String {
    match list.value(key) {
        Some(OptionListValue::Text { value, .. } | OptionListValue::Detail(value)) => {
            value.trim().to_string()
        }
        _ => String::new(),
    }
}

/// Starts the connection on `Connect` and shows the connection state.
pub(crate) fn handle_connection_window(
    mut events: MessageReader<OptionListEvent>,
    list: Option<ResMut<OptionList>>,
    status: Res<ArchipelagoStatus>,
    mut connects: MessageWriter<ConnectArchipelago>,
    mut changes: MessageWriter<ChangeArchipelagoLogin>,
    mut shown: Local<String>,
) {
    let Some(mut list) = list.filter(|list| list.owner == CONNECTION_OWNER) else {
        return;
    };
    let mut help = None;
    for event in events.read() {
        if event.owner != CONNECTION_OWNER
            || event.kind != OptionListEventKind::Activated
            || event.key != "connect"
        {
            continue;
        }
        let host = text_value(&list, "host");
        let port = text_value(&list, "port");
        let slot = text_value(&list, "slot");
        if host.is_empty() || slot.is_empty() {
            help = Some("Enter the server and your slot name.".to_string());
            continue;
        }
        if !port.parse::<u16>().is_ok_and(|port| port > 0) {
            help = Some("The port is a number from 1 to 65535.".to_string());
            continue;
        }
        let server = format!("{host}:{port}");
        let password = text_value(&list, "password");
        // Only the window of a running game has a fixed slot name.
        if matches!(list.value("slot"), Some(OptionListValue::Detail(_))) {
            changes.write(ChangeArchipelagoLogin { server, password });
        } else {
            connects.write(ConnectArchipelago(ArchipelagoLogin {
                server,
                slot,
                password,
            }));
        }
        help = Some("Connecting...".to_string());
    }
    // The client writes the status every frame; only a new text replaces the
    // answers above.
    let text = status_text(&status);
    if *shown != text {
        *shown = text.to_string();
        help = help.or_else(|| Some(text.to_string()));
    }
    let Some(help) = help else {
        return;
    };
    if let Some(row) = list
        .pages
        .iter_mut()
        .flat_map(|page| &mut page.rows)
        .find(|row| row.key == "connect" && row.help != help)
    {
        row.help = help;
    }
}
