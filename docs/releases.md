# Releases and channels

Tetrad has two release channels. Both are GitHub releases of `JudahZF/tetrad`, built and signed
by `.github/workflows/release.yml` in the same way.

| Channel | Built from | GitHub release | Version | Who should use it |
| --- | --- | --- | --- | --- |
| **Stable** | A `v*` tag | The tag. `vX.Y.Z` is "latest". `vX.Y.Z-beta.N` and `vX.Y.Z-rc.N` are pre-releases | The tag without `v` | Everyone |
| **Nightly** | `main`, once a day | One rolling pre-release, tag `nightly`, replaced each night. Never "latest" | `X.Y.Z-nightly.DATE.TIME+COMMIT` | Testers who accept a broken build |

## Policy

- **Stable** is tested on a unit before the tag. Test your rig with it before a gig.
- **Nightly** is the newest `main`, built with no test on a unit. It can stop the sound, fail to
  start or have bugs that a stable does not have. Do not use it on stage. Keep a backup of your
  library ([backup.md](backup.md)).
- The launcher protects both in the same way: a binary that does not start three times in a
  row is turned off, and the unit starts stock CorOS ([launcher.md](launcher.md)).
- The default channel is stable. A unit with no channel setting, or with a setting that it does
  not know, uses stable.

### Roll back from a nightly

1. Set the Update channel to Stable (Settings → Tetrad → Tetrad Updates, or the phone app).
   When a stable is newer than your nightly, CHECK TETRAD offers it as an update.
