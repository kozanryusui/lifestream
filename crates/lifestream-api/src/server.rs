//! Serves the WebSocket connections of the stream API.
//!
//! The sockets do not block. [`Server::poll`] runs once per frame: it accepts
//! clients, advances handshakes, reads messages and flushes buffered output,
//! so the game never waits for a client.
//!
//! | Limit | Value | Result |
//! | --- | --- | --- |
//! | Clients | [`MAX_CLIENTS`] | Further connections close |
//! | Incoming message | [`MAX_MESSAGE`] | The connection closes |
//! | Unsent output | [`MAX_UNSENT`] | The connection closes |
//! | Time until `hello` | [`HELLO_TIMEOUT`] | The connection closes |
//!
//! A client gets data only after a `hello` with the access token and the
//! protocol version of the game. The server does not check the `Origin`
//! header, because browser sources that load a local file send `null`.

use lifestream_api_protocol::action::{Action, ActionName};
use lifestream_api_protocol::event::Event;
use lifestream_api_protocol::message::{ActionStatus, ClientMessage, GameMessage, ListName};
use lifestream_api_protocol::state::{Topic, TopicState};
use lifestream_api_protocol::PROTOCOL_VERSION;

use anyhow::{Context, Result};
use log::{info, warn};
use serde_json::Value;
use std::io::ErrorKind;
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::time::{Duration, Instant};
use tungstenite::handshake::server::{NoCallback, ServerHandshake};
use tungstenite::handshake::{HandshakeError, MidHandshake};
use tungstenite::protocol::WebSocketConfig;
use tungstenite::{accept_with_config, Error, Message, WebSocket};

/// Largest number of connections.
const MAX_CLIENTS: usize = 8;

/// Largest incoming message in bytes.
const MAX_MESSAGE: usize = 64 * 1024;

/// Largest unsent output of a client in bytes.
const MAX_UNSENT: usize = 4 * 1024 * 1024;

/// Messages that a frame reads from a client; the rest waits for the next frame.
const MESSAGES_PER_FRAME: usize = 32;

/// Time that a client has to send `hello`.
const HELLO_TIMEOUT: Duration = Duration::from_secs(5);

/// Time that a client has to answer a close.
const CLOSE_TIMEOUT: Duration = Duration::from_secs(1);

/// Largest number of characters of an action id.
const MAX_ID_LENGTH: usize = 64;

/// Identifies a connection; the server never reuses a value.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct ClientId(u64);

/// Reports a message of a client that the game must handle.
#[derive(Debug)]
pub(crate) enum Request {
    /// Runs an action.
    Action {
        /// Client that asks.
        client: ClientId,
        /// Id of the action, unique among the unfinished actions of a correct client.
        id: String,
        /// Viewer who triggered the action.
        viewer: Option<String>,
        /// Action to run.
        action: Action,
    },
    /// Withdraws a waiting action.
    Cancel {
        /// Client that asks.
        client: ClientId,
        /// Id of the action.
        id: String,
    },
    /// Sends a list of the things that actions give.
    List {
        /// Client that asks.
        client: ClientId,
        /// List to send.
        list: ListName,
    },
}

/// Holds what the server checks and answers in a `hello`.
pub(crate) struct Greeting {
    /// Access token that the client must send.
    pub token: String,
    /// Whether the player allows actions.
    pub actions_allowed: bool,
}

/// Holds the transport state of a connection.
enum Link {
    /// The WebSocket handshake runs.
    Handshake(Box<MidHandshake<ServerHandshake<TcpStream, NoCallback>>>),
    /// Messages pass.
    Open(Box<WebSocket<TcpStream>>),
}

/// Holds the choices of a client after `hello`.
struct Session {
    /// Topics that the client wants.
    topics: Vec<Topic>,
    /// Whether the client wants events.
    events: bool,
    /// Last sent value of each topic.
    sent: Vec<TopicState>,
}

