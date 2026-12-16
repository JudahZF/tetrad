import { defineExtension } from "@tetrad/extensions";

export default defineExtension({
  id: "tetrad.custom-footswitch",
  name: "Custom Footswitch",
  version: "0.2.0",
  description: "Select a page while Custom mode is active. Assign the commands in Mappings or run them here.",
  permissions: ["performance.write"],
  commands: {
    "page-1": {
      label: "Custom page 1",
      run: ({ performance }) => performance.setPage(1),
    },
    "page-2": {
      label: "Custom page 2",
      run: ({ performance }) => performance.setPage(2),
    },
    "page-3": {
      label: "Custom page 3",
      run: ({ performance }) => performance.setPage(3),
    },
    "page-4": {
      label: "Custom page 4",
      run: ({ performance }) => performance.setPage(4),
    },
  },
});
