"""Human-readable outputs: console summary, self-contained HTML report, CSV tables."""

from __future__ import annotations

import csv
import html
import io

from .units import fmt, show

OBJ_DIM = {"takeoff_weight": "mass", "empty_weight": "mass", "fuel_weight": "mass", "wing_area": "area", "installed": None, "cost": None}
COLORS = ["#4e79a7", "#f28e2b", "#59a14f", "#e15759", "#b07aa1", "#76b7b2", "#edc948", "#9c755f"]


def _obj(r: dict, key: str, value: float, u: str) -> str:
    if key == "installed":
        return f"{value / 1000:.2f} kW" if "P/W" in r["axis_label"] else f"{value / 1000:.2f} kN"
    if key == "cost":
        return f"${value / 1e6:,.2f} M per aircraft (2012 USD)"
    return fmt(u, OBJ_DIM[key], value)


def summary(r: dict, units: str | None = None) -> str:
    u = units or r["units"]
    d = r["design"]
    mdl = r.get("model", {})
    loading_label, loading = r["axis_label"], d["loading"]
    if u == "imperial" and loading_label.startswith("P/W"):
        loading_label, loading = "P/W (hp/lbf)", loading * 0.0059652  # 1 W/N = 0.0059652 hp/lbf
    lines = [
        f"{r['project']}: OpenMDAO {r['engine']['openmdao']}, {r['optimizer']}, status {r['status'].upper()}",
        f"  model          {mdl.get('method', 'mattingly')} method, {mdl.get('layout', 'conventional')} layout"
        + (f" with {mdl['lift_system'].replace('_', ' ')} lift" if mdl.get("lift_system", "none") != "none" else "")
        + f", {mdl.get('weight_model', 'simple')} weights",
        "  objective      " + ", ".join(f"{k} = {_obj(r, k, v, u)}" for k, v in d["objective"].items()),
        f"  W/S            {fmt(u, 'wing_loading', d['ws'])}",
        f"  {loading_label:<14} {loading:.4f}",
        f"  wing area      {fmt(u, 'area', d['wing_area'])}",
        f"  buildup        payload {fmt(u, 'mass', d['payload'])} | fuel {fmt(u, 'mass', d['fuel'])} | wing {fmt(u, 'mass', d['wing'])} | engine {fmt(u, 'mass', d['engine'])} | other {fmt(u, 'mass', d['fixed'])}"
        + (f" | lift system {fmt(u, 'mass', d['lift_system'])}" if d.get("lift_system") else ""),
    ]
    for k, v in d["design_variables"].items():
        lines.append(f"  {k:<14} {v:.5g}")
    g = d.get("geometry")
    if g:
        lines.append(
            f"  geometry       AR {g['aspect_ratio']:.3g} | sweep {g['sweep']:.3g} deg | t/c {g['thickness']:.3g} | span {fmt(u, 'length', g['span'])} | CD0 {g['cd0']:.4f} | K1 {g['k1']:.4f}"
        )
    act = [c for c in r["constraints"] if c["active"]]
    lines.append("  active         " + (", ".join(f"{c['name']} (λ={c['multiplier']:.4g})" for c in act) or "none (unconstrained minimum)"))
    k = r["kkt"]
    lines.append(
        f"  KKT            stationarity {k['stationarity']:.2e}, max violation {k['max_violation']:.2e}"
        + (f", active bounds: {', '.join(b['variable'] + ' ' + b['side'] for b in k['active_bounds'])}" if k["active_bounds"] else "")
    )
    if "derivative_check" in r:
        dc = r["derivative_check"]
        lines.append(f"  derivatives    max rel. error {dc['max_relative_error']:.1e} over {dc['pairs']} pairs ({'ok' if dc['ok'] else 'CHECK'})")
    if r.get("sensitivities"):
        top = r["sensitivities"][:5]
        lines.append("  top drivers    " + "; ".join(f"{s['label']} e={s['elasticity']:+.3f}" for s in top if s["elasticity"] is not None))
    if "multistart" in r:
        m = r["multistart"]
        lines.append(f"  multistart     {m['feasible']}/{m['starts']} feasible, {m['distinct_optima']} distinct optima")
    if "doe" in r:
        d = r["doe"]
        eff = "; ".join(f"{e['param']} {e['standardized_effect']:+.2f}" for e in d["effects"][:4])
        lines.append(f"  doe            {d['feasible']}/{d['samples']} feasible ({d['method']}); main effects: {eff}")
    if "baseline" in r and r["baseline"]["improvement"] is not None:
        b = r["baseline"]["improvement"]
        lines.append(f"  vs start geom. objective {100 * abs(b):.2f}% {'lower (better)' if b >= 0 else 'higher (worse)'} than the {r['baseline']['label']}")
    if "reference" in r and r["reference"].get("available"):
        ref = r["reference"]
        imp = ref["objective_rel_improvement"]
        if imp is None:
            lines.append(
                "  vs Rust        not comparable (the optimizer applies the geometry model or [mdo.check_constraints], which the Rust engine does not model)"
            )
        else:
            same = abs(imp) < 1e-6 and ref["ws_rel_diff"] < 1e-4
            txt = (
                "same optimum as the Rust engine (objective within 1e-6)"
                if same
                else f"objective {100 * abs(imp):.4f}% {'lower (better)' if imp >= 0 else 'higher (worse)'} than Rust, W/S differs {100 * ref['ws_rel_diff']:.3f}%"
            )
            lines.append("  vs Rust        " + txt)
    lines.append(f"  time           {1000 * r['seconds']:.0f} ms")
    return "\n".join(lines)


