//! The argument document the approval engine hashes, stores and shows.

use sha2::{Digest, Sha256};

/// Largest argument document handed to the engine, in bytes. The module refuses
/// more than 32 KiB.
const MAX_ARGUMENT_BYTES: usize = 30_000;

/// A string value at or under this many bytes is always shown in full.
const SHOWN_VALUE_BYTES: usize = 4_096;

/// The arguments as the engine takes them: always a JSON object.
pub(super) fn object_arguments(value: serde_json::Value) -> serde_json::Value {
    match value {
        serde_json::Value::Object(_) => value,
        serde_json::Value::Null => serde_json::json!({}),
        other => serde_json::json!({ "value": other }),
    }
}

/// `value` within [`MAX_ARGUMENT_BYTES`]. The longest string values over
/// [`SHOWN_VALUE_BYTES`] are replaced, longest first, by a placeholder naming
/// their length and a digest of their text; nothing else is changed. A document
/// that still does not fit is refused.
pub(super) fn fit_arguments(mut value: serde_json::Value) -> Result<serde_json::Value, String> {
    while value.to_string().len() > MAX_ARGUMENT_BYTES {
        let Some(longest) =
            longest_string(&mut value).filter(|text| text.len() > SHOWN_VALUE_BYTES)
        else {
            return Err("approval arguments are too large to show in full".into());
        };
        let digest = hex::encode(Sha256::digest(longest.as_bytes()));
        *longest = format!(
            "<omitted: string ({} chars, sha256 {})>",
            longest.chars().count(),
            &digest[..16]
        );
    }
    Ok(value)
}

fn longest_string(value: &mut serde_json::Value) -> Option<&mut String> {
    match value {
        serde_json::Value::String(text) => Some(text),
        serde_json::Value::Array(items) => items
            .iter_mut()
            .filter_map(longest_string)
            .max_by_key(|text| text.len()),
        serde_json::Value::Object(fields) => fields
            .values_mut()
            .filter_map(longest_string)
            .max_by_key(|text| text.len()),
        _ => None,
    }
}

#[cfg(test)]
#[path = "gate_arguments_tests.rs"]
mod tests;
