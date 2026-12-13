#!/usr/bin/env python3
"""Regenerate CONTRACTS.md and contracts.yaml from GitHub state plus tools/contracts/curated.yaml.

Usage: python3 tools/contracts/gen.py [--repo BennyGodwinM/AVIDES] [--offline FILE.json]
Needs `gh` authenticated (REST only) and PyYAML. Run from the repo root.
Status rules: issue closed as completed -> complete; closed not_planned -> dropped;
open with a merged or open linked PR -> in progress; otherwise planned.
Changes versus the committed contracts.yaml are appended to `changelog` with a reason.
"""
import argparse, datetime, json, re, subprocess, sys
from zoneinfo import ZoneInfo
import yaml

ap = argparse.ArgumentParser()
ap.add_argument("--repo", default="BennyGodwinM/AVIDES")
args = ap.parse_args()
REPO = args.repo
today = datetime.datetime.now(ZoneInfo("America/Los_Angeles")).date().isoformat()


def gh(path):
    out, page = [], 1
    while True:
        sep = "&" if "?" in path else "?"
        r = subprocess.run(["gh", "api", f"repos/{REPO}/{path}{sep}per_page=100&page={page}"],
                           capture_output=True, text=True, check=True)
        d = json.loads(r.stdout)
        out += d
        if len(d) < 100:
            return out
        page += 1


cur = yaml.safe_load(open("tools/contracts/curated.yaml"))
try:
    prev = yaml.safe_load(open("contracts.yaml")) or {}
except FileNotFoundError:
    prev = {}
prev_entries = {e["id"]: e for e in prev.get("entries", [])}

milestones = {m["number"]: m for m in gh("milestones?state=all")}
issues = [i for i in gh("issues?state=all") if "pull_request" not in i]
pulls = gh("pulls?state=all")

# issue -> PRs
links = {}
for p in pulls:
    txt = (p["title"] or "") + " " + (p["body"] or "")
    for n in set(re.findall(r"#(\d+)", txt)):
        links.setdefault(int(n), []).append(p)

MS_PRIO = {  # milestone title prefix -> default priority for unfinished work
    "v0.6.0": "P1", "v0.7.0": "P2", "v0.8.0": "P2", "v0.9.0": "P3", "v1.0.0": "P1",
    "Queued": "P3", "Later": "P4",
}
AREA_KW = [("stabil", "stability"), ("rotor", "rotorcraft"), ("tilt", "rotorcraft"), ("oml", "oml"),
           ("report", "reports"), ("ui", "ui"), ("cfd", "integrations"), ("su2", "integrations"),
           ("adapter", "integrations"), ("openvsp", "integrations"), ("mdo", "mdo"), ("optim", "mdo"),
           ("far", "specs"), ("mil", "specs"), ("requirement", "specs"), ("doc", "docs"),
           ("layout", "layouts"), ("wing", "layouts"), ("weight", "weights"), ("noise", "environment")]


def area_of(i):
    for l in i["labels"]:
        if l["name"].startswith("area:"):
            return l["name"][5:].strip()
    t = i["title"].lower()
    for k, v in AREA_KW:
        if k in t:
            return v
    return "general"


def source_of(n):
    for lo, hi, s in cur["source_defaults"]:
        if lo <= n <= hi:
            return s
    return "Derived need"


def first_para(body):
    body = (body or "").split("\n---")[0].strip()
    p = body.split("\n\n")[0].replace("\n", " ").strip()
    return p[:600] or "No rationale recorded in the issue."


def pr_ref(p):
    return p["number"]


