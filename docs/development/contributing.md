# Contributing

ACD is free and open source (MIT). Contributions are welcome: bug reports, project files, textbook
verification of equations, new constraint types, documentation.

* **Bugs and ideas:** [GitHub issues](https://github.com/BennyGodwinM/Constraint-Optimization/issues).
  Please include the project file and the command that failed.
* **Verification:** the most valuable contribution is checking a model against a textbook and
  recording the chapter and equation in `docs/research-brief.md`; see
  [Verification](../theory/verification.md) for what is checked and what is not.
* **Pull requests:** keep the Rust and Python engines in agreement (the golden-file tests tell you), add a test for new
  physics, and update the guide's pages and [status](status.md) in the same PR.
* **Layout of the code:** `crates/acd-core` (engine), `crates/acd-cli`, `crates/acd-ui`,
  `crates/acd-mdo` (bridge), `python/acd_mdo` (OpenMDAO engine); see the repository README.

## Keeping the guide current

The **Docs gate** CI check fails a pull request that changes `crates/` or `python/acd_mdo/` without touching `docs/`. Update the status badge and the page for the feature, or add the `docs-none` label with a reason in the PR body. The site is redeployed on every merge to `main`.
