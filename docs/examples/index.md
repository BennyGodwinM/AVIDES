# Examples

```{toctree}
:maxdepth: 2

short/index
learn
full/index
```

Two kinds of example:

**Short recipes** show one idea in one page: change one number, read one output. Each is a
five-minute exercise on the bundled fighter and uses real program output.

**Full projects** take an aircraft from a requirements sheet to a sized design with the optimizer's
analysis, trade studies and a discussion of what the numbers mean. There are five: a jet fighter, a turboprop trainer, a four-engine tactical airlifter, a
long-endurance propeller UAV, and the layout and outer mold line of the fighter and the airlifter.

**Real-aircraft starters** open from the start screen and the Project menu: `c172.toml` (Cessna 172S class) and
`f16.toml` (F-16A class), both requirements-only so the sized result can be compared with the published aircraft
(see {doc}`../about/benchmarks`); `bixler.toml` (Hobbyking Bixler 2 class, 1.5 m electric foam glider, wing area and
aerodynamics are labelled placeholders); and the Bell Boeing V-22 in the Vertical lift tab presets
(`examples-vtol/v22_osprey.toml`, published data with a hover calibration).

All example project files are in the `examples` folder of the release and the repository. Every
number printed in these pages was produced by running the programs; the guide is rebuilt from
fresh runs (`docs/tools/run_examples.py`).
