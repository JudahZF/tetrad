// @generated from crates/tetrad-extensions/src/protocol.rs by crates/tetrad-extensions/tests/contracts.rs. Do not edit.
// Update: TETRAD_UPDATE_CONTRACTS=1 cargo test --locked -p tetrad-extensions --test contracts

/** Any JSON value. */
export type JsonValue =
  | null
  | boolean
  | number
  | string
  | JsonValue[]
  | { [key: string]: JsonValue };

/** The closed set of SDK v2 operations. Unknown request names receive a typed refusal. */
export type Operation =
  | "ble.notify"
  | "blocks.publish"
  | "controls.list"
  | "controls.set"
  | "controls.setBypass"
  | "controls.toggleBypass"
  | "custom.assignScene"
  | "custom.page"
  | "grid.add"
  | "grid.copy"
  | "grid.current"
  | "grid.input"
  | "grid.mix"
  | "grid.move"
  | "grid.output"
  | "grid.remove"
  | "grid.replace"
  | "grid.split"
  | "grid.swap"
  | "library.captures"
  | "library.copyPreset"
  | "library.irs"
  | "library.presets"
  | "library.renamePreset"
  | "library.setlists"
  | "looper.current"
  | "looper.press"
  | "mappings.assignScene"
  | "mappings.list"
  | "meters.current"
  | "metronome.setEnabled"
  | "midi.send"
  | "performance.current"
  | "performance.setGigView"
  | "performance.setLed"
  | "performance.setMode"
  | "performance.setPage"
  | "performance.status"
  | "presets.current"
  | "presets.load"
  | "presets.save"
  | "presets.step"
  | "scenes.current"
  | "scenes.list"
  | "scenes.rename"
  | "scenes.select"
  | "scenes.setBypassMode"
  | "scenes.setColor"
  | "scenes.setParameterMode"
  | "scenes.values"
  | "storage.delete"
  | "storage.get"
  | "storage.set"
  | "targets.assigned"
  | "targets.set"
  | "tempo.current"
  | "tempo.set"
  | "tempo.tap"
  | "triggers.fire"
  | "tuner.close"
  | "tuner.current"
  | "tuner.open"
  | "ui.confirm"
  | "ui.notice"
  | "ui.page"
  | "ui.setStatus";

/** Host → runner. */
export type HostMessage =
  /** Starts registration. Setup can reserve resources but cannot call the device. */
  | {
    type: "activate";
    protocol: number;
    extension: ExtensionInfo;
    config: JsonValue;
    targets: TargetSpec[];
  }
  /**
   * One event for one handler scope. The runner dispatches events serially and answers
   * each with [`RunnerMessage::Done`].
   */
  | {
    type: "event";
    scope: number;
    event: Event;
  }
  /** The answer to [`RunnerMessage::Request`]. */
  | {
    type: "response";
    id: number;
    result: CallResult;
  }
  /** Run the disposer and exit. The host kills the runner after a bounded wait. */
  | { type: "stop" };

export interface ExtensionInfo {
  id: string;
  version: string;
}

/** Runner → host. */
export type RunnerMessage =
  /**
   * Activation resolved; the host commits these registrations and then sends
   * [`Event::Running`].
   */
  | {
    type: "activated";
    registrations: Registrations;
  }
  /** A host call. The host rejects calls without an active handler scope. */
  | {
    type: "request";
    id: number;
    scope?: number | null;
    method: string;
    params?: JsonValue;
  }
  /**
   * The handler of `scope` settled; the host closes the scope. `result` is what a
   * [`Event::Usb`] handler returned: the reply to the computer. JSON `null` and nothing
   * are the same: no `result`.
   */
  | {
    type: "done";
    scope: number;
    error?: string | null;
    result?: JsonValue;
  }
  | {
    type: "log";
    level: LogLevel;
    text: string;
  }
  /** The runner cannot continue (activation failure, timeout, memory). It exits next. */
  | {
    type: "fault";
    message: string;
  };

/** What an extension declared during activation. */
export interface Registrations {
  /** Exclusive MIDI channels (1..=16) whose voice messages go to this extension only. */
  midiChannels?: number[];
  /** Command IDs with a handler; the settings page shows them as buttons. */
  commands?: string[];
  /** The extension wants [`Event::ControlChanged`] for native edits. */
  controlChanges?: boolean;
  /** Only subscribed changes are sent to a running handler. */
  subscriptions?: Subscription[];
  /** Triggers the extension offers to Mappings, in declaration order. */
  triggers?: TriggerSpec[];
  /**
   * Block IDs with a provider (`blocks`). The host checks each against the
   * manifest's generated blocks and the `blocks` capability.
   */
  blocks?: string[];
  /** The extension answers [`Event::Usb`] (`usb.request`). */
  usb?: boolean;
  /** The extension answers [`Event::Remote`] (`remote.request`). */
  remote?: boolean;
  /** The extension answers [`Event::Ble`] (`ble.request`). */
  ble?: boolean;
}

