mod common;

use common::{reject, tools};
use serde_json::{Value, json};
use smithplates_cli::{Binding, Encoding, Field, Input, Kind, Source, plan};

const ARG: &str = "smithplates.cli#arg";
const OPTION: &str = "smithplates.cli#option";
const FLAG: &str = "smithplates.cli#flag";
const REQUIRED: &str = "smithy.api#required";
const SELECT_ONE: &str = "smithplates.codegen.sql#sqlDeriveSelectOne";
const KEY: &str = "smithplates.codegen.sql#sqlPrimaryKey";

fn http_settings() -> Value {
    serde_json::from_str(include_str!("../examples/derive.json")).unwrap()
}

fn store() -> Value {
    serde_json::from_str(include_str!("../examples/sqlite/store.json")).unwrap()
}

fn sqlite_settings() -> Value {
    serde_json::from_str(include_str!("../examples/sqlite/settings.json")).unwrap()
}

#[test]
fn override_http_path_and_bindings_without_command() {
    let mut model = tools();
    let mut config = http_settings();
    config["derive"][0]["path"] = json!(["items", "remote", "fetch"]);
    let members = &mut model["shapes"]["demo#ReadItemInput"]["members"];
    members["key"]["traits"][ARG] = json!({"position":1});
    members["limit"]["traits"][OPTION] = json!({"long":"max","short":"m"});
    members["verbose"] = json!({"target":"smithy.api#Boolean","traits":{(FLAG):{"short":"v"}}});
    let commands = plan(&model, &config).unwrap().commands;
    assert_eq!(commands.len(), 3);
    let read = &commands[2];
    assert_eq!(read.operation, "demo#ReadItem");
    assert_eq!(read.source, Source::Http);
    assert_eq!(read.path, ["items", "remote", "fetch"]);
    assert_eq!(read.inputs[0].binding, Binding::Positional(1));
    assert_eq!(
        read.inputs[1].binding,
        Binding::Option {
            long: "max".into(),
            short: Some('m')
        }
    );
    assert_eq!(
        read.inputs[2].binding,
        Binding::Flag {
            long: "verbose".into(),
            short: Some('v')
        }
    );
}

#[test]
fn only_selected_http_operations_check_field_constraints() {
    let mut model = tools();
    let explicit = json!({"service":"demo#Tools"});
    let expected = plan(&model, &explicit).unwrap();
    model["shapes"]["demo#ReadItemInput"]["members"]["limit"]["traits"]["smithy.api#range"] =
        json!({"min":1});
    model["shapes"]["demo#DeleteItem"]["traits"]["smithy.api#sensitive"] = json!({});
    assert_eq!(plan(&model, &explicit).unwrap(), expected);
    reject(
        &model,
        &http_settings(),
        &[
            "demo#ReadItem input",
            "demo#ReadItemInput$limit",
            "smithy.api#range",
        ],
    );
}

#[test]
fn sqlite_checks_the_selected_sentinel_row_and_key() {
    for (location, id, value) in [
        (
            "/smithplates.codegen.sql#DerivedStruct",
            "smithy.api#sensitive",
            json!({}),
        ),
        ("/demo.store#Item", "smithy.api#sensitive", json!({})),
        (
            "/demo.store#Item/members/ownerId",
            "smithy.api#pattern",
            json!("^owner-"),
        ),
    ] {
        let mut model = store();
        model["shapes"].pointer_mut(location).unwrap()["traits"][id] = value;
        reject(&model, &sqlite_settings(), &["demo.store#FindItem", id]);
    }
}

#[test]
fn derived_and_explicit_commands_share_path_and_argument_checks() {
    let mut config = http_settings();
    config["derive"][0]["path"] = json!(["items", "get"]);
    reject(
        &tools(),
        &config,
        &["demo#ReadItem", "demo#GetItem", "duplicate"],
    );
    let mut model = tools();
    model["shapes"]["demo#ReadItemInput"]["members"]["limit"]["traits"][OPTION] =
        json!({"long":"key"});
    reject(
        &model,
        &http_settings(),
        &["demo#ReadItem", "duplicate long name --key"],
    );
    model["shapes"]["demo#ReadItemInput"]["members"]["limit"]["traits"] = json!({(FLAG):{}});
    assert!(plan(&model, &json!({"service":"demo#Tools"})).is_ok());
    reject(
        &model,
        &http_settings(),
        &["demo#ReadItemInput$limit", "@flag", "scalar Boolean"],
    );
}

