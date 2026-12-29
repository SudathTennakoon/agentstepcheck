# Release checklist for 0.7.0

The workflows build and test packages. They have read-only repository permissions and contain no publishing steps.

## Local verification

- [ ] Run the default and strict shared cases and numeric boundary checks via `tests/conformance/verify.py --schemas` with the CLI path and installed consumer directory. Confirm all eight schemas and the final JSON Lines record.
- [ ] Sequence the archive tests and the normal CLI build when they share a target directory. The default executable omits Rig. Run extended mutations, inspect the Linux coverage report and review both Cargo audit results.

- [ ] Review changes against the last released revision. Run the parity script against the committed 0.5.0 reference reports in tests/conformance/expected. Check the [migration guide](migration-0.7.md), guides and package READMEs. The preview instructions distinguish checkout features from published 0.6.0 packages.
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

## Draft release notes

AgentStepCheck 0.7.0 rejects ambiguous large numbers before evaluation. Review measurements at or beyond ±2⁵³ and quote large identifiers at their source. The release adds offline capabilities, eight bundled schemas in total, strict embedded argument checks and ten executable agent workflows. Trace and policy document versions remain 1.0.
