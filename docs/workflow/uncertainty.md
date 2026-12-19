# Testing a design against uncertainty

The constraint diagram assumes every input is exactly right. The Uncertainty tab asks how much that matters.
The method and its assumptions are on the [theory page](../theory/uncertainty.md); this page is the workflow.

1. **Open the Uncertainty tab** and press *Standard set*. The app adds typical spreads (drag 5 to 8 percent, weight constants 5 to 8 percent, propeller
   efficiency 3 percent, SFC 5 percent lognormal) for every parameter your project has. Edit any of them, change the distribution family, switch between relative and
   absolute spread, or add other parameters with *Add any parameter*. Link inputs that move together (CD0 and K1, for example) under *Correlations*. Your inputs stay as you left them until you run a study or open another project; picking the distribution that is already selected leaves its spread values alone.
2. **Choose the design to test.** The default is the nominal minimum-mass point. Pick *Custom* to type a (W/S, loading), or click the map later.
3. **Run study.** Progress shows while it works and *Cancel* stops it. 2,000 samples take well under a second for most projects.
4. **Read the result from the top.**
   * *Feasible at design point* is the chance that the tested point still meets every constraint. A point on the nominal envelope sits near 50 percent.
   * The *map* colours every (W/S, loading) by that chance; the white line is your reliability target. The gap to the dashed nominal envelope is the margin the
     uncertainty costs.
   * *Distribution* shows the spread of mass, fuel or loading. *What drives the mass* ranks the inputs; *Which constraint drives the design* says what to relax.
   * *Convergence* tells you whether more samples would change anything.
5. **Find robust point** gives the lightest design that meets the reliability target (95 percent by default), its mass penalty against the nominal optimum and a
   validation on fresh samples. *Test this point* reruns the study there.
6. **Show it on the Diagram tab** with *Uncertainty band*.

The table is saved with the project (`[uncertainty]`, see the [reference](../reference/uncertainty-table.md)), so `acd uncertainty project.toml --robust` reproduces
the numbers from the command line, and `python -m acd_mdo robust project.toml` finds the same robust point with the Python engine.
