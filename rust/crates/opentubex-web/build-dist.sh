#!/bin/sh
# Rebuild the local web dist for the real-browser gate, without Trunk.
# index.html in this folder is Trunk markup; when trunk is installed,
# `trunk build --release` in this folder produces the same layout.
# This script is the no-trunk path actually used on the VM: cargo +
# wasm-bindgen CLI (must match the wasm-bindgen version in rust/Cargo.lock).
#
# Result: dist/{index.html,styles.css,player-bridge.js,shaka-player.js,
#               test-harness.html,opentubex-web.js,
#               opentubex-web_bg.wasm,static/...}
# test-harness.html is the browser-gate page at an unlisted route:
# copied beside index.html so a real phone opening this same dist
# serving can open <dist>/test-harness.html, but never linked from
# index.html or the app; its existing SHA-256 dist stamp (index,
# wasm, assets) binds that run to this dist. --verify requires it
# byte-identical to rust/bridge/test-harness.html and unreferenced
# by dist/index.html.
# `./build-dist.sh --shaka-only` drops shaka-player.js into an
# existing dist/ and refreshes its player-bridge.js and
# test-harness.html from rust/bridge/ (the CI web job runs it
# after the Trunk build, whose
# index.html copies the bridge but not Shaka; locally it is also
# the cheap resync after a bridge edit, no full rebuild needed).
# Both paths also sync the vendored bgutils-js bundle at
# rust/bridge/vendor/bgutils-js-<version>/ into dist/bgutils/
# (minus its README; the app-local asset layout the shell
# defaults to). If that folder is ever removed they copy nothing
# and drop a dist/bgutils/ left behind as an orphan. A partial
# vendor directory refuses the sync instead of shipping half a
# bundle.
# `./build-dist.sh --verify` only checks an existing dist/ (either
# build path) and fails hard on any missing file or reference, or
# a player-bridge.js that differs from rust/bridge/player-bridge.js
# (a stale copy from before the last bridge edit), a bgutils
# copy that is partial, stale, orphaned, or referenced but absent,
# or a remote bgutils reference (esm.sh or any https://...bgutils
# URL) in dist/index.html or dist/player-bridge.js;
# the
# normal and --shaka-only paths run the same check before returning,
# so a broken dist cannot pass silently. Run --verify again right
# before the real-browser gate if dist/ may have been touched since.
# The full rebuild is quiet (cargo -q, one job by default) and
# atomic: it builds and verifies dist.new/ beside dist/ and swaps
# it in by rename only on success (dist/ -> dist.old/, then
# dist.new/ -> dist/, then dist.old/ is dropped), so a failed or
# interrupted rebuild leaves the last good dist/ serving the
# browser gate; a run killed mid-swap leaves dist.old/ behind and
# the next mutating run restores it before doing anything else.
# Mutating runs (--shaka-only and the full rebuild) take a
# non-blocking flock on this script file itself where flock
# exists, so two rebuilds cannot share dist.new/ or race the
# swap; --verify is read-only and takes no lock. Unknown
# arguments are rejected instead of falling through to a rebuild.
# Serve for the browser gate (from the repository root):
#   python3 -m http.server 8765 --bind 127.0.0.1
#   http://127.0.0.1:8765/rust/crates/opentubex-web/dist/
#   http://127.0.0.1:8765/rust/crates/opentubex-web/dist/test-harness.html
#   (same page, repo copy: .../rust/bridge/test-harness.html)
set -eu
cd "$(dirname "$0")"

