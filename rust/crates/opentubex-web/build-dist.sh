#!/bin/sh
# Rebuild the local web dist for the real-browser gate, without Trunk.
# index.html in this folder is Trunk markup; when trunk is installed,
# `trunk build --release` in this folder produces the same layout.
# This script is the no-trunk path actually used on the VM: cargo +
# wasm-bindgen CLI (must match the wasm-bindgen version in rust/Cargo.lock).
#
# Result: dist/{index.html,styles.css,player-bridge.js,shaka-player.js,
#               opentubex-web.js,opentubex-web_bg.wasm,static/...}
# `./build-dist.sh --shaka-only` only drops shaka-player.js into an
# existing dist/ (the CI web job runs it after the Trunk build, whose
# index.html copies the bridge but not Shaka).
# `./build-dist.sh --verify` only checks an existing dist/ (either
# build path) and fails hard on any missing file or reference; the
# normal and --shaka-only paths run the same check before returning,
# so a broken dist cannot pass silently. Run --verify again right
# before the real-browser gate if dist/ may have been touched since.
# The full rebuild is quiet (cargo -q, one job by default) and
# atomic: it builds and verifies dist.new/ beside dist/ and swaps
# it in only on success, so a failed or interrupted rebuild leaves
# the last good dist/ serving the browser gate. Unknown arguments
# are rejected instead of falling through to a full rebuild.
# Serve for the browser gate (from the repository root):
#   python3 -m http.server 8765 --bind 127.0.0.1
#   http://127.0.0.1:8765/rust/crates/opentubex-web/dist/
#   http://127.0.0.1:8765/rust/bridge/test-harness.html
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
SHAKA_SHA512=aaa68210b3afa4dbf4795f5614188c854232de51df51b9af481c5ffe47b83eec064526a4e40be28a74589062ab4dfd4eb40ae5e02a2efae733ae7820f8927fea
copy_shaka() {
  dest=${1:-dist}
  src=../../../node_modules/shaka-player/dist/shaka-player.ui-es2021.js
  if [ -f "$src" ]; then
    cp "$src" "$dest/shaka-player.js"
    return
  fi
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
  cp "$tmp/package/dist/shaka-player.ui-es2021.js" "$dest/shaka-player.js"
  rm -rf "$tmp"
}
# Hard-fail dist check for the browser gate. Covers both build paths:
# fixed names the app hardcodes (./player-bridge.js, ./shaka-player.js,
# static/locales/<code>.yaml, static/invidious-instances.json) plus
# every local reference in dist/index.html, dist/*.css, and the
# wasm-bindgen glue (hashed names under Trunk, fixed names here).
# There is no static #player-bridge to check: WatchShell creates it
# at runtime, so the player gate is bridge + Shaka being present and
# really being the bridge/Shaka builds. CSP and viewport in
# dist/index.html must match index.html beside this script, so the
# heredoc below cannot drift from the Trunk source.
verify_dist() {
  DIST_DIR=${1:-dist} SHAKA_VERSION=$SHAKA_VERSION python3 - <<'PY'
import json, os, re, sys
from pathlib import Path

dist = Path(os.environ.get("DIST_DIR", "dist"))
problems = []

def need(rel):
    p = dist / rel
    if not p.is_file() or p.stat().st_size == 0:
        problems.append(f"missing or empty: dist/{rel}")
        return None
    return p

for rel in ("index.html", "player-bridge.js", "shaka-player.js",
            "static/invidious-instances.json",
            "static/locales/en-US.yaml",
            "static/locales/activeLocales.json"):
    need(rel)

bridge = dist / "player-bridge.js"
if bridge.is_file() and b"OpenTubeXBridge" not in bridge.read_bytes():
    problems.append("dist/player-bridge.js does not define OpenTubeXBridge")
shaka = dist / "shaka-player.js"
if shaka.is_file():
    data = shaka.read_bytes()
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
        for code in json.loads(active.read_text()):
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

def check_ref(ref, where):
    ref = ref.split("?")[0].split("#")[0]
    if not ref or re.match(r"([a-z][a-z0-9+.-]*:|//|#)", ref):
        return
    # Trunk emits root-absolute refs (/styles-<hash>.css); they are
    # dist-relative once the leading slash is dropped.
    rel = ref.removeprefix("./").lstrip("/")
    if rel == ".." or rel.startswith("../") or "/../" in rel:
        problems.append(f"{where} references outside dist/: {ref}")
        return
    # The wasm-bindgen glue's default new URL('opentubex-web_bg.wasm')
    # is only a fallback: Trunk's init() passes the hashed wasm path
    # explicitly, so the unhashed name need not exist beside it.
    if rel == "opentubex-web_bg.wasm" and list(dist.glob("*_bg.wasm")):
        return
    if not (dist / rel).is_file():
        problems.append(f"{where} references missing dist/{rel}")

def meta(html, name):
    m = re.search(rf'<meta[^>]+(?:name|http-equiv)="{name}"[^>]+content="([^"]*)"', html)
    return m.group(1) if m else None

index = dist / "index.html"
if index.is_file():
    html = index.read_text()
    refs = re.findall(r'(?:src|href)="([^"]+)"', html)
    refs += re.findall(r"(?:from|import|init\()\s*['\"]([^'\"]+)['\"]", html)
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
    viewport, csp = meta(html, "viewport"), meta(html, "Content-Security-Policy")
    if not viewport or "width=device-width" not in viewport:
        problems.append("dist/index.html viewport lacks width=device-width")
    if not csp or "default-src 'self'" not in csp or "'wasm-unsafe-eval'" not in csp:
        problems.append("dist/index.html CSP missing or lacks default-src 'self' / 'wasm-unsafe-eval'")
    source = Path("index.html")
    if source.is_file():
        src = source.read_text()
        if viewport != meta(src, "viewport"):
            problems.append("dist/index.html viewport drifts from index.html")
        if csp != meta(src, "Content-Security-Policy"):
            problems.append("dist/index.html CSP drifts from index.html")

for css in sorted(dist.glob("*.css")):
    for ref in re.findall(r"url\(\s*['\"]?([^'\")]+)", css.read_text()):
        check_ref(ref, f"dist/{css.name}")
for glue in sorted(dist.glob("opentubex*.js")):
    text = glue.read_text()
    for ref in re.findall(r"new URL\(\s*['\"]([^'\"]+)['\"]", text):
        check_ref(ref, f"dist/{glue.name}")
    for ref in re.findall(r"from\s*['\"](\.[^'\"]+)['\"]", text):
        check_ref(ref, f"dist/{glue.name}")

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
    mkdir -p dist
    copy_shaka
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

export PATH="$HOME/.cargo/bin:$PATH"
export CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-1}"

