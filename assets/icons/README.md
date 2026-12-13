# App icons (single source of truth)

Pareto-front mark, black and grey. Edit `icon.svg`, then regenerate the rest.

- `icon.svg` / `icon-1024.png`: rounded master (Windows, macOS, docs).
- `icon-fullbleed.svg`: square, opaque master for iOS (the OS applies the mask).
- `acd.ico` (also copied to `packaging/windows/acd.ico`), `acd.icns` (macOS).
- `ios/AppIcon.appiconset/`: iPhone and iPad set with `Contents.json`.
- `favicon.ico`, `apple-touch-icon.png`, `docs/_static/logo.*`: docs site.
- `banner.png` / `banner.svg`: README banner.
- `icon-256.rgba`: raw window icon embedded by `acd-ui`.
