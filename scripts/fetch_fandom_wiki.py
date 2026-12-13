#!/usr/bin/env python3
"""Save a Fandom wiki (Caster of Magic or Master of Magic) into reference/ through Safari, stripped and local.

Fandom answers curl and its image host with HTTP 402/403, a real browser is let in. This drives one
Safari window of its own (AppleScript): it lists the wiki's pages (Special:AllPages), opens them one
by one at a leisurely pace, strips each to its readable article with `strip_wiki.py`, and fetches
the images the stripped pages use through the same window (the page's own `fetch`).

    reference/com_wiki/index.html          every page, and the way in (mom_wiki for Master of Magic)
    reference/com_wiki/<Title>.html        a stripped page; a redirect is a one-line stub
    reference/com_wiki/images/<File>       only the images the saved pages show

Links to saved pages and images are made relative, so the folder reads offline. A link to a page
that was not saved (other namespaces, red links) loses its link and keeps its text; an external
link stays.
"""
import argparse
import base64
import html
import json
import logging
import random
import re
import subprocess
import sys
import time
from pathlib import Path
from urllib.parse import quote, unquote, urlsplit

sys.path.insert(0, str(Path(__file__).resolve().parent))
import strip_wiki  # noqa: E402  (the stripper of the other wiki; the one place the page is cleaned)

LOG = logging.getLogger("fetch_fandom_wiki")
ROOT = Path(__file__).resolve().parent.parent
IMAGE_HOST = "static.wikia.nocookie.net"
# name -> (host, main page, title of the index, folder in reference/)
WIKIS = {
    "com": ("casterofmagic.fandom.com", "Caster of Magic Wiki", "Caster of Magic Wiki", "com_wiki"),
    "mom": ("masterofmagic.fandom.com", "Master of Magic Wiki", "Master of Magic Wiki", "mom_wiki"),
}
LOAD_TIMEOUT_S = 90
IMAGE_TIMEOUT_S = 30
SETTLE_S = 2.0
MAX_FAILURES_IN_A_ROW = 3

READY_JS = ("window.__old?'no':((document.readyState=='complete'||document.querySelector"
            "('.mw-parser-output img, .mw-allpages-body, .page-footer'))?'yes':'no')")
OPEN = 'tell application "Safari"\n make new document\n return id of front window\nend tell'
RUN_JS = """on run argv
  tell application "Safari" to return do JavaScript (item 2 of argv) in current tab of window id ((item 1 of argv) as integer)
end run"""
GO = """on run argv
  tell application "Safari" to set URL of current tab of window id ((item 1 of argv) as integer) to (item 2 of argv)
end run"""
CLOSE = """on run argv
  tell application "Safari"
    try
      close window id ((item 1 of argv) as integer)
    end try
  end tell
end run"""
FETCH_IMAGE_JS = """(function(u){window.__img=window.__img||{};
fetch(u,{credentials:'omit'}).then(function(r){if(!r.ok){throw 'HTTP '+r.status}return r.arrayBuffer()})
.then(function(b){var a=new Uint8Array(b),s='',i;
for(i=0;i<a.length;i+=8192){s+=String.fromCharCode.apply(null,a.subarray(i,i+8192))}
window.__img[u]='OK '+btoa(s)}).catch(function(e){window.__img[u]='ERR '+e});return 'started'})(%s)"""


class FetchError(Exception):
    pass


class Safari:
    """One Safari window opened by this script; nothing else of the browser is touched."""

    def __init__(self):
        self.window = None

    @staticmethod
    def _run(script, *args):
        done = subprocess.run(["osascript", "-", *args], input=script, capture_output=True,
                              text=True, timeout=180)
        if done.returncode:
            hint = ""
            if "JavaScript" in done.stderr and "Apple Events" in done.stderr:
                hint = " (Safari: Develop > Developer Settings > Allow JavaScript from Apple Events)"
            raise FetchError(f"osascript failed: {done.stderr.strip()}{hint}")
        return done.stdout[:-1] if done.stdout.endswith("\n") else done.stdout

    def open(self):
        self.window = self._run(OPEN).strip()
        LOG.info("opened Safari window %s", self.window)

    def close(self):
        if self.window:
            self._run(CLOSE, self.window)
            self.window = None

    def js(self, code):
        return self._run(RUN_JS, self.window, code)

    def goto(self, url):
        self.js("window.__old=1;'ok'")
        self._run(GO, self.window, url)
        deadline = time.monotonic() + LOAD_TIMEOUT_S
        while time.monotonic() < deadline:
            time.sleep(0.5)
            # the article is what counts: a Fandom page can keep loading ads and trackers for a minute
            if self.js(READY_JS) == "yes":
                time.sleep(SETTLE_S)
                return
        raise FetchError(f"page did not load in {LOAD_TIMEOUT_S} s: {url}")

    def source(self):
        return self.js("document.documentElement.outerHTML")

    def image(self, url):
        self.js(FETCH_IMAGE_JS % json.dumps(url))
        deadline = time.monotonic() + IMAGE_TIMEOUT_S
        while time.monotonic() < deadline:
            time.sleep(0.2)
            got = self.js(f"(window.__img||{{}})[{json.dumps(url)}]||''")
            if got.startswith("OK "):
                return base64.b64decode(got[3:])
            if got.startswith("ERR"):
                raise FetchError(f"image {url}: {got}")
        raise FetchError(f"image did not arrive in {IMAGE_TIMEOUT_S} s: {url}")


