use crate::model::{Object, applied, object};
use crate::{Binding, Encoding, Field, Input, Kind};
use heck::ToKebabCase;
use serde_json::Value;
use std::cmp::Ordering;
use std::collections::BTreeMap;

pub(crate) fn valid_name(name: &str) -> bool {
    name.starts_with(|c: char| c.is_ascii_lowercase())
        && name.split('-').all(|word| {
            !word.is_empty()
                && word
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        })
}

pub(crate) fn input(field: Field, member: &Value) -> Result<Input, String> {
    let arg = applied(member, "smithplates.cli#arg")?;
    let option = applied(member, "smithplates.cli#option")?;
    let flag = applied(member, "smithplates.cli#flag")?;
    let (binding, encoding) = match (arg, option, flag) {
        (Some(value), None, None) => positional(&field.kind, value),
        (None, Some(value), None) => named_option(&field, value),
        (None, None, Some(value)) => boolean_flag(&field, value),
        (None, None, None) => {
            let defaults = Value::Object(Object::new());
            if field.kind == Kind::Boolean {
                boolean_flag(&field, &defaults)
            } else {
                named_option(&field, &defaults)
            }
        }
        _ => Err("conflicting bindings: use only one of @arg, @option or @flag".into()),
    }?;
    Ok(Input {
        field,
        binding,
        encoding,
    })
}

fn positional(kind: &Kind, value: &Value) -> Result<(Binding, Encoding), String> {
    const USAGE: &str = "@arg requires position and cannot have long or short; \
                         use @option for named values or @flag for Boolean switches";
    if value.get("long").is_some() || value.get("short").is_some() {
        return Err(USAGE.into());
    }
    let arg = object(value, &["position", "encoding"]).map_err(|e| format!("@arg: {e}"))?;
    let position = arg
        .get("position")
        .ok_or(USAGE)?
        .as_u64()
        .filter(|n| (1..=i32::MAX as u64).contains(n))
        .ok_or("@arg position must be a positive Integer")?;
    let encoding = encoding(kind, arg, "@arg")?;
    Ok((Binding::Positional(position as usize), encoding))
}

fn named_option(field: &Field, value: &Value) -> Result<(Binding, Encoding), String> {
    let option =
        object(value, &["long", "short", "encoding"]).map_err(|e| format!("@option: {e}"))?;
    let (long, short) = names(&field.name, option).map_err(|e| format!("@option: {e}"))?;
    let encoding = encoding(&field.kind, option, "@option")?;
    Ok((Binding::Option { long, short }, encoding))
}

fn boolean_flag(field: &Field, value: &Value) -> Result<(Binding, Encoding), String> {
    let flag = object(value, &["long", "short"]).map_err(|e| format!("@flag: {e}"))?;
    if field.kind != Kind::Boolean {
        return Err("@flag requires a scalar Boolean; use @option for named values".into());
    }
    let (long, short) = names(&field.name, flag).map_err(|e| format!("@flag: {e}"))?;
    Ok((Binding::Flag { long, short }, Encoding::Text))
}

fn encoding(kind: &Kind, args: &Object, annotation: &str) -> Result<Encoding, String> {
    let element = match kind {
        Kind::List(inner) => inner.as_ref(),
        scalar => scalar,
    };
    let (encoding, name) = match element {
        Kind::Blob => (Encoding::Base64, "base64"),
        Kind::Document => (Encoding::Json, "json"),
        _ => (Encoding::Text, "text"),
    };
    if let Some(value) = args.get("encoding")
        && value.as_str() != Some(name)
    {
        return Err(format!(
            "incompatible {annotation} encoding {value} for {element:?}; expected {name}"
        ));
    }
    Ok(encoding)
}

fn names(name: &str, args: &Object) -> Result<(String, Option<char>), String> {
    let long = match args.get("long") {
        Some(value) => value.as_str().ok_or("long must be a string")?.to_owned(),
        None => name.to_kebab_case(),
    };
    if !valid_name(&long) {
        return Err(format!(
            "invalid long name {long:?}; expected kebab case without --"
        ));
    }
    if matches!(long.as_str(), "help" | "version") {
        return Err(format!("--{long} is reserved by clap"));
    }
    let short = match args.get("short") {
        None => None,
        Some(value) => {
            let alias = value
                .as_str()
                .and_then(|s| s.parse::<char>().ok())
                .filter(char::is_ascii_alphabetic)
                .ok_or("short must be one ASCII letter")?;
            if matches!(alias, 'h' | 'V') {
                return Err(format!("-{alias} is reserved by clap"));
            }
            Some(alias)
        }
    };
    Ok((long, short))
}

pub(crate) fn validate(inputs: &mut [Input]) -> Result<(), String> {
    use Binding::{Flag, Positional};
    inputs.sort_by(|a, b| match (&a.binding, &b.binding) {
        (Positional(a), Positional(b)) => a.cmp(b),
        (Positional(_), _) => Ordering::Less,
        (_, Positional(_)) => Ordering::Greater,
        (
            Binding::Option { long: a, .. } | Flag { long: a, .. },
            Binding::Option { long: b, .. } | Flag { long: b, .. },
        ) => a.cmp(b),
    });
    let mut longs = BTreeMap::new();
    let mut shorts = BTreeMap::new();
    let mut previous: Option<&Input> = None;
    for (i, input) in inputs.iter().enumerate() {
        let name = &input.field.name;
        match &input.binding {
            Positional(position) => {
                if let Some(prev) = previous {
                    let other = &prev.field.name;
                    if prev.binding == input.binding {
                        return Err(format!(
                            "duplicate position {position} for {other} and {name}"
                        ));
                    }
                    if matches!(prev.field.kind, Kind::List(_)) {
                        return Err(format!(
                            "repeated positional {other} must be last; found {name}"
                        ));
                    }
                    if input.field.required && !prev.field.required {
                        return Err(format!(
                            "required positional {name} follows optional {other}"
                        ));
                    }
                }
                if *position != i + 1 {
                    return Err(format!(
                        "{name}: expected position {}, got {position}",
                        i + 1
                    ));
                }
                previous = Some(input);
            }
            Binding::Option { long, short } | Flag { long, short } => {
                if let Some(other) = longs.insert(long, name) {
                    return Err(format!(
                        "duplicate long name --{long} for {other} and {name}"
                    ));
                }
                if let Some(alias) = short
                    && let Some(other) = shorts.insert(alias, name)
                {
                    return Err(format!(
                        "duplicate short name -{alias} for {other} and {name}"
                    ));
                }
            }
        }
    }
    Ok(())
}
