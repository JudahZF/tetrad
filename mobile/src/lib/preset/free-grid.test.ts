import { describe, expect, it } from "vitest";
import { EditError, applyEdit } from "./edit";
import { readFreeGrid } from "./free-grid";
import { type Block, COLUMNS, type Preset, ROWS, SCENE_COLOURS, blockAt } from "./model";

const block = (name: string): Block => ({ model: name, name, category: "utility", bypass: false, params: [] });

/** Blocks at the stock slots `[row, column]`, with an optional field 7004. */
function preset(slots: [number, number][], freeGrid?: unknown): Preset {
  const grid: Preset["grid"] = Array.from({ length: ROWS }, () => Array<null>(COLUMNS).fill(null));
  for (const [row, column] of slots) {
    const line = grid[row];
    if (line) line[column] = block(`${row}:${column}`);
  }
  return {
    loadId: 1,
    name: "Test",
    place: "1A",
    scenes: SCENE_COLOURS.map((colour, i) => ({ name: `Scene ${"ABCDEFGH"[i]}`, colour })),
    scene: 0,
    grid,
    edited: false,
    ...(freeGrid === undefined ? {} : { freeGrid }),
  };
}

const SLOTS: [number, number][] = [[0, 0], [0, 1], [1, 0], [0, 2], [1, 1]];
const A = { row: 0, column: 0 };
const B = { row: 0, column: 1 };
const C = { row: 1, column: 0 };
const D = { row: 0, column: 2 };
const E = { row: 1, column: 1 };

/** A splits to B and C, which mix into D. E has an input but no path to an output. */
const field = () => ({
  version: 1,
  blocks: [
    { ...A, cell: [1, 2], core: 0 },
    { ...B, cell: [3, 1] },
    { ...C, cell: [3, 3] },
    { ...D, cell: [5, 2] },
    { ...E, cell: [2, 0] },
  ],
  inputs: [
    { lane: 0, cell: [0, 2] },
    { lane: 1, cell: [0, 0] },
  ],
  outputs: [{ lane: 0, cell: [11, 2] }],
  wires: [
    { from: { in: 0 }, to: A, level: [0.7692308] },
    { from: A, to: B, level: [1, 0, 1, 1, 1, 1, 1, 1], scene_mode: true },
    { from: A, to: C, level: [0.5] },
    { from: B, to: D, level: [1] },
    { from: C, to: D, level: [0] },
    { from: D, to: { out: 0 }, level: [1] },
    { from: { in: 1 }, to: E, level: [1] },
  ],
});

