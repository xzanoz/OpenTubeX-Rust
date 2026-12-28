#!/bin/sh
# Fixture test for build-dist.sh bridge/harness/bgutils sync and --verify.
# Builds a minimal dist layout in a temp dir (no cargo, no network:
# a fake node_modules Shaka satisfies copy_shaka) and checks that
# --shaka-only syncs player-bridge.js plus a vendored bgutils-js
# bundle when rust/bridge/vendor/bgutils-js-4.0.3/ exists, and that --verify
# rejects missing references, a partial/orphan/stale bgutils copy,
# a local bgutils reference with no bundle behind it, and a remote
# bgutils reference (esm.sh or https://...bgutils) in the built
# index.html or player-bridge.js.
set -eu
cd "$(dirname "$0")"
root=$(mktemp -d)
trap 'rm -rf "$root"' EXIT INT TERM
web=$root/rust/crates/opentubex-web
mkdir -p "$web/dist/static/locales" "$root/rust/bridge" \
  "$root/node_modules/shaka-player/dist"
cp build-dist.sh index.html favicon.svg favicon.ico \
  apple-touch-icon.png "$web/"
# Bridge source: over verify's 10 kB floor, defines the global.
{ echo 'window.OpenTubeXBridge = {}'
  head -c 11000 /dev/zero | tr '\0' '/'; echo
} > "$root/rust/bridge/player-bridge.js"
# Harness source: the passed:false gate JSON verify looks for.
echo '<pre>{"passed":false}</pre>' > "$root/rust/bridge/test-harness.html"
# Shaka source and the pre-existing dist copy: over the 100 kB
# floor, header and pinned version present.
for f in "$root/node_modules/shaka-player/dist/shaka-player.ui-es2021.js" \
         "$web/dist/shaka-player.js"; do
  { echo '/* Shaka Player 5.3.7 */'
    head -c 110000 /dev/zero | tr '\0' '/'; echo
  } > "$f"
done
# Minimal dist verify accepts: index mirrors the real CSP/viewport
# (copied from index.html above), one stylesheet, one JS loader,
# one wasm over the floor with the magic bytes, startup JSON, and
# the en-US locale the active list names.
python3 - "$web" <<'PY'
import re, sys
from pathlib import Path
web = Path(sys.argv[1])
src = (web / "index.html").read_text()
csp = re.search(r'<meta http-equiv="Content-Security-Policy"[^>]*>', src).group(0)
vp = re.search(r'<meta name="viewport"[^>]*>', src).group(0)
(web / "dist/index.html").write_text(
    f"<!DOCTYPE html><html><head>{csp}{vp}"
    '<link rel="stylesheet" href="styles.css">'
    '<script type="module" src="app.js"></script>'
    "</head><body></body></html>\n")
(web / "dist/styles.css").write_text("body{}\n")
(web / "dist/app.js").write_text("export {}\n")
(web / "dist/app_bg.wasm").write_bytes(b"\0asm" + b"\0" * 110000)
(web / "dist/static/invidious-instances.json").write_text("[{}]\n")
(web / "dist/static/external-player-map.json").write_text("[{}]\n")
(web / "dist/static/locales/en-US.yaml").write_text("x: y\n")
(web / "dist/static/locales/activeLocales.json").write_text('["en-US"]\n')
PY
# Stale bridge/harness copies: sync must refresh, verify reject.
echo stale > "$web/dist/player-bridge.js"
echo stale > "$web/dist/test-harness.html"

fail=0
check() { # check <name> <want-exit> <command...>
  name=$1 want=$2; shift 2
  if out=$("$@" 2>&1); then got=0; else got=$?; fi
  if [ "$got" -ne "$want" ]; then
    echo "FAIL: $name (exit $got, want $want)" >&2
    echo "$out" >&2
    fail=1
  else
    echo "ok: $name"
  fi
  last_out=$out
}
verify() { "$web/build-dist.sh" --verify; }
sync() { "$web/build-dist.sh" --shaka-only; }

check "verify rejects stale bridge" 1 verify
check "sync without vendor bgutils" 0 sync
cmp "$root/rust/bridge/player-bridge.js" "$web/dist/player-bridge.js"
cmp "$root/rust/bridge/test-harness.html" "$web/dist/test-harness.html"
check "verify passes with no bgutils anywhere" 0 verify
# Harness drift/missing fails; listing it in index fails too
# (unlisted route: direct URL only, never linked from the app).
echo drift >> "$web/dist/test-harness.html"
check "verify rejects stale dist harness" 1 verify
check "sync refreshes stale dist harness" 0 sync
rm "$web/dist/test-harness.html"
check "verify rejects missing dist harness" 1 verify
check "sync restores missing dist harness" 0 sync
cp "$web/dist/index.html" "$root/index-unlisted.bak"
echo '<a href="test-harness.html">gate</a>' >> "$web/dist/index.html"
check "verify rejects harness listed in index" 1 verify
cp "$root/index-unlisted.bak" "$web/dist/index.html"
[ ! -e "$web/dist/bgutils" ] || { echo "FAIL: bgutils appeared" >&2; fail=1; }

# Vendored bundle appears: sync copies all three byte-for-byte.
vendor=$root/rust/bridge/vendor/bgutils-js-4.0.3
mkdir -p "$vendor/core" "$vendor/utils"
for key in botguard utils webpo; do
  echo "export * from './core/$key.js'" > "$vendor/$key.js"
  echo "export const $key = 1" > "$vendor/core/$key.js"
