/**
 * The unit's packed backup on its way to the phone. The share sheet does not say whether the
 * user kept the file, so nothing here drops the unit's copy by itself: the phone holds the
 * file for another share, and only an explicit discard drops both copies. The unit also drops
 * its copy when Remote and Bluetooth are both off, and when Tetrad restarts.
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

type Client = Pick<UnitClient, "backup" | "backupPiece" | "backupDiscard">;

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

/**
 * Saves the unit's packed backup to the phone; see the module comment. One saver per unit, not
 * per client: a reconnect makes a new client, and the saver still owns the phone copy. So each
 * call takes the client of now.
 */
export function backupSaver(hold: Hold) {
  // Keyed on the unit's pack id, not the name and size: those can repeat after a discard and a
  // new pack. A unit that sends no pack id gets a new download on every save.
  let held: { pack: number | null; file: HeldFile } | null = null;
  const holds = (ready: BackupStatus) => held !== null && ready.pack != null && held.pack === ready.pack;
  const drop = () => {
    held?.file.discard();
    held = null;
  };

  return {
    /** The phone holds the file of this packed backup, so a save shares it with no download. */
    holds,

    /**
     * Asks the unit for its packed backup now (another client can have replaced it), reads it
     * unless the phone holds that pack, and opens the share sheet. Gives the status it used.
     */
    async save(client: Client, progress: (read: number, size: number) => void) {
      const ready = await client.backup();
      if (ready.state !== "ready" || !ready.name || !ready.size) throw new Error("No backup is packed on the unit");
      const size = ready.size;
      let file = held && holds(ready) ? held.file : null;
      if (!file) {
        const bytes = await readBackup(client, size, (read) => progress(read, size));
        drop();
        file = await hold(ready.name, bytes);
        held = { pack: ready.pack ?? null, file };
      }
      await file.share();
      return ready;
    },

    /** Drops the unit's copy, then the phone's. */
    async discard(client: Client) {
      const status = await client.backupDiscard();
      drop();
      return status;
    },
  };
}
