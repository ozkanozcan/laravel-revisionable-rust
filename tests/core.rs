//! The framework-independent part: options, planning, formatters and display names.

use std::collections::BTreeMap;

use laravel_revisionable::{
    FieldChange, RelatedValue, RevisionOptions, display_value, field_name, format_value, is_related_key,
    normalize_json, related_name,
};

fn formats(entries: &[(&str, &str)]) -> BTreeMap<String, String> {
    entries
        .iter()
        .map(|(key, format)| ((*key).to_owned(), (*format).to_owned()))
        .collect()
}

fn change(key: &str, old: Option<&str>, new: Option<&str>) -> FieldChange {
    FieldChange::new(key, old, new)
}

// ---- keep and dont-keep -------------------------------------------------------------------------------------

#[test]
fn every_column_is_tracked_by_default() {
    let options = RevisionOptions::new();

    assert!(options.is_revisionable("title"));
    assert!(options.is_revisionable("anything"));
}

#[test]
fn keep_limits_tracking_to_the_listed_columns() {
    let options = RevisionOptions::new().keep(["title"]);

    assert!(options.is_revisionable("title"));
    assert!(!options.is_revisionable("body"));
}

#[test]
fn dont_keep_excludes_columns() {
    let options = RevisionOptions::new().dont_keep(["category_id"]);

    assert!(!options.is_revisionable("category_id"));
    assert!(options.is_revisionable("title"));
}

#[test]
fn keep_takes_precedence_over_dont_keep() {
    let options = RevisionOptions::new().keep(["title"]).dont_keep(["title", "body"]);

    assert!(options.is_revisionable("title"));
    assert!(!options.is_revisionable("body"));
}

#[test]
fn a_column_can_be_disabled_later() {
    let mut options = RevisionOptions::new();

    options.disable_field("views").disable_field("hits");

    assert!(!options.is_revisionable("views"));
    assert!(!options.is_revisionable("hits"));
    assert!(options.is_revisionable("title"));
}

// ---- planning an update -------------------------------------------------------------------------------------

#[test]
fn an_update_records_changed_revisionable_columns_only() {
    let options = RevisionOptions::new().dont_keep(["views"]);
    let plan = options.plan_update(
        &[
            change("title", Some("A"), Some("B")),
            change("views", Some("1"), Some("2")),
            change("same", Some("x"), Some("x")),
        ],
        0,
        Some(9),
        &BTreeMap::new(),
    );

    assert_eq!(plan.prune, 0);
    assert_eq!(plan.revisions.len(), 1);
    assert_eq!(plan.revisions[0].key, "title");
    assert_eq!(plan.revisions[0].old_value.as_deref(), Some("A"));
    assert_eq!(plan.revisions[0].new_value.as_deref(), Some("B"));
    assert_eq!(plan.revisions[0].user_id, Some(9));
}

#[test]
fn null_to_value_and_value_to_null_are_changes() {
    let plan = RevisionOptions::new().plan_update(
        &[
            change("a", None, Some("1")),
            change("b", Some("1"), None),
            change("c", None, None),
        ],
        0,
        None,
        &BTreeMap::new(),
    );

    assert_eq!(plan.revisions.len(), 2);
    assert_eq!(plan.revisions[0].old_value, None);
    assert_eq!(plan.revisions[1].new_value, None);
}

#[test]
fn a_disabled_model_records_nothing() {
    let plan = RevisionOptions::new().enabled(false).plan_update(
        &[change("title", Some("A"), Some("B"))],
        0,
        None,
        &BTreeMap::new(),
    );

    assert!(plan.revisions.is_empty());
}

#[test]
fn additional_fields_are_copied_into_every_revision() {
    let extra = BTreeMap::from([("account_id".to_owned(), Some("5".to_owned()))]);
    let plan = RevisionOptions::new().plan_update(
        &[change("a", Some("1"), Some("2")), change("b", Some("1"), Some("2"))],
        0,
        None,
        &extra,
    );

    assert!(plan.revisions.iter().all(|revision| revision.additional == extra));
}

// ---- history limit and cleanup ------------------------------------------------------------------------------

