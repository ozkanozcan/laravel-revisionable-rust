use ::laravel::db::Value;

use crate::normalize_json_value;

const DATE_TIME: &str = "%Y-%m-%d %H:%M:%S";

/// A database value as the text the PHP package stores in `old_value` and `new_value`.
///
/// Booleans are `1` and `0`, timestamps are `Y-m-d H:i:s` in UTC, JSON is compact with sorted keys.
pub(crate) fn text(value: &Value<'_>) -> Option<String> {
    match value {
        Value::Boolean(value) => value.map(|value| if value { "1" } else { "0" }.to_owned()),
        Value::SmallInteger(value) => value.map(|value| value.to_string()),
        Value::Integer(value) => value.map(|value| value.to_string()),
        Value::BigInteger(value) => value.map(|value| value.to_string()),
        Value::UnsignedInteger(value) => value.map(|value| value.to_string()),
        Value::Real(value) => value.map(|value| value.to_string()),
        Value::Double(value) => value.map(|value| value.to_string()),
        Value::Text(value) => value.as_ref().map(ToString::to_string),
        Value::Binary(value) => value.as_ref().map(|bytes| String::from_utf8_lossy(bytes).into_owned()),
        Value::Date(value) => value.map(|value| value.to_string()),
        Value::Time(value) => value.map(|value| value.to_string()),
        Value::DateTime(value) => value.map(|value| value.strftime(DATE_TIME).to_string()),
        Value::Timestamp(value) => value.map(|value| value.strftime(DATE_TIME).to_string()),
        Value::Decimal(value) => value.as_ref().map(ToString::to_string),
        Value::Json(value) => value
            .as_ref()
            .and_then(|json| serde_json::to_value(json).ok())
            .map(|json| normalize_json_value(&json)),
        Value::Uuid(value) => value.map(|value| value.to_string()),
        Value::Ulid(value) => value.map(|value| value.to_string()),
        other => serde_json::to_string(&format!("{other:?}")).ok(),
    }
}
