#!/usr/bin/env python3
"""Prints the license of everything that ends up in the app, for Aerogel.app/Contents/Resources."""
import json
import re
import subprocess
from pathlib import Path

ROOT = Path(__file__).parent.parent
MIT = """Permission is hereby granted, free of charge, to any person obtaining a copy of this software and associated documentation files (the "Software"), to deal in the Software without restriction, including without limitation the rights to use, copy, modify, merge, publish, distribute, sublicense, and/or sell copies of the Software, and to permit persons to whom the Software is furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE."""

cargo = ["cargo", "metadata", "--locked", "--format-version", "1", "--filter-platform", "aarch64-apple-darwin"]
meta = json.loads(subprocess.check_output(cargo, cwd=ROOT))
packages = {p["id"]: p for p in meta["packages"]}
needs = {n["id"]: [d["pkg"] for d in n["deps"] if any(k["kind"] is None for k in d["dep_kinds"])] for n in meta["resolve"]["nodes"]}
used, todo = set(), [i for i, p in packages.items() if p["name"] == "aerogel"]
while todo:
    if (i := todo.pop()) not in used:
        used.add(i)
        todo += needs[i]

texts: dict[str, tuple[str, list[str]]] = {}


def add(name: str, file: Path):
    text = file.read_text(errors="replace").strip()
    texts.setdefault(" ".join(text.split()), (text, []))[1].append(name)


bare = []
for p in sorted((packages[i] for i in used if packages[i]["name"] not in ("aerogel", "call")), key=lambda p: p["name"]):
    name = f"{p['name']} {p['version']}"
    files = [f for f in Path(p["manifest_path"]).parent.iterdir() if re.match(r"(?i)(licen[sc]e|copying|notice|unlicense)", f.name) and f.is_file()]
    # Where there is a choice, it is MIT.
    if "AND" not in p["license"] and (mit := [f for f in files if "MIT" in f.name.upper()]):
        files = mit
    for f in files:
        add(name, f)
    if not files:
        bare.append(f"{name}, {p['license']}\n  by {', '.join(p['authors']) or 'its authors'}, {p['repository']}")

katex = Path(next(p["manifest_path"] for p in packages.values() if p["name"] == "ratex-katex-fonts")).parent / "fonts"
webrtc = next(ROOT.glob("target/*/build/scratch/*/out/livekit_webrtc/**/LICENSE.md"))
for name, file in [
    ("Mona Sans", ROOT / "crates/app/fonts/OFL.txt"),
    ("Phosphor Icons", ROOT / "crates/app/icons/LICENSE"),
    ("KaTeX fonts", katex / "FONT_NOTICE.txt"),
    ("KaTeX fonts", katex / "OFL.txt"),
    ("Silero VAD", ROOT / "crates/call/src/speech.LICENSE"),
    ("WebRTC, and what it is made with", webrtc),
]:
    add(name, file)

apache = next(names for text, names in texts.values() if "Apache License" in text[:200] and "END OF TERMS" in text)
apache.append("those listed at the end that name Apache-2.0")
line = "\n\n" + "-" * 80 + "\n\n"
print("Aerogel is free software under the GNU General Public License, version 3 or later.")
print("Its source is at https://github.com/TheSecondComing123/aerogel. It is made with what follows.", end=line)
for text, names in texts.values():
    print(", ".join(dict.fromkeys(names)), text, sep="\n\n", end=line)
print("These name their license without its text. Where it is MIT, it says:", MIT, *bare, sep="\n\n")
