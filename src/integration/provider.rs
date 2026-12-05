use ::laravel::config::{Config, Env};
use ::laravel::container::Registrar;
use ::laravel::foundation::ServiceProvider;

/// Registers the `revisionable` config section and the package's migration (`revisions`).
///
/// ```ignore
/// Application::configure()
///     .with_providers(|providers| {
///         providers.add(laravel_revisionable::RevisionableServiceProvider);
///     })
///     .with_events(|events, _| {
///         laravel_revisionable::listen::<Post>(events);
///     })
/// ```
///
/// Then run `laravel migrate`. Models are tracked by [`listen`](crate::listen), because Laravel Rust has no model
/// traits to boot: register each model that implements [`Revisionable`](crate::Revisionable) once.
#[derive(Debug, Clone, Copy, Default)]
pub struct RevisionableServiceProvider;

::laravel::db::migrations!(fn migrations = "database/migrations");

impl ServiceProvider for RevisionableServiceProvider {
    fn config(&self, config: &mut Config, env: &Env) {
        config.discover(env!("CARGO_CRATE_NAME"), env);
    }

    fn register(&self, app: &mut Registrar) {
        app.migrations().add(migrations());
    }
}