export type Subscription =
  | "sceneChanged"
  | "tempoChanged"
  | "modeChanged"
  | "meters"
  | "footswitch"
  | "knob"
  | "expression"
  | "widget"
  | "confirmed";

/** One trigger from `triggers`. Mappings show it as "`<extension name> · <label>`". */
export interface TriggerSpec {
  id: string;
  label: string;
}

export type LogLevel =
  | "info"
  | "warn"
  | "error";

export type Event =
  /** Activation committed: initialization writes are allowed in this scope. */
  | { kind: "running" }
  | {
    kind: "midi";
    message: MidiEvent;
  }
  | {
    kind: "command";
    id: string;
  }
  /**
   * A native edit of a block (touch, footswitch, Cortex Control). An extension never hears
   * edits that an extension made.
   */
  | {
    kind: "controlChanged";
    change: ControlChange;
  }
  /** A different preset is loaded; every target handle from before is stale. */
  | { kind: "presetLoaded" }
  | {
    kind: "change";
    subscription: Subscription;
    value: JsonValue;
  }
  /**
   * A message from a computer over USB (`tetrad-usb ext`). The handler's return value,
   * in [`RunnerMessage::Done`], is the reply.
   */
  | {
    kind: "usb";
    message: JsonValue;
  }
  /**
   * A message from the extension's tab on the Remote page. The handler's return value, in
   * [`RunnerMessage::Done`], is the reply to the tab.
   */
  | {
    kind: "remote";
    message: JsonValue;
  }
  /**
   * A message from the Tetrad app over Bluetooth. The handler's return value, in
   * [`RunnerMessage::Done`], is the reply to the app.
   */
  | {
    kind: "ble";
    message: JsonValue;
  }
  /**
   * Build the IR of a generated block from an asset. The handler ends with one
   * [`PUBLISH_BLOCK`] call in this event's scope. This event has the longer
   * [`Limits::build_handler`](crate::runner::Limits::build_handler) budget.
   */
  | {
    kind: "buildBlock";
    block: string;
    /** The name the host gives the result, such as the asset's file stem. */
    variant: string;
    asset: AssetText;
  };

/** An asset file as UTF-8 text. */
export interface AssetText {
  /** The file name, such as `Plexi.nam`. */
  name: string;
  text: string;
}

/** The params of [`PUBLISH_BLOCK`]: `{block, variant, ir}` or `{block, variant, error}`. */
export type BlockPublish = {
  block: string;
  variant: string;
} & BuildOutcome;

export type BuildOutcome =
  /**
   * The provider's IR, not validated: decode it with `qcdsp::Block::from_json` or
   * deserialize and `validate()` it.
   */
  | { ir: JsonValue }
  /** The message of what the provider threw. */
  | { error: string };

/** A channel voice message on a reserved channel. Channels count from 1. */
export type MidiEvent =
  | {
    kind: "cc";
    channel: number;
    controller: number;
    value: number;
  }
  | {
    kind: "pc";
    channel: number;
    program: number;
  }
  | {
    kind: "noteOn";
    channel: number;
    key: number;
    velocity: number;
  }
  | {
    kind: "noteOff";
    channel: number;
    key: number;
    velocity: number;
  };

/** Where a control lives: one block site of the loaded preset. */
export type Site =
  /** Grid slot; row 0..=3, column 0..=7. */
  | {
    site: "slot";
    row: number;
    column: number;
  }
  | {
    site: "input";
    row: number;
  }
  | {
    site: "output";
    row: number;
  }
  | {
    site: "splitter";
    pair: Pair;
  }
  | {
    site: "mixer";
    pair: Pair;
  };

export type Pair =
  | "upper"
  | "lower";

/**
 * A saved reference to one control: the site, the model expected there and what to drive.
 * It never follows a block that moves; a different model at the site is unresolved.
 */
export type Binding = {
  model: number;
  control: ControlKind;
} & Site;

export type ControlKind =
  | {
    kind: "parameter";
    index: number;
  }
  | { kind: "bypass" };

export interface ControlChange {
  block: string;
  parameter?: string | null;
  normalized: number;
  binding: Binding;
  /** Normalized 0..=1 for a parameter; 0 or 1 (bypassed) for bypass. */
  value: number;
}

export type CallResult =
  | { ok: JsonValue }
  | { error: CallError };

export interface CallError {
  code: ErrorCode;
  message: string;
}

/** Typed refusals. `StaleContext` and `ScopeClosed` are expected cancellations, not faults. */
export type ErrorCode =
  | "unknownMethod"
  | "invalidParams"
  | "permissionDenied"
  | "notRunning"
  | "scopeClosed"
  | "staleContext"
  | "conflict"
  | "unresolved"
  | "unsupported"
  | "limitExceeded"
  | "failed";

export interface TargetSpec {
  id: string;
  label: string;
  kind: TargetKind;
}

export type TargetKind =
  | "parameter"
  | "bypass";
