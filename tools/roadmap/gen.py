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
repo = os.environ.get("GITHUB_REPOSITORY", "BennyGodwinM/AVIDES")

def gh(path, pag=True):
    # Retry with backoff (many PR builds run at once and can hit secondary rate limits) and show gh's own error text.
    import time
    for attempt in range(4):
        r = subprocess.run(["gh", "api"] + (["--paginate"] if pag else []) + ["-X", "GET", path], capture_output=True, text=True)
        if r.returncode == 0:
            break
        print(f"gh api {path} failed (attempt {attempt + 1}): {r.stderr.strip()[:400]}", file=sys.stderr)
        time.sleep(5 * (attempt + 1))
    else:
        r.check_returncode()
    out = r.stdout
    return json.loads("[" + out.replace("][", ",").strip()[1:-1] + "]") if out.startswith("[") else json.loads(out)

prs = {}
for p in gh(f"repos/{repo}/pulls?state=all&per_page=100&sort=updated&direction=desc"):
    prs[p["number"]] = dict(branch=p["head"]["ref"], closed=(p["closed_at"] or ""), updated0=p["updated_at"], labels=[l["name"] for l in p["labels"]], open=p["state"] == "open", draft=p["draft"], merged=p["merged_at"] is not None,
                            title=p["title"], mdate=(p["merged_at"] or "")[5:10], text=(p["title"] + " " + p["head"]["ref"]).lower(), created=p["created_at"][5:10], created_full=p["created_at"][:16])
releases = [(r["tag_name"], r["published_at"][5:10]) for r in gh(f"repos/{repo}/releases?per_page=30")]
cfg = json.load(open(os.path.join(here, "tracks.json")))
today = datetime.datetime.now(datetime.timezone.utc).strftime("%m-%d")  # GitHub dates are UTC
D = lambda s: datetime.date.fromisoformat(("2027-" if s < "07" else "2026-") + s)
K = lambda s: ("1" if s < "07" else "0") + s  # sortable MM-DD across the new year
# Auto-match PRs not listed in any track (created on or after 12-12) by title/branch keywords, first track wins.
listed = {p for t in cfg["tracks"] for p in t["prs"]}
for n, info in sorted(prs.items()):
    if n in listed or info["created_full"] < "2026-12-12": continue
    for t in cfg["tracks"]:
        if any(k in info["text"] for k in t.get("keywords", [])):
            t["prs"] = t["prs"] + [n]; break
import re, concurrent.futures as cf
def plat(text):
    return "iPad" if re.search(r"ipad|ios", text) else "Mac" if re.search(r"macos|mac |dmg", text) else "All"
def enrich(n):
    try:
        d = gh(f"repos/{repo}/pulls/{n}", False)
        files = gh(f"repos/{repo}/pulls/{n}/files?per_page=100", False)
        cr = gh(f"repos/{repo}/commits/{d['head']['sha']}/check-runs?per_page=100", False)["check_runs"]
    except Exception as e:
        return n, {}
    dirs = sorted({("/".join(f["filename"].split("/")[:2]) if f["filename"].startswith(("crates/", "python/", "docs/")) else f["filename"].split("/")[0]) for f in files})
    ci = {c["name"]: (c["conclusion"] or c["status"]) for c in cr}
    bad = [k for k, v in ci.items() if v in ("failure", "timed_out")]
    run = [k for k, v in ci.items() if v in ("queued", "in_progress", "pending")]
    body = d.get("body") or ""
    body = re.sub(r"<!--.*?-->|_Requested by[^\n]*|🤖.*|https://claude.ai\S+", "", body, flags=re.S)
    summ = re.sub(r"\s+", " ", re.sub(r"^#+.*$", "", body, flags=re.M)).strip()[:260]
    return n, dict(adds=d["additions"], dels=d["deletions"], nfiles=d["changed_files"], dirs=dirs[:8],
        ci="failing" if bad else "running" if run else "passing" if ci else "none", bad=bad[:4],
        win=ci.get("test (Windows)", "none"), mac=any("mac" in k.lower() for k in ci), docs_changed=any(f["filename"].startswith("docs/") or f["filename"]=="CHANGELOG.md" for f in files),
        updated=d["updated_at"][:16], merged_at=(d["merged_at"] or "")[:16], mergeable=d.get("mergeable_state"),
        summary=summ, issues=sorted(set(re.findall(r"(?:Closes|Fixes|closes|fixes|#)\s*#?(\d+)", body)))[:6], user=(d["user"]["login"]))
