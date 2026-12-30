mod common;

use common::{reject, tools};
use serde_json::{Value, json};
use smithplates_cli::{Binding, Encoding, Kind, Source, plan};

const COMMAND: &str = "smithplates.cli#command";
const ARG: &str = "smithplates.cli#arg";
const OPTION: &str = "smithplates.cli#option";
const FLAG: &str = "smithplates.cli#flag";
const REQUIRED: &str = "smithy.api#required";

fn settings() -> Value {
    serde_json::from_str(include_str!("../examples/settings.json")).unwrap()
}

#[test]
fn assembled_tools_have_stable_metadata() {
    let mut model = tools();
    let config = serde_json::from_str(include_str!("../examples/derive.json")).unwrap();
    let expected = plan(&model, &config).unwrap();
    assert_eq!(
        serde_json::to_string_pretty(&expected).unwrap() + "\n",
        include_str!("snapshots/tools.json")
    );
    model["shapes"]["demo#Tools"]["operations"]
        .as_array_mut()
        .unwrap()
        .reverse();
    assert_eq!(plan(&model, &config).unwrap(), expected);
    let explicit = plan(&model, &settings()).unwrap();
    assert_eq!(explicit.commands, expected.commands[1..]);
    assert!(
        explicit
            .commands
            .iter()
            .all(|cmd| cmd.source == Source::Explicit)
    );
}

#[test]
fn unselected_operations_and_other_services_do_not_contribute() {
    let mut model = tools();
    let expected = plan(&model, &settings()).unwrap();
    model["shapes"]["demo#DeleteItem"]["input"] = json!({"target": "demo#Missing"});
    model["shapes"]["other#Unrelated"] = json!({
        "type": "operation",
        "traits": { (COMMAND): {"path": ["items", "put"]} }
    });
    model["shapes"]["other#Service"] = json!({
        "type": "service", "operations": [{"target": "other#Unrelated"}]
    });
    assert_eq!(plan(&model, &settings()).unwrap(), expected);
}

#[test]
fn unit_and_missing_io_are_empty() {
    let mut model = tools();
    let op = &mut model["shapes"]["demo#GetItem"];
    op["input"] = json!({"target":"smithy.api#Unit"});
    op.as_object_mut().unwrap().remove("output");
    let command = &plan(&model, &settings()).unwrap().commands[0];
    assert!(command.inputs.is_empty() && command.outputs.is_empty());
}

#[test]
fn scalars_and_aliases_match_across_inputs_and_outputs() {
    for (name, kind, encoding) in [
        ("String", Kind::String, Encoding::Text),
        ("Boolean", Kind::Boolean, Encoding::Text),
        ("Byte", Kind::Byte, Encoding::Text),
        ("Short", Kind::Short, Encoding::Text),
        ("Integer", Kind::Integer, Encoding::Text),
        ("Long", Kind::Long, Encoding::Text),
        ("Float", Kind::Float, Encoding::Text),
        ("Double", Kind::Double, Encoding::Text),
        ("Document", Kind::Document, Encoding::Json),
        ("Blob", Kind::Blob, Encoding::Base64),
    ] {
        let mut model = tools();
        let shapes = &mut model["shapes"];
        shapes["demo#Alias"] = json!({"type":name.to_lowercase()});
        shapes["demo#GetItemInput"]["members"] = json!({
            "newValue": {"target":"demo#Alias", "traits":{(REQUIRED):{}, (OPTION):{"short":"n"}}},
            "oldValue": {"target":format!("smithy.api#{name}")}
        });
        shapes["demo#GetItem"]["output"]["target"] = json!("demo#GetItemInput");
        let command = &plan(&model, &settings()).unwrap().commands[0];
        assert_eq!(command.inputs.len(), 2);
        assert_eq!(command.outputs.len(), 2);
        for (arg, out) in command.inputs.iter().zip(&command.outputs) {
            assert_eq!(&arg.field, out);
            assert_eq!(out.kind, kind);
            assert_eq!(arg.encoding, encoding);
        }
        assert!(command.outputs[0].required);
        assert!(!command.outputs[1].required);
        assert_eq!(
            command.inputs[0].binding,
            Binding::Option {
                long: "new-value".into(),
                short: Some('n')
            }
        );
        if kind == Kind::Boolean {
            assert!(matches!(command.inputs[1].binding, Binding::Flag { .. }));
        } else {
            assert!(matches!(command.inputs[1].binding, Binding::Option { .. }));
        }
    }
}

