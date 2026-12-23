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
# dist/index.html must match index.html beside this script (exactly
# one meta each, parsed directives, no wildcard script/style/etc.
# source), so the heredoc below cannot drift from the Trunk source
# and a jointly weakened CSP cannot pass on substrings alone.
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
    if dist.resolve() not in p.resolve().parents:
        # Same rule as check_ref: a fixed file symlinked out of
        # dist/ serves from the repo root but is not shipped.
        problems.append(f"dist/{rel} symlinked outside dist/")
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
    # Browsers treat "\" as "/" in URLs; a backslash ref can point
    # somewhere the filesystem check below would not look.
    if "\\" in ref:
        problems.append(f"{where} references with backslash: {ref}")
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
    html = index.read_text()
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
    refs += re.findall(
        r"\b(?:from|import|init|fetch|importScripts)\s*\(?\s*"
        r"['\"`]([^'\"`]+)['\"`]", html)
    refs += re.findall(
        r"\bnew\s+(?:URL|Worker)\s*\(\s*['\"`]([^'\"`]+)['\"`]", html)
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
    vp = dict(part.strip().split("=", 1)
              for part in (viewport or "").split(",") if "=" in part)
    if (vp.get("width") != "device-width"
            or vp.get("initial-scale") not in ("1", "1.0")
            or vp.get("viewport-fit") != "cover"):
        problems.append("dist/index.html viewport lacks width=device-width, "
                        "initial-scale=1, or viewport-fit=cover")
    # Parse directives, not substrings: "default-src 'self'" inside
    # another directive, or both files drifting to a wildcard
    # script-src together, must not pass.
    directives = {}
    for part in (csp or "").split(";"):
        tokens = part.split()
        if tokens:
            directives[tokens[0]] = tokens[1:]
    for directive, want in (("default-src", ["'self'"]),
                            ("object-src", ["'none'"]),
                            ("base-uri", ["'self'"])):
        if directives.get(directive) != want:
            problems.append(f"dist/index.html CSP {directive} is not {' '.join(want)}")
    script = directives.get("script-src", [])
    if ("'self'" not in script or "'wasm-unsafe-eval'" not in script
            or any(s in script for s in ("*", "http:", "https:"))):
        problems.append("dist/index.html CSP script-src lacks 'self' / "
                        "'wasm-unsafe-eval' or allows a wildcard/scheme source")
    for directive in ("style-src", "font-src", "worker-src",
                      "frame-src", "manifest-src", "form-action"):
        if "*" in directives.get(directive, []):
            problems.append(f"dist/index.html CSP {directive} allows *")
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

for css in sorted(dist.glob("*.css")):
    text = css.read_text()
    refs = re.findall(r"url\(\s*['\"]?([^'\")]+)", text)
    refs += re.findall(r"@import\s+['\"]([^'\"]+)['\"]", text)
    for ref in refs:
        check_ref(ref, f"dist/{css.name}")
for glue in sorted(dist.glob("opentubex*.js")):
    text = glue.read_text()
    for ref in re.findall(r"new URL\(\s*['\"`]([^'\"`]+)['\"`]", text):
        check_ref(ref, f"dist/{glue.name}")
    # Static, side-effect, and dynamic imports of local files,
    # plus relative fetch/worker loads, any quote style.
    for ref in re.findall(
            r"\b(?:from|import|fetch|importScripts)\s*\(?\s*"
            r"['\"`](\.[^'\"`]+)['\"`]", text):
        check_ref(ref, f"dist/{glue.name}")
    for ref in re.findall(
            r"\bnew\s+Worker\s*\(\s*['\"`](\.[^'\"`]+)['\"`]", text):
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
