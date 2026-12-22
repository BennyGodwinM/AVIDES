---
title: AVIDES user guide
---

# AVIDES

```{raw} html
<div class="acd-hero">
<p class="lead">Constraint analysis, sizing and multidisciplinary optimization of fixed-wing aircraft.
Free, open source, and built for Windows in Rust with a bundled OpenMDAO engine.</p>
</div>
```

:::{important}
AVIDES gives conceptual-design data and analysis, not certification compliance evidence.
:::

This is the user guide for **AVIDES** (Air Vehicle Integrated DEsign Synthesis), version {{ version }}. It explains
how to use the app, and it explains the engineering behind every number the app prints, with
page references into the textbooks the methods come from. It is written for aircraft designers
and students who know what a constraint diagram is, and also for people meeting one for the
first time.

```{raw} html
<p class="acd-logo-hero">
<img class="only-dark" src="_static/logo-pareto-dark.svg" alt="AVIDES logo: a Pareto front on a constraint diagram" width="180" height="180">
<img class="only-light" src="_static/logo-pareto-light.svg" alt="AVIDES logo: a Pareto front on a constraint diagram" width="180" height="180">
</p>
```

::::{grid} 1 1 2 2
:gutter: 3

:::{grid-item-card} Getting started
:link: getting-started/index
:link-type: doc

Install the app, run your first project in five minutes, and take a tour of the window.
:::

:::{grid-item-card} Workflow
:link: workflow/index
:link-type: doc

From a requirements sheet to a sized aircraft: choosing inputs, reading results, running the
optimizer, and writing the report.
:::

:::{grid-item-card} Theory
:link: theory/index
:link-type: doc

Every equation the app uses, derived or cited: the atmosphere, the master equation, takeoff and
landing, propulsion lapse, the mission, weights and optimization.
:::

:::{grid-item-card} Examples
:link: examples/index
:link-type: doc

Ten short recipes and five long worked projects: a fighter, a turboprop trainer, a tactical
airlifter, a long-endurance UAV and the layout of the fighter and the airlifter.
:::

:::{grid-item-card} Reference
:link: reference/index
:link-type: doc

The command line, the project file, the `[mdo]` table, every output file, units and error
messages.
:::

:::{grid-item-card} Status and roadmap
:link: development/status
:link-type: doc

What works today, what is partly done, and what is planned: more requirement libraries, component weights,
and verification of the layout and external-tool hooks.
:::
::::

## What the program does

1. You describe an aircraft *concept* in a TOML project file or with the sliders in the app: a
   drag polar, a propulsion type, a handful of weight parameters, a mission, and the constraints
   the aircraft must meet (takeoff distance, cruise speed, turn rate, ceiling, stall speed, and
   so on).
2. ACD draws the **constraint diagram**: for every constraint, the thrust-to-weight ratio (or
   power-to-weight for propeller aircraft) the aircraft needs at each wing loading.
3. It **sizes the aircraft** at every point of that diagram, coupling the mission fuel burn, the
   wing structure and the engine weight to the wing loading and thrust loading, and finds the
   point on the envelope with the **minimum takeoff weight** (or empty weight, fuel weight, wing
   area, or installed power).
4. The OpenMDAO engine then **optimizes** with exact derivatives, tells you which constraints are
   active and how much each one costs, ranks every input by how strongly it drives the answer, and
   traces Pareto fronts and parametric studies.
5. You get a **buildup report** as PDF, Excel and HTML plus JSON and CSV tables for
   your own tooling.
6. The `acd-oml` layout step turns the sized aircraft into wing, tails, fuselage, engines, gear and a
   balance check, and exports the outer mold line ({bdg-info}`partial`, see
   [Layout and OML](workflow/layout-and-oml.md)).

:::{note}
ACD is early software. The core constraint, mission and sizing models are complete and checked
against {cite:t}`mattingly2002`; the weight model is a transparent parametric placeholder that you
calibrate to your aircraft class. Pages describing features that are not built yet carry a
{bdg-warning}`planned` badge; they describe the intended behaviour, not shipped behaviour. The
[status page](development/status.md) lists everything.
:::

```{toctree}
:hidden:
:caption: Start here

getting-started/index
workflow/index
```

```{toctree}
:hidden:
:caption: Learn the theory

theory/index
```

```{toctree}
:hidden:
:caption: Examples

examples/index
tutorials/index
tutorials/videos
```

```{toctree}
:hidden:
:caption: About

about/index
```

```{toctree}
:hidden:
:caption: Reference

reference/index
external-tools/index
ios-cfd
analysis-tools
surrogate
military-requirements
ios-python
propeller
propeller-validation
airfoil
vlm
```

```{toctree}
:hidden:
:caption: Project

development/status
development/architecture
development/cloud-sync
ipad
apple-signing
research-brief
development/building-the-docs
design-system
development/contributing
downloads
bibliography
```
