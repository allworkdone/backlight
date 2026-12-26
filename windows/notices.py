"""Collects the licences of everything inside the Windows app into target/THIRD_PARTY.txt."""
import json, pathlib, subprocess

here = pathlib.Path(__file__).parent
command = ["cargo", "metadata", "--format-version", "1", "--locked", "--filter-platform", "x86_64-pc-windows-msvc"]
data = json.loads(subprocess.check_output(command, cwd=here))
nodes = {n["id"]: n for n in data["resolve"]["nodes"]}
packages = {p["id"]: p for p in data["packages"]}
used, todo = set(), [data["resolve"]["root"]]
while todo:
    i = todo.pop()
    if i not in used:
        used.add(i)
        todo += [d["pkg"] for d in nodes[i]["deps"] if any(k["kind"] is None for k in d["dep_kinds"])]

texts = {}
listed = []
for p in sorted((packages[i] for i in used if packages[i]["source"]), key=lambda p: (p["name"], p["version"])):
    name = f'{p["name"]} {p["version"]}'
    listed.append(f'{name} ({p["license"] or "see its licence below"}) {p["repository"] or ""}')
    folder = pathlib.Path(p["manifest_path"]).parent
    for f in sorted(folder.iterdir()) + sorted(folder.glob("LICENSES/*")):
        if f.is_file() and f.name.upper().startswith(("LICENSE", "LICENCE", "COPYING", "NOTICE", "LICENSEREF", "UNLICENSE")):
            texts.setdefault(f.read_text("utf-8", "replace").strip(), []).append(name)

rule = "\n\n" + "=" * 78 + "\n\n"
out = [(here / "../THIRD_PARTY.md").read_text("utf-8").strip(), "The Windows app also contains:\n\n" + "\n".join(listed)]
out += [", ".join(sorted(set(names))) + "\n\n" + text for text, names in texts.items()]
(here / "target").mkdir(exist_ok=True)
(here / "target/THIRD_PARTY.txt").write_text(rule.join(out) + "\n", "utf-8")
print(len(listed), "packages,", len(texts), "licence texts")
