# Requirements derivation (QFD)

Add a `[qfd]` table (see [project file](../reference/project-file.md)) to turn customer needs into ranked engineering characteristics before the spec values are applied. It is report only: it never feeds the sizing and works without a feasible design point. The result appears in the `acd run` output, the HTML report, the JSON and `qfd.csv`. Example: `examples/qfd_light.toml`.

## What is computed

The method is the house of quality of Ullman, *The Mechanical Design Process*, Ch. 6 (Fig. 6.3, steps 3, 5, 6 and 7, pp. 163 to 165).

1. **Needs and characteristics.** List the customer needs ("what") with an importance weight, and the engineering characteristics ("how") with a direction of improvement: `maximize`, `minimize` or `target`. A characteristic can carry a unit, a target text and a free-text `maps_to` label that names the sizing parameter or `[[constraints]]` entry it feeds. The label is not parsed or checked.
2. **Relationship matrix.** Each cell is 0, 1 (weak), 3 (medium) or 9 (strong). Ullman: the 0-1-3-9 values "reflect the dominance of strong relationships".
3. **Importance.** The absolute importance of a characteristic is the sum over needs of weight times cell. The relative importance is that sum over the total across all characteristics (Ullman's 134 of 1475 is 9 percent). Characteristics are ranked by absolute importance, ties in input order. Needs are also shown as a share of the total weight.
4. **Roof (optional).** Correlations of -2, -1, 1 or 2 between characteristics are listed, and negative ones are flagged as trade-offs. They do not change the importances. This four-level scale is the usual house-of-quality convention, not a number from the project books.
5. **Checks.** Following Ullman's guidelines for step 6, the report notes a need with no strong (9) relationship, a need with no relationship at all, and a characteristic that relates to no need.

## Limits

Every weight and cell is expert judgement; the numbers in the example are PLACEHOLDERS. Raymer (*Aircraft Design*, ch. 3) warns that the House of Quality can become "little more than a consolidation of guesswork" and take time better spent on layout and trade studies, so treat the ranking as a prompt for discussion. Competitor benchmarking and target setting (Ullman steps 4 and 7) are not done here.

In the desktop and web app the **Design studies** tab (`acd-ui studies`) shows this report and adds a starter `[qfd]` table with one click; see [the UI reference](../reference/ui.md#design-studies-tab).

In the app, every `[qfd]` input is editable in place: open **Inputs** on the QFD card of the Design studies tab to edit needs, weights and characteristics, click the 0/1/3/9 matrix and the correlation roof, and the ranking re-solves as you edit (removing a need or characteristic also removes its matrix cells).
