#!/usr/bin/env python3
"""Install, launch, render-check, and deep-link the .app.

Proves the simulator build installs and starts on an iPhone
simulator whose runtime meets the app's MinimumOSVersion,
renders its home screen (non-blank, settled screenshot),
writes its tab session through the Tauri IPC bridge, and
renders the watch route for an opentubex:// deep link in
the same process (screenshot gains the black 16:9 player
area, or the watch error state for the fake id; either way
the session file names the watch route). Screenshots,
the session file, and the simulator log land in
SMOKE_EVIDENCE_DIR (default rust/ci/smoke-evidence/ios) for
the workflow to upload. It is not a device build, signing,
IPA, or playback test: the watch id is fake and nothing
plays. APP_PATH overrides the search (used by the local
stub test).
"""

import json
import os
import plistlib
import re
import struct
import subprocess
import sys
import time
import zlib
from collections import Counter
from pathlib import Path

BUNDLE_ID = "org.opentubex.app"
MIN_OS = (17, 4)  # bundle.iOS.minimumSystemVersion in tauri.conf.json
VIDEO_ID = "opentubexsmoke0"
EVIDENCE = Path(os.environ.get("SMOKE_EVIDENCE_DIR",
                               "rust/ci/smoke-evidence/ios"))
# The workflow step timeout is 15 minutes; the per-call caps
# and poll budgets below sum to hours, so without an internal
# deadline a slow-but-not-hung run is killed by the step with
# a generic cancellation instead of failing here with the
# phase named. 13 minutes leaves the step headroom to report.
# SMOKE_DEADLINE_SECONDS overrides it for the local stub test.
try:
    DEADLINE_SECONDS = int(os.environ.get("SMOKE_DEADLINE_SECONDS", "780"))
except ValueError:
    DEADLINE_SECONDS = 780
_START = time.monotonic()


def remaining():
    return DEADLINE_SECONDS - (time.monotonic() - _START)


def capped(timeout, what):
    left = remaining()
    if left <= 0:
        sys.exit(f"smoke deadline ({DEADLINE_SECONDS}s) exceeded "
                 f"before {what}")
    return min(timeout, left)


def run(*args, timeout=120):
    timeout = capped(timeout, " ".join(args))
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


def run_captured(*args, timeout=120):
    """Run without exiting; return (returncode, stdout, stderr).

    For the two calls whose failure is not itself the gate
    (best-effort uninstall, log capture): a timeout there used
    to escape as a bare TimeoutExpired traceback and, for the
    log, lose the partial output. returncode is None when the
    command timed out or could not start.
    """
    timeout = capped(timeout, " ".join(args))
    print("+", " ".join(args), flush=True)
    try:
        out = subprocess.run(args, text=True, capture_output=True,
                             timeout=timeout)
        return out.returncode, out.stdout or "", out.stderr or ""
    except subprocess.TimeoutExpired as error:
        def text(value):
            return value.decode(errors="replace") \
                if isinstance(value, bytes) else (value or "")
        return None, text(error.stdout), text(error.stderr)
    except OSError as error:
        return None, "", str(error)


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
    # Tie-break inside the newest runtime instead of taking
    # whatever simctl listed last: an already-booted device
    # skips the boot wait, then name and udid make the pick
    # deterministic across runs on the same runner image.
    candidates.sort(key=lambda c: (c[0],
                                   c[1].get("state") == "Booted",
                                   c[1].get("name", ""),
                                   c[1].get("udid", "")))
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
    return info.get("CFBundleExecutable", "")


