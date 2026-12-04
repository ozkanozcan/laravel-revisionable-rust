use std::collections::BTreeMap;

use serde_json::Value;

use crate::options::RevisionOptions;

/// One column whose value changed, with both values as text (`None` is `NULL`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldChange {
    /// The column.
    pub key: String,
    /// The value before the update.
    pub old: Option<String>,
    /// The value after the update.
    pub new: Option<String>,
}

impl FieldChange {
    /// A change of `key` from `old` to `new`.
    #[must_use]
    pub fn new(key: impl Into<String>, old: Option<&str>, new: Option<&str>) -> Self {
        Self {
            key: key.into(),
            old: old.map(str::to_owned),
            new: new.map(str::to_owned),
        }
    }
}

/// A revision row to store, before it has an id and timestamps.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewRevision {
    /// The column that changed.
    pub key: String,
    /// The value before.
    pub old_value: Option<String>,
    /// The value after.
    pub new_value: Option<String>,
    /// The user who made the change, when known.
    pub user_id: Option<i64>,
    /// The values of the configured `additional_fields`, by column.
    pub additional: BTreeMap<String, Option<String>>,
}

/// What to do after a model update: store `revisions`, after deleting the `prune` oldest ones.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct UpdatePlan {
    /// The revisions to insert.
    pub revisions: Vec<NewRevision>,
    /// How many of the oldest revisions of the model to delete first (history limit with cleanup).
    pub prune: usize,
}

/// Sort the keys of every JSON object in `text` and write it without whitespace.
///
/// The database normalizes JSON (MySQL reorders keys and drops whitespace), so a JSON column that only changed its
/// formatting is not a change. Text that is not JSON is returned unchanged.
///
/// ```
/// use laravel_revisionable::normalize_json;
///
/// assert_eq!(normalize_json(r#"{ "b": 1, "a": [ {"d":1,"c":2} ] }"#), r#"{"a":[{"c":2,"d":1}],"b":1}"#);
/// assert_eq!(normalize_json("plain text"), "plain text");
/// ```
#[must_use]
pub fn normalize_json(text: &str) -> String {
    match serde_json::from_str::<Value>(text) {
        Ok(value) if value.is_object() || value.is_array() => sorted(value).to_string(),
        _ => text.to_owned(),
    }
}

/// Like [`normalize_json`], for a value that is already parsed.
#[must_use]
pub fn normalize_json_value(value: &Value) -> String {
    sorted(value.clone()).to_string()
}

fn sorted(value: Value) -> Value {
    match value {
        Value::Object(map) => {
            let ordered: BTreeMap<String, Value> = map.into_iter().map(|(key, value)| (key, sorted(value))).collect();

            Value::Object(ordered.into_iter().collect())
        }
        Value::Array(items) => Value::Array(items.into_iter().map(sorted).collect()),
        other => other,
    }
}

impl RevisionOptions {
    /// Whether the model's history must be counted before planning an update (a history limit is set).
    #[must_use]
    pub fn needs_history_count(&self) -> bool {
        self.history_limit.is_some()
    }

    /// Whether the history limit is reached by `existing` revisions.
    #[must_use]
    pub fn limit_reached(&self, existing: usize) -> bool {
        self.history_limit.is_some_and(|limit| existing >= limit)
    }

    /// Decide which of `changes` become revisions after an update.
    ///
    /// - A change is kept when its column is revisionable ([`is_revisionable`](Self::is_revisionable)) and its
    ///   old and new value differ.
    /// - When the history limit is reached ([`limit_reached`](Self::limit_reached) with `existing`), nothing is
    ///   recorded, unless [`cleanup`](Self::cleanup) is on: then as many of the oldest revisions as there are new ones
    ///   are pruned.
    /// - A disabled model records nothing.
    ///
    /// ```
    /// use laravel_revisionable::{FieldChange, RevisionOptions};
    ///
    /// let options = RevisionOptions::new().dont_keep(["views"]);
    /// let changes = [
    ///     FieldChange::new("title", Some("A"), Some("B")),
    ///     FieldChange::new("views", Some("1"), Some("2")),
    /// ];
    /// let plan = options.plan_update(&changes, 0, Some(7), &Default::default());
    ///
    /// assert_eq!(plan.revisions.len(), 1);
    /// assert_eq!(plan.revisions[0].key, "title");
    /// assert_eq!(plan.revisions[0].user_id, Some(7));
    /// ```
    #[must_use]
    pub fn plan_update(
        &self,
        changes: &[FieldChange],
        existing: usize,
        user_id: Option<i64>,
        additional: &BTreeMap<String, Option<String>>,
    ) -> UpdatePlan {
        let reached = self.limit_reached(existing);

        if !self.enabled || (reached && !self.cleanup) {
            return UpdatePlan::default();
        }

        let revisions: Vec<NewRevision> = changes
            .iter()
            .filter(|change| self.is_revisionable(&change.key) && change.old != change.new)
            .map(|change| NewRevision {
                key: change.key.clone(),
                old_value: change.old.clone(),
                new_value: change.new.clone(),
                user_id,
                additional: additional.clone(),
            })
            .collect();
        let prune = if reached && !revisions.is_empty() {
            revisions.len()
        } else {
            0
        };

        UpdatePlan { revisions, prune }
    }

    /// The revision of a creation, when [`creations_enabled`](Self::creations_enabled): the `created_at` column from
    /// nothing to the creation time. Not subject to the history limit.
    #[must_use]
    pub fn plan_created(
        &self,
        created_key: &str,
        created_at: Option<String>,
        user_id: Option<i64>,
        additional: &BTreeMap<String, Option<String>>,
    ) -> Option<NewRevision> {
        (self.enabled && self.creations_enabled).then(|| NewRevision {
            key: created_key.to_owned(),
            old_value: None,
            new_value: created_at,
            user_id,
            additional: additional.clone(),
        })
    }

    /// The revision of a hard delete, when [`force_delete_enabled`](Self::force_delete_enabled): the `created_at`
    /// column from the creation time to nothing. The model no longer exists afterwards, so its relations cannot be
    /// loaded from the revision.
    #[must_use]
    pub fn plan_force_deleted(
        &self,
        created_key: &str,
        created_at: Option<String>,
        user_id: Option<i64>,
        additional: &BTreeMap<String, Option<String>>,
    ) -> Option<NewRevision> {
        (self.enabled && self.force_delete_enabled).then(|| NewRevision {
            key: created_key.to_owned(),
            old_value: created_at,
            new_value: None,
            user_id,
            additional: additional.clone(),
        })
    }
}
