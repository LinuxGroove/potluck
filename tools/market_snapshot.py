#!/usr/bin/env python3
"""Takes a snapshot of the market's public, all-ages pages for the website.

    python3 tools/market_snapshot.py [--market URL] [--out build/market-data] [--delay 1.0]

The website shows the market without sending its visitors there: this reads
the market's public API (`/api/public/*`: only what a moderator checked for
all ages) one request at a time, with a pause between them, and writes
JSON and cover pictures that `tools/website.py` turns into pages. It may
take a long while, on purpose: the market is a small machine, and nobody
is waiting. A 429 or a server error makes it back off and try again; if
the market stays down it stops and leaves the previous snapshot as it was.

Covers already held (from the previous snapshot in --out) are kept when the
creation hasn't changed, so a refresh fetches only what's new. Python 3.9+,
standard library only.
"""

import argparse
import json
import shutil
import sys
import time
import urllib.error
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
AGENT = "potluck-website-snapshot/1 (+https://github.com/LinuxGroove/potluck)"
PAGE = 100


class Market:
    def __init__(self, base, delay, retries=6):
        self.base = base.rstrip("/")
        self.delay = delay
        self.retries = retries
        self.last = 0.0
        self.requests = 0

    def wait(self):
        pause = self.last + self.delay - time.monotonic()
        if pause > 0:
            time.sleep(pause)
        self.last = time.monotonic()

    def get(self, path, raw=False, missing_ok=False):
        """One request, no sooner than `delay` after the last, retried with backoff."""
        url = self.base + path
        back = 5.0
        for attempt in range(self.retries + 1):
            self.wait()
            self.requests += 1
            try:
                req = urllib.request.Request(url, headers={"User-Agent": AGENT, "Accept": "*/*"})
                with urllib.request.urlopen(req, timeout=60) as res:
                    body = res.read()
                    return body if raw else json.loads(body)
            except urllib.error.HTTPError as e:
                if e.code == 404 and missing_ok:
                    return None
                if e.code not in (429, 500, 502, 503, 504) or attempt == self.retries:
                    raise
                wait = float(e.headers.get("Retry-After", "") or back) if e.code == 429 else back
            except (urllib.error.URLError, TimeoutError, ConnectionError):
                if attempt == self.retries:
                    raise
                wait = back
            print(f"  {path}: backing off {wait:.0f}s", file=sys.stderr)
            time.sleep(wait)
            back = min(back * 2, 300)


def crawl(market, old, tmp):
    """Every public creation, and the pictures of those that changed."""
    covers = tmp / "covers"
    covers.mkdir(parents=True)
    kept = {}
    after = 0
    out = []
    while True:
        page = market.get(f"/api/public/creations?limit={PAGE}&after={after}")
        for c in page["creations"]:
            out.append(c)
            if c.get("cover"):
                held = old / "covers" / f"{c['code']}.jpg"
                same = old_updated(old).get(c["code"]) == c["updated"]
                if held.exists() and same:
                    shutil.copy2(held, covers / held.name)
                else:
                    pic = market.get(f"/cover/{c['code']}", raw=True, missing_ok=True)
                    if pic:
                        (covers / f"{c['code']}.jpg").write_bytes(pic)
        print(f"  {len(out)} creations, {market.requests} requests", file=sys.stderr)
        if not page.get("next"):
            return out
        after = page["next"]


_OLD = {}


def old_updated(old):
    if old not in _OLD:
        try:
            _OLD[old] = {c["code"]: c["updated"] for c in json.loads((old / "creations.json").read_text())}
        except (OSError, ValueError, KeyError):
            _OLD[old] = {}
    return _OLD[old]


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    config = json.loads((ROOT / "site" / "site.json").read_text())
    ap.add_argument("--market", default=config.get("market", ""), help="the market's address (default: site/site.json)")
    ap.add_argument("--out", default=str(ROOT / "build" / "market-data"))
    ap.add_argument("--delay", type=float, default=1.0, help="seconds between requests")
    args = ap.parse_args()
    if not args.market:
        sys.exit("No market address: pass --market or set it in site/site.json")
    out = Path(args.out)
    tmp = out.with_name(out.name + ".new")
    if tmp.exists():
        shutil.rmtree(tmp)
    tmp.mkdir(parents=True)
    market = Market(args.market, args.delay)
    started = time.time()
    try:
        creations = crawl(market, out, tmp)
        (tmp / "creations.json").write_text(json.dumps(creations, separators=(",", ":")))
        for group in ("creations", "worlds", "games"):
            (tmp / f"boards-{group}.json").write_text(json.dumps(market.get(f"/api/public/boards?group={group}")))
        for tab in ("play", "make"):
            # a market from before it had rows hasn't got these
            rows = market.get(f"/api/public/discover?tab={tab}", missing_ok=True)
            (tmp / f"discover-{tab}.json").write_text(json.dumps(rows or {}))
        (tmp / "servers.json").write_text(json.dumps(market.get("/api/public/servers")))
        (tmp / "jams.json").write_text(json.dumps(market.get("/api/public/jams")))
    except (urllib.error.URLError, TimeoutError, ConnectionError, ValueError) as e:
        shutil.rmtree(tmp, ignore_errors=True)
        print(f"The market didn't answer ({e}); the previous snapshot stays.", file=sys.stderr)
        sys.exit(3)
    size = sum(f.stat().st_size for f in tmp.rglob("*") if f.is_file())
    (tmp / "snapshot.json").write_text(json.dumps({
        "taken": int(started), "market": args.market.rstrip("/"), "creations": len(creations),
        "requests": market.requests, "seconds": int(time.time() - started), "bytes": size,
    }))
    if out.exists():
        shutil.rmtree(out)
    tmp.rename(out)
    print(f"{len(creations)} creations, {market.requests} requests, {size / 1e6:.1f} MB in {out}")


if __name__ == "__main__":
    main()
