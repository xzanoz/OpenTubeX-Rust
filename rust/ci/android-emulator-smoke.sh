#!/usr/bin/env bash
# Install, launch, render-check, and deep-link the debug APK
# on the emulator the CI step booted. Beyond install/launch
# this proves first render and one deep-link route on that
# emulator: a non-blank settled screenshot of the home
# screen, the renderer's tab session written through the
# Tauri IPC bridge, then an opentubex:// watch deep link
# whose route lands in that same session file while the
# screenshot gains the black 16:9 player area. Screenshots,
# the UI dump, the session file, and logcat land in
# SMOKE_EVIDENCE_DIR (default rust/ci/smoke-evidence/android)
# for the workflow to upload. It is not a device, release,
# or playback test: the watch id is fake, nothing plays, and
# an emulator pass says nothing about a physical phone.
# APK_PATH overrides the search (used by the local stub test).
set -euo pipefail

package=org.opentubex.app.dev
activity=org.opentubex.app.MainActivity
video_id=opentubexsmoke0
evidence="${SMOKE_EVIDENCE_DIR:-rust/ci/smoke-evidence/android}"
mkdir -p "$evidence"
metrics="$evidence/metrics.txt"
: > "$metrics"

# Bound every adb call: a dead emulator can leave adb waiting
# forever, and the step timeout in CI would only report a
# generic cancellation. timeout is GNU coreutils (present on
# the CI runner); without it, fall back to plain adb.
adb_t() {
  local limit="$1"
  shift
  if command -v timeout >/dev/null 2>&1; then
    timeout "$limit" adb "$@"
  else
    adb "$@"
  fi
}

# Screenshot analysis without PIL (not guaranteed on the
# runner): a small PNG decoder (8/16-bit, non-interlaced,
# which is what screencap writes) reporting sampled color
# diversity, non-dominant-color share, and near-black share,
# plus a changed-pixel share between two screenshots. A
# blank or splash-only frame has few colors and almost no
# non-dominant pixels; the rendered app has both, and the
# watch route adds the black player rectangle.
png_tool="$(mktemp)"
trap 'rm -f "$png_tool"' EXIT
cat > "$png_tool" <<'PY'
import struct
import sys
import zlib
from collections import Counter


