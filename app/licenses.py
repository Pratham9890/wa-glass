"""Writes art/licenses.txt: what WA Glass is built from, and its terms.
Run it after a package was added or updated: python licenses.py"""
import collections, os, pathlib, re, subprocess
here = pathlib.Path(__file__).resolve().parent
tools = pathlib.Path(os.environ.get("WA_GLASS_TOOLS") or pathlib.Path.home() / "forgepost-build-tools")
# Local builds and the Windows runner use different target-specific crates.
tree = []
for target in ("x86_64-pc-windows-gnu", "x86_64-pc-windows-msvc"):
    result = subprocess.run([
        "powershell", "-NoProfile", "-ExecutionPolicy", "Bypass", "-File", str(here / "cargo.ps1"),
        "tree", "--locked", "--target", target, "-p", "wa-glass", "-e", "normal",
        "--prefix", "none", "-f", "{p}|{l}|{r}",
    ], capture_output=True, text=True, encoding="utf8", check=True)
    tree.extend(result.stdout.splitlines())
packages = {}
for line in tree:
    if line.count("|") != 2: continue
    what, terms, home = line.replace(" (*)", "").split("|")
    name, version = what.split()[:2]
    if "C:\\" in what or "(proc-macro)" in what and "C:" in what: continue
    packages[name, version[1:]] = (terms.strip(), home.strip())
found = collections.defaultdict(list)
missing = []
for (name, version), _ in sorted(packages.items()):
    folders = list((tools / "cargo" / "registry" / "src").glob(f"*/{name}-{version}"))
    files = [f for d in folders for f in sorted(d.rglob("*")) if f.is_file() and re.match(r"(?i)(licen[sc]e|copying|copyright|notice|unlicense)", f.name) and f.suffix.lower() not in (".rs", ".py", ".sh", ".html", ".json")]
    if not files: missing.append(f"{name} {version}")
    for f in files:
        text = "\n".join(l.rstrip() for l in f.read_text("utf8", "replace").strip().splitlines())
        if name not in found[text]: found[text].append(name)
for name, f in [("rust-glass", here / "vendor/rust-glass/LICENSE-MIT"), ("rust-glass", here / "vendor/rust-glass/LICENSE-APACHE"), ("Instrument Sans (the letters)", here / "art/font/OFL.txt")]:
    found["\n".join(l.rstrip() for l in f.read_text("utf8").strip().splitlines())].append(name)
out = ["WA Glass is an unofficial app. It is not made, checked or supported by WhatsApp or Meta.", "", "It is built from free code that other people share. This is the list, and below", "it are the terms they share it under. You have nothing to do with it.", ""]
out += [f"{n} {v}: {t or 'see its page'}" + (f" ({h})" if h else "") for (n, v), (t, h) in sorted(packages.items())]
for text, names in sorted(found.items(), key=lambda x: (-len(x[1]), x[1])):
    out += ["", "=" * 78, "For " + ", ".join(names), "=" * 78, "", text]
(here / "art/licenses.txt").write_text("\n".join(out) + "\n", "utf8", newline="\r\n")
print(len(packages), "packages,", len(found), "texts, without a text of their own:", len(missing))
print(collections.Counter(t for t, _ in packages.values()).most_common())
print(" ".join(missing))
