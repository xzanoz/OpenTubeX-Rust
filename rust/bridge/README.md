# Thin JS bridge (phase 7)

Decision by Zan, 2026-12-22 (see `RUST-MIGRATION.md` phase 7): the Rust
port keeps exactly one thin, documented JavaScript bridge containing only

1. Shaka Player DASH/HLS playback,
2. the Innertube/youtubei.js extractor,
3. PO-token/BotGuard handling.

The target is for the logic around it to live in Rust: UI and
controls, SponsorBlock, settings,
quality/caption/audio policy, Innertube response parsing, network
filters, error recovery policy, and playback state. The first-party
JavaScript that does live in the bridge is only what must run inside
the page next to those libraries: the Shaka SABR manifest parser and
segment scheme plugin (including UMP segment extraction and the
init/index segment parse), the external-media element mount, and the
plain-data translation layer described below. This bridge is the
intended end-state boundary for those three libraries; that does not
make the port finished or "full Rust", and the live gates below stay
open. New logic goes in Rust by default; growing this surface needs a
deliberate decision, recorded here.

Current status (2026-12-25, HEAD `9623740`):

- Labels refreshed to HEAD `9623740`: bridge tests 224/224 in total
  across `rust/bridge/*.test.mjs` (mock and offline harness tests,
  not live proof), with web 475 and net 197 recorded in
  `RUST-MIGRATION.md`. No CI result for `9623740` is confirmed here
  (the CI check was rate-limited), so nothing at this HEAD is
  claimed green. All five P0s in `RUST-MIGRATION.md` stay open,
  yt.nazuaf.com has not been switched to the Rust build, YouTube
  stays in front with the external platforms behind the one
  "Platform lain" menu, and watching needs no account.

- `bgutilsUrls` is filled locally by the Rust app, not fetched from a
  CDN and not left for the user to configure: `bgutils_urls_config`
  and `sabr_mint_request` in
  `rust/crates/opentubex-web/src/app.rs` merge the watch document,
  the settings carrier, and any host injection per key, and on plain
  web fill each missing key with the vendored `./bgutils/<key>.js`
  asset. Remote URLs are refused (see "PO token" below).
- SABR decode is proven in headless Chromium, not just segment
  fetch: real segments appended through Shaka and decoded,
  `currentTime` 2.398 s, `playbackProven: true`,
  `STREAM_PROTECTION_STATUS` 2 (attestation pending). That is under
  60 seconds, not a phone, and not the packaged app.
- External fetch answered anonymously in the one run exercised on
  2026-12-24 (not a standing guarantee, and not desktop render or
  playback proof): Twitch home/channel, Odysee search/resolve/channel,
  and SoundCloud, Bilibili, Dailymotion, PeerTube, and media.ccc.de
  channel fetches (details at the end of this file). Rumble answered
  a Cloudflare browser check and is not proven from this network.
- Still manual-pending, unchanged by the above: the phone/browser
  gate and its five plain-web-phone manual items (player items on a
  non-SABR source), the external route and `loadExternal` mount in
  the dist app, and, on the separate shell surface, mint plus a
  real SABR video watched at least 60 seconds in the packaged
  shell (plain web has no UMP hook, so that item cannot be run in
  a phone browser). No automated result in this file flips those.

`player-bridge.js` is a plain ES module. It bundles no library: the
caller hands it the library builds the app ships, as a host object, a
page global, or a URL the bridge pulls in with dynamic `import()`. It
also sets `window.OpenTubeXBridge` for hosts that load it as a page
script.

Library versions are the ones the app already pins in `package.json`;
the bridge is written against them and must be rechecked on upgrades
(for shaka-player, also follow the upgrade checklist in
`src/renderer/components/FtShakaVideoPlayer/README.md`):

| Library | Version | Loaded from | Shipped how today |
| --- | --- | --- | --- |
| shaka-player | `^5.3.7` (locked 5.3.7, patched) | `shakaUrl` | Vendored into the web dist as `shaka-player.js` by `build-dist.sh` (see "Updating a vendored or pinned bundle") |
| youtubei.js | `^18.3.0` (locked 18.3.0, patched) | `library` / `globalName` / `youtubeiUrl` / `window.OpenTubeXYoutubei` | Not bundled in the dist and not loaded by the Rust app yet; only the harnesses load it (CDN in `test-harness.html`, scratch install in `youtubei-harness.mjs`) |
| bgutils-js | `^4.0.3` (locked 4.0.3) | `bgutilsUrls.botguard` / `.utils` / `.webpo` | Vendored at `rust/bridge/vendor/bgutils-js-4.0.3/`; `build-dist.sh` syncs it to `dist/bgutils/`, shell defaults to app-local assets and rejects remote URLs |

So "the bridge bundles no library" is about `player-bridge.js`
itself. Two library builds are vendored into the shipped dist today
(Shaka, and bgutils-js 4.0.3 from
`rust/bridge/vendor/bgutils-js-4.0.3/`, synced to `dist/bgutils/`);
youtubei.js is pinned but not vendored yet and still arrives from
outside the dist. Do not describe youtubei.js as vendored until a
scanned bundle actually lands in the dist.

## How Rust calls it

The Rust/WASM UI (Leptos) loads the module once, then calls
`window.OpenTubeXBridge` through `wasm-bindgen`/`js_sys` externs (or the
Tauri shell evaluates the same calls in the webview). Rules that keep
the boundary clean:

- Only plain JSON-serializable values cross. Rust never receives a
  Shaka or youtubei.js object; tracks, state, errors and Innertube
  payloads are plain data.
- All player/video events go to the single `onEvent(type, detail)`
  callback Rust passes to `createPlayer`. Rust owns the state machine
  that reacts to them.
- Transport is Rust's: pass `fetch` to `createExtractor` and
  `requestFilter`/`responseFilter` to `createPlayer` when Rust must
  intercept requests (proxy, googlevideo host fallback, caption
  translation, silence skipping). The bridge only registers them.
- PO-token minting must run in an isolated webview/session with no user
  data, exactly as the Electron main process did in
  `src/main/poTokenGenerator.js`. The bridge cannot isolate itself; the
  host provides the isolation and the queueing/expiry policy around
  `mintPoToken` / `mintFromAttestation` / `discardAttestation`.

## Surface

### Player: `createPlayer({ shakaUrl, video, config?, onEvent?, requestFilter?, responseFilter? })`

Mirrors what `FtShakaVideoPlayer.vue` uses. Resolves to a handle:

