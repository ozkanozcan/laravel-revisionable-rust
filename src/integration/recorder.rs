use std::collections::BTreeMap;
use std::future::Future;

use ::laravel::db::{self, Values, col};
use ::laravel::event::{Dispatcher, Event, dispatch};
use ::laravel::model::{Changes, Created, Deleted, Model, Updated};

use crate::integration::config::RevisionableConfig;
use crate::integration::convert::text;
use crate::integration::events::{RevisionCreated, RevisionDeleted, RevisionsSaved};
use crate::integration::models::Revision;
use crate::integration::revisionable::{Revisionable, integer_key};
use crate::integration::user::current_user_id;
use crate::{FieldChange, NewRevision};

tokio::task_local! {
    static SILENCED: ();
}

/// Run `future` without storing revisions, such as a bulk import or a seeder.
///
/// Work that `future` spawns with `tokio::spawn` still stores revisions.
pub fn without_revisions<F: Future>(future: F) -> impl Future<Output = F::Output> {
    SILENCED.scope((), future)
}

fn silenced() -> bool {
    SILENCED.try_with(|()| ()).is_ok()
}

/// Register the listeners that store the revisions of model `M`: updates always, creations and deletions when the
/// model's [`RevisionOptions`](crate::RevisionOptions) turn them on.
///
/// Call it once per model, when the application is built:
///
/// ```ignore
/// Application::configure().with_events(|events, _| {
///     laravel_revisionable::listen::<Article>(events);
///     laravel_revisionable::listen::<Comment>(events);
/// })
/// ```
///
/// The listeners run after the model's write (and after the transaction commits when the write is in one), so a
/// failed write stores no revision. Writes through a query (`Article::query().update(..)`) and
/// [`model::without_events`](::laravel::model::without_events) dispatch no model events and store no revisions.
pub fn listen<M: Revisionable>(events: &mut Dispatcher) {
    events.listen(on_updated::<M>);
    events.listen(on_created::<M>);
    events.listen(on_deleted::<M>);
}

async fn on_updated<M: Revisionable>(event: Event<Updated<M>>) -> ::laravel::Result<()> {
    record_update(&event.model, &event.changes).await.map(|_| ())
}

async fn on_created<M: Revisionable>(event: Event<Created<M>>) -> ::laravel::Result<()> {
    record_created(&event.model).await.map(|_| ())
}

async fn on_deleted<M: Revisionable>(event: Event<Deleted<M>>) -> ::laravel::Result<()> {
    record_deleted(&event.model).await.map(|_| ())
}

const RESERVED: [&str; 8] = [
    "id",
    "revisionable_type",
    "revisionable_id",
    "user_id",
    "key",
    "old_value",
    "new_value",
    "created_at",
];

/// The configured `additional_fields` the model has, read from `model` (or from the old value when the update
/// changed the column, like the PHP package reads the original attributes).
fn additional<M: Model>(
    config: &RevisionableConfig,
    model: &M,
    changes: Option<&Changes<M>>,
) -> BTreeMap<String, Option<String>> {
    let mut found = BTreeMap::new();

    for name in &config.additional_fields {
        if RESERVED.contains(&name.as_str()) || name == "updated_at" {
            continue;
        }

        let Some(field) = M::META.columns.iter().find(|field| field.name == name) else {
            continue;
        };
        let changed = changes.and_then(|changes| changes.iter().find(|change| change.column == name));
        let value = match changed {
            Some(change) => text(&change.old),
            None => text(&(field.value)(model)),
        };

        found.insert(name.clone(), value);
    }

    found
}

fn created_at<M: Model>(model: &M) -> (String, Option<String>) {
    let name = M::META.created_at.map_or("created_at", |stamp| stamp.name);
    let value = M::META
        .columns
        .iter()
        .find(|field| field.name == name)
        .and_then(|field| text(&(field.value)(model)));

    (name.to_owned(), value)
}

async fn insert<M: Model>(model: &M, revisions: &[NewRevision]) -> ::laravel::Result<()> {
    let id = integer_key(model)?;
    let now = ::laravel::now();
    let rows: Vec<Values> = revisions
        .iter()
        .map(|revision| {
            let mut row = Values::new()
                .set("revisionable_type", M::META.morph)
                .set("revisionable_id", id)
                .set("user_id", revision.user_id)
                .set("key", revision.key.as_str())
                .set("old_value", revision.old_value.clone())
                .set("new_value", revision.new_value.clone())
                .set("created_at", now.clone())
                .set("updated_at", now.clone());

            for (column, value) in &revision.additional {
                row = row.set(column, value.clone());
            }

            row
        })
        .collect();

    db::table(Revision::META.table).insert(rows).await?;

    Ok(())
}

