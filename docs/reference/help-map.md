# Help map for the app

This page is the contract between the desktop app and this guide: for each control in the window, the
page and anchor that explains it. Page paths and the `help-` anchors on the
[Parameter glossary](parameters.md) are **stable**: they will not be renamed, so the app can link to
them. The site lives at <https://bennygodwinm.github.io/AVIDES/>.

## Windows and tabs

| App element | Guide page |
|---|---|
| Whole window | `getting-started/tour.html` |
| Overview tab | `getting-started/tour.html#tab-overview` |
| Editor tab | `getting-started/tour.html#tab-editor` and `workflow/presets.html` |
| Constraint diagram (Diagram) tab | `getting-started/tour.html#tab-constraint-diagram` and `workflow/reading-results.html` |
| 3D weight surface tab | `getting-started/tour.html#tab-3d-weight-surface` and `theory/sizing.html` |
| Buildup tab | `getting-started/tour.html#tab-buildup` and `workflow/reading-results.html#the-buildup` |
| Loads tab | `reference/ui.html#loads-tab` |
| Structural sizing tab | `workflow/structural-sizing.html` |
| Units drop-down | `reference/parameters.html#help-units` |
| Minimize drop-down | `reference/parameters.html#help-objective` |
| Trade study tab | `getting-started/tour.html#tab-trade-study` and `workflow/optimizing.html` |
| OpenMDAO tab | `getting-started/tour.html#tab-openmdao` and `workflow/optimizing.html` |
| Validation tab (under Help) | `about/validation.html#validation-dossier` |
| Requirements tab | `getting-started/tour.html#tab-requirements` and `workflow/requirements-presets.html` |
| Optimize button (top bar), Cancel | `workflow/optimizing.html#running-it-from-the-app` |
| Requirements sets (Editor) | `workflow/requirements-presets.html` |
| Program cost (Editor) | `workflow/program-cost.html` |
| Technology and weight margin (Editor) | `workflow/technology-factors.html` |
| Climb gradient, Balanced field constraints | `theory/far-constraints.html` |
| Aircraft database tab, Historical aircraft overlay, Design vs historical aircraft card | `workflow/aircraft-database.html` |
| Tools tab | `getting-started/tour.html#tab-tools` and `external-tools/index.html` |
| Reports tab | `getting-started/tour.html#tab-reports` and `workflow/reports.html` |
| Guide window | `getting-started/tour.html#in-app-help` |
| Method, Overlay methods | `theory/methods.html` |
| Layout, Lift system | `theory/layouts.html` |
| Weight model | `theory/weights.html` |
| New from class | `requirements-library.html` |
| Load, Save, Reset | `workflow/presets.html` |

## Sliders

| Slider | Anchor on `reference/parameters.html` |
|---|---|
| CD0 | `#help-cd0` |
| K1 | `#help-k1` |
| CLmax clean | `#help-clmax-clean` |
| CLmax takeoff | `#help-clmax-takeoff` |
| CLmax landing | `#help-clmax-landing` |
| payload | `#help-payload` |
| fixed fraction | `#help-fixed-fraction` |
| wing kg/m² | `#help-wing-mass` |
| engine T/W | `#help-engine-specific` |

## Plot elements

| Element | Guide page |
|---|---|
| A constraint curve | `theory/master-equation.html` and `theory/constraints.html` |
| "feasible above" envelope | `getting-started/concepts.html` |
| Dashed vertical wing-loading limit | `theory/constraints.html#constraint-landing` and `#constraint-stall` |
| Design point | `theory/sizing.html#the-design-point-search` |
| "Unreachable" margin | `theory/constraints.html#constraint-reachability` |
| Weight breakdown | `theory/sizing.html` |

## Stability policy

* Pages and `help-` anchors are only added, never renamed. If a page must move, a redirect stays at
  the old path.
* Other heading anchors are generated from heading text and may change; link to the `help-` and
  `constraint-` anchors, or to the page.
* The site is versioned by release: `.../AVIDES/` is the latest; a release's
  guide is also attached to the release as a PDF.