- `load(url, startTime?, mimeType?)`, `unload()`, `destroy()`
- `loadSabr(manifest, { sabrData, startTime?, ... })`: YouTube SABR
  playback. The bridge registers its manifest parser
  (`application/sabr+json`) and segment scheme plugin with Shaka and
  extracts init/media segments from the raw UMP response a host hook
  returns for one `VideoPlaybackAbrRequest` POST. The hook is
  `options.sabrUmpRequest` on `createPlayer` (or per load), but the
  Rust host passes only `{ shakaUrl, video, onEvent }` and `send()`
  commands are JSON, so the host normally injects it out of band:
  `OpenTubeXBridge.setSabrUmpRequest(fn)` (clear with `null`) or
  `window.OpenTubeXHost.sabrUmpRequest`. Injection is resolved per
  segment request, so injecting after `createPlayer`/`loadSabr` still
  works; explicit options win over the injected hook, a legacy
  `options.sabrSetup` still registers everything itself (and receives
  the resolved hook as `ctx.sabrUmpRequest`), and with no hook at all
  segment requests reject `player/sabr-unsupported` naming the
  injection points.

  The hook contract is plain data in, raw bytes out. Each segment
  request calls `sabrUmpRequest(request, { signal, progressUpdated })`
  with `{ scheme, uri, formatId, format, isInit, streamKind,
  sequenceNumber, startTimeMs, resolution, videoFormatId, url,
  method, headers, body, requestType, innertubeClientVersion,
  clientInfo, poToken, ustreamerConfig, sabrData }` (the session
  inputs from `sabrData`, plus `X-Youtube-Client-Version` in
  `headers` when a client version is known). It resolves to the raw
  UMP response for one `VideoPlaybackAbrRequest` POST, as bytes or
  `{ data, uri?, headers?, timeMs? }`; the bridge extracts the wanted
  init/media segment, caches complete segments sent ahead in the same
  response, and reports session signals (`sabr:attestation-pending`,
  `sabr:attestation-required`, `sabr:stream-protection`,
  `sabr:redirect`, `sabr:reload-player`, `sabr:error`, `sabr:backoff`)
  through `onEvent` with no URL or token in the detail. Redirect,
  backoff, playback-cookie and context state stay with the hook: a
  response carrying no complete wanted segment rejects
  `player/operation-failed` naming the session answer, and the host
  applies it and retries its POST. `options.sabrSegmentRequest` is
  the alternative for a host that already extracts segments; it wins
  over `sabrUmpRequest` and resolves to finished segment bytes.

  Plain web versus shell differs only in who injects the hook. The
  Tauri shell injects `window.OpenTubeXHost.sabrUmpRequest` into every
  renderer (`ump_host_injection_script` in `rust/shell/src/lib.rs`):
  it forwards the request object to the shell `sabr_ump_request`
  command, which owns the POST, the googlevideo host allowlist and
  the size caps, and returns the raw UMP as a `Uint8Array`. An
  already-injected hook wins over the shell script, `window.__TAURI__`
  is resolved at call time, and the shell wrapper takes only the
  request, so bridge aborts reject the Shaka operation without
  cancelling the shell POST already in flight. The plain web build
  ships no injector: with no `setSabrUmpRequest(fn)`, no
  `window.OpenTubeXHost.sabrUmpRequest` and no explicit option, the
  manifest still registers but every segment request rejects
  `player/sabr-unsupported`. A non-function injected value rejects
  the same way, naming the bad injection. `setSabrUmpRequest(fn)`
  wins over `window.OpenTubeXHost.sabrUmpRequest` when both exist.

  VOD segment references come from measured plain data or from the
  init/index document. The bridge parser is VOD-only (a live manifest
  rejects `player/sabr-unsupported`). When the host supplies the raw
  init/index document (below), the bridge does parse it:
  `parseSabrSegmentIndex` reads MP4 `sidx` references or WebM
  CuePoints (with the init segment's Info for durations) into segment
  sequence/start/end times, and rejects a malformed or unsupported
  index instead of estimating. Each format otherwise supplies
  either measured `format.segments` (`[{ startTime, endTime,
  sequenceNumber?, startTimeMs? }]`, seconds) or a
  `segmentDurationSec`/`targetDurationSec` the bridge tiles into
  estimated references; with neither, the format rejects
  `player/sabr-unsupported` instead of inventing reference times.
  The measured list is the Rust-built equivalent of the same parse:
  `InitIndex` in `opentubex-net` slices `initRange`/`indexRange`
  (inclusive byte ranges) and parses the index, `sidx` references for
  MP4 and CuePoints for WebM, into segment sequence/start/end times
  (`InitIndex::apply_to`); `vod_segment_layout` in the web crate
  validates the container kind and ranges from the raw format. The
  raw init/index document itself reaches the bridge as
  `sabrData.initIndexDocuments` (base64 `data`/`dataBase64` so it
  crosses JSON, or raw bytes in-process) or through
  `options.sabrInitIndexRequest`; the scheme plugin answers Shaka
  `&init` requests from it, and with no document source and no hook
  the init request rejects instead of inventing bytes.
- `play()`, `pause()`, `seek(seconds)`, `setVolume(v)`, `setMuted(b)`,
  `setPlaybackRate(rate)`, `setLoop(b)`, `retryStreaming()`, `goToLive()`
- `getState()`: `currentTime`, `duration`, `paused`, `ended`, `seeking`,
  `readyState`, `volume`, `muted`, `playbackRate`, `loop`, `videoWidth`,
  `videoHeight`, `buffered[]`, `seekRange`, `isLive`, `isDynamic`,
  `isBuffering`, `manifestType`
- Quality: `getVariantTracks()`, `selectVariantTrack(id, clearBuffer?)`,
  `setAutoQuality(enabled)` (ABR on/off)
- Audio: `getAudioTracks()`, `selectAudioTrack(id)`
- Captions: `getTextTracks()`, `selectTextTrack(id | null)` (returns
  `false` for an unknown id without touching the active track; `null`
  turns captions off), `addTextTrack(url, language, kind?, mimeType?,
  label?)`, `setSubtitleDelay(seconds)`
- `configure(pathOrConfig, value?)`, `getConfiguration()`, `getStats()`
  for the Shaka config the renderer set (ABR restrictions, streaming,
  text displayer). Values are decided in Rust.

Track lists are plain views (`id`, `active`, dimensions, bandwidth,
codecs, language, label, roles, ...); selection is by `id`.

Events delivered to `onEvent`: Shaka `loading`, `loaded`, `buffering`
(detail `{ buffering }`), `error` (detail `{ error: { severity,
category, code, data, message } }`), `variantchanged`, `adaptation`,
`textchanged`, `trackschanged`, `configurationchanged`,
`segmentappended`, `timeandseekrangeupdated`, `canupdatestarttime`,
networking `retry` (same error detail), and video element events
prefixed `video:` (`play`, `pause`, `playing`, `waiting`, `ended`,
`seeking`, `seeked`, `timeupdate`, `ratechange`, `volumechange`,
`loadedmetadata`, `error`).

Failures reject with `BridgeError` codes `player/invalid-argument`,
`player/library-missing` (the `shakaUrl` import failed),
`player/library-invalid` (no `shaka.Player`), `player/init-failed`
(polyfill/`attach`/`configure`; the half-built player is destroyed) and
`player/operation-failed` (`load`/`unload`/`destroy`/`addTextTrack`).

Not in the bridge: the Shaka UI overlay and controls (Rust renders its
own), caption styling policy, quality/caption/audio choice policy,
SponsorBlock, chapters, thumbnails, VR, fullscreen/PiP handling, and
every request/response filter implementation. Those were renderer
logic around Shaka and stay Rust.

### Extractor: `createExtractor({ library?, globalName?, youtubeiUrl?, withPlayer?, language?, location?, safetyMode?, clientType?, generateSessionLocally?, fetch?, evalShim?, poToken?, poTokenHook? })`

Mirrors `createInnertube` in `src/renderer/helpers/api/local.js`,
including `enable_session_cache: false` so sessions are not linked.
The youtubei.js library is resolved in this order:

1. `library`: a host-loaded namespace (`{ Innertube, Platform, ... }`),
   a default export wrapping one, or the `Innertube` class alone.
2. The page global named by `globalName`, in any of those shapes.
3. `youtubeiUrl` via dynamic `import()`, accepting a namespace or
   default export and falling back to the global a UMD build lands on
   (`globalName`, else `window.OpenTubeXYoutubei`).
4. The default global `window.OpenTubeXYoutubei`.

`language`, `location`, `safetyMode`, `clientType`,
`generateSessionLocally` (default `true`), `fetch` and `withPlayer`
map to the youtubei.js session options (`lang`, `location`,
`enable_safety_mode`, `client_type`, `generate_session_locally`,
`fetch`, `retrieve_player`); `poToken` maps to
`SessionOptions.po_token`. `evalShim` replaces `Platform.shim.eval`
(local.js installs its player-script evaluator there). It is required
for deciphering: youtubei.js 18's default evaluator throws "must
provide your own JavaScript evaluator". The native evaluator is
`data => new Function(data.output)()` — youtubei.js appends a
top-level `return process(n, sp, s)` to the extracted player script,
so evaluating it as a function body returns the `{ sig, n }` result.
The same function works in Node and in the browser; in the browser it
needs a CSP allowing eval, so run it in the isolated webview.
`youtubei-harness.mjs` passes it explicitly. A library without
`Platform.shim` rejects `evalShim` as invalid.

PO tokens: `poTokenHook` is `async (videoId, { context }) => token`.
Without it, a `poTokenHook`, `getPoToken` or `mintPoToken` function on
the library is used, in that order. The handle exposes
`hasPoTokenHook` and `getPoToken(videoId)` (the hook's token, or
`null` when there is no hook).

Resolves to a handle:

- `execute(endpoint, payload)`: raw Innertube call, always unparsed
  (`parse: false`), resolves to the response JSON. This is the main
  entry point; Rust parses.
- `getBasicInfo(videoId, { client?, poToken?, skipPoTokenHook? })`:
  `{ playabilityStatus, basicInfo, captions, dashManifestUrl,
  hlsManifestUrl, formats, adaptiveFormats, streamingData }`. An
  explicit `poToken` wins over the hook and is passed as `po_token`;
  `skipPoTokenHook` disables the hook for that call. When `withPlayer`
  is set, DASH/HLS/server-ABR manifest URLs and signature-ciphered
  format URLs are deciphered with the retrieved player script.
  `formats` and `adaptiveFormats` are plain views (camelCase
  primitives plus the resolved `url`, `null` when there is none);
  `streamingData` is the youtubei.js streaming data with its URLs
  deciphered in place.
- `decipher(url)`, `getSignatureTimestamp()`, `getContext()` (session
  context, needed for PO-token minting).
- `search`, `getChannel`, `getPlaylist`, `getComments`, `getHashtag`,
  `getPost`: the local.js entry points, returning the raw page payload
  under youtubei.js's parsed result, for Rust to parse. `resolveURL`
  goes through `execute('/navigation/resolve_url', ...)`.
- `getSearchSuggestions(query)`, `translate(text, targetLanguage)`:
  already plain results from youtubei.js.

Failures reject with `BridgeError` (also on `OpenTubeXBridge`), whose
JSON form is exactly `{ name, code, message }`. Codes:
`extractor/library-missing` (no library found or the URL failed to
load), `extractor/library-invalid` (a library without
`Innertube.create`, or `evalShim` without `Platform.shim`),
`extractor/init-failed` (`Innertube.create` failed or returned no
session), `extractor/invalid-argument`, `extractor/po-token-failed`
(the hook threw), `extractor/request-failed` (`execute`, `decipher`
and `getBasicInfo` failures), and `extractor/no-player` (deciphering
without a retrieved player script). The page methods (`search`,
`getChannel`, `getPlaylist`, `getComments`, `getHashtag`, `getPost`,
`resolveURL`, `getSearchSuggestions`, `translate`) validate their
arguments (`extractor/invalid-argument`) and wrap failures as
`extractor/request-failed` the same way.

`player-bridge.test.mjs` covers this surface with 61 tests against
mock youtubei.js, shaka-player and bgutils-js libraries plus a fake
media element (`node --test rust/bridge/player-bridge.test.mjs`,
including the harness `--json` mode below against a mock library in
the pinned dist layout, and the PO-token `globalObject` fallback
described below). The real youtubei.js/bgutils-js builds were
exercised anonymously in Node on 2026-12-23, and SABR segments
decoded for real in headless Chromium on 2026-12-24 (`currentTime`
2.398 s, `playbackProven: true`, `STREAM_PROTECTION_STATUS` 2; see
"Node harness live result" below). That decode is not 60 seconds or
more, not a phone, and not the packaged app; those stay unproven.

Not in the bridge: parsing/normalizing any Innertube payload, feed and
comment shaping, watch-page scraping policy, client fallback policy
(WEB/VISIONOS/WEB_EMBEDDED choices), caching, and request diagnostics.
The bridge only creates the session, executes, and deciphers.

### PO token: `mintPoToken({ bgutilsUrls, videoId, context, initialAttestationData, ytConfig })`

Port of `src/botGuardScript.js`: fetches the BotGuard challenge if
needed, runs the interpreter, snapshots, exchanges for an integrity
token, and mints a content-bound PO token. The minter is kept in module
state, mirroring `src/main/poTokenGenerator.js`:

`bgutilsUrls` (`{ botguard, utils, webpo }`) resolves per key: an
explicit option wins, a missing key falls back to the host injection
`window.OpenTubeXHost.bgutilsUrls`, and all three must end up
non-empty strings or the call rejects `po-token/invalid-argument`
before any import. Each must also be the vendored app-local asset
for its own module (`bgutils/<key>.js`: the shell's
`tauri://localhost` / `http://tauri.localhost` / `asset://localhost`
spellings, the plain-web dist's relative or root-relative path, or a
local `file:` copy of that layout for the Node harness); the bridge
itself refuses any remote or inline URL (the old esm.sh CDN pin,
`data:`, `blob:`) with the same code, so no caller can make minting
load remote code. Who injects depends on the host. The Tauri shell
injects a frozen `window.OpenTubeXHost.bgutilsUrls` (the pinned
bgutils-js 4.0.3 app-local assets) only into its isolated minting
window, and the generate payload carries the same shell-validated
URLs, so the injection is a fallback there, not a second source. The
shell renderer gets no `bgutilsUrls` injection, but `bgutilsUrls`
is filled locally either way: `sabr_mint_request` and
`bgutils_urls_config` in `rust/crates/opentubex-web/src/app.rs`
merge document, then settings, then any host injection per key,
the watch document itself defaults all three keys to the local
`./bgutils/<key>.js` assets when no local source survives, and on
plain web `app.rs` fills each missing key from that same
vendored `dist/bgutils/` build, so a mint request needs no remote
source and no configuration. In the shell, the mint window's
validation defaults missing keys to its app-local assets and
refuses remote URLs; a partial local set stays partial rather than
inventing the other keys' base.
bgutils-js 4.0.3 is vendored at
`rust/bridge/vendor/bgutils-js-4.0.3/` and synced to
`dist/bgutils/`; the shell defaults to those app-local assets and
rejects remote URLs in the mint window.

`initialAttestationData` is the raw watch-page attestation (the
`window.ytAtN(...)` object a shell/bridge merge lifted; a bare
`/player` answer does not carry it), passed verbatim. The bridge
requires `initialAttestationData.R` to be an object with
`R.bgChallenge`. When the challenge carries an interpreter URL
(`bgChallenge.interpreterUrl`, protocol-relative URLs pinned to
HTTPS), the bridge loads it directly and `program`/`globalName` run
it. When it carries none, the bridge refreshes the challenge itself:
one POST to
`https://www.youtube.com/youtubei/v1/att/get?prettyPrint=false&alt=json`
with `{ engagementType: 'ENGAGEMENT_TYPE_UNBOUND', eacrToken:
initialAttestationData.T, context }`, visitor/client-version headers
from `context.client`, and `credentials: 'omit'`; a non-OK answer or
a refreshed challenge still missing the interpreter URL rejects
`po-token/challenge-failed` with the status only, never the response
body. Rust validates the same shape earlier (`raw_attestation` in the
web crate names the missing piece: no `R.bgChallenge`, an interpreter
URL without `program`/`globalName`, or neither URL nor `T` token),
and malformed attestation stays absent from the watch document
instead of reaching the mint.

- `mintFromAttestation(videoId)`: mint from the current attestation
  without a new BotGuard run; `null` when there is none or it has
  expired (the kept minter carries the GenerateIT lifetime, counted
  from the start of the run; a lifetime already spent is not kept).
- `poTokenValidForSecs()`: attestation lifetime from the last run.
- `discardAttestation()`: drop it (e.g. after a proxy/IP change).
- `schedulePoTokenRemint({ videoId, onToken, onError?, mint?,
  intervalMs?, delayMs?, validForSecs?, leadSecs? })` /
  `cancelPoTokenRemint()`: one re-mint timer at a time (scheduling
  again replaces it; cancelling during an in-flight mint drops that
  token). The token goes only to the host's `onToken` callback, never
  to a log, event, or error. No Rust caller uses this yet: the Tauri
  shell runs its own host timer in `rust/shell/src/po_token.rs`, so
  which timer is authoritative is still the host's decision, not the
  bridge's.

`BotGuardClient.create` gets as `globalObject` whichever object
actually holds the interpreter VM under the challenge's `globalName`:
`window` in a browser, `globalThis` in the jsdom harness, where
`window` is a separate object and the interpreter lands on
`globalThis`. Both branches are covered by a mock test.

Failures reject with `BridgeError` codes `po-token/invalid-argument`
(checked before any import, so a bad call never starts a BotGuard run),
`po-token/library-missing`, `po-token/library-invalid`,
`po-token/challenge-failed` and `po-token/mint-failed` (including
running without a `window`). `mintFromAttestation` validates its
`videoId` the same way and still resolves `null` when there is no
attestation; it never starts a mint on its own.

Not in the bridge: session isolation, queueing, proxy routing, and
deciding when a token is needed or which re-mint timer runs. The host
(Rust/Tauri) owns those, as the Electron main process did; the bridge
only offers the timer above when a host asks for it. On macOS the
shell's `macos-proxy` feature is now default-on
(`default = ["macos-proxy"]` in `rust/shell/Cargo.toml`, macOS 14+
guard), so proxied mint windows need no opt-in build; a real-Mac
run is still unproven.

### Rust command channel: `attachPlayer(player | null)`, `onEvent(handler | null)`, `emitEvent(type, detail)`, `send(json)`

The `opentubex-web` player state machine talks to the bridge in JSON
strings: commands (`load`, `play`, `pause`, `seek`, `setRate`,
`setVolume`, `setQuality`, `setCaption`, `stop`, mirroring
`BridgeCommand` in `player.rs`) go in through `send`, events come out
through the `onEvent` handler as one JSON string each. `send` applies
`muted` with `setVolume`, honors `autoplay` on `load`, matches caption
label and language together when both are given, and resolves `false`
when a quality/caption pick matches no track. Malformed JSON, unknown
commands and bad fields reject as `bridge/invalid-argument`; sending
with nothing attached rejects as `bridge/no-player`. The one
exception is `{"type":"browserGate","sampleMs":2000}` (also
`window.OpenTubeXBridge.browserGate({ sampleMs: 2000 })`): the
phone-plus-player gate report below, which runs even with no player
attached so a broken attach still reports. Its `passed` is always
`false`, its verdict tops out at
`live-playback-observed-manual-pending` (and only when the viewport
check passes as a phone-sized touch viewport on a phone-sized
screen (screen short side <= 480 CSS px; a narrow window on a
tablet/laptop screen is not a phone, and neither is a client
reporting itself desktop -- `userAgentData.mobile` false or a
Windows/Macintosh/CrOS/X11 user agent -- since display scaling
can shrink a touchscreen laptop's screen into phone range in
CSS pixels) with no horizontal
overflow and zoom reset, the page is visible, the sampled
position advances at roughly playback speed on both the player
state and the page's actual `<video>` element at the same
position, that element is rendered at a watchable size
(connected, at least 96x54 CSS px, intersecting the viewport,
not `display:none`/`visibility:hidden`/`opacity:0`; an advancing
hidden, 1px, detached, or offscreen element is classified
`video-element-not-rendered`), the attached player is the one `createPlayer`
returned (any other attached or passed-in player is named in
`overridesUsed` and caps the verdict at
`live-playback-observed-with-overrides-manual-pending`), and the
state carries a real video frame; a desktop window, a one-frame creep,
a seek jump, an unsampled single snapshot (`sampleMs: 0`,
classified `playing-snapshot-not-sampled`), advancing audio
with no video frame, or a hidden page caps it at
`ready-for-manual-check`; a page that does not report a secure
context is `blocked`), its SABR part is an offline
mock labeled `countsAsLivePlayback: false`, and `manualPending`
lists the external-route item plus its six `manual:*` checks
(the skipped opt-in `shaka-probe-support` diagnostics check is
`not-run`, not a manual item owed),
split by surface (`surface` per check, `surfaces` in the report):
tap play, seek, quality/captions, fullscreen/rotate and
background/foreground are `plain-web-phone` items, provable in a
phone browser on a playable non-SABR source, while the real SABR
video watched at least 60 seconds is `shell-or-host-hook` only.
Plain web ships no UMP hook, so there SABR segments reject
`player/sabr-unsupported` by design; that rejection is the
expected plain-web outcome, neither that item passed nor failed,
and a phone run must not be spent trying to watch SABR in a plain
browser.

External media is the one place the bridge touches DOM beyond the
caller's `<video>`: `mountExternalMedia({ container, url, ... })`
creates the `<video>` (played through `createPlayer`/`loadExternal`)
or, for an embed, an `<iframe>` inside the container Rust hands it,
and `unmountExternalMedia()` / `getExternalMount()` tear it down and
report `{ kind, mimeType }`. Rust still owns the route, the
classification policy inputs, and when to mount or unmount; the
bridge only builds and removes the element it was asked for, and
external URLs never appear in its state or events.

## Browser gate harness (`test-harness.html`)

The mock tests above do not exercise a real browser. This gate is the
phone-viewport plus player check the parent runs before the web build
is called browser-verified. Preparing this page is not passing it:
automated items start as **not run**, human items start as
**manual-pending**, and only an actual run in a real browser
(phone-sized viewport, for example 360x740 or 390x844 with touch
enabled, console open) changes the automated ones. The gate JSON
(`window.__bridgeGate` on the harness page) always carries
`"passed": false`, a `verdict` that tops out at
`automated-observed-manual-pending`, and `manualPending` naming
every human item still owed; no button, run-all, or console call
flips `passed` (it is a non-writable `false` on the gate object),
the page refuses to mark a manual item itself, and publishing the
JSON forces any console-mutated manual status back to
`manual-pending`. The JSON also names its `page` (origin +
pathname, no query/hash), its `environment` (user agent,
secure-context flag, language, so an emulated desktop viewport or
an insecure LAN origin cannot read as a real-phone run), and,
once the dist check ran, a `dist` stamp (index bytes, wasm path /
bytes / last-modified); compare the wasm name/bytes against the
fresh `build-dist.sh --verify` output for the recorded HEAD
(`--verify` prints wasm name/bytes, file count, and total bytes,
not the index size or last-modified); a mismatch, or a stamp
missing wasm bytes/last-modified (which fails the dist check),
means the evidence cannot be bound to that HEAD. As does the dist-app
`browserGate`
report, so harness evidence and app evidence cannot be confused
in a copied block. `test-harness.test.mjs` guards this shape
offline (initial JSON, manual list, checklist, and runbook agree);
it runs no browser and proves nothing about a phone.
Only human evidence the parent records outside the page closes the
gate. Record the browser, device or emulation (an emulated viewport
is not a real phone; say which it was), viewport, date, and the page
log with the result; a green Node test or a `curl` 200 is not a
browser pass.

### Serve the dist and the harness from one origin

Rebuild the web dist from the current HEAD first, then serve the
repository root so the harness can reach
`../crates/opentubex-web/dist/` beside it. Evidence from a stale
dist proves nothing about HEAD, so record
`git rev-parse --short HEAD` with the gate evidence and rebuild
in full whenever HEAD has moved since the dist was built:
`--shaka-only` refreshes only the bridge copy and Shaka, not the
wasm, so it is not a rebuild from HEAD.

```sh
git rev-parse --short HEAD   # record this with the evidence
cd rust/crates/opentubex-web
./build-dist.sh            # full rebuild from HEAD (or: trunk build --release, then ./build-dist.sh --shaka-only)
./build-dist.sh --verify   # fails hard on a missing bridge/Shaka/locale/reference
cd ../../..
python3 -m http.server 8765 --bind 127.0.0.1
```

Then open both pages (not `file://`; module imports fail on CORS
there):

- Harness: `http://127.0.0.1:8765/rust/bridge/test-harness.html`
- App dist: `http://127.0.0.1:8765/rust/crates/opentubex-web/dist/`

On a real phone those URLs reach nothing by themselves:
`127.0.0.1` on the phone is the phone, not the desktop serving
the repo. Android: enable USB debugging, connect the phone, run
`adb reverse tcp:8765 tcp:8765` on the desktop, then open the
same `127.0.0.1` URLs in the phone browser; loopback stays a
secure context, which MSE/EME need. Attach remote DevTools from
the desktop (`chrome://inspect` for Chromium browsers on Android,
Safari Web Inspector on iOS) before running anything: a phone
browser has no console of its own, and the `browserGate` console
step below needs that attached console; without it that item
stays `manual-pending`. Plain `http://<LAN-IP>:8765` is not a
substitute: a LAN address over http is not a secure context (the
gate reports `secure-context` FAIL, MSE/EME/service workers may
be blocked), so that origin gives a layout-only look, never gate
evidence. An HTTPS origin with a certificate the phone trusts is
the other honest route.

Parent run, exact order (the harness page repeats this as its
runbook):

1. Reach the pages from the phone as above, set the phone
   viewport with touch, and attach the remote console before
   running anything.
2. On the harness page tap **Run automated gate checks**, then run
   the extractor and bgutils buttons separately (outside run-all).
   Copy the gate JSON on the page, or in that page's console:
   `copy(JSON.stringify(window.__bridgeGate, null, 2))`. Confirm
   `passed` is `false` and read `manualPending`; a full automated
   count is not a gate pass.
3. In the dist app at the same phone viewport, open a watch page,
   let the player load, tap play, then in the remote DevTools
   console attached to that phone page run
   `await window.OpenTubeXBridge.browserGate({ sampleMs: 2000 })`
   and copy the returned JSON whole. Running it on the harness page
   instead proves nothing about the app. Its `passed` is also
   always `false`.
4. Do every plain-web-phone `manual-pending` item by hand
   (checklist below; player items on a non-SABR source), screenshot
   Home and Watch (and the external route), and record each
   outcome with the two JSON blocks. The shell/desktop items
   (60-second real SABR watch, load comparison) are recorded
   separately from their own surface; they neither block nor pass
   the phone run.
5. Measure load against the old build with the script, never by
   claim: `node rust/bridge/gate-measure.mjs --new <dist URL>
   --old <old build URL> --runs 5 --head "$(git rev-parse HEAD)"
   --out gate-load.json`. Both URLs are plain, with no `?query`,
   `#fragment`, or userinfo: the script refuses those, because
   the report records origin + pathname only and a query build
   would read as the plain one. Its JSON also always carries
   `"passed": false`: Node fetch (HTML + same-origin assets,
   wasm included) is not a phone browser, and different origins
   are flagged in the output, as is comparing a build against
   itself (same origin + pathname after redirects and
   `/dist/` vs `/dist/index.html` included, a copy of the other
   build plus a dummy asset included), a stub-sized wasm, a
   computed load in an inline or fetched script (the dist
   bridge's own `import(url)` of its player/extractor included,
   so the current dist earns that warning until those loads are
   named in the measured set; a warned report is the honest
   record, not a reason to rerun until clean), and any redirect
   that adds a query. Only
   `measured-manual-pending` with exit code 0 is a clean
   measurement, and it is still not a gate pass: check its
   `head` equals the recorded HEAD, its `generatedAt` is this
   session (an old report replayed proves nothing), and its
   per-run `contentSha256`/`wasmAssets` hashes match the dist
   the phone ran before recording it. `--out` never overwrites
   an earlier report; rename or keep the old file and write the
   rerun to a new name, so a warned run cannot be erased by
   rerunning until clean.

### Checklist (what each item proves, and what it does not)

Run top to bottom on the harness page; the checklist at its top tracks
each item as not run / manual-pending / pass / FAIL with the log as
evidence. **Run automated gate checks** runs items 1-5 and 8 in
order and judges item 9 last; items 6 and 7 are separate buttons;
items 10-13 are human only and stay `manual-pending` in the JSON.
Run-all disables every other button while it runs, refuses to
start while a manually started check is still running, and a
step timeout aborts the remaining steps as FAIL instead of racing
them against the still-running check; rerun it from the top once
that check settles. Starting run-all first resets every automated
check (items 6 and 7 included, so run them again after it) to
not-run and clears the dist/player/sabr stamps, so passes earned
before a dist rebuild or an earlier aborted run cannot combine
with fresh ones into an `automated-observed` verdict no single
run earned; load problems observed since page load are kept, so
a rerun cannot forget them either. The verdict also requires
that whole run-all to have completed (`runAllCompleted` in the
JSON) plus items 6 and 7 after it: clicking the individual
buttons instead, or rerunning one run-all item by its own button
afterwards, clears `runAllCompleted` and caps the verdict at
`manual-pending` until run-all is rerun from the top.

1. **Check phone viewport + overflow.** Reports inner size, pixel
   ratio, touch points, `navigator.language(s)`, and whether the page
   scrolls sideways. Passes only at a phone viewport (width 320-480 CSS px, height 480-1024)
   on a phone-sized screen (screen short side <= 480 CSS px, so a
   narrow split-screen window on a tablet or a touchscreen laptop
   in tablet mode cannot earn it either; a client reporting itself
   desktop -- `userAgentData.mobile` false or a
   Windows/Macintosh/CrOS/X11 user agent -- cannot either, since
   display scaling can shrink that laptop screen into phone range
   in CSS pixels)
   with the single expected viewport meta, touch points, pinch zoom
   reset (`visualViewport.scale` ~1, neither zoomed in nor out),
   no horizontal overflow, and a secure context (plain LAN http is
   a layout-only look and cannot earn it), so a narrow desktop
   window cannot earn it. Resizing past phone width or pinch-zooming afterwards
   invalidates the pass as stale until rerun. It checks
   this page, not the app.
2. **Check dist assets + locales.** Fetches `dist/index.html`,
   requires its single CSP meta (no wildcard script source) and
   single viewport meta and no `<base>`, derives every local
   reference the index names (fixed names on the no-Trunk path,
   hashed names under Trunk; a reference outside `dist/` fails),
   requires a referenced `.css`, `.js`, and `.wasm`, then HEADs
   those plus `player-bridge.js`, `shaka-player.js`, and
   `static/invidious-instances.json`, and fetches
   `static/locales/en-US.yaml` and `static/locales/id.yaml`
   (each must carry a `Locale Name:` and real content, and the two
   names must differ, so a fallback serving one file for both
   fails). Reachable
   files only; it does not prove the app boots or renders. The
   dist stamp must be complete (one wasm, with bytes and
   last-modified from its HEAD) or the item fails: an unbindable
   stamp is not evidence for the recorded HEAD.
3. **Bundled instance list.** The same button fetches
   `static/invidious-instances.json`, requires it to parse as a
   non-empty list, and requires CORS https entries in it.
4. **Real fetch: one Invidious search.** Picks the first CORS https
   instance from the bundled list and GETs
   `/api/v1/search?q=lofi&type=video` cross-origin, reporting HTTP
   status and result count. Instance down, CORS refusal, and rate
   limits are recorded as FAIL with the exact answer, never rounded
   up to a pass; if the bundled instance is dead, that is a finding
   about the bundle, and the app's own instance fallback still needs
   its manual check in the dist app.
5. **Play public Shaka stream (muted), then SABR mock.** The stream
   check loads the shipped `dist/shaka-player.js` through the bridge
   `createPlayer`, plays the public Shaka demo DASH asset
   (`https://storage.googleapis.com/shaka-demo-assets/angel-one/dash.mpd`)
   muted, and passes only when `currentTime` actually advances past
   0.5s with variant tracks present; the live `getState()`/tracks
   JSON is shown on the page and in the gate JSON. Proves Shaka +
   bridge + MSE in that browser; nothing about YouTube, SABR, or PO
   tokens. The SABR mock registers the bridge manifest parser and
   scheme plugin on a fake Shaka registry, forwards one segment
   request to a mock callback (checking the
   `X-Youtube-Client-Version` header and returned bytes), checks the
   parser rejects with `player/sabr-unsupported` instead of
   inventing a manifest without a host delegate, re-registers with a
   mock manifest delegate plus a raw init/index document and checks
   the `requestInitIndex` slices and the scheme plugin's `&init`
   answer, and checks cleanup unregisters both. Mock only: no
   network, no real SABR manifest, segment, or token.
6. **Run extractor + one real search** (separate button). Imports
   `./player-bridge.js`, calls `createExtractor({ youtubeiUrl })`
   with the real youtubei.js `18.3.0` from
   `https://esm.sh/youtubei.js@18.3.0/web` (a jsDelivr alternative,
   `https://cdn.jsdelivr.net/npm/youtubei.js@18.3.0/+esm`, is
   selectable to tell CDN failures from library failures), then runs
   one real Innertube search; an empty payload is a FAIL, not a
   pass. The session summary, raw payload summary, or the error
   exactly as returned appear on the page and in the console.
7. **Check bgutils loads (no mint)** (separate button). Imports the
   three vendored bgutils-js `4.0.3` modules `mintPoToken` expects
   from the local dist copy (`dist/bgutils/botguard.js`,
   `dist/bgutils/utils.js`, `dist/bgutils/webpo.js`, reached from
   the harness as `../crates/opentubex-web/dist/bgutils/<key>.js`;
   the app-local spelling is `./bgutils/<key>.js` relative to the
   dist root). `build-dist.sh` syncs that copy from
   `rust/bridge/vendor/bgutils-js-4.0.3/`, so build the dist before
   running this item. There is no CDN or esm.sh fallback: a missing
   or broken local dist copy, or a missing export, is recorded as
   FAIL, never rounded up to a pass. It reports whether
   `BotGuardClient`, `buildURL` / `GOOG_API_KEY`, and `WebPoMinter`
   are present. It does not run BotGuard or mint a token; minting
   needs the isolated session described above, which this page is
   not. Passing this item does not pass the phone gate: `passed`
   stays `false` and the manual items stay `manual-pending` until
   a human runs them on a real phone and the parent records that
   evidence outside the page.
8. **Check player error surface (no playback).** Calls
   `createPlayer` with a deliberately missing shaka URL and checks
   the rejection is a `BridgeError` with code
   `player/library-missing`. The public-stream item above is the
   playback evidence; this one only pins the error shape.
9. **Clean load.** Judged last by run-all, and only after the dist,
   fetch, Shaka, and player-error checks actually ran (an empty
   problem list before anything loaded is a FAIL, not a pass): no
   CSP violations and no same-origin resource answering 4xx/5xx
   while the gate ran, the deliberate missing-Shaka import excluded
   by its exact harness URL only (a same-named file elsewhere
   still counts). If the resource-status observer is unavailable, or the
   browser lacks `PerformanceResourceTiming.responseStatus` (not
   Baseline, so entries would never carry a status to judge), the
   item fails (4xx/5xx were never watched), and a load problem
   observed after it passed downgrades it back to FAIL in the JSON,
   with the JSON `verdict` computed after that downgrade so it
   never reads automated-observed beside a clean FAIL.
10. **Manual: dist app + console `browserGate`.** Open the dist app
    at the same phone viewport, screenshot Home and the Watch page
    (`screenshot-home` / `screenshot-watch` in the JSON), and check
    layout, tap
    targets, scrolling, locale rendering, and one real in-app fetch
    (search/feed) plus opening a video. On the watch page, tap
    play, then run
    `await window.OpenTubeXBridge.browserGate({ sampleMs: 2000 })`
    in that page's console and copy the whole JSON. The harness
    cannot check the app for you.
11. **Manual: external route and `loadExternal`.** In the dist app
    at phone width open
    `#/external-media?url=<percent-encoded direct media or embed page URL>`
    and confirm the external player actually mounts, the
    original-page link is present, and nothing overflows
    horizontally; screenshot it. Separately, the bridge
    `loadExternal` command (external/embed URL sent from Rust
    through `send`) is not exercised by this page or by the
    Shaka/SABR checks; it stays `manual-pending` until a run
    actually drives it through the bridge.
12. **Manual: the five plain-web-phone player items, plus the
    shell SABR item.** On a playable non-SABR source in the phone
    browser: tap play (video moves, audio audible), seek
    forward/back, switch quality and captions, fullscreen and
    rotate, background and return. Separately, on a shell/host
    surface that injects `sabrUmpRequest` (not the plain-web
    phone, where segments reject `player/sabr-unsupported` by
    design): watch a real YouTube video through SABR for at least
    60 seconds noting any `sabr:attestation-*` / `sabr:error` /
    player error event. These mirror the `manual:*` checks in the
    console `browserGate` report, split there under `surfaces`;
    the SABR mock proves none of them, and the plain-web rejection
    is recorded as the expected outcome, not as the SABR item
    passed or failed.
13. **Manual (desktop script): load comparison vs the old build**
    (`load-comparison`). Run `gate-measure.mjs` (runbook step 5)
    and keep its JSON with the evidence. Medians from that script
    are the only load numbers the gate accepts; "feels faster" and
    a Node fetch are neither a phone measurement nor a pass.

Not covered by the plain-web phone surface at all: real SABR
playback (the shell item in 12), PO-token minting inside the app,
the Tauri webview, and Android/iOS; proxy settings and proxied
playback are likewise outside it, so no pass here says anything
about a proxy. Real SABR decode has one automated proof outside
this gate (headless Chromium, `currentTime` 2.398 s,
`playbackProven: true`, `STREAM_PROTECTION_STATUS` 2), but that is
not 60 seconds or more and not a phone or a packaged shell, so the
SABR evidence still owed is the manual 60-second watch in item 12
on a shell/host surface; the SABR mock proves none of it, and a
plain-web phone cannot supply it. Do not report any of those as verified from a green
automated run here, and never report the gate itself as passed from
the JSON alone: `passed` is `false` by design until the parent
records the manual evidence.

Expected failure modes that say nothing about the bridge itself:
YouTube rejecting cross-origin Innertube calls from a
`http://127.0.0.1` origin (CORS), bot checks or rate limits (403),
CDN outages, and a dead bundled Invidious instance. `createExtractor`
may still succeed in those cases because the session is generated
locally (`generate_session_locally`), with the failure surfacing only
at the search. Judge the run by the error text the page prints, and
record the outcome here or in the migration notes once it has
actually been run. The Node run below proves the extractor and
PO-token minting against the real libraries under jsdom; it says
nothing about this browser page, CORS from the app origin, or Shaka
playback.

## Node harness live result (`youtubei-harness.mjs`, 2026-12-23)

Run anonymously on the VM with Zan's approval that day: no account, no
cookies, public video `jNQXAC9IVRw` ("Me at the zoo"), the pinned
youtubei.js 18.3.0 / bgutils-js 4.0.3 builds loaded from a scratch
install. The harness resolves each package entry from its
`package.json` (`exports`/`main`), falling back to the pinned
youtubei.js dist layout, so the same loader serves all three
packages. What actually happened:

- Extractor without player: basic info returned, title "Me at the zoo".
- Extractor with player (`evalShim` native evaluator): playability
  `OK`, 14 adaptive formats, **0 formats with a direct URL**, and a
  `serverAbrStreamingUrl` present. Search also returned a page.
- PO-token mint (`--po`, no jsdom): the public watch page yielded the
  attestation and `ytcfg` (the attestation needs bgutils-js
  `parseLooseJSON`; it is a loose JS object literal, not JSON), then
  minting failed with "Could not get integrity token" against the
  harness's minimal window stub (`windowStub: true` in the summary).
- PO-token mint (`--po --jsdom`): **succeeded**. jsdom 31.3.0, pinned
  in the scratch install with `--ignore-scripts` and without canvas,
  stood up the window with `runScripts: 'dangerously'` and
  `pretendToBeVisual: true` so the BotGuard interpreter script
  actually executes (without `runScripts`, jsdom never runs it and
  minting fails with "BotGuard unavailable"). The bridge picked
  `globalThis` as `globalObject` because the interpreter VM landed
  there, not on the separate jsdom `window`. Result: an anonymous PO
  token of 128 characters, attestation valid for 43100 seconds
  (`windowStub: false`). The token itself was not printed or kept.
- PO-token feedback (same day, `--po --jsdom`): the minted token
  (132 characters this run, attestation again 43100 seconds) was fed
  straight back in-process into an anonymous with-player
  `getBasicInfo`, as session `poToken` and per-call `poToken`
  (youtubei.js sends the latter as
  `serviceIntegrityDimensions.poToken`; `Player.decipher` appends
  `pot=` only to non-SABR URLs). YouTube accepted it: playability
  `OK`, no rejection. **No direct format URLs appeared.** The answer
  stayed SABR-only, identical in shape to the no-token step in the
  same run: 14 adaptive formats, 0 formats with a URL, 0 signature
  ciphers, no DASH/HLS manifest URL, and a `serverAbrStreamingUrl`
  (1000 characters without token, 1025 with; neither carried a
  `pot=` parameter). So on this VM, anonymous and attested, YouTube
  answers SABR either way; the token's job is attesting the SABR
  session, not unlocking direct URLs. One run, one public video,
  one network: read it as that, not as a universal rule. (The
  no-player step in this run answered `UNPLAYABLE`, "The page needs
  to be reloaded", while both with-player steps answered `OK`;
  `videoOk` in the verdict reflects the no-player step and read
  `false`.)
- SABR segment fetch (`--po --jsdom --sabr`, same day): the harness
  POSTed real `VideoPlaybackAbrRequest`s to the deciphered
  `serverAbrStreamingUrl` (with `cpn`, the ustreamer config, and
  the minted token in the streamer context; protobuf/UMP wire code
  hand-rolled in the harness, field numbers from the googlevideo
  protos, mirroring `rust/crates/opentubex-net/src/sabr.rs`). After
  two `SABR_REDIRECT` handshake answers, the third attempt answered
  HTTP 200 with a 308,700-byte UMP stream carrying complete
  segments for both selected formats: video itag 160 init
  (770 bytes, `ftyp` first box, length matching its `MediaHeader`)
  and media sequence 1 (55,476 bytes, `moof`, 5,400 ms, from
  0 ms), audio itag 249 init (292 bytes, EBML) and media, plus
  sequences 2-3 the server sent ahead in the same response. A
  repeat run without `--po` (empty token) also received the same
  init and media bytes after one redirect. Both runs carried
  `STREAM_PROTECTION_STATUS` 2 (attestation pending), so the
  session was not fully attested even with the minted token; per
  the app's own notes YouTube serves about a minute of an
  unattested session before withholding media, and this fetch does
  not prove attestation or long-session playback. Segment bytes,
  the SABR URL, and the token were not printed or kept; only
  segment metadata (itag, init/media, sequence, byte counts,
  completeness, first box) is reported.

Read that result narrowly. The extractor, player retrieval, decipher
evaluator, search, anonymous PO-token minting, feeding the token
back into `getBasicInfo`, and fetching real SABR init/media
segments work against the real libraries in Node under jsdom. That
segment-fetch run alone was not browser proof and not playback: no
manifest was built from the `serverAbrStreamingUrl`, Shaka never saw
a stream, and nothing decoded the segments. The `--shaka` and
`--browser` runs below supersede that last point: SABR segments have
since appended through Shaka in jsdom and decoded in headless
Chromium (`currentTime` 2.398 s, `playbackProven: true`, status 2),
within the limits stated there. 0 URLs after
the decipher pass plus a server-ABR streaming URL, with and without
the token, is YouTube answering SABR-only, where adaptive formats
carry neither `url` nor `signature_cipher`. The harness counts
`signature_cipher` in the raw streaming data
(`formatsWithSignatureCipher`) so that reading is measured, not
inferred. The earlier stub failure proves only that a stub window
fingerprint is refused an integrity token.

For a Rust consumer, `node rust/bridge/youtubei-harness.mjs --json`
(add `--po` for the mint attempt, `--sabr` for the segment fetch,
`--shaka` for the jsdom Shaka load, `--browser` for the headless
Chromium decode run; `CHROME_PATH` or the Playwright cache)
prints the same summary as one line
and nothing else: `schemaVersion: 1`, `kind:
"opentubex-youtubei-harness"`, `anonymous: true`, the raw `steps`,
and a derived `verdict` (`videoOk`, `playability`,
`innertubeClientVersion`, `streamingMode`, `formatsWithUrl`,
`formatsWithSignatureCipher`, `serverAbrStreamingUrlPresent`,
`searchOk`, and `poToken` `attempted`/`ok`/`windowStub`).
`serverAbrStreamingUrlPresent` is the SABR route answer: whether a
`serverAbrStreamingUrl` came back (with `streamingMode` saying
whether that was the only route); the URL itself is never printed.

The Innertube WEB client version can be pinned per run with
`--client-version <version>` (or `--client-version=<version>`),
which wins over the `INNERTUBE_CLIENT_VERSION` env var; unset means
the youtubei.js library default. youtubei.js 18.3.0 exposes no
session option for this, so the harness writes the requested version
into each session's `context.client.clientVersion` right after
`createExtractor` returns and before any extractor call; that is the
value youtubei.js reads per request for the WEB client (request body
context and the `X-Youtube-Client-Version` header; only non-WEB
clients get overwritten from library constants, and the harness
never selects one). Session bootstrap inside `Innertube.create`
(local generation, and player-script retrieval on the with-player
steps) still runs under the library default. Injection failure
fails the step instead of silently measuring the default. The
verdict reports it as `innertubeClientVersion: { requested, source,
used }`, where `source` is `arg`, `env`, or `library-default`,
`requested` is null for the default, and `used` is read back from
the session context after injection (null when no session was
created); each extractor step also carries its own `clientVersion`.
`--help` prints usage and `--dry-run` prints the resolved config as
JSON; neither loads a library or touches the network. Unknown
options and malformed versions exit 2 instead of running. When a token was minted and fed
back, `poToken.feedback` carries the same `streamingMode`/counts
measured on that answer (step `extractor-with-po-token`), so a
consumer reads the with-token result without re-deriving it; the
field is absent when no token was minted. When `--sabr` ran, the
verdict also carries `sabr` (`attempted`, `ok`, `poTokenUsed`,
`initBytes`, `mediaBytes`, `attempts`, `streamProtectionStatus`;
the step `sabr-segment` has the per-attempt part types and segment
metadata), absent otherwise. `streamingMode` is
`direct-urls`, `sabr-only` (only when 0 format URLs, 0 signature
ciphers, and a server-ABR URL were all measured), `ciphered-no-url`,
`no-urls`, or `unknown` when the with-player step failed; unattempted
PO minting reports nulls, not a failure. Exit 0 means the harness ran
(steps may have failed and say so); exit 2 means the library could
not load, and the JSON still says so. Tokens and streaming URLs are
never printed, only counts, lengths, and presence flags (including
whether a URL carries a `pot=` parameter). Without `--json` the same
object is pretty-printed for a human. This is a diagnostic data path
for the local Innertube backend, not a playback path: it proves what
an anonymous session gets, that a token can be minted under jsdom,
and what feeding it back changes (on 2026-12-23: nothing about the
streaming shape, still SABR-only), but it never prints the token and
returns no playable URLs by itself.

SABR playback, as far as this VM has actually proven it:

- Proven: an anonymous session gets a deciphered
  `serverAbrStreamingUrl` plus 14 adaptive format descriptors (ids,
  codecs, bitrates) with no URLs; a PO token minted under jsdom is
  accepted when fed back, and the SABR answer is unchanged in shape;
  and the harness `--sabr` step fetched real init and media segment
  bytes from that URL over the UMP/protobuf POST (2026-12-23, with
  and without the minted token; numbers above). That is exactly the
  input the app's existing SABR path consumes: `Watch.js`
  `createLocalSabrManifest` builds a local manifest from
  `streaming_data.server_abr_streaming_url` plus `{ poToken,
  mintPoToken }`, `SabrManifestParser` / `SabrSchemePlugin` serve
  segments to Shaka, and the Rust port already carries
  `sabr_manifest_parser.rs` / `sabr_scheme_plugin.rs` in
  `opentubex-core`, with the segment fetch itself in
  `opentubex-net` `sabr.rs`. Further, 2026-12-24: the harness
  `--shaka` step ran the real shaka-player 5.3.7 build in jsdom
  through bridge `createPlayer` + `loadSabr` (manifest shaped as
  Rust builds it, no segment estimate, no supplied init/index
  documents) with a host `sabrUmpRequest` POSTing real
  VideoPlaybackAbrRequests. The load resolved: 16 variants, seek
  range 0-18.933 s, `loaded`/`trackschanged`/`segmentappended`
  events, one `sabr:attestation-pending` (protection status 2), and
  7 appended segments totalling 532,943 bytes (audio mp4a init+2
  media, video av01 init+3 media) from 2 UMP requests, the server
  sending segments ahead into the scheme plugin cache. jsdom has no
  MediaSource, so a labeled stub (`mseStub: true` in the verdict)
  received the appendBuffer calls; it decodes nothing. Further,
  2026-12-24: the harness `--browser` step ran the same bridge
  `createPlayer` + `loadSabr` in real headless Chromium
  (Chrome/159.0.8154.6 from the Playwright cache, real MediaSource,
  `mseStub: false`; page served on 127.0.0.1 by the harness, its
  `sabrUmpRequest` hook POSTing back to the harness process, which
  made the real UMP POSTs, so the SABR URL and any token never
  reached the page). Anonymous, no PO token, public video
  `jNQXAC9IVRw`: load resolved (16 variants, seek range
  0-18.933 s), 2 UMP requests, and the real video element played:
  `currentTime` 0 to 2.398 s when sampling stopped, 40 decoded
  frames (`getVideoPlaybackQuality`), 320x240 av01 + mp4a.40.2,
  `readyState` 4, buffered 0-19.033 s, `playbackProven: true` in
  `verdict.browser`. That is Shaka appending and Chromium decoding
  real SABR segments through the bridge. The same day a long-video
  run (634 s) exposed a harness bug, since fixed: the host hook
  picked the wanted format by itag only, so a DRC audio variant
  (itag 251 with xtags) was answered with the original 251 and the
  bridge's exact-formatId match never saw its init segment; the
  hook now matches itag + lastModified + xtags exactly, as
  `sabr.rs` already does. Retesting that run the same day was
  blocked by YouTube answering `LOGIN_REQUIRED` to the anonymous
  session after the repeated runs, so the fix is not yet
  live-verified on a long video.
- Not proven: any of it in a Tauri webview or packaged shell, a
  fully attested session (`STREAM_PROTECTION_STATUS` stayed 2,
  attestation pending, in the segment, jsdom, and browser runs, so
  media withholding after about a minute and token refresh over a
  long session are still open), and sustained segment-by-segment
  playback past the first response on a long video (the proven
  browser run buffered a 19 s video from 2 UMP answers). The shell wiring exists on paper
  (`sabrUmpRequest` injection plus `sabr_ump_request`, the isolated
  minting window with its pinned bgutils-js injection), but no real
  mint or SABR/UMP playback has been observed in a packaged desktop
  build, and whether the bgutils-js dynamic imports and BotGuard
  fetches pass CORS from the minting window's data-page origin is
  unproven until run there. On the plain web `bgutilsUrls` is
  filled locally from the vendored `dist/bgutils/` build, so a mint
  request can be built with no remote source; what plain web still
  lacks is a UMP hook, so SABR segment requests there reject
  `player/sabr-unsupported` until a host supplies one. The phone gate above is likewise unrun: no
  real-phone or phone-viewport browser run, and none of its five
  plain-web-phone manual items (tap play, seek, quality/captions,
  fullscreen/rotate, background/foreground, on a non-SABR source),
  has been recorded, so `passed` stays `false` and real playback
  on a phone is unproven; the 60-second real SABR watch is a
  separate shell/host item, not a phone item, and is likewise
  unrecorded. Auto quality stays unavailable
  on SABR streams, as in the current app. Direct format URLs should
  not be expected from an anonymous WEB session, token or not,
  based on the runs above.

Next steps, in order:

1. Play a real SABR video through Shaka in the packaged shell (the
   wiring and the harness segment fetch are done; observed playback,
   a fully attested session, and token refresh over a long session
   are the remaining evidence), and decide the plain-web source for
   the UMP hook (`bgutilsUrls` is already filled from the local
   vendored build). In the app, minting still
   belongs in the isolated Tauri webview with no user data,
   mirroring `src/main/poTokenGenerator.js` and
   `src/botGuardScript.js`; the jsdom run is a harness check, not
   the app's minting home.
2. Run the browser/phone gate above for the web build and record
   the manual items: Node success does not cover CORS, the eval CSP
   the decipher evaluator needs, Shaka playback, or a real phone.

## External/Twitch anonymous harness (`twitch-harness.mjs`, 2026-12-24)

Twitch is not part of the JS bridge surface above: the Rust data layer
(`external_fetch_requests` in `rust/crates/opentubex-web/src/data.rs`)
builds plain POST specs for `https://gql.twitch.tv/gql` with only the
public `Client-ID` (website client for signed-out data, TV client for
the lists that need no integrity token) and `Content-Type` headers,
no account token, and `app.rs` sends them with browser fetch,
`credentials: 'omit'`. `twitch-harness.mjs` replays those exact specs
in Node (global fetch, no dependencies, no account, no cookies) so
the anonymous path can be proven without the browser gate. It never
prints client IDs, tokens, or cookies.

```sh
node rust/bridge/twitch-harness.mjs [--login <login>] [--clips]
  [--category <slug>] [--search <query>] [--dry-run]
```

The default run is the Twitch home plan (top streams, top games),
then the channel plan for the first stream's broadcaster (or
`--login`; `--clips` selects the clips tab plan). `--dry-run` prints
the plan and touches no network. Behind a proxy Node must honor, run
with `NODE_USE_ENV_PROXY=1` (Node 24+); the app relies on the
browser/shell transport for that instead. Exit code 0 requires every
request to answer HTTP 200 with no GraphQL errors and non-empty home
lists, and the channel plan to have run and found its channel; a
found channel with zero VODs still passes the fetch check, with the
zero reported. The report is fetch-tier evidence either way:
`tier: "fetch"` and `passed: false`, however clean the run.
`checkChannelLoadMore` (exported for the offline test, not yet
chained by the CLI) applies the same rule to one cursor page and
verifies the page belongs to the requested login.

