/**
 * The unit's packed backup on its way to the phone. The share sheet does not say whether the
 * user kept the file, so nothing here drops the unit's copy by itself: the phone holds the
 * file for another share, and only an explicit discard drops both copies.
 */

import type { UnitClient } from "./client";
import type { BackupStatus } from "./types";

/** A file that waits on the phone for the share sheet. */
export interface HeldFile {
  share(): Promise<void>;
  /** Removes the phone's copy. */
  discard(): void;
}

/** Writes `bytes` to the phone as `name` and hands back the file that waits. */
export type Hold = (name: string, bytes: Uint8Array) => Promise<HeldFile>;

type Client = Pick<UnitClient, "backupPiece" | "backupDiscard">;

/** Reads a packed backup in pieces. `progress` gets the bytes read so far. */
export async function readBackup(client: Pick<UnitClient, "backupPiece">, size: number, progress: (read: number) => void) {
  const out = new Uint8Array(size);
  for (let offset = 0; offset < size; ) {
    progress(offset);
    const piece = await client.backupPiece(offset);
    if (piece.length === 0) throw new Error("The backup ended early");
    out.set(piece.subarray(0, size - offset), offset);
    offset += piece.length;
  }
  return out;
}

/** Saves the unit's packed backup to the phone; see the module comment. */
export function backupSaver(client: Client, hold: Hold) {
  let held: { key: string; file: HeldFile } | null = null;
  const keyOf = (ready: BackupStatus) => `${ready.name}\n${ready.size}`;
  const drop = () => {
    held?.file.discard();
    held = null;
  };

  return {
    /** The phone holds the file of this packed backup, so a save shares it with no download. */
    holds: (ready: BackupStatus) => held?.key === keyOf(ready),

    /** Reads the backup (unless the phone holds it) and opens the share sheet. */
    async save(ready: BackupStatus, progress: (read: number) => void) {
      if (ready.state !== "ready" || !ready.name || !ready.size) throw new Error("No backup is packed on the unit");
      const key = keyOf(ready);
      let file = held?.key === key ? held.file : null;
      if (!file) {
        const bytes = await readBackup(client, ready.size, progress);
        drop();
        file = await hold(ready.name, bytes);
        held = { key, file };
      }
      await file.share();
    },

    /** Drops the unit's copy, then the phone's. */
    async discard() {
      const status = await client.backupDiscard();
      drop();
      return status;
    },
  };
}
