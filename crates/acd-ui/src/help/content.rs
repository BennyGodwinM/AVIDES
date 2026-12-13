//! Static help content. Every number or citation here comes from the repository docs or code
//! comments (docs/*.md, doc comments in acd-core). Items the repo marks PLACEHOLDER are said to be so.

pub struct Topic {
    pub key: &'static str,
    pub title: &'static str,
    /// One sentence, shown on hover.
    pub summary: &'static str,
    /// Plain-text/unicode equation(s), one per line. May be empty.
    pub equation: &'static str,
    /// Symbol meanings for the equation.
    pub symbols: &'static [(&'static str, &'static str)],
    pub typical: &'static str,
    pub effect: &'static str,
    pub pitfalls: &'static str,
    pub source: &'static str,
    pub related: &'static [&'static str],
    /// File name inside the repo docs folder, or empty.
    pub doc: &'static str,
}

const E: Topic = Topic {
    key: "",
    title: "",
    summary: "",
    equation: "",
    symbols: &[],
    typical: "",
    effect: "",
    pitfalls: "",
    source: "",
    related: &[],
    doc: "",
};

pub const RB: &str = "research-brief.md";
pub const RL: &str = "requirements-library.md";
pub const ET: &str = "external-tools.md";
pub const AT: &str = "analysis-tools.md";

/// Group names in display order, with the key prefix that selects them.
pub const AREAS: &[(&str, &str)] = &[
    ("Getting started", "guide"),
    ("Reading the views", "diagram"),
    ("Reading the views", "buildup"),
    ("Reading the views", "surface"),
    ("Reading the views", "overview"),
    ("Vertical lift", "vtol"),
    ("Reading the views", "loads"),
    ("Constraints", "constraint"),
    ("Aerodynamics", "aero"),
    ("Propulsion", "propulsion"),
    ("Masses", "mass"),
    ("Mission", "mission"),
    ("Methods", "method"),
    ("Layouts and lift systems", "layout"),
    ("Layouts and lift systems", "lift"),
    ("Weight models", "weights"),
    ("Objectives and trade study", "objective"),
    ("Objectives and trade study", "pareto"),
    ("OpenMDAO optimizer", "mdo"),
    ("Uncertainty and robust design", "uncertainty"),
    ("Analysis tools and reports", "tools"),
    ("Analysis tools and reports", "report"),
    ("Military extras", "mil"),
    ("Aircraft database", "fleet"),
    ("Design versions", "versions"),
    ("Layout and OML", "oml"),
    ("Reference", "units"),
    ("Reference", "glossary"),
];

/// Display order of the area groups (deduplicated).
pub const GROUPS: &[&str] = &[
    "Getting started",
    "Reading the views",
    "Vertical lift",
    "Constraints",
    "Aerodynamics",
    "Propulsion",
    "Masses",
    "Mission",
    "Methods",
    "Layouts and lift systems",
    "Weight models",
    "Objectives and trade study",
    "OpenMDAO optimizer",
    "Uncertainty and robust design",
    "Analysis tools and reports",
    "Military extras",
    "Aircraft database",
    "Design versions",
    "Layout and OML",
    "Reference",
];

pub fn group_of(key: &str) -> &'static str {
    let prefix = key.split('.').next().unwrap_or("");
    AREAS
        .iter()
        .find(|(_, p)| *p == prefix)
        .map_or("Reference", |(g, _)| g)
}

pub const GLOSSARY: &[(&str, &str)] = &[
    ("W/S", "Wing loading: takeoff weight divided by wing area (N/m2). The horizontal axis of the constraint diagram."),
    ("T/W", "Thrust-to-weight ratio at sea-level static conditions. The vertical axis for jet aircraft."),
    ("P/W", "Power loading (W/N) for propeller aircraft; the vertical axis there. P/W = (T/W) V / eta."),
    ("beta", "Instantaneous weight over takeoff weight, W/W_TO, for a given condition (fuel burned, stores dropped)."),
    ("alpha", "Thrust (or power) lapse: installed thrust at the flight condition divided by the sea-level static value."),
    ("lapse", "The loss of thrust or power with altitude and speed, modelled by alpha."),
    ("TR", "Throttle ratio: the highest theta0 (total temperature over sea-level) at which the engine still holds its rated corrected thrust."),
    ("theta0, delta0", "Total temperature and total pressure at the engine face over sea-level standard values, including ram rise."),
    ("sigma", "Air density over sea-level density."),
    ("q", "Dynamic pressure, 0.5 rho V^2 (Pa)."),
    ("Ps", "Specific excess power, (T - D) V / W, equal to dh/dt + d(V^2/2g)/dt (m/s)."),
    ("n", "Load factor: lift over weight. 1 in level flight, higher in turns and pull-ups."),
    ("CD0", "Zero-lift drag coefficient."),
    ("K1, K2", "Drag-due-to-lift coefficients of the polar CD = CD0 + K1 CL^2 + K2 CL. K1 is roughly 1/(pi e AR) for the induced part."),
    ("CDR", "Extra drag coefficient for stores, gear, trim, or a Mach-dependent increase, added to one constraint."),
    ("CLmax", "Maximum lift coefficient, set by the flap configuration (clean, takeoff, landing)."),
    ("L/D", "Lift-to-drag ratio, evaluated at the actual wing loading for cruise; the maximum for loiter."),
    ("sfc", "Thrust-specific fuel consumption (1/h in the input, converted internally). For propellers an equivalent value is used."),
    ("MTOW, W0", "Maximum takeoff weight (mass in kg in the results)."),
    ("Breguet", "Range and endurance equations that give the fuel fraction of a cruise or loiter segment."),
    ("ISA", "International Standard Atmosphere, the only atmosphere the engine models."),
    ("Pareto front", "The set of designs where no objective can be improved without making another worse."),
    ("Lagrange multiplier", "Price of a binding constraint: how much the optimum objective rises per unit tightening of it."),
    ("FM", "Hover figure of merit: ideal over actual hover power."),
    ("DL", "Disk loading: thrust per rotor disk area (N/m2)."),
];