# The app loads ./shaka-player.js beside the page (see app.rs
# bridge_mount), so dist must ship it next to player-bridge.js.
# Prefer the workspace install: pnpm already applied
# patches/shaka-player@<version>.patch to it. Without node_modules,
# fetch the same pinned release tarball, check it against the
# sha512 in pnpm-lock.yaml, and apply the patch's dist hunk, so
# both paths ship the identical patched build. Bump version,
# sha512, and patch file name together on a shaka-player upgrade.
SHAKA_VERSION=5.3.7
# Vendored bgutils-js: bump with rust/bridge/vendor/bgutils-js-*/
# and BGUTILS_VERSION in rust/shell/src/po_token.rs together.
BGUTILS_VERSION=4.0.3
SHAKA_SHA512=aaa68210b3afa4dbf4795f5614188c854232de51df51b9af481c5ffe47b83eec064526a4e40be28a74589062ab4dfd4eb40ae5e02a2efae733ae7820f8927fea
copy_shaka() {
  dest=${1:-dist}
  src=../../../node_modules/shaka-player/dist/shaka-player.ui-es2021.js
  tmp=
  if [ ! -f "$src" ]; then
  patch="$PWD/../../../patches/shaka-player@$SHAKA_VERSION.patch"
  tmp=$(mktemp -d)
  # Bounded: without timeouts a stalled registry hangs the CI
  # step (and a local rebuild) until the job timeout kills it.
  curl -fsSL --connect-timeout 15 --max-time 90 \
    --retry 2 --retry-delay 5 -o "$tmp/shaka.tgz" \
    "https://registry.npmjs.org/shaka-player/-/shaka-player-$SHAKA_VERSION.tgz" || {
      rm -rf "$tmp"; exit 1
    }
  python3 -c 'import hashlib,sys; sys.exit(hashlib.sha512(open(sys.argv[1],"rb").read()).hexdigest() != sys.argv[2])' \
    "$tmp/shaka.tgz" "$SHAKA_SHA512" || {
      echo "shaka-player $SHAKA_VERSION tarball sha512 mismatch" >&2
      rm -rf "$tmp"; exit 1
    }
  tar -xzf "$tmp/shaka.tgz" -C "$tmp" package/dist/shaka-player.ui-es2021.js || {
    rm -rf "$tmp"; exit 1
  }
  (cd "$tmp/package" && git apply \
    --include='dist/shaka-player.ui-es2021.js' "$patch") || {
    rm -rf "$tmp"; exit 1
  }
  src="$tmp/package/dist/shaka-player.ui-es2021.js"
  fi
  # Refuse a stub before it lands: verify runs after install,
  # so a bad source checked only there would stay in dist/.
  if [ "$(wc -c < "$src")" -lt 100000 ]; then
    echo "build-dist.sh: shaka-player source suspiciously small: $src" >&2
    if [ -n "$tmp" ]; then rm -rf "$tmp"; fi
    exit 1
  fi
  # Rename into place, never truncate in place: an interrupted
  # --shaka-only must not leave a half-written shaka-player.js
  # in the live dist/ the browser gate is serving.
  cp "$src" "$dest/.shaka-player.js.tmp.$$"
  mv "$dest/.shaka-player.js.tmp.$$" "$dest/shaka-player.js"
  if [ -n "$tmp" ]; then rm -rf "$tmp"; fi
}

# The one bridge copy path, shared by the full rebuild and
# --shaka-only, so both ship rust/bridge/player-bridge.js as-is.
# Rename into place like copy_shaka: never truncate the live
# dist/ copy the browser gate may be serving.
# Cloudflare Pages cache rule: asset names are fixed (no hash), so
# browsers must revalidate before reuse or a fresh wasm can pair
# with a stale bridge/Shaka from cache. Harmless extra file in the
# Tauri dist, which never references it.
write_headers() {
  dest=${1:-dist}
  printf '/*\n  Cache-Control: no-cache\n' > "$dest/._headers.tmp.$$"
  mv "$dest/._headers.tmp.$$" "$dest/_headers"
}

copy_bridge() {
  dest=${1:-dist}
  cp ../../bridge/player-bridge.js "$dest/.player-bridge.js.tmp.$$"
  mv "$dest/.player-bridge.js.tmp.$$" "$dest/player-bridge.js"
}

# The gate harness, same rename-into-place copy: the dist copy is
# what a phone opens from the dist serving itself, so a stale or
# half-written copy would gate yesterday's checklist.
copy_harness() {
  dest=${1:-dist}
  cp ../../bridge/test-harness.html "$dest/.test-harness.html.tmp.$$"
  mv "$dest/.test-harness.html.tmp.$$" "$dest/test-harness.html"
}

# Favicon set beside index.html, shipped at dist root so the tab
# icon resolves instead of the SPA fallback. Trunk copy-file links
# in index.html cover the CI build; this covers both script paths.
copy_favicons() {
  dest=${1:-dist}
  for f in favicon.svg favicon.ico apple-touch-icon.png; do
    cp "$f" "$dest/.$f.tmp.$$"
    mv "$dest/.$f.tmp.$$" "$dest/$f"
  done
}

# Mirror the vendored bgutils-js bundle, when one exists, into
# dist/bgutils/ minus its README (see the header and the vendor
# folder's README). The whole tree ships: the three shims import
# core/ and utils/ beside them. A partial vendor directory fails
# before dist/ is touched, and no vendor directory drops a stale
# dist copy, so the dist never ships a bundle the repo no longer
# carries. The mirror is built beside the live copy and swapped
# by rename, so an interrupted sync cannot leave half a bundle
# where the browser gate is serving.
copy_bgutils() {
  dest=${1:-dist}
  src=../../bridge/vendor/bgutils-js-$BGUTILS_VERSION
  if [ ! -d "$src" ]; then
    rm -rf "$dest/bgutils"
    return 0
  fi
  for rel in botguard.js utils.js webpo.js LICENSE \
      core/BotGuardClient.js core/ChallengeFetcher.js \
      core/WebPoMinter.js utils/EventEmitterLike.js \
      utils/constants.js utils/helpers.js utils/types.js; do
    if [ ! -s "$src/$rel" ]; then
      echo "build-dist.sh: vendored bgutils incomplete: $src/$rel missing or empty" >&2
      exit 1
    fi
  done
  rm -rf "$dest/.bgutils.tmp.$$"
  cp -R "$src" "$dest/.bgutils.tmp.$$"
  rm -f "$dest/.bgutils.tmp.$$/README.md"
  rm -rf "$dest/bgutils"
  mv "$dest/.bgutils.tmp.$$" "$dest/bgutils"
}

