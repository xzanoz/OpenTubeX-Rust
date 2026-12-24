#!/bin/sh
# One-command packaged-desktop mint + SABR session (see README.md,
# "Packaged desktop session"). Builds the web dist, builds the Tauri
# shell, launches it on a fresh anonymous profile, and records logs.
# The human parts (press play, watch >= 60 s, read the SABR status
# line / console) are printed as a checklist before launch; this
# script never claims the session passed. No account is used: do not
# sign in during the session. Every session's app output is redacted
# and size-capped before it reaches app.log, and the fresh profile
# is deleted when the app exits, crash included: an anonymous
# session can still leave platform cookies behind, and a token the
# app logs by accident must not rest in the evidence either way.
#
# Usage: desktop-session.sh [--debug-devtools] [--build-only]
#                           [--log-dir DIR] [VIDEO_ID]
#        desktop-session.sh --dry-run [VIDEO_ID]
#        desktop-session.sh --external [--debug-devtools] [--dry-run]
#        desktop-session.sh --twitch-account [--debug-devtools]
#                           [--dry-run]
#        desktop-session.sh --cast [--debug-devtools] [--dry-run]
# --external runs the P0-5 external/Twitch render session instead
# of the Watch session: same build and fresh anonymous profile,
# but the checklist and console snippet walk the eight external
# platforms (landing + home/Twitch page, then one played card per
# platform). No VIDEO_ID, and still no sign-in anywhere; app
# output is redacted and capped into app.log and the profile is
# deleted on exit, as in every session.
# --twitch-account runs the optional Twitch account session:
# watching still needs no account, but a human signs in to Twitch
# by hand to prove chat send, channel-points redeem, and follow.
# The recorder keeps state only (never a token, the device code,
# the account name, or chat text) and prints a snapshot skeleton
# whose identity ids are empty placeholders a human fills from
# the screen; when the app exits this script runs
# twitch-account-recorder.mjs over that skeleton into
# twitch-account-evidence.json, and empty placeholders keep the
# verdict manual-pending. App output is redacted before
# it reaches app.log, and the fresh profile -- the only place a
# session token could rest -- is deleted when the app exits,
# crash included. No VIDEO_ID; not combinable with --external.
# --cast runs the cast-control session: same build and fresh
# anonymous profile, but the checklist walks discover, start,
# play/pause, seek, volume, mute, and stop against a real
# receiver by hand. Record state and counts only, never a
# device name, address, account, pairing code, or token; app
# output is redacted and the profile is deleted on exit, as in
# the Twitch account session. No VIDEO_ID; not combinable with
# --external or --twitch-account. Without that live run the
# verdict stays manual-pending (passed: false).
# VIDEO_ID defaults to a public video longer than 60 s already used
# in this repo's tests. --debug-devtools builds the debug binary
# instead of the release one so the shell's devtools menu works and
# desktop-session-console.js can record exact sabr:* events; that
# run is event evidence, not packaged-release evidence.
set -eu

video_id=aqz-KE-bpKQ
video_id_set=0
external=0
twitch_account=0
cast=0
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
    --twitch-account) twitch_account=1 ;;
    --cast) cast=1 ;;
    --log-dir)
      [ $# -ge 2 ] || { echo "--log-dir needs a directory" >&2; exit 2; }
      shift; log_dir=$1 ;;
    --help|-h)
      sed -n '2,48p' "$0" | sed 's/^# \{0,1\}//'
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
if [ "$twitch_account" = 1 ] && [ "$video_id_set" = 1 ]; then
  echo "--twitch-account takes no VIDEO_ID" >&2; exit 2
fi
if [ "$twitch_account" = 1 ] && [ "$external" = 1 ]; then
  echo "--twitch-account and --external are separate sessions" >&2; exit 2
fi
if [ "$cast" = 1 ] && [ "$video_id_set" = 1 ]; then
  echo "--cast takes no VIDEO_ID" >&2; exit 2
