# Layout and outer mold line

The sizing result is a set of numbers: takeoff weight, wing area, installed thrust or power, masses. The
`acd-oml` crate turns them into a **layout** (where everything is) and an **outer mold line**, or OML (the
skin of the aircraft as geometry). It is a conceptual-design first guess: it gives a consistent starting
airframe that you can look at, check for balance and gear geometry, and hand to a CAD, CFD or
vortex-lattice tool. It is not a substitute for a configuration study.

:::{admonition} Status
:class: note
{bdg-info}`partial` The layout engine is in the repository (`crates/acd-oml`) with layouts for the
conventional arrangements, the blended wing body, the joined wing and the box wing. The `acd oml` command
writes an STL mesh and a report; the SVG, STEP, IGES and OpenVSP exports exist in the crate but are not yet
options of the command (see the [workflow page](../workflow/layout-and-oml.md)). Many sizes are rules of
thumb; every one is flagged below.
:::

The pipeline runs in this order. Axes: $x$ aft from the nose, $y$ to starboard, $z$ up; SI units.

1. [Inputs](#oml-inputs): class, sizing masses, Mach numbers, overrides.
2. [Wing and airfoil](#oml-wing).
3. [Propulsion sizing](#oml-engines) (needed early, because buried engines size the fuselage).
4. [Fuel volume](#oml-fuel) and the [fuselage and compartments](#oml-fuselage).
5. [Tail volumes](#oml-tail), then [mass and balance](#oml-balance): the wing is moved along the
   fuselage until the aft centre of gravity (CG) meets the static margin target, and the tail is resized as
   the arm changes.
6. [Rotors, tilt and lift](#oml-rotors).
7. [Area rule](#oml-arearule) for transonic and supersonic designs.
8. [Landing gear](#oml-gear), placed from the CG range.

(oml-inputs)=
## Inputs and the aircraft class

`OmlInputs::from_solution` takes the solved design point: takeoff mass $W_0$, empty, fuel and payload mass,
wing structural mass, engine mass, wing area $S$, installed thrust or power, the layout and lift system, and
the maximum lift coefficient. From the project it also reads

* the **cruise Mach number** $M$ (the highest cruise-segment Mach of the mission, or the speed over the
  local speed of sound), and the **highest Mach number** $M_\text{max}$ in the constraints (a supersonic
  dash, for example); if there is no cruise segment, $M = \min(M_\text{max}, 0.8)$ but at least 0.15;
* the **cruise lift coefficient** $C_L = 0.97\,(W/S)/q$ with $q$ taken at a fixed density of 0.4 kg/m³
  and speed $a = 295$ m/s, clamped to 0.05 to 1.2. This is a rough number (altitude 11 km), not the
  mission's actual cruise condition.

The **aircraft class** selects the statistical tables. It comes from `[oml] class` or from the command
line; otherwise it is inferred: a jet at $M_\text{max} \ge 0.95$ is a *jet fighter*, a jet above 20 t a
*jet transport*, any other jet a *jet trainer*; a propeller aircraft above 8 t is a *twin turboprop*,
above 1.8 t a *general-aviation twin*, below that a *general-aviation single*. The class list (the snake_case
ids used in `[oml] class`): `sailplane`, `homebuilt`, `ga_single`, `ga_twin`, `agricultural`,
`twin_turboprop`, `flying_boat`, `jet_trainer`, `jet_fighter`, `mil_cargo_bomber`, `jet_transport`,
`uav_tactical`, `uav_male`, `uav_hale`.

(oml-wing)=
## Wing and airfoil

**Aspect ratio** comes from the class (a round number per class in the code, for example 3.5 fighter, 9
transport, 18 MALE UAS; Raymer Table 4.1 and Roskam Part II give the ranges these were taken from), or from
`aspect_ratio`.

**Thickness and sweep** depend on the Mach numbers, in this order:

| Condition | Rule |
|---|---|
| $M_\text{max} \ge 1.6$ / $\ge 1.2$ | mean $t/c$ = 0.04 / 0.05 |
| otherwise $M \ge 0.85$ / $\ge 0.7$ | mean $t/c$ = 0.10 / 0.11 |
| lower speeds | mean $t/c$ = 0.13 |
| $M_\text{max} \ge 1.2$ (supersonic) | leading-edge sweep from the Mach angle (below) |
| $0.6 \le M < 1.2$ | smallest quarter-chord sweep whose Korn drag-divergence Mach number clears $M + 0.02$ |
| $M < 0.6$ | unswept, taper 0.45 |

The **Korn equation** gives the drag-divergence Mach number of a swept wing section
({cite:t}`torenbeek2013`, ch. 10; Mason's form),

$$
M_{DD} = \frac{\kappa}{\cos\Lambda} - \frac{t/c}{\cos^2\Lambda} - \frac{C_L}{10\cos^3\Lambda},
$$

with $\kappa = 0.87$ for conventional sections (0.95 for supercritical sections; the code uses 0.87).
The search steps the sweep $\Lambda$ in 0.5 deg increments up to 45 deg. When the margin is large
($M_{DD} > M + 0.12$) and the thickness was not set by you, $t/c$ is raised in steps of 0.005 up to 0.14
as long as $M_{DD}$ stays at or above $M + 0.04$: a thicker wing is lighter.

**Supersonic leading-edge sweep.** For $M_\text{max} \ge 1.2$ the leading-edge sweep is
$\Lambda_\text{LE} = 0.75\,(90^\circ - \mu)$ with the Mach angle $\mu = \arcsin(1/M_\text{max})$, limited
to 25 to 60 deg. The factor 0.75 is a rule of thumb fitted to F-16, F-22 and Eurofighter; it is **not from
the textbooks**.

**Taper ratio** $\lambda = 0.2\,(2 - \Lambda_{c/4})$ with $\Lambda_{c/4}$ in radians, limited to 0.15 to
0.5 (a Torenbeek-style fit that follows the trend of Raymer Fig. 4.24). Leading-edge and quarter-chord
sweep are related by

$$
\tan\Lambda_\text{LE} = \tan\Lambda_{c/4} + \frac{1-\lambda}{A\,(1+\lambda)}.
$$

**Dihedral** follows Raymer Table 4.2 (the code uses the mid-range of each band):

| Wing | Low wing | Mid wing | High wing |
|---|---|---|---|
| Supersonic swept | +2.5 deg | −2.5 deg | −2.5 deg |
| Subsonic swept | +5 deg | 0 deg | −3.5 deg |
| Unswept civil | +6 deg | +3 deg | +1 deg |

**Twist** is −1 deg for fighters and trainers, −3 deg otherwise and −4 deg for a flying wing (all rules of
thumb); **incidence** is 0 deg for fighters and 2 deg otherwise. The root section is 15 % thicker and the
tip 15 % thinner than the mean $t/c$.

**Section.** The section is a NACA four-digit airfoil: the thickness distribution of Abbott and von
Doenhoff ({cite:p}`abbott1959`), closed trailing edge, with a camber line from the design section lift
coefficient. The wing's design lift coefficient is converted to a section value with simple sweep theory,
$c_l = C_L/\cos^2\Lambda_{c/4}$, then the camber (at 40 % chord, at most 6 %) is found from thin-airfoil
theory, $c_{l0} = -2\pi\,\alpha_{L0}$ with $\alpha_{L0} = -\tfrac1\pi\int_0^\pi \tfrac{dz}{dx}(\cos\theta - 1)\,d\theta$.
Supersonic designs get a symmetric section. The result is a name such as `NACA 0405`. It is a consistent
starting geometry, not a designed airfoil; use the XFOIL tool for polars of the chosen section.

**Lift-curve slope** used by the balance calculation is the Helmbold form of Raymer Eq. 12.6 with
$\eta = 0.95$:

$$
C_{L\alpha} = \frac{2\pi A}{2 + \sqrt{4 + \dfrac{A^2\beta^2}{\eta^2}\left(1 + \dfrac{\tan^2\Lambda_{c/4}}{\beta^2}\right)}},
\qquad \beta^2 = 1 - M^2 \ (\ge 0.01).
$$

(oml-engines)=
## Engines, inlets and propellers

Engine installation sizes (diameter, length, inlet area, airflow) of jets are **scaled from public data of real
engines** (F100, F404 and F110 for afterburning low-bypass turbofans; CFM56, CF6 and GE90 for high-bypass),
with the diameter proportional to the square root of thrust per engine $T$ in N. These are rules of thumb, **not
textbook equations**:

| Engine | Diameter | Length | Airflow ($T$ in N) |
|---|---|---|---|
| Afterburning turbofan | $0.0033\sqrt{T}$ | 4.3 diameters | $T/1100$ kg/s (specific thrust 1100 N·s/kg) |
| Dry turbofan or turbojet | $0.0041\sqrt{T}$ | 3.6 diameters | $T/700$ kg/s |
| High-bypass turbofan | nacelle 1.18 fan diameters; fan $0.0048\sqrt{T}$ | 2.6 fan diameters | $T/150$ kg/s |

The inlet face area is airflow over a mass flux of 180 kg/s/m² (density 1.1 kg/m³, 165 m/s, a face Mach
number of about 0.5); for a high-bypass fan it is 0.8 of the fan disk. A single buried engine gets a chin
inlet, two or more get side cheek inlets. The number of engines is not read from the project; it defaults to one or two from the thrust
(two above 250 kN, for a jet transport, or for a fighter above 150 kN) or the shaft power (two above 1 MW); set
`n_engines` to change it.

The **propeller diameter** is Raymer Eq. 10.23 in metric form,

$$
D_p = K_p\,P^{0.25},
$$

with $P$ in kW per engine and $K_p$ = 0.56, 0.52 and 0.49 for two, three and four or more blades (the
code assumes three blades). A wing-mounted tractor propeller is limited to half the wing semi-span (then a note
says to use more blades or a larger wing). The nacelle diameter is $0.18 D_p$ (at least 0.35 m).

**Mount defaults** by class: buried for fighter and trainer; pods under the wing for military cargo and (above 30 t)
jet transports; aft fuselage for small jet transports; wing tractors for turboprops and GA twins; nose
tractor otherwise (jets without another rule: aft fuselage). Override with `engine_mount`.

(oml-fuel)=
## Fuel volume

The required tank volume is $V = m_\text{fuel}/\rho_f \times 1.03$ (3 % for thermal expansion; Raymer ch. 10), with
$\rho_f$ = 800 kg/m³ for jet fuel and 720 kg/m³ for the aviation gasoline of small piston aircraft (below
600 kW). The wing tank is a box between 15 % and 65 % chord, 90 % of the local thickness, from the fuselage
side to 85 % of the semi-span, and only 85 % of it is usable (the usable fractions are Raymer ch. 10 rules of thumb). The wing is filled first; the rest goes in a
fuselage tank, which is sized with 92 % usable. If even that does not fit, the fuselage grows (the tank is a compartment of the
fuselage, see below), so the fuel check reports the volumes rather than failing.

(oml-fuselage)=
## Fuselage and compartments

**Length** is the statistical fit of Raymer Table 6.3, $L = a\,W_0^{\,C}$ with $W_0$ in kg and $L$ in m:

| Class | $a$ | $C$ | Class | $a$ | $C$ |
|---|---|---|---|---|---|
| Sailplane | 0.383 | 0.48 | Jet trainer | 0.333 | 0.41 |
| Homebuilt | 1.35 | 0.23 | Jet fighter | 0.389 | 0.39 |
| GA single | 1.6 | 0.23 | Military cargo / bomber | 0.104 | 0.50 |
| GA twin | 0.366 | 0.42 | Jet transport | 0.287 | 0.43 |
| Agricultural | 1.48 | 0.23 | UAS (all three) | 1.6 | 0.23 |
| Twin turboprop | 0.169 | 0.51 | Flying boat | 0.439 | 0.40 |

The UAS rows are not in the book; the single-engine GA line is used as the nearest. `fuselage_length`
replaces the fit.

**Cross-section** is a superellipse (exponent 2.3 for fighters and trainers, 2 otherwise) of equivalent
diameter $d = L/f$, where the fineness ratio $f$ is a class default (9 fighter, 7.5 trainer, 9.5 transport,
8.5 turboprop, 9 sailplane and MALE or HALE UAS, 8 tactical UAS, 6.5 otherwise; `fineness` overrides). Buried engines widen
and deepen the section to at least 1.15 engine diameters per engine abreast. The nose is a power-law
$r \propto (x/l_n)^p$ and the tail cone tapers to an end ratio set by the class (a buried engine's exhaust
sets it), with the rear fuselage swept up by a class factor.

**Compartments** are laid out from the nose, and their required lengths are summed; if the sum exceeds the
statistical length the fuselage is lengthened by up to 2 % over the sum and the diameter recomputed (12
iterations), otherwise the slack becomes cabin length (transports, cargo, GA) or free systems volume:

| Compartment | Length rule |
|---|---|
| Radome and avionics | 0.9 $d$ (fighter, trainer), 0.4 $d$ (others); engine length + 0.3 m for a nose engine |
| Cockpit | 2.3 m + 0.9 m per extra crew (fighter); 3.2 m (transports); $0.6 + 0.9\lceil\text{seats}/2\rceil$ m (others); none for a UAS |
| Payload bay | volume over $0.62 A_0$, $A_0$ the cross-section area; none for fighters (external stores) |
| Fuselage fuel tank | volume over $0.60 A_0$ |
| Engine bay (buried engines) | engine length + 0.3 m |
| Tail cone | class fraction of $L$ (10 % to 50 %), or half the engine length when buried |

Payload volume is cargo mass over a bulk density: 115 kg/m³ for passenger transports and GA, 170 for
military cargo and bombers, 250 for UAS, 300 otherwise (`payload_density`). Crew count is 0 for UAS, 2 for
trainers, GA twins, transports, turboprops and cargo aircraft, 1 for all others, at 95 kg each (`crew`). These are rules of
thumb; the compartment lengths are **not from the textbooks** (they follow the structure of Raymer ch. 6
and 10 but the numbers are chosen to give believable layouts).

(oml-tail)=
## Tail volumes

The empennage is sized from the tail volume coefficients of the class ({cite:t}`raymer2018` Table 6.4,
Eqs. 6.28 and 6.29):

$$
S_\text{HT} = \frac{C_\text{HT}\,\bar c_w\,S_w}{L_\text{HT}}, \qquad
S_\text{VT} = \frac{C_\text{VT}\,b_w\,S_w}{L_\text{VT}},
$$

where $\bar c_w$ is the wing mean aerodynamic chord, $b_w$ the span, and $L$ the moment arm from the
wing aerodynamic centre (25 % MAC) to the tail's. The arm depends on the tail root chord and so on the tail area,
so it is iterated six times from a starting value of half the fuselage length. Table 6.4 values used
(horizontal / vertical): sailplane 0.50 / 0.02, GA single 0.70 / 0.04, GA twin 0.80 / 0.07, twin
turboprop 0.90 / 0.08, jet trainer 0.70 / 0.06, jet fighter 0.40 / 0.09, military cargo or bomber
1.00 / 0.08, jet transport 1.00 / 0.09. UAS rows (0.60 / 0.04, 0.70 / 0.05, 0.70 / 0.04) are
not from the table: they are estimates in the range of the GA entries. Both coefficients can be overridden.

Variants: a T-tail takes 0.95 of both areas, a twin-fin (H-tail or twin boom) 0.95 of the horizontal area, a
V-tail is one surface of area $S_H + S_V$ canted by $\arctan\sqrt{S_V/S_H}$. Twin vertical tails are the default for
a twin-engine fighter. The tail's own shape (aspect ratio 4, taper 0.4; fighter 3 and 0.3; vertical tail 1.6
and 0.4, fighter 1.2 and 0.3, sweep 38 deg for $M\ge 0.6$ or fighters, 20 deg otherwise; thickness 0.9 of the
wing's, at least 6 %) are typical values, not a book table. Layouts with their own surfaces (canard, tandem
wing, flying wing) set `tail` to `none`. A canard or front wing takes the `front_area_fraction` of the area (0.20 canard, 0.5 tandem).

(oml-balance)=
## Mass, balance and static margin

The sizing result gives the masses of wing, engines and lift system. The rest of the empty mass is split
among items placed in the layout. This split is a **rule of thumb**, not a weight method (the parametric
weight models of [Weight models](weights.md) size the total; the layout only distributes it):

* landing gear 4 % of $W_0$ (at most 25 % of the remaining empty mass), 90 % on the main legs;
* tail surfaces 23 kg/m² of tail area (at most 30 % of the remaining empty mass);
* the rest, half fuselage structure (at 45 % of the length) and half systems (35 % avionics in the radome
  compartment, 65 % at 42 % of the length);
* crew in the cockpit, payload at the centre of the payload bay (stores at the wing aerodynamic centre for fighters);
* fuel in the wing tank (centroid at 40 % chord, mid-span of the tank) and the fuselage tank.

Five CG cases are evaluated: operating empty, empty plus crew, empty plus payload, empty plus fuel (and
crew), and full takeoff. The forward and aft limits are the extremes of these.

**Neutral point.** The aircraft neutral point is the lift-weighted aerodynamic centre of the lifting surfaces
corrected for the body,

$$
x_{NP} = \frac{\sum_i a_i\,x_{\text{ac},i} - C_{m\alpha,f}\,\bar c}{\sum_i a_i},
\qquad a_i = C_{L\alpha,i}\,\frac{S_i}{S_\text{ref}}\,\eta_i,
$$

with the wing at $\eta = 1$, the horizontal tail at $\eta = 0.9$ (1.0 for a T-tail) times
$(1 - d\varepsilon/d\alpha)$, where the downwash slope is $d\varepsilon/d\alpha = 2 C_{L\alpha,w}/(\pi A)$; the
V-tail contributes with $\cos^2$ of its cant; a canard counts with 1.1 and shades the wing by 0.95. The
fuselage moment follows **Munk**'s apparent-mass result ({cite:p}`munk1924`): the destabilizing
$C_{m\alpha,f} = 2\,(k_2 - k_1)\,\text{Vol}/(S_\text{ref}\,\bar c)$ with the body volume Vol. The
apparent-mass factor $k_2 - k_1$ is approximated by $1 - 1/f$ (at least 0.5) for fineness ratio $f$; that
form is a simple fit to the ellipsoid factor, **not a table from a book**. The static margin is

$$
\text{SM} = \frac{x_{NP} - x_\text{CG}}{\bar c}\quad\text{(positive stable)}.
$$

**Wing placement.** The target margin is 5 % (fighters), 12 % (GA) or 10 % (others) of the MAC (`static_margin`
overrides). The solver moves the wing root leading edge along the fuselage between 12 % and 80 % of its length, by bisection, until the *aft* CG case
has exactly the target margin; the gear position is fed back in up to four passes. If the target cannot be met
even at the limits, a note says so. The margin in the report is evaluated again at the end, after the area
rule and the gear have been fitted, so it can differ from the target by a percent or so (the fighter example
below).

(oml-rotors)=
## Rotors, tilt and lift

For `tiltrotor` and `lift_plus_cruise` lift systems, the rotor radius follows from the disk loading
$DL = T/A$ (default 500 N/m² when the project gives none), taking thrust equal to weight over $n$ rotors:

$$
R = \sqrt{\frac{W_0\,g}{DL\;n\,\pi}}.
$$

Defaults are 2 rotors for a tiltrotor and 4 for lift-plus-cruise (`n_rotors`). Tiltrotor rotors sit on nacelles at the
wing tips with the hover axis up and the cruise axis forward (the tilt is 90 deg; the SVG drawing also shows the
hover position as a dashed ghost). Lift-plus-cruise rotors sit on booms along each side of the wing, the aftmost
behind the trailing edge, with the lift system mass split evenly among them. Rotor positions and booms are
placement rules, not a rotor design: blades are three, and no rotor aerodynamics is computed here (hover power
is in the sizing, see [Layouts and lift systems](layouts.md)).

(oml-layouts)=
## Blended wing body, joined wing and box wing

These three have their own routines (`layouts.rs`); they are not drawn as a conventional wing and fuselage.

* **Blended wing body** ({cite:t}`torenbeek2013` Sec. 5.5.3, {cite:t}`raymer2018` Sec. 23.2). A lofted, highly tapered
  centre body (chord at the body edge 0.30 of the centreline chord) with a thickness ratio of 18 % at the centreline,
  15 % at the body edge and 11 % at the tip, then an outer wing. The cabin, payload bay and fuel go in a pod inside the
  centre body, 0.88 of the centreline chord long, with 78 % of the local airfoil thickness usable as cabin height.
  The body half-width is searched between 25 % and 70 % of the semi-span for the width that offers the most pod
  volume (a wider body means a shorter centre chord), and the aspect ratio is lowered from the class value in steps of
  0.25 (floor 2.5; Torenbeek's book range is about 5 to 7) until the pod volume the payload asks for fits. If it
  still does not fit at the floor, the report says so and the wing loading or payload volume has to change. For the
  transport example (158.7 m2, 320 m3 of cabin and bay) the fit is reached at an aspect ratio of 3.0 with a 19.5 m
  centre chord, where the previous 17 % thick, 0.42-ratio body held only 75 % of the volume.
* **Joined wing** ({cite:t}`torenbeek2013` Sec. 6.6). A swept-back front wing and a swept-forward aft wing whose tips
  are joined; the gap-to-span ratio at the roots is 0.17.
* **Box wing** ({cite:t}`raymer2018` Sec. 23.9 and 12.6). A low front wing, a high rear wing and vertical connectors at the
  tips, with the same 0.17 gap-to-span ratio.

The span of the two-wing systems is 0.95 (joined) or 0.90 (box) of that of a monoplane of the same area and aspect ratio.
Those two factors are **engineering choices, not book values**: they stand for the higher span efficiency of a closed
system. The thickness ratios and chord ratios of the blended wing body are likewise set in the code from the cited
sections' typical values, not computed. The front wing carries `front_area_fraction` of the total area (0.5 by default
for the joined and box wings).

(oml-arearule)=
## Area rule

For designs with $M_\text{max} \ge 0.95$ (or `area_rule = true`) the layout checks the cross-section area
distribution against the **Sears-Haack** body of the same length and volume
({cite:t}`whitcomb1956` introduced the area rule). The distribution $A(x)$ sums the fuselage and nacelle sections and the wing and tail thickness
outside the fuselage, computed at 200 stations. The ideal is

$$
A_\text{SH}(x) = \frac{16\,V}{3\pi L}\,\bigl[4\xi(1-\xi)\bigr]^{3/2},\quad \xi = x/L, \qquad
\frac{D_w}{q} = \frac{128\,V^2}{\pi L^4}.
$$

Where the total exceeds the ideal, the fuselage sections are scaled down (the linear size by the square root of the area
ratio) to **waist** the fuselage, never below 80 % of the section area and smoothed over six passes.
Since the volume taken from the wing region is not given back, the result is a first-look contour, not a
tuned area distribution. The report lists the deviation (rms, as a fraction of the peak area), the minimum waist
scale (1.0 = untouched) and the ideal wave drag coefficient on the reference area. For subsonic
designs the same analysis is done but not applied.

(oml-gear)=
## Landing gear

A tricycle gear is placed from the
CG range ({cite:t}`raymer2018` ch. 11):

* the main gear is placed so the nose gear carries **8 %** of the weight at the aft CG (the criterion is 8 to
  15 %); the wheelbase is lengthened for a wide CG range so that the nose load stays near 19 % at the forward CG at most.
  The check flags more than 20 % at the forward CG, or less than 5 % at the aft;
* **tipback** angle at least 15 deg and beyond the rotation angle (12 deg transports and GA, 14 deg fighters);
* **overturn** angle at most 63 deg, which sets the track;
* strut height from the tail-strike angle (tail bottom clearance $= (L - x_m)\tan\theta_\text{rot}$), 0.35 m of belly
  clearance and 0.5 m under the lowest nacelle;
* tires from the statistical fits of Table 11.1 (metric): diameter $D = A_d\,W_w^{B_d}$ and width $w = A_w\,W_w^{B_w}$ in cm
  for the static load $W_w$ on one main wheel in kg. Coefficients: fighters and trainers $(5.1, 0.302, 0.36, 0.467)$,
  transports and bombers $(5.3, 0.315, 0.39, 0.480)$, twins $(8.3, 0.251, 3.5, 0.216)$, others $(5.1, 0.349, 2.3, 0.312)$
  for $(A_d, B_d, A_w, B_w)$. The number of wheels per leg (1, 2, 4 or 6) follows a load limit of 4 t (fighters) or 9 t per
  leg; the nose tire is 0.8 of the main.

Every check that fails adds a note to the report (see the airlifter example).

### The gear check and the `gear_checks` table

After the placement, the design pass checks the gear against the actual geometry and writes one table (`gear_checks` in
`oml-report.json`, the *Gear checks* table in `oml-report.md` and the Landing gear card of the Layout tab). A row has an
item, a value with its unit, a limit, the margin to the limit (negative when it fails), a pass flag and a source; rows
whose limit or model is an engineering rule of thumb say so (`rule_of_thumb` in the JSON).

The clearance of every part is the smallest distance of its mesh vertices (wing, tail and canard surfaces, fuselage,
nacelles, inlets, booms and pylons; for a propeller or rotor the tip circle of its disk) above a ground plane. The plane
passes through the three wheel contact points, or is the horizontal plane through the downhill main wheel after a pitch
and a roll about that wheel. The cases:

| Case | Gear state | Attitude |
|---|---|---|
| static | strut and tire at the 1 g deflection | on the three wheels |
| static, rolled | as static | rolled about the downhill main wheel by the bank angle, both directions |
| nose strut bottomed | nose strut fully compressed, main gear extended | on the three wheels (Raymer's panic-braking case) |
| rotation | struts extended | nose up by the rotation angle (12 deg, 14 deg fighters) about the main wheels |
| rotation, rolled | as rotation | and rolled by the bank angle |
| one main tire flat | one main tire on its rim, the others static | on the three wheels |
| all struts bottomed | all struts fully compressed | on the three wheels |

The rows and limits (the printed rules are Raymer's; the others are **rules of thumb**):

* Propeller and rotor tips: 0.18 m (7 in) static, with the nose strut bottomed and at rotation (Raymer ch. 11 p. 343:
  "tricycle landing gear aircraft require 7 in. of propeller ground clearance ... determined with the nose gear strut
  compressed and the main gear struts fully extended"), 0.23 m (9 in) for a taildragger (Raymer ch. 11 p. 340) and for
  a pusher at every attitude (Raymer ch. 10 p. 314). A flat tire or bottomed struts need 0.05 m (2 in); that value is a
  rule of thumb in the spirit of FAR 23.925 and 25.925 (not checked against the regulation text here). A tilting rotor
  is checked in the landing (hover) position.
* Wingtips and lifting surfaces: no strike in a roll at the class bank angle, with the nose up at rotation (Raymer ch. 11
  p. 342: "checked ... in a 5 degree roll"); the 0.10 m margin is a rule of thumb. The bank angle is 5 deg (Raymer's
  value) except 8 deg for light general aviation and twin turboprops (a rule of thumb for crosswind landings).
* Engine nacelles and inlets: 0.30 m static, 0.10 m in the roll, no contact with a flat tire or bottomed struts (rules
  of thumb). Booms, pods and pylons: 0.15 m static, 0.05 m in the roll. Fuselage: 0.15 m belly clearance static, and at
  rotation every section behind the main gear clears the ground (the tail strike check, which also sets the strut
  height: the whole aft fuselage is used, not only the tail cone). Tail surfaces clear at rotation.
* Tire and strut deflections (rules of thumb): tire 8 % of the diameter, strut stroke 30 % of the diameter with 40 % of
  it used at 1 g, a flat tire loses 25 % of the diameter.
* The textbook rows: nose load at the aft CG at least 5 % and at the forward CG at most 20 % (Raymer pp. 342 to 343:
  optimum 8 to 15 %), tipback at least the larger of 15 deg and the rotation angle, tail strike angle at least the rotation angle, overturn
  angle at most 63 deg.
* Lateral stability (rules of thumb): the angle $\arctan(y_m / h_\text{CG})$ from the CG to the main wheel line at
  least 25 deg, and the speed at which the main wheel on the inside of a steady taxi turn of 30 m radius lifts,
  $v = \sqrt{g R\,y_m / h_\text{CG}}$, at least 10 m/s.

If a row fails, the design pass tries the cheap fixes, at most ten rounds and within bounds: lengthen the struts (up to 60 %
more than the first value) for a clearance; move the main gear aft for the tipback angle and the nose gear forward to keep
the nose load at the forward CG; widen the track (up to 60 %, and not past half the semi-span) for the overturn and
lateral rows and for the roll clearances once the struts are at their limit. What changed is listed under `fixes` and in the
notes. The passes of the wing position and the gear iterate together, so the static margin keeps its target with the fixed
gear. What cannot be fixed within the bounds stays a failed row. Textbook limits can conflict: with a wide CG range or a
tall gear (a large propeller) the 20 % nose load and the 15 deg tipback angle cannot both hold. Then the nose gear goes
as far forward as the fuselage allows (0.5 m behind the nose tip, an engineering choice) and the main gear as far forward
as the 5 % nose load at the aft CG (the fix aims at 6 %) and the tipback angle allow, which gives the smallest forward nose
load. If that still is over 20 %, the row stays a failure, is marked **infeasible** (`infeasible` in the JSON, "infeasible"
in the markdown and the Layout tab) and a note gives the numbers: the 20 % limit needs a wheelbase of at least the CG range
divided by 0.15 ($20\,\% - 5\,\%$ of the weight), or main gear that the tipback angle does not allow. The remedy is a
narrower CG range (payload and fuel placement) or another gear arrangement, not a looser limit. Of the library examples,
the bomber (`class_bomber`), the blended wing body (`layout_blended_wing_body`) and the two examples with a large
propeller on a low hub (`class_uas_male`, `turboprop_trainer`) end this way.

The tipback row uses the larger of 15 deg and the takeoff rotation angle (12 or 14 deg, a rule of thumb) as its limit.
Raymer (ch. 11 p. 343) compares the angle from the main wheel to the CG with the "tipback angle or 15 deg, whichever is
larger", where his tipback angle is the nose-up attitude at which the tail touches the ground with the strut extended
(the tail strike angle of the table); the rotation angle used here is a looser stand-in for it, and the tail strike
row separately requires the tail to clear the ground at the rotation angle.

### Static margin and the gear

The wing position is found by bisection so that the aft-CG static margin reaches its target. If it cannot (the CG is too
far aft for the neutral point at the wing's limit) the design pass changes one more free parameter and says so in the
notes: for a canard or tandem layout it reduces the front surface's share of the wing area (class-table 20 % canard, 50 %
tandem; lower limit 10 %, an engineering choice) to the largest value that reaches the margin and also passes the gear
table; then, for every layout with an aft tail, it stretches the fuselage (the tail arm) up to three times the class-table
length (the airplane of `solar_hale_uav` has a wing chord of 3.5 m on a 5.5 m statistical fuselage, which leaves no tail
arm). If nothing reaches the target the class-table design is kept with a note. Flaps, control surfaces, stores and external tanks are not modelled, and the tire contact point is not moved when the
airframe pitches or rolls.

## Geometry check

Vertices closer than 1 nm are welded. A part is a closed solid when every edge is shared by exactly two faces that run
along it in opposite directions, and its signed volume is positive. Self-intersection is tested between faces that
share no corner, by asking whether an edge of one passes through the inside of the other.

## Assumptions and known limits

* **Rules of thumb are flagged** in the sections above; none is from a book unless a table or equation is
  named. Where the code uses a number with a source, the report's *Source* column names it.
* **Conceptual accuracy.** Expect dimensions within 10 to 20 % of a real design of the class; do not use the
  OML for loads, structure or performance claims.
* **Single wing-fuselage body.** One fuselage, a trapezoidal two-section wing and tails. No wing kink,
  strakes, flaps, control surfaces, canopy blending (fighters get a canopy bubble), pylons, stores or
  external tanks; `notes` in `[oml]` is reserved.
* **Balance.** The neutral point is from lift-curve slopes with a fuselage moment; the CG items are statistical. A
  wide CG range is reported but not fixed (airlifter example). No trim or tail-incidence solution.
* **Fighters carry payload externally**; the bay is not sized and the stores mass sits at the wing.
* **Gear** is a checked placement, not a stroke or load analysis. Retraction volume is not modelled.
* **Engine count** is inferred (one or two) unless `n_engines` is set; a four-engine project needs `n_engines = 4`.
* **Unconventional layouts.** The blended wing body, joined wing and box wing sizes are first-look rules (see
  [above](oml-layouts)); no structure, stability or pressurization analysis is done for them.
* **Meshes** are faceted triangles; the STEP and IGES exports are faceted, not smooth CAD surfaces. The OpenVSP export
  is a `.vspscript` script, not a `.vsp3` file, and has not been run against OpenVSP.
