use crate::format::format_value;
use crate::options::RevisionOptions;

const ID_SUFFIX: &str = "_id";

/// Whether `key` names a foreign key: it ends with `_id`.
///
/// ```
/// use laravel_revisionable::is_related_key;
///
/// assert!(is_related_key("plan_id"));
/// assert!(!is_related_key("identity"));
/// ```
#[must_use]
pub fn is_related_key(key: &str) -> bool {
    key.ends_with(ID_SUFFIX)
}

/// The relation name of a foreign key: `plan_id` is `plan`. Other keys are returned unchanged.
#[must_use]
pub fn related_name(key: &str) -> &str {
    key.strip_suffix(ID_SUFFIX).unwrap_or(key)
}

/// The name to show for the changed column.
///
/// A name from [`RevisionOptions::formatted_field_name`] wins. Otherwise a key that contains `_id` after its first
/// character has every `_id` removed (`plan_id` is `plan`), and any other key is shown as it is.
///
/// ```
/// use laravel_revisionable::{RevisionOptions, field_name};
///
/// let options = RevisionOptions::new().formatted_field_name("small_name", "Nickname");
///
/// assert_eq!(field_name("small_name", &options), "Nickname");
/// assert_eq!(field_name("plan_id", &options), "plan");
/// assert_eq!(field_name("title", &options), "title");
/// ```
#[must_use]
pub fn field_name(key: &str, options: &RevisionOptions) -> String {
    if let Some(name) = options.formatted_field_names.get(key)
        && !name.is_empty()
        && name != "0"
    {
        return name.clone();
    }

    if key.find(ID_SUFFIX).is_some_and(|position| position > 0) {
        return key.replace(ID_SUFFIX, "");
    }

    key.to_owned()
}

/// What the row behind a foreign key turned out to be.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RelatedValue {
    /// The column is not a relation: show the stored value.
    NotRelated,
    /// The related row's identifying name.
    Named(String),
    /// The related row is gone: show [`RevisionOptions::unknown_string`].
    Missing,
    /// The stored value is empty: show [`RevisionOptions::null_string`].
    Empty,
}

/// The text to show for a stored value, with the formatters of `options` applied.
///
/// - A relation that resolved to a name shows the name (formatted with the column's formatter), a missing one the
///   `unknown_string`, an empty one the `null_string`.
/// - `accessor` is the result of the model's accessor for the column, when it has one: it replaces the stored value.
///
/// ```
/// use laravel_revisionable::{RelatedValue, RevisionOptions, display_value};
///
/// let options = RevisionOptions::new().formatted_field("public", "boolean:No|Yes");
///
/// assert_eq!(display_value("public", Some("1"), &options, &RelatedValue::NotRelated, None).as_deref(), Some("Yes"));
/// assert_eq!(
///     display_value("plan_id", Some("9"), &options, &RelatedValue::Missing, None).as_deref(),
///     Some("unknown"),
/// );
/// ```
#[must_use]
pub fn display_value(
    key: &str,
    raw: Option<&str>,
    options: &RevisionOptions,
    related: &RelatedValue,
    accessor: Option<&str>,
) -> Option<String> {
    match related {
        RelatedValue::Empty => Some(options.null_string.clone()),
        RelatedValue::Missing => format_value(key, Some(&options.unknown_string), &options.formatted_fields),
        RelatedValue::Named(name) => format_value(key, Some(name), &options.formatted_fields),
        RelatedValue::NotRelated => format_value(key, accessor.or(raw), &options.formatted_fields),
    }
}
