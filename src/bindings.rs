use crate::arguments::input;
use crate::model::{Object, applied, check_traits, data_target, fields, object, shape, target};
use crate::{Field, Input, Source};
use serde_json::Value;

const SELECT_ONE: &str = "smithplates.codegen.sql#sqlDeriveSelectOne";

pub(crate) fn resolve(
    shapes: &Object,
    op: &Value,
    source: Source,
) -> Result<(Vec<Input>, Vec<Field>), String> {
    check_traits(op)?;
    match source {
        Source::Sqlite => return sqlite(shapes, op),
        Source::Http => {
            let http = applied(op, "smithy.api#http")?.ok_or("HTTP requires @http")?;
            if http.get("method").and_then(Value::as_str) != Some("GET")
                || !http
                    .get("uri")
                    .and_then(Value::as_str)
                    .is_some_and(|uri| uri.starts_with('/'))
            {
                return Err("HTTP requires @http with method GET and an absolute URI path".into());
            }
        }
        Source::Explicit => {}
    }
    let inputs = fields(shapes, op, "input", input).map_err(|e| format!("input: {e}"))?;
    let outputs =
        fields(shapes, op, "output", |field, _| Ok(field)).map_err(|e| format!("output: {e}"))?;
    Ok((inputs, outputs))
}

/// SelectOne's input is a sentinel. Its actual parameters are the table key
/// members, required for a lookup even when the table generates their values.
fn sqlite(shapes: &Object, op: &Value) -> Result<(Vec<Input>, Vec<Field>), String> {
    let query = applied(op, SELECT_ONE)?.ok_or("SQLite requires @sqlDeriveSelectOne")?;
    if let Some(conflict) = op["traits"]
        .as_object()
        .into_iter()
        .flat_map(|traits| traits.keys())
        .find(|id| id.starts_with("smithplates.codegen.sql#sqlDerive") && *id != SELECT_ONE)
    {
        return Err(format!(
            "ambiguous SQLite query: {conflict} and @sqlDeriveSelectOne"
        ));
    }
    let query = object(query, &["targetTable", "joins"])
        .map_err(|e| format!("@sqlDeriveSelectOne: {e}"))?;
    if let Some(joins) = query.get("joins")
        && !joins.as_array().is_some_and(Vec::is_empty)
    {
        return Err("SQLite joins are unsupported".into());
    }
    let table = query
        .get("targetTable")
        .and_then(Value::as_str)
        .ok_or("missing targetTable")?;
    let sentinel = "smithplates.codegen.sql#DerivedStruct";
    if data_target(shapes, op.get("input").ok_or("missing SQLite input")?)? != sentinel {
        return Err(format!("SQLite input must be {sentinel}"));
    }
    if shapes.contains_key(sentinel)
        && let Some(members) = shape(shapes, sentinel, "structure")?.get("members")
        && !members.as_object().is_some_and(Object::is_empty)
    {
        return Err(format!("SQLite input {sentinel} must be empty"));
    }
    if target(op.get("output").ok_or("missing SQLite output")?)? != table {
        return Err(format!("SQLite output must match targetTable {table}"));
    }
    let row = shape(shapes, table, "structure")?;
    let table_name = applied(row, "smithplates.codegen.sql#sqlTable")?
        .and_then(|t| t.get("name"))
        .and_then(Value::as_str);
    if table_name.is_none_or(str::is_empty) {
        return Err(format!("{table} requires @sqlTable with a name"));
    }
    let mut inputs = Vec::new();
    let outputs = fields(shapes, op, "output", |field, member| {
        if let Some(marker) = applied(member, "smithplates.codegen.sql#sqlPrimaryKey")? {
            object(marker, &[]).map_err(|e| format!("@sqlPrimaryKey: {e}"))?;
            let mut key = field.clone();
            key.required = true;
            inputs.push(input(key, member)?);
        }
        Ok(field)
    })?;
    if inputs.is_empty() {
        return Err(format!("{table} has no @sqlPrimaryKey members"));
    }
    Ok((inputs, outputs))
}
