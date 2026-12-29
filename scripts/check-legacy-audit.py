#!/usr/bin/env python3

import json
from pathlib import Path
import subprocess
import sys


def main():
    root = Path(__file__).resolve().parents[1]
    audit = root / "docs/rust-port/audit"
    manifest = json.loads((audit / "manifest.json").read_text())
    revision = manifest["source_revision"]
    tracked = set(subprocess.check_output(
        ["git", "ls-tree", "-r", "--name-only", revision], cwd=root, text=True
    ).splitlines())
    required = {
        path for path in tracked
        if (path.startswith("src/") and Path(path).suffix in {".cpp", ".h", ".ui"})
        or (path.startswith("tests/") and Path(path).suffix in {".cpp", ".sh"})
    }
    records = {}
    errors = []
    for report in manifest["reports"]:
        for entry in json.loads((audit / report).read_text()):
            path = entry["path"]
            if path in records:
                errors.append(f"Duplicate audit entry: {path}")
            records[path] = entry
            if path not in tracked:
                errors.append(f"Not present in source revision: {path}")
            if entry["decision"] not in {"remove", "retain"}:
                errors.append(f"Invalid decision: {path}")
            if not entry.get("rationale"):
                errors.append(f"Missing rationale: {path}")
            if entry["decision"] == "remove" and entry["missing_features"]:
                errors.append(f"Removed file has outstanding features: {path}")
            expected = entry["decision"] == "retain"
            retained = root / entry.get("retained_path", path)
            if retained.exists() != expected:
                errors.append(f"Filesystem disagrees with decision: {path}")
            if entry.get("retained_path") and (root / path).exists():
                errors.append(f"Relocated legacy entry still active at old path: {path}")
            if expected and retained.exists():
                original = subprocess.check_output(["git", "show", f"{revision}:{path}"], cwd=root)
                if retained.read_bytes() != original and not entry.get("modified_for_reference_only"):
                    errors.append(f"Retained reference changed without explanation: {path}")
    errors.extend(f"Missing audit entry: {path}" for path in sorted(required - records.keys()))
    if errors:
        print("\n".join(errors), file=sys.stderr)
        return 1
    removed = sum(entry["decision"] == "remove" for entry in records.values())
    print(f"Audit complete: {len(required)} required source/test files; "
          f"{len(records)} total entries; {removed} removed; {len(records)-removed} retained.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
