# Workflow

```{toctree}
:maxdepth: 1

from-requirements
choosing-inputs
reading-results
design-checks
structural-sizing
optimizing
explain-mdo
trades
reports
versions
cloud-sync
assistant
layout-and-oml
configuration-builder
calibration
uncertainty
stability
performance-charts
balance
solar
powertrain
multi-mission
aircraft-family
landing-gear
ir-signature
carrier
concepts
configuration-compare
decisions
qfd
supersonic
materials
aircraft-database
import
../requirements-library
presets
requirements-presets
program-cost
requirements-trades
technology-factors
engine-catalog
high-lift
```

The workflow below is the same whether you use the command line or the app. Each step links to a
page that goes deeper.

::::{grid} 1
:::{grid-item-card} 1. Write down the requirements
Takeoff and landing distances, stall or approach speed, cruise or dash speed and altitude,
sustained turn rate, climb rate or specific excess power, ceiling, range and payload. Decide
which are hard limits and which are goals. [From requirements to constraints](from-requirements.md).
:::
:::{grid-item-card} 2. Choose the model inputs
Drag polar, CLmax in each configuration, engine type and lapse model, weight parameters, mission
segments. Start from textbook values and a similar existing aircraft. [Choosing inputs](choosing-inputs.md).
:::
:::{grid-item-card} 3. Solve and read the diagram
Find the active constraint, the margin on the others, and the wing-loading ceiling.
[Reading the results](reading-results.md).
:::
:::{grid-item-card} 4. Trade and optimize
Re-run with the OpenMDAO engine for multipliers, sensitivities, Pareto fronts and parametric
studies. [Optimizing](optimizing.md).
:::
:::{grid-item-card} 5. Calibrate
Match the placeholder weight model to a reference aircraft so that the absolute numbers mean
something. [Calibration](calibration.md).
:::
:::{grid-item-card} Keep and compare versions
Snapshot a design, compare any two versions side by side, see which change caused what. [Versions](versions.md).
:::
:::{grid-item-card} 6. Save a preset
Project files are presets: copy, edit, share. [Presets](presets.md).
:::
:::{grid-item-card} 7. Report
Export the buildup report and the tables. [Reports](reports.md).
:::
:::{grid-item-card} 8. Lay it out
Turn the sized aircraft into wing, tails, fuselage, engines, gear and a balance check, and export the
shape. [Layout and OML](layout-and-oml.md).
:::
::::

:::{admonition} Iterate fast
:class: tip
A solve takes a few milliseconds. The best way to understand your design space is to move
sliders in the app (or edit the TOML and re-run) many times, and watch which line is the highest
at the design point. Designers call this *carpet-plotting*; the app makes it live.
:::
