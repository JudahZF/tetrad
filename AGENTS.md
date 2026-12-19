# Tetrad

32-bit ARM (`armv7`) replacement touch UI for the Quad Cortex.

- Never commit stock bytes or weaken/bypass plugin licence checks.
- Keep presets, settings and Cortex Control payloads lossless (preserve unknown fields and bytes).
- Target `usize` is 32-bit with tight RAM: bound `u64`→`usize` conversions and buffers.
- Mark stock/inferred/owned behaviour `(C)`/`(I)`/`(O)` when relevant.
- User-visible changes need `CHANGELOG.md` (`## Unreleased`) and matching `docs/` updates in plain, short sentences.
- When you change a behaviour or rule, search `docs/`, doc comments and `CHANGELOG.md` `## Unreleased` for its old wording and update them in the same change. Say no more and no less than the code does. Leave released changelog entries as they are, unless they were already wrong.
- Device binary: `nix develop path:./qc-dev -c ./qc-dev/build-arm.sh . dist`. Use `--locked` for Cargo checks.
- Test unit: SSH alias `qc` (maintainer's SSH config). Rooted units run sshd on port 57284, not 22, and need `scripts/qc-ssh-proxy.py` (`scripts/install.sh --host qc`).
