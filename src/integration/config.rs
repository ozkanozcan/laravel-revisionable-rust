use ::laravel::config::Section;

/// The `revisionable` configuration section, read from the environment (the PHP package keeps these in
/// `config/revisionable.php`).
///
/// | Variable | PHP key | Meaning |
/// | --- | --- | --- |
/// | `REVISIONABLE_ENABLED` | | Turn revision history off for the whole application (default `true`). |
/// | `REVISIONABLE_ADDITIONAL_FIELDS` | `additional_fields` | Comma-separated model columns copied into every revision. |
///
/// The `model` key of the PHP package has no counterpart: the revision model is [`Revision`](crate::Revision).
#[derive(Debug, Clone, Section)]
pub struct RevisionableConfig {
    /// Turn revision history off for the whole application.
    #[env("REVISIONABLE_ENABLED", default = true)]
    pub enabled: bool,
    /// Columns of the revised model that are copied into the revision when the model has the column. Add the same
    /// columns, nullable, to the `revisions` table with your own migration.
    #[env("REVISIONABLE_ADDITIONAL_FIELDS", separator = ",")]
    pub additional_fields: Vec<String>,
}

impl RevisionableConfig {
    /// The section of the running application, or the defaults when the provider is not registered.
    ///
    /// Call it inside the application (a handler, a job, a test with an `Application`).
    #[must_use]
    pub fn current() -> Self {
        ::laravel::config()
            .get::<Self>()
            .map(|config| Self {
                enabled: config.enabled,
                additional_fields: config
                    .additional_fields
                    .iter()
                    .map(|field| field.trim().to_owned())
                    .filter(|field| !field.is_empty())
                    .collect(),
            })
            .unwrap_or_default()
    }
}
