// @tetrad/extensions: the Tetrad extension SDK, extension API 10.
//
// An extension is one module whose default export is `defineExtension({ ... })`. `tetrad-ext
// build` type-checks it, bundles it with esbuild and writes its manifest from the definition's
// literals (id, name, version, description, permissions, settings, targets, triggers, command
// labels, the Remote tab title and blocks). It reads them as text and never runs your code, so
// write these values as literals in the `defineExtension` call.
//
// A permission names what the extension may use. Each one adds to the context its handlers get;
// the types refuse what was not asked for. Permissions do not imply each other: list
// "scenes.read" with "scenes.edit" to read the scene you rename.

/** A JSON value; everything that crosses to the host is JSON. */
export type JsonValue =
  | null
  | boolean
  | number
  | string
  | readonly JsonValue[]
  | { readonly [key: string]: JsonValue };

/**
 * Why the host refused a call. `staleContext` and `scopeClosed` are expected cancellations;
 * `conflict` means the revision you passed is out of date: read again and retry.
 */
export type ErrorCode = import("./generated/protocol.js").ErrorCode;

/** The rejection of every host call. There is no runtime class: test `code`, not `instanceof`. */
export interface HostError extends Error {
  readonly code: ErrorCode;
}

export type Scene = "A" | "B" | "C" | "D" | "E" | "F" | "G" | "H";
export type Channel = 1 | 2 | 3 | 4 | 5 | 6 | 7 | 8 | 9 | 10 | 11 | 12 | 13 | 14 | 15 | 16;
export type Pair = "upper" | "lower";
/** A Grid position. Rows count 0..3, columns 0..7. */
export type Slot = { readonly row: number; readonly column: number };

/** A channel voice message. Channels count 1..16; data bytes 0..127. */
export type MidiMessage =
  | { readonly kind: "cc"; readonly channel: number; readonly controller: number; readonly value: number }
  | { readonly kind: "pc"; readonly channel: number; readonly program: number }
  | { readonly kind: "noteOn"; readonly channel: number; readonly key: number; readonly velocity: number }
  | { readonly kind: "noteOff"; readonly channel: number; readonly key: number; readonly velocity: number };

/** One firing of a declared trigger. Mappings match on the trigger and `source`. */
export type Firing = {
  /** What fired inside the trigger, 1..64 characters, such as "cc:20". */
  readonly source: string;
  /** Display text of the source, at most 48 characters, such as "CC 20". */
  readonly label: string;
  /** 0..1; the host clamps other finite values. */
  readonly value: number;
  /** `true` for a continuous source (a CC); `false` for a press (a note, a PC). */
  readonly continuous: boolean;
  /** A press only: `true` (the default) for a press, `false` for its release. */
  readonly pressed?: boolean;
};

/** A page of a long list. Pass `nextCursor` back as `cursor` for the next page. */
export type Page<T> = { readonly items: readonly T[]; readonly nextCursor: string | null };
/** `limit` is 1..64, 20 when absent. */
export type PageQuery = { readonly limit?: number; readonly cursor?: string };

// ---- Settings and targets --------------------------------------------------------------------

/** A setting the user changes on the extension's page. Handlers read its value. */
export interface Setting<T> {
  readonly kind: "percent" | "number" | "toggle" | "choice" | "scene" | "midiChannel";
  readonly label: string;
  readonly initial: T;
}

/** Declares settings. Labels are 1..32 characters. */
export const setting: {
  /** A whole number 0..100. */
  percent(label: string, initial: number): Setting<number>;
  /** A whole number `min..max`. */
  number(label: string, initial: number, range: { readonly min: number; readonly max: number }): Setting<number>;
  toggle(label: string, initial: boolean): Setting<boolean>;
  /** One of up to 32 options; `initial` is one of their values. */
  choice<const V extends string | number | boolean>(
    label: string,
    initial: NoInfer<V>,
    options: readonly { readonly value: V; readonly label: string }[],
  ): Setting<V>;
  scene(label: string, initial: Scene): Setting<Scene>;
  midiChannel(label: string, initial: Channel): Setting<Channel>;
};