Live result on the VM, 2026-12-24, anonymous, one run
(`NODE_USE_ENV_PROXY=1`):

- `home-streams` (TV client): HTTP 200 in 7,809 ms, no GraphQL
  errors, 30 streams. First stream carried `id`, `title`,
  `viewersCount`, `createdAt`, `previewImageURL`, broadcaster
  `id`/`login`/`displayName`, and game `displayName`/`slug`
  (login `eliasn97`, 32,883 viewers).
- `home-games` (website client): HTTP 200 in 641 ms, no GraphQL
  errors, 100 games with `slug`, `displayName`, `viewersCount`,
  `boxArtURL` (first `just-chatting`, 448,807 viewers).
- `channel:eliasn97` (TV client): HTTP 200 in 750 ms, no GraphQL
  errors, channel fields `id`, `login`, `displayName`,
  `profileImageURL`, `description` present, 2,494,406 followers,
  `stream` present (live), and 0 VODs in the first videos page.

So the signed-out GraphQL path the app ships answers with real public
data from this network, no integrity-token wall on these three plans.
That run exited 1 only because the harness gate then required a
non-empty videos page; the gate now checks the channel was found
instead, and the harness was not rerun after that fix. Category,
search, and clips plans are wired from the same `data.rs` specs but
were not part of this live run. One run, one network: an integrity
wall elsewhere would still be reported as-is, not retried around.

