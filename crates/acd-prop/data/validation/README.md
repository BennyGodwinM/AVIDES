# Validation data

Numeric extracts (geometry and performance sweeps) of two propellers from the UIUC Propeller Data
Site, Volume 1: J.B. Brandt, R.W. Deters, G.K. Ananda, O.D. Dantsker and M.S. Selig, "UIUC
Propeller Database, Vols 1-4", University of Illinois at Urbana-Champaign, Department of Aerospace
Engineering, <https://m-selig.ae.illinois.edu/props/propDB.html> (retrieved 2026-12-13).

| File | Source file (under https://m-selig.ae.illinois.edu/props/volume-1/data/) |
|---|---|
| apcsp_10x6_geom.csv | apcsp_10x6_geom.txt |
| apcsp_10x6_5021rpm.csv | apcsp_10x6_pg0804_5021.txt |
| apcsp_14x13_geom.csv | apcsp_14x13_geom.txt |
| apcsp_14x13_2998rpm.csv | apcsp_14x13_jb1052_2998.txt |
| apcsp_10x6_static.csv | apcsp_10x6_static_pg0802.txt (RPM, CT, CP at J = 0) |
| apcsp_14x13_static.csv | apcsp_14x13_static_jb1048.txt (RPM, CT, CP at J = 0) |

Columns are unchanged (J, CT, CP, eta; r/R, c/R, beta in degrees); the files are only converted to
CSV. Propellers: APC Sport 10x6 and 14x13 (two blades). The rpm in the file name is the nominal
test rpm.

Terms: the site states no explicit licence; it asks that the database be cited as above. Only
these few small numeric tables (physical measurements and dimensions) are kept, not the site's
text, plots or PDFs. If the owners object, delete this directory and `tests/validation.rs`.