/// Holds a connection.
struct Client {
    /// Identity of the connection.
    id: ClientId,
    /// Transport; `None` once the connection is over.
    link: Option<Link>,
    /// Choices after `hello`; `None` before it.
    session: Option<Session>,
    /// Time at which the server drops a client without `hello`, or one that
    /// does not answer a close.
    deadline: Option<Instant>,
    /// Whether the server sent a close.
    closing: bool,
}

impl Client {
    /// Handles the result of a transport call: a full socket waits, any other error ends the connection.
    fn check<T>(&mut self, result: tungstenite::Result<T>) -> Option<T> {
        match result {
            Ok(value) => Some(value),
            Err(Error::Io(error)) if error.kind() == ErrorKind::WouldBlock => None,
            Err(error) => {
                if !matches!(error, Error::ConnectionClosed | Error::AlreadyClosed) {
                    info!("Stream API client {} ends: {error}", self.id.0);
                }
                self.link = None;
                None
            }
        }
    }

    /// Queues a message and writes as much as the socket takes.
    fn send(&mut self, message: &GameMessage) {
        let text = match serde_json::to_string(message) {
            Ok(text) => text,
            Err(error) => {
                warn!("Stream API message does not encode: {error}");
                return;
            }
        };
        if let Some(Link::Open(socket)) = &mut self.link {
            if !socket.can_write() {
                return;
            }
            let result = socket.send(Message::text(text));
            self.check(result);
        }
    }

    /// Sends an error and closes the connection.
    fn refuse(&mut self, reason: String) {
        info!("Stream API client {} refused: {reason}", self.id.0);
        self.send(&GameMessage::Error { reason });
        self.close();
    }

    /// Starts to close the connection.
    fn close(&mut self) {
        self.closing = true;
        self.deadline = Some(Instant::now() + CLOSE_TIMEOUT);
        if let Some(Link::Open(socket)) = &mut self.link {
            let result = socket.close(None);
            self.check(result);
        }
    }

    /// Advances the handshake.
    fn advance_handshake(&mut self) {
        match self.link.take() {
            Some(Link::Handshake(handshake)) => self.accept(handshake.handshake()),
            link => self.link = link,
        }
    }

    /// Stores the result of a handshake step.
    fn accept(
        &mut self,
        result: Result<
            WebSocket<TcpStream>,
            HandshakeError<ServerHandshake<TcpStream, NoCallback>>,
        >,
    ) {
        self.link = match result {
            Ok(socket) => Some(Link::Open(Box::new(socket))),
            Err(HandshakeError::Interrupted(handshake)) => {
                Some(Link::Handshake(Box::new(handshake)))
            }
            Err(HandshakeError::Failure(error)) => {
                info!("Stream API client {} has no handshake: {error}", self.id.0);
                None
            }
        };
    }

    /// Reads the waiting text messages.
    fn read(&mut self) -> Vec<String> {
        let mut texts = Vec::new();
        for _ in 0..MESSAGES_PER_FRAME {
            let Some(Link::Open(socket)) = &mut self.link else {
                break;
            };
            let result = socket.read();
            match self.check(result) {
                Some(Message::Text(text)) => texts.push(text.as_str().to_string()),
                Some(Message::Binary(_)) => {
                    self.refuse("the game reads text messages only".to_string());
                    break;
                }
                // The library answers pings and closes.
                Some(_) => {}
                None => break,
            }
        }
        texts
    }

