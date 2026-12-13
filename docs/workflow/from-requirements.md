# From requirements to constraints

A requirements sheet becomes a list of `[[constraints]]` tables. This page maps the usual
requirement wording onto the constraint types ACD provides, and tells you which weight fraction β
to use.

## Mapping table

| Requirement says | Constraint `type` | Key fields | Limits |
|---|---|---|---|
| Takeoff ground roll or field length | `takeoff_roll` | `altitude`, `distance`, `mu`, `liftoff_speed_factor`, `rotation_time` | Minimum T/W (or P/W) |
| Landing ground roll | `landing_roll` | `altitude`, `distance`, `decel_g`, `touchdown_speed_factor` | Maximum W/S |
| Stall speed, approach speed | `stall` | `altitude`, `speed` | Maximum W/S |
| Cruise or dash speed and altitude | `cruise` | `altitude`, `mach` or `speed` | Minimum T/W |
| Sustained turn rate or load factor | `turn` | `altitude`, `mach` or `speed`, `n` | Minimum T/W |
| Rate of climb at a speed | `climb` | `altitude`, `mach` or `speed`, `rate` | Minimum T/W |
| Service or absolute ceiling | `climb` with a small `rate` at ceiling altitude | `rate = "100 ft/min"` is the usual service-ceiling definition | Minimum T/W |
| Specific excess power, acceleration | `specific_excess_power` | `altitude`, `mach` or `speed`, `n`, `ps` | Minimum T/W |

Every constraint also takes `beta` (weight fraction, default 1) and `cdr` (extra drag
coefficient). Give either `mach` or `speed` for flight-condition constraints; if both are given,
`mach` wins.

## Choosing β

The weight at the flight condition, as a fraction of takeoff weight, is a judgement the
requirement usually specifies ("at 50 % fuel", "at combat weight"). Typical values:

| Condition | β | Reasoning |
|---|---|---|
| Takeoff, initial climb | 1.00 | Full weight |
| Maximum-speed or sustained-turn point after some fuel burn | 0.85 to 0.95 | Mid-mission or combat weight |
| Cruise (start of cruise) | 0.90 to 0.98 | After takeoff and climb fuel |
| Ceiling | 0.70 to 0.90 | Usually specified at a stated fuel state |
| Landing | 0.65 to 0.85 | Fuel reserves only, but maybe landing with unexpended stores |
| Stall in clean configuration | 0.80 to 1.00 | Requirement-dependent |

Mission-based β values are in {cite:t}`mattingly2002` (Chapter 2) and in {cite:t}`raymer2018` (Section 3.4 for mission weight fractions; Chapter 5 for thrust-to-weight and wing loading) and {cite:t}`nicolai2010` (Chapters 5 and 6);
for military aircraft the mission definitions of {cite:p}`milstd3013` fix the fuel states.

:::{warning}
A constraint with an optimistic β is the most common reason a design "closes" on paper and fails
later. Set β conservatively, and use the [sensitivity table](optimizing.md) to see how much each
β is worth: `constraints.N.beta` appears in the optimizer's elasticity list.
:::

## Wing-loading and thrust-loading constraints together

Thrust constraints give a **floor** on T/W that depends on W/S. Stall and landing give a **ceiling**
on W/S. The feasible region is above the envelope and to the left of the ceiling. If the envelope
at the ceiling is higher than the aircraft can plausibly deliver, relax a constraint, add lift
(higher CLmax), or add thrust.

## An example mapping: tactical airlifter

> *Takeoff 4,500 ft on a semi-prepared field; land in 2,500 ft; cruise Mach 0.72 at 30,000 ft;
> climb 2,500 ft/min at 180 kt at sea level; ceiling 35,000 ft with 300 ft/min residual; 2 g
> turn at 250 kt and 10,000 ft.*

```toml
[[constraints]]
name = "Takeoff 4500 ft"
type = "takeoff_roll"
altitude = "0 ft"
distance = "4500 ft"
mu = 0.05                   # rolling friction on a semi-prepared surface

[[constraints]]
name = "Landing 2500 ft"
type = "landing_roll"
altitude = "0 ft"
distance = "2500 ft"
beta = 0.80                 # fuel burned, cargo on board
decel_g = 0.35

[[constraints]]
name = "Cruise M0.72 at 30k"
type = "cruise"
altitude = "30000 ft"
mach = 0.72
beta = 0.95
```

The full project is in the [airlifter example](../examples/full/airlifter.md).

## Military and commercial requirements

:::{admonition} Class presets and requirement sets today, full requirement libraries planned
**Aircraft-class presets** (`acd classes`, `acd new`, **New from class** in the app) give each class a starting set of
constraint cases, mission and values; see [Aircraft-class presets](../requirements-library.md). Many of those numbers are
placeholders. **Requirement sets** add the MIL-STD-3013 definitions and the FAR 23 and FAR 25 climb cases to a project
(`acd new --requirements`, the Editor's **Requirements sets** menu), and the **Requirements** tab shows each
requirement with its source paragraph and page: see [Requirement sets and the Requirements tab](requirements-presets.md).
Full military performance and flying-qualities libraries (for example the cases of {cite:p}`roskam7`, flying
qualities per {cite:p}`milstd1797`, mission definitions per {cite:p}`milstd3013`) and the commercial FAR/CS 23 and 25 sets
({cite:p}`far23`, {cite:p}`far25`, {cite:p}`cs25`) are {bdg-warning}`planned`. Until then, take the numeric requirements from the
relevant specification. See the [roadmap](../development/status.md).
:::
