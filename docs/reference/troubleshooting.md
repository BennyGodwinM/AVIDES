# Troubleshooting

## Messages

`cannot parse quantity '...' (expected a number or '<number> <unit>')`
: A value is not a number and not `number unit`. Check for a missing space, a comma as decimal
  separator, or a stray character: `"5000ft"` is wrong, `"5000 ft"` is right.

`unknown unit 'xx'`
: The unit is not in the [accepted list](units.md).

`unit 'kg' is not a Length`
: The unit's dimension does not match the field.

`project file is not valid: ...`
: A TOML syntax error or an unknown or missing key. The message gives the line.

`invalid project: at least one constraint is required`
: Add a `[[constraints]]` table.

`invalid project: sweep needs 0 < ws_min < ws_max`
: Check the order and units of `ws_min`/`ws_max`. A bare number is N/m²: 100 is 100 N/m², not 100 psf.

`constraint '...' has an unreasonable beta`
: `beta` must be above 0 and at most 1.2.

`constraint '...': distance must be positive` (or another input name)
: The value cannot happen physically: a negative or zero distance, speed, Mach number or load
  factor, or `nan`/`inf`. Correct the named input. Altitudes must lie between -5 and 86 km.

`No feasible design point found.`
: See [When no design exists](../workflow/reading-results.md).

## Problems

**The diagram is empty or flat.** Probably a unit slip: `ws_min = 40` is 40 N/m², about 0.8 psf.
Write `"40 psf"`.

**A constraint line stops or never appears.** The condition is unreachable at those wing
loadings (CL above CLmax). Raise `cl_max_clean`, lower `n` or the speed, or restrict the sweep.

**`acd-mdo` says it cannot find Python or the engine.** Run `acd-mdo engine` to see what it
found; set `ACD_PYTHON` or `--python`, and `ACD_MDO_ENGINE` or `--engine`.

**`acd-mdo` is slow the first time.** Python and OpenMDAO need about a second to start, and each
worker process of a study starts its own interpreter; the optimization itself takes a few
hundred milliseconds. Use `acd run` for quick interactive iteration.

**`acd-mdo` finds a different optimum from `acd`.** A difference beyond $10^{-6}$ is a bug:
please open an issue with the project file. A small difference at a ceiling is expected for
objectives other than takeoff weight, because the Rust engine's one-dimensional search handles only
the three weight objectives.

**A multistart run says "6/8 feasible".** Some random starting points were in a region where the
closure fails or a condition is unreachable. That is normal; what matters is *distinct optima*.

**The app shows a slider value different from my project.** Sliders do not clamp; if a value looks different, check the units
(*Units* in the sidebar) and that the project you loaded is the file you edited.

**Text in the Windows console shows `?` for `²` or `λ`.** Use Windows Terminal, or set the
console code page to UTF-8 (`chcp 65001`).

**The window does not open, or the app says no graphics device.** AVIDES draws with the GPU. If that
fails it retries once with software rendering (slower but works on virtual machines and remote
desktops). If both fail, update the graphics driver, or on Linux install Mesa (`libgl1-mesa-dri`).
Set `LIBGL_ALWAYS_SOFTWARE=1` to force the software path.

## Reporting a bug

Open an issue at <https://github.com/BennyGodwinM/AVIDES/issues> with the
project file, the command, the output, and `acd --version`.
