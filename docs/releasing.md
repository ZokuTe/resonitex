# Releasing

Releases are tag-driven. Pushing a tag named `v*` runs
[`.github/workflows/release.yml`](../.github/workflows/release.yml), which builds
the Linux and Windows binaries, packages them, writes checksums, and publishes a
GitHub release.

## Versioning

Resonitex uses semantic versioning. The workspace version lives in the root
`Cargo.toml`:

```toml
[workspace.package]
version = "0.2.0-rc.2"
```

Both crates inherit it with `version.workspace = true`. Tags add a `v` prefix and
must match the Cargo version:

```text
Cargo: 0.2.0-rc.2
Tag:   v0.2.0-rc.2
```

Tags are immutable once published. If a build is wrong, cut the next version
instead of moving an existing release tag.

## Checklist

1. Run the CI workflow manually (or confirm the latest manual run is green) and
   make sure the worktree is clean.
2. Bump `[workspace.package].version` in `Cargo.toml`.
3. Add a `## vX.Y.Z` section with concise English highlights at the top of
   [`CHANGELOG.md`](../CHANGELOG.md). The release workflow extracts this section
   into the GitHub release notes.
4. Refresh `Cargo.lock` and run the local checks:

   ```sh
   cargo check -p resonitex
   cargo test --workspace --locked
   cargo clippy --workspace --all-targets --locked
   ```

5. Commit the version bump and changelog.
6. Push `main`.
7. Create and push an annotated tag:

   ```sh
   git tag -a v0.2.0-rc.2 -m "Resonitex v0.2.0-rc.2"
   git push origin v0.2.0-rc.2
   ```

The tag push starts the release workflow. The `main` push starts the normal CI
workflow separately.

## What the release workflow does

| Job | Runner | Output |
| --- | --- | --- |
| Linux x86_64 | `ubuntu-latest` | `resonitex-<tag>-x86_64-linux.tar.gz` |
| Windows x86_64 | `windows-latest` | `resonitex-<tag>-x86_64-windows.zip` |
| Publish release | `ubuntu-latest` | GitHub release with both archives and `SHA256SUMS` |

Each archive contains the executable, `README.md`, and `LICENSE`. The Linux job
installs the same development libraries as CI before building. Both build jobs
use the stable Rust toolchain, `--locked`, and the Rust cache.

The publish job downloads both artifacts, runs `sha256sum`, and calls
`gh release create` with:

- the tag as title
- `--latest`
- notes read from the matching `## vX.Y.Z` section in `CHANGELOG.md`, followed
  by the Linux/Windows download list and `SHA256SUMS`

The release notes are written in English and should list the main user-visible
changes since the previous tag.

## Verify a release

```sh
gh release view v0.2.0-rc.2 --json name,tagName,isPrerelease,assets
```

Download and verify the checksums:

```sh
mkdir -p /tmp/resonitex-release
gh release download v0.2.0-rc.2 \
  --repo ZokuTe/resonitex \
  --dir /tmp/resonitex-release
cd /tmp/resonitex-release
sha256sum -c SHA256SUMS
```

A final smoke test on Linux:

```sh
tar -xzf resonitex-v0.2.0-rc.2-x86_64-linux.tar.gz
./resonitex --demo
```

## If a release job fails

If the build or packaging step fails before anything is published, fix the issue
on `main`, then move the tag to the new commit and push it again:

```sh
git tag -fa v0.2.0-rc.2 -m "Resonitex v0.2.0-rc.2"
git push origin v0.2.0-rc.2 --force
```

Only move a tag if the release has **not** been published yet. Once a release is
public, leave the tag alone and cut the next version.

If only the publish job failed, re-run that failed job from the same workflow run
so it can reuse the artifacts:

```sh
gh run rerun <run-id> --failed
```

If the release was created but some assets are missing, upload the missing files
manually:

```sh
gh release upload v0.2.0-rc.2 \
  /tmp/resonitex-release/*.tar.gz \
  /tmp/resonitex-release/*.zip \
  /tmp/resonitex-release/SHA256SUMS \
  --repo ZokuTe/resonitex \
  --clobber
```

## Manual publish

If the publish job cannot be re-run, download the artifacts from the release run
and create the release directly:

```sh
gh run download <run-id> --repo ZokuTe/resonitex --dir dist
cd dist
sha256sum *.tar.gz *.zip > SHA256SUMS

gh release create v0.2.0-rc.2 \
  --repo ZokuTe/resonitex \
  *.tar.gz *.zip SHA256SUMS \
  --title v0.2.0-rc.2 \
  --latest \
  --notes-file release-notes.md

`release-notes.md` is the file produced by the workflow's
`Prepare release notes` step; create it from the matching `CHANGELOG.md`
section and the download list if you are publishing by hand.
```
