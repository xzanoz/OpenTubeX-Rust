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
#        desktop-session.sh --external [--debug-devtools] [--dry-run]
# --external runs the P0-5 external/Twitch render session instead
# of the Watch session: same build and fresh anonymous profile,
# but the checklist and console snippet walk the eight external
# platforms (landing + home/Twitch page, then one played card per
# platform). No VIDEO_ID, and still no sign-in anywhere.
# VIDEO_ID defaults to a public video longer than 60 s already used
# in this repo's tests. --debug-devtools builds the debug binary
# instead of the release one so the shell's devtools menu works and
# desktop-session-console.js can record exact sabr:* events; that
# run is event evidence, not packaged-release evidence.
set -eu

video_id=aqz-KE-bpKQ
video_id_set=0
external=0
# PLATFORM_METADATA order (find_platform_by_host.rs); the console
# snippet carries the same list and its test fails on drift.
external_platforms='twitch soundcloud odysee rumble dailymotion bilibili mediaccc peertube'
mode=release
build_only=0
dry_run=0
log_dir=
while [ $# -gt 0 ]; do
  case $1 in
    --debug-devtools) mode=debug ;;
    --build-only) build_only=1 ;;
    --dry-run) dry_run=1 ;;
    --external) external=1 ;;
    --log-dir)
      [ $# -ge 2 ] || { echo "--log-dir needs a directory" >&2; exit 2; }
      shift; log_dir=$1 ;;
    --help|-h)
      sed -n '2,23p' "$0" | sed 's/^# \{0,1\}//'
      exit 0 ;;
    -*) echo "unknown option: $1" >&2; exit 2 ;;
    *)
      [ "$video_id_set" = 0 ] || {
        echo "unexpected argument: $1" >&2; exit 2; }
      video_id=$1; video_id_set=1 ;;
  esac
  shift
done
if [ "$external" = 1 ] && [ "$video_id_set" = 1 ]; then
  echo "--external takes no VIDEO_ID" >&2; exit 2
fi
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
  if [ "$external" = 1 ]; then
    echo "session:    external/Twitch render (anonymous, no sign-in)"
    for platform in $external_platforms; do
      if [ "$platform" = twitch ]; then
        echo "route:      $platform #/platform/twitch then #/twitch"
      else
        echo "route:      $platform #/platform/$platform then #/external-home?platform=$platform"
      fi
    done
  else
    echo "video:      $video_id (anonymous, no sign-in)"
  fi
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
  if [ "$external" = 1 ]; then
    echo "launch:     fresh profile under the log dir (XDG + HOME + APPDATA); Platform lain menu, then the routes above"
    echo "record:     build.log, app.log, signals.txt, summary.txt, external-console.js (paste-ready)"
  else
    echo "launch:     fresh profile under the log dir (XDG + HOME + APPDATA); Watch via #/watch/$video_id"
    echo "record:     build.log, app.log, signals.txt, summary.txt, console.js (paste-ready)"
  fi
  echo "verdict:    manual-pending until a human records the checklist; never auto-passed"
}
if [ "$dry_run" = 1 ]; then plan; exit 0; fi

