//! The SDK package (`sdk/`) must declare what the host provides, and `tetrad-ext` must read the
//! same manifest from a definition that the author wrote, without running it.

use std::path::Path;

use serde_json::{Value, json};
use tetrad_extensions::manifest::{Capability, Manifest};
use tetrad_extensions::protocol::{MidiEvent, Pair, Site};
use tetrad_extensions::sdk::{PERMISSIONS, SDK_FILES, manifest_json};

fn declarations() -> &'static str {
    SDK_FILES
        .iter()
        .find(|(name, _)| *name == "index.d.ts")
        .expect("index.d.ts")
        .1
}

fn manifest(source: &str) -> Manifest {
    let manifest: Manifest = serde_json::from_value(manifest_json(source).unwrap()).unwrap();
    manifest.validate().unwrap();
    manifest
}

/// The keys of `export type Features = { ... }` in `index.d.ts`.
fn declared_permissions() -> Vec<String> {
    let d = declarations();
    let start = d.find("export type Features = {").expect("Features");
    let end = start + d[start..].find("\n};").expect("end of Features");
    d[start..end]
        .lines()
        .filter_map(|line| line.strip_prefix("  "))
        .filter(|line| !line.starts_with(' ') && !line.starts_with('/'))
        .filter_map(|line| {
            line.split_once(':')
                .map(|(key, _)| key.trim_matches('"').to_owned())
        })
        .collect()
}

#[test]
fn every_permission_is_declared_and_a_capability() {
    let mut declared = declared_permissions();
    declared.sort();
    let mut table: Vec<String> = PERMISSIONS.iter().map(|(p, _)| p.to_string()).collect();
    table.sort();
    assert_eq!(
        declared, table,
        "index.d.ts Features and sdk::PERMISSIONS differ"
    );
    for (permission, capability) in PERMISSIONS {
        serde_json::from_value::<Capability>(json!(capability))
            .unwrap_or_else(|e| panic!("{permission} -> {capability}: {e}"));
        let camel: String = permission
            .split('.')
            .enumerate()
            .map(|(i, part)| match i {
                0 => part.to_owned(),
                _ => part[..1].to_uppercase() + &part[1..],
            })
            .collect();
        assert_eq!(
            camel, capability,
            "{permission} is not its capability with a dot"
        );
    }
}

#[test]
fn every_wire_name_is_declared() {
    let mut names: Vec<Value> = Vec::new();
    let midi = [
        MidiEvent::ControlChange {
            channel: 1,
            controller: 0,
            value: 0,
        },
        MidiEvent::ProgramChange {
            channel: 1,
            program: 0,
        },
        MidiEvent::NoteOn {
            channel: 1,
            key: 0,
            velocity: 0,
        },
        MidiEvent::NoteOff {
            channel: 1,
            key: 0,
            velocity: 0,
        },
    ];
    for event in midi {
        match event {
            MidiEvent::ControlChange { .. }
            | MidiEvent::ProgramChange { .. }
            | MidiEvent::NoteOn { .. }
            | MidiEvent::NoteOff { .. } => {}
        }
        names.push(serde_json::to_value(event).unwrap()["kind"].clone());
    }

    let sites = [
        Site::Slot { row: 0, column: 0 },
        Site::Input { row: 0 },
        Site::Output { row: 0 },
        Site::Splitter { pair: Pair::Upper },
        Site::Mixer { pair: Pair::Lower },
    ];
    for site in sites {
        match site {
            Site::Slot { .. }
            | Site::Input { .. }
            | Site::Output { .. }
            | Site::Splitter { .. }
            | Site::Mixer { .. } => {}
        }
        names.push(serde_json::to_value(site).unwrap()["site"].clone());
    }

    for name in names {
        let name = name.as_str().unwrap();
        assert!(
            declarations().contains(&format!("\"{name}\"")),
            "index.d.ts does not declare \"{name}\""
        );
    }
}

/// Every TypeScript extension in the repository has a valid manifest, and its definition is
/// the only one: no JSON manifest or declaration copy next to it.
#[test]
fn repository_definitions_have_valid_manifests() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../extensions");
    let read = |dir: &str| {
        let dir = root.join(dir);
        assert!(
            !dir.join("tetrad-extension.json").exists(),
            "{} has a JSON manifest",
            dir.display()
        );
        assert!(
            !dir.join("tetrad.d.ts").exists(),
            "{} has an SDK copy",
            dir.display()
        );
        manifest(&std::fs::read_to_string(dir.join("src/index.ts")).unwrap())
    };

    let custom = read("custom-footswitch");
    assert_eq!(custom.capabilities, [Capability::PerformanceWrite]);
    assert_eq!(custom.commands.len(), 4);

    let mapper = read("midi-mapper");
    assert_eq!(
        mapper.capabilities,
        [Capability::MidiReceive, Capability::Triggers]
    );
    let channel = serde_json::to_value(&mapper.settings[0]).unwrap();
    assert_eq!(channel["kind"], "choice");
    assert_eq!(channel["default"], 1, "channel 2 is option 1");
    assert_eq!(
        channel["options"][1],
        json!({ "value": 2, "label": "Channel 2" })
    );

    for (dir, name) in [("nam", "NAM A1"), ("nam-a2", "NAM A2")] {
        let nam = read(dir);
        assert_eq!(nam.capabilities, [Capability::Blocks]);
        let block = &nam.blocks[0];
        assert!(block.generated && block.asset.is_some());
        assert_eq!((block.id.as_str(), block.name.as_str()), ("amp", name));
    }

    let commands = read("fixtures/control-macro").commands;
    assert_eq!(
        (commands[0].id.as_str(), commands[0].label.as_str()),
        ("set-first", "Set first block to 50%")
    );
    assert_eq!(read("fixtures/remote-tab").remote.unwrap().title, "Notes");
}

