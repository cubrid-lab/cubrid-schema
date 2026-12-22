#!/usr/bin/env python3
"""Write THIRD_PARTY_NOTICES.txt for the cubrid-schema binary.

Lists every crate linked into the binary for one target (normal
dependencies reachable from cubrid-schema with default features) with its
version, license and repository, followed by the license and notice files
shipped with each crate. Run after `cargo build` so sources are present.

usage: third_party_notices.py <target-triple> <output-file>
"""

import json
import pathlib
import subprocess
import sys


def main() -> int:
    target, output = sys.argv[1], pathlib.Path(sys.argv[2])
    meta = json.loads(
        subprocess.check_output(
            ["cargo", "metadata", "--format-version", "1", "--locked",
             "--filter-platform", target]
        )
    )
    packages = {p["id"]: p for p in meta["packages"]}
    nodes = {n["id"]: n for n in meta["resolve"]["nodes"]}
    root = meta["resolve"]["root"]

    seen, stack = set(), [root]
    while stack:
        node = nodes[stack.pop()]
        for dep in node["deps"]:
            if any(k["kind"] is None for k in dep["dep_kinds"]) and dep["pkg"] not in seen:
                seen.add(dep["pkg"])
                stack.append(dep["pkg"])

    crates = sorted((packages[i] for i in seen), key=lambda p: (p["name"], p["version"]))
    lines = [
        "Third-party crates compiled into, or used to build, cubrid-schema",
        f"Target: {target}",
        "",
    ]
    for p in crates:
        lines.append(f"{p['name']} {p['version']}  license: {p.get('license') or 'UNKNOWN'}"
                     f"  {p.get('repository') or ''}".rstrip())
    missing = []
    for p in crates:
        directory = pathlib.Path(p["manifest_path"]).parent
        files = []
        # Workspace crates (such as cubrid-client) keep license files at the
        # workspace root, so look two levels up as well.
        for d in [directory, directory.parent, directory.parent.parent]:
            files = sorted(
                f for f in d.iterdir()
                if f.is_file() and f.name.upper().startswith(("LICENSE", "LICENCE", "COPYING", "NOTICE"))
            )
            if files:
                break
        if not files:
            missing.append(p["name"])
            continue
        for f in files:
            lines += ["", "=" * 72, f"{p['name']} {p['version']}: {f.name}", "=" * 72,
                      f.read_text(encoding="utf-8", errors="replace").rstrip()]
    output.write_text("\n".join(lines) + "\n", encoding="utf-8")
    if missing:
        print("no license file found for: " + ", ".join(missing), file=sys.stderr)
        return 1
    print(f"wrote {output} ({len(crates)} crates)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
