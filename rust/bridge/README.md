# Thin JS bridge (phase 7)

Decision by Zan, 2026-12-22 (see `RUST-MIGRATION.md` phase 7): the Rust
port keeps exactly one thin, documented JavaScript bridge containing only

1. Shaka Player DASH/HLS playback,
2. the Innertube/youtubei.js extractor,
3. PO-token/BotGuard handling.

All logic around it is Rust: UI and controls, SponsorBlock, settings,
quality/caption/audio policy, Innertube response parsing, network
filters, error recovery policy, and playback state. This bridge is the
official end state, not an unfinished remainder. New logic goes in Rust
by default; growing this surface needs a deliberate decision, recorded
here.

`player-bridge.js` is a plain ES module. It bundles no library: the
caller hands it the library builds the app ships, as a host object, a
page global, or a URL the bridge pulls in with dynamic `import()`. It
also sets `window.OpenTubeXBridge` for hosts that load it as a page
script.

Library versions are the ones the app already pins in `package.json`;
the bridge is written against them and must be rechecked on upgrades
(for shaka-player, also follow the upgrade checklist in
`src/renderer/components/FtShakaVideoPlayer/README.md`):

| Library | Version | Loaded from |
| --- | --- | --- |
| shaka-player | `^5.3.7` | `shakaUrl` |
| youtubei.js | `^18.3.0` | `library` / `globalName` / `youtubeiUrl` / `window.OpenTubeXYoutubei` |
| bgutils-js | `^4.0.3` | `bgutilsUrls.botguard` / `.utils` / `.webpo` |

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
(local.js installs its player-script evaluator there); omit it to use
youtubei.js's default, and a library without `Platform.shim` rejects
it as invalid.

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

`player-bridge.test.mjs` covers this surface against mock youtubei.js
and shaka-player libraries plus a fake media element
(`node --test rust/bridge/player-bridge.test.mjs`, 15 tests). It does
not exercise the real libraries or YouTube; that still needs a live
check with the shipped builds before the bridge is relied on in the app.

Not in the bridge: parsing/normalizing any Innertube payload, feed and
comment shaping, watch-page scraping policy, client fallback policy
(WEB/VISIONOS/WEB_EMBEDDED choices), caching, and request diagnostics.
The bridge only creates the session, executes, and deciphers.

### PO token: `mintPoToken({ bgutilsUrls, videoId, context, initialAttestationData, ytConfig })`

Port of `src/botGuardScript.js`: fetches the BotGuard challenge if
needed, runs the interpreter, snapshots, exchanges for an integrity
token, and mints a content-bound PO token. The minter is kept in module
state, mirroring `src/main/poTokenGenerator.js`:

- `mintFromAttestation(videoId)`: mint from the current attestation
  without a new BotGuard run; `null` when there is none.
- `poTokenValidForSecs()`: attestation lifetime from the last run.
- `discardAttestation()`: drop it (e.g. after a proxy/IP change).

Failures reject with `BridgeError` codes `po-token/invalid-argument`
(checked before any import, so a bad call never starts a BotGuard run),
`po-token/library-missing`, `po-token/library-invalid`,
`po-token/challenge-failed` and `po-token/mint-failed` (including
running without a `window`). `mintFromAttestation` validates its
`videoId` the same way and still resolves `null` when there is no
attestation; it never starts a mint on its own.

Not in the bridge: session isolation, queueing, expiry timers, proxy
routing, and deciding when a token is needed. The host (Rust/Tauri)
owns those, as the Electron main process did.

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
with nothing attached rejects as `bridge/no-player`.

## Browser gate harness (`test-harness.html`)

The mock tests above do not exercise the real youtubei.js. Before the
extractor is relied on in the app, run the local harness in a real
browser. From the repository root:

```sh
python3 -m http.server 8765 --bind 127.0.0.1
```

Then open `http://127.0.0.1:8765/rust/bridge/test-harness.html`
(not `file://`; module imports fail on CORS there), keep the browser
console open, and:

1. Click **Run extractor + one real search**. The page imports
   `./player-bridge.js`, calls `createExtractor({ youtubeiUrl })` with
   the real youtubei.js `18.3.0` from
   `https://esm.sh/youtubei.js@18.3.0/web` (the web platform entry; a
   jsDelivr alternative, `https://cdn.jsdelivr.net/npm/youtubei.js@18.3.0/+esm`,
   is selectable on the page to tell CDN failures from library
   failures), then runs one real Innertube search through the bridge
   handle. The session summary, the raw search payload summary, or the
   error exactly as returned appear on the page and in the console.
2. Click **Check player error surface (no playback)**. It calls
   `createPlayer` with a deliberately missing shaka URL and checks the
   rejection is a `BridgeError` with code `player/library-missing`.
   It does not load the real shaka-player or play anything; the app
   supplies the shipped build as `shakaUrl`, and real playback still
   needs the browser gate with that build.
3. Click **Check bgutils loads (no mint)**. It imports the three
   bgutils-js `4.0.3` subpaths `mintPoToken` expects
   (`https://esm.sh/bgutils-js@4.0.3/botguard`, `.../utils`,
   `.../webpo`) and reports whether `BotGuardClient`, `buildURL` /
   `GOOG_API_KEY`, and `WebPoMinter` are present. It does not run
   BotGuard or mint a token; minting needs the isolated session
   described above, which this page is not.

Expected failure modes that say nothing about the bridge itself:
YouTube rejecting cross-origin Innertube calls from a
`http://127.0.0.1` origin (CORS), bot checks or rate limits (403), and
CDN outages. `createExtractor` may still succeed in those cases because
the session is generated locally (`generate_session_locally`), with the
failure surfacing only at the search. Judge the run by the error text
the page prints, and record the outcome here or in the migration notes
once it has actually been run; until then the real library is unproven.

## What must not enter the bridge

- UI, controls, overlays, or any DOM beyond the `<video>` element the
  caller hands in.
- App state, settings, storage, history, subscriptions, SponsorBlock.
- Parsing or normalizing Innertube/Invidious/RSS payloads.
- Policy: which quality, caption, audio track, client, or fallback to
  pick; when to retry, refresh a token, or give up.
- Network filter implementations, proxy handling, or credentials.
- Bundled copies of shaka-player, youtubei.js, or bgutils-js; the
  caller supplies them as a host object, a page global, or a URL.

If a change seems to need one of these in JS, it belongs in Rust, with
at most a new plain-data call or event added here and documented above.
