//! Executable architectural invariants for the Tetrad workspace.
//!
//! These tests enforce repository-wide constraints directly in `cargo test` instead of relying on
//! prose instructions: workspace `unsafe` lints, pure library crate I/O boundaries, non-blocking
//! device reducer code, owned file writes that honour bring-up `--persist`, early `ZenUI` process naming, POSIX sh compatibility for BusyBox ash 1.23
//! boot scripts, absence of stock binaries/data, and UI theme palette discipline.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .expect("tetrad-app lives under <repo>/crates/tetrad-app")
        .to_path_buf()
}

fn collect_rs_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut paths: Vec<PathBuf> = entries.filter_map(|e| e.ok().map(|e| e.path())).collect();
    paths.sort();
    for path in paths {
        if path.is_dir() {
            collect_rs_files(&path, out);
        } else if path.extension().and_then(|s| s.to_str()) == Some("rs") {
            out.push(path);
        }
    }
}

/// Returns non-test, non-comment production lines of a Rust source file.
///
/// Stops at top-level `#[cfg(test)]` modules so unit tests inside `src/` files can still use
/// temp files or timing helpers without tripping production I/O checks.
fn production_lines(path: &Path) -> Vec<(usize, String)> {
    let name = path.file_name().and_then(|s| s.to_str()).unwrap_or("");
    if name == "tests.rs" || name.ends_with("_tests.rs") || name.starts_with("tests_") {
        return Vec::new();
    }
    let text = fs::read_to_string(path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    let mut out = Vec::new();
    let mut in_cfg_test = false;
    let mut cfg_test_depth: usize = 0;
    let mut awaiting_cfg_test_brace = false;
    let mut in_block_comment = false;

    for (idx, raw_line) in text.lines().enumerate() {
        let line_no = idx + 1;
        let trimmed = raw_line.trim();

        // Strip simple `/* ... */` and `//` comments for scanning.
        let mut clean = String::new();
        let bytes = raw_line.as_bytes();
        let mut i = 0;
        while i < bytes.len() {
            if in_block_comment {
                if i + 1 < bytes.len() && bytes[i] == b'*' && bytes[i + 1] == b'/' {
                    in_block_comment = false;
                    i += 2;
                } else {
                    i += 1;
                }
            } else if i + 1 < bytes.len() && bytes[i] == b'/' && bytes[i + 1] == b'/' {
                break;
            } else if i + 1 < bytes.len() && bytes[i] == b'/' && bytes[i + 1] == b'*' {
                in_block_comment = true;
                i += 2;
            } else {
                clean.push(bytes[i] as char);
                i += 1;
            }
        }
        let code = clean.trim();

        if !in_cfg_test && !awaiting_cfg_test_brace && trimmed.starts_with("#[cfg(test)]") {
            // Standalone `#[cfg(test)] mod foo;` has no body to skip.
            if !code.ends_with(';') {
                awaiting_cfg_test_brace = true;
            }
            continue;
        }
        if awaiting_cfg_test_brace {
            if code.ends_with(';') && !code.contains('{') {
                awaiting_cfg_test_brace = false;
                continue;
            }
            let opens = code.matches('{').count();
            let closes = code.matches('}').count();
            if opens > 0 {
                awaiting_cfg_test_brace = false;
                if opens > closes {
                    in_cfg_test = true;
                    cfg_test_depth = opens - closes;
                }
            }
            continue;
        }
        if in_cfg_test {
            let opens = code.matches('{').count();
            let closes = code.matches('}').count();
            cfg_test_depth = cfg_test_depth.saturating_add(opens);
            if closes >= cfg_test_depth {
                in_cfg_test = false;
                cfg_test_depth = 0;
            } else {
                cfg_test_depth -= closes;
            }
            continue;
        }
        if !code.is_empty() {
            out.push((line_no, code.to_owned()));
        }
    }
    out
}

/// Every workspace crate except `tetrad-sys` inherits the workspace lints (`unsafe_code = "forbid"`),
/// and `tetrad-sys` requires `unsafe_op_in_unsafe_fn = "deny"` and `undocumented_unsafe_blocks`.
#[test]
fn workspace_lints_forbid_unsafe_except_tetrad_sys() {
    let root = repo_root();
    let root_toml = fs::read_to_string(root.join("Cargo.toml")).unwrap();
    assert!(
        root_toml.contains("unsafe_code = \"forbid\""),
        "root Cargo.toml must forbid unsafe_code at workspace level"
    );

    let members_line = root_toml
        .lines()
        .find(|line| line.trim_start().starts_with("members = ["))
        .expect("workspace members list in Cargo.toml");
    let members: Vec<&str> = members_line
        .split('"')
        .enumerate()
        .filter_map(|(i, part)| (i % 2 == 1).then_some(part))
        .collect();
    assert!(!members.is_empty());

    for member in members {
        let crate_dir = root.join(member);
        let cargo_toml = fs::read_to_string(crate_dir.join("Cargo.toml"))
            .unwrap_or_else(|e| panic!("read {member}/Cargo.toml: {e}"));
        if member == "crates/tetrad-sys" {
            assert!(
                cargo_toml.contains("unsafe_op_in_unsafe_fn = \"deny\""),
                "tetrad-sys must deny unsafe_op_in_unsafe_fn"
            );
            assert!(
                cargo_toml.contains("undocumented_unsafe_blocks = \"warn\""),
                "tetrad-sys must warn on undocumented_unsafe_blocks"
            );
        } else {
            assert!(
                cargo_toml.contains("[lints]\nworkspace = true"),
                "{member}/Cargo.toml must inherit [lints] workspace = true"
            );
            assert!(
                !cargo_toml.contains("unsafe_code = \"allow\""),
                "{member}/Cargo.toml must not allow unsafe_code"
            );
        }
    }
}

/// Pure / injected-I/O library crates must not perform direct filesystem, network, process, or
/// wall-clock/sleep calls in production source files.
#[test]
fn pure_library_crates_do_not_perform_direct_io() {
    const PURE_CRATES: &[&str] = &[
        "tetrad-assets",
        "tetrad-ble",
        "tetrad-blocks",
        "tetrad-control",
        "tetrad-core",
        "tetrad-dsp-protocol",
        "tetrad-engine",
        "tetrad-firmware",
        "tetrad-hal",
        "tetrad-loader",
        "tetrad-media",
        "tetrad-midi",
        "tetrad-openmidi",
        "tetrad-preset",
        "tetrad-runtime",
        "tetrad-settings",
        "tetrad-sharc",
        "tetrad-theme",
        "tetrad-ui",
    ];
    const FORBIDDEN: &[&str] = &[
        "std::fs",
        "std::net",
        "std::process",
        "std::thread::sleep",
        "SystemTime::now",
        "Instant::now",
    ];

    let root = repo_root();
    let mut violations = Vec::new();
    for krate in PURE_CRATES {
        let mut files = Vec::new();
        collect_rs_files(&root.join("crates").join(krate).join("src"), &mut files);
        for file in files {
            for (line_no, code) in production_lines(&file) {
                for pat in FORBIDDEN {
                    if code.contains(pat) {
                        let rel = file.strip_prefix(&root).unwrap_or(&file);
                        violations.push(format!(
                            "{}:{line_no}: forbidden `{pat}` in pure crate {krate}",
                            rel.display()
                        ));
                    }
                }
            }
        }
    }
    assert!(
        violations.is_empty(),
        "direct I/O found in pure library crates:\n{}",
        violations.join("\n")
    );
}

/// The device reducer must not block on sleeps, network sockets, or child processes; blocking work
/// belongs in `linux.rs`, `services/`, `bringup/`, or worker threads.
#[test]
fn device_reducer_has_no_blocking_io_or_sleep() {
    let root = repo_root();
    let device_dir = root.join("crates/tetrad-app/src/device");
    let mut files = Vec::new();
    collect_rs_files(&device_dir, &mut files);

    const FORBIDDEN: &[&str] = &[
        "std::thread::sleep",
        "std::net::TcpStream",
        "std::net::UdpSocket",
        "std::process::Command",
    ];
    let mut violations = Vec::new();
    for file in files {
        let rel = file.strip_prefix(&device_dir).unwrap();
        let rel_str = rel.to_string_lossy();
        // Platform backends, background service workers, bring-up guard, and runner subprocess
        // management are explicitly off the reducer path.
        if rel_str == "linux.rs"
            || rel_str == "extensions.rs"
            || rel_str == "probe.rs"
            || rel_str.starts_with("services/")
            || rel_str.starts_with("bringup/")
        {
            continue;
        }
        for (line_no, code) in production_lines(&file) {
            for pat in FORBIDDEN {
                if code.contains(pat) {
                    violations.push(format!(
                        "crates/tetrad-app/src/device/{rel_str}:{line_no}: blocking `{pat}` on device reducer path"
                    ));
                }
            }
        }
    }
    assert!(
        violations.is_empty(),
        "blocking call on device reducer path:\n{}",
        violations.join("\n")
    );
}

/// Device code writes a Tetrad-owned file only through `Device::save_owned` (or `write_file`),
/// which a bring-up run without `--persist` refuses. A hand-rolled `create_dirs` +
/// `write_atomic` skipped that check: the Pedal Tuner, Custom mode, Mappings, Bluetooth and
/// theme files were all written by no-persist bring-up runs.
#[test]
fn device_owned_writes_go_through_save_owned() {
    let device_dir = repo_root().join("crates/tetrad-app/src/device");
    let mut files = Vec::new();
    collect_rs_files(&device_dir, &mut files);
    // Each is gated before it writes: `handoff_refusal` (Boot Selector), `boot_refusal`
    // (legacy capture migration in media.rs), `refusal` of `Effect::Service` (services/), and
    // the community block IDs, which are saved through a `Platform`, not a `Device`.
    const GATED_ELSEWHERE: &[&str] = &["boot_selector.rs", "media.rs", "community.rs"];
    let mut violations = Vec::new();
    for file in files {
        let rel = file.strip_prefix(&device_dir).unwrap().to_string_lossy();
        if GATED_ELSEWHERE.contains(&rel.as_ref()) || rel.starts_with("services/") {
            continue;
        }
        let lines = production_lines(&file);
        let save_owned = (rel == "mod.rs")
            .then(|| {
                lines
                    .iter()
                    .position(|(_, code)| code.contains("fn save_owned("))
            })
            .flatten();
        for (index, (line_no, code)) in lines.iter().enumerate() {
            // The one allowed call sits a few lines into `save_owned`'s own body.
            let inside_save_owned =
                save_owned.is_some_and(|start| (start..start + 20).contains(&index));
            if code.contains("write_atomic(") && !inside_save_owned {
                violations.push(format!("crates/tetrad-app/src/device/{rel}:{line_no}"));
            }
        }
    }
    assert!(
        violations.is_empty(),
        "an owned file is written with `write_atomic`, so a bring-up run without --persist \
         writes it; call `self.save_owned(path, bytes)` or `self.write_file(path, bytes, \
         failure)` instead:\n{}",
        violations.join("\n")
    );
}

/// `tetrad run`, `tetrad bringup` and `tetrad select` must take the `ZenUI` process name before
/// opening hardware or hashing firmware, because ZenWatchdog reboots after ~3 s without `ZenUI`.
#[test]
fn device_entrypoints_take_zenui_name_before_slow_work() {
    let root = repo_root();
    let main_rs = fs::read_to_string(root.join("crates/tetrad-app/src/main.rs")).unwrap();

    let run_fn = main_rs
        .split("fn run_device(")
        .nth(1)
        .and_then(|s| s.split("fn bringup(").next())
        .expect("run_device in main.rs");
    let rename_pos = run_fn
        .find("start_as_stock()")
        .expect("run_device must call start_as_stock()");
    let open_pos = run_fn
        .find("LinuxPlatform::open")
        .expect("run_device opens LinuxPlatform");
    assert!(
        rename_pos < open_pos,
        "run_device must rename to ZenUI via start_as_stock() before LinuxPlatform::open"
    );

    let bringup_fn = main_rs
        .split("fn bringup(")
        .nth(1)
        .and_then(|s| s.split("fn spawn_guard(").next())
        .expect("bringup in main.rs");
    let rename_pos = bringup_fn
        .find("start_as_stock()")
        .expect("bringup must call start_as_stock()");
    let open_pos = bringup_fn
        .find("LinuxPlatform::open")
        .expect("bringup opens LinuxPlatform");
    assert!(
        rename_pos < open_pos,
        "bringup must rename to ZenUI via start_as_stock() before LinuxPlatform::open"
    );

    let select_rs = fs::read_to_string(root.join("crates/tetrad-app/src/boot_select.rs")).unwrap();
    let select_fn = select_rs
        .split("pub fn run(file: &Path)")
        .nth(1)
        .and_then(|s| s.split("fn choose(").next())
        .expect("boot_select::run");
    let rename_pos = select_fn
        .find("take_stock_comm()")
        .expect("boot_select::run must call take_stock_comm()");
    let fb_pos = select_fn
        .find("Framebuffer::open")
        .expect("boot_select::run opens Framebuffer");
    assert!(
        rename_pos < fb_pos,
        "boot_select::run must rename to ZenUI via take_stock_comm() before Framebuffer::open"
    );
}

/// Launcher and install scripts run on BusyBox ash 1.23 or host POSIX sh: forbid bashisms and
/// GNU-only flags that break on the unit or macOS.
#[test]
fn boot_and_install_scripts_are_busybox_posix_sh() {
    let root = repo_root();
    let mut scripts = vec![root.join("scripts/install.sh")];
    let launcher_dir = root.join("scripts/launcher");
    for entry in fs::read_dir(&launcher_dir).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().and_then(|s| s.to_str()) == Some("sh") {
            scripts.push(path);
        }
    }
    scripts.sort();
    assert!(scripts.len() >= 4, "expected launcher scripts + install.sh");

    const BASHISMS: &[(&str, &str)] = &[
        ("[[ ", "bash [[ ]] conditional"),
        ("local -n", "bash nameref"),
        ("$'", "bash ANSI-C quoting"),
        ("<<<", "bash here-string"),
        ("pipefail", "non-POSIX pipefail"),
        ("declare ", "bash declare"),
        ("sed -i", "non-portable GNU/BSD sed -i"),
        ("grep -P", "GNU grep -P"),
        ("readlink -f", "non-POSIX readlink -f"),
    ];

    let mut violations = Vec::new();
    for script in scripts {
        let text = fs::read_to_string(&script).unwrap();
        let first = text.lines().next().unwrap_or("");
        assert_eq!(
            first,
            "#!/bin/sh",
            "{} must use #!/bin/sh",
            script.display()
        );
        for (idx, line) in text.lines().enumerate() {
            let trimmed = line.trim_start();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            for (pat, label) in BASHISMS {
                if trimmed.contains(pat) {
                    let rel = script.strip_prefix(&root).unwrap_or(&script);
                    violations.push(format!("{}:{}: {label} (`{pat}`)", rel.display(), idx + 1));
                }
            }
        }
    }
    assert!(
        violations.is_empty(),
        "non-POSIX shell constructs found:\n{}",
        violations.join("\n")
    );
}

