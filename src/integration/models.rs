use ::laravel::model::model;
use ::laravel::time::Timestamp;

/// One stored change: the column `key` of one model changed from `old_value` to `new_value`. The `revisions` table is
/// created by the package's migration.
///
/// `revisionable_type` is the model's morph name (`Post::META.morph`, `post` by default) and `revisionable_id` its
/// integer key. Both values are text as the database stored them: booleans are `1` and `0`, timestamps
/// `Y-m-d H:i:s` in UTC, JSON compact with sorted keys.
///
/// Read the history with [`Revisionable::revision_history`](crate::Revisionable::revision_history) and show it with
/// [`field_name`](Self::field_name), [`display_old_value`](Self::display_old_value) and [`display_new_value`](Self::display_new_value).
#[model(table = "revisions")]
pub struct Revision {
    pub id: i64,
    /// The morph name of the changed model.
    pub revisionable_type: String,
    /// The key of the changed model.
    pub revisionable_id: i64,
    /// The user who made the change, when it was known.
    pub user_id: Option<i64>,
    /// The column that changed.
    pub key: String,
    /// The value before, `None` for a new value or `NULL`.
    pub old_value: Option<String>,
    /// The value after, `None` when it became `NULL`.
    pub new_value: Option<String>,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
}
