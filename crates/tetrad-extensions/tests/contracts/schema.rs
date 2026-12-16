//! JSON Schema (draft 2020-12) of what serde accepts for a model type. It is structural: the
//! limits that `validate()` checks (lengths, counts, ID patterns) are not in it.

use serde_json::{Map, Value, json};

use super::model::{Data, Def, Field, Model, Shape, Ty};

pub fn schema(model: &Model, root: &str, title: &str, comment: &str) -> Value {
    let names = model.reachable(&[root.to_owned()]);
    let defs: Map<String, Value> = names
        .iter()
        .map(|name| (name.clone(), def(&model.def(name))))
        .collect();
    json!({
        "$schema": "https://json-schema.org/draft/2020-12/schema",
        "$comment": comment,
        "title": title,
        "$ref": reference(root),
        "$defs": defs,
    })
}

fn reference(name: &str) -> String {
    format!("#/$defs/{name}")
}

fn def(def: &Def) -> Value {
    let mut schema = match &def.shape {
        Shape::String => json!({"type": "string"}),
        Shape::Struct {
            fields,
            flatten,
            deny_unknown,
        } => {
            let mut schema = object(&[], fields, *deny_unknown);
            if !flatten.is_empty() {
                let all: Vec<Value> = flatten
                    .iter()
                    .map(|n| json!({"$ref": reference(n)}))
                    .collect();
                schema["allOf"] = Value::Array(all);
            }
            schema
        }
        Shape::Enum {
            tag,
            variants,
            deny_unknown,
        } => {
            let one_of: Vec<Value> = variants
                .iter()
                .map(|variant| {
                    let wire = variant.wire.as_str();
                    let mut schema = match (tag, &variant.data) {
                        (None, Data::Unit) => json!({"const": wire}),
                        (None, Data::Newtype(ty)) => single(wire, ty_schema(ty)),
                        (None, Data::Struct(fields)) => {
                            single(wire, object(&[], fields, *deny_unknown))
                        }
                        (Some(tag), Data::Unit) => object(&[(tag, wire)], &[], *deny_unknown),
                        (Some(tag), Data::Struct(fields)) => {
                            object(&[(tag, wire)], fields, *deny_unknown)
                        }
                        (Some(_), Data::Newtype(_)) => unreachable!("the model refuses these"),
                    };
                    describe(&mut schema, variant.docs.as_deref());
                    schema
                })
                .collect();
            json!({"oneOf": one_of})
        }
    };
    describe(&mut schema, def.docs.as_deref());
    schema
}

/// `{"<key>": value}` and nothing else: one externally tagged variant.
fn single(key: &str, value: Value) -> Value {
    json!({
        "type": "object",
        "properties": {key: value},
        "required": [key],
        "additionalProperties": false,
    })
}

fn object(fixed: &[(&str, &str)], fields: &[Field], deny_unknown: bool) -> Value {
    let mut properties = Map::new();
    let mut required = Vec::new();
    for (key, value) in fixed {
        properties.insert((*key).to_owned(), json!({"const": value}));
        required.push(Value::from(*key));
    }
    for field in fields {
        let mut schema = ty_schema(&field.ty);
        describe(&mut schema, field.docs.as_deref());
        properties.insert(field.wire.clone(), schema);
        if !field.may_be_missing {
            required.push(Value::from(field.wire.as_str()));
        }
    }
    let mut schema = json!({"type": "object", "properties": properties});
    if !required.is_empty() {
        schema["required"] = Value::Array(required);
    }
    if deny_unknown {
        schema["additionalProperties"] = Value::Bool(false);
    }
    schema
}

fn ty_schema(ty: &Ty) -> Value {
    match ty {
        Ty::Bool => json!({"type": "boolean"}),
        Ty::String => json!({"type": "string"}),
        Ty::Semver => {
            json!({"type": "string", "description": "A semantic version, such as 1.2.0."})
        }
        Ty::Int { min, max } => {
            let mut schema = json!({"type": "integer"});
            if let Some(min) = min {
                schema["minimum"] = json!(min);
            }
            if let Some(max) = max {
                schema["maximum"] = json!(max);
            }
            schema
        }
        Ty::Float => json!({"type": "number"}),
        Ty::Json => json!({}),
        Ty::Option(inner) if **inner == Ty::Json => json!({}),
        Ty::Option(inner) => json!({"anyOf": [ty_schema(inner), {"type": "null"}]}),
        Ty::List(inner) => json!({"type": "array", "items": ty_schema(inner)}),
        Ty::Map { int_keys, value } => {
            let mut schema = json!({"type": "object", "additionalProperties": ty_schema(value)});
            if *int_keys {
                schema["propertyNames"] = json!({"pattern": "^[0-9]+$"});
            }
            schema
        }
        Ty::Named(name) => json!({"$ref": reference(name)}),
    }
}

