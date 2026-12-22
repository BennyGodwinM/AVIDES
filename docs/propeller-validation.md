# Propeller BEMT validation

`acd_prop::bemt::solve` was compared with wind-tunnel measurements of two small fixed-pitch
propellers from the UIUC Propeller Data Site (Brandt, Deters, Ananda, Dantsker and Selig, Vol. 1,
<https://m-selig.ae.illinois.edu/props/propDB.html>). The comparison lives in
`crates/acd-prop/tests/validation.rs`; data and sources are in `crates/acd-prop/data/validation/`
(see its README). Run `cargo test -p acd-prop --release --test validation -- --nocapture` to
reprint the tables.

## Setup

- Geometry: UIUC `*-geom.txt` (r/R, c/R, beta). Two blades, hub radius 0.15 R, t/c = 0.10 (not
  given in the files), no pitch offset.
- Section polar: `ParametricPolar` tuned once, from published low-Reynolds-number thin cambered
  airfoil behaviour, before looking at the results: a0 = 5.5/rad, alpha0 = -4 deg, cl_max = 1.1,
  cd0 = 0.020 at Re = 1e5 (exponent -0.3), k = 0.02. Section Re is 3e4 to 1.2e5, far below the
  default Clark-Y-like polar (Re 5e5, cd0 0.0095). The polar was not adjusted to improve the match.
- Conditions: ISA sea level (rho 1.225), rpm taken from the file name (nominal; the test rpm
  varies by about 1 percent along each sweep). 40 elements.
- Measured data are UIUC's published CT, CP, eta (they already apply
  their blockage corrections).

## Results

### APC Sport 10x6, 5021 rpm

```
     J  CT_meas  CT_bemt    err%  CP_meas  CP_bemt    err%   eta_m   eta_b    err%
 0.114   0.1087   0.1003    -7.7   0.0516   0.0430   -16.7   0.239   0.266    11.3
 0.143   0.1067   0.0984    -7.8   0.0518   0.0437   -15.7   0.294   0.322     9.5
 0.172   0.1052   0.0961    -8.7   0.0518   0.0442   -14.6   0.348   0.374     7.4
 0.199   0.1028   0.0937    -8.8   0.0520   0.0446   -14.2   0.394   0.418     6.1
 0.231   0.0998   0.0907    -9.1   0.0523   0.0449   -14.2   0.441   0.467     5.8
 0.262   0.0969   0.0875    -9.7   0.0526   0.0450   -14.4   0.482   0.509     5.6
 0.290   0.0939   0.0843   -10.2   0.0527   0.0449   -14.7   0.516   0.544     5.4
 0.319   0.0908   0.0807   -11.1   0.0527   0.0447   -15.2   0.549   0.577     5.0
 0.345   0.0874   0.0773   -11.5   0.0525   0.0443   -15.7   0.574   0.603     5.0
 0.372   0.0836   0.0736   -11.9   0.0521   0.0436   -16.3   0.598   0.628     5.0
 0.399   0.0793   0.0697   -12.1   0.0513   0.0428   -16.6   0.616   0.650     5.5
 0.437   0.0716   0.0640   -10.6   0.0493   0.0413   -16.2   0.635   0.677     6.6
 0.461   0.0664   0.0603    -9.2   0.0475   0.0402   -15.4   0.645   0.691     7.2
 0.489   0.0596   0.0559    -6.2   0.0448   0.0388   -13.4   0.651   0.705     8.3
 0.515   0.0539   0.0518    -3.9   0.0425   0.0373   -12.3   0.654   0.715     9.4
 0.548   0.0464   0.0465     0.1   0.0389   0.0352    -9.6   0.654   0.724    10.7
 0.576   0.0402   0.0419     4.1   0.0356   0.0332    -6.8   0.651   0.727    11.6
```

### APC Sport 14x13, 2998 rpm

