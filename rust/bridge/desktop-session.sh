#!/bin/sh
# One-command packaged-desktop mint + SABR session (see README.md,
# "Packaged desktop session"). Builds the web dist, builds the Tauri
# shell, launches it on a fresh anonymous profile, and records logs.
# The human parts (press play, watch >= 60 s, read the SABR status
# line / console) are printed as a checklist before launch; this
# script never claims the session passed. No account is used: do not
# sign in during the session.
#
# Usage: desktop-session.sh [--debug-devtools] [--build-only]
#                           [--log-dir DIR] [VIDEO_ID]
#        desktop-session.sh --dry-run [VIDEO_ID]
# VIDEO_ID defaults to a public video longer than 60 s already used
# in this repo's tests. --debug-devtools builds the debug binary
# instead of the release one so the shell's devtools menu works and
# desktop-session-console.js can record exact sabr:* events; that
# run is event evidence, not packaged-release evidence.
set -eu

video_id=aqz-KE-bpKQ
mode=release
build_only=0
dry_run=0
log_dir=
while [ $# -gt 0 ]; do
  case $1 in
    --debug-devtools) mode=debug ;;
    --build-only) build_only=1 ;;
    --dry-run) dry_run=1 ;;
    --log-dir) shift; log_dir=${1:?--log-dir needs a directory} ;;
    --help|-h)
      sed -n '2,17p' "$0" | sed 's/^# \{0,1\}//'
      exit 0 ;;
    -*) echo "unknown option: $1" >&2; exit 2 ;;
    *) video_id=$1 ;;
  esac
  shift
done
case $video_id in
  *[!A-Za-z0-9_-]*|'') echo "bad video id: $video_id" >&2; exit 2 ;;