/** A parameter the user assigned to a target. */
export interface Parameter {
  /** `value` is normalized 0..1. */
  setNormalized(value: number): Promise<void>;
}

/** A block whose bypass the user assigned to a target. */
export interface Bypass {
  setBypassed(bypassed: boolean): Promise<void>;
}

export interface Target<T> {
  readonly kind: "parameter" | "bypass";
  readonly label: string;
  /** Type only: what the handler gets. */
  readonly __control?: T;
}

/**
 * Declares targets: controls the user assigns to the extension on its page. A handler gets
 * `null` for a target with nothing assigned. Labels are 1..32 characters.
 */
export const target: {
  parameter(label: string): Target<Parameter>;
  bypass(label: string): Target<Bypass>;
};

// ---- Host domains ----------------------------------------------------------------------------

export type SceneInfo = {
  readonly letter: Scene;
  readonly name: string;
  readonly color: number;
  /** Changes when the scene changes. */
  readonly revision: string;
};

/** A scene you may edit. The edits fail when the scene changed since it was read. */
export type EditableScene = SceneInfo & {
  rename(name: string): Promise<void>;
  setColor(color: number): Promise<void>;
};

export type PresetInfo = {
  /** An opaque setlist ID. */
  readonly setlist: string;
  /** 0-based. */
  readonly index: number;
  readonly name: string;
  /** Unsaved changes. */
  readonly dirty: boolean;
  readonly scene: Scene;
  readonly revision: string;
};

export type GridBlock = {
  readonly row: number;
  readonly column: number;
  readonly model: number;
  readonly bypassed: boolean;
};

export type Grid = {
  /** Pass it to an edit. An edit fails when the Grid changed since this read. */
  readonly revision: string;
  readonly blocks: readonly GridBlock[];
  /** The stock input and output ID of each row, in row order. */
  readonly lanes: readonly { readonly input: number; readonly output: number }[];
  /** The splitter and mixer column of each row pair, upper then lower; `null` when there is none. */
  readonly pairs: readonly { readonly split: number | null; readonly mix: number | null }[];
};

export type Tempo = {
  readonly bpm: number;
  /** The tempo of incoming MIDI clock, or `null` without one. */
  readonly clockBpm: number | null;
  readonly metronome: boolean;
};

export type Tuner = {
  readonly open: boolean;
  readonly muted: boolean;
  readonly referenceHz: number;
  /** The reading, or `null` without a note. */
  readonly reading: number | null;
};

export type Looper = {
  readonly state: number;
  readonly reverse: boolean;
  readonly halfSpeed: boolean;
  readonly oneShot: boolean;
  readonly armed: boolean;
};

export type LooperButton =
  | "recordOverdub"
  | "playStop"
  | "undo"
  | "reverse"
  | "halfSpeed"
  | "oneShot"
  | "punchIn"
  | "duplicate";

export type FootswitchMode = "preset" | "scene" | "custom";

export type DeviceStatus = {
  readonly device: "quadCortex" | "quadCortexMini";
  readonly version: string;
  readonly presetLoaded: boolean;
  readonly dspFault: boolean;
  readonly standby: boolean;
  readonly clock: { readonly usb: boolean; readonly din: boolean };
};

export type Performance = {
  readonly mode: string;
  readonly customPage: number;
  readonly gigView: boolean;
  /** Expression pedal positions, `null` for a pedal that is not connected. */
  readonly pedals: readonly (number | null)[];
};

export type Meters = {
  readonly cpuPercent: number | null;
  readonly inputs: readonly (number | null)[];
  readonly outputs: readonly (number | null)[];
  readonly rowMeters: readonly (number | null)[];
  readonly inputClips: readonly boolean[];
  readonly outputClips: readonly boolean[];
};

/** A parameter of the loaded preset, as `controls.parameters` returns it. */
export type ParameterInfo = {
  /** The block name the Grid shows. */
  readonly block: string;
  readonly name: string;
  /** 0..1. */
  readonly normalized: number;
};

