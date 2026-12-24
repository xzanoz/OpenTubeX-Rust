#!/usr/bin/env python3
"""Install, launch, and deep-link the unsigned simulator .app.

Proves the simulator build installs and starts on an iPhone
simulator whose runtime meets the app's MinimumOSVersion. It
is not a device build, signing, IPA, or playback test.
APP_PATH overrides the search (used by the local stub test).
"""

import json
import os
import plistlib
import re
import subprocess
import sys
import time
from pathlib import Path

BUNDLE_ID = "org.opentubex.app"
MIN_OS = (17, 4)  # bundle.iOS.minimumSystemVersion in tauri.conf.json


def run(*args, timeout=120):
    print("+", " ".join(args), flush=True)
    try:
        out = subprocess.run(args, check=True, text=True,
                             capture_output=True, timeout=timeout)
    except subprocess.CalledProcessError as error:
        # Captured output is the only diagnosis simctl gives;
        # a bare traceback would throw it away.
        print(error.stdout or "", end="")
        print(error.stderr or "", end="", file=sys.stderr)
        sys.exit(f"command failed ({error.returncode}): "
                 + " ".join(args))
    except subprocess.TimeoutExpired as error:
        print(error.stdout or "", end="")
        print(error.stderr or "", end="", file=sys.stderr)
        sys.exit(f"command timed out after {timeout}s: "
                 + " ".join(args))
    print(out.stdout, end="")
    return out.stdout


def find_app():
    override = os.environ.get("APP_PATH")
    if override:
        return Path(override)
    apps = sorted(Path("rust/shell/gen/apple/build").rglob("*.app"))
    apps = [a for a in apps if a.is_dir()]
    if not apps:
        sys.exit("no simulator .app found")
    # The verify step already asserted every .app; install
    # the first. More than one would share the bundle id.
    print(f"{len(apps)} .app bundle(s), installing {apps[0]}")
    return apps[0]


def pick_device():
    data = json.loads(run("xcrun", "simctl", "list", "devices",
                          "available", "--json"))
    candidates = []
    for runtime, group in data["devices"].items():
        match = re.search(r"\.iOS-(\d+)-(\d+)", runtime)
        if not match:
            continue
        version = (int(match.group(1)), int(match.group(2)))
        if version < MIN_OS:
            continue
        for device in group:
            # Older simctl JSON has no isAvailable and reports
            # availabilityError instead; defaulting that to
            # available would pick a device that cannot boot.
            # iPhone only: the phone layout is the gate that
            # matters, an iPad-only pass would hide it, and the
            # workflow summary states an iPhone simulator ran.
            # Preferring iPhone only within the newest runtime
            # still let a newer iPad-only runtime win over an
            # older iPhone.
            if device.get("isAvailable", True) \
                    and not device.get("availabilityError") \
                    and device["name"].startswith("iPhone"):
                candidates.append((version, device))
    if not candidates:
        sys.exit("no available iPhone simulator at or above "
                 f"{MIN_OS[0]}.{MIN_OS[1]}")
    candidates.sort(key=lambda c: c[0])
    version, device = candidates[-1]
    print(f"simulator: {device['name']} iOS {version[0]}.{version[1]} "
          f"({device['udid']})")
    return device["udid"]


def running_pid(udid, expected=None):
    # launchctl list rows are "PID Status Label"; the app row's
    # label carries the bundle id. No row, or a "-" pid, means
    # the app is not running. With an expected pid, only that
    # exact process counts: an extension or helper row whose
    # label also contains the bundle id must neither stand in
    # for the app nor shadow its row.
    out = run("xcrun", "simctl", "spawn", udid, "launchctl", "list")
    for line in out.splitlines():
        fields = line.split(None, 2)
        if len(fields) == 3 and BUNDLE_ID in fields[2] \
                and fields[0].isdigit() \
                and (expected is None or int(fields[0]) == expected):
            return int(fields[0])
    return None


def launch_and_check_alive(udid):
    out = run("xcrun", "simctl", "launch", udid, BUNDLE_ID)
    match = re.search(rf"{re.escape(BUNDLE_ID)}: (\d+)", out)
    if not match:
        sys.exit(f"launch did not report a pid: {out!r}")
    pid = int(match.group(1))
    time.sleep(5)
    # Same pid, not just any process: terminate alone would
    # also succeed on a fresh process after a crash, which is
    # the failure this check exists to catch.
    if running_pid(udid, pid) != pid:
        sys.exit(f"app did not stay running as pid {pid}")
    return pid


def check_app_identity(app):
    # The workflow verify step asserts every built .app, but
    # this script also runs standalone with APP_PATH: without
    # its own identity check, installing a different app on a
    # simulator that already holds org.opentubex.app would
    # launch the old copy and pass. DTPlatformName keeps a
    # device bundle from passing as the simulator build.
    plist = app / "Info.plist"
    if not plist.is_file():
        sys.exit(f"app bundle has no Info.plist: {app}")
    with plist.open("rb") as f:
        info = plistlib.load(f)
    if info.get("CFBundleIdentifier") != BUNDLE_ID:
        sys.exit(f"CFBundleIdentifier is not {BUNDLE_ID}: "
                 f"{info.get('CFBundleIdentifier')!r}")
    if info.get("DTPlatformName") != "iphonesimulator":
        sys.exit("DTPlatformName is not iphonesimulator: "
                 f"{info.get('DTPlatformName')!r}")
    # The deep-link check below only proves this process
    # stayed alive after openurl; if this bundle did not
    # claim the scheme, openurl could have been handled by
    # another installed app and still pass. Require the
    # exact scheme entry in this bundle, as the workflow
    # verify step does, so delivery is to this app.
    schemes = [s for t in info.get("CFBundleURLTypes", [])
               if isinstance(t, dict)
               for s in t.get("CFBundleURLSchemes", [])]
    if "opentubex" not in schemes:
        sys.exit("no exact opentubex CFBundleURLSchemes entry")


def main():
    app = find_app()
    if not app.is_dir():
        sys.exit(f"app bundle missing: {app}")
    check_app_identity(app)
    udid = pick_device()
    run("xcrun", "simctl", "bootstatus", udid, "-b", timeout=420)
    # Remove any earlier install first, for the same stale-copy
    # reason as the identity check. simctl uninstall fails
    # when the app is absent; that is the expected fresh case,
    # and the install below is the real gate either way.
    print("+ xcrun simctl uninstall", udid, BUNDLE_ID, flush=True)
    subprocess.run(["xcrun", "simctl", "uninstall", udid, BUNDLE_ID],
                   text=True, capture_output=True, timeout=120)
    run("xcrun", "simctl", "install", udid, str(app), timeout=180)
    listed = run("xcrun", "simctl", "listapps", udid)
    # Exact quoted key: a substring match would also pass on
    # another bundle id that merely contains this one.
    if not re.search(rf'"{re.escape(BUNDLE_ID)}"\s*=', listed):
        sys.exit("installed app not listed by simctl listapps")
    pid = launch_and_check_alive(udid)
    # Deep-link delivery to the running app, not just the
    # Info.plist claim. Same pid afterwards: a crash on the
    # URL followed by a relaunch would otherwise pass, since
    # terminate succeeds on any running process.
    run("xcrun", "simctl", "openurl", udid, "opentubex://home")
    time.sleep(3)
    if running_pid(udid, pid) != pid:
        sys.exit(f"app restarted or died on deep link (pid {pid})")
    run("xcrun", "simctl", "terminate", udid, BUNDLE_ID)
    print("simulator install, launch, and deep link ok")


if __name__ == "__main__":
    main()
