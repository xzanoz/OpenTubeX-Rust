# Vendored bgutils-js 4.0.3

The PO-token bridge (`../../player-bridge.js`, `mintPoToken`) loads
three bgutils-js subpath builds by URL (`bgutilsUrls.botguard` /
`.utils` / `.webpo`). This folder is the pinned local copy the app
ships, so minting no longer loads remote code from a CDN at mint
time. `rust/crates/opentubex-web/build-dist.sh` copies this folder
(minus this README) into the frontend dist as `bgutils/`, and the
Tauri shell defaults `bgutilsUrls` to the app-local assets
`tauri://localhost/bgutils/<key>.js` (see
`rust/shell/src/po_token.rs`, `validate_bgutils_urls`).

## Origin

- Package: `bgutils-js` 4.0.3 (MIT, see `LICENSE`), the version
  `package.json` declares (`^4.0.3`) and `pnpm-lock.yaml` locks
  with integrity
  `sha512-nvhrzqRYqFcC3AJbf1fENc/jzyMk95wH9UC9ruQzTZCq+itYWuHi2a9leK/bC1lLfi+R4a28wJZxpD5KiTFf+w==`.
- Upstream: `LuanRT/BgUtils` tag `v4.0.3`, commit `f39a041`
  (Context7 `grep-code` on `LuanRT/BgUtils` at `v4.0.3` resolves
  to commit `f39a04173c6a`, package version 4.0.3).
- Scanned before vendoring: `~/workspace/repo-scans/youtubei-bgutils-2026-12-23.md`
  (2026-12-23, no Critical/High; the eval/BotGuard interpreter
  surface is the library's purpose, which is why minting runs in
  the shell's isolated webview).
- Copied 2026-12-24 from the existing local pnpm install of the
  same pinned version
  (`node_modules/.pnpm/bgutils-js@4.0.3/node_modules/bgutils-js`
  in the sibling OpenTubeX checkout, whose lockfile carries the
  identical integrity hash). No other version was downloaded and
  no package was installed for this vendoring.

## Layout and local changes

`core/*.js`, `utils/*.js`, and `LICENSE` are byte-identical to the
package's `dist/core/`, `dist/utils/`, and `LICENSE` (verified with
`cmp` at copy time; their trailing `sourceMappingURL` comments
stay, the `.map` files are not shipped). The three top-level files
are the package's `dist/exports/{botguard,utils,webpo}.js` shims
with only the relative paths rewritten (`../core/...` becomes
`./core/...`) plus a provenance comment, so the subpaths can sit
flat as `bgutils/<key>.js` in the dist, the canonical app-local
asset names the shell validates. Nothing else was edited.

Exports, checked by importing each shim in Node:
`botguard` gives `BotGuardClient` (plus `descrambleChallenge`,
`getChallenge`, `parseChallengeData`), `utils` gives `buildURL`
and `GOOG_API_KEY` (plus the other helpers/constants), `webpo`
gives `WebPoMinter` (plus the cold-start token helpers). Those are
the names `mintPoToken` destructures.

## SHA-256

```text
c490a2dea8455e849e336fd0ec56dab9031da56d96f0005fc5a00893a3781db7  botguard.js
1b43c6946a368c803072f93217138e0a7b007d7af9ba625abf431c51af7d28f0  utils.js
2b77fff918b4838d7c8a9c22837d15b66901bd732b203f72be5c8dc743d1ee5e  webpo.js
0d0b4b2453d40cacfc431c75c8c05fb6fe9f96a6b30bafdd389b7089d4675f9a  core/BotGuardClient.js
a83b67567bb624f584a1f65492a6443eacd947f317e407d2c77a423480f7011e  core/ChallengeFetcher.js
7f63871feaf6de8a8aafc7f8d052c651acde906dba52cf4780806002c3f13e1a  core/WebPoMinter.js
da63127ec4ecd770a1359e5acfdc31f1bc9bcafd5e44483d0a8eae1310698b7b  utils/EventEmitterLike.js
9da6c808c288d569c86a26a8cd23f8acc74c3db0218cc5ec9aa84bba320ebd2f  utils/constants.js
afb157463b50450146c608efb73162f4d8a7d2a792370013a965f93ae2a28ba8  utils/helpers.js
01ae2a5b120382f9a648ced7ee8507493a134f216d100fc61600c6c9738235d2  utils/types.js
69bb14fee2d102583d6cccdf1e0e2ced4d2bbfd3c42b172e0a9f4e32a9c48c88  LICENSE
```

Verify with `sha256sum -c` on the block above from this folder
(this README itself is not listed).

## Updating

Bumping bgutils-js is a deliberate change: scan the new version
first, replace this folder from that scanned copy, refresh the
checksums and this origin note, and bump `BGUTILS_VERSION` in
`rust/shell/src/po_token.rs` plus the `package.json` pin together.