want = {p for t in cfg["tracks"] for p in t["prs"]}
for n, info in prs.items():
    if info["created_full"] >= "2026-12-12": want.add(n)
with cf.ThreadPoolExecutor(8) as ex:
    for n, e in ex.map(enrich, sorted(want & set(prs))):
        prs[n].update(e)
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
                  end=prs[p]["mdate"] if prs[p]["merged"] else t["build"],
                  d={k: prs[p].get(k) for k in ("adds","dels","nfiles","dirs","ci","bad","win","mac","docs_changed","updated","merged_at","mergeable","summary","issues","draft")},
                  plat=plat(prs[p]["text"])) for p in ps]
    steps = [dict(name=a, start=b, end=c_, prs=d, status=st(d)) for a, b, c_, d in t.get("steps", [])]
    blockers = [d for d in t["dep"]] if pct < 100 else []
    failing = [i["n"] for i in items if i["d"].get("ci") == "failing"]
    last = max([i["d"].get("updated") or "" for i in items] + [""])
    docs_ok = sum(1 for i in items if i["d"].get("docs_changed"))
    out.append(dict(t, items=items, failing=failing, last=last, docs_prs=docs_ok, blockers=blockers,
        plats=sorted({i["plat"] for i in items}), adds=sum(i["d"].get("adds") or 0 for i in items), dels=sum(i["d"].get("dels") or 0 for i in items),
        remaining=len(o) + sum(1 for x in t.get("steps", []) if not x[3]), stepl=steps, merged=m, open=len(o), pct=pct, risk=bool(risk), queue=t["name"].startswith("QUEUE")))
planned = [("v0.3.0", "12-15"), ("v0.4.0", "12-17"), ("v0.6.0", "12-19"), ("v0.7.0", "01-03"), ("v0.8.0", "01-17"), ("v0.9.0", "01-29"), ("v1.0.0", "01-31")]
done = {r[0].lstrip("v") for r in releases}
rel = [(r[0], r[1], True) for r in releases if r[0] >= "v0.2.4"] + [(n, d, False) for n, d in planned if n.lstrip("v") not in done]
qc = json.load(open(os.path.join(here, "queue.json")))
# Queue = issues in the wave milestones (10 = wave 1, 11 = wave 2, 12 = wave 3) plus anything left in milestone 9.
queue = []
for mnum, wave in qc["milestones"].items():
    for i in gh(f"repos/{repo}/issues?milestone={mnum}&state=all&per_page=100"):
        if "pull_request" in i: continue
        m = qc["items"].get(str(i["number"]), dict(theme="Unsorted", prio=3, wave=wave, dep="", desc=i["title"]))
        queue.append(dict(m, wave=wave, n=i["number"], title=i["title"], closed=i["state"] == "closed"))
# ---- timeline data for every PR, grouped by track (listed first, then keywords, else Other)
def track_of(n, info):
    for t in out:
        if n in t["prs"]: return t["name"]
    for t in out:
        if any(k in info["text"] for k in t.get("keywords", [])): return t["name"]
    return "Other"
tl = []
for n, i in sorted(prs.items()):
    tl.append(dict(n=n, t=i["title"], b=i["branch"], track=track_of(n, i), s=i.get("created_full") or "", draft=i["draft"], merged=i["merged"], open=i["open"], c=i["closed"][:16], u=i["updated0"][:16], ci=i.get("ci")))
commits = {}
try:
    for c in gh(f"repos/{repo}/commits?since=2026-12-09T00:00:00Z&per_page=100"):
        d = c["commit"]["author"]["date"][:10]; commits[d] = commits.get(d, 0) + 1
except Exception: pass
ms = []
try:
    for m in gh(f"repos/{repo}/milestones?state=all&per_page=100"):
        ms.append(dict(t=m["title"], o=m["open_issues"], c=m["closed_issues"], due=(m["due_on"] or "")[:10]))
