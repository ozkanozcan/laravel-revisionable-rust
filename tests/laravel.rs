//! The Laravel Rust integration against the framework's in-memory SQLite: the migration, the listeners, limits,
//! creations and deletions, additional fields, the user, events and the history accessors.
#![cfg(feature = "laravel")]

use std::sync::atomic::{AtomicUsize, Ordering};

use laravel::config::database::ConnectionConfig;
use laravel::db;
use laravel::event::Event;
use laravel::foundation::ApplicationBuilder;
use laravel::model::{create, model, update};
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use laravel_revisionable::{
    Related, Revision, RevisionCreated, RevisionDeleted, RevisionOptions, Revisionable, RevisionableConfig,
    RevisionableServiceProvider, RevisionsSaved, current_user_id, listen, with_user, without_revisions,
};

// ---- models -------------------------------------------------------------------------------------------------

#[model]
pub struct Category {
    pub id: i64,
    pub name: String,
}

impl Revisionable for Category {
    fn identifiable_name(&self) -> String {
        self.name.clone()
    }
}

/// Defaults, plus formatted fields, a related column and an accessor.
#[model]
pub struct Article {
    pub id: i64,
    pub title: String,
    pub body: Option<String>,
    pub category_id: Option<i64>,
    #[default]
    pub public: bool,
    #[default]
    pub views: i64,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
}

impl Revisionable for Article {
    fn revision_options() -> RevisionOptions {
        RevisionOptions::new()
            .dont_keep(["views"])
            .formatted_field("public", "boolean:No|Yes")
            .formatted_field("title", "string:<b>%s</b>")
            .formatted_field_name("body", "Text")
            .null_string("no category")
            .unknown_string("deleted category")
    }

    fn related() -> Vec<Related> {
        vec![Related::model::<Category>("category_id", Category::query)]
    }

    fn revision_accessor(column: &str, value: Option<&str>) -> Option<String> {
        (column == "body").then(|| value.unwrap_or_default().to_uppercase())
    }
}

/// Only `title` is kept; creations and force deletes are stored.
#[model]
pub struct Page {
    pub id: i64,
    pub title: String,
    pub body: String,
    pub account_id: Option<i64>,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
}

impl Revisionable for Page {
    fn revision_options() -> RevisionOptions {
        RevisionOptions::new()
            .keep(["title", "account_id"])
            .creations_enabled(true)
            .force_delete_enabled(true)
    }
}

/// At most three revisions, then it stops recording.
#[model]
pub struct Capped {
    pub id: i64,
    pub name: String,
}

impl Revisionable for Capped {
    fn revision_options() -> RevisionOptions {
        RevisionOptions::new().history_limit(3)
    }
}

/// At most three revisions, the oldest ones are deleted.
#[model]
pub struct Rolling {
    pub id: i64,
    pub name: String,
}

impl Revisionable for Rolling {
    fn revision_options() -> RevisionOptions {
        RevisionOptions::new().history_limit(3).cleanup(true)
    }
}

/// Revisions turned off.
#[model]
pub struct Quiet {
    pub id: i64,
    pub name: String,
}

impl Revisionable for Quiet {
    fn revision_options() -> RevisionOptions {
        RevisionOptions::new().enabled(false)
    }
}

/// A model whose key is not an integer cannot be revised.
#[model]
pub struct Token {
    pub id: laravel::str::Uuid,
    pub label: String,
}

impl Revisionable for Token {}

// ---- setup --------------------------------------------------------------------------------------------------

fn configure() -> ApplicationBuilder {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_providers(|providers| {
            providers.add(RevisionableServiceProvider);
        })
        .with_events(|events, _| {
            listen::<Category>(events);
            listen::<Article>(events);
            listen::<Page>(events);
            listen::<Capped>(events);
            listen::<Rolling>(events);
            listen::<Quiet>(events);
            listen::<Token>(events);
        })
        .with_config(|config, _| {
            let mut connection = ConnectionConfig::new("sqlite::memory:");
            connection.max_connections = 1;
            config.database.default = "app".into();
            config.database.add_connection("app", connection);
        })
}

