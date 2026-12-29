"""Write THIRD-PARTY.txt: the licence texts of every library built into the app."""
import json
import subprocess
from pathlib import Path

here = Path(__file__).parent
meta = json.loads(subprocess.run(["cargo", "metadata", "--format-version", "1", "--locked"], cwd=here,
                                 capture_output=True, encoding="utf-8", check=True).stdout)
parts = []
for package in sorted(meta["packages"], key=lambda p: (p["name"], p["version"])):
    if package["source"] is None:
        continue  # our own crates
    folder = Path(package["manifest_path"]).parent
    texts = [f.read_text(encoding="utf-8", errors="replace").strip()
             for f in sorted(folder.iterdir())
             if f.is_file() and f.name.upper().startswith(("LICENSE", "LICENCE", "COPYING", "NOTICE", "UNLICENSE"))]
    head = f"{package['name']} {package['version']} ({package['license']})\n{package.get('repository') or ''}"
    parts.append("\n\n".join([head, *texts]))
(here / "app" / "THIRD-PARTY.txt").write_text(("\n\n" + "-" * 70 + "\n\n").join(parts) + "\n", encoding="utf-8")
print(len(parts), "libraries")
