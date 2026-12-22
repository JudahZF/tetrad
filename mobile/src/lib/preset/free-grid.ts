/**
 * Free Grid presets (O) on the phone: read-only connections. A preset carries field 7004
 * (crates/tetrad-preset/src/graph.rs) as `Preset.freeGrid`; no unit sends presets to the phone
 * yet, so this view shows nothing from a unit until that link exists. The phone shows the blocks and
 * the Input and Output blocks on the canvas as a list in signal order, and edits the values and
 * bypass of the blocks only; a block keeps its stock slot as its address. The checks are those of the unit (tetrad-engine `Graph::check`), so a field that the
 * unit would refuse is never shown as a graph, and never as a stock Grid.
 */

import { z } from "zod";
import { COLUMNS, type Edit, type Preset, ROWS, SCENES, type Slot, blockAt, slotKey } from "./model";

export const CANVAS_COLUMNS = 12;
export const CANVAS_ROWS = 6;
/** Input 1–4 and Output 1–4: at most one Input block and one Output block for each lane. */
const LANES = 4;
/** DSP cores (tetrad-engine `DspCore::COUNT`). */
const CORES = 4;
const MAX_BLOCKS = ROWS * COLUMNS;
const MAX_WIRES = 96;

/** Edits that add, move or remove a block. A Free Grid preset refuses them (spec section 06). */
export const STRUCTURAL_EDITS: ReadonlySet<Edit["kind"]> = new Set(["move", "copy", "add", "remove"]);
export const STRUCTURAL_REFUSAL = "Add, move and remove the blocks of a Free Grid preset on the unit.";

const index = (count: number) => z.number().int().min(0).max(count - 1);
const BlockEnd = z.strictObject({ row: index(ROWS), column: index(COLUMNS) });
const Cell = z.tuple([index(CANVAS_COLUMNS), index(CANVAS_ROWS)]);
// An Input or Output block. It is not in the 32-block limit. The unit always writes both lists.
const Lanes = z.array(z.strictObject({ lane: index(LANES), cell: Cell })).max(LANES);

// Strict objects, as on the unit: it refuses a field with an unknown key.
const Field = z.strictObject({
  version: z.literal(1),
  blocks: z.array(z.strictObject({ row: index(ROWS), column: index(COLUMNS), cell: Cell, core: index(CORES).nullish() })).max(MAX_BLOCKS),
  inputs: Lanes,
  outputs: Lanes,
  wires: z
    .array(
      z.strictObject({
        from: z.union([z.strictObject({ in: index(LANES) }), BlockEnd]),
        to: z.union([BlockEnd, z.strictObject({ out: index(LANES) })]),
        // One level for all scenes, or one per scene; 0 is silence.
        level: z
          .array(z.number().min(0).max(1))
          .refine((levels) => levels.length === 1 || levels.length === SCENES, "a wire has 1 or 8 levels"),
        scene_mode: z.boolean().optional(),
      }),
    )
    .max(MAX_WIRES),
});

type End = z.infer<typeof Field>["wires"][number]["from" | "to"];

/** A block, or an Input or Output block (`lane` 0–3), in its canvas cell. */
export type GridBlock = ({ kind: "block"; slot: Slot } | { kind: "input" | "output"; lane: number }) & {
  column: number;
  row: number;
  /**
   * The block is on a path from an Input block to an Output block (tetrad-engine's rule). A
   * block without one is not deployed, and its outgoing connections carry nothing.
   */
  connected: boolean;
};

export type FreeGrid = { readable: true; blocks: GridBlock[] } | { readable: false; problem: string };

const laneKey = (kind: "input" | "output", lane: number) => `${kind}:${lane}`;
const endKey = (end: End) => ("in" in end ? laneKey("input", end.in) : "out" in end ? laneKey("output", end.out) : slotKey(end));

/**
 * The Free Grid of a preset: null for a stock preset, else its blocks and its Input and Output
 * blocks in signal order (canvas column, then canvas row), the connected blocks first. A field that fails a check gives
 * `readable: false`.
 */
