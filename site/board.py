"""The mods on the landing page: write what the store says today into index.html, for readers its script can't reach.

    python site/board.py            fetch woflo.dev/deadlock-skins and fill the page
    python site/board.py --check    exit 1 if the store has moved on since

The page's own script reads the same documents when somebody visits and redraws the rows if they differ, so this is what
shows with no JavaScript, no network, or a store that doesn't answer. It fills what stands between <!-- board --> and
<!-- /board -->, a row a mod that can be downloaded, and the date in <time data-board>. The builds are the ones a mod's
store page says that version was proven in game on. A mod the page has no picture for (img/mods/<id>.avif and .jpg) gets
the store's.
"""

import argparse
import datetime
import html as H
import json
import re
import sys
import urllib.request
from pathlib import Path

HERE = Path(__file__).resolve().parent
STORE = "https://woflo.dev/deadlock-skins/"


def get(path):
    with urllib.request.urlopen(STORE + path, timeout=20) as r:
        return json.load(r)


def day(iso):
    d = datetime.date.fromisoformat(iso[:10])
    return f"{d.day} {d:%B}"


def store():
    out = []
    for item in get("catalog.json")["items"]:
        if item["availability"] != "available":
            continue
        d = get(f"mods/{item['id']}.json")
        said = re.search(r"Proven in game on (?:Deadlock )?builds? ([\d, and]+)", d["description"])
        out.append({"id": item["id"], "title": item["title"], "version": d["release"]["version"], "date": d["updatedAt"][:10],
                    "builds": re.findall(r"\d{4,}", said[1]) if said else [], "image": d["images"][0]})
    return out


def rows(mods):  # the page's script draws the same rows: change both
    builds = sorted({b for m in mods for b in m["builds"]}, key=int)
    out = []
    for m in mods:
        have = (HERE / "img" / "mods" / f"{m['id']}.avif").exists()
        pic = f'<picture><source type="image/avif" srcset="img/mods/{m["id"]}.avif"><img src="img/mods/{m["id"]}.jpg" alt="" width="480" height="270" loading="lazy"></picture>' if have else \
              f'<img src="{H.escape(STORE + m["image"].replace("../", ""))}" alt="" width="480" height="270" loading="lazy">'
        cells = "".join(f"<td>{b}</td>" if b in m["builds"] else "<td></td>" for b in builds)
        out.append(f'<tr data-id="{m["id"]}"><th scope="row"><a href="{STORE}{m["id"]}/">{pic}<span><b>{H.escape(m["title"], False)}</b><i>{m["version"]}, updated {day(m["date"])}</i></span></a></th>{cells}</tr>')
    return "\n".join(out)


def main():
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--page", default=str(HERE / "index.html"))
    ap.add_argument("--check", action="store_true", help="change nothing; exit 1 if the store says otherwise")
    a = ap.parse_args()
    page = Path(a.page)
    html = page.read_bytes().decode("utf-8").replace("\r\n", "\n")  # as git keeps it
    mods = store()
    new, n = re.subn(r"(<!-- board -->\n).*?(<!-- /board -->)", lambda m: m[1] + rows(mods) + "\n" + m[2], html, count=1, flags=re.S)
    if n != 1:
        sys.exit("index.html: no <!-- board --> to fill")
    if a.check:
        if new != html:
            sys.exit(f"{page.name}: the store has moved on; run python site/board.py")
        print(f"{page.name}: the rows are what the store says ({len(mods)} mods)")
        return
    t = datetime.date.today()
    new = re.sub(r"<time data-board[^>]*>.*?</time>", f'<time data-board datetime="{t}">{t.day} {t:%B %Y}</time>', new)
    page.write_bytes(new.encode("utf-8"))
    print(f"{page.name}: {len(mods)} mods")


if __name__ == "__main__":
    main()
