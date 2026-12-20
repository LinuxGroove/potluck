#!/usr/bin/env python3
"""Checks the built website's links: every relative link and picture must
land on a file in the site, and every #anchor on a page that has it.

    python3 tools/website.py && python3 tools/linkcheck.py          # build/site
    python3 tools/linkcheck.py path/to/site

Links to other sites (http, https, mailto, potluck:) aren't followed.
Ends with 1 if anything is dead.
"""
import sys
from html.parser import HTMLParser
from pathlib import Path
from urllib.parse import unquote, urldefrag, urlparse


class Page(HTMLParser):
    def __init__(self):
        super().__init__()
        self.links, self.ids = [], set()

    def handle_starttag(self, tag, attrs):
        a = dict(attrs)
        if a.get("id"):
            self.ids.add(a["id"])
        if tag == "a" and a.get("name"):
            self.ids.add(a["name"])
        for key in ("href", "src"):
            if a.get(key) and tag in ("a", "img", "source", "link", "script"):
                self.links.append(a[key])
        if a.get("srcset"):
            self.links += [p.split()[0] for p in a["srcset"].split(",") if p.strip()]


def main():
    root = Path(sys.argv[1] if len(sys.argv) > 1 else "build/site").resolve()
    pages = {}
    for f in root.rglob("*.html"):
        p = Page()
        p.feed(f.read_text(errors="replace"))
        pages[f] = p
    dead = []
    for f, p in sorted(pages.items()):
        for link in p.links:
            u = urlparse(link)
            if u.scheme or link.startswith(("//", "data:")):
                continue
            path, frag = urldefrag(link)
            target = f if not path else (f.parent / unquote(urlparse(path).path)).resolve()
            if target.is_dir():
                target = target / "index.html"
            if not target.exists():
                dead.append((f, link, "no such file"))
            elif frag and target.suffix == ".html" and target in pages and frag not in pages[target].ids:
                dead.append((f, link, "no such anchor"))
    for f, link, why in dead:
        print(f"{f.relative_to(root)}: {link}  ({why})")
    print(f"{len(pages)} pages, {sum(len(p.links) for p in pages.values())} links, {len(dead)} dead")
    return 1 if dead else 0


sys.exit(main())
