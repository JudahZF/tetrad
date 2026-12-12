//! Bluetooth (docs/bluetooth.md): the Tetrad app's PIN permission. A bond keeps it only while its
//! saved key encrypts the link; a new pairing must give the PIN again. The BLE host is a fake:
//! tests push its events and read the Link replies it was asked to send.

mod common;

use common::{Media, STOCK, Sim, boot_bluetooth, light_preset};
use serde_json::{Value, json};
use tetrad_app::device::bluetooth::{BONDS_FILE, SETTINGS_FILE};
use tetrad_app::device::platform::Input;
use tetrad_app::device::services::{BackupDone, REMOTE_ARCHIVE, ServiceNotice};
use tetrad_app::device::ui::UiInput;
use tetrad_app::device::{Device, Event};
use tetrad_ble::bond::{Bond, Kind};
use tetrad_ble::{Command, Event as Ble};
use tetrad_services::backup::Summary;
use tetrad_services::fake::MemFiles;
use tetrad_ui::{Control, InputEvent, Screen, SettingsPage};

const PHONE: [u8; 6] = [0x2b, 0xa0, 0xfa, 0x1b, 0x36, 0xac];

fn bond(ltk: u8, app: bool) -> Bond {
    Bond {
        address: PHONE,
        address_type: 0,
        kind: Kind::Host,
        irk: None,
        ltk: [ltk; 16],
        ediv: 0,
        rand: [0; 8],
        secure: true,
        name: Some("Phone".into()),
        notify: 0,
        digest: 0,
        app,
    }
}