#[test]
fn recording_stops_when_the_history_limit_is_reached() {
    let options = RevisionOptions::new().history_limit(3);
    let changes = [change("title", Some("A"), Some("B"))];

    assert_eq!(
        options.plan_update(&changes, 2, None, &BTreeMap::new()).revisions.len(),
        1
    );
    assert!(
        options
            .plan_update(&changes, 3, None, &BTreeMap::new())
            .revisions
            .is_empty()
    );
    assert!(
        options
            .plan_update(&changes, 7, None, &BTreeMap::new())
            .revisions
            .is_empty()
    );
}

#[test]
fn cleanup_prunes_as_many_old_revisions_as_it_adds() {
    let options = RevisionOptions::new().history_limit(3).cleanup(true);
    let plan = options.plan_update(
        &[change("a", Some("1"), Some("2")), change("b", Some("1"), Some("2"))],
        3,
        None,
        &BTreeMap::new(),
    );

    assert_eq!(plan.revisions.len(), 2);
    assert_eq!(plan.prune, 2);

    let below = options.plan_update(&[change("a", Some("1"), Some("2"))], 2, None, &BTreeMap::new());

    assert_eq!(below.prune, 0);
}

#[test]
fn nothing_is_pruned_when_nothing_is_recorded() {
    let options = RevisionOptions::new().history_limit(1).cleanup(true).keep(["title"]);
    let plan = options.plan_update(&[change("body", Some("1"), Some("2"))], 5, None, &BTreeMap::new());

    assert_eq!(plan, laravel_revisionable::UpdatePlan::default());
}

#[test]
fn the_history_is_counted_only_with_a_limit() {
    assert!(!RevisionOptions::new().needs_history_count());
    assert!(RevisionOptions::new().history_limit(1).needs_history_count());
    assert!(RevisionOptions::new().history_limit(0).limit_reached(0));
}

// ---- creations and force deletes ----------------------------------------------------------------------------

#[test]
fn creations_are_off_by_default() {
    let options = RevisionOptions::new();

    assert!(
        options
            .plan_created("created_at", Some("2026-12-03 10:00:00".into()), None, &BTreeMap::new())
            .is_none()
    );
}

#[test]
fn a_creation_is_a_change_of_created_at_from_nothing() {
    let revision = RevisionOptions::new()
        .creations_enabled(true)
        .plan_created(
            "created_at",
            Some("2026-12-03 10:00:00".into()),
            Some(4),
            &BTreeMap::new(),
        )
        .unwrap();

    assert_eq!(revision.key, "created_at");
    assert_eq!(revision.old_value, None);
    assert_eq!(revision.new_value.as_deref(), Some("2026-12-03 10:00:00"));
    assert_eq!(revision.user_id, Some(4));
}

#[test]
fn a_force_delete_is_a_change_of_created_at_to_nothing() {
    let options = RevisionOptions::new();

    assert!(
        options
            .plan_force_deleted("created_at", None, None, &BTreeMap::new())
            .is_none()
    );

    let revision = options
        .force_delete_enabled(true)
        .plan_force_deleted("created_at", Some("2026-12-03 10:00:00".into()), None, &BTreeMap::new())
        .unwrap();

    assert_eq!(revision.old_value.as_deref(), Some("2026-12-03 10:00:00"));
    assert_eq!(revision.new_value, None);
}

// ---- JSON normalization -------------------------------------------------------------------------------------

#[test]
fn json_keys_are_sorted_and_whitespace_is_dropped() {
    assert_eq!(
        normalize_json("{ \"b\" : 1,\n \"a\" : {\"z\":1,\"y\":[3,{\"d\":1,\"c\":2}]} }"),
        r#"{"a":{"y":[3,{"c":2,"d":1}],"z":1},"b":1}"#
    );
}

#[test]
fn text_that_is_not_json_is_left_alone() {
    assert_eq!(normalize_json("hello"), "hello");
    assert_eq!(normalize_json("42"), "42");
    assert_eq!(normalize_json("\"quoted\""), "\"quoted\"");
}

