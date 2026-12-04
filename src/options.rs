use std::collections::BTreeMap;

/// The per-model switches of revision history, with the names of the PHP package's model properties.
///
/// | Property of `venturecraft/revisionable` | Here |
/// | --- | --- |
/// | `$revisionEnabled` | [`enabled`](Self::enabled) |
/// | `$revisionCreationsEnabled` | [`creations_enabled`](Self::creations_enabled) |
/// | `$revisionForceDeleteEnabled` | [`force_delete_enabled`](Self::force_delete_enabled) |
/// | `$keepRevisionOf` | [`keep`](Self::keep) |
/// | `$dontKeepRevisionOf` | [`dont_keep`](Self::dont_keep) |
/// | `$historyLimit` | [`history_limit`](Self::history_limit) |
/// | `$revisionCleanup` | [`cleanup`](Self::cleanup) |
/// | `$revisionFormattedFields` | [`formatted_field`](Self::formatted_field) |
/// | `$revisionFormattedFieldNames` | [`formatted_field_name`](Self::formatted_field_name) |
/// | `$revisionNullString` | [`null_string`](Self::null_string) |
/// | `$revisionUnknownString` | [`unknown_string`](Self::unknown_string) |
///
/// ```
/// use laravel_revisionable::RevisionOptions;
///
/// let options = RevisionOptions::new()
///     .keep(["title", "body"])
///     .history_limit(500)
///     .cleanup(true)
///     .formatted_field("public", "boolean:No|Yes");
///
/// assert!(options.is_revisionable("title"));
/// assert!(!options.is_revisionable("views"));
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RevisionOptions {
    /// Turn revisions off for the model. Default `true`.
    pub enabled: bool,
    /// Store the creation of a model as a revision of its `created_at` column. Default `false`.
    pub creations_enabled: bool,
    /// Store the deletion of a model as a revision of its `created_at` column (old value the creation date, new
    /// value empty). Default `false`.
    pub force_delete_enabled: bool,
    /// Track only these columns. Takes precedence over [`dont_keep`](Self::dont_keep).
    pub keep: Vec<String>,
    /// Track every column except these.
    pub dont_keep: Vec<String>,
    /// Stop recording once the model has this many revisions, or prune the oldest ones when
    /// [`cleanup`](Self::cleanup) is on. `None` is unlimited.
    pub history_limit: Option<usize>,
    /// With [`history_limit`](Self::history_limit): delete the oldest revisions instead of stopping.
    pub cleanup: bool,
    /// Value formatters by column, such as `boolean:No|Yes`. See [`format_value`](crate::format_value).
    pub formatted_fields: BTreeMap<String, String>,
    /// Display names by column, such as `small_name` to `Nickname`.
    pub formatted_field_names: BTreeMap<String, String>,
    /// What an empty related value shows. Default `nothing`.
    pub null_string: String,
    /// What a related value whose row is gone shows. Default `unknown`.
    pub unknown_string: String,
}

impl Default for RevisionOptions {
    fn default() -> Self {
        Self {
            enabled: true,
            creations_enabled: false,
            force_delete_enabled: false,
            keep: Vec::new(),
            dont_keep: Vec::new(),
            history_limit: None,
            cleanup: false,
            formatted_fields: BTreeMap::new(),
            formatted_field_names: BTreeMap::new(),
            null_string: "nothing".to_owned(),
            unknown_string: "unknown".to_owned(),
        }
    }
}

fn strings<I, S>(values: I) -> Vec<String>
where
    I: IntoIterator<Item = S>,
    S: Into<String>,
{
    values.into_iter().map(Into::into).collect()
}

impl RevisionOptions {
    /// The defaults: enabled, no creations, no limit, every column tracked.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Turn revisions on or off for the model.
    #[must_use]
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// Store the creation of a model as a revision.
    #[must_use]
    pub fn creations_enabled(mut self, enabled: bool) -> Self {
        self.creations_enabled = enabled;
        self
    }

    /// Store the deletion of a model as a revision.
    #[must_use]
    pub fn force_delete_enabled(mut self, enabled: bool) -> Self {
        self.force_delete_enabled = enabled;
        self
    }

    /// Track only these columns.
    #[must_use]
    pub fn keep<I, S>(mut self, columns: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.keep = strings(columns);
        self
    }

    /// Track every column except these.
    #[must_use]
    pub fn dont_keep<I, S>(mut self, columns: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.dont_keep = strings(columns);
        self
    }

    /// Stop recording (or prune, with [`cleanup`](Self::cleanup)) at this many revisions per model.
    #[must_use]
    pub fn history_limit(mut self, limit: usize) -> Self {
        self.history_limit = Some(limit);
        self
    }

    /// Delete the oldest revisions when the limit is reached instead of stopping.
    #[must_use]
    pub fn cleanup(mut self, cleanup: bool) -> Self {
        self.cleanup = cleanup;
        self
    }

    /// Format the values of `column`, for example `boolean:No|Yes` or `datetime:m/d/Y g:i A`.
    #[must_use]
    pub fn formatted_field(mut self, column: impl Into<String>, format: impl Into<String>) -> Self {
        self.formatted_fields.insert(column.into(), format.into());
        self
    }

    /// Show `name` for `column` in the history.
    #[must_use]
    pub fn formatted_field_name(mut self, column: impl Into<String>, name: impl Into<String>) -> Self {
        self.formatted_field_names.insert(column.into(), name.into());
        self
    }

    /// What an empty related value shows.
    #[must_use]
    pub fn null_string(mut self, text: impl Into<String>) -> Self {
        self.null_string = text.into();
        self
    }

    /// What a related value whose row is gone shows.
    #[must_use]
    pub fn unknown_string(mut self, text: impl Into<String>) -> Self {
        self.unknown_string = text.into();
        self
    }

    /// Stop tracking `column` (the PHP package's `disableRevisionField`). Tracking it again needs a new value.
    pub fn disable_field(&mut self, column: impl Into<String>) -> &mut Self {
        self.dont_keep.push(column.into());
        self
    }

    /// Whether a change of `column` is stored.
    ///
    /// A column in [`keep`](Self::keep) is always stored, a column in [`dont_keep`](Self::dont_keep) never, and any
    /// other column only when `keep` is empty. So `keep` wins over `dont_keep`.
    #[must_use]
    pub fn is_revisionable(&self, column: &str) -> bool {
        if self.keep.iter().any(|kept| kept == column) {
            return true;
        }

        if self.dont_keep.iter().any(|skipped| skipped == column) {
            return false;
        }

        self.keep.is_empty()
    }
}