/// The repository holds no stock binaries, databases, firmware images, or device keys.
#[test]
fn no_stock_binaries_or_data_files_in_repo() {
    let root = repo_root();
    const FORBIDDEN_NAMES: &[&str] = &[
        "ZenUI",
        "loadsharc_SC589",
        "zenui.db",
        "factory.db",
        "qc_sn",
        "ModelRepo.xml",
        "moduleReport.xml",
    ];
    let forbidden_names: BTreeSet<&str> = FORBIDDEN_NAMES.iter().copied().collect();

    fn walk(dir: &Path, root: &Path, forbidden: &BTreeSet<&str>, violations: &mut Vec<String>) {
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name();
            let name_str = name.to_string_lossy();
            if matches!(
                name_str.as_ref(),
                ".git" | "target" | "node_modules" | "qcdsp" | "qc-dev"
            ) {
                continue;
            }
            if path.is_dir() {
                walk(&path, root, forbidden, violations);
                continue;
            }
            let rel = path.strip_prefix(root).unwrap_or(&path);
            if forbidden.contains(name_str.as_ref()) {
                violations.push(format!("{}: forbidden stock file name", rel.display()));
                continue;
            }
            if path.extension().and_then(|s| s.to_str()) == Some("ldr") {
                violations.push(format!(
                    "{}: forbidden SHARC .ldr firmware file",
                    rel.display()
                ));
                continue;
            }
            if let Ok(mut file) = fs::File::open(&path) {
                use std::io::Read;
                let mut magic = [0u8; 4];
                if file.read_exact(&mut magic).is_ok() && magic == *b"\x7fELF" {
                    violations.push(format!("{}: ELF binary committed to repo", rel.display()));
                }
            }
        }
    }

    let mut violations = Vec::new();
    walk(&root, &root, &forbidden_names, &mut violations);
    assert!(
        violations.is_empty(),
        "stock or ELF binary files found in repository:\n{}",
        violations.join("\n")
    );
}