// ---- field formatters ---------------------------------------------------------------------------------------

#[test]
fn the_string_formatter_fills_the_value_in() {
    let formats = formats(&[("title", "string:<strong>%s</strong>"), ("min", "string:Min: %s%%")]);

    assert_eq!(
        format_value("title", Some("Hi"), &formats).as_deref(),
        Some("<strong>Hi</strong>")
    );
    assert_eq!(format_value("min", Some("5"), &formats).as_deref(), Some("Min: 5%"));
    assert_eq!(
        format_value("title", None, &formats).as_deref(),
        Some("<strong></strong>")
    );
}

#[test]
fn the_boolean_formatter_labels_false_and_true() {
    let formats = formats(&[
        ("public", "boolean:No|Yes"),
        ("open", "boolean:Closed|Open"),
        ("odd", "boolean:One"),
    ]);

    assert_eq!(format_value("public", Some("1"), &formats).as_deref(), Some("Yes"));
    assert_eq!(format_value("public", Some("0"), &formats).as_deref(), Some("No"));
    assert_eq!(format_value("public", None, &formats).as_deref(), Some("No"));
    assert_eq!(format_value("open", Some("1"), &formats).as_deref(), Some("Open"));
    assert_eq!(format_value("odd", Some("1"), &formats).as_deref(), Some("Yes"));
}

#[test]
fn the_options_formatter_maps_values_to_labels() {
    let formats = formats(&[("channel", "options:search.On the search|network.In networks")]);

    assert_eq!(
        format_value("channel", Some("search"), &formats).as_deref(),
        Some("On the search")
    );
    assert_eq!(
        format_value("channel", Some("network"), &formats).as_deref(),
        Some("In networks")
    );
    assert_eq!(
        format_value("channel", Some("other"), &formats).as_deref(),
        Some("undefined")
    );
    assert_eq!(format_value("channel", None, &formats).as_deref(), Some("undefined"));
}

#[test]
fn the_is_empty_formatter_checks_for_null_or_empty() {
    let formats = formats(&[("deleted_at", "isEmpty:Active|Deleted"), ("note", "isEmpty:Nothing|%s")]);

    assert_eq!(format_value("deleted_at", None, &formats).as_deref(), Some("Active"));
    assert_eq!(
        format_value("deleted_at", Some(""), &formats).as_deref(),
        Some("Active")
    );
    assert_eq!(
        format_value("deleted_at", Some("2026-01-01"), &formats).as_deref(),
        Some("Deleted")
    );
    assert_eq!(format_value("note", None, &formats).as_deref(), Some("Nothing"));
    assert_eq!(format_value("note", Some("hi"), &formats).as_deref(), Some("hi"));
}

#[test]
fn the_datetime_formatter_uses_php_date_formats() {
    let formats = formats(&[
        ("a", "datetime:m/d/Y g:i A"),
        ("b", "datetime:D, d M Y H:i:s"),
        ("c", "datetime:l jS \\o\\f F Y"),
        ("d", "datetime:Y-m-d\\TH:i:sP"),
        ("e", "datetime:N w z t L y G h a"),
    ]);

    assert_eq!(
        format_value("a", Some("2026-12-03 14:05:00"), &formats).as_deref(),
        Some("12/03/2026 2:05 PM")
    );
    assert_eq!(
        format_value("a", Some("2026-12-03 00:30:00"), &formats).as_deref(),
        Some("12/03/2026 12:30 AM")
    );
    assert_eq!(
        format_value("b", Some("2026-12-03 14:05:09"), &formats).as_deref(),
        Some("Thu, 03 Dec 2026 14:05:09")
    );
    assert_eq!(
        format_value("c", Some("2026-12-01 10:00:00"), &formats).as_deref(),
        Some("Tuesday 1st of December 2026")
    );
    assert_eq!(
        format_value("c", Some("2026-12-22"), &formats).as_deref(),
        Some("Tuesday 22nd of December 2026")
    );
    assert_eq!(
        format_value("d", Some("2026-12-03T14:05:00+02:00"), &formats).as_deref(),
        Some("2026-12-03T14:05:00+02:00")
    );
    assert_eq!(
        format_value("d", Some("2026-12-03 14:05:00"), &formats).as_deref(),
        Some("2026-12-03T14:05:00+00:00")
    );
    // 2024-02-29 is a Thursday, day 59 of a leap year with 29 days in February.
    assert_eq!(
        format_value("e", Some("2024-02-29 15:04:05"), &formats).as_deref(),
        Some("4 4 59 29 1 24 15 03 pm")
    );
}

