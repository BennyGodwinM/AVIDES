# Downloads

This guide is also available as a PDF and as LaTeX source, built from the same pages as the website.

| Format | File |
|---|---|
| PDF (A4, about 130 pages, with all figures and the bibliography) | [acd-user-guide.pdf](https://bennygodwinm.github.io/Constraint-Optimization/downloads/acd-user-guide.pdf) |
| LaTeX sources (XeLaTeX; includes figures, fonts and style files) | [acd-user-guide-latex.zip](https://bennygodwinm.github.io/Constraint-Optimization/downloads/acd-user-guide-latex.zip) |

Release builds attach the PDF to each [GitHub release](https://github.com/BennyGodwinM/Constraint-Optimization/releases),
so a PDF always matches the version it documents.

To rebuild the LaTeX source yourself: `sphinx-build -b latex docs docs/_build/latex`, then `make -C docs/_build/latex`
(needs XeLaTeX, `latexmk` and the TeX Gyre fonts). See [Building the guide](development/building-the-docs.md).

## Updating

The app checks GitHub Releases at startup (turn it off in the update dialog or with
`acd update --startup-check off`). When a newer version exists it shows the release notes and tells you
the release passed its CI checks; nothing is installed unless you accept. On "Update now" the app
downloads the MSI (installed copies) or the zip (portable copies) on Windows, or the disk image for your Mac's architecture (arm64 or x64) on macOS, verifies it against the release's
`SHA256SUMS.txt`, then closes, installs and restarts. On macOS the app bundle is replaced in place (or in
/Applications if its folder is not writable); if neither is writable the disk image opens so you can
drag the app across. From a terminal: `acd update` shows what is new,
`acd update --install` installs it.
