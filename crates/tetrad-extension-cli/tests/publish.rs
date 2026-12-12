//! The publishing path end to end: keygen, package, catalog, then what the device verifies.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use tetrad_extensions::catalog::{Catalog, PublicKey};
use tetrad_extensions::package::Package;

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

/// A TypeScript project as `tetrad-ext build` leaves it: the definition and its bundle.
/// Packaging reads the manifest from the definition, so no Node is needed here.
fn extension(dir: &Path, version: &str) {
    fs::create_dir_all(dir.join("src")).unwrap();
    fs::create_dir_all(dir.join("dist")).unwrap();
    fs::write(
        dir.join("src/index.ts"),
        format!(
            r#"import {{ defineExtension }} from "@tetrad/extensions";
export default defineExtension({{ id: "test.ext", name: "Test", version: "{version}" }});
"#
        ),
    )
    .unwrap();
    fs::write(
        dir.join("dist/index.mjs"),
        format!(r#"export default {{ id: "test.ext", name: "Test", version: "{version}" }};"#),
    )
    .unwrap();
}

#[test]
fn package_catalog_verify_round_trip() {
    let tmp =
        TempDir(std::env::temp_dir().join(format!("tetrad-ext-publish-{}", std::process::id())));
    let _ = fs::remove_dir_all(&tmp.0);
    let path = |p: &str| tmp.0.join(p).to_str().unwrap().to_owned();

    tetrad_ext(&["keygen", "--out", &path("keys")]);
    let mode = fs::metadata(tmp.0.join("keys/signing.key")).unwrap();
    assert_eq!(
        std::os::unix::fs::PermissionsExt::mode(&mode.permissions()) & 0o777,
        0o600
    );

    let publish = |version: &str, tag: &str| {
        extension(&tmp.0.join("ext"), version);
        tetrad_ext(&[
            "package",
            &path("ext"),
            "--out",
            &path(&format!("repo/packages/test.ext-{version}.tetradext")),
        ]);
        tetrad_ext(&[
            "catalog",
            "--repo-dir",
            &path("repo"),
            "--key",
            &path("keys/signing.key"),
            "--tag",
            tag,
        ]);
    };
    publish("1.0.0", "r1");
    // The signed entry survives when the first package stays in its release.
    let first_path = tmp.0.join("repo/packages/test.ext-1.0.0.tetradext");
    let first = fs::read(&first_path).unwrap();
    fs::remove_file(&first_path).unwrap();
    publish("1.1.0", "r2");
    fs::write(first_path, first).unwrap();
    tetrad_ext(&[
        "verify-catalog",
        "--repo-dir",
        &path("repo"),
        "--source",
        "tester/exts",
        "--packages",
    ]);

    let read = |p: &str| fs::read(tmp.0.join(p)).unwrap();
    let key =
        PublicKey::from_base64(&String::from_utf8(read("keys/tetrad-extensions.pub")).unwrap())
            .unwrap();
    let catalog = Catalog::verify(
        &read("repo/tetrad-extensions.json"),
        &read("repo/tetrad-extensions.sig"),
        &key,
    )
    .unwrap();
    let tags: Vec<(String, &str)> = catalog
        .extensions
        .iter()
        .map(|e| (e.version.to_string(), e.asset.tag.as_str()))
        .collect();
    assert_eq!(
        tags,
        [("1.0.0".into(), "r1"), ("1.1.0".into(), "r2")],
        "a published package keeps its release tag"
    );

    let latest = catalog.latest("test.ext").unwrap();
    let bytes = read(&format!("repo/packages/{}", latest.asset.name));
    assert_eq!(bytes.len() as u64, latest.asset.size);
    assert_eq!(
        Package::decode(&bytes).unwrap().manifest.version,
        latest.version
    );
    assert_eq!(
        read("repo/tetrad-extensions.pub"),
        read("keys/tetrad-extensions.pub")
    );

    // Offline delivery must not authorize a publisher or change any live installation.
    tetrad_ext(&[
        "stage",
        "--offline",
        "--repo-dir",
        &path("repo"),
        "--source",
        "tester/exts",
        "--store",
        &path("offline"),
    ]);
    assert!(!tmp.0.join("offline/sources.json").exists());
    assert!(!tmp.0.join("offline/installed").exists());
    assert_eq!(
        read("offline/pending/tester_exts~test.ext/package.tetradext"),
        bytes
    );

    // A development store of that repository loads on the device path with the newest
    // version installed and the catalog still verified against the pinned key.
    tetrad_ext(&[
        "stage",
        "--repo-dir",
        &path("repo"),
        "--source",
        "tester/exts",
        "--store",
        &path("store"),
    ]);
    let state = tetrad_extensions::store::Store::open(tmp.0.join("store"))
        .unwrap()
        .load();
    assert!(state.problems.is_empty(), "{:?}", state.problems);
    let installed: Vec<String> = (state.installed.iter())
        .map(|i| format!("{} {}", i.key, i.current.version))
        .collect();
    assert_eq!(installed, ["tester/exts:test.ext 1.1.0"]);
    assert_eq!(state.catalogs.len(), 1);
}

/// A program travels as release assets next to its package: `package` pins and copies the
/// files of `app/`, `catalog` flags the entry, and `stage` installs the files with the program
/// executable.
#[test]
fn a_program_publishes_its_files_as_assets() {
    let tmp = TempDir(std::env::temp_dir().join(format!("tetrad-ext-app-{}", std::process::id())));
    let _ = fs::remove_dir_all(&tmp.0);
    let path = |p: &str| tmp.0.join(p).to_str().unwrap().to_owned();
    fs::create_dir_all(tmp.0.join("doom/app")).unwrap();
    fs::write(
        tmp.0.join("doom/tetrad-extension.json"),
        r#"{"id": "test.doom", "name": "DOOM", "version": "0.1.0", "api": 10,
            "app": {"label": "Play DOOM", "exec": "qcdoom", "args": ["-iwad", "{app}/doom1.wad"]}}"#,
    )
    .unwrap();
    fs::write(tmp.0.join("doom/app/qcdoom"), b"\x7fELF").unwrap();
    fs::write(tmp.0.join("doom/app/doom1.wad"), b"IWAD").unwrap();

    tetrad_ext(&["keygen", "--out", &path("keys")]);
    tetrad_ext(&[
        "package",
        &path("doom"),
        "--out",
        &path("repo/packages/test.doom-0.1.0.tetradext"),
    ]);
    assert_eq!(
        fs::read(tmp.0.join("repo/packages/test.doom-0.1.0.doom1.wad")).unwrap(),
        b"IWAD"
    );
    tetrad_ext(&[
        "catalog",
        "--repo-dir",
        &path("repo"),
        "--key",
        &path("keys/signing.key"),
        "--tag",
        "r1",
    ]);
    let catalog =
        Catalog::parse_unsigned(&fs::read(tmp.0.join("repo/tetrad-extensions.json")).unwrap())
            .unwrap();
    assert!(catalog.extensions[0].app);

    // Without the program files, signing again still works for the published package: they are
    // in its release.
    let qcdoom = tmp.0.join("repo/packages/test.doom-0.1.0.qcdoom");
    let elf = fs::read(&qcdoom).unwrap();
    fs::remove_file(&qcdoom).unwrap();
    let sign = |tag: &str| {
        Command::new(env!("CARGO_BIN_EXE_tetrad-ext"))
            .args([
                "catalog",
                "--repo-dir",
                &path("repo"),
                "--key",
                &path("keys/signing.key"),
            ])
            .args(["--tag", tag])
            .status()
            .unwrap()
            .success()
    };
    assert!(sign("r2"));
    // A release asset cannot be replaced, even by the original key.
    let package_path = tmp.0.join("repo/packages/test.doom-0.1.0.tetradext");
    let original = fs::read(&package_path).unwrap();
    fs::write(&package_path, [original.as_slice(), b" "].concat()).unwrap();
    assert!(!sign("r3"), "changed package");
    fs::write(package_path, original).unwrap();
    // A catalog changed without the key is not signed again.
    let catalog_path = tmp.0.join("repo/tetrad-extensions.json");
    let signed = fs::read_to_string(&catalog_path).unwrap();
    fs::write(&catalog_path, signed.replace("\"r1\"", "\"rX\"")).unwrap();
    assert!(!sign("r3"), "an edited catalog");
    fs::write(&catalog_path, signed).unwrap();
    fs::write(&qcdoom, elf).unwrap();

    tetrad_ext(&[
        "stage",
        "--repo-dir",
        &path("repo"),
        "--source",
        "tester/exts",
        "--store",
        &path("store"),
    ]);
    let store = tetrad_extensions::store::Store::open(tmp.0.join("store")).unwrap();
    let state = store.load();
    assert!(state.problems.is_empty(), "{:?}", state.problems);
    let app = store.app_dir(&state.installed[0]).unwrap();
    let mode = fs::metadata(app.join("qcdoom")).unwrap();
    assert_eq!(
        std::os::unix::fs::PermissionsExt::mode(&mode.permissions()) & 0o111,
        0o111
    );
}
