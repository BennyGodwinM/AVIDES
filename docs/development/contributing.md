# Contributing

ACD is free and open source (MIT). Contributions are welcome: bug reports, project files, textbook
verification of equations, new constraint types, documentation.

* **Bugs and ideas:** [GitHub issues](https://github.com/BennyGodwinM/AVIDES/issues).
  Please include the project file and the command that failed.
* **Verification:** the most valuable contribution is checking a model against a textbook and
  recording the chapter and equation in `docs/research-brief.md`; see
  [Verification](../theory/verification.md) for what is checked and what is not.
* **Pull requests:** keep the Rust and Python engines in agreement (the golden-file tests tell you), add a test for new
  physics, and update the guide's pages and [status](status.md) in the same PR.
* **Checks that gate a merge:** `cargo fmt --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`
  and a build on the minimum supported Rust version (1.89, set by the dependencies), plus ruff (pinned in CI) for the
  Python engine. Run them before you push; a user-visible change also adds one fragment file `changelog.d/<slug>.<added|changed|fixed|removed>.md` with the plain user-facing line (do not edit `CHANGELOG.md`; the release script folds the fragments into **Unreleased**; docs-only PRs take the `skip-changelog` label).
* **Layout of the code:** `crates/acd-core` (engine), `crates/acd-cli`, `crates/acd-ui`,
  `crates/acd-mdo` (bridge), `python/acd_mdo` (OpenMDAO engine); see the repository README.

## Testing the browser app

Run the web journeys before touching `crates/acd-ui`: `tools/web-journeys/journeys.mjs` drives the WebAssembly build on iPad-sized viewports (touch sweeps, the default dark theme staying put from the first frame, theme persistence, panics) and the `Web journeys` CI workflow runs it on chromium and webkit. Never start OS threads in UI code; use `crate::plat::spawn`, which runs the job inline in the browser.

## Keeping the guide current

The **Docs gate** CI check fails a pull request that changes `crates/` or `python/acd_mdo/` without touching `docs/`. Update the status badge and the page for the feature, or add the `docs-none` label with a reason in the PR body. The site is redeployed on every merge to `main`.
