use std::future::Future;

const CONTEXT_KEY: &str = "revisionable_user_id";

tokio::task_local! {
    static USER: Option<i64>;
}

/// The key under which [`RecordRevisionUser`](crate::RecordRevisionUser) stores the user id in the request context.
pub(crate) const fn context_key() -> &'static str {
    CONTEXT_KEY
}

/// The id of the user who is making the change, or `None`.
///
/// The PHP package asks the auth facade of the moment. A Laravel Rust model event has no request, so the id comes
/// from one of two places, in this order:
///
/// 1. [`with_user`], for jobs, commands and tests.
/// 2. The request context, filled by the [`RecordRevisionUser`](crate::RecordRevisionUser) middleware.
///
/// Without either, revisions are stored without a user, like a PHP change made while nobody is logged in.
#[must_use]
pub fn current_user_id() -> Option<i64> {
    if let Ok(user) = USER.try_with(|user| *user) {
        return user;
    }

    ::laravel::context::Context::current()?;

    ::laravel::context::get::<i64>(CONTEXT_KEY)
}

/// Run `future` with `user_id` as the user of every revision it stores. `None` stores them without a user.
///
/// ```ignore
/// laravel_revisionable::with_user(Some(admin.id), async {
///     update!(post { title: "New title" }).await
/// })
/// .await?;
/// ```
pub fn with_user<F: Future>(user_id: Option<i64>, future: F) -> impl Future<Output = F::Output> {
    USER.scope(user_id, future)
}
