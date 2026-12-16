/**
 * The Tetrad Link (docs/bluetooth.md): every Remote API request through the `remote` op, the
 * messages to extensions with the `ble` capability, and, from Link protocol 2, the live preset
 * (docs/preset-protocol.md).
 */

import { type LinkEvent, LinkError, type LinkPort, LinkSession } from "@/lib/link/session";
import type { Json } from "@/lib/link/message";
import type { BlockModel } from "@/lib/preset/edit";
import type { Edit, Preset } from "@/lib/preset/model";
import { type Feature, UnitError } from "./client";
import { type Fetch, RemoteClient } from "./remote";
import * as S from "./schemas";

/** The first Link protocol with the preset ops. */
export const PRESET_PROTOCOL = 2;

/** At about 8 KB/s a 48 KiB file piece takes several seconds, and the support file more. */
const LINK_TIMEOUT = 120_000;

/**
 * A request sent while a new connection still pairs gets no reply (docs/bluetooth.md), and the
 * phone's pairing prompt waits for a tap: `hello` goes again every 5 s, for up to a minute.
 */
const HELLO_WAIT = 5_000;
const HELLO_TRIES = 12;

export interface Hello {
  tetrad: string;
  protocol: number;
  presetProtocol?: number | null;
  name: string;
  authorized: boolean;
}

const asJson = (value: unknown) => JSON.parse(JSON.stringify(value ?? null)) as Json;

/** The reply header without the link's own fields. */
function fields<R>(header: Record<string, Json>): R {
  const { id: _id, reply: _reply, ...rest } = header;
  return rest as R;
}

/**
 * A Remote API request as a `remote` op. The link has its own PIN, so the unit takes no PIN
 * header, and a refusal comes back as `{ error }` with no status.
 */
function remoteOp(session: LinkSession): Fetch {
  return async (url, init) => {
    const path = url.replace(/^http:\/\/[^/]*/, "");
    const body = typeof init.body === "string" ? new TextEncoder().encode(init.body) : init.body;
    const reply = await session.request("remote", { method: init.method, path }, body, LINK_TIMEOUT).catch((error: unknown) => {
      throw wrap(error);
    });
    return {
      status: 200,
      headers: { get: () => null },
      text: async () => JSON.stringify(fields(reply.header)),
      arrayBuffer: async () => reply.body.slice().buffer,
    };
  };
}

export class LinkClient extends RemoteClient {
  override readonly transport = "bluetooth" as const;
  protected override readonly features: ReadonlySet<Feature>;
  private readonly offEvents: () => void;
  private readonly offClosed: () => void;

  private constructor(
    private readonly session: LinkSession,
    readonly hello: Hello,
  ) {
    super("link", "", remoteOp(session), LINK_TIMEOUT);
    this.version = hello.tetrad;
    const features: Feature[] = ["extension-messages"];
    if (hello.protocol >= PRESET_PROTOCOL && hello.presetProtocol === PRESET_PROTOCOL) features.push("preset");
    this.features = new Set(features);
    this.offEvents = session.onEvent((event) => this.onLinkEvent(event));
    this.offClosed = session.onClosed((reason) => this.emit({ kind: "closed", reason }));
  }

  override get name() {
    return this.hello.name;
  }

  get authorized() {
    return this.hello.authorized;
  }

  static async open(port: LinkPort, helloWait = HELLO_WAIT): Promise<LinkClient> {
    const session = new LinkSession(port);
    try {
      for (let tries = 1; ; tries++) {
        try {
          const { header } = await session.request("hello", { presetProtocol: PRESET_PROTOCOL }, undefined, helloWait);
          const hello = S.Hello.safeParse(fields(header));
          if (!hello.success) throw new UnitError("This unit's Tetrad does not match the app. Update the app or Tetrad.", false);
          return new LinkClient(session, hello.data);
        } catch (error) {
          if (!(error instanceof LinkError && error.timedOut) || tries >= HELLO_TRIES) throw error;
        }
      }
    } catch (error) {
      await session.close();
      throw wrap(error);
    }
  }

  /** The App PIN of the unit's Bluetooth page; the unit remembers it for this pairing. */
  async auth(pin: string) {
    await this.op("auth", { pin });
    this.hello.authorized = true;
  }

  /** One of the link's own ops (not a Remote API request). */
  private async op<R>(op: string, header: Record<string, Json> = {}, timeoutMs?: number): Promise<R> {
    try {
      return fields<R>((await this.session.request(op, header, undefined, timeoutMs)).header);
    } catch (error) {
      throw wrap(error);
    }
  }

  private onLinkEvent(event: LinkEvent) {
    if (event.event === "extension" && event.extension) {
      this.emit({ kind: "extension", extension: event.extension, value: event.value ?? null });
    } else if (event.event === "preset" && this.authorized && this.has("preset")) {
      const result = S.LinkPreset.safeParse(event.value);
      if (result.success) this.emit({ kind: "preset", preset: result.data });
    }
  }

  /** Closed by the app: no "closed" event, which is for a link that was lost. */
  override async close() {
    this.offEvents();
    this.offClosed();
    await this.session.close();
  }

  override async extensionMessage(extension: string, message: unknown) {
    return (await this.op<{ value: unknown }>("extension", { extension, message: asJson(message) })).value;
  }

  private async livePreset(op: "preset" | "preset-edit" | "preset-save", fields: Record<string, Json> = {}): Promise<Preset> {
    if (!this.has("preset")) return this.lacks("preset");
    const answer = await this.op<{ preset: unknown }>(op, fields, LINK_TIMEOUT);
    const result = S.LinkPreset.safeParse(answer.preset);
    if (!result.success) throw new UnitError("The unit returned an invalid preset.", false);
    return result.data;
  }

  override preset() {
    return this.livePreset("preset");
  }
  override presetEdit(loadId: number, edit: Edit) {
    return this.livePreset("preset-edit", { loadId, edit: asJson(edit) });
  }
  override presetSave(loadId: number) {
    return this.livePreset("preset-save", { loadId });
  }
  override async blocks() {
    if (!this.has("preset")) return this.lacks("preset");
    const models: BlockModel[] = [];
    let cursor = 0;
    for (;;) {
      const page = S.LinkBlocks.safeParse(await this.op("blocks", { cursor }, LINK_TIMEOUT));
      if (!page.success || models.length + page.data.blocks.length > 4096 ||
          (page.data.nextCursor !== null && (page.data.nextCursor <= cursor || !page.data.blocks.length))) {
        throw new UnitError("The unit returned an invalid model list.", false);
      }
      // The picker needs names only. The device sends the actual controls after adding a block.
      for (const model of page.data.blocks) models.push({ ...model, params: [] });
      if (page.data.nextCursor === null) return models;
      cursor = page.data.nextCursor;
    }
  }
}

function wrap(error: unknown): UnitError {
  if (error instanceof UnitError) return error;
  if (error instanceof LinkError) {
    return new UnitError(error.message, error.refused, error.refused && /PIN/.test(error.message));
  }
  return new UnitError(String(error), false);
}
