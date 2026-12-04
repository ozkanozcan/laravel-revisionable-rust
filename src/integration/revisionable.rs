use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use ::laravel::db::Builder;
use ::laravel::model::{ComparableTo, Model};
use serde_json::Value;

use crate::integration::models::Revision;
use crate::{Error, RevisionOptions};

type FindName = dyn Fn(String) -> Pin<Box<dyn Future<Output = ::laravel::Result<Option<String>>> + Send>> + Send + Sync;

/// How a foreign key column of a model is turned into a name in the history: `plan_id` changed from `3` to `1`
/// becomes `plan changed from bronze to gold`.
///
/// The PHP package finds the related model by calling the relation method named after the column. Rust has no
/// such reflection, so a model lists its relations in [`Revisionable::related`].
///
/// ```ignore
/// fn related() -> Vec<Related> {
///     vec![Related::model::<Plan>("plan_id", Plan::query)]
/// }
/// ```
#[derive(Clone)]
pub struct Related {
    pub(crate) column: String,
    pub(crate) find: Arc<FindName>,
}

impl std::fmt::Debug for Related {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("Related").field("column", &self.column).finish()
    }
}

impl Related {
    /// A relation of `column` whose `find` returns the name to show for a stored value, or `None` when the related
    /// row is gone. An error falls back to showing the stored value, like the PHP package.
    pub fn new<F, Fut>(column: impl Into<String>, find: F) -> Self
    where
        F: Fn(String) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = ::laravel::Result<Option<String>>> + Send + 'static,
    {
        Self {
            column: column.into(),
            find: Arc::new(move |id| Box::pin(find(id))),
        }
    }

    /// A relation to the model `R`, found by key through `query` (normally `R::query`) and shown with
    /// [`Revisionable::identifiable_name`].
    pub fn model<R: Revisionable>(column: impl Into<String>, query: fn() -> Builder<R>) -> Self
    where
        R::Key: ComparableTo<R::Key>,
    {
        Self::new(column, move |id| async move {
            let Some(key) = parse_key::<R::Key>(&id) else {
                return Ok(None);
            };

            Ok(query().find(key).await?.map(|row| row.identifiable_name()))
        })
    }
}

fn parse_key<K: serde::de::DeserializeOwned>(text: &str) -> Option<K> {
    if let Ok(number) = text.parse::<i64>()
        && let Ok(key) = serde_json::from_value(Value::from(number))
    {
        return Some(key);
    }

    serde_json::from_value(Value::String(text.to_owned())).ok()
}

/// A model whose changes are stored as revisions.
///
/// Implement it next to the model (it replaces `use RevisionableTrait`), then register the model once with
/// [`listen`](crate::listen):
///
/// ```ignore
/// #[model]
/// pub struct Article {
///     pub id: i64,
///     pub title: String,
///     pub category_id: Option<i64>,
///     pub public: bool,
///     pub created_at: Option<Timestamp>,
///     pub updated_at: Option<Timestamp>,
/// }
///
/// impl Revisionable for Article {
///     fn revision_options() -> RevisionOptions {
///         RevisionOptions::new()
///             .dont_keep(["category_id"])
///             .creations_enabled(true)
///             .history_limit(500)
///             .formatted_field("public", "boolean:No|Yes")
///     }
///
///     fn identifiable_name(&self) -> String {
///         self.title.clone()
///     }
///
///     fn related() -> Vec<Related> {
///         vec![Related::model::<Category>("category_id", Category::query)]
///     }
/// }
/// ```
///
/// Every method has a default, so `impl Revisionable for Article {}` tracks every changed column.
pub trait Revisionable: Model {
    /// The switches of this model, see [`RevisionOptions`]. Default: everything tracked, no creations, no limit.
    #[must_use]
    fn revision_options() -> RevisionOptions {
        RevisionOptions::default()
    }

    /// The name shown for this model when another model's foreign key points at it. Default: the key.
    #[must_use]
    fn identifiable_name(&self) -> String {
        Self::META.key.get(self).to_string()
    }

    /// The foreign key columns of this model that the history shows as names, see [`Related`]. Default none.
    #[must_use]
    fn related() -> Vec<Related> {
        Vec::new()
    }

    /// The counterpart of an Eloquent accessor (`getTitleAttribute`): the text to show for a stored value of
    /// `column`, or `None` to show the stored value. Default `None`.
    #[must_use]
    fn revision_accessor(_column: &str, _value: Option<&str>) -> Option<String> {
        None
    }

    /// The revisions of this model, as a query: `article.revision_history()?.get().await?` (the PHP package's
    /// `$article->revisionHistory`). Add `.order_by(..)`, `.limit(..)` or `.filter(..)` as needed.
    ///
    /// # Errors
    ///
    /// [`Error::UnsupportedKey`] when the key is not an integer.
    fn revision_history(&self) -> ::laravel::Result<Builder<Revision>> {
        let key = integer_key::<Self>(self)?;

        Ok(Revision::query()
            .filter(Revision::revisionable_type.eq(Self::META.morph.to_owned()))
            .filter(Revision::revisionable_id.eq(key)))
    }

    /// The latest `limit` revisions made to any model of this type (the PHP package's `classRevisionHistory`),
    /// newest first by `updated_at`. Use `.oldest(..)`-style ordering on the result to change it.
    fn class_revision_history(limit: u64) -> Builder<Revision> {
        Revision::query()
            .filter(Revision::revisionable_type.eq(Self::META.morph.to_owned()))
            .latest(Revision::updated_at)
            .limit(limit)
    }
}

/// The model's key as the integer the `revisionable_id` column holds.
pub(crate) fn integer_key<M: Model>(model: &M) -> Result<i64, Error> {
    let key = M::META.key.get(model).to_string();

    key.parse().map_err(|_| Error::UnsupportedKey(key))
}
