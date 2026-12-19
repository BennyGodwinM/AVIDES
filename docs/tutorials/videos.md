# Video tutorials

Four narrated walkthroughs recorded in 4K (3840 x 2160) from the real app. Each is about five minutes. They start on the start screen, so you can follow along with the same example project. Press the player's full-screen button for the full resolution.

```{note}
The videos were recorded on AVIDES 1.0 (web build). Screens change as the app grows; the written guide in this site is always the current reference.
```

(cessna-172)=
## Sizing a Cessna 172

Start screen, constraint diagram, weight buildup, the built-in optimizer and a comparison with the published Cessna 172S numbers.

```{raw} html
<video controls preload="metadata" poster="../_static/videos/cessna-172.jpg" playsinline style="width:100%;max-width:1280px;border-radius:8px" src="../_static/videos/cessna-172-4k.mp4"></video>
```

A four-seat piston single sized from its public requirements only. The sized takeoff weight, wing area and power are compared with the Textron and Plane and Pilot figures cited in [Benchmarks](../about/benchmarks.md).

[Download the 4K video](../_static/videos/cessna-172-4k.mp4)

(f-16)=
## Sizing an F-16 class fighter

The Mach 2 requirement that sets the thrust, Explain this design, buildup with static stability, and the performance tab.

```{raw} html
<video controls preload="metadata" poster="../_static/videos/f-16.jpg" playsinline style="width:100%;max-width:1280px;border-radius:8px" src="../_static/videos/f-16-4k.mp4"></video>
```

Only requirements are given; the clean takeoff weight, wing area and thrust are compared with the published F-16A figures in [Benchmarks](../about/benchmarks.md). Payload, radius and takeoff roll are assumptions, as the project file says.

[Download the 4K video](../_static/videos/f-16-4k.mp4)

(bixler-2)=
## Sizing a Bixler 2 class glider

The same workflow at model scale: stall and climb set the wing, then tinker with the landing CLmax.

```{raw} html
<video controls preload="metadata" poster="../_static/videos/bixler-2.jpg" playsinline style="width:100%;max-width:1280px;border-radius:8px" src="../_static/videos/bixler-2-4k.mp4"></video>
```

The span and flying weight come from the Hobbyking product page. The wing area, polar and CLmax are labelled placeholders in `examples/bixler.toml`; replace them with measurements from your own model.

[Download the 4K video](../_static/videos/bixler-2-4k.mp4)

(v-22-osprey)=
## The V-22 Osprey in the Vertical lift tab

Why hover out of ground effect sets the installed power, the mass buildup, and a disk-loading what-if.

```{raw} html
<video controls preload="metadata" poster="../_static/videos/v-22-osprey.jpg" playsinline style="width:100%;max-width:1280px;border-radius:8px" src="../_static/videos/v-22-osprey-4k.mp4"></video>
```

`examples-vtol/v22_osprey.toml` uses published data with sources. The gross mass is calibrated to the published maximum takeoff mass, so it is an input, not an independent check; the rotor radius and installed power are the comparisons.

[Download the 4K video](../_static/videos/v-22-osprey-4k.mp4)

## Make your own

The recording tools live in `tools/videos/` (Playwright plus a local text-to-speech voice). See the README there.
