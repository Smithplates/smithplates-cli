use serde_json::Value;
use smithplates_cli::plan;

pub fn tools() -> Value {
    serde_json::from_str(include_str!("../../examples/tools.json")).unwrap()
}

pub fn reject(model: &Value, settings: &Value, context: &[&str]) {
    let error = plan(model, settings).unwrap_err();
    for part in context {
        assert!(error.contains(part), "expected {part:?} in {error:?}");
    }
}
