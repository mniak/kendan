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
    bundle = target / "macos" / "Flameshot Rust.app"
    subprocess.run(["cargo", "build", "--release", "--locked", "-p", "flameshot-rs"],
                   cwd=workspace, check=True)
    executable_dir = bundle / "Contents" / "MacOS"
    executable_dir.mkdir(parents=True, exist_ok=True)
    executable = executable_dir / "flameshot-rs"
    shutil.copy2(target / "release" / "flameshot-rs", executable)
    package = next(p for p in metadata["packages"] if p["name"] == "flameshot-rs")
    with (bundle / "Contents" / "Info.plist").open("wb") as file:
        plistlib.dump({
            "CFBundleIdentifier": "dev.mniak.flameshot-rs",
            "CFBundleName": "Flameshot Rust",
            "CFBundleDisplayName": "Flameshot Rust",
            "CFBundleExecutable": "flameshot-rs",
            "CFBundlePackageType": "APPL",
            "CFBundleShortVersionString": package["version"],
            "CFBundleVersion": package["version"],
            "LSMinimumSystemVersion": "14.0",
            "NSHighResolutionCapable": True,
        }, file)
    identity = os.environ.get("FLAMESHOT_CODESIGN_IDENTITY", "-")
    subprocess.run(["codesign", "--force", "--sign", identity, str(bundle)], check=True)
    subprocess.run(["codesign", "--verify", "--strict", str(bundle)], check=True)
    print(f"Created {bundle}")
    print("This development bundle is not notarized. Rebuilds may require renewed permission.")
    print(f'Open the permission request: open -n "{bundle}" --args request-permission')
    print(f'Open the editor: open -n "{bundle}" --args gui')


if __name__ == "__main__":
    main()