[ -n "$log_dir" ] || log_dir=${TMPDIR:-/tmp}/opentubex-desktop-session-$(date +%Y%m%d-%H%M%S)
# The profile env below must be absolute (relative XDG paths are
# ignored by spec, which would silently reuse the real profile),
# and a reused log dir would mix this run's evidence with the
# last one's profile, logs and summary. Refuse both.
case $log_dir in
  /*|?:*) ;;
  *) log_dir=$PWD/$log_dir ;;
esac
if [ -d "$log_dir" ] && [ -n "$(ls -A "$log_dir" 2>/dev/null)" ]; then
  echo "log dir is not empty, refusing to reuse it: $log_dir" >&2
  exit 2
fi
mkdir -p "$log_dir/profile"
# Paste-ready console snippet: the external recorder as-is, or
# the Watch recorder with this run's video id filled in.
if [ "$external" = 1 ]; then
  cp "$bridge_dir/external-desktop-console.js" "$log_dir/external-console.js"
else
  sed "s/__VIDEO_ID__/$video_id/g" "$bridge_dir/desktop-session-console.js" \
    > "$log_dir/console.js"
fi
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

if [ "$external" = 1 ]; then
cat <<EOF

== checklist (human, in order) ==
1. The app opens on a fresh anonymous profile. Do NOT sign in
   anywhere; watching needs no account on any platform here.
2. Open the "Platform lain" menu by hand and screenshot it: the
   eight platforms sit behind that one menu, YouTube in front.
   In debug mode paste $log_dir/external-console.js into devtools;
   it then walks each platform's landing page and home/Twitch
   page by hash and records what rendered. In a release build
   there is no devtools, so open each route from the summary by
   hand and screenshot the settled screen instead.
3. Per platform record: heading, whether cards rendered (how
   many), the empty or error text verbatim if that is what came
   back, whether a search box and Load more rendered, and try
   Load more once where it shows. A challenge page (Rumble) or
   an error is recorded as itself, never as rendered.
4. Search once on Twitch and once on a non-Twitch platform;
   record the result count or the error text.
5. Open one card per platform, press play, and let it play at
   least 15 seconds. Record the platform, whether the picture
   actually moved, and any player error. For a live Twitch
   stream also note whether chat messages arrive signed out;
   do not send chat, redeem, or follow (account features).
6. Screenshot one rendered list and one playing item per
   platform where they rendered, save the console JSON (debug)
   as $log_dir/external-console.json, then close the app. This
   script then greps the app log into signals.txt.
EOF
else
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
fi

echo "== launch (close the app to finish) =="
# Fresh profile on every desktop OS, not just Linux XDG: macOS
# app data hangs off HOME, Windows off APPDATA/LOCALAPPDATA and
# the WebView2 user-data folder. Without these an existing
# signed-in profile could be reused while the checklist claims
# anonymous. Output goes through a fifo so tee still streams it
# live while $? stays the app's own exit status (in a pipeline
# POSIX sh reports tee's status, which is almost always 0).
set +e
fifo=$log_dir/.app-output.fifo
rm -f "$fifo"
if mkfifo "$fifo" 2>/dev/null; then
  tee "$log_dir/app.log" < "$fifo" &
  tee_pid=$!
  HOME=$log_dir/profile/home \
  XDG_DATA_HOME=$log_dir/profile/data \
  XDG_CONFIG_HOME=$log_dir/profile/config \
  XDG_CACHE_HOME=$log_dir/profile/cache \
  APPDATA=$log_dir/profile/appdata \
  LOCALAPPDATA=$log_dir/profile/localappdata \
  WEBVIEW2_USER_DATA_FOLDER=$log_dir/profile/webview2 \
    "$bin" > "$fifo" 2>&1
  app_status=$?
  wait "$tee_pid"
  rm -f "$fifo"
else
  HOME=$log_dir/profile/home \
  XDG_DATA_HOME=$log_dir/profile/data \
  XDG_CONFIG_HOME=$log_dir/profile/config \
  XDG_CACHE_HOME=$log_dir/profile/cache \
  APPDATA=$log_dir/profile/appdata \
  LOCALAPPDATA=$log_dir/profile/localappdata \
  WEBVIEW2_USER_DATA_FOLDER=$log_dir/profile/webview2 \
    "$bin" > "$log_dir/app.log" 2>&1
  app_status=$?
  cat "$log_dir/app.log"
fi
set -e
grep -iE 'cors|mint|sabr|attestation|po-token|botguard|external|twitch|platform|error' \
  "$log_dir/app.log" > "$log_dir/signals.txt" || true
{
  echo "app exit: $app_status"
  echo "signals: $(wc -l < "$log_dir/signals.txt" | tr -d ' ') matching log lines in signals.txt (empty proves nothing either way)"
  if [ "$external" = 1 ]; then
    echo "verdict: manual-pending; record per-platform render, search, load-more and played-card results from the checklist before calling P0-5 proven"
  else
    echo "verdict: manual-pending; record mint result, CORS lines, >=60s playback and status changes from the checklist before calling this proven"
  fi
} | tee -a "$log_dir/summary.txt"
echo "logs: $log_dir"
# A crashed app must not exit 0 behind a manual-pending summary.
exit "$app_status"
