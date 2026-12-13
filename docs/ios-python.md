# Running the OpenMDAO engine on iPad: embedded CPython

Status: research plus a spike (`crates/acd-pyembed`). Written 2026-12-13. Versions below were read from the sources named; nothing about iOS has been run on a Mac by this spike (see "What was verified").

## Recommendation

1. **Do not plan on shipping full OpenMDAO to the iPad.** SciPy has no iOS wheels (see below), and the engine imports `scipy.optimize` (SLSQP, NNLS) and `scipy.stats.qmc` at module level. OpenMDAO itself imports SciPy. Until SciPy builds for iOS, the Python path cannot start on a device.
2. Make the **native Rust optimizer the iPad engine**. Keep Python as the desktop full-OpenMDAO engine and as the iPad fallback only if SciPy lands.
3. Keep `acd-pyembed` as the in-process hook: it removes the subprocess and process-pool blockers, and is verified on a Linux host to give identical results to the subprocess bridge. It becomes useful on iOS the day a SciPy iOS wheel exists (or if the engine's SciPy use is replaced, which is a larger change than the embed).

## Which Python to embed

- iOS is a Tier 3 platform since CPython 3.13 ([PEP 730](https://peps.python.org/pep-0730/), [Using Python on iOS](https://docs.python.org/3.14/using/ios.html)). Embedding only; there is no `python` executable.
- [BeeWare Python-Apple-support](https://github.com/beeware/Python-Apple-support) ships prebuilt `Python-<ver>-iOS-support.bN.tar.gz` with a signed-ready `Python.xcframework` (device arm64, simulator arm64 and x86_64, minimum iOS 13.0). Release assets probed on 2026-12-13: `3.13-b19` and `3.14-b15` exist; `main` builds 3.15.
- **Choice: Python 3.13 (`3.13-b19`).** The host dev interpreter here is 3.13.18, PyPI iOS wheels exist for cp313 and cp314, and 3.13 is the oldest version with upstream iOS support, so the most wheels exist for it. 3.14 is a drop-in change of `PY_SUPPORT_TAG`/`PY_VER` in `ios/build.sh`.

## Wheels (PyPI and BeeWare index, checked 2026-12-13)

| Package | Latest | iOS wheel? |
|---|---|---|
| numpy | 2.5.5 on PyPI; 2.6.0rc1 has `ios_17_0_arm64_{iphoneos,iphonesimulator}` cp313/cp314 | Yes, on the [BeeWare index](https://pypi.anaconda.org/beeware/simple/numpy/) (2.5.2.post1, cp313 to cp315, iOS 13.0 and 17.0 tags) and on PyPI from the 2.6 release candidate. PyPI [accepts iOS wheels](https://socket.dev/blog/pypi-now-supports-ios-and-android-wheels-for-mobile-python-development). 2.5.5 itself: none. |
| scipy | 1.18.1 | **No.** No iOS wheel on PyPI (any release) and no `scipy` project on the BeeWare index. SciPy needs a Fortran toolchain for iOS, which does not exist upstream ([State of Fortran on iOS](https://meow464.neocities.org/blog/state-of-fortran-on-ios), 2022; I found no newer sign it is solved). **Hard blocker.** |
| networkx 3.7, packaging 26.4, requests 2.34.2, numpydoc 1.11.0 | | Pure Python wheels (`py3-none-any`): install unchanged. |
| openmdao | 3.45.2 | Pure Python wheel; depends on `networkx>=3.3, numpy!=2.4.0,>=2.0, packaging, requests, scipy>=1.13`, so it is blocked by SciPy. |
| pyoptsparse | optional | Not on PyPI JSON API at probe time and needs compiled Fortran optimizers; not applicable. |

The [BeeWare mobile-wheels table](https://beeware.org/mobile-wheels/) tracks the top 360 binary packages; its list is rendered by JavaScript so I could not read SciPy's row directly. The `ios-simulator-link` workflow job also tries `pip download` for the iOS platform tag and prints the result for each package.

## App Store constraints and what they mean here

From [Using Python on iOS](https://docs.python.org/3.14/using/ios.html):
- Every binary extension module must be a dynamic library in its own **framework** under `Frameworks/`, with an `Info.plist`, signed. `.so` files are converted to `Frameworks/<dotted.name>.framework` plus `.fwork` marker files (the `install_python` / `install_site_packages` build-phase helpers inside the xcframework do this). No executable binary outside `Frameworks`.
- Since April 2025 third-party native libraries (OpenSSL for example) need an `.xcprivacy` manifest.
- Interpreter must run with UTF-8 mode, unbuffered stdio, no bytecode writing, `home` set to the bundle's `python` folder. `pyo3` with `auto-initialize` does not set these; the host must use the C-API config (PyConfig) before calling `acd_pyembed_run`, or the spike needs a pre-init step. **Not done in this spike.**
- `subprocess` and `fork` are unavailable to an App Store app. That kills both existing paths: the Rust bridge spawns `python -m acd_mdo` (`crates/acd-mdo/src/lib.rs`), and `optimize.run_jobs` uses `ProcessPoolExecutor` with a spawn context. The spike runs in-process and forces `workers = 1`, which the engine already supports (serial branch of `run_jobs`), so **no `python/` edits were needed**. Cost: multistart/Pareto batches run on one core (the engine already stays serial below 48 jobs).
- Review is stricter on downloading executable code: bundle `acd_mdo` and its wheels in the app and never fetch code at run time.

## What the spike is

`crates/acd-pyembed` (own `[workspace]` and `Cargo.lock`, not a member of the main workspace, so normal CI and `--locked` are untouched):

- `run_request(engine_dir, request_json) -> Result<String, String>`: same JSON in and out as `python -m acd_mdo --stdin`, executed in an embedded interpreter through pyo3 0.30 (`Python::attach`). Glue is `src/shim.py`; engine errors come back as `{"error": ...}`.
- C ABI for a Swift/ObjC host: `acd_pyembed_run` and `acd_pyembed_free`.
- Feature `embed` (off by default); without it the crate compiles with no Python and returns an error.
- `src/main.rs`: `acd-pyembed --engine python/ < request.json` and `--version`, for the host check.
- `tests/parity.sh`: runs the same `acd-mdo run X.toml --dump-request` JSON through the subprocess and the embed and compares every field (floats to 1e-9, ignoring wall-clock timings and `workers`).
- `ios/build.sh`, `ios/host.c`, `.github/workflows/ios-python.yml`: attempt a simulator and device link of the static library with `Python.xcframework` (`PYO3_CROSS_LIB_DIR` set to the xcframework slice), plus the Linux parity job.

## What was verified

- **Verified (Linux, Python 3.13.18, openmdao 3.45.2, numpy 2.5.5, scipy 1.18.1):** embed and subprocess return identical result JSON for `examples/class_light.toml` and `class_fighter.toml`, and for a multistart request. Wall time is the same order (about 0.8 s each, dominated by importing OpenMDAO). `cargo clippy --features embed` is clean.
- **Verified on a macos-15 GitHub runner (workflow `ios-python.yml`, run 49074681331):** `ios/build.sh` downloaded `Python-3.13-iOS-support.b19`, cross-built `libacd_pyembed.a` with pyo3 (`PYO3_CROSS_LIB_DIR` pointing at the `platform-config/<arch>/_sysconfigdata*.py` directory inside the xcframework) for `aarch64-apple-ios-sim` and `aarch64-apple-ios`, and linked a C host against `-framework Python` into an arm64 Mach-O executable ("LINK OK" for both). So the Rust-to-embedded-Python link on iOS works.
- **Not verified:** running anything on the simulator or a device. The interpreter has not been initialised on iOS (PyConfig settings, bundle layout, framework conversion of `.so` files are untested), and even then NumPy and SciPy wheels would have to be installed: in the same job `pip download --platform ios_13_0_arm64_iphonesimulator --python-version 3.13` found no numpy and no scipy on PyPI (numpy iOS wheels there are only in 2.6.0rc1 with the `ios_17_0` tag, and on the BeeWare index), while networkx, packaging, requests and openmdao resolved (pure Python). End-to-end on iPad is blocked by SciPy, not merely untested.
- Not covered: the live progress/cancel protocol (`--live`, stderr events) has no embed equivalent yet; it would be a callback passed to `progress.enable`.

## Paths forward if Python stays on the table

1. Wait for or build a SciPy iOS wheel (needs a Fortran-free build: SciPy 1.15+ moved some Fortran to C, but LAPACK/BLAS wrappers still need a LAPACK; iOS can use Accelerate only via a patched build). BeeWare's Mobile Forge is the place to build it ([beeware/mobile-forge](https://github.com/beeware/mobile-forge)); this is a research project of its own.
2. Replace the engine's few SciPy calls (SLSQP via OpenMDAO `ScipyOptimizeDriver`, `nnls`, `qmc`) with Rust or pure NumPy. That is what the native Rust optimizer effectively does, and then OpenMDAO is no longer needed on device.
3. Run OpenMDAO on a Mac or server and call it from the iPad over HTTP. Avoids App Store process rules entirely.
