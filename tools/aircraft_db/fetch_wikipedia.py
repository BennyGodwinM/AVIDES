#!/usr/bin/env python3
"""Fetch {{Aircraft specs}} infoboxes from Wikipedia into raw JSON (one file per page).

Usage: fetch_wikipedia.py titles.txt cache_dir
Facts only are used; each record keeps the page title and revision id for attribution.
"""
import json, re, sys, time, urllib.parse, urllib.request, concurrent.futures as cf
from pathlib import Path

API = "https://en.wikipedia.org/w/api.php"
UA = "acd-aircraft-db/1.0 (open-source aircraft design tool)"


def fetch(title):
    q = urllib.parse.urlencode({"action": "query", "prop": "revisions", "rvprop": "content|ids",
                                "rvslots": "main", "format": "json", "redirects": 1, "titles": title})
    for k in range(4):
        try:
            req = urllib.request.Request(API + "?" + q, headers={"User-Agent": UA})
            d = json.load(urllib.request.urlopen(req, timeout=30))
            page = next(iter(d["query"]["pages"].values()))
            rev = page["revisions"][0]
            return {"title": page["title"], "revid": rev["revid"], "text": rev["slots"]["main"]["*"]}
        except Exception as e:  # noqa: BLE001
            err = str(e)
            time.sleep(1 + k)
    return {"title": title, "error": err}


def main():
    titles = [l.split("|", 1)[1].strip() for l in Path(sys.argv[1]).read_text().splitlines() if "|" in l and not l.startswith("#")]
    out = Path(sys.argv[2]); out.mkdir(parents=True, exist_ok=True)
    todo = [t for t in dict.fromkeys(titles) if not (out / (re.sub(r"\W+", "_", t) + ".json")).exists()]
    with cf.ThreadPoolExecutor(8) as ex:
        for t, r in zip(todo, ex.map(fetch, todo)):
            (out / (re.sub(r"\W+", "_", t) + ".json")).write_text(json.dumps(r))
    print(len(todo), "fetched")

main()