done
# The real bundle's known files copy_bgutils validates up front.
for rel in LICENSE core/BotGuardClient.js core/ChallengeFetcher.js \
    core/WebPoMinter.js utils/EventEmitterLike.js utils/constants.js \
    utils/helpers.js utils/types.js; do
  echo "vendored $rel" > "$vendor/$rel"
done
echo "origin note, not shipped" > "$vendor/README.md"
check "verify rejects vendored bgutils missing from dist" 1 verify
check "sync copies vendored bgutils" 0 sync
for key in botguard utils webpo; do
  cmp "$vendor/$key.js" "$web/dist/bgutils/$key.js"
  cmp "$vendor/core/$key.js" "$web/dist/bgutils/core/$key.js"
done
[ ! -e "$web/dist/bgutils/README.md" ] || { echo "FAIL: vendor README shipped" >&2; fail=1; }
cmp "$vendor/LICENSE" "$web/dist/bgutils/LICENSE"
check "verify passes with synced bgutils" 0 verify

rm "$web/dist/bgutils/core/webpo.js"
check "verify rejects partial dist bgutils" 1 verify
check "sync restores partial dist bgutils" 0 sync
# Each of the three modules must byte-match the vendor copy.
for key in botguard utils webpo; do
  echo drift >> "$web/dist/bgutils/$key.js"
  check "verify rejects stale dist bgutils $key.js" 1 verify
  cp "$vendor/$key.js" "$web/dist/bgutils/$key.js"
done
echo extra > "$web/dist/bgutils/extra.js"
check "verify rejects unexpected dist bgutils file" 1 verify
check "sync drops unexpected dist bgutils file" 0 sync
mkdir "$web/dist/bgutils/empty-dir"
check "verify rejects unexpected dist bgutils directory" 1 verify
rmdir "$web/dist/bgutils/empty-dir"
ln -s nowhere "$web/dist/bgutils/broken.js"
check "verify rejects broken symlink in dist bgutils" 1 verify
check "sync drops broken symlink in dist bgutils" 0 sync

# Remote bgutils references fail even with the local bundle
# present, as plain strings with no .js for the generic scan.
# The bridge copy must byte-match its source, so the remote
# string goes in both, as a source edit would ship it.
cp "$web/dist/index.html" "$root/index.html.bak"
echo '<script>const u = "https://cdn.example.test/bgutils/botguard"</script>' \
  >> "$web/dist/index.html"
check "verify rejects https bgutils reference in index" 1 verify
cp "$root/index.html.bak" "$web/dist/index.html"
cp "$root/rust/bridge/player-bridge.js" "$root/player-bridge.js.bak"
echo 'const u = "https://esm.sh/bgutils-js@4.0.3/botguard"' \
  >> "$root/rust/bridge/player-bridge.js"
cp "$root/rust/bridge/player-bridge.js" "$web/dist/player-bridge.js"
check "verify rejects esm.sh bgutils reference in bridge" 1 verify
# A comment naming the old pin without a package path, as the
# real bridge does, is not a reference.
cp "$root/player-bridge.js.bak" "$root/rust/bridge/player-bridge.js"
echo '// the old esm.sh pin (https://esm.sh/...) is gone' \
  >> "$root/rust/bridge/player-bridge.js"
check "sync refreshes bridge after remote reference removed" 0 sync
check "verify passes with esm.sh comment mention" 0 verify
cp "$root/player-bridge.js.bak" "$root/rust/bridge/player-bridge.js"
check "sync restores plain bridge" 0 sync

# Partial vendor source: sync refuses before touching dist.
rm "$vendor/webpo.js"
check "sync rejects partial vendor bgutils" 1 sync
check "verify rejects partial vendor bgutils" 1 verify
echo "export * from './core/webpo.js'" > "$vendor/webpo.js"
check "sync recovers once vendor is whole" 0 sync
# A known bundle file missing from both sides is still partial:
# mirror-matching the rest must not pass it.
rm "$vendor/core/WebPoMinter.js" "$web/dist/bgutils/core/WebPoMinter.js"
check "verify rejects bundle file missing from both sides" 1 verify
echo "vendored core/WebPoMinter.js" > "$vendor/core/WebPoMinter.js"
check "sync restores bundle file missing from both sides" 0 sync

# Vendor removed: dist copy is an orphan until sync drops it.
rm -rf "$root/rust/bridge/vendor"
check "verify rejects orphan dist bgutils" 1 verify
check "sync drops orphan dist bgutils" 0 sync
[ ! -e "$web/dist/bgutils" ] || { echo "FAIL: orphan kept" >&2; fail=1; }
check "verify passes after orphan dropped" 0 verify
ln -s nowhere "$web/dist/bgutils"
check "verify rejects orphan broken bgutils symlink" 1 verify
rm "$web/dist/bgutils"

# A local bgutils reference with no bundle behind it is a missing
# reference, even as a plain string the generic JS scan skips.
echo "export const u = './bgutils/botguard.js'" >> "$web/dist/app.js"
check "verify rejects bgutils reference without bundle" 1 verify
echo "export {}" > "$web/dist/app.js"

# Generic missing reference still fails.
echo '<link rel="stylesheet" href="missing.css">' >> "$web/dist/index.html"
check "verify rejects missing stylesheet reference" 1 verify

[ "$fail" -eq 0 ] && echo "build-dist.test.sh: all checks passed"
exit "$fail"
