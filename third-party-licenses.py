"""Collects the licences of every crate linked into the programs.

    python third-party-licenses.py
"""
import json, pathlib, subprocess

meta = json.loads(subprocess.run(
    ["cargo", "metadata", "--format-version", "1", "--locked", "--filter-platform", "x86_64-pc-windows-gnu"],
    check=True, capture_output=True, encoding="utf-8").stdout)
nodes = {n["id"]: n for n in meta["resolve"]["nodes"]}
packages = {p["id"]: p for p in meta["packages"]}
own = set(meta["workspace_members"])
seen, todo = set(), [i for i in own if packages[i]["name"] in ("manager", "renderer")]
while todo:
    current = todo.pop()
    if current in seen:
        continue
    seen.add(current)
    # Only normal dependencies end up in the programs.
    todo += [d["pkg"] for d in nodes[current]["deps"] if any(k["kind"] is None for k in d["dep_kinds"])]

texts, without = {}, []
for package in sorted((packages[i] for i in seen - own), key=lambda p: (p["name"], p["version"])):
    label = f'{package["name"]} {package["version"]} ({package["license"] or "see text"})'
    folder = pathlib.Path(package["manifest_path"]).parent
    files = sorted(f for f in folder.iterdir()
                   if f.is_file() and f.name.upper().startswith(("LICENSE", "LICENCE", "COPYING", "NOTICE", "UNLICENSE")))
    if not files:
        without.append(f'{label} {package["repository"] or ""}')
    for file in files:
        text = "\n".join(l.rstrip() for l in file.read_text(encoding="utf-8", errors="replace").strip().splitlines())
        texts.setdefault(text, []).append(label)

out = ["Rusted BG contains the following open source software.", ""]
if without:
    out += ["These packages name their licence but ship no licence text:", *("  " + w for w in without), ""]
for text, users in texts.items():
    out += ["=" * 80, *dict.fromkeys(users), "-" * 80, text, ""]
pathlib.Path("THIRD-PARTY-LICENSES.txt").write_text("\n".join(out), encoding="utf-8", newline="\n")
print(len(seen - own), "packages,", len(without), "without a licence file")
