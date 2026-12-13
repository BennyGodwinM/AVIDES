#!/usr/bin/env python3
"""Fetch {{Aircraft specs}} infoboxes from Wikipedia into raw JSON (one file per page).

Usage: fetch_wikipedia.py titles.txt cache_dir
Facts only are used; each record keeps the page title and revision id for attribution.
Requests are batched (10 titles) and paced to respect the API rate limit (HTTP 429, Retry-After).
"""
import json, re, sys, time, urllib.parse, urllib.request, urllib.error
from pathlib import Path

API = "https://en.wikipedia.org/w/api.php"
UA = "acd-aircraft-db/1.0 (open-source aircraft design tool)"


def fname(t):
    return re.sub(r"\W+", "_", t) + ".json"


def fetch_batch(titles):
    q = urllib.parse.urlencode({"action": "query", "prop": "revisions", "rvprop": "content|ids",
                                "rvslots": "main", "format": "json", "redirects": 1, "titles": "|".join(titles)})
    for k in range(8):
        try:
            req = urllib.request.Request(API + "?" + q, headers={"User-Agent": UA})
            return json.load(urllib.request.urlopen(req, timeout=60))["query"]
        except urllib.error.HTTPError as e:
            time.sleep(float(e.headers.get("retry-after", 10)) + 5 * k)
        except Exception:  # noqa: BLE001
            time.sleep(3 + 3 * k)
    return None


def main():
    titles = [l.split("|", 1)[1].strip() for l in Path(sys.argv[1]).read_text().splitlines() if "|" in l and not l.startswith("#")]
    out = Path(sys.argv[2]); out.mkdir(parents=True, exist_ok=True)
    todo = [t for t in dict.fromkeys(titles) if not (out / fname(t)).exists()]
    for i in range(0, len(todo), 10):
        batch = todo[i:i + 10]
        q = fetch_batch(batch)
        if q is None:
            continue
        alias = {m["from"]: m["to"] for m in q.get("normalized", [])}
        redir = {m["from"]: m["to"] for m in q.get("redirects", [])}
        pages = {p["title"]: p for p in q["pages"].values()}
        for t in batch:
            n = alias.get(t, t)
            n = redir.get(n, n)
            p = pages.get(n)
            if p and "revisions" in p:
                rev = p["revisions"][0]
                rec = {"title": p["title"], "revid": rev["revid"], "text": rev["slots"]["main"]["*"]}
            else:
                rec = {"title": t, "error": "missing page"}
            (out / fname(t)).write_text(json.dumps(rec))
        time.sleep(4)
    print(len(todo), "requested")


main()
