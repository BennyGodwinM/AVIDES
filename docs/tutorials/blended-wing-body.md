# Novel configuration: blended wing body airliner

```{note}
This page is generated from `tools/tutorials/content.py`. The same steps run inside the app: open the **Learn** tab and press *Start tutorial* on "Novel configuration: blended wing body airliner" (the project opens for you). The project file is `examples/tutorials/bwb_airliner.toml`.
```

## What is novel about it

A blended wing body has no separate tube and wing: the centre body is part of the lifting surface. That removes wetted area (less zero-lift drag) but gives a short, wide, low-aspect-ratio planform (more induced drag), a trim-limited maximum lift, and a pressurised cabin that is not a circular tube.

## Why AVIDES handles it this way

AVIDES treats a layout as a set of multipliers on a conventional baseline: CD0 x0.47, K1 x1.32, clean CLmax x0.90, takeoff and landing CLmax x0.85, empty weight x0.97. The drag factors are derived from Torenbeek (2013) Table 5.2; the CLmax and weight factors are labelled placeholders. So the constraint diagram, the weight buildup and the optimizer all work unchanged, and the question becomes 'which of those factors is the answer sensitive to?'

## The project

* Mission: 20,000 kg payload, 3,000 nmi at Mach 0.80 and 35,000 ft.
* Field: 2,200 m takeoff, 1,600 m landing, 130 kt approach stall.
* Weight model: Raymer jet transport statistical empty weight.
* The only line that makes it a BWB is layout = "blended_wing_body".

## Step by step

### Step 1. Open the project and read the answer

**Tab:** Overview

**Do:** The project is already open (Start tutorial loaded it) on the Overview. Read the four headline tiles.

**Why:** The layout is one line in the project file, so everything else is a normal transport sizing. The solver finds the lightest aircraft that meets every constraint at once.

**You should see:** Takeoff weight 65,704 kg, W/S 4,061 N/m2, T/W 0.253, wing area 158.7 m2, cruise L/D 22.3.

:::{figure} /_static/screenshots/tutorials/bwb-overview.png
:alt: Open the project and read the answer
:class: screenshot

Step 1: Open the project and read the answer.
:::

### Step 2. Switch to a conventional layout to get a baseline

**Tab:** Diagram

**Do:** In the left panel set Layout to Conventional and read the Overview again. Then set it back to Blended wing body.

**Why:** A number means nothing alone. Changing only the layout, with the same payload, range and field requirements, isolates what the configuration is worth. The layout never changes your inputs; it only scales the baseline.

**You should see:** Conventional: 83,245 kg, W/S 4,512 N/m2, T/W 0.325, fuel 20,489 kg. The BWB is 21.1 percent lighter and burns 38 percent less fuel.

:::{figure} /_static/screenshots/tutorials/bwb-baseline-overview.png
:alt: Switch to a conventional layout to get a baseline
:class: screenshot

Step 2: Switch to a conventional layout to get a baseline.
:::

### Step 3. See which requirements now drive the design

**Tab:** Diagram

**Do:** On the Diagram tab find the design point, then open Explain this design under the plot.

**Why:** Each curve is the thrust loading one requirement needs at each wing loading. The BWB's low CD0 makes the climb and cruise curves cheap, so the field requirements take over. Wing loading is pinned by the 130 kt approach stall because the BWB's trimmed CLmax is lower (x0.90).

**You should see:** Approach stall 130 kt and Takeoff 2200 m are ACTIVE; top of climb has 3 percent slack. In the conventional case top of climb and stall were active.

:::{figure} /_static/screenshots/tutorials/bwb-diagram.png
:alt: See which requirements now drive the design
:class: screenshot

Step 3: See which requirements now drive the design.
:::

### Step 4. Ask where to spend effort

**Tab:** Diagram

**Do:** Read the ranked cards and the list headed What would move the design point.