#[test]
fn boolean_aliases_support_all_bindings_and_lists_default_to_options() {
    let mut model = tools();
    let shapes = &mut model["shapes"];
    shapes["demo#Switch"] = json!({"type":"boolean"});
    shapes["demo#Switches"] = json!({"type":"list","member":{"target":"demo#Switch"}});
    shapes["demo#GetItemInput"]["members"] = json!({
        "first": {"target":"demo#Switch", "traits":{(ARG):{"position":1,"encoding":"text"}}},
        "dryRun": {"target":"demo#Switch"},
        "enabled": {"target":"demo#Switch", "traits":{(OPTION):{}}},
        "verbose": {"target":"demo#Switch", "traits":{(FLAG):{"long":"all","short":"a"},(REQUIRED):{}}},
        "values": {"target":"demo#Switches"}
    });
    let inputs = &plan(&model, &settings()).unwrap().commands[0].inputs;
    assert!(inputs.iter().all(|input| input.encoding == Encoding::Text));
    assert!(inputs[1].field.required);
    assert_eq!(inputs[4].field.kind, Kind::List(Box::new(Kind::Boolean)));
    assert_eq!(
        inputs
            .iter()
            .map(|input| &input.binding)
            .collect::<Vec<_>>(),
        [
            &Binding::Positional(1),
            &Binding::Flag {
                long: "all".into(),
                short: Some('a')
            },
            &Binding::Flag {
                long: "dry-run".into(),
                short: None
            },
            &Binding::Option {
                long: "enabled".into(),
                short: None
            },
            &Binding::Option {
                long: "values".into(),
                short: None
            },
        ]
    );
}

#[test]
fn repeated_values_keep_element_encodings_and_requiredness() {
    for (name, kind, encoding) in [
        ("Blob", Kind::Blob, Encoding::Base64),
        ("Document", Kind::Document, Encoding::Json),
        ("Boolean", Kind::Boolean, Encoding::Text),
    ] {
        let mut model = tools();
        let shapes = &mut model["shapes"];
        shapes["demo#Tags"]["member"]["target"] = json!(format!("smithy.api#{name}"));
        let members = &mut shapes["demo#GetItemInput"]["members"];
        members["revision"]["target"] = json!("demo#Tags");
        members["revision"]["traits"][REQUIRED] = json!({});
        let result = plan(&model, &settings()).unwrap();
        let positional = &result.commands[0].inputs[1];
        let option = &result.commands[1].inputs[4];
        assert!(positional.field.required);
        assert!(!option.field.required);
        assert_eq!(positional.binding, Binding::Positional(2));
        assert!(matches!(option.binding, Binding::Option { .. }));
        assert_eq!(positional.field.kind, Kind::List(Box::new(kind)));
        assert_eq!(option.field.kind, positional.field.kind);
        assert_eq!((positional.encoding, option.encoding), (encoding, encoding));
    }
}

#[test]
fn path_duplicates_and_prefixes_report_both_operations() {
    for path in [
        json!(["items", "put"]),
        json!(["items"]),
        json!(["items", "put", "now"]),
    ] {
        let mut model = tools();
        model["shapes"]["demo#GetItem"]["traits"][COMMAND]["path"] = path;
        reject(
            &model,
            &settings(),
            &["demo#GetItem", "demo#PutItem", "ambiguous", "items put"],
        );
    }
}