async fn count<M: Model>(id: i64) -> ::laravel::Result<usize> {
    let total = Revision::query()
        .filter(Revision::revisionable_type.eq(M::META.morph.to_owned()))
        .filter(Revision::revisionable_id.eq(id))
        .count()
        .await?;

    Ok(usize::try_from(total).unwrap_or(usize::MAX))
}

/// Delete the `count` oldest revisions of one model.
async fn prune<M: Model>(id: i64, count: usize) -> ::laravel::Result<()> {
    let ids: Vec<i64> = db::table(Revision::META.table)
        .filter(col("revisionable_type").eq(M::META.morph.to_owned()))
        .filter(col("revisionable_id").eq(id))
        .order_by(col("id"))
        .limit(u64::try_from(count).unwrap_or(u64::MAX))
        .pluck("id")
        .await?;

    if !ids.is_empty() {
        db::table(Revision::META.table)
            .filter(col("id").is_in(ids))
            .delete()
            .await?;
    }

    Ok(())
}

/// Store the revisions of an update, as the listener of [`listen`] does. Returns the stored revisions.
///
/// Call it yourself for a write that dispatches no model event, with the `Changes` the update produced.
///
/// # Errors
///
/// A database error, or [`Error::UnsupportedKey`](crate::Error::UnsupportedKey) for a model whose key is not an
/// integer.
pub async fn record_update<M: Revisionable>(model: &M, changes: &Changes<M>) -> ::laravel::Result<Vec<NewRevision>> {
    let config = RevisionableConfig::current();
    let options = M::revision_options();

    if !config.enabled || !options.enabled || silenced() {
        return Ok(Vec::new());
    }

    let updated_at = M::META.updated_at.map(|stamp| stamp.name);
    let field_changes: Vec<FieldChange> = changes
        .iter()
        .filter(|change| Some(change.column) != updated_at || options.keep.iter().any(|kept| kept == change.column))
        .map(|change| FieldChange {
            key: change.column.to_owned(),
            old: text(&change.old),
            new: text(&change.new),
        })
        .collect();

    if field_changes.is_empty() {
        return Ok(Vec::new());
    }

    let id = integer_key(model)?;
    let existing = if options.needs_history_count() {
        count::<M>(id).await?
    } else {
        0
    };
    let plan = options.plan_update(
        &field_changes,
        existing,
        current_user_id(),
        &additional(&config, model, Some(changes)),
    );

    if plan.revisions.is_empty() {
        return Ok(Vec::new());
    }

    if plan.prune > 0 {
        prune::<M>(id, plan.prune).await?;
    }

    insert(model, &plan.revisions).await?;
    dispatch(RevisionsSaved {
        model: model.clone(),
        revisions: plan.revisions.clone(),
    })
    .await?;

    Ok(plan.revisions)
}

/// Store the revision of a creation, as the listener of [`listen`] does, when the model's options turn creations on.
///
/// # Errors
///
/// A database error, or [`Error::UnsupportedKey`](crate::Error::UnsupportedKey) for a model whose key is not an
/// integer.
pub async fn record_created<M: Revisionable>(model: &M) -> ::laravel::Result<Option<NewRevision>> {
    let config = RevisionableConfig::current();
    let options = M::revision_options();

    if !config.enabled || silenced() {
        return Ok(None);
    }

    let (key, created) = created_at(model);
    let Some(revision) = options.plan_created(&key, created, current_user_id(), &additional(&config, model, None))
    else {
        return Ok(None);
    };

    insert(model, std::slice::from_ref(&revision)).await?;
    dispatch(RevisionCreated {
        model: model.clone(),
        revision: revision.clone(),
    })
    .await?;

    Ok(Some(revision))
}

/// Store the revision of a deletion, as the listener of [`listen`] does, when the model's options turn force deletes
/// on: the `created_at` column from the creation time to nothing.
///
/// Laravel Rust has no soft-delete trait, so a soft delete is an update of the model's `deleted_at` column and is
/// stored by [`record_update`] like any other change (add `deleted_at` to `dont_keep` to ignore it, as in PHP).
///
/// # Errors
///
/// A database error, or [`Error::UnsupportedKey`](crate::Error::UnsupportedKey) for a model whose key is not an
/// integer.
pub async fn record_deleted<M: Revisionable>(model: &M) -> ::laravel::Result<Option<NewRevision>> {
    let config = RevisionableConfig::current();
    let options = M::revision_options();

    if !config.enabled || silenced() {
        return Ok(None);
    }

    let (key, created) = created_at(model);
    let Some(revision) =
        options.plan_force_deleted(&key, created, current_user_id(), &additional(&config, model, None))
    else {
        return Ok(None);
    };

    insert(model, std::slice::from_ref(&revision)).await?;
    dispatch(RevisionDeleted {
        model: model.clone(),
        revision: revision.clone(),
    })
    .await?;

    Ok(Some(revision))
}
