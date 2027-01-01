# Preset editing over the Tetrad Link

The app and unit implement preset protocol 2 over Bluetooth (O). Tests use a simulated
unit and phone transport. Physical Bluetooth performance remains unverified.

## Start a session

Use the [Link message format](../../docs/bluetooth.md#the-tetrad-app-link). Each request
has an `id` and an `op`. The unit sends the same ID with the result or an `error`.

1. Send `{"id":1,"op":"hello","presetProtocol":2}`.
2. Check that `protocol` is at least 2 and `presetProtocol` is exactly 2 in the reply.
   The unit returns `null` for an absent or unsupported preset version. The other
   Link operations work without preset support.
3. Authenticate with the App PIN if the connection is not already authorized.
4. Read `preset` before editing or saving. This also starts change notifications.

A new connection or another `hello` clears the previous preset session. A paired phone
must still negotiate the protocol on each connection. Wi-Fi Remote has no preset editor.

## Requests

| Operation | Request fields | Reply |
| --- | --- | --- |
| `preset` | | `preset` holds the live preset. |
| `preset-edit` | `loadId`, `edit` | `preset` holds the result of the native edit. |
| `preset-save` | `loadId` | `preset` holds the saved preset. This saves an existing user preset in place. |
| `blocks` | Optional numeric `cursor`, initially 0 | `blocks` contains up to 32 available models. Pass `nextCursor` to the next call until it is `null`. |

Use the latest `loadId` unchanged. It is a safe integer and can skip numbers. The unit checks
it against the last snapshot sent to this connection and the current working preset.
If another change intervenes, read `preset` again. The unit can refuse writes while it
loads a preset, runs a program, restores a backup or installs an update.

The block picker transfers model IDs as strings, names, categories and optional extension
keys. The unit checks availability and plugin licences again when it applies an add or
replace. The actual parameter controls arrive with the edited preset.

## Preset data

The [model types](../src/lib/preset/model.ts) describe the 4 × 8 grid, scene labels and colours,
bank position, name and unsaved changes. Row, column and scene numbers start at zero.
Empty slots are `null`. Text, meter, disabled, hidden and dynamic parameters stay off the phone.
The phone exposes editable numeric controls in the first 128 parameter positions of each
block. Values use normalized percentages, including for controls with nonlinear scales.
A control with scene mode has eight values. Bypass works the same way.

| Edit kind | Fields | Effect |
| --- | --- | --- |
| `move` | `from`, `to` | Moves the block or swaps two occupied slots. |
| `copy` | `from`, `to` | Copies a block to an empty slot. |
| `add` | `to`, `model` | Adds a block or replaces the block in that slot. |
| `remove` | `at` | Removes a block. |
| `bypass` | `at`, `bypass` | Sets bypass with the unit's scene and commit rules. |
| `bypass-scenes` | `at`, `on` | Enables or disables per-scene bypass. Finish temporary bypass changes first. |
| `param` | `at`, `param`, `value` | Sets the percentage, clamped and rounded to the control's step. |
| `param-scenes` | `at`, `param`, `on` | Changes scene mode using the unit's linked parameter rules. |
| `scene` | `scene` | Selects scene 0 through 7. |

## Changes made on the unit

The unit sends `{"event":"preset","value":<preset>}` to an authorized, listening phone
after a change outside the phone. It combines changes between transmissions. It waits at
least 250 ms between events and allows more time for large snapshots at an estimated
8 KB/s. An edit reply already includes the new preset.

The [edit queue](../src/lib/preset/queue.ts) sends one change at a time. It keeps the latest
value during a knob drag. A newer snapshot from the unit cancels queued edits to the old
preset. A refused edit causes the app to reload the working preset.