    /// Handles a text message; returns the request that the game must handle.
    fn handle(&mut self, text: &str, greeting: &Greeting) -> Option<Request> {
        if self.closing {
            return None;
        }
        let message = match serde_json::from_str::<ClientMessage>(text) {
            Ok(message) => message,
            Err(error) => {
                self.reject_text(text, &error);
                return None;
            }
        };
        let client = self.id;
        match message {
            ClientMessage::Hello {
                protocol,
                token,
                client: name,
                topics,
                events,
            } => {
                if self.session.is_some() {
                    self.send(&GameMessage::Error {
                        reason: "the session is already open".to_string(),
                    });
                } else if protocol != PROTOCOL_VERSION {
                    self.refuse(format!("the game uses protocol {PROTOCOL_VERSION}"));
                } else if token != greeting.token {
                    self.refuse("the token is wrong".to_string());
                } else {
                    info!("Stream API client {} is {name:?}", client.0);
                    self.deadline = None;
                    self.session = Some(Session {
                        topics,
                        events,
                        sent: Vec::new(),
                    });
                    self.send(&GameMessage::Welcome {
                        protocol: PROTOCOL_VERSION,
                        game_version: env!("CARGO_PKG_VERSION").to_string(),
                        actions_allowed: greeting.actions_allowed,
                        actions: ActionName::ALL.to_vec(),
                    });
                }
                None
            }
            _ if self.session.is_none() => {
                self.refuse("the first message must be hello".to_string());
                None
            }
            ClientMessage::Action { id, viewer, action } => {
                if id.is_empty() || id.chars().count() > MAX_ID_LENGTH {
                    self.send(&GameMessage::Error {
                        reason: format!("an action id has 1 to {MAX_ID_LENGTH} characters"),
                    });
                    return None;
                }
                Some(Request::Action {
                    client,
                    id,
                    viewer,
                    action,
                })
            }
            ClientMessage::Cancel { id } => Some(Request::Cancel { client, id }),
            ClientMessage::List { list } => Some(Request::List { client, list }),
        }
    }

    /// Answers a message that does not parse.
    ///
    /// An action with an id gets a rejection, so the client can match it.
    fn reject_text(&mut self, text: &str, error: &serde_json::Error) {
        let reason = format!("the message does not parse: {error}");
        if self.session.is_none() {
            self.refuse(reason);
            return;
        }
        let value = serde_json::from_str::<Value>(text).unwrap_or(Value::Null);
        let field = |key: &str| value.get(key).and_then(Value::as_str);
        let answer = match (field("type"), field("id")) {
            (Some("action"), Some(id)) => GameMessage::ActionStatus {
                id: id.to_string(),
                status: ActionStatus::Rejected,
                reason: Some(reason),
            },
            _ => GameMessage::Error { reason },
        };
        self.send(&answer);
    }
}

/// Owns the listener and the connections.
pub(crate) struct Server {
    /// Listener on the local computer.
    listener: TcpListener,
    /// Connections in arrival order.
    clients: Vec<Client>,
    /// Number of the next connection.
    next: u64,
}

