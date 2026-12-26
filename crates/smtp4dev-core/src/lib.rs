//! Core smtp4dev domain: compatible settings, SQLite schema, MIME/message handling,
//! mailboxes and analysis. This crate is shared by the CLI/web and desktop binaries.
pub mod analysis;
pub mod certstore;
pub mod config;
pub mod db;
pub mod mime;
pub mod model;
pub mod oauth2;
pub mod relay;
pub mod serverlog;
pub mod settings_store;
pub mod scripting;
pub mod smtp;
pub mod imap;
pub mod pop3;
pub mod runtime;