## Packaged desktop session (mint + SABR)

The one-command session for the evidence the Node harness cannot
give: a real PO-token mint from a Watch page and real SABR playback
in the packaged Tauri shell, anonymous, no account. Preparing it
proves nothing; only a recorded run does, and the script's verdict
stays `manual-pending` until a human records the checklist outcome.

```sh
rust/bridge/desktop-session.sh            # release build, default video
rust/bridge/desktop-session.sh VIDEO_ID   # a public video over 60 s
rust/bridge/desktop-session.sh --debug-devtools   # debug build instead
rust/bridge/desktop-session.sh --dry-run  # print the plan, build nothing
```

One run does, in order: build and verify the web dist
(`build-dist.sh` + `--verify`), build the shell
(`cargo tauri build --no-bundle` when the Tauri CLI is installed,
otherwise a plain `cargo build --release` binary, which embeds the
same dist but is not an installer bundle; the summary says which),
generate a paste-ready `console.js` in the log directory, print the
checklist, and launch the binary on a fresh anonymous profile under
the log directory (`HOME`, XDG data/config/cache, `APPDATA`,
`LOCALAPPDATA`, and the WebView2 user-data folder all point there,
so no existing signed-in profile is reused on any desktop OS). Do
not sign in. Logs land in
`${TMPDIR:-/tmp}/opentubex-desktop-session-<timestamp>/` (or
`--log-dir`): `build.log`, `app.log`, `signals.txt` (app-log lines
matching cors/mint/sabr/attestation/po-token/botguard/external/
twitch/platform/cast/error; empty proves nothing either way), and
`summary.txt` with the repo HEAD, mode, and the still-manual
verdict. In every mode app output is redacted before it reaches
the terminal or `app.log` (capped at 32 MiB), the session refuses
to launch without the redaction fifo, and the fresh profile is
deleted when the app exits; evidence must be saved in the log
directory root, not inside the profile.