async fn create_tables() -> laravel::Result<()> {
    let connection = db::default_connection()?;

    connection
        .schema()
        .create("categories", |table| {
            table.id();
            table.string("name");
        })
        .await?;
    connection
        .schema()
        .create("articles", |table| {
            table.id();
            table.string("title");
            table.text("body").nullable();
            table.big_integer("category_id").nullable();
            table.boolean("public").default(false);
            table.big_integer("views").default(0);
            table.timestamps();
        })
        .await?;
    connection
        .schema()
        .create("pages", |table| {
            table.id();
            table.string("title");
            table.string("body");
            table.big_integer("account_id").nullable();
            table.timestamps();
        })
        .await?;

    for name in ["cappeds", "rollings", "quiets"] {
        connection
            .schema()
            .create(name, |table| {
                table.id();
                table.string("name");
            })
            .await?;
    }

    connection
        .schema()
        .create("tokens", |table| {
            table.uuid("id").primary();
            table.string("label");
        })
        .await?;

    Ok(())
}

async fn app() -> Application {
    let app = configure().create();

    app.command("migrate").await.assert_successful();
    app.scope(async || create_tables().await).await.unwrap();

    app
}

async fn revisions_of<M: Revisionable>(model: &M) -> Vec<Revision> {
    model.revision_history().unwrap().order_by("id").get().await.unwrap()
}

fn pairs(revisions: &[Revision]) -> Vec<(&str, Option<&str>, Option<&str>)> {
    revisions
        .iter()
        .map(|revision| {
            (
                revision.key.as_str(),
                revision.old_value.as_deref(),
                revision.new_value.as_deref(),
            )
        })
        .collect()
}

// ---- migration, config and provider -------------------------------------------------------------------------

#[laravel::test]
async fn the_migration_creates_the_revisions_table() {
    let app = app().await;

    app.scope(async || {
        let columns: Vec<String> = db::table("revisions").pluck("key").await?;

        assert!(columns.is_empty());

        // The columns of the PHP package's table.
        db::table("revisions")
            .insert(db::values! {
                revisionable_type: "article",
                revisionable_id: 1,
                user_id: None::<i64>,
                key: "title",
                old_value: "a",
                new_value: None::<String>,
            })
            .await?;

        let rows = Revision::query().get().await?;

        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].user_id, None);

        Ok::<_, laravel::Error>(())
    })
    .await
    .unwrap();
}

#[laravel::test]
async fn the_config_section_reads_the_environment() {
    let app = configure()
        .with_envs([
            ("REVISIONABLE_ENABLED", "false"),
            ("REVISIONABLE_ADDITIONAL_FIELDS", "account_id, permissions_id,"),
        ])
        .create();
    let section = app.config().section::<RevisionableConfig>().clone();

    assert!(!section.enabled);
    assert_eq!(section.additional_fields.len(), 2);

    let current = app
        .scope(async || Ok::<_, laravel::Error>(RevisionableConfig::current()))
        .await
        .unwrap();

    assert_eq!(current.additional_fields, ["account_id", "permissions_id"]);
}

// ---- updates ------------------------------------------------------------------------------------------------

#[laravel::test]
async fn an_update_stores_one_revision_per_changed_column() {
    let app = app().await;

    app.scope(async || {
        let mut article = create!(Article { title: "Something" }).await?;

        // The creation is not stored by default.
        assert!(revisions_of(&article).await.is_empty());

        update!(article {
            title: "Something else",
            body: Some("Text".to_owned())
        })
        .await?;
        let revisions = revisions_of(&article).await;

        assert_eq!(
            pairs(&revisions),
            [
                ("title", Some("Something"), Some("Something else")),
                ("body", None, Some("Text"))
            ]
        );
        assert!(revisions.iter().all(|revision| revision.revisionable_type == "article"));
        assert!(revisions.iter().all(|revision| revision.revisionable_id == article.id));
        assert!(revisions.iter().all(|revision| revision.user_id.is_none()));
        assert!(revisions.iter().all(|revision| revision.created_at.is_some()));

        Ok::<_, laravel::Error>(())
    })
    .await
    .unwrap();
}

#[laravel::test]
async fn untracked_unchanged_and_timestamp_columns_are_not_stored() {
    let app = app().await;

    app.scope(async || {
        let mut article = create!(Article { title: "Same" }).await?;
        update!(article { views: 10 }).await?;

        assert!(revisions_of(&article).await.is_empty(), "views is in dont_keep");

        update!(article { title: "Same" }).await?;

        assert!(revisions_of(&article).await.is_empty(), "nothing changed");

        update!(article { public: true }).await?;
        let revisions = revisions_of(&article).await;

        assert_eq!(pairs(&revisions), [("public", Some("0"), Some("1"))]);
        assert!(revisions.iter().all(|revision| revision.key != "updated_at"));

        Ok::<_, laravel::Error>(())
    })
    .await
    .unwrap();
}