pub const TOPICS: &[Topic] = &[
    // ---- Getting started -------------------------------------------------------------
    Topic {
        key: "guide.quick_tour",
        title: "Quick tour",
        summary: "Seven short steps from picking a preset to exporting a report.",
        effect: "Open it from the Guide button at any time. Steps: 1 pick a preset, 2 read the diagram, 3 drag a slider, 4 open the 3D surface, 5 run the trade study, 6 try the optimizer, 7 export a report.",
        related: &["diagram.reading", "surface.reading", "pareto.trade_study", "report.export"],
        ..E
    },
    Topic {
        key: "guide.workflow",
        title: "How the app thinks",
        summary: "Constraints give the smallest allowed T/W at each W/S; the weight model then picks the lightest point on or above that envelope.",
        equation: "1. Each constraint -> required T/W (or P/W) as a function of W/S, or a maximum W/S.\n2. Envelope = the highest required curve at every W/S.\n3. For each (W/S, T/W) the weight closure gives W0.\n4. The design point is the lightest feasible W0.",
        effect: "Moving any input re-solves the whole chain. The diagram shows the geometry of the requirements, the surface shows the cost of every choice, and the buildup shows where the mass goes.",
        pitfalls: "All presets are editable starting points. Values marked PLACEHOLDER in the example files are typical numbers, not requirements from any specification, and no regulatory compliance is claimed.",
        source: "Structure follows Mattingly, Heiser and Pratt, Aircraft Engine Design 2e, Ch. 2 (see the research brief).",
        related: &["diagram.reading", "surface.reading", "buildup.reading", "constraint.master_equation"],
        doc: RB,
        ..E
    },
    // ---- Vertical lift ---------------------------------------------------------------
    Topic {
        key: "vtol.reading",
        title: "Reading the vertical-lift diagram",
        summary: "Power per unit weight each flight case needs versus disk loading; the lightest aircraft sits at the minimum of the gross-mass curve.",
        equation: "Hover: P = T sqrt(T / (2 rho A)) / FM\nClimb: P = T Vc + T vi / FM,  vi = -Vc/2 + sqrt((Vc/2)^2 + vh^2)\nDisk loading: DL = W / A",
        symbols: &[
            ("T", "rotor thrust (N), hover margin times weight"),
            ("A", "total lifting disk area (m2)"),
            ("FM", "figure of merit, ideal over actual hover power"),
            ("vh", "ideal hover induced velocity sqrt(T / (2 rho A))"),
        ],
        typical: "Helicopters 150 to 500 N/m2, tiltrotors 500 to 1000, lift+cruise eVTOL 100 to 250, multicopters 100 to 300.",
        effect: "Lower disk loading means a bigger rotor and less hover power, but more rotor and drag in cruise. The thick envelope is the installed power per weight the powerplant needs at each disk loading (the highest of the hover, climb, OEI and cruise curves). The lower plot re-sizes the whole aircraft at every disk loading, so the minimum of the gross-mass curve is the lightest aircraft. Drag the orange design point along the top plot, or use the Disk loading slider, and everything on the tab re-sizes live.",
        pitfalls: "The curves are momentum-theory estimates with a constant figure of merit; they are for trade studies, not for detailed rotor design. Where a case is missing from the plot the project does not define it (for example no OEI case with one engine).",
        source: "Johnson, Helicopter Theory, ch. 2 to 5; Leishman, Principles of Helicopter Aerodynamics, ch. 2 to 5; sizing loop after NASA NDARC (TP-2015-218751). See the acd-core rotorcraft.rs header.",
        related: &["diagram.reading", "buildup.reading"],
        ..E
    },
    // ---- Reading the views -----------------------------------------------------------
    Topic {
        key: "diagram.reading",
        title: "Reading the constraint diagram",
        summary: "The feasible region lies above the envelope of the thrust curves and left of the wing-loading limits.",
        effect: "Horizontal axis is wing loading W/S, vertical axis is T/W (or P/W for propellers). Each curve is the smallest loading a requirement allows at that W/S, so a design must sit on or above it. Stall and landing-roll limits do not depend on thrust: they are vertical lines, and the design must lie to their left. The shaded feasible region is bounded below by the highest curve and on the right by the leftmost vertical line. The curve touching the design point is its driver.",
        pitfalls: "A curve that is missing at some W/S means the condition is impossible there (required lift coefficient above CLmax, or no thrust left at that altitude). Lower W/S always costs wing area; lower T/W costs engine mass, so the lightest design is not always the corner of the region (see the 3D surface).",
        source: "Constraint-analysis method of Mattingly, Heiser and Pratt, Aircraft Engine Design 2e, Ch. 2.",
        related: &["constraint.master_equation", "surface.reading", "constraint.stall", "constraint.landing_roll", "method.mattingly"],
        doc: RB,
        ..E
    },
    Topic {
        key: "diagram.explain",
        title: "Explain this design (design assistant)",
        summary: "Plain-words reasons for the design point, the cost of each requirement, what pins wing loading, and ranked levers. Computed, not generated.",
        effect: "Each card is one requirement. ACTIVE means its curve touches the design point. The cost is a finite difference on the solver: the requirement is tightened and relaxed 5 percent, the aircraft is re-sized, and the change in the objective per 1 percent is reported (a Lagrange-multiplier-like price of that requirement). Slack requirements cost nothing until they would become active. The lever list re-solves the design with each requirement relaxed 10 percent and each vehicle assumption (CLmax, CD0, K1, wing mass, engine T/W, fixed fraction) improved 10 percent, largest saving first. Click a card to thicken its curve on the diagram. The same text is available as `acd explain project.toml`.",
        pitfalls: "Sensitivities are local: a large relaxation can hand the design to another requirement, so the saving for 10 percent can be smaller than ten times the 1 percent cost. Assumption levers show what a better value would be worth, not that it is achievable. No external AI is involved; the same inputs always give the same text.",
        source: "Finite differences on the project's own solver (acd-core explain.rs).",
        related: &["diagram.reading", "buildup.reading", "constraint.master_equation", "pareto.trade_study"],
        doc: "workflow/reading-results.md",
        ..E
    },
    Topic {
        key: "buildup.reading",
        title: "Reading the weight buildup",
        summary: "A breakdown of takeoff mass into payload, fuel, wing, engine, fixed structure and lift system at the chosen design point.",
        equation: "Simple model: W0 = Wpayload / (1 - f_fuel(W/S) - f_fixed - cw g/(W/S) - (T/W)/(T/W)_engine)",
        symbols: &[
            ("f_fuel", "mission fuel fraction including the reserve factor; depends on W/S through L/D"),
            ("f_fixed", "everything else that scales with W0 (fuselage, systems, tails)"),
            ("cw", "wing structural mass per unit area (kg/m2)"),
            ("(T/W)_engine", "installed engine thrust-to-weight, or power-to-weight for propellers"),
        ],
        effect: "Segments add up to W0 exactly. A large fuel segment says the mission, not the airframe, drives the size; a large engine segment says the constraints demand a lot of thrust. Statistical weight models (Raymer, Roskam) report one empty-mass lump instead of component masses.",
        pitfalls: "The simple closure is a user-calibrated placeholder. Treat component masses as relative guidance until you have calibrated the three mass inputs against a real aircraft.",
        source: "Closure from acd-core sizing.rs doc comment.",
        related: &["mass.fixed_fraction", "mass.wing_mass_per_area", "mass.engine_specific", "weights.simple", "mission.cruise"],
        ..E
    },
    Topic {
        key: "surface.reading",
        title: "The 3D weight surface",
        summary: "Takeoff weight over (W/S, T/W); the minimum lies on the constraint envelope.",
        effect: "Height is W0 at each (W/S, T/W) pair that closes the weight sizing. Below the envelope the design is infeasible, so only the region above it is drawn. Weight rises as T/W rises (heavier engines) and the surface is cheap to sweep because the closure is closed-form per cell. Because extra thrust only adds mass, the minimum along any W/S column sits at the lowest allowed T/W, which is the envelope itself. The minimum over W/S is where the falling wing mass and rising fuel (through L/D) balance, subject to the vertical wing-loading limits. Drag to rotate, scroll to zoom, click to pick a point.",
        pitfalls: "A flat valley means the optimum is insensitive to W/S: choose by secondary criteria (landing speed, ride, growth). A minimum pinned against a vertical limit means that limit, not the weight trade, sets the design.",
        source: "Research brief, section 1 (weight closure).",
        related: &["diagram.reading", "buildup.reading", "weights.simple", "pareto.trade_study"],
        doc: RB,
        ..E
    },
    Topic {
        key: "overview.kpi.takeoff_mass",
        title: "Takeoff mass (W0)",
        summary: "Total aircraft mass at the start of the mission at the selected design point.",
        effect: "Payload plus fuel plus empty mass. It is the default objective.",
        related: &["buildup.reading", "objective.takeoff_weight"],
        ..E
    },
    Topic {
        key: "overview.kpi.empty_mass",
        title: "Empty mass",
        summary: "Wing, engine, fixed structure and lift-system mass.",
        effect: "Under a Raymer or Roskam model this is the statistical empty-weight fraction times W0.",
        related: &["buildup.reading", "weights.raymer", "weights.roskam"],
        ..E
    },
    Topic {
        key: "overview.kpi.fuel_mass",
        title: "Fuel mass",
        summary: "Mission fuel including the reserve factor.",
        equation: "fuel = reserve x (1 - W_end/W_start) x W0",
        related: &["mission.cruise", "mass.reserve"],
        ..E
    },
    Topic {
        key: "overview.kpi.wing_area",
        title: "Wing area",
        summary: "Reference wing area, W0 g divided by the design wing loading.",
        equation: "S = W0 g / (W/S)",
        related: &["diagram.reading", "objective.wing_area"],
        ..E
    },
    Topic {
        key: "overview.kpi.wing_loading",
        title: "Design wing loading",
        summary: "W/S at the design point.",
        effect: "Higher wing loading means a smaller, lighter wing and less drag, but longer takeoff, higher stall speed and landing speed.",
        related: &["constraint.stall", "constraint.landing_roll", "constraint.takeoff_roll"],
        ..E
    },
    Topic {
        key: "overview.kpi.loading",
        title: "Design thrust or power loading",
        summary: "T/W (jets) or P/W (propellers) at the design point, sea-level static.",
        effect: "Multiply by weight to get the installed thrust or power. It must be at or above the envelope.",
        related: &["diagram.reading", "propulsion.lapse"],
        ..E
    },
    Topic {
        key: "overview.kpi.driver",
        title: "Driving constraint",
        summary: "The requirement whose curve touches the design point.",
        effect: "Relaxing it moves the design most. Tighten or loosen it and watch the weight change, or use the optimizer's multipliers to quantify it.",
        related: &["diagram.reading", "mdo.multipliers"],
        ..E
    },
    Topic {
        key: "overview.kpi.ld",
        title: "Cruise L/D",
        summary: "Lift-to-drag ratio of the cruise legs at the design wing loading.",
        equation: "L/D = CL / (CD0 + K1 CL^2 + K2 CL),  CL = beta (W/S) / q",
        related: &["mission.cruise", "aero.cd0", "aero.k1"],
        ..E
    },
    // ---- Constraints -----------------------------------------------------------------
    Topic {
        key: "constraint.master_equation",
        title: "Master constraint equation",
        summary: "One equation gives the thrust loading needed for cruise, turns, climb and excess power.",
        equation: "T_SL/W_TO = (beta/alpha) [ q/w (K1 (n w/q)^2 + K2 (n w/q) + CD0 + CDR) + Ps/V ],  w = beta W_TO/S",
        symbols: &[
            ("T_SL/W_TO", "required sea-level static thrust over takeoff weight"),
            ("beta", "weight fraction W/W_TO at the condition"),
            ("alpha", "thrust lapse at the condition"),
            ("q", "dynamic pressure 0.5 rho V^2"),
            ("w", "wing loading at the condition, beta W_TO/S"),
            ("n", "load factor"),
            ("Ps", "specific excess power (m/s)"),
            ("V", "true airspeed"),
        ],
        effect: "For propeller aircraft the result is converted to power loading with P/W = (T/W) V / eta.",
        pitfalls: "If n w/q exceeds CLmax the condition is impossible at that wing loading and no curve is drawn.",
        source: "Mattingly, Heiser and Pratt, Aircraft Engine Design 2e, Ch. 2; same structure as Nicolai.",
        related: &["constraint.cruise", "constraint.turn", "constraint.climb", "constraint.specific_excess_power", "propulsion.lapse"],
        doc: RB,
        ..E
    },
    Topic {
        key: "constraint.cruise",
        title: "Cruise constraint",
        summary: "Thrust needed to hold steady level flight at a given speed and altitude.",
        equation: "n = 1, Ps = 0:  T/W = (beta/alpha) (q/w) (K1 (w/q)^2 + K2 (w/q) + CD0 + CDR)",
        symbols: &[("q/w", "inverse of the lift coefficient: drag grows with speed at low W/S"), ("w/q", "the cruise lift coefficient CL")],
        effect: "The curve is U-shaped in W/S: at low W/S the CD0 term q/w dominates, at high W/S the induced term takes over. It matters most for fast, high aircraft where lapse is large.",
        pitfalls: "Give either Mach or speed. Mach at altitude is converted with ISA sound speed. Use CDR for the extra drag of stores or a Mach-dependent increase of CD0 and K1.",
        source: "Mattingly, Heiser and Pratt, Aircraft Engine Design 2e, Ch. 2.",
        related: &["constraint.master_equation", "aero.cd0", "aero.k1", "constraint.beta"],
        ..E
    },
    Topic {
        key: "constraint.turn",
        title: "Sustained turn constraint",
        summary: "Thrust needed to hold a constant-speed turn at load factor n without losing energy.",
        equation: "Ps = 0:  T/W = (beta/alpha) (q/w) (K1 (n w/q)^2 + K2 (n w/q) + CD0 + CDR)",
        symbols: &[("n", "load factor, e.g. n = 1/cos(bank)")],
        effect: "Induced drag scales with n^2, so high-g turns push the curve up steeply, especially at high W/S where the aircraft is closer to its lift limit.",
        pitfalls: "Sustained load factor is not the instantaneous limit. Roskam Part VII notes there are no sustained manoeuvring requirements in FAR 25.",
        source: "Mattingly, Heiser and Pratt, Aircraft Engine Design 2e, Ch. 2; Roskam Part VII Ch. 2 (read).",
        related: &["constraint.master_equation", "constraint.specific_excess_power"],
        doc: RL,
        ..E
    },
    Topic {
        key: "constraint.climb",
        title: "Climb constraint",
        summary: "Thrust needed for a given rate of climb at a given speed and altitude.",
        equation: "n = 1, Ps = rate of climb:  T/W = (beta/alpha) [ q/w (K1 (w/q)^2 + K2 (w/q) + CD0 + CDR) + ROC/V ]",
        symbols: &[("ROC", "rate of climb (m/s, or e.g. \"1000 ft/min\" in the file)")],
        effect: "The ROC/V term is a constant offset that lifts the entire curve. Ceiling requirements are written as a climb at a small residual rate.",
        pitfalls: "Gradient requirements (one engine inoperative) are not available: the engine count is not in the project file.",
        source: "Mattingly, Heiser and Pratt, Aircraft Engine Design 2e, Ch. 2.",
        related: &["constraint.master_equation", "constraint.specific_excess_power", "propulsion.lapse"],
        doc: RL,
        ..E
    },
    Topic {
        key: "constraint.specific_excess_power",
        title: "Specific excess power constraint",
        summary: "Thrust needed to climb, accelerate or both, expressed as specific excess power Ps at load factor n.",
        equation: "Ps = dh/dt + d(V^2/2g)/dt\nT/W = (beta/alpha) [ q/w (K1 (n w/q)^2 + K2 (n w/q) + CD0 + CDR) + Ps/V ]",
        symbols: &[("Ps", "specific excess power (m/s)"), ("n", "load factor")],
        effect: "Used for combat-style requirements: an acceleration from one Mach to another in a given time, or a turn at positive Ps. Higher Ps and n raise the curve.",
        pitfalls: "For an acceleration the speed changes during the manoeuvre; the requirement is evaluated at one representative condition.",
        source: "Mattingly, Heiser and Pratt, Aircraft Engine Design 2e, Ch. 2.",
        related: &["constraint.master_equation", "constraint.turn", "constraint.climb"],
        ..E
    },
    Topic {
        key: "constraint.climb_gradient",
        title: "Climb gradient constraint (FAR 25)",
        summary: "Thrust needed to climb at a required gradient, flown at a multiple of the stall speed of a flap configuration, as the FAR 25 climb rules are written.",
        equation: "T/W = (beta/alpha) (gamma + CD/CL),  CL = CLmax / k^2\none engine out: multiply by N/(N-1)",
        symbols: &[("gamma", "required gradient (0.024 = 2.4 percent)"), ("k", "speed over stall speed (1.2 second segment, 1.3 landing climb)"), ("N", "engines installed")],
        effect: "Because speed follows the stall speed, the required thrust loading does not depend on wing loading: it draws as a horizontal line. More flap lift (CLmax) lowers it; landing gear drag (CDR) raises it. Set the engine count in the constraint's engines_total for one-engine-inoperative cases.",
        pitfalls: "Ground effect is ignored. The gradient limit values depend on the number of engines (FAR 25.121 second segment: 2.4, 2.7, 3.0 percent for 2, 3, 4 engines).",
        source: "Roskam, Airplane Design Part I, Sec. 3.4.6 and Eq. 3.31; Raymer 6th ed., Eq. 5.27.",
        related: &["constraint.climb", "constraint.master_equation"],
        ..E
    },
    Topic {
        key: "constraint.requirements_browser",
        title: "Requirements tab",
        summary: "Browse the requirements library: each requirement's wording, values, source paragraph, the rules it follows and the constraint it maps to.",
        equation: "",
        symbols: &[],
        effect: "Nothing here changes your project. A green line says the open project already has a matching constraint; an amber line says it does not, and Editor, Requirements sets adds the usual cases.",
        pitfalls: "SPEC means the number is printed in the cited specification. PROGRAM means the specification only defines the quantity and the program sets the value, so check it against your own requirement. MIL-STD-3013 is the 2003 text; later revisions were not available.",
        source: "MIL-STD-3013 (2003) and the textbooks listed under Sources in the tab.",
        related: &["constraint.requirements"],
        ..E
    },
    Topic {
        key: "constraint.compliance_matrix",
        title: "Compliance matrix",
        summary: "Every enabled requirement checked at the solved design point: what it demands, what the design provides, the margin and whether it passes.",
        equation: "margin = provided / required - 1",
        symbols: &[("required", "thrust or power loading the requirement demands at the design wing loading (or the wing loading ceiling)"), ("provided", "the installed loading of the design (or its wing loading)")],
        effect: "Green is met with margin. Amber (sizing) is met with under half a percent to spare: that requirement sizes the design. Red FAIL means the design does not meet it. Click a row to open the constraint in the Editor.",
        pitfalls: "Loadings follow the unit system in the sidebar. With no feasible design there is nothing to check against and rows show no design.",
        source: "Computed from the project's constraints and the requirement traceability of the Requirements tab.",
        related: &["constraint.requirements_browser"],
        ..E
    },
    Topic {
        key: "constraint.requirements",
        title: "MIL-STD-3013 definitions",
        summary: "Replaces your takeoff, landing, ceiling, maximum-speed and turn cases by the military specification's definitions of those cases.",
        equation: "takeoff: total distance over a 50 ft obstacle, liftoff at 1.10 Vs\nceilings: rate of climb 100 / 300 / 500 ft/min\nmax speed: Ps = 500 ft/min margin",
        symbols: &[("Vs", "stall speed")],
        effect: "Your distances, altitudes and Mach numbers are kept; the definition behind each number changes, so the case is usually harder than a plain ground roll. Cases the class has no requirement for are left alone.",
        pitfalls: "A takeoff distance written for a plain ground roll can become infeasible over a 50 ft obstacle. The editor then says what distance first works. The set is the class's, e.g. fighter, trainer, transport.",
        source: "MIL-STD-3013 (2003), definitions of the cases; see the requirements library for paragraph citations.",
        related: &["constraint.takeoff_roll", "constraint.landing_roll", "constraint.specific_excess_power"],
        ..E
    },
    Topic {
        key: "mdo.cost",
        title: "Program cost model (DAPCA IV)",
        summary: "Research, development, test and evaluation plus flyaway cost per aircraft, from the empty weight, maximum speed, production quantity and engine count.",
        equation: "H_E = 5.18 W_e^0.777 V^0.894 Q^0.163 hours, similarly tooling, manufacturing and quality hours\ncost = sum(hours x wrap rate) + development support + flight test + materials + engines + avionics",
        symbols: &[
            ("W_e", "empty weight (lb in the book's fits)"),
            ("V", "maximum speed"),
            ("Q", "production quantity"),
            ("wrap rate", "fully burdened cost of an hour of labour (2012 USD)"),
        ],
        effect: "The cost objective of the OpenMDAO optimizer and the cost axis of the trade study use these inputs. Material and modern-design factors multiply the hours; escalation moves the 2012 dollars to the year wanted.",
        pitfalls: "The fits were made on 1970s to 2000s aircraft, so treat the result as a ranking between designs, not a price quote. The maximum speed defaults to the fastest enabled constraint.",
        source: "Raymer, Aircraft Design: A Conceptual Approach, 6th ed., Ch. 18, Eqs. 18.1 to 18.9.",
        related: &["constraint.balanced_field"],
        ..E
    },
    Topic {
        key: "weights.technology",
        title: "Technology factors and weight growth margin",
        summary: "Multipliers on the wing, engine and systems masses (composites, lighter engines) and an allowance for weight growth, applied inside sizing and shown in the weight buildup.",
        equation: "wing, engine, fixed fractions x structure, propulsion, systems factor\nW_empty = (1 + g) x (wing + engine + fixed + lift system)",
        symbols: &[
            ("structure factor", "multiplier on wing structural mass; advanced composites 0.85 to 0.90 for the wing (Raymer Table 15.4)"),
            ("propulsion factor", "multiplier on engine mass; no book value, a placeholder you set"),
            ("systems factor", "multiplier on the fixed fraction (fuselage, systems, tails); composites 0.83 to 0.95 by component"),
            ("g", "growth margin as a fraction of empty weight; Raymer 0.03 to 0.15, Skunk Works 0.06"),
        ],
        effect: "A margin above zero raises the takeoff weight because the closure carries the extra empty weight and the fuel for it. Factors below 1 lower it. The margin is listed as its own row in the report and in the component buildup.",
        pitfalls: "The component factors act on the simple weight model and on the reference-loading corrections only: the Raymer and Roskam regressions carry their own technology level (use the composite option there). Engine SFC improvements are not modelled; edit the mission SFC instead. All defaults are 1 and 0.",
        source: "Raymer, Aircraft Design: A Conceptual Approach, 6th ed., sec. 15.3 (empty weight allowance of 3 to 15 percent, MIL-STD-1374 / SAWE-8) and Table 15.4; Nicolai and Carichner Vol. 1, Ch. 20 (6 percent margin).",
        related: &["mass.fixed_fraction", "weights.simple"],
        ..E
    },
    Topic {
        key: "constraint.balanced_field",
        title: "Balanced field length (FAR 25)",
        summary: "Thrust needed so the field length with an engine failure at the decision speed does not exceed the distance you give.",
        equation: "L = (W/S) / (rho g CL2 kT (T/W)) + h / ((1 - 1/N)(T/W) - CD2/CL2)\nCL2 = CLmax / k2^2, h = 21 m, T/W at V2 (all engines)",
        symbols: &[
            ("N", "installed engines"),
            ("k2", "V2 over the takeoff stall speed (1.2)"),
            ("kT", "thrust and drag allowance in the run (about 0.85)"),
            ("h", "reference height, twice the 35 ft obstacle"),
        ],
        effect: "The run is accelerated on all engines and the air distance is flown at the one-engine-out gradient, so more engines or less drag shorten the field. Use the ClimbGradient cases for the FAR second-segment climb separately.",
        pitfalls: "A quasi-analytical estimate for concept design, not a runway performance computation: it ignores the stop leg, so it is the continued-takeoff side of the balance. Four-engine aircraft can be limited by 1.15 times the all-engine distance instead, which this case does not model.",
        source: "Torenbeek, Advanced Aircraft Design (2013), Sec. 9.4, Eqs. 9.9 to 9.11 (printed p. 269 to 270).",
        related: &["constraint.takeoff_roll", "constraint.climb_gradient"],
        ..E
    },
    Topic {
        key: "constraint.takeoff_roll",
        title: "Takeoff roll constraint",
        summary: "Thrust needed to leave the ground within a given ground distance.",
        equation: "S_TO = S_G + S_R,  S_R = t_R V_TO\nS_G = beta (W/S)/(rho g psi) ln{ 1 / (1 - psi k^2 beta / (CLmax (alpha T/W - beta mu))) }\npsi = CD + CDR - mu CL,  CL = CLmax/k^2,  V_TO = k V_stall",
        symbols: &[
            ("t_R", "rotation time (3 s default)"),
            ("k", "liftoff speed factor (1.2 default)"),
            ("mu", "ground friction coefficient (0.04 default)"),
            ("CLmax", "takeoff-configuration maximum lift coefficient"),
            ("alpha", "lapse, evaluated at 0.7 V_TO"),
        ],
        effect: "The code inverts this in closed form for T/W and checks it against numeric integration in a unit test. Longer allowed distance lowers the curve; a larger W/S raises it because liftoff speed rises.",
        pitfalls: "If rotation distance alone exceeds the allowed distance the condition is impossible. CD uses CD0 plus delta CD0 for takeoff (flaps, gear). Hot-day and obstacle-clearance cases (Eqs. 2.27 to 2.30) are not modelled. Torenbeek and Loftin methods replace this formula.",
        source: "Mattingly, Heiser and Pratt, Aircraft Engine Design 2e, Case 6, Eqs. (2.23) to (2.26).",
        related: &["aero.delta_cd0_takeoff", "aero.cl_max_takeoff", "method.torenbeek", "method.loftin", "propulsion.lapse"],
        doc: RB,
        ..E
    },
    Topic {
        key: "constraint.landing_roll",
        title: "Landing roll constraint",
        summary: "Caps wing loading so the aircraft can stop within a given distance; drawn as a vertical line.",
        equation: "V_TD = sqrt(2 a S_L),  V_stall = V_TD / k_TD\n(W/S)_max = 0.5 rho V_stall^2 CLmax_landing / beta",
        symbols: &[
            ("a", "average deceleration in g units times g (0.4 g default)"),
            ("S_L", "allowed landing ground roll"),
            ("k_TD", "touchdown speed factor (1.15 default)"),
        ],
        effect: "Does not depend on thrust. A shorter field or lower CLmax moves the line left, forcing a larger wing.",
        pitfalls: "Mattingly's model uses constant deceleration from touchdown. Torenbeek adds an air distance and approach speed, so its limit differs. No free-roll time or drag chute is modelled.",
        source: "Constant-deceleration model per the research brief; Torenbeek Eqs. 9.25 and 9.26 and Loftin Eqs. 5.5/5.6 for the other methods.",
        related: &["aero.cl_max_landing", "method.torenbeek", "method.loftin", "diagram.reading"],
        doc: RB,
        ..E
    },
    Topic {
        key: "constraint.stall",
        title: "Stall speed constraint",
        summary: "Caps wing loading so the stall speed does not exceed a requirement; drawn as a vertical line.",
        equation: "(W/S)_max = 0.5 rho V_stall^2 CLmax / beta",
        symbols: &[("rho", "density at the constraint altitude"), ("CLmax", "clean, takeoff or landing value, selected by configuration"), ("beta", "weight fraction")],
        effect: "Stall speed sets approach and takeoff speeds. A flap configuration with higher CLmax allows a higher wing loading for the same speed.",
        pitfalls: "Pick the configuration the regulation or requirement refers to; clean is the default.",
        source: "Standard stall-speed relation; the code applies it directly.",
        related: &["aero.cl_max_clean", "aero.cl_max_takeoff", "aero.cl_max_landing", "diagram.reading"],
        ..E
    },
    Topic {
        key: "constraint.beta",
        title: "Weight fraction beta",
        summary: "Weight at the condition divided by takeoff weight (fuel burned or stores dropped).",
        effect: "Lower beta means a lighter aircraft at that condition, so less thrust is needed, but the same curve is plotted against takeoff wing loading, so beta also shifts it horizontally.",
        pitfalls: "A mid-mission combat point is lighter than takeoff; leaving beta at 1 is conservative.",
        source: "Mattingly, Heiser and Pratt, Aircraft Engine Design 2e, Ch. 2 Table 2.E1 and Sec. 2.4.3 (typical values in the preset files).",
        related: &["constraint.master_equation", "constraint.cdr"],
        doc: RL,
        ..E
    },
    Topic {
        key: "constraint.cdr",
        title: "Extra drag CDR",
        summary: "Drag coefficient added to one constraint for stores, gear, trim or a Mach rise.",
        effect: "Adds directly to CD0 in that constraint only. The fighter preset uses it to carry the supersonic CD0 and K1 increase, since the engine has one parabolic polar.",
        pitfalls: "It is additive in CD, so a K1 change must be converted to an equivalent CDR at the expected wing loading.",
        source: "Requirements library, Fighter modelling notes.",
        related: &["constraint.beta", "aero.cd0", "aero.k1"],
        doc: RL,
        ..E
    },
    // ---- Aerodynamics ----------------------------------------------------------------
    Topic {
        key: "aero.cd0",
        title: "Zero-lift drag CD0",
        summary: "Drag coefficient at zero lift: skin friction, form drag and interference.",
        equation: "CD = CD0 + K1 CL^2 + K2 CL",
        effect: "Dominates at high speed and low wing loading. Lower CD0 improves cruise, climb and L/D (loiter uses (L/D)max = 0.5 / sqrt(CD0 K1)).",
        pitfalls: "One polar is used for all constraints. Use CDR for conditions where CD0 differs (supersonic, stores).",
        source: "Typical values in Mattingly Ch. 2 Table 2.E1 (see preset file comments).",
        related: &["aero.k1", "aero.delta_cd0_takeoff", "constraint.cdr"],
        ..E
    },
    Topic {
        key: "aero.k1",
        title: "Induced-drag factor K1",
        summary: "Coefficient of CL squared in the drag polar; roughly 1/(pi e AR) for the induced part.",
        equation: "K1 ~ 1 / (pi e AR) (induced part only)",
        symbols: &[("e", "span efficiency"), ("AR", "aspect ratio")],
        effect: "Dominates at high CL (high wing loading, high g). Lower K1, via higher aspect ratio, helps endurance and turns.",
        pitfalls: "Aspect ratio is not a project input, so K1 is the way to express it. Layouts scale K1 (for example flying wing x1.57).",
        source: "Mattingly, Heiser and Pratt, Aircraft Engine Design 2e, Ch. 2.",
        related: &["aero.cd0", "aero.k2", "layout.flying_wing"],
        ..E
    },
    Topic {
        key: "aero.k2",
        title: "Linear lift-drag term K2",
        summary: "Coefficient of CL in the polar; zero for a symmetric polar, otherwise it shifts the drag bucket.",
        equation: "CD = CD0 + K1 CL^2 + K2 CL",
        effect: "A negative K2 (cambered wing) moves the minimum drag to a positive CL. Leave at 0 unless you have polar data.",
        related: &["aero.cd0", "aero.k1"],
        ..E
    },
    Topic {
        key: "aero.cl_max_clean",
        title: "Clean CLmax",
        summary: "Maximum lift coefficient with flaps retracted.",
        effect: "Sets the stall limit for the clean configuration and the cap on n w/q in every thrust constraint.",
        pitfalls: "If a cruise or turn condition needs CL above this value the condition is impossible at that wing loading.",
        related: &["constraint.stall", "aero.cl_max_takeoff"],
        ..E
    },
    Topic {
        key: "aero.cl_max_takeoff",
        title: "Takeoff CLmax",
        summary: "Maximum lift coefficient with takeoff flaps.",
        effect: "Sets liftoff speed in the takeoff roll constraint (V_stall) and, if selected, the stall limit.",
        related: &["constraint.takeoff_roll", "aero.delta_cd0_takeoff"],
        ..E
    },
    Topic {
        key: "aero.cl_max_landing",
        title: "Landing CLmax",
        summary: "Maximum lift coefficient with landing flaps.",
        effect: "Sets the landing-roll wing-loading limit: more CLmax allows a higher W/S for the same field length.",
        related: &["constraint.landing_roll", "constraint.stall"],
        ..E
    },
    Topic {
        key: "aero.delta_cd0_takeoff",
        title: "Takeoff delta CD0",
        summary: "Extra zero-lift drag in the takeoff configuration (flaps, gear).",
        effect: "Added to CD0 only inside the takeoff-roll constraint, where it raises the required thrust.",
        related: &["constraint.takeoff_roll", "aero.cd0"],
        ..E
    },
    // ---- Propulsion ------------------------------------------------------------------
    Topic {
        key: "propulsion.lapse",
        title: "Thrust lapse alpha",
        summary: "Fraction of sea-level static thrust (or power) available at the flight condition.",
        equation: "theta0 = theta (1 + 0.2 M^2),  delta0 = delta (1 + 0.2 M^2)^3.5\nhigh bypass: theta0 <= TR: alpha = delta0 (1 - 0.49 sqrt(M));  theta0 > TR: delta0 (1 - 0.49 sqrt(M) - 3 (theta0 - TR)/(1.5 + M))",
        symbols: &[("theta, delta", "ISA temperature and pressure ratios"), ("M", "Mach number"), ("TR", "throttle ratio")],
        effect: "Every constraint divides by alpha, so aggressive altitude and speed conditions inflate the installed thrust.",
        pitfalls: "ISA only. The turboprop thrust model (Eq. 2.56) is not used; propellers use the power lapse models.",
        source: "Mattingly, Heiser and Pratt, Aircraft Engine Design 2e, Sec. 2.3.2, Eqs. (2.52) to (2.55); the code and tests match the book.",
        related: &["propulsion.throttle_ratio", "propulsion.high_bypass", "propulsion.turbojet", "propulsion.propeller"],
        doc: RB,
        ..E
    },
    Topic {
        key: "propulsion.engine",
        title: "Catalog engine and rubber scaling",
        summary: "Pick a real engine from the bundled catalog; the report shows the scale factor that stretches it to the sized thrust or power.",
        equation: "SF = T_required / T_catalog\nL = L_cat SF^0.4,  D = D_cat SF^0.5,  W = W_cat SF^1.1  (jets)\nW = W_cat SF^n, n = 0.8 to 1.3  (Nicolai range);  SFC unchanged",
        symbols: &[
            ("SF", "scale factor, required rating over catalog rating (Mattingly's TSF)"),
            ("L, D, W", "engine length, maximum diameter and mass"),
            ("n", "weight exponent of the mass-flow ratio (usually about 1.0)"),
        ],
        typical: "A scale factor between 0.7 and 1.4 is a reasonable stretch; the report flags anything outside. Shaft engines scale mass linearly with power.",
        effect: "Report only: the sizing is unchanged. The report (and `acd run`) shows the engine, scale factor, scaled mass and envelope. With several engines, set `[installation] engines`.",
        pitfalls: "Catalog numbers are rounded public figures, each with a source and a list of approximate fields; check the manufacturer data. The engine must suit the engine type (a turbojet cannot be chosen for a high-bypass project). Afterburning engines are scaled on the dry or maximum rating that the engine type selects.",
        source: "Raymer, Aircraft Design 6th ed., Sec. 10.3, Eqs. (10.1) to (10.3); Nicolai and Carichner, Fundamentals of Aircraft and Airship Design Vol. 1, Sec. 18.2, Eqs. (18.1) to (18.4); Mattingly, Heiser and Pratt, Aircraft Engine Design 2e, Sec. 5.2 (thrust scale factor).",
        related: &["propulsion.lapse", "propulsion.throttle_ratio"],
        doc: "workflow/engine-catalog.md",
    },
    Topic {
        key: "propulsion.throttle_ratio",
        title: "Throttle ratio TR",
        summary: "How far into the hot day or high speed the engine holds full corrected thrust before it starts to lose it.",
        effect: "Higher TR keeps thrust flat to higher temperature (flatter lapse). Defaults are 1.07 for high bypass and 1.0 for low-bypass and turbojet.",
        pitfalls: "Below TR the lapse follows pressure only; above TR the extra lapse terms apply. Use engine data for your cycle if you have it.",
        source: "Mattingly, Heiser and Pratt, Aircraft Engine Design 2e, Sec. 2.3.2.",
        related: &["propulsion.lapse"],
        ..E
    },
    Topic {
        key: "propulsion.eta",
        title: "Propeller efficiency eta",
        summary: "Converts thrust loading to power loading for propeller aircraft.",
        equation: "P/W = (T/W) V / eta",
        symbols: &[("eta", "propeller efficiency (0.8 default)"), ("V", "true airspeed of the condition")],
        effect: "Lower efficiency demands proportionally more installed power at every condition.",
        pitfalls: "One eta is used for all speeds; real propellers are worse at low speed (takeoff).",
        related: &["propulsion.propeller", "constraint.master_equation"],
        ..E
    },
    Topic {
        key: "propulsion.high_bypass",
        title: "High-bypass turbofan",
        summary: "Thrust-based transport engine; thrust falls strongly with Mach and altitude.",
        equation: "alpha = delta0 (1 - 0.49 sqrt(M))   (theta0 <= TR)",
        effect: "Used by the transport, bomber and HALE presets. Default TR 1.07.",
        source: "Mattingly, Heiser and Pratt, Aircraft Engine Design 2e, Eq. (2.52) region of Sec. 2.3.2; research brief.",
        related: &["propulsion.lapse", "propulsion.throttle_ratio"],
        ..E
    },
    Topic {
        key: "propulsion.low_bypass_dry",
        title: "Low-bypass turbofan, dry",
        summary: "Mixed-flow fighter-type turbofan at military (non-afterburning) power.",
        equation: "theta0 <= TR: alpha = 0.6 delta0;  else 0.6 delta0 (1 - 3.8 (theta0 - TR)/theta0)",
        effect: "Dry thrust is a fraction of the afterburning value, so dry conditions such as supercruise demand a larger engine.",
        source: "Mattingly, Heiser and Pratt, Aircraft Engine Design 2e, Eq. (2.54b).",
        related: &["propulsion.low_bypass_max", "propulsion.lapse"],
        ..E
    },
    Topic {
        key: "propulsion.low_bypass_max",
        title: "Low-bypass turbofan, maximum",
        summary: "Mixed-flow turbofan with afterburner at maximum power.",
        equation: "theta0 <= TR: alpha = delta0;  else delta0 (1 - 3.5 (theta0 - TR)/theta0)",
        effect: "Used by the fighter preset. Lapse is nearly proportional to pressure ratio until TR is exceeded.",
        source: "Mattingly, Heiser and Pratt, Aircraft Engine Design 2e, Eq. (2.54a).",
        related: &["propulsion.low_bypass_dry", "propulsion.lapse"],
        ..E
    },
    Topic {
        key: "propulsion.turbojet",
        title: "Turbojet",
        summary: "Maximum (afterburning) or military power turbojet lapse.",
        equation: "max: delta0 (1 - 0.3 (theta0 - 1) - 0.1 sqrt(M))  (theta0 <= TR)\nmilitary: 0.8 delta0 (1 - 0.16 sqrt(M))  (theta0 <= TR)",
        effect: "Used by the jet trainer preset. The military flag selects the dry rating.",
        source: "Mattingly, Heiser and Pratt, Aircraft Engine Design 2e, Eq. (2.55); unit-tested against hand evaluation.",
        related: &["propulsion.lapse", "propulsion.throttle_ratio"],
        ..E
    },
    Topic {
        key: "propulsion.propeller",
        title: "Propeller (power loading)",
        summary: "Propeller aircraft are sized on power loading P/W with a piston or pressure-ratio power lapse.",
        equation: "piston: alpha = sigma - (1 - sigma)/7.55\npressure ratio: alpha = delta0",
        symbols: &[("sigma", "density ratio")],
        effect: "The vertical axis becomes P/W (W/N). The piston form models a naturally aspirated engine; pressure ratio is a simple turboprop estimate.",
        pitfalls: "The piston/pressure-ratio forms are marked VERIFY against Raymer/Gudmundsson in the research brief. Mission sfc for propellers must be the equivalent thrust-style value.",
        source: "Research brief, section 1 (Gudmundsson form); eta from preset.",
        related: &["propulsion.eta", "propulsion.lapse"],
        doc: RB,
        ..E
    },
    // ---- Masses ----------------------------------------------------------------------
    Topic {
        key: "mass.payload",
        title: "Payload mass",
        summary: "Payload plus crew mass, carried for the whole mission.",
        effect: "Sets the scale of the aircraft: W0 is proportional to it in the closed-form closure.",
        pitfalls: "Dropped stores change beta in a constraint, but the sizing still treats payload as carried the whole mission.",
        related: &["buildup.reading", "weights.simple"],
        ..E
    },
    Topic {
        key: "mass.fixed_fraction",
        title: "Fixed mass fraction",
        summary: "Share of takeoff mass for fuselage, systems and tails that scales with W0.",
        effect: "The denominator of the closure shrinks by this fraction; large values leave little room and can make a design impossible (the closure fails to close).",
        pitfalls: "Placeholder to be calibrated. Layouts scale it (tail-less configurations reduce it).",
        related: &["buildup.reading", "weights.simple", "layout.flying_wing"],
        ..E
    },
    Topic {
        key: "mass.wing_mass_per_area",
        title: "Wing mass per area",
        summary: "Structural wing mass per unit planform area, kg/m2.",
        equation: "f_wing = cw g / (W/S)",
        symbols: &[("cw", "wing structural mass per unit area (kg/m2)")],
        effect: "Makes the wing mass fraction fall as wing loading rises, which is what pushes the optimum to higher W/S.",
        related: &["buildup.reading", "weights.simple", "surface.reading"],
        ..E
    },
    Topic {
        key: "mass.engine_specific",
        title: "Engine specific loading",
        summary: "Installed engine thrust-to-weight (or power-to-weight in W/N for propellers).",
        equation: "f_engine = (T/W) / (T/W)_engine",
        effect: "Higher values mean lighter engines, so extra thrust costs less mass. This sets how hard the weight surface rises along T/W.",
        related: &["buildup.reading", "weights.simple", "surface.reading"],
        ..E
    },
    Topic {
        key: "mass.reserve",
        title: "Fuel reserve factor",
        summary: "Multiplier on the mission fuel fraction to cover reserves and trapped fuel.",
        equation: "f_fuel = reserve (1 - W_end/W_start)",
        effect: "1.0 means no reserve. Values above 1 add fuel proportionally.",
        related: &["mission.cruise", "overview.kpi.fuel_mass"],
        ..E
    },
    // ---- Mission ---------------------------------------------------------------------
    Topic {
        key: "mission.cruise",
        title: "Cruise segment (Breguet range)",
        summary: "Fuel burned over a range at constant speed and L/D.",
        equation: "W_end/W_start = exp(-R c / (V L/D))",
        symbols: &[("R", "range"), ("c", "thrust-specific fuel consumption"), ("V", "speed"), ("L/D", "evaluated at the actual wing loading")],
        effect: "L/D depends on W/S through the cruise CL, which is how the mission couples to the diagram.",
        pitfalls: "Propeller sfc must be an equivalent thrust-style value, c = cbhp V / (550 eta_p). Weight at the segment is the running weight, but L/D is evaluated from the stored wing loading.",
        source: "Mission module doc comments; propeller equivalent in requirements-library.md.",
        related: &["mission.loiter", "mission.fixed", "mass.reserve", "aero.cd0"],
        doc: RL,
        ..E
    },
    Topic {
        key: "mission.loiter",
        title: "Loiter segment (Breguet endurance)",
        summary: "Fuel burned loitering at best-endurance speed.",
        equation: "W_end/W_start = exp(-E c / (L/D)_max),  (L/D)_max = 0.5 / sqrt(CD0 K1)",
        symbols: &[("E", "endurance"), ("c", "sfc")],
        effect: "Independent of wing loading, so it adds a fixed fuel fraction. Long-endurance UAS presets (8 h to 24 h) are dominated by it.",
        related: &["mission.cruise", "aero.cd0", "aero.k1"],
        ..E
    },
    Topic {
        key: "mission.climb",
        title: "Climb and accelerate segment",
        summary: "Fuel burned climbing and accelerating from Mach 0.1 to the final Mach.",
        equation: "W_end/W_start = f(M),  f = 1.0065 - 0.0325 M (M < 1);  0.991 - 0.007 M - 0.01 M^2 (M >= 1)",
        effect: "Independent of wing loading. Mach 0.1 to 0.8 gives about 0.9805; Mach 0.1 to 2.0 about 0.937.",
        source: "Raymer, Aircraft Design 6th ed., Eqs. 6.9 and 6.10.",
        related: &["mission.fixed", "mission.cruise"],
        ..E
    },
    Topic {
        key: "mission.combat",
        title: "Combat, dash and hover segments",
        summary: "Fuel burned at a constant thrust-to-weight ratio for a set time.",
        equation: "W_end/W_start = exp(-c (T/W) t)",
        symbols: &[("c", "thrust-specific fuel consumption"), ("T/W", "thrust over current weight (1 for a hover)"), ("t", "duration")],
        effect: "Independent of wing loading. Use T/W near the afterburning or military-thrust loading for combat; drag-limited segments are better modelled as cruise.",
        pitfalls: "Dropped stores and expended ammunition are not removed from the weight; the sizing still carries the payload for the whole mission.",
        source: "Integration of dW/dt = -c T with constant T/W (Raymer ch. 6 combat segment; Nicolai ch. 6).",
        related: &["mission.climb", "mission.fixed"],
        ..E
    },
    Topic {
        key: "mission.fixed",
        title: "Fixed-fraction segment",
        summary: "Start, taxi, takeoff, climb, descent or landing, as a fixed weight ratio.",
        equation: "W_end/W_start = fraction",
        effect: "Use one for each phase that you do not model in detail. Fractions below 1 burn fuel.",
        source: "Typical fractions by airplane type: Roskam Part I Table 2.1; Raymer Table 3.2 (requirements library).",
        related: &["mission.cruise", "mass.reserve"],
        doc: RL,
        ..E
    },
    // ---- Methods ---------------------------------------------------------------------
    Topic {
        key: "method.mattingly",
        title: "Mattingly method",
        summary: "The default: master equation plus integrated ground-roll takeoff and constant-deceleration landing.",
        effect: "A physical ground roll with friction and drag. All other methods fall back to it for the constraint kinds they do not define.",
        source: "Mattingly, Heiser and Pratt, Aircraft Engine Design 2e, Ch. 2, Eqs. (2.23) to (2.26).",
        related: &["method.torenbeek", "method.loftin", "constraint.takeoff_roll"],
        doc: RB,
        ..E
    },
    Topic {
        key: "method.torenbeek",
        title: "Torenbeek method",
        summary: "Takeoff field length with air distance to 21 m, and an approach-speed landing limit.",
        equation: "Takeoff: Eq. 9.19 with kD from Eq. 9.13 (fixed-point iteration), kT = 0.85, h_TO = 21 m\nLanding: W_L/S <= 0.335 rho V_APP^2 CLmax (Eq. 9.26)",
        effect: "Sizes against span loading W/b^2 and engine count (assumed 2, not in the project file). Propeller aircraft use the master equation for takeoff.",
        pitfalls: "Mu, rotation time and lift-off factor are not used by this method. Expect takeoff curves to differ most from Mattingly.",
        source: "Torenbeek, Advanced Aircraft Design (2013), Ch. 9, Eqs. 9.9, 9.13, 9.19, 9.25, 9.26.",
        related: &["method.mattingly", "method.loftin", "constraint.takeoff_roll", "constraint.landing_roll"],
        doc: RB,
        ..E
    },
    Topic {
        key: "method.loftin",
        title: "Loftin / Scholz method",
        summary: "Statistical regressions for landing and takeoff from Scholz's Aircraft Design reproducing Loftin.",
        equation: "Landing: Eqs. 5.5/5.6 with kL = 0.107 kg/m3\nTakeoff: Eq. 5.10 with kTO = 2.34 m3/kg (T/W at sea-level static, no lapse)",
        effect: "A pure statistic: ignores drag and aerodynamics other than CLmax. Quick but least physical.",
        source: "Scholz, Aircraft Design, HAW Hamburg, Ch. 5 (Loftin 1980).",
        related: &["method.mattingly", "method.torenbeek"],
        doc: RB,
        ..E
    },
    Topic {
        key: "method.raymer",
        title: "Raymer method",
        summary: "Raymer's chapter 5 takeoff-parameter and landing-distance sizing.",
        equation: "Takeoff: W/S = TOP sigma CL_TO (T/W) or (hp/W), Eqs. 5.8/5.9, TOP from Fig. 5.4, CL_TO = CLmax/1.21\nLanding: S = 5 (W/S) / (sigma CLmax) + Sa, Eq. 5.11 (metric, W/S in kg/m2), Sa = 183 m, x0.66 ground portion with reverse thrust",
        effect: "Takeoff uses statistical curves rather than a force balance, so it ignores friction, drag and rotation inputs. Cruise, climb, turn and stall use the master equation, which is the same physics as Raymer's Eqs. 5.2, 5.3 and 5.6.",
        pitfalls: "The Fig. 5.4 curves are straight-line fits digitised from the printed chart, good to roughly 5 to 10 percent in distance. Distances shorter than the fit's intercept are reported as impossible. The FAR balanced-field lines, catapult and arrested-landing cases are not implemented.",
        source: "Raymer, Aircraft Design: A Conceptual Approach, 6th ed., Ch. 5, Eqs. 5.8, 5.9, 5.11 and Fig. 5.4.",
        related: &["method.mattingly", "method.torenbeek", "method.loftin"],
        doc: RB,
        ..E
    },
    Topic {
        key: "method.nicolai",
        title: "Nicolai method",
        summary: "Nicolai and Carichner's takeoff-parameter and landing-parameter sizing.",
        equation: "Takeoff: S_TO = 20.9 (W/S)/(sigma CLmax (T/W)) + 69.6 sqrt((W/S)/(sigma CLmax)), Eq. 6.3 (ft, psf), 50 ft obstacle, mu = 0.03\nLanding: S_L = 79.4 (W/S)/(sigma CLmax) + 50/tan(theta_app), Eq. 6.5, theta_app = 3 deg",
        effect: "Takeoff gives a static T/W directly from W/S and CLmax. Propeller takeoff, cruise, climb, turn, Ps and stall use the master equation.",
        pitfalls: "The takeoff fit assumes a jet, a 50 ft obstacle and a rolling friction of 0.03, so mu and obstacle inputs are ignored. Distances shorter than 69.6 sqrt(W/S/(sigma CLmax)) cannot be met at any thrust and are reported as impossible.",
        source: "Nicolai and Carichner, Fundamentals of Aircraft and Airship Design, Vol. 1, Ch. 6, Eqs. 6.3 and 6.5.",
        related: &["method.mattingly", "method.raymer", "method.torenbeek"],
        doc: RB,
        ..E
    },
    Topic {
        key: "method.roskam",
        title: "Roskam method",
        summary: "Roskam's Part I takeoff and landing correlations for FAR 23 and FAR 25 airplanes.",
        equation: "Props (FAR 23): TOP23 = (W/S)(W/P)/(sigma CLmax), s_TOG = 4.9 TOP23 + 0.009 TOP23^2 (Eq. 3.4), s_TO = 8.134 TOP23 + 0.0149 TOP23^2 (Eq. 3.6); landing s_L = 0.5136 Vs^2 (Eq. 3.14)\nJets (FAR 25): s_TOFL = 37.5 (W/S)/(sigma CLmax (T/W)) (Eq. 3.8); landing s_FL = 0.3 VA^2, VA = 1.3 Vs (Eq. 3.16)",
        effect: "Takeoff gives P/W (propellers) or T/W (jets) directly from W/S and CLmax; landing gives a maximum wing loading from the stall speed the distance allows. Cruise, climb, turn, Ps and stall use the master equation.",
        pitfalls: "These are statistical correlations for FAR 23 and 25 airplanes, in ft, lb, hp and knots, with large scatter in the source charts. Propellers get the FAR 23 forms and jets the FAR 25 forms regardless of certification. A takeoff constraint with an obstacle height uses the total distance over 50 ft (props); a landing distance is the FAR 23 total distance (props) or the FAR 25 field length (jets). Reverse thrust, military ground runs (Eq. 3.9) and catapult limits are not implemented.",
        source: "Roskam, Airplane Design Part I: Preliminary Sizing of Airplanes, Ch. 3, Eqs. 3.2 to 3.8, 3.14 and 3.16.",
        related: &["method.mattingly", "method.raymer", "method.nicolai"],
        doc: RB,
        ..E
    },
    // ---- Layouts ---------------------------------------------------------------------
    Topic {
        key: "layout.conventional",
        title: "Conventional layout",
        summary: "Baseline wing, fuselage and tail; all deltas are 1.",
        effect: "The user's aero and mass inputs are taken as the conventional baseline; other layouts apply explicit deltas to them.",
        related: &["layout.canard", "lift.none"],
        doc: RB,
        ..E
    },
    Topic {
        key: "layout.canard",
        title: "Canard",
        summary: "Foreplane in front: more induced drag and a lift penalty from trim, slightly less tail mass.",
        equation: "K1 x1.05, CLmax x0.95 to 0.97, fixed mass x0.98",
        effect: "Direction is from Torenbeek Sec. 4.3 and 6.4.1; the numbers are PLACEHOLDERS.",
        pitfalls: "Override each delta in the [layout] table once you have data.",
        source: "Torenbeek 2013 Sec. 4.3, 6.4.1 (direction only).",
        related: &["layout.conventional", "layout.tandem_wing"],
        doc: RB,
        ..E
    },
    Topic {
        key: "layout.tandem_wing",
        title: "Tandem wing",
        summary: "Two lifting wings in tandem: higher trimmed clean CLmax.",
        equation: "CLmax clean x1.055 (trimmed, +4 to 7%), flap effectiveness x0.98",
        effect: "Clean CLmax from Torenbeek Sec. 6.6. The flap effectiveness value and the CD0, K1 and mass factors are PLACEHOLDERS.",
        source: "Torenbeek 2013 Sec. 6.6.",
        related: &["layout.canard", "layout.conventional"],
        doc: RB,
        ..E
    },
    Topic {
        key: "layout.joined_wing",
        title: "Joined wing",
        summary: "Fore and aft wings joined into a diamond: lighter wing structure, a little less induced drag.",
        equation: "K1 x0.93 (span efficiency 1.05 to 1.10), wing mass x0.80, CLmax clean x1.055",
        effect: "Values from Torenbeek Sec. 6.6 and 6.6.1: tip-jointed span efficiency 1.05 to 1.10, structure savings of 20 to 35% (the low end is used), trimmed CLmax +4 to 7%. CD0 and fixed-mass factors are PLACEHOLDERS.",
        source: "Torenbeek 2013 Sec. 6.6, 6.6.1.",
        related: &["layout.tandem_wing", "layout.box_wing"],
        doc: RB,
        ..E
    },
    Topic {
        key: "layout.box_wing",
        title: "Box wing",
        summary: "Two wings closed by tip fins: the lowest theoretical induced drag, with a heavier, draggier airframe.",
        equation: "K1 x0.685 (= 1/1.46), CD0 x1.08, wing mass x1.10, fixed mass x0.95",
        effect: "The K1 factor is the theoretical span efficiency of Torenbeek Fig. 6.1 for an optimum lift distribution, so it is the best case. CD0, CLmax and mass factors are PLACEHOLDERS.",
        source: "Torenbeek 2013 Fig. 6.1.",
        related: &["layout.joined_wing", "layout.tandem_wing"],
        doc: RB,
        ..E
    },
    Topic {
        key: "layout.flying_wing",
        title: "Flying wing",
        summary: "Tail-less all-wing aircraft: much lower CD0 and higher K1, lower CLmax, much lower fixed mass.",
        equation: "CD0 x0.41, K1 x1.57 (derived: CD0 = CL*/(2 L/D), K = CD0/CL*^2)",
        effect: "The CD0 and K1 factors are derived from Torenbeek Table 5.2 (transport class). Mass and CLmax factors are PLACEHOLDERS.",
        source: "Torenbeek 2013 Table 5.2 and Sec. 5.1.",
        related: &["layout.blended_wing_body", "aero.cd0", "aero.k1"],
        doc: RB,
        ..E
    },
    Topic {
        key: "layout.blended_wing_body",
        title: "Blended wing body",
        summary: "Integrated body and wing: large CD0 reduction, higher K1.",
        equation: "CD0 x0.47, K1 x1.32 (derived from Torenbeek Table 5.2)",
        effect: "Other factors (CLmax, mass) are PLACEHOLDERS.",
        source: "Torenbeek 2013 Table 5.2.",
        related: &["layout.flying_wing", "layout.conventional"],
        doc: RB,
        ..E
    },
    Topic {
        key: "layout.twin_boom",
        title: "Twin boom",
        summary: "Two tail booms: slightly more wetted area and structure.",
        equation: "CD0 x1.06, fixed mass x1.04, empty fraction x1.02",
        effect: "Values are PLACEHOLDERS.",
        source: "Torenbeek Sec. 6.7 (bending-moment direction only).",
        related: &["layout.conventional"],
        doc: RB,
        ..E
    },
    Topic {
        key: "lift.none",
        title: "No special lift system",
        summary: "Conventional runway takeoff and landing.",
        effect: "No hover or STOL constraint is added and no lift-system mass is carried. Pick another lift system to add those requirements.",
        related: &["lift.stol", "layout.conventional"],
        ..E
    },
    Topic {
        key: "lift.stol",
        title: "STOL",
        summary: "Short takeoff and landing through powered or blown high lift; adds takeoff and landing roll constraints.",
        equation: "CLmax x1.30, delta CD0 +0.004, lift-system mass 0.02, roll limit 300 m",
        effect: "All five numbers are PLACEHOLDERS. The roll limit applies to both takeoff and landing.",
        related: &["constraint.takeoff_roll", "constraint.landing_roll"],
        doc: RB,
        ..E
    },
    Topic {
        key: "lift.lift_plus_cruise",
        title: "Lift plus cruise (VTOL)",
        summary: "Separate lift rotors for hover plus a cruise propulsor; hover appears as a lift-unit mass fraction.",
        equation: "P/W_hover = margin sqrt(DL / 2 rho) / FM",
        symbols: &[("margin", "hover thrust margin, 1.2 placeholder"), ("DL", "disk loading, 500 N/m2 placeholder"), ("FM", "figure of merit, 0.7 placeholder")],
        effect: "Lift units at 2000 W/kg (placeholder) add mass. Actuator-disk theory is textbook, not from the project's books.",
        related: &["lift.tiltrotor", "lift.vectored_thrust"],
        doc: RB,
        ..E
    },
    Topic {
        key: "lift.tiltrotor",
        title: "Tiltrotor",
        summary: "Rotors shared between hover and cruise; adds a hover floor on installed power loading.",
        equation: "P/W >= margin sqrt(DL / 2 rho) / FM",
        effect: "The hover floor can dominate the diagram at low wing loading. Tilt mechanism mass 0.06 is a placeholder.",
        related: &["lift.lift_plus_cruise", "lift.vectored_thrust"],
        doc: RB,
        ..E
    },
    Topic {
        key: "lift.vectored_thrust",
        title: "Vectored thrust",
        summary: "Harrier-type jet with a shared engine; adds a hover floor T/W >= margin.",
        equation: "T/W >= hover margin (1.2 placeholder)",
        effect: "A horizontal line on the diagram. Vectoring hardware mass 0.03 is a placeholder.",
        related: &["lift.tiltrotor", "lift.lift_plus_cruise"],
        doc: RB,
        ..E
    },
    // ---- Military extras (report only) -----------------------------------------------
    Topic {
        key: "mil.survivability",
        title: "Survivability first look (RCS and IR)",
        summary: "A rough radar cross section from simple shapes, the detection range it implies, and an optional IR intensity. Report only.",
        equation: "plate 4 pi A^2/l^2 · cylinder 2 pi a L/l · sphere pi a^2 · dihedral 8 pi a^4/l^2 · R = R_ref (s/s_ref)^(1/4)",
        symbols: &[
            ("A", "flat plate area, m2"),
            ("a, L", "cylinder radius and length, m"),
            ("l", "radar wavelength, m (0.03 m at 10 GHz)"),
            ("s", "RCS in m2; dBsm = 10 log10(s)"),
        ],
        typical: "Untreated non-stealth fighter about 10 dBsm nose-on; B-52 about 20 dBsm; B-1B about 0 dBsm; stealth design -20 to -10 dBsm (Raymer Ch. 8).",
        effect: "Add a [survivability] section (and optionally [survivability.ir]). The aircraft is split into a fuselage cylinder, vertical tails, aligned wing edges, an inlet, dihedral corners, a sphere and the external stores, each with a lobe about its specular direction, summed as power. The table gives nose, beam, tail, all-aspect and peak RCS and the radar detection range. Shaping and RAM credits (dB) are inputs, and fin cant moves the tail spike out of the horizontal plane. Detection range scales with the fourth root of RCS, so 16 times less RCS halves the range. IR uses Planck band radiance of the nozzle and plume, range scaling with the square root of intensity.",
        pitfalls: "Rust-only post-processing: it never feeds the constraint diagram, the sizing or the optimizer. Components add without phase, lobes are averaged over the lobe width, and the edge term is an order-of-magnitude placeholder. Use it to compare shaping choices, not to quote a signature. Real values are classified; do not treat the output as one.",
        source: "AIAA Aerospace Design Engineer's Guide, Sec. 8 Radar Cross Section (primitives, sphere, plate, cylinder, radar equation, design guidelines); Raymer, Aircraft Design, Ch. 8 RCS discussion and Figs. 8.16 and 8.17; Nicolai and Carichner; acd-core survivability module.",
        related: &["mil.stores"],
        ..E
    },
    Topic {
        key: "mil.stores",
        title: "Stores and weapons-bay sizing",
        summary: "Total store mass, internal bay size and the drag area of external stores from a list of weapons and tanks. Report only.",
        equation: "bay length = longest column of stores x (1 + clearance) · CD0 increment = (D/q) / S_ref",
        symbols: &[
            ("D/q", "drag area of the external stores, m2: count x (CD x frontal area x interference + pylon drag area)"),
            ("S_ref", "wing reference area at the design point, m2"),
        ],
        typical: "Built-in table: AIM-9X, AIM-120C, Mk-82, GBU-12, GBU-38 and GBU-31 JDAM, with public dimensions (rounded; check your variant).",
        effect: "[[stores]] rows give name, count, mass, length, diameter and carriage (internal or external). Internal stores are packed into columns across the bay (abreast) with a clearance; the bay length, width, height and volume follow. External stores give a drag area and a CD0 increment you can add to Aerodynamics. External stores also add to the RCS estimate, internal ones do not.",
        pitfalls: "Report only: the sizing still uses masses.payload, and the drag increment is not added to the polar automatically, so the optimizer and constraint diagram are unchanged. The frontal drag coefficient (0.30), pylon drag area and interference factor are assumptions, set in [store_options]. Bay doors, ejector racks and structure are not sized.",
        source: "Raymer Sec. 9.5 Weapons Carriage and Ch. 12 Miscellaneous Drags (D/q, Figs. 12.24 to 12.26), Table 15.3; Nicolai and Carichner Fig. 13.24; store dimensions from public USAF and US Navy fact sheets.",
        related: &["mil.survivability"],
        ..E
    },
    // ---- Weight models ---------------------------------------------------------------
    Topic {
        key: "buildup.components",
        title: "Component weight buildup",
        summary: "An optional Class II breakdown of empty weight into structure, propulsion, systems and equipment lines from a published method.",
        equation: "W_empty = sum of component weights (lb), e.g. Raymer GA: Eqs. 15.46 to 15.59",
        symbols: &[
            ("method", "raymer_ga, raymer_transport, raymer_fighter, roskam_part5, torenbeek, nicolai or nicolai_light_utility"),
            ("from_sizing", "when true, gross weight, wing area and thrust or power are taken from the solved design point"),
            ("inputs", "the method's own geometry and system inputs, in the books' units (lb, ft2, ft; Torenbeek in N and m2)"),
        ],
        typical: "Add a [component_weights] section with method, from_sizing = true and a [component_weights.inputs] table. See examples/component_weights_gaa.toml.",
        effect: "The table groups lines by structure, propulsion, systems and equipment with subtotals and percent of the buildup total, and compares the total with the sized empty weight. It is reported only: it does not change the sizing.",
        pitfalls: "Each method is calibrated for its own aircraft class. A large gap to the sized empty weight usually means the simple-model masses or the geometry inputs need calibrating. Inputs the method requires and from_sizing does not supply must be given by hand; unknown input names are rejected.",
        source: "acd-core component_weights module; equations from Raymer, Roskam Part V, Torenbeek and Nicolai as cited on each line.",
        related: &["buildup.reading", "weights.raymer", "weights.roskam"],
        ..E
    },
    Topic {
        key: "buildup.stability",
        title: "Static stability (design level)",
        summary: "Tail sizing, neutral point, static margin and the main stability derivatives of the sized aircraft, checked against textbook ranges.",
        equation: "SM = (x_np - x_cg)/MAC;  Cm_alpha = -CLa_total SM;  x_np from Raymer Eq. 16.9 (power off)",
        symbols: &[
            ("class", "picks typical tail volume coefficients (Raymer Table 6.4) and the static margin band"),
            ("cg_mac", "CG as a fraction of the MAC; the static margin follows from it"),
            ("htail_volume / vtail_volume", "tail volume coefficients; 0 takes the class value"),
            ("aileron_chord_ratio, elevator_chord_ratio, rudder_chord_ratio", "control surface chord over surface chord; 0 takes the class value (Raymer Table 6.5, aileron 0.20 to 0.25)"),
            ("aileron_span_inner / aileron_span_outer", "aileron span stations as fractions of the semispan; helix angle p b/2V = Cl_da delta_a/|Cl_p| is checked against 0.07 (0.09 fighters)"),
        ],
        typical: "Add a [stability] section. See examples/stability_light.toml. Transports 5 to 10 % margin, light aircraft up to about 19 %.",
        effect: "Reported only: it does not change the constraint diagram or the optimizer. A negative margin, Cn_beta <= 0 or Cl_beta >= 0 is a failure; other values outside the textbook range are flagged.",
        pitfalls: "Power-off and rigid. Propeller, inlet, flap and ground effects are not included, so leave extra margin. Cl_beta has the dihedral term only: run the AVL tool for a vortex-lattice check of the same geometry. Control surfaces are handbook ratios plus a strip-integral aileron effectiveness (viscous factor 0.8 is a placeholder; no adverse yaw, reversal, engine-out or rotation sizing).",
        source: "Raymer Ch. 6 (Sec. 6.6, Table 6.5, Fig. 6.3) and 16; Roskam Part II Table 8.3b; Nicolai Ch. 21 and 23; Nelson, Flight Stability and Automatic Control, Ch. 2, 3 and 5; docs/workflow/stability.md.",
        related: &["buildup.components", "tools.verified"],
        doc: "workflow/stability.md",
    },
    Topic {
        key: "buildup.performance",
        title: "Performance charts (payload-range, Ps map)",
        summary: "Payload-range diagram and a specific excess power map over altitude and Mach, computed from the sized design.",
        equation: "R = (V/c)(L/D) ln(Wi/Wf) (Raymer Eq. 17.23);  Ps = V (T - D)/W (Raymer Eqs. 17.87 to 17.89)",
        symbols: &[
            ("A: max payload", "sized payload and sized fuel at the sized takeoff weight"),
            ("B: max fuel", "tank-limited fuel, payload traded off one for one at the same takeoff weight"),
            ("C: ferry", "no payload, tank-limited fuel"),
            ("Ps", "m/s at takeoff weight, 1 g, sea-level static installed thrust or power with the project lapse and drag polar"),
        ],
        typical: "Nothing to set: any feasible project with a cruise segment gets the payload-range chart, and every feasible project gets the Ps map.",
        effect: "Reported only: it does not change the sizing. The CLI prints the corner points, the report draws both charts, and --out writes payload_range.csv and ps_map.csv.",
        pitfalls: "PLACEHOLDER: tank capacity is 1.3 times the sized fuel, so points B and C are indicative until a tank model exists. All fuel beyond the fixed and climb segments flies the first cruise segment. The Ps map uses a single weight (takeoff) and load factor (1 g); blank cells are above the clean lift limit.",
        source: "Raymer Ch. 17; docs/workflow/performance-charts.md.",
        related: &["buildup.stability"],
        doc: "workflow/performance-charts.md",
    },
    Topic {
        key: "buildup.balance",
        title: "Weight and balance (CG envelope)",
        summary: "Component stations, loading cases and the CG envelope of the sized aircraft, with forward and aft CG limits from trim and the minimum static margin.",
        equation: "x_cg = sum(W_i x_i) / sum(W_i);  aft limit = x_np - SM_min;  forward limit from Raymer Eq. 16.7 trim",
        symbols: &[
            ("mac_le_station", "station of the MAC leading edge, same datum as every item"),
            ("[[balance.empty]]", "empty-weight groups: fraction of the sized empty weight, station or mac_frac"),
            ("[[balance.crew]] / [[balance.payload]] / [[balance.fuel_tank]]", "crew and payload as fraction of masses.payload or absolute mass; tanks burn in the listed order"),
            ("cm_wing, tail_cl_min", "PLACEHOLDER trim inputs for the forward limit"),
        ],
        typical: "Add a [balance] section next to [stability]. See examples/balance_light.toml. Roskam Part II Table 10.3: CG travel 0.06 to 0.27 MAC for single-engine aircraft.",
        effect: "Reports the loading sequence, the most forward and most aft CG over every crew, payload and fuel state, and the envelope plot. A CG outside a limit is a failure. It does not change the sizing.",
        pitfalls: "Stations are inputs, not computed from a layout. The forward limit is a trim estimate (power, fuselage and ground effect dropped) with placeholder Cm_w and tail CL; nosewheel, pull-up and slapdown limits are not checked. Pitch plane only.",
        source: "Roskam Part II Ch. 10 (Table 10.1b, Fig. 10.2, Table 10.3); Raymer Sec. 15.3 and Fig. 15.1; Raymer Eqs. 16.7 and 16.9 to 16.11; docs/workflow/balance.md.",
        related: &["buildup.stability", "buildup.components"],
        doc: "workflow/balance.md",
    },
    Topic {
        key: "buildup.multimission",
        title: "Multi-mission envelope",
        summary: "Several named missions (ferry, strike, training) closed at one design point; the heaviest sets the aircraft takeoff weight.",
        equation: "W0 = max over missions of W0_i(W/S, T/W);  S = W0 g / (W/S)",
        symbols: &[
            ("[[alt_mission]]", "name, optional payload and fuel_reserve_factor, and [[alt_mission.segments]] in the same form as [[mission]]"),
            ("driver", "the mission with the largest takeoff weight; the others have slack"),
        ],
        typical: "Add [[alt_mission]] tables to a project. See examples/multimission_trainer.toml.",
        effect: "Reported only: the CLI prints the per-mission table, the report shows it, and --out writes multimission.csv. The constraint design point is the primary mission's, so it does not change solution.design.",
        pitfalls: "The design point is not re-optimised for a heavier alternate mission, and constraint weight fractions are the same for every mission. Re-run with the heavy mission as primary to see the shifted optimum.",
        source: "Fuel-fraction sizing of Raymer Ch. 6 and Roskam Part I Ch. 2 applied per mission; docs/workflow/multi-mission.md.",
        related: &["buildup.balance"],
        doc: "workflow/multi-mission.md",
    },
    Topic {
        key: "buildup.landing_gear",
        title: "Landing gear checks",
        summary: "Static load split on the nose and main gear over the CG range, tip-back and overturn angles, tail and wingtip clearance, statistical tire sizing and a tire pressure flotation first look.",
        equation: "main = W Na/B;  nose = W Mf/B;  braking = 10 H W/(g B);  tire = A Ww^B (in, lb);  tan psi = H/d",
        symbols: &[
            ("B, H", "wheel base and static CG height above the ground"),
            ("Na, Mf", "nose gear to aft CG, main gear to forward CG (Raymer Fig. 11.6)"),
            ("psi", "lateral overturn angle seen from the rear, at most 55 deg (50 rough field)"),
            ("rotation_angle_deg", "PLACEHOLDER attitude the tail must clear, 10 to 15 deg"),
        ],
        typical: "Add a [landing_gear] section next to [balance]. See examples/landing_gear_light.toml. Nose load 8 to 15 percent of the weight (5 to 20 percent allowed), tip-back angle at least 15 deg, overturn angle at most 55 deg, wingtip roll clearance above 5 deg.",
        effect: "Reports the load split at the most forward and aft CG, wheel loads with the optional 7 percent FAR 25 and growth margins, the statistical main and nose tire size, the angles and a pass or fail for each criterion. It does not change the sizing.",
        pitfalls: "Static, first-look geometry: stations and heights are inputs, not computed from a layout. Tire sizes are statistical (Raymer Table 11.1): choose a catalog tire. Bicycle and tandem gear, shock energy, propeller clearance and ACN/PCN pavement loading are not modelled; the tire pressure check uses Roskam Part IV Table 2.3 and does not apply above 10,000 lb per strut.",
        source: "Raymer Sec. 11.3, Table 11.1, Eqs. 11.1 to 11.4; Roskam Part II Figs. 9.1a and 9.1b; Roskam Part IV Fig. 2.48 and Table 2.3; docs/workflow/landing-gear.md.",
        related: &["buildup.balance"],
        doc: "workflow/landing-gear.md",
    },
    Topic {
        key: "weights.simple",
        title: "Simple weight model",
        summary: "Placeholder closure from a fixed fraction, wing mass per area and engine specific loading.",
        equation: "W0 = Wpayload / (1 - f_fuel - f_fixed - cw g/(W/S) - (T/W)/(T/W)_engine)",
        effect: "Depends on both axes, so it produces a surface with a true interior minimum. Closed form, so the surface sweeps quickly in parallel.",
        pitfalls: "User-calibrated. Replace with Raymer, Roskam or your own data once available.",
        related: &["mass.fixed_fraction", "mass.wing_mass_per_area", "mass.engine_specific", "surface.reading"],
        doc: RB,
        ..E
    },
    Topic {
        key: "weights.raymer",
        title: "Raymer statistical weights",
        summary: "Empty-weight fraction as a power law in takeoff weight, by aircraft class.",
        equation: "We/W0 = A W0^C Kvs",
        symbols: &[("A, C", "class constants (metric A for kg)"), ("Kvs", "1.04 for variable sweep, composite factor 0.95")],
        effect: "All 16 classes of the book table are available; raymer_custom takes your own A and C. W0 closes by fixed-point iteration.",
        pitfalls: "The regression does not depend on W/S or T/W. Optional reference_* fields add the wing and engine mass difference from a reference point. Component (advanced) regressions are not implemented.",
        source: "Raymer, Aircraft Design 6th ed., Table 3.1 (numbered chapter 3 in the copy read).",
        related: &["weights.roskam", "weights.simple"],
        doc: RB,
        ..E
    },
    Topic {
        key: "weights.roskam",
        title: "Roskam Class I weights",
        summary: "Empty weight from a log-linear regression on takeoff weight, by aircraft class.",
        equation: "log10 WE = (log10 WTO - A) / B   (weights in lb)",
        effect: "Ten classes are implemented; roskam_custom takes your own A and B. The twin-engine propeller row reproduces the book's Example 1 (7,900 lb to about 4,900 lb).",
        pitfalls: "Other table rows were not reliable in the copy read and are not implemented.",
        source: "Roskam, Airplane Design Part I, Eq. (2.16) and Table 2.15.",
        related: &["weights.raymer", "weights.simple"],
        doc: RB,
        ..E
    },
    // ---- Objectives and trade study -------------------------------------------------
    Topic {
        key: "objective.takeoff_weight",
        title: "Objective: takeoff weight",
        summary: "Minimise W0, the default.",
        effect: "Usually the best single proxy for cost.",
        related: &["pareto.trade_study", "objective.fuel_weight"],
        ..E
    },
    Topic {
        key: "objective.empty_weight",
        title: "Objective: empty weight",
        summary: "Minimise the empty mass of the airframe, engines and systems.",
        effect: "Tracks acquisition cost better than W0 when fuel is cheap.",
        related: &["pareto.trade_study"],
        ..E
    },
    Topic {
        key: "objective.fuel_weight",
        title: "Objective: fuel weight",
        summary: "Minimise mission fuel mass.",
        effect: "Pulls the design toward lower wing loading and higher L/D, away from the minimum-weight point.",
        related: &["pareto.trade_study", "mission.cruise"],
        ..E
    },
    Topic {
        key: "objective.wing_area",
        title: "Objective: wing area",
        summary: "Minimise reference wing area (for example for hangar or deck size).",
        effect: "Pulls the design toward high wing loading and against the landing and stall limits.",
        related: &["pareto.trade_study", "overview.kpi.wing_area"],
        ..E
    },
    Topic {
        key: "objective.installed_power",
        title: "Objective: installed thrust or power",
        summary: "Minimise sea-level static thrust (N) or power (W) of the installed engines.",
        effect: "Pulls the design along the envelope toward its lowest point.",
        related: &["pareto.trade_study"],
        ..E
    },
    Topic {
        key: "pareto.trade_study",
        title: "Pareto trade study",
        summary: "Finds the designs where no objective can improve without another getting worse.",
        effect: "Candidates are feasible (W/S, T/W) pairs, either grid cells above the boundary or points on it, that close the weight sizing. All chosen metrics are minimised and the non-dominated set is computed in parallel. A weighted-sum sweep gives the same front in a scalarised form.",
        pitfalls: "Weighted sums find only the convex part of a front. With one objective the front collapses to a single point.",
        source: "acd-core pareto.rs module docs.",
        related: &["objective.takeoff_weight", "objective.fuel_weight", "surface.reading"],
        ..E
    },
    Topic {
        key: "pareto.requirements_trade",
        title: "Requirements trades",
        summary: "What +100 nmi of range, +0.1 Mach or 100 ft less takeoff distance costs in takeoff weight, fuel, wing area, thrust and cost.",
        equation: "elasticity = (dW0 / W0) / (dx / x)\nmarginal cost = d metric / d requirement, per natural step",
        symbols: &[
            ("x", "the requirement being changed (range, Mach, payload, a distance, a constraint value)"),
            ("W0", "sized takeoff weight"),
        ],
        effect: "`acd trade` changes one requirement at a time, re-solves the whole project with the ordinary solver and reads the sized design back. A sweep gives a table and CSV per requirement; the ranking probes each baseline by plus and minus a few percent and orders the requirements by the size of their elasticity, so unlike requirements (feet, knots, kilograms) can be compared.",
        pitfalls: "One requirement at a time: interactions are not captured. A point where no design closes is flagged INFEASIBLE, not dropped. The slope is local; a constraint that is not active at the design point shows zero cost until the sweep crosses its break point.",
        source: "acd-core trade.rs module docs; cost is Raymer DAPCA IV (Ch. 18).",
        related: &["pareto.trade_study", "mdo.sensitivities", "mdo.cost"],
        doc: "workflow/requirements-trades.md",
        ..E
    },
    // ---- OpenMDAO --------------------------------------------------------------------
    Topic {
        key: "mdo.openmdao",
        title: "OpenMDAO optimizer",
        summary: "A gradient-based optimizer in a Python child process that returns multipliers and sensitivities the grid search cannot.",
        effect: "The Rust engine stays the default solver. OpenMDAO adds gradient-based optimization (SciPy SLSQP by default; COBYLA and others selectable with --set optimizer=...), Lagrange multipliers of the constraints, post-optimal sensitivities, and Pareto and parametric studies. The project is sent as JSON over stdio.",
        pitfalls: "Needs Python 3.10+ with OpenMDAO unless a bundled runtime is present (Windows releases bundle one); set ACD_PYTHON or ACD_MDO_ENGINE otherwise.",
        source: "acd-mdo crate docs; python/acd_mdo/optimize.py.",
        related: &["mdo.multipliers", "mdo.sensitivities", "pareto.trade_study"],
        doc: RB,
        ..E
    },
    Topic {
        key: "mdo.multipliers",
        title: "Lagrange multipliers",
        summary: "Price of each binding constraint in objective units per unit of normalised margin.",
        effect: "Only active constraints carry a multiplier. A large value says relaxing that requirement pays off most.",
        pitfalls: "g <= 0 is feasible. Normalised margin, not physical units.",
        source: "python/acd_mdo/report.py.",
        related: &["mdo.openmdao", "overview.kpi.driver"],
        ..E
    },
    Topic {
        key: "mdo.sensitivities",
        title: "Post-optimal sensitivities",
        summary: "Change in the optimum objective per unit change of each input.",
        equation: "elasticity = (d objective / d input) x input / objective",
        effect: "Elasticity is the percentage change in the objective per 1% change in the input, with re-optimisation implied (envelope theorem). Inputs are in SI.",
        related: &["mdo.openmdao", "mdo.multipliers"],
        ..E
    },
    // ---- Tools and reports -----------------------------------------------------------
    Topic {
        key: "tools.analysis",
        title: "Analysis tools",
        summary: "Drives higher-fidelity programs you install yourself; nothing is bundled and nothing runs automatically.",
        effect: "Each run writes an input deck into its own work directory, runs the executable, and parses what it can. Results contain only what the tool really provides. Span, area and masses come from the optimal design point; aspect ratio, taper, sweep and material come from [tools.inputs].",
        pitfalls: "You point the app at your own installs. Check results against your own hand calculation before relying on them.",
        source: "docs/external-tools.md.",
        related: &["tools.verified", "report.export"],
        doc: ET,
        ..E
    },
    Topic {
        key: "tools.openmdao",
        title: "OpenMDAO analysis tools",
        summary: "Python analysis packages (OpenAeroStruct, pyCycle, Dymos, OpenConcept) run on the sized design through the OpenMDAO engine.",
        effect: "The list comes from the engine, so a tool appears here when it is registered in acd_mdo.analysis. Each tool reads the sized design point and the planform in [tools.inputs], plus its own [tools.NAME] table in the project file. Results are shown as key numbers (in your unit system), tables and warnings. Unknown keys in [tools.NAME] are errors, not silently ignored.",
        pitfalls: "Needs Python with the tool's package installed (shown as not installed otherwise; pip install it into the interpreter named in the Python field). Runs can take from seconds to minutes and use their own thread, so the app stays responsive. A tool result is a higher-fidelity check of one design point, not a replacement for the sizing result.",
        source: "docs/analysis-tools.md; python/acd_mdo/analysis.",
        related: &["tools.suggest", "tools.oas", "mdo.openmdao", "tools.analysis"],
        doc: AT,
        ..E
    },
    Topic {
        key: "tools.suggest",
        title: "Copy suggested values into the project",
        summary: "Writes the tool's suggested inputs (such as aero.k1 and masses.wing_mass_per_area) into the project so every tab uses them.",
        effect: "Only keys that exist in the project are written, and the changed project must still validate; anything else is listed as skipped. The project is marked modified and re-solved, and you can undo by editing the field or reloading the file.",
        pitfalls: "Suggested values come from one analysed design point. After a large change of wing area or planform, run the tool again before trusting them.",
        source: "docs/analysis-tools.md.",
        related: &["tools.openmdao", "tools.oas"],
        doc: AT,
        ..E
    },
    Topic {
        key: "tools.oas",
        title: "OpenAeroStruct (oas)",
        summary: "Coupled vortex-lattice aerodynamics and wing-box structure of the sized wing at cruise and at a manoeuvre.",
        effect: "Reports the induced-drag factor k1 and span efficiency, cruise L/D, aeroelastic deflection, yield margin at the manoeuvre and a wing mass to compare with masses.wing_mass_per_area. Options (material, panels, load factor, objective) are in [tools.oas]; the planform is in [tools.inputs].",
        pitfalls: "Beam-tube structure and vortex lattice: k1 is a lower bound of real induced drag (no fuselage or tail), the wing mass is a primary-structure estimate scaled by wing_weight_ratio. Check the converged flag.",
        source: "Jasa, Hwang and Martins, OpenAeroStruct, 2018; docs/analysis-tools.md.",
        related: &["tools.openmdao", "tools.suggest"],
        doc: AT,
        ..E
    },
    Topic {
        key: "tools.pycycle",
        title: "pyCycle (pycycle)",
        summary: "A thermodynamic engine cycle model that gives thrust, fuel flow and a thrust lapse table for the sized engine.",
        effect: "Replaces the lapse and TSFC assumptions of the sizing with a cycle calculation: thrust and SFC over Mach and altitude, shown as a table. Settings are in [tools.pycycle].",
        pitfalls: "Needs the om-pycycle package (the PyPI name pycycle is a different project). Component efficiencies are assumptions; treat the lapse as a model, not engine data.",
        source: "NASA pyCycle; docs/analysis-tools.md.",
        related: &["tools.openmdao", "tools.suggest"],
        doc: AT,
        ..E
    },
    Topic {
        key: "tools.dymos",
        title: "Dymos (dymos)",
        summary: "Trajectory optimization: the mission flown as an optimal-control problem on the sized aircraft.",
        effect: "Gives the optimal climb, cruise and descent profile, time and fuel, shown as key numbers and a trajectory table, to compare with the closed-form mission segments. Settings are in [tools.dymos].",
        pitfalls: "Needs an optimizer that handles the collocation problem; results depend on the grid and bounds. A non-converged run is flagged in the warnings.",
        source: "Dymos documentation; docs/analysis-tools.md.",
        related: &["tools.openmdao"],
        doc: AT,
        ..E
    },
    Topic {
        key: "tools.openconcept",
        title: "OpenConcept (openconcept)",
        summary: "Conceptual-design mission analysis with electric and hybrid propulsion models.",
        effect: "Flies the sized aircraft over a mission with OpenConcept's propulsion and weight components, giving fuel or energy burn, battery mass and mission time. Settings are in [tools.openconcept].",
        pitfalls: "Component models are simplified; check the mission definition and the propulsion architecture against your concept.",
        source: "Brelje and Martins, OpenConcept; docs/analysis-tools.md.",
        related: &["tools.openmdao"],
        doc: AT,
        ..E
    },
    Topic {
        key: "tools.cfd_polar",
        title: "CFD drag polar (SU2)",
        summary: "SU2 runs the sized wing at several angles of attack and fits CD0 and K1; Apply stores them as the project's CFD polar.",
        effect: "With a CFD polar present, its CD0 and K1 replace the Aerodynamics values in the constraint diagram, the Pareto sweep and the optimizer. Lift limits and takeoff flap drag still come from Aerodynamics.",
        pitfalls: "Wing only, inviscid Euler: friction is estimated, and fuselage, tail and nacelle drag are not included. Re-run after big geometry changes, or fit a response surface with `acd tools su2-doe` so the optimizer can vary the wing.",
        source: "docs/external-tools.md, SU2 CFD polar.",
        related: &["tools.verified", "tools.analysis"],
        doc: ET,
        ..E
    },
    Topic {
        key: "tools.verified",
        title: "Verified versus template tools",
        summary: "CalculiX and MYSTRAN run a real beam model and SU2 a CFD wing polar (all partly verified); ASWING, DUST and MBDyn write skeleton decks only.",
        effect: "CalculiX gives tip deflection and peak von Mises stress, MYSTRAN tip deflection. ASWING, DUST and MBDyn are templates: you must complete the deck, and flutter, divergence, CL and CD come only from your scan rules.",
        pitfalls: "Partial verification is not full validation.",
        source: "docs/external-tools.md, table of tools.",
        related: &["tools.analysis"],
        doc: ET,
        ..E
    },
    Topic {
        key: "report.export",
        title: "Reports and export",
        summary: "Export the solved design as HTML, CSV or JSON.",
        effect: "Reports show what was solved, including the effective aero model and constraint list after layout deltas. PDF and Excel are not implemented yet.",
        related: &["guide.quick_tour", "layout.conventional"],
        doc: RB,
        ..E
    },
    // ---- Loads and structures --------------------------------------------------------
    Topic {
        key: "loads.vn",
        title: "V-n diagram",
        summary: "The load factor the airframe may see at each equivalent airspeed.",
        equation: "n_stall = 0.5 rho0 V^2 CLmax / (W/S)\ndn_gust = Kg Ude V a / (498 (W/S))   (W/S in lb/ft2, V in kt)",
        symbols: &[
            ("VA", "maneuvering speed, where the stall line meets the maneuver limit"),
            ("VB, VC, VD", "gust, design cruise and dive speed (EAS)"),
            ("Kg", "gust alleviation factor"),
            ("Ude", "design gust velocity (66, 50, 25 ft/s at VB, VC, VD under FAR 23)"),
        ],
        typical: "Limit +3.8 / -1.52 g for normal-category light aircraft, +2.5 to +3.5 g for transports, +7.5 / -3 g for fighters.",
        effect: "The shaded polygon is the maneuver envelope; the dashed lines are the positive and negative gust load factors. The outer of the two sets the limit load factor (yellow lines), and ultimate is limit times 1.5 (red dashed). Hover the plot for the speed and load factor.",
        pitfalls: "Report only: the sizing does not use these loads. VC defaults are your input, not a computed requirement. Speeds are equivalent airspeed (EAS), not true airspeed.",
        source: "Raymer ch. 14 and FAR 23.333 to 23.341 as implemented in acd-core loads.rs.",
        related: &["loads.structures", "loads.subsystems"],
        doc: "",
    },
    Topic {
        key: "loads.structures",
        title: "Wing box and fuselage shell",
        summary: "First-pass material the limit load needs in the wing box caps and the fuselage skin.",
        equation: "A_cap = M_ult / (h F_tu)   (at each span station, Schrenk lift distribution)",
        symbols: &[
            ("M_ult", "bending moment at ultimate load"),
            ("h", "box depth"),
            ("F_tu", "ultimate (or yield, when it governs) strength"),
        ],
        effect: "Root cap area is the largest area, at the wing root; bending material is the cap volume times density; the wing box weight adds the non-optimum factor for ribs, webs and fasteners. The fuselage shell takes the larger skin thickness of bending and cabin pressure.",
        pitfalls: "A conceptual estimate for comparing configurations, not a stress analysis. The limit load factor comes from the V-n diagram unless [structures] sets n_limit.",
        source: "Nicolai wing box method and Schrenk distribution, as implemented in acd-core structures.rs.",
        related: &["loads.vn"],
        doc: "",
        ..E
    },
    Topic {
        key: "loads.subsystems",
        title: "Subsystems summary",
        summary: "Fuel CG travel, peak electrical and hydraulic demand, and thermal heat load.",
        effect: "Fuel CG travel is the x location of the fuel centre of gravity from full tanks to the end of the burn, which feeds balance checks. The electrical peak is the largest phase load in kVA; the hydraulic peak is the largest flow in L/min; the heat load is the sum of the thermal sources in kW.",
        pitfalls: "Report only, and shown only when the project has a [subsystems] table with the matching section.",
        source: "Raymer ch. 10 and 15, Roskam Part IV, as implemented in acd-core subsystems.rs.",
        related: &["loads.vn"],
        doc: "",
        ..E
    },
    // ---- Aircraft database ----------------------------------------------------------
    Topic {
        key: "fleet.database",
        title: "Aircraft database",
        summary: "About 450 historical aircraft, from light singles to tiltrotors, with the loadings that designers compare against.",
        effect: "Filter by class, propulsion, first-flight year or name, sort the table by any loading, and plot any two quantities against each other. Hover a point for the aircraft's numbers and source, click it to pin the full details. Your open design appears as a star, so you can see which historical aircraft it resembles.",
        typical: "Wing loading of single-engine piston aircraft is 500 to 1600 N/m2; jet fighters 2300 to 6400; airliners 3700 to 6300. Thrust-to-weight is 0.2 to 0.4 for transports and 0.3 to 0.6 for fighters.",
        pitfalls: "The numbers are approximate public data (infoboxes that cite manufacturer and operator figures). Weights differ between variants and over a type's life, and a few entries mix variants. Verify against the manufacturer's data before relying on a value. The UAV and tiltrotor classes are small.",
        source: "Wikipedia aircraft infoboxes, CC BY-SA 4.0 (article and revision id on every entry); tools/aircraft_db/spot_checks.md; Roskam Part I Tables 2.3 to 2.12; Raymer Ch. 3 and 6.",
        related: &["fleet.regression", "fleet.percentile", "diagram.reading"],
        doc: "workflow/aircraft-database.md",
        ..E
    },
    Topic {
        key: "fleet.overlay",
        title: "Historical aircraft on the diagram",
        summary: "Real aircraft of one class drawn as translucent points on the constraint diagram, at their wing loading and thrust or power loading.",
        effect: "Points far from your design point show where the class has actually lived: a design above every point asks for more thrust than any historical aircraft of that class had; one far to the right has a higher wing loading than any of them. Hover a point for the aircraft and its source. Only points inside the plot window are drawn.",
        typical: "Jet fighters cluster around W/S 2300 to 6400 N/m2 and T/W 0.3 to 0.6; light piston singles around 500 to 1600 N/m2 and 11 to 19 W/N.",
        pitfalls: "Historical T/W is the dry static rating at take-off weight; the diagram's loading is the value your sizing needs at sea level, so compare them as a guide, not as a limit. The values are approximate public data.",
        source: "docs/workflow/aircraft-database.md; Raymer Ch. 5 (matching-diagram comparisons); Roskam Part I Ch. 3.",
        related: &["fleet.database", "fleet.percentile", "diagram.reading"],
        doc: "workflow/aircraft-database.md",
        ..E
    },
    Topic {
        key: "fleet.regression",
        title: "Regression and prediction band",
        summary: "A least-squares line through the shown aircraft, straight on the chosen axes (log-log when both axes are logarithmic), with R2, residual sigma and a 95 percent band.",
        equation: "log10 y = a + b log10 x   (power law y = 10^a x^b)\nR2 = 1 - SSE/SST,  sigma = sqrt(SSE/(n-2))\nband: yhat +/- t(0.975, n-2) sigma sqrt(1 + 1/n + (u-ubar)^2/Suu)",
        symbols: &[
            ("R2", "Share of the variation explained by the line (1 is a perfect fit)."),
            ("sigma", "Residual standard deviation in the fitted variable; in natural-log units on a log axis (0.1 means about 10 percent scatter)."),
            ("band", "Where 95 percent of new aircraft of this kind would fall: it is a prediction band, wider than the confidence band of the line."),
        ],
        typical: "Empty fraction We/W0 falls slowly with W0: Raymer Table 3.1 gives exponents of -0.03 to -0.18 (jet transport -0.06, jet fighter -0.13, single-engine GA -0.18). The database fighters give about -0.13.",
        effect: "A design outside the band is unusual for the selected group, not necessarily wrong. Select one class before reading the fit: a mix of classes gives a wide, less useful band.",
        pitfalls: "Few points (UAVs, tiltrotors) give wide bands. Correlation is not causation, and the data include variants of the same design, so the points are not fully independent.",
        source: "Raymer Ch. 3, Table 3.1; Roskam Part I Sec. 2.4 (log10 W0 = A + B log10 We); standard linear regression (e.g. Montgomery, Peck, Vining).",
        related: &["fleet.database", "fleet.percentile"],
        doc: "workflow/aircraft-database.md",
    },
    Topic {
        key: "fleet.percentile",
        title: "Where my design sits",
        summary: "Percentile and z-score of the sized design among the selected historical aircraft, for take-off mass, wing loading, thrust or power loading, empty fraction and wing area.",
        equation: "percentile = 100 (peers below + half the ties) / peers\nz = (ln value - mean ln peers) / std ln peers",
        symbols: &[
            ("typical", "Between the 10th and 90th percentile of the peers."),
            ("high / low", "Outside that range but inside the peers' extremes and within 2 sigma."),
            ("outlier", "Beyond every peer, or more than 2 sigma from the log-normal fit."),
        ],
        effect: "A design at the 99th percentile of thrust-to-weight needs a reason (a requirement that drives it); an unexplained outlier is more often an input mistake than an invention. Peers default to fixed-wing aircraft with the same engine kind; choose a class on the left for a sharper test.",
        pitfalls: "The design's loading is the sizing result at sea level; historical values are rated static values. Peers of very different size or era make the comparison weak: narrow the class and years.",
        source: "docs/workflow/aircraft-database.md; Raymer Ch. 5 and 6 (use of historical trends).",
        related: &["fleet.database", "fleet.regression", "overview.kpi.driver"],
        doc: "workflow/aircraft-database.md",
        ..E
    },
    // ---- Design versions -------------------------------------------------------------
    Topic {
        key: "versions.overview",
        title: "Versions and snapshots",
        summary: "Save a named snapshot of the design, change it, and compare any two versions or restore an old one.",
        effect: "A snapshot stores the project text, a note, tags and the solved result, in a folder named after the project file (<project>.acd-snapshots) next to it. Snapshots form a history: saving after restoring an older version starts a branch. Ctrl+Shift+S saves a quick snapshot from any tab; the app also keeps an automatic one before it replaces a lot of your inputs (a CFD polar, a restore).",
        pitfalls: "Snapshots are separate from undo: undo steps are lost when you close the app, snapshots are not. A project that was never saved keeps its snapshots in your config folder until you save it.",
        source: "docs/workflow/versions.md.",
        related: &["versions.compare", "versions.causes"],
        doc: "workflow/versions.md",
        ..E
    },
    Topic {
        key: "versions.compare",
        title: "Comparing two versions",
        summary: "A and B choose what to compare; the working copy can be either side.",
        effect: "Results shows how every output moved with bars scaled to 50 %. Diagram overlay draws both constraint diagrams on one plot. Inputs changed lists each field that differs. What caused it replays the changes one at a time.",
        pitfalls: "Results of old snapshots are the ones stored when they were saved; use Re-solve if the app's models changed since.",
        related: &["versions.results", "versions.inputs", "versions.diagram", "versions.causes"],
        ..E
    },
    Topic {
        key: "versions.results",
        title: "Result changes",
        summary: "Objective, masses, wing loading, thrust loading and sizing outputs for A and B, with the change and the percentage.",
        effect: "Green marks an improvement (less mass, less fuel), red a penalty, blue a change that is neither good nor bad (wing loading, T/W). The bar saturates at 50 %. Component masses appear when the project has a component weight buildup.",
        related: &["versions.margins"],
        ..E
    },
    Topic {
        key: "versions.margins",
        title: "Constraint margins",
        summary: "Headroom of each requirement at the design point, as a share of what the design provides.",
        equation: "margin = (available - required) / available",
        symbols: &[("available", "design thrust (or power) loading, or the wing-loading ceiling of a stall or landing limit"), ("required", "what that constraint needs at the design wing loading")],
        effect: "0 % means the constraint sets the design (it drives the sizing). A drop towards 0 % between A and B means a requirement became more critical; a driver change means a different constraint now binds.",
        related: &["overview.kpi.driver", "constraint.master_equation"],
        ..E
    },
    Topic {
        key: "versions.diagram",
        title: "Diagram overlay",
        summary: "Both constraint diagrams on one plot: dashed lines are A, solid lines are B.",
        effect: "Each constraint keeps its colour in both versions. The envelope is grey for A and green for B; the arrow joins the two design points so you can see how the optimum moved along the diagram.",
        related: &["diagram.reading", "versions.compare"],
        ..E
    },
    Topic {
        key: "versions.inputs",
        title: "Inputs changed",
        summary: "Every field that differs, grouped by section, compared by value.",
        effect: "The compare ignores comments, key order and number formatting, and treats 5000 ft and 1524 m as the same value. Constraints are matched by name, so reordering them is not a change; an added, removed, enabled or disabled constraint is called out on top. Values are shown in the project's unit system.",
        pitfalls: "A renamed constraint appears as one removed and one added.",
        related: &["versions.compare", "units.system"],
        ..E
    },
    Topic {
        key: "versions.causes",
        title: "What caused the change",
        summary: "How much of a result change each changed input is responsible for, with the leftover shown as interaction.",
        equation: "share_i = 1/2 [ f(A + c_i) - f(A) ] + 1/2 [ f(B) - f(B - c_i) ]\nresidual = f(B) - f(A) - sum(share_i)",
        symbols: &[("f", "the solved result (objective, fuel, W/S, ...)"), ("c_i", "one changed input, applied alone"), ("A, B", "the two versions")],
        effect: "Each change is replayed from A towards B and undone from B, and the two estimates are averaged. The bars of the waterfall add up from A to B; the hatched bar is the interaction between inputs (a heavier payload costs more at higher drag), so the shares plus that bar always equal the total. With two changes the split is exact.",
        pitfalls: "A large hatched bar means the inputs interact strongly and no single input explains the change. A share marked infeasible means that input alone breaks the design. With many changes the replays are merged by constraint or section.",
        related: &["versions.compare"],
        doc: "workflow/versions.md",
        ..E
    },
    // ---- Uncertainty and robust design ----------------------------------------------
    Topic {
        key: "uncertainty.overview",
        title: "Uncertainty analysis",
        summary: "Propagate doubt in the inputs through the solver to see how sure the design is.",
        equation: "",
        typical: "Drag 5 to 8 percent, weight constants 5 to 8 percent, SFC 5 percent.",
        effect: "Each input you mark uncertain gets a distribution. Every sample is solved like the constraint diagram, so you see the spread of the lightest design, which constraint drives it, and how likely a chosen (W/S, T/W) is to meet every requirement.",
        pitfalls: "The distributions are your judgement; presets are starting points, not data. Methods and weight models are not sampled.",
        source: "docs/theory/uncertainty.md",
        related: &["uncertainty.feasibility", "uncertainty.robust", "uncertainty.inputs"],
        doc: "theory/uncertainty.md",
        ..E
    },
    Topic {
        key: "uncertainty.inputs",
        title: "Uncertain inputs",
        summary: "Pick the parameters that are not known exactly and give each a distribution.",
        equation: "",
        typical: "",
        effect: "Normal: sd. Lognormal: sd, mean kept at the nominal, never negative. Uniform: half width. Triangular: low, mode, high offsets. Relative spreads are percentages of the nominal value; absolute ones use the parameter's SI unit. Strictly positive parameters are kept positive and efficiencies are capped at 1.",
        pitfalls: "Leaving out a parameter does not make it certain in reality, it makes the result silent about it.",
        source: "Wichura AS 241 for the inverse normal; truncation by inverse CDF.",
        related: &["uncertainty.correlation", "uncertainty.sampling"],
        doc: "theory/uncertainty.md",
        ..E
    },
    Topic {
        key: "uncertainty.correlation",
        title: "Correlation",
        summary: "Inputs that move together, such as CD0 and K1, can be linked.",
        equation: "",
        typical: "",
        effect: "Correlations use a Gaussian copula: the number you enter is the normal-score correlation, and the Spearman rank correlation of the samples is (6/pi) asin(rho/2). Contradictory sets are rejected.",
        pitfalls: "Sobol indices assume independent inputs and are skipped when correlations exist.",
        source: "docs/theory/uncertainty.md",
        related: &["uncertainty.sensitivity"],
        doc: "theory/uncertainty.md",
        ..E
    },
    Topic {
        key: "uncertainty.sampling",
        title: "Sampling",
        summary: "Latin hypercube or Monte Carlo, seeded so the same seed gives the same numbers.",
        equation: "",
        typical: "2000 samples for a first look, 10000 for a report.",
        effect: "Latin hypercube puts one sample in every slice of every input and converges faster for means; Monte Carlo is plain random sampling. The result does not depend on the number of threads.",
        pitfalls: "Probabilities near 0 or 1 need many samples: the relative error of a failure probability p is sqrt((1-p)/(N p)).",
        source: "McKay, Beckman and Conover 1979.",
        related: &["uncertainty.convergence"],
        doc: "theory/uncertainty.md",
        ..E
    },
    Topic {
        key: "uncertainty.reliability",
        title: "Reliability target",
        summary: "The share of cases in which the design must meet every constraint.",
        equation: "",
        typical: "90 to 99 percent.",
        effect: "The robust design is placed so that this share of the samples is feasible. 95 percent means 19 of 20 worlds work.",
        pitfalls: "Higher reliability costs mass; see the penalty on the robust card.",
        source: "",
        related: &["uncertainty.robust", "uncertainty.feasibility"],
        doc: "theory/uncertainty.md",
        ..E
    },
    Topic {
        key: "uncertainty.feasibility",
        title: "Probability of feasibility",
        summary: "The chance that a fixed (W/S, T/W) meets every constraint when the inputs vary.",
        equation: "P(W/S, T/W) = Pr[ T/W_req(W/S) <= T/W and W/S <= ceiling ]",
        typical: "",
        effect: "A point on the nominal envelope is feasible about half the time. The map colours every point of the plane; the white line is where the target reliability is reached. Click the map to test another point. Violation bars show which constraint fails.",
        pitfalls: "The interval is the 95 percent Wilson interval of the sampling error, not model error.",
        source: "docs/theory/uncertainty.md",
        related: &["uncertainty.robust", "uncertainty.map"],
        doc: "theory/uncertainty.md",
        ..E
    },
    Topic {
        key: "uncertainty.map",
        title: "Feasibility map",
        summary: "Green is safe, red is not; the white line is the reliability target.",
        equation: "",
        typical: "",
        effect: "Read it like the constraint diagram: moving up (more thrust) and left (lower wing loading) raises the chance. The gap between the dashed nominal envelope and the white line is the margin the uncertainty costs.",
        pitfalls: "The map shows feasibility only, not mass. Use the robust card for the lightest point that reaches the target.",
        source: "",
        related: &["diagram.reading", "uncertainty.feasibility"],
        doc: "theory/uncertainty.md",
        ..E
    },
    Topic {
        key: "uncertainty.mass",
        title: "Mass distribution",
        summary: "How the takeoff mass of the lightest design varies across the samples.",
        equation: "",
        typical: "",
        effect: "The shaded bars are the 5 to 95 percent range. The orange line is the nominal design, the green line the mean. The fixed-design view shows the mass of one particular aircraft in each possible world.",
        pitfalls: "",
        source: "",
        related: &["uncertainty.sensitivity"],
        doc: "theory/uncertainty.md",
        ..E
    },
    Topic {
        key: "uncertainty.drivers",
        title: "Constraint drivers",
        summary: "Which requirement sets the design in how many samples.",
        equation: "",
        typical: "",
        effect: "A constraint that drives only a few percent of samples matters less than one that drives most of them. The violation list shows which constraints a fixed design misses.",
        pitfalls: "",
        source: "",
        related: &["overview.kpi.driver"],
        doc: "theory/uncertainty.md",
        ..E
    },
    Topic {
        key: "uncertainty.sensitivity",
        title: "Sensitivity",
        summary: "Which inputs move the mass the most.",
        equation: "S1 = Var(E[Y | X]) / Var(Y)",
        typical: "",
        effect: "The tornado shows mean mass for the lowest and highest 10 percent of each input. Rank correlation measures monotonic influence; the variance share is the first-order share of mass variance. Spend effort on the top inputs.",
        pitfalls: "Influence depends on the spread you gave: a wide distribution on a minor input looks important.",
        source: "Saltelli 2010; Jansen 1999.",
        related: &["uncertainty.correlation"],
        doc: "theory/uncertainty.md",
        ..E
    },
    Topic {
        key: "uncertainty.convergence",
        title: "Convergence",
        summary: "Shows whether the sample is large enough.",
        equation: "",
        typical: "",
        effect: "The band is the 95 percent interval of the running mean mass and of the feasibility probability. When both are flat and narrow, more samples change nothing you would act on.",
        pitfalls: "Latin hypercube bands are conservative.",
        source: "",
        related: &["uncertainty.sampling"],
        doc: "theory/uncertainty.md",
        ..E
    },
    Topic {
        key: "uncertainty.robust",
        title: "Robust design",
        summary: "The lightest (W/S, T/W) that meets the reliability target.",
        equation: "min J(m0(W/S, T/W)) subject to Pr[all constraints met] >= R",
        typical: "",
        effect: "For each W/S the smallest loading feasible in the target share of samples is found, the mass of that aircraft is averaged over the samples (or mean + k sigma, or a percentile), and W/S is optimised. An independent sample set validates the reliability.",
        pitfalls: "The in-sample reliability is slightly optimistic; quote the validation figure.",
        source: "Nemirovski and Shapiro 2006 (sample-average approximation).",
        related: &["uncertainty.reliability", "uncertainty.feasibility"],
        doc: "theory/uncertainty.md",
        ..E
    },
    // ---- Reference -------------------------------------------------------------------
    // ---- Layout and OML ---------------------------------------------------------------
    Topic {
        key: "oml.layout",
        title: "Layout and outer mold line",
        summary: "From the sizing result to a complete airframe: wing, tail, fuselage, engines, gear, balance and the area rule.",
        effect: "The Layout / OML tab turns the sized design point (takeoff mass, wing area, installed thrust or power, cruise Mach) into a full airframe model: planforms and sections, a fuselage with compartments, engines or rotors, landing gear, internal fuel volume, mass and balance, and for fast designs an area-rule check. The wing is placed along the fuselage so that the aft-most centre of gravity gives the requested static margin. Every number shown carries its source (a statistical table, a formula, or the sizing).",
        pitfalls: "The layout is a first-pass conceptual geometry from statistical rules. It is not a structural, aerodynamic or regulatory check; compare it with your own references before relying on it. Settings you change here live in this tab only and are not saved with the project file yet.",
        source: "Raymer, Aircraft Design: A Conceptual Approach, ch. 4 to 7, 10, 11 and 16; Roskam Aircraft Design Parts II to IV; Torenbeek, Synthesis of Subsonic Airplane Design. Implementation: crates/acd-oml.",
        related: &["oml.modes", "oml.canvas", "oml.exports"],
        ..E
    },
    Topic {
        key: "oml.modes",
        title: "Automatic and guided modes",
        summary: "Automatic lays out everything at once; guided walks through eight stages and lets you approve each.",
        effect: "Automatic mode shows the finished layout; open any stage in the left column to read its results and sources and to override choices. Guided mode steps through Wing, Tail, Fuselage, Propulsion, Gear, Internal and CG, Area rule and OML. The drawing and panels appear stage by stage. Edit a stage, then Approve and continue; click an approved stage to go back, which asks you to re-approve the stages after it.",
        pitfalls: "Both modes use the same design code, so the same overrides give the same airframe. Guided mode only changes what is revealed and when you can edit.",
        related: &["oml.layout", "oml.class"],
        ..E
    },
    Topic {
        key: "oml.class",
        title: "Aircraft class",
        summary: "Selects the statistical tables for fuselage length, tail volumes, aspect ratio, fineness and tires.",
        effect: "The class is inferred from design Mach, engine type and takeoff mass unless you choose one. It sets the starting values for most automatic choices: Raymer Table 6.3 fuselage length, Table 6.4 tail volume coefficients, a typical aspect ratio and fineness ratio, and Table 11.1 tire sizes.",
        pitfalls: "A wrong class gives plausible but wrong defaults. A UAS has no table of its own and uses the single-engine general-aviation fuselage line.",
        source: "Raymer Tables 6.3, 6.4 and 11.1; Roskam Part II.",
        related: &["oml.fuselage", "oml.tail"],
        ..E
    },
    Topic {
        key: "oml.wing",
        title: "Wing planform",
        summary: "Aspect ratio, sweep, taper, thickness, twist, dihedral and vertical position of the main wing.",
        effect: "Area comes from sizing. Aspect ratio starts at the class value. Sweep comes from the Korn drag-divergence relation for subsonic cruise and from the Mach angle for supersonic dash. Taper follows the Torenbeek rule, thickness is chosen against the drag-divergence Mach number, and the NACA section gets thin-airfoil camber for the cruise lift coefficient.",
        pitfalls: "Raising aspect ratio saves induced drag and lengthens the span; sweep delays compressibility drag but raises structural weight. Tiltrotor span is set by rotor clearance, so low aspect ratios there may be overridden by the rotors.",
        source: "Raymer ch. 4; Torenbeek ch. 10 (Korn equation); Raymer Table 4.2 for dihedral.",
        related: &["oml.aspect_ratio", "oml.sweep", "oml.taper", "oml.tc", "oml.wing_position"],
        ..E
    },
    Topic {
        key: "oml.aspect_ratio",
        title: "Wing aspect ratio",
        summary: "Span squared over area. The class table gives the starting value; override it to see the span change.",
        effect: "AR = b^2 / S. A glider is near 25, a fighter near 3.5, a transport near 9. Higher AR cuts induced drag (CDi = CL^2 / (pi AR e)) but makes a longer, heavier wing.",
        pitfalls: "Changing AR here changes the geometry only; the sizing result (wing area, weight) is not re-run. Use the Editor tab to change inputs that the sizing depends on.",
        source: "Raymer Table 4.1; Roskam Part II.",
        related: &["oml.wing"],
        ..E
    },
    Topic {
        key: "oml.taper",
        title: "Taper ratio",
        summary: "Tip chord over root chord.",
        effect: "The default follows 0.2 (2 - sweep in radians) of Torenbeek, near 0.3 for a swept wing and near 0.45 for an unswept one. Lower taper moves lift inboard and saves structure, but tips stall first and tip chords get small.",
        pitfalls: "Very low taper gives a tip Reynolds number that is too small for the airfoil assumed.",
        source: "Torenbeek, Synthesis of Subsonic Airplane Design, ch. 5.",
        related: &["oml.wing"],
        ..E
    },
    Topic {
        key: "oml.sweep",
        title: "Wing sweep",
        summary: "Quarter-chord sweep angle in degrees.",
        effect: "Sweep is picked so the drag-divergence Mach number (Korn) is a margin above cruise, or from the Mach angle when the design flies supersonic. Forward sweep is allowed but not sized for aeroelastic effects.",
        pitfalls: "Sweep moves the aerodynamic centre aft along the span, so the layout re-solves the wing position for the static margin when you change it.",
        source: "Torenbeek ch. 10; Raymer ch. 4.",
        related: &["oml.wing"],
        ..E
    },
    Topic {
        key: "oml.tc",
        title: "Wing thickness ratio",
        summary: "Mean thickness over chord.",
        effect: "Thicker wings are lighter and hold more fuel, thinner wings delay drag rise. The default is chosen from the design Mach number with the Korn relation. The report shows the resulting NACA designation.",
        pitfalls: "Wing tank volume scales with t/c, so a thinner wing moves fuel into the fuselage and can fail the fuel check.",
        source: "Torenbeek ch. 10; Raymer ch. 10 for tank volume.",
        related: &["oml.wing", "oml.fuel"],
        ..E
    },
    Topic {
        key: "oml.twist",
        title: "Wing twist",
        summary: "Tip twist in degrees, nose up positive.",
        effect: "Washout (negative twist) starts the stall inboard and trims the span loading toward elliptic. The default comes from Raymer ch. 4.",
        source: "Raymer ch. 4.",
        related: &["oml.wing"],
        ..E
    },
    Topic {
        key: "oml.dihedral",
        title: "Wing dihedral",
        summary: "Upward angle of the wing in degrees; negative is anhedral.",
        effect: "Defaults follow Raymer Table 4.2 by wing position and sweep: low wings have more dihedral, high wings less or anhedral. It adds roll stability.",
        source: "Raymer Table 4.2.",
        related: &["oml.wing", "oml.wing_position"],
        ..E
    },
    Topic {
        key: "oml.wing_position",
        title: "Wing vertical position",
        summary: "High, mid or low on the fuselage.",
        effect: "High wings keep the fuselage low to the ground (cargo aircraft, UAS), low wings suit transports and light aircraft, mid wings suit fighters. The choice moves the wing root and the dihedral default, and it determines where the gear and engine pods can go.",
        source: "Raymer ch. 4 and 11.",
        related: &["oml.wing", "oml.dihedral"],
        ..E
    },
    Topic {
        key: "oml.tail",
        title: "Tail",
        summary: "Horizontal and vertical stabilizers sized by tail volume coefficients.",
        effect: "Horizontal tail area S_ht = Cht c_w S_w / L_ht and vertical tail area S_vt = Cvt b_w S_w / L_vt, where L is the distance from the wing quarter chord to the tail quarter chord. The coefficients come from Raymer Table 6.4 by class. Tail type chooses conventional, T-tail, V-tail, twin fin or none.",
        pitfalls: "Tail volume sets static stability and control power, but a longer arm shrinks the tail and lengthens the airplane.",
        source: "Raymer Eqs. 6.28 and 6.29, Table 6.4.",
        related: &["oml.tail_type", "oml.tail_volume"],
        ..E
    },
    Topic {
        key: "oml.tail_type",
        title: "Tail type",
        summary: "Conventional, T-tail, V-tail, twin fin or none.",
        effect: "A T-tail raises the horizontal tail out of the wing wake but adds weight and risks deep stall. A V-tail replaces both tails with two canted surfaces. Twin fins split the vertical area. With no horizontal tail the wing or canard layout supplies pitch control.",
        source: "Raymer ch. 6.",
        related: &["oml.tail"],
        ..E
    },
    Topic {
        key: "oml.tail_volume",
        title: "Tail volume coefficient",
        summary: "Horizontal (Cht) and vertical (Cvt) tail volume.",
        effect: "Cht = S_ht L_ht / (S_w c_w) and Cvt = S_vt L_vt / (S_w b_w). Typical values: fighters 0.4 and 0.09, transports 1.0 and 0.09, light aircraft 0.7 and 0.04. Raising them grows the tail and improves stability and control at a weight and drag cost.",
        source: "Raymer Table 6.4.",
        related: &["oml.tail"],
        ..E
    },
    Topic {
        key: "oml.fuselage",
        title: "Fuselage",
        summary: "Length from takeoff mass, section from fineness and contents, with labelled compartments.",
        effect: "Length L = a W0^C from Raymer Table 6.3 by class. The cross section is sized from fineness ratio (length over equivalent diameter) and from what must fit: crew, passengers, payload at the payload density, engine and internal fuel. Compartments are listed along the side view.",
        pitfalls: "A smaller fineness gives a short, fat body that is light but draggy.",
        source: "Raymer Table 6.3 and ch. 6; Roskam Part III.",
        related: &["oml.fuselage_length", "oml.fineness", "oml.crew", "oml.payload_density"],
        ..E
    },
    Topic {
        key: "oml.fuselage_length",
        title: "Fuselage length",
        summary: "Overall body length in metres.",
        effect: "Leave it automatic to use Raymer's statistical length for the class and takeoff mass. Override to test a longer body for more tail arm or more cargo volume.",
        source: "Raymer Table 6.3.",
        related: &["oml.fuselage"],
        ..E
    },
    Topic {
        key: "oml.fineness",
        title: "Fuselage fineness",
        summary: "Length over equivalent diameter.",
        effect: "Class defaults range from 6.5 (general aviation) to about 9.5 (transports and cargo aircraft). A higher fineness lowers drag for a given volume.",
        source: "Raymer ch. 6.",
        related: &["oml.fuselage"],
        ..E
    },
    Topic {
        key: "oml.crew",
        title: "Crew and passengers",
        summary: "Seat count that sizes the cockpit and cabin.",
        effect: "Crew and passengers set the cockpit length and the cabin cross section. Leave them automatic to use the class default.",
        source: "Raymer ch. 6.",
        related: &["oml.fuselage"],
        ..E
    },
    Topic {
        key: "oml.payload_density",
        title: "Payload bulk density",
        summary: "Density of the payload in kg per cubic metre.",
        effect: "The payload bay is sized as payload mass over this density. Dense cargo gives a short bay; bulky cargo gives a long one.",
        related: &["oml.fuselage"],
        ..E
    },
    Topic {
        key: "oml.propulsion",
        title: "Propulsion",
        summary: "Engines, inlets, nacelles and rotor disks laid out from installed thrust or power.",
        effect: "Engine count follows installed thrust or power. Mounts are buried with inlets, wing pods, aft fuselage pods, nose or wing tractor propellers, or a pusher. Rotors are sized from the disk loading in the project's layout settings.",
        pitfalls: "Engine mounts change the CG, the area distribution and the gear (nacelle ground clearance).",
        source: "Raymer ch. 10; Roskam Part II.",
        related: &["oml.engine_mount"],
        ..E
    },
    Topic {
        key: "oml.engine_mount",
        title: "Engine mount",
        summary: "Where the engines sit.",
        effect: "Buried engines save drag and suit fighters; under-wing pods suit transports and ease access; aft pods keep the wing clean; nose and wing tractors suit propeller aircraft; a pusher keeps the propeller out of the fuselage wake.",
        source: "Raymer ch. 10.",
        related: &["oml.propulsion"],
        ..E
    },
    Topic {
        key: "oml.gear",
        title: "Landing gear",
        summary: "Tricycle or taildragger gear placed against nose-load, tipback, overturn and tail-strike limits.",
        effect: "Nose gear takes 8 to 15 percent of the weight over the CG range; the tipback angle must be at least 15 degrees and larger than the takeoff rotation angle; the overturn angle must be at most 63 degrees. Tires come from the statistical fits for the load on one main wheel.",
        pitfalls: "Moving the wing or fuel changes the CG, which moves the gear. The layout iterates the two.",
        source: "Raymer ch. 11 and Table 11.1.",
        related: &["oml.balance"],
        ..E
    },
    Topic {
        key: "oml.balance",
        title: "Static margin and balance",
        summary: "The distance between the centre of gravity and the neutral point, as a share of the wing MAC.",
        effect: "SM = (x_np - x_cg) / MAC. The wing is positioned so the aft-most CG over the loading cases gives the target margin; the forward CG then has a larger margin. The neutral point includes the tail with downwash and the fuselage destabilizing moment of Munk. Positive is stable.",
        pitfalls: "A small margin gives light stick forces but needs good damping; a large margin needs more elevator power for rotation. Many fighters are relaxed or unstable on purpose and rely on the flight-control system.",
        source: "Raymer ch. 16; Roskam Part VI; Munk apparent-mass fuselage moment.",
        related: &["oml.cg_envelope", "oml.gear"],
        ..E
    },
    Topic {
        key: "oml.cg_envelope",
        title: "CG envelope",
        summary: "Mass and CG for each loading case.",
        effect: "Each row is a loading case. The bold rows are the forward and aft limits that set the static margin range and the gear check. The percent MAC column locates the CG on the wing mean aerodynamic chord.",
        source: "Raymer ch. 16.",
        related: &["oml.balance"],
        ..E
    },
    Topic {
        key: "oml.fuel",
        title: "Fuel volume check",
        summary: "Whether the fuel the sizing needs fits in the wing and fuselage.",
        effect: "Required volume is fuel mass over fuel density plus 3 percent. Wing tanks get 85 percent of the usable wing volume; any remainder goes into the fuselage, limited to 92 percent usable. When the total capacity is short, the design does not fit as laid out.",
        pitfalls: "A thin or small wing pushes fuel into the fuselage. A failing check means a larger or thicker wing, a longer fuselage, or less fuel.",
        source: "Raymer ch. 7 and 10.",
        related: &["oml.tc", "oml.balance"],
        ..E
    },
    Topic {
        key: "oml.area_rule",
        title: "Area rule",
        summary: "Cross-section area along the length compared with the ideal Sears-Haack body.",
        effect: "A(x) is the area cut by a plane normal to the axis: fuselage and nacelles from their sections, wing and tails from airfoil thickness. The ideal body of the same length and volume has the least wave drag, D/q = 128 V^2 / (pi L^4). Waisting scales the fuselage where the total exceeds the ideal, never below 80 percent of the section. It is on by default from Mach 0.95.",
        pitfalls: "A smooth area curve matters near Mach 1; for subsonic designs the plot is hidden by default.",
        source: "Whitcomb; Sears-Haack; Raymer ch. 12 and 14.",
        related: &["oml.fuselage"],
        ..E
    },
    Topic {
        key: "oml.canvas",
        title: "The three-view canvas",
        summary: "Live top, side and front views drawn from the model.",
        effect: "Top view has the nose at left and starboard down; side view has the nose at left; front view is seen from ahead. The circle with two dark quarters is the centre of gravity, the band shows the forward to aft CG range, and the triangle is the neutral point. The line on the wing is the mean aerodynamic chord. Tinted regions in the side view are compartments. Hover over the left views for a position read-out. Paper switches the drawing (and the SVG export) between light and dark.",
        related: &["oml.layout"],
        ..E
    },
    Topic {
        key: "oml.exports",
        title: "Exports",
        summary: "STL mesh, SVG three-view and OpenVSP script from the same model.",
        effect: "Files are named from the project and written into the folder you choose, on a background thread. STL is a binary triangle mesh of surfaces, bodies, rotors and gear. SVG is an A3 three-view with dimensions and a title block. The OpenVSP script rebuilds the airframe in OpenVSP; it is written but not run against OpenVSP in tests.",
        pitfalls: "Meshes are for visualization and tooling, not for certified geometry exchange.",
        related: &["oml.layout"],
        ..E
    },
    Topic {
        key: "units.system",
        title: "Units",
        summary: "All calculations are SI; the display can switch to imperial.",
        effect: "Inputs accept strings such as \"1500 ft\" or \"1000 ft/min\". Loading is in N/m2 for W/S and W/N for propeller power loading.",
        pitfalls: "Roskam equations use lb internally, per the book; the app converts.",
        related: &["glossary"],
        ..E
    },
    Topic {
        key: "glossary",
        title: "Glossary",
        summary: "Symbols and terms used across the app.",
        symbols: GLOSSARY,
        related: &["constraint.master_equation", "units.system"],
        ..E
    },
];