/// UI screens take chrome colours from `l.palette` or `p.tone(CONST)`, never raw `Rgb(...)`
/// literals directly in draw calls (except QR black/white modules in `remote.rs`).
#[test]
fn ui_screens_route_chrome_colours_through_palette_or_tone() {
    let root = repo_root();
    let screens_dir = root.join("crates/tetrad-ui/src/screens");
    let mut files = Vec::new();
    collect_rs_files(&screens_dir, &mut files);

    let mut violations = Vec::new();
    for file in files {
        let name = file.file_name().and_then(|s| s.to_str()).unwrap_or("");
        for (line_no, code) in production_lines(&file) {
            let has_raw_rgb = code.contains("Rgb(") || code.contains("Rgb::hex(");
            if !has_raw_rgb {
                continue;
            }
            // Constants, tone() calls, helper constructors, and fixed QR/USB data indicators are OK.
            if code.starts_with("const ")
                || code.starts_with("pub const ")
                || code.starts_with("pub(crate) const ")
                || code.starts_with("pub(super) const ")
                || code.contains(".tone(")
            {
                continue;
            }
            let direct_draw = code.contains("Look::Fill(")
                || code.contains("Look::Panel")
                || code.contains(".panel(")
                || code.contains(".text(")
                || code.contains(".rect(");
            // QR code modules in `remote.rs` must stay high-contrast pure black/white.
            if direct_draw && name != "remote.rs" {
                violations.push(format!(
                    "crates/tetrad-ui/src/screens/{name}:{line_no}: raw Rgb in draw call (use l.palette or p.tone(...))"
                ));
            }
        }
    }
    assert!(
        violations.is_empty(),
        "unthemed raw Rgb draw calls found:\n{}",
        violations.join("\n")
    );
}

