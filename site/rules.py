"""The rules section of the landing page: write Magician's rule catalogue into index.html.

Run it whenever a rule's words, name, severity or fair-play standing change, before the page is published:

    python site/rules.py --magician target/release/magician      (magician.exe on Windows)
    python site/rules.py --check                                  exit 1 if the page is not what the catalogue says

It runs `magician rules --json` (the binary on PATH unless --magician names one) and writes two things. In the page,
and nothing else there: what stands between <!-- rules --> and <!-- /rules -->, one row a group with its count and, inside
it, one <details> a rule with its name, severity and code, and every count in a <span data-rules>. Beside the page,
rules.md: every rule's full text, which the page reads when a name is opened, and which anyone without the script reads as
it is. A rule that GROUPS doesn't name goes under "Everything else", so a new one is on the page before anyone has filed it.
"""

import argparse
import hashlib
import html as H
import json
import re
import subprocess
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
KIND = {"error": "breaks", "warn": "warns", "info": "notes"}
SAYS = {"error": "Breaks the mod", "warn": "Warning", "info": "Worth knowing"}
FAIR = "Fair-play findings are warnings until a policy enforces them. `magician judge` enforces them."


def span(a, b):
    return [f"M{n:03d}" for n in range(a, b + 1)]


GROUPS = [
    ("Fair play", None),  # whatever the catalogue calls fair play, wherever its number is
    ("Files and paks", span(1, 29) + span(50, 52) + ["M155", "M170", "M179"] + span(190, 192)),
    ("What a file asks for", span(30, 33) + ["M042", "M060", "M061", "M062", "M070", "M071", "M156", "M157", "M178"]),
    ("What Valve changed, and who else sees it", ["M040", "M041"] + span(90, 92)),
    ("The model", span(100, 125) + span(127, 128) + ["M145", "M146"]),
    ("How it moves", ["M141", "M160", "M171", "M172", "M173", "M181"]),
    ("Materials and textures", ["M072", "M073", "M074", "M126"] + span(132, 139) + ["M142", "M143"] + span(147, 154)),
    ("Effects and sound", span(63, 65) + span(80, 89) + ["M158"]),
]


def catalogue(magician):
    p = subprocess.run([magician, "rules", "--json"], capture_output=True, text=True, encoding="utf-8")
    if p.returncode != 0:
        sys.exit(f"magician rules --json: exit {p.returncode}\n{p.stderr}")
    doc = json.loads(p.stdout)
    if doc.get("schema") != "magician.rules/1":
        sys.exit(f"magician rules --json: schema {doc.get('schema')!r}, expected magician.rules/1")
    if any("fair_play" not in r for r in doc["rules"]):
        sys.exit("magician rules --json gives no fair_play: the binary is older than this script")
    return doc["rules"]


def words(s):
    return re.sub(r"`([^`]+)`", r"<code>\1</code>", H.escape(s, False))


def section(rules):
    out = []
    for title, codes, mine in filed(rules):
        out.append(f'<details class="group"><summary>{title} <span class="n">{len(mine)}</span></summary>')
        if codes is None:
            out.append(f'<p class="gnote">{words(FAIR)}</p>')
        out.append('<div class="set">')
        for r in mine:
            out.append(f'<details name="rule" class="{KIND[r["severity"]]}"><summary>{H.escape(r["name"], False)}</summary><p><b>{says(r)}, {r["code"]}.</b> <span class="full"><a href="rules.md?v=0">Full text in rules.md</a></span></p></details>')
        out.append("</div>\n</details>")
    return "\n".join(out)


def filed(rules):
    """[(group, its rules)], each rule once, in the page's order."""
    left, out = list(rules), []
    for title, codes in GROUPS + [("Everything else", [])]:
        mine = [r for r in left if (r["fair_play"] if codes is None else r["code"] in codes or title == "Everything else")]
        left = [r for r in left if r not in mine]
        if mine:
            out.append((title, codes, mine))
    return out


def says(r):
    return "Error where fair play is enforced" if r["fair_play"] and r["severity"] == "error" else SAYS[r["severity"]]


def book(rules):
    """rules.md. The page's script finds a rule by the code in its heading: `### name (M000)`, severity, blank, text."""
    out = [f"# Magician's {len(rules)} rules", "",
           "What each one says a player would see. Written by site/rules.py from `magician rules --json`. " + FAIR]
    for title, _, mine in filed(rules):
        out += ["", f"## {title}"]
        for r in mine:
            out += ["", f"### {r['name']} ({r['code']})", f"{says(r)}.", "", " ".join(r["in_game"].split())]
    return "\n".join(out) + "\n"


def render(page, rules):
    page, n = re.subn(r"(<!-- rules -->\n).*?(<!-- /rules -->)", lambda m: m[1] + section(rules) + "\n" + m[2], page, count=1, flags=re.S)
    if n != 1:
        sys.exit("index.html: no <!-- rules --> to fill")
    page, n = re.subn(r"(<span data-rules>)\d*(</span>)", lambda m: f"{m[1]}{len(rules)}{m[2]}", page)
    if not n:
        sys.exit("index.html: no <span data-rules> to fill")
    # woflo.dev keeps what it has fetched for good, so the address of rules.md changes with what it says
    page = re.sub(r"(rules\.md\?v=)\w+", lambda m: m[1] + hashlib.sha256(book(rules).encode()).hexdigest()[:8], page)
    return page


def main():
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--magician", default="magician", help="the magician binary (default: on PATH)")
    ap.add_argument("--page", default=str(HERE / "index.html"))
    ap.add_argument("--check", action="store_true", help="change nothing; exit 1 if the page differs from the catalogue")
    a = ap.parse_args()
    page = Path(a.page)
    html = page.read_bytes().decode("utf-8").replace("\r\n", "\n")  # as git keeps it
    rules = catalogue(a.magician)
    new = render(html, rules)
    md, text = page.with_name("rules.md"), book(rules)
    if a.check:
        if not md.exists() or md.read_bytes().decode("utf-8").replace("\r\n", "\n") != text:
            sys.exit(f"{md.name} is not what `magician rules --json` says; run python site/rules.py")
        if new != html:
            sys.exit(f"{page.name}: the rules section is not what `magician rules --json` says; run python site/rules.py")
        print(f"{page.name}: the rules section matches the catalogue ({len(rules)} rules)")
        return
    page.write_bytes(new.encode("utf-8"))
    md.write_bytes(text.encode("utf-8"))
    print(f"{page.name}: {len(rules)} rules, {sum(bool(r['fair_play']) for r in rules)} of them fair play" + ("" if new != html else " (unchanged)"))


if __name__ == "__main__":
    main()
