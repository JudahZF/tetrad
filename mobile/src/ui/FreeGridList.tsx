import { router } from "expo-router";
import { View } from "react-native";
import type { FreeGrid } from "@/lib/preset/free-grid";
import { CATEGORIES, type Preset, type Slot, blockAt, liveBypass, slotKey } from "@/lib/preset/model";
import { BlockTile } from "./BlockTile";
import { Card, Empty, Row, Rows, T, Toggle } from "./kit";

/**
 * The blocks and the Input and Output blocks of a Free Grid preset (O) in signal order, with no
 * structural edit: the unit edits the connections. A block row opens the block screen, which
 * edits values and bypass by slot. A block that is not on a path from an Input block to an Output
 * block is dimmed, as on the unit.
 */
export function FreeGridList({
  preset,
  grid,
  onBypass,
}: {
  preset: Preset;
  grid: FreeGrid;
  onBypass: (slot: Slot, bypass: boolean) => void;
}) {
  return (
    <>
      <Card style={{ padding: 12 }}>
        <T size={12.5} tone="muted">
          This is a Free Grid preset. You can change values and bypass here. Change the blocks and the connections on the unit.
        </T>
      </Card>
      {!grid.readable ? (
        <Empty icon="grid" title="The app cannot read this Free Grid preset" detail={`The connection data is not valid: ${grid.problem}. Open the preset on the unit.`} />
      ) : grid.blocks.length === 0 ? (
        <Empty icon="grid" title="This preset has no blocks" detail="Add blocks on the unit." />
      ) : (
        <Rows>
          {grid.blocks.map((item) => {
            const place = `Cell ${item.column + 1}, ${item.row + 1}`;
            const where = item.connected ? place : `${place} · Not connected`;
            const dim = !item.connected && { opacity: 0.45 };
            if (item.kind !== "block") {
              const name = `${item.kind === "input" ? "Input" : "Output"} ${item.lane + 1}`;
              return (
                <View key={`${item.kind}:${item.lane}`} style={dim}>
                  <Row icon="in-out" title={name} detail={where} />
                </View>
              );
            }
            const { slot } = item;
            const block = blockAt(preset, slot);
            if (!block) return null;
            const bypassed = liveBypass(block, preset.scene);
            return (
              <View key={slotKey(slot)} style={dim}>
                <Row
                  lead={<BlockTile category={block.category} size={34} bypassed={bypassed} />}
                  title={block.name}
                  detail={`${CATEGORIES[block.category].name} · ${where}`}
                  right={<Toggle value={!bypassed} onChange={(on) => onBypass(slot, !on)} />}
                  onPress={() => router.push({ pathname: "/block/[slot]", params: { slot: slotKey(slot) } })}
                />
              </View>
            );
          })}
        </Rows>
      )}
    </>
  );
}
