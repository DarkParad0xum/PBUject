"""Schreibt die Lizenzen aller eingebauten Rust-Pakete nach assets/LIZENZEN.txt, hinter den Vorspann aus
werkzeuge/lizenzen-kopf.txt. Nach jeder Änderung an Cargo.lock aufrufen, ein Test prüft das.

    python werkzeuge/lizenzen.py

Darf man wählen, gilt die MIT-Lizenz, sonst Apache-2.0. Jost und den Zeichenkern nennt Frameject selbst.
"""
import hashlib
import json
import os
import re
import subprocess
import sys
from collections import defaultdict
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
CARGO = Path(os.environ["USERPROFILE"]) / ".cargo/bin/cargo.exe"
TARGET = "x86_64-pc-windows-msvc"
OWN = {"pbuject", "frameject"}


def built_in(meta):
    """Pakete, die im Programm landen: ohne Bau- und Testabhängigkeiten."""
    nodes = {n["id"]: n for n in meta["resolve"]["nodes"]}
    todo, seen = [meta["resolve"]["root"]], set()
    while todo:
        i = todo.pop()
        if i in seen:
            continue
        seen.add(i)
        todo += [d["pkg"] for d in nodes[i]["deps"] if any(k["kind"] is None for k in d["dep_kinds"])]
    return sorted((p for p in meta["packages"] if p["id"] in seen and p["name"] not in OWN), key=lambda p: (p["name"], p["version"]))


def texts(package):
    """Lizenztexte des Pakets, von mehreren zur Wahl der einfachste."""
    folder = Path(package["manifest_path"]).parent
    files = sorted(f for f in folder.iterdir() if f.is_file() and re.match(r"(licen[sc]e|copying|unlicense|notice)", f.name, re.I))
    expression = package["license"] or ""
    if " AND " not in expression and len(files) > 1:
        for wanted in ("mit", "apache", "zlib", "bsl", "bsd"):
            hit = [f for f in files if wanted in f.name.lower()]
            if hit:
                files = hit[:1] + [f for f in files if f.name.lower().startswith("notice")]
                break
    files += sorted(folder.glob("fonts/*.txt"))  # Schriften von egui
    return [f.read_text(encoding="utf-8", errors="replace").replace("\r\n", "\n").strip() for f in files]


def stamp():
    """Fingerabdruck aller Pakete in Cargo.lock, siehe Test in src/ui/mod.rs."""
    found = re.findall(r'^name = "(.+)"\nversion = "(.+)"', (ROOT / "Cargo.lock").read_text().replace("\r\n", "\n"), re.M)
    return hashlib.sha256("".join(f"{n} {v}\n" for n, v in found if n not in OWN).encode()).hexdigest()


def main():
    raw = subprocess.run([CARGO, "metadata", "--format-version", "1", "--locked", "--filter-platform", TARGET], cwd=ROOT, capture_output=True, check=True).stdout
    packages = built_in(json.loads(raw))
    groups, missing = defaultdict(list), []
    for p in packages:
        found = texts(p)
        if not found:
            missing.append(p)
        for t in found:
            groups[t].append(p)
    unknown = [p["name"] for p in missing if "Apache-2.0" not in (p["license"] or "") and p["name"] != "clipboard-win"]
    if unknown:
        sys.exit(f"Lizenztext fehlt: {', '.join(unknown)}")
    out = [(ROOT / "werkzeuge/lizenzen-kopf.txt").read_text(encoding="utf-8").replace("\r\n", "\n").strip()]
    out.append("# Rust-Pakete\n\nEingebaut sind diese Pakete, die Texte stehen darunter:\n\n" + "\n".join(f"{p['name']} {p['version']}: {p['license']}, {p['repository'] or 'https://crates.io/crates/' + p['name']}" for p in packages))
    if missing:
        out.append("Ohne eigene Lizenzdatei im Paket. Es gilt Apache-2.0, bei clipboard-win BSL-1.0, die Texte stehen unten:\n\n" + "\n".join(f"{p['name']} {p['version']}" + (f", {', '.join(p['authors'])}" if p["authors"] else "") for p in missing))
    for text, users in sorted(groups.items(), key=lambda g: (-len(g[1]), g[1][0]["name"])):
        out.append("# " + ", ".join(sorted({p["name"] for p in users})) + "\n\n" + text)
    (ROOT / "assets/LIZENZEN.txt").write_text("\n\n".join(out) + "\n\n", encoding="utf-8", newline="\n")
    (ROOT / "werkzeuge/lizenzen.stand").write_text(stamp() + "\n", newline="\n")
    print(f"{len(packages)} Pakete, {len(groups)} Texte, ohne Datei: {', '.join(p['name'] + ' (' + str(p['license']) + ')' for p in missing) or 'keine'}")


if __name__ == "__main__":
    sys.exit(main())