#[laravel::test]
async fn keep_stores_only_the_listed_columns() {
    let app = app().await;

    app.scope(async || {
        let mut page = create!(Page { title: "A", body: "x" }).await?;
        update!(page { title: "B", body: "y" }).await?;
        let revisions = revisions_of(&page).await;

        // The creation is stored (created_at), body is not kept.
        assert_eq!(revisions.iter().filter(|revision| revision.key == "body").count(), 0);
        assert!(revisions.iter().any(|revision| revision.key == "title"));

        Ok::<_, laravel::Error>(())
    })
    .await
    .unwrap();
}

#[laravel::test]
async fn a_model_with_revisions_off_stores_nothing() {
    let app = app().await;

    app.scope(async || {
        let mut quiet = create!(Quiet { name: "a" }).await?;
        update!(quiet { name: "b" }).await?;

        assert_eq!(Revision::query().count().await?, 0);
        assert!(revisions_of(&quiet).await.is_empty());

        Ok::<_, laravel::Error>(())
    })
    .await
    .unwrap();
}

#[laravel::test]
async fn the_environment_switch_turns_everything_off() {
    let app = configure().with_envs([("REVISIONABLE_ENABLED", "false")]).create();

    app.command("migrate").await.assert_successful();
    app.scope(async || {
        create_tables().await?;

        let mut article = create!(Article { title: "a" }).await?;

        update!(article { title: "b" }).await?;

        assert_eq!(Revision::query().count().await?, 0);

        Ok::<_, laravel::Error>(())
    })
    .await
    .unwrap();
}

#[laravel::test]
async fn without_revisions_skips_the_block() {
    let app = app().await;

    app.scope(async || {
        let mut article = create!(Article { title: "a" }).await?;
        without_revisions(async { update!(article { title: "b" }).await }).await?;

        assert_eq!(Revision::query().count().await?, 0);

        update!(article { title: "c" }).await?;

        assert_eq!(Revision::query().count().await?, 1);

        Ok::<_, laravel::Error>(())
    })
    .await
    .unwrap();
}

// ---- history limit ------------------------------------------------------------------------------------------

#[laravel::test]
async fn recording_stops_at_the_history_limit() {
    let app = app().await;

    app.scope(async || {
        let mut capped = create!(Capped { name: "n0" }).await?;

        for step in 1..=6 {
            update!(capped {
                name: format!("n{step}")
            })
            .await?;
        }

        let revisions = revisions_of(&capped).await;

        assert_eq!(revisions.len(), 3);
        assert_eq!(revisions[0].new_value.as_deref(), Some("n1"));
        assert_eq!(revisions[2].new_value.as_deref(), Some("n3"));

        Ok::<_, laravel::Error>(())
    })
    .await
    .unwrap();
}

#[laravel::test]
async fn cleanup_keeps_the_newest_revisions() {
    let app = app().await;

    app.scope(async || {
        let mut rolling = create!(Rolling { name: "n0" }).await?;
        let mut other = create!(Rolling { name: "other" }).await?;

        update!(other { name: "other2" }).await?;

        for step in 1..=6 {
            update!(rolling {
                name: format!("n{step}")
            })
            .await?;
        }

        let revisions = revisions_of(&rolling).await;

        assert_eq!(revisions.len(), 3);
        assert_eq!(
            revisions
                .iter()
                .map(|revision| revision.new_value.as_deref().unwrap())
                .collect::<Vec<_>>(),
            ["n4", "n5", "n6"]
        );
        // Another model's history is untouched.
        assert_eq!(revisions_of(&other).await.len(), 1);

        Ok::<_, laravel::Error>(())
    })
    .await
    .unwrap();
}

// ---- creations and deletions --------------------------------------------------------------------------------

#[laravel::test]
async fn a_creation_is_stored_as_created_at_from_nothing() {
    let app = app().await;

    app.scope(async || {
        let page = create!(Page { title: "A", body: "x" }).await?;
        let revisions = revisions_of(&page).await;

        assert_eq!(revisions.len(), 1);
        assert_eq!(revisions[0].key, "created_at");
        assert_eq!(revisions[0].old_value, None);

        let stored = revisions[0].new_value.clone().unwrap();

        assert_eq!(stored.len(), 19, "{stored}");
        assert_eq!(&stored[4..5], "-");

        Ok::<_, laravel::Error>(())
    })
    .await
    .unwrap();
}

