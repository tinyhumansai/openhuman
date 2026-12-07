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

/// `value` as the engine takes it (see [`object_arguments`]), within
/// [`MAX_ARGUMENT_BYTES`]. The longest string values over [`SHOWN_VALUE_BYTES`]
/// are replaced, longest first, by a placeholder naming their length and a
/// digest of their text; nothing else is changed. A document that still does
/// not fit is refused.
pub(super) fn fit_arguments(value: serde_json::Value) -> Result<serde_json::Value, String> {
    let mut value = object_arguments(value);
    let mut size = value.to_string().len();
    if size <= MAX_ARGUMENT_BYTES {
        return Ok(value);
    }
    let mut strings = Vec::new();
    collect_strings(&mut value, &mut strings);
    let mut strings: Vec<_> = strings.into_iter().enumerate().collect();
    strings.sort_by_key(|(index, text)| std::cmp::Reverse((text.len(), *index)));
    for (_, text) in strings {
        if size <= MAX_ARGUMENT_BYTES {
            break;
        }
        if text.len() <= SHOWN_VALUE_BYTES {
            break;
        }
        let digest = hex::encode(Sha256::digest(text.as_bytes()));
        let omitted = format!(
            "<omitted: string ({} chars, sha256 {})>",
            text.chars().count(),
            &digest[..16]
        );
        size = size - encoded_len(text) + encoded_len(&omitted);
        *text = omitted;
    }
    if size > MAX_ARGUMENT_BYTES {
        return Err("approval arguments are too large to show in full".into());
    }
    Ok(value)
}

fn encoded_len(text: &str) -> usize {
    serde_json::to_string(text).map_or(text.len() + 2, |encoded| encoded.len())
}

fn collect_strings<'a>(value: &'a mut serde_json::Value, out: &mut Vec<&'a mut String>) {
    match value {
        serde_json::Value::String(text) => out.push(text),
        serde_json::Value::Array(items) => {
            items.iter_mut().for_each(|item| collect_strings(item, out))
        }
        serde_json::Value::Object(fields) => fields
            .values_mut()
            .for_each(|field| collect_strings(field, out)),
        _ => {}
    }
}

#[cfg(test)]
#[path = "gate_arguments_tests.rs"]
mod tests;