Human checklist, exactly as the script prints it:

1. Open the Watch page for the video (search it in the app). That
   is the mint trigger: the watch screen's SABR tick asks the shell
   to mint (`po_token_generate` in the isolated window) once a SABR
   session exists. There is no mint button.
2. Record the mint result from the SABR status line in the player
   controls (`data-sabr-status` in `sabr_status.rs`): `minting`,
   then `attestation-accepted` (STREAM_PROTECTION_STATUS 1),
   `attestation-pending` (2), or `attestation-required` (3) means
   the mint answered; `attestation-failed` or
   `mint-retries-exhausted` means it failed. Note the time of each
   change. A token is never printed, by design.
3. CORS: copy any console line naming CORS or a blocked
   cross-origin request (BotGuard interpreter, bgutils-js dynamic
   import from the mint window's data-page origin, the `/att/get`
   refresh) verbatim into `cors.txt` in the log directory. "None
   seen" is recorded as exactly that, never as a CORS pass: the
   mint window is hidden and isolated, so its console is not
   visible from the renderer, and page JavaScript cannot read CORS
   refusals at all.
4. Press play and let the video play at least 60 seconds without
   seeking. Record every status-line change with times, including
   `media-withheld` and any player error. Screenshot the player
   with the status line visible.
5. Close the app; the script finishes `signals.txt` and
   `summary.txt`. Record OS, binary kind (Tauri bundle step skipped
   vs plain cargo), video, and the checklist answers with the logs.