#[laravel::test]
async fn a_delete_is_stored_as_created_at_to_nothing() {
    let app = app().await;

    app.scope(async || {
        let page = create!(Page { title: "A", body: "x" }).await?;
        let created = revisions_of(&page).await[0].new_value.clone();

        page.delete().await?;

        let revisions = Revision::query().order_by("id").get().await?;

        assert_eq!(revisions.len(), 2);
        assert_eq!(revisions[1].key, "created_at");
        assert_eq!(revisions[1].old_value, created);
        assert_eq!(revisions[1].new_value, None);

        // Without the option nothing is stored.
        let article = create!(Article { title: "a" }).await?;

        article.delete().await?;

        assert_eq!(Revision::query().count().await?, 2);

        Ok::<_, laravel::Error>(())
    })
    .await
    .unwrap();
}

// ---- additional fields --------------------------------------------------------------------------------------

#[laravel::test]
async fn additional_fields_are_copied_when_the_model_has_the_column() {
    let app = configure()
        .with_envs([("REVISIONABLE_ADDITIONAL_FIELDS", "account_id,not_a_column,id")])
        .create();

    app.command("migrate").await.assert_successful();
    app.scope(async || {
        create_tables().await?;
        db::default_connection()?
            .schema()
            .alter("revisions", |table| {
                table.big_integer("account_id").nullable();
            })
            .await?;

        let mut page = create!(Page {
            title: "A",
            body: "x",
            account_id: Some(42)
        })
        .await?;
        update!(page { title: "B" }).await?;
        let rows: Vec<Option<i64>> = db::table("revisions").order_by("id").pluck("account_id").await?;

        // The creation and the update both carry the model's account.
        assert_eq!(rows, [Some(42), Some(42)]);
        assert_eq!(revisions_of(&page).await.len(), 2);

        Ok::<_, laravel::Error>(())
    })
    .await
    .unwrap();
}

// ---- the user -----------------------------------------------------------------------------------------------

#[laravel::test]
async fn the_user_comes_from_with_user() {
    let app = app().await;

    app.scope(async || {
        let mut article = create!(Article { title: "a" }).await?;

        assert_eq!(current_user_id(), None);

        with_user(Some(7), async {
            assert_eq!(current_user_id(), Some(7));
            update!(article { title: "b" }).await
        })
        .await?;
        update!(article { title: "c" }).await?;
        let revisions = revisions_of(&article).await;

        assert_eq!(revisions[0].user_id, Some(7));
        assert_eq!(revisions[1].user_id, None);

        Ok::<_, laravel::Error>(())
    })
    .await
    .unwrap();
}

#[laravel::test]
async fn the_user_can_come_from_the_request_context() {
    let app = app().await;

    app.scope(async || {
        laravel::context::add("revisionable_user_id", 15_i64);

        assert_eq!(current_user_id(), Some(15));

        let mut article = create!(Article { title: "a" }).await?;
        update!(article { title: "b" }).await?;

        assert_eq!(revisions_of(&article).await[0].user_id, Some(15));

        Ok::<_, laravel::Error>(())
    })
    .await
    .unwrap();
}

// ---- events -------------------------------------------------------------------------------------------------

static SAVED: AtomicUsize = AtomicUsize::new(0);
static CREATED: AtomicUsize = AtomicUsize::new(0);
static DELETED: AtomicUsize = AtomicUsize::new(0);

#[laravel::test]
async fn the_revision_events_reach_listeners() {
    let app = configure()
        .with_events(|events, _| {
            events.listen(async |event: Event<RevisionsSaved<Page>>| {
                SAVED.fetch_add(event.revisions.len(), Ordering::SeqCst);
            });
            events.listen(async |_: Event<RevisionCreated<Page>>| {
                CREATED.fetch_add(1, Ordering::SeqCst);
            });
            events.listen(async |_: Event<RevisionDeleted<Page>>| {
                DELETED.fetch_add(1, Ordering::SeqCst);
            });
        })
        .create();

    app.command("migrate").await.assert_successful();
    app.scope(async || {
        create_tables().await?;

        let mut page = create!(Page { title: "A", body: "x" }).await?;
        update!(page { title: "B" }).await?;

        page.delete().await?;

        Ok::<_, laravel::Error>(())
    })
    .await
    .unwrap();

    assert_eq!(SAVED.load(Ordering::SeqCst), 1);
    assert_eq!(CREATED.load(Ordering::SeqCst), 1);
    assert_eq!(DELETED.load(Ordering::SeqCst), 1);
}

// ---- history accessors --------------------------------------------------------------------------------------

