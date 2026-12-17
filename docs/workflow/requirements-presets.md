# Requirement sets and the Requirements tab

Three ready-made requirement sets add the standard case definitions to a project, and the
**Requirements** tab shows where each requirement of the library comes from. Both work on the same
library as [Aircraft-class presets](../requirements-library.md) and the
[military requirements](../military-requirements.md) page.

## Adding a set

In the command line, `acd new` takes a class and optionally a requirements set:

```console
$ acd new --class fighter --requirements mil3013 --out fighter.toml
$ acd new --class transport --requirements far25 --engines 4 --out airliner.toml
$ acd new --class light --requirements far23 --turbine --out turboprop.toml
$ acd new --class light --requirements far23 --twin --out twin.toml
```

| `--requirements` | What it does | Options |
|---|---|---|
| `mil3013` | Replaces the class's takeoff, landing, ceiling, maximum-speed and sustained-turn cases with the MIL-STD-3013 definitions (50 ft obstacle, 1.10 Vs liftoff, braking friction, rate of climb at the ceilings, Ps margin at maximum speed). Your distances, altitudes and Mach numbers are kept. Cases with no counterpart stay | |
| `far25` | Adds the FAR 25 climb cases: second segment (25.121(b)), en route (25.121(c)), approach climb (25.121(d)) and landing climb (25.119), with the gradients for the engine count | `--engines 2` to `4` (default 2) |
| `far23` | Adds the legacy FAR 23 cases: 23.65 climb 1:12 with takeoff flaps and 23.77 balked landing 1:30 | `--turbine` adds the 4 percent and zero-gradient cases at 5,000 ft and 81 F; `--twin` adds the FAR 23.67 one-engine-out climb ($\dot h = 0.027\,V_{so}^2$) |

Existing constraints are kept; a case with the same name is replaced. If the set leaves no feasible
design (for MIL-STD-3013 the message says which takeoff distance would first work; for the FAR sets it
says to relax a requirement or widen the sweep), the project is still written and the message is printed as a warning. The climb cases are `climb_gradient` constraints; see
[FAR and CS climb and balanced field](../theory/far-constraints.md) for the equations.

In the app, open the **Editor** tab, **Constraints** card, and press **Requirements sets**:

:::{figure} /_static/screenshots/ui-editor-constraints.png
:alt: The Editor's Constraints card with the Add constraint and Requirements sets buttons, and the Program cost section below
:class: screenshot
:name: fig-editor-constraints

The **Constraints** card of the Editor. **Requirements sets** sits beside **+ Add constraint**; the
**Program cost** section is the last card.
:::

The menu lists one MIL-STD-3013 class per entry (replacing matching cases, keeping your magnitudes),
three **FAR 23** buttons (piston, twin piston, turbine) and three **FAR 25** buttons (2, 3 or 4 engines).
The result, including any "no feasible design" warning, appears under the menu in amber, and the
edit goes through the normal undo history.

## The Requirements tab

The **Requirements** tab, third from the left, browses the bundled library. It never changes the project.

:::{figure} /_static/screenshots/ui-requirements.png
:alt: The Requirements tab for the fighter class with the total takeoff distance requirement
:class: screenshot
:name: fig-requirements-tab

The **Requirements** tab for the fighter / attack class.
:::

Pick a **Class** and one of four views:

**Requirements**
: Each requirement with its wording, its values (a value the specification leaves to the program is marked
  *program-defined*), and a **basis** tag: *spec* (a specification states it), *book*, *derived* or
  *program-defined*. Below the values:
  *Maps to* says which constraint of the sizing model implements it (the takeoff roll with an obstacle, the landing roll,
  specific excess power for ceilings and top speed, the turn, a climb gradient, the balanced field length), or says that
  it is not a constraint (mission and fuel rules) or is not modelled yet (catapult end speed). A line
  tells you whether the **open project already has** such a constraint (green, with its name) or does
  not (amber, with a pointer to **Editor, Requirements sets**). **Source** expands to the paragraph, the page and the quoted
  text; **Definitions followed** lists the definitions the requirement uses.

**Definitions**
: The definitions the requirements follow, such as the takeoff weight, atmosphere and obstacle rules a distance is measured with.

**Mission profiles**
: The MIL-STD-3013 Appendix B mission profiles that apply to the chosen class. Each card gives the profile's summary, a
  collapsible list of its segments (warm-up and takeoff, climb, cruise, loiter, combat, reserves and so on, with their
  values and notes) and the figure it was transcribed from.

**Program cases**
: Builds the specification's cases from your numbers. Switch on a case (takeoff over the 50 ft obstacle, landing
  ground roll, service, cruise or combat ceiling, maximum speed, sustained turn), enter its magnitudes and press
  **Add cases to the project**. The definitions (obstacle height, liftoff speed, rates of climb, braking friction) come
  from MIL-STD-3013; the project's existing takeoff and landing-roll cases are replaced by the program's (so there is one of each), a case with the same name is replaced, and the rest of the project is kept. The change is stored
  as an automatic version first, so it can be undone from the Versions tab.

**Typical values**
: Textbook typical values for the class, with their source.

**Sources**
: The documents the library was read from.

The **Filter** box narrows the list. The tab is a reading aid: to put a requirement into the project, add
the matching constraint or use **Requirements sets** as above.

:::{admonition} Compliance and traceability in reports
:class: note
A requirements traceability section in the PDF, HTML and Excel reports, and a compliance matrix that checks
requirements against the solved design, are under review and not part of this release; this guide describes only
what the program does today.
:::