#[test]
fn selected_resource_operations_belong_to_service() {
    let expected = plan(&tools(), &http_settings()).unwrap();
    let mut model = tools();
    let shapes = &mut model["shapes"];
    shapes["demo#Tools"]["operations"] = json!([]);
    shapes["demo#Tools"]["resources"] = json!([{"target":"demo#Parent"}]);
    shapes["demo#Parent"] = json!({
        "type":"resource", "resources":[{"target":"demo#Child"}],
        "collectionOperations":[{"target":"demo#GetItem"}]
    });
    shapes["demo#Child"] = json!({
        "type":"resource", "read":{"target":"demo#ReadItem"},
        "operations":[{"target":"demo#PutItem"}]
    });
    assert_eq!(plan(&model, &http_settings()).unwrap(), expected);
}

#[test]
fn unselected_http_writes_do_not_create_commands() {
    let mut model = tools();
    model["shapes"]["demo#Tools"]["operations"] = json!([{"target":"demo#DeleteItem"}]);
    reject(
        &model,
        &json!({"service":"demo#Tools"}),
        &["demo#Tools", "no commands"],
    );
    let mut config = http_settings();
    config["derive"][0]["operation"] = json!("demo#DeleteItem");
    reject(&model, &config, &["demo#DeleteItem", "GET"]);
}

#[test]
fn reject_invalid_or_ambiguous_selections() {
    let model = tools();
    let http = &http_settings()["derive"][0];
    for (derive, expected) in [
        (json!(null), "array"),
        (json!([null]), "object"),
        (json!([{}]), "operation"),
        (json!([http, http]), "duplicate selection"),
        (json!([{"operation":"ReadItem","kind":"http"}]), "absolute"),
        (
            json!([{"operation":"demo#GetItem","kind":"http"}]),
            "combine @command",
        ),
        (
            json!([{"operation":"demo#ReadItem","kind":"sqlite"}]),
            "sqlDeriveSelectOne",
        ),
        (json!([{"operation":"demo#ReadItem","kind":"grpc"}]), "kind"),
        (
            json!([{"operation":"demo#ReadItem","kind":"http","url":"x"}]),
            "unknown field",
        ),
        (
            json!([{"operation":"demo#ReadItem","kind":"http","path":null}]),
            "path",
        ),
        (
            json!([{"operation":"demo#ReadItem","kind":"http","path":["help"]}]),
            "reserved",
        ),
        (
            json!([{"operation":"demo#ReadItem","kind":"http","path":[]}]),
            "path",
        ),
    ] {
        reject(
            &model,
            &json!({"service":"demo#Tools","derive":derive}),
            &[expected],
        );
    }
    let mut outside = model;
    outside["shapes"]["demo#Tools"]["operations"] = json!([{"target":"demo#GetItem"}]);
    reject(
        &outside,
        &http_settings(),
        &["demo#ReadItem", "does not belong", "demo#Tools"],
    );
}

#[test]
fn single_integer_primary_key_is_a_required_option_and_matches_the_output() {
    let model = json!({
        "smithy":"2.0",
        "shapes":{
            "demo#ItemRepository":{"type":"service","operations":[{"target":"demo#GetItem"}],
                "traits":{"smithplates.codegen.sql#sqlService":{}}},
            "demo#GetItem":{"type":"operation",
                "input":{"target":"smithplates.codegen.sql#DerivedStruct"},
                "output":{"target":"demo#Item"},
                "traits":{(SELECT_ONE):{"targetTable":"demo#Item"}}},
            "demo#Item":{"type":"structure",
                "members":{"id":{"target":"smithy.api#Integer","traits":{(KEY):{},(REQUIRED):{}}}},
                "traits":{"smithplates.codegen.sql#sqlTable":{"name":"items"}}}
        }
    });
    let config = json!({"service":"demo#ItemRepository","derive":[{"operation":"demo#GetItem","kind":"sqlite"}]});
    let commands = plan(&model, &config).unwrap().commands;
    assert_eq!(commands.len(), 1);
    let command = &commands[0];
    assert_eq!(command.path, ["sqlite", "get-item"]);
    let id = Field {
        name: "id".into(),
        kind: Kind::Integer,
        required: true,
    };
    assert_eq!(
        command.inputs,
        [Input {
            field: id.clone(),
            encoding: Encoding::Text,
            binding: Binding::Option {
                long: "id".into(),
                short: None
            }
        }]
    );
    assert_eq!(command.outputs, [id]);
}

