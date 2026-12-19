"""Single source for the three novel-configuration tutorials.

`build.py` turns this into the in-app steps (crates/acd-ui/src/tab_learn/novel.rs), the docs pages
(docs/tutorials/) and the PowerPoint deck. Every number below was read from `acd run`, `acd explain`,
`acd diff`, `acd vtol` and `acd oml` on the three projects in examples/tutorials/ (AVIDES 1.0.0).
Edit the text here, never the generated files.
"""

TUTORIALS = [
    {
        "id": "bwb",
        "const": "BWB_STEPS",
        "file": "examples/tutorials/bwb_airliner.toml",
        "page": "blended-wing-body",
        "title": "Blended wing body airliner",
        "short": "BWB airliner",
        "kind": "sizing",
        "blurb": "Size a BWB, compare it with a conventional airliner, find what the layout is really worth and what it breaks.",
        "novel": (
            "A blended wing body has no separate tube and wing: the centre body is part of the lifting surface. "
            "That removes wetted area (less zero-lift drag) but gives a short, wide, low-aspect-ratio planform "
            "(more induced drag), a trim-limited maximum lift, and a pressurised cabin that is not a circular tube."
        ),
        "why_tool": (
            "AVIDES treats a layout as a set of multipliers on a conventional baseline: CD0 x0.47, K1 x1.32, "
            "clean CLmax x0.90, takeoff and landing CLmax x0.85, empty weight x0.97. The drag factors are derived from "
            "Torenbeek (2013) Table 5.2; the CLmax and weight factors are labelled placeholders. So the "
            "constraint diagram, the weight buildup and the optimizer all work unchanged, and the question becomes "
            "'which of those factors is the answer sensitive to?'"
        ),
        "setup": [
            "Mission: 20,000 kg payload, 3,000 nmi at Mach 0.80 and 35,000 ft.",
            "Field: 2,200 m takeoff, 1,600 m landing, 130 kt approach stall.",
            "Weight model: Raymer jet transport statistical empty weight.",
            "The only line that makes it a BWB is layout = \"blended_wing_body\".",
        ],
        "steps": [
            {
                "title": "Open the project and read the answer",
                "tab": "overview",
                "do": "The project is already open (Start tutorial loaded it) on the Overview. Read the four headline tiles.",
                "why": "The layout is one line in the project file, so everything else is a normal transport sizing. "
                       "The solver finds the lightest aircraft that meets every constraint at once.",
                "expect": "Takeoff weight 65,704 kg, W/S 4,061 N/m2, T/W 0.253, wing area 158.7 m2, cruise L/D 22.3.",
                "img": "bwb-overview.png",
            },
            {
                "title": "Switch to a conventional layout to get a baseline",
                "tab": "diagram",
                "do": "In the left panel set Layout to Conventional and read the Overview again. Then set it back to Blended wing body.",
                "why": "A number means nothing alone. Changing only the layout, with the same payload, range and field "
                       "requirements, isolates what the configuration is worth. The layout never changes your inputs; "
                       "it only scales the baseline.",
                "expect": "Conventional: 83,245 kg, W/S 4,512 N/m2, T/W 0.325, fuel 20,489 kg. The BWB is 21.1 percent lighter "
                          "and burns 38 percent less fuel.",
                "img": "bwb-baseline-overview.png",
            },
            {
                "title": "See which requirements now drive the design",
                "tab": "diagram",
                "do": "On the Diagram tab find the design point, then open Explain this design under the plot.",
                "why": "Each curve is the thrust loading one requirement needs at each wing loading. The BWB's low CD0 makes "
                       "the climb and cruise curves cheap, so the field requirements take over. Wing loading is pinned by the "
                       "130 kt approach stall because the BWB's trimmed CLmax is lower (x0.90).",
                "expect": "Approach stall 130 kt and Takeoff 2200 m are ACTIVE; top of climb has 3 percent slack. In the "
                          "conventional case top of climb and stall were active.",
                "img": "bwb-diagram.png",
            },
            {
                "title": "Ask where to spend effort",
                "tab": "diagram",
                "do": "Read the ranked cards and the list headed What would move the design point.",
                "why": "These are finite differences on the real solver, not rules of thumb. For the BWB, 10 percent more "
                       "low-speed lift is worth about as much as 10 percent less drag, so the high-lift system is "
                       "a first-order design problem here.",
                "expect": "Relaxing the stall speed 10 percent saves 1,867 kg; cutting K1 10 percent saves 1,523 kg; cutting "
                          "CD0 10 percent saves 1,428 kg; raising clean CLmax 10 percent saves 1,193 kg.",
                "img": "bwb-levers.png",
            },
            {
                "title": "Find out where the 21 percent comes from",
                "tab": "editor",
                "do": "Open the Editor, expand Layout and lift system, then Advanced: override the layout factors. Tick the row for CD0 factor "
                      "and enter 1.0, then 0.85. Untick it to return to the built-in 0.47.",
                "why": "A configuration claim is only as good as its weakest factor. Here the whole benefit is the wetted-area "
                       "reduction. With the BWB's CD0 factor at 1.0 the aircraft is heavier than the conventional one, because "
                       "K1 and CLmax are worse.",
                "expect": "CD0 factor 1.0: 92,806 kg. 0.85: 83,312 kg, equal to the conventional 83,245 kg. 0.47: 65,704 kg. "
                          "The BWB only wins if its real CD0 is at least about 15 percent lower than a tube-and-wing.",
                "img": "bwb-editor-layout.png",
            },
            {
                "title": "Turn the sized design into a drawing",
                "tab": "layout",
                "do": "Open the Layout / OML tab. Read the three-view, the static margin bar and the CG envelope.",
                "why": "Sizing gives areas and masses; layout asks whether they fit. The OML builds the planform from the sizing "
                       "result and places the wing so the aft-CG static margin is 10 percent, then checks balance, fuel volume "
                       "and landing gear.",
                "expect": "Span 21.8 m, length 22.6 m, aspect ratio 3.0, static margin 10 percent at aft CG, wing tank 16.3 of 27.0 m3.",
                "img": "bwb-layout.png",
            },
            {
                "title": "Read the notes and the failed check",
                "tab": "layout",
                "do": "Scroll to the Landing gear card and read the nose-load rows and the line under the table. The same text is in the OML report notes.",
                "why": "A layout can look fine and still fail a check that the sizing never sees. The BWB's CG range is wide "
                       "(forward-CG static margin 38 percent) and the tricycle gear cannot keep the nose load under 20 percent at the "
                       "forward CG. The tool says this is infeasible and gives the cause, rather than hiding it.",
                "expect": "Nose load 32.5 percent at the forward CG against a 20 percent limit, marked infeasible. Fixes: narrow the "
                          "CG range, move payload and fuel, or change the gear arrangement.",
                "img": None,
                "excerpt": ("Landing gear (acd oml, examples/tutorials/bwb_airliner.toml)\n"
                            "Nose load 6.2 % (aft CG) to 32.5 % (fwd CG). Checks FAILED.\n"
                            "- Nose gear carries 33 % at the forward CG (over 20 %): main gear too far aft.\n"
                            "- Infeasible: the nose load at the forward CG cannot meet Raymer's 20 % limit with a tricycle gear\n"
                            "  (best 32.5 %): the 15 deg tipback angle at this strut height puts the main gear at least 0.73 m\n"
                            "  behind the aft CG. Narrow the CG range or choose another gear arrangement."),
            },
        ],
        "takeaways": [
            "A layout is a bundle of factors. Test each one: here CD0 is the whole story.",
            "The configuration moves which requirement binds, from climb to takeoff and stall.",
            "Sizing says 21 percent lighter; the layout tab says the gear does not work yet. Both are results.",
        ],
        "limits": [
            "The CLmax, structure and empty-weight factors are placeholders, not measured BWB data.",
            "Pressurised-cabin weight, outer-wing flutter and trim are not modelled.",
            "The BWB planform aspect ratio of 3.0 is the class default and is stubby.",
        ],
    },
    {
        "id": "box",
        "const": "BOX_STEPS",
        "file": "examples/tutorials/box_wing_regional.toml",
        "page": "box-wing",
        "title": "Box-wing regional jet",
        "short": "Box-wing jet",
        "kind": "sizing",
        "blurb": "Test a published induced-drag gain against the placeholder penalties that come with it.",
        "novel": (
            "A box wing joins a low front wing and a high rear wing with vertical tip fins. Prandtl showed that for a given "
            "span and lift this closed system has the least possible induced drag. Torenbeek (2013) Fig. 6.1 gives the "
            "ideal span-efficiency gain as 1.46 times the single wing. The penalty is extra wetted area and a heavier structure."
        ),
        "why_tool": (
            "The layout sets K1 x0.685 (that is 1/1.46, published) and adds CD0 x1.08, wing mass x1.10, fixed fraction x0.95 and "
            "landing CLmax x0.98 (placeholders). Because the published gain and the guessed penalties sit side by side, "
            "AVIDES lets you ask the honest question: how big can the penalty be before the box wing stops paying?"
        ),
        "setup": [
            "Mission: 9,500 kg payload, 1,800 nmi at Mach 0.78 and 35,000 ft, 30 minute reserve loiter.",
            "Field: 1,800 m takeoff, 1,400 m landing, 120 kt approach stall.",
            "Weight model: Raymer jet transport statistical empty weight.",
            "Layout: layout = \"box_wing\".",
        ],
        "steps": [
            {
                "title": "Open the project and read the answer",
                "tab": "overview",
                "do": "The project is already open (Start tutorial loaded it) on the Overview. Read the Overview tiles.",
                "why": "This is an ordinary transport sizing with one layout line changed, so you can compare it to the same "
                       "aircraft with a conventional layout.",
                "expect": "Takeoff weight 38,699 kg, W/S 3,845 N/m2, T/W 0.369, wing area 98.7 m2.",
                "img": "box-overview.png",
            },
            {
                "title": "Compare with the conventional layout",
                "tab": "diagram",
                "do": "In the left panel set Layout to Conventional, read the Overview, then set it back to Box wing.",
                "why": "Same payload, range and field lengths. The difference is the layout alone.",
                "expect": "Conventional 39,203 kg. The box wing is 504 kg (1.3 percent) lighter, burns 3.5 percent less fuel "
                          "(7,744 against 8,021 kg) and needs 2.2 percent less thrust, but its wing is 8.6 percent heavier.",
                "img": "box-baseline-overview.png",
            },
            {
                "title": "Understand why the gain is small",
                "tab": "diagram",
                "do": "On the Diagram tab open Explain this design and read What would move the design point.",
                "why": "Induced drag is a small part of this design: the stall limit sets wing loading and the thrust is set by "
                       "climb. Cutting K1 10 percent saves 570 kg, but cutting CD0 10 percent saves 2,251 kg and 10 percent more "
                       "CLmax saves 2,872 kg. A configuration that attacks induced drag attacks a minor lever.",
                "expect": "Approach stall 120 kt is the top-cost requirement (708 kg per percent). K1 ranks fourth among the levers.",
                "img": "box-diagram.png",
            },
            {
                "title": "Separate the published gain from the guesses",
                "tab": "editor",
                "do": "Open the Editor, expand Layout and lift system, then Advanced: override the layout factors. Tick the K1 factor row, "
                      "enter 1.0, read the Overview, then untick it.",
                "why": "With K1 back to the conventional value the aircraft keeps all the placeholder penalties and none of the "
                       "published benefit. The gap between that and the box wing is what the Prandtl gain is worth here.",
                "expect": "K1 factor 1.0: 41,475 kg. K1 factor 0.685: 38,699 kg. So the induced-drag gain is worth 2,776 kg and "
                          "the placeholder penalties cost back 2,272 kg of it.",
                "img": "box-editor-layout.png",
            },
            {
                "title": "Find the break-even penalty",
                "tab": "editor",
                "do": "Untick K1 factor, then tick CD0 factor and enter 1.10, then 1.12. Watch takeoff weight against the 39,203 kg baseline.",
                "why": "If the real extra wetted area costs more than about 2 percent more CD0 than the placeholder, the box wing "
                       "loses. That is the number a wind-tunnel or CFD campaign would need to beat.",
                "expect": "CD0 factor 1.10: 39,142 kg, about equal to the baseline. 1.12: 39,594 kg, worse. 1.15: 40,288 kg.",
                "img": "box-editor-layout.png",
            },
            {
                "title": "Check range, where induced drag matters more",
                "tab": "editor",
                "do": "Untick any overrides. In the Editor, Mission card, set the Cruise range to 6482 km (3,500 nmi) and compare the box wing "
                      "against Conventional again (Layout box in the left panel).",
                "why": "Induced drag falls in importance as the aircraft gets lighter relative to its wing, and rises with fuel "
                       "fraction. A longer mission carries more fuel for longer, so the same K1 gain should be worth more.",
                "expect": "3,500 nmi: box wing 67,405 kg against 69,504 kg, a 3.0 percent saving (it was 1.3 percent at 1,800 nmi).",
                "img": "box-editor-layout.png",
            },
            {
                "title": "Draw it and read the balance table",
                "tab": "layout",
                "do": "Open the Layout / OML tab and read the three-view and the CG envelope.",
                "why": "The layout tab builds the two staggered wings, the tip connectors (which replace the fin) and checks balance. "
                       "It is where a configuration idea meets geometry.",
                "expect": "Span 26.8 m (monoplane span x 0.90), gap/span 0.17 inside the 0.15 to 0.20 target. Tip connectors give "
                          "7.7 m2 against 4.1 m2 of fin needed. But the CG envelope is very wide: static margin 10 percent with full "
                          "fuel and 91 percent empty. That is a flag, not a finished design: the fuel tanks would have to be rearranged.",
                "img": "box-layout.png",
            },
        ],
        "takeaways": [
            "Pair a published benefit with its guessed penalty and test the break-even, not the headline.",
            "Check which lever the configuration pulls. Induced drag is a small lever on this mission.",
            "The gain grows with range: 1.3 percent at 1,800 nmi, 3.0 percent at 3,500 nmi.",
        ],
        "limits": [
            "K1 x0.685 is the theoretical optimum lift distribution; real box wings fall short of it.",
            "The CD0, structure and CLmax penalties are placeholders. Flutter and the rear-wing joint are not modelled.",
            "The CG travel in the layout is much too wide to fly; the automatic fuel placement is not box-wing aware.",
        ],
    },
    {
        "id": "taxi",
        "const": "TAXI_STEPS",
        "file": "examples/tutorials/tilt_air_taxi.toml",
        "page": "tilt-air-taxi",
        "title": "Tilt-prop air taxi",
        "short": "Tilt-prop air taxi",
        "kind": "vertical",
        "blurb": "Size a four-seat electric tilt-prop: hover sets the power, disk loading sets the weight.",
        "novel": (
            "A tilt-prop air taxi uses the same eight propellers to lift the aircraft in hover and to pull it through the air "
            "in cruise, while the wing carries the weight forward. It needs a lot of power to hover and little to cruise."
        ),
        "why_tool": (
            "Vertical lift is sized differently from a conventional aircraft: there is no thrust-to-weight against wing loading "
            "diagram. Instead the Vertical lift tab sizes the aircraft against disk loading (thrust per rotor disk area) using "
            "momentum theory, then closes the weight with a battery sized for the mission. The constraint is not a curve "
            "on W/S but a set of flight cases (hover, cruise), and the biggest one sets the installed power."
        ),
        "setup": [
            "Payload 400 kg (pilot and three passengers), 120 km range, 2 minutes of hover, 20 percent energy reserve.",
            "Eight tilting propellers of 0.95 m radius, 5 blades each, tip speed 190 m/s.",
            "Wing loading 1,500 N/m2, cruise at 75 m/s and 1,500 m. Battery 250 Wh/kg usable.",
            "Every input marked ASSUMED in the project file is a choice for this tutorial, not data for a real aircraft.",
        ],
        "steps": [
            {
                "title": "Open the project and read the answer",
                "tab": "vtol",
                "do": "The project is already open (Start tutorial loaded it) on the Vertical lift tab, sized. Read the five tiles.",
                "why": "The sizing iterates until the aircraft is heavy enough to carry its own battery for the mission, which is "
                       "why the result says it took 51 iterations to close.",
                "expect": "Gross mass 1,025 kg, installed power 204 kW, rotor radius 0.94 m, wing area 6.7 m2, cruise L/D 11.2.",
                "img": "taxi-vtol.png",
            },
            {
                "title": "See what sets the power",
                "tab": "vtol",
                "do": "Read the flight cases table: Hover OGE and Cruise 75 m/s, with installed power for each.",
                "why": "The motors must be large enough for the worst case. Hover out of ground effect needs 20.3 W per newton of "
                       "weight, cruise needs 7.9. So hover drives the installed power and the cruise motors run at 39 percent of "
                       "what is installed. That is the tilt-prop's central compromise.",
                "expect": "Hover 204 kW, cruise 79 kW. The case driving the power is Hover OGE.",
                "img": "taxi-vtol-power.png",
            },
            {
                "title": "Move the disk loading",
                "tab": "vtol",
                "do": "Set the Disk loading slider (left panel) to 900 N/m2, or drag the orange dot on the diagram, and watch the two plots and the gross mass.",
                "why": "Disk loading is the first choice in a VTOL design. Momentum theory says hover power per newton grows with "
                       "its square root: a smaller disk must push the air harder. A small disk is light and compact but costs "
                       "power, battery and noise.",
                "expect": "At 150 N/m2 gross mass is 939 kg and about 108 kW installed. At 450: 1,025 kg and 204 kW, rotor radius 0.94 m. "
                          "At 900: 1,125 kg and 317 kW, radius 0.70 m. Doubling the disk loading adds 55 percent power but only 10 percent mass. "
                          "The lightest point on the plot, 897 kg at 30 N/m2, needs about 293 m2 of rotor disk, which does not fit a four-seat aircraft.",
                "img": "taxi-vtol-dl900.png",
            },
            {
                "title": "Understand why mass moves so little",
                "tab": "vtol",
                "do": "Scroll down and read the Mass buildup and Power cases cards.",
                "why": "Payload does not depend on disk loading and structure only follows gross mass. Only the powerplant and the hover part of the "
                       "battery do, and the powerplant is only 52 kg here at 4 kW/kg. Cruise energy, which barely depends on disk loading, "
                       "is most of the battery. Power rises a lot; mass does not.",
                "expect": "At 450 N/m2: structure and systems 348 kg, powerplant 52 kg, battery 224 kg, payload 400 kg. At 900 N/m2 the powerplant is 81 kg and the battery 262 kg.",
                "img": "taxi-vtol-power.png",
            },
            {
                "title": "Check the assumed rotor efficiency",
                "tab": "vtol",
                "do": "Lower Figure of merit from 0.72 to 0.60 and watch the power and the mass. Then, in a terminal, run acd vtol "
                      "examples/tutorials/tilt_air_taxi.toml --bemt.",
                "why": "Figure of merit is the fraction of ideal hover power the rotor achieves. The sizing assumes it. The BEMT "
                       "(blade-element) check designs a real blade at the sized radius and reports what it would achieve.",
                "expect": "At 0.60 the installed power rises from 204 to 256 kW and the gross mass from 1,025 to 1,071 kg. BEMT reports a figure of "
                          "merit of 0.835 against the assumed 0.72, tip Mach 0.56 and 22 kW per rotor. Treat 0.835 as an optimistic "
                          "upper bound (an ideal blade); 0.72 is the conservative choice.",
                "img": "taxi-vtol.png",
            },
            {
                "title": "Look at the tilt conversion corridor",
                "tab": "vtol",
                "do": "From a terminal run acd vtol examples/tutorials/tilt_air_taxi.toml --corridor.",
                "why": "A tilt-prop has to get from hover to wing-borne flight without running out of power or stalling the wing. The "
                       "corridor is the band of tilt angles that can hold level flight at each speed. It is not yet a tab in the app.",
                "expect": "Wing-borne stall speed 43.5 m/s at CLmax 1.5. Minimum power falls from 181 kW in hover to a minimum of "
                          "about 57 kW near 36 m/s, then rises to 92 kW at 75 m/s.",
                "img": None,
                "excerpt": ("acd vtol examples/tutorials/tilt_air_taxi.toml --corridor\n"
                            "Tilt conversion corridor at 1025 kg: CLmax 1.50, wing-borne stall speed 43.5 m/s\n"
                            "speed m/s, min tilt deg, max tilt deg, best tilt deg, min power kW\n"
                            "0.0, 0.0, 0.0, 0.0, 181\n"
                            "36.0, 0.9, 11.0, 9.5, 57\n"
                            "54.0, 2.0, 90.0, 78.5, 67\n"
                            "75.0, 3.9, 90.0, 85.0, 92"),
            },
        ],
        "takeaways": [
            "Hover sets the installed power; cruise sets the battery. Look at both flight cases.",
            "Disk loading trades power and noise against size. Power moves a lot, mass moves little.",
            "The figure of merit is an assumption. Use the BEMT check before you trust it.",
        ],
        "limits": [
            "One-engine-out hover, noise, downwash, gust response and thermal limits are not part of this sizing.",
            "The tilt corridor and BEMT check run from the command line; the Vertical lift tab does not show them yet.",
            "Battery mass uses a fixed usable energy density and efficiency, with no cell-level model.",
        ],
    },
]