/** One block site of the loaded preset. Grid rows count 0..3, columns 0..7. */
export type Site =
  | { readonly site: "slot"; readonly row: number; readonly column: number }
  | { readonly site: "input"; readonly row: number }
  | { readonly site: "output"; readonly row: number }
  | { readonly site: "splitter"; readonly pair: Pair }
  | { readonly site: "mixer"; readonly pair: Pair };

/** A parameter of a block, as `controls.blocks` returns it. */
export type BlockParameter = {
  readonly index: number;
  readonly name: string;
  /** 0..1. */
  readonly value: number;
};

/** One block of the loaded preset, as `controls.blocks` returns it. */
export type BlockInfo<P = BlockParameter> = Site & {
  readonly revision: string;
  readonly model: number;
  /** The name the Grid shows: the capture name of a Neural Capture block, else the model name. */
  readonly name: string;
  readonly bypassed: boolean;
  readonly parameters: readonly P[];
};

/** A block you may edit. */
export type EditableBlock = BlockInfo<BlockParameter & Parameter> &
  Bypass & {
    toggleBypass(): Promise<void>;
  };

export type MappingRow = {
  readonly id: string;
  readonly trigger: string;
  readonly action: string;
  readonly summary: string;
};

/** One element of the extension's page. IDs are what `on.widget` gets. */
export type Widget =
  | { readonly kind: "label"; readonly text: string }
  | { readonly kind: "button"; readonly id: string; readonly label: string }
  /** `value` is a whole percent, 0..100. */
  | { readonly kind: "slider"; readonly id: string; readonly label: string; readonly value: number };

/** A button press (`value` absent) or a slider move (`value` 0..100) on the extension's page. */
export type WidgetEvent = { readonly id: string; readonly value?: number };

/** The user's answer to `ui.confirm`. */
export type ConfirmEvent = { readonly request: string; readonly accept: boolean };

export type CustomSlot = {
  /** 0..9: A–D, Down, E–H, Tap. */
  readonly slot: number;
  readonly label: string;
  readonly detail: string;
};

/** A footswitch press or release. Switches count 0..10. */
export type FootswitchEvent = { readonly switch: number; readonly pressed: boolean };
/** A turn of a knob, in detents (positive is clockwise). Knobs count 0..10. */
export type KnobEvent = { readonly knob: number; readonly delta: number };
/** An expression pedal moved. Pedals count 1..2; `value` is 0..1. */
export type ExpressionEvent = { readonly pedal: number; readonly value: number };

export type ControlKind =
  | { readonly kind: "parameter"; readonly index: number }
  | { readonly kind: "bypass" };

/** A reference to one control: a site, the model expected there and what to drive. */
export type Binding = Site & { readonly model: number; readonly control: ControlKind };

/** A native edit (touch, footswitch, Cortex Control). Extensions never hear their own edits. */
export type ControlChange = {
  readonly binding: Binding;
  /** Normalized 0..1 for a parameter; 0 or 1 (bypassed) for the bypass. */
  readonly value: number;
  readonly block: string;
  /** The parameter name, or `null` for the bypass. */
  readonly parameter: string | null;
  /** 0..1 for a parameter; 0 or 1 (bypassed) for the bypass. */
  readonly normalized: number;
};

/**
 * Every permission and what it adds to the context. Permission names are the manifest
 * capabilities with a dot: `"midi.receive"` is `midiReceive`.
 */