fi
if [ "$cast" = 1 ] && { [ "$external" = 1 ] || [ "$twitch_account" = 1 ]; }; then
  echo "--cast, --external and --twitch-account are separate sessions" >&2; exit 2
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
  if [ "$cast" = 1 ]; then
    echo "session:    cast controls (anonymous, no sign-in; real receiver on the same network)"
    echo "route:      one playable video by hand, then the cast control"
    echo "proof:      discover, start, play/pause, seek, volume, mute, stop"
    echo "privacy:    state and counts only; no device name/address, account, pairing code or token kept; app output redacted; profile deleted on exit"
  elif [ "$twitch_account" = 1 ]; then
    echo "session:    Twitch account (optional sign-in; watching needs no account)"
    echo "route:      #/twitch, then one live channel by hand"
    echo "proof:      sign-in state, one chat send, one redeem, follow toggle"
    echo "privacy:    recorder keeps state only; app output redacted into app.log; profile deleted on exit"
  elif [ "$external" = 1 ]; then
    echo "session:    external/Twitch render (anonymous, no sign-in)"
    for platform in $external_platforms; do
      if [ "$platform" = twitch ]; then
        echo "route:      $platform #/platform/twitch then #/twitch"
      else
        echo "route:      $platform #/platform/$platform then #/external-home?platform=$platform"
      fi
    done
    echo "privacy:    app output redacted and capped into app.log; profile deleted on exit"
  else
    echo "video:      $video_id (anonymous, no sign-in)"
    echo "privacy:    app output redacted and capped into app.log; profile deleted on exit"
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
  if [ "$cast" = 1 ]; then
    echo "launch:     fresh profile under the log dir (XDG + HOME + APPDATA), deleted when the app exits; pick the receiver by hand"
    echo "record:     build.log, app.log (redacted), signals.txt, summary.txt, cast-notes.txt (human, state only)"
  elif [ "$twitch_account" = 1 ]; then
    echo "launch:     fresh profile under the log dir (XDG + HOME + APPDATA), deleted when the app exits; sign in to Twitch by hand"
    echo "record:     build.log, app.log (redacted), signals.txt, summary.txt, twitch-account-console.js (paste-ready), twitch-account-snapshot.json (skeleton, empty id placeholders), twitch-account-evidence.json (recorder verdict)"
  elif [ "$external" = 1 ]; then
    echo "launch:     fresh profile under the log dir (XDG + HOME + APPDATA), deleted when the app exits; Platform lain menu, then the routes above"
    echo "record:     build.log, app.log (redacted, capped), signals.txt, summary.txt, external-console.js (paste-ready)"
  else
    echo "launch:     fresh profile under the log dir (XDG + HOME + APPDATA), deleted when the app exits; Watch via #/watch/$video_id"
    echo "record:     build.log, app.log (redacted, capped), signals.txt, summary.txt, console.js (paste-ready)"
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
# Paste-ready console snippet: the external or Twitch-account
# recorder as-is, or the Watch recorder with this run's video
# id filled in.
if [ "$cast" = 1 ]; then
  : # no console snippet; the printed checklist is the guide
elif [ "$twitch_account" = 1 ]; then
  cp "$bridge_dir/twitch-account-desktop-console.js" \
    "$log_dir/twitch-account-console.js"
elif [ "$external" = 1 ]; then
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

if [ "$twitch_account" = 1 ]; then
cat <<EOF

== checklist (human, in order) ==
1. The app opens on a fresh profile. Watching needs no account;
   sign-in in this session is Twitch-only and optional, and it
   happens by hand in the app. Never paste a token or password
   anywhere, and never put the device sign-in code, a token, or
   the signed-in account name in a screenshot, note, or log. The
   profile is deleted when the app exits, so save evidence in
   the log dir root, not inside the profile.
2. Open #/twitch. In debug mode paste
   $log_dir/twitch-account-console.js into devtools before
   signing in; it records account state only (signed out, code
   pending, signed in, control states and counts), never the
   code, name, chat text, or balance, and finish() also prints
   the recorder snapshot skeleton. In a release build there
   is no devtools, so screenshot each settled state instead,
   cropped so no code or account name shows.