# One mutating run at a time, and undo a mid-swap kill first.
# The lock is this script file: no lock file to gitignore, and
# it is released by the kernel if the run dies. Without flock
# (not on the VM or CI) the run proceeds unlocked, as before.
begin_mutation() {
  if command -v flock >/dev/null 2>&1; then
    # Not "$0": the cd at the top already moved beside this
    # script, so a repo-root-relative $0 no longer resolves.
    exec 9<./build-dist.sh
    if ! flock -n 9; then
      echo "build-dist.sh: another mutating run holds the lock" >&2
      exit 1
    fi
  fi
  if [ ! -e dist ] && [ ! -L dist ] && [ -e dist.old ]; then
    echo "build-dist.sh: restoring dist/ from interrupted swap" >&2
    mv dist.old dist
  fi
}
# Hard-fail dist check for the browser gate. Covers both build paths:
# fixed names the app hardcodes (./player-bridge.js, ./shaka-player.js,
# static/locales/<code>.yaml, static/invidious-instances.json,
# static/external-player-map.json) plus
# every local reference in dist/index.html (attributes, inline
# styles, meta refresh), every dist/**/*.css, and every shipped
# script but the vendored Shaka build (wasm-bindgen glue, player
# bridge, service worker; hashed names under Trunk).
# There is no static #player-bridge to check: WatchShell creates it
# at runtime, so the player gate is bridge + Shaka being present and
# really being the current bridge/Shaka builds (the bridge copy
# must byte-match rust/bridge/player-bridge.js). CSP and viewport in
# dist/index.html must match index.html beside this script (exactly
# one meta each, parsed directives, no wildcard script/style/etc.
# source), so the heredoc below cannot drift from the Trunk source
# and a jointly weakened CSP cannot pass on substrings alone.
verify_dist() {
  DIST_DIR=${1:-dist} SHAKA_VERSION=$SHAKA_VERSION \
    BGUTILS_VERSION=$BGUTILS_VERSION python3 - <<'PY'
import json, os, re, sys
from pathlib import Path

dist = Path(os.environ.get("DIST_DIR", "dist"))
problems = []

def need(rel):
    p = dist / rel
    if not p.is_file() or p.stat().st_size == 0:
        problems.append(f"missing or empty: dist/{rel}")
        return None
    if dist.resolve() not in p.resolve().parents:
        # Same rule as check_ref: a fixed file symlinked out of
        # dist/ serves from the repo root but is not shipped.
        problems.append(f"dist/{rel} symlinked outside dist/")
        return None
    return p

for rel in ("index.html", "_headers", "player-bridge.js", "shaka-player.js",
            "test-harness.html", "favicon.svg", "favicon.ico",
            "apple-touch-icon.png",
            "static/invidious-instances.json",
            # External-player definitions shipped with static/;
            # the autoplay countdown is pure Rust logic and has
            # no asset to embed or check.
            "static/external-player-map.json",
            "static/locales/en-US.yaml",
            "static/locales/activeLocales.json"):
    need(rel)

# Presence is not enough for the JSON the app parses at startup:
# a truncated or emptied list must fail here, not in the gate.
for rel in ("static/invidious-instances.json",
            "static/external-player-map.json"):
    path = dist / rel
    if path.is_file():
        try:
            data = json.loads(path.read_text())
            if not isinstance(data, list) or not data:
                problems.append(f"dist/{rel} is not a non-empty JSON list")
        except Exception as e:
            problems.append(f"dist/{rel} unreadable: {e}")

bridge = dist / "player-bridge.js"
if bridge.is_file():
    data = bridge.read_bytes()
    if len(data) < 10_000:
        problems.append("dist/player-bridge.js suspiciously small: "
                        f"{len(data)} bytes")
    if b"OpenTubeXBridge" not in data:
        problems.append("dist/player-bridge.js does not define OpenTubeXBridge")
    # Presence is not freshness: a bridge edited after the dist
    # build leaves a stale copy that passes every check above
    # while the gate tests yesterday's bridge. Both build paths
    # copy rust/bridge/player-bridge.js verbatim (Trunk
    # copy-file, copy_bridge above), so require byte equality.
    source = Path("../../bridge/player-bridge.js")
    if not source.is_file():
        problems.append("rust/bridge/player-bridge.js missing; "
                        "bridge drift cannot be checked")
    elif data != source.read_bytes():
        problems.append("dist/player-bridge.js drifts from "
                        "rust/bridge/player-bridge.js (stale copy; "
                        "run ./build-dist.sh --shaka-only or rebuild)")
harness = dist / "test-harness.html"
if harness.is_file():
    # Byte equality like the bridge: the phone gates with the
    # checklist this HEAD ships, not a stale copy. Its SHA-256
    # dist stamp then binds the run to this dist's index/wasm.
    source = Path("../../bridge/test-harness.html")
    if not source.is_file():
        problems.append("rust/bridge/test-harness.html missing; "
                        "harness drift cannot be checked")
    elif harness.read_bytes() != source.read_bytes():
        problems.append("dist/test-harness.html drifts from "
                        "rust/bridge/test-harness.html (stale copy; "
                        "run ./build-dist.sh --shaka-only or rebuild)")
    if b'"passed":false' not in harness.read_bytes().replace(b" ", b""):
        problems.append("dist/test-harness.html lacks the "
                        "passed:false gate JSON")
# Vendored bgutils-js: all-or-nothing once either side exists.
# A vendor directory without a matching dist copy, a dist copy
# with no vendor source behind it, a partial set on either side,
# or a stale byte all fail, so the mint never loads half a bundle
# or yesterday's. The dist tree must mirror the vendor tree
# exactly (minus its README): unexpected files fail too, they are
# not the scanned bundle and nothing reviewed them.
bg_keys = ("botguard", "utils", "webpo")
vendor = Path("../../bridge/vendor/bgutils-js-"
              + os.environ.get("BGUTILS_VERSION", ""))
dist_bg = dist / "bgutils"
# is_symlink too: a broken dist/bgutils symlink is an orphan
# exists() alone would wave through.
if vendor.is_dir() or dist_bg.exists() or dist_bg.is_symlink():
    if not vendor.is_dir():
        problems.append(f"dist/bgutils/ has no {vendor} "
                        "source (orphan copy; run ./build-dist.sh "
                        "--shaka-only or rebuild)")
    # The known bundle copy_bgutils validates before syncing,
    # checked here too: a core/utils file missing from both
    # sides would otherwise mirror-match and pass as partial.
    for rel in ("botguard.js", "utils.js", "webpo.js", "LICENSE",
                "core/BotGuardClient.js", "core/ChallengeFetcher.js",
                "core/WebPoMinter.js", "utils/EventEmitterLike.js",
                "utils/constants.js", "utils/helpers.js",
                "utils/types.js"):
        src = vendor / rel
        if vendor.is_dir() and (not src.is_file() or src.stat().st_size == 0):
            problems.append(f"{vendor}/{rel} "
                            "missing or empty (partial vendor bundle)")
    shipped_rels, shipped_dirs = set(), set()
    if vendor.is_dir():
        for src in sorted(vendor.rglob("*")):
            rel = src.relative_to(vendor).as_posix()
            if src.is_dir() and not src.is_symlink():
                shipped_dirs.add(rel)
                continue
            if not src.is_file() or src.name == "README.md":
                continue
            shipped_rels.add(rel)
            shipped = need(f"bgutils/{rel}")
            if shipped and shipped.read_bytes() != src.read_bytes():
                problems.append(f"dist/bgutils/{rel} drifts from "
                                f"{vendor}/{rel} "
                                "(stale copy; run ./build-dist.sh "
                                "--shaka-only or rebuild)")
    if dist_bg.is_dir():
        for extra in sorted(dist_bg.rglob("*")):
            rel = extra.relative_to(dist_bg).as_posix()
            if extra.is_dir() and not extra.is_symlink():
                if rel not in shipped_dirs:
                    problems.append("unexpected directory in "
                                    f"dist/bgutils/: {rel}")
            elif rel not in shipped_rels:
                # Files, broken symlinks, anything else: not in
                # the scanned bundle, so not shipped.
                problems.append(f"unexpected file in dist/bgutils/: {rel}")
shaka = dist / "shaka-player.js"
if shaka.is_file():
    data = shaka.read_bytes()
    # Header + version strings survive in a stub; the real
    # patched UI build is about a megabyte.
    if len(data) < 100_000:
        problems.append(f"dist/shaka-player.js suspiciously small: {len(data)} bytes")
    if b"Shaka Player" not in data[:4096]:
        problems.append("dist/shaka-player.js is not a Shaka Player build")
    # The node_modules path trusts pnpm's patched install; a stale
    # install of another version would pass the header check above
    # while shipping a build the pinned patch never touched.
    version = os.environ.get("SHAKA_VERSION", "")
    if version and version.encode() not in data:
        problems.append(f"dist/shaka-player.js is not shaka-player {version}")

active = dist / "static/locales/activeLocales.json"
if active.is_file():
    try:
        codes = json.loads(active.read_text())
        if not isinstance(codes, list) or not codes:
            problems.append("static/locales/activeLocales.json "
                            "is not a non-empty JSON list")
            codes = []
        # en-US is the hardcoded fallback locale; a list without
        # it breaks every unlisted language, not just its own.
        if "en-US" not in codes:
            problems.append("static/locales/activeLocales.json lacks en-US")
        for code in codes:
            # A code is a file name, never a path: "../" in it
            # would make need() check some other file entirely.
            if not isinstance(code, str) or not re.fullmatch(
                    r"[A-Za-z]{2,3}(-[A-Za-z0-9]+)*", code):
                problems.append(f"activeLocales.json bad locale code: {code!r}")
            else:
                need(f"static/locales/{code}.yaml")
    except Exception as e:
        problems.append(f"static/locales/activeLocales.json unreadable: {e}")

wasms = sorted(dist.glob("*.wasm"))
if not wasms:
    problems.append("no .wasm in dist/")
for wasm in wasms:
    size = wasm.stat().st_size
    # 100 kB floor catches a truncated/stub artifact; the real
    # release build is megabytes even after wasm-opt -z.
    if size < 100_000:
        problems.append(f"dist/{wasm.name} suspiciously small: {size} bytes")
    if wasm.read_bytes()[:4] != b"\0asm":
        problems.append(f"dist/{wasm.name} lacks the wasm magic bytes")
if not list(dist.glob("*.css")):
    problems.append("no .css in dist/")
if not [p for p in dist.glob("*.js")
        if p.name not in ("player-bridge.js", "shaka-player.js")]:
    problems.append("no wasm-bindgen glue .js in dist/")

def check_ref(ref, where, base=""):
    # No whitespace/trailing-= exemption: href="missing.css?x="
    # and href="missing file.css" are missing files the browser
    # will request, not prose. Comments are stripped before the
    # index scan, so nothing legitimate needs the exemption.
    ref = ref.split("?")[0].split("#")[0]
    if not ref:
        return
    if re.match(r"([a-z][a-z0-9+.-]*:|//)", ref, re.I):
        # External images/media are the app's business, but code
        # and styles must ship in dist/: a CDN script/style/wasm
        # reference passes a missing-file check while the CSP
        # (script-src/style-src 'self') blocks it in the gate.
        if ref.lower().startswith("javascript:") or re.search(
                r"\.(js|mjs|css|wasm|woff2?|ttf|otf)$", ref, re.I):
            problems.append(f"{where} references external code/style: {ref}")
        return
    # Browsers treat "\" as "/" in URLs; a backslash ref can point
    # somewhere the filesystem check below would not look.
    if "\\" in ref:
        problems.append(f"{where} references with backslash: {ref}")
        return
    # Trunk emits root-absolute refs (/styles-<hash>.css); they are
    # dist-relative once the leading slash is dropped. Other refs
    # resolve against the referencing file's directory (base),
    # so a nested css/js file's ../styles.css is checked where
    # the browser would load it from, and only escaping dist/
    # after normalization is a problem.
    if ref.startswith("/"):
        rel = ref.lstrip("/")
    else:
        rel = os.path.normpath(os.path.join(base, ref.removeprefix("./")))
    if rel == ".." or rel.startswith("../"):
        problems.append(f"{where} references outside dist/: {ref}")
        return
    # The wasm-bindgen glue's default new URL('opentubex-web_bg.wasm')
    # is only a fallback: Trunk's init() passes the hashed wasm path
    # explicitly, so the unhashed name need not exist beside it.
    if rel == "opentubex-web_bg.wasm" and list(dist.glob("*_bg.wasm")):
        return
    target = dist / rel
    if not target.is_file():
        problems.append(f"{where} references missing dist/{rel}")
    elif target.stat().st_size == 0:
        problems.append(f"{where} references empty dist/{rel}")
    elif dist.resolve() not in target.resolve().parents:
        # A symlink out of dist/ serves fine from the repo root but
        # the dist is not self-contained; the gate must not pass it.
        problems.append(f"{where} references dist/{rel} symlinked outside dist/")

def metas(html, name):
    # Every matching meta, any attribute order or quote style: a
    # duplicate viewport/CSP meta is drift, not a detail, because
    # the browser applies the later viewport and intersects CSPs.
    out = []
    for tag in re.findall(r"<meta\b[^>]*>", html, re.I):
        attrs = {m.group(1).lower(): m.group(2) if m.group(2) is not None else m.group(3)
                 for m in re.finditer(r"([\w-]+)\s*=\s*(?:\"([^\"]*)\"|'([^']*)')", tag)}
        if (attrs.get("name") or attrs.get("http-equiv") or "").lower() == name.lower():
            out.append(attrs.get("content"))
    return out

index = dist / "index.html"
if index.is_file():
    # Comments are not references: Trunk preserves the source
    # comments, whose prose/backticks must not scan as loads.
    html = re.sub(r"<!--.*?-->", "", index.read_text(), flags=re.S)
    if "test-harness.html" in html:
        # Unlisted route: reachable by direct URL from the dist
        # serving, never linked from the app shell.
        problems.append("dist/index.html references "
                        "test-harness.html (harness must stay unlisted)")
    if re.search(r"<base\b", html, re.I):
        # A <base> retargets every relative reference below, so
        # checking them against dist/ would prove nothing.
        problems.append("dist/index.html has a <base> tag")
    # Quoted and unquoted attribute values, and every attribute a
    # shell page can load from (poster/data/action included): a
    # missing file must fail however the reference is spelled.
    refs = [a or b or c for a, b, c in re.findall(
        r"(?<![-\w])(?:src|href|poster|data|action|background|cite|"
        r"longdesc|manifest)\s*=\s*(?:\"([^\"]+)\"|'([^']+)'|([^\s>]+))",
        html, re.I)]
    for a, b, c in re.findall(
            r"srcset\s*=\s*(?:\"([^\"]+)\"|'([^']+)'|([^\s>]+))", html, re.I):
        refs += [entry.strip().split()[0]
                 for entry in (a or b or c).split(",") if entry.strip()]
    # from/import take a bare quoted specifier; init/fetch/
    # importScripts must be calls. Without the parenthesis a
    # preload link's as="fetch" type="application/wasm" scans
    # as fetch(' type=') in Trunk's index.
    refs += re.findall(
        r"\b(?:from|import)\s+['\"`]([^'\"`]+)['\"`]", html)
    refs += re.findall(
        r"\b(?:import|init|fetch|importScripts)\s*\(\s*"
        r"['\"`]([^'\"`]+)['\"`]", html)
    refs += re.findall(
        r"\bnew\s+(?:URL|Worker)\s*\(\s*['\"`]([^'\"`]+)['\"`]", html)
    # <style> blocks and inline style attributes load through
    # url(...) with no src/href anywhere; a missing file there
    # is the same broken dist as a missing stylesheet link.
    refs += re.findall(r"url\(\s*['\"]?([^'\")]+)", html)
    # A meta refresh navigates to its url= target on load.
    for content in metas(html, "refresh"):
        match = re.search(r"url\s*=\s*['\"]?([^'\"]+)", content or "", re.I)
        if match:
            refs.append(match.group(1).strip())
    for ref in refs:
        check_ref(ref, "dist/index.html")
    # Presence in dist/ is not enough: an index that stopped
    # referencing its stylesheet or JS loader (dropped Trunk
    # link, broken heredoc) would pass every check above and
    # still serve a blank page to the browser gate. Both build
    # paths reference a .css and a .js from index.html; the
    # bridge/Shaka files are loaded dynamically by the app, so
    # they are checked for presence above, not referenced here.
    clean = [r.split("?")[0].split("#")[0] for r in refs]
    if not any(r.endswith(".css") for r in clean):
        problems.append("dist/index.html references no stylesheet")
    if not any(r.endswith(".js") for r in clean):
        problems.append("dist/index.html references no JS loader")
    viewports, csps = metas(html, "viewport"), metas(html, "Content-Security-Policy")
    if len(viewports) != 1:
        problems.append(f"dist/index.html has {len(viewports)} viewport metas, want 1")
    if len(csps) != 1:
        problems.append(f"dist/index.html has {len(csps)} CSP metas, want 1")
    viewport = viewports[0] if viewports else None
    csp = csps[0] if csps else None
    vp_parts = [part.strip().split("=", 1)
                for part in (viewport or "").split(",") if "=" in part]
    vp = dict(vp_parts)
    if len(vp) != len(vp_parts):
        problems.append("dist/index.html viewport has duplicate keys")
    if (vp.get("width") != "device-width"
            or vp.get("initial-scale") not in ("1", "1.0")
            or vp.get("viewport-fit") != "cover"):
        problems.append("dist/index.html viewport lacks width=device-width, "
                        "initial-scale=1, or viewport-fit=cover")
    if vp.get("user-scalable") in ("no", "0"):
        problems.append("dist/index.html viewport disables user scaling")
    # Parse directives, not substrings: "default-src 'self'" inside
    # another directive, or both files drifting to a wildcard
    # script-src together, must not pass.
    directives = {}
    for part in (csp or "").split(";"):
        tokens = part.split()
        if tokens:
            name = tokens[0].lower()
            # Browsers honor the first duplicate directive and
            # ignore the rest, so a weakened first copy followed
            # by a strict one must not pass on the strict copy.
            if name in directives:
                problems.append(f"dist/index.html CSP repeats {name}")
            else:
                directives[name] = tokens[1:]
    for directive, want in (("default-src", ["'self'"]),
                            ("object-src", ["'none'"]),
                            ("base-uri", ["'self'"])):
        if directives.get(directive) != want:
            problems.append(f"dist/index.html CSP {directive} is not {' '.join(want)}")
    script = directives.get("script-src", [])
    # Allowlist, not denylist: any new script source (a host, a
    # scheme, a wildcard spelling) is a conscious policy change
    # that must be added here as well as to both CSP copies.
    if ("'self'" not in script or "'wasm-unsafe-eval'" not in script
            or not set(script) <= {"'self'", "'wasm-unsafe-eval'",
                                   "'unsafe-eval'", "'unsafe-inline'"}):
        problems.append("dist/index.html CSP script-src lacks 'self' / "
                        "'wasm-unsafe-eval' or allows an unlisted source")
    # No wildcard source in any directive, in any spelling
    # (*, *.host, https://*, host:*), except the local dev
    # servers img/media/connect already allow by port wildcard.
    for directive, sources in directives.items():
        for source in sources:
            if "*" in source and not re.fullmatch(
                    r"https?://(localhost|127\.0\.0\.1):\*", source):
                problems.append(f"dist/index.html CSP {directive} "
                                f"allows wildcard {source}")
    source = Path("index.html")
    if not source.is_file():
        problems.append("index.html beside build-dist.sh missing; "
                        "CSP/viewport drift cannot be checked")
    else:
        src = source.read_text()
        if viewports != metas(src, "viewport"):
            problems.append("dist/index.html viewport drifts from index.html")
        if csps != metas(src, "Content-Security-Policy"):
            problems.append("dist/index.html CSP drifts from index.html")

# Recursive, not top-level only: a stylesheet or script under
# static/ or snippets/ referencing a missing sibling is just as
# broken, and its refs resolve against its own directory.
for css in sorted(dist.rglob("*.css")):
    text = css.read_text(errors="replace")
    refs = re.findall(r"url\(\s*['\"]?([^'\")]+)", text)
    refs += re.findall(r"@import\s+['\"]([^'\"]+)['\"]", text)
    base = css.parent.relative_to(dist).as_posix()
    for ref in refs:
        check_ref(ref, f"dist/{css.relative_to(dist)}",
                  "" if base == "." else base)
# Every shipped script except the vendored Shaka build (checked
# for presence, size, and version above; its internal strings
# are not dist references): the wasm-bindgen glue, the player
# bridge, the service worker, and any snippets/ modules. The
# parenthesis is required so prose like [fetchFunc, 'fetch']
# in the bridge cannot scan as a load, and a bare ref is only
# checked when it names a file (has an extension), so runtime
# API paths and bare module specifiers are not false alarms.
for js in sorted(dist.rglob("*.js")):
    if js.name == "shaka-player.js":
        continue
    text = js.read_text(errors="replace")
    refs = re.findall(
        r"\bnew\s+(?:URL|Worker)\s*\(\s*['\"`]([^'\"`]+)['\"`]", text)
    refs += re.findall(
        r"\b(?:import|fetch|importScripts)\s*\(\s*['\"`]([^'\"`]+)['\"`]",
        text)
    refs += re.findall(
        r"(?:^|[;\n])\s*import\s+['\"`]([^'\"`]+)['\"`]", text)
    refs += re.findall(r"\bfrom\s+['\"`](\.[^'\"`]+)['\"`]", text)
    base = js.parent.relative_to(dist).as_posix()
    for ref in refs:
        if not ref.startswith((".", "/")) and "." not in ref.rsplit("/", 1)[-1].split("?")[0].split("#")[0]:
            continue
        check_ref(ref, f"dist/{js.relative_to(dist)}",
                  "" if base == "." else base)

# A local bgutils reference is a load the generic scans above can
# miss: bgutilsUrls values are plain strings handed to the bridge,
# not import/fetch calls. Any bgutils/<name>.js named in shipped
# HTML/CSS/JS (the vendored bundle itself and Shaka excluded, as
# above) must be one of the three modules and exist in dist/, so
# wiring the app-local URLs without the bundle fails here instead
# of at mint time. The old CDN spelling (bgutils-js@4.0.3/botguard)
# does not match this scan; the remote scan below rejects it.
for shipped in sorted(dist.rglob("*")):
    if (not shipped.is_file() or shipped.suffix not in (".html", ".css", ".js")
            or shipped.name == "shaka-player.js"
            or dist_bg in shipped.parents):
        continue
    for name in re.findall(r"bgutils/([\w-]+)\.js",
                           shipped.read_text(errors="replace")):
        rel = f"bgutils/{name}.js"
        if name not in bg_keys:
            problems.append(f"dist/{shipped.relative_to(dist)} references "
                            f"unknown bgutils module {rel}")
        elif not (dist / rel).is_file():
            msg = (f"dist/{shipped.relative_to(dist)} references "
                   f"missing dist/{rel}")
            if msg not in problems:
                problems.append(msg)

# Remote bgutils must not ship in the two files that can wire
# the mint: the generic scans miss plain-string URLs (bgutilsUrls
# values) and extensionless CDN paths (esm.sh/bgutils-js@.../
# botguard has no .js), and the local scan above matches the
# bgutils/<name>.js tail of a CDN URL and passes it whenever the
# local copy exists. A bare comment mention is not a reference:
# the bridge documents the old pin as https://esm.sh/... with no
# package path, so require bgutils in the URL or a package path
# after esm.sh/. Escaped slashes (https:\/\/...) are unescaped
# first, as the runtime string would be.
for rel in ("index.html", "player-bridge.js"):
    path = dist / rel
    if not path.is_file():
        continue
    text = path.read_text(errors="replace").replace("\\/", "/")
    if rel == "index.html":
        text = re.sub(r"<!--.*?-->", "", text, flags=re.S)
    for ref in dict.fromkeys(re.findall(
            r"(?i)(?:https?:)?//[^\s'\"`<>)]*bgutils[^\s'\"`<>)]*"
            r"|\besm\.sh/[A-Za-z0-9@][^\s'\"`<>)]*", text)):
        problems.append(f"dist/{rel} references remote bgutils: {ref}")

if problems:
    print("dist verification FAILED:", file=sys.stderr)
    for problem in problems:
        print(f"  - {problem}", file=sys.stderr)
    sys.exit(1)
files = [p for p in dist.rglob("*") if p.is_file()]
print("dist verification OK: "
      + ", ".join(f"{w.name} {w.stat().st_size} bytes" for w in wasms)
      + f"; {len(files)} files, {sum(p.stat().st_size for p in files)} bytes total")
PY
}

