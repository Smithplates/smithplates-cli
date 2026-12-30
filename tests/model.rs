mod common;

use common::{reject, tools};
use serde_json::{Value, json};

fn settings() -> Value {
    json!({"service":"demo#Tools"})
}

#[test]
fn projection_and_settings_are_checked_before_use() {
    reject(&json!({"smithy":"1.0"}), &settings(), &["Smithy 2.0"]);
    reject(
        &json!({"smithy":"2.0","shapes":[]}),
        &settings(),
        &["shapes"],
    );
    for (config, expected) in [
        (json!([]), "object"),
        (json!({}), "service"),
        (json!({"service":null}), "service"),
        (json!({"service":"Tools"}), "absolute"),
        (json!({"service":"#Tools"}), "absolute"),
        (json!({"service":"demo#Tools#Twice"}), "absolute"),
        (
            json!({"service":"demo#Tools", "commands":[]}),
            "unknown field",
        ),
        (json!({"service":"demo#Missing"}), "missing service"),
        (json!({"service":"demo#PutItem"}), "expected service shape"),
    ] {
        reject(&tools(), &config, &[expected]);
    }
}

#[test]
fn malformed_references_are_not_treated_as_empty_operations() {
    for (operations, expected) in [
        (json!(null), "expected an array"),
        (json!(["demo#GetItem"]), "target"),
        (json!([{"target":"demo#Missing"}]), "missing operation"),
        (json!([{"target":"demo#Tools"}]), "expected operation shape"),
        (
            json!([{"target":"demo#GetItem"},{"target":"demo#GetItem"}]),
            "duplicate target",
        ),
    ] {
        let mut model = tools();
        model["shapes"]["demo#Tools"]["operations"] = operations;
        reject(&model, &settings(), &[expected]);
    }
    let mut model = tools();
    model["shapes"]["demo#GetItem"]["input"] = json!(null);
    reject(&model, &settings(), &["demo#GetItem input", "target"]);
    let mut model = tools();
    model["shapes"]["demo#GetItem"]["output"]["target"] = json!("demo#Tags");
    reject(
        &model,
        &settings(),
        &["demo#GetItem output", "demo#Tags", "structure"],
    );
}

#[test]
fn unknown_targets_and_unsupported_shapes_report_the_member() {
    for (target, expected) in [
        ("demo#Missing", "missing target"),
        ("smithy.api#Timestamp", "Timestamp"),
        ("smithy.api#BigInteger", "BigInteger"),
        ("demo#GetItemInput", "structure"),
        ("demo#Map", "map"),
        ("demo#Variant", "union"),
        ("demo#Choice", "enum"),
        ("demo#Sparse", "sparse"),
        ("demo#Nested", "nested list"),
        ("demo#Stream", "streaming"),
        ("demo#Recursive", "nested list"),
        ("demo#Broken", "missing list member"),
    ] {
        let mut model = tools();
        let shapes = &mut model["shapes"];
        shapes["demo#Map"] = json!({"type":"map"});
        shapes["demo#Variant"] = json!({"type":"union"});
        shapes["demo#Choice"] = json!({"type":"enum"});
        shapes["demo#Sparse"] = json!({"type":"list","traits":{"smithy.api#sparse":{}},
            "member":{"target":"smithy.api#String"}});
        shapes["demo#Nested"] = json!({"type":"list","member":{"target":"demo#Tags"}});
        shapes["demo#Recursive"] = json!({"type":"list","member":{"target":"demo#Recursive"}});
        shapes["demo#Stream"] = json!({"type":"blob","traits":{"smithy.api#streaming":{}}});
        shapes["demo#Broken"] = json!({"type":"list"});
        shapes["demo#GetItemOutput"]["members"]["payload"]["target"] = json!(target);
        reject(
            &model,
            &settings(),
            &[
                "demo#GetItem output",
                "demo#GetItemOutput$payload",
                target,
                expected,
            ],
        );
    }
}

#[test]
fn unsupported_or_malformed_traits_are_not_lost() {
    for (traits, expected) in [
        (json!(null), "traits object"),
        (json!({"smithy.api#required":false}), "@required"),
        (json!({"smithy.api#clientOptional":{}}), "clientOptional"),
        (json!({"smithy.api#default":true}), "default"),
        (
            json!({"smithplates.cli#arg":{"encoding":"base64"}}),
            "expected text",
        ),
    ] {
        let mut model = tools();
        model["shapes"]["demo#PutItemInput"]["members"]["dryRun"]["traits"] = traits;
        reject(
            &model,
            &settings(),
            &["demo#PutItem input", "demo#PutItemInput$dryRun", expected],
        );
    }
    let mut model = tools();
    model["shapes"]["demo#GetItemInput"]["mixins"] = json!([{"target":"demo#Base"}]);
    reject(
        &model,
        &settings(),
        &["demo#GetItemInput", "flatten mixins"],
    );
}

#[test]
fn document_and_blob_encodings_are_not_interchangeable() {
    for (field, encoding, expected) in [
        ("detail", "base64", "expected json"),
        ("payload", "json", "expected base64"),
        ("payload", "text", "expected base64"),
        ("detail", "text", "expected json"),
    ] {
        let mut model = tools();
        model["shapes"]["demo#PutItemInput"]["members"][field]["traits"]["smithplates.cli#arg"]["encoding"] =
            json!(encoding);
        reject(&model, &settings(), &["demo#PutItem", field, expected]);
    }
}