except Exception: pass
# burn-up: cumulative merged and open PRs per day
days = [(datetime.date(2026,12,10)+datetime.timedelta(i)).strftime("%m-%d") for i in range(53)]
merged_by = {}
for n, i in prs.items():
    if i["merged"]: merged_by[i["mdate"]] = merged_by.get(i["mdate"], 0) + 1
cum, c = [], 0
for d in days:
    c += merged_by.get(d, 0); cum.append(c if K(d) <= K(today) else None)
openn = sum(1 for i in prs.values() if i["open"])
feed = sorted([(i.get("updated") or i["created"], n, i["title"], "merged" if i["merged"] else "draft" if i["draft"] else "open") for n, i in prs.items() if n in want], reverse=True)[:25]
summary = dict(merged_today=sum(1 for i in prs.values() if i["merged"] and i["mdate"] == today), open=openn, drafts=sum(1 for i in prs.values() if i["open"] and i["draft"]), merged_total=len(merged_by and [1 for i in prs.values() if i["merged"]]),
    failing=[n for n, i in prs.items() if i.get("ci") == "failing" and i["open"]], days=days, cum=cum, feed=[list(x) for x in feed])
# hourly log: diff against the previous published page (live site, or a local file given as argv[2])
def prev_data():
    import re, urllib.request
    try:
        h = open(sys.argv[2]).read() if len(sys.argv) > 2 else urllib.request.urlopen(f"https://{repo.split('/')[0].lower()}.github.io/{repo.split('/')[1]}/roadmap/", timeout=20).read().decode()
        return json.loads(re.search(r"const D=(\{.*?\});\n", h).group(1))
    except Exception:
        return None
prev = prev_data()
snap = dict(prs={str(n): ("merged" if i["merged"] else "draft" if i["draft"] else "open" if i["open"] else "closed") + ("!" if i.get("ci") == "failing" else "") for n, i in prs.items() if n in want},
            pct={t["name"]: t["pct"] for t in out}, rel=[r[0] for r in rel if r[2]], queue=[q["n"] for q in queue], risk=[t["name"] for t in out if t["risk"]])
now = datetime.datetime.now(datetime.timezone.utc).strftime("%m-%d %H:00 UTC")
log = (prev or {}).get("log", [])
if prev and prev.get("snap"):
    ps = prev["snap"]; ch = []
    for n, s_ in snap["prs"].items():
        o = ps["prs"].get(n)
        if o is None: ch.append(f"#{n} opened ({prs[int(n)]['title'][:60]})")
        elif o != s_:
            if s_.startswith("merged"): ch.append(f"#{n} merged ({prs[int(n)]['title'][:60]})")
            elif s_.rstrip("!") == o.rstrip("!"): continue  # CI-only flips are too noisy to log
            elif o == "draft" and s_ == "open": ch.append(f"#{n} marked ready for review")
            else: ch.append(f"#{n}: {o} to {s_}")
    for k, v in snap["pct"].items():
        o = ps["pct"].get(k)
        if o is not None and abs(o - v) >= 3: ch.append(f"{k}: {o}% to {v}%")
    ch += [f"release {r} published" for r in snap["rel"] if r not in ps.get("rel", [])]
    ch += [f"queue issue #{q} added" for q in snap["queue"] if q not in ps.get("queue", [])]
    ch += [f"{k} became at risk" for k in snap["risk"] if k not in ps.get("risk", [])]
    ch += [f"{k} no longer at risk" for k in ps.get("risk", []) if k not in snap["risk"]]
    if not log or log[0]["t"] != now: log.insert(0, dict(t=now, c=ch or ["no change"]))
    else: log[0]["c"] = sorted(set(log[0]["c"] + ch) - {"no change"}) or ["no change"]
elif not log:
    log = [dict(t=now, c=["first snapshot"])]
data = json.dumps(dict(tl=tl, commits=commits, ms=ms, log=log[:72], snap=snap, summary=summary, today=today, deadline=cfg["deadline"], tracks=out, rel=rel, queue=queue, waves=qc["waves"], repo=repo))
html = open(os.path.join(here, "template.html")).read().replace("/*DATA*/", data)
os.makedirs(sys.argv[1], exist_ok=True)
open(os.path.join(sys.argv[1], "index.html"), "w").write(html)
print("roadmap:", len(out), "tracks, at risk:", [t["name"] for t in out if t["risk"]])