```
     J  CT_meas  CT_bemt    err%  CP_meas  CP_bemt    err%   eta_m   eta_b    err%
 0.206   0.1133   0.0969   -14.5   0.0758   0.0530   -30.1   0.308   0.377    22.3
 0.241   0.1139   0.0981   -13.9   0.0749   0.0553   -26.2   0.367   0.428    16.6
 0.277   0.1137   0.0991   -12.8   0.0751   0.0577   -23.1   0.419   0.476    13.5
 0.310   0.1133   0.0998   -12.0   0.0751   0.0600   -20.1   0.468   0.515    10.1
 0.346   0.1118   0.0999   -10.6   0.0754   0.0624   -17.2   0.514   0.554     7.8
 0.381   0.1098   0.0995    -9.4   0.0760   0.0645   -15.2   0.551   0.588     6.8
 0.412   0.1075   0.0985    -8.4   0.0764   0.0659   -13.8   0.580   0.616     6.2
 0.452   0.1051   0.0965    -8.2   0.0767   0.0672   -12.3   0.619   0.649     4.8
 0.485   0.1018   0.0942    -7.5   0.0766   0.0679   -11.3   0.645   0.673     4.3
 0.520   0.0976   0.0913    -6.4   0.0765   0.0682   -10.8   0.663   0.696     5.0
 0.553   0.0928   0.0882    -5.0   0.0756   0.0681    -9.9   0.679   0.716     5.5
 0.587   0.0878   0.0844    -3.8   0.0744   0.0675    -9.3   0.693   0.734     5.9
 0.617   0.0833   0.0807    -3.1   0.0731   0.0665    -9.0   0.703   0.748     6.4
 0.650   0.0772   0.0763    -1.2   0.0708   0.0651    -8.1   0.709   0.762     7.5
 0.681   0.0713   0.0718     0.7   0.0682   0.0632    -7.3   0.712   0.773     8.6
```

## Error summary

| Case | Region | max abs CT error | max abs CP error | max abs eta error |
|---|---|---|---|---|
| APC Sport 10x6, 5021 rpm | J >= 0.4 | 10.6 % | 16.2 % | 11.6 % (all J) |
| APC Sport 10x6 | J < 0.3 | up to 10 % low | up to 17 % low | up to 11 % high |
| APC Sport 14x13, 2998 rpm | J >= 0.55 | 5.0 % | 9.9 % | 8.6 % (J >= 0.4) |
| APC Sport 14x13 | J < 0.3 | up to 15 % low | up to 30 % low | up to 22 % high |

The test asserts: 10x6 CT < 15 %, CP < 20 %, eta < 14 %; 14x13 (J >= 0.55) CT and CP < 20 %,
eta < 10 %; and that thrust and power are under-predicted at low J, with thrust within 15 % (10x6)
and 25 % (14x13). The `acd validate` dossier carries six of these points per propeller.

## Findings and limitations

- Power is under-predicted at low J (high loading), and the error grows with pitch: near J = 0.2
  the 10x6 is about 9 % low in thrust and 14 % low in power, the 14x13 about 15 % and 30 % low.
  Efficiency is high by the difference. At high J (towards the thrust-zero point) CT agrees to a
  few percent and CP is 7 to 12 percent low.
- A sensitivity sweep printed by the test shows the low-J error is dominated by cl_max: raising it
  from 1.1 to 1.8 drops low-J CT error to 3 % (10x6) and 2 % (14x13) but pushes high-J error to
  11 to 14 %. This is consistent with the known absence of rotational stall delay (Du-Selig,
  Corrigan) in a 2D-polar BEMT: inboard sections on a rotating blade carry lift well beyond the 2D
  cl_max. A cl_max of 1.1 is an honest 2D value, so the default was left alone.
- Two APC Sport propellers only. No general-aviation propeller is included: no redistributable
  GA data set with geometry and a polar was found within this task; NACA TR 640 / TR 530 style
  Hamilton Standard tables would be the next addition. The 10x6 and 14x13 data are model-scale
  (Re << 1e6), so Mach and compressibility paths are not exercised at all.
- Static thrust (J = 0) is compared in the section "Static thrust" below (APC Sport 10x6 and 14x13 only).
- The polar is a generic model, not measured sections. Absolute agreement is therefore a statement
  about the whole model (polar plus BEMT), not about the BEMT alone.

## Update: rotational augmentation

After this comparison the BEMT gained a Snel stall-delay correction (`cl += 3 (c/r)^2 (cl_inviscid
- cl)` where the section has stalled). Re-running the sensitivity sweep with the default tuning
shows the low-J (J <= 0.35) thrust error of the 14x13 falling to about 39 percent and of the 10x6
to about 13 percent, and the high-J errors staying at about 11 and 4 percent. The tests assert the
current numbers. Static thrust and a general-aviation propeller are still not validated against
measurements.

The Snel correction was then replaced by Du and Selig (1998), which also relieves drag. Max
low-J (J <= 0.35) thrust errors with the default tuning: no correction 57 percent (14x13) and 27
percent (10x6); Snel 39 and 13; Du-Selig 36 and 12. The remaining low-J gap of the high-pitch
14x13 is dominated by the post-stall section data (the flat-plate model after stall), not by
rotation, so measured or XFOIL-extended polars are the next lever.

## Update: Viterna post-stall extension

