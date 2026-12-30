#!/usr/bin/env python3

import json
import os
from pathlib import Path
import plistlib
import shutil
import subprocess
import sys


def main():
    if sys.platform != "darwin":
        raise SystemExit("This bundle builder requires macOS.")
    workspace = Path(__file__).resolve().parents[1]
    metadata = json.loads(subprocess.check_output(
        ["cargo", "metadata", "--format-version", "1", "--no-deps", "--locked"],
        cwd=workspace,
    ))
    target = Path(metadata["target_directory"])
    bundle = target / "macos" / "Kendan.app"
    subprocess.run(["cargo", "build", "--release", "--locked", "-p", "kendan"],
                   cwd=workspace, check=True)
    executable_dir = bundle / "Contents" / "MacOS"
    executable_dir.mkdir(parents=True, exist_ok=True)
    resources_dir = bundle / "Contents" / "Resources"
    resources_dir.mkdir(parents=True, exist_ok=True)
    executable = executable_dir / "kendan"
    shutil.copy2(target / "release" / "kendan", executable)
    shutil.copy2(workspace / "data" / "img" / "kendan" / "Kendan.icns", resources_dir / "Kendan.icns")
    package = next(p for p in metadata["packages"] if p["name"] == "kendan")
    with (bundle / "Contents" / "Info.plist").open("wb") as file:
        plistlib.dump({
            "CFBundleIdentifier": "dev.mniak.kendan",
            "CFBundleName": "Kendan",
            "CFBundleDisplayName": "Kendan",
            "CFBundleExecutable": "kendan",
            "CFBundleIconFile": "Kendan.icns",
            "CFBundlePackageType": "APPL",
            "CFBundleShortVersionString": package["version"],
            "CFBundleVersion": package["version"],
            "LSMinimumSystemVersion": "14.0",
            "NSHighResolutionCapable": True,
            "NSInputMonitoringUsageDescription": "Kendan listens for Print Screen to start a screen capture without showing a menu-bar icon.",
        }, file)
    identity = os.environ.get("KENDAN_CODESIGN_IDENTITY", "-")
    subprocess.run(["codesign", "--force", "--sign", identity, str(bundle)], check=True)
    subprocess.run(["codesign", "--verify", "--strict", str(bundle)], check=True)
    applications = Path.home() / "Applications"
    applications.mkdir(parents=True, exist_ok=True)
    installed = applications / "Kendan.app"
    temporary = applications / ".Kendan.app.new"
    if temporary.exists():
        shutil.rmtree(temporary)
    shutil.copytree(bundle, temporary, symlinks=True)
    if installed.exists():
        shutil.rmtree(installed)
    temporary.rename(installed)
    print(f"Created {bundle}")
    print(f"Installed {installed}")
    print("This development bundle is not notarized. Rebuilds may require renewed permission.")
    print(f'Open the permission request: open -n "{bundle}" --args request-permission')
    print(f'Open the editor: open -n "{bundle}" --args gui')


if __name__ == "__main__":
    main()
