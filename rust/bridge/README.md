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
caller passes the URLs of the library builds the app ships and the
bridge pulls them in with dynamic `import()`. It also sets
`window.OpenTubeXBridge` for hosts that load it as a page script.

Library versions are the ones the app already pins in `package.json`;
the bridge is written against them and must be rechecked on upgrades
(for shaka-player, also follow the upgrade checklist in
`src/renderer/components/FtShakaVideoPlayer/README.md`):

| Library | Version | Loaded from |
| --- | --- | --- |
| shaka-player | `^5.3.7` | `shakaUrl` |
| youtubei.js | `^18.3.0` | `youtubeiUrl` |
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
- Captions: `getTextTracks()`, `selectTextTrack(id | null)`,
  `addTextTrack(url, language, kind?, mimeType?, label?)`,
  `setSubtitleDelay(seconds)`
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

Not in the bridge: the Shaka UI overlay and controls (Rust renders its
own), caption styling policy, quality/caption/audio choice policy,
SponsorBlock, chapters, thumbnails, VR, fullscreen/PiP handling, and
every request/response filter implementation. Those were renderer
logic around Shaka and stay Rust.

### Extractor: `createExtractor({ youtubeiUrl, withPlayer?, language?, location?, safetyMode?, clientType?, generateSessionLocally?, fetch?, evalShim? })`

Mirrors `createInnertube` in `src/renderer/helpers/api/local.js`,
including `enable_session_cache: false` so sessions are not linked.
Resolves to a handle:

- `execute(endpoint, payload)`: raw Innertube call, always unparsed
  (`parse: false`), resolves to the response JSON. This is the main
  entry point; Rust parses.
- `getBasicInfo(videoId, { client?, poToken? })`:
  `{ playabilityStatus, basicInfo, streamingData, captions }` with
  format/manifest URLs deciphered when `withPlayer` is set.
- `decipher(url)`, `getSignatureTimestamp()`, `getContext()` (session
  context, needed for PO-token minting).
- `search`, `getChannel`, `getPlaylist`, `getComments`, `getHashtag`,
  `getPost`: the local.js entry points, returning the raw page payload
  under youtubei.js's parsed result, for Rust to parse. `resolveURL`
  goes through `execute('/navigation/resolve_url', ...)`.
- `getSearchSuggestions(query)`, `translate(text, targetLanguage)`:
  already plain results from youtubei.js.

`evalShim` replaces `Platform.shim.eval` (local.js installs its
player-script evaluator there); omit it to use youtubei.js's default.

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

Not in the bridge: session isolation, queueing, expiry timers, proxy
routing, and deciding when a token is needed. The host (Rust/Tauri)
owns those, as the Electron main process did.

## What must not enter the bridge

- UI, controls, overlays, or any DOM beyond the `<video>` element the
  caller hands in.
- App state, settings, storage, history, subscriptions, SponsorBlock.
- Parsing or normalizing Innertube/Invidious/RSS payloads.
- Policy: which quality, caption, audio track, client, or fallback to
  pick; when to retry, refresh a token, or give up.
- Network filter implementations, proxy handling, or credentials.
- Bundled copies of shaka-player, youtubei.js, or bgutils-js; the
  caller supplies their URLs.

If a change seems to need one of these in JS, it belongs in Rust, with
at most a new plain-data call or event added here and documented above.
