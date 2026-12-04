#![doc = include_str!("../README.md")]

mod display;
mod error;
mod format;
mod options;
mod php_date;
mod plan;

pub use display::{RelatedValue, display_value, field_name, is_related_key, related_name};
pub use error::Error;
pub use format::format_value;
pub use options::RevisionOptions;
pub use plan::{FieldChange, NewRevision, UpdatePlan, normalize_json, normalize_json_value};

#[cfg(feature = "laravel")]
pub mod integration;
#[cfg(feature = "laravel")]
pub use integration::*;
