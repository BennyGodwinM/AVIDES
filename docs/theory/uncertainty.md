# Uncertainty and robust design

A constraint diagram is drawn from a single set of inputs. Real inputs are not known that well: the drag polar is an estimate, the
weight constants are statistical, the engine will not deliver exactly the catalogue lapse, and requirements move. The uncertainty
tools propagate that doubt through the same solver and answer the questions a design review asks:

* How much does the takeoff mass of the minimum-mass design vary, and which constraint is likely to drive it?
* If the design point is frozen at a particular $(W/S,\ T/W)$, how likely is it that every requirement is still met?
* Which inputs matter, and which do not?
* Where must the design point move to meet a stated reliability, and what does that cost in mass?

## Model of the uncertainty

Each uncertain input $X_k$ replaces one number of the project. It is described by a marginal distribution around the nominal value
$x_k^0$:

| Distribution | Parameters | Mean |
|---|---|---|
| Normal | $\sigma$ | $x^0$ (plus optional bias) |
| Lognormal | $\sigma$ (standard deviation of $X$, not of $\ln X$) | $x^0$ |
| Uniform | half width $h$, or offsets $\ell, u$ | $x^0$ for the symmetric form |
| Triangular | offsets $\ell \le m \le u$ | $x^0 + (\ell + m + u)/3$ |