/// Mobile app (`mobile/`) uses Continuous Native Generation (`ios/` and `android/` ignored and
/// absent), Expo Router routes-only under `src/app/`, and `pnpm` exclusively.
#[test]
fn mobile_repo_uses_cng_expo_router_and_pnpm() {
    let mobile = repo_root().join("mobile");
    let gitignore = fs::read_to_string(mobile.join(".gitignore")).unwrap();
    assert!(
        gitignore
            .lines()
            .any(|l| matches!(l.trim(), "ios" | "/ios" | "ios/" | "/ios/")),
        "mobile/.gitignore must ignore ios/"
    );
    assert!(
        gitignore
            .lines()
            .any(|l| matches!(l.trim(), "android" | "/android" | "android/" | "/android/")),
        "mobile/.gitignore must ignore android/"
    );
    assert!(
        !mobile.join("ios").exists() && !mobile.join("android").exists(),
        "mobile/ios and mobile/android must stay generated (CNG), not committed"
    );

    let pkg = fs::read_to_string(mobile.join("package.json")).unwrap();
    assert!(
        pkg.contains("\"packageManager\": \"pnpm@"),
        "mobile/package.json must pin pnpm"
    );
    for competing in ["bun.lock", "package-lock.json", "yarn.lock"] {
        assert!(
            !mobile.join(competing).exists(),
            "competing lockfile mobile/{competing} must not exist"
        );
    }

    fn walk_ts(dir: &Path, out: &mut Vec<PathBuf>) {
        for entry in fs::read_dir(dir).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk_ts(&path, out);
            } else {
                out.push(path);
            }
        }
    }
    let mut app_files = Vec::new();
    walk_ts(&mobile.join("src/app"), &mut app_files);
    assert!(!app_files.is_empty());
    for file in app_files {
        let name = file.file_name().and_then(|s| s.to_str()).unwrap_or("");
        assert!(
            name.ends_with(".tsx") && !name.ends_with(".test.tsx"),
            "non-route file under mobile/src/app/: {}",
            file.display()
        );
        let src = fs::read_to_string(&file).unwrap();
        assert!(
            src.contains("export default"),
            "Expo Router screen {} must have a default export",
            file.display()
        );
    }
}

