# Concept generation and down-select

Add a `[concepts]` table (see [project file](../reference/project-file.md)) and `acd concepts` (and the report) ranks candidate configurations before any sizing. It is report only: it never feeds the sizing and works without a feasible design point. Run it as `acd concepts examples/concepts_light.toml`.

## What is computed

1. **Morphological matrix** (Ullman, *The Mechanical Design Process*, morphological method, pp. 204 to 208): list the functions the aircraft must perform (wing, tail, engine, gear) and the named options for each. A concept takes one option per function. The combinations are enumerated in a fixed order (the last function varies fastest) and numbered `C0001`, `C0002`, and so on. `[[concepts.incompatible]]` drops pairs that cannot be combined. The list is capped at `max_concepts` (default 500); past the cap the first concepts in order are kept, the datum is still scored, and a note says so.
2. **Pugh matrix** (Ullman Sec. 8.5): each concept is compared with the datum on every criterion as better (+), same (S) or worse (-). Each option carries a merit score from -2 to 2 per criterion; a concept's rating on a criterion is the sum of its options' scores minus the datum options' scores, and its sign is the Pugh mark. The report gives the plus count, the minus count, the overall total (plus minus minus) and the weighted total (weight times mark, summed). Ranking is by weighted total, then by the weighted unrounded rating, then by enumeration order. Ullman cautions that the totals are guidance, not absolute measures of value.
3. **AHP weights** (Saaty 1980): give `[[concepts.compare]]` rows saying how many times more important criterion `a` is than `b` on the 1 to 9 scale (or 1/9 to 1), for every pair. The weights are the principal eigenvector of the reciprocal matrix, found by power iteration from a uniform start (deterministic). The report shows `lambda_max`, the consistency index CI = (lambda_max - n)/(n - 1) and the consistency ratio CR = CI/RI with Saaty's random index. CR above 0.10 is flagged: the comparisons contradict each other and should be revisited. Without comparisons the `weight` of each criterion is normalised instead.

## Limits

Every score and comparison is your judgement; the numbers in the example are PLACEHOLDERS. Option scores add up, so interactions need an incompatible pair or a merged function. Saaty's random index table is not in the project books; check it against the original. The concepts are not sized: use the ranking to choose which few configurations to take into sizing.

Example: `examples/concepts_light.toml`. Output: `concepts.csv` with every ranked concept, its options, ratings, Pugh counts and weighted totals; the HTML report shows the top 25.

In the desktop and web app the **Design studies** tab (`acd-ui studies`) shows this report and adds a starter `[concepts]` table with one click; see [the UI reference](../reference/ui.md#design-studies-tab).

In the app, every `[concepts]` input is editable in place: open **Inputs** on the concepts card of the Design studies tab to add, remove, rename and reorder functions and options, set the datum, enter the Saaty judgements (reciprocals stay consistent) and the -2 to 2 scores, and the ranking re-solves as you edit.
