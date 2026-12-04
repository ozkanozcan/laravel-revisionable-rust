use ::laravel::db::Builder;
use ::laravel::model::{ComparableTo, Model};

use crate::integration::models::Revision;
use crate::integration::revisionable::Revisionable;
use crate::{RelatedValue, display_value, field_name, is_related_key};

impl Revision {
    /// Whether the changed column is a foreign key (ends with `_id`).
    #[must_use]
    pub fn is_related(&self) -> bool {
        is_related_key(&self.key)
    }

    /// The name to show for the changed column of a revision of model `M`: its
    /// [`formatted_field_name`](crate::RevisionOptions::formatted_field_name), else the column without `_id`.
    ///
    /// ```ignore
    /// for revision in article.revision_history()?.get().await? {
    ///     println!("{} changed", revision.field_name::<Article>());
    /// }
    /// ```
    #[must_use]
    pub fn field_name<M: Revisionable>(&self) -> String {
        field_name(&self.key, &M::revision_options())
    }

    /// The value before, ready to show: a foreign key shows the related row's name, a formatted column its
    /// formatter's output.
    pub async fn display_old_value<M: Revisionable>(&self) -> Option<String> {
        self.value::<M>(self.old_value.as_deref()).await
    }

    /// The value after, ready to show. See [`display_old_value`](Self::display_old_value).
    pub async fn display_new_value<M: Revisionable>(&self) -> Option<String> {
        self.value::<M>(self.new_value.as_deref()).await
    }

    async fn value<M: Revisionable>(&self, raw: Option<&str>) -> Option<String> {
        let options = M::revision_options();
        let related = self.related_value::<M>(raw).await;
        let accessor = M::revision_accessor(&self.key, raw);

        display_value(&self.key, raw, &options, &related, accessor.as_deref())
    }

    async fn related_value<M: Revisionable>(&self, raw: Option<&str>) -> RelatedValue {
        if !self.is_related() {
            return RelatedValue::NotRelated;
        }

        let Some(relation) = M::related().into_iter().find(|relation| relation.column == self.key) else {
            return RelatedValue::NotRelated;
        };

        let Some(id) = raw.filter(|id| !id.is_empty()) else {
            return RelatedValue::Empty;
        };

        match (relation.find)(id.to_owned()).await {
            Ok(Some(name)) => RelatedValue::Named(name),
            Ok(None) => RelatedValue::Missing,
            Err(error) => {
                tracing::debug!(column = %self.key, %error, "revisionable: the related row could not be loaded");

                RelatedValue::NotRelated
            }
        }
    }

    /// The user who made the change (the PHP package's `userResponsible`), loaded from `users`, normally
    /// `User::query()`. `None` when the change had no user or the user is gone.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn user_responsible<U: Model>(&self, users: Builder<U>) -> ::laravel::Result<Option<U>>
    where
        i64: ComparableTo<U::Key>,
    {
        match self.user_id {
            Some(id) => users.find(id).await,
            None => Ok(None),
        }
    }

    /// The model this revision belongs to (the PHP package's `historyOf`), loaded from `query`, normally
    /// `M::query()`. `None` when the revision belongs to another model type or the row is gone.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn history_of<M: Revisionable>(&self, query: Builder<M>) -> ::laravel::Result<Option<M>>
    where
        i64: ComparableTo<M::Key>,
    {
        if self.revisionable_type != M::META.morph {
            return Ok(None);
        }

        query.find(self.revisionable_id).await
    }
}