# ---------------------------------------------------------------------------------------


def _svg_diagram(r: dict, u: str) -> str:
    env = r["envelope"]
    names = [n for n, _ in env[0]["per"]] if env else []
    W, H, L, B = 720, 420, 64, 46
    xs = [show(u, "wing_loading", e["ws"])[0] for e in env]
    ys = [v for e in env for _, v in e["per"] if v is not None]
    d = r["design"]
    if not xs or not ys:
        return ""
    x0, x1 = min(xs), max(xs)
    y1 = max(max(ys), d["loading"]) * 1.15
    y1 = min(y1, 3 * d["loading"]) if d["loading"] > 0 else y1

    def X(v):
        return L + (v - x0) / (x1 - x0 or 1) * (W - L - 16)

    def Y(v):
        return H - B - v / y1 * (H - B - 14)

    out = [f'<svg viewBox="0 0 {W} {H}" width="100%" role="img" aria-label="constraint diagram">']
    out.append(f'<rect x="{L}" y="14" width="{W - L - 16}" height="{H - B - 14}" fill="none" stroke="#bbb"/>')
    for k, name in enumerate(names):
        pts = [f"{X(x):.1f},{Y(min(e['per'][k][1], y1)):.1f}" for x, e in zip(xs, env) if e["per"][k][1] is not None]
        if pts:
            out.append(
                f'<polyline fill="none" stroke="{COLORS[k % len(COLORS)]}" stroke-width="2" points="{" ".join(pts)}"><title>{html.escape(name)}</title></polyline>'
            )
    for c in r["constraints"]:
        if c["kind"] == "wing_loading" and c.get("ws_max"):
            xv = show(u, "wing_loading", c["ws_max"])[0]
            if x0 <= xv <= x1:
                out.append(
                    f'<line x1="{X(xv):.1f}" x2="{X(xv):.1f}" y1="14" y2="{H - B}" stroke="#555" stroke-dasharray="5 4"><title>{html.escape(c["name"])}</title></line>'
                )
    dx = show(u, "wing_loading", d["ws"])[0]
    out.append(f'<circle cx="{X(dx):.1f}" cy="{Y(d["loading"]):.1f}" r="6" fill="#111"><title>optimum</title></circle>')
    _, wl = show(u, "wing_loading", 1.0)
    out.append(f'<text x="{(L + W) / 2}" y="{H - 10}" text-anchor="middle" font-size="13">W/S ({wl})</text>')
    out.append(
        f'<text x="16" y="{(H - B) / 2}" font-size="13" transform="rotate(-90 16 {(H - B) / 2})" text-anchor="middle">{html.escape(r["axis_label"])}</text>'
    )
    for t in range(5):
        v = x0 + (x1 - x0) * t / 4
        out.append(f'<text x="{X(v):.1f}" y="{H - B + 16}" text-anchor="middle" font-size="11">{v:.0f}</text>')
        w = y1 * t / 4
        out.append(f'<text x="{L - 6}" y="{Y(w) + 4:.1f}" text-anchor="end" font-size="11">{w:.2f}</text>')
    out.append("</svg>")
    legend = "".join(f'<span class="lg"><i style="background:{COLORS[k % len(COLORS)]}"></i>{html.escape(n)}</span>' for k, n in enumerate(names))
    return "".join(out) + f'<div class="legend">{legend}<span class="lg"><i style="background:#555"></i>wing-loading limits (dashed)</span></div>'


