# Releasing

1. Set the version in `crates/ledger-app/Cargo.toml` (run `cargo build` so `Cargo.lock` follows) and add its `## <version>` section to `CHANGELOG.md`. Merge.
2. Check by hand what CI cannot: run `scripts/office_check.ps1` with real Excel and Word, and the latest phase's Windows checklist.
3. Tag the merge commit `v<version>` and push the tag. `release.yml` runs all of CI (tests, finish-line tests, fixture files, PDF text goldens, LaTeX compile, LibreOffice check, speed budgets, installer), builds Windows, macOS and Linux, and publishes the GitHub Release with `SHA256SUMS`.

The builds are unsigned: Windows SmartScreen and macOS Gatekeeper warn on first start.
