//! An IMAP account whose connection drops while mail is read: the engine's own IMAP adapter, as the
//! app connects it, synced into a real store from a scripted server (`server`).

mod backfill;
mod feed;
mod server;
#[path = "../tls_server/mod.rs"]
mod tls_server;
mod widening;
