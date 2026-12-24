#!/usr/bin/env bash
# Install, launch, and deep-link the debug APK on the emulator
# the CI step booted. This proves the x86_64 debug build
# installs and starts on an emulator; it is not a device,
# release, or playback test. APK_PATH overrides the search
# (used by the local stub test).
set -euo pipefail

package=org.opentubex.app.dev
activity=org.opentubex.app.MainActivity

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

if ! start_out="$(adb_t 60 shell am start -W -n "$package/$activity")"; then
  echo "$start_out" >&2
  exit 1
fi
echo "$start_out"
grep -q '^Status: ok' <<<"$start_out"
launch_pid="$(wait_pid)"
echo "launched pid $launch_pid"

# Deep-link delivery, not just the manifest claim: the VIEW
# intent must resolve to this app and leave it running.
if ! link_out="$(adb_t 60 shell am start -W -a android.intent.action.VIEW \
  -d 'opentubex://home')"; then
  echo "$link_out" >&2
  exit 1
fi
echo "$link_out"
grep -q '^Status: ok' <<<"$link_out"
sleep 3
# Same pid, not just any pid: a crash on the deep link followed
# by a fresh process would otherwise pass as "still running".
link_pid="$(wait_pid)"
if [ "$link_pid" != "$launch_pid" ]; then
  echo "$package restarted on deep link (pid $launch_pid -> $link_pid)" >&2
  exit 1
fi
echo "still running after deep link, pid $link_pid"
if ! activities="$(adb_t 30 shell dumpsys activity activities)"; then
  echo "$activities" >&2
  exit 1
fi
grep -m 1 -E "topResumedActivity|ResumedActivity" <<<"$activities" \
  | grep -q "$package"
echo "emulator install, launch, and deep link ok"