entries = []
ov = cur.get("overrides", {})
for i in sorted(issues, key=lambda x: x["number"]):
    n = i["number"]
    o = ov.get(n, {})
    ms = milestones.get((i.get("milestone") or {}).get("number"))
    ms_title = ms["title"] if ms else "unscheduled"
    prs = links.get(n, [])
    merged = [p for p in prs if p["merged_at"]]
    openp = [p for p in prs if p["state"] == "open"]
    if i["state"] == "closed":
        status = "dropped" if i.get("state_reason") == "not_planned" else "complete"
    elif merged or openp:
        status = "in progress"
    else:
        status = "planned"
    status = o.get("status", status)
    prio = o.get("priority")
    if not prio:
        if status in ("complete", "dropped"):
            prio = "done"
        else:
            prio = next((v for k, v in MS_PRIO.items() if ms_title.startswith(k)), "P2")
            if ms and not ms["due_on"] and ms_title.startswith("v0.") and ms_title < "v0.6":
                prio = "P1"  # overdue early-milestone item
    e = {
        "id": f"REQ-{n:03d}", "title": o.get("title", i["title"]),
        "area": o.get("area", area_of(i)),
        "source": o.get("source", source_of(n)),
        "status": status, "priority": prio,
        "milestone": ms_title, "due": (ms["due_on"] or "")[:10] if ms else "",
        "issues": [n], "prs": sorted(pr_ref(p) for p in prs if p["merged_at"] or p["state"] == "open"),
        "merged_prs": sorted(pr_ref(p) for p in merged),
        "why": o.get("why") or first_para(i["body"]),
    }
    if status in ("dropped",) or o.get("why_removed"):
        e["why_removed"] = o.get("why_removed", "Closed as not planned on GitHub; see the issue for the reason.")
    entries.append(e)

for c in cur["contracts"]:
    e = dict(c)
    e.setdefault("prs", [])
    e.setdefault("merged_prs", [])
    e.setdefault("issues", [])
    entries.append(e)

# changelog: persisted + curated + auto diff
changelog = list(prev.get("changelog", []))
seen = {(c["date"], c["id"], c["change"]) for c in changelog}


def log(date, id_, change, why):
    k = (date, id_, change)
    if k not in seen:
        seen.add(k)
        changelog.append({"date": date, "id": id_, "change": change, "why": why})


for c in cur.get("changelog", []):
    log(c["date"], c["id"], c["change"], c["why"])
for e in entries:
    p = prev_entries.get(e["id"])
    if prev and not p:
        log(today, e["id"], f"Added ({e['status']}, {e['priority']}, {e['milestone']})", e["why"][:300])
    elif p:
        if p["status"] != e["status"]:
            pr = f" via PR {', '.join('#%d' % x for x in e['merged_prs'])}" if e.get("merged_prs") else ""
            log(today, e["id"], f"Status {p['status']} -> {e['status']}",
                (e.get("why_removed") if e["status"] in ("dropped",) else f"GitHub state changed{pr}; see linked issue/PRs."))
        if p["milestone"] != e["milestone"]:
            log(today, e["id"], f"Milestone {p['milestone']} -> {e['milestone']}",
                "Rescheduled on GitHub (milestone move); see issue or Gantt roadmap for the reason.")
        if p["priority"] != e["priority"] and e["priority"] != "done":
            log(today, e["id"], f"Priority {p['priority']} -> {e['priority']}", "Re-prioritised for the Jan 31 plan.")
if prev:
    cur_ids = {e["id"] for e in entries}
    for pid, p in prev_entries.items():
        if pid not in cur_ids:
            log(today, pid, "Removed from tracker", "Issue deleted or transferred; no longer in GitHub.")
changelog.sort(key=lambda c: (c["date"], c["id"]))

merged_prs = [{"number": p["number"], "title": p["title"], "merged_at": p["merged_at"][:10]}
              for p in sorted(pulls, key=lambda p: p["number"]) if p["merged_at"]]
open_prs = [{"number": p["number"], "title": p["title"], "draft": p["draft"]}
            for p in sorted(pulls, key=lambda p: p["number"]) if p["state"] == "open"]

doc = {
    "schema": "avides-contracts/1", "generated": today, "repo": REPO,
    "deadline": "2027-01-31",
    "milestones": [{"title": m["title"], "due": (m["due_on"] or "")[:10], "open": m["open_issues"],
                    "closed": m["closed_issues"]} for m in sorted(milestones.values(), key=lambda m: m["due_on"] or "9")],
    "consumers": cur["consumers"], "consumers_note": " ".join(cur["consumers_note"].split()), "interfaces": cur["interfaces"],
    "entries": entries, "changelog": changelog, "merged_prs": merged_prs, "open_prs": open_prs,
}
with open("contracts.yaml", "w") as f:
    f.write("# Generated by tools/contracts/gen.py. Do not edit by hand; edit tools/contracts/curated.yaml.\n")
    yaml.safe_dump(doc, f, sort_keys=False, allow_unicode=True, width=100)

