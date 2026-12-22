# Develop Tetrad

Host CI checks live in `.github/workflows/ci.yml`. Clone with
`git clone --recurse-submodules` (or run `git submodule update --init --recursive`) for the
`qcdsp/` and `qc-dev/` submodules.

## Device (ARM) build

Only the device build runs on a unit (`cargo build` builds for the host CPU):

```sh
nix develop path:./qc-dev -c ./qc-dev/build-arm.sh . dist
scripts/install.sh --host <unit> install
```

### Dev build

`--features dev` adds a third boot-selector button (`Tetrad dev`), `perf` logs every 10 s,
unsigned LAN Remote updates and Remote logs:

```sh
nix develop path:./qc-dev -c ./scripts/build-dev.sh --scripts dist-dev
```

### Your own updates

For custom USB signing keys, generate a key with `scripts/dev-update.sh key <pem>`, build with
`TETRAD_RELEASE_PUBKEY=<pubkey>`, and pack with `scripts/dev-update.sh pack DIR <pem>`.

## Corpus tests

- **Published extensions:** `scripts/fetch-extensions.sh /tmp/extensions`, then
  `TETRAD_EXTENSIONS_DIR=/tmp/extensions cargo test --locked --workspace` (absolute path required;
  skips when unset).
- **Stock corpus (`#[ignore]`):** set `QC_CORPUS_DIR` to a local folder with `rootfs/`,
  `rootfs/media/p4/`, `plain/`, and `presets/`, then run
  `QC_CORPUS_DIR=/path/to/corpus cargo test --locked --workspace -- --include-ignored`.
- **Launcher / remote shell overrides:** `TD_LAUNCHER_TEST_SH` and `TD_REMOTE_PATH` test against
  BusyBox 1.23 under `qemu-arm`.

## README images

Regenerate synthetic UI screenshots after UI changes:

```sh
cargo run --locked -p tetrad-ui --example render_owned -- readme docs/images
```

To check the scene list in Gig View and the colour picker in the scene editor, render each
screen with the synthetic preset.

```sh
cargo run --locked -p tetrad-ui --example render_owned -- gig-scenes /tmp/gig-scenes.png
cargo run --locked -p tetrad-ui --example render_owned -- draft /tmp/scene-editor.png
```

The `free-grid-*.png` images of [free-grid.md](free-grid.md) come from the frames of a test.
Make them again in a temporary folder and copy the ones that the page uses:

```sh
mkdir -p /tmp/frames && TETRAD_FRAME_DIR=/tmp/frames cargo test --locked -p tetrad-ui canvas_frames
```