cargo build -q --manifest-path ../../Cargo.toml -p opentubex-web \
  --target wasm32-unknown-unknown --release

rm -rf dist.new
mkdir -p dist.new
wasm-bindgen --target web --out-dir dist.new --out-name opentubex-web \
  ../../target/wasm32-unknown-unknown/release/opentubex-web.wasm
cp styles.css dist.new/
cp ../../bridge/player-bridge.js dist.new/
copy_shaka dist.new
cp -R ../../../static dist.new/static
cat > dist.new/index.html <<'HTML'
<!DOCTYPE html>
<html lang="en">
<head>
  <meta charset="utf-8">
  <meta name="viewport" content="width=device-width, initial-scale=1, viewport-fit=cover">
  <meta http-equiv="Content-Security-Policy" content="default-src 'self'; script-src 'self' 'wasm-unsafe-eval' 'unsafe-eval' 'unsafe-inline'; style-src 'self'; style-src-attr 'unsafe-inline'; img-src 'self' https: data: blob: http://localhost:* http://127.0.0.1:*; media-src 'self' https: blob: http://localhost:* http://127.0.0.1:*; connect-src 'self' https: ipc: http://ipc.localhost http://localhost:* http://127.0.0.1:*; font-src 'self'; worker-src 'self' blob:; frame-src 'self'; manifest-src 'self'; object-src 'none'; base-uri 'self'; form-action 'self'">
  <title>OpenTubeX</title>
  <link rel="stylesheet" href="styles.css">
  <script type="module" src="player-bridge.js"></script>
  <script type="module">
    import init from './opentubex-web.js';
    init('./opentubex-web_bg.wasm');
  </script>
</head>
<body></body>
</html>
HTML
verify_dist dist.new
rm -rf dist
mv dist.new dist