The flat-plate model after stall was replaced by the Viterna-Corrigan extension anchored at the
section's maximum-lift point (aspect ratio 6, cd_max = 1.22), and XFOIL or CSV table polars use
the same extension beyond their maximum- and minimum-lift points instead of their own post-stall
data. Max low-J (J <= 0.35) thrust errors with the default tuning: 14x13 36 to 15 percent (power 41
to 30), 10x6 12 to 12 percent (power 20 to 17); high-J thrust errors 5 percent (14x13) and 4
percent (10x6). The residual low-J power under-prediction (about 15 to 30 percent) is the
low-Reynolds-number section drag, which a measured or XFOIL polar for the actual section would
replace. Rerun with `cargo test -p acd-prop --release --test validation -- --nocapture`.

## XFOIL polar set (untuned)

Running the same APC Sport 10x6 and 14x13 cases with XFOIL NACA 4412 polars at Re 6e4 to 1.2e6
(`polar_files`, Ncrit 9; no fitting) gives, for max |error| against the UIUC data: J <= 0.35
thrust 13% / 13% and power 11% / 7% (10x6 / 14x13), J 0.4 to 0.7 thrust 13% / 3% and power 14% / 5%.
The 14x13 low-J power error falls from 30% with the parametric section to 7%, which confirms that
the earlier gap was low-Reynolds section drag. The APC sections are thinner than a 4412, so treat
this as a check of the method, not of a particular airfoil. Test: `xfoil_polar_set_on_apc_sport`.
## Full-scale GA propeller (NACA Report 640)

The 10 ft, 2-blade Clark Y propeller 5868-9 of NACA Report 640 (Hartman and Biermann, 1938),
tested in the NACA 20 ft tunnel at blade angles of 15 to 45 degrees at 0.75R. The geometry and the
faired CT, CP and efficiency curves were digitised from the report figures (about 1% of reading,
see `crates/acd-prop/data/validation/`). Test `naca640_full_scale_clark_y`, default parametric
section, no tuning:

| Blade angle at 0.75R | 15 | 20 | 25 | 30 | 35 | 40 | 45 |
|---|---|---|---|---|---|---|---|
| Peak efficiency, measured | 0.819 | 0.848 | 0.863 | 0.863 | 0.860 | 0.844 | 0.836 |
| Peak efficiency, BEMT | 0.825 | 0.853 | 0.862 | 0.870 | 0.878 | 0.883 | 0.889 |

Peak efficiency agrees within 1% up to 30 degrees and is 2 to 6% optimistic at 35 to 45 degrees (the
tests include the nacelle; the BEMT is an isolated blade). In the efficient part of every curve
(efficiency of at least 0.75, thrust above a quarter of its maximum) efficiency is within about
13%. The thrust and power coefficients show the known limits: at high blade angles and low J
(stalled blade) power is under-predicted by 40 to 55%, and the J of zero thrust is 5 to 10% low,
so the steep drop-off is not predicted well. Use the module for design-point and cruise efficiency,
not for the stalled corner.

## Real section polars: XFOIL Clark Y

`acd prop-polars --dat clarky.dat` (coordinates from the UIUC database) gives Clark Y polars at
Re 6e4 to 4e6 (`crates/acd-prop/data/airfoil/clarky`). Against NACA Report 640 they reproduce power
at low J on the lightly loaded blades to 0 to 3% (15 and 20 degrees; the parametric section was 5
to 13% low) and the thrust within 5 to 14%. They also raise the predicted peak efficiency by 2 to 4
points (0.847 to 0.899 against 0.819 to 0.836 measured, up to 7% high at 45 degrees), because a
clean XFOIL section (Ncrit 9) has lower drag than a real blade with a finish, a hub and a nacelle in
the slipstream. On the APC Sport blades the Clark Y set is worse at J 0.4 to 0.7 (10x6: thrust 21%,
power 24%) than the NACA 4412 set above, as expected since those blades are much thinner. Use XFOIL
polars when you know the section, and expect peak efficiency to be optimistic by a few percent.


## Static thrust (J = 0), with and without the Du-Selig augmentation

Measured static CT and CP versus rpm of the two APC Sport propellers (UIUC Propeller Data Site,
Vol. 1, Brandt, Deters, Ananda, Dantsker and Selig; files `apcsp_10x6_static_pg0802.txt`, 16 rpm
from 2023 to 6489, and `apcsp_14x13_static_jb1048.txt`, 16 rpm from 1502 to 3501) against the
same blade solved at zero airspeed with the same generic polar as above. Test:
`static_thrust_with_and_without_augmentation`.

