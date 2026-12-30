use crate::{Field, Kind};
use heck::ToSnakeCase;
use serde_json::Value;
use std::collections::BTreeMap;

pub(crate) type Object = serde_json::Map<String, Value>;

pub(crate) fn projection(model: &Value) -> Result<&Object, String> {
    if model.get("smithy").and_then(Value::as_str) != Some("2.0") {
        return Err("expected a Smithy 2.0 JSON projection".into());
    }
    model
        .get("shapes")
        .and_then(Value::as_object)
        .ok_or_else(|| "expected a shapes object".into())
}

pub(crate) fn object<'a>(value: &'a Value, keys: &[&str]) -> Result<&'a Object, String> {
    let object = value.as_object().ok_or("expected an object")?;
    if let Some(key) = object.keys().find(|key| !keys.contains(&key.as_str())) {
        return Err(format!("unknown field {key:?}"));
    }
    Ok(object)
}

fn identifier(name: &str) -> bool {
    !name.starts_with(|c: char| c.is_ascii_digit())
        && !name.trim_start_matches('_').is_empty()
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

pub(crate) fn local_name(id: &str) -> Result<&str, String> {
    id.split_once('#')
        .filter(|(namespace, local)| namespace.split('.').all(identifier) && identifier(local))
        .map(|(_, local)| local)
        .ok_or_else(|| format!("expected an absolute Smithy shape ID, got {id:?}"))
}

pub(crate) fn target(reference: &Value) -> Result<&str, String> {
    let id = reference
        .get("target")
        .and_then(Value::as_str)
        .ok_or("expected a target shape ID")?;
    local_name(id)?;
    Ok(id)
}

pub(crate) fn shape<'a>(shapes: &'a Object, id: &str, kind: &str) -> Result<&'a Value, String> {
    let shape = shapes
        .get(id)
        .ok_or_else(|| format!("missing {kind} {id}"))?;
    if shape.get("type").and_then(Value::as_str) != Some(kind) {
        return Err(format!("expected {kind} shape {id}"));
    }
    flattened(shape, id)?;
    Ok(shape)
}

fn flattened(shape: &Value, id: &str) -> Result<(), String> {
    if let Some(mixins) = shape.get("mixins")
        && !mixins.as_array().is_some_and(Vec::is_empty)
    {
        return Err(format!("{id}: flatten mixins before planning commands"));
    }
    Ok(())
}

fn traits(node: &Value) -> Result<Option<&Object>, String> {
    match node.get("traits") {
        Some(Value::Object(traits)) => Ok(Some(traits)),
        Some(_) => Err("expected a traits object".into()),
        None => Ok(None),
    }
}

pub(crate) fn applied<'a>(node: &'a Value, id: &str) -> Result<Option<&'a Value>, String> {
    Ok(traits(node)?.and_then(|traits| traits.get(id)))
}

pub(crate) fn check_traits(value: &Value) -> Result<(), String> {
    let Some(traits) = traits(value)? else {
        return Ok(());
    };
    for id in [
        "smithy.api#default",
        "smithy.api#clientOptional",
        "smithy.api#streaming",
        "smithy.api#sparse",
        "smithy.api#enum",
        "smithy.api#range",
        "smithy.api#length",
        "smithy.api#pattern",
        "smithy.api#uniqueItems",
        "smithy.api#sensitive",
    ] {
        if traits.contains_key(id) {
            return Err(format!("unsupported trait {id}"));
        }
    }
    Ok(())
}

/// Only follow data references after selecting a command. Other operations
/// and the imported trait definitions may use constraints freely.
pub(crate) fn data_target<'a>(shapes: &Object, reference: &'a Value) -> Result<&'a str, String> {
    check_traits(reference)?;
    let id = target(reference)?;
    if let Some(shape) = shapes.get(id) {
        check_traits(shape).map_err(|e| format!("{id}: {e}"))?;
    }
    Ok(id)
}

