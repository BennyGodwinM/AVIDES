# Video tutorials

Start with [your first design](#first-design), a five minute video of the main tutorial. The four case studies after it are longer (seven to thirteen minutes) and stop at each screen for the theory behind it: the constraint equations, the weight closure, the optimality conditions and, for the V-22, momentum theory. Press the player's full-screen button for the full resolution.

```{note}
The four case studies were recorded on AVIDES 1.2, before the six-step bar, so their tab names and layout differ from today's app. Screens change as the app grows; the written guide in this site is always the current reference. Photos are credited on screen: the F-16 and V-22 photos are US Air Force public domain, and the Cessna photo is by Eddie Maloney, CC BY-SA 2.0, via Wikimedia Commons.
```

(first-design)=
The offline copy of the guide, the one installed with the app, leaves the videos out. There, watch them on the
[online video page](https://bennygodwinm.github.io/AVIDES/tutorials/videos.html).

## Your first design

The main tutorial from blank project to saved report: the mission, the constraint diagram, comparing configurations, the optimizer, the three-view and the report (about 5 minutes).

```{raw} html
<video controls preload="metadata" poster="../_static/videos/first-design.jpg" playsinline style="width:100%;max-width:1280px;border-radius:8px" src="../_static/videos/first-design-4k.mp4"></video>
```

Follow along in the app: on the start screen, pick **Design a four-seat light aircraft**.

[Download the 4K video](../_static/videos/first-design-4k.mp4) · [1080p copy](../_static/videos/first-design.mp4)

(cessna-172)=
## Sizing a Cessna 172

Start screen, the master equation, stall and cruise, weight closure, the optimizer's Lagrange multipliers and a comparison with the published Cessna 172S numbers (about 13 minutes).

```{raw} html
<video controls preload="metadata" poster="../_static/videos/cessna-172.jpg" playsinline style="width:100%;max-width:1280px;border-radius:8px" src="../_static/videos/cessna-172-4k.mp4"></video>
```

A four-seat piston single sized from its public requirements only. The sized takeoff weight, wing area and power are compared with the Textron and Plane and Pilot figures cited in [Benchmarks](../about/benchmarks.md).

[Download the 4K video](../_static/videos/cessna-172-4k.mp4) · [1080p copy](../_static/videos/cessna-172.mp4)

(f-16)=
## Sizing an F-16 class fighter

The Mach 2 dash that sets the thrust, the landing roll that caps wing loading, Explain this design, empty weight, and the performance tab (about 11 minutes).

```{raw} html
<video controls preload="metadata" poster="../_static/videos/f-16.jpg" playsinline style="width:100%;max-width:1280px;border-radius:8px" src="../_static/videos/f-16-4k.mp4"></video>
```

Only requirements are given; the clean takeoff weight, wing area and thrust are compared with the published F-16A figures in [Benchmarks](../about/benchmarks.md). Payload, radius and takeoff roll are assumptions, as the project file says.

[Download the 4K video](../_static/videos/f-16-4k.mp4) · [1080p copy](../_static/videos/f-16.mp4)

(bixler-2)=
## Sizing a Bixler 2 class glider

The same workflow at model scale: stall and climb set the wing, low Reynolds number, and what to trust when most inputs are placeholders (about 8 minutes).

```{raw} html
<video controls preload="metadata" poster="../_static/videos/bixler-2.jpg" playsinline style="width:100%;max-width:1280px;border-radius:8px" src="../_static/videos/bixler-2-4k.mp4"></video>
```

The span and flying weight come from the Hobbyking product page. The wing area, polar and CLmax are labelled placeholders in `examples/bixler.toml`; replace them with measurements from your own model.

[Download the 4K video](../_static/videos/bixler-2-4k.mp4) · [1080p copy](../_static/videos/bixler-2.mp4)

(v-22-osprey)=
## The V-22 Osprey in the Vertical lift tab

Momentum theory, why hover out of ground effect sets the installed power, the mass buildup, and a disk-loading what-if (about 8 minutes).

```{raw} html
<video controls preload="metadata" poster="../_static/videos/v-22-osprey.jpg" playsinline style="width:100%;max-width:1280px;border-radius:8px" src="../_static/videos/v-22-osprey-4k.mp4"></video>
```

`examples-vtol/v22_osprey.toml` uses published data with sources. The gross mass is calibrated to the published maximum takeoff mass, so it is an input, not an independent check; the rotor radius and installed power are the comparisons.

[Download the 4K video](../_static/videos/v-22-osprey-4k.mp4) · [1080p copy](../_static/videos/v-22-osprey.mp4)

## Make your own

The recording tools live in `tools/videos/` (Playwright plus the Kokoro text-to-speech voice and LaTeX cards). See the README there.