/// Every non-dev `/api/*` route in `crates/tetrad-remote/src/http.rs` is documented in
/// `docs/remote.md` so the public Remote API docs cannot silently drift from the router.
#[test]
fn remote_docs_cover_every_non_dev_api_route() {
    let root = repo_root();
    let http_rs = fs::read_to_string(root.join("crates/tetrad-remote/src/http.rs")).unwrap();
    let remote_md = fs::read_to_string(root.join("docs/remote.md")).unwrap();

    const DEV_ONLY: &[&str] = &[
        "/api/update",
        "/api/update/begin",
        "/api/update/chunk",
        "/api/update/ready",
        "/api/update/install",
        "/api/auth/nonce",
        "/api/auth/pin",
        "/api/keys",
        "/api/log",
    ];
    let dev_only: BTreeSet<&str> = DEV_ONLY.iter().copied().collect();

    let mut missing = Vec::new();
    let mut seen = BTreeSet::new();
    for seg in http_rs.split("\"/api/").skip(1) {
        if let Some(end) = seg.find('"') {
            let suffix = &seg[..end];
            if suffix.ends_with('/') {
                continue;
            }
            let route = format!("/api/{suffix}");
            if dev_only.contains(route.as_str()) || !seen.insert(route.clone()) {
                continue;
            }
            if !remote_md.contains(&route) {
                missing.push(route);
            }
        }
    }
    assert!(
        missing.is_empty(),
        "non-dev Remote routes missing from docs/remote.md: {missing:?}"
    );
}

