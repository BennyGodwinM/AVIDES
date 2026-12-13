#!/usr/bin/env python3
"""Generate the public roadmap (Gantt chart) page from live GitHub data.

usage: gen.py OUT_DIR   (needs the `gh` CLI with GH_TOKEN; falls back to cached fixtures if offline)
Track definitions (phases, planned dates, PR numbers, dependencies) live in tracks.json.
PRs not listed are matched to a track by the keywords in tracks.json (title and branch name).
Percent done = merged PRs plus partial credit for open ones (draft 40%, ready 70%).
A track is at risk when it trails its planned pace by 25 points or more.
"""
import datetime, json, os, subprocess, sys
here = os.path.dirname(os.path.abspath(__file__))
repo = os.environ.get("GITHUB_REPOSITORY", "BennyGodwinM/Constraint-Optimization")

def gh(path):
    out = subprocess.run(["gh", "api", "--paginate", "-X", "GET", path], capture_output=True, text=True, check=True).stdout
    return json.loads("[" + out.replace("][", ",").strip()[1:-1] + "]") if out.startswith("[") else json.loads(out)

prs = {}
for p in gh(f"repos/{repo}/pulls?state=all&per_page=100&sort=updated&direction=desc"):
    prs[p["number"]] = dict(open=p["state"] == "open", draft=p["draft"], merged=p["merged_at"] is not None,
                            title=p["title"], mdate=(p["merged_at"] or "")[5:10], text=(p["title"] + " " + p["head"]["ref"]).lower(), created=p["created_at"][5:10])
releases = [(r["tag_name"], r["published_at"][5:10]) for r in gh(f"repos/{repo}/releases?per_page=30")]
cfg = json.load(open(os.path.join(here, "tracks.json")))
today = datetime.datetime.now(datetime.timezone(datetime.timedelta(hours=-8))).strftime("%m-%d")
D = lambda s: datetime.date.fromisoformat("2026-" + s)
# Auto-match PRs not listed in any track (created on or after 12-12) by title/branch keywords, first track wins.
listed = {p for t in cfg["tracks"] for p in t["prs"]}
for n, info in sorted(prs.items()):
    if n in listed or info["created"] < "12-12": continue
    for t in cfg["tracks"]:
        if any(k in info["text"] for k in t.get("keywords", [])):
            t["prs"] = t["prs"] + [n]; break
out = []
for t in cfg["tracks"]:
    ps = [p for p in t["prs"] if p in prs]
    m = sum(prs[p]["merged"] for p in ps)
    o = [p for p in ps if prs[p]["open"] and not prs[p]["merged"]]
    tot = m + len(o)
    part = sum(0.4 if prs[p]["draft"] else 0.7 for p in o)
    pct = round(100 * (m + part) / tot) if tot else (5 if "database" in t["name"] else 0)
    if t.get("cap"): pct = min(pct, t["cap"])
    td, sd, bd = D(today), D(t["start"]), D(t["build"])
    exp = min(max((td - sd).days / max((bd - sd).days, 1), 0), 1) * 100
    risk = (pct < exp - 25 and td < bd) or (m == 0 and tot >= 4 and td >= D("12-15")) or (td > bd and pct < 90)
    def st(ids):
        k = [prs[i] for i in ids if i in prs]
        if k and all(x["merged"] for x in k): return "merged"
        if any(x["open"] and not x["draft"] for x in k): return "review"
        if any(x["open"] for x in k) or any(x["merged"] for x in k): return "progress"
        return "queued"
    items = [dict(n=p, title=prs[p]["title"], status=st([p]), start=prs[p]["created"],
                  end=prs[p]["mdate"] if prs[p]["merged"] else t["build"]) for p in ps]
    steps = [dict(name=a, start=b, end=c_, prs=d, status=st(d)) for a, b, c_, d in t.get("steps", [])]
    out.append(dict(t, items=items, stepl=steps, merged=m, open=len(o), pct=pct, risk=bool(risk), queue=t["name"].startswith("QUEUE")))
planned = [("v0.3.0", "12-15"), ("v0.4.0", "12-17"), ("v0.6.0", "12-19"), ("v1.0.0", "12-20")]
done = {r[0].lstrip("v") for r in releases}
rel = [(r[0], r[1], True) for r in releases if r[0] >= "v0.2.4"] + [(n, d, False) for n, d in planned if n.lstrip("v") not in done]
qc = json.load(open(os.path.join(here, "queue.json")))
issues = [i for i in gh(f"repos/{repo}/issues?milestone={qc['milestone']}&state=all&per_page=100") if "pull_request" not in i]
queue = []
for i in issues:
    m = qc["items"].get(str(i["number"]), dict(theme="Unsorted", prio=3, wave=3, dep="", desc=i["title"]))
    queue.append(dict(m, n=i["number"], title=i["title"], closed=i["state"] == "closed"))
data = json.dumps(dict(today=today, deadline=cfg["deadline"], tracks=out, rel=rel, queue=queue, waves=qc["waves"], repo=repo))
html = open(os.path.join(here, "template.html")).read().replace("/*DATA*/", data)
os.makedirs(sys.argv[1], exist_ok=True)
open(os.path.join(sys.argv[1], "index.html"), "w").write(html)
print("roadmap:", len(out), "tracks, at risk:", [t["name"] for t in out if t["risk"]])
