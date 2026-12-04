//! A revised model in a Laravel Rust application: register the provider and the model, change it, read the history.
//!
//! ```shell
//! cargo run --example app
//! ```

use laravel::Application;
use laravel::config::database::ConnectionConfig;
use laravel::db;
use laravel::model::{create, model, update};
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use laravel_revisionable::{Related, Revision, RevisionOptions, Revisionable, RevisionableServiceProvider, listen};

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

#[model]
pub struct Article {
    pub id: i64,
    pub title: String,
    pub category_id: Option<i64>,
    #[default]
    pub public: bool,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
}

impl Revisionable for Article {
    fn revision_options() -> RevisionOptions {
        RevisionOptions::new()
            .creations_enabled(true)
            .formatted_field("public", "boolean:No|Yes")
            .formatted_field_name("title", "Headline")
    }

    fn related() -> Vec<Related> {
        vec![Related::model::<Category>("category_id", Category::query)]
    }
}

#[tokio::main]
async fn main() -> laravel::Result<()> {
    let app = Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_providers(|providers| {
            providers.add(RevisionableServiceProvider);
        })
        .with_events(|events, _| {
            listen::<Article>(events);
        })
        .with_config(|config, _| {
            let mut connection = ConnectionConfig::new("sqlite::memory:");
            connection.max_connections = 1;
            config.database.default = "app".into();
            config.database.add_connection("app", connection);
        })
        .create();

    app.boot().await?;
    app.command("migrate").await.assert_successful();

    app.scope(async || {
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
                table.big_integer("category_id").nullable();
                table.boolean("public").default(false);
                table.timestamps();
            })
            .await?;

        let news = create!(Category { name: "News" }).await?;
        let breaking = create!(Category { name: "Breaking news" }).await?;
        let mut article = create!(Article {
            title: "Something",
            category_id: Some(news.id)
        })
        .await?;

        // Pass the user with `with_user`, or add `RecordRevisionUser::<User>::new()` to the route.
        laravel_revisionable::with_user(Some(1), async {
            update!(article {
                title: "Something else",
                category_id: Some(breaking.id),
                public: true
            })
            .await
        })
        .await?;

        let history: Vec<Revision> = article.revision_history()?.order_by("id").get().await?;

        for revision in &history {
            println!(
                "user {:?} changed {}: {} -> {}",
                revision.user_id,
                revision.field_name::<Article>(),
                revision
                    .display_old_value::<Article>()
                    .await
                    .unwrap_or_else(|| "nothing".into()),
                revision
                    .display_new_value::<Article>()
                    .await
                    .unwrap_or_else(|| "nothing".into()),
            );
        }

        Ok::<_, laravel::Error>(())
    })
    .await
}
