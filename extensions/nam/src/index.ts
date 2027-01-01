// Neural Amp Modeler A1: builds one DSP block from each LSTM or WaveNet `.nam` file. A2 files
// (several sizes in one `SlimmableContainer`) are for the Neural Amp Modeler A2 extension,
// `extensions/nam-a2`, which shares this folder's WaveNet code.
//
// Tetrad sends each asset file of the `amp` block to the provider. The provider reads the
// model and builds a qcdsp graph that does what NeuralAmpModelerCore's `nam::lstm::LSTM` or
// `nam::wavenet::WaveNet` does for one sample. Tetrad validates the graph, compiles it for the
// DSP and adds it to the Guitar Amplifier list. The graph uses qcdsp's tanh and sigmoid
// approximations (within 1e-4). A WaveNet too large for one DSP block is refused with its size.

import { defineExtension } from "@tetrad/extensions";

import { lstm, namFile, parse, parseLstm } from "./nam";
import { parseWavenet, wavenet } from "./wavenet";

export default defineExtension({
  id: "tetrad.nam",
  name: "Neural Amp Modeler A1",
  version: "0.6.0",
  description:
    "Plays Neural Amp Modeler A1 models (.nam files) as DSP blocks: LSTM and WaveNet models, including the trainer's nano, feather and lite sizes. Copy .nam files to the extension's asset folder; each becomes a Guitar Amplifier block. Neural Amp Modeler A2 plays A2 models.",
  permissions: ["blocks"],
  blocks: {
    amp: {
      name: "NAM A1",
      category: "guitar_amplifier",
      asset: { label: "NAM A1 model", extensions: [".nam"] },
      build({ asset, builder }) {
        const file = parse(asset.name, asset.text);
        const architecture = file["architecture"];
        switch (architecture) {
          case "LSTM":
            return lstm(builder, parseLstm(namFile(asset.name, file)), true);
          case "WaveNet":
            return wavenet(builder, parseWavenet(namFile(asset.name, file)), true);
          case "SlimmableContainer":
            throw new Error(`${asset.name} is an A2 model; the Neural Amp Modeler A2 extension plays it`);
          default:
            throw new Error(
              `${asset.name} is a ${String(architecture)} model; this version plays LSTM and WaveNet models only`,
            );
        }
      },
    },
  },
});