# Markdown
cnt = {}
for e in entries:
    cnt[e["status"]] = cnt.get(e["status"], 0) + 1
L = ["# Contracts and requirements", "",
     f"Generated {today} (America/Los_Angeles) by `tools/contracts/gen.py`; machine-readable twin: [`contracts.yaml`](contracts.yaml). "
     "Edit rationale in `tools/contracts/curated.yaml`, not here. Target: finish by 2027-01-31.", "",
     "Status counts: " + ", ".join(f"{k} {v}" for k, v in sorted(cnt.items())), "",
     "Priority: P0 blocks v1.0.0 / must happen first, P1 needed for the next release or overdue, P2 planned this cycle, P3 queued, P4 later.", ""]
L += ["## Consumers", ""]
for c in cur["consumers"]:
    if isinstance(c, dict) and "name" in c:
        L.append(f"- **{c['name']}**: {c['role']} ({c['status']})")
L += ["", " ".join(cur["consumers_note"].split()), ""]
L += ["## Interfaces", "", "Direction is from AVIDES: *provides* = AVIDES emits it, *accepts* = AVIDES reads it, *expects* = AVIDES needs it installed.", "",
      "| ID | Interface | Direction | Format | Stability | Guarantee | Why |", "|---|---|---|---|---|---|---|"]
for f in cur["interfaces"]:
    L.append("| " + " | ".join(str(f[k]).replace("|", "/") for k in ("id", "name", "direction", "format", "stability", "guarantee", "why")) + " |")
L += ["", "## Requirements and roadmap (traceability)", ""]
L += ["## Milestones", "", "| Milestone | Due | Open | Closed |", "|---|---|---|---|"]
for m in doc["milestones"]:
    L.append(f"| {m['title']} | {m['due'] or '-'} | {m['open']} | {m['closed']} |")
L.append("")
order = {"in progress": 0, "planned": 1, "complete": 2, "dropped": 3}
pr_order = {"P0": 0, "P1": 1, "P2": 2, "P3": 3, "P4": 4, "done": 9}


def sec(title, flt):
    rows = sorted([e for e in entries if flt(e)], key=lambda e: (pr_order.get(e["priority"], 5), e["milestone"], e["id"]))
    L.append(f"## {title} ({len(rows)})")
    L.append("")
    if not rows:
        L.extend(["None.", ""]); return
    L.append("| ID | Title | Area | Pri | Milestone | Issues / PRs | Source | Why |")
    L.append("|---|---|---|---|---|---|---|---|")
    for e in rows:
        refs = ", ".join(f"#{x}" for x in e["issues"] + [p for p in e["prs"] if p not in e["issues"]])
        why = e["why"].replace("|", "/").replace("\n", " ")
        if e.get("why_removed"):
            why += " **Removed because:** " + e["why_removed"].replace("|", "/")
        L.append(f"| {e['id']} | {e['title'].replace('|','/')} | {e['area']} | {e['priority']} | {e['milestone']} | {refs} | {e['source'].replace('|','/')} | {why} |")
    L.append("")


sec("In progress", lambda e: e["status"] == "in progress")
sec("Planned", lambda e: e["status"] == "planned")
sec("Dropped or descoped", lambda e: e["status"] == "dropped")
sec("Complete (on main)", lambda e: e["status"] == "complete")
L += ["## Change log", "", "Newest first. Every entry says why.", ""]
for c in sorted(changelog, key=lambda c: (c["date"], c["id"]), reverse=True):
    L.append(f"- **{c['date']}** {c['id']}: {c['change']}. _Why:_ {c['why']}")
L.append("")
open("CONTRACTS.md", "w").write("\n".join(L))
print(f"{len(entries)} entries; {cnt}")
