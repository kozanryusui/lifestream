//! Shows the Archipelago connection window of the main screen.
//!
//! Confirming the `ARCHIPELAGO` variant of the `NEW GAME` row opens an option
//! list with the server, the port, the slot name, the password and `Connect`.
//! The server takes host characters and the port digits only. Connect
//! writes [`ConnectArchipelago`]; the client starts the game when the slot
//! is accepted. The help text of `Connect` follows [`ArchipelagoStatus`], so
//! errors such as a refused slot show in the window. Closing the window
//! drops a connection that has not started a game yet.

use crate::archipelago::{ArchipelagoLogin, ArchipelagoStatus, ConnectArchipelago, LinkState};

use bevy::prelude::{DetectChanges, MessageReader, MessageWriter, Res, ResMut, Resource};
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

/// Opens the connection window when the player confirms the Archipelago variant.
pub(crate) fn open_connection_window(
    mut selections: MessageReader<MainScreenSelectionMessage>,
    mut lists: MessageWriter<OpenOptionList>,
    login: Option<Res<ArchipelagoLoginText>>,
) {
    for message in selections.read() {
        if message.selection != MainScreenSelection::Extension(ARCHIPELAGO_VARIANT) {
            continue;
        }
        let login = login.as_ref().map_or_else(
            || ArchipelagoLogin {
                server: DEFAULT_SERVER.to_string(),
                slot: String::new(),
                password: String::new(),
            },
            |login| login.0.clone(),
        );
        let (host, port) = host_and_port(&login.server);
        lists.write(OpenOptionList(OptionList {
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
                    text_row(
                        "slot",
                        "Slot name",
                        "Your slot name in the room.",
                        &login.slot,
                        16,
                        TextCharset::Text,
                    ),
                    text_row(
                        "password",
                        "Password",
                        "Room password; empty for none.",
                        &login.password,
                        32,
                        TextCharset::Text,
                    ),
                    OptionListRow::new("connect", "Connect", CONNECT_HELP, OptionListValue::Action),
                ],
            }],
            page: 0,
            row: 0,
            layout: OptionListLayout::Screen,
            cancel: OptionListCancel::Close,
        }));
    }
}

/// Returns the text of a text row, or an empty text.
fn text_value(list: &OptionList, key: &str) -> String {
    match list.value(key) {
        Some(OptionListValue::Text { value, .. }) => value.trim().to_string(),
        _ => String::new(),
    }
}

/// Starts the connection on `Connect` and shows the connection state.
pub(crate) fn handle_connection_window(
    mut events: MessageReader<OptionListEvent>,
    list: Option<ResMut<OptionList>>,
    status: Res<ArchipelagoStatus>,
    mut connects: MessageWriter<ConnectArchipelago>,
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
        let login = ArchipelagoLogin {
            server: format!("{host}:{port}"),
            slot,
            password: text_value(&list, "password"),
        };
        connects.write(ConnectArchipelago(login));
        help = Some("Connecting...".to_string());
    }
    if help.is_none() && status.is_changed() {
        help = Some(match status.state {
            _ if !status.message.is_empty() => status.message.clone(),
            LinkState::Connecting => "Connecting...".to_string(),
            LinkState::Connected => "Connected.".to_string(),
            LinkState::Disconnected => "Not connected.".to_string(),
            LinkState::Off => CONNECT_HELP.to_string(),
        });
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
