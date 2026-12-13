"""Sphinx configuration for the Aircraft Constraint Designer user guide.

One source tree builds three outputs:

* ``sphinx-build -b html docs docs/_build/html``           the GitHub Pages site
* ``sphinx-build -b latex docs docs/_build/latex``         LaTeX sources (acd-user-guide.tex)
* ``make -C docs/_build/latex``                            the PDF (XeLaTeX via latexmk)

``docs/build.sh`` runs the whole chain, including regenerating outputs and figures from the
real engines first.
"""

from __future__ import annotations

import datetime
import re
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent


def _version() -> str:
    text = (ROOT / "Cargo.toml").read_text(encoding="utf-8")
    m = re.search(r'^version\s*=\s*"([^"]+)"', text, re.MULTILINE)
    if m:
        return m.group(1)
    for crate in ("acd-core", "acd-cli"):
        t = (ROOT / "crates" / crate / "Cargo.toml").read_text(encoding="utf-8")
        m = re.search(r'^version\s*=\s*"([^"]+)"', t, re.MULTILINE)
        if m:
            return m.group(1)
    return "0.0.0"


project = "Aircraft Constraint Designer"
author = "The Constraint-Optimization contributors"
copyright = f"{datetime.datetime.now(tz=datetime.timezone.utc).year}, {author}. MIT licence"
release = _version()
version = ".".join(release.split(".")[:2])

extensions = [
    "myst_parser",
    "sphinx.ext.mathjax",
    "sphinx.ext.githubpages",
    "sphinx.ext.todo",
    "sphinx_copybutton",
    "sphinx_design",
    "sphinxcontrib.bibtex",
]

myst_enable_extensions = [
    "amsmath",
    "attrs_inline",
    "colon_fence",
    "deflist",
    "dollarmath",
    "fieldlist",
    "substitution",
    "tasklist",
]
myst_heading_anchors = 3
myst_dmath_double_inline = True

source_suffix = {".md": "markdown"}
root_doc = "index"
exclude_patterns = ["_build", "_templates", "_generated/**/acd", "_generated/**/mdo", "tools", "README.md", "Thumbs.db", ".DS_Store"]
numfig = True
numfig_format = {"figure": "Figure %s. ", "table": "Table %s. ", "code-block": "Listing %s. "}
math_numfig = True
math_eqref_format = "Eq. ({number})"
pygments_style = "default"
pygments_dark_style = "monokai"
todo_include_todos = False

bibtex_bibfiles = ["refs.bib"]
bibtex_default_style = "unsrt"
bibtex_reference_style = "author_year"

myst_substitutions = {
    "acd": "`acd`",
    "mdo": "`acd-mdo`",
    "ui": "`acd-ui`",
    "version": release,
}

# --- HTML: the Furo theme, recoloured to match the app (egui dark visuals) -------------
html_theme = "furo"
html_title = f"Aircraft Constraint Designer {version}"
html_short_title = "ACD user guide"
html_static_path = ["_static"]
templates_path = ["_templates"]
html_css_files = ["css/acd.css"]
html_logo = "_static/logo.svg"
html_favicon = "_static/favicon.ico"
html_copy_source = False
html_show_sourcelink = False
html_last_updated_fmt = "%d %b %Y"

_dark = {
    "color-background-primary": "#1b1b1b",
    "color-background-secondary": "#141414",
    "color-background-hover": "#3c3c3c",
    "color-background-border": "#3c3c3c",
    "color-background-item": "#3c3c3c",
    "color-foreground-primary": "#d2d2d2",
    "color-foreground-secondary": "#a0a0a0",
    "color-foreground-muted": "#8c8c8c",
    "color-foreground-border": "#5a5a5a",
    "color-brand-primary": "#5aaaff",
    "color-brand-content": "#5aaaff",
    "color-brand-visited": "#8fc4ff",
    "color-link": "#5aaaff",
    "color-link--hover": "#c0deff",
    "color-link-underline": "rgba(90,170,255,0.35)",
    "color-link-underline--hover": "#5aaaff",
    "color-sidebar-background": "#1b1b1b",
    "color-sidebar-background-border": "#3c3c3c",
    "color-sidebar-item-background--current": "#005c80",
    "color-sidebar-item-background--hover": "#3c3c3c",
    "color-sidebar-link-text--top-level": "#f0f0f0",
    "color-sidebar-caption-text": "#8c8c8c",
    "color-sidebar-search-background": "#0a0a0a",
    "color-sidebar-search-border": "#3c3c3c",
    "color-inline-code-background": "#404040",
    "color-code-background": "#0a0a0a",
    "color-code-foreground": "#d2d2d2",
    "color-highlighted-background": "#005c80",
    "color-admonition-background": "#232323",
    "color-card-background": "#232323",
    "color-card-border": "#3c3c3c",
    "color-table-header-background": "#232323",
    "color-table-border": "#3c3c3c",
    "color-api-background": "#232323",
    "color-toc-item-text--active": "#5aaaff",
}
_light = {
    "color-brand-primary": "#00537d",
    "color-brand-content": "#006fa8",
    "color-link": "#006fa8",
    "color-sidebar-item-background--current": "#90d1ff",
    "color-highlighted-background": "#90d1ff",
    "color-background-secondary": "#f8f8f8",
}
html_theme_options = {
    "dark_css_variables": _dark,
    "light_css_variables": _light,
    "sidebar_hide_name": False,
    "navigation_with_keys": True,
    "top_of_page_buttons": ["view"],
    "source_repository": "https://github.com/BennyGodwinM/Constraint-Optimization/",
    "source_branch": "main",
    "source_directory": "docs/",
    "footer_icons": [
        {
            "name": "GitHub",
            "url": "https://github.com/BennyGodwinM/Constraint-Optimization",
            "html": '<svg stroke="currentColor" fill="currentColor" viewBox="0 0 16 16"><path fill-rule="evenodd" d="M8 0C3.58 0 0 3.58 0 8c0 3.54 2.29 6.53 5.47 7.59.4.07.55-.17.55-.38 0-.19-.01-.82-.01-1.49-2.01.37-2.53-.49-2.69-.94-.09-.23-.48-.94-.82-1.13-.28-.15-.68-.52-.01-.53.63-.01 1.08.58 1.23.82.72 1.21 1.87.87 2.33.66.07-.52.28-.87.51-1.07-1.78-.2-3.64-.89-3.64-3.95 0-.87.31-1.59.82-2.15-.08-.2-.36-1.02.08-2.12 0 0 .67-.21 2.2.82.64-.18 1.32-.27 2-.27.68 0 1.36.09 2 .27 1.53-1.04 2.2-.82 2.2-.82.44 1.1.16 1.92.08 2.12.51.56.82 1.27.82 2.15 0 3.07-1.87 3.75-3.65 3.95.29.25.54.73.54 1.48 0 1.07-.01 1.93-.01 2.2 0 .21.15.46.55.38A8.013 8.013 0 0 0 16 8c0-4.42-3.58-8-8-8z"></path></svg>',
            "class": "",
        },
    ],
}

