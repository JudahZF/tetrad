import { describe, expect, it } from "vitest";
import { type HeldFile, backupSaver } from "./backup";
import type { BackupStatus } from "./types";

const BACKUP = Uint8Array.from({ length: 10 }, (_, i) => i);
const ready = (name = "QC-Backup-20261212-1200.tar.gz", pack: number | null = 1): BackupStatus => ({
  state: "ready",
  name,
  size: BACKUP.length,
  received: null,
  pack,
  error: null,
});
const idle: BackupStatus = { state: "idle", name: null, size: null, received: null, pack: null, error: null };

/** A unit that hands out its backup in pieces of 4 bytes, and a phone whose share sheet does what `share` says. */
function fixture(share: () => Promise<void> = async () => {}, lost = new Set<number>()) {
  const log: string[] = [];
  const client = {
    backupPiece: async (offset: number) => {
      log.push(`piece ${offset}`);
      if (lost.delete(offset)) throw new Error("The link dropped");
      return BACKUP.slice(offset, offset + 4);
    },
    backupDiscard: async () => {
      log.push("unit discard");
      return idle;
    },
  };
  const held: { name: string; bytes: Uint8Array }[] = [];
  const hold = async (name: string, bytes: Uint8Array): Promise<HeldFile> => {
    held.push({ name, bytes });
    return {
      share: async () => {
        log.push(`share ${name}`);
        await share();
      },
      discard: () => log.push(`phone discard ${name}`),
    };
  };
  return { saver: backupSaver(client, hold), log, held };
}

describe("backup to the phone", () => {
  it("keeps the unit's copy after the share sheet closes, cancelled or not", async () => {
    const { saver, log, held } = fixture();
    await saver.save(ready(), () => {});
    expect(held).toEqual([{ name: "QC-Backup-20261212-1200.tar.gz", bytes: BACKUP }]);
    expect(log).toEqual(["piece 0", "piece 4", "piece 8", "share QC-Backup-20261212-1200.tar.gz"]);
    expect(saver.holds(ready())).toBe(true);
  });

  it("shares the held file again with no new download", async () => {
    const { saver, log } = fixture();
    await saver.save(ready(), () => {});
    log.length = 0;
    await saver.save(ready(), () => {});
    expect(log).toEqual(["share QC-Backup-20261212-1200.tar.gz"]);
  });

  it("keeps both copies when the share fails, so a retry works", async () => {
    let fail = true;
    const { saver, log } = fixture(async () => {
      if (fail) throw new Error("No app can take the file");
    });
    await expect(saver.save(ready(), () => {})).rejects.toThrow("No app can take the file");
    expect(log).not.toContain("unit discard");
    fail = false;
    log.length = 0;
    await saver.save(ready(), () => {});
    expect(log).toEqual(["share QC-Backup-20261212-1200.tar.gz"]);
  });

  it("reads the whole backup again after a lost piece, with no new pack", async () => {
    const { saver, log, held } = fixture(undefined, new Set([4]));
    await expect(saver.save(ready(), () => {})).rejects.toThrow("The link dropped");
    expect(held).toEqual([]);
    log.length = 0;
    await saver.save(ready(), () => {});
    expect(log).toEqual(["piece 0", "piece 4", "piece 8", "share QC-Backup-20261212-1200.tar.gz"]);
  });

  it("drops the unit's copy and the phone's only on discard", async () => {
    const { saver, log } = fixture();
    await saver.save(ready(), () => {});
    log.length = 0;
    expect(await saver.discard()).toEqual(idle);
    expect(log).toEqual(["unit discard", "phone discard QC-Backup-20261212-1200.tar.gz"]);
    expect(saver.holds(ready())).toBe(false);
  });

  it("reads a new packed backup and drops the old phone copy", async () => {
    const { saver, log } = fixture();
    await saver.save(ready("old.tar.gz", 1), () => {});
    log.length = 0;
    await saver.save(ready("new.tar.gz", 2), () => {});
    expect(log).toEqual(["piece 0", "piece 4", "piece 8", "phone discard old.tar.gz", "share new.tar.gz"]);
  });

  it("reads a new pack with the same name and size again", async () => {
    const { saver, log } = fixture();
    await saver.save(ready(undefined, 1), () => {});
    expect(saver.holds(ready(undefined, 2))).toBe(false);
    log.length = 0;
    await saver.save(ready(undefined, 2), () => {});
    expect(log).toEqual(["piece 0", "piece 4", "piece 8", "phone discard QC-Backup-20261212-1200.tar.gz", "share QC-Backup-20261212-1200.tar.gz"]);
  });

  it("reads again on every save when the unit sends no pack id", async () => {
    const { saver, log } = fixture();
    await saver.save(ready(undefined, null), () => {});
    expect(saver.holds(ready(undefined, null))).toBe(false);
    log.length = 0;
    await saver.save(ready(undefined, null), () => {});
    expect(log).toContain("piece 0");
  });

  it("refuses when no backup is packed", async () => {
    const { saver, log } = fixture();
    await expect(saver.save(idle, () => {})).rejects.toThrow("No backup is packed on the unit");
    expect(log).toEqual([]);
  });
});
