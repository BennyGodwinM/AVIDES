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

Run the web journeys before touching `crates/acd-ui`: `tools/web-journeys/journeys.mjs` drives the WebAssembly build on iPad-sized viewports (touch sweeps, the default dark theme staying put from the first frame, theme persistence, New from class, Save as and Open round trip, units switch, all six report downloads, opening every tab from the command bar in both iPad orientations (no panics), the Ctrl+Shift+S quick snapshot surviving a reload, the OpenMDAO tab's optimizer dropdown, a native run and its four Save downloads, panics) and the `Web journeys` CI workflow runs it on chromium and webkit. Never start OS threads in UI code; use `crate::plat::spawn`, which runs the job inline in the browser.

The desktop self-test (`ACD_UI_SELFTEST=1`) also checks layout: with `ACD_UI_STRICT_LAYOUT=1 ACD_UI_SIZE=1024x768` it fails when a tab's content is wider than the window (`note_overflow` in `lib.rs`), and CI screenshots every tab at 1024x768 and 1280x720 and runs `tools/qa/check_edge.py`, which fails when content touches the right window edge. Run both locally with `tools/ui-shots.sh <dir> 1024x768` then `python3 tools/qa/check_edge.py <dir>`. Wrap rows with `horizontal_wrapped` and never nest `ui.horizontal` inside one (it does not wrap). Draw a chip or legend item as one widget (see `chip` in `tab_oml.rs`) so it wraps as a unit. `check_edge.py` can flag the floating scrollbar on tabs with tall cards; look at the screenshot before treating that as overflow.

## Keeping the guide current

The **Docs gate** CI check fails a pull request that changes `crates/` or `python/acd_mdo/` without touching `docs/`. Update the status badge and the page for the feature, or add the `docs-none` label with a reason in the PR body. The site is redeployed on every merge to `main`.

## Real-tool runs on Windows

The non-required `windows tools` workflow runs the real SU2 (the build the installer ships) and CCBlade (`pip install wisdem`) through `acd tools run` on a Windows runner: weekly, on demand, and when `crates/acd-tools` or the SU2 fetch script changes. `release.yml` separately checks the installed MSI.
