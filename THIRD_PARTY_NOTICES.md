# Third-party notices

## Airfoil coordinates (UIUC Airfoil Coordinates Database)

AVIDES bundles ten airfoil coordinate files in `crates/acd-oml/assets/airfoils/`, used by the configuration builder's
**Library** menu:

| Airfoil | Designer or source |
|---|---|
| Clark Y | Virginius E. Clark |
| Eppler 387 (E387) | Richard Eppler |
| SD7037 | Michael S. Selig and Donald Somers |
| S1223 | Michael S. Selig |
| MH 32 | Martin Hepperle |
| NACA 64A010 | NACA |
| RAE 2822 | Royal Aircraft Establishment |
| GOE 795 | Goettingen Aerodynamische Versuchsanstalt |
| Wortmann FX 63-137 | Franz X. Wortmann |
| NASA NLF(1)-1015 | NASA Langley Research Center |

The coordinates come from the UIUC Airfoil Coordinates Database, maintained by Michael S. Selig and colleagues at the
University of Illinois at Urbana-Champaign: <https://m-selig.ae.illinois.edu/ads/coord_database.html>. We thank the
maintainers and the airfoil designers for making them available. The data are redistributed as published, with the
original name line of each file kept; four of them (Clark Y, FX 63-137, GOE 795, RAE 2822) were rewritten from
Lednicer to Selig point order, with no change to the coordinates. They are not smoothed or checked, so compare a
section against its designer's data before relying on it in a final design. Anyone who redistributes them should
keep this credit.