export type Features = {
  /** `on.midiMessage` and `setup`. */
  "midi.receive": {};
  "midi.send": { readonly midi: { send(message: MidiMessage): Promise<void> } };
  /** `controls.parameters` and `on.controlChanged`. */
  "controls.read": {};
  /** Parameters from `controls.parameters` can be set. */
  "controls.edit": {};
  storage: {
    readonly storage: {
      /** `null` when the key is not set. */
      get(key: string): Promise<JsonValue>;
      set(key: string, value: JsonValue): Promise<void>;
      delete(key: string): Promise<void>;
    };
  };
  /** `scenes.current`, `scenes.list` and `on.sceneChanged`. */
  "scenes.read": {};
  "scenes.select": { readonly scenes: { select(scene: Scene): Promise<void> } };
  /** Scenes from `scenes.current` and `scenes.list` can be renamed and recoloured. */
  "scenes.edit": {};
  "presets.read": { readonly presets: { current(): Promise<PresetInfo | null> } };
  /** Saves the loaded preset. It fails when the preset changed since the read. */
  "presets.save": { readonly presets: { save(preset: { readonly revision: string }): Promise<void> } };
  "presets.load": {
    readonly presets: {
      load(preset: { readonly setlist: string; readonly index: number }): Promise<void>;
      /** The next (1) or previous (-1) preset. */
      step(step: 1 | -1): Promise<void>;
    };
  };
  "performance.read": {
    readonly tempo: { current(): Promise<Tempo> };
    readonly tuner: { current(): Promise<Tuner> };
    /** `null` when the looper is not in the preset. */
    readonly looper: { current(): Promise<Looper | null> };
    readonly performance: { current(): Promise<Performance>; status(): Promise<DeviceStatus> };
  };
  "performance.write": {
    readonly tempo: { set(bpm: number): Promise<void>; tap(): Promise<void> };
    readonly metronome: { setEnabled(enabled: boolean): Promise<void> };
    readonly tuner: { open(): Promise<void>; close(): Promise<void> };
    readonly looper: { press(button: LooperButton): Promise<void> };
    readonly performance: {
      setMode(mode: FootswitchMode): Promise<void>;
      setPage(page: 1 | 2 | 3 | 4): Promise<void>;
      setGigView(open: boolean): Promise<void>;
      /** Hint for an empty Custom switch. Native indicators take priority. */
      setLed(options: { readonly slot: 0|1|2|3|4|5|6|7; readonly color: readonly [number, number, number] | null }): Promise<void>;
    };
  };
  "grid.read": { readonly grid: { current(): Promise<Grid> } };
  "grid.edit": {
    readonly grid: {
      add(edit: { readonly at: Slot; readonly model: number; readonly revision: string }): Promise<void>;
      replace(edit: { readonly at: Slot; readonly model: number; readonly revision: string }): Promise<void>;
      remove(edit: { readonly at: Slot; readonly revision: string }): Promise<void>;
      move(edit: { readonly from: Slot; readonly to: Slot; readonly revision: string }): Promise<void>;
      swap(edit: { readonly from: Slot; readonly to: Slot; readonly revision: string }): Promise<void>;
      copy(edit: { readonly from: Slot; readonly to: Slot; readonly revision: string }): Promise<void>;
      split(edit: { readonly pair: Pair; readonly column: number | null; readonly revision: string }): Promise<void>;
      mix(edit: { readonly pair: Pair; readonly column: number | null; readonly revision: string }): Promise<void>;
      /** Sets the input of a row to a stock input `port`. */
      input(edit: { readonly row: number; readonly port: number; readonly revision: string }): Promise<void>;
      /** Sets the output of a row to a stock output `port`. */
      output(edit: { readonly row: number; readonly port: number; readonly revision: string }): Promise<void>;
    };
  };
  "library.read": {
    readonly library: {
      setlists(query?: PageQuery): Promise<Page<{ readonly id: string; readonly name: string }>>;
      presets(query: PageQuery & { readonly setlist: string }): Promise<Page<{ readonly index: number; readonly name: string }>>;
      captures(query?: PageQuery): Promise<Page<{ readonly id: string; readonly name: string }>>;
      irs(query?: PageQuery): Promise<Page<{ readonly id: string; readonly name: string }>>;
    };
  };
  "library.edit": {
    readonly library: {
      renamePreset(edit: { readonly setlist: string; readonly index: number; readonly name: string }): Promise<void>;
      copyPreset(edit: { readonly setlist: string; readonly index: number; readonly to: string }): Promise<void>;
    };
  };
  /** `meters.current` and `on.meters`. */
  "meters.read": { readonly meters: { current(): Promise<Meters> } };
  /** The mappings and Custom footswitch page of the loaded preset. */
  "mappings.read": {
    readonly mappings: {
      list(): Promise<{ readonly revision: string; readonly rows: readonly MappingRow[] }>;
    };
    readonly custom: {
      page(query: { readonly page: 1 | 2 | 3 | 4 }): Promise<{
        readonly revision: string;
        readonly slots: readonly CustomSlot[];
      }>;
    };
  };
  "mappings.edit": {
    readonly mappings: {
      /** Makes the mapping `id` select `scene`. */
      assignScene(edit: { readonly revision: string; readonly id: string; readonly scene: Scene }): Promise<void>;
    };
    readonly custom: {
      /** Makes a press of `slot` on Custom page `page` select `scene`, in the loaded preset. */
      assignScene(edit: {
        readonly revision: string;
        readonly page: 1 | 2 | 3 | 4;
        readonly slot: number;
        readonly scene: Scene;
      }): Promise<void>;
    };
  };
  /** `on.footswitch`, `on.knob` and `on.expression`. */
  "inputs.read": {};
  /** Builds DSP blocks: `blocks` in the definition. */
  blocks: {};
  /** A tab on the Remote page: `remote` in the definition and `remote.html` in the project. */
  remote: {};
  /** Messages from a computer over the USB cable: `usb` in the definition. */
  usb: {};
  /** Messages from the Tetrad app over Bluetooth (`ble` in the definition), and pushes to it. */
  ble: {
    readonly ble: {
      /** Resolves `true` when it went out, `false` when no app with the PIN is connected. */
      notify(value: JsonValue): Promise<boolean>;
    };
  };
};