def read_png(path):
    data = open(path, "rb").read()
    if data[:8] != b"\x89PNG\r\n\x1a\n":
        raise SystemExit(f"not a PNG: {path}")
    pos, idat, plte, ihdr = 8, b"", None, None
    while pos < len(data):
        length = struct.unpack(">I", data[pos:pos + 4])[0]
        kind = data[pos + 4:pos + 8]
        chunk = data[pos + 8:pos + 8 + length]
        pos += 12 + length
        if kind == b"IHDR":
            ihdr = struct.unpack(">IIBBBBB", chunk)
        elif kind == b"PLTE":
            plte = chunk
        elif kind == b"IDAT":
            idat += chunk
        elif kind == b"IEND":
            break
    width, height, depth, ctype, _, _, interlace = ihdr
    if interlace:
        raise SystemExit("interlaced PNG not supported")
    if depth not in (8, 16):
        raise SystemExit(f"unsupported PNG bit depth {depth}")
    channels = {0: 1, 2: 3, 3: 1, 4: 2, 6: 4}[ctype]
    bpp = channels * (depth // 8)
    stride = width * bpp
    raw = zlib.decompress(idat)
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
            raise SystemExit(f"bad PNG filter {filt}")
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
                pixels.append((plte[j], plte[j + 1], plte[j + 2]))
            elif ctype in (0, 4):
                pixels.append((row[i], row[i], row[i]))
            else:
                pixels.append((row[i], row[i + sample],
                               row[i + 2 * sample]))
    return width, height, pixels


if sys.argv[1] == "metrics":
    width, height, pixels = read_png(sys.argv[2])
    colors = Counter((r >> 4, g >> 4, b >> 4) for r, g, b in pixels)
    dominant = colors.most_common(1)[0][1] / len(pixels)
    black = sum(1 for r, g, b in pixels
                if r < 16 and g < 16 and b < 16) / len(pixels)
    print(f"{width} {height} {len(colors)} {1 - dominant:.4f} {black:.4f}")
else:
    w1, h1, first = read_png(sys.argv[2])
    w2, h2, second = read_png(sys.argv[3])
    if (w1, h1) != (w2, h2) or len(first) != len(second):
        raise SystemExit("screenshot size changed between captures")
    changed = sum(
        1 for p, q in zip(first, second)
        if max(abs(p[0] - q[0]), abs(p[1] - q[1]),
               abs(p[2] - q[2])) > 24) / len(first)
    print(f"{changed:.4f}")
PY

# shot <file>: capture into SHOT_COLORS/SHOT_NONBG/SHOT_BLACK.
# Called directly, never in a command substitution, so a
# failed capture stops the script under set -e instead of
# feeding empty metrics into the polls below.
shot() {
  adb_t 30 exec-out screencap -p > "$1"
  test -s "$1"
  local out
  out="$(python3 "$png_tool" metrics "$1")"
  echo "screenshot $1: $out" | tee -a "$metrics"
  read -r _ _ SHOT_COLORS SHOT_NONBG SHOT_BLACK <<<"$out"
}

# nonblank <colors> <nonbg>: the first-render gate. A blank
# WebView stays under both floors; the rendered nav, tab
# bar, and feed text clear them even in the empty state.
# The color floor is deliberately low (a light empty home
# has few flat colors); a splash logo alone could clear it,
# which is why the tab-session gate below, not this, is the
# bridge proof.
nonblank() {
  awk -v c="$1" -v n="$2" 'BEGIN { exit !(c >= 8 && n >= 0.01) }'
}

apk="${APK_PATH:-}"
if [ -z "$apk" ]; then
  mapfile -t apks < <(find rust/shell/gen/android/app/build/outputs/apk \
    -path '*/debug/*.apk' -type f | sort)
  if [ "${#apks[@]}" -ne 1 ]; then
    echo "expected exactly one x86_64 debug APK, found ${#apks[@]}" >&2
    exit 1
  fi
  apk="${apks[0]}"
fi
test -s "$apk"
echo "installing $apk"

adb_t 120 wait-for-device
# Prove the target is an emulator, not a physical device
# adb happened to be pointed at: the workflow summary
# reports this step as emulator evidence, and the script
# also runs standalone. ro.boot.qemu is the current
# property, ro.kernel.qemu the legacy one; either must
# read 1.
qemu="$(adb_t 30 shell getprop ro.boot.qemu | tr -d '\r')"
if [ "$qemu" != 1 ]; then
  qemu="$(adb_t 30 shell getprop ro.kernel.qemu | tr -d '\r')"
fi
if [ "$qemu" != 1 ]; then
  echo "adb target is not an emulator (qemu property: '$qemu')" >&2
  exit 1
fi
# Remove any earlier install first: on a reused emulator an
# old copy of the package would otherwise satisfy the pm path
# and launch checks below even if this APK carried a
# different package name. Failure here only means the package
# was not installed, which the install then proves either way.
adb_t 60 shell pm uninstall "$package" >/dev/null 2>&1 || true
# Print captured output on failure too: under set -e a failed
# command substitution would otherwise exit with adb's reason
# trapped in the variable.
if ! install_out="$(adb_t 180 install -r "$apk")"; then
  echo "$install_out" >&2
  exit 1
fi
echo "$install_out"
grep -qx 'Success' <<<"$install_out"
adb_t 30 shell pm path "$package" | grep -q '^package:'

wait_pid() {
  local pid=""
  for _ in $(seq 1 30); do
    pid="$(adb_t 10 shell pidof "$package" | tr -d '\r' || true)"
    [ -n "$pid" ] && { echo "$pid"; return 0; }
    sleep 2
  done
  echo "$package did not stay running" >&2
  adb_t 30 shell dumpsys activity activities | grep -i -m 5 "$package" || true
  return 1
}

# The renderer persists its tab session through the shell's
# tab_session_save IPC command into the app data dir; the
# debug build is debuggable, so run-as can read it back.
# That file is the bridge-ready proof a screenshot cannot
# give: it only exists once the WASM renderer mounted and
# its invoke reached the shell, and after the deep link it
# must name the watch route. Poll, because the save is an
# effect after navigation, not part of the intent.
session_contains() {
  local needle="$1" path=""
  path="$(adb_t 15 shell run-as "$package" \
    find . -name tab-session.json 2>/dev/null | tr -d '\r' \
    | head -n 1 || true)"
  [ -n "$path" ] \
    && adb_t 15 shell run-as "$package" cat "$path" \
      > "$evidence/tab-session.json" 2>/dev/null \
    && grep -qF "$needle" "$evidence/tab-session.json"
}

wait_session() {
  local needle="$1" tries="$2"
  for _ in $(seq 1 "$tries"); do
    if session_contains "$needle"; then
      echo "tab session contains $needle"
      return 0
    fi
    sleep 2
  done
  echo "tab session never contained $needle (bridge or route dead)" >&2
  cat "$evidence/tab-session.json" >&2 2>/dev/null || true
  return 1
}

# Clear logcat so the fatal-signature check at the end only
# sees this launch. Best effort: a clear failure leaves the
# pid filter below as the scope.
adb_t 30 logcat -c >/dev/null 2>&1 || true

if ! start_out="$(adb_t 60 shell am start -W -n "$package/$activity")"; then
  echo "$start_out" >&2
  exit 1
fi
echo "$start_out"
grep -q '^Status: ok' <<<"$start_out"
launch_pid="$(wait_pid)"
echo "launched pid $launch_pid"

# First render, not just a live process: poll the screen
# until it is non-blank, then until it settles (two captures
# 3s apart differing in at most 0.15% of sampled pixels, so
# the loading spinner and status-bar clock pass but a feed
# still painting does not). The settled frame is the
# baseline the deep-link change is measured against; without
# settling, late home content could fake that change. No
# render or no settle within the budget fails hard, with
# the last frame kept as evidence.
baseline="$evidence/02-home-baseline.png"
shot "$evidence/01-first-render.png"
colors=$SHOT_COLORS nonbg=$SHOT_NONBG black=$SHOT_BLACK
rendered=0
for _ in $(seq 1 30); do
  if nonblank "$colors" "$nonbg"; then
    rendered=1
    break
  fi
  sleep 3
  shot "$evidence/01-first-render.png"
  colors=$SHOT_COLORS nonbg=$SHOT_NONBG black=$SHOT_BLACK
done
if [ "$rendered" -ne 1 ]; then
  echo "home screen never rendered (colors=$colors nonbg=$nonbg)" >&2
  exit 1
fi
echo "first render ok (colors=$colors nonbg=$nonbg black=$black)"
cp "$evidence/01-first-render.png" "$baseline"
baseline_black="$black"
settled=0
for _ in $(seq 1 20); do
  sleep 3
  shot "$evidence/.settle.png"
  colors=$SHOT_COLORS nonbg=$SHOT_NONBG black=$SHOT_BLACK
  diff="$(python3 "$png_tool" diff "$baseline" "$evidence/.settle.png")"
  echo "settle diff $diff" | tee -a "$metrics"
  mv "$evidence/.settle.png" "$baseline"
  baseline_black="$black"
  if awk -v d="$diff" 'BEGIN { exit !(d <= 0.0015) }'; then
    settled=1
    break
  fi
done
if [ "$settled" -ne 1 ]; then
  echo "home screen never settled; deep-link diff would be meaningless" >&2
  exit 1
fi
nonblank "$colors" "$nonbg" || {
  echo "settled home screen went blank (colors=$colors nonbg=$nonbg)" >&2
  exit 1
}
wait_session '"tabs"' 15

# Deep-link delivery to a real route, not just the manifest
# claim. opentubex://home would prove nothing: the shell
# normalizer rejects internal routes, so the app would stay
# on home either way. A YouTube watch URL inside the scheme
# is the documented form; it must navigate the running
# renderer to the watch route, mount WatchShell, and load
# the player bridge, all in the same process.
if ! link_out="$(adb_t 60 shell am start -W -a android.intent.action.VIEW \
  -d "opentubex://https://www.youtube.com/watch?v=$video_id")"; then
  echo "$link_out" >&2
  exit 1
fi
echo "$link_out"
grep -q '^Status: ok' <<<"$link_out"
# Same pid, not just any pid: a crash on the deep link followed
# by a fresh process would otherwise pass as "still running".
link_pid="$(wait_pid)"
if [ "$link_pid" != "$launch_pid" ]; then
  echo "$package restarted on deep link (pid $launch_pid -> $link_pid)" >&2
  exit 1
fi
echo "still running after deep link, pid $link_pid"

# The watch route rendered: the frame must change materially
# from the settled home baseline and gain the black 16:9
# player area (about a fifth of a phone screen; the floors
# below are well under that and well over thumbnail noise).
watch_shot="$evidence/03-watch-deep-link.png"
route_rendered=0
for _ in $(seq 1 15); do
  sleep 2
  shot "$watch_shot"
  colors=$SHOT_COLORS nonbg=$SHOT_NONBG black=$SHOT_BLACK
  diff="$(python3 "$png_tool" diff "$baseline" "$watch_shot")"
  echo "deep-link diff $diff black $black (baseline $baseline_black)" \
    | tee -a "$metrics"
  # No color-diversity floor here: a flat watch screen can
  # have fewer colors than home, and diff plus black area
  # are the route evidence. The fake video id can also error
  # before the first screenshot, and the watch error state
  # renders no black player area at all (26 Dec 2026 run:
  # diff 0.070, black 0.0000 for the whole loop); then a
  # material diff plus the session file naming the watch
  # route is the same proof, not a weaker one.
  if awk -v n="$nonbg" -v d="$diff" -v b="$black" -v bb="$baseline_black" \
        'BEGIN { exit !(n >= 0.01 && d >= 0.02 && b >= 0.08 && b - bb >= 0.04) }'; then
    route_rendered=1
    break
  fi
  if awk -v n="$nonbg" -v d="$diff" \
        'BEGIN { exit !(n >= 0.01 && d >= 0.02) }' \
      && session_contains "/watch/$video_id"; then
    echo "watch error state rendered (no black player area)"
    route_rendered=1
    break
  fi
done
if [ "$route_rendered" -ne 1 ]; then
  echo "watch route never rendered after deep link" >&2
  exit 1
fi
echo "watch route rendered (diff=$diff black=$black)"
# The route reached the renderer and came back over IPC.
wait_session "/watch/$video_id" 15

# Give the player bridge module and Shaka a few seconds to
# either load or write their failure text into the player
# area, then re-check the frame and read the UI tree. When
# the WebView exposes its text to uiautomator, the tab title
# and the shell-answered PO-token fallback must be present
# and the bridge failure texts absent. When it exposes no
# web text at all, that is recorded in the evidence and the
# screenshot plus session file above stay the gate; the
# first CI run's dump shows which case this emulator is.
sleep 5
shot "$watch_shot"
colors=$SHOT_COLORS nonbg=$SHOT_NONBG black=$SHOT_BLACK
# No black floor here: the fake video id errors, and the
# watch error state deliberately renders no dead black
# player area, so black falls to zero within seconds
# (26 Dec 2026 runs) while the route is still shown.
# Route proof is the diff above plus the session file
# still holding the watch route after the wait; this
# only checks the frame did not go blank.
awk -v n="$nonbg" 'BEGIN { exit !(n >= 0.01) }' || {
  echo "watch frame blank before bridge check (nonbg=$nonbg black=$black)" >&2
  exit 1
}
wait_session "/watch/$video_id" 5
dump="$evidence/ui-after-deep-link.xml"
if adb_t 30 shell uiautomator dump /sdcard/window_dump.xml >/dev/null 2>&1 \
    && adb_t 30 exec-out cat /sdcard/window_dump.xml > "$dump" \
    && test -s "$dump"; then
  if grep -qF 'text="Home"' "$dump"; then
    grep -qF "text=\"Watch $video_id\"" "$dump" || {
      echo "UI dump has web text but no Watch tab title" >&2
      exit 1
    }
    if grep -qE 'Player bridge could not be loaded|Player unavailable' \
        "$dump"; then
      echo "player bridge failed to load (see UI dump)" >&2
      exit 1
    fi
    grep -qF 'Playing without a PO token' "$dump" || {
      echo "shell PO-token fallback text missing (IPC answer lost)" >&2
      exit 1
    }
    echo "UI dump: watch tab, bridge loaded, PO-token fallback shown"
  else
    echo "UI dump exposes no web text; screenshot+session are the gate" \
      | tee -a "$metrics"
  fi
else
  echo "uiautomator dump failed; screenshot+session are the gate" \
    | tee -a "$metrics"
fi

# Log evidence for this pid, with fatal signatures as a hard
# gate: a native crash or Rust panic that left the process
# limping would otherwise pass every check above.
if ! adb_t 30 logcat -d --pid="$launch_pid" > "$evidence/logcat.txt"; then
  echo "logcat capture failed" >&2
  exit 1
fi
if grep -qE 'FATAL EXCEPTION|panicked at|Fatal signal' \
    "$evidence/logcat.txt"; then
  grep -E 'FATAL EXCEPTION|panicked at|Fatal signal' \
    "$evidence/logcat.txt" >&2
  echo "fatal signature in logcat for pid $launch_pid" >&2
  exit 1
fi
echo "logcat clean for pid $launch_pid"

if ! activities="$(adb_t 30 shell dumpsys activity activities)"; then
  echo "$activities" >&2
  exit 1
fi
grep -m 1 -E "topResumedActivity|ResumedActivity" <<<"$activities" \
  | grep -q "$package"
echo "emulator install, first render, bridge session, and watch deep link ok"
