/**
 * Backup: the unit packs a backup and the phone keeps it; or the phone sends one back for the
 * unit to restore. The share sheet does not say whether the file was kept, so the unit's copy
 * stays until a Discard (lib/unit/backup.ts). The unit also drops it when Remote and Bluetooth
 * are both off, and when Tetrad restarts.
 */

import { router } from "expo-router";
import { useEffect, useState } from "react";
import { backupSaver } from "@/lib/unit/backup";
import type { BackupStatus } from "@/lib/unit/types";
import { FILE_PIECE, type UnitClient } from "@/lib/unit/client";
import { formatBytes, holdFile, pickFiles } from "@/state/files";
import { errorText, useToast } from "@/state/toast";
import { useClient } from "@/state/unit";
import { useLoad } from "@/state/useLoad";
import { Button, Card, Pill, Row, Rows, Screen, Spinner, T } from "@/ui/kit";

const STATE_TEXT: Record<BackupStatus["state"], string> = {
  idle: "No backup waits on the unit.",
  creating: "The unit packs the backup…",
  ready: "The backup is packed. Save it to the phone.",
  receiving: "A backup is on its way to the unit…",
  received: "The unit has the backup. Touch RESTORE on the unit to restore it, or discard it.",
  restoring: "The unit restores the backup…",
  restored: "The unit restored the backup.",
};
/** After the share sheet: it closes the same way whether the file was kept or not. */
const HELD_TEXT = "The share sheet closed. If you kept the file, discard the unit's copy. If not, share it again.";

/**
 * One saver per unit, not per screen or client: it owns the phone copy, so Discard and Share
 * again still find it after the screen closes or the phone reconnects. The pack id check in the
 * saver keeps a wrong match from sharing another backup.
 */
const savers = new Map<string, ReturnType<typeof backupSaver>>();
function saverFor(client: UnitClient) {
  const unit = `${client.transport}\n${client.name}`;
  let saver = savers.get(unit);
  if (!saver) {
    saver = backupSaver((name, bytes) => holdFile(name, bytes, "application/gzip"));
    savers.set(unit, saver);
  }
  return saver;
}

export default function Backup() {
  const client = useClient();
  const toast = useToast();
  const status = useLoad(() => client.backup(), client);
  const saver = saverFor(client);
  const [progress, setProgress] = useState<string | null>(null);
  const data = status.data;
  const state = data?.state;
  const held = !!data && saver.holds(data);
  const { reload } = status;

  // The unit packs, waits for a touch on RESTORE or DISCARD, and restores on its own: ask
  // once a second meanwhile.
  useEffect(() => {
    if (progress || (state !== "creating" && state !== "receiving" && state !== "received" && state !== "restoring")) return;
    const timer = setInterval(() => void reload(), 1000);
    return () => clearInterval(timer);
  }, [state, reload, progress]);

  const run = async (work: () => Promise<void>) => {
    try {
      await work();
    } catch (error) {
      toast.error(error);
    } finally {
      setProgress(null);
      void reload();
    }
  };

  const save = () =>
    run(async () => {
      status.set(await saver.save(client, (read, size) => setProgress(`${formatBytes(read)} of ${formatBytes(size)}`)));
    });

  const upload = () =>
    run(async () => {
      const [file] = await pickFiles(["application/gzip", "application/x-gzip", "application/octet-stream", "*/*"]);
      if (!file) return;
      const bytes = await file.bytes();
      if (bytes[0] !== 0x1f || bytes[1] !== 0x8b) throw new Error("A backup is a .tar.gz file from Tetrad");
      let last: BackupStatus | null = null;
      for (let offset = 0; offset < bytes.length; offset += FILE_PIECE) {
        setProgress(`${formatBytes(offset)} of ${formatBytes(bytes.length)}`);
        const piece = bytes.subarray(offset, offset + FILE_PIECE);
        last = await client.backupUpload(file.name, offset, offset + piece.length >= bytes.length, piece);
      }
      if (last) status.set(last);
    });

  // One backup at a time: discard the packed backup, and restore or discard a received one, first.
  const free = !progress && (state === "idle" || state === "restored" || state === "received");
  return (
    <Screen title="Backup" right={<Button icon="close" kind="ghost" accessibilityLabel="Close" onPress={() => router.back()} />}>
      <Card style={{ padding: 14, gap: 8 }}>
        {data ? (
          <>
            <T size={14} weight="semibold">
              {held && state === "ready" ? HELD_TEXT : STATE_TEXT[data.state]}
            </T>
            {data.name && (
              <T size={12} mono tone="muted">
                {`${data.name}${data.size ? ` · ${formatBytes(data.size)}` : ""}${data.received ? ` · ${formatBytes(data.received)} received` : ""}`}
              </T>
            )}
            {data.error && <T size={12.5} tone="danger">{data.error}</T>}
            {progress && <Pill label={progress} tone="wait" />}
          </>
        ) : status.error ? (
          <T tone="danger">{status.error ?? errorText("")}</T>
        ) : (
          <Spinner />
        )}
      </Card>
      <Rows>
        <Row
          icon="archive"
          title="Back up now"
          detail="Packs the library and stock settings as one file"
          disabled={!free || state === "received"}
          onPress={() => void run(async () => status.set(await client.backupCreate()))}
        />
        {state === "ready" && (
          <Row
            icon="download"
            title={held ? "Share again" : "Save to the phone"}
            detail={
              held
                ? "The phone still has the file: no new download"
                : "The unit keeps its copy until you discard it. It also drops it when Remote and Bluetooth are both off, or when Tetrad restarts."
            }
            disabled={!!progress}
            onPress={() => void save()}
          />
        )}
        <Row icon="refresh" title="Restore from the phone" detail="Sends a backup; the unit asks before it restores" disabled={!free} onPress={() => void upload()} />
        {(state === "ready" || state === "receiving" || state === "received") && (
          <Row
            icon="trash"
            title="Discard"
            detail={state === "ready" ? "Drops the packed backup on the unit and the phone's copy. Save it first." : state === "receiving" ? "Cancel the unfinished upload so you can try again" : "Drops the backup that waits on the unit"}
            disabled={!!progress}
            onPress={() => void run(async () => status.set(await saver.discard(client)))}
          />
        )}
      </Rows>
      <T size={12} tone="muted">
        In a backup: presets and setlists (with each preset&apos;s own mappings and Custom switches), IRs, captures, plugin presets, favourites and the stock
        settings. Not in it: Tetrad&apos;s settings (themes, Global mappings, ALL PRESETS switches, extensions, Bluetooth pairings, Remote and SSH keys), Wi-Fi
        networks, the Cortex Cloud sign-in and plugin licences.
      </T>
      <T size={11.5} tone="faint" center>
        A restore starts only with a touch on the unit.
      </T>
    </Screen>
  );
}