/// Relative markdown links in `README.md`, `AGENTS.md`, `docs/*.md`, and `mobile/README.md` must
/// resolve to existing files in the repository so pruning never leaves dangling links.
#[test]
fn markdown_relative_links_resolve() {
    let root = repo_root();
    let mut docs = vec![
        root.join("README.md"),
        root.join("AGENTS.md"),
        root.join("mobile/README.md"),
    ];
    for entry in fs::read_dir(root.join("docs")).unwrap().flatten() {
        let path = entry.path();
        if path.extension().and_then(|s| s.to_str()) == Some("md") {
            docs.push(path);
        }
    }
    docs.sort();

    let mut broken = Vec::new();
    for doc in docs {
        let parent = doc.parent().unwrap();
        let text = fs::read_to_string(&doc).unwrap();
        let bytes = text.as_bytes();
        let mut i = 0;
        while i + 2 < bytes.len() {
            if bytes[i] == b']'
                && bytes[i + 1] == b'('
                && let Some(rel_end) = text[i + 2..].find(')')
            {
                let raw_target = text[i + 2..i + 2 + rel_end].trim();
                let target = raw_target.split('#').next().unwrap_or("");
                if !target.is_empty()
                    && !target.starts_with("http://")
                    && !target.starts_with("https://")
                    && !target.starts_with("mailto:")
                    && !target.contains(' ')
                {
                    let resolved = parent.join(target);
                    if !resolved.exists() {
                        let rel = doc.strip_prefix(&root).unwrap_or(&doc);
                        broken.push(format!("{}: broken link `{raw_target}`", rel.display()));
                    }
                }
                i += 2 + rel_end + 1;
                continue;
            }
            i += 1;
        }
    }
    assert!(
        broken.is_empty(),
        "broken relative markdown links:\n{}",
        broken.join("\n")
    );
}
