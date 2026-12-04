//! The Laravel Rust integration, behind the `laravel` feature.
//!
//! Everything that touches the framework's API lives in this module so beta changes stay local. The core
//! ([`crate::RevisionOptions`], [`crate::format_value`], [`crate::NewRevision`]) never depends on it.

mod config;
mod convert;
mod events;
mod history;
mod middleware;
mod models;
mod provider;
mod recorder;
mod revisionable;
mod user;

pub use config::RevisionableConfig;
pub use events::{RevisionCreated, RevisionDeleted, RevisionsSaved};
pub use middleware::RecordRevisionUser;
pub use models::Revision;
pub use provider::RevisionableServiceProvider;
pub use recorder::{listen, record_created, record_deleted, record_update, without_revisions};
pub use revisionable::{Related, Revisionable};
pub use user::{current_user_id, with_user};