# Screenshot analysis without PIL (not on the macOS runner's
# python3): a small PNG decoder (8/16-bit, non-interlaced,
# which is what simctl writes) reporting sampled color
# diversity, non-dominant-color share, and near-black share,
# plus a changed-pixel share between two screenshots. The
# same floors as the Android smoke: a blank or launch-screen
# frame stays under them, the rendered app clears them, and
# the watch route adds the black player rectangle.
def read_png(path):
    # A truncated or corrupt capture raises ValueError with
    # the reason, never a struct/zlib/IndexError traceback:
    # shot() retries a transient truncation and otherwise
    # exits with this message. Lengths are checked before
    # every unpack/slice, and dimensions are capped so a
    # corrupt IHDR cannot ask for a giant allocation.
    data = Path(path).read_bytes()
    if data[:8] != b"\x89PNG\r\n\x1a\n":
        raise ValueError(f"not a PNG: {path}")
    pos, idat, plte, ihdr = 8, b"", None, None
    while pos < len(data):
        if pos + 8 > len(data):
            raise ValueError(f"truncated PNG chunk header: {path}")
        length = struct.unpack(">I", data[pos:pos + 4])[0]
        kind = data[pos + 4:pos + 8]
        if pos + 12 + length > len(data):
            raise ValueError(f"truncated PNG {kind!r} chunk: {path}")
        chunk = data[pos + 8:pos + 8 + length]
        pos += 12 + length
        if kind == b"IHDR":
            if length != 13:
                raise ValueError(f"bad PNG IHDR length {length}: {path}")
            ihdr = struct.unpack(">IIBBBBB", chunk)
        elif kind == b"PLTE":
            plte = chunk
        elif kind == b"IDAT":
            idat += chunk
        elif kind == b"IEND":
            break
    if ihdr is None:
        raise ValueError(f"PNG without IHDR: {path}")
    width, height, depth, ctype, _, _, interlace = ihdr
    if not (0 < width <= 8192 and 0 < height <= 8192):
        raise ValueError(f"implausible PNG size {width}x{height}: {path}")
    if interlace:
        raise ValueError("interlaced PNG not supported")
    if depth not in (8, 16):
        raise ValueError(f"unsupported PNG bit depth {depth}")
    if ctype not in (0, 2, 3, 4, 6):
        raise ValueError(f"unsupported PNG color type {ctype}")
    if ctype == 3 and not plte:
        raise ValueError(f"palette PNG without PLTE: {path}")
    if not idat:
        raise ValueError(f"PNG without IDAT: {path}")
    channels = {0: 1, 2: 3, 3: 1, 4: 2, 6: 4}[ctype]
    bpp = channels * (depth // 8)
    stride = width * bpp
    try:
        raw = zlib.decompress(idat)
    except zlib.error as error:
        raise ValueError(f"corrupt PNG image data: {path}: {error}")
    if len(raw) < height * (1 + stride):
        raise ValueError(f"truncated PNG image data: {path} "
                         f"({len(raw)} of {height * (1 + stride)} bytes)")
    rows, prev, off = [], bytearray(stride), 0
    for _ in range(height):
        filt = raw[off]
        line = bytearray(raw[off + 1:off + 1 + stride])
        off += 1 + stride
        if filt == 1:
            for i in range(bpp, stride):
                line[i] = (line[i] + line[i - bpp]) & 255
        elif filt == 2:
            line = bytearray((a + b) & 255 for a, b in zip(line, prev))
        elif filt == 3:
            for i in range(stride):
                left = line[i - bpp] if i >= bpp else 0
                line[i] = (line[i] + ((left + prev[i]) >> 1)) & 255
        elif filt == 4:
            for i in range(stride):
                a = line[i - bpp] if i >= bpp else 0
                b = prev[i]
                c = prev[i - bpp] if i >= bpp else 0
                p = a + b - c
                pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
                pred = a if pa <= pb and pa <= pc else (b if pb <= pc else c)
                line[i] = (line[i] + pred) & 255
        elif filt != 0:
            raise ValueError(f"bad PNG filter {filt}")
        rows.append(bytes(line))
        prev = line
    step = max(1, int((width * height / 200000) ** 0.5))
    sample = depth // 8
    pixels = []
    for y in range(0, height, step):
        row = rows[y]
        for x in range(0, width, step):
            i = x * bpp
            if ctype == 3:
                j = row[i] * 3
                if j + 2 >= len(plte):
                    raise ValueError(f"PNG palette index out of range: {path}")
                pixels.append((plte[j], plte[j + 1], plte[j + 2]))
            elif ctype in (0, 4):
                pixels.append((row[i], row[i], row[i]))
            else:
                pixels.append((row[i], row[i + sample],
                               row[i + 2 * sample]))
    return width, height, pixels

def metrics(path):
    width, height, pixels = read_png(path)
    colors = Counter((r >> 4, g >> 4, b >> 4) for r, g, b in pixels)
    dominant = colors.most_common(1)[0][1] / len(pixels)
    black = sum(1 for r, g, b in pixels
                if r < 16 and g < 16 and b < 16) / len(pixels)
    return width, height, len(colors), 1 - dominant, black


def changed_share(first_path, second_path):
    try:
        w1, h1, first = read_png(first_path)
        w2, h2, second = read_png(second_path)
    except ValueError as error:
        # Both frames were validated when captured (or are
        # sips copies of validated frames), so a decode
        # failure here is not a transient poll frame to
        # retry; fail with the reason, not a traceback, and
        # never invent a diff that could fake a route change.
        sys.exit(str(error))
    if (w1, h1) != (w2, h2) or len(first) != len(second):
        sys.exit("screenshot size changed between captures")
    return sum(1 for p, q in zip(first, second)
               if max(abs(p[0] - q[0]), abs(p[1] - q[1]),
                      abs(p[2] - q[2])) > 24) / len(first)


def note(line):
    print(line, flush=True)
    with (EVIDENCE / "metrics.txt").open("a") as f:
        f.write(line + "\n")


def analysis_copy(path, name):
    """Downscaled copy for the decoder, or the original.

    sips is built into macOS; if it fails, the full-size
    frame is analyzed instead of a stale copy.
    """
    small = EVIDENCE / name
    try:
        resized = subprocess.run(
            ["sips", "-Z", "480", str(path), "--out", str(small)],
            text=True, capture_output=True,
            timeout=max(1, min(60, remaining())))
    except (subprocess.TimeoutExpired, OSError):
        return path
    if resized.returncode == 0 and small.is_file() \
            and small.stat().st_size > 0:
        return small
    return path


def shot(udid, path):
    """Capture; return (colors, nonbg, black, analysis_path).

    The evidence file stays full-size; analysis runs on a
    downscaled copy so the pure-python decoder is not
    unfiltering a 3x Retina frame on every poll.
    """
    # A truncated capture (simctl still flushing, sips copy
    # cut short) is retried, not fatal to the whole smoke:
    # the polls calling this already tolerate a blank frame,
    # but a decoder traceback killed the run on one bad
    # frame. Three bad captures in a row fail with the
    # decoder's reason.
    last_error = None
    for attempt in range(3):
        run("xcrun", "simctl", "io", udid, "screenshot", str(path))
        if not path.is_file() or path.stat().st_size == 0:
            sys.exit(f"screenshot missing or empty: {path}")
        target = analysis_copy(path, ".analysis.png")
        try:
            width, height, colors, nonbg, black = metrics(target)
            break
        except ValueError as error:
            last_error = error
            print(f"screenshot decode failed ({error}); "
                  f"recapturing {attempt + 1}/3", flush=True)
            time.sleep(1)
    else:
        sys.exit("screenshot undecodable after 3 captures: "
                 f"{last_error}")
    note(f"screenshot {path}: {width} {height} {colors} "
         f"{nonbg:.4f} {black:.4f}")
    return colors, nonbg, black, target


def nonblank(colors, nonbg):
    return colors >= 8 and nonbg >= 0.01


_CONTAINER = {}


def session_contains(udid, needle):
    # Container path is fixed for the install; look it up
    # once instead of on every poll.
    if udid not in _CONTAINER:
        _CONTAINER[udid] = run(
            "xcrun", "simctl", "get_app_container",
            udid, BUNDLE_ID, "data").strip()
    container = _CONTAINER[udid]
    for found in Path(container).rglob("tab-session.json"):
        try:
            text = found.read_text(errors="replace")
        except OSError:
            # The app rewrites the session file while this
            # polls; one vanishing between rglob and read is
            # a miss for this poll, not a traceback that
            # kills the smoke.
            continue
        (EVIDENCE / "tab-session.json").write_text(text)
        if needle in text:
            return True
    return False


def wait_session(udid, needle, tries):
    """Poll the app container for the renderer's tab session.

    The renderer persists its tabs through the shell's
    tab_session_save IPC command into the app data dir, so
    this file is the bridge-ready proof a screenshot cannot
    give: it only exists once the WASM renderer mounted and
    its invoke reached the shell, and after the deep link
    it must name the watch route.
    """
    for _ in range(tries):
        capped(1, f"waiting for tab session {needle}")
        if session_contains(udid, needle):
            print(f"tab session contains {needle}")
            return
        time.sleep(2)
    sys.exit(f"tab session never contained {needle} "
             "(bridge or route dead)")


def main():
    EVIDENCE.mkdir(parents=True, exist_ok=True)
    (EVIDENCE / "metrics.txt").write_text("")
    app = find_app()
    if not app.is_dir():
        sys.exit(f"app bundle missing: {app}")
    executable = check_app_identity(app)
    udid = pick_device()
    run("xcrun", "simctl", "bootstatus", udid, "-b", timeout=420)
    # Remove any earlier install first, for the same stale-copy
    # reason as the identity check. simctl uninstall fails
    # when the app is absent; that is the expected fresh case,
    # and the install below is the real gate either way.
    rc, _, _ = run_captured("xcrun", "simctl", "uninstall",
                            udid, BUNDLE_ID, timeout=120)
    if rc is None:
        # Timed out or could not start: still best-effort,
        # the install below is the gate, but say so instead
        # of dying on an uncaught TimeoutExpired.
        print("uninstall timed out or failed to start; "
              "continuing to install", flush=True)
    run("xcrun", "simctl", "install", udid, str(app), timeout=180)
    listed = run("xcrun", "simctl", "listapps", udid)
    # Exact quoted key: a substring match would also pass on
    # another bundle id that merely contains this one.
    if not re.search(rf'"{re.escape(BUNDLE_ID)}"\s*=', listed):
        sys.exit("installed app not listed by simctl listapps")
    pid = launch_and_check_alive(udid)

    # First render, not just a live process: poll the screen
    # until it is non-blank, then until it settles (two
    # captures 3s apart differing in at most 0.15% of sampled
    # pixels, so the loading spinner and status-bar clock
    # pass but a feed still painting does not). The settled
    # frame is the baseline the deep-link change is measured
    # against; without settling, late home content could
    # fake that change. No render or no settle within the
    # budget fails hard, with the last frame kept as evidence.
    first = EVIDENCE / "01-first-render.png"
    baseline = EVIDENCE / "02-home-baseline.png"
    colors, nonbg, black, _ = shot(udid, first)
    for _ in range(30):
        if nonblank(colors, nonbg):
            break
        time.sleep(3)
        colors, nonbg, black, _ = shot(udid, first)
    else:
        sys.exit(f"home screen never rendered "
                 f"(colors={colors} nonbg={nonbg:.4f})")
    print(f"first render ok (colors={colors} nonbg={nonbg:.4f} "
          f"black={black:.4f})")
    baseline.write_bytes(first.read_bytes())
    baseline_black = black
    for _ in range(20):
        time.sleep(3)
        settle = EVIDENCE / ".settle.png"
        colors, nonbg, black, analysis = shot(udid, settle)
        diff = changed_share(
            analysis_copy(baseline, ".baseline-small.png"), analysis)
        note(f"settle diff {diff:.4f}")
        settle.replace(baseline)
        baseline_black = black
        if diff <= 0.0015:
            break
    else:
        sys.exit("home screen never settled; "
                 "deep-link diff would be meaningless")
    if not nonblank(colors, nonbg):
        sys.exit(f"settled home screen went blank "
                 f"(colors={colors} nonbg={nonbg:.4f})")
    wait_session(udid, '"tabs"', 15)

    # Deep-link delivery to a real route, not just the
    # Info.plist claim. opentubex://home would prove nothing:
    # the shell normalizer rejects internal routes, so the
    # app would stay on home either way. A YouTube watch URL
    # inside the scheme is the documented form; it must
    # navigate the running renderer to the watch route and
    # mount WatchShell, in the same process. Same pid
    # afterwards: a crash on the URL followed by a relaunch
    # would otherwise pass, since terminate succeeds on any
    # running process.
    run("xcrun", "simctl", "openurl", udid,
        f"opentubex://https://www.youtube.com/watch?v={VIDEO_ID}")
    if running_pid(udid, pid) != pid:
        sys.exit(f"app restarted or died on deep link (pid {pid})")

    # The watch route rendered: the frame must change
    # materially from the settled home baseline and gain the
    # black 16:9 player area (about a fifth of a phone
    # screen; the floors are well under that and well over
    # thumbnail noise).
    watch = EVIDENCE / "03-watch-deep-link.png"
    small_base = analysis_copy(baseline, ".baseline-small.png")
    for _ in range(15):
        time.sleep(2)
        colors, nonbg, black, analysis = shot(udid, watch)
        diff = changed_share(small_base, analysis)
        note(f"deep-link diff {diff:.4f} black {black:.4f} "
             f"(baseline {baseline_black:.4f})")
        # No color-diversity floor here: a flat watch screen
        # can have fewer colors than home, and diff plus
        # black area are the route evidence. The fake video
        # id can also error before the first screenshot, and
        # the watch error state renders no black player area
        # at all (26 Dec 2026 Android runs: diff 0.070, black
        # 0.0000 for the whole loop); then a material diff
        # plus the session file naming the watch route is
        # the same proof, not a weaker one.
        if nonbg >= 0.01 and diff >= 0.02 \
                and black >= 0.08 and black - baseline_black >= 0.04:
            break
        if nonbg >= 0.01 and diff >= 0.02 \
                and session_contains(udid, f"/watch/{VIDEO_ID}"):
            print("watch error state rendered "
                  "(no black player area)")
            break
    else:
        sys.exit("watch route never rendered after deep link")
    print(f"watch route rendered (diff={diff:.4f} black={black:.4f})")
    # The route reached the renderer and came back over IPC.
    wait_session(udid, f"/watch/{VIDEO_ID}", 15)

    # Give the player bridge module and Shaka a few seconds to
    # either load or fail, then re-check the frame and the
    # same process. simctl offers no UI-text dump, so unlike
    # Android the bridge failure text cannot be read back
    # here; the session file plus this frame and the log
    # below are the iOS gate, and the workflow summary says
    # so. No black floor here: the fake video id errors, and
    # the watch error state deliberately renders no dead
    # black player area, so black falls to zero within
    # seconds (26 Dec 2026 Android runs) while the route is
    # still shown. Route proof is the diff above plus the
    # session file still holding the watch route after the
    # wait; this only checks the frame did not go blank.
    time.sleep(5)
    colors, nonbg, black, _ = shot(udid, watch)
    if nonbg < 0.01:
        sys.exit(f"watch frame blank before bridge check "
                 f"(nonbg={nonbg:.4f} black={black:.4f})")
    wait_session(udid, f"/watch/{VIDEO_ID}", 5)
    if running_pid(udid, pid) != pid:
        sys.exit(f"app restarted or died after deep link (pid {pid})")

    # Simulator log evidence for this app process. Capture is
    # the gate here (a same-pid crash would already have
    # failed above); fatal-signature text is checked when
    # the log carries any.
    predicate = (f'process == "{executable}"' if executable
                 else 'eventMessage CONTAINS[c] "opentubex"')
    rc, log_out, log_err = run_captured(
        "xcrun", "simctl", "spawn", udid, "log", "show",
        "--last", "10m", "--style", "compact",
        "--predicate", predicate, timeout=120)
    # Partial output is evidence too: write it before
    # failing, instead of losing it to a TimeoutExpired
    # traceback.
    (EVIDENCE / "simulator-log.txt").write_text(log_out + log_err)
    if rc is None:
        sys.exit("simulator log capture timed out or failed "
                 "to start (partial log in evidence)")
    if rc != 0:
        sys.exit(f"simulator log capture failed ({rc})")
    if re.search(r"panicked at|Fatal signal", log_out):
        sys.exit("fatal signature in simulator log")
    print("simulator log captured, no fatal signature")

    for scratch in (".analysis.png", ".baseline-small.png",
                    ".settle.png"):
        (EVIDENCE / scratch).unlink(missing_ok=True)
    run("xcrun", "simctl", "terminate", udid, BUNDLE_ID)
    print("simulator install, first render, bridge session, "
          "and watch deep link ok")


if __name__ == "__main__":
    main()
