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
