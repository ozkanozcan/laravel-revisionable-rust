//! The framework-independent core: decide what to store for a change, and format values for display.
//!
//! ```shell
//! cargo run --example plain --no-default-features
//! ```

use std::collections::BTreeMap;

use laravel_revisionable::{FieldChange, RelatedValue, RevisionOptions, display_value, field_name};

fn main() {
    let options = RevisionOptions::new()
        .dont_keep(["views"])
        .history_limit(500)
        .cleanup(true)
        .formatted_field("public", "boolean:No|Yes")
        .formatted_field("published_at", "datetime:m/d/Y g:i A")
        .formatted_field_name("small_name", "Nickname");

    // What the application saw change on one update (values as text, `None` is NULL).
    let changes = [
        FieldChange::new("title", Some("Something"), Some("Something else")),
        FieldChange::new("public", Some("0"), Some("1")),
        FieldChange::new("views", Some("10"), Some("11")),
        FieldChange::new("small_name", None, Some("Ada")),
    ];

    // 12 revisions exist already; the limit is far away.
    let plan = options.plan_update(&changes, 12, Some(7), &BTreeMap::new());

    for revision in &plan.revisions {
        let old = display_value(
            &revision.key,
            revision.old_value.as_deref(),
            &options,
            &RelatedValue::NotRelated,
            None,
        );
        let new = display_value(
            &revision.key,
            revision.new_value.as_deref(),
            &options,
            &RelatedValue::NotRelated,
            None,
        );

        println!(
            "user {:?} changed {} from {} to {}",
            revision.user_id,
            field_name(&revision.key, &options),
            old.as_deref().unwrap_or("nothing"),
            new.as_deref().unwrap_or("nothing"),
        );
    }

    println!("{} stored, {} old revisions pruned", plan.revisions.len(), plan.prune);
}
