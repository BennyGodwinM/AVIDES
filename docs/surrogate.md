# Surrogate models

A CFD or FEA run takes minutes to hours, an optimizer wants thousands of evaluations. A **surrogate** is a cheap
function fitted to a few dozen expensive runs; the optimizer or a plot then calls the surrogate instead. This page
covers the `acd surrogate` command, which works on any CSV run table, for example the results of an SU2 or
CalculiX design of experiments from the Tools tab (one row per run, one column per input and per result).
It is separate from the quadratic CFD response surface described in [External tools](external-tools/index.md), which
is fixed to three wing variables; here you choose the columns.

## In the app: the Surrogates tab

The **Surrogates** tab (desktop and browser) does the same without the command line. Choose **Demo: vortex-lattice wing** to generate 40
Latin-hypercube runs of the built-in solver (aspect ratio 4 to 12, taper 0.3 to 1, leading-edge sweep 0 to 35 degrees, angle of attack 0 to 8 degrees;
CL, induced drag and span efficiency out) plus 25 separate runs the model never sees, or **Your CSV** to paste or open a run table. Pick the input
columns, the output and the model, and the tab shows the cross-validation and held-out R2, RMSE and worst error, a parity plot, and sliders that
ask the model with a one-standard-deviation value (Kriging), a slice plot with a two-standard-deviation band, and an "extrapolating" warning outside the runs.
The browser build has no file access to your disk, so there the Open button uses the browser's file picker.

## Workflow

1. **Choose the runs.** Spread them over the whole range you will later ask about. A Latin hypercube is the usual
   design: each variable is split into `n` slots and every slot is used once. As a rule of thumb take 10 runs per input
   variable. The library (`acd_opt::surrogate`) provides a deterministic Latin hypercube (fixed seed, same design every time)
   and a full factorial grid for two or three variables.
2. **Run the tool** at each point and collect a CSV with a header row, for example

   ```text
   aoa,mach,cl
   2.0,0.30,0.412
   ...
   ```
3. **Fit and check trust.**

   ```console
   $ acd surrogate fit runs.csv --inputs aoa,mach --output cl --model kriging --cv
   ```

   The report gives the training fit (an interpolating model reproduces the training points, so this says little),
   and, with `--cv`, the **leave-one-out cross-validation**: each run is left out in turn, the model is refitted on the rest and asked to
   predict it. Read the held-out numbers:

   | Metric | Meaning |
   |---|---|
   | RMSE | Typical error, in the units of the output |
   | max error | Worst held-out error: what you can be surprised by |
   | R2 | 1 is perfect; 0 is no better than predicting the mean; negative is worse |

   The verdict line is a rule of thumb: R2 of 0.9 or more is called trustworthy inside the sampled range, 0.5 to 0.9 rough, below that not trustworthy.
   Use `--folds 5` for k-fold on large tables and `--cv-out cv.csv` to see the held-out prediction of every run.
4. **Predict.**

   ```console
   $ acd surrogate predict runs.csv --inputs aoa,mach --output cl --model kriging --at points.csv --out pred.csv
   ```

   `points.csv` needs the input columns. The output repeats them and adds the prediction, for Kriging also `<output>_std` (the
   predictive standard deviation), and `in_range`, which is `no` for a point outside the box of the training inputs. A warning is printed for those:
   a surrogate extrapolates badly, and the Kriging standard deviation does not capture that fully.

`fit` and `predict` both refit from the CSV (it takes milliseconds to seconds), so there is no model file to keep in step with the data.

## Which model

* **`rbf`**: radial basis function interpolation with a cubic kernel and a linear polynomial tail. No tuning, exact at the training
  points, good default for smooth responses. For noisy results add `--ridge 1e-3` (or larger) to smooth instead of interpolating.
* **`kriging`** (default): Gaussian process regression with an anisotropic squared-exponential kernel, one length scale per input,
  chosen by maximising the log marginal likelihood (Nelder-Mead from two fixed starts, so the result is reproducible). It also gives an
  uncertainty at every point, useful to decide where to run the next CFD case. The length scales are reported on inputs scaled to the unit cube:
  a small value marks an input the output reacts to strongly, a large one an input that hardly matters. For noisy data raise `--nugget`.

Inputs are scaled to the training range and the output is standardised, so columns in different units need no preparation.

## Limits

* Trust the surrogate only inside the sampled box, and only after cross-validation. Cross-validation is optimistic when runs cluster.
* Duplicate input rows make the system singular (error message): average them first, or use `--ridge` / `--nugget`.
* The fit is dense linear algebra: a few hundred runs are fine, thousands are slow.
* The surrogate does not feed the sizing automatically. Use its predictions to build the tables you put into the project.

## Method and sources

RBF and Kriging follow Forrester, Sobester and Keane, *Engineering Design via Surrogate Modelling* (2008), Chapter 3; the predictive mean and variance
are Rasmussen and Williams, *Gaussian Processes for Machine Learning* (2006), Eq. 2.25 and 2.26. The unit tests check the code
on the Branin function and on a sine.