#[test]
fn paths_require_explicit_valid_words() {
    for command in [
        json!(null),
        json!({}),
        json!({"path":"get"}),
        json!({"path":[]}),
        json!({"path":["get", "help"]}),
        json!({"path":["--get"]}),
        json!({"path":["get 1"]}),
        json!({"path":["GET"]}),
        json!({"path":[""]}),
        json!({"path":["get-"]}),
        json!({"path":["get",1]}),
        json!({"path":["get"], "unknown":true}),
    ] {
        let mut model = tools();
        model["shapes"]["demo#GetItem"]["traits"][COMMAND] = command;
        reject(&model, &settings(), &["demo#GetItem", "@command"]);
    }
}

#[test]
fn positional_metadata_requires_a_one_based_integer_and_matching_encoding() {
    for (arg, expected) in [
        (json!(null), "object"),
        (json!({"alias":"k"}), "unknown field"),
        (json!({"position":null}), "positive"),
        (json!({"position":0}), "positive"),
        (json!({"position":-1}), "positive"),
        (json!({"position":1.5}), "positive"),
        (json!({"position":"1"}), "positive"),
        (json!({"position":2147483648_u64}), "positive"),
        (json!({"position":1,"encoding":"json"}), "expected text"),
        (json!({"position":1,"encoding":null}), "expected text"),
    ] {
        let mut model = tools();
        model["shapes"]["demo#PutItemInput"]["members"]["key"]["traits"][ARG] = arg;
        reject(
            &model,
            &settings(),
            &[
                "demo#PutItem input",
                "demo#PutItemInput$key",
                "@arg",
                expected,
            ],
        );
    }
}

#[test]
fn legacy_named_arg_reports_how_to_migrate() {
    for arg in [
        json!({}),
        json!({"encoding":"text"}),
        json!({"long":"key"}),
        json!({"short":"k"}),
        json!({"position":1,"long":"key"}),
        json!({"position":1,"short":"k"}),
    ] {
        let mut model = tools();
        model["shapes"]["demo#PutItemInput"]["members"]["key"]["traits"][ARG] = arg;
        reject(
            &model,
            &settings(),
            &["$key", "@arg", "position", "@option", "@flag"],
        );
    }
}

#[test]
fn named_bindings_validate_their_fields_and_names() {
    for (value, expected) in [
        (json!(null), "object"),
        (json!({"alias":"k"}), "unknown field"),
        (json!({"position":1}), "unknown field"),
        (json!({"long":null}), "string"),
        (json!({"long":"-key"}), "invalid long"),
        (json!({"long":"my--key"}), "invalid long"),
        (json!({"long":"myKey"}), "invalid long"),
        (json!({"short":null}), "ASCII"),
        (json!({"short":"ab"}), "ASCII"),
        (json!({"short":"3"}), "ASCII"),
        (json!({"short":"ø"}), "ASCII"),
        (json!({"long":"help"}), "reserved"),
        (json!({"long":"version"}), "reserved"),
        (json!({"short":"h"}), "reserved"),
        (json!({"short":"V"}), "reserved"),
    ] {
        for (id, name) in [(OPTION, "@option"), (FLAG, "@flag")] {
            let mut model = tools();
            model["shapes"]["demo#PutItemInput"]["members"]["dryRun"]["traits"] =
                json!({(id):value});
            reject(
                &model,
                &settings(),
                &[
                    "demo#PutItem input",
                    "demo#PutItemInput$dryRun",
                    name,
                    expected,
                ],
            );
        }
    }
}

#[test]
fn flags_require_scalar_booleans_and_take_no_encoding() {
    for target in ["smithy.api#String", "demo#Tags"] {
        let mut model = tools();
        model["shapes"]["demo#Tags"]["member"]["target"] = json!("smithy.api#Boolean");
        model["shapes"]["demo#PutItemInput"]["members"]["dryRun"]["target"] = json!(target);
        reject(&model, &settings(), &["$dryRun", "@flag", "scalar Boolean"]);
    }
    let mut model = tools();
    model["shapes"]["demo#PutItemInput"]["members"]["dryRun"]["traits"][FLAG]["encoding"] =
        json!("text");
    reject(&model, &settings(), &["$dryRun", "@flag", "encoding"]);
}

