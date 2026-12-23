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
  src=../../../node_modules/shaka-player/dist/shaka-player.ui-es2021.js
  if [ -f "$src" ]; then
    cp "$src" dist/shaka-player.js
    return
  fi
  patch="$PWD/../../../patches/shaka-player@$SHAKA_VERSION.patch"
  tmp=$(mktemp -d)
  curl -fsSL -o "$tmp/shaka.tgz" \
    "https://registry.npmjs.org/shaka-player/-/shaka-player-$SHAKA_VERSION.tgz"
  python3 -c 'import hashlib,sys; sys.exit(hashlib.sha512(open(sys.argv[1],"rb").read()).hexdigest() != sys.argv[2])' \
    "$tmp/shaka.tgz" "$SHAKA_SHA512" || {
      echo "shaka-player $SHAKA_VERSION tarball sha512 mismatch" >&2
      rm -rf "$tmp"; exit 1
    }
  tar -xzf "$tmp/shaka.tgz" -C "$tmp" package/dist/shaka-player.ui-es2021.js
  (cd "$tmp/package" && git apply \
    --include='dist/shaka-player.ui-es2021.js' "$patch")
  cp "$tmp/package/dist/shaka-player.ui-es2021.js" dist/shaka-player.js
  rm -rf "$tmp"
}
if [ "${1:-}" = "--shaka-only" ]; then
  mkdir -p dist
  copy_shaka
  exit 0
fi

export PATH="$HOME/.cargo/bin:$PATH"
export CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-1}"

cargo build --manifest-path ../../Cargo.toml -p opentubex-web \
  --target wasm32-unknown-unknown --release

rm -rf dist
mkdir -p dist
wasm-bindgen --target web --out-dir dist --out-name opentubex-web \
  ../../target/wasm32-unknown-unknown/release/opentubex-web.wasm
cp styles.css dist/
cp ../../bridge/player-bridge.js dist/
copy_shaka
cp -R ../../../static dist/static
cat > dist/index.html <<'HTML'
<!DOCTYPE html>
<html lang="en">
<head>
  <meta charset="utf-8">
  <meta name="viewport" content="width=device-width, initial-scale=1">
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
ls -la dist
