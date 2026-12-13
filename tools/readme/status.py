#!/usr/bin/env python3
"""Regenerate the project status block of README.md from GitHub milestones and releases.

usage: status.py [README.md]     (needs the `gh` CLI and GH_TOKEN)

Replaces everything between <!-- status:start --> and <!-- status:end --> with:
  * the latest release and the date,
  * one progress row per open milestone due on or after today, or still open with work in it,
  * the per-area status table from tools/readme/areas.json (edit that file when an area changes state).
Exit status is 0 whether or not the file changed; the workflow commits only a real diff.
"""
import datetime, json, os, subprocess, sys

here = os.path.dirname(os.path.abspath(__file__))
repo = os.environ.get("GITHUB_REPOSITORY", "BennyGodwinM/AVIDES")
path = sys.argv[1] if len(sys.argv) > 1 else os.path.join(here, "..", "..", "README.md")
START, END = "<!-- status:start -->", "<!-- status:end -->"


def gh(p):
    out = subprocess.run(["gh", "api", "-X", "GET", p], capture_output=True, text=True, check=True).stdout
    return json.loads(out)


def bar(pct, width=12):
    full = round(width * pct / 100)
    return "█" * full + "░" * (width - full)


def main():
    areas = json.load(open(os.path.join(here, "areas.json")))
    try:
        rel = gh(f"repos/{repo}/releases/latest")
        latest = f"[{rel['tag_name']}]({rel['html_url']}) ({rel['published_at'][:10]})"
    except subprocess.CalledProcessError:
        latest = "none yet"
    ms = gh(f"repos/{repo}/milestones?state=all&per_page=100&sort=due_on&direction=asc")
    rows = []
    for m in ms:
        if not m["due_on"]:
            continue
        total = m["open_issues"] + m["closed_issues"]
        pct = round(100 * m["closed_issues"] / total) if total else 0
        rows.append((m["due_on"][:10], m["title"], pct, m["closed_issues"], total, m["html_url"], m["state"]))
    rows.sort()
    today = datetime.datetime.now(datetime.timezone.utc).date().isoformat()
    lines = [START, "", f"**Latest release:** {latest} · **Updated:** {today} (UTC, regenerated hourly)", "",
             "| Milestone | Due | Progress | Items |", "|---|---|---|---|"]
    for due, title, pct, done, total, url, state in rows:
        lines.append(f"| [{title}]({url}) | {due} | `{bar(pct)}` {pct}% | {done}/{total} closed{' ✔' if state == 'closed' else ''} |")
    lines += ["", "| Area | Status | Notes |", "|---|---|---|"]
    icon = {"done": "✅ done", "in progress": "🚧 in progress", "planned": "🗓️ planned"}
    for a in areas:
        lines.append(f"| {a['area']} | {icon[a['status']]} | {a['notes']} |")
    lines += ["", END]
    block = "\n".join(lines)
    text = open(path, encoding="utf-8").read()
    i, j = text.index(START), text.index(END) + len(END)
    new = text[:i] + block + text[j:]
    if new != text:
        open(path, "w", encoding="utf-8", newline="\n").write(new)
        print("README status block updated")
    else:
        print("README status block unchanged")


if __name__ == "__main__":
    main()
