# UI design system

Tokens live in `crates/acd-ui/src/theme.rs` (`palette`, `apply`, `RADIUS`, `DUR`); the Mac and iPad ports must reuse them.

## Colour (dark = OLED)
| Token | Dark | Use |
|---|---|---|
| bg | `#000000` | canvas, so OLED pixels are off |
| panel | `#0a0a0a` | top bar, sidebar, status bar |
| card | `#121212` | raised surfaces |
| card_hover | `#1c1c1c` | hover, inputs |
| border | `#262626` | 1 px hairlines |
| text / dim | `#ececec` / `#8c8c8c` | primary / secondary text |
| accent | `#5a9cf8` | the only brand colour: selection, primary action, focus |
| good / warn / bad | `#4ac28a` / `#e0aa3a` / `#f06a6a` | status only, never decoration |

## Scales
- Spacing: 4, 8, 12, 16, 24 px. Card padding 12, page margin 14-16.
- Type: heading 19, body 13.5, small 11.5, mono 12.5. Section labels are small caps-style (`card_title`).
- Radius 8 (cards), 6 (controls). Motion 120-220 ms ease-out, opacity or position only.

## Layout rules
- The quick-controls sidebar appears only on live tabs (Overview, Diagram, 3D surface, Buildup, Trade study); form tabs (Editor, Requirements, OpenMDAO, Tools, Reports) use the full width.
- Plots: quiet grid, series colours from `series_color`, legends never overlap data.
- Screenshots for review: `tools/ui-shots.sh <outdir>`.
