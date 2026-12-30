//! Validate a Smithy 2.0 JSON projection and describe the selected CLI commands.

use serde::Serialize;
use serde_json::Value;

mod arguments;
mod bindings;
mod model;
mod selection;

/// Commands in lexicographic path order.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Plan {
    pub commands: Vec<Command>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Command {
    /// Absolute Smithy shape ID.
    pub operation: String,
    /// Command groups followed by the verb.
    pub path: Vec<String>,
    pub inputs: Vec<Input>,
    pub outputs: Vec<Field>,
    pub source: Source,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub enum Source {
    Explicit,
    Http,
    Sqlite,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Input {
    pub field: Field,
    pub binding: Binding,
    /// For lists this applies to one element at a time. Flags always use `Text`.
    pub encoding: Encoding,
}

/// Named bindings omit the leading dashes.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub enum Binding {
    /// One-based position within the command.
    Positional(usize),
    /// Takes an explicit value, including for scalar Booleans.
    Option { long: String, short: Option<char> },
    /// A scalar Boolean switch, e.g. `--verbose`.
    Flag { long: String, short: Option<char> },
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub enum Encoding {
    Text,
    Json,
    Base64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Field {
    /// Original Smithy member name.
    pub name: String,
    pub kind: Kind,
    pub required: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub enum Kind {
    String,
    Boolean,
    Byte,
    Short,
    Integer,
    Long,
    Float,
    Double,
    Blob,
    Document,
    List(Box<Kind>),
}

/// Collect `@command` operations and opt-in derivations for `settings.service`.
///
/// ```
/// use serde_json::json;
/// use smithplates_cli::{Source, plan};
///
/// let model = json!({
///     "smithy": "2.0",
///     "shapes": {
///         "demo#Tools": {"type":"service", "operations":[{"target":"demo#ListItems"}]},
///         "demo#ListItems": {
///             "type":"operation",
///             "traits":{"smithplates.cli#command":{"path":["items","list"]}}
///         }
///     }
/// });
/// let metadata = plan(&model, &json!({"service":"demo#Tools"}))?;
/// assert_eq!(metadata.commands[0].source, Source::Explicit);
/// assert_eq!(metadata.commands[0].path, ["items", "list"]);
/// # Ok::<(), String>(())
/// ```
///
/// # Errors
///
/// Returns a diagnostic if the selection, model or resulting CLI is ambiguous
/// or unsupported.
pub fn plan(model: &Value, settings: &Value) -> Result<Plan, String> {
    let shapes = model::projection(model)?;
    let mut commands = Vec::new();
    for (id, (source, path)) in selection::commands(shapes, settings)? {
        let (mut inputs, outputs) =
            bindings::resolve(shapes, &shapes[id], source).map_err(|e| format!("{id} {e}"))?;
        arguments::validate(&mut inputs).map_err(|e| format!("{id} input: {e}"))?;
        commands.push(Command {
            operation: id.into(),
            path,
            inputs,
            outputs,
            source,
        });
    }
    commands.sort_unstable_by(|a, b| a.path.cmp(&b.path));
    for pair in commands.windows(2) {
        let (a, b) = (&pair[0], &pair[1]);
        if b.path.starts_with(&a.path) {
            return Err(format!(
                "duplicate or ambiguous command paths: {} ({}) and {} ({})",
                a.path.join(" "),
                a.operation,
                b.path.join(" "),
                b.operation
            ));
        }
    }
    Ok(Plan { commands })
}
