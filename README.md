# laravel-revisionable

> Part of **OzSuite**, open-source packages for Laravel Rust by Özkan Özcan. A community package, not an official Laravel package. See [all OzSuite packages](https://github.com/ozkanozcan/laravel-rust-packages).

The Laravel Rust counterpart of [venturecraft/revisionable](https://github.com/VentureCraft/revisionable) (created by
Chris Duell and Venture Craft, MIT licensed): keep a revision history of your models without thinking, and show it as

- Chris changed title from 'Something' to 'Something else'
- Chris changed category from 'News' to 'Breaking news'

Every changed column becomes one row in a `revisions` table with the old and new value and the user who made the
change. The same option names, table layout and formatter syntax as the PHP package, so PHP users feel at home. The
core (what to store, limits, formatters, display names) works without the framework.

> **Beta notice.** Laravel Rust (`laravel-rust` 0.3.x to 0.5.x) is in beta and its API may change before 1.0. All framework
> code lives in the `integration` module behind the `laravel` feature, so a framework change only touches that layer.

## Installation

```shell
cargo add laravel-revisionable
```

Use only the core, without Laravel Rust:

```shell
cargo add laravel-revisionable --no-default-features
```

Register the provider (config section and the `revisions` migration) and run the migration:

```rust,ignore
Application::configure()
    .with_providers(|providers| {
        providers.add(laravel_revisionable::RevisionableServiceProvider);
    })
    .with_events(|events, _| {
        laravel_revisionable::listen::<Article>(events);
    })
```

```shell
laravel migrate
```

## Usage

Implement `Revisionable` for the model (it replaces `use RevisionableTrait`) and register it once with `listen`:

```rust,ignore
#[model]
pub struct Article {
    pub id: i64,
    pub title: String,
    pub category_id: Option<i64>,
    pub public: bool,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
}

impl Revisionable for Article {
    fn revision_options() -> RevisionOptions {
        RevisionOptions::new()
            .dont_keep(["views"])
            .creations_enabled(true)
            .history_limit(500)
            .cleanup(true)
            .formatted_field("public", "boolean:No|Yes")
    }

    fn identifiable_name(&self) -> String {
        self.title.clone()
    }

    fn related() -> Vec<Related> {
        vec![Related::model::<Category>("category_id", Category::query)]
    }
}
```

From then on, `create!`, `update!`, `save` and `delete` of an `Article` store revisions. Read and show the history:

```rust,ignore
for revision in article.revision_history()?.order_by("id").get().await? {
    println!(
        "{} changed {} from {} to {}",
        revision.user_responsible(User::query()).await?.map_or("someone".into(), |user| user.name),
        revision.field_name::<Article>(),
        revision.display_old_value::<Article>().await.unwrap_or_default(),
        revision.display_new_value::<Article>().await.unwrap_or_default(),
    );
}
```

### Options

| PHP property | `RevisionOptions` | Default |
| --- | --- | --- |
| `$revisionEnabled` | `enabled(bool)` | `true` |
| `$revisionCreationsEnabled` | `creations_enabled(bool)` | `false` |
| `$revisionForceDeleteEnabled` | `force_delete_enabled(bool)` | `false` |
| `$keepRevisionOf` | `keep([..])` (wins over `dont_keep`) | all columns |
| `$dontKeepRevisionOf` | `dont_keep([..])` | none |
| `$historyLimit` | `history_limit(n)` | unlimited |
| `$revisionCleanup` | `cleanup(bool)` (delete the oldest instead of stopping) | `false` |
| `$revisionFormattedFields` | `formatted_field(column, format)` | none |
| `$revisionFormattedFieldNames` | `formatted_field_name(column, name)` | none |
| `$revisionNullString` | `null_string(text)` | `nothing` |
| `$revisionUnknownString` | `unknown_string(text)` | `unknown` |
| `disableRevisionField()` | `disable_field(column)` | |

`updated_at` is never stored (unless listed in `keep`). A creation is stored as the `created_at` column changing from
nothing to the creation time, a delete (with `force_delete_enabled`) as `created_at` changing to nothing.

### Formatters

`formatted_field(column, "method:argument")`, the PHP syntax:

| Format | Example | Result |
| --- | --- | --- |
| `string:<fmt>` | `string:<strong>%s</strong>` | the value in the template |
| `boolean:<no>\|<yes>` | `boolean:No\|Yes` | `1` is `Yes`, `0` and empty are `No` |
| `options:<v>.<label>\|..` | `options:search.On the search\|network.In networks` | label by value, `undefined` if unknown |
| `datetime:<php format>` | `datetime:m/d/Y g:i A` | `12/03/2026 2:05 PM` |
| `isEmpty:<empty>\|<set>` | `isEmpty:Nothing\|%s` | first label for `NULL` and empty |

Foreign keys (`plan_id`) show the related row's `identifiable_name` through `Related` (`null_string` for an empty
value, `unknown_string` for a deleted row), and the field name `plan`. `revision_accessor` is the counterpart of an
Eloquent accessor.

### Who made the change

A Laravel Rust model event has no request, so the user comes from `with_user` (jobs, commands, tests) or from the
request context that the `RecordRevisionUser::<User>::new()` middleware fills from the logged-in user:

```rust,ignore
route.put("/articles/{article}", update_article).middleware(RecordRevisionUser::<User>::new());

laravel_revisionable::with_user(Some(admin.id), async { update!(article { title: "New" }).await }).await?;
```

`without_revisions(async { .. })` skips revisions for a block (imports, seeders).

### Events

`RevisionsSaved<M>` (after an update), `RevisionCreated<M>` and `RevisionDeleted<M>` are the counterparts of
`revisionable.saved`, `revisionable.created` and `revisionable.deleted`:

```rust,ignore
events.listen(async |event: Event<RevisionsSaved<Article>>| {
    tracing::info!(count = event.revisions.len(), "article changed");
});
```

### Environment

| Variable | PHP key | Default | Meaning |
| --- | --- | --- | --- |
| `REVISIONABLE_ENABLED` | | `true` | Turn revisions off for the whole application. |
| `REVISIONABLE_ADDITIONAL_FIELDS` | `additional_fields` | none | Comma-separated model columns copied into each revision. Add them, nullable, to `revisions` with your own migration. |

## Plain Rust

```rust
use std::collections::BTreeMap;
use laravel_revisionable::{FieldChange, RevisionOptions};

let options = RevisionOptions::new().history_limit(3).cleanup(true);
let plan = options.plan_update(&[FieldChange::new("title", Some("A"), Some("B"))], 3, Some(7), &BTreeMap::new());

assert_eq!(plan.revisions.len(), 1);
assert_eq!(plan.prune, 1); // delete the oldest revision first
```

## Differences from the PHP package

- Models are registered with `listen::<Model>(events)` instead of a trait that boots itself. Revisions are stored by
  the listeners of the framework's `Created`, `Updated` and `Deleted` model events, so writes that dispatch no model
  events (query writes such as `Article::query().update(..)`, `model::without_events`) store no revisions.
- There is no ambient `Auth` facade: see "Who made the change". Sentry, Sentinel, Backpack and SleepingOwl lookups do
  not exist.
- Soft deletes are not a framework feature: a soft delete is an update of your `deleted_at` column and is stored (or
  ignored with `dont_keep`) like any other update.
- Keys must be integers (the `revisionable_id` column is an unsigned big integer, as in PHP). A model with a UUID key
  reports an error.
- `revisionable_type` holds the model's morph name (`article`), not a class name.
- Related names are declared in `Revisionable::related`, because Rust cannot call a relation method by name.
- The `model` config key (a custom revision class) has no counterpart.

## Coverage of venturecraft/revisionable

| Feature | Status |
| --- | --- |
| `revisions` table migration and config | done |
| Revision on update, only changed columns | done |
| `keepRevisionOf` / `dontKeepRevisionOf` with precedence | done |
| `revisionEnabled` | done |
| `revisionCreationsEnabled` | done |
| `revisionForceDeleteEnabled` | done |
| `historyLimit` and `revisionCleanup` | done |
| JSON key-order normalization | done |
| `additional_fields` config | done |
| User id of the change | done (`with_user`, `RecordRevisionUser`; no Sentry, Sentinel, Backpack lookup) |
| `identifiableName`, null and unknown strings | done |
| Field formatters (string, boolean, options, datetime, isEmpty) | done |
| Formatted field names, `fieldName()` | done |
| `oldValue()` / `newValue()`, accessors, related names | done |
| `revisionHistory`, `classRevisionHistory` | done |
| `userResponsible()`, `historyOf()` | done |
| `revisionable.saved`, `.created`, `.deleted` events | done |
| `disableRevisionField()` | done |
| Publishing config and migrations (`vendor:publish`) | not applicable (the provider registers the migration and reads the environment) |
| Legacy `Revisionable` base class, Laravel 4 migrate, Ardent | not applicable |
| Soft delete revision (`postDelete`) | not applicable (an update of `deleted_at` is stored as an update) |

About 90% of the package's features, including its Laravel integration, are covered.

## Feature flags

| Feature | Default | Meaning |
| --- | --- | --- |
| `laravel` | on | The Laravel Rust integration. Needs a database backend. |
| `sqlite` | on | SQLite backend. |
| `postgres` | off | PostgreSQL backend: `default-features = false, features = ["laravel", "postgres"]`. |
| `mysql` | off | MySQL backend. |

## Testing

```shell
cargo test
cargo test --no-default-features
```

The core is covered by pure unit tests. The integration runs against the framework's in-memory SQLite; no external
service is used.

## OzSuite packages

OzSuite is a family of open-source packages for Laravel Rust, maintained by Özkan Özcan. The full, up-to-date list lives at [ozkanozcan/laravel-rust-packages](https://github.com/ozkanozcan/laravel-rust-packages).

## Support and custom work

This package is built and maintained by [Özkan Özcan](https://ozkanozcan.com). See it running in the
[live demo](https://rustdemo.ozkanozcan.com).

Need a fix sooner, a custom feature, a port of another Laravel package, or a project moved to Laravel Rust?
[Hire me](https://ozkanozcan.com/laravel-rust/?utm_source=github&utm_medium=readme&utm_campaign=laravel-revisionable-rust): I reply within one working day.

## License

MIT. See [LICENSE](LICENSE). The API mirrors `venturecraft/revisionable` (MIT, Copyright (c) 2014 Davis Peixoto); its
notice is in [NOTICE](NOTICE).