if [ $# -gt 1 ]; then
  echo "usage: $0 [--verify|--shaka-only]" >&2
  exit 2
fi
case "${1:-}" in
  --verify)
    verify_dist
    exit 0
    ;;
  --shaka-only)
    begin_mutation
    mkdir -p dist
    # First: a partial vendor bundle refuses before dist/ changes.
    copy_bgutils
    copy_bridge
    copy_harness
    copy_favicons
    copy_shaka
    write_headers
    verify_dist
    exit 0
    ;;
  "")
    ;;
  *)
    echo "usage: $0 [--verify|--shaka-only]" >&2
    exit 2
    ;;
esac

begin_mutation
export PATH="$HOME/.cargo/bin:$PATH"
export CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-1}"

cargo build -q --manifest-path ../../Cargo.toml -p opentubex-web \
  --target wasm32-unknown-unknown --release

rm -rf dist.new
mkdir -p dist.new
wasm-bindgen --target web --out-dir dist.new --out-name opentubex-web \
  ../../target/wasm32-unknown-unknown/release/opentubex-web.wasm
cp styles.css dist.new/
write_headers dist.new
copy_bridge dist.new
copy_harness dist.new
copy_favicons dist.new
copy_bgutils dist.new
copy_shaka dist.new
cp -R ../../../static dist.new/static
cat > dist.new/index.html <<'HTML'
<!DOCTYPE html>
<html lang="en">
<head>
  <meta charset="utf-8">
  <meta name="viewport" content="width=device-width, initial-scale=1, viewport-fit=cover">
  <meta http-equiv="Content-Security-Policy" content="default-src 'self'; script-src 'self' 'wasm-unsafe-eval' 'unsafe-eval' 'unsafe-inline'; style-src 'self'; style-src-attr 'unsafe-inline'; img-src 'self' https: data: blob: http://localhost:* http://127.0.0.1:*; media-src 'self' https: blob: http://localhost:* http://127.0.0.1:*; connect-src 'self' https: ipc: http://ipc.localhost http://localhost:* http://127.0.0.1:*; font-src 'self'; worker-src 'self' blob:; frame-src 'self' https:; manifest-src 'self'; object-src 'none'; base-uri 'self'; form-action 'self'">
  <title>OpenTubeX</title>
  <link rel="icon" type="image/svg+xml" href="favicon.svg">
  <link rel="icon" type="image/vnd.microsoft.icon" href="favicon.ico">
  <link rel="apple-touch-icon" href="apple-touch-icon.png">
  <link rel="stylesheet" href="styles.css">
  <link rel="modulepreload" href="player-bridge.js">
  <link rel="modulepreload" href="shaka-player.js">
  <script type="module" src="player-bridge.js"></script>
  <script type="module">
    import init from './opentubex-web.js';
    init('./opentubex-web_bg.wasm');
  </script>
</head>
<body><div class="boot-loading" role="status" aria-label="Loading"><span class="boot-logo" aria-hidden="true">▶</span><span class="boot-name">OpenTubeX</span><span class="boot-spinner" aria-hidden="true"></span></div></body>
</html>
HTML
verify_dist dist.new
# Swap by rename only: deleting dist/ first would leave the
# browser gate with no dist at all for the whole rm -rf, and a
# kill in that window would lose the last good build. The old
# tree stays in dist.old/ until the new one is in place (and
# begin_mutation restores it if this run dies mid-swap).
rm -rf dist.old
if [ -e dist ] || [ -L dist ]; then
  mv dist dist.old
fi
if ! mv dist.new dist; then
  if [ -e dist.old ]; then mv dist.old dist; fi
  exit 1
fi
rm -rf dist.old
