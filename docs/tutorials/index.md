# Tutorials: novel configurations

Three configurations that are not a conventional tube-and-wing, each built in the tool step by step, with the reason the tool treats it that way and the checks that show how far to trust the answer. The same tutorials run inside the app on the **Learn** tab, and there is a PowerPoint deck of all three.

| Tutorial | Configuration | Tool it uses | Headline result |
|---|---|---|---|
| [Blended wing body airliner](blended-wing-body.md) | BWB, high-bypass turbofans | Constraint diagram, Layout / OML | 21 percent lighter than the conventional baseline, almost all from the CD0 factor |
| [Box-wing regional jet](box-wing.md) | Closed two-wing box | Constraint diagram, Editor overrides | 1.3 percent lighter at 1,800 nmi, 3.0 percent at 3,500 nmi; break-even at about 10 percent extra CD0 |
| [Tilt-prop air taxi](tilt-air-taxi.md) | Eight tilting propellers, electric | Vertical lift tab | 1,025 kg, 204 kW installed, set by hover |

**Download:** [avides-novel-configurations.pptx](../_static/downloads/avides-novel-configurations.pptx)

## How the three are built

Each project is a plain project file in `examples/tutorials/`. Open one with *Project, Open* or press *Start tutorial* on the Learn tab. Every number in the steps was read from the app (or `acd run`, `acd explain`, `acd vtol`, `acd oml`) at version 1.0.0.

```{admonition} Read this before you quote a number
:class: warning
The layout factors for the blended wing body and box wing are partly published (Torenbeek 2013 Table 5.2 and Fig. 6.1) and partly **placeholders**. The tutorials are about learning how to test such claims in the tool, not about proving that a configuration wins. The air taxi inputs are assumptions, not data for a real aircraft.
```

## Regenerating

`python3 tools/tutorials/build.py` rewrites the in-app steps (`crates/acd-ui/src/tab_learn/novel.rs`), these pages and the deck from `tools/tutorials/content.py`. The screenshots in `docs/_static/screenshots/tutorials/` are 1360 x 900 captures of the real app (dark theme) taken with `ACD_UI_PROJECT=<file> ACD_UI_SHOT=<dir> acd-ui` and `ACD_VTOL_FILE=<file>` for the vertical lift tab. Retake them when the UI changes.

```{toctree}
:hidden:

blended-wing-body
box-wing
tilt-air-taxi
```
