use std::collections::BTreeMap;

use crate::php_date::DateTime;

/// Format `value` with the formatter that `formats` holds for `key`, like the PHP package's `FieldFormatter`.
///
/// `formats` maps a column to `method:argument`. A column without a formatter, a format without a `:` and an
/// unknown method return the value unchanged.
///
/// | Format | Meaning |
/// | --- | --- |
/// | `string:<strong>%s</strong>` | `%s` is replaced by the value |
/// | `boolean:No\|Yes` | false and true labels (default `No`, `Yes`) |
/// | `options:search.On the search\|network.In networks` | label by value, `undefined` when unknown |
/// | `datetime:m/d/Y g:i A` | PHP date format (see below), nothing for an empty value |
/// | `isEmpty:Nothing\|%s` | the first label when the value is `NULL` or empty, otherwise the second |
///
/// The `datetime` formats understand `d D j l N S w z F m M n t L Y y a A g G h H i s u v e T P p O Z c r U` and `\`
/// escapes. A value that is not a date is returned unchanged.
///
/// ```
/// use std::collections::BTreeMap;
/// use laravel_revisionable::format_value;
///
/// let formats = BTreeMap::from([
///     ("public".to_owned(), "boolean:No|Yes".to_owned()),
///     ("modified".to_owned(), "datetime:m/d/Y g:i A".to_owned()),
/// ]);
///
/// assert_eq!(format_value("public", Some("1"), &formats).as_deref(), Some("Yes"));
/// assert_eq!(
///     format_value("modified", Some("2026-12-03 14:05:00"), &formats).as_deref(),
///     Some("12/03/2026 2:05 PM"),
/// );
/// ```
#[must_use]
pub fn format_value(key: &str, value: Option<&str>, formats: &BTreeMap<String, String>) -> Option<String> {
    let Some(format) = formats.get(key) else {
        return value.map(str::to_owned);
    };
    let Some((method, argument)) = format.split_once(':') else {
        return value.map(str::to_owned);
    };

    match method {
        "isEmpty" => Some(is_empty(value, argument)),
        "boolean" => Some(boolean(truthy(value), Some(argument))),
        "string" => Some(string(value, Some(argument))),
        "datetime" => datetime(value, argument),
        "options" => Some(options(value, argument)),
        _ => value.map(str::to_owned),
    }
}

/// PHP's truthiness of a stored value: empty and `0` are false.
fn truthy(value: Option<&str>) -> bool {
    !matches!(value, None | Some("" | "0"))
}

/// Replace `%s` (and `%1$s`) by `value` and `%%` by `%`, the part of PHP's `sprintf` the formats use.
fn sprintf(format: &str, value: Option<&str>) -> String {
    let value = value.unwrap_or("");
    let mut out = String::with_capacity(format.len() + value.len());
    let mut rest = format;

    while let Some(index) = rest.find('%') {
        out.push_str(&rest[..index]);
        rest = &rest[index + 1..];

        if let Some(after) = rest.strip_prefix('%') {
            out.push('%');
            rest = after;
        } else if let Some(after) = rest.strip_prefix('s') {
            out.push_str(value);
            rest = after;
        } else if let Some(after) = rest.strip_prefix("1$s") {
            out.push_str(value);
            rest = after;
        } else {
            out.push('%');
        }
    }

    out.push_str(rest);
    out
}

fn labels(options: Option<&str>) -> (String, String) {
    let parts: Vec<&str> = options.map(|text| text.split('|').collect()).unwrap_or_default();

    match parts.as_slice() {
        [no, yes] => ((*no).to_owned(), (*yes).to_owned()),
        _ => ("No".to_owned(), "Yes".to_owned()),
    }
}

fn boolean(value: bool, options: Option<&str>) -> String {
    let (no, yes) = labels(options);

    if value { yes } else { no }
}

fn is_empty(value: Option<&str>, options: &str) -> String {
    let set = value.is_some_and(|text| !text.is_empty());

    sprintf(&boolean(set, Some(options)), value)
}

fn string(value: Option<&str>, format: Option<&str>) -> String {
    sprintf(format.unwrap_or("%s"), value)
}

fn datetime(value: Option<&str>, format: &str) -> Option<String> {
    let value = value.filter(|text| !text.is_empty() && *text != "0")?;

    match DateTime::parse(value) {
        Some(parsed) => Some(parsed.format(format)),
        None => Some(value.to_owned()),
    }
}

fn options(value: Option<&str>, format: &str) -> String {
    let mut map: BTreeMap<&str, &str> = BTreeMap::new();

    for option in format.split('|') {
        let mut transform = option.split('.');

        if let (Some(key), Some(label)) = (transform.next(), transform.next()) {
            map.insert(key, label);
        }
    }

    value
        .and_then(|value| map.get(value))
        .map_or_else(|| "undefined".to_owned(), |label| (*label).to_owned())
}