Exact `sabr:attestation-*` / `sabr:error` events with their
`streamProtectionStatus` need devtools, which the shell only enables
in debug builds (`toggle-devtools` is `#[cfg(debug_assertions)]`).
For that evidence run `--debug-devtools`, open devtools before
Watch, and paste the generated `console.js`
(`desktop-session-console.js` with the video id filled in): it wraps
`OpenTubeXBridge.emitEvent`, polls the status line and the video
clock, navigates to `#/watch/<id>` itself so the mint happens after
the hooks are in, and after 65 s of actual playback (or 240 s wall)
prints one JSON block (`passed: false`, `verdict: manual-pending`)
to save as `console.json`. A debug run is event evidence, not
packaged-release evidence; the release run above is still owed, and
neither run counts as proven until its logs and checklist answers
are recorded. Status 2 persisting past 60 s with media still
flowing, status 1 arriving, and media being withheld are all
recordable outcomes; none is rounded up to "attested playback
works" beyond what was seen.

### External/Twitch render session (P0-5)

The same script with `--external` runs the desktop evidence
session for the eight external platforms instead of the Watch
page: same dist and shell build, same fresh anonymous profile,
no sign-in anywhere (watching needs no account; Twitch chat
send, rewards, and follow are account features and stay out).

```sh
rust/bridge/desktop-session.sh --external --dry-run  # routes, no build
rust/bridge/desktop-session.sh --external            # release build
rust/bridge/desktop-session.sh --external --debug-devtools
```