# --- LaTeX / PDF ---------------------------------------------------------------------
latex_engine = "xelatex"
latex_documents = [(root_doc, "acd-user-guide.tex", "Aircraft Constraint Designer\\\\User Guide", author, "manual")]
latex_logo = "_static/logo.png"
latex_show_urls = "footnote"
latex_show_pagerefs = True
latex_toplevel_sectioning = "part"
latex_additional_files = ["_static/fonts/Ubuntu-Light.ttf", "_static/fonts/Hack-Regular.ttf"] + [
    f"_static/fonts/texgyrepagella-{v}.otf" for v in ("regular", "bold", "italic", "bolditalic")
]
_SPHINXSETUP = [
        "TitleColor={RGB}{0,92,128}",
        "InnerLinkColor={RGB}{0,92,128}",
        "OuterLinkColor={RGB}{0,111,168}",
        "VerbatimColor={RGB}{246,246,246}",
        "VerbatimBorderColor={RGB}{200,200,200}",
        "verbatimwithframe=true",
        "verbatimvisiblespace=\\ ",
        "noteBorderColor={RGB}{0,92,128}",
        "hintBorderColor={RGB}{40,160,70}",
        "warningBorderColor={RGB}{255,143,0}",
        "attentionBorderColor={RGB}{255,143,0}",
        "importantBorderColor={RGB}{0,92,128}",
        "tipBorderColor={RGB}{40,160,70}",
    ]

latex_elements = {
    "papersize": "a4paper",
    "pointsize": "10pt",
    "fontpkg": r"""
\setmainfont{texgyrepagella-regular.otf}[Path=./, BoldFont=texgyrepagella-bold.otf, ItalicFont=texgyrepagella-italic.otf, BoldItalicFont=texgyrepagella-bolditalic.otf]
\setsansfont{Ubuntu-Light.ttf}[Path=./, BoldFont=Ubuntu-Light.ttf, BoldFeatures={FakeBold=2.2}, ItalicFont=Ubuntu-Light.ttf, ItalicFeatures={FakeSlant=0.18}]
\setmonofont{Hack-Regular.ttf}[Path=./, Scale=0.86, BoldFont=Hack-Regular.ttf, BoldFeatures={FakeBold=1.5}, ItalicFont=Hack-Regular.ttf, ItalicFeatures={FakeSlant=0.15}]
""",
    "fncychap": r"\usepackage[Sonny]{fncychap}",
    "sphinxsetup": ",".join(_SPHINXSETUP),
    "preamble": r"""
\usepackage{amsmath,amssymb}
\usepackage{newunicodechar}
\setcounter{tocdepth}{2}
\setcounter{secnumdepth}{2}
\renewcommand{\sphinxstyletheadfamily}{\sffamily\bfseries}
\definecolor{acdpanel}{RGB}{27,27,27}
""",
    "maketitle": r"""
\begin{titlepage}
\pagecolor{acdpanel}\color{white}
\vspace*{3cm}
{\sffamily\fontsize{30}{36}\selectfont Aircraft Constraint Designer\par}
\vspace{0.6cm}
{\sffamily\Large\color[RGB]{90,170,255} User Guide\par}
\vspace{0.4cm}
{\sffamily\large Constraint analysis, sizing and multidisciplinary optimization of fixed-wing aircraft\par}
\vfill
\begin{center}\includegraphics[width=0.92\textwidth]{diagram-fighter.png}\end{center}
\vfill
{\sffamily Version RELEASE_PLACEHOLDER\hfill \today\par}
{\sffamily Free and open source, MIT licence\par}
\end{titlepage}
\nopagecolor\color{black}
""",
    "printindex": r"\footnotesize\raggedright\printindex",
    "figure_align": "H",
}
latex_additional_files += ["_static/figures/diagram-fighter.png"]
latex_elements["maketitle"] = latex_elements["maketitle"].replace("RELEASE_PLACEHOLDER", release)

