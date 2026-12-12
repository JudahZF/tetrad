//! TypeScript declarations of the wire model.
//!
//! One type serves both directions: a field is optional (`?`) when serde may leave it out of
//! output (`skip_serializing_if`) or take it as missing in input (`default`, `Option`).

use std::fmt::Write;

use super::model::{Data, Def, Field, Model, Shape, Ty};

pub fn declarations(model: &Model, names: &[String], header: &str) -> String {
    let mut out = String::new();
    for line in header.lines() {
        writeln!(out, "// {line}").unwrap();
    }
    out.push_str(
        "\n/** Any JSON value. */\nexport type JsonValue =\n  | null\n  | boolean\n  | number\n  | string\n  | JsonValue[]\n  | { [key: string]: JsonValue };\n",
    );
    for name in names {
        out.push('\n');
        def(&mut out, &model.def(name));
    }
    out
}

fn def(out: &mut String, def: &Def) {
    jsdoc(out, def.docs.as_deref(), "");
    let name = &def.name;
    match &def.shape {
        Shape::String => writeln!(out, "export type {name} = string;").unwrap(),
        Shape::Struct {
            fields, flatten, ..
        } if flatten.is_empty() => {
            writeln!(out, "export interface {name} {}", object(&[], fields, "")).unwrap();
        }
        Shape::Struct {
            fields, flatten, ..
        } => {
            writeln!(
                out,
                "export type {name} = {} & {};",
                object(&[], fields, ""),
                flatten.join(" & ")
            )
            .unwrap();
        }
        Shape::Enum { tag, variants, .. } => {
            writeln!(out, "export type {name} =").unwrap();
            for (i, variant) in variants.iter().enumerate() {
                jsdoc(out, variant.docs.as_deref(), "  ");
                let wire = string(&variant.wire);
                let member = match (tag, &variant.data) {
                    (None, Data::Unit) => wire,
                    (None, Data::Newtype(ty)) => {
                        format!("{{ {}: {} }}", key(&variant.wire), ts(ty))
                    }
                    (None, Data::Struct(fields)) => format!(
                        "{{ {}: {} }}",
                        key(&variant.wire),
                        object(&[], fields, "  ")
                    ),
                    (Some(tag), Data::Unit) => format!("{{ {}: {wire} }}", key(tag)),
                    (Some(tag), Data::Struct(fields)) => object(&[(key(tag), wire)], fields, "  "),
                    (Some(_), Data::Newtype(_)) => unreachable!("the model refuses these"),
                };
                let end = if i + 1 == variants.len() { ";" } else { "" };
                writeln!(out, "  | {member}{end}").unwrap();
            }
        }
    }
}

/// `{ ... }` with `fixed` members first; `indent` is the indent of the opening line.
fn object(fixed: &[(String, String)], fields: &[Field], indent: &str) -> String {
    if fixed.is_empty() && fields.is_empty() {
        return "{}".to_owned();
    }
    let mut out = String::from("{\n");
    let inner = format!("{indent}  ");
    for (name, value) in fixed {
        writeln!(out, "{inner}{name}: {value};").unwrap();
    }
    for field in fields {
        jsdoc(&mut out, field.docs.as_deref(), &inner);
        let optional = if field.optional() { "?" } else { "" };
        writeln!(
            out,
            "{inner}{}{optional}: {};",
            key(&field.wire),
            ts(&field.ty)
        )
        .unwrap();
    }
    out.push_str(indent);
    out.push('}');
    out
}

fn ts(ty: &Ty) -> String {
    match ty {
        Ty::Bool => "boolean".to_owned(),
        Ty::String | Ty::Semver => "string".to_owned(),
        Ty::Int { .. } | Ty::Float => "number".to_owned(),
        Ty::Json => "JsonValue".to_owned(),
        // `JsonValue` already has `null`.
        Ty::Option(inner) if **inner == Ty::Json => ts(inner),
        Ty::Option(inner) => format!("{} | null", ts(inner)),
        Ty::List(inner) => match **inner {
            Ty::Option(_) => format!("({})[]", ts(inner)),
            _ => format!("{}[]", ts(inner)),
        },
        Ty::Map { value, .. } => format!("{{ [key: string]: {} }}", ts(value)),
        Ty::Named(name) => name.clone(),
    }
}

/// A property name: bare when it is an identifier.
fn key(name: &str) -> String {
    let ident = name
        .chars()
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_' || c == '$')
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '$');
    if ident { name.to_owned() } else { string(name) }
}

fn string(text: &str) -> String {
    serde_json::to_string(text).expect("string")
}

fn jsdoc(out: &mut String, docs: Option<&str>, indent: &str) {
    let Some(docs) = docs else { return };
    let docs = docs.replace("*/", "*\\/");
    if !docs.contains('\n') {
        writeln!(out, "{indent}/** {docs} */").unwrap();
        return;
    }
    writeln!(out, "{indent}/**").unwrap();
    for line in docs.lines() {
        let line = format!("{indent} * {line}");
        writeln!(out, "{}", line.trim_end()).unwrap();
    }
    writeln!(out, "{indent} */").unwrap();
}
