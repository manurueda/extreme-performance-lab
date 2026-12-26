#!/usr/bin/env python3
"""Builds every program of the lab for this machine and packs them, with the licences of all that is inside of them.

    python3 scripts/package.py OUT      makes OUT/cc-lab-VERSION-TARGET.tar.gz and its .sha256
    python3 scripts/package.py --list   only says which programs there are

The programs are the packages called `cc-*` that have a binary, whatever they are that day: Cargo says it. The same commit
gives the same archive if the compiler gives the same programs. It needs nothing but Python and Cargo.
"""

import gzip
import hashlib
import io
import json
import pathlib
import re
import subprocess
import sys
import tarfile

ROOT = pathlib.Path(__file__).resolve().parent.parent
NOTICE = re.compile(r"^(licen[cs]e|copying|notice|copyright|unlicense)", re.IGNORECASE)
OURS = ("LICENSE-MIT", "LICENSE-APACHE", "README.md", "CHANGELOG.md")
# What the models cost, for whoever says it to `cc-past` or copies it to their lab.
PRICES = "crates/cc-past/prices.toml"


def run(*command):
    return subprocess.run(command, cwd=ROOT, check=True, stdout=subprocess.PIPE, text=True).stdout


def programs(packages):
    """The name of each program, and the package that it is of."""
    found = {}
    for package in packages:
        if package["name"].startswith("cc-"):
            for target in package["targets"]:
                if "bin" in target["kind"]:
                    found[target["name"]] = package
    return dict(sorted(found.items()))


def inside(metadata, roots):
    """The packages that end up in the programs: what they use, and what that uses, without tests or build scripts."""
    nodes = {node["id"]: node for node in metadata["resolve"]["nodes"]}
    seen, left = set(), [package["id"] for package in roots]
    while left:
        one = left.pop()
        if one in seen:
            continue
        seen.add(one)
        for used in nodes[one]["deps"]:
            if any(kind["kind"] is None for kind in used["dep_kinds"]):
                left.append(used["pkg"])
    chosen = [package for package in metadata["packages"] if package["id"] in seen and package["source"]]
    return sorted(chosen, key=lambda package: (package["name"], package["version"]))


def notices(packages):
    """What others wrote and we distribute, with their words. The same text is there only once."""
    lines = ["Programs of others that are inside of these ones, and their licences.", ""]
    texts, without = {}, []
    for package in packages:
        name = f"{package['name']} {package['version']}"
        lines.append(f"{name}  {package['license'] or 'see its files'}  {package['repository'] or ''}".rstrip())
        folder = pathlib.Path(package["manifest_path"]).parent
        files = [path for path in sorted(folder.iterdir()) if path.is_file() and NOTICE.match(path.name)]
        if not files:
            without.append(name)
        for path in files:
            texts.setdefault(path.read_text(encoding="utf-8", errors="replace").strip(), []).append(f"{name}: {path.name}")
    if without:
        lines += ["", "These bring no file with their licence, only its name above:", *without]
    for text, whose in texts.items():
        lines += ["", "=" * 80, *whose, "-" * 80, text]
    return "\n".join(lines) + "\n"


def main():
    if len(sys.argv) != 2 or sys.argv[1] in ("-h", "--help"):
        print(__doc__.strip(), file=sys.stderr)
        return 0 if sys.argv[1:] in (["-h"], ["--help"]) else 2
    host = re.search(r"^host: (.+)$", run("rustc", "-vV"), re.MULTILINE).group(1)
    metadata = json.loads(run("cargo", "metadata", "--format-version", "1", "--locked", "--filter-platform", host))
    ours = programs(metadata["packages"])
    if sys.argv[1] == "--list":
        print("\n".join(ours))
        return 0
    if not ours:
        print("no package called cc-* has a program", file=sys.stderr)
        return 2

    roots = list({package["id"]: package for package in ours.values()}.values())
    chosen = [word for package in roots for word in ("-p", package["name"])]
    subprocess.run(["cargo", "build", "--release", "--locked", "--bins", *chosen], cwd=ROOT, check=True)

    version = roots[0]["version"]
    name = f"cc-lab-{version}-{host}"
    built = pathlib.Path(metadata["target_directory"]) / "release"
    files = [(path, (built / path).read_bytes(), 0o755) for path in ours]
    files += [(path, (ROOT / path).read_bytes(), 0o644) for path in OURS]
    files.append(("prices.toml", (ROOT / PRICES).read_bytes(), 0o644))
    files.append(("THIRD-PARTY.txt", notices(inside(metadata, roots)).encode(), 0o644))

    when = int(run("git", "log", "-1", "--format=%ct").strip())
    plain = io.BytesIO()
    with tarfile.open(fileobj=plain, mode="w", format=tarfile.PAX_FORMAT) as archive:
        for path, content, mode in files:
            entry = tarfile.TarInfo(f"{name}/{path}")
            entry.size, entry.mode, entry.mtime = len(content), mode, when
            archive.addfile(entry, io.BytesIO(content))
    packed = gzip.compress(plain.getvalue(), 9, mtime=0)

    out = pathlib.Path(sys.argv[1])
    out.mkdir(parents=True, exist_ok=True)
    (out / f"{name}.tar.gz").write_bytes(packed)
    (out / f"{name}.tar.gz.sha256").write_text(f"{hashlib.sha256(packed).hexdigest()}  {name}.tar.gz\n")
    print(f"{name}.tar.gz: {len(packed) / 1e6:.1f} MB, {', '.join(ours)}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