export type Permission = keyof Features;

type UnionToIntersection<U> = (U extends unknown ? (x: U) => void : never) extends (x: infer T) => void ? T : never;

type Settings = { readonly [key: string]: Setting<unknown> };
type Targets = { readonly [id: string]: Target<unknown> };

/** The value of each setting. */
export type SettingValues<S extends Settings> = { readonly [K in keyof S]: S[K]["initial"] };

type Controls<P extends Permission> = "controls.read" extends P
  ? {
      readonly controls: {
        /** The parameters of the loaded preset, at most `limit`, in Grid order. */
        parameters(query: { readonly limit: number }): Promise<
          readonly (ParameterInfo & ("controls.edit" extends P ? Parameter : {}))[]
        >;
        /** The blocks of the loaded preset, at most `limit`, in Grid order. */
        blocks(query: { readonly limit: number }): Promise<
          readonly ("controls.edit" extends P ? EditableBlock : BlockInfo)[]
        >;
      };
    }
  : {};

export type SceneBlock = Site & { readonly revision: string; readonly model: number };
export type SceneValues = {
  readonly revision: string;
  readonly bypassMode: boolean;
  readonly bypassed: readonly boolean[];
  readonly parameters: readonly {
    readonly index: number;
    readonly sceneMode: boolean;
    readonly values: readonly number[];
  }[];
};

type SceneControls<P extends Permission> =
  ("scenes.read" | "controls.read" extends P
    ? { readonly scenes: { values(query: SceneBlock): Promise<SceneValues> } }
    : {}) &
  ("scenes.edit" | "controls.edit" extends P
    ? { readonly scenes: {
        setParameterMode(query: SceneBlock & { readonly index: number; readonly enabled: boolean }): Promise<void>;
        setBypassMode(query: SceneBlock & { readonly enabled: boolean }): Promise<void>;
      } }
    : {});

type ScenesRead<P extends Permission> = "scenes.read" extends P
  ? {
      readonly scenes: {
        current(): Promise<"scenes.edit" extends P ? EditableScene : SceneInfo>;
        list(): Promise<readonly ("scenes.edit" extends P ? EditableScene : SceneInfo)[]>;
      };
    }
  : {};

/**
 * What every handler gets. It is valid while the handler runs: calls after it settles reject
 * with `scopeClosed`, and calls after a preset change reject with `staleContext`.
 */
