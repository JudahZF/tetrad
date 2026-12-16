// Example: a tab on the Remote page. `remote.html` sends messages with `tetrad.send(...)`; the
// request handler below answers them. This one keeps a note in the extension's storage.

import { defineExtension } from "@tetrad/extensions";

export default defineExtension({
  id: "tetrad.remote-tab",
  name: "Remote Tab",
  version: "0.2.0",
  description:
    "Example of a tab on the Remote page: a note that the unit keeps. The page is remote.html; the handler is in src/index.ts.",
  permissions: ["remote", "storage"],
  remote: {
    title: "Notes",
    async request({ message, storage }) {
      if (message === null || typeof message !== "object" || !("op" in message)) {
        throw new Error("expected a note request");
      }
      if (message.op === "save") {
        await storage.set("note", typeof message.text === "string" ? message.text : "");
      } else if (message.op !== "load") {
        throw new Error(`unknown request ${String(message.op)}`);
      }
      const note = await storage.get("note");
      return { text: typeof note === "string" ? note : "" };
    },
  },
});