#[test]
fn projected_members_cannot_combine_bindings() {
    for traits in [
        json!({(ARG):{"position":2}, (OPTION):{}}),
        json!({(ARG):{"position":2}, (FLAG):{}}),
        json!({(OPTION):{}, (FLAG):{}}),
        json!({(ARG):{"position":2}, (OPTION):{}, (FLAG):{}}),
    ] {
        let mut model = tools();
        model["shapes"]["demo#PutItemInput"]["members"]["dryRun"]["traits"] = traits;
        reject(
            &model,
            &settings(),
            &["demo#PutItem input", "demo#PutItemInput$dryRun", "conflict"],
        );
    }
}

#[test]
fn options_and_flags_share_long_and_short_names_including_implicit_names() {
    for (option, expected, other) in [
        (json!({"long":"dry-run"}), "--dry-run", "dryRun"),
        (json!({"short":"n"}), "-n", "dryRun"),
        (json!({"short":"t"}), "-t", "tags"),
        (json!({"long":"payload"}), "--payload", "payload"),
        (json!({"long":"verbose"}), "--verbose", "verbose"),
    ] {
        let mut model = tools();
        let members = &mut model["shapes"]["demo#PutItemInput"]["members"];
        members["verbose"] = json!({"target":"smithy.api#Boolean"});
        members["detail"]["traits"][OPTION] = option;
        reject(
            &model,
            &settings(),
            &["demo#PutItem", "duplicate", expected, "detail", other],
        );
    }
}

#[test]
fn explicit_names_can_avoid_reserved_names() {
    let mut model = tools();
    model["shapes"]["demo#PutItemInput"]["members"]["help"] = json!({
        "target":"smithy.api#String","traits":{(OPTION):{"long":"help-text","short":"H"}}
    });
    assert!(plan(&model, &settings()).is_ok());
}

#[test]
fn positions_are_contiguous_with_required_values_first_and_repetition_last() {
    for (revision, expected) in [(1, "duplicate position"), (3, "expected position 2")] {
        let mut model = tools();
        model["shapes"]["demo#GetItemInput"]["members"]["revision"]["traits"][ARG]["position"] =
            json!(revision);
        reject(
            &model,
            &settings(),
            &["demo#GetItem input", "revision", expected],
        );
    }
    let mut model = tools();
    let members = &mut model["shapes"]["demo#GetItemInput"]["members"];
    members["key"]["traits"]
        .as_object_mut()
        .unwrap()
        .remove(REQUIRED);
    members["revision"]["traits"][REQUIRED] = json!({});
    reject(
        &model,
        &settings(),
        &["required positional revision", "optional key"],
    );
    model["shapes"]["demo#GetItemInput"]["members"]["key"]["target"] = json!("demo#Tags");
    reject(
        &model,
        &settings(),
        &["repeated positional key", "must be last"],
    );
}

#[test]
fn operation_and_member_names_must_remain_distinct() {
    let mut model = tools();
    model["shapes"]["demo#Tools"]["operations"] =
        json!([{"target":"demo#GetItem"},{"target":"alt#Get_Item"}]);
    model["shapes"]["alt#Get_Item"] =
        json!({"type":"operation","traits":{(COMMAND):{"path":["different"]}}});
    reject(
        &model,
        &settings(),
        &["collision", "demo#GetItem", "alt#Get_Item"],
    );
    for side in ["Input", "Output"] {
        let mut model = tools();
        let id = format!("demo#GetItem{side}");
        let members = &mut model["shapes"][&id]["members"];
        members["nameTag"] = json!({"target":"smithy.api#String"});
        members["name_tag"] =
            json!({"target":"smithy.api#String","traits":{(OPTION):{"long":"other"}}});
        reject(
            &model,
            &settings(),
            &[&id, "nameTag", "name_tag", "collides"],
        );
    }
}
