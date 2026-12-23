#!/bin/sh
# Rebuild the local web dist for the real-browser gate, without Trunk.
# index.html in this folder is Trunk markup; when trunk is installed,
# `trunk build --release` in this folder produces the same layout.
# This script is the no-trunk path actually used on the VM: cargo +
# wasm-bindgen CLI (must match the wasm-bindgen version in rust/Cargo.lock).
#
# Result: dist/{index.html,styles.css,player-bridge.js,
#               opentubex-web.js,opentubex-web_bg.wasm,static/...}
# Serve for the browser gate (from the repository root):
#   python3 -m http.server 8765 --bind 127.0.0.1
#   http://127.0.0.1:8765/rust/crates/opentubex-web/dist/
#   http://127.0.0.1:8765/rust/bridge/test-harness.html
set -eu
cd "$(dirname "$0")"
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
  <script src="player-bridge.js"></script>
  <script type="module">
    import init from './opentubex-web.js';
    init('./opentubex-web_bg.wasm');
  </script>
</head>
<body></body>
</html>
HTML
ls -la dist
