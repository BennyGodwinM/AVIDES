# Novel configuration: tilt-prop air taxi

```{note}
This page is generated from `tools/tutorials/content.py`. The same steps run inside the app: open the **Learn** tab and press *Start tutorial* on "Novel configuration: tilt-prop air taxi" (the project opens for you). The project file is `examples/tutorials/tilt_air_taxi.toml`.
```

## What is novel about it

A tilt-prop air taxi uses the same eight propellers to lift the aircraft in hover and to pull it through the air in cruise, while the wing carries the weight forward. It needs a lot of power to hover and little to cruise.

## Why AVIDES handles it this way

Vertical lift is sized differently from a conventional aircraft: there is no thrust-to-weight against wing loading diagram. Instead the Vertical lift tab sizes the aircraft against disk loading (thrust per rotor disk area) using momentum theory, then closes the weight with a battery sized for the mission. The constraint is not a curve on W/S but a set of flight cases (hover, cruise), and the biggest one sets the installed power.

## The project

* Payload 400 kg (pilot and three passengers), 120 km range, 2 minutes of hover, 20 percent energy reserve.
* Eight tilting propellers of 0.95 m radius, 5 blades each, tip speed 190 m/s.
* Wing loading 1,500 N/m2, cruise at 75 m/s and 1,500 m. Battery 250 Wh/kg usable.
* Every input marked ASSUMED in the project file is a choice for this tutorial, not data for a real aircraft.

## Step by step

### Step 1. Open the project and read the answer

**Tab:** Vertical lift

**Do:** The project is already open (Start tutorial loaded it) on the Vertical lift tab, sized. Read the five tiles.

**Why:** The sizing iterates until the aircraft is heavy enough to carry its own battery for the mission, which is why the result says it took 51 iterations to close.

**You should see:** Gross mass 1,025 kg, installed power 204 kW, rotor radius 0.94 m, wing area 6.7 m2, cruise L/D 11.2. A box above the results also warns that tip speed and solidity are outside the ranges the sizing has been compared with, which is expected for these assumed values.

:::{figure} /_static/screenshots/tutorials/taxi-vtol.png
:alt: Open the project and read the answer
:class: screenshot

Step 1: Open the project and read the answer.
:::

### Step 2. See what sets the power

**Tab:** Vertical lift

**Do:** Read the flight cases table: Hover OGE and Cruise 75 m/s, with installed power for each.

**Why:** The motors must be large enough for the worst case. Hover out of ground effect needs 20.3 W per newton of weight, cruise needs 7.9. So hover drives the installed power and the cruise motors run at 39 percent of what is installed. That is the tilt-prop's central compromise.

**You should see:** Hover 204 kW, cruise 79 kW. The case driving the power is Hover OGE.

:::{figure} /_static/screenshots/tutorials/taxi-vtol-power.png
:alt: See what sets the power
:class: screenshot

Step 2: See what sets the power.
:::

### Step 3. Move the disk loading

**Tab:** Vertical lift

**Do:** Set the Disk loading slider (left panel) to 900 N/m2, or drag the orange dot on the diagram, and watch the two plots and the gross mass.

**Why:** Disk loading is the first choice in a VTOL design. Momentum theory says hover power per newton grows with its square root: a smaller disk must push the air harder. A small disk is light and compact but costs power, battery and noise.

**You should see:** At 150 N/m2 gross mass is 939 kg and about 108 kW installed. At 450: 1,025 kg and 204 kW, rotor radius 0.94 m. At 900: 1,125 kg and 317 kW, radius 0.70 m. Doubling the disk loading adds 55 percent power but only 10 percent mass. The lightest point on the plot, 897 kg at 30 N/m2, needs about 293 m2 of rotor disk, which does not fit a four-seat aircraft.

:::{figure} /_static/screenshots/tutorials/taxi-vtol-dl900.png
:alt: Move the disk loading
:class: screenshot

Step 3: Move the disk loading.
:::

### Step 4. Understand why mass moves so little

**Tab:** Vertical lift

**Do:** Scroll down and read the Mass buildup and Power cases cards.

**Why:** Payload does not depend on disk loading and structure only follows gross mass. Only the powerplant and the hover part of the battery do, and the powerplant is only 52 kg here at 4 kW/kg. Cruise energy, which barely depends on disk loading, is most of the battery. Power rises a lot; mass does not.

**You should see:** At 450 N/m2: structure and systems 348 kg, powerplant 52 kg, battery 224 kg, payload 400 kg. At 900 N/m2 the powerplant is 81 kg and the battery 262 kg.

:::{figure} /_static/screenshots/tutorials/taxi-vtol-power.png
:alt: Understand why mass moves so little
:class: screenshot

Step 4: Understand why mass moves so little.
:::

### Step 5. Check the assumed rotor efficiency

**Tab:** Vertical lift

**Do:** Lower Figure of merit from 0.72 to 0.60 and watch the power and the mass. Then, in a terminal, run acd vtol examples/tutorials/tilt_air_taxi.toml --bemt.

**Why:** Figure of merit is the fraction of ideal hover power the rotor achieves. The sizing assumes it. The BEMT (blade-element) check designs a real blade at the sized radius and reports what it would achieve.

**You should see:** At 0.60 the installed power rises from 204 to 256 kW and the gross mass from 1,025 to 1,071 kg. BEMT reports a figure of merit of 0.835 against the assumed 0.72, tip Mach 0.56 and 22 kW per rotor. Treat 0.835 as an optimistic upper bound (an ideal blade); 0.72 is the conservative choice.

:::{figure} /_static/screenshots/tutorials/taxi-vtol.png
:alt: Check the assumed rotor efficiency
:class: screenshot

Step 5: Check the assumed rotor efficiency.
:::

### Step 6. Look at the tilt conversion corridor

**Tab:** Vertical lift

**Do:** From a terminal run acd vtol examples/tutorials/tilt_air_taxi.toml --corridor.

**Why:** A tilt-prop has to get from hover to wing-borne flight without running out of power or stalling the wing. The corridor is the band of tilt angles that can hold level flight at each speed. It is not yet a tab in the app.

**You should see:** Wing-borne stall speed 43.5 m/s at CLmax 1.5. Minimum power falls from 181 kW in hover to a minimum of about 57 kW near 36 m/s, then rises to 92 kW at 75 m/s.

```text
acd vtol examples/tutorials/tilt_air_taxi.toml --corridor
Tilt conversion corridor at 1025 kg: CLmax 1.50, wing-borne stall speed 43.5 m/s
speed m/s, min tilt deg, max tilt deg, best tilt deg, min power kW
0.0, 0.0, 0.0, 0.0, 181
36.0, 0.9, 11.0, 9.5, 57
54.0, 2.0, 90.0, 78.5, 67
75.0, 3.9, 90.0, 85.0, 92
```

## What to take away

* Hover sets the installed power; cruise sets the battery. Look at both flight cases.
* Disk loading trades power and noise against size. Power moves a lot, mass moves little.
* The figure of merit is an assumption. Use the BEMT check before you trust it.

## What to distrust

* One-engine-out hover, noise, downwash, gust response and thermal limits are not part of this sizing.
* The tilt corridor and BEMT check run from the command line; the Vertical lift tab does not show them yet.
* Battery mass uses a fixed usable energy density and efficiency, with no cell-level model.
