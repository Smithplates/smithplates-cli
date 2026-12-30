mod common;

use common::{reject, tools};
use serde_json::{Value, json};
use smithplates_cli::plan;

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
fn absolute_prelude_ids_are_targets_only() {
    for ty in ["smithy.api#String", "smithy.api#Integer", "smithy.api#Blob"] {
        let mut model = tools();
        let shapes = &mut model["shapes"];
        shapes["demo#Alias"] = json!({"type":ty});
        shapes["demo#GetItemInput"]["members"]["key"]["target"] = json!("demo#Alias");
        reject(
            &model,
            &settings(),
            &["demo#GetItemInput$key", "demo#Alias", ty],
        );
    }
    let mut model = tools();
    model["shapes"]["demo#BadElement"] = json!({"type":"smithy.api#String"});
    model["shapes"]["demo#Tags"]["member"]["target"] = json!("demo#BadElement");
    reject(
        &model,
        &settings(),
        &["demo#Tags$member", "demo#BadElement", "smithy.api#String"],
    );
}

#[test]
fn projected_prelude_declarations_must_match_their_ids() {
    let mut model = tools();
    let expected = plan(&model, &settings()).unwrap();
    model["shapes"]["smithy.api#String"] = json!({"type":"string"});
    assert_eq!(plan(&model, &settings()).unwrap(), expected);
    model["shapes"]["smithy.api#String"]["type"] = json!("integer");
    reject(
        &model,
        &settings(),
        &["smithy.api#String", "expected type string", "integer"],
    );
}

#[test]
fn constraints_on_selected_members_and_aliases_are_diagnosed() {
    for (structure, member, ty, id, value) in [
        (
            "demo#GetItemInput",
            "revision",
            "long",
            "smithy.api#range",
            json!({"min":1}),
        ),
        (
            "demo#GetItemOutput",
            "payload",
            "blob",
            "smithy.api#length",
            json!({"max":64}),
        ),
        (
            "demo#PutItemInput",
            "key",
            "string",
            "smithy.api#pattern",
            json!("^[A-Z]+$"),
        ),
        (
            "demo#PutItemOutput",
            "accepted",
            "boolean",
            "smithy.api#sensitive",
            json!({}),
        ),
    ] {
        let location = format!("{structure}${member}");
        let mut model = tools();
        model["shapes"][structure]["members"][member]["traits"][id] = value.clone();
        reject(&model, &settings(), &[&location, id]);

        let mut model = tools();
        model["shapes"]["demo#Alias"] = json!({"type":ty, "traits":{(id):value}});
        model["shapes"][structure]["members"][member]["target"] = json!("demo#Alias");
        reject(&model, &settings(), &[&location, "demo#Alias", id]);
    }
}

#[test]
fn check_list_fields_lists_elements_and_element_targets() {
    for (location, id, value) in [
        (
            "/demo#GetItemOutput/members/tags",
            "smithy.api#length",
            json!({"min":1}),
        ),
        ("/demo#Tags", "smithy.api#uniqueItems", json!({})),
        ("/demo#Tags", "smithy.api#sensitive", json!({})),
        ("/demo#Tags/member", "smithy.api#pattern", json!("^tag-")),
        ("/demo#Tags/member", "smithy.api#sensitive", json!({})),
        ("/demo#Tag", "smithy.api#length", json!({"max":20})),
        ("/demo#Tag", "smithy.api#sensitive", json!({})),
    ] {
        let mut model = tools();
        let shapes = &mut model["shapes"];
        shapes["demo#Tag"] = json!({"type":"string"});
        shapes["demo#Tags"]["member"]["target"] = json!("demo#Tag");
        shapes.pointer_mut(location).unwrap()["traits"][id] = value;
        reject(
            &model,
            &settings(),
            &["demo#GetItem output", "demo#GetItemOutput$tags", id],
        );
    }
}

#[test]
fn sensitive_containers_and_projected_prelude_targets_are_rejected() {
    for shape in [
        "demo#GetItem",
        "demo#GetItemInput",
        "demo#GetItemOutput",
        "smithy.api#String",
    ] {
        let mut model = tools();
        model["shapes"]["smithy.api#String"] = json!({"type":"string"});
        model["shapes"][shape]["traits"]["smithy.api#sensitive"] = json!({});
        reject(
            &model,
            &settings(),
            &["demo#GetItem", shape, "smithy.api#sensitive"],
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
            json!({"smithplates.cli#option":{"encoding":"base64"}}),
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
        for traits in [
            json!({"smithplates.cli#arg":{"position":2,"encoding":encoding}}),
            json!({"smithplates.cli#option":{"encoding":encoding}}),
        ] {
            let mut model = tools();
            model["shapes"]["demo#PutItemInput"]["members"][field]["traits"] = traits;
            reject(&model, &settings(), &["demo#PutItem", field, expected]);
        }
    }
}
