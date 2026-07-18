//! # daybreak-core
//!
//! The engine behind Daybreak, a privacy-first day planner. Everything —
//! mail cache, calendar, tasks, notes, follow-ups, chat history, file index,
//! activity log — lives in a local SQLite database. Remote services are only
//! contacted through explicit, user-controlled integrations (Microsoft Graph,
//! a configured AI endpoint), each gated by Privacy & Access settings.

pub mod ai;
pub mod assistant;
pub mod db;
pub mod engine;
pub mod error;
pub mod followups;
pub mod graph;
pub mod indexer;
pub mod models;
pub mod planner;
pub mod secrets;
pub mod triage;

pub use engine::Engine;
pub use error::{Error, Result};