export type Context<P extends Permission, S extends Settings, T extends Targets, R extends string> = {
  readonly settings: SettingValues<S>;
  readonly targets: { readonly [K in keyof T]: (T[K] extends Target<infer C> ? C : never) | null };
  readonly triggers: { readonly [K in R]: { fire(firing: Firing): Promise<void> } };
  readonly ui: {
    /** Replaces the status text on the extension's page with one line. */
    status(text: string): Promise<void>;
    /** Replaces the status text on the extension's page. */
    setStatus(lines: readonly string[]): Promise<void>;
    /** Shows a short notice on the screen. */
    notice(text: string): Promise<void>;
    /** Replaces the controls on the extension's page; at most 16. */
    page(widgets: readonly Widget[]): Promise<void>;
    /** Asks the user to confirm `message`. Resolves with a request token; `on.confirmed` gets the answer. */
    confirm(message: string): Promise<string>;
  };
  /** Writes to the extension's log. */
  log(...args: readonly unknown[]): void;
  warn(...args: readonly unknown[]): void;
  error(...args: readonly unknown[]): void;
} & Controls<P> &
  ScenesRead<P> & SceneControls<P> &
  UnionToIntersection<Features[P]>;

/** A handler runs to completion before the next event; it may be async. */
export type Handler<C> = (context: C) => void | Promise<void>;

/** A request handler: its return value, as JSON, is the reply; a throw replies with an error. */
export type RequestHandler<C> = (context: C & { readonly message: JsonValue }) => JsonValue | Promise<JsonValue>;

export type Events<P extends Permission, C> = {
  /** Once, after the extension starts. */
  ready: Handler<C>;
  /** A different preset is loaded. */
  presetLoaded: Handler<C>;
  /** A control from `ui.page` was used. */
  widget: Handler<C & { readonly event: WidgetEvent }>;
  /** The user answered a `ui.confirm`. */
  confirmed: Handler<C & { readonly event: ConfirmEvent }>;
  sceneChanged: "scenes.read" extends P
    ? Handler<C & { readonly event: { readonly current: Scene; readonly previous: Scene } }>
    : never;
  /** A voice message on a channel the extension reserved in `setup`. */
  midiMessage: "midi.receive" extends P ? Handler<C & { readonly event: MidiMessage }> : never;
  controlChanged: "controls.read" extends P ? Handler<C & { readonly event: ControlChange }> : never;
  tempoChanged: "performance.read" extends P ? Handler<C & { readonly event: Tempo }> : never;
  /** The footswitch mode or the Custom page changed. */
  modeChanged: "performance.read" extends P ? Handler<C & { readonly event: Performance }> : never;
  /** New meter readings, a few times a second. */
  meters: "meters.read" extends P ? Handler<C & { readonly event: Meters }> : never;
  footswitch: "inputs.read" extends P ? Handler<C & { readonly event: FootswitchEvent }> : never;
  knob: "inputs.read" extends P ? Handler<C & { readonly event: KnobEvent }> : never;
  expression: "inputs.read" extends P ? Handler<C & { readonly event: ExpressionEvent }> : never;
};

// ---- DSP blocks ------------------------------------------------------------------------------

export type Category =
  | "guitar_overdrive"
  | "guitar_amplifier"
  | "bass_amplifier"
  | "bass_overdrive"
  | "equalizer"
  | "compressor"
  | "delay"
  | "modulation"
  | "reverb"
  | "wah"
  | "utility"
  | "pitch"
  | "filter"
  | "synth";

/** An asset file the user chose for a generated block, as UTF-8 text. */
export type Asset = {
  /** The file name, such as "Plexi.nam". */
  readonly name: string;
  readonly text: string;
};

/**
 * A qcdsp IR graph, as `BlockBuilder.finish` returns it. Tetrad validates it, replaces its
 * name, blob name and category from the definition, and compiles it for the DSP.
 */
export type BlockIr = { readonly [key: string]: JsonValue };

/**
 * A DSP block built at run time from each asset file the user chooses. A block with fixed IR
 * needs no code: put it in a data-only extension (`tetrad-ext init --blocks`).
 */
export type BlockDefinition = {
  /** 1..32 characters. */
  readonly name: string;
  readonly category: Category;
  readonly asset: {
    /** What the file is, such as "NAM model"; 1..32 characters. */
    readonly label: string;
    /** 1..8 lowercase extensions with the dot, such as ".nam". */
    readonly extensions: readonly string[];
  };
  /**
   * Builds the IR of one asset. It runs with a longer budget than other handlers: 5 s in all
   * and 2 s of CPU time for each piece of synchronous work. A throw shows as a failed build.
   */
  build(args: { readonly asset: Asset; readonly builder: BlockBuilder }): BlockIr | Promise<BlockIr>;
};

