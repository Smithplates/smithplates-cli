use crate::Source;
use crate::arguments::valid_name;
use crate::model::{Object, applied, local_name, object, shape, target};
use heck::{ToKebabCase, ToSnakeCase, ToUpperCamelCase};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

type Selections<'a> = BTreeMap<&'a str, (Source, Vec<String>)>;

pub(crate) fn commands<'a>(
    shapes: &'a Object,
    settings: &'a Value,
) -> Result<Selections<'a>, String> {
    let settings =
        object(settings, &["service", "derive"]).map_err(|e| format!("settings: {e}"))?;
    let service = settings
        .get("service")
        .and_then(Value::as_str)
        .ok_or("settings.service must be a shape ID")?;
    local_name(service).map_err(|e| format!("settings.service: {e}"))?;
    let operations = operations(shapes, service)?;
    let mut selected = BTreeMap::new();
    if let Some(derive) = settings.get("derive") {
        for (i, entry) in derive
            .as_array()
            .ok_or("settings.derive must be an array")?
            .iter()
            .enumerate()
        {
            let (id, source, path) =
                derived(entry).map_err(|e| format!("settings.derive[{i}]: {e}"))?;
            if !operations.contains(id) {
                return Err(format!(
                    "settings.derive[{i}]: operation {id} does not belong to service {service}"
                ));
            }
            if selected.insert(id, (source, path)).is_some() {
                return Err(format!("settings.derive[{i}]: duplicate selection of {id}"));
            }
        }
    }
    for id in operations {
        let op = shape(shapes, id, "operation")?;
        if let Some(trait_value) =
            applied(op, "smithplates.cli#command").map_err(|e| format!("{id}: {e}"))?
        {
            let path = explicit(trait_value).map_err(|e| format!("{id} @command: {e}"))?;
            if selected.insert(id, (Source::Explicit, path)).is_some() {
                return Err(format!("{id}: cannot combine @command and derive"));
            }
        }
    }
    if selected.is_empty() {
        return Err(format!(
            "service {service} has no commands; add @command or select an operation in derive"
        ));
    }
    let mut methods = BTreeMap::new();
    let mut types = BTreeMap::new();
    for &id in selected.keys() {
        let name = local_name(id)?;
        if let Some(other) = methods
            .insert(name.to_snake_case(), id)
            .or_else(|| types.insert(name.to_upper_camel_case(), id))
        {
            return Err(format!("operation name collision: {other} and {id}"));
        }
    }
    Ok(selected)
}

fn explicit(command: &Value) -> Result<Vec<String>, String> {
    let command = object(command, &["path"])?;
    path(command.get("path").ok_or("missing path")?)
}

fn derived(entry: &Value) -> Result<(&str, Source, Vec<String>), String> {
    let entry = object(entry, &["operation", "kind", "path"])?;
    let id = entry
        .get("operation")
        .and_then(Value::as_str)
        .ok_or("expected an operation ID")?;
    let name = local_name(id)?;
    let (source, group) = match entry.get("kind").and_then(Value::as_str) {
        Some("http") => (Source::Http, "http"),
        Some("sqlite") => (Source::Sqlite, "sqlite"),
        _ => return Err(format!("{id}: expected kind \"http\" or \"sqlite\"")),
    };
    let path = match entry.get("path") {
        Some(value) => path(value).map_err(|e| format!("{id}: {e}"))?,
        None => {
            let verb = name.to_kebab_case();
            segment(&verb).map_err(|e| format!("{id}: {e}; override path"))?;
            vec![group.into(), verb]
        }
    };
    Ok((id, source, path))
}

fn path(value: &Value) -> Result<Vec<String>, String> {
    let words = value
        .as_array()
        .filter(|a| !a.is_empty())
        .ok_or("path must be a nonempty array")?;
    words
        .iter()
        .map(|word| {
            let word = word.as_str().ok_or("expected a string path segment")?;
            segment(word)?;
            Ok(word.to_owned())
        })
        .collect()
}

fn segment(word: &str) -> Result<(), String> {
    if !valid_name(word) {
        return Err(format!(
            "invalid path segment {word:?}; expected kebab case"
        ));
    }
    if word == "help" {
        return Err("path segment \"help\" is reserved by clap".into());
    }
    Ok(())
}

/// Walk the selected service's resource closure without recursing into members.
fn operations<'a>(shapes: &'a Object, service: &str) -> Result<BTreeSet<&'a str>, String> {
    let root = shape(shapes, service, "service")?;
    let mut ops = references(root, service, "operations")?;
    let mut resources = references(root, service, "resources")?;
    let mut seen = BTreeSet::new();
    while let Some(id) = resources.pop_first() {
        if !seen.insert(id) {
            continue;
        }
        let resource = shape(shapes, id, "resource")?;
        resources.extend(references(resource, id, "resources")?);
        ops.extend(references(resource, id, "operations")?);
        ops.extend(references(resource, id, "collectionOperations")?);
        for slot in ["create", "put", "read", "update", "delete", "list"] {
            if let Some(reference) = resource.get(slot) {
                ops.insert(target(reference).map_err(|e| format!("{id}.{slot}: {e}"))?);
            }
        }
    }
    Ok(ops)
}

fn references<'a>(shape: &'a Value, id: &str, slot: &str) -> Result<BTreeSet<&'a str>, String> {
    let mut ids = BTreeSet::new();
    if let Some(value) = shape.get(slot) {
        let refs = value
            .as_array()
            .ok_or_else(|| format!("{id}.{slot}: expected an array"))?;
        for (i, reference) in refs.iter().enumerate() {
            let target = target(reference).map_err(|e| format!("{id}.{slot}[{i}]: {e}"))?;
            if !ids.insert(target) {
                return Err(format!("{id}.{slot}: duplicate target {target}"));
            }
        }
    }
    Ok(ids)
}
