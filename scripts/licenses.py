"""Prints the licenses of everything that is inside clickwork.exe. They ask to be passed on with it."""

import json
import pathlib
import subprocess
import sys

root = pathlib.Path(__file__).resolve().parent.parent
command = ["cargo", "metadata", "--format-version=1", "--locked", "--filter-platform=x86_64-pc-windows-gnu"]
data = json.loads(subprocess.run(command, cwd=root, check=True, stdout=subprocess.PIPE).stdout)
packages = {package["id"]: package for package in data["packages"]}
nodes = {node["id"]: node for node in data["resolve"]["nodes"]}

# What is only used to build or test isn't in the exe.
inside, todo = set(), [data["resolve"]["root"]]
while todo:
    this = todo.pop()
    if this not in inside:
        inside.add(this)
        todo += [d["pkg"] for d in nodes[this]["deps"] if any(kind["kind"] is None for kind in d["dep_kinds"])]
inside.remove(data["resolve"]["root"])

texts = {(root / "assets/fonts/OFL.txt").read_text(encoding="utf-8").strip(): ["Barlow (OFL-1.1)"]}
for package in sorted((packages[i] for i in inside), key=lambda package: package["name"]):
    name = f"{package['name']} {package['version']} ({package['license'] or 'see its license file'})"
    folder = pathlib.Path(package["manifest_path"]).parent
    files = [f for f in sorted(folder.iterdir())
             if f.is_file() and f.name.upper().startswith(("LICENSE", "LICENCE", "COPYING", "NOTICE", "UNLICENSE"))]
    if not files:
        print(f"{name} has no license file", file=sys.stderr)
        texts.setdefault(f"See {package['repository']}", []).append(name)
    for file in files:
        texts.setdefault(file.read_text(encoding="utf-8", errors="replace").strip(), []).append(name)

sys.stdout.reconfigure(encoding="utf-8", newline="\n")
print("Clickwork is made with the following.\n")
for text, names in texts.items():
    print("=" * 80 + "\n" + "\n".join(names) + "\n" + "=" * 80 + "\n\n" + text + "\n")