impl Server {
    /// Opens the listener on `127.0.0.1:<port>`.
    pub(crate) fn bind(port: u16) -> Result<Self> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port))
            .with_context(|| format!("port {port} cannot be opened"))?;
        listener
            .set_nonblocking(true)
            .context("the listener cannot become non-blocking")?;
        Ok(Self {
            listener,
            clients: Vec::new(),
            next: 0,
        })
    }

    /// Accepts clients, reads their messages and flushes their output.
    pub(crate) fn poll(&mut self, greeting: &Greeting) -> Vec<Request> {
        self.accept();
        let mut requests = Vec::new();
        for client in &mut self.clients {
            client.advance_handshake();
            for text in client.read() {
                requests.extend(client.handle(&text, greeting));
            }
            if let Some(Link::Open(socket)) = &mut client.link {
                let result = socket.flush();
                client.check(result);
            }
            if client
                .deadline
                .is_some_and(|deadline| Instant::now() > deadline)
            {
                client.link = None;
            }
        }
        self.clients.retain(|client| {
            if client.link.is_none() {
                info!("Stream API client {} disconnected", client.id.0);
            }
            client.link.is_some()
        });
        requests
    }

    /// Accepts the connections that wait.
    fn accept(&mut self) {
        loop {
            let stream = match self.listener.accept() {
                Ok((stream, _)) => stream,
                Err(error) => {
                    if error.kind() != ErrorKind::WouldBlock {
                        warn!("Stream API accept failed: {error}");
                    }
                    return;
                }
            };
            if self.clients.len() >= MAX_CLIENTS {
                warn!("Stream API has {MAX_CLIENTS} clients; a connection is refused");
                continue;
            }
            // Small messages leave at once instead of waiting for more output.
            if let Err(error) = stream
                .set_nonblocking(true)
                .and_then(|()| stream.set_nodelay(true))
            {
                warn!("Stream API connection failed: {error}");
                continue;
            }
            let config = WebSocketConfig::default()
                .read_buffer_size(4 * 1024)
                .write_buffer_size(0)
                .max_write_buffer_size(MAX_UNSENT)
                .max_message_size(Some(MAX_MESSAGE))
                .max_frame_size(Some(MAX_MESSAGE));
            let mut client = Client {
                id: ClientId(self.next),
                link: None,
                session: None,
                deadline: Some(Instant::now() + HELLO_TIMEOUT),
                closing: false,
            };
            self.next += 1;
            client.accept(accept_with_config(stream, Some(config)));
            self.clients.push(client);
        }
    }

    /// Returns whether the client is connected.
    pub(crate) fn is_connected(&self, id: ClientId) -> bool {
        self.clients
            .iter()
            .any(|client| client.id == id && !client.closing)
    }

    /// Returns whether a client wants the topic.
    pub(crate) fn wants(&self, topic: Topic) -> bool {
        self.sessions()
            .any(|session| session.topics.contains(&topic))
    }

    /// Returns the sessions of the connected clients.
    fn sessions(&self) -> impl Iterator<Item = &Session> {
        self.clients
            .iter()
            .filter(|client| !client.closing)
            .filter_map(|client| client.session.as_ref())
    }

    /// Sends a message to one client.
    pub(crate) fn send(&mut self, id: ClientId, message: &GameMessage) {
        if let Some(client) = self.clients.iter_mut().find(|client| client.id == id) {
            client.send(message);
        }
    }

    /// Sends the value of a topic to every subscriber whose last value differs.
    pub(crate) fn publish(&mut self, state: &TopicState) {
        let topic = state.topic();
        for client in &mut self.clients {
            let Some(session) = client.session.as_mut() else {
                continue;
            };
            if !session.topics.contains(&topic) || session.sent.contains(state) {
                continue;
            }
            session.sent.retain(|sent| sent.topic() != topic);
            session.sent.push(state.clone());
            client.send(&GameMessage::State {
                state: state.clone(),
            });
        }
    }

    /// Sends an event to every client that wants events.
    pub(crate) fn report(&mut self, event: &Event) {
        for client in &mut self.clients {
            if client
                .session
                .as_ref()
                .is_some_and(|session| session.events)
            {
                client.send(&GameMessage::Event {
                    event: event.clone(),
                });
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    use std::thread;
    use tungstenite::client::client;

    /// Token of the test server.
    const TOKEN: &str = "test-token";

    /// WebSocket of a test client.
    pub(crate) type TestClient = WebSocket<TcpStream>;

    /// Returns the greeting of the test server.
    pub(crate) fn greeting() -> Greeting {
        Greeting {
            token: TOKEN.to_string(),
            actions_allowed: true,
        }
    }

    /// Polls the server until `done` returns a value; fails after 5 seconds.
    fn poll_until<T>(
        server: &mut Server,
        mut done: impl FnMut(&mut Server, Vec<Request>) -> Option<T>,
    ) -> Result<T> {
        let end = Instant::now() + Duration::from_secs(5);
        while Instant::now() < end {
            let requests = server.poll(&greeting());
            if let Some(value) = done(server, requests) {
                return Ok(value);
            }
            thread::sleep(Duration::from_millis(2));
        }
        anyhow::bail!("the server did not answer in time")
    }

    /// Starts a server and connects a client that sent `hello` with the token.
    pub(crate) fn connect(token: &str) -> Result<(Server, TestClient)> {
        let mut server = Server::bind(0)?;
        let address = server.listener.local_addr()?;
        let hello = serde_json::to_string(&ClientMessage::Hello {
            protocol: PROTOCOL_VERSION,
            token: token.to_string(),
            client: "test".to_string(),
            topics: vec![Topic::Effects],
            events: true,
        })?;
        let handle = thread::spawn(move || -> Result<TestClient> {
            let stream = TcpStream::connect(address)?;
            stream.set_read_timeout(Some(Duration::from_secs(5)))?;
            let (mut socket, _) = client(format!("ws://{address}"), stream)
                .map_err(|error| anyhow::anyhow!("handshake: {error}"))?;
            socket.send(Message::text(hello))?;
            Ok(socket)
        });
        poll_until(&mut server, |server, _| {
            let greeted = server
                .clients
                .iter()
                .any(|client| client.session.is_some() || client.closing);
            (greeted && handle.is_finished()).then_some(())
        })?;
        let socket = handle
            .join()
            .map_err(|_| anyhow::anyhow!("the client thread failed"))??;
        Ok((server, socket))
    }

    impl Server {
        /// Returns the first connection.
        pub(crate) fn first_client(&self) -> Option<ClientId> {
            self.clients.first().map(|client| client.id)
        }
    }

    /// Reads the next message of the game.
    pub(crate) fn receive(socket: &mut TestClient) -> Result<GameMessage> {
        Ok(serde_json::from_str(socket.read()?.to_text()?)?)
    }

    #[test]
    fn hello_opens_the_session() -> Result<()> {
        let (mut server, mut socket) = connect(TOKEN)?;
        assert!(matches!(
            receive(&mut socket)?,
            GameMessage::Welcome { protocol, .. } if protocol == PROTOCOL_VERSION
        ));
        assert!(server.wants(Topic::Effects));
        assert!(!server.wants(Topic::Party));

        // An unchanged topic is sent once.
        let state = TopicState::Effects(Default::default());
        server.publish(&state);
        server.publish(&state);
        server.report(&Event::GameOver);
        assert_eq!(receive(&mut socket)?, GameMessage::State { state });
        assert_eq!(
            receive(&mut socket)?,
            GameMessage::Event {
                event: Event::GameOver
            }
        );
        Ok(())
    }

    #[test]
    fn a_wrong_token_gets_no_data() -> Result<()> {
        let (mut server, mut socket) = connect("wrong")?;
        assert!(matches!(
            receive(&mut socket)?,
            GameMessage::Error { reason } if reason.contains("token")
        ));
        assert!(!server.wants(Topic::Effects));
        assert!(matches!(socket.read()?, Message::Close(_)));
        // The read queued the answer to the close.
        let _ = socket.flush();
        poll_until(&mut server, |server, _| {
            server.clients.is_empty().then_some(())
        })
    }

    #[test]
    fn an_unknown_action_is_rejected_with_its_id() -> Result<()> {
        let (mut server, mut socket) = connect(TOKEN)?;
        receive(&mut socket)?;
        socket.send(Message::text(
            r#"{"type":"action","id":"a","action":{"name":"unknown"}}"#,
        ))?;
        socket.send(Message::text(r#"{"type":"cancel","id":"b"}"#))?;
        // The cancel arrives after the action, so the action was answered.
        poll_until(&mut server, |_, requests| {
            requests
                .iter()
                .any(|request| matches!(request, Request::Cancel { id, .. } if id == "b"))
                .then_some(())
        })?;
        assert!(matches!(
            receive(&mut socket)?,
            GameMessage::ActionStatus { id, status: ActionStatus::Rejected, .. } if id == "a"
        ));
        Ok(())
    }
}