def normal(title):
    """The key of a page title: spaces for underscores, first letter upper case (MediaWiki)."""
    title = unquote(title).replace("_", " ").strip()
    return title[:1].upper() + title[1:]


def file_name(title):
    return re.sub(r'[/\\:*?"<>|]', "_", title).replace(" ", "_") + ".html"


def list_pages(safari, wiki_url):
    """(title, is_redirect) of every page of the main namespace, following 'Next page'."""
    pages, url = [], f"{wiki_url}/wiki/Special:AllPages"
    while url:
        safari.goto(url)
        text = safari.source()
        chunk = re.search(r'class="mw-allpages-chunk">(.*?)</ul>', text, re.S)
        if not chunk:
            raise FetchError(f"no page list in {url}")
        for redirect, href in re.findall(
                r'<li(?: class="(allpagesredirect)")?><a href="/wiki/([^"]+)"', chunk.group(1)):
            pages.append((normal(html.unescape(href)), bool(redirect)))
        nxt = re.search(r'<a href="([^"]*Special:AllPages[^"]*from=[^"]*)"[^>]*>Next page', text)
        url = wiki_url + html.unescape(nxt.group(1)) if nxt else None
        if url:
            time.sleep(1.0)
    return pages


class Localiser:
    """Makes a page's links and images local; collects the images it needs."""

    def __init__(self, pages, host):
        self.host = host
        self.files = {title: file_name(title) for title, _ in pages}
        self.images = {}  # full-size URL -> local file name

    def href(self, href):
        link = urlsplit(href)
        if link.scheme in ("http", "https") and link.netloc == IMAGE_HOST:
            return self.src(href)
        if link.scheme in ("http", "https") and link.netloc != self.host:
            return href
        if link.scheme not in ("", "http", "https"):
            return ""
        if not link.path and link.fragment:
            return "#" + link.fragment
        if not link.path.startswith("/wiki/") or "redlink" in link.query:
            return ""
        target = self.files.get(normal(link.path[len("/wiki/"):]))
        if target is None:
            return ""
        return quote(target) + (f"#{link.fragment}" if link.fragment else "")

    def src(self, url):
        link = urlsplit("https:" + url if url.startswith("//") else url)
        if link.netloc != IMAGE_HOST or "/images/" not in link.path:
            return ""
        parts = link.path.split("/")
        cut = parts.index("revision") if "revision" in parts else len(parts)
        base = f"https://{IMAGE_HOST}" + "/".join(parts[:cut]) + (
            "/revision/latest" if cut < len(parts) else "")
        if base not in self.images:
            name = unquote(parts[cut - 1])
            taken = set(self.images.values())
            if name in taken:
                name = "-".join(parts[parts.index("images") + 1:cut - 1]) + "_" + name
            self.images[base] = name
        return "images/" + quote(self.images[base])


def canonical_title(text):
    found = re.search(r'<link rel="canonical" href="[^"]*/wiki/([^"]+)"', text)
    return normal(html.unescape(found.group(1))) if found else None


def redirect_stub(title, target, files):
    link = quote(files[target])
    return (f'{strip_wiki.MARK}\n<!doctype html>\n<html lang="en"><head><meta charset="utf-8">'
            f'<title>{html.escape(title)}</title><meta http-equiv="refresh" content="0; url={link}">'
            f'</head><body><p>Redirect to <a href="{link}">{html.escape(target)}</a></p></body></html>\n')


def write(path, text):
    part = path.with_name(path.name + ".part")
    part.write_text(text, encoding="utf-8")
    part.replace(path)