describe("Free Grid presets", () => {
  it("a stock preset is not a Free Grid preset", () => {
    expect(readFreeGrid(preset(SLOTS))).toBeNull();
    expect(readFreeGrid(preset(SLOTS, null))).toBeNull();
  });

  it("lists a split and a mix with the I/O blocks in signal order, the blocks that are not connected last", () => {
    const grid = readFreeGrid(preset(SLOTS, field()));
    expect(grid).toEqual({
      readable: true,
      blocks: [
        { kind: "input", lane: 0, column: 0, row: 2, connected: true },
        { kind: "block", slot: A, column: 1, row: 2, connected: true },
        { kind: "block", slot: B, column: 3, row: 1, connected: true },
        { kind: "block", slot: C, column: 3, row: 3, connected: true },
        { kind: "block", slot: D, column: 5, row: 2, connected: true },
        { kind: "output", lane: 0, column: 11, row: 2, connected: true },
        { kind: "input", lane: 1, column: 0, row: 0, connected: false },
        { kind: "block", slot: E, column: 2, row: 0, connected: false },
      ],
    });
  });

  it("a block is connected only on a path from an input to an output", () => {
    const f = field();
    // E feeds D, so it reaches an output, but no input reaches E.
    const wires = [...f.wires.filter((wire) => !("in" in wire.from && wire.from.in === 1)), { from: E, to: D, level: [1] }];
    const grid = readFreeGrid(preset(SLOTS, { ...f, wires }));
    expect(grid).toMatchObject({ readable: true });
    const connected = grid?.readable ? grid.blocks.flatMap((b) => (b.kind === "block" ? [[b.slot, b.connected]] : [])) : [];
    expect(connected).toContainEqual([E, false]);
    expect(connected).toContainEqual([D, true]);
  });

  it("refuses a field that the unit would refuse, and never reads it as a stock Grid", () => {
    const f = field();
    const block = (i: number, value: unknown) => ({ ...f, blocks: f.blocks.map((b, j) => (j === i ? value : b)) });
    const wire = (i: number, value: unknown) => ({ ...f, wires: f.wires.map((w, j) => (j === i ? value : w)) });
    const plus = (value: unknown) => ({ ...f, wires: [...f.wires, value] });
    const output = (lane: number, cell: unknown) => ({ ...f, outputs: [...f.outputs, { lane, cell }] });
    const bad: [string, unknown, [number, number][]?][] = [
      ["malformed", '{"version":1}'],
      ["version", { ...f, version: 2 }],
      ["cell outside the canvas", block(0, { ...A, cell: [12, 0] })],
      ["two Output 1 blocks", output(0, [11, 3])],
      ["an Output block and a block in a cell", output(1, [5, 2])],
      ["output 5", output(4, [11, 3])],
      ["a wire to an Output block not on the canvas", plus({ from: D, to: { out: 1 }, level: [1] })],
      ["an Input block right of its block", { ...f, inputs: [{ lane: 0, cell: [6, 0] }] }],
      ["cell with 3 values", block(0, { ...A, cell: [0, 2, 1] })],
      ["core 4", block(0, { ...f.blocks[0], core: 4 })],
      ["an unknown key", block(0, { ...f.blocks[0], x: 1 })],
      ["slot outside the Grid", block(0, { row: 4, column: 0, cell: [0, 2] })],
      ["fractional slot", block(0, { row: 0.5, column: 0, cell: [0, 2] })],
      ["two blocks in a cell", block(1, { ...B, cell: [0, 2] })],
      ["a slot twice", { ...f, blocks: [...f.blocks, { ...A, cell: [9, 5] }] }],
      ["an empty slot", f, SLOTS.slice(0, 4)],
      ["a block with no cell", f, [...SLOTS, [3, 7]]],
      ["2 levels", wire(0, { from: { in: 0 }, to: A, level: [1, 1] })],
      ["level above 1", wire(0, { from: { in: 0 }, to: A, level: [1.5] })],
      ["right to left", plus({ from: D, to: B, level: [1] })],
      ["same column", plus({ from: B, to: C, level: [1] })],
      ["from an output", plus({ from: { out: 0 }, to: D, level: [1] })],
      ["input 4", wire(0, { from: { in: 4 }, to: A, level: [1] })],
      ["an end of two kinds", wire(0, { from: { in: 0, ...B }, to: A, level: [1] })],
      ["a wire to a block not in the graph", plus({ from: A, to: { row: 3, column: 7 }, level: [1] })],
      ["a duplicate wire", plus({ from: A, to: B, level: [1] })],
      ["97 wires", { ...f, wires: Array.from({ length: 97 }, () => f.wires[0]) }],
    ];
    for (const [name, value, slots] of bad) {
      expect(readFreeGrid(preset(slots ?? SLOTS, value)), name).toMatchObject({ readable: false });
    }
  });

  it("refuses structural edits and keeps value and bypass edits", () => {
    const p = preset(SLOTS, field());
    expect(() => applyEdit(p, { kind: "move", from: A, to: { row: 3, column: 7 } }, [])).toThrow(EditError);
    expect(() => applyEdit(p, { kind: "remove", at: A }, [])).toThrow(EditError);
    expect(blockAt(applyEdit(p, { kind: "bypass", at: A, bypass: true }, []), A)?.bypass).toBe(true);
  });
});
