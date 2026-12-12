# Releasing

Releases are tag-driven. Pushing a tag named `v*` runs
[`.github/workflows/release.yml`](../.github/workflows/release.yml), which builds
the Linux and Windows binaries, packages them, writes checksums, and publishes a
GitHub pre-release.

## Versioning

Resonitex uses semantic versioning. The workspace version lives in the root
`Cargo.toml`:

```toml
[workspace.package]
version = "0.1.0-alpha.1"
```

Both crates inherit it with `version.workspace = true`. Tags add a `v` prefix and
must match the Cargo version:

```text
Cargo: 0.1.0-alpha.1
Tag:   v0.1.0-alpha.1
```

Pre-release builds use `alpha.N`; bump to `alpha.2`, `beta.1`, and so on instead
of moving a tag that has already been published.

## Checklist

1. Run the CI workflow manually (or confirm the latest manual run is green) and
   make sure the worktree is clean.
2. Bump `[workspace.package].version` in `Cargo.toml`.
3. Refresh `Cargo.lock` and run the local checks:

   ```sh
   cargo check -p resonitex
   cargo test --workspace --locked
   cargo clippy --workspace --all-targets --locked
   ```

4. Commit the version bump.
5. Push `main`.
6. Create and push an annotated tag:

   ```sh
   git tag -a v0.1.0-alpha.1 -m "Resonitex v0.1.0-alpha.1"
   git push origin v0.1.0-alpha.1
   ```

The tag push starts the release workflow. The `main` push starts the normal CI
workflow separately.

## What the release workflow does

| Job | Runner | Output |
| --- | --- | --- |
| Linux x86_64 | `ubuntu-latest` | `resonitex-<tag>-x86_64-linux.tar.gz` |
| Windows x86_64 | `windows-latest` | `resonitex-<tag>-x86_64-windows.zip` |
| Publish release | `ubuntu-latest` | GitHub pre-release with both archives and `SHA256SUMS` |

Each archive contains the executable, `README.md`, and `LICENSE`. The Linux job
installs the same development libraries as CI before building. Both build jobs
use the stable Rust toolchain, `--locked`, and the Rust cache.

The publish job downloads both artifacts, runs `sha256sum`, and calls
`gh release create` with:

- the tag as title
- `--prerelease`
- `--latest=false`
- a short plain-text description

The current workflow always creates a **pre-release**. For a stable release,
change `--prerelease` and `--latest=false` in the workflow.

## Verify a release

```sh
gh release view v0.1.0-alpha.1 --json name,tagName,isPrerelease,assets
```

Download and verify the checksums:

```sh
mkdir -p /tmp/resonitex-release
gh release download v0.1.0-alpha.1 \
  --repo ZokuTe/resonitex \
  --dir /tmp/resonitex-release
cd /tmp/resonitex-release
sha256sum -c SHA256SUMS
```

A final smoke test on Linux:

```sh
tar -xzf resonitex-v0.1.0-alpha.1-x86_64-linux.tar.gz
./resonitex --demo
```

## If a release job fails

If the build or packaging step fails before anything is published, fix the issue
on `main`, then move the tag to the new commit and push it again:

```sh
git tag -fa v0.1.0-alpha.1 -m "Resonitex v0.1.0-alpha.1"
git push origin v0.1.0-alpha.1 --force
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
gh release upload v0.1.0-alpha.1 \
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

gh release create v0.1.0-alpha.1 \
  --repo ZokuTe/resonitex \
  *.tar.gz *.zip SHA256SUMS \
  --title v0.1.0-alpha.1 \
  --prerelease \
  --latest=false \
  --notes "v0.1.0-alpha.1 pre-release.

Prebuilt binaries:
- Linux x86_64 (Wayland)
- Windows x86_64

Early test build; not validated by a human. Use at your own risk."
```