def save_images(safari, local, out, pause_s):
    folder = out / "images"
    folder.mkdir(exist_ok=True)
    for url, name in local.images.items():
        if (folder / name).exists():
            continue
        data = safari.image(url)
        if not data:
            raise FetchError(f"empty image: {url}")
        (folder / name).write_bytes(data)
        LOG.info("  image %s (%d KB)", name, len(data) // 1024)
        time.sleep(pause_s)


def save_page(safari, wiki_url, title, is_redirect, local, out, args):
    safari.goto(f"{wiki_url}/wiki/{quote(title.replace(' ', '_'))}")
    text = safari.source()
    path = out / local.files[title]
    if is_redirect:
        target = canonical_title(text)
        if target not in local.files or target == title:
            raise FetchError(f"redirect {title} has no saved target ({target})")
        write(path, redirect_stub(title, target, local.files))
        LOG.info("%s -> %s", title, target)
        return
    if "mw-parser-output" not in text and "mw-body-content" not in text:
        raise FetchError(f"no article in {title} (a block page?)")
    page, _ = strip_wiki.strip_page(text, local)
    save_images(safari, local, out, args.image_delay)
    write(path, page)
    LOG.info("%s: %d KB -> %d KB", title, len(text) // 1024, len(page) // 1024)


def write_index(pages, local, out, main_page, name):
    rows = []
    for title, redirect in sorted(pages):
        mark = " (redirect)" if redirect else ""
        rows.append(f'<li><a href="{quote(local.files[title])}">{html.escape(title)}</a>{mark}</li>')
    start = f'<p><a href="{quote(local.files[main_page])}">Main page</a></p>' if main_page in local.files else ""
    write(out / "index.html",
          f'<!doctype html>\n<html lang="en"><head><meta charset="utf-8"><title>{name}</title>'
          f'<style>{strip_wiki.STYLE}</style></head><body><h1>{name} (local copy)</h1>'
          f'{start}<ul>\n' + "\n".join(rows) + "\n</ul></body></html>\n")


def wanted(pages, args, out, local):
    chosen = [(t, r) for t, r in pages if not args.page or t in {normal(p) for p in args.page}]
    missing = {normal(p) for p in args.page} - {t for t, _ in pages}
    if missing:
        raise FetchError(f"not in the wiki's page list: {sorted(missing)}")
    todo = [(t, r) for t, r in chosen if args.refresh or not (out / local.files[t]).exists()]
    return todo[: args.limit] if args.limit else todo


def run(args):
    host, main_page, name, folder = WIKIS[args.wiki]
    wiki_url = f"https://{host}"
    out = Path(args.out or ROOT / "reference" / folder)
    out.mkdir(parents=True, exist_ok=True)
    safari = Safari()
    safari.open()
    failed, in_a_row = [], 0
    try:
        pages = list_pages(safari, wiki_url)
        local = Localiser(pages, host)
        todo = wanted(pages, args, out, local)
        LOG.info("%d pages in the wiki, %d to fetch, about %d s apart", len(pages), len(todo), args.delay)
        for number, (title, redirect) in enumerate(todo):
            if number:
                time.sleep(random.uniform(0.7, 1.3) * args.delay)
            try:
                try:
                    save_page(safari, wiki_url, title, redirect, local, out, args)
                except FetchError as first:
                    LOG.warning("%s: %s; trying once more", title, first)
                    time.sleep(args.delay)
                    save_page(safari, wiki_url, title, redirect, local, out, args)
                in_a_row = 0
            except FetchError as error:
                LOG.error("%s: %s", title, error)
                failed.append(title)
                in_a_row += 1
                if in_a_row >= MAX_FAILURES_IN_A_ROW:
                    raise FetchError(f"{in_a_row} pages in a row failed, stopping (blocked?)")
        write_index(pages, local, out, main_page, name)
    finally:
        safari.close()
    if failed:
        LOG.error("not saved: %s", ", ".join(failed))
    return 1 if failed else 0


def main():
    ap = argparse.ArgumentParser(
        description=__doc__.split("\n")[0],
        epilog="""Needs: macOS and Safari; the terminal allowed to control Safari (System Settings >
Privacy & Security > Automation) and Safari's Develop > Developer Settings > Allow JavaScript from
Apple Events. It opens one window of its own and closes it. A run can be stopped and started again:
a saved page is skipped (unless --refresh) and so is a saved image.

Exit 0 when every page asked for was saved, 1 when some failed, 2 on a wrong option.

Examples:
  scripts/fetch_fandom_wiki.py --limit 3 --delay 2     # a short trial
  scripts/fetch_fandom_wiki.py                         # the whole wiki, about 5 s a page
  scripts/fetch_fandom_wiki.py --wiki mom              # the Master of Magic wiki into reference/mom_wiki
  scripts/fetch_fandom_wiki.py --page "Air Elemental" --refresh
""",
        formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--wiki", choices=sorted(WIKIS), default="com",
                    help="com: Caster of Magic (default), mom: Master of Magic")
    ap.add_argument("--out", help="the folder to write (default reference/com_wiki or reference/mom_wiki)")
    ap.add_argument("--delay", type=float, default=5.0, help="seconds between pages, +-30%% (default 5)")
    ap.add_argument("--image-delay", type=float, default=0.5, help="seconds between images (default 0.5)")
    ap.add_argument("--page", action="append", default=[], metavar="TITLE", help="fetch only this page (repeatable)")
    ap.add_argument("--limit", type=int, default=0, help="fetch at most this many pages")
    ap.add_argument("--refresh", action="store_true", help="fetch pages that are already saved again")
    args = ap.parse_args()
    logging.basicConfig(level=logging.INFO, format="%(asctime)s %(message)s", datefmt="%H:%M:%S")
    try:
        return run(args)
    except FetchError as error:
        LOG.error("%s", error)
        return 1


if __name__ == "__main__":
    sys.exit(main())
