/** Files from the phone (the system picker) and files to the phone (the share sheet). */

import * as DocumentPicker from "expo-document-picker";
import { Directory, File, Paths } from "expo-file-system";
import * as Sharing from "expo-sharing";
import { Platform } from "react-native";
import type { HeldFile } from "@/lib/unit/backup";

export interface PickedFile {
  name: string;
  size: number;
  bytes: () => Promise<Uint8Array>;
}

/** Lets the user choose files; `types` are MIME types or "*\/*". */
export async function pickFiles(types: string[]): Promise<PickedFile[]> {
  const result = await DocumentPicker.getDocumentAsync({ type: types, multiple: true, copyToCacheDirectory: true });
  if (result.canceled) return [];
  return result.assets.map((asset) => ({
    name: asset.name,
    size: asset.size ?? 0,
    bytes: async () =>
      Platform.OS === "web" && asset.file
        ? new Uint8Array(await asset.file.arrayBuffer())
        : new File(asset.uri).bytes(),
  }));
}

let heldCount = 0;

/**
 * Keeps a file from the unit on the phone for the share sheet (a download link on the web), so
 * it can be shared again. The share sheet does not say whether the user kept the file.
 */
export async function holdFile(name: string, bytes: Uint8Array, mimeType: string): Promise<HeldFile> {
  if (Platform.OS === "web") {
    const url = URL.createObjectURL(new Blob([new Uint8Array(bytes)], { type: mimeType }));
    return {
      share: async () => {
        const link = document.createElement("a");
        link.href = url;
        link.download = name;
        link.click();
      },
      discard: () => URL.revokeObjectURL(url),
    };
  }
  // The name comes from the unit: keep only its last part, so it stays in the cache.
  const base = name.split(/[/\\]/).pop() ?? "";
  // Each held file gets its own folder: two units can send the same name (such as
  // QC-Backup.tar.gz), and one handle must never share or delete the other's bytes.
  const dir = new Directory(Paths.cache, `held-${Date.now().toString(36)}-${(heldCount++).toString(36)}`);
  dir.create({ intermediates: true });
  const file = new File(dir, base && base !== "." && base !== ".." ? base : "tetrad-file");
  file.create();
  await file.write(bytes);
  return {
    share: () => Sharing.shareAsync(file.uri, { mimeType, dialogTitle: name }),
    discard: () => {
      if (dir.exists) dir.delete();
    },
  };
}

/** Hands a file from the unit to the phone once: the share sheet, or a download on the web. */
export async function shareFile(name: string, bytes: Uint8Array, mimeType: string) {
  const held = await holdFile(name, bytes, mimeType);
  await held.share();
  if (Platform.OS === "web") setTimeout(held.discard, 10_000);
}

export const formatBytes = (n: number) =>
  n >= 1024 * 1024 ? `${(n / 1024 / 1024).toFixed(1)} MB` : n >= 1024 ? `${Math.round(n / 1024)} KB` : `${n} B`;
