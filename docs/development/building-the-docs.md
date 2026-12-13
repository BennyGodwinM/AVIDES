# Building the guide

The guide is built with [Sphinx](https://www.sphinx-doc.org) from Markdown ([MyST](https://myst-parser.readthedocs.io))
sources in `docs/`. One source tree yields the website, LaTeX sources and a PDF.

## Requirements

* Python 3.10+: `pip install -r docs/requirements.txt`
* For the PDF: a TeX distribution with XeLaTeX, `latexmk`, TeX Gyre fonts
  (Debian/Ubuntu: `texlive-xetex texlive-latex-extra texlive-fonts-recommended tex-gyre latexmk`)
* To regenerate outputs, figures and screenshots: the built binaries (`cargo build --release`), OpenMDAO
  (`pip install -r python/requirements.txt`), matplotlib, and on Linux Xvfb, xdotool and ImageMagick

## Quick build

```console
$ bash docs/build.sh            # site + LaTeX + PDF into docs/_build
$ bash docs/build.sh site       # website only (fast)
$ bash docs/build.sh pdf        # PDF only
```

## Regenerating the data

| Step | Script | Writes | When |
|---|---|---|---|
| Run examples through both engines | `python docs/tools/run_examples.py` | `docs/_generated/` | Engine changed |
| Layout (OML) reports of the fighter and the airlifter | `python docs/tools/oml_report.py` (also run by the first script) | `docs/_generated/oml/` | `acd-oml` changed |
| Draw figures | `python docs/tools/make_figures.py` | `docs/_static/figures/` | After the step above |
| Capture screenshots | `bash docs/tools/capture_screenshots.sh` | `docs/_static/screenshots/` | UI changed |

The generated text files (`docs/_generated/**.txt`) and the images are committed, so the website
builds without compiling Rust or running OpenMDAO. CI does the site and PDF build only; refresh the committed
data with the scripts above, in the same pull request as the change that made it stale.

## Layout

```text
docs/
  index.md  conf.py  refs.bib  build.sh  requirements.txt
  getting-started/  workflow/  theory/  examples/{short,full}/  reference/  tools/  development/
  _static/{css,fonts,figures,screenshots,logo.svg}
  _generated/       program output quoted in the pages
  tools/            the scripts above
```

## Writing conventions

* Quote program output with `literalinclude` from `_generated/`, never by pasting numbers.
* Cite books with `{cite:t}`key`` / `{cite:p}`key`` (keys in `refs.bib`) and give chapter or equation
  numbers when you have verified them in the book; do not invent them.
* Mark unbuilt features with the `planned` admonition or a `{bdg-warning}`planned`` badge, and update
  [Status](status.md) when they land.
* Give anything the app links to a stable `help-` or `constraint-` label.
* Colours: the dark theme and figures use the app's palette; categorical series colours are in
  `docs/tools/make_figures.py` (checked for colour-blind separation).

## Look and feel

The HTML theme is [Furo](https://pradyunsg.me/furo/) recoloured with the app's own palette: egui's dark panel
grey, near-black plot wells, the `#005c80` selection teal and `#5aaaff` links, with the same Ubuntu Light
and Hack typefaces the app bundles (see `docs/_static/css/acd.css` and `conf.py`). The guide opens dark by default;
the toggle in the header switches to light.
