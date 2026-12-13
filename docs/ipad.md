# iPad app

The iPad build runs the same Rust app as the desktop version, drawn with Metal, with a touch-first layout.

## What runs on the iPad

- Sizing, constraint diagrams, requirements, buildups, trade studies and reports use the pure-Rust core and run on the device.
- Optimization uses the built-in native Rust optimizer (SLSQP with multistart and KKT analysis), which has an OpenMDAO tab with the engine fixed to "Native Rust". iOS forbids the child processes the Python engine needs, so full OpenMDAO runs on a Mac or PC.
- Projects are the same TOML files as the desktop app. They live in the app's Documents folder, which appears in the Files app (iCloud Drive, AirDrop and desktop transfer all work).
- In the Editor, the Presets, import/export panel has **Open from Files…** and **Save to Files…**, which use the system Files picker, so a project can be opened from or saved to iCloud Drive, On My iPad or any other location.
- Desktop-only features (auto-update, opening folders in an explorer, external tools that need processes) are hidden, with a note that they run on a Mac or PC companion.

## Touch behaviour

Controls are at least 44 pt. At narrow widths (split view, Slide Over) the sidebar becomes a drawer. Plots pan and zoom with two fingers and design points are picked by tapping. Apple Pencil acts as a precise pointer.

## Building

CI builds the simulator app on macOS (`.github/workflows/ios.yml`) and uploads a launch screenshot. Locally, on a Mac:

```
rustup target add aarch64-apple-ios-sim
cargo build --release --target aarch64-apple-ios-sim -p acd-ios
cd ios && xcodegen generate --spec project.yml
```

The project is unsigned. Installing on a physical iPad needs an Apple Developer account and Xcode on a Mac (or TestFlight).

## Related

On-device OpenMDAO is blocked by missing SciPy iOS wheels (see `docs/ios-python.md`). On-device CFD is feasible for small cases but has licence limits (see `docs/ios-cfd.md`).
