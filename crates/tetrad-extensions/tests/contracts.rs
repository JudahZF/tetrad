//! SDK wire contracts, generated from the serde types (the source of truth) on the build host:
//!
//! - `sdk/generated/protocol.d.ts`: TypeScript types of every serde type in `src/protocol.rs`
//!   and the types they use.
//! - `sdk/generated/manifest.schema.json`: JSON Schema of `tetrad-extension.json`
//!   (`manifest::Manifest`).
//!
//! The test reads the Rust sources with `syn`; nothing here is in the device binary. It fails
//! when a generated file is out of date. Update them with:
//!
//! ```sh
//! TETRAD_UPDATE_CONTRACTS=1 cargo test --locked -p tetrad-extensions --test contracts
//! ```
//!
//! Type-check the declarations with `tsc --strict --noEmit sdk/generated/protocol.d.ts`.

mod contracts {
    pub mod model;
    pub mod schema;
    pub mod ts;
}

use std::fs;
use std::path::{Path, PathBuf};

use contracts::model::Model;
use serde_json::Value;
use tetrad_extensions::manifest::Manifest;

const UPDATE: &str = "TETRAD_UPDATE_CONTRACTS";

fn crate_dir() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

fn repo() -> PathBuf {
    crate_dir().join("../..")
}

fn model() -> Model {
    let dir = crate_dir();
    Model::read(&[
        ("protocol", &dir.join("src/protocol.rs")),
        ("manifest", &dir.join("src/manifest.rs")),
        ("theme-spec", &dir.join("../tetrad-theme/src/spec.rs")),
        ("theme", &dir.join("../tetrad-theme/src/lib.rs")),
        ("qcdsp", &dir.join("../../qcdsp/crates/qcdsp/src/graph.rs")),
    ])
}

fn header(source: &str) -> String {
    format!(
        "@generated from {source} by crates/tetrad-extensions/tests/contracts.rs. Do not edit.\n\
         Update: {UPDATE}=1 cargo test --locked -p tetrad-extensions --test contracts"
    )
}

fn manifest_schema(model: &Model) -> Value {
    contracts::schema::schema(
        model,
        "Manifest",
        "Tetrad extension manifest",
        &header("crates/tetrad-extensions/src/manifest.rs").replace('\n', " "),
    )
}

/// `(path from the repo root, contents)` of every generated file.
fn generated() -> Vec<(&'static str, String)> {
    let model = model();
    let protocol = model.reachable(&model.order["protocol"]);
    let ts = contracts::ts::declarations(
        &model,
        &protocol,
        &header("crates/tetrad-extensions/src/protocol.rs"),
    );
    let schema = serde_json::to_string_pretty(&manifest_schema(&model)).expect("schema") + "\n";
    vec![
        ("sdk/generated/protocol.d.ts", ts),
        ("sdk/generated/manifest.schema.json", schema),
    ]
}

#[test]
fn generated_files_match_the_rust_types() {
    let update = std::env::var_os(UPDATE).is_some_and(|v| v == "1");
    let mut stale = Vec::new();
    for (path, text) in generated() {
        let file = repo().join(path);
        if update {
            fs::create_dir_all(file.parent().expect("parent")).expect("mkdir");
            fs::write(&file, &text).unwrap_or_else(|e| panic!("{path}: {e}"));
        } else if fs::read_to_string(&file).ok().as_deref() != Some(text.as_str()) {
            stale.push(path);
        }
    }
    assert!(
        stale.is_empty(),
        "out of date: {stale:?}. Run {UPDATE}=1 cargo test --locked -p tetrad-extensions --test contracts"
    );
}

#[test]
fn generation_is_deterministic() {
    assert_eq!(generated(), generated());
}

#[test]
fn declarations_never_use_any() {
    for (path, text) in generated() {
        let code = text.lines().filter(|l| {
            let l = l.trim_start();
            !(l.starts_with("//") || l.starts_with("/**") || l.starts_with('*'))
        });
        for line in code {
            let words = line.split(|c: char| !c.is_ascii_alphanumeric() && c != '_');
            assert!(!words.into_iter().any(|w| w == "any"), "{path}: {line}");
        }
    }
}

/// Every `tetrad-extension.json` under `extensions/`.
fn repo_manifests() -> Vec<(PathBuf, Value)> {
    fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
        for entry in fs::read_dir(dir).expect("read_dir").flatten() {
            let path = entry.path();
            if path.is_dir() && entry.file_name() != "node_modules" {
                walk(&path, out);
            } else if entry.file_name() == "tetrad-extension.json" {
                out.push(path);
            }
        }
    }
    let mut paths = Vec::new();
    walk(&repo().join("extensions"), &mut paths);
    paths.sort();
    paths
        .into_iter()
        .map(|path| {
            let value = serde_json::from_slice(&fs::read(&path).expect("read")).expect("json");
            (path, value)
        })
        .collect()
}

/// Copies of `value` with one key removed or one unknown key added, at every object.
fn mutants(value: &Value) -> Vec<Value> {
    fn at<'a>(value: &'a mut Value, path: &[String]) -> &'a mut Value {
        path.iter().fold(value, |v, key| match v {
            Value::Array(items) => &mut items[key.parse::<usize>().expect("index")],
            other => &mut other[key.as_str()],
        })
    }
    fn objects(value: &Value, path: Vec<String>, out: &mut Vec<Vec<String>>) {
        match value {
            Value::Object(object) => {
                for (key, v) in object {
                    objects(v, [path.clone(), vec![key.clone()]].concat(), out);
                }
                out.push(path);
            }
            Value::Array(items) => {
                for (i, v) in items.iter().enumerate() {
                    objects(v, [path.clone(), vec![i.to_string()]].concat(), out);
                }
            }
            _ => {}
        }
    }
    let mut paths = Vec::new();
    objects(value, Vec::new(), &mut paths);
    let mut out = Vec::new();
    for path in paths {
        let keys: Vec<String> = at(&mut value.clone(), &path)
            .as_object()
            .expect("object")
            .keys()
            .cloned()
            .collect();
        for key in keys {
            let mut copy = value.clone();
            at(&mut copy, &path)
                .as_object_mut()
                .expect("object")
                .remove(&key);
            out.push(copy);
        }
        let mut copy = value.clone();
        at(&mut copy, &path)["notAContractField"] = Value::from(0);
        out.push(copy);
    }
    out
}

/// The schema and serde accept the same repo manifests, and the same copies of them with a
/// field removed or an unknown field added anywhere.
#[test]
fn manifest_schema_agrees_with_serde() {
    let schema = manifest_schema(&model());
    let manifests = repo_manifests();
    assert!(
        !manifests.is_empty(),
        "no tetrad-extension.json under extensions/"
    );
    let mut cases = 0;
    let mut accepted = 0;
    for (path, manifest) in &manifests {
        for value in [vec![manifest.clone()], mutants(manifest)].concat() {
            let serde =
                serde_json::from_value::<Manifest>(value.clone()).map_err(|e| e.to_string());
            let checked = contracts::schema::check(&schema, &schema, &value, "$");
            assert_eq!(
                serde.is_ok(),
                checked.is_ok(),
                "{}: serde {serde:?}, schema {checked:?} for {value}",
                path.display()
            );
            cases += 1;
            accepted += usize::from(checked.is_ok());
        }
    }
    // Both outcomes are exercised.
    assert!(
        accepted > 0 && accepted < cases,
        "{accepted} of {cases} accepted"
    );
}