def _table(head, rows) -> str:
    h = "".join(f"<th>{html.escape(str(x))}</th>" for x in head)
    b = "".join("<tr>" + "".join(f"<td>{html.escape(str(x))}</td>" for x in row) + "</tr>" for row in rows)
    return f"<table><thead><tr>{h}</tr></thead><tbody>{b}</tbody></table>"


def _g(v, digits=4):
    if v is None:
        return ""
    if abs(v) < 10 ** (-digits - 2):
        v = 0.0
    return f"{v:.{digits}g}"


def html_report(r: dict, units: str | None = None) -> str:
    u = units or r["units"]
    d = r["design"]
    parts = [
        "<!DOCTYPE html><html><head><meta charset='utf-8'>",
        f"<title>{html.escape(r['project'])}: OpenMDAO optimization</title>",
        "<style>body{font:14px/1.45 system-ui,sans-serif;max-width:980px;margin:24px auto;padding:0 16px;color:#1b1b1b}"
        "table{border-collapse:collapse;margin:8px 0 18px;width:100%}td,th{border-bottom:1px solid #e3e3e3;padding:4px 8px;text-align:left}"
        "th{background:#f6f6f6}.ok{color:#1a7f37}.bad{color:#b42318}.legend{font-size:12px;margin:4px 0 16px}.lg{margin-right:14px;white-space:nowrap}"
        ".lg i{display:inline-block;width:14px;height:3px;margin-right:5px;vertical-align:middle}code{background:#f3f3f3;padding:1px 4px}</style></head><body>",
        f"<h1>{html.escape(r['project'])}</h1>",
        f"<p>{html.escape(', '.join(f'{k.replace(chr(95), chr(32))}: {v}' for k, v in r.get('model', {}).items()))}</p>",
        f"<p>OpenMDAO {r['engine']['openmdao']} · {r['optimizer']} · status <b class='{'ok' if r['status'] == 'optimal' else 'bad'}'>{r['status']}</b> · {1000 * r['seconds']:.0f} ms</p>",
        "<h2>Design point</h2>",
        _table(
            ["Quantity", "Value"],
            [[f"Objective: {k.replace('_', ' ')}", _obj(r, k, v, u)] for k, v in d["objective"].items()]
            + [
                ["Wing loading W/S", fmt(u, "wing_loading", d["ws"])],
                [r["axis_label"], f"{d['loading']:.4f}"],
                ["Takeoff weight", fmt(u, "mass", d["w0"])],
                ["Wing area", fmt(u, "area", d["wing_area"])],
                ["Installed SL static " + ("power" if "P/W" in r["axis_label"] else "thrust"), _obj(r, "installed", d["installed"], u)],
            ]
            + [[k, f"{v:.5g}"] for k, v in d["design_variables"].items()],
        ),
        "<h2>Constraint diagram</h2>",
        _svg_diagram(r, u),
        "<h2>Weight buildup</h2>",
        _table(
            ["Item", "Mass", "Fraction of W0"],
            [
                [k.replace("_", " ").capitalize(), fmt(u, "mass", d[k]), f"{d[k] / d['w0']:.3f}"]
                for k in ("payload", "fuel", "wing", "engine", "fixed", "lift_system", "growth")
                if k not in ("lift_system", "growth") or d.get(k)
            ]
            + [["Takeoff", fmt(u, "mass", d["w0"]), "1.000"]],
        ),
        "<h2>Mission</h2>",
        _table(["Segment", "W_end/W_start", "L/D"], [[s["name"], f"{s['fraction']:.4f}", _g(s["l_over_d"])] for s in d["mission"]]),
        "<h2>Constraint analysis</h2>",
        "<p>g ≤ 0 is feasible. λ is the Lagrange multiplier in objective units per unit of normalised margin; only active constraints carry one.</p>",
        _table(
            ["Constraint", "Kind", "Required / limit", "Margin %", "Active", "λ"],
            [
                [
                    c["name"],
                    c["kind"],
                    f"{c['required']:.4f}" if "required" in c else (fmt(u, "wing_loading", c["ws_max"]) if "ws_max" in c else ""),
                    _g(c.get("margin_percent"), 3),
                    "yes" if c["active"] else "",
                    _g(c["multiplier"]) if c["active"] else "",
                ]
                for c in r["constraints"]
                if c["kind"] in ("loading", "wing_loading") or c["active"]
            ],
        ),
        f"<p>{sum(1 for c in r['constraints'] if c['kind'] in ('reachability', 'closure') and not c['active'])} reachability and weight-closure conditions (CL below CLmax, field long enough for rotation, positive thrust lapse, converging weight closure) are satisfied with margin and not listed.</p>",
    ]
    k = r["kkt"]
    parts.append(
        f"<p>KKT: stationarity residual {k['stationarity']:.2e}, max violation {k['max_violation']:.2e}, complementarity {k['complementarity']:.2e}"
        + (f", active bounds: {html.escape(', '.join(b['variable'] + ' ' + b['side'] for b in k['active_bounds']))}" if k["active_bounds"] else "")
        + ".</p>"
    )
    if "derivative_check" in r:
        dc = r["derivative_check"]
        parts.append(
            f"<p>Derivative check ({dc['method']} vs. analytic/complex-step totals): max relative error {dc['max_relative_error']:.1e} over {dc['pairs']} pairs.</p>"
        )
    if r.get("sensitivities"):
        parts.append(
            "<h2>Post-optimal sensitivities</h2><p>Change in the optimum objective per unit change of each input, with re-optimisation implied (envelope theorem). Elasticity is the % change in objective per 1% change in the input. Inputs are in SI.</p>"
        )
        parts.append(
            _table(
                ["Input", "Value (SI)", "d objective / d input", "Elasticity"],
                [
                    [s["label"], _g(s["value"], 5), _g(s["derivative"]), _g(s["elasticity"], 3)]
                    for s in r["sensitivities"]
                    if s["elasticity"] is None or abs(s["elasticity"]) > 1e-9
                ],
            )
        )
    if "multistart" in r:
        m = r["multistart"]
        parts.append(
            f"<h2>Multistart</h2><p>{m['feasible']} of {m['starts']} Latin-hypercube starts converged to a feasible point; {m['distinct_optima']} distinct optimum value(s); spread {_g(m['spread'])}.</p>"
        )
    if "pareto" in r:
        a, b = r["pareto"]["objectives"]
        parts.append(f"<h2>Pareto front: {a} vs {b}</h2>")
        parts.append(
            _table(
                [a, b, "W/S", r["axis_label"], "feasible"],
                [
                    [_g(q[a], 6), _g(q[b], 6), fmt(u, "wing_loading", q["ws"]), f"{q['loading']:.4f}", "yes" if q["feasible"] else "no"]
                    for q in r["pareto"]["points"]
                ],
            )
        )
    for s in r.get("parametric", []):
        parts.append(f"<h2>Parametric study: {html.escape(s['label'])}</h2>")
        parts.append(
            _table(
                ["Value", "Objective", "W0", "W/S", r["axis_label"], "Active"],
                [
                    [
                        fmt(u, s["dim"], q["value"], 3) if s["dim"] else _g(q["value"], 5),
                        ", ".join(_g(v, 6) for v in q["objective"].values()),
                        fmt(u, "mass", q["w0"]),
                        fmt(u, "wing_loading", q["ws"]),
                        f"{q['loading']:.4f}",
                        ", ".join(q["active"]) + ("" if q["feasible"] else " (infeasible)"),
                    ]
                    for q in s["rows"]
                ],
            )
        )
    if "reference" in r and r["reference"].get("available"):
        ref = r["reference"]
        pp = ref["physics_parity"]
        parts.append(
            "<h2>Cross-check with the Rust engine</h2>"
            + _table(
                ["Check", "Value"],
                [
                    ["Rust design W/S", fmt(u, "wing_loading", ref["rust"]["ws"])],
                    ["Required loading at Rust point, relative difference", _g(pp["required_loading_rel_diff"], 3)],
                    ["Objective at Rust point, relative difference", _g(pp["objective_rel_diff"], 3)],
                    [
                        "OpenMDAO objective improvement over Rust (positive = lower objective)",
                        "not comparable (geometry model on)"
                        if ref["objective_rel_improvement"] is None
                        else f"{100 * ref['objective_rel_improvement']:+.5f} %",
                    ],
                ],
            )
        )
    parts.append("</body></html>")
    return "".join(parts)