export function readFreeGrid(preset: Preset): FreeGrid | null {
  if (preset.freeGrid === undefined || preset.freeGrid === null) return null;
  const parsed = Field.safeParse(preset.freeGrid);
  if (!parsed.success) {
    const issue = parsed.error.issues[0];
    return { readable: false, problem: issue ? `${issue.path.join(".") || "field"}: ${issue.message}` : "the field is malformed" };
  }
  const field = parsed.data;
  const fail = (problem: string): FreeGrid => ({ readable: false, problem });

  // The canvas column of each node, by its wire-end key. A cell holds one block of any kind.
  const columns = new Map<string, number>();
  const cells = new Set<string>();
  const place = (key: string, cell: [number, number]) => {
    const at = cell.join(":");
    if (cells.has(at)) return `cell ${cell[0] + 1}, ${cell[1] + 1} holds two blocks`;
    cells.add(at);
    columns.set(key, cell[0]);
  };
  for (const block of field.blocks) {
    const key = slotKey(block);
    if (columns.has(key)) return fail(`row ${block.row + 1}, column ${block.column + 1} is in the graph twice`);
    if (!blockAt(preset, block)) return fail(`row ${block.row + 1}, column ${block.column + 1} has no block`);
    const problem = place(key, block.cell);
    if (problem) return fail(problem);
  }
  const lanes = [...field.inputs.map((io) => ({ ...io, kind: "input" as const })), ...field.outputs.map((io) => ({ ...io, kind: "output" as const }))];
  for (const io of lanes) {
    const key = laneKey(io.kind, io.lane);
    if (columns.has(key)) return fail(`there are two ${io.kind} ${io.lane + 1} blocks`);
    const problem = place(key, io.cell);
    if (problem) return fail(problem);
  }
  const unplaced = preset.grid.flatMap((line, row) => line.flatMap((block, column) => (block && !columns.has(slotKey({ row, column })) ? [block] : [])));
  if (unplaced[0]) return fail(`${unplaced[0].name} has no cell on the canvas`);

  const column = (end: End) => columns.get(endKey(end));
  const pairs = new Set<string>();
  for (const wire of field.wires) {
    const [from, to] = [column(wire.from), column(wire.to)];
    if (from === undefined || to === undefined) return fail("a connection goes to a block that is not on the canvas");
    if (from >= to) return fail("a connection goes from right to left");
    const pair = `${endKey(wire.from)}>${endKey(wire.to)}`;
    if (pairs.has(pair)) return fail("two connections join the same two points");
    pairs.add(pair);
  }

  // Each wire goes to a higher column: a pass from the right finds the nodes that reach an
  // output, a pass from the left the nodes that an input reaches.
  const live = new Set(field.outputs.map((io) => laneKey("output", io.lane)));
  const byTarget = [...field.wires].sort((a, b) => (column(b.to) ?? 0) - (column(a.to) ?? 0));
  for (const wire of byTarget) if (live.has(endKey(wire.to))) live.add(endKey(wire.from));
  const fed = new Set(field.inputs.map((io) => laneKey("input", io.lane)));
  const bySource = [...field.wires].sort((a, b) => (column(a.from) ?? 0) - (column(b.from) ?? 0));
  for (const wire of bySource) if (fed.has(endKey(wire.from))) fed.add(endKey(wire.to));

  const connected = (key: string) => live.has(key) && fed.has(key);
  const blocks: GridBlock[] = [
    ...field.blocks.map((block) => ({
      kind: "block" as const,
      slot: { row: block.row, column: block.column },
      column: block.cell[0],
      row: block.cell[1],
      connected: connected(slotKey(block)),
    })),
    ...lanes.map((io) => ({ kind: io.kind, lane: io.lane, column: io.cell[0], row: io.cell[1], connected: connected(laneKey(io.kind, io.lane)) })),
  ];
  blocks.sort((a, b) => Number(b.connected) - Number(a.connected) || a.column - b.column || a.row - b.row);
  return { readable: true, blocks };
}
