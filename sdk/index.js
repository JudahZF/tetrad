// @tetrad/extensions: the run-time half of the SDK. esbuild bundles it into the extension, so the
// definition object reaches the runner as plain data plus handler functions. `tetrad-ext` reads
// the same calls from the source text to write the manifest; it never runs this file.

/** Returns the definition unchanged; the types do the checking. */
export const defineExtension = (definition) => definition;

/** Setting descriptors, one per kind. The manifest gets a setting of the matching kind. */
export const setting = {
  percent: (label, initial) => ({ kind: "percent", label, initial }),
  number: (label, initial, { min, max }) => ({ kind: "number", label, initial, min, max }),
  toggle: (label, initial) => ({ kind: "toggle", label, initial }),
  choice: (label, initial, options) => ({ kind: "choice", label, initial, options }),
  scene: (label, initial) => ({ kind: "scene", label, initial }),
  midiChannel: (label, initial) => ({ kind: "midiChannel", label, initial }),
};

/** Target descriptors: a control the user assigns to the extension on the unit. */
export const target = {
  parameter: (label) => ({ kind: "parameter", label }),
  bypass: (label) => ({ kind: "bypass", label }),
};