/** A value in a block graph: an opaque handle that only its own builder accepts. */
export type Signal = number & { readonly __tetradSignal: true };

/** One persistent sample value. A read gives the value of the previous sample. */
export type State = { readonly signal: Signal };

/** A delay line, zero at the start. A read gives the sample written `samples` samples ago. */
export type Delay = { readonly signal: Signal };

/**
 * Builds a qcdsp IR graph, like qcdsp's `BlockBuilder`. The graph runs once per sample on
 * 32-bit floats in DSP units. A method throws on a bad value, on a signal from another
 * builder and after `finish`. Limits: 65536 nodes, 256 parameters, 4096 states, 4096 delays
 * and 16M delay samples in all.
 */
export interface BlockBuilder {
  /** The input sample. */
  input(): Signal;
  constant(value: number): Signal;
  /**
   * A control in DSP units; the unit shows it as 0..1 mapped onto `min..max`. Names are
   * unique in the block.
   */
  parameter(name: string, min: number, max: number, initial: number): Signal;
  state(initial: number): State;
  /** `samples` is a whole number, 1 or more. */
  delay(samples: number): Delay;
  add(lhs: Signal, rhs: Signal): Signal;
  sub(lhs: Signal, rhs: Signal): Signal;
  mul(lhs: Signal, rhs: Signal): Signal;
  min(lhs: Signal, rhs: Signal): Signal;
  max(lhs: Signal, rhs: Signal): Signal;
  /** `lhs * recip(rhs)`. */
  div(lhs: Signal, rhs: Signal): Signal;
  neg(input: Signal): Signal;
  abs(input: Signal): Signal;
  /**
   * `1 / input`, relative error about 2^-22. `|input|` must be about 1e-37..1e37: outside
   * that range the result can be infinite or NaN, which faults the block on the DSP.
   */
  recip(input: Signal): Signal;
  /** A clamped Padé tanh, within 1e-4 of tanh. */
  tanh(input: Signal): Signal;
  /** `0.5 + 0.5 * tanh(input / 2)`. */
  sigmoid(input: Signal): Signal;
  /** Sets the value of `state` for the next sample. At most one update per state. */
  updateState(state: State, value: Signal): void;
  /** Writes `value` into `delay` for this sample. At most one update per delay. */
  updateDelay(delay: Delay, value: Signal): void;
  /** Computes channel A only and copies it to channel B, at half the cost of stereo. */
  mono(): void;
  /**
   * Starts the block's network (IR 3): vector operations on channel buffers that run before the
   * graph, for convolutional models such as NAM WaveNets. A block has at most one network, and
   * a block with a network is mono.
   */
  network(): NetworkBuilder;
  /** Ends the graph with `output` as the block's output sample. */
  finish(output: Signal): BlockIr;
}

/** A buffer of channels in a network: an opaque handle that only its own network accepts. */
export type NetBuffer = number & { readonly __tetradNetBuffer: true };

/** Options of a convolution. Weights are ordered `[output][input][kernel]`. */
export type ConvOptions = {
  /** Taps, 1 to 16 (1 is a dense 1×1 layer). Default 1. */
  readonly kernel?: number;
  /** Samples between taps, 1 to 65536. Default 1. */
  readonly dilation?: number;
  readonly weights: readonly number[];
  /** One value per output channel. */
  readonly bias?: readonly number[];
  /** Add to the output buffer instead of replacing it. */
  readonly accumulate?: boolean;
};

/**
 * Builds a network. It runs once per sample: every operation reads and writes whole buffers.
 * A buffer is written before it is read, and a buffer whose history a convolution reads (kernel
 * above 1) does not change after that convolution. Limits: 1024 buffers, 64 channels per
 * buffer, 4096 operations, 2^20 weights.
 */
