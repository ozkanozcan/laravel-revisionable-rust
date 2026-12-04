use std::marker::PhantomData;

use ::laravel::auth::Authenticatable;
use ::laravel::http::{Middleware, Next, Request, Response};

use crate::integration::user::context_key;

/// Middleware that puts the authenticated user's id in the request context, so revisions stored while the request
/// runs name the user ([`current_user_id`](crate::current_user_id) reads it). `U` is the application's user type,
/// the one the session guard is registered for.
///
/// ```ignore
/// routing.web(|route| {
///     route
///         .put("/posts/{post}", update_post)
///         .middleware(RecordRevisionUser::<User>::new());
/// });
/// ```
///
/// A guest, a request no guard authenticates for `U`, or a user id that is not an integer leaves the revisions
/// without a user, like the PHP package's `try`/`catch` around `Auth::check()`.
pub struct RecordRevisionUser<U>(PhantomData<fn() -> U>);

impl<U> RecordRevisionUser<U> {
    /// The middleware for the user type `U`.
    #[must_use]
    pub const fn new() -> Self {
        Self(PhantomData)
    }
}

impl<U> Default for RecordRevisionUser<U> {
    fn default() -> Self {
        Self::new()
    }
}

impl<U> Clone for RecordRevisionUser<U> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<U> Copy for RecordRevisionUser<U> {}

impl<U> std::fmt::Debug for RecordRevisionUser<U> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("RecordRevisionUser")
    }
}

impl<U: Authenticatable> Middleware for RecordRevisionUser<U> {
    async fn handle(&self, request: Request, next: Next) -> ::laravel::Result<Response> {
        if let Ok(Some(user)) = request.user::<U>().await
            && let Ok(id) = serde_json::to_value(user.auth_id())
        {
            let id = id.as_i64().or_else(|| id.as_str().and_then(|text| text.parse().ok()));

            if let Some(id) = id {
                ::laravel::context::add(context_key(), id);
            }
        }

        Ok(next.run(request).await)
    }
}
