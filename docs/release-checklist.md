# Release checklist

CI and release checks only build and test packages. The separate [publishing workflow](../.github/workflows/publish.yml) runs manually and defaults to verification. Only its two protected publishing jobs can request an OpenID Connect (OIDC) token.

## Local verification

- [ ] Run the default and strict shared cases and numeric boundary checks via `tests/conformance/verify.py --schemas` with the CLI path and installed consumer directory. Confirm all eight schemas and the final JSON Lines record.
- [ ] Sequence the archive tests and the normal CLI build when they share a target directory. The default executable omits Rig. Run extended mutations, inspect the Linux coverage report and review both Cargo audit results.

- [ ] Review changes against the last released revision. Run the parity script against the committed 0.5.0 reference reports in tests/conformance/expected. Check the [migration guide](migration-0.7.md), guides and package READMEs. Replay the decimal approval examples with the previous release and the candidate.
- [ ] Run the commands in [CONTRIBUTING.md](../CONTRIBUTING.md). Run `python scripts/release_checks.py` to check versions, licences and the Wasm CLI pin.
- [ ] Build the Rust archives with `cargo package --locked --workspace --no-verify`. Immediately run `python scripts/verify_crates.py target/package`. This compiles and tests the two actual archives together using a temporary local dependency patch for the unpublished version. The script prints the scratch path.
- [ ] Build the Python source distribution and wheels with maturin. Install from the generated archives in clean environments. Confirm `py.typed`, native modules, licences and bundled schemas.
- [ ] Build and pack the npm module. Install its tarball in a clean consumer project. Confirm the README, Wasm, JavaScript wrapper, declarations and licences. Run both parity scripts against this installation.
- [ ] Use `python scripts/release_checks.py DIST --write-checksums` on a fresh artifact directory. Keep the candidate revision, toolchain versions and checksums together.
- [ ] Run the packaging workflow on an approved revision. Review dependency advisories, coverage, platform jobs, release notes, smoke tests and benchmark results. Rebuild any artifact changed after testing.

## Maintainer-controlled release

- [ ] Obtain explicit permission before remote configuration, pushing, tagging or publishing. Verify trusted publisher identities and protected environments for PyPI and npm with the maintainer. Prepare supported attestations for each distribution.
- [ ] Confirm the release commit and version references in all public documentation. Distinguish the installation instructions for actually available packages from preview instructions.
- [ ] After publication is authorized, release the Rust library first. Verify CLI resolution against that exact published library before releasing the CLI. Check Python and npm packages independently.
- [ ] Confirm registry digests, clean installs, rendered READMEs, provenance, source links and documentation. Verify the approved Git tag and release point to the intended commit.

## PyPI and npm provenance

Configure [PyPI](https://docs.pypi.org/trusted-publishers/adding-a-publisher/) and [npm](https://docs.npmjs.com/trusted-publishers/) to trust GitHub Actions for the `agentstepcheck` package. Use owner `SudathTennakoon`, repository `agentstepcheck`, workflow filename `publish.yml` and environment `registry-release` on both registries. Grant npm publish permission only. Restrict the GitHub environment to tags matching `v*` and require maintainer review. No registry tokens are needed.

1. Retain the SHA-256 of the verified build's `SHA256SUMS` before uploading the nine archives and manifest to the GitHub release. Use `sha256sum DIST/SHA256SUMS` or `Get-FileHash DIST/SHA256SUMS`. Keep this digest independent of the download.
2. Select **Verify or publish release assets** in Actions. Choose `verify` and supply the 64-character digest. The workflow derives the version from the checkout and checks the published GitHub release against the approved manifest. Verification works from `main` when its version matches the release.
3. Only after publication is authorized, dispatch the workflow on the matching `vX.Y.Z` tag with the same digest and destination `both`, `pypi` or `npm`. Review the tag, commit, file hashes and destination before approving deployment. The jobs publish the checked files without rebuilding. If one registry succeeds, retry only the outstanding destination after checking for partial uploads.
4. Compare the six Python digests in PyPI's version JSON with the manifest and check the provenance for **each** file on PyPI. Run `npm view agentstepcheck@X.Y.Z dist.attestations dist.integrity`, compare the tarball to the manifest and run `npm audit signatures` in a clean consumer install. Confirm that the attestations identify this repository, workflow and release commit.

### Historical release

The [v0.7.1 files](https://github.com/SudathTennakoon/agentstepcheck/releases/tag/v0.7.1) match the published checksums. PyPI and npm received these files without provenance attestations. Keep the existing tag and distributions intact.