3. Sign in: press Sign in, enter the device code at the URL the
   app shows (that code is a credential while it lives; do not
   screenshot it), and record the time the account row flips to
   signed in and that Sign out is offered. If Sign in is
   disabled or the panel says sign-in is not wired up in this
   build, record that text verbatim and stop the account steps:
   that is the honest result, not a reason to paste a token in
   by hand.
4. Chat: open one live channel, press play, and confirm chat
   messages arrive. Send one harmless message where sending is
   welcome (your own channel is best) and record that it
   appeared in the list, with the time; the recorder's message
   count and chat-send click bracket it. A disabled composer or
   a chat error is recorded as itself.
5. Redeem: on the same channel, note the points balance and
   the cheapest enabled reward (title and cost). Redeeming
   spends real points and cannot be undone here, so redeem
   only if you are willing to spend them; then record the
   balance after and any reward state change. No rewards, none
   enabled, or not enough points is recorded as the result;
   do not buy points for this session.
6. Follow: note the Follow/Following state before touching it.
   If not following, follow, screenshot the Following state,
   then unfollow again to leave things as they were unless you
   want to keep following; record both states. If already
   following a channel you care about, do not unfollow it for
   this session; record already-following and use another
   channel or leave follow as that record. A disabled toggle
   or its note text is recorded verbatim.
7. Save the console JSON (debug) as
   $log_dir/twitch-account-console.json and the recorder
   snapshot skeleton finish() prints after it as
   $log_dir/twitch-account-snapshot.json. The skeleton carries
   section statuses from state only and empty id placeholders:
   fill an id only from what the screen itself shows, leave it
   empty otherwise, and never add a token, password, device
   code, account name, or chat text. Sign out in the app if
   Sign out is offered, then close the app. This script then
   runs the recorder over the skeleton into
   twitch-account-evidence.json (empty placeholders keep the
   verdict manual-pending; filling them later and rerunning
   the recorder by hand is the only way past that), greps
   signals.txt, and deletes the profile so no session token
   rests on disk.
EOF
elif [ "$external" = 1 ]; then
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
   script then greps the app log into signals.txt and deletes
   the profile, so save evidence in the log dir root, not
   inside the profile.
EOF
elif [ "$cast" = 1 ]; then
cat <<EOF

== checklist (human, in order) ==
Record each step in $log_dir/cast-notes.txt as state, count, and
time only. Never write or screenshot a device name, network
address, account, pairing code, or token; crop screenshots so
none shows. A missing, disabled, or erroring control is recorded
verbatim as itself, never rounded up to working. Until this
live run is recorded the verdict is manual-pending,
passed: false; a dry run proves nothing.
1. The app opens on a fresh anonymous profile. Do NOT sign in.
   Put a real cast receiver on the same network and open one
   playable video by hand; note only that it plays locally.
2. Discover: open the cast control and wait for the receiver
   list to settle. Record how many receivers it offered and
   the empty or error text verbatim if it offered none; if
   none appears, stop here and record that as the result.
3. Start: pick the receiver and start casting. Record the
   time, whether playback moved to the receiver (picture and
   sound there, local player state here), and any error text.
   If a pairing code is asked for, enter it by hand and do
   not record it.
4. Play/pause: pause from the app, confirm the receiver
   pauses; play again, confirm it resumes. Record both
   states with times.
5. Seek: seek forward, then back, from the app. Record the
   position shown before and after each seek and whether
   the receiver followed; note any stall or error.
6. Volume: raise and lower the cast volume from the app.
   Record the level shown at each step and that the
   receiver loudness followed.
7. Mute: mute from the app, confirm silence on the receiver
   while playback continues; unmute and confirm sound
   returns. Record both states.
