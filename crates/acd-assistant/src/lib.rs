//! Bring-your-own-Claude assistant core. No UI and no app types: the wire format and streaming
//! ([`wire`]), transports ([`transport`]), tool contract ([`tools`]), retrieval ([`retrieve`]),
//! spend limits ([`spend`]) and the conversation state ([`session`]).
//!
//! Why not the official `anthropic` crate: it is async-only (tokio) and the app is a synchronous
//! egui program that also builds for WebAssembly, where the transport is the browser's `fetch`.
//! This crate speaks the documented Messages API directly and keeps the parts that matter
//! (append-only history, content blocks sent back unchanged, streaming events) in one place.

pub mod prompt;
pub mod retrieve;
pub mod session;
pub mod spend;
pub mod tools;
pub mod transport;
pub mod wire;

pub use session::{Call, Session, Snapshot};
pub use spend::{Limits, Spend};
pub use wire::{ApiError, Live, RequestOptions, Turn, Usage};

#[cfg(test)]
mod tests;
