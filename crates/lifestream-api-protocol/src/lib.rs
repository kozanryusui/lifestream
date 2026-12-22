//! Defines the messages of the stream API.
//!
//! The game serves the stream API over a WebSocket on the local computer.
//! External programs read the game state and events from it and request
//! actions. This crate holds only the message types and their description;
//! the `lifestream-api` crate runs the server.
//!
//! # Modules
//!
//! | Module | Content |
//! | --- | --- |
//! | [`message`] | Messages of both directions |
//! | [`state`] | Topics and their values |
//! | [`event`] | Events |
//! | [`action`] | Actions that a client can request |
//! | [`describe`] | JSON Schema and AsyncAPI documents of the messages |
//!
//! # Compatibility
//!
//! The doc comments of the types become the descriptions in the exported
//! documents, so they address the authors of client programs. A new optional
//! field, topic, event or action keeps [`PROTOCOL_VERSION`]; clients ignore
//! what they do not know. Any other change raises it.

pub mod action;
pub mod describe;
pub mod event;
pub mod message;
pub mod state;

/// Version of the protocol; client and game must use the same one.
pub const PROTOCOL_VERSION: u32 = 1;

/// Port that the server uses when the preferences name no other one.
pub const DEFAULT_PORT: u16 = 7778;