#[test]
fn sqlite_uses_every_key_and_preserves_row_requiredness() {
    let mut model = store();
    model["shapes"]["demo.store#Item"]["members"]["itemId"]["traits"]
        .as_object_mut()
        .unwrap()
        .remove(REQUIRED);
    let commands = plan(&model, &sqlite_settings()).unwrap().commands;
    assert_eq!(commands.len(), 1);
    let read = &commands[0];
    assert_eq!(read.source, Source::Sqlite);
    assert_eq!(read.path, ["store", "find"]);
    assert_eq!(read.inputs.len(), 2);
    assert!(read.inputs.iter().all(|arg| arg.field.required));
    assert_eq!(read.inputs[0].field.name, "ownerId");
    assert_eq!(read.inputs[0].binding, Binding::Positional(1));
    assert_eq!(read.inputs[1].field.name, "itemId");
    assert_eq!(
        read.inputs[1].binding,
        Binding::Option {
            long: "item-id".into(),
            short: Some('i')
        }
    );
    assert_eq!(read.outputs.len(), 4);
    assert_eq!(read.outputs[1].name, "itemId");
    assert!(!read.outputs[1].required);
}

#[test]
fn sqlite_boolean_keys_honor_flags_and_reject_conflicting_bindings() {
    let mut model = store();
    model["shapes"]["demo.store#Item"]["members"]["archived"]["traits"] =
        json!({(KEY):{}, (FLAG):{"short":"a"}});
    let read = &plan(&model, &sqlite_settings()).unwrap().commands[0];
    assert_eq!(read.inputs[1].field.name, "archived");
    assert!(read.inputs[1].field.required);
    assert_eq!(
        read.inputs[1].binding,
        Binding::Flag {
            long: "archived".into(),
            short: Some('a')
        }
    );
    assert!(!read.outputs[0].required);

    model["shapes"]["demo.store#Item"]["members"]["archived"]["traits"][OPTION] = json!({});
    reject(
        &model,
        &sqlite_settings(),
        &[
            "demo.store#FindItem",
            "demo.store#Item$archived",
            "conflict",
        ],
    );
}

#[test]
fn sqlite_cannot_plan_keyless_queries_or_writes() {
    let mut model = store();
    for key in ["ownerId", "itemId"] {
        model["shapes"]["demo.store#Item"]["members"][key]["traits"]
            .as_object_mut()
            .unwrap()
            .remove(KEY);
    }
    reject(
        &model,
        &sqlite_settings(),
        &["demo.store#FindItem", "demo.store#Item", "sqlPrimaryKey"],
    );
    let mut config = sqlite_settings();
    config["derive"][0]["operation"] = json!("demo.store#DeleteItem");
    reject(
        &store(),
        &config,
        &["demo.store#DeleteItem", "sqlDeriveSelectOne"],
    );
}

#[test]
fn sqlite_requires_one_unjoined_table_and_matching_output() {
    let mut model = store();
    model["shapes"]["demo.store#FindItem"]["output"]["target"] =
        json!("demo.store#DeleteItemOutput");
    reject(
        &model,
        &sqlite_settings(),
        &["output", "targetTable", "demo.store#Item"],
    );
    let mut model = store();
    model["shapes"]["demo.store#FindItem"]["traits"][SELECT_ONE]["joins"] =
        json!([{"table":"demo.store#Other"}]);
    reject(
        &model,
        &sqlite_settings(),
        &["demo.store#FindItem", "joins"],
    );
    let mut model = store();
    model["shapes"]["demo.store#FindItem"]["traits"]["smithplates.codegen.sql#sqlDeriveDelete"] =
        json!({});
    reject(
        &model,
        &sqlite_settings(),
        &["ambiguous", "sqlDeriveDelete"],
    );
    let mut model = store();
    model["shapes"]["demo.store#FindItem"]["input"]["target"] = json!("demo.store#Item");
    reject(&model, &sqlite_settings(), &["input", "DerivedStruct"]);
    let mut model = store();
    model["shapes"]["smithplates.codegen.sql#DerivedStruct"]["members"]["id"] =
        json!({"target":"smithy.api#Integer"});
    reject(&model, &sqlite_settings(), &["DerivedStruct", "empty"]);
}
