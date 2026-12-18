# Releasing

## Versioning

Semantic Versioning. While the major version is 0, a minor bump (`0.x.0`) may change project-file
formats or CLI flags; patch releases (`0.x.y`) only fix bugs. The workspace version in
`Cargo.toml` is the single source of truth, and git tags are `vMAJOR.MINOR.PATCH`.

| Milestone | Version |
| --- | --- |
| Constraint diagram MVP | v0.1.0 |
| Methods and mil-spec library | v0.2.0 |
| Optimization and objectives | v0.3.0 |
| Reports and external tools | v0.4.0 |
| Unconventional layouts | v0.5.0 |
| Release and docs | v1.0.0 |
| Commercial certification (Part 23/25) | after 1.0 |

## Release notes are what users see

The app's update prompt shows the release notes, which are the CHANGELOG section for the version. Start each
version section with one or two plain-language sentences about what changed for the user (before the
Added/Changed/Fixed lists), and keep the entries readable without knowing the code.

## Every pull request

- Add a fragment file `changelog.d/<slug>.<added|changed|fixed|removed>.md` with the changelog line (see `changelog.d/README.md`). Do not edit `CHANGELOG.md` in feature PRs; that causes merge conflicts.
- Update the user guide in `docs/` for any user-facing change (new option, flag, project-file key,
  UI control, report section or method), or say why none is needed.
- Link the issue (`Closes #n`) so the milestone fills in on merge.

The `Changelog` workflow comments on pull requests that touch code but add no changelog fragment; add the
`skip-changelog` label for internal-only changes.

## Cutting a release

1. Make sure the milestone's issues are closed or moved, and CI is green on `main`.
2. Run `python tools/changelog/collect.py` to fold the fragments into **Unreleased**, then rename **Unreleased** in `CHANGELOG.md` to the new version and date, add a fresh **Unreleased**
   heading, and update the compare links.
3. Set `version` in the root `Cargo.toml` (every crate inherits it with `version.workspace = true`), run `cargo update -w` so `Cargo.lock` follows, and merge main into the release PR just before merging it so crates added since carry the new version. A crate added later by a PR with an old base needs `cargo update -w` too; the `Cargo.lock is up to date` check catches it.
4. Merging the bump to `main` is the release: the `Auto release` workflow creates tag `vX.Y.Z` and
   the GitHub Release (notes = the `CHANGELOG.md` section) and dispatches the `Release` workflow,
   which builds the Windows zip and MSI and the macOS dmgs (arm64 and Intel), then a final job writes one combined `SHA256SUMS.txt` and attaches everything. The auto-release workflow also dispatches the `Docs` workflow on the tag, which attaches the PDF guide and LaTeX zip.
   (Manual fallback: `git tag -a vX.Y.Z -m vX.Y.Z && git push origin vX.Y.Z`.)
5. Close the milestone and open the next one's tracking in the roadmap issues.

## macOS signing (optional)

`Release` builds `acd-<tag>-macos-arm64.dmg` and `acd-<tag>-macos-x64.dmg` with
`packaging/macos/build-app.sh`. Without secrets the app is ad-hoc signed and ships unsigned (users
right-click, Open once). Add these repository secrets to sign with the hardened runtime, notarize
and staple:

`MACOS_CERT_P12_BASE64` (Developer ID Application certificate, base64 .p12), `MACOS_CERT_PASSWORD`,
`MACOS_SIGN_IDENTITY` (e.g. `Developer ID Application: Name (TEAMID)`), `APPLE_ID`, `APPLE_TEAM_ID`,
`APPLE_APP_PASSWORD` (app-specific password).

The updater reads a single `SHA256SUMS.txt`; only the final `publish` job writes it, covering the
zip, msi and both dmgs.