The plan and `summary.txt` list every route in platform order:
the landing page (`#/platform/<id>`, which states the
no-account rule) and the page behind it (`#/twitch`, or
`#/external-home?platform=<id>`). The human checklist printed
at launch opens the "Platform lain" menu by hand first (the
eight platforms behind one menu, YouTube in front), then per
platform records heading, rendered card count or the empty or
error text verbatim, search box, one Load more attempt where
the button shows, one search on Twitch and one on a non-Twitch
platform, and one opened card played at least 15 seconds. A
challenge page (Rumble) or an error is recorded as itself,
never as rendered.

In a debug build, paste the generated `external-console.js`
(`external-desktop-console.js`) into devtools: it walks the
sixteen routes by hash, waits for each screen to settle (30 s
cap), and records heading, card count, load-more and search
presence, and alert or empty text; after the walk it appends
media pages the human opens, with played seconds from the
media clock (an embed iframe such as Twitch exposes no clock,
so `embedFrame` is recorded and the human note of moving
picture is the evidence), plus settled screens reached by hand
such as a submitted search. `__externalDesktop.finish()` prints
the JSON to save as `external-console.json`. It reads no
token, cookie, or storage, and its verdict is always
`manual-pending`. Preparing or dry-running this harness proves
nothing about a live platform; only a recorded run on a
desktop build closes the render half of P0-5, and a platform
that fails in that run stays recorded as failed. Offline
contract tests (route list against `PLATFORM_METADATA`,
selector drift against the Rust screens, fake-DOM walk, alert
and timeout steps):

```sh
node --test rust/bridge/external-desktop.test.mjs
```

### Twitch account session (optional sign-in)

Watching needs no account on any platform, Twitch included.
The account features -- sending chat, redeeming channel
points, following -- are proven separately, only when a human
chooses to sign in:

```sh
rust/bridge/desktop-session.sh --twitch-account --dry-run
rust/bridge/desktop-session.sh --twitch-account
rust/bridge/desktop-session.sh --twitch-account --debug-devtools
```

Same build and fresh profile as the other sessions, but the
checklist walks sign-in by hand (device code entered at the
URL the app shows, never screenshotted or logged; a disabled
or not-wired Sign in is recorded verbatim and ends the account
steps -- never paste a token in by hand), one harmless chat
message on a live channel, one channel-points redeem only if
the human is willing to spend the points, and a follow toggle
left as it was found. In a debug build, paste the generated
`twitch-account-console.js`
(`twitch-account-desktop-console.js`) before signing in: it
records state only -- signed out, code pending, signed in,
composer/redeem/follow control states, chat and reward counts,
which account control was clicked -- and never a token, the
device code, the account name, chat text, or the points
balance. `__twitchAccountDesktop.finish()` prints the JSON to
save as `twitch-account-console.json`, then a recorder snapshot
skeleton to save as `twitch-account-snapshot.json`: section
statuses derived from the recorded state alone (a success
status only when the state brackets the human's click), with
every identity id an empty placeholder and no secret field
ever written. A human fills an id only from what the screen
itself shows and leaves it empty otherwise. When the app
exits, the session runs `twitch-account-recorder.mjs` over the
skeleton (the console JSON wrapping it is the fallback) into
`twitch-account-evidence.json`; empty placeholders are not
evidence, so that verdict stays `manual-pending` until a human
fills them and reruns the recorder, and the recorder's verdict
never overrides the app or cleanup exit status. App output is
redacted for token-shaped text before it reaches `app.log`,
and the session profile -- the only place a session token
could rest -- is deleted when the app exits, crash included;
a profile that cannot be deleted fails the session even on a
clean app exit, and a crashed app keeps its own exit status.
Offline contract tests (selector drift, fake-DOM state walk
with secret-leak assertions, console-to-recorder skeleton
chain, the shell redactor, dry-run plan and mode exclusions):

```sh
node --test rust/bridge/twitch-account-desktop.test.mjs rust/bridge/twitch-account-recorder.test.mjs
```

### Cast control session

The same script with `--cast` runs the desktop evidence
session for the cast controls instead of a platform page:
same dist and shell build, same fresh anonymous profile, no
sign-in, and a real cast receiver on the same network,
driven by hand. There is no console snippet; the checklist
printed at launch is the guide, and the human records each
step in `cast-notes.txt` in the log directory.

```sh
rust/bridge/desktop-session.sh --cast --dry-run  # plan, no build
rust/bridge/desktop-session.sh --cast            # release build
rust/bridge/desktop-session.sh --cast --debug-devtools
```

The checklist, in order: open one playable video and confirm
it plays locally; **discover** (open the cast control, record
how many receivers it offered, or the empty/error text
verbatim; none offered ends the session as that result);
**start** (pick the receiver, record the time and whether
picture and sound moved there); **play/pause** (pause and
resume from the app, receiver following both); **seek**
(forward, then back, positions shown before and after);
**volume** (raise and lower from the app, level shown each
step); **mute** (silence on the receiver while playback
continues, then sound back on unmute); **stop** (receiver
stopped, local player state afterwards, receiver volume
left as found). A missing, disabled, or erroring control is
recorded verbatim as itself, never as working.

Notes and screenshots carry state, counts, positions, and
times only: never a device name, network address, account,
pairing code, or token, and screenshots are cropped so none
shows. App output is redacted before it reaches `app.log`
(the session refuses to launch unredacted), and the fresh
profile, the only place a cast pairing could rest, is
deleted when the app exits, crash included. Preparing or
dry-running this session proves nothing about cast controls:
without a recorded live run against a real receiver the
verdict stays `manual-pending` with `passed: false`, and no
automated result here flips it.

## Updating a vendored or pinned bundle (rescan required)

Every library the bridge loads is third-party code running with the
app's privileges (Shaka in the renderer, bgutils-js plus the BotGuard
interpreter in the minting session, youtubei.js wherever it lands).
Updating one is never a version-string edit alone. The rule, with no
exception for a patch release or a CDN-only change:

1. **Scan before it is used.** Before installing, vendoring, or
   pointing a pin at a new build, scan that exact build first
   (Zan's standing rule for other people's repos/packages: scan
   before use, even when nobody asked for a scan). Verify scanner
   findings in context before rejecting or accepting; a scanner score
   alone decides nothing. No automated scanner for these bundles is
   wired into this repo's CI today, so this is a manual step the
   person updating must run and record, not something to claim CI
   did. Dependabot proposing a version is not a scan.
2. **Check integrity against the lockfile.** The build must match
   `pnpm-lock.yaml` (version, patch hash, integrity). A tarball or
   bundle whose hash differs from the lockfile entry is not shipped,
   however it was obtained.
3. **Diff what changed.** Read the upstream changelog and diff the
   shipped file(s) for new network hosts, `eval`/`Function` use,
   storage/cookie access, and credential handling. New behavior in
   any of those is called out in the commit/PR, not waved through.
4. **Record it.** The commit/PR names the old and new version, the
   hash checked, what was scanned, and the scan outcome. If the scan
   cannot run or fails unexplained, the old pin stays; do not ship
   the new bundle and scan later.

Per library, the moving parts that must change together:

- **shaka-player (vendored in the dist).** Bump `package.json` and
  `pnpm-lock.yaml`, rebase/rename `patches/shaka-player@<version>.patch`,
  and update `SHAKA_VERSION` + `SHAKA_SHA512` in
  `rust/crates/opentubex-web/build-dist.sh` together (the script
  prefers the patched `node_modules` build; without it, it fetches
  the pinned npm tarball, checks its sha512, and applies the patch's
  dist hunk, so both paths ship the identical patched
  `shaka-player.ui-es2021.js` as `dist/shaka-player.js`). Follow the
  upgrade checklist in
  `src/renderer/components/FtShakaVideoPlayer/README.md`, then run
  `./build-dist.sh --shaka-only` and `./build-dist.sh --verify` in
  `rust/crates/opentubex-web`, the bridge tests, and the browser gate
  above before calling it done.
