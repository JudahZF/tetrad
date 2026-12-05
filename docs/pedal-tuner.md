# Pedal Tuner

Pedal Tuner opens the tuner when you rock an expression pedal back to the heel. When you rock
the pedal forward again, the tuner closes. Use it with a volume pedal: heel down mutes your
sound and shows the tuner at the same time.

On stock CorOS you can only do this with a MIDI cable from MIDI OUT to MIDI IN. Tetrad does it
without the cable.

## Turn it on

1. Open **Settings → Device → Pedal Tuner**.
2. Set **Pedal** to **EXP 1** or **EXP 2**.
3. Set **Heel Zone** (optional). This is how near the heel the pedal must be to open the tuner:
   2, 5 (default), 10, 15 or 20 % of the pedal's travel.

The setting applies at once and is the same for all presets. Tetrad saves it in
`/media/p4/tetrad/pedal-tuner.json`.

## How it works

- The pedal still does its job in the preset. Pedal Tuner adds the tuner; it does not change
  the pedal's links.
- The tuner opens when the pedal moves into the heel zone. It closes when the pedal moves out
  of it, plus 3 % more travel. That margin stops the tuner from flickering when the pedal rests
  at the edge.
- The pedal closes the tuner only if the pedal opened it. A tuner that you open with a
  footswitch stays open when you move the pedal.
- If the pedal is already at the heel when the unit starts, the tuner does not open. Move the
  pedal up and back down.
- Only a pedal on the EXP 1 or EXP 2 jack counts. MIDI that drives an EXP pedal does not, and
  neither does the sweep while you calibrate the pedal.
- If the pedal does not reach the heel zone, calibrate it: in the I/O settings, open the **EXP**
  tab and tap **CALIBRATE EXP 1** or **2**. Or choose a bigger Heel Zone.