#[test]
fn the_datetime_formatter_handles_empty_and_invalid_values() {
    let formats = formats(&[("at", "datetime:Y")]);

    assert_eq!(format_value("at", None, &formats), None);
    assert_eq!(format_value("at", Some(""), &formats), None);
    assert_eq!(
        format_value("at", Some("not a date"), &formats).as_deref(),
        Some("not a date")
    );
    assert_eq!(
        format_value("at", Some("2026-02-30"), &formats).as_deref(),
        Some("2026-02-30")
    );
}

#[test]
fn unformatted_columns_and_bad_formats_return_the_value() {
    let formats = formats(&[("x", "no colon here"), ("y", "unknown:thing")]);

    assert_eq!(format_value("title", Some("v"), &formats).as_deref(), Some("v"));
    assert_eq!(format_value("x", Some("v"), &formats).as_deref(), Some("v"));
    assert_eq!(format_value("y", Some("v"), &formats).as_deref(), Some("v"));
    assert_eq!(format_value("y", None, &formats), None);
}

#[test]
fn the_unix_timestamp_format_honours_the_offset() {
    let formats = formats(&[("at", "datetime:U")]);

    assert_eq!(
        format_value("at", Some("1970-01-02 00:00:00"), &formats).as_deref(),
        Some("86400")
    );
    assert_eq!(
        format_value("at", Some("1970-01-02T01:00:00+01:00"), &formats).as_deref(),
        Some("86400")
    );
}

// ---- display ------------------------------------------------------------------------------------------------

#[test]
fn field_names_strip_the_id_suffix_or_use_the_override() {
    let options = RevisionOptions::new().formatted_field_name("small_name", "Nickname");

    assert_eq!(field_name("small_name", &options), "Nickname");
    assert_eq!(field_name("plan_id", &options), "plan");
    assert_eq!(field_name("title", &options), "title");
    assert_eq!(field_name("_id", &options), "_id");
    assert_eq!(field_name("user_id_backup", &options), "user_backup");
}

#[test]
fn related_keys_end_with_id() {
    assert!(is_related_key("plan_id"));
    assert!(!is_related_key("plan_ids"));
    assert!(!is_related_key("grid"));
    assert_eq!(related_name("published_status_id"), "published_status");
    assert_eq!(related_name("title"), "title");
}

#[test]
fn display_values_use_names_null_and_unknown_strings() {
    let options = RevisionOptions::new()
        .formatted_field("public", "boolean:No|Yes")
        .null_string("none")
        .unknown_string("gone");
    let show = |key: &str, raw: Option<&str>, related: &RelatedValue, accessor: Option<&str>| {
        display_value(key, raw, &options, related, accessor)
    };

    assert_eq!(
        show("public", Some("1"), &RelatedValue::NotRelated, None).as_deref(),
        Some("Yes")
    );
    assert_eq!(
        show("title", Some("x"), &RelatedValue::NotRelated, None).as_deref(),
        Some("x")
    );
    assert_eq!(
        show("title", Some("x"), &RelatedValue::NotRelated, Some("X!")).as_deref(),
        Some("X!")
    );
    assert_eq!(
        show("plan_id", Some("3"), &RelatedValue::Named("bronze".into()), None).as_deref(),
        Some("bronze")
    );
    assert_eq!(
        show("plan_id", Some("3"), &RelatedValue::Missing, None).as_deref(),
        Some("gone")
    );
    assert_eq!(
        show("plan_id", None, &RelatedValue::Empty, None).as_deref(),
        Some("none")
    );
    assert_eq!(show("title", None, &RelatedValue::NotRelated, None), None);
}