#[test]
fn reads_literals_around_code_it_skips() {
    let source = r#"
        import { defineExtension, setting, target } from "@tetrad/extensions";
        // export default defineExtension({ id: "not.this" }) in a comment
        const pattern = /[{}"']/g; /* { */
        const note = `}${ { a: "}" }.a }`;
        export default defineExtension({
          id: 'my.solo', name: "Solo \"delay\"", version: `1.0.0`,
          description: "Bypasses a delay outside one scene",
          permissions: ["scenes.read", "storage"] as const,
          settings: {
            solo: setting.scene("Solo scene", "D"),
            amount: setting.percent("Level", 35),
            depth: setting.number("Depth", -2, { min: -12, max: 12 }),
            on: setting.toggle("On", true),
            mode: setting.choice("Mode", "b", [{ value: "a", label: "A" }, { value: "b", label: "B" }]),
          },
          targets: { delay: target.bypass("Delay"), "mix-1": target.parameter("Mix") },
          triggers: { pedal: { label: "Ch {solo}" } },
          commands: {
            go: { label: "Go", async run({ ui }): Promise<{ a: 1 }> { return { a: 1 }; } },
            stop: { label: "Stop", run: async ({ ui }) => { await ui.status(note.replace(pattern, "/")); } },
          },
          on: {
            async sceneChanged({ event, targets, settings }) {
              if (event.current / 2 > 1) {}
              await targets.delay?.setBypassed(event.current !== settings.solo);
            },
          },
        });
    "#;
    let json = manifest_json(source).unwrap();
    assert_eq!(json["id"], "my.solo");
    assert_eq!(json["name"], "Solo \"delay\"");
    assert_eq!(json["description"], "Bypasses a delay outside one scene");
    assert_eq!(
        json["capabilities"],
        json!(["scenesRead", "storage", "triggers"])
    );
    assert_eq!(
        json["targets"],
        json!([
            { "id": "delay", "label": "Delay", "kind": "bypass" },
            { "id": "mix-1", "label": "Mix", "kind": "parameter" },
        ])
    );
    assert_eq!(
        json["commands"],
        json!([{ "id": "go", "label": "Go" }, { "id": "stop", "label": "Stop" }])
    );
    let settings = &json["settings"];
    assert_eq!(settings[0]["default"], 3, "scene D is option 3");
    assert_eq!(
        settings[0]["options"][3],
        json!({ "value": "D", "label": "Scene D" })
    );
    assert_eq!(
        settings[1],
        json!({ "key": "amount", "label": "Level", "kind": "number", "min": 0, "max": 100, "default": 35 })
    );
    assert_eq!(
        (settings[2]["min"].clone(), settings[2]["default"].clone()),
        (json!(-12), json!(-2))
    );
    assert_eq!(settings[3]["default"], true);
    assert_eq!(settings[4]["default"], 1);
    assert_eq!(
        json["triggers"],
        json!([{"id":"pedal","label":"Ch {solo}"}])
    );
}

#[test]
fn refuses_what_it_cannot_read_with_the_line() {
    let refused = |body: &str| {
        let source = format!(
            "import {{ defineExtension, setting }} from \"@tetrad/extensions\";\n\
             const label = \"Level\";\n\
             export default defineExtension({{\n  id: \"my.ext\", name: \"X\", version: \"1.0.0\",\n  {body}\n}});\n"
        );
        manifest_json(&source).unwrap_err()
    };
    let error = refused("settings: { level: setting.percent(label, 35) },");
    assert_eq!(error.line, 5);
    assert!(error.message.contains("settings.level"), "{error}");
    for (body, expected) in [
        ("permissions: [\"midi.write\"],", "not a permission"),
        ("permissions: [\"storage\", \"storage\"],", "listed twice"),
        (
            "settings: { level: setting.percent(\"Level\", 101) },",
            "0 to 100",
        ),
        (
            "settings: { s: setting.scene(\"Scene\", \"I\") },",
            "\"A\" to \"H\"",
        ),
        (
            "settings: { c: setting.midiChannel(\"Channel\", 17) },",
            "1 to 16",
        ),
        ("commands: { go: { label: \"Go\" } },", "run is missing"),
        ("commands: { ...more },", "spread"),
        ("colour: \"red\",", "unknown key colour"),
        (
            "blocks: { amp: { name: \"Amp\", category: \"utility\", build() { return {}; } } },",
            "asset is missing",
        ),
    ] {
        let error = refused(body);
        assert!(error.message.contains(expected), "{body}: {error}");
    }
    assert!(manifest_json("export default { id: \"my.ext\" };").is_err());
}