/// A unit with Bluetooth on and one phone that gave the PIN on an earlier link.
fn boot() -> (Device<Sim>, MemFiles) {
    let files = MemFiles::default();
    files.put(SETTINGS_FILE, r#"{"enabled":true}"#);
    let bonds = serde_json::to_string(&vec![bond(1, true)]).unwrap();
    files.put(BONDS_FILE, bonds);
    let media = Media::new([("Light", light_preset(&STOCK.specs(), 0))]);
    let (device, _media) = boot_bluetooth(media, files.clone());
    (device, files)
}

fn push(device: &mut Device<Sim>, event: Ble) {
    device.push(Event::Bluetooth(event));
    device.step();
}

/// Sends one app request and returns the header of the reply.
fn ask(device: &mut Device<Sim>, header: Value) -> Value {
    exchange(device, header).0
}

/// Sends one app request and returns the header and the body of the reply.
fn exchange(device: &mut Device<Sim>, header: Value) -> (Value, Vec<u8>) {
    push(device, Ble::LinkMessage(tetrad_usb::encode(&header, &[])));
    let sent = &device.platform().bluetooth.as_ref().unwrap().sent;
    let Some(Command::LinkSend { message, .. }) = sent
        .iter()
        .rev()
        .find(|c| matches!(c, Command::LinkSend { .. }))
    else {
        panic!("no reply in {sent:?}");
    };
    let (header, body) = tetrad_usb::decode::<Value>(message).unwrap();
    (header, body.to_vec())
}

fn pin(device: &Device<Sim>) -> String {
    let view = &device.bridges().ui.view().snapshot().bluetooth;
    view.pin.clone().expect("a PIN while Bluetooth runs")
}

#[test]
fn a_remembered_pin_counts_only_after_the_saved_key_encrypts_the_link() {
    let (mut device, _files) = boot();
    assert!(device.platform().bluetooth.as_ref().unwrap().running);
    push(
        &mut device,
        Ble::HostConnected {
            address: PHONE,
            bonded: true,
        },
    );
    // The address alone proves nothing, and before encryption no reply goes out.
    let files = json!({"id": 1, "op": "files"});
    push(
        &mut device,
        Ble::LinkMessage(tetrad_usb::encode(&files, &[])),
    );
    let sent = &device.platform().bluetooth.as_ref().unwrap().sent;
    assert!(!sent.iter().any(|c| matches!(c, Command::LinkSend { .. })));
    push(
        &mut device,
        Ble::HostSecured {
            address: PHONE,
            paired: false,
            connection: 0,
        },
    );
    assert!(ask(&mut device, files)["extensions"].is_array());
}

/// A legacy bond's key can be computed by someone who recorded the pairing, so it never
/// carries the remembered PIN: its app gives the PIN on each connection.
#[test]
fn a_legacy_bond_does_not_keep_the_remembered_pin() {
    let files = MemFiles::default();
    files.put(SETTINGS_FILE, r#"{"enabled":true}"#);
    let legacy = Bond {
        secure: false,
        ..bond(1, true)
    };
    files.put(BONDS_FILE, serde_json::to_string(&vec![legacy]).unwrap());
    let media = Media::new([("Light", light_preset(&STOCK.specs(), 0))]);
    let (mut device, _media) = boot_bluetooth(media, files.clone());
    push(
        &mut device,
        Ble::HostConnected {
            address: PHONE,
            bonded: true,
        },
    );
    push(
        &mut device,
        Ble::HostSecured {
            address: PHONE,
            paired: false,
            connection: 0,
        },
    );
    let request = json!({"id": 1, "op": "files"});
    assert_eq!(
        ask(&mut device, request)["error"],
        "Give the PIN first (auth)"
    );
}

#[test]
fn a_new_pairing_with_a_known_address_must_give_the_pin_again() {
    let (mut device, files) = boot();
    push(
        &mut device,
        Ble::HostConnected {
            address: PHONE,
            bonded: true,
        },
    );
    // Pairing again (the page is open) makes new keys for the same address.
    push(&mut device, Ble::Bonded(bond(2, false)));
    push(
        &mut device,
        Ble::HostSecured {
            address: PHONE,
            paired: true,
            connection: 0,
        },
    );
    let request = json!({"id": 1, "op": "files"});
    assert_eq!(
        ask(&mut device, request.clone())["error"],
        "Give the PIN first (auth)"
    );
    let saved: Vec<Bond> = serde_json::from_slice(&files.get(BONDS_FILE).unwrap()).unwrap();
    assert!(!saved[0].app);

    let pin = pin(&device);
    let auth = ask(&mut device, json!({"id": 2, "op": "auth", "pin": pin}));
    assert_eq!(auth["authorized"], true);
    assert!(ask(&mut device, request)["extensions"].is_array());
    let saved: Vec<Bond> = serde_json::from_slice(&files.get(BONDS_FILE).unwrap()).unwrap();
    assert!(saved[0].app);
}

#[test]
fn a_request_during_pairing_is_not_run() {
    let (mut device, _files) = boot();
    push(
        &mut device,
        Ble::HostConnected {
            address: PHONE,
            bonded: false,
        },
    );
    // Encryption is on but the keys are still on their way: no reply could go out, so the
    // PIN must not count either.
    let pin = pin(&device);
    let auth = json!({"id": 1, "op": "auth", "pin": pin});
    push(
        &mut device,
        Ble::LinkMessage(tetrad_usb::encode(&auth, &[])),
    );
    push(
        &mut device,
        Ble::HostSecured {
            address: PHONE,
            paired: true,
            connection: 0,
        },
    );
    let files = json!({"id": 2, "op": "files"});
    assert_eq!(
        ask(&mut device, files)["error"],
        "Give the PIN first (auth)"
    );
}

#[test]
fn pairing_again_after_a_remembered_pin_must_give_the_pin_again() {
    let (mut device, files) = boot();
    push(
        &mut device,
        Ble::HostConnected {
            address: PHONE,
            bonded: true,
        },
    );
    push(
        &mut device,
        Ble::HostSecured {
            address: PHONE,
            paired: false,
            connection: 0,
        },
    );
    // The same connection pairs again: new keys.
    push(&mut device, Ble::Bonded(bond(3, false)));
    push(
        &mut device,
        Ble::HostSecured {
            address: PHONE,
            paired: true,
            connection: 0,
        },
    );
    let files_request = json!({"id": 1, "op": "files"});
    assert_eq!(
        ask(&mut device, files_request)["error"],
        "Give the PIN first (auth)"
    );
    let saved: Vec<Bond> = serde_json::from_slice(&files.get(BONDS_FILE).unwrap()).unwrap();
    assert!(!saved[0].app);
}

#[test]
fn a_bond_update_on_its_way_cannot_undo_forget() {
    let (mut device, files) = boot();
    let page = Screen::Settings(SettingsPage::Bluetooth);
    device.push(Event::UiInput(UiInput::Show(page)));
    device.step();
    let forget = Control::BluetoothForget(0);
    device.push(Event::UiInput(UiInput::View(InputEvent::Activate(forget))));
    device.step();
    let sent = &device.platform().bluetooth.as_ref().unwrap().sent;
    assert!(sent.contains(&Command::Forget(PHONE)));
    // The host changed the bond (a notification switch) before it got the FORGET.
    push(
        &mut device,
        Ble::Bonded(Bond {
            notify: 1,
            ..bond(1, true)
        }),
    );
    let saved: Vec<Bond> = serde_json::from_slice(&files.get(BONDS_FILE).unwrap()).unwrap();
    assert!(saved.is_empty());
    // A new pairing of the same phone has new keys.
    push(&mut device, Ble::Bonded(bond(4, false)));
    let saved: Vec<Bond> = serde_json::from_slice(&files.get(BONDS_FILE).unwrap()).unwrap();
    assert_eq!(saved.len(), 1);
}

#[test]
fn the_app_reaches_the_remote_api() {
    let (mut device, _files) = boot();
    push(
        &mut device,
        Ble::HostConnected {
            address: PHONE,
            bonded: true,
        },
    );
    push(
        &mut device,
        Ble::HostSecured {
            address: PHONE,
            paired: false,
            connection: 0,
        },
    );
    let notices = json!({"id": 1, "op": "remote", "method": "GET", "path": "/api/notices"});
    assert!(ask(&mut device, notices)["notices"].is_array());
    let page = json!({"id": 2, "op": "remote", "method": "GET", "path": "/"});
    assert_eq!(ask(&mut device, page)["error"], "not found (404)");
}

/// Remote is off: a backup that the app makes stays for its download while Bluetooth runs.
#[test]
fn the_app_downloads_a_backup_while_remote_is_off() {
    let (mut device, files) = boot();
    device.platform().worker.set(true);
    push(
        &mut device,
        Ble::HostConnected {
            address: PHONE,
            bonded: true,
        },
    );
    push(
        &mut device,
        Ble::HostSecured {
            address: PHONE,
            paired: false,
            connection: 0,
        },
    );
    let remote = |id: u64, method: &str, path: &str| json!({"id": id, "op": "remote", "method": method, "path": path});
    let created = ask(&mut device, remote(1, "POST", "/api/backup/create"));
    assert_eq!(created["state"], "creating");
    files.put(REMOTE_ARCHIVE, b"\x1f\x8bbackup".to_vec());
    let done = BackupDone::Created {
        summary: Summary {
            files: 1,
            dirs: 0,
            bytes: 1,
        },
        notes: Vec::new(),
    };
    let notice = Input::Service(ServiceNotice::Backup(Ok(done.clone())));
    device.platform().inputs.borrow_mut().push(notice);
    for _ in 0..5 {
        device.step();
    }
    let first = ask(&mut device, remote(2, "GET", "/api/backup"));
    assert_eq!(first["state"], "ready");
    let (_, body) = exchange(&mut device, remote(3, "GET", "/api/backup/file?offset=0"));
    assert_eq!(body, b"\x1f\x8bbackup");

    // Another client discards and packs again: same name and size, but another `pack`, so
    // the app does not share its older copy as this one.
    ask(&mut device, remote(4, "POST", "/api/backup/discard"));
    ask(&mut device, remote(5, "POST", "/api/backup/create"));
    files.put(REMOTE_ARCHIVE, b"\x1f\x8bbackuq".to_vec());
    let notice = Input::Service(ServiceNotice::Backup(Ok(done)));
    device.platform().inputs.borrow_mut().push(notice);
    for _ in 0..5 {
        device.step();
    }
    let second = ask(&mut device, remote(6, "GET", "/api/backup"));
    assert_eq!(second["state"], "ready");
    assert_eq!(
        (&second["name"], &second["size"]),
        (&first["name"], &first["size"])
    );
    assert!(second["pack"].is_u64());
    assert_ne!(second["pack"], first["pack"]);
}

#[test]
fn link_preset_changes_need_negotiation_authentication_and_the_current_snapshot() {
    let files = MemFiles::default();
    files.put(SETTINGS_FILE, r#"{"enabled":true}"#);
    let media = Media::new([("Light", light_preset(&STOCK.specs(), 0))]);
    let (mut device, _media) = boot_bluetooth(media, files);
    push(
        &mut device,
        Ble::HostConnected {
            address: PHONE,
            bonded: false,
        },
    );
    push(
        &mut device,
        Ble::HostSecured {
            address: PHONE,
            paired: false,
            connection: 1,
        },
    );
    let read = json!({"id":1, "op":"preset"});
    let handshake = json!({"id":2,"op":"hello","presetProtocol":2});
    assert_eq!(ask(&mut device, handshake.clone())["presetProtocol"], 2);
    assert_eq!(
        ask(&mut device, read.clone())["error"],
        "Give the PIN first (auth)"
    );
    let auth = json!({"id":3,"op":"auth","pin":pin(&device)});
    assert_eq!(ask(&mut device, auth)["authorized"], true);
    let hello = ask(&mut device, json!({"id":4,"op":"hello"}));
    assert!(hello["presetProtocol"].is_null());
    assert!(
        ask(&mut device, read.clone())["error"]
            .as_str()
            .unwrap()
            .contains("Negotiate")
    );
    assert_eq!(ask(&mut device, handshake)["protocol"], 2);
    let first = ask(&mut device, read.clone());
    let slot = json!({"row":0,"column":0});
    let id = first["preset"]["loadId"].as_u64().unwrap();
    let original = &first["preset"]["grid"][0][0];
    assert_eq!(original["model"], "1");
    assert_eq!(original["params"][0]["value"], 50.0);
    let blocks = ask(&mut device, json!({"id":6,"op":"blocks"}));
    assert!(
        blocks["blocks"]
            .as_array()
            .unwrap()
            .iter()
            .any(|b| b["model"] == "1")
    );
    let changed = ask(
        &mut device,
        json!({"id":7,"op":"preset-edit","loadId":id,
        "edit":{"kind":"param","param":"0","at":slot,"value":75}}),
    );
    assert_eq!(
        changed["preset"]["grid"][0][0]["params"][0]["value"], 75.0,
        "{changed}"
    );
    assert_eq!(changed["preset"]["edited"], true);
    for op in ["preset-save", "preset-edit"] {
        let old = ask(
            &mut device,
            json!({"id":8,"op":op,"loadId":id,"edit":{"kind":"remove","at":slot}}),
        );
        assert!(old["error"].as_str().unwrap().contains("changed"));
    }
    let mut id = changed["preset"]["loadId"].clone();
    for edit in [
        json!({"kind":"param-scenes","param":"0","at":slot,"on":true}),
        json!({"kind":"bypass-scenes","at":slot,"on":true}),
        json!({"kind":"scene","scene":1}),
        json!({"kind":"param","param":"0","at":slot,"value":20}),
        json!({"kind":"bypass","at":slot,"bypass":true}),
    ] {
        let answer = ask(
            &mut device,
            json!({"id":9,"op":"preset-edit","loadId":id,"edit":edit}),
        );
        assert!(answer["preset"].is_object(), "{edit} produced {answer}");
        id = answer["preset"]["loadId"].clone();
    }
    let state = ask(&mut device, read.clone());
    let block = &state["preset"]["grid"][0][0];
    assert_eq!(block["params"][0]["scenes"][0], 75.0);
    assert_eq!(block["params"][0]["scenes"][1], 20.0);
    assert_eq!(block["sceneBypass"][1], true);
    let saved = ask(&mut device, json!({"id":10,"op":"preset-save","loadId":id}));
    assert_eq!(saved["preset"]["edited"], false, "{saved}");
    let copy = ask(
        &mut device,
        json!({"id":11,"op":"preset-edit","loadId":saved["preset"]["loadId"],
        "edit":{"kind":"copy","from":slot,"to":{"row":0,"column":1}}}),
    );
    assert_eq!(copy["preset"]["grid"][0][1]["model"], "1", "{copy}");

    // Changing a scene on the unit invalidates an in-flight phone edit.
    push(&mut device, Ble::LinkListening(true));
    device.push(Event::Action(tetrad_app::device::Action::SelectScene(
        tetrad_engine::SceneIndex::new(3).unwrap(),
    )));
    device.step();
    let sent = &device.platform().bluetooth.as_ref().unwrap().sent;
    let event = sent
        .iter()
        .rev()
        .find_map(|command| {
            let Command::LinkSend { message, .. } = command else {
                return None;
            };
            let (header, _) = tetrad_usb::decode::<Value>(message).ok()?;
            (header["event"] == "preset").then_some(header)
        })
        .expect("preset event after changing scene on the unit");
    assert_eq!(event["value"]["scene"], 3);
    assert_ne!(event["value"]["loadId"], copy["preset"]["loadId"]);
    let stale = ask(
        &mut device,
        json!({"id":12,"op":"preset-save","loadId":copy["preset"]["loadId"]}),
    );
    assert!(stale["error"].as_str().unwrap().contains("changed"));

    // Pairing on a new connection must not inherit negotiation or the displayed revision.
    push(
        &mut device,
        Ble::HostConnected {
            address: PHONE,
            bonded: false,
        },
    );
    push(
        &mut device,
        Ble::HostSecured {
            address: PHONE,
            paired: true,
            connection: 2,
        },
    );
    let auth = json!({"id":13,"op":"auth","pin":pin(&device)});
    assert_eq!(ask(&mut device, auth)["authorized"], true);
    assert!(
        ask(&mut device, read)["error"]
            .as_str()
            .unwrap()
            .contains("Negotiate")
    );
}