2. A stable that is older than your nightly is never offered as an update. CHECK TETRAD shows
   it as "Tetrad is newer than stable", and **INSTALL STABLE** installs it when you tap it
   ([updates.md](updates.md#update-channel)). You can also install it over USB
   (`tetrad-usb install`, any signed version installs, an older one too:
   [usb.md](usb.md#install-a-release-over-usb)) or over SSH with the release archive
   (`scripts/install.sh update`, [install.md](install.md)).
3. When the nightly does not start, the launcher starts stock CorOS. A USB install needs a
   running Tetrad, so install a stable over SSH (`scripts/install.sh update`).

Old nightlies are not kept. To test an older `main`, build it ([development.md](development.md)).

## Versions and tags

- **Stable tag:** `v` and the version in `Cargo.toml` (`[workspace.package] version`), for
  example `v0.1.0` or `v0.2.0-rc.1`. The workflow stops when they differ. A tag with a hyphen is
  published as a pre-release.
- **Nightly version:** `X.Y.Z-nightly.DATE.TIME+COMMIT`, for example
  `0.1.1-nightly.20261112.317+61697fa`. `DATE` is `YYYYMMDD` and `TIME` is `HHMM` in UTC with no
  leading zero (03:17 is `317`). `COMMIT` is the short commit of `main`.
  - When `Cargo.toml` has a stable version (`0.1.0`), `X.Y.Z` is the next patch (`0.1.1`).
  - When it has a pre-release (`0.2.0-alpha.1`), `X.Y.Z` is its core (`0.2.0`).
  - So by semver precedence a nightly is newer than the version in `Cargo.toml` and older than
    the next stable. A later nightly is newer than an earlier one, also on the same day. The
    build metadata (`+COMMIT`) does not count in a comparison.
  - Limit: `nightly` sorts before `rc`, so a nightly of `0.2.0` is older than `0.2.0-rc.1`.
    Only a unit that changes channel sees this.
  - The build writes this version into `Cargo.toml` and `Cargo.lock`, so the nightly binary
    reports it (`CARGO_PKG_VERSION`), as a stable binary reports its tag.
- Never give a nightly a `v` tag. Units up to 0.1.0-alpha.10 would offer it as an update
  (see below).

`scripts/release.sh` has the version and manifest steps. `cargo test --locked -p tetrad-services
--test release_script` checks them against this page.

## The update contract

This is what a unit reads. Change it only with a plan for the units in the field.

### Assets

Each release has the same assets: `tetrad`, `tetrad.sha256`, `tetrad.md5`,
`tetrad-<tag>-armv7.tar.gz` and its `.sha256`, `tetrad-launch.sh`, `tetrad-launcher.sh`,
`tetrad-update.sh`, `tetrad-update.json` and `tetrad-update.json.sig`. A unit downloads them from
`https://github.com/JudahZF/tetrad/releases/download/<tag>/<name>`.

### The manifest (`tetrad-update.json`)

```json
{
  "version": "0.1.1-nightly.20261112.317+61697fa",
  "channel": "nightly",
  "files": {
    "bin/tetrad": { "size": 18080000, "sha256": "<64 lowercase hex digits>" },
    "launcher/tetrad-launch.sh": { "size": 10680, "sha256": "…" },
    "launcher/tetrad-launcher.sh": { "size": 6749, "sha256": "…" },
    "launcher/tetrad-update.sh": { "size": 8186, "sha256": "…" }
  }
}
```

| Key | Stable | Nightly | Meaning |
| --- | --- | --- | --- |
| `version` | yes | yes | The semver version that the binary reports. It must be the version of the tag (stable) |
| `channel` | **no** | `"nightly"` | The channel. A manifest with no `channel` is stable |
| `files` | yes | yes | Exactly the four paths above, each with its size (1 byte to 64 MiB for the binary, 256 KiB for a script) and SHA-256 |

- A stable manifest has no `channel` key. Units up to 0.1.0-alpha.10 parse the manifest with
  `deny_unknown_fields`: a key they do not know makes the update check fail. Add `channel` to
  stable manifests only after those units are gone.
- The same `channel` key keeps those units from installing a nightly over USB.
- `tetrad-update.json.sig` is the base64 Ed25519 signature of the exact bytes of the manifest,
  by the key that `RELEASE_KEY` in `crates/tetrad-services/src/updater/tetrad.rs` pins. Both
  channels use the same key (the `TETRAD_RELEASE_KEY` secret). A unit checks the signature
  before it reads the manifest, then the size and SHA-256 of each file, then that the scripts
  parse and that the new binary supports the running CorOS (`tetrad run --check`).
- The list of files does not change: units up to 0.1.0-alpha.10 refuse another list.

### How a unit finds an update

All units read `https://api.github.com/repos/JudahZF/tetrad/releases?per_page=30`: the newest 30
releases. They skip drafts and releases without `tetrad-update.json`.

**Stable channel.** Units up to 0.1.0-alpha.10 have only this channel, and it is the default of
later units.

1. Take each release whose tag is `v` and a semver version. Other tags (`nightly`) do not count.
2. A pre-release version counts only when the running version is a pre-release too. The unit
   reads this from the version, not from the GitHub pre-release flag.
3. Take the newest version that is newer than the running version.
4. Download the manifest and its signature. The manifest `version` must equal the tag version.

**Nightly channel.** Units after 0.1.0-alpha.10 have it (the Update channel of Tetrad Updates,
[updates.md](updates.md#update-channel)). Units up to 0.1.0-alpha.10 refuse a manifest with
`channel`.

1. Take the release with the tag `nightly`. `nightly-*` tags are reserved and do not count.
2. Download the manifest and its signature. The manifest must have `"channel": "nightly"`, and
   the first pre-release identifier of its version must be `nightly`.
3. Do the stable steps 1 to 3 too. Offer the newer of the nightly and that stable, when it is
   newer than the running version by semver precedence.

**Back to stable from a nightly.** On the stable channel, a unit that runs a nightly (the first
pre-release identifier of its version is `nightly`) and finds no newer stable shows the newest
stable as older. It installs it only when the user taps INSTALL STABLE.

### Rules that keep units in the field working

- Only stable releases have `v` tags. A `v` nightly is offered to every unit on a pre-release.
- Keep the stable manifest to `version` and `files`.
- Keep at most a few releases that are not `v` tags. Units read only the newest 30 releases, so
  many nightlies would hide the stable releases. This is why the nightly is one rolling
  release and not one release per day.
- Keep the asset names, the four files and the release key.

## The nightly run

The workflow runs at 03:17 UTC each day on `main`. It does nothing when the `nightly` tag is
already the newest commit of `main` and its release has a signature. Else it:

1. makes the nightly version and stamps it into `Cargo.toml` and `Cargo.lock` (only the
   versions of the workspace crates change),
2. builds and checks the binary as for a stable,
3. writes and signs the manifest with `"channel": "nightly"`,
4. deletes the old `nightly` release and tag, and publishes the new release at the commit as a
   pre-release that is not "latest". `gh release create` publishes only after all assets are
   uploaded. Between the delete and the new release, there is no nightly.

A manual run (Actions → release → Run workflow) is a dry run: it builds and uploads a workflow
artifact, with no signature and no release. On a branch it builds a nightly, on a `v` tag that
stable. Only with `publish` on `main` does it publish, the nightly, at once, also when nothing
changed. Only a tag push publishes a stable. A dry run never signs: a unit installs any signed
version over USB.

## Cut a stable release

1. On a branch, set `version` in `[workspace.package]` of `Cargo.toml`, for example `0.1.0`,
   and run `cargo update --workspace` to update `Cargo.lock`. The desktop installer has its own
   lockfile: run `cargo update --workspace --manifest-path installer/Cargo.toml` to update
   `installer/Cargo.lock`, or the installer does not build with `--locked`. CI fails when
   `installer/Cargo.lock` is out of date. In each lockfile,
   only the versions of the Tetrad crates change. The Grid shows the version, so
   `cargo test --locked -p tetrad-ui` fails on three hashes of `GOLDEN` in
   `crates/tetrad-ui/src/tests_frames.rs`: put in the hashes that the test prints.
2. In `CHANGELOG.md`, rename `## Unreleased` to `## [0.1.0](https://github.com/JudahZF/tetrad/releases/tag/v0.1.0) (YYYY-MM-DD)`
   and add a new empty `## Unreleased` above it.
3. Merge the pull request. Check the build on a unit (see Policy).
4. Tag the merge commit and push the tag:

   ```sh
   git tag -a v0.1.0 -m "Tetrad v0.1.0" <commit>
   git push origin v0.1.0
   ```

5. The workflow builds, signs and publishes the release. Check that `tetrad-update.json` has no
   `channel` key and that the release is "latest" (a plain `vX.Y.Z`) or a pre-release (a tag
   with a hyphen).

From the next night, the nightly version is `0.1.1-nightly.…`. For a beta or a release
candidate, use the same steps with `0.2.0-beta.1` or `0.2.0-rc.1`.