/// Adds `description`, with hard-wrapped doc lines joined into paragraphs.
fn describe(schema: &mut Value, docs: Option<&str>) {
    let Some(docs) = docs else { return };
    let text = docs
        .split("\n\n")
        .map(|paragraph| {
            paragraph
                .lines()
                .map(str::trim)
                .collect::<Vec<_>>()
                .join(" ")
        })
        .collect::<Vec<_>>()
        .join("\n\n");
    schema["description"] = Value::String(text);
}

/// Checks `value` against `schema` for the keywords [`schema`] writes. `pattern` is not
/// checked. Returns where it fails.
pub fn check(root: &Value, schema: &Value, value: &Value, at: &str) -> Result<(), String> {
    let fail = |why: &str| Err(format!("{at}: {why}"));
    let Some(schema) = schema.as_object() else {
        return fail("schema is not an object");
    };
    for (keyword, rule) in schema {
        match keyword.as_str() {
            "$schema" | "$comment" | "$defs" | "title" | "description" | "propertyNames" => {}
            "$ref" => {
                let name = rule
                    .as_str()
                    .and_then(|r| r.strip_prefix("#/$defs/"))
                    .expect("local $ref");
                check(root, &root["$defs"][name], value, at)?;
            }
            "type" => {
                let ok = match rule.as_str().expect("type") {
                    "object" => value.is_object(),
                    "array" => value.is_array(),
                    "string" => value.is_string(),
                    "boolean" => value.is_boolean(),
                    "null" => value.is_null(),
                    "number" => value.is_number(),
                    "integer" => value.is_i64() || value.is_u64(),
                    other => panic!("type {other}"),
                };
                if !ok {
                    return fail(&format!("not {rule}"));
                }
            }
            "const" if value != rule => return fail(&format!("not {rule}")),
            "const" => {}
            "minimum" if value.as_f64() < rule.as_f64() => return fail("under minimum"),
            "maximum" if value.as_f64() > rule.as_f64() => return fail("over maximum"),
            "minimum" | "maximum" => {}
            "required" => {
                for key in rule.as_array().expect("required") {
                    let key = key.as_str().expect("key");
                    if value.as_object().is_some_and(|o| !o.contains_key(key)) {
                        return fail(&format!("missing {key}"));
                    }
                }
            }
            "properties" => {
                if let Some(object) = value.as_object() {
                    for (key, sub) in rule.as_object().expect("properties") {
                        if let Some(v) = object.get(key) {
                            check(root, sub, v, &format!("{at}.{key}"))?;
                        }
                    }
                }
            }
            "additionalProperties" => {
                if let Some(object) = value.as_object() {
                    let known = schema.get("properties").and_then(Value::as_object);
                    for (key, v) in object {
                        if known.is_some_and(|k| k.contains_key(key)) {
                            continue;
                        }
                        if *rule == Value::Bool(false) {
                            return fail(&format!("unknown field {key}"));
                        }
                        check(root, rule, v, &format!("{at}.{key}"))?;
                    }
                }
            }
            "items" => {
                if let Some(items) = value.as_array() {
                    for (i, v) in items.iter().enumerate() {
                        check(root, rule, v, &format!("{at}[{i}]"))?;
                    }
                }
            }
            "allOf" => {
                for sub in rule.as_array().expect("allOf") {
                    check(root, sub, value, at)?;
                }
            }
            "anyOf" => {
                let subs = rule.as_array().expect("anyOf");
                if !subs.iter().any(|sub| check(root, sub, value, at).is_ok()) {
                    return fail("matches no anyOf branch");
                }
            }
            "oneOf" => {
                let subs = rule.as_array().expect("oneOf");
                let hits = subs
                    .iter()
                    .filter(|sub| check(root, sub, value, at).is_ok())
                    .count();
                if hits != 1 {
                    return fail(&format!("matches {hits} oneOf branches"));
                }
            }
            other => panic!("check does not know keyword {other}"),
        }
    }
    Ok(())
}
