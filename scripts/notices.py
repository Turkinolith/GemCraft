"""Third-party notices for the Linux and macOS packages, matching the
Windows list made by package.ps1. Reads `cargo metadata --filter-platform`
JSON on stdin and writes the notices to stdout."""
import json
import os
import re
import sys

meta = json.load(sys.stdin)
out = [
    "GemCraft third-party dependency notices",
    "Includes the locked dependency graph for this platform.",
]
for package in sorted(
    (p for p in meta["packages"] if p.get("source")), key=lambda p: (p["name"], p["version"])
):
    out.append(f"\n===== {package['name']} {package['version']} =====")
    out.append(f"SPDX declaration: {package.get('license')}")
    out.append(f"Repository: {package.get('repository')}")
    crate = os.path.dirname(package["manifest_path"])
    files = {
        os.path.join(crate, name)
        for name in os.listdir(crate)
        if re.match(r"^(LICENSE|LICENCE|COPYING|NOTICE)", name)
        and os.path.isfile(os.path.join(crate, name))
    }
    if package.get("license_file"):
        files.add(os.path.join(crate, package["license_file"]))
    if package["name"] == "epaint_default_fonts":
        fonts = os.path.join(crate, "fonts")
        files.update(os.path.join(fonts, n) for n in os.listdir(fonts) if n.endswith(".txt"))
    for path in sorted(files):
        out.append(f"--- {os.path.basename(path)} ---")
        with open(path, encoding="utf-8", errors="replace") as f:
            out.append(f.read())
sys.stdout.write("\n".join(out) + "\n")