def sensitivities_csv(r: dict) -> str:
    buf = io.StringIO()
    w = csv.writer(buf)
    w.writerow(["param", "label", "value_si", "d_objective_d_param", "elasticity"])
    for s in r.get("sensitivities", []):
        w.writerow([s["param"], s["label"], s["value"], s["derivative"], s["elasticity"]])
    return buf.getvalue()


def constraints_csv(r: dict) -> str:
    buf = io.StringIO()
    w = csv.writer(buf)
    w.writerow(["name", "kind", "g", "active", "multiplier", "required", "ws_max", "margin_percent"])
    for c in r["constraints"]:
        w.writerow([c["name"], c["kind"], c["g"], c["active"], c["multiplier"], c.get("required", ""), c.get("ws_max", ""), c.get("margin_percent", "")])
    return buf.getvalue()


def pareto_csv(r: dict) -> str:
    buf = io.StringIO()
    w = csv.writer(buf)
    a, b = r["pareto"]["objectives"]
    w.writerow([a, b, "ws", "loading", "feasible"])
    for q in r["pareto"]["points"]:
        w.writerow([q[a], q[b], q["ws"], q["loading"], q["feasible"]])
    return buf.getvalue()


def doe_csv(r: dict) -> str:
    buf = io.StringIO()
    w = csv.writer(buf)
    d = r["doe"]
    names = [v["param"] for v in d["variables"]]
    keys = list(d["rows"][0]["outputs"]) if d["rows"] and d["rows"][0]["outputs"] else []
    w.writerow([*names, *keys, "w0", "violation", "feasible"])
    for q in d["rows"]:
        w.writerow([*[q["x"][k] for k in names], *[q["outputs"].get(k) for k in keys], q["w0"], q["violation"], q["feasible"]])
    return buf.getvalue()


def parametric_csv(r: dict) -> str:
    buf = io.StringIO()
    w = csv.writer(buf)
    w.writerow(["param", "value_si", "objective", "w0", "ws", "loading", "active", "feasible"])
    for s in r.get("parametric", []):
        for q in s["rows"]:
            w.writerow(
                [
                    s["param"],
                    q["value"],
                    ";".join(str(v) for v in q["objective"].values()),
                    q["w0"],
                    q["ws"],
                    q["loading"],
                    ";".join(q["active"]),
                    q["feasible"],
                ]
            )
    return buf.getvalue()
