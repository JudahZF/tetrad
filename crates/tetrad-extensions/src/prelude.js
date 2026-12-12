// SDK v2. The host checks every call, including calls from hand-written modules.
(() => {
  "use strict";
  const native = globalThis.__tetrad_native;
  delete globalThis.__tetrad_native;
  const call = (method, scope, params = {}) =>
    native.call(method, scope, JSON.stringify(params)).then(JSON.parse);
  const message = (e) => (e instanceof Error ? e.message : String(e)).slice(0, 1024);
  const text = (args) => args.map((a) => (typeof a === "string" ? a : JSON.stringify(a))).join(" ");
  const logs = {
    log: (...args) => native.log("info", text(args)),
    warn: (...args) => native.log("warn", text(args)),
    error: (...args) => native.log("error", text(args)),
  };
  let settings, disposer, targetSpecs, triggers;
  const handlers = new Map();
  const providers = new Map();
  const commands = new Map();
  const checked = (name, fn) => {
    if (typeof fn !== "function") throw new TypeError(name + " must be a function");
    return fn;
  };
  // The IR builder mirrors qcdsp's BlockBuilder and emits its JSON IR (qcdsp graph.rs). Nodes
  // live in flat arrays. A signal is the number `graph * NODE_SPAN + node`, so a signal from
  // another builder fails the range check. Limits are qcdsp's; Tetrad validates again.
  const MAX_NODES = 65536;
  const MAX_PARAMETERS = 256;
  const MAX_MEMORIES = 4096;
  const MAX_DELAY_SAMPLES = 16 * 1024 * 1024;
  const NODE_SPAN = 2 * MAX_NODES;
  // Op codes index OPS: 0 input, 1 constant, 2..4 indexed reads, 5..10 binary, 11..15 unary,
  // 16 the network output.
  const OPS = [
    "input",
    "constant",
    "parameter",
    "state",
    "delay",
    "add",
    "sub",
    "mul",
    "min",
    "max",
    "div",
    "neg",
    "abs",
    "recip",
    "tanh",
    "sigmoid",
    "network",
  ];
  const OP_DIV = 10;
  const OP_RECIP = 13;
  const OP_NETWORK = 16;
  // qcdsp network.rs limits.
  const MAX_BUFFERS = 1024;
  const MAX_CHANNELS = 64;
  const MAX_NETWORK_OPS = 4096;
  // Weights and biases of all convolutions of a network together (qcdsp `MAX_WEIGHTS`).
  const MAX_NETWORK_WEIGHTS = 1 << 20;
  const MAX_KERNEL = 16;
  const MAX_DILATION = 1 << 16;
  const ACTIVATIONS = ["tanh", "hardtanh", "relu"];
  let nextGraph = 1;
  // qcdsp reads every value as an f32; JSON keeps the shorter f64 text.
  const f32 = (what, value) => {
    if (typeof value !== "number" || !Number.isFinite(Math.fround(value))) {
      throw new RangeError(`${what} must be a finite 32-bit float`);
    }
    return value;
  };

  const makeBuilder = () => {
    const graph = nextGraph++;
    const ops = [0];
    const as = [0];
    const bs = [0];
    const parameters = [];
    const states = [];
    const delays = [];
    let isMono = false;
    let finished = false;
    let network = null;
    let delaySamples = 0;
    const live = () => {
      if (finished) throw new Error("the block builder is finished");
    };
    const node = (signal) => {
      const index = signal - graph * NODE_SPAN;
      if (!Number.isInteger(signal) || index < 0 || index >= ops.length) {
        throw new TypeError("signal belongs to another block builder");
      }
      return index;
    };
    const push = (op, a, b) => {
      live();
      if (ops.length >= MAX_NODES) throw new RangeError(`a block has at most ${MAX_NODES} nodes`);
      ops.push(op);
      as.push(a);
      bs.push(b);
      return graph * NODE_SPAN + ops.length - 1;
    };
    const binary = (op) => (lhs, rhs) => push(op, node(lhs), node(rhs));
    const unary = (op) => (input) => push(op, node(input), 0);
    // A state or delay handle of this builder; `op` is its read node's op code.
    const memory = (handle, op, list, what) => {
      const index = node(handle === null || typeof handle !== "object" ? undefined : handle.signal);
      if (ops[index] !== op) throw new TypeError(`not a ${what} of this block builder`);
      const entry = list[as[index]];
      if (entry.update !== null) throw new Error(`the ${what} already has an update`);
      return entry;
    };
    const emit = (i) => {
      const op = ops[i];
      if (op === 0) return { op: "input" };
      if (op === OP_NETWORK) return { op: "network" };
      if (op === 1) return { op: "constant", value: as[i] };
      if (op <= 4) return { op: OPS[op], index: as[i] };
      if (op <= OP_DIV) return { op: "binary", kind: OPS[op], lhs: as[i], rhs: bs[i] };
      return { op: OPS[op], input: as[i] };
    };
    return Object.freeze({
      input: () => (live(), graph * NODE_SPAN),
      constant: (value) => push(1, f32("constant", value), 0),
      parameter: (name, min, max, initial) => {
        live();
        if (typeof name !== "string" || name.trim() === "") {
          throw new TypeError("parameter name must be a non-empty string");
        }
        const [lo, hi, value] = [f32("min", min), f32("max", max), f32("default", initial)];
        const [flo, fhi, fvalue] = [lo, hi, value].map(Math.fround);
        // min < max as f32: the unit divides by max - min.
        if (!(flo < fhi) || fvalue < flo || fvalue > fhi || !Number.isFinite(Math.fround(fhi - flo))) {
          throw new RangeError(`parameter ${name} needs min < max and min <= default <= max`);
        }
        if (parameters.some((p) => p.name === name)) throw new Error(`parameter ${name} exists`);
        if (parameters.length >= MAX_PARAMETERS) {
          throw new RangeError(`a block has at most ${MAX_PARAMETERS} parameters`);
        }
        const signal = push(2, parameters.length, 0);
        parameters.push({ name, min: lo, max: hi, default: value });
        return signal;
      },
      state: (initial) => {
        const value = f32("state", initial);
        if (states.length >= MAX_MEMORIES) throw new RangeError(`at most ${MAX_MEMORIES} states`);
        const signal = push(3, states.length, 0);
        states.push({ initial: value, update: null });
        return Object.freeze({ signal });
      },
      delay: (samples) => {
        if (!Number.isInteger(samples) || samples < 1 || delaySamples + samples > MAX_DELAY_SAMPLES) {
          throw new RangeError(`delay lengths are whole samples, at most ${MAX_DELAY_SAMPLES} in all`);
        }
        if (delays.length >= MAX_MEMORIES) throw new RangeError(`at most ${MAX_MEMORIES} delays`);
        const signal = push(4, delays.length, 0);
        delays.push({ initial: samples, update: null });
        delaySamples += samples;
        return Object.freeze({ signal });
      },
      add: binary(5),
      sub: binary(6),
      mul: binary(7),
      min: binary(8),
      max: binary(9),
      div: binary(OP_DIV),
      neg: unary(11),
      abs: unary(12),
      recip: unary(OP_RECIP),
      tanh: unary(14),
      sigmoid: unary(15),
      updateState: (state, value) => {
        live();
        const update = node(value);
        memory(state, 3, states, "state").update = update;
      },
      updateDelay: (delay, value) => {
        live();
        const update = node(value);
        memory(delay, 4, delays, "delay").update = update;
      },
      mono: () => {
        live();
        isMono = true;
      },
      // IR 3: a network of vector operations that runs before the graph (qcdsp network.rs).
      // A buffer handle is `graph * NODE_SPAN + MAX_NODES + buffer`: the upper half of the span,
      // which signals never use, so another builder's buffer and any signal are refused. Buffer 0
      // is the block input. `output` ends the network and
      // returns the signal of its output for each sample. A block has one network and is mono.
      network: () => {
        live();
        if (network !== null) throw new Error("a block has at most one network");
        const buffers = [1];
        const netOps = [];
        let ended = false;
        let weightCount = 0;
        network = { buffers, ops: netOps, output: 0 };
        const bufferBase = graph * NODE_SPAN + MAX_NODES;
        const unfinished = () => {
          live();
          if (ended) throw new Error("the network is finished");
        };
        const open = () => {
          unfinished();
          if (netOps.length >= MAX_NETWORK_OPS) {
            throw new RangeError(`a network has at most ${MAX_NETWORK_OPS} operations`);
          }
        };
        const buffer = (handle) => {
          const index = handle - bufferBase;
          if (!Number.isInteger(handle) || index < 0 || index >= buffers.length) {
            throw new TypeError("not a buffer of this network");
          }
          return index;
        };
        const floats = (what, values) => {
          if (!Array.isArray(values)) throw new TypeError(`${what} must be an array of numbers`);
          return values.map((value) => f32(what, value));
        };
        return Object.freeze({
          input: () => (live(), bufferBase),
          buffer: (channels) => {
            open();
            if (!Number.isInteger(channels) || channels < 1 || channels > MAX_CHANNELS) {
              throw new RangeError(`a buffer has 1 to ${MAX_CHANNELS} channels`);
            }
            if (buffers.length >= MAX_BUFFERS) throw new RangeError(`at most ${MAX_BUFFERS} buffers`);
            buffers.push(channels);
            return bufferBase + buffers.length - 1;
          },
          gain: (target, parameter) => {
            open();
            const index = node(parameter);
            if (ops[index] !== 2) throw new TypeError("gain takes a parameter of this block builder");
            netOps.push({ op: "gain", buffer: buffer(target), parameter: as[index] });
          },
          conv: (input, output, options) => {
            open();
            const { kernel = 1, dilation = 1, weights, bias, accumulate = false } = options ?? {};
            if (
              !Number.isInteger(kernel) ||
              kernel < 1 ||
              kernel > MAX_KERNEL ||
              !Number.isInteger(dilation) ||
              dilation < 1 ||
              dilation > MAX_DILATION
            ) {
              throw new RangeError(`kernel 1 to ${MAX_KERNEL}, dilation 1 to ${MAX_DILATION}`);
            }
            const [from, to] = [buffer(input), buffer(output)];
            const count = buffers[to] * (buffers[from] * kernel + (bias === undefined ? 0 : 1));
            if (weightCount + count > MAX_NETWORK_WEIGHTS) {
              throw new RangeError(`a network has at most ${MAX_NETWORK_WEIGHTS} weights and biases`);
            }
            const w = floats("weights", weights);
            if (w.length !== buffers[from] * buffers[to] * kernel) {
              throw new RangeError("weights need output channels × input channels × kernel values");
            }
            const op = { op: "conv", input: from, output: to, kernel, dilation, weights: w };
            if (bias !== undefined) {
              op.bias = floats("bias", bias);
              if (op.bias.length !== buffers[to])
                throw new RangeError("bias needs one value per output channel");
            }
            if (accumulate) op.accumulate = true;
            netOps.push(op);
            weightCount += count;
          },
          activation: (target, fn) => {
            open();
            let fnIr = fn;
            if (typeof fn === "object" && fn !== null && Object.keys(fn).join() === "leakyRelu") {
              const slope = fn.leakyRelu;
              if (typeof slope !== "number" || !(slope >= 0 && slope <= 1)) {
                throw new RangeError("a leaky ReLU slope is from 0 to 1");
              }
              fnIr = { leaky_relu: { negative_slope: slope } };
            } else if (!ACTIVATIONS.includes(fn)) {
              throw new TypeError(
                `activation is one of ${ACTIVATIONS.join(", ")}, or { leakyRelu: slope }`,
              );
            }
            netOps.push({ op: "activation", buffer: buffer(target), function: fnIr });
          },
          add: (input, output) => {
            open();
            netOps.push({ op: "add", input: buffer(input), output: buffer(output) });
          },
          copy: (input, output) => {
            open();
            netOps.push({ op: "copy", input: buffer(input), output: buffer(output) });
          },
          output: (target) => {
            unfinished();
            network.output = buffer(target);
            ended = true;
            isMono = true;
            return push(OP_NETWORK, 0, 0);
          },
        });
      },
      finish: (output) => {
        live();
        const out = node(output);
        finished = true;
        // The oldest IR version that holds the block, as qcdsp's `finish` writes.
        let version = network !== null ? 3 : isMono ? 2 : 1;
        const nodes = new Array(ops.length);
        for (let i = 0; i < ops.length; i++) {
          if (version < 2 && (ops[i] === OP_DIV || ops[i] >= OP_RECIP)) version = 2;
          nodes[i] = emit(i);
        }
        // Placeholders: Tetrad replaces blob name, name and category from the manifest.
        const ir = { version, blob_name: "block", name: "Block", category: "utility" };
        if (isMono) ir.channels = "mono";
        Object.assign(ir, { parameters, states, delays, nodes, output: out });
        if (network !== null) ir.network = network;
        return ir;
      },
    });
  };

  globalThis.__tetrad_activate = async (definition, extensionJson, configJson, targetsJson) => {
    if (!definition || typeof definition !== "object" || "activate" in definition) {
      throw new TypeError("expected an SDK v2 extension definition");
    }
    const extension = JSON.parse(extensionJson);
    if (
      (definition.id !== undefined && definition.id !== extension.id) ||
      (definition.version !== undefined && definition.version !== extension.version)
    ) {
      throw new TypeError("the module does not match its manifest");
    }
    settings = Object.freeze(JSON.parse(configJson));
    targetSpecs = JSON.parse(targetsJson);
    const channels = [];
    let starting = true;
    const reserveChannel = (channel) => {
      if (!starting) throw new Error("reserveChannel is only allowed during setup");
      if (!Number.isInteger(channel) || channel < 1 || channel > 16)
        throw new RangeError("MIDI channel must be an integer 1..16");
      if (!channels.includes(channel)) channels.push(channel);
    };
    try {
      if (definition.setup)
        disposer = await definition.setup({ ...logs, settings, midi: { reserveChannel } });
    } finally {
      starting = false;
    }
    for (const [id, command] of Object.entries(definition.commands ?? {})) {
      if (!/^[a-z0-9-]{1,32}$/.test(id)) throw new TypeError("invalid command id");
      commands.set(id, checked(id, command.run));
    }
    for (const [id, block] of Object.entries(definition.blocks ?? {})) {
      if (block.build !== undefined) providers.set(id, checked(id, block.build));
    }
    triggers = Object.entries(definition.triggers ?? {}).map(([id, { label }]) => {
      if (!/^[a-z0-9-]{1,32}$/.test(id))
        throw new TypeError("trigger id must be 1 to 32 characters of [a-z0-9-]");
      if (typeof label !== "string" || !label.length || [...label].length > 48)
        throw new TypeError("trigger label must be 1 to 48 characters");
      label = label.replace(/\{([A-Za-z][A-Za-z0-9_]*)\}/g, (token, key) => String(settings[key] ?? token));
      return { id, label };
    });
    if (triggers.length > 8) throw new RangeError("at most 8 triggers");
    const subscriptions = [];
    const events = {
      ready: "running",
      midiMessage: "midi",
      controlChanged: "controlChanged",
      presetLoaded: "presetLoaded",
    };
    for (const [name, fn] of Object.entries(definition.on ?? {})) {
      if (!Object.prototype.hasOwnProperty.call(events, name)) subscriptions.push(name);
      handlers.set(events[name] ?? name, checked(name, fn));
    }
    for (const channel of ["remote", "usb", "ble"]) {
      const request = definition[channel]?.request;
      if (request !== undefined) handlers.set(channel, checked(channel, request));
    }
    return JSON.stringify({
      midiChannels: channels,
      commands: [...commands.keys()],
      triggers,
      subscriptions,
      blocks: [...providers.keys()],
      controlChanges: handlers.has("controlChanged"),
      usb: handlers.has("usb"),
      remote: handlers.has("remote"),
      ble: handlers.has("ble"),
    });
  };

  // Reconstruct only the wire binding. Display fields are never part of a write.
  function controlBlock(block, c) {
    const { parameters, name, bypassed, revision, ...at } = block;
    const binding = { ...at, control: { kind: "bypass" } };
    return {
      ...block,
      setBypassed: (value) => c("controls.setBypass", { binding, bypassed: value, revision }),
      toggleBypass: () => c("controls.toggleBypass", { binding, revision }),
      parameters: parameters.map((p) => ({
        ...p,
        block: name,
        normalized: p.value,
        setNormalized: (value) =>
          c("controls.set", {
            binding: { ...at, control: { kind: "parameter", index: p.index } },
            value,
            revision,
          }),
      })),
    };
  }

  async function context(id) {
    const c = (method, params) => call(method, id, params);
    const targets = Object.create(null);
    if (targetSpecs.length) {
      const assigned = await c("targets.assigned");
      for (const t of targetSpecs) {
        const write = (value) => c("targets.set", { id: t.id, value });
        targets[t.id] = !assigned.includes(t.id)
          ? null
          : t.kind === "bypass"
            ? { setBypassed: write }
            : { setNormalized: write };
      }
    }
    const blocks = async (options) => (await c("controls.list", options)).map((b) => controlBlock(b, c));
    const scene = (info) => ({
      ...info,
      rename: (name) => c("scenes.rename", { scene: info.letter, revision: info.revision, name }),
      setColor: (color) => c("scenes.setColor", { scene: info.letter, revision: info.revision, color }),
    });
    return {
      ...logs,
      settings,
      targets,
      controls: {
        blocks,
        parameters: async (options = {}) => {
          const list = await blocks({ ...options, parameters: true });
          return list.flatMap((b) => b.parameters).slice(0, options.limit ?? 64);
        },
      },
      triggers: Object.fromEntries(
        triggers.map(({ id }) => [
          id,
          { fire: (event) => c("triggers.fire", { ...event, trigger: id }) },
        ]),
      ),
      ui: {
        status: (text) => c("ui.setStatus", { lines: [text] }),
        setStatus: (lines) => c("ui.setStatus", { lines }),
        notice: (text) => c("ui.notice", { text }),
        page: (widgets) => c("ui.page", { widgets }),
        confirm: (message) => c("ui.confirm", { message }),
      },
      midi: { send: (message) => c("midi.send", message) },
      storage: {
        get: (key) => c("storage.get", { key }),
        set: (key, value) => c("storage.set", { key, value }),
        delete: (key) => c("storage.delete", { key }),
      },
      ble: { notify: (value) => c("ble.notify", { value }) },
      scenes: {
        current: async () => scene(await c("scenes.current")),
        list: async () => (await c("scenes.list")).map(scene),
        values: (query) => c("scenes.values", query),
        setParameterMode: (query) => c("scenes.setParameterMode", query),
        setBypassMode: (query) => c("scenes.setBypassMode", query),
        select: (scene) => c("scenes.select", { scene }),
      },
      tempo: {
        current: () => c("tempo.current"),
        set: (bpm) => c("tempo.set", { bpm }),
        tap: () => c("tempo.tap"),
      },
      metronome: { setEnabled: (enabled) => c("metronome.setEnabled", { enabled }) },
      tuner: {
        current: () => c("tuner.current"),
        open: () => c("tuner.open"),
        close: () => c("tuner.close"),
      },
      looper: { current: () => c("looper.current"), press: (button) => c("looper.press", { button }) },
      performance: {
        current: () => c("performance.current"),
        status: () => c("performance.status"),
        setMode: (mode) => c("performance.setMode", { mode }),
        setPage: (page) => c("performance.setPage", { page }),
        setGigView: (open) => c("performance.setGigView", { open }),
        setLed: (options) => c("performance.setLed", options),
      },
      presets: {
        current: () => c("presets.current"),
        load: (p) => c("presets.load", p),
        step: (step) => c("presets.step", { step }),
        save: (p) => c("presets.save", p),
      },
      grid: Object.fromEntries(
        [
          "current",
          "add",
          "replace",
          "remove",
          "move",
          "copy",
          "swap",
          "split",
          "mix",
          "input",
          "output",
        ].map((key) => [key, (p) => c("grid." + key, p)]),
      ),
      library: Object.fromEntries(
        ["setlists", "presets", "captures", "irs", "renamePreset", "copyPreset"].map((key) => [
          key,
          (p) => c("library." + key, p),
        ]),
      ),
      meters: { current: () => c("meters.current") },
      mappings: { list: () => c("mappings.list"), assignScene: (p) => c("mappings.assignScene", p) },
      custom: { page: (p) => c("custom.page", p), assignScene: (p) => c("custom.assignScene", p) },
    };
  }

  async function dispatch(id, event) {
    if (event.kind === "buildBlock") return buildBlock(event, id);
    const handler =
      event.kind === "command"
        ? commands.get(event.id)
        : handlers.get(event.kind === "change" ? event.subscription : event.kind);
    if (!handler) return null;
    const ctx = await context(id);
    if (["usb", "remote", "ble"].includes(event.kind)) {
      const reply = await handler({ ...ctx, message: event.message });
      return JSON.stringify(reply === undefined ? null : reply);
    }
    await handler({ ...ctx, event: event.change ?? event.message ?? event.value });
    return null;
  }
  globalThis.__tetrad_dispatch = (id, json) => {
    dispatch(id, JSON.parse(json)).then(
      (result) => native.done(id, null, result ?? null),
      (e) => native.done(id, String(e?.stack ? e + "\n" + e.stack : e), null),
    );
  };
  // Runs a block provider and sends its IR, or what it threw, to the host in the event's scope.
  const buildBlock = async ({ block, variant, asset }, id) => {
    const publish = (result) => call("blocks.publish", id, { block, variant, ...result });
    let ir;
    try {
      const provider = providers.get(block);
      if (!provider) throw new Error(`no provider for block ${block}`);
      ir = await provider({ asset: Object.freeze(asset), builder: makeBuilder() });
      if (ir === null || typeof ir !== "object" || Array.isArray(ir)) {
        throw new TypeError("a block provider must return a BlockIr object");
      }
    } catch (e) {
      return publish({ error: message(e) });
    }
    try {
      await publish({ ir });
    } catch (e) {
      // Refused before it reached the host (not JSON, or over the frame size).
      if (e === null || typeof e !== "object" || e.code !== "limitExceeded") throw e;
      await publish({ error: `the IR was not sent: ${message(e)}` });
    }
  };

  globalThis.__tetrad_dispose = () => {
    if (typeof disposer === "function") disposer();
  };
})();