A spread is either relative (a fraction of $|x^0|$) or absolute (the parameter's SI unit). Physical bounds truncate a distribution by
inverse CDF: the sample is $F^{-1}(F(a) + U(F(b) - F(a)))$, so no draw is rejected and the sequence stays deterministic.

Correlations use a Gaussian copula: independent standard normal scores $z$ are multiplied by the Cholesky factor of the correlation
matrix, mapped back to uniforms by $\Phi$, then through each marginal's inverse CDF. The correlation stated in the file is the normal-score
correlation $\rho$; the Spearman rank correlation of the samples is $(6/\pi)\arcsin(\rho/2)$.

## Sampling

Every random number is a pure function of $(\text{seed},\ \text{sample},\ \text{dimension})$ through a SplitMix64 hash, so a run is
reproducible and identical on 1 or 64 threads. Two schemes are offered:

* **Monte Carlo** draws independent uniforms. The standard error of a mean falls as $1/\sqrt{N}$.
* **Latin hypercube** (McKay, Beckman and Conover 1979) cuts each dimension into $N$ equal-probability strata and places exactly one
  point in every stratum, with an independent random permutation per dimension. It gives much smaller error for means and smooth
  outputs at the same $N$ and is the default.

Each sample builds a perturbed copy of the project and runs the same boundary and sizing routines as the constraint diagram
(`acd_core::methods::boundary`, `sizing::size_with`), on all cores.

## What is computed per sample

1. The constraint envelope $T/W_\text{req}(W/S)$ on a fixed grid of wing loadings (infinite where a wing-loading ceiling or an impossible
   condition makes the point infeasible).
2. The minimum-mass design point: the minimum of the objective along the envelope below the wing-loading ceiling, found on the grid and
   refined by golden-section search, exactly as for the nominal diagram. The constraint that sets the loading there (or the ceiling, when the optimum
   sits on it) is the **driver**.
3. For a fixed design $(W/S, T/W)_0$: whether every constraint is satisfied, which constraints fail, and the mass of that aircraft
   in this sample's world.

## Outputs

**Distribution of the design.** Mean, standard deviation and the 5, 25, 50, 75 and 95 percent points of takeoff mass, fuel and the design loading.

**Driver probabilities.** The share of samples whose minimum-mass design is set by each constraint.

**Probability of feasibility.** For a fixed design the share of samples with every constraint met, with the Wilson score 95 percent interval. A
design on the nominal envelope is feasible about half the time, because half of the perturbations push the envelope above it. The
heat map extends this to every point of the $(W/S,\ T/W)$ plane: $P(W/S, T/W) = \Pr[T/W_\text{req}(W/S) \le T/W]$, read off the sorted sample
of envelopes at each wing loading.

**Confidence bands.** At each $W/S$ the 5, 50 and 95 percent points of the required loading across the samples. A band end is blank where fewer than
that share of the samples has a feasible boundary.

**Sensitivity.** The Spearman rank correlation of every input with the outputs measures monotonic influence and is valid for correlated inputs. The
first-order variance share $S_1 = \operatorname{Var}(E[Y\mid X_k])/\operatorname{Var}(Y)$ is estimated from the same sample by binning the input
and correcting for the within-bin noise. The optional Sobol analysis (Saltelli 2010 first-order estimator, Jansen total-order estimator) needs
independent inputs and $N(d+2)$ extra solves; it is checked in the test suite against the Ishigami function, whose indices are known analytically.

**Convergence.** The running mean of the mass with its 95 percent confidence interval, and the running feasibility probability with its Wilson interval, at 20
checkpoints. A flat, narrow band means $N$ is enough. For Latin hypercube sampling the interval is the Monte Carlo formula and is conservative.

## Robust design

The robust problem asks for the fixed design $(W/S, T/W)$ with the lowest mass that satisfies the constraints with probability at least $R$
(a *chance constraint*):

$$
\min_{W/S,\ T/W}\ J\big(m_0(W/S, T/W; \xi)\big)\quad\text{s.t.}\quad \Pr_\xi\big[\text{all constraints met}\big] \ge R ,
$$

where $\xi$ is the random input vector and $J$ is the expected mass, $\mu + k\sigma$, or a percentile of the mass of the *built* aircraft. It is solved by
**sample-average approximation** with common random numbers:

1. For a candidate $W/S$, the smallest $T/W$ that is feasible in a share $R$ of the samples is the $R$-quantile of the per-sample required loadings
   (a sample whose boundary does not exist at that $W/S$ counts as infeasible).
2. The mass of the aircraft built at that point is evaluated in every sample and $J$ is formed.
3. $J(W/S)$ is scanned on a grid and refined by golden-section search. Because every candidate sees the same samples, $J$ is smooth in $W/S$.

An independent second sample set (different seed) then re-estimates the reliability at the answer, with its confidence interval. Sample-average
solutions are slightly optimistic in-sample, so the validation figure is the one to quote.

The mass penalty $J - m_0^\text{nominal}$ is the price of the reliability; the nominal minimum-mass design typically has a reliability near 50 percent.

## Assumptions and limits

* The input distributions are your judgement; the tool does not know what a plausible spread is. The presets are starting points (5 to 8 percent on
  drag and weight constants, 3 percent on propeller efficiency, 5 percent lognormal on SFC).
* Inputs are sampled once per design evaluation, not per flight: this is epistemic (knowledge) uncertainty about the design, not weather or loading variability
  within the aircraft's life. Use `delta_isa` on a constraint for hot-day cases.
* Methods and models are not sampled: the textbook formulation (Mattingly, Torenbeek, ...) and the weight model are fixed. Compare methods separately.
* Reliability is the probability that the constraint set is met, with every constraint weighted equally; it says nothing about how badly a failing sample fails.
* The estimator is Monte Carlo, so probabilities near 0 or 1 need many samples: the relative error of an estimated failure probability $p$ is $\sqrt{(1-p)/(Np)}$, so a 1 percent failure probability at 20 percent relative error needs $N \approx 2{,}500$.
* Sobol indices assume independent inputs; with correlations use the rank correlation and the binned first-order share.

## References

* McKay, M. D., Beckman, R. J. and Conover, W. J., "A comparison of three methods for selecting values of input variables in the analysis of output from a computer code", *Technometrics* 21(2), 1979.
* Saltelli, A. et al., "Variance based sensitivity analysis of model output. Design and estimator for the total sensitivity index", *Computer Physics Communications* 181, 2010.
* Jansen, M. J. W., "Analysis of variance designs for model output", *Computer Physics Communications* 117, 1999.
* Wichura, M. J., "The percentage points of the normal distribution", Algorithm AS 241, *Applied Statistics* 37, 1988.
* Wilson, E. B., "Probable inference, the law of succession, and statistical inference", *JASA* 22, 1927.
* Nemirovski, A. and Shapiro, A., "Convex approximations of chance constrained programs", *SIAM J. Optim.* 17, 2006 (sample-average approximation of chance constraints).

## Robust design from Python (OpenMDAO)

`python -m acd_mdo robust project.toml [--samples N] [--seed S] [--reliability R] [--no-polish] [--json]` finds the robust point from the project's `[uncertainty]` table in the Python engine. It draws the same seeded samples as `acd uncertainty` (a parity fixture checks the first rows, the nominal point, the feasibility of the fixed design and the robust point against the Rust values), builds the sample-average answer with chance constraints, mean plus k sigma or a percentile objective as set in `[uncertainty.robust]`, and then runs an OpenMDAO SLSQP polish with common random numbers. `--no-polish` returns the sample-average answer only. In the runs so far the polish has not improved on the sample-average point, so treat it as a check.