| Propeller | measured CT | AVIDES CT, augmentation on | AVIDES CT, off | measured CP | AVIDES CP, on |
|---|---|---|---|---|---|
| APC Sport 10x6 | 0.095 to 0.116 | 0.105 (-9 to +11 percent) | 0.090 (-5 to -22 percent) | 0.049 to 0.055 | 0.039 to 0.040 (-27 to -20 percent) |
| APC Sport 14x13 | 0.107 to 0.117 | 0.092 to 0.093 (-13 to -21 percent) | 0.064 (-40 to -45 percent) | 0.082 to 0.088 | 0.0445 (-49 to -46 percent) |

What this supports. The rotational augmentation moves static thrust toward the measurements: it is
closer at 15 of 16 rpm for the 10x6 (not at the lowest rpm, where it is 11 percent high and the
unaugmented value 5 percent low) and at 16 of 16 for the 14x13, and without it static thrust is 5
to 45 percent low. This is the only measured evidence for the augmentation at zero airspeed, and it is
two small model propellers at Reynolds numbers far below 1e6, so it says nothing about a full-size
propeller. What it does not support: static power is under-predicted by 20 to 50 percent with or
without the augmentation (the generic polar's drag at these Reynolds numbers is the likely cause,
not checked), so static power, and therefore static efficiency-like quantities, should not be
trusted from AVIDES. Static thrust of the larger propeller is still 13 to 21 percent low with the
augmentation, so the augmented static thrust is the better estimate but not an upper bound.

### Why static power is low, and what was tried

Static power (J = 0) is 20 to 50 percent low with the generic parametric polar. Tried, on the same
two propellers (test `static_thrust_and_power_with_xfoil_set`, plus sweeps run once and not kept):

- **Reynolds-number-dependent section data.** The static elements run at Re 1e4 to 7e4, below where
  the generic polar (cd0 0.02 at Re 1e5, exponent -0.3) is meaningful. Using the XFOIL NACA 4412
  polar set already in the repository (Re 6e4 to 1.2e6, `[airfoil] polar_files`) instead, static
  power of the 10x6 is 6 to 13 percent low (was 20 to 27) with thrust 3 to 22 percent high, and
  of the 14x13 27 to 31 percent low (was 46 to 49) with thrust 15 to 25 percent high. With the
  Clark Y set the figures are similar. Forward-flight agreement with the XFOIL set is unchanged
  by this (it is the existing `xfoil_polar_set_on_apc_sport` test, within 18 percent).
- **Raising the parametric drag** (cd0 0.02 to 0.04, Reynolds exponent -0.3 to -0.7): the 10x6
  static power error falls from -24 to -10 percent but forward-flight efficiency errors grow
  (up to 13 percent), and the 14x13 static power stays 43 to 47 percent low. Not adopted.
- **Post-stall drag** (Viterna maximum drag coefficient 1.5 and 2 times): the 14x13 static power
  error moves only from -29 to -23 percent. **Drag relief of the augmentation switched off:** no
  visible change. **A Cl cap of 0.25 on the augmentation** (as WISDEM does): thrust gets worse
  (10x6 -12 percent, 14x13 -33 percent).

Conclusion. For the 10x6 the missing static power is mostly section drag at Reynolds numbers below
1e5, and the existing XFOIL polar-set path fixes most of it; use `polar_files` for small, slow or
static propellers. For the 14x13 (13 inch pitch, so the blade is stalled at 15 to 30 degrees over
most of the span at J = 0) no drag change tried closes the gap, so the remaining 27 to 31 percent
is a model-form limit of blade-element theory on a stalled blade (separated, three-dimensional
flow), not a polar choice. The thrust of the augmented solution is then 15 to 25 percent high,
which means the stalled blade is modelled too efficient. Static power and static figure of merit
for high-pitch propellers should therefore be read as a lower bound on power.

## What the app says about these limits

Each propeller analysis carries warnings, shown on the Propeller tab, printed by `acd prop` and
written to `run_info.json` with `--out`:

- an operating point outside both measured envelopes (small model propellers: Re 2.6e4 to 8.6e4 at
  0.75 R, tip Mach 0.08 to 0.26, J up to 0.69; NACA 640 full scale: Re 1.2e6 to 2.0e6, tip Mach
  0.37 to 0.57, J 0.29 to 2.01);
- a blade count other than two;
- low advance ratio inside the small-propeller envelope;
- noise levels, which have not been compared with measured propeller noise.

The same record lists the SHA-256 of the propeller file and of the section polar, the blade element
count, rpm and AVIDES version, so two results can be compared.
