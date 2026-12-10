use super::*;

use serde_json::json;

#[test]
fn arguments_are_always_an_object() {
    assert_eq!(object_arguments(json!({"a": 1})), json!({"a": 1}));
    assert_eq!(object_arguments(serde_json::Value::Null), json!({}));
    assert_eq!(object_arguments(json!(["x"])), json!({ "value": ["x"] }));
}

#[test]
fn a_document_within_the_limit_is_returned_as_given() {
    let document = json!({
        "command": "id",
        "notes": "n".repeat(SHOWN_VALUE_BYTES * 2),
        "steps": [{"path": "/tmp/a"}, 3, null],
    });
    assert_eq!(fit_arguments(document.clone()), Ok(document));
}

#[test]
fn only_the_long_value_is_replaced_and_its_length_and_digest_are_named() {
    let fitted = fit_arguments(json!({
        "command": "id",
        "steps": [{"path": "/tmp/a", "notes": "n".repeat(31_000)}],
    }))
    .unwrap();
    assert_eq!(fitted["command"], "id");
    assert_eq!(fitted["steps"][0]["path"], "/tmp/a");
    let digest = hex::encode(Sha256::digest("n".repeat(31_000)));
    assert_eq!(
        fitted["steps"][0]["notes"],
        format!("<omitted: string (31000 chars, sha256 {})>", &digest[..16])
    );
    assert!(fitted.to_string().len() <= MAX_ARGUMENT_BYTES);
}

#[test]
fn values_that_differ_only_in_omitted_text_give_different_documents() {
    let fit = |filler: &str| {
        fit_arguments(json!({"command": "id", "notes": filler.repeat(31_000)})).unwrap()
    };
    assert_ne!(fit("a"), fit("b"));
    assert_eq!(fit("a"), fit("a"));
}

#[test]
fn the_longest_values_go_first_and_shorter_ones_stay() {
    let kept = "k".repeat(SHOWN_VALUE_BYTES + 1);
    let fitted = fit_arguments(json!({
        "kept": kept,
        "first": "f".repeat(20_000),
        "second": "s".repeat(15_000),
    }))
    .unwrap();
    assert_eq!(fitted["kept"], kept);
    assert!(fitted["first"].as_str().unwrap().starts_with("<omitted: "));
    assert_eq!(fitted["second"], "s".repeat(15_000));
}

#[test]
fn a_document_of_many_short_values_is_refused_rather_than_cut() {
    let mut fields = serde_json::Map::new();
    fields.insert("command".into(), json!("c".repeat(700)));
    for index in 0..70 {
        fields.insert(format!("filler_{index}"), json!("f".repeat(520)));
    }
    assert!(fit_arguments(serde_json::Value::Object(fields)).is_err());
}

#[test]
fn a_document_too_large_without_long_strings_is_refused() {
    let numbers: Vec<u64> = (0..5_000).map(|n| 1_000_000 + n).collect();
    assert!(fit_arguments(json!({"command": "id", "values": numbers})).is_err());
}

#[test]
fn the_engine_object_is_what_must_fit() {
    let zeros = vec![0u8; 14_999];
    assert!(serde_json::to_string(&zeros).unwrap().len() <= MAX_ARGUMENT_BYTES);
    assert!(fit_arguments(json!(zeros)).is_err());
}

#[test]
fn a_non_object_document_is_returned_wrapped() {
    assert_eq!(fit_arguments(json!(["x"])), Ok(json!({ "value": ["x"] })));
}

#[test]
fn many_long_values_are_replaced_until_the_document_fits() {
    let long = "l".repeat(SHOWN_VALUE_BYTES + 1);
    let fields: serde_json::Map<String, serde_json::Value> = (0..40)
        .map(|index| (format!("field_{index:02}"), json!(long)))
        .collect();
    let fitted = fit_arguments(serde_json::Value::Object(fields)).unwrap();
    assert!(fitted.to_string().len() <= MAX_ARGUMENT_BYTES);
    let omitted = fitted
        .as_object()
        .unwrap()
        .values()
        .filter(|value| value.as_str().unwrap().starts_with("<omitted: "))
        .count();
    assert!(omitted > 0 && omitted < 40);
}
