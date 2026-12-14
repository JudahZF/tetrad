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

- **Extensions (SDK v2):** the tests run API 10 packages only. Build and stage the repository's
  own extensions with `scripts/stage-extensions.sh DIR`, then run
  `TETRAD_EXTENSIONS_DIR=DIR cargo test --locked --workspace` (absolute path required; skips when
  unset).
- **Published catalog:** `scripts/check-published-extensions.sh DIR [OWNER/REPO]` fetches the
  repository with `scripts/fetch-extensions.sh`, checks the catalog signature, checks its API 10
  packages, and checks that Tetrad refuses its packages of older APIs.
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