8. Stop: stop casting from the app. Record that the receiver
   stopped, what the local player shows afterwards, and any
   error. Leave the receiver volume as you found it, save
   cast-notes.txt, then close the app. This script then
   greps signals.txt and deletes the profile.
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
   app. This script then greps the app log into signals.txt and
   deletes the profile, so save evidence in the log dir root,
   not inside the profile.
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
# Every session inserts a redactor and a size cap: token-shaped
# output is stripped before it reaches the terminal or app.log,
# so no credential is written to disk even if the app logs one
# (an anonymous external/Watch session can still see a platform
# token or a signed URL), and an app flooding output cannot fill
# the disk with app.log -- past the cap the stream is drained
# and discarded, with a truncation marker in the log, so the
# app never blocks on a full fifo. Without a fifo there is no
# redacted stream, so the session refuses to launch instead of
# logging raw.
redact='s/[Bb]earer[[:space:]]+[A-Za-z0-9._~+\/=-]+/Bearer [redacted]/g; s/[Bb]asic[[:space:]]+[A-Za-z0-9._~+\/=-]+/Basic [redacted]/g; s/[Oo][Aa][Uu][Tt][Hh]:[A-Za-z0-9_-]+/oauth:[redacted]/g; s#([A-Za-z][A-Za-z0-9+.-]*://)[^/@[:space:]"]+@#\1[redacted]@#g; s/eyJ[A-Za-z0-9_-]+\.[A-Za-z0-9_-]+\.[A-Za-z0-9_-]+/[redacted]/g; s/([Aa]uthorization["'"'"' ]*[:=]["'"'"' ]*)[^[:space:]",'"'"'}]+([[:space:]]+[^[:space:]",'"'"'}]+)?/\1[redacted]/g; s/([Cc]ookie["'"'"' ]*[:=]["'"'"' ]*)[^[:space:]";]+(;[[:space:]]*[^[:space:]";]+)*/\1[redacted]/g; s/([?&](code|otp|sig|signature|auth|key)=)[^&[:space:]"]+/\1[redacted]/g; s/(([Aa]ccess_[Tt]oken|[Rr]efresh_[Tt]oken|[Ii]d_[Tt]oken|[Tt]oken|[Pp]assword|[Aa]uthorization|[Ss]ecret[ _-][Kk]ey|[Pp]rivate[ _-][Kk]ey|[Ss]ecret|[Cc]ookie|[Ss]ession|[Dd]evice[ _-][Cc]ode|[Uu]ser[ _-][Cc]ode|[Aa]pi[ _-]?[Kk]ey|[Cc]lient[ _-]?[Ii]d|[Cc]redential|[Nn]once|[A-Z_]*TOKEN|[A-Z_]*PASSWORD|[A-Z_]*SECRET|[A-Z_]*_KEY)(["'"'"' :=]+([Ii]s|[Ww]as)["'"'"' :=]+|["'"'"' :=]+))[^[:space:]",'"'"'}]+/\1[redacted]/g'
app_log_cap='{ bytes += length($0) + 1; if (bytes <= cap) { print substr($0, 1, 8192); fflush() } else { dropped = 1 } } END { if (dropped) print "[app.log truncated at " cap " bytes; further app output discarded]" }'
set +e
fifo=$log_dir/.app-output.fifo
rm -f "$fifo"
if mkfifo "$fifo" 2>/dev/null; then
  sed -u -E "$redact" < "$fifo" | awk -v cap=33554432 "$app_log_cap" \
    | tee "$log_dir/app.log" &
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
  echo "no fifo available, refusing to launch this session" >&2
  echo "with unredacted app output" >&2
  app_status=1
  : > "$log_dir/app.log"
fi
set -e
grep -iE 'cors|mint|sabr|attestation|po-token|botguard|external|twitch|platform|cast|error' \
  "$log_dir/app.log" > "$log_dir/signals.txt" || true
