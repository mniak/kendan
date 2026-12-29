#!/usr/bin/env python3

import json
from pathlib import Path


def main():
    root = Path(__file__).resolve().parents[1]
    folder = root / "docs/rust-port/audit"
    manifest = json.loads((folder / "manifest.json").read_text())
    groups = [(name, json.loads((folder / name).read_text())) for name in manifest["reports"]]
    entries = [entry for _, group in groups for entry in group]
    removed = sum(entry["decision"] == "remove" for entry in entries)
    revision = manifest["source_revision"]
    lines = [
        "# Legacy C++ feature audit",
        "",
        f"Reference revision: `{revision}`. The comparison is against the Rust port at that revision.",
        "Rust source now lives at repository root (`crates/`, `scripts/`, `tests/`).",
        "Structured audit evidence preserves historical `flameshot-rs/` paths; table paths below are relocated for current navigation.",
        "",
        f"**{len(entries)} files audited: {len(entries)-removed} retained; {removed} removed.**",
        "",
        "Every tracked implementation/header/form under `src/` and every C++/shell test under",
        "`tests/` has an individual entry. Supporting build, CI and packaging records are",
        "included in the final section. Shared image assets, translations, licences and",
        "historical documentation are preserved; this is not a deletion sweep of all non-Rust data.",
        "",
        "## Reading the decisions",
        "",
        "- **Retain:** at least one behavior remains unimplemented, or the file documents an",
        "  outstanding platform/distribution capability. The missing-feature column identifies it.",
        "- **Remove:** implemented behavior is covered by cited Rust code, or the file is",
        "  dead/Qt-only glue with no remaining observable requirement. This does not assert",
        "  pixel-identical rendering, full platform coverage, or manual verification of native APIs.",
        "- Headers and implementation files are audited separately. Deleted dependencies are",
        "  deliberately not replaced with C++ stubs: the retained tree is a reference corpus.",
        "- Retained legacy CI/build/packaging definitions are not port entrypoints. Automatic",
        "  legacy CI jobs are disabled; Cargo and the Rust workflow are the active build path.",
        "",
        "## Main remaining feature groups",
        "",
        "| Feature group | Main retained sources |",
        "|---|---|",
        "| Existing-object selection, movement, resizing and layers | `src/tools/abstractpathtool.*`, `src/tools/abstracttwopointtool.*`, `src/widgets/capture/capturewidget.*`, `src/widgets/capture/capturetoolobjects.*`, `src/widgets/panel/utilitypanel.*` |",
        "| Filled rectangles, marker, inversion, pinning and full counter/arrow behavior | `src/tools/{rectangle,marker,invert,pin,circlecount,arrow}/` |",
        "| Rich text controls and font selection | `src/tools/text/` |",
        "| Persistent preferences, custom shortcuts, palette editor and naming patterns | `src/config/`, `src/utils/{confighandler,valuehandler,filenamehandler,strfparse}.*` |",
        "| CLI parity, queued export tasks, daemon, tray and global shortcuts | `src/main.cpp`, `src/cli/commandlineparser.*`, `src/core/`, `src/widgets/trayicon.*` |",
        "| Linux X11/Wayland, Windows, monitor picker and desktop notifications | `src/utils/{screengrabber,desktopinfo,monitorpreview,systemnotification}.*`, `src/widgets/capture/multimonitorcapturesession.*`, `src/windows-cli.cpp` |",
        "| Uploader, history, app launcher, update checks and localisation | `src/tools/{imgupload,launcher}/`, `src/widgets/{uploadhistory,updatenotificationwidget}.*`, `src/utils/{history,pathinfo}.*` |",
        "| Native distributions and install integration | `packaging/`, retained CMake recipes, `data/{dbus,desktopEntry,shell-completion,man}/`, `legacy-ci/` |",
        "",
        "## Recovering historical references",
        "",
        "Source citations in earlier design documents and transcribed Rust tests refer to the",
        "pinned revision, even if the path was removed from the working tree. Inspect without",
        "building or launching the original application:",
        "",
        "```sh",
        f"git show {revision}:src/utils/dprscaling.cpp",
        "python3 scripts/check-legacy-audit.py",
        "```",
        "",
        "The structured records in [docs/rust-port/audit/](docs/rust-port/audit/) are authoritative. The checker detects",
        "missing/duplicate source entries, deleted files with outstanding features, and",
        "filesystem decisions inconsistent with the report. This document is generated with",
        "`python3 scripts/render-legacy-audit.py` after review of those records.",
        "",
    ]

    def cell(value):
        return str(value).replace("|", "\\|").replace("\n", " ")

    for name, group in groups:
        lines.extend([f"## {name.removesuffix('.json').replace('-', ' ').title()}", ""])
        for decision, title in [("retain", "Remaining features by file"), ("remove", "Removed files and replacement evidence")]:
            lines.extend([f"### {title}", "", "| File | Missing behavior / removal rationale | Rust evidence |", "|---|---|---|"])
            for entry in sorted(group, key=lambda entry: entry["path"]):
                if entry["decision"] != decision:
                    continue
                path = entry["path"]
                url = f"https://github.com/mniak/flameshot/blob/{revision}/{path}"
                reason = "; ".join(entry["missing_features"]) if decision == "retain" else entry["rationale"]
                if not reason:
                    reason = entry["rationale"]
                if entry.get("retained_path"):
                    reason += f" Retained outside active CI at {entry['retained_path']}."
                evidence = "<br>".join(cell(item.replace("flameshot-rs/", "")) for item in entry["evidence"]) or "No equivalent yet"
                lines.append(f"| [`{path}`]({url}) | {cell(reason)} | {evidence} |")
            lines.append("")
    (root / "LEGACY-AUDIT.md").write_text("\n".join(lines))


if __name__ == "__main__":
    main()