#[laravel::test]
async fn the_history_shows_formatted_names_and_values() {
    let app = app().await;

    app.scope(async || {
        let bronze = create!(Category { name: "bronze" }).await?;
        let gold = create!(Category { name: "gold" }).await?;
        let mut article = create!(Article {
            title: "One",
            category_id: Some(bronze.id)
        })
        .await?;
        update!(article {
            title: "Two",
            public: true,
            body: Some("hello".to_owned()),
            category_id: Some(gold.id),
        })
        .await?;
        let revisions = revisions_of(&article).await;
        let by_key = |key: &str| revisions.iter().find(|revision| revision.key == key).unwrap();

        let title = by_key("title");

        assert_eq!(title.field_name::<Article>(), "title");
        assert_eq!(
            title.display_old_value::<Article>().await.as_deref(),
            Some("<b>One</b>")
        );
        assert_eq!(
            title.display_new_value::<Article>().await.as_deref(),
            Some("<b>Two</b>")
        );

        let public = by_key("public");

        assert_eq!(public.display_old_value::<Article>().await.as_deref(), Some("No"));
        assert_eq!(public.display_new_value::<Article>().await.as_deref(), Some("Yes"));

        let body = by_key("body");

        assert_eq!(body.field_name::<Article>(), "Text");
        assert_eq!(body.display_old_value::<Article>().await.as_deref(), Some(""));
        assert_eq!(body.display_new_value::<Article>().await.as_deref(), Some("HELLO"));

        let category = by_key("category_id");

        assert!(category.is_related());
        assert_eq!(category.field_name::<Article>(), "category");
        assert_eq!(category.display_old_value::<Article>().await.as_deref(), Some("bronze"));
        assert_eq!(category.display_new_value::<Article>().await.as_deref(), Some("gold"));

        Ok::<_, laravel::Error>(())
    })
    .await
    .unwrap();
}

#[laravel::test]
async fn related_values_can_be_empty_or_gone() {
    let app = app().await;

    app.scope(async || {
        let gone = create!(Category { name: "temporary" }).await?;
        let mut article = create!(Article { title: "One" }).await?;
        update!(article {
            category_id: Some(gone.id)
        })
        .await?;

        gone.delete().await?;

        let revisions = revisions_of(&article).await;
        let category = &revisions[0];

        assert_eq!(
            category.display_old_value::<Article>().await.as_deref(),
            Some("no category")
        );
        assert_eq!(
            category.display_new_value::<Article>().await.as_deref(),
            Some("deleted category")
        );

        Ok::<_, laravel::Error>(())
    })
    .await
    .unwrap();
}

#[laravel::test]
async fn the_class_history_lists_the_latest_revisions_of_a_model_type() {
    let app = app().await;

    app.scope(async || {
        let mut first = create!(Article { title: "a" }).await?;
        let mut second = create!(Article { title: "x" }).await?;

        update!(first { title: "b" }).await?;
        update!(second { title: "y" }).await?;

        let all = Article::class_revision_history(100).get().await?;
        let limited = Article::class_revision_history(1).get().await?;

        assert_eq!(all.len(), 2);
        assert_eq!(limited.len(), 1);
        assert!(all.iter().all(|revision| revision.revisionable_type == "article"));

        Ok::<_, laravel::Error>(())
    })
    .await
    .unwrap();
}

#[laravel::test]
async fn history_of_and_user_responsible_load_the_related_rows() {
    let app = app().await;

    app.scope(async || {
        let category = create!(Category { name: "owner" }).await?;
        let mut article = create!(Article { title: "a" }).await?;

        with_user(Some(category.id), async { update!(article { title: "b" }).await }).await?;

        let revision = Revision::query().first_or_fail().await?;
        let found = revision.history_of(Article::query()).await?.unwrap();
        let user = revision.user_responsible(Category::query()).await?.unwrap();

        assert_eq!(found.title, "b");
        assert_eq!(user.name, "owner");
        assert!(revision.history_of(Category::query()).await?.is_none());

        Ok::<_, laravel::Error>(())
    })
    .await
    .unwrap();
}

#[laravel::test]
async fn a_model_with_a_non_integer_key_reports_an_error() {
    let app = app().await;

    app.scope(async || {
        let mut token = create!(Token { label: "a" }).await?;
        let error = update!(token { label: "b" }).await.unwrap_err();

        assert!(error.to_string().contains("integer"), "{error}");
        assert!(token.revision_history().is_err());

        Ok::<_, laravel::Error>(())
    })
    .await
    .unwrap();
}
