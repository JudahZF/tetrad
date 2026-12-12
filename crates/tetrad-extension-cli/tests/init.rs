//! `init` scaffolds a TypeScript project on the SDK that `sdk` writes out.

use std::fs;
use std::path::PathBuf;
use std::process::Command;

struct TempDir(PathBuf);

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn tetrad_ext(args: &[&str]) {
    let output = Command::new(env!("CARGO_BIN_EXE_tetrad-ext"))
        .args(args)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "tetrad-ext {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn init_scaffolds_a_project_on_the_written_sdk() {
    let tmp = TempDir(std::env::temp_dir().join(format!("tetrad-ext-init-{}", std::process::id())));
    let _ = fs::remove_dir_all(&tmp.0);
    let path = |p: &str| tmp.0.join(p).to_str().unwrap().to_owned();

    tetrad_ext(&["sdk", "--out", &path("sdk")]);
    for file in ["package.json", "index.js", "index.d.ts"] {
        assert!(tmp.0.join("sdk").join(file).is_file(), "sdk/{file}");
    }
    // A name with a quote stays a string literal in the definition.
    tetrad_ext(&[
        "init",
        "--name",
        "Say \"hi\"",
        "--id",
        "test.hello",
        "--sdk",
        &path("sdk"),
        &path("ext"),
    ]);
    let package: serde_json::Value =
        serde_json::from_slice(&fs::read(tmp.0.join("ext/package.json")).unwrap()).unwrap();
    let sdk = fs::canonicalize(tmp.0.join("sdk")).unwrap();
    assert_eq!(
        package["devDependencies"]["@tetrad/extensions"],
        format!("file:{}", sdk.display())
    );
    assert!(!tmp.0.join("ext/tetrad-extension.json").exists());
    let source = fs::read_to_string(tmp.0.join("ext/src/index.ts")).unwrap();
    let manifest = tetrad_extensions::sdk::manifest_json(&source).unwrap();
    assert_eq!(manifest["name"], "Say \"hi\"");
    assert_eq!(manifest["commands"][0]["id"], "hello");
}