**Why:** These are finite differences on the real solver, not rules of thumb. For the BWB, 10 percent more low-speed lift is worth about as much as 10 percent less drag, so the high-lift system is a first-order design problem here.

**You should see:** Relaxing the stall speed 10 percent saves 1,867 kg; cutting K1 10 percent saves 1,523 kg; cutting CD0 10 percent saves 1,428 kg; raising clean CLmax 10 percent saves 1,193 kg.

:::{figure} /_static/screenshots/tutorials/bwb-levers.png
:alt: Ask where to spend effort
:class: screenshot

Step 4: Ask where to spend effort.
:::

### Step 5. Find out where the 21 percent comes from

**Tab:** Editor

**Do:** Open the Editor, expand Layout and lift system, then Advanced: override the layout factors. Tick the row for CD0 factor and enter 1.0, then 0.85. Untick it to return to the built-in 0.47.

**Why:** A configuration claim is only as good as its weakest factor. Here the whole benefit is the wetted-area reduction. With the BWB's CD0 factor at 1.0 the aircraft is heavier than the conventional one, because K1 and CLmax are worse.

**You should see:** CD0 factor 1.0: 92,806 kg. 0.85: 83,312 kg, equal to the conventional 83,245 kg. 0.47: 65,704 kg. The BWB only wins if its real CD0 is at least about 15 percent lower than a tube-and-wing.

:::{figure} /_static/screenshots/tutorials/bwb-editor-layout.png
:alt: Find out where the 21 percent comes from
:class: screenshot

Step 5: Find out where the 21 percent comes from.
:::

### Step 6. Turn the sized design into a drawing

**Tab:** Layout / OML

**Do:** Open the Layout / OML tab. Read the three-view, the static margin bar and the CG envelope.

**Why:** Sizing gives areas and masses; layout asks whether they fit. The OML builds the planform from the sizing result and places the wing so the aft-CG static margin is 10 percent, then checks balance, fuel volume and landing gear.

**You should see:** Span 21.8 m, length 22.6 m, aspect ratio 3.0, static margin 10 percent at aft CG, wing tank 16.3 of 27.0 m3.

:::{figure} /_static/screenshots/tutorials/bwb-layout.png
:alt: Turn the sized design into a drawing
:class: screenshot

Step 6: Turn the sized design into a drawing.
:::

### Step 7. Read the notes and the failed check

**Tab:** Layout / OML

**Do:** Scroll to the Landing gear card and read the nose-load rows and the line under the table. The same text is in the OML report notes.

**Why:** A layout can look fine and still fail a check that the sizing never sees. The BWB's CG range is wide (forward-CG static margin 38 percent) and the tricycle gear cannot keep the nose load under 20 percent at the forward CG. The tool says this is infeasible and gives the cause, rather than hiding it.

**You should see:** Nose load 32.5 percent at the forward CG against a 20 percent limit, marked infeasible. Fixes: narrow the CG range, move payload and fuel, or change the gear arrangement.

```text
Landing gear (acd oml, examples/tutorials/bwb_airliner.toml)
Nose load 6.2 % (aft CG) to 32.5 % (fwd CG). Checks FAILED.
- Nose gear carries 33 % at the forward CG (over 20 %): main gear too far aft.
- Infeasible: the nose load at the forward CG cannot meet Raymer's 20 % limit with a tricycle gear
  (best 32.5 %): the 15 deg tipback angle at this strut height puts the main gear at least 0.73 m
  behind the aft CG. Narrow the CG range or choose another gear arrangement.
```

## What to take away

* A layout is a bundle of factors. Test each one: here CD0 is the whole story.
* The configuration moves which requirement binds, from climb to takeoff and stall.
* Sizing says 21 percent lighter; the layout tab says the gear does not work yet. Both are results.

## What to distrust

* The CLmax, structure and empty-weight factors are placeholders, not measured BWB data.
* Pressurised-cabin weight, outer-wing flutter and trim are not modelled.
* The BWB planform aspect ratio of 3.0 is the class default and is stubby.
