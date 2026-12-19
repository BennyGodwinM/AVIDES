# Novel configuration: box-wing regional jet

```{note}
This page is generated from `tools/tutorials/content.py`. The same steps run inside the app: open the **Learn** tab and press *Start tutorial* on "Novel configuration: box-wing regional jet" (the project opens for you). The project file is `examples/tutorials/box_wing_regional.toml`.
```

## What is novel about it

A box wing joins a low front wing and a high rear wing with vertical tip fins. Prandtl showed that for a given span and lift this closed system has the least possible induced drag. Torenbeek (2013) Fig. 6.1 gives the ideal span-efficiency gain as 1.46 times the single wing. The penalty is extra wetted area and a heavier structure.

## Why AVIDES handles it this way

The layout sets K1 x0.685 (that is 1/1.46, published) and adds CD0 x1.08, wing mass x1.10, fixed fraction x0.95 and landing CLmax x0.98 (placeholders). Because the published gain and the guessed penalties sit side by side, AVIDES lets you ask the honest question: how big can the penalty be before the box wing stops paying?

## The project

* Mission: 9,500 kg payload, 1,800 nmi at Mach 0.78 and 35,000 ft, 30 minute reserve loiter.
* Field: 1,800 m takeoff, 1,400 m landing, 120 kt approach stall.
* Weight model: Raymer jet transport statistical empty weight.
* Layout: layout = "box_wing".

## Step by step

### Step 1. Open the project and read the answer

**Tab:** Overview

**Do:** The project is already open (Start tutorial loaded it) on the Overview. Read the Overview tiles.

**Why:** This is an ordinary transport sizing with one layout line changed, so you can compare it to the same aircraft with a conventional layout.

**You should see:** Takeoff weight 38,699 kg, W/S 3,845 N/m2, T/W 0.369, wing area 98.7 m2.

:::{figure} /_static/screenshots/tutorials/box-overview.png
:alt: Open the project and read the answer
:class: screenshot

Step 1: Open the project and read the answer.
:::

### Step 2. Compare with the conventional layout

**Tab:** Diagram

**Do:** In the left panel set Layout to Conventional, read the Overview, then set it back to Box wing.

**Why:** Same payload, range and field lengths. The difference is the layout alone.

**You should see:** Conventional 39,203 kg. The box wing is 504 kg (1.3 percent) lighter, burns 3.5 percent less fuel (7,744 against 8,021 kg) and needs 2.2 percent less thrust, but its wing is 8.6 percent heavier.

:::{figure} /_static/screenshots/tutorials/box-baseline-overview.png
:alt: Compare with the conventional layout
:class: screenshot

Step 2: Compare with the conventional layout.
:::

### Step 3. Understand why the gain is small

**Tab:** Diagram

**Do:** On the Diagram tab open Explain this design and read What would move the design point.

**Why:** Induced drag is a small part of this design: the stall limit sets wing loading and the thrust is set by climb. Cutting K1 10 percent saves 570 kg, but cutting CD0 10 percent saves 2,251 kg and 10 percent more CLmax saves 2,872 kg. A configuration that attacks induced drag attacks a minor lever.

**You should see:** Approach stall 120 kt is the top-cost requirement (708 kg per percent). K1 ranks fourth among the levers.

:::{figure} /_static/screenshots/tutorials/box-diagram.png
:alt: Understand why the gain is small
:class: screenshot

Step 3: Understand why the gain is small.
:::

### Step 4. Separate the published gain from the guesses

**Tab:** Editor

**Do:** Open the Editor, expand Layout and lift system, then Advanced: override the layout factors. Tick the K1 factor row, enter 1.0, read the Overview, then untick it.

**Why:** With K1 back to the conventional value the aircraft keeps all the placeholder penalties and none of the published benefit. The gap between that and the box wing is what the Prandtl gain is worth here.

**You should see:** K1 factor 1.0: 41,475 kg. K1 factor 0.685: 38,699 kg. So the induced-drag gain is worth 2,776 kg and the placeholder penalties cost back 2,272 kg of it.

:::{figure} /_static/screenshots/tutorials/box-editor-layout.png
:alt: Separate the published gain from the guesses
:class: screenshot

Step 4: Separate the published gain from the guesses.
:::

### Step 5. Find the break-even penalty

**Tab:** Editor

**Do:** Untick K1 factor, then tick CD0 factor and enter 1.10, then 1.12. Watch takeoff weight against the 39,203 kg baseline.

**Why:** If the real extra wetted area costs more than about 2 percent more CD0 than the placeholder, the box wing loses. That is the number a wind-tunnel or CFD campaign would need to beat.

**You should see:** CD0 factor 1.10: 39,142 kg, about equal to the baseline. 1.12: 39,594 kg, worse. 1.15: 40,288 kg.

:::{figure} /_static/screenshots/tutorials/box-editor-layout.png
:alt: Find the break-even penalty
:class: screenshot

Step 5: Find the break-even penalty.
:::

### Step 6. Check range, where induced drag matters more

**Tab:** Editor

**Do:** Untick any overrides. In the Editor, Mission card, set the Cruise range to 6482 km (3,500 nmi) and compare the box wing against Conventional again (Layout box in the left panel).

**Why:** Induced drag falls in importance as the aircraft gets lighter relative to its wing, and rises with fuel fraction. A longer mission carries more fuel for longer, so the same K1 gain should be worth more.

**You should see:** 3,500 nmi: box wing 67,405 kg against 69,504 kg, a 3.0 percent saving (it was 1.3 percent at 1,800 nmi).

:::{figure} /_static/screenshots/tutorials/box-editor-layout.png
:alt: Check range, where induced drag matters more
:class: screenshot

Step 6: Check range, where induced drag matters more.
:::

### Step 7. Draw it and read the balance table

**Tab:** Layout / OML

**Do:** Open the Layout / OML tab and read the three-view and the CG envelope.

**Why:** The layout tab builds the two staggered wings, the tip connectors (which replace the fin) and checks balance. It is where a configuration idea meets geometry.

**You should see:** Span 26.8 m (monoplane span x 0.90), gap/span 0.17 inside the 0.15 to 0.20 target. Tip connectors give 7.7 m2 against 4.1 m2 of fin needed. But the CG envelope is very wide: static margin 10 percent with full fuel and 91 percent empty. That is a flag, not a finished design: the fuel tanks would have to be rearranged.

:::{figure} /_static/screenshots/tutorials/box-layout.png
:alt: Draw it and read the balance table
:class: screenshot

Step 7: Draw it and read the balance table.
:::

## What to take away

* Pair a published benefit with its guessed penalty and test the break-even, not the headline.
* Check which lever the configuration pulls. Induced drag is a small lever on this mission.
* The gain grows with range: 1.3 percent at 1,800 nmi, 3.0 percent at 3,500 nmi.

## What to distrust

* K1 x0.685 is the theoretical optimum lift distribution; real box wings fall short of it.
* The CD0, structure and CLmax penalties are placeholders. Flutter and the rear-wing joint are not modelled.
* The CG travel in the layout is much too wide to fly; the automatic fuel placement is not box-wing aware.
