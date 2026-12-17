//! Headless core for the Kernote desktop app.
//!
//! This crate owns the offline-first local SQLite store, outbox coalescing,
//! sync result application, auth state, and HTTP API client. The GTK/libadwaita
//! UI lives in `kernote-desktop` and only calls this crate.

pub mod api;
pub mod client;
pub mod error;
pub mod normalize;
pub mod store;
pub mod token_store;

pub use client::{
    ClientSnapshot, DesktopClient, PendingReauth, SyncRunError, SyncStatus, DEFAULT_SERVER_URL,
};
pub use error::CoreError;
pub use store::{LocalStore, OutboxEntry, StoreView};
pub use token_store::{KeyringTokenStore, MemoryTokenStore, TokenStore};