esac
[ ${#video_id} -eq 11 ] || { echo "video id must be 11 chars: $video_id" >&2; exit 2; }

bridge_dir=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
repo=$(CDPATH= cd -- "$bridge_dir/../.." && pwd)
web=$repo/rust/crates/opentubex-web
shell=$repo/rust/shell
command -v cargo >/dev/null 2>&1 || PATH="$HOME/.cargo/bin:$PATH"
export PATH

if [ "$mode" = debug ]; then profile=debug; else profile=release; fi
bin=$shell/target/$profile/opentubex-shell
[ -f "$bin.exe" ] && bin=$bin.exe

plan() {
  echo "video:      $video_id (anonymous, no sign-in)"
  echo "mode:       $mode"
  echo "dist:       (cd $web && ./build-dist.sh && ./build-dist.sh --verify)"
  if command -v cargo-tauri >/dev/null 2>&1 || cargo tauri --version >/dev/null 2>&1; then
    if [ "$mode" = debug ]; then
      echo "shell:      (cd $shell && cargo tauri build --debug --no-bundle)"
    else
      echo "shell:      (cd $shell && cargo tauri build --no-bundle)"
    fi
  elif [ "$mode" = debug ]; then
    echo "shell:      cargo build --manifest-path $shell/Cargo.toml (no tauri CLI: plain cargo binary, no installer bundle)"
  else
    echo "shell:      cargo build --release --manifest-path $shell/Cargo.toml (no tauri CLI: plain cargo binary, no installer bundle)"
  fi
  echo "binary:     $bin"
  echo "launch:     fresh XDG profile under the log dir (Linux); Watch via #/watch/$video_id"
  echo "record:     build.log, app.log, signals.txt, summary.txt, console.js (paste-ready)"
  echo "verdict:    manual-pending until a human records the checklist; never auto-passed"
}
if [ "$dry_run" = 1 ]; then plan; exit 0; fi

[ -n "$log_dir" ] || log_dir=${TMPDIR:-/tmp}/opentubex-desktop-session-$(date +%Y%m%d-%H%M%S)
mkdir -p "$log_dir/profile"
# Paste-ready console snippet with this run's video id filled in.
sed "s/__VIDEO_ID__/$video_id/g" "$bridge_dir/desktop-session-console.js" \
  > "$log_dir/console.js"
{
  echo "date: $(date -Is 2>/dev/null || date)"
  echo "repo HEAD: $(git -C "$repo" rev-parse --short HEAD 2>/dev/null || echo unknown)"
  plan
} | tee "$log_dir/summary.txt"

echo "== build dist =="
(cd "$web" && ./build-dist.sh && ./build-dist.sh --verify) \
  > "$log_dir/build.log" 2>&1 || {
    tail -n 30 "$log_dir/build.log" >&2
    echo "dist build FAILED; full log: $log_dir/build.log" >&2; exit 1; }

echo "== build shell ($mode) =="
if command -v cargo-tauri >/dev/null 2>&1 || cargo tauri --version >/dev/null 2>&1; then
  if [ "$mode" = debug ]; then
    (cd "$shell" && cargo tauri build --debug --no-bundle) >> "$log_dir/build.log" 2>&1
  else
    (cd "$shell" && cargo tauri build --no-bundle) >> "$log_dir/build.log" 2>&1
  fi
elif [ "$mode" = debug ]; then
  cargo build --manifest-path "$shell/Cargo.toml" >> "$log_dir/build.log" 2>&1
else
  cargo build --release --manifest-path "$shell/Cargo.toml" >> "$log_dir/build.log" 2>&1
fi || {
  tail -n 30 "$log_dir/build.log" >&2
  echo "shell build FAILED; full log: $log_dir/build.log" >&2; exit 1; }
[ -x "$bin" ] || { echo "binary missing after build: $bin" >&2; exit 1; }
echo "built: $bin" | tee -a "$log_dir/summary.txt"
[ "$build_only" = 1 ] && { echo "build-only: not launched. Logs: $log_dir"; exit 0; }

cat <<EOF

== checklist (human, in order) ==
1. The app opens on a fresh anonymous profile. Do NOT sign in.
2. Open the Watch page for $video_id (search it, or in debug mode
   paste $log_dir/console.js into devtools first; it navigates to
   #/watch/$video_id itself). Opening Watch is what triggers the
   PO-token mint; there is no mint button to press.
3. Mint result: watch the SABR status line in the player controls.
   "Minting PO token" then attestation accepted/pending = mint
   answered; attestation failed / mint retries exhausted = mint
   failed. Write down which, with the time. In debug mode the
   console snippet records the same transitions as JSON.
4. CORS: any console line naming CORS / a blocked cross-origin
   request (BotGuard, bgutils import, att/get) is copied verbatim
   into $log_dir/cors.txt. No such line seen is recorded as
   "none seen", not as proof CORS passed everywhere: the mint runs
   in a hidden isolated window whose console is not visible.
5. Press play and let it play at least 60 seconds without seeking.
   Note every SABR status change (pending = STREAM_PROTECTION_
   STATUS 2, required = 3, accepted = 1, media withheld, error)
   with times; debug mode records sabr:attestation-* / sabr:error
   events and streamProtectionStatus exactly.
6. Screenshot the player with the status line visible, save the
   console JSON (debug) as $log_dir/console.json, then close the
   app. This script then greps the app log into signals.txt.
EOF

echo "== launch (close the app to finish) =="
set +e
XDG_DATA_HOME=$log_dir/profile/data \
XDG_CONFIG_HOME=$log_dir/profile/config \
XDG_CACHE_HOME=$log_dir/profile/cache \
  "$bin" 2>&1 | tee "$log_dir/app.log"
app_status=$?
set -e
grep -iE 'cors|mint|sabr|attestation|po-token|botguard|error' \
  "$log_dir/app.log" > "$log_dir/signals.txt" || true
{
  echo "app exit: $app_status"
  echo "signals: $(wc -l < "$log_dir/signals.txt" | tr -d ' ') matching log lines in signals.txt (empty proves nothing either way)"
  echo "verdict: manual-pending; record mint result, CORS lines, >=60s playback and status changes from the checklist before calling this proven"
} | tee -a "$log_dir/summary.txt"
echo "logs: $log_dir"
