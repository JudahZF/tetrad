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
  /** What the unit has now: a test changes it to model another client. */
  const unit = { status: ready() };
  const client = {
    backup: async () => unit.status,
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
  return { saver: backupSaver(hold), client, unit, log, held };
}

describe("backup to the phone", () => {
  it("keeps the unit's copy after the share sheet closes, cancelled or not", async () => {
    const { saver, client, log, held } = fixture();
    expect(await saver.save(client, () => {})).toEqual(ready());
    expect(held).toEqual([{ name: "QC-Backup-20261212-1200.tar.gz", bytes: BACKUP }]);
    expect(log).toEqual(["piece 0", "piece 4", "piece 8", "share QC-Backup-20261212-1200.tar.gz"]);
    expect(saver.holds(ready())).toBe(true);
  });

  it("shares the held file again with no new download", async () => {
    const { saver, client, log } = fixture();
    await saver.save(client, () => {});
    log.length = 0;
    await saver.save(client, () => {});
    expect(log).toEqual(["share QC-Backup-20261212-1200.tar.gz"]);
  });

  it("keeps the phone copy for a new client of the same unit", async () => {
    const { saver, client, log } = fixture();
    await saver.save(client, () => {});
    log.length = 0;
    const reconnected = { ...client };
    await saver.save(reconnected, () => {});
    expect(await saver.discard(reconnected)).toEqual(idle);
    expect(log).toEqual(["share QC-Backup-20261212-1200.tar.gz", "unit discard", "phone discard QC-Backup-20261212-1200.tar.gz"]);
  });

  it("keeps both copies when the share fails, so a retry works", async () => {
    let fail = true;
    const { saver, client, log } = fixture(async () => {
      if (fail) throw new Error("No app can take the file");
    });
    await expect(saver.save(client, () => {})).rejects.toThrow("No app can take the file");
    expect(log).not.toContain("unit discard");
    fail = false;
    log.length = 0;
    await saver.save(client, () => {});
    expect(log).toEqual(["share QC-Backup-20261212-1200.tar.gz"]);
  });

  it("reads the whole backup again after a lost piece, with no new pack", async () => {
    const { saver, client, log, held } = fixture(undefined, new Set([4]));
    await expect(saver.save(client, () => {})).rejects.toThrow("The link dropped");
    expect(held).toEqual([]);
    log.length = 0;
    await saver.save(client, () => {});
    expect(log).toEqual(["piece 0", "piece 4", "piece 8", "share QC-Backup-20261212-1200.tar.gz"]);
  });

  it("drops the unit's copy and the phone's only on discard", async () => {
    const { saver, client, log } = fixture();
    await saver.save(client, () => {});
    log.length = 0;
    expect(await saver.discard(client)).toEqual(idle);
    expect(log).toEqual(["unit discard", "phone discard QC-Backup-20261212-1200.tar.gz"]);
    expect(saver.holds(ready())).toBe(false);
  });

  it("reads a new packed backup and drops the old phone copy", async () => {
    const { saver, client, unit, log } = fixture();
    unit.status = ready("old.tar.gz", 1);
    await saver.save(client, () => {});
    log.length = 0;
    unit.status = ready("new.tar.gz", 2);
    await saver.save(client, () => {});
    expect(log).toEqual(["piece 0", "piece 4", "piece 8", "phone discard old.tar.gz", "share new.tar.gz"]);
  });

  it("asks the unit first: another client's new pack with the same name and size is read again", async () => {
    const { saver, client, unit, log } = fixture();
    await saver.save(client, () => {});
    log.length = 0;
    unit.status = ready(undefined, 2);
    await saver.save(client, () => {});
    expect(log).toEqual(["piece 0", "piece 4", "piece 8", "phone discard QC-Backup-20261212-1200.tar.gz", "share QC-Backup-20261212-1200.tar.gz"]);
  });

  it("reads again on every save when the unit sends no pack id", async () => {
    const { saver, client, unit, log } = fixture();
    unit.status = ready(undefined, null);
    await saver.save(client, () => {});
    expect(saver.holds(ready(undefined, null))).toBe(false);
    log.length = 0;
    await saver.save(client, () => {});
    expect(log).toContain("piece 0");
  });

  it("refuses when no backup is packed", async () => {
    const { saver, client, unit, log } = fixture();
    unit.status = idle;
    await expect(saver.save(client, () => {})).rejects.toThrow("No backup is packed on the unit");
    expect(log).toEqual([]);
  });
});
