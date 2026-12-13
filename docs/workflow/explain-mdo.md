# Explaining an optimizer result

The OpenMDAO tab has a collapsible **Explain this result** section, and
`acd explain-mdo result.json` prints the same text for a result saved with `acd mdo project.toml --json > result.json`.
Like [`acd explain`](reading-results.md) it is deterministic and offline: no external AI, and nothing is re-solved.

It reports:

- **Design variables on bounds.** A variable that sits on its lower or upper bound is limited by the bound, not by the physics. The optimizer does not report a multiplier for bounds, so the gain from moving one is stated as unknown.
- **Active constraints.** Each active constraint is priced from the Lagrange multiplier the optimizer returned (objective units per unit of normalised margin; 1 percent tighter costs about one hundredth of it, to first order). When no multiplier was returned the text says *sensitivity not reported*. Finite differences are never used to fill the gap.
- **Versus the constraint diagram.** How the optimizer's wing loading and thrust or power loading differ from the diagram's design point. Pass `--project project.toml` to compare against a fresh diagram solve; otherwise the result's own reference is used when it has one.
- **Suggestions.** Which bounds to widen (by about 25 percent of their span) and which active constraint is worth relaxing first.

```text
acd explain-mdo result.json --project project.toml
acd explain-mdo result.json --json
```
