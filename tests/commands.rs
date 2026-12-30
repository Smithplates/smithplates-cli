mod common;

use common::{reject, tools};
use serde_json::{Value, json};
use smithplates_cli::{Binding, Encoding, Kind, Source, plan};

const COMMAND: &str = "smithplates.cli#command";
const ARG: &str = "smithplates.cli#arg";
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
            "newValue": {"target":"demo#Alias", "traits":{(REQUIRED):{}, (ARG):{"short":"n"}}},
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
            Binding::Flag {
                long: "new-value".into(),
                short: Some('n')
            }
        );
    }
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
        let flag = &result.commands[1].inputs[4];
        assert!(positional.field.required);
        assert!(!flag.field.required);
        assert_eq!(positional.binding, Binding::Positional(2));
        assert_eq!(positional.field.kind, Kind::List(Box::new(kind)));
        assert_eq!(flag.field.kind, positional.field.kind);
        assert_eq!((positional.encoding, flag.encoding), (encoding, encoding));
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
fn invalid_argument_metadata_reports_operation_structure_and_member() {
    for (arg, expected) in [
        (json!(null), "object"),
        (json!({"alias":"k"}), "unknown field"),
        (json!({"position":1, "long":"key"}), "cannot be combined"),
        (json!({"position":1, "short":"k"}), "cannot be combined"),
        (json!({"position":0}), "positive"),
        (json!({"position":-1}), "positive"),
        (json!({"position":1.5}), "positive"),
        (json!({"position":"1"}), "positive"),
        (json!({"long":null}), "string"),
        (json!({"long":"-key"}), "invalid long"),
        (json!({"long":"my--key"}), "invalid long"),
        (json!({"long":"myKey"}), "invalid long"),
        (json!({"short":"ab"}), "ASCII"),
        (json!({"short":"3"}), "ASCII"),
        (json!({"short":"ø"}), "ASCII"),
        (json!({"long":"help"}), "reserved"),
        (json!({"long":"version"}), "reserved"),
        (json!({"short":"h"}), "reserved"),
        (json!({"short":"V"}), "reserved"),
        (json!({"encoding":"json"}), "expected text"),
        (json!({"encoding":"base64"}), "expected text"),
        (json!({"encoding":"utf8"}), "incompatible"),
    ] {
        let mut model = tools();
        model["shapes"]["demo#PutItemInput"]["members"]["key"]["traits"][ARG] = arg;
        reject(
            &model,
            &settings(),
            &["demo#PutItem input", "demo#PutItemInput$key", expected],
        );
    }
}

#[test]
fn flags_must_be_unique_including_implicit_names() {
    for (arg, expected) in [
        (json!({"long":"dry-run"}), "--dry-run"),
        (json!({"short":"t"}), "-t"),
        (json!({"long":"payload"}), "--payload"),
    ] {
        let mut model = tools();
        model["shapes"]["demo#PutItemInput"]["members"]["detail"]["traits"][ARG] = arg;
        reject(
            &model,
            &settings(),
            &["demo#PutItem", "duplicate flag", expected, "detail"],
        );
    }
}

#[test]
fn explicit_names_can_avoid_reserved_flags() {
    let mut model = tools();
    model["shapes"]["demo#PutItemInput"]["members"]["help"] = json!({
        "target":"smithy.api#String","traits":{(ARG):{"long":"help-text","short":"H"}}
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
            json!({"target":"smithy.api#String","traits":{(ARG):{"long":"other"}}});
        reject(
            &model,
            &settings(),
            &[&id, "nameTag", "name_tag", "collides"],
        );
    }
}