export interface NetworkBuilder {
  /** The block input: one channel. */
  input(): NetBuffer;
  buffer(channels: number): NetBuffer;
  /** `buffer *= parameter`, where `parameter` is a parameter signal of the same block. */
  gain(buffer: NetBuffer, parameter: Signal): void;
  /**
   * A causal dilated convolution: `output[o] (+)= bias[o] + Σ_i Σ_k weights[o][i][k] ·
   * input[i](t − (kernel − 1 − k) · dilation)`.
   */
  conv(input: NetBuffer, output: NetBuffer, options: ConvOptions): void;
  /**
   * In place; `tanh` is the same clamped Padé approximation as `BlockBuilder.tanh`.
   * `{ leakyRelu: s }` is `max(x, s · x)`, with `s` from 0 to 1.
   */
  activation(buffer: NetBuffer, fn: "tanh" | "hardtanh" | "relu" | { readonly leakyRelu: number }): void;
  /** `output += input` (same channel count). */
  add(input: NetBuffer, output: NetBuffer): void;
  /** `output = input` (same channel count). */
  copy(input: NetBuffer, output: NetBuffer): void;
  /** Ends the network; the signal is `buffer` (one channel) for each sample. */
  output(buffer: NetBuffer): Signal;
}

// ---- The definition --------------------------------------------------------------------------

export type Definition<
  P extends Permission,
  S extends Settings,
  T extends Targets,
  R extends string,
  C = Context<P, S, T, R>,
> = {
  /** At least two dot-separated segments of [a-z0-9-], at most 64 characters. */
  readonly id: string;
  /** 1..48 characters. */
  readonly name: string;
  /** Semantic version, such as "1.2.0". */
  readonly version: string;
  /** At most 280 characters. */
  readonly description?: string;
  readonly permissions?: readonly P[];
  /** At most 16. Keys are 1..32 characters of [A-Za-z0-9_], starting with a letter. */
  readonly settings?: S;
  /** IDs are 1..32 characters of [a-z0-9-]. */
  readonly targets?: T;
  /**
   * Triggers the extension offers to Mappings, shown as "<name> · <label>". At most 8; labels
   * are 1..48 characters. `{key}` in a label shows the value of setting `key`: "Ch {channel}".
   */
  readonly triggers?: { readonly [K in R]: { readonly label: string } };
  /** Buttons on the extension's page. At most 16; IDs are 1..32 characters of [a-z0-9-]. */
  readonly commands?: { readonly [id: string]: { readonly label: string; readonly run: Handler<C> } };
  /** Runs before `ready`; it cannot call the host. It may return a function to run at stop. */
  readonly setup?: "midi.receive" extends P
    ? (context: {
        readonly settings: SettingValues<S>;
        /** Takes a channel exclusively; its voice messages go only to this extension. */
        readonly midi: { reserveChannel(channel: Channel): void };
        log(...args: readonly unknown[]): void;
        warn(...args: readonly unknown[]): void;
        error(...args: readonly unknown[]): void;
      }) => void | (() => void)
    : never;
  readonly on?: Partial<Events<P, C>>;
  /** The tab on the Remote page. Its page is `remote.html`; `tetrad.send(message)` calls `request`. */
  readonly remote?: "remote" extends P
    ? { readonly title: string; readonly request: RequestHandler<C> }
    : never;
  /** `tetrad-usb ext <id> <json>` calls `request`. */
  readonly usb?: "usb" extends P ? { readonly request: RequestHandler<C> } : never;
  /** The Tetrad app's `extension` request calls `request`. */
  readonly ble?: "ble" extends P ? { readonly request: RequestHandler<C> } : never;
  /** DSP blocks. At most 16; IDs are 1..32 characters of [a-z0-9-]. */
  readonly blocks?: "blocks" extends P ? { readonly [id: string]: BlockDefinition } : never;
};

/** Checks and returns the definition. Export the result as the module's default export. */
export function defineExtension<
  const P extends Permission = never,
  const S extends Settings = {},
  const T extends Targets = {},
  const R extends string = never,
>(definition: Definition<P, S, T, R>): Definition<P, S, T, R>;