- **youtubei.js (pinned, not vendored).** Bump `package.json` and
  `pnpm-lock.yaml` and rebase/rename
  `patches/youtubei.js@<version>.patch`; update the pinned CDN URLs
  in `test-harness.html` to the same version, then re-run the bridge
  tests and `youtubei-harness.mjs` against the real build. If it is
  ever vendored into the dist, it goes through the same scan,
  integrity, and `build-dist.sh --verify` treatment as Shaka first.
- **bgutils-js (vendored).** Bump `package.json` /
  `pnpm-lock.yaml` and `BGUTILS_VERSION` in
  `rust/shell/src/po_token.rs` together; the renderer never chooses
  these URLs, and the shell accepts only the canonical app-local
  `bgutils/botguard.js`,
  `bgutils/utils.js`, `bgutils/webpo.js` assets. Vendoring it means
  placing those three scanned files at
  `rust/bridge/vendor/bgutils-js-<version>/` (see its README for
  origin and checksums): `build-dist.sh` (full rebuild and
  `--shaka-only`) syncs that tree, minus its README, into
  `dist/bgutils/`, and `--verify` fails on a partial, stale,
  orphaned, or referenced-but-absent copy. The shell defaults are
  the app-local URLs and remote URLs are refused, so no mint loads
  remote code.
- **The bridge itself.** Edit only `rust/bridge/player-bridge.js`;
  never hand-edit the dist copy. Resync with
  `./build-dist.sh --shaka-only` (or a full rebuild);
  `./build-dist.sh --verify` requires `dist/player-bridge.js` to
  byte-match the source and fails on a stale copy.

## External platforms live result (`external-harness.mjs`, 2026-12-24)

`external-harness.mjs` is a diagnostic, not bridge surface: it adds
no call to `player-bridge.js` and ships nothing. It exercises the
Rumble and Odysee fetch paths the Rust app already owns, anonymously
(no account, no stored cookies, no bypass), so a failure names the
app code it indicts:

- Rumble search and channel page mirror `search` /
  `get_channel_with_page` in `opentubex-net` `rumble_text.rs` over
  its `SessionTransport`: anonymous cookies kept in memory, redirects
  followed by hand only to Rumble hosts, `Accept: text/html`, 15 s
  budget; the channel address is the `external_fetch_requests` plan
  in `opentubex-web` `data.rs`. Result counting is marker-level
  (`article.video-item` blocks, `rum-videos-grid` JSON), not the
  Rust parse.
- Odysee search mirrors `search_params` in `opentubex-core`
  `odysee.rs` against the lighthouse index; the channel round
  mirrors `odysee_rpc_request` / `odysee_channel_page_request` in
  `data.rs` (JSON-RPC POST to the public proxy, `resolve` the
  reference, then `claim_search` its first videos page). The public
  proxy needs no account token.

```sh
node rust/bridge/external-harness.mjs [--json]
  [--rumble-query <q>] [--odysee-query <q>] [--odysee-channel @Name[:prefix]]
node --test rust/bridge/external-harness.test.mjs   # offline, mock fetch
```

`--help` and `--dry-run` touch no network. Exit 0 means the harness
ran (steps may have failed and say so); exit 2 means bad arguments.
Cookie values and tokens are never printed, only cookie names and
counts; the JSON verdict is `rumble.searchOk` / `browserCheck` /
`channelOk` and `odysee.searchOk` / `resolveOk` / `channelPageOk`
with their counts. Fetch tier only: the report and its verdict
carry `tier: "fetch"` and `passed: false` however clean the run,
and an RPC error body is reported as a fixed `RPC error`, never
echoed.

Run anonymously on the VM on 2026-12-24 with Zan's approval for
anonymous harnesses (defaults: query `lofi`, channel `@Odysee`).
What actually happened:

- **Odysee: all three steps answered.** Lighthouse search returned
  HTTP 200 with 20 hits; `resolve` of `lbry://@Odysee` returned
  HTTP 200 with a channel claim; the follow-up `claim_search`
  returned HTTP 200 with 20 items. So the anonymous Odysee search
  and channel-page paths work from this network as the app builds
  them.
- **Rumble: Cloudflare challenge, no data.** The search request
  answered HTTP 403 with `cf-mitigated: challenge` and
  `server: cloudflare`, setting an anonymous `__cf_bm` cookie
  (name only recorded), and the challenge body itself failed to
  read (`body read failed: TypeError (HTTPParserError)` in the
  harness summary). That is the browser check `rumble_text.rs`
  surfaces as `Error::BrowserCheck`; no search results and no
  channel page were read, so Rumble data fetch is **not** proven
  from this network. The harness does not try to pass the
  challenge: in the app that is the shell challenge window's job
  (`passRumbleChallenge`), whose earned cookies
  `SessionTransport::import_session_cookies` then seeds.

Read that narrowly: one run, one network, default queries. Odysee
anonymous fetch is proven for search, resolve, and a channel page;
Rumble anonymous fetch without a passed browser check is proven
blocked here, not proven impossible everywhere.

## What must not enter the bridge

- UI, controls, overlays, or any DOM beyond the `<video>` element the
  caller hands in.
- App state, settings, storage, history, subscriptions, SponsorBlock.
- Parsing or normalizing Innertube/Invidious/RSS payloads.
- Policy: which quality, caption, audio track, client, or fallback to
  pick; when to retry, refresh a token, or give up.
- Network filter implementations, proxy handling, or credentials.
- Bundled copies of shaka-player, youtubei.js, or bgutils-js inside
  `player-bridge.js`; the caller supplies them as a host object, a
  page global, or a URL. Vendoring a build beside the bridge in the
  dist (Shaka and bgutils-js 4.0.3 today, the latter from
  `rust/bridge/vendor/bgutils-js-4.0.3/` synced to `dist/bgutils/`;
  youtubei.js not yet) is a host decision that follows the rescan
  procedure above, not something the bridge file absorbs.

If a change seems to need one of these in JS, it belongs in Rust, with
at most a new plain-data call or event added here and documented above.

## SoundCloud, Bilibili, Dailymotion, PeerTube, media.ccc.de live result (`external-platforms-harness.mjs`, 2026-12-24)

`external-platforms-harness.mjs` is a diagnostic, not bridge
surface: it adds no call to `player-bridge.js` and ships nothing.
It exercises the channel fetch paths the Rust app already owns for
these five platforms, anonymously (no account, no cookies, no
bypass), mirroring the requests `external_fetch_requests` plans in
`opentubex-web` `data.rs` plus the SoundCloud permalink follow-up
round from `external_followup_requests`, sent the way the shell
sends them (`User-Agent: OpenTubeX`, `Accept: application/json`,
no `Origin` header):

- SoundCloud: permalink `resolve` on api-v2, then the follow-up
  `/users/<id>/tracks` page. The web app's `client_id` is scraped
  from the home-page scripts exactly as `rust/shell/src/soundcloud.rs`
  does and appended in memory only; it is never printed.
- Bilibili: the signed app-API space answer (card + first uploads,
  signature computed as `bilibili_space_url` in `data.rs` builds it
  and never printed) plus the live-room status request.
- Dailymotion: `channel_request` + `user_page_request` (videos tab)
  from `opentubex-core` `dailymotion.rs`, field lists included.
- PeerTube: the instance's `/api/v1/video-channels/<name>` document
  and its first videos page.
- media.ccc.de: the one conference document
  `mediaccc_conference_url` in `screens/external.rs` names.

```sh
node rust/bridge/external-platforms-harness.mjs [--json] [--dry-run]
  [--soundcloud <permalink>] [--bilibili <mid>] [--dailymotion <user>]
  [--peertube <name@host>] [--mediaccc <acronym>]
```

`--dry-run` touches no network. Exit 0 means every platform
answered as the app expects; exit 1 means at least one did not,
and the per-platform line says which step and status. Only host +
path, HTTP status, and item counts are reported: no `client_id`,
no Bilibili signature, no cookie or token values. Fetch tier
only: `passed` stays `false` however clean the run, items count
only with a real identity (a non-empty string or positive number
id), and an error payload vetoes `ok` even beside items.

Run anonymously on the VM on 2026-12-24 with Zan's approval for
anonymous harnesses (defaults: SoundCloud `marshmello`, Bilibili
mid `2`, Dailymotion `dailymotion`, PeerTube
`thelinuxexperiment_channel@tilvids.com`, media.ccc.de `38c3`).
All five platforms answered HTTP 200 on every step:

| Platform | Steps | Items |
| --- | --- | --- |
| SoundCloud | `api-v2.soundcloud.com/resolve` 200, `/users/83761/tracks` 200 | 5 tracks on the first page |
| Bilibili | `app.bilibili.com/x/v2/space` 200 (code 0), `api.live.bilibili.com/room/v1/Room/get_status_info_by_uids` 200 (code 0) | 20 uploads on the first page |
| Dailymotion | `api.dailymotion.com/user/dailymotion` 200, `/user/dailymotion/videos` 200 | 20 videos on the first page |
| PeerTube | `tilvids.com/api/v1/video-channels/thelinuxexperiment_channel` 200, `.../videos` 200 | 20 videos on the first page, 494 total |
| media.ccc.de | `api.media.ccc.de/public/conferences/38c3` 200 | 222 talks in the conference document |

Read that narrowly: one run, one network, one public channel per
platform, first pages only. It proves the anonymous channel fetch
paths as the app builds them return public data today; it says
nothing about playlists, search, playback, or rate limits. A first
run the same day used the PeerTube handle
`thelinuxexperiment@tilvids.com` and got HTTP 404 on both steps:
that is the account name, not the channel handle, and the instance
search API names the channel `thelinuxexperiment_channel`. The
default above is the corrected handle, and the table is the rerun.

## External trending/home fetch check (`external-trending-live.mjs`, 2026-12-24)

`external-trending-live.mjs` is the trending/home counterpart of
the channel harnesses above: one anonymous first-page request per
non-Twitch platform `external_home_requests` plans (SoundCloud,
Odysee, Rumble, Dailymotion, Bilibili, media.ccc.de, PeerTube),
sent the way the shell sends it, no account and no retries. The
SoundCloud `client_id` scrape is the only extra traffic and the
value is never printed; a Rumble Cloudflare challenge is recorded
as a browser-check error, never worked around.

```sh
node rust/bridge/external-trending-live.mjs [--json] [--dry-run]
  [--only soundcloud,peertube,rumble]
node --test rust/bridge/external-trending-live.test.mjs  # offline
```

`--dry-run` touches no network. A live run exits 0 when every
checked platform answered HTTP 200 with at least one identified
item and no error payload; the exit code judges the fetch only.
Every result and the report carry `tier: "fetch"` and
`passed: false`: render and playback stay manual-pending, so no
platform passes the external gate from this script. The last live
run is recorded in the file header.