fn type_name<'a>(shapes: &'a Object, id: &str) -> Result<&'a str, String> {
    let prelude = match id {
        "smithy.api#String" => Some("string"),
        "smithy.api#Boolean" => Some("boolean"),
        "smithy.api#Byte" => Some("byte"),
        "smithy.api#Short" => Some("short"),
        "smithy.api#Integer" => Some("integer"),
        "smithy.api#Long" => Some("long"),
        "smithy.api#Float" => Some("float"),
        "smithy.api#Double" => Some("double"),
        "smithy.api#Blob" => Some("blob"),
        "smithy.api#Document" => Some("document"),
        _ if id.starts_with("smithy.api#") => return Err(format!("unsupported target {id}")),
        _ => None,
    };
    let Some(shape) = shapes.get(id) else {
        return prelude.ok_or_else(|| format!("missing target {id}"));
    };
    flattened(shape, id)?;
    let declared = shape
        .get("type")
        .and_then(Value::as_str)
        .ok_or_else(|| format!("{id}: missing type"))?;
    if let Some(expected) = prelude
        && declared != expected
    {
        return Err(format!("{id}: expected type {expected}, got {declared}"));
    }
    Ok(declared)
}

fn kind(shapes: &Object, id: &str, list_element: bool) -> Result<Kind, String> {
    let ty = type_name(shapes, id)?;
    Ok(match ty {
        "string" => Kind::String,
        "boolean" => Kind::Boolean,
        "byte" => Kind::Byte,
        "short" => Kind::Short,
        "integer" => Kind::Integer,
        "long" => Kind::Long,
        "float" => Kind::Float,
        "double" => Kind::Double,
        "blob" => Kind::Blob,
        "document" => Kind::Document,
        "list" if !list_element => {
            let member = shapes[id]
                .get("member")
                .ok_or_else(|| format!("{id}: missing list member"))?;
            let element = data_target(shapes, member)
                .and_then(|target| kind(shapes, target, true))
                .map_err(|e| format!("{id}$member: {e}"))?;
            Kind::List(Box::new(element))
        }
        "list" => return Err(format!("unsupported nested list {id}")),
        _ => return Err(format!("unsupported target {id} ({ty})")),
    })
}

/// Read the projected structure for this side of the operation. The callback
/// adds input bindings only when reading command inputs.
pub(crate) fn fields<T>(
    shapes: &Object,
    operation: &Value,
    side: &str,
    mut convert: impl FnMut(Field, &Value) -> Result<T, String>,
) -> Result<Vec<T>, String> {
    let Some(reference) = operation.get(side) else {
        return Ok(Vec::new());
    };
    let id = data_target(shapes, reference)?;
    if id == "smithy.api#Unit" {
        return Ok(Vec::new());
    }
    if id == "smithplates.codegen.sql#DerivedStruct" {
        return Err(format!("{id} requires a selected SQLite key lookup"));
    }
    let Some(members) = shape(shapes, id, "structure")?.get("members") else {
        return Ok(Vec::new());
    };
    let members = members
        .as_object()
        .ok_or_else(|| format!("{id}: expected a members object"))?;
    let mut ordered: Vec<_> = members.iter().collect();
    ordered.sort_unstable_by_key(|(name, _)| *name);
    let mut names = BTreeMap::new();
    let mut fields = Vec::with_capacity(ordered.len());
    for (name, member) in ordered {
        let normalized = name.to_snake_case();
        if !identifier(name) {
            return Err(format!("{id}${name}: invalid member name"));
        }
        if let Some(other) = names.insert(normalized, name) {
            return Err(format!(
                "{id}${name}: member name collides with {id}${other}"
            ));
        }
        let field = field(shapes, name, member)
            .and_then(|field| convert(field, member))
            .map_err(|e| format!("{id}${name}: {e}"))?;
        fields.push(field);
    }
    Ok(fields)
}

fn field(shapes: &Object, name: &str, member: &Value) -> Result<Field, String> {
    let id = data_target(shapes, member)?;
    let required = applied(member, "smithy.api#required")?;
    if let Some(marker) = required {
        object(marker, &[]).map_err(|e| format!("@required: {e}"))?;
    }
    Ok(Field {
        name: name.into(),
        kind: kind(shapes, id, false)?,
        required: required.is_some(),
    })
}