# The session profile is the one place a session token, cast
# pairing, or platform cookie could rest, so it goes on exit in
# every session -- crash included, which is why this runs before
# the summary either way. A profile that cannot be deleted fails
# the session below even when the app itself exited cleanly.
cleanup_status=0
profile_note=
case $log_dir in
  /*|?:*)
    if [ -L "$log_dir/profile" ]; then
      profile_note="profile: NOT deleted (symlink, refusing): $log_dir/profile"
      cleanup_status=1
    elif rm -rf "$log_dir/profile"; then
      profile_note="profile: deleted (no session token, cast pairing, or platform cookie kept on disk)"
    else
      profile_note="profile: NOT deleted (rm failed): $log_dir/profile"
      cleanup_status=1
    fi ;;
  *)
    profile_note="profile: NOT deleted (log dir not absolute): $log_dir/profile"
    cleanup_status=1 ;;
esac
# Close the console -> recorder chain: run the recorder over
# the snapshot skeleton the human saved (the console JSON,
# which wraps the same skeleton, is the fallback). Its exit
# code is a verdict, not a session failure -- 0 passed, 1
# recorded but manual-pending (empty identity placeholders
# included), 2 unreadable -- so it never overrides the app or
# cleanup status below.
recorder_note=
recorder_passed=0
if [ "$twitch_account" = 1 ]; then
  snapshot=$log_dir/twitch-account-snapshot.json
  [ -f "$snapshot" ] || snapshot=$log_dir/twitch-account-console.json
  if [ ! -f "$snapshot" ]; then
    recorder_note="recorder: not run (no twitch-account-snapshot.json or twitch-account-console.json saved); verdict stays manual-pending"
  elif ! command -v node >/dev/null 2>&1; then
    recorder_note="recorder: not run (node not found); verdict stays manual-pending"
  elif node "$bridge_dir/twitch-account-recorder.mjs" "$snapshot" \
      > "$log_dir/twitch-account-evidence.json" 2>/dev/null \
      && grep -q '"passed": true' "$log_dir/twitch-account-evidence.json"; then
    recorder_passed=1
    recorder_note="recorder: account-half-passed (twitch-account-evidence.json)"
  elif [ $? -eq 1 ] \
      && grep -q '"passed": false' "$log_dir/twitch-account-evidence.json"; then
    recorder_note="recorder: manual-pending (twitch-account-evidence.json); empty identity placeholders are not evidence -- fill them from the screen and rerun the recorder"
  else
    rm -f "$log_dir/twitch-account-evidence.json"
    recorder_note="recorder: snapshot unreadable, no evidence written; verdict stays manual-pending"
  fi
fi
{
  echo "app exit: $app_status"
  [ -z "$profile_note" ] || echo "$profile_note"
  [ -z "$recorder_note" ] || echo "$recorder_note"
  echo "signals: $(wc -l < "$log_dir/signals.txt" | tr -d ' ') matching log lines in signals.txt (empty proves nothing either way)"
  if [ "$twitch_account" = 1 ] && [ "$recorder_passed" = 1 ]; then
    echo "verdict: account-half-passed; complete live evidence in twitch-account-evidence.json"
  elif [ "$twitch_account" = 1 ]; then
    echo "verdict: manual-pending; record sign-in, chat send, redeem and follow results from the checklist before calling account features proven"
  elif [ "$cast" = 1 ]; then
    echo "verdict: manual-pending (passed: false); record discover, start, play/pause, seek, volume, mute and stop from the checklist before calling cast controls proven"
  elif [ "$external" = 1 ]; then
    echo "verdict: manual-pending; record per-platform render, search, load-more and played-card results from the checklist before calling P0-5 proven"
  else
    echo "verdict: manual-pending; record mint result, CORS lines, >=60s playback and status changes from the checklist before calling this proven"
  fi
} | tee -a "$log_dir/summary.txt"
echo "logs: $log_dir"
# A crashed app must not exit 0 behind a manual-pending summary,
# and neither must a session profile left undeleted.
if [ "$app_status" -eq 0 ] && [ "$cleanup_status" -ne 0 ]; then
  exit 1
fi
exit "$app_status"
