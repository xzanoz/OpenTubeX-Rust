// OpenTubeX thin JS bridge (phase 7). The ONLY JavaScript that stays in the
// Rust port, per Zan's decision of 2026-12-22: Shaka Player DASH/HLS
// playback, the Innertube/youtubei.js extractor, and PO-token/BotGuard.
// Everything around it (UI, controls, SponsorBlock, parsing, settings,
// quality/caption policy, network filters) is Rust. See README.md.
//
// No library is bundled here. The caller (Rust/WASM or the Tauri shell)
// loads this module and hands it the shaka-player, youtubei.js and
// bgutils-js builds it ships, as a host library object, a page global, or
// a URL pulled in with dynamic import().
// All values crossing the bridge are plain JSON-serializable data, and all
// events go to one caller-supplied callback, so Rust never touches a
// Shaka or youtubei.js object directly.

const PLAYER_EVENTS = [
  'loading', 'loaded', 'buffering', 'error', 'variantchanged', 'adaptation',
  'textchanged', 'trackschanged', 'configurationchanged', 'segmentappended',
  'timeandseekrangeupdated', 'canupdatestarttime'
]
const VIDEO_EVENTS = [
  'play', 'pause', 'playing', 'waiting', 'ended', 'seeking', 'seeked',
  'timeupdate', 'ratechange', 'volumechange', 'loadedmetadata', 'error',
  'enterpictureinpicture', 'leavepictureinpicture', 'fullscreenchange'
]

// YouTube SABR (server ABR) has no DASH/HLS manifest and Shaka has no
// built-in SABR parser: the app feeds Shaka a JSON manifest under this
// MIME type (SabrManifestParser) and serves segments through a custom
// scheme plugin (SabrSchemePlugin). The bridge hosts that registration
// itself (setupSabr below) and carries a minimal VOD/live parser plus
// UMP segment extraction, so a host hook that only fetches (the proven
// VideoPlaybackAbrRequest POST in Rust/harness code, returning the raw
// UMP response) is enough for Shaka to play. The SABR session itself
// (redirects, playback cookie, contexts, backoff, token refresh) stays
// with the host/Rust hook, because that protocol state
// machine is not bundled here. Without the data or hook a step needs,
// the hosted plugins fail with player/sabr-unsupported instead of
// inventing a manifest, an empty segment or init/index bytes.
export const SABR_MANIFEST_MIME_TYPE = 'application/sabr+json'

async function importDefault(url, globalName) {
  const mod = await import(/* @vite-ignore */ url)
  // shaka-player's compiled build is UMD: dynamic import() yields an
  // empty module namespace and the library lands on the global.
  // Verified against shaka-player 5.3.7 in a real browser.
  return mod.default ?? (globalName ? globalThis[globalName] : undefined) ?? mod
}

function pick(obj, keys) {
  const out = {}
  for (const key of keys) if (obj?.[key] !== undefined) out[key] = obj[key]
  return out
}

const variantView = track => pick(track, [
  'id', 'active', 'type', 'width', 'height', 'bandwidth', 'videoBandwidth',
  'audioBandwidth', 'codecs', 'videoCodec', 'audioCodec', 'frameRate', 'hdr',
  'language', 'label', 'roles', 'primary', 'channelsCount'
])
const textView = track => pick(track, ['id', 'active', 'language', 'label', 'kind', 'roles'])
const audioView = track => pick(track, ['id', 'active', 'language', 'label', 'roles', 'channelsCount', 'primary'])

// Uniform shape for Shaka errors, MediaError and anything else, so
// Rust matches on fixed fields instead of probing what arrived.
function errorView(error) {
  if (!error || typeof error !== 'object') {
    return { severity: null, category: null, code: null, message: String(error ?? '') }
  }
  const view = {
    severity: error.severity ?? null,
    category: error.category ?? null,
    code: error.code ?? null,
    message: String(error.message ?? '')
  }
  if (error.data !== undefined) view.data = error.data
  return view
}

function bufferedView(video) {
  const ranges = video.buffered
  if (!ranges) return []
  const buffered = []
  for (let i = 0; i < ranges.length; i++) {
    const start = ranges.start(i)
    const end = ranges.end(i)
    buffered.push({
      start: Number.isFinite(start) ? start : null,
      end: Number.isFinite(end) ? end : null
    })
  }
  return buffered
}

// Position snapshot carried by every video event, so the host never
// merges getState() into the detail. Non-finite (live duration,
// pre-metadata) becomes null: detail stays plain JSON data.
const positionView = video => ({
  currentTime: Number.isFinite(video.currentTime) ? video.currentTime : null,
  duration: Number.isFinite(video.duration) ? video.duration : null,
  paused: !!video.paused,
  buffered: bufferedView(video)
})

/**
 * Structured bridge failure. `code` is stable for Rust to match on;
 * JSON.stringify yields exactly { name, code, message }.
 * Codes: extractor/* (library-missing, library-invalid, init-failed,
 * invalid-argument, po-token-failed, request-failed, no-player),
 * player/* (library-missing, library-invalid, invalid-argument,
 * init-failed, operation-failed, destroyed, sabr-unsupported,
 * sabr-transport-unavailable, external-unsupported),
 * po-token/* (invalid-argument,
 * library-missing, library-invalid, challenge-failed, mint-failed),
 * bridge/* (invalid-argument, no-player).
 */
export class BridgeError extends Error {
  constructor(code, message, cause) {
    super(message, cause === undefined ? undefined : { cause })
    this.name = 'BridgeError'
    this.code = code
  }

  toJSON() {
    return { name: this.name, code: this.code, message: this.message }
  }
}

const bridgeFail = (code, message, cause) => new BridgeError(
  code, cause?.message ? `${message}: ${cause.message}` : message, cause)

const invalidArgument = (message, code = 'extractor/invalid-argument') => bridgeFail(code, message)

function requireNonEmptyString(value, name, code) {
  if (typeof value !== 'string' || !value.trim()) {
    throw invalidArgument(`${name} must be a non-empty string`, code)
  }
}

function requireFunction(value, name, code) {
  if (value != null && typeof value !== 'function') {
    throw invalidArgument(`${name} must be a function`, code)
  }
}

// --- SABR hosting: SabrManifestParser + SabrSchemePlugin registration ---
//
// Rust hands over plain sabrData ({ scheme, url, poToken,
// ustreamerConfig, clientInfo }) and the JSON manifest; the bridge
// registers a manifest parser for SABR_MANIFEST_MIME_TYPE and a scheme
// plugin for sabrData.scheme on the shaka instance it was given, and
// unregisters both on cleanup. The minimal parser builds the Shaka
// manifest itself: VOD variants/timeline with segment references from
// format.segments, the init/index document's sidx/cues, or a segment
// duration estimate, and for a live manifest (manifestData.live.
// targetDurationSec) the app's live window over the head the scheme
// plugin reports from LIVE_METADATA parts; the pieces that need the
// real session are host hooks, never reimplemented here:
//   umpRequest(request, { signal, progressUpdated })
//     -> the raw UMP response bytes / { data, headers?, timeMs? } for
//     one VideoPlaybackAbrRequest POST the host/Rust side performs;
//     the bridge extracts the wanted init/media segment and caches
//     complete segments the server sent ahead in the same response
//   segmentRequest(request, { signal, progressUpdated })
//     -> segment bytes / { data, uri?, headers?, timeMs? } when the
//     host already extracts segments itself (wins over umpRequest)
//   parseManifest(manifestData, { uri, config, playerInterface })
//     -> a shaka.extern.Manifest, replacing the minimal parser (or
//     supply sabrManifestParser, a factory for a real parser class,
//     or sabrSchemePlugin, a ready Shaka scheme plugin)
//   initIndexRequest(request, { signal }) -> the raw init+index
//     document for one format (bytes / { data, initRange?,
//     indexRange? }), or Rust hands the documents over as plain data
//     in sabrData.initIndexDocuments (base64 data, so they cross the
//     JSON command channel). The parser callback receives a
//     requestInitIndex(format) resolver for them and the scheme
//     plugin answers Shaka's `&init` requests from them; with neither
//     source an init request falls back to segmentRequest, and with
//     no segment callback either it rejects player/sabr-unsupported
//     instead of inventing init/index bytes.
// A legacy options.sabrSetup still wins over all of this in loadSabr.
//
// Host injection: the Rust host creates the player with only
// { shakaUrl, video, onEvent } and loadSabr commands cross send() as
// JSON, so neither path can carry the umpRequest function. The host
// therefore injects it out of band, either by calling
// setSabrUmpRequest(fn) on the bridge or by exposing
// window.OpenTubeXHost.sabrUmpRequest. The injected hook is resolved
// at segment-request time, so injecting after createPlayer or even
// after loadSabr still wires playback up; an explicit per-load or
// createPlayer sabrUmpRequest wins over the injected one, and
// setSabrUmpRequest(null) clears it. With nothing injected and no
// explicit callback, setupSabr falls back to the plain-web UMP
// transport (createWebSabrUmpRequest below) in a real browser page;
// outside one, segment requests reject player/sabr-unsupported
// naming the injection points instead of faking a segment.

const sabrUnsupported = message => bridgeFail('player/sabr-unsupported', message)

// Whether an error (or its cause/data chain, where Shaka wraps
// parser failures) carries the given bridge code.
const hasBridgeCode = (error, code, depth = 0) => {
  if (!error || typeof error !== 'object' || depth > 4) return false
  if (error.code === code) return true
  if (hasBridgeCode(error.cause, code, depth + 1)) return true
  return Array.isArray(error.data) &&
    error.data.some(item => hasBridgeCode(item, code, depth + 1))
}

// Classification markers on the plain-web transport failures a
// caller can recover from by switching source: the page fetch
// itself was rejected (network or CORS) before any UMP bytes
// arrived, or the POST answered a non-OK HTTP status. The scheme
// plugin decides when each may trigger the direct/manifest
// fallback in loadSabr (fetch rejection any time, HTTP only after
// media was delivered; see createSabrSchemePlugin).
const SABR_PLAIN_WEB_FETCH_REJECTED = 'plain-web-ump-fetch-rejected'
const SABR_PLAIN_WEB_HTTP_FAILED = 'plain-web-ump-http-failed'
const isPlainWebUmpFetchRejected = error =>
  error?.sabrTransportFailure === SABR_PLAIN_WEB_FETCH_REJECTED

let hostSabrUmpRequest = null

/** Injects (or clears, with null) the host's SABR UMP request hook. */
export function setSabrUmpRequest(request) {
  requireFunction(request, 'sabrUmpRequest', 'player/invalid-argument')
  hostSabrUmpRequest = request ?? null
}

// The host shell injects on window; in a webview/renderer window is
// the global, but in a harness (jsdom) it is a separate object, so
// read both. A throwing getter on either counts as not injected.
function openTubeXHost() {
  for (const holder of [globalThis.window, globalThis]) {
    try {
      const host = holder?.OpenTubeXHost
      if (host && (typeof host === 'object' || typeof host === 'function')) {
        return host
      }
    } catch { /* hostile getter: treat as no injection */ }
  }
  return null
}

// Late-bound stand-in for the injected hook, handed to the scheme
// plugin when no explicit umpRequest was supplied. The host hook is
// called with the host object as `this`, as a shell method expects.
const hostSabrUmpHook = () => {
  if (hostSabrUmpRequest) return hostSabrUmpRequest
  const host = openTubeXHost()
  const hook = host?.sabrUmpRequest
  return typeof hook === 'function'
    ? (request, context) => hook.call(host, request, context)
    : null
}

function injectedSabrUmpRequest(request, context) {
  const hook = hostSabrUmpHook()
  if (!hook) {
    const injected = openTubeXHost()?.sabrUmpRequest
    throw sabrUnsupported(injected != null
      ? 'window.OpenTubeXHost.sabrUmpRequest is injected but is not a function'
      : 'SABR segment request has no host/Rust callback: inject one with ' +
        'OpenTubeXBridge.setSabrUmpRequest(fn) or ' +
        'window.OpenTubeXHost.sabrUmpRequest, or pass ' +
        'options.sabrUmpRequest / options.sabrSegmentRequest / options.sabrSetup')
  }
  return hook(request, context)
}

// The Innertube client version is a session value Rust injects through
// the bridge config (options.innertubeClientVersion, or the same key in
// options.config, mirroring the innertubeClientVersion settings
// carrier); it is never invented here. It fills
// sabrData.clientInfo.clientVersion (an explicit bridge-config value
// wins over the session data) and rides on every forwarded segment
// request as the
// X-Youtube-Client-Version header, as the BotGuard request does.
function withClientVersion(sabrData, innertubeClientVersion) {
  const version = innertubeClientVersion ?? sabrData.innertubeClientVersion ??
    sabrData.clientInfo?.clientVersion ?? null
  if (version != null) {
    requireNonEmptyString(version, 'innertubeClientVersion', 'player/invalid-argument')
  }
  const enriched = { ...sabrData }
  if (version) {
    enriched.innertubeClientVersion = version
    enriched.clientInfo = { ...(sabrData.clientInfo ?? {}), clientVersion: version }
  }
  return enriched
}

function decodeSabrManifestData(uri) {
  const prefix = `data:${SABR_MANIFEST_MIME_TYPE},`
  if (typeof uri !== 'string' || !uri.startsWith(prefix)) return null
  return JSON.parse(decodeURIComponent(uri.slice(prefix.length)))
}

// --- Raw SABR init/index documents ---
//
// One document is the raw bytes covering a format's initRange and
// indexRange (what the app's scheme plugin caches from its first SABR
// response and the manifest parser slices into init data + segment
// index). Rust supplies them as plain data
// (sabrData.initIndexDocuments: an array of documents, a map by
// formatId, or one document; `data`/`dataBase64` is base64 so it
// crosses JSON, or raw bytes when the host calls in-process), or the
// host answers initIndexRequest(request, { signal }) with one.
// A document is bytes or { formatId?, itag?, data, initRange?,
// indexRange?, offset? } where offset is the stream byte the data
// starts at (default 0). Matching is by formatId
// (`${itag}-${lastModified}-${xtags}`, the app's getSabrFormatId),
// then itag, then a single unnamed document.

const sabrFormatId = format => format?.formatId ??
  (format?.itag != null
    ? `${format.itag}-${format.lastModified ?? '0'}-${format.xtags ?? ''}`
    : null)

function parseSabrUri(uri) {
  try {
    const url = new URL(uri)
    const numberParam = name => {
      const value = url.searchParams.get(name)
      const number = value == null ? null : Number(value)
      return Number.isFinite(number) ? number : null
    }
    return {
      formatId: url.searchParams.get('formatId'),
      isInit: url.searchParams.has('init'),
      streamKind: url.host || url.pathname.replace(/^\//, '') || null,
      sequenceNumber: numberParam('sq'),
      startTimeMs: numberParam('startTimeMs'),
      resolution: numberParam('resolution'),
      videoFormatId: url.searchParams.get('videoFormatId'),
      windowGeneration: numberParam('windowGeneration'),
      targetDurationMs: numberParam('targetDurationMs')
    }
  } catch {
    return {
      formatId: null, isInit: false, streamKind: null,
      sequenceNumber: null, startTimeMs: null, resolution: null,
      videoFormatId: null, windowGeneration: null, targetDurationMs: null
    }
  }
}

// `248-1700000000000-xtags` -> { itag, lastModified, xtags }; xtags can
// contain hyphens, so only the first two separators are structural
// (the app's parseSabrFormatId).
function parseSabrFormatId(formatId) {
  if (typeof formatId !== 'string') return null
  const first = formatId.indexOf('-')
  const second = first < 0 ? -1 : formatId.indexOf('-', first + 1)
  if (second < 0) return null
  const itag = Number(formatId.slice(0, first))
  if (!Number.isInteger(itag)) return null
  return {
    itag,
    lastModified: formatId.slice(first + 1, second) || '0',
    xtags: formatId.slice(second + 1)
  }
}

const sabrInvalid = message => invalidArgument(message, 'player/invalid-argument')

function sabrRangeView(range, name) {
  if (range == null) return null
  const start = Number(range.start)
  const end = Number(range.end)
  if (!Number.isInteger(start) || !Number.isInteger(end) || start < 0 || end < start) {
    throw sabrInvalid(`SABR init/index ${name} must be { start, end } with 0 <= start <= end`)
  }
  return { start, end }
}

function base64Buffer(text) {
  let binary
  try {
    binary = atob(text.replace(/\s/g, ''))
  } catch (error) {
    throw bridgeFail('player/invalid-argument',
      'SABR init/index document data is not valid base64', error)
  }
  const bytes = new Uint8Array(binary.length)
  for (let i = 0; i < binary.length; i++) bytes[i] = binary.charCodeAt(i)
  return bytes.buffer
}

async function initIndexBuffer(doc) {
  const data = doc?.dataBase64 ?? doc?.data ?? doc
  if (typeof data === 'string') return base64Buffer(data)
  if (data instanceof ArrayBuffer) return data
  if (ArrayBuffer.isView(data)) {
    return data.buffer.slice(data.byteOffset, data.byteOffset + data.byteLength)
  }
  if (Array.isArray(data) && data.every(byte => Number.isInteger(byte))) {
    return new Uint8Array(data).buffer
  }
  if (typeof doc?.arrayBuffer === 'function') return doc.arrayBuffer()
  throw sabrInvalid(
    'SABR init/index document carries no data (bytes, number array or base64)')
}

async function normalizeInitIndexDocument(doc, request) {
  if (doc == null) {
    throw sabrUnsupported(
      `SABR init/index request for ${request.formatId ?? request.uri ?? '(unknown format)'} ` +
      'returned nothing')
  }
  const data = await initIndexBuffer(doc)
  if (!data || data.byteLength === 0) {
    throw sabrUnsupported('SABR init/index document is empty')
  }
  const offset = Number(doc?.offset ?? doc?.dataStart ?? 0)
  if (!Number.isInteger(offset) || offset < 0) {
    throw sabrInvalid('SABR init/index document offset must be an integer >= 0')
  }
  const initRange = sabrRangeView(doc?.initRange ?? request.initRange, 'initRange')
  const indexRange = sabrRangeView(doc?.indexRange ?? request.indexRange, 'indexRange')
  const slice = (range, name) => {
    if (!range) return null
    if (range.start < offset || range.end - offset >= data.byteLength) {
      throw sabrInvalid(
        `SABR init/index document of ${data.byteLength} bytes at offset ${offset} ` +
        `does not cover ${name} ${range.start}-${range.end}`)
    }
    return data.slice(range.start - offset, range.end - offset + 1)
  }
  return {
    formatId: doc?.formatId ?? request.formatId ?? null,
    itag: doc?.itag ?? request.itag ?? null,
    data,
    initData: slice(initRange, 'initRange'),
    indexData: slice(indexRange, 'indexRange'),
    initRange,
    indexRange,
    offset,
    uri: doc?.uri ?? null,
    headers: doc?.headers ?? {}
  }
}

function initIndexEntries(documents) {
  if (documents == null) return []
  const isBytes = value => typeof value === 'string' ||
    value instanceof ArrayBuffer || ArrayBuffer.isView(value) ||
    (Array.isArray(value) && value.every(byte => Number.isInteger(byte)))
  if (isBytes(documents) || documents.data != null || documents.dataBase64 != null) {
    return [{ formatId: documents.formatId ?? null, itag: documents.itag ?? null, doc: documents }]
  }
  const list = Array.isArray(documents)
    ? documents.map(doc => [doc?.formatId ?? null, doc])
    : Object.entries(documents)
  return list.map(([formatId, doc]) => ({
    formatId: doc?.formatId ?? formatId,
    itag: doc?.itag ?? null,
    doc
  }))
}

/**
 * Shared resolver for raw SABR init/index documents, used by both the
 * manifest parser (handed to parseManifest as requestInitIndex) and
 * the scheme plugin (answering `&init` requests), so one document is
 * fetched once per format. resolve(format | formatId | request,
 * { signal }) -> { formatId, itag, data, initData, indexData,
 * initRange, indexRange, offset, uri, headers }; initData/indexData
 * are the range slices, null when no range is known. With no
 * documents and no initIndexRequest callback it rejects
 * player/sabr-unsupported. dispose() aborts in-flight requests and
 * drops the cache; setupSabr cleanup calls it.
 */
export function createSabrInitIndexResolver({
  documents = null, initIndexRequest = null, manifestData = null, sabrData = null
} = {}) {
  requireFunction(initIndexRequest, 'sabrInitIndexRequest', 'player/invalid-argument')
  if (documents != null && typeof documents !== 'object' && typeof documents !== 'string') {
    throw sabrInvalid('sabrInitIndexDocuments must be a document, array or map')
  }
  const entries = initIndexEntries(documents)
  const cache = new Map()
  const controllers = new Set()
  let disposed = false

  const resolve = (input = {}, { signal = null } = {}) => {
    if (disposed) {
      return Promise.reject(bridgeFail('player/operation-failed',
        'SABR init/index resolver already cleaned up'))
    }
    const fromUri = typeof input?.uri === 'string' ? parseSabrUri(input.uri) : {}
    const formatId = typeof input === 'string' ? input
      : input?.formatId ?? sabrFormatId(input?.format ?? input) ?? fromUri.formatId ?? null
    const itag = input?.itag ?? input?.format?.itag ??
      (formatId ? Number(formatId.split('-')[0]) || null : null)
    const format = input?.format ??
      manifestData?.formats?.find(candidate =>
        sabrFormatId(candidate) === formatId || candidate.itag === itag) ??
      (input?.initRange || input?.indexRange ? input : null)
    const request = {
      kind: 'init-index',
      scheme: input?.scheme ?? sabrData?.scheme ?? manifestData?.scheme ?? null,
      uri: input?.uri ?? null,
      formatId,
      itag,
      format: format ?? null,
      initRange: format?.initRange ?? input?.initRange ?? null,
      indexRange: format?.indexRange ?? input?.indexRange ?? null,
      innertubeClientVersion: sabrData?.innertubeClientVersion ?? null,
      clientInfo: sabrData?.clientInfo ?? null,
      poToken: sabrData?.poToken ?? null,
      ustreamerConfig: sabrData?.ustreamerConfig ?? null,
      sabrData
    }
    const key = formatId ?? itag ?? request.uri ?? ''
    if (cache.has(key)) return cache.get(key)
    const promise = (async () => {
      const entry = entries.find(candidate => candidate.formatId === formatId) ??
        entries.find(candidate => candidate.itag != null && candidate.itag === itag) ??
        (entries.length === 1 && entries[0].formatId == null && entries[0].itag == null
          ? entries[0] : null)
      if (entry) return normalizeInitIndexDocument(entry.doc, request)
      if (!initIndexRequest) {
        throw sabrUnsupported(
          `SABR init/index document for ${formatId ?? request.uri ?? '(unknown format)'} ` +
          'has no host/Rust source (sabrData.initIndexDocuments, ' +
          'options.sabrInitIndexRequest or options.sabrSetup)')
      }
      const controller = new AbortController()
      controllers.add(controller)
      const onAbort = () => controller.abort()
      if (signal?.aborted) controller.abort()
      else signal?.addEventListener?.('abort', onAbort, { once: true })
      let rejectAbort
      const aborted = new Promise((_resolve, reject) => { rejectAbort = reject })
      controller.signal.addEventListener('abort', () => rejectAbort(
        bridgeFail('player/operation-failed', 'SABR init/index request aborted')),
        { once: true })
      try {
        const doc = await Promise.race([
          initIndexRequest(request, { signal: controller.signal }),
          aborted
        ])
        return await normalizeInitIndexDocument(doc, request)
      } catch (error) {
        if (error instanceof BridgeError) throw error
        throw bridgeFail('player/operation-failed',
          'SABR init/index request failed', error)
      } finally {
        controllers.delete(controller)
        signal?.removeEventListener?.('abort', onAbort)
      }
    })()
    cache.set(key, promise)
    // A failed fetch must not wedge the format: a retry really retries.
    promise.catch(() => { if (cache.get(key) === promise) cache.delete(key) })
    return promise
  }

  const dispose = () => {
    disposed = true
    for (const controller of controllers) controller.abort()
    controllers.clear()
    cache.clear()
  }
  return {
    hasSource: entries.length > 0 || !!initIndexRequest,
    resolve,
    requestInitIndex: resolve,
    dispose,
    cleanup: dispose
  }
}

const SABR_CODECS_REGEX = /codecs="?([^"]+)"?/
const SABR_VIDEO_CODEC_PRIORITIES = ['av01', 'vp09', 'vp9', 'avc1']
// Audio format the app rejects to avoid a reload (googlevideo issue 42).
const SABR_REJECTED_AUDIO_XTAGS = 'CgcKAnZiEgEx'

// Segment references for one format, from plain data only: an explicit
// format.segments list ([{ startTime, endTime, sequenceNumber?,
// startTimeMs? }], seconds) the host/Rust side measured, or estimated
// references every segmentDurationSec (format or manifest level; the
// SABR server returns the segment containing startTimeMs, as the
// app's live window relies on). Null when neither is supplied; then
// createSegmentIndex derives the references from the init/index
// document's segment index (parseSabrSegmentIndex below) or rejects
// player/sabr-unsupported instead of inventing reference times.
// Per-format reference cap: a day of 1 s segments fits, while a
// manifest claiming a near-zero segmentDurationSec (or an explicit
// list past any real stream) cannot make the bridge build an
// unbounded reference array and hang/OOM the host.
const SABR_MAX_SEGMENT_REFERENCES = 100_000

function sabrSegmentReferences(format, manifestData) {
  if (Array.isArray(format.segments) &&
      format.segments.length > SABR_MAX_SEGMENT_REFERENCES) {
    throw sabrUnsupported(
      `SABR format itag ${format.itag ?? '(unknown)'} carries ` +
      `${format.segments.length} explicit segment references, past the ` +
      `${SABR_MAX_SEGMENT_REFERENCES} the bridge will build`)
  }
  if (Array.isArray(format.segments) && format.segments.length > 0) {
    const references = []
    for (const [index, segment] of format.segments.entries()) {
      const startTime = Number(segment?.startTime)
      const endTime = Number(segment?.endTime)
      if (!Number.isFinite(startTime) || !Number.isFinite(endTime) ||
          startTime < 0 || endTime <= startTime) return null
      references.push({
        startTime, endTime,
        sequenceNumber: Number.isInteger(segment.sequenceNumber)
          ? segment.sequenceNumber : index + 1,
        startTimeMs: Number.isFinite(segment.startTimeMs)
          ? segment.startTimeMs : Math.round(startTime * 1000)
      })
    }
    return references
  }
  const segmentDuration = Number(
    format.segmentDurationSec ?? format.targetDurationSec ??
    manifestData.segmentDurationSec ?? manifestData.segmentDuration)
  const duration = Number(manifestData.duration)
  if (!Number.isFinite(segmentDuration) || segmentDuration <= 0 ||
      !Number.isFinite(duration) || duration <= 0) return null
  if (duration / segmentDuration > SABR_MAX_SEGMENT_REFERENCES) {
    throw sabrUnsupported(
      `SABR segmentDurationSec ${segmentDuration} over duration ` +
      `${duration} would need over ${SABR_MAX_SEGMENT_REFERENCES} ` +
      'segment references; supply format.segments or a real ' +
      'segment duration instead')
  }
  const references = []
  for (let startTime = 0, sequence = 1; startTime < duration;
       startTime += segmentDuration, sequence++) {
    references.push({
      startTime,
      endTime: Math.min(startTime + segmentDuration, duration),
      sequenceNumber: sequence,
      startTimeMs: Math.round(startTime * 1000)
    })
  }
  return references
}

// --- VOD segment index parsing: MP4 sidx / WebM cues ---
//
// Mirrors the app's Mp4SegmentIndexParser / WebmSegmentIndexParser
// (themselves adapted from Shaka's DASH parsers) without needing a
// shaka build: plain bytes in, plain references out
// ([{ startTime, endTime, sequenceNumber, startTimeMs, startByte,
// endByte }], seconds; endByte null for the last WebM cue, whose
// byte end the cues do not state). Malformed or unsupported indexes
// throw player/sabr-unsupported naming the defect; nothing is
// estimated here.

function sabrIndexBytes(data, name) {
  if (data instanceof ArrayBuffer) return new Uint8Array(data)
  if (ArrayBuffer.isView(data)) {
    return new Uint8Array(data.buffer, data.byteOffset, data.byteLength)
  }
  if (Array.isArray(data)) return new Uint8Array(data)
  throw sabrUnsupported(`SABR segment index ${name} is not bytes`)
}

const sabrIndexFail = message =>
  sabrUnsupported(`SABR segment index ${message}`)

function parseMp4Sidx(bytes, indexOffset) {
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength)
  // Top-level box scan: indexData normally starts at the sidx box,
  // but a whole init+index document carries ftyp/moov before it.
  let boxStart = -1
  let boxSize = 0
  for (let pos = 0; pos + 8 <= bytes.length;) {
    let size = view.getUint32(pos)
    const type = String.fromCharCode(...bytes.subarray(pos + 4, pos + 8))
    let header = 8
    if (size === 1) {
      if (pos + 16 > bytes.length) break
      size = Number(view.getBigUint64(pos + 8))
      header = 16
    } else if (size === 0) {
      size = bytes.length - pos
    }
    if (!Number.isSafeInteger(size) || size < header || pos + size > bytes.length) {
      throw sabrIndexFail(`has a truncated ${type || '(unnamed)'} box`)
    }
    if (type === 'sidx') { boxStart = pos; boxSize = size; break }
    pos += size
  }
  if (boxStart < 0) throw sabrIndexFail('carries no sidx box')
  const end = boxStart + boxSize
  let pos = boxStart + 8
  const need = count => {
    if (pos + count > end) throw sabrIndexFail('sidx box is truncated')
  }
  const uint32 = () => { need(4); const value = view.getUint32(pos); pos += 4; return value }
  const uint64 = () => {
    need(8)
    const value = Number(view.getBigUint64(pos)); pos += 8
    if (!Number.isSafeInteger(value)) throw sabrIndexFail('sidx value exceeds 53 bits')
    return value
  }
  need(4)
  const version = bytes[pos]
  pos += 4 // version + flags
  if (version > 1) throw sabrIndexFail(`sidx version ${version} is not supported`)
  uint32() // reference_ID
  const timescale = uint32()
  if (timescale === 0) throw sabrIndexFail('sidx timescale is 0')
  let startTime = (version === 0 ? uint32() : uint64()) / timescale
  const firstOffset = version === 0 ? uint32() : uint64()
  need(4)
  pos += 2 // reserved
  const referenceCount = view.getUint16(pos); pos += 2
  if (referenceCount === 0) throw sabrIndexFail('sidx carries no references')
  let startByte = indexOffset + boxStart + boxSize + firstOffset
  const references = []
  for (let i = 0; i < referenceCount; i++) {
    const chunk = uint32()
    if (chunk & 0x80000000) {
      throw sabrIndexFail('hierarchical sidx references are not supported')
    }
    const referenceSize = chunk & 0x7fffffff
    const duration = uint32() / timescale
    uint32() // startsWithSap / sapType / sapDelta
    if (referenceSize === 0 || duration <= 0) {
      throw sabrIndexFail(`sidx reference ${i + 1} has no size or duration`)
    }
    references.push({
      startTime, endTime: startTime + duration,
      sequenceNumber: i + 1, startTimeMs: Math.round(startTime * 1000),
      startByte, endByte: startByte + referenceSize - 1
    })
    startTime += duration
    startByte += referenceSize
  }
  return references
}

// Minimal EBML reader: element headers only, payloads stay in place.
// Unknown-size elements (the WebM Segment) run to the buffer end, as
// in the app's EbmlParser; a known size past the end is truncation
// unless clamp is set (scanning a partial init segment).
function ebmlElement(bytes, pos, end, clamp = false) {
  if (pos >= end) return null
  const vintWidth = first => {
    if (first === 0) throw sabrIndexFail('has an invalid EBML vint')
    return 8 - Math.floor(Math.log2(first))
  }
  const idWidth = vintWidth(bytes[pos])
  if (idWidth > 4 || pos + idWidth >= end) {
    throw sabrIndexFail('has a truncated EBML element header')
  }
  let id = 0
  for (let i = 0; i < idWidth; i++) id = 256 * id + bytes[pos + i]
  const sizePos = pos + idWidth
  const sizeWidth = vintWidth(bytes[sizePos])
  if (sizePos + sizeWidth > end) {
    throw sabrIndexFail('has a truncated EBML element header')
  }
  let size = bytes[sizePos] & (0xff >> sizeWidth)
  let unknown = size === (0xff >> sizeWidth)
  for (let i = 1; i < sizeWidth; i++) {
    size = 256 * size + bytes[sizePos + i]
    unknown = unknown && bytes[sizePos + i] === 0xff
  }
  if (!Number.isSafeInteger(size)) throw sabrIndexFail('EBML element size exceeds 53 bits')
  const dataStart = sizePos + sizeWidth
  let dataEnd = unknown ? end : dataStart + size
  if (dataEnd > end) {
    if (!clamp) throw sabrIndexFail('has a truncated EBML element')
    dataEnd = end
  }
  return { id, dataStart, dataEnd }
}

function ebmlUint(bytes, element) {
  const length = element.dataEnd - element.dataStart
  if (length === 0 || length > 8 ||
      (length === 8 && bytes[element.dataStart] & 0xe0)) {
    throw sabrIndexFail('has an out-of-range EBML integer')
  }
  let value = 0
  for (let pos = element.dataStart; pos < element.dataEnd; pos++) {
    value = 256 * value + bytes[pos]
  }
  return value
}

const EBML = {
  header: 0x1a45dfa3, segment: 0x18538067, info: 0x1549a966,
  timestampScale: 0x2ad7b1, duration: 0x4489, cues: 0x1c53bb6b,
  cuePoint: 0xbb, cueTime: 0xb3, cueTrackPositions: 0xb7,
  cueClusterPosition: 0xf1
}

function parseWebmCues(initBytes, cueBytes, initOffset, fallbackDuration) {
  // Init segment: EBML header, then Segment holding Info with the
  // timestamp scale and (usually) the duration the last cue ends at.
  let element = ebmlElement(initBytes, 0, initBytes.length, true)
  if (element?.id !== EBML.header) throw sabrIndexFail('init data is not WebM (no EBML header)')
  element = ebmlElement(initBytes, element.dataEnd, initBytes.length, true)
  if (element?.id !== EBML.segment) throw sabrIndexFail('WebM init data carries no Segment element')
  const segmentOffset = initOffset + element.dataStart
  let timecodeScale = 1000000 / 1000000000 // default: milliseconds
  let duration = null
  for (let pos = element.dataStart; pos < element.dataEnd;) {
    let child
    try { child = ebmlElement(initBytes, pos, element.dataEnd, true) } catch { break }
    if (!child) break
    if (child.id === EBML.info) {
      for (let at = child.dataStart; at < child.dataEnd;) {
        const field = ebmlElement(initBytes, at, child.dataEnd)
        if (!field) break
        if (field.id === EBML.timestampScale) {
          timecodeScale = ebmlUint(initBytes, field) / 1000000000
        } else if (field.id === EBML.duration) {
          const length = field.dataEnd - field.dataStart
          const view = new DataView(
            initBytes.buffer, initBytes.byteOffset + field.dataStart, length)
          if (length === 4) duration = view.getFloat32(0)
          else if (length === 8) duration = view.getFloat64(0)
          else throw sabrIndexFail('WebM Duration is not a 32/64-bit float')
        }
        at = field.dataEnd
      }
      break
    }
    pos = child.dataEnd
  }
  if (timecodeScale <= 0) throw sabrIndexFail('WebM timestamp scale is 0')
  duration = duration == null ? fallbackDuration : duration * timecodeScale
  if (!Number.isFinite(duration) || duration <= 0) {
    throw sabrIndexFail('WebM cues carry no duration for the last segment')
  }
  const cues = ebmlElement(cueBytes, 0, cueBytes.length)
  if (cues?.id !== EBML.cues) throw sabrIndexFail('index data is not a WebM Cues element')
  const points = []
  for (let pos = cues.dataStart; pos < cues.dataEnd;) {
    const point = ebmlElement(cueBytes, pos, cues.dataEnd)
    if (!point) break
    pos = point.dataEnd
    if (point.id !== EBML.cuePoint) continue
    let time = null
    let clusterPosition = null
    for (let at = point.dataStart; at < point.dataEnd;) {
      const field = ebmlElement(cueBytes, at, point.dataEnd)
      if (!field) break
      at = field.dataEnd
      if (field.id === EBML.cueTime) time = ebmlUint(cueBytes, field) * timecodeScale
      else if (field.id === EBML.cueTrackPositions) {
        for (let inner = field.dataStart; inner < field.dataEnd;) {
          const track = ebmlElement(cueBytes, inner, field.dataEnd)
          if (!track) break
          inner = track.dataEnd
          if (track.id === EBML.cueClusterPosition) {
            clusterPosition = ebmlUint(cueBytes, track)
          }
        }
      }
    }
    if (time == null || clusterPosition == null) {
      throw sabrIndexFail('WebM cue point lacks CueTime or CueClusterPosition')
    }
    points.push({ time, startByte: segmentOffset + clusterPosition })
  }
  if (points.length === 0) throw sabrIndexFail('WebM cues carry no cue points')
  return points.map((point, index) => {
    const next = points[index + 1]
    const endTime = next ? next.time : duration
    if (point.time < 0 || endTime <= point.time ||
        (next && next.startByte <= point.startByte)) {
      throw sabrIndexFail('WebM cue points are not strictly increasing')
    }
    return {
      startTime: point.time, endTime,
      sequenceNumber: index + 1, startTimeMs: Math.round(point.time * 1000),
      startByte: point.startByte, endByte: next ? next.startByte - 1 : null
    }
  })
}

/**
 * Derives the VOD segment list for one format from its init/index
 * document: MP4 sidx (indexData) or WebM cues (indexData + the init
 * segment's Info). indexOffset/initOffset are the stream bytes
 * indexData[0]/initData[0] sit at (the format's indexRange/initRange
 * starts), so startByte/endByte are stream-absolute. duration (the
 * manifest's, seconds) ends the last WebM cue when the init Info
 * carries none. Throws player/sabr-unsupported on a malformed or
 * unsupported index; never estimates.
 */
export function parseSabrSegmentIndex({
  mimeType = null, initData = null, indexData = null,
  indexOffset = 0, initOffset = 0, duration = null
} = {}) {
  const indexBytes = sabrIndexBytes(indexData, 'indexData')
  if (indexBytes.length === 0) throw sabrIndexFail('index data is empty')
  const webm = typeof mimeType === 'string'
    ? mimeType.includes('webm')
    : indexBytes.length >= 4 &&
      indexBytes[0] === 0x1c && indexBytes[1] === 0x53 &&
      indexBytes[2] === 0xbb && indexBytes[3] === 0x6b
  if (!webm) return parseMp4Sidx(indexBytes, indexOffset)
  return parseWebmCues(
    sabrIndexBytes(initData, 'initData'), indexBytes, initOffset, duration)
}

// --- SABR live head + live window ---
//
// Mirrors the app's sabrProtocol live head and SabrManifestParser's
// SabrLiveWindow: YouTube numbers live segments by sq and reports the
// newest deliverable one (head) in LIVE_METADATA UMP parts; segment
// times are estimated from the head and the target duration, then
// re-timed from delivered segments. The scheme plugin publishes heads
// and delivered live segments by scheme (the app's SabrLiveEvents),
// the manifest parser's window subscribes; stop() unsubscribes.

const SABR_LIVE_HEAD_TIME_MS = Number.MAX_SAFE_INTEGER
const SABR_LIVE_UPDATE_INTERVAL_MS = 1000
const SABR_MAX_PREDICTED_LIVE_SEGMENTS = 3
// Window-size cap, same budget as VOD segment references: the head
// is server data, so a seekable range (or a sequence jump between
// heads) claiming billions of segments must clamp to the newest
// window instead of building references until the host hangs/OOMs.
// A day of 1 s segments still fits; older live segments drop.
const SABR_MAX_LIVE_WINDOW_SEGMENTS = SABR_MAX_SEGMENT_REFERENCES

function sabrTicksToMs(ticks, timescale) {
  const value = Number(ticks)
  return ticks != null && timescale > 0 && Number.isFinite(value) &&
    value >= 0
    ? value * 1000 / timescale : undefined
}

// Seekable bounds that invert would drive the window math
// negative; both fall back to the head time, as in the net parser.
function sabrSeekablePair(min, max, timeMs) {
  return min <= max ? [min, max] : [timeMs, timeMs]
}

/**
 * Live head from a SabrLiveMetadata-shaped object (the googlevideo
 * proto fields, as parseSabrUmpResponse reads them off the wire), or
 * null when it names no usable head. receivedAtMs is the local time
 * the head was reported; the window predicts past it from there.
 */
export function parseSabrLiveHead(liveMetadata, receivedAtMs = Date.now()) {
  if (!liveMetadata || typeof liveMetadata !== 'object') return null
  const sequenceNumber = Number(liveMetadata.headSequenceNumber)
  const timeMs = Number(liveMetadata.headTimeMs)
  if (!Number.isSafeInteger(sequenceNumber) || sequenceNumber <= 0 ||
      !Number.isFinite(timeMs) || timeMs < 0) return null
  const [minSeekableTimeMs, maxSeekableTimeMs] = sabrSeekablePair(
    sabrTicksToMs(liveMetadata.minSeekableTimeTicks,
      liveMetadata.minSeekableTimescale) ?? timeMs,
    sabrTicksToMs(liveMetadata.maxSeekableTimeTicks,
      liveMetadata.maxSeekableTimescale) ?? timeMs,
    timeMs)
  return {
    sequenceNumber,
    timeMs,
    minSeekableTimeMs,
    maxSeekableTimeMs,
    receivedAtMs
  }
}

// A head as plain data ({ sequenceNumber, timeMs, minSeekableTimeMs,
// maxSeekableTimeMs, receivedAtMs? }), from a host callback, the
// manifest, or the scheme plugin's JSON answer; null when unusable.
function normalizeSabrLiveHead(head) {
  if (!head || typeof head !== 'object') return null
  if (head.headSequenceNumber != null) return parseSabrLiveHead(head)
  const sequenceNumber = Number(head.sequenceNumber)
  const timeMs = Number(head.timeMs)
  if (!Number.isSafeInteger(sequenceNumber) || sequenceNumber <= 0 ||
      !Number.isFinite(timeMs) || timeMs < 0) return null
  const seekable = value => Number.isFinite(Number(value)) && value != null &&
    Number(value) >= 0
    ? Number(value) : timeMs
  const [minSeekableTimeMs, maxSeekableTimeMs] = sabrSeekablePair(
    seekable(head.minSeekableTimeMs), seekable(head.maxSeekableTimeMs), timeMs)
  return {
    sequenceNumber,
    timeMs,
    minSeekableTimeMs,
    maxSeekableTimeMs,
    receivedAtMs: Number.isFinite(Number(head.receivedAtMs)) &&
      head.receivedAtMs != null ? Number(head.receivedAtMs) : Date.now()
  }
}

function decodeSabrLiveHeadData(data) {
  if (data && typeof data === 'object' && !ArrayBuffer.isView(data) &&
      !(data instanceof ArrayBuffer)) {
    return normalizeSabrLiveHead(data.liveHead ?? data)
  }
  try {
    const text = typeof data === 'string' ? data
      : new TextDecoder().decode(data)
    return normalizeSabrLiveHead(JSON.parse(text))
  } catch { return null }
}

const sabrLiveListeners = new Map() // scheme -> { head: Set, segment: Set }
function onSabrLiveEvent(scheme, kind, listener) {
  let byKind = sabrLiveListeners.get(scheme)
  if (!byKind) {
    byKind = { head: new Set(), segment: new Set() }
    sabrLiveListeners.set(scheme, byKind)
  }
  byKind[kind].add(listener)
  return () => {
    byKind[kind].delete(listener)
    if (byKind.head.size === 0 && byKind.segment.size === 0 &&
        sabrLiveListeners.get(scheme) === byKind) {
      sabrLiveListeners.delete(scheme)
    }
  }
}
function publishSabrLiveEvent(scheme, kind, value) {
  for (const listener of sabrLiveListeners.get(scheme)?.[kind] ?? []) {
    try { listener(value) } catch { /* a stale window must not break delivery */ }
  }
}

/**
 * Lists the segments of a live SABR stream, estimated from the head
 * and target duration and re-timed from delivered segments (the
 * app's SabrLiveWindow, on the shaka media classes handed in).
 * Live segments are self-initializing: references carry no init
 * segment and ask by sq + request time (the segment's middle, since
 * SABR returns the segment containing the requested time).
 */
class SabrLiveWindow {
  constructor(head, targetDuration, media) {
    this._targetDuration = targetDuration
    this._media = media
    this._head = head
    this._segments = []
    this._streams = new Map()
    this._intervalId = null
    this._removeHeadListener = null
    this._removeSegmentListener = null
    this._referenceSegments = new WeakMap()
    this._generation = 0
    this._refreshHead = async () => {}
    this._headRefreshedAtMs = 0

    // Clamped both ways: a min-seekable past the head time would
    // start the window after its end (no segments, then a crash on
    // the empty window), and a huge seekable range hits the cap.
    const seekableSegments = Math.min(
      SABR_MAX_LIVE_WINDOW_SEGMENTS - 1,
      Math.max(0, Math.floor(
        (head.timeMs - head.minSeekableTimeMs) / 1000 / targetDuration)))
    this._appendSegments(
      Math.max(1, head.sequenceNumber - seekableSegments), head.sequenceNumber)

    // Start a few segments behind the head, at or before the maximum
    // seekable time (the app's delay: SABR delivers no segment that
    // starts after it, and playing from there leaves no fetch time).
    const end = this._segments.at(-1).endTime
    const delay = Math.max(end - head.maxSeekableTimeMs / 1000, 4 * targetDuration)

    this.presentationTimeline = new media.PresentationTimeline(0, delay)
    this.presentationTimeline.setStatic(false)
    // The server only reports segments that exist, so the edge must
    // not run ahead of them.
    this.presentationTimeline.setClampLiveEdgeToSegments(true)
    this.presentationTimeline.notifyMaxSegmentDuration(targetDuration)
    this.presentationTimeline.notifySegments(this._segments)
    this._updateAvailabilityDuration()
  }

  start(scheme, refreshHead) {
    this._refreshHead = refreshHead
    this._removeHeadListener = onSabrLiveEvent(scheme, 'head', head => {
      // Audio and video requests can report heads out of order.
      if (head.sequenceNumber < this._head.sequenceNumber) return
      this._head = head
      this._update()
    })
    this._removeSegmentListener = onSabrLiveEvent(scheme, 'segment',
      segment => this._retime(segment))
    // A paused player makes no requests, so follow the clock
    // between head reports.
    this._intervalId = setInterval(() => this._update(),
      SABR_LIVE_UPDATE_INTERVAL_MS)
    this._intervalId?.unref?.()
  }

  stop() {
    clearInterval(this._intervalId)
    this._intervalId = null
    this._removeHeadListener?.()
    this._removeHeadListener = null
    this._removeSegmentListener?.()
    this._removeSegmentListener = null
    this._streams.clear()
  }

  openSegmentIndex(stream, url) {
    this._streams.set(stream, url)
    stream.segmentIndex = new this._media.SegmentIndex(
      this._segments.map(segment => this._createReference(stream, url, segment)))
  }

  closeSegmentIndex(stream) {
    this._streams.delete(stream)
  }

  _update() {
    const head = this._head
    const targetDurationMs = this._targetDuration * 1000
    // Segments past the head become available every target duration;
    // expect them for a while, then ask for a fresh head.
    const elapsedSegments = Math.max(0,
      Math.floor((Date.now() - head.receivedAtMs) / targetDurationMs))
    const lastSequenceNumber = head.sequenceNumber +
      Math.min(elapsedSegments, SABR_MAX_PREDICTED_LIVE_SEGMENTS)
    if (elapsedSegments > SABR_MAX_PREDICTED_LIVE_SEGMENTS &&
        Date.now() - this._headRefreshedAtMs >= targetDurationMs) {
      this._headRefreshedAtMs = Date.now()
      this._refreshHead().catch(() => {})
    }
    const previousLast = this._segments.at(-1).sequenceNumber
    const added = this._appendSegments(previousLast + 1, lastSequenceNumber)
    this.presentationTimeline.notifySegments(added)
    this._updateAvailabilityDuration()
    let windowStart = this.presentationTimeline.getSegmentAvailabilityStart()
    // A head jump can add a whole capped window on top of the old
    // one; drop the oldest past the cap and evict their references
    // too, or repeated jumps grow both without bound.
    if (this._segments.length > SABR_MAX_LIVE_WINDOW_SEGMENTS) {
      this._segments.splice(
        0, this._segments.length - SABR_MAX_LIVE_WINDOW_SEGMENTS)
      windowStart = Math.max(windowStart, this._segments[0].startTime)
    }
    for (const [stream, url] of this._streams) {
      stream.segmentIndex?.mergeAndEvict(
        added.map(segment => this._createReference(stream, url, segment)),
        windowStart)
    }
    const firstAvailable = this._segments.findIndex(
      segment => segment.endTime > windowStart)
    if (firstAvailable > 0) this._segments.splice(0, firstAvailable)
  }

  // Renumber/re-time from a delivered segment whose real start the
  // window estimated wrong (the app's _retime; see its comment).
  _retime({ windowSequenceNumber, windowGeneration, sequenceNumber, startMs }) {
    if (windowGeneration !== this._generation) return
    const segments = this._segments
    const first = segments[0].sequenceNumber
    const last = segments.at(-1).sequenceNumber
    const start = startMs / 1000
    const delivered = segments[sequenceNumber - first]
    if (!Number.isFinite(start) ||
        (delivered &&
          Math.abs(delivered.startTime - start) < this._targetDuration / 2) ||
        !segments[windowSequenceNumber - first] || sequenceNumber > last) {
      return
    }
    const head = this._head
    let duration = (head.timeMs / 1000 - start) /
      (head.sequenceNumber - sequenceNumber)
    if (!(duration > this._targetDuration / 2 &&
        duration < this._targetDuration * 2)) {
      duration = this._targetDuration
    }
    const startOf = number => start + (number - sequenceNumber) * duration
    this._generation++
    const offset = sequenceNumber - windowSequenceNumber
    for (const segment of segments) {
      segment.sequenceNumber += offset
      segment.startTime = startOf(segment.sequenceNumber)
      segment.endTime = startOf(segment.sequenceNumber + 1)
      segment.requestTimeMs =
        Math.round((segment.startTime + duration / 2) * 1000)
    }
    const kept = segments.findIndex(segment => segment.sequenceNumber > last)
    if (kept >= 0) segments.splice(kept)
    const windowStart = this.presentationTimeline.getSegmentAvailabilityStart()
    for (const stream of this._streams.keys()) {
      if (!stream.segmentIndex) continue
      let lastReference = null
      for (const reference of stream.segmentIndex) {
        const segment = this._referenceSegments.get(reference)
        if (!segment) continue
        reference.startTime = segment.startTime
        reference.endTime = segment.endTime
        if (segment.sequenceNumber <= last) lastReference = reference
      }
      if (lastReference) {
        stream.segmentIndex.mergeAndEvict([lastReference], windowStart)
      }
    }
    this._update()
  }

  _appendSegments(first, last) {
    const head = this._head
    const added = []
    // Single choke point for the window cap: never build more
    // than the newest capped range, however far the head jumped.
    if (last - first + 1 > SABR_MAX_LIVE_WINDOW_SEGMENTS) {
      first = last - SABR_MAX_LIVE_WINDOW_SEGMENTS + 1
    }
    for (let sequenceNumber = first; sequenceNumber <= last; sequenceNumber++) {
      const estimatedStart = head.timeMs / 1000 +
        (sequenceNumber - head.sequenceNumber) * this._targetDuration
      const previous = this._segments.at(-1)
      const startTime = previous
        ? Math.max(previous.endTime, estimatedStart) : estimatedStart
      const estimatedEnd = estimatedStart + this._targetDuration
      const endTime = estimatedEnd > startTime
        ? estimatedEnd : startTime + this._targetDuration
      const segment = {
        sequenceNumber, startTime, endTime,
        requestTimeMs: Math.round((estimatedStart + this._targetDuration / 2) * 1000)
      }
      this._segments.push(segment)
      added.push(segment)
    }
    return added
  }

  _updateAvailabilityDuration() {
    const end = this._segments.at(-1).endTime
    this.presentationTimeline.setSegmentAvailabilityDuration(
      Math.max(end - this._head.minSeekableTimeMs / 1000, this._targetDuration))
  }

  _createReference(stream, url, segment) {
    const targetDurationMs = Math.round(this._targetDuration * 1000)
    const uris = () => [`${url}&windowGeneration=${this._generation}` +
      `&targetDurationMs=${targetDurationMs}` +
      `&startTimeMs=${segment.requestTimeMs}&sq=${segment.sequenceNumber}`]
    const reference = new this._media.SegmentReference(
      segment.startTime, segment.endTime, uris, 0, null, null, 0, 0, Infinity)
    reference.mimeType = stream.mimeType
    reference.codecs = stream.codecs
    this._referenceSegments.set(reference, segment)
    return reference
  }
}

function sabrStreamBase(format, id, type, codecs) {
  return {
    type,
    id,
    originalId: sabrFormatId(format),
    mimeType: String(format.mimeType).split(';', 1)[0],
    codecs,
    fullMimeTypes: new Set([format.mimeType]),
    bandwidth: Number(format.bitrate) || 0,
    segmentIndex: null,
    accessibilityPurpose: null,
    closedCaptions: null,
    drmInfos: [],
    emsgSchemeIdUris: null,
    encrypted: false,
    external: false,
    fastSwitching: false,
    forced: false,
    groupId: null,
    isAudioMuxedInVideo: false,
    keyIds: new Set(),
    trickModeVideo: null
  }
}

/**
 * Minimal Shaka manifest from the SABR JSON manifest, mirroring the
 * app's SabrManifestParser shapes (stream/variant fields, segment
 * URI form) without storyboards. VOD segment references come from
 * format.segments, else the init/index document's sidx/cues
 * (parseSabrSegmentIndex, in createSegmentIndex where the document
 * is fetched), else a segment-duration estimate. A live manifest
 * (live.targetDurationSec) builds the app's live window over the
 * head requestLiveHead fetches (the scheme plugin's LIVE_METADATA
 * answer, a host callback, or networkingEngine), falling back to a
 * plain live.head in the manifest; registerLiveWindow hands the
 * window to the parser so stop() can stop it. A format with no
 * references, a live manifest with no usable head, or a shaka build
 * without the media classes rejects player/sabr-unsupported naming
 * what the host must supply instead.
 */
async function buildMinimalSabrManifest(manifestData, {
  shaka, config, requestInitIndex, hasInitIndexSource,
  requestLiveHead = null, registerLiveWindow = null
}) {
  const media = shaka?.media
  if (typeof media?.PresentationTimeline !== 'function' ||
      typeof media?.SegmentIndex !== 'function' ||
      typeof media?.SegmentReference !== 'function' ||
      typeof media?.InitSegmentReference !== 'function') {
    throw sabrUnsupported(
      'SABR manifest received, but the shaka build has no media classes ' +
      'for the bridge parser; supply options.sabrManifestParser, ' +
      'options.parseSabrManifest or options.sabrSetup')
  }
  const live = manifestData.live ?? null
  const targetDuration = Number(live?.targetDurationSec)
  if (live && (!Number.isFinite(targetDuration) || targetDuration <= 0)) {
    throw sabrUnsupported(
      'SABR live manifest carries no positive live.targetDurationSec, ' +
      'so no live window can be built')
  }
  const duration = Number(manifestData.duration)
  if (!live && (!Number.isFinite(duration) || duration <= 0)) {
    throw sabrUnsupported(
      'SABR manifest carries no positive duration, so no presentation ' +
      'timeline can be built')
  }
  const scheme = manifestData.scheme
  if (typeof scheme !== 'string' || !scheme) {
    throw sabrUnsupported('SABR manifest carries no scheme for segment URIs')
  }
  const disableVideo = !!config?.disableVideo
  const formats = manifestData.formats.filter(format =>
    typeof format?.mimeType === 'string' &&
    SABR_CODECS_REGEX.test(format.mimeType) &&
    !(format.mimeType.startsWith('audio/') &&
      format.xtags === SABR_REJECTED_AUDIO_XTAGS))
  const audioFormats = formats.filter(format => format.mimeType.startsWith('audio/'))
  const videoFormats = disableVideo
    ? [] : formats.filter(format => format.mimeType.startsWith('video/'))
  if (audioFormats.length === 0 || (!disableVideo && videoFormats.length === 0)) {
    throw sabrUnsupported(
      'SABR manifest needs at least one audio and one video format ' +
      `(got ${audioFormats.length} audio, ${videoFormats.length} video)`)
  }
  // Audio-only playback still names a video format to the server.
  const worstVideo = formats
    .filter(format => format.mimeType.startsWith('video/') && format.width !== undefined)
    .sort((a, b) => (Number(a.bitrate) || 0) - (Number(b.bitrate) || 0))[0]
  const fakeVideoFormatId = disableVideo && worstVideo ? sabrFormatId(worstVideo) : null

  let liveWindow = null
  let presentationTimeline
  if (live) {
    const timelineProto = media.PresentationTimeline.prototype
    if (typeof timelineProto?.setClampLiveEdgeToSegments !== 'function' ||
        typeof timelineProto?.notifySegments !== 'function' ||
        typeof timelineProto?.notifyMaxSegmentDuration !== 'function' ||
        typeof timelineProto?.getSegmentAvailabilityStart !== 'function' ||
        typeof media.SegmentIndex.prototype?.mergeAndEvict !== 'function') {
      throw sabrUnsupported(
        'SABR live manifest received, but the shaka build has no live ' +
        'timeline/segment-index methods for the bridge parser; supply ' +
        'options.sabrManifestParser, options.parseSabrManifest or ' +
        'options.sabrSetup')
    }
    const headRequest = {
      scheme, audioFormat: audioFormats[0],
      videoFormat: worstVideo ?? videoFormats[0] ?? null, manifestData
    }
    const head = normalizeSabrLiveHead(requestLiveHead
      ? await requestLiveHead(headRequest)
      : live.head)
    if (!head) {
      throw sabrUnsupported(
        'SABR live manifest carries no usable live head: the scheme ' +
        'plugin/host hook must answer the live-head request with a ' +
        'LIVE_METADATA head, or the manifest must carry live.head')
    }
    liveWindow = new SabrLiveWindow(head, targetDuration, media)
    registerLiveWindow?.(liveWindow)
    presentationTimeline = liveWindow.presentationTimeline
    liveWindow.start(scheme, requestLiveHead
      ? async () => {
          const refreshed = normalizeSabrLiveHead(
            await requestLiveHead(headRequest))
          if (refreshed) publishSabrLiveEvent(scheme, 'head', refreshed)
        }
      : async () => {})
  } else {
    presentationTimeline = new media.PresentationTimeline(0, 0, true)
    presentationTimeline.setStatic(true)
    presentationTimeline.setSegmentAvailabilityDuration(Infinity)
    presentationTimeline.lockStartTime()
    presentationTimeline.setDuration(duration)
  }

  let currentId = 0
  const makeStream = format => {
    const codecs = format.mimeType.match(SABR_CODECS_REGEX)?.[1]
    if (!codecs) {
      throw sabrUnsupported(
        `SABR format itag ${format.itag ?? '(unknown)'} carries no codecs ` +
        'in its mimeType, so Shaka cannot be told what to decode')
    }
    const explicit = Array.isArray(format.segments) && format.segments.length > 0
    const references = liveWindow
      ? null : sabrSegmentReferences(format, manifestData)
    if (!liveWindow && !references && !hasInitIndexSource) {
      throw sabrUnsupported(
        `SABR format itag ${format.itag ?? '(unknown)'} carries no segment ` +
        'references: supply format.segments or segmentDurationSec in the ' +
        'manifest, init/index documents for its sidx/cues, or a host ' +
        'parser (options.parseSabrManifest)')
    }
    const isAudio = format.mimeType.startsWith('audio/')
    const stream = sabrStreamBase(format, currentId++, isAudio ? 'audio' : 'video', codecs)
    if (isAudio) {
      const role = format.isDrc ? 'drc'
        : format.isVoiceBoost ? 'voice-boost'
        : format.isDubbed ? 'dubbed'
        : format.isAutoDubbed ? 'dubbed-auto'
        : format.isDescriptive ? 'descriptive'
        : format.isSecondary ? 'secondary'
        : format.isOriginal ? 'main' : null
      Object.assign(stream, {
        audioSamplingRate: format.audioSampleRate ?? null,
        channelsCount: format.audioChannels ?? null,
        label: format.label ?? null,
        language: format.language ?? 'und',
        originalLanguage: format.language ?? null,
        spatialAudio: !!format.spatialAudio,
        roles: role ? [role] : [],
        primary: role === 'main'
      })
    } else {
      Object.assign(stream, {
        width: format.width, height: format.height,
        frameRate: format.frameRate,
        colorGamut: format.colorPrimaries === 'BT2020' ? 'rec2020' : 'srgb',
        hdr: format.colorTransferCharacteristics === 'SMPTEST2084' ? 'PQ'
          : format.colorTransferCharacteristics === 'ARIB_STD_B67' ? 'HLG' : 'SDR',
        roles: [],
        audioSamplingRate: null, channelsCount: null,
        label: null, language: 'und', originalLanguage: null,
        primary: false, spatialAudio: false
      })
    }
    let baseUrl = `${scheme}:${stream.type}?formatId=${encodeURIComponent(stream.originalId)}`
    if (fakeVideoFormatId) baseUrl += `&videoFormatId=${encodeURIComponent(fakeVideoFormatId)}`
    if (format.isDrc) baseUrl += '&drc'
    else if (format.isVoiceBoost) baseUrl += '&vb'
    if (!isAudio) baseUrl += `&resolution=${format.height || 360}`
    stream.createSegmentIndex = async () => {
      if (stream.segmentIndex) return
      if (liveWindow) {
        liveWindow.openSegmentIndex(stream, baseUrl)
        return
      }
      // Embed the init bytes when Rust/host supplied the document;
      // without them (or if that fetch fails) Shaka asks the scheme
      // plugin for `&init`, which surfaces the real error there.
      let initData = null
      let segmentReferences = references
      let docError = null
      let appendWindowEnd = Infinity
      if (hasInitIndexSource) {
        let doc = null
        try {
          doc = await requestInitIndex(format)
          initData = doc.initData ?? doc.data ?? null
        } catch (error) { docError = error /* &init below reports it */ }
        // The document's own sidx/cues outrank the duration estimate
        // (explicit format.segments still win); a document that does
        // not parse falls back to the estimate when there is one.
        if (doc && !explicit) {
          try {
            segmentReferences = parseSabrSegmentIndex({
              mimeType: stream.mimeType,
              initData: doc.initData ?? doc.data,
              indexData: doc.indexData ?? doc.data,
              indexOffset: doc.indexData
                ? doc.indexRange?.start ?? format.indexRange?.start ?? doc.offset ?? 0
                : doc.offset ?? 0,
              initOffset: doc.initData
                ? doc.initRange?.start ?? format.initRange?.start ?? doc.offset ?? 0
                : doc.offset ?? 0,
              duration
            })
            appendWindowEnd = duration
          } catch (error) {
            if (!segmentReferences) throw error
          }
        }
      }
      if (!segmentReferences) {
        // The document fetch failure is the real cause (redirect
        // handshake, attestation, network); do not mask it as a
        // missing-references manifest defect.
        if (docError) throw docError
        throw sabrUnsupported(
          `SABR format itag ${format.itag ?? '(unknown)'} segment references ` +
          'could not be derived: no format.segments, no segmentDurationSec ' +
          'estimate, and no usable sidx/cues in its init/index document')
      }
      const initRange = sabrRangeView(format.initRange, 'initRange')
      const initReference = new media.InitSegmentReference(
        () => [`${baseUrl}&init`],
        initRange?.start ?? 0, initRange?.end ?? null,
        {
          contentType: stream.type, bandwidth: stream.bandwidth,
          mimeType: stream.mimeType, codecs: stream.codecs,
          language: stream.language, label: stream.label,
          audioSamplingRate: stream.audioSamplingRate,
          channelsCount: stream.channelsCount,
          width: stream.width ?? null, height: stream.height ?? null,
          frameRate: stream.frameRate ?? null, roles: stream.roles,
          pixelAspectRatio: null
        },
        null, initData, null)
      initReference.mimeType = stream.mimeType
      initReference.codecs = stream.codecs
      const shakaReferences = segmentReferences.map(reference => {
        const uri = `${baseUrl}&sq=${reference.sequenceNumber}` +
          `&startTimeMs=${reference.startTimeMs}`
        const segmentReference = new media.SegmentReference(
          reference.startTime, reference.endTime, () => [uri],
          reference.startByte ?? 0, reference.endByte ?? null,
          initReference, 0, 0, appendWindowEnd)
        segmentReference.mimeType = stream.mimeType
        segmentReference.codecs = stream.codecs
        return segmentReference
      })
      stream.segmentIndex = new media.SegmentIndex(shakaReferences)
    }
    stream.closeSegmentIndex = () => {
      liveWindow?.closeSegmentIndex(stream)
      stream.segmentIndex?.release?.()
      stream.segmentIndex = null
    }
    return stream
  }

  const audioStreams = audioFormats.map(makeStream)
    .sort((a, b) => b.bandwidth - a.bandwidth)
  const videoStreams = videoFormats.map(makeStream).sort((a, b) =>
    SABR_VIDEO_CODEC_PRIORITIES.findIndex(codec => a.codecs.startsWith(codec)) -
    SABR_VIDEO_CODEC_PRIORITIES.findIndex(codec => b.codecs.startsWith(codec)))

  const variants = []
  for (const audio of audioStreams) {
    for (const video of disableVideo ? [null] : videoStreams) {
      variants.push({
        id: variants.length,
        audio, video,
        bandwidth: audio.bandwidth + (video?.bandwidth ?? 0),
        language: audio.language,
        allowedByApplication: true,
        allowedByKeySystem: true,
        decodingInfos: [],
        disabledUntilTime: 0,
        primary: audio.primary
      })
    }
  }

  const textStreams = []
  // Live captions are segmented like the media (text/mp4, the app's
  // SABR_LIVE_CAPTION_MIME_TYPE), unlike VOD caption files below.
  if (liveWindow) {
    for (const caption of manifestData.liveCaptions ?? []) {
      if (caption?.itag == null) continue
      const stream = {
        ...sabrStreamBase(
          { mimeType: 'text/mp4', bitrate: 0 }, currentId++, 'text', ''),
        originalId: sabrFormatId(caption),
        label: caption.label ?? null,
        language: caption.language ?? 'und',
        originalLanguage: caption.language ?? null,
        kind: 'captions',
        audioSamplingRate: null, channelsCount: null,
        primary: false, roles: [], spatialAudio: false
      }
      let baseUrl = `${scheme}:text?formatId=${encodeURIComponent(stream.originalId)}`
      if (fakeVideoFormatId) {
        baseUrl += `&videoFormatId=${encodeURIComponent(fakeVideoFormatId)}`
      }
      stream.createSegmentIndex = () => {
        if (!stream.segmentIndex) liveWindow.openSegmentIndex(stream, baseUrl)
        return Promise.resolve()
      }
      stream.closeSegmentIndex = () => {
        liveWindow.closeSegmentIndex(stream)
        stream.segmentIndex?.release?.()
        stream.segmentIndex = null
      }
      textStreams.push(stream)
    }
  }
  for (const caption of liveWindow ? [] : manifestData.captions ?? []) {
    if (!caption?.url) continue
    const captionMimeType = caption.mimeType || 'text/vtt'
    const stream = {
      ...sabrStreamBase(
        { mimeType: captionMimeType, bitrate: 0 }, currentId++, 'text', ''),
      originalId: caption.id ?? null,
      label: caption.label ?? null,
      language: caption.language ?? 'und',
      originalLanguage: caption.language ?? null,
      kind: 'captions',
      audioSamplingRate: null, channelsCount: null,
      primary: false, roles: [], spatialAudio: false
    }
    stream.createSegmentIndex = () => {
      if (!stream.segmentIndex) {
        stream.segmentIndex = media.SegmentIndex.forSingleSegment(
          0, presentationTimeline.getDuration(), [caption.url])
        const reference = stream.segmentIndex.get?.(0)
        if (reference) reference.mimeType = captionMimeType
      }
      return Promise.resolve()
    }
    stream.closeSegmentIndex = () => {
      stream.segmentIndex?.release?.()
      stream.segmentIndex = null
    }
    textStreams.push(stream)
  }

  return {
    type: 'SABR',
    // Live playback starts at the live edge.
    startTime: liveWindow ? null : 0,
    variants,
    textStreams,
    imageStreams: [],
    chapterStreams: [],
    presentationTimeline,
    gapCount: 0,
    ignoreManifestTimestampsInSegmentsMode: false,
    isLowLatency: false,
    nextUrl: null,
    offlineSessionIds: [],
    periodCount: 1,
    sequenceMode: false,
    serviceDescription: null
  }
}

/**
 * Thin Shaka manifest parser for the SABR JSON manifest. It decodes
 * the data: URI Rust built (or fetches the manifest through Shaka's
 * networking engine), validates the shape, and either delegates to
 * parseManifest or builds the minimal manifest itself
 * (buildMinimalSabrManifest; live via liveHeadRequest, else the
 * networking engine's scheme:live request, else manifest live.head).
 * What it cannot build from the data
 * supplied rejects player/sabr-unsupported instead of inventing
 * variants, segment references or a timeline.
 */
export class SabrManifestParser {
  constructor({
    manifestData = null, parseManifest = null, initIndexRequest = null,
    initIndexDocuments = null, requestInitIndex = null, sabrData = null,
    hasInitIndexSource = null, shaka = null, liveHeadRequest = null
  } = {}) {
    requireFunction(liveHeadRequest, 'sabrLiveHeadRequest',
      'player/invalid-argument')
    this._manifestData = manifestData
    this._parseManifest = parseManifest
    this._shaka = shaka
    this._liveHeadRequest = liveHeadRequest
    this._liveWindow = null
    // Shared with the scheme plugin when setupSabr hosts both; a
    // standalone parser builds (and on stop, disposes) its own.
    this._ownInitIndex = requestInitIndex ? null : createSabrInitIndexResolver({
      documents: initIndexDocuments ?? sabrData?.initIndexDocuments ?? null,
      initIndexRequest, manifestData, sabrData
    })
    this._requestInitIndex = requestInitIndex ?? this._ownInitIndex.resolve
    this._hasInitIndexSource = hasInitIndexSource ??
      (requestInitIndex ? true : this._ownInitIndex.hasSource)
    this._config = null
    this._stopped = false
  }

  configure(config) { this._config = config }
  banLocation() {}
  onInitialVariantChosen() {}
  setMediaElement() {}

  async start(uri, playerInterface = {}) {
    let manifestData = this._manifestData ?? decodeSabrManifestData(uri)
    if (manifestData == null && playerInterface.networkingEngine) {
      const type = playerInterface.networkingEngine.constructor?.RequestType?.MANIFEST ??
        globalThis.shaka?.net?.NetworkingEngine?.RequestType?.MANIFEST
      const response = await playerInterface.networkingEngine.request(type, {
        uris: [uri], method: 'GET', retryParameters: this._config?.retryParameters
      }).promise
      const text = typeof response.data === 'string'
        ? response.data
        : new TextDecoder().decode(response.data)
      manifestData = JSON.parse(text)
    }
    if (!manifestData || typeof manifestData !== 'object' ||
        !Array.isArray(manifestData.formats) || manifestData.formats.length === 0) {
      throw invalidArgument('SABR manifest must carry a non-empty formats array',
        'player/invalid-argument')
    }
    // The manifest builder gets the raw init/index documents through
    // requestInitIndex(format): the documents Rust handed over, or
    // the host callback, shared and cached with the scheme plugin.
    const requestInitIndex = (format, options) => this._requestInitIndex(
      typeof format === 'object' && format !== null && !format.format
        ? { format, scheme: manifestData.scheme }
        : format,
      options)
    if (this._stopped) {
      throw bridgeFail('player/operation-failed', 'SABR manifest parser already stopped')
    }
    if (this._parseManifest) {
      const built = await this._parseManifest(manifestData, {
        uri, config: this._config, playerInterface,
        requestInitIndex, hasInitIndexSource: this._hasInitIndexSource
      })
      if (this._stopped) {
        throw bridgeFail('player/operation-failed', 'SABR manifest parser already stopped')
      }
      return built
    }
    // Live head source: explicit callback (setupSabr wires it to the
    // scheme plugin), else Shaka's networking engine on the scheme
    // (the app's requestLiveHead), else the manifest's plain head.
    const networkingEngine = playerInterface.networkingEngine
    const requestLiveHead = this._liveHeadRequest ??
      (networkingEngine ? async ({ scheme, audioFormat, videoFormat }) => {
        const uri = `${scheme}:live?formatId=` +
          `${encodeURIComponent(sabrFormatId(audioFormat))}` +
          (videoFormat
            ? `&videoFormatId=${encodeURIComponent(sabrFormatId(videoFormat))}`
            : '')
        const engine = networkingEngine.constructor ??
          globalThis.shaka?.net?.NetworkingEngine
        const makeRequest = networkingEngine.makeRequest ?? engine?.makeRequest
        const request = typeof makeRequest === 'function'
          ? makeRequest.call(engine ?? networkingEngine, [uri],
              engine?.defaultRetryParameters?.() ??
              this._config?.retryParameters)
          : { uris: [uri], method: 'GET', headers: {},
              retryParameters: this._config?.retryParameters }
        const response = await networkingEngine.request(
          engine?.RequestType?.SEGMENT, request,
          { type: engine?.AdvancedRequestType?.MEDIA_SEGMENT }).promise
        return decodeSabrLiveHeadData(response.data)
      } : null)
    let manifest
    try {
      manifest = await buildMinimalSabrManifest(manifestData, {
        shaka: this._shaka ?? globalThis.shaka,
        config: this._config,
        requestInitIndex,
        hasInitIndexSource: this._hasInitIndexSource,
        requestLiveHead,
        registerLiveWindow: window => { this._liveWindow = window }
      })
    } catch (error) {
      this._liveWindow?.stop()
      this._liveWindow = null
      throw error
    }
    if (this._stopped) {
      this._liveWindow?.stop()
      this._liveWindow = null
      throw bridgeFail('player/operation-failed', 'SABR manifest parser already stopped')
    }
    await playerInterface.filter?.(manifest)
    return manifest
  }

  stop() {
    this._stopped = true
    this._config = null
    this._liveWindow?.stop()
    this._liveWindow = null
    this._ownInitIndex?.dispose()
    return Promise.resolve()
  }
}

async function segmentDataBuffer(result, uri) {
  const data = result?.data ?? result
  if (data instanceof ArrayBuffer) return data
  if (ArrayBuffer.isView(data)) {
    return data.buffer.slice(data.byteOffset, data.byteOffset + data.byteLength)
  }
  if (typeof data === 'string') return new TextEncoder().encode(data).buffer
  if (Array.isArray(data)) return new Uint8Array(data).buffer
  if (typeof result?.arrayBuffer === 'function') return result.arrayBuffer()
  throw sabrUnsupported(`SABR segment request for ${uri} returned no segment data`)
}

// --- UMP segment extraction ---
//
// One SABR response is a UMP part stream: MEDIA_HEADER (20) selects
// the MEDIA (21) payloads that follow it, MEDIA_END (22) completes a
// segment. Field numbers are the googlevideo protos'; the wire code
// mirrors the harness/Rust fetch that already proved real init/media
// segments arrive this way. Session parts (redirect 43, error 44,
// reload 46, next-request policy 35, context update 57, stream
// protection 58) are reported, never applied here: the host hook owns
// the session and echoes them on its next POST. LIVE_METADATA (31)
// is parsed into the live head the live window runs on.
const SABR_UMP_PART = {
  MEDIA_HEADER: 20, MEDIA: 21, MEDIA_END: 22, LIVE_METADATA: 31,
  NEXT_REQUEST_POLICY: 35,
  SABR_REDIRECT: 43, SABR_ERROR: 44, RELOAD_PLAYER_RESPONSE: 46,
  SABR_CONTEXT_UPDATE: 57, STREAM_PROTECTION_STATUS: 58
}
const SABR_MAX_RESPONSE_BYTES = 128 * 1024 * 1024 // sabrProtocol.js budget
// The net parser's budgets, mirrored: parts that contribute no
// segment bytes charge one entry budget, and one segment's chunk
// list is capped (contributing chunks are bounded by their bytes,
// but a 1-byte chunk still costs a list entry here).
const SABR_MAX_METADATA_PARTS = 4096
const SABR_MAX_MEDIA_CHUNKS = 65536
const SABR_MAX_XTAGS_BYTES = 256

// A proto int32/int64 field as this parser may trust it: a real
// number (never a bytes field Number() would coerce), integral,
// and inside the range the field means. A wrapped value
// (2^32 + 137) must not alias itag 137 or protection status 3.
const sabrIntIn = (value, min, max) =>
  typeof value === 'number' && Number.isSafeInteger(value) &&
  value >= min && value <= max ? value : null
const sabrInt32 = value => sabrIntIn(value, -0x80000000, 0x7fffffff)
const sabrNonNegInt = (value, max = Number.MAX_SAFE_INTEGER) =>
  sabrIntIn(value, 0, max)

function readUmpVarint(bytes, offset) {
  const first = bytes[offset]
  if (first === undefined) return null
  const length = first < 0x80 ? 1 : first < 0xc0 ? 2 : first < 0xe0 ? 3 : first < 0xf0 ? 4 : 5
  if (offset + length > bytes.length) return null
  let value = length === 5 ? 0 : first & (0xff >> length)
  let shift = length === 5 ? 0 : 8 - length
  for (let i = 1; i < length; i++) {
    value += bytes[offset + i] * 2 ** shift
    shift += 8
  }
  return [value, length]
}

// Yields [fieldNumber, varintNumber | Uint8Array]; fixed32/64 fields
// are skipped (null) since nothing here reads them.
function* sabrProtoFields(bytes) {
  let offset = 0
  const readVarint = () => {
    let value = 0n
    let shift = 0n
    for (;;) {
      if (offset >= bytes.length) throw new Error('truncated protobuf varint')
      const byte = bytes[offset++]
      value |= BigInt(byte & 0x7f) << shift
      if (!(byte & 0x80)) return value
      shift += 7n
      if (shift > 63n) throw new Error('protobuf varint too long')
    }
  }
  while (offset < bytes.length) {
    const tag = readVarint()
    const number = Number(tag >> 3n)
    switch (Number(tag & 7n)) {
      case 0: yield [number, Number(readVarint())]; break
      case 2: {
        const length = Number(readVarint())
        if (offset + length > bytes.length) {
          throw new Error('truncated protobuf bytes field')
        }
        yield [number, bytes.subarray(offset, offset + length), 2]
        offset += length
        break
      }
      case 5: offset += 4; yield [number, null, 5]; break
      case 1: offset += 8; yield [number, null]; break
      default: throw new Error(`unsupported protobuf wire type ${Number(tag & 7n)}`)
    }
    if (offset > bytes.length) throw new Error('truncated protobuf fixed field')
  }
}

/**
 * Parses one raw UMP response into the segments it carries plus the
 * session signals in it. Returns { segments, partTypes, redirect,
 * reloadPlayer, sabrError, streamProtectionStatus,
 * streamProtectionMaxRetries, backoffTimeMs, nextRequestPolicy,
 * contextUpdate, liveHead } (liveHead null unless a LIVE_METADATA
 * part carried a usable head);
 * each segment is { formatId, itag, lastModified, xtags,
 * isInitialization, sequenceNumber, startMs, durationMs,
 * expectedBytes, complete, data } with data the concatenated MEDIA
 * payload (null until complete). The redirect target itself is never
 * returned, only that one arrived: URLs carry session parameters and
 * must not reach logs or errors. Throws BridgeError
 * player/operation-failed on truncated or oversized input.
 */
export function parseSabrUmpResponse(input) {
  const bytes = input instanceof Uint8Array ? input
    : ArrayBuffer.isView(input)
      ? new Uint8Array(input.buffer, input.byteOffset, input.byteLength)
      : input instanceof ArrayBuffer ? new Uint8Array(input) : null
  if (!bytes) {
    throw bridgeFail('player/operation-failed',
      'SABR UMP response is not bytes (ArrayBuffer or typed array)')
  }
  if (bytes.length > SABR_MAX_RESPONSE_BYTES) {
    throw bridgeFail('player/operation-failed',
      'SABR UMP response exceeds the 128 MiB budget')
  }
  const parsed = {
    segments: [], partTypes: {}, redirect: false, reloadPlayer: false,
    sabrError: null, streamProtectionStatus: null,
    streamProtectionMaxRetries: null, backoffTimeMs: null,
    nextRequestPolicy: false, contextUpdate: false, liveHead: null
  }
  const byHeaderId = new Map()
  const fail = message => bridgeFail('player/operation-failed',
    `SABR UMP response ${message}`)
  let metadataParts = 0
  const chargeMetadata = () => {
    if (++metadataParts > SABR_MAX_METADATA_PARTS) {
      throw fail('carries too many metadata parts')
    }
  }
  let offset = 0
  try {
    while (offset < bytes.length) {
      const type = readUmpVarint(bytes, offset)
      if (!type) throw fail('has a truncated part type')
      offset += type[1]
      const size = readUmpVarint(bytes, offset)
      if (!size) throw fail('has a truncated part size')
      offset += size[1]
      if (size[0] > SABR_MAX_RESPONSE_BYTES) throw fail('exceeds the 128 MiB budget')
      if (offset + size[0] > bytes.length) throw fail('has a truncated part payload')
      const payload = bytes.subarray(offset, offset + size[0])
      offset += size[0]
      parsed.partTypes[type[0]] = (parsed.partTypes[type[0]] ?? 0) + 1
      switch (type[0]) {
        case SABR_UMP_PART.MEDIA_HEADER: {
          chargeMetadata()
          const segment = {
            chunks: [], byteLength: 0, complete: false, data: null,
            headerId: null, isInitialization: false, sequenceNumber: null,
            startMs: null, durationMs: null, expectedBytes: null,
            itag: null, lastModified: '0', xtags: ''
          }
          let formatValid = true
          for (const [number, value] of sabrProtoFields(payload)) {
            if (number === 1) {
              segment.headerId = sabrNonNegInt(value, 0xffffffff)
            } else if (number === 8) {
              segment.isInitialization = typeof value === 'number' && !!value
            } else if (number === 9) {
              segment.sequenceNumber = sabrNonNegInt(value, 0x7fffffff)
            } else if (number === 11) segment.startMs = sabrNonNegInt(value)
            else if (number === 12) segment.durationMs = sabrNonNegInt(value)
            else if (number === 13 && value instanceof Uint8Array) {
              for (const [field, fieldValue] of sabrProtoFields(value)) {
                if (field === 1) {
                  segment.itag = sabrIntIn(fieldValue, 1, 0x7fffffff)
                  if (segment.itag == null) formatValid = false
                } else if (field === 2) {
                  // Past the safe-integer range String() would
                  // name a different format than the server sent.
                  const lastModified = sabrNonNegInt(fieldValue)
                  if (lastModified == null) formatValid = false
                  else segment.lastModified = String(lastModified)
                } else if (field === 3 && fieldValue instanceof Uint8Array) {
                  // Reject, not truncate: a cut value could alias
                  // the wanted format's xtags (the net rule).
                  if (fieldValue.length > SABR_MAX_XTAGS_BYTES) {
                    formatValid = false
                  } else {
                    segment.xtags = new TextDecoder().decode(fieldValue)
                  }
                }
              }
            } else if (number === 14) {
              // A present but unusable length stays a mismatch
              // (-1), never a null the byte-length check skips.
              segment.expectedBytes = sabrNonNegInt(value) ?? -1
            }
          }
          if (!formatValid) segment.itag = null
          segment.formatId = segment.itag == null ? null
            : `${segment.itag}-${segment.lastModified}-${segment.xtags}`
          byHeaderId.set(segment.headerId, segment)
          parsed.segments.push(segment)
          break
        }
        case SABR_UMP_PART.MEDIA: {
          const headerId = readUmpVarint(payload, 0)
          const segment = headerId && byHeaderId.get(headerId[0])
          // A frame that contributes nothing (empty, no header
          // selected, or its segment already ended) advances
          // nothing the byte budget can bound; charge it like a
          // metadata part so stray frames cannot loop unbounded
          // inside the media cap (the net parser's rule). Bytes
          // after MEDIA_END never join the finished segment:
          // with no promised length to catch them, they would
          // ride into Shaka as part of it.
          const contributes = !!segment && !segment.complete &&
            headerId[1] < payload.length
          if (!contributes) chargeMetadata()
          if (contributes) {
            if (segment.chunks.length >= SABR_MAX_MEDIA_CHUNKS) {
              throw fail('carries too many MEDIA chunks for one segment')
            }
            segment.chunks.push(payload.subarray(headerId[1]))
            segment.byteLength += payload.length - headerId[1]
          }
          break
        }
        case SABR_UMP_PART.MEDIA_END: {
          chargeMetadata()
          const headerId = readUmpVarint(payload, 0)
          const segment = headerId && byHeaderId.get(headerId[0])
          if (segment) segment.complete = true
          break
        }
        case SABR_UMP_PART.NEXT_REQUEST_POLICY:
          chargeMetadata()
          parsed.nextRequestPolicy = true
          for (const [number, value] of sabrProtoFields(payload)) {
            if (number === 4) parsed.backoffTimeMs = sabrInt32(value)
          }
          break
        case SABR_UMP_PART.SABR_CONTEXT_UPDATE:
          chargeMetadata()
          // Presence only: the context bytes are host session state
          // to echo on the next POST, never bridge data.
          parsed.contextUpdate = true
          break
        case SABR_UMP_PART.SABR_REDIRECT:
          chargeMetadata()
          parsed.redirect = true
          break
        case SABR_UMP_PART.SABR_ERROR: {
          chargeMetadata()
          let kind = 'unknown'
          let code = 0
          for (const [number, value] of sabrProtoFields(payload)) {
            if (number === 1 && value instanceof Uint8Array) {
              // Server text echoed into errors/events: only the
              // short identifier shape, judged before decoding,
              // as in the net parser.
              const decoded = value.length >= 1 && value.length <= 64
                ? new TextDecoder().decode(value) : ''
              kind = /^[A-Za-z0-9_-]+$/.test(decoded) ? decoded : 'unknown'
            } else if (number === 2) code = sabrInt32(value) ?? 0
          }
          parsed.sabrError = { type: kind, code }
          break
        }
        case SABR_UMP_PART.RELOAD_PLAYER_RESPONSE:
          chargeMetadata()
          parsed.reloadPlayer = true
          break
        case SABR_UMP_PART.STREAM_PROTECTION_STATUS:
          chargeMetadata()
          for (const [number, value] of sabrProtoFields(payload)) {
            if (number === 1) parsed.streamProtectionStatus = sabrInt32(value)
            else if (number === 2) {
              parsed.streamProtectionMaxRetries = sabrInt32(value)
            }
          }
          break
        case SABR_UMP_PART.LIVE_METADATA: {
          chargeMetadata()
          // SabrLiveMetadata fields: 3 headSequenceNumber,
          // 4 headTimeMs, 12/13 min seekable ticks/timescale,
          // 14/15 max seekable ticks/timescale.
          const metadata = {}
          for (const [number, value] of sabrProtoFields(payload)) {
            // Numeric fields only: a bytes field must not coerce
            // through Number() into a head the server never sent.
            if (typeof value !== 'number') continue
            if (number === 3) metadata.headSequenceNumber = value
            else if (number === 4) metadata.headTimeMs = value
            else if (number === 12) metadata.minSeekableTimeTicks = value
            else if (number === 13) metadata.minSeekableTimescale = value
            else if (number === 14) metadata.maxSeekableTimeTicks = value
            else if (number === 15) metadata.maxSeekableTimescale = value
          }
          parsed.liveHead = parseSabrLiveHead(metadata) ?? parsed.liveHead
          break
        }
        default:
          chargeMetadata()
          break // unknown parts: host session state
      }
    }
  } catch (error) {
    if (error instanceof BridgeError) throw error
    throw fail(`could not be parsed: ${error.message}`)
  }
  for (const segment of parsed.segments) {
    if (segment.complete && segment.byteLength > 0) {
      const data = new Uint8Array(segment.byteLength)
      let at = 0
      for (const chunk of segment.chunks) {
        data.set(chunk, at)
        at += chunk.length
      }
      segment.data = data.buffer
    }
    delete segment.chunks
  }
  return parsed
}

const sabrSegmentCacheKey = segment =>
  `${segment.formatId}|${segment.isInitialization ? 'init' : segment.sequenceNumber}`

// --- Plain-web UMP transport ---
//
// The shell injects a host hook that POSTs the VideoPlaybackAbrRequest
// from Rust; the plain web build has no shell, so setupSabr falls back
// to this transport: the same protobuf request the net crate's
// UmpHost builds (field numbers from the googlevideo protos, as in
// the harness loop that fetched real segments), POSTed with the
// page's fetch, raw UMP bytes back for the scheme plugin to extract
// from. One POST per hook call: a segment-less redirect / policy /
// context answer is retried by the scheme plugin, which re-calls the
// hook after this transport applied the session state (redirect
// target, playback cookie, SABR contexts) the answer carried.
// Boundaries, stated plainly: whether googlevideo answers a
// cross-origin POST from the app origin (CORS) is the browser's and
// YouTube's answer, not proven here; a refused fetch rejects naming
// that instead of faking a segment. Buffered ranges are the harness
// shape (the other kind reported fully buffered), not
// player-accurate.

const SABR_WEB_MAX_SESSION_BYTES = 64 * 1024
const SABR_WEB_MAX_CONTEXTS = 256
const SABR_WEB_MAX_CONTEXT_BYTES = 256 * 1024
// CUEPOINT_LIST (69) ad breaks, kept and echoed as the net host
// keeps them: last 8 by identifier, identifier capped at 256 bytes,
// because SABR withholds the segment that ends a break until a
// later request reports it as an SsapPlaybackInfo.
const SABR_WEB_CUEPOINT_LIST = 69
const SABR_WEB_MAX_CUEPOINTS = 8
const SABR_WEB_MAX_CUEPOINT_ID_BYTES = 256

// The net crate's validate_sabr_url rule: https on a
// *.googlevideo.com host, no userinfo, no non-443 port. The body
// carries the PO token, so neither the session URL nor a redirect
// target is POSTed to until it passes; errors never echo the URL.
function sabrWebUrlOk(text) {
  if (typeof text !== 'string' || text.length > 8 * 1024 ||
      /[\s\\]/.test(text)) return false
  let url
  try { url = new URL(text) } catch { return false }
  if (url.protocol !== 'https:' || url.username || url.password ||
      (url.port && url.port !== '443')) return false
  const node = url.hostname.endsWith('.googlevideo.com')
    ? url.hostname.slice(0, -'.googlevideo.com'.length) : ''
  return !!node && node.split('.').every(label =>
    label && label.length <= 63 && !label.startsWith('-') &&
    !label.endsWith('-') && /^[a-z0-9-]+$/.test(label))
}

function sabrWebFormat(input) {
  const format = typeof input === 'string' ? parseSabrFormatId(input) : input
  if (!format || typeof format !== 'object') return null
  const itag = Number(format.itag)
  if (!Number.isInteger(itag) || itag <= 0 || itag > 0x7fffffff) return null
  const lastModified = format.lastModified ?? '0'
  if (!/^\d{1,20}$/.test(String(lastModified))) return null
  const xtags = format.xtags ?? ''
  if (typeof xtags !== 'string' || xtags.length > SABR_MAX_XTAGS_BYTES) {
    return null
  }
  return { itag, lastModified: String(lastModified), xtags }
}

// base64ToU8 parity with the net decoder: standard and URL-safe
// alphabets, padding optional, anything else refused, decoded size
// capped before the decode.
function sabrWebBase64Bytes(text, name) {
  if (text == null) return new Uint8Array()
  const fail = () => {
    throw sabrInvalid(`SABR UMP request ${name} is not base64`)
  }
  if (typeof text !== 'string' ||
      text.length > Math.ceil(SABR_WEB_MAX_SESSION_BYTES / 3) * 4) fail()
  const body = text.replace(/=+$/, '')
  if (body.includes('=') || body.length % 4 === 1 ||
      !/^[A-Za-z0-9+/_-]*$/.test(body)) fail()
  let binary
  try {
    binary = atob(body.replace(/-/g, '+').replace(/_/g, '/')
      .padEnd(Math.ceil(body.length / 4) * 4, '='))
  } catch { fail() }
  if (binary.length > SABR_WEB_MAX_SESSION_BYTES) fail()
  const bytes = new Uint8Array(binary.length)
  for (let i = 0; i < binary.length; i++) bytes[i] = binary.charCodeAt(i)
  return bytes
}

const sabrProtoVarint = (out, value) => {
  let v = BigInt.asUintN(64, BigInt(value))
  do {
    let byte = Number(v & 0x7fn)
    v >>= 7n
    if (v) byte |= 0x80
    out.push(byte)
  } while (v)
}
const sabrProtoVarintField = (out, number, value) => {
  sabrProtoVarint(out, number << 3)
  sabrProtoVarint(out, value)
}
const sabrProtoBytesField = (out, number, bytes) => {
  sabrProtoVarint(out, (number << 3) | 2)
  sabrProtoVarint(out, bytes.length)
  for (const byte of bytes) out.push(byte)
}
const sabrProtoStringField = (out, number, text) =>
  sabrProtoBytesField(out, number, new TextEncoder().encode(text))

const sabrWebFormatBytes = format => {
  const out = []
  sabrProtoVarintField(out, 1, format.itag)
  if (format.lastModified !== '0') {
    sabrProtoVarintField(out, 2, BigInt(format.lastModified))
  }
  if (format.xtags) sabrProtoStringField(out, 3, format.xtags)
  return Uint8Array.from(out)
}

const SABR_WEB_CLIENT_NAME_IDS = {
  WEB: 1, MWEB: 2, ANDROID: 3, IOS: 5, TVHTML5: 7,
  WEB_EMBEDDED_PLAYER: 56
}

function sabrWebClientInfoBytes(request) {
  const info = request.clientInfo && typeof request.clientInfo === 'object'
    ? request.clientInfo : {}
  const text = value => typeof value === 'string' && value &&
    value.length <= 256 ? value : null
  const out = []
  for (const [number, value] of [
    [1, text(info.hl)], [12, text(info.deviceMake)],
    [13, text(info.deviceModel)],
    [17, text(info.clientVersion) ?? text(request.innertubeClientVersion)],
    [18, text(info.osName)], [19, text(info.osVersion)]
  ]) {
    if (value) sabrProtoStringField(out, number, value)
  }
  const clientName = typeof info.clientName === 'string'
    ? SABR_WEB_CLIENT_NAME_IDS[info.clientName]
    : Number.isInteger(info.clientName) && info.clientName > 0
      ? info.clientName : null
  if (clientName != null) sabrProtoVarintField(out, 16, clientName)
  return out.length ? Uint8Array.from(out) : null
}

// One CUEPOINT_LIST payload as { identifier, startTimeMs,
// durationMs } breaks, mirroring the net decode: field 1 entries,
// each with field 1 the Cuepoint (3/4 total-duration and playhead
// seconds as fixed64 doubles, 6 the identifier) and field 4 the
// TimeRange (1 start ticks, 3 timescale). Entries without a
// cuepoint or a time range are skipped; a known field with a
// foreign wire type, a non-finite second value, an over-long or
// non-UTF-8 identifier, or more entries than the metadata budget
// drops the part whole (the caller catches), so a hostile answer
// cannot store a break under a name the server did not send.
// Times clamp to the safe-integer range the varint writer takes;
// the net host saturates at the i64 edge the same way.
function sabrWebCuepoints(payload) {
  const fields = function* (bytes) {
    let offset = 0
    const varint = () => {
      let value = 0n
      let shift = 0n
      for (;;) {
        if (offset >= bytes.length) throw new Error('truncated varint')
        const byte = bytes[offset++]
        value |= BigInt(byte & 0x7f) << shift
        if (!(byte & 0x80)) return value
        shift += 7n
        if (shift > 63n) throw new Error('varint too long')
      }
    }
    while (offset < bytes.length) {
      const tag = varint()
      const number = Number(tag >> 3n)
      switch (Number(tag & 7n)) {
        case 0: yield [number, Number(varint()), 0]; break
        case 2: {
          const length = Number(varint())
          if (offset + length > bytes.length) {
            throw new Error('truncated bytes field')
          }
          yield [number, bytes.subarray(offset, offset + length), 2]
          offset += length
          break
        }
        case 1: {
          if (offset + 8 > bytes.length) {
            throw new Error('truncated fixed64 field')
          }
          const view = new DataView(
            bytes.buffer, bytes.byteOffset + offset, 8)
          offset += 8
          yield [number, view.getFloat64(0, true), 1]
          break
        }
        case 5: offset += 4; yield [number, null, 5]; break
        default: throw new Error('unsupported wire type')
      }
      if (offset > bytes.length) throw new Error('truncated fixed field')
    }
  }
  const clampMs = value => Math.max(-Number.MAX_SAFE_INTEGER,
    Math.min(Number.MAX_SAFE_INTEGER, value))
  const cuepoints = []
  let entries = 0
  for (const [number, entry] of fields(payload)) {
    if (number !== 1) continue
    if (!(entry instanceof Uint8Array)) throw new Error('entry not bytes')
    if (++entries > SABR_MAX_METADATA_PARTS) {
      throw new Error('too many cuepoint entries')
    }
    let seenCuepoint = false
    let seenTimeRange = false
    let identifier = new Uint8Array()
    let totalDurationSec = 0
    let playheadTimeSec = 0
    let startTicks = 0
    let timescale = 0
    for (const [entryNumber, value] of fields(entry)) {
      if (entryNumber === 1 || entryNumber === 4) {
        if (!(value instanceof Uint8Array)) {
          throw new Error('cuepoint part not bytes')
        }
        if (entryNumber === 1) seenCuepoint = true
        else seenTimeRange = true
        for (const [sub, subValue, wire] of fields(value)) {
          if (entryNumber === 1 && sub === 3) {
            if (wire !== 1) throw new Error('bad double')
            totalDurationSec = subValue
          } else if (entryNumber === 1 && sub === 4) {
            if (wire !== 1) throw new Error('bad double')
            playheadTimeSec = subValue
          } else if (entryNumber === 1 && sub === 6) {
            if (!(subValue instanceof Uint8Array)) {
              throw new Error('identifier not bytes')
            }
            identifier = subValue
          } else if (entryNumber === 4 && sub === 1) {
            if (wire !== 0) throw new Error('bad varint')
            startTicks = subValue
          } else if (entryNumber === 4 && sub === 3) {
            if (wire !== 0) throw new Error('bad varint')
            timescale = subValue
          }
        }
      }
    }
    if (!seenCuepoint || !seenTimeRange) continue
    if (identifier.length > SABR_WEB_MAX_CUEPOINT_ID_BYTES ||
        !Number.isFinite(totalDurationSec) ||
        !Number.isFinite(playheadTimeSec)) continue
    cuepoints.push({
      identifier: new TextDecoder('utf-8', { fatal: true })
        .decode(identifier),
      startTimeMs: clampMs(Math.floor(
        (startTicks / (timescale || 1000) - playheadTimeSec) * 1000)),
      durationMs: clampMs(Math.round(totalDurationSec * 1000))
    })
  }
  return cuepoints
}

// Session answers in one UMP response, applied before the bytes go
// back to the scheme plugin: redirect target (allowlist-checked),
// playback cookie, context updates, sending policy, and cuepoint
// breaks. Malformed session parts are ignored here; the plugin's
// parser judges the answer as a whole.
function applySabrWebSession(session, bytes) {
  let offset = 0
  let metadataParts = 0
  while (offset < bytes.length) {
    const type = readUmpVarint(bytes, offset)
    if (!type) return
    offset += type[1]
    const size = readUmpVarint(bytes, offset)
    if (!size || offset + size[1] + size[0] > bytes.length) return
    offset += size[1]
    const payload = bytes.subarray(offset, offset + size[0])
    offset += size[0]
    // Media payloads skip by size; session parts are bounded like
    // the parser's metadata budget so a padded answer cannot loop
    // this scan unbounded.
    if (type[0] !== SABR_UMP_PART.MEDIA &&
        ++metadataParts > SABR_MAX_METADATA_PARTS) return
    try {
      if (type[0] === SABR_UMP_PART.SABR_REDIRECT) {
        for (const [number, value] of sabrProtoFields(payload)) {
          if (number === 1 && value instanceof Uint8Array) {
            const url = new TextDecoder().decode(value)
            if (sabrWebUrlOk(url)) session.url = url
          }
        }
      } else if (type[0] === SABR_UMP_PART.NEXT_REQUEST_POLICY) {
        for (const [number, value] of sabrProtoFields(payload)) {
          if (number === 7 && value instanceof Uint8Array &&
              value.length && value.length <= SABR_WEB_MAX_SESSION_BYTES) {
            session.playbackCookie = Uint8Array.from(value)
          }
        }
      } else if (type[0] === SABR_UMP_PART.SABR_CONTEXT_UPDATE) {
        let contextType = null
        let value = new Uint8Array()
        let sendByDefault = false
        let keepExisting = false
        for (const [number, field] of sabrProtoFields(payload)) {
          if (number === 1) contextType = sabrInt32(field)
          else if (number === 3 && field instanceof Uint8Array) value = field
          else if (number === 4) sendByDefault = !!field
          else if (number === 5) keepExisting = field === 2
        }
        if (contextType == null) continue
        const known = session.contexts.get(contextType)
        if (value.length && value.length <= SABR_WEB_MAX_CONTEXT_BYTES &&
            !(keepExisting && known) &&
            (known || session.contexts.size < SABR_WEB_MAX_CONTEXTS)) {
          const total = [...session.contexts.values()]
            .reduce((sum, held) => sum + held.length, 0) -
            (known?.length ?? 0) + value.length
          if (total <= SABR_WEB_MAX_CONTEXT_BYTES) {
            session.contexts.set(contextType, Uint8Array.from(value))
          }
        }
        if (sendByDefault) session.activeContextTypes.add(contextType)
      } else if (type[0] === SABR_WEB_CUEPOINT_LIST) {
        // Recorded once by identifier, oldest evicted past the cap:
        // a break re-sent at its STOP event keeps its first
        // start/duration and its place in the order, as in the net
        // session and the app's Map.
        for (const cuepoint of sabrWebCuepoints(payload)) {
          if (session.cuepoints.has(cuepoint.identifier)) continue
          session.cuepoints.set(cuepoint.identifier, cuepoint)
          if (session.cuepoints.size > SABR_WEB_MAX_CUEPOINTS) {
            session.cuepoints.delete(session.cuepoints.keys().next().value)
          }
        }
      } else if (type[0] === 59) { // SABR_CONTEXT_SENDING_POLICY
        for (const [number, field] of sabrProtoFields(payload)) {
          // Repeated int32: unpacked varints, or one packed run.
          const types = typeof field === 'number' ? [field]
            : field instanceof Uint8Array ? sabrWebPackedInts(field) : []
          for (const contextType of types) {
            if (sabrInt32(contextType) == null) continue
            if (number === 1) session.activeContextTypes.add(contextType)
            else if (number === 2) {
              session.activeContextTypes.delete(contextType)
            } else if (number === 3) session.contexts.delete(contextType)
          }
        }
      }
    } catch { /* malformed session part: the plugin parser judges it */ }
  }
}

function sabrWebPackedInts(bytes) {
  const out = []
  let offset = 0
  while (offset < bytes.length) {
    let value = 0n
    let shift = 0n
    for (;;) {
      if (offset >= bytes.length) return out
      const byte = bytes[offset++]
      value |= BigInt(byte & 0x7f) << shift
      if (!(byte & 0x80)) break
      shift += 7n
      if (shift > 63n) return out
    }
    out.push(Number(BigInt.asIntN(64, value)))
  }
  return out
}

/**
 * Plain-web `sabrUmpRequest` transport: builds the
 * VideoPlaybackAbrRequest for one bridge segment request, POSTs it
 * to the session URL with `fetch`, applies the session answers, and
 * resolves to the raw UMP bytes. `formats` (the manifest formats)
 * seeds the audio/video pair a segment request does not name; the
 * pair is then learned from the requests themselves, as the shell
 * host learns it. A video request with no known audio format
 * rejects naming the missing pair instead of inventing one.
 */
export function createWebSabrUmpRequest({ fetch: fetchImpl, formats } = {}) {
  const doFetch = fetchImpl ?? globalThis.fetch
  requireFunction(doFetch, 'fetch', 'player/invalid-argument')
  if (typeof doFetch !== 'function') {
    throw sabrInvalid('plain-web SABR UMP transport needs a fetch function')
  }
  const seed = Array.isArray(formats) ? formats : []
  const seedAudio = seed
    .filter(format => format?.mimeType?.startsWith('audio/'))
    .sort((a, b) =>
      (b.isOriginal === true) - (a.isOriginal === true) ||
      (Number(b.bitrate) || 0) - (Number(a.bitrate) || 0))[0]
  const seedVideo = seed
    .filter(format => format?.mimeType?.startsWith('video/'))
    .sort((a, b) => (Number(a.bitrate) || 0) - (Number(b.bitrate) || 0))[0]
  let session = null
  const freshSession = url => ({
    sourceUrl: url, url, requestNumber: 0, playbackCookie: null,
    contexts: new Map(), activeContextTypes: new Set(),
    cuepoints: new Map(),
    audio: sabrWebFormat(seedAudio), video: sabrWebFormat(seedVideo),
    caption: null
  })
  return async (request, { signal } = {}) => {
    const field = name => request?.[name] ?? request?.sabrData?.[name] ?? null
    const url = field('url')
    if (!sabrWebUrlOk(url)) {
      throw sabrInvalid('SABR UMP request url is not an https googlevideo URL')
    }
    const wanted = sabrWebFormat(request.format ?? request.formatId)
    if (!wanted) throw sabrInvalid('SABR UMP request has no format')
    if (!session || session.sourceUrl !== url) session = freshSession(url)
    const kind = request.isLiveHead ? 'audio'
      : ['audio', 'video', 'text'].includes(request.streamKind)
        ? request.streamKind : 'video'
    if (kind === 'audio') session.audio = wanted
    else if (kind === 'video') session.video = wanted
    else session.caption = wanted
    const namedVideo = sabrWebFormat(request.videoFormatId)
    if (namedVideo) session.video = namedVideo
    const audio = session.audio
    const video = session.video
    const caption = kind === 'text' ? wanted : session.caption
    if (!audio) {
      throw bridgeFail('player/operation-failed',
        'plain-web SABR UMP transport has no selected audio format ' +
        'to pair with the video request')
    }
    const isInit = !!request.isInit
    const resolution = sabrIntIn(request.resolution, 0, 16384)
    const abrState = []
    if (resolution != null) {
      sabrProtoVarintField(abrState, 16, resolution)
      sabrProtoVarintField(abrState, 21, resolution)
      sabrProtoVarintField(abrState, 19, resolution)
    }
    sabrProtoVarintField(abrState, 22, 0)
    sabrProtoVarintField(abrState, 23, 0)
    const playerTimeMs = request.isLiveHead ? SABR_LIVE_HEAD_TIME_MS
      : Math.min(Math.max(Math.trunc(request.startTimeMs) || 0, 0),
        SABR_LIVE_HEAD_TIME_MS)
    sabrProtoVarintField(abrState, 28, playerTimeMs)
    const rate = new DataView(new ArrayBuffer(4))
    rate.setFloat32(0, 1, true)
    sabrProtoVarint(abrState, (35 << 3) | 5)
    for (const byte of new Uint8Array(rate.buffer)) abrState.push(byte)
    sabrProtoVarintField(abrState, 40, caption ? 7 : kind === 'audio' ? 1 : 0)
    sabrProtoVarintField(abrState, 46,
      typeof request.uri === 'string' && request.uri.includes('&drc') ? 1 : 0)
    sabrProtoVarintField(abrState, 76,
      typeof request.uri === 'string' && request.uri.includes('&vb') ? 1 : 0)
    const streamerContext = []
    const clientInfo = sabrWebClientInfoBytes(request)
    if (clientInfo) sabrProtoBytesField(streamerContext, 1, clientInfo)
    sabrProtoBytesField(streamerContext, 2,
      sabrWebBase64Bytes(field('poToken'), 'poToken'))
    if (session.playbackCookie) {
      sabrProtoBytesField(streamerContext, 3, session.playbackCookie)
    }
    for (const [type, value] of session.contexts) {
      if (!session.activeContextTypes.has(type)) {
        sabrProtoVarintField(streamerContext, 6, type)
        continue
      }
      const context = []
      sabrProtoVarintField(context, 1, type)
      sabrProtoBytesField(context, 2, value)
      sabrProtoBytesField(streamerContext, 5, Uint8Array.from(context))
    }
    const out = []
    sabrProtoBytesField(out, 1, Uint8Array.from(abrState))
    if (!isInit) {
      for (const format of [audio, video, caption]) {
        if (format) {
          sabrProtoBytesField(out, 2, sabrWebFormatBytes(format))
        }
      }
      const full = format => {
        const range = []
        sabrProtoBytesField(range, 1, sabrWebFormatBytes(format))
        sabrProtoVarintField(range, 2, 0)
        sabrProtoVarintField(range, 3, 2147483647)
        sabrProtoVarintField(range, 4, 2147483647)
        sabrProtoVarintField(range, 5, 2147483647)
        sabrProtoBytesField(out, 3, Uint8Array.from(range))
      }
      if (kind === 'text') {
        full(audio)
        if (video) full(video)
      } else {
        const other = kind === 'audio' ? video : audio
        if (other) full(other)
      }
    }
    sabrProtoBytesField(out, 5,
      sabrWebBase64Bytes(field('ustreamerConfig'), 'ustreamerConfig'))
    sabrProtoBytesField(out, 16, sabrWebFormatBytes(audio))
    if (video) sabrProtoBytesField(out, 17, sabrWebFormatBytes(video))
    if (caption) sabrProtoBytesField(out, 18, sabrWebFormatBytes(caption))
    sabrProtoBytesField(out, 19, Uint8Array.from(streamerContext))
    // ssapPlaybackInfos: every break the session still reports, so
    // SABR releases the segment that ends it (state 11,
    // RATECONTROL_CLIENT, as createSsapPlaybackInfos builds them).
    for (const cuepoint of session.cuepoints.values()) {
      const info = []
      sabrProtoStringField(info, 7, cuepoint.identifier)
      sabrProtoVarintField(info, 8, 11)
      sabrProtoVarintField(info, 10, cuepoint.startTimeMs)
      sabrProtoVarintField(info, 11, cuepoint.durationMs)
      sabrProtoBytesField(out, 24, Uint8Array.from(info))
    }
    // rn is spent synchronously, before any await, so concurrent
    // audio/video requests never share a request number.
    const postUrl = new URL(session.url)
    postUrl.searchParams.set('rn', String(session.requestNumber++))
    let response
    try {
      response = await doFetch(postUrl.toString(), {
        method: 'POST',
        headers: {
          'content-type': 'application/x-protobuf',
          'accept-encoding': 'identity',
          accept: 'application/vnd.yt-ump'
        },
        body: Uint8Array.from(out),
        credentials: 'omit',
        signal
      })
    } catch (error) {
      if (signal?.aborted || error?.name === 'AbortError') {
        throw bridgeFail('player/operation-failed',
          'SABR segment request aborted')
      }
      const failure = bridgeFail('player/operation-failed',
        'plain-web SABR UMP POST failed (network or CORS); ' +
        'no segment was received')
      failure.sabrTransportFailure = SABR_PLAIN_WEB_FETCH_REJECTED
      throw failure
    }
    if (!response?.ok) {
      const failure = bridgeFail('player/operation-failed',
        `plain-web SABR UMP POST answered HTTP ${response?.status ?? '?'}`)
      failure.sabrTransportFailure = SABR_PLAIN_WEB_HTTP_FAILED
      throw failure
    }
    const declared = Number(response.headers?.get?.('content-length'))
    if (declared > SABR_MAX_RESPONSE_BYTES) {
      throw bridgeFail('player/operation-failed',
        'SABR UMP response exceeds the 128 MiB budget')
    }
    const bytes = new Uint8Array(await response.arrayBuffer())
    if (!bytes.length) {
      throw bridgeFail('player/operation-failed',
        'plain-web SABR UMP POST returned no data')
    }
    if (bytes.length > SABR_MAX_RESPONSE_BYTES) {
      throw bridgeFail('player/operation-failed',
        'SABR UMP response exceeds the 128 MiB budget')
    }
    applySabrWebSession(session, bytes)
    return bytes
  }
}

// The plain web is a real browser page (window is the global) with
// fetch; a harness window or Node is not, so mock tests and the gate
// keep the honest no-hook rejection there.
const plainWebSabrTransport = formats =>
  typeof window !== 'undefined' && window === globalThis &&
  typeof globalThis.fetch === 'function'
    ? createWebSabrUmpRequest({ formats })
    : null

/**
 * The bridge's Shaka scheme plugin for one SABR stream. Every segment
 * request Shaka makes on sabrData.scheme is forwarded as plain data
 * to the host hook with the SABR session inputs and the injected
 * client version: segmentRequest returns finished segment bytes, or
 * umpRequest returns the raw UMP response and the bridge extracts the
 * wanted init/media segment (caching complete segments sent ahead).
 * Live requests carry targetDurationMs/windowGeneration: a
 * scheme:live request asks the host for the head (isLiveHead,
 * startTimeMs at the live edge, answered as JSON head bytes), heads
 * in any UMP answer and delivered live segments are published to
 * the parser's live window, and consecutive live requests continue
 * after the segment actually delivered (the app's retargeting).
 * UMP session signals are reported through onSabrEvent(type, detail)
 * (sabr:attestation-pending/-required, sabr:stream-protection,
 * sabr:redirect, sabr:reload-player, sabr:error, sabr:backoff) with
 * plain detail and no URL/token, whether or not a segment arrived.
 * A segment-less redirect / next-request-policy (backoff) / context
 * answer is retried inside the same Shaka operation, as the app's
 * plugin does: Shaka's own segment retry budget is a couple of
 * attempts a second apart, so surfacing a backoff to it exhausts
 * playback before the backoff elapses. The host hook is re-called
 * (its session state advanced on the previous POST: redirect target,
 * playback cookie, contexts) after waiting the backoff out,
 * bounded by sessionRetryLimit rounds and sessionRetryBudgetMs of
 * cumulative waiting (the app's 6 rounds / 20 s without media);
 * past either bound the honest rejection stands. A reload answer
 * is never retried: it aborts the other in-flight requests and
 * later requests fail fast without another host POST, until the
 * host reloads (a fresh plugin) or cleans up.
 * plugin.updateSabrData(patch) swaps session inputs in place
 * (poToken above all: a token minted after status 2 must reach the
 * next POST without tearing the stream down; also url,
 * ustreamerConfig, clientInfo, innertubeClientVersion; scheme is
 * immutable). It returns false once cleaned up.
 * Without either hook each request rejects player/sabr-unsupported.
 * Returns a Shaka AbortableOperation when the shaka instance provides
 * one, else a plain { promise, abort }.
 */
export function createSabrSchemePlugin(sabrData, {
  segmentRequest = null, umpRequest = null, innertubeClientVersion = null,
  shaka = null, initIndexRequest = null, initIndexDocuments = null,
  requestInitIndex = null, manifestData = null, hasInitIndexSource = null,
  onSabrEvent = null, onTransportFailure = null,
  sessionRetryLimit = 6, sessionRetryBudgetMs = 20_000
} = {}) {
  requireFunction(segmentRequest, 'sabrSegmentRequest', 'player/invalid-argument')
  requireFunction(umpRequest, 'sabrUmpRequest', 'player/invalid-argument')
  requireFunction(onSabrEvent, 'onSabrEvent', 'player/invalid-argument')
  requireFunction(onTransportFailure, 'onTransportFailure',
    'player/invalid-argument')
  for (const [value, name] of [
    [sessionRetryLimit, 'sessionRetryLimit'],
    [sessionRetryBudgetMs, 'sessionRetryBudgetMs']
  ]) {
    if (typeof value !== 'number' || !Number.isFinite(value) || value < 0) {
      throw sabrInvalid(`${name} must be a finite number >= 0`)
    }
  }
  let data = withClientVersion(sabrData, innertubeClientVersion)
  const ownInitIndex = requestInitIndex ? null : createSabrInitIndexResolver({
    documents: initIndexDocuments ?? data.initIndexDocuments ?? null,
    initIndexRequest, manifestData, sabrData: data
  })
  const resolveInitIndex = requestInitIndex ?? ownInitIndex.resolve
  const initIndexAvailable = hasInitIndexSource ??
    (requestInitIndex ? true : ownInitIndex.hasSource)
  // Complete segments the server sent ahead in a UMP response, by
  // formatId + init/sequence. Bounded: the server sends a few ahead,
  // and a seek elsewhere simply misses and asks the host again.
  const segmentCache = new Map()
  const cacheSegment = segment => {
    if (!segment.complete || !segment.data || !segment.formatId) return
    if (segment.expectedBytes != null &&
        segment.byteLength !== segment.expectedBytes) return
    segmentCache.set(sabrSegmentCacheKey(segment), segment)
    while (segmentCache.size > 64) {
      segmentCache.delete(segmentCache.keys().next().value)
    }
  }
  // Last live segment delivered per stream kind, so a consecutive
  // live request continues after it instead of trusting the window's
  // estimated numbering (the app's lastLiveSegments).
  const lastLiveSegments = new Map()
  const noteLiveSegment = (streamKind, windowSequenceNumber,
    windowGeneration, segment) => {
    if (segment?.sequenceNumber == null || segment.startMs == null) return
    lastLiveSegments.set(streamKind, {
      windowSequenceNumber, windowGeneration,
      sequenceNumber: segment.sequenceNumber, startMs: segment.startMs
    })
    // Caption segments can start apart from the media segments.
    if (streamKind !== 'text') {
      publishSabrLiveEvent(data.scheme, 'segment', {
        windowSequenceNumber, windowGeneration,
        sequenceNumber: segment.sequenceNumber, startMs: segment.startMs
      })
    }
  }
  // Session signals in a UMP answer (attestation pending/required,
  // redirect, reload, error, backoff) go to the host/Rust side as
  // plain events, even when the wanted segment arrived with them:
  // status 2 is the cue to mint a fresh PO token before YouTube
  // withholds media after about a minute, and dropping it because a
  // segment was present left the host blind. Status 2/3 is emitted
  // on every answer, never deduped: the app mints on each status-2
  // answer about the current token (guarded by its minting flag and
  // cap, as the host's is), and deduping by status stranded the
  // session at 2 forever when the first minted token was still
  // pending, because no later answer ever re-asked for a mint.
  // Other statuses are news only on change. No URL or token ever
  // rides an event.
  let lastProtectionStatus = null
  const emitSabrSession = (parsed, { formatId, isInit, sequenceNumber }) => {
    if (!onSabrEvent) return
    const base = { scheme: data.scheme, formatId, isInit, sequenceNumber }
    const events = []
    const status = parsed.streamProtectionStatus
    if (status != null &&
        (status === 2 || status === 3 || status !== lastProtectionStatus)) {
      lastProtectionStatus = status
      events.push([
        status === 2 ? 'sabr:attestation-pending'
          : status === 3 ? 'sabr:attestation-required'
          : 'sabr:stream-protection',
        { ...base, streamProtectionStatus: status,
          streamProtectionMaxRetries: parsed.streamProtectionMaxRetries,
          attestationPending: status === 2,
          attestationRequired: status === 3 }])
    }
    if (parsed.redirect) events.push(['sabr:redirect', { ...base, redirect: true }])
    if (parsed.reloadPlayer) {
      events.push(['sabr:reload-player', { ...base, reloadPlayer: true }])
    }
    if (parsed.sabrError) {
      events.push(['sabr:error', { ...base, sabrError: parsed.sabrError }])
    }
    if (parsed.backoffTimeMs != null) {
      events.push(['sabr:backoff', { ...base, backoffTimeMs: parsed.backoffTimeMs }])
    }
    for (const [type, detail] of events) {
      try { onSabrEvent(type, detail) } catch { /* host sink gone; segment still counts */ }
    }
  }
  let cleanedUp = false
  // Transport-fallback gate, notified once: a plain-web fetch
  // rejection may switch sources before any media segment, and
  // after media was delivered a transport/HTTP failure of the
  // segment request (plain-web HTTP answer, or the host hook's
  // own transport failing) may switch once mid-session instead
  // of leaving playback dead. Aborts, cleanup, a requested
  // reload, and unsupported/invalid-argument failures never
  // switch; segment-less UMP answers (backoff, SABR_ERROR,
  // reload) are session answers, not transport failures, and
  // never reach this gate.
  let mediaDelivered = false
  let transportFailureNotified = false
  // Set on RELOAD_PLAYER_RESPONSE: the session is done, other
  // in-flight requests abort and later ones fail fast (the app's
  // playerReloadRequested), instead of POSTing withheld media
  // until Shaka's retry budget or the host reload lands.
  let reloadRequested = false
  const inFlight = new Set()
  // Backoff wait that cleanup/abort cancels outright, timer and
  // all: a raced setTimeout would keep a Node host alive for the
  // whole backoff after the operation already rejected.
  const waitAbortable = (ms, signal) => new Promise((resolve, reject) => {
    const onAbort = () => {
      clearTimeout(timer)
      reject(bridgeFail('player/operation-failed',
        'SABR segment request aborted'))
    }
    const timer = setTimeout(() => {
      signal.removeEventListener('abort', onAbort)
      resolve()
    }, ms)
    if (signal.aborted) onAbort()
    else signal.addEventListener('abort', onAbort, { once: true })
  })
  const plugin = (uri, request, requestType, progressUpdated) => {
    const controller = new AbortController()
    let rejectAbort
    const aborted = new Promise((_resolve, reject) => { rejectAbort = reject })
    // Paths that never race `aborted` (cached segment, no hook,
    // already cleaned up/reload) still get abort() called on them
    // by Shaka/cleanup after settling; without a handler that
    // rejection is unhandled and can kill a Node host. Races below
    // still observe the rejection.
    aborted.catch(() => {})
    const abort = () => {
      controller.abort()
      rejectAbort(bridgeFail('player/operation-failed', 'SABR segment request aborted'))
    }
    inFlight.add(abort)
    const promise = (async () => {
      if (cleanedUp) {
        throw bridgeFail('player/operation-failed',
          'SABR scheme plugin already cleaned up')
      }
      if (reloadRequested) {
        throw bridgeFail('player/operation-failed',
          'SABR reload already requested; the host must reload the ' +
          'player response before more segment requests')
      }
      const startedAt = Date.now()
      const {
        formatId, isInit, streamKind, sequenceNumber, startTimeMs,
        resolution, videoFormatId, windowGeneration, targetDurationMs
      } = parseSabrUri(uri)
      const isLiveHead = streamKind === 'live'
      // What the host is actually asked for: the live head at the
      // edge (as an audio request naming the video format, the pair
      // the Rust host builds), a consecutive live segment continuing
      // after the delivered one, or a live lookup by request time
      // with no sequence number to match (SABR maps times to the
      // segment containing them; estimated sq can be off by some).
      let hostSequenceNumber = sequenceNumber
      let hostStartTimeMs = startTimeMs
      if (isLiveHead) {
        hostSequenceNumber = null
        hostStartTimeMs = SABR_LIVE_HEAD_TIME_MS
      } else if (targetDurationMs) {
        const previous = lastLiveSegments.get(streamKind)
        if (previous && previous.windowGeneration === (windowGeneration ?? 0) &&
            previous.windowSequenceNumber === sequenceNumber - 1) {
          hostSequenceNumber = previous.sequenceNumber + 1
          hostStartTimeMs = Math.round(previous.startMs + 1.5 * targetDurationMs)
        } else {
          hostSequenceNumber = null
        }
      }
      // Shaka's manifest parser asks for `&init` first: answer from
      // the raw init/index document Rust/host supplied when there is
      // one (the full document, as the app's init cache returns; the
      // parser slices init/index by range). Without a document
      // source, or when it cannot answer, the host hook still gets
      // the request; with no hook either, the document error stands.
      if (isInit && initIndexAvailable) {
        try {
          const doc = await Promise.race([
            resolveInitIndex({ uri, formatId, scheme: data.scheme },
              { signal: controller.signal }),
            aborted
          ])
          return {
            uri: doc.uri ?? uri,
            originalUri: uri,
            data: doc.data,
            headers: doc.headers ?? {},
            timeMs: Date.now() - startedAt,
            fromCache: false
          }
        } catch (error) {
          // The injected stand-in only counts when a hook is really
          // injected right now; otherwise the document error stands.
          const umpAvailable = umpRequest &&
            (umpRequest !== injectedSabrUmpRequest || hostSabrUmpHook())
          if (!segmentRequest && !umpAvailable) throw error
        }
      }
      // A segment sent ahead in an earlier UMP response answers
      // without another host POST.
      const cached = !isLiveHead && formatId && segmentCache.get(
        `${formatId}|${isInit ? 'init' : hostSequenceNumber}`)
      if (cached) {
        if (!isInit) mediaDelivered = true
        if (targetDurationMs) {
          noteLiveSegment(streamKind, sequenceNumber,
            windowGeneration ?? 0, cached)
        }
        return {
          uri, originalUri: uri, data: cached.data, headers: {},
          timeMs: Date.now() - startedAt, fromCache: true
        }
      }
      if (!segmentRequest && !umpRequest) {
        throw sabrUnsupported(
          `SABR ${isLiveHead ? 'live-head' : isInit ? 'init/index' : 'segment'} ` +
          `request on scheme ${data.scheme} ` +
          'has no host/Rust callback (options.sabrUmpRequest, ' +
          'options.sabrSegmentRequest' +
          (isInit ? ', sabrData.initIndexDocuments or options.sabrInitIndexRequest' : '') +
          ' or options.sabrSetup)')
      }
      let waitedMs = 0
      for (let attempt = 0; ; attempt++) {
        // Rebuilt per attempt: an updateSabrData landing during a
        // backoff wait (the fresh PO token) rides the retry POST.
        const headers = { ...(request?.headers ?? {}) }
        if (data.innertubeClientVersion) {
          headers['X-Youtube-Client-Version'] = data.innertubeClientVersion
        }
        const hostRequest = {
          scheme: data.scheme,
          uri,
          formatId,
          format: parseSabrFormatId(formatId),
          isInit,
          isLiveHead,
          streamKind: isLiveHead ? 'audio' : streamKind,
          sequenceNumber: hostSequenceNumber,
          windowSequenceNumber: sequenceNumber,
          windowGeneration: windowGeneration ?? null,
          targetDurationMs: targetDurationMs ?? null,
          startTimeMs: hostStartTimeMs,
          resolution,
          videoFormatId,
          url: data.url,
          method: request?.method ?? 'GET',
          headers,
          body: request?.body ?? null,
          requestType: requestType ?? null,
          // 0 for the first POST, then the session-retry round
          // (redirect/backoff/context) this POST answers.
          retryAttempt: attempt,
          innertubeClientVersion: data.innertubeClientVersion ?? null,
          clientInfo: data.clientInfo ?? null,
          poToken: data.poToken ?? null,
          ustreamerConfig: data.ustreamerConfig ?? null,
          sabrData: data
        }
        let result
        try {
          result = await Promise.race([
            (segmentRequest ?? umpRequest)(hostRequest,
              { signal: controller.signal, progressUpdated }),
            aborted
          ])
        } catch (error) {
          const midSessionTransport = mediaDelivered && !cleanedUp &&
            !reloadRequested && !controller.signal.aborted &&
            error?.code !== 'player/sabr-unsupported' &&
            error?.code !== 'player/invalid-argument' &&
            error?.code !== 'player/destroyed'
          if (!transportFailureNotified &&
              (isPlainWebUmpFetchRejected(error) || midSessionTransport)) {
            transportFailureNotified = true
            try {
              onTransportFailure?.(error, { mediaDelivered })
            } catch { /* caller sink gone */ }
          }
          if (error instanceof BridgeError) throw error
          throw bridgeFail('player/operation-failed',
            'SABR segment request failed', error)
        }
        if (result == null) {
          throw sabrUnsupported(`SABR segment request for ${uri} returned nothing`)
        }
        // Cleanup can land after the host answered but before this
        // continuation runs: the scheme is unregistered, so neither
        // the segment nor its session events may still be delivered.
        if (cleanedUp) {
          throw bridgeFail('player/operation-failed',
            'SABR scheme plugin already cleaned up')
        }
        if (segmentRequest) {
          const dataBuffer = isLiveHead && result.liveHead
            ? null
            : await Promise.race([segmentDataBuffer(result, uri), aborted])
          if (isLiveHead) {
            const head = decodeSabrLiveHeadData(result.liveHead ?? dataBuffer)
            if (!head) {
              throw sabrUnsupported(
                'SABR live-head request returned no usable live head ' +
                '(expected a plain head or its JSON bytes)')
            }
            publishSabrLiveEvent(data.scheme, 'head', head)
            return {
              uri: result.uri ?? uri, originalUri: uri,
              data: new TextEncoder().encode(JSON.stringify(head)).buffer,
              headers: result.headers ?? {},
              timeMs: result.timeMs ?? (Date.now() - startedAt),
              fromCache: false
            }
          }
          if (!isInit) mediaDelivered = true
          return {
            uri: result.uri ?? uri,
            originalUri: uri,
            data: dataBuffer,
            headers: result.headers ?? {},
            timeMs: result.timeMs ?? (Date.now() - startedAt),
            fromCache: false
          }
        }
        // Raw UMP from the host hook: extract the wanted segment,
        // cache the rest complete ones, and report session answers.
        const parsed = parseSabrUmpResponse(
          result.data instanceof ArrayBuffer || ArrayBuffer.isView(result.data)
            ? result.data : result)
        emitSabrSession(parsed, { formatId, isInit, sequenceNumber })
        if (parsed.reloadPlayer && !reloadRequested) {
          reloadRequested = true
          for (const other of [...inFlight]) {
            if (other !== abort) other()
          }
        }
        for (const segment of parsed.segments) cacheSegment(segment)
        if (parsed.liveHead) {
          publishSabrLiveEvent(data.scheme, 'head', parsed.liveHead)
        }
        if (isLiveHead && parsed.liveHead) {
          return {
            uri: result.uri ?? uri, originalUri: uri,
            data: new TextEncoder()
              .encode(JSON.stringify(parsed.liveHead)).buffer,
            headers: result.headers ?? {},
            timeMs: result.timeMs ?? (Date.now() - startedAt),
            fromCache: false
          }
        }
        const wanted = parsed.segments.filter(segment =>
          segment.formatId === formatId &&
          segment.isInitialization === isInit && segment.complete && segment.data)
        const segment = wanted.find(candidate =>
          isInit || hostSequenceNumber == null ||
          candidate.sequenceNumber === hostSequenceNumber) ??
          // Estimated references: accept the segment containing the
          // requested time, as the server maps times to segments.
          wanted.find(candidate => hostStartTimeMs != null &&
            candidate.startMs != null && candidate.durationMs != null &&
            hostStartTimeMs >= candidate.startMs &&
            hostStartTimeMs < candidate.startMs + candidate.durationMs)
        if (segment) {
          if (segment.expectedBytes != null &&
              segment.byteLength !== segment.expectedBytes) {
            throw bridgeFail('player/operation-failed',
              `SABR segment for ${formatId} is ${segment.byteLength} bytes, ` +
              `MediaHeader promised ${segment.expectedBytes}`)
          }
          if (!isInit) mediaDelivered = true
          if (targetDurationMs) {
            noteLiveSegment(streamKind, sequenceNumber,
              windowGeneration ?? 0, segment)
          }
          return {
            uri: result.uri ?? uri,
            originalUri: uri,
            data: segment.data,
            headers: result.headers ?? {},
            timeMs: result.timeMs ?? (Date.now() - startedAt),
            fromCache: false
          }
        }
        // Segment-less session answer: retry inside this operation
        // (see the factory doc), waiting the backoff out first so
        // the next POST is not the hammering the policy forbids.
        const retryable = !parsed.reloadPlayer && !parsed.sabrError &&
          (parsed.redirect || parsed.contextUpdate || parsed.nextRequestPolicy)
        const waitMs = Math.max(0, parsed.backoffTimeMs ?? 0)
        if (retryable && attempt < sessionRetryLimit) {
          if (waitedMs + waitMs <= sessionRetryBudgetMs) {
            waitedMs += waitMs
            if (waitMs > 0) await waitAbortable(waitMs, controller.signal)
            if (cleanedUp) {
              throw bridgeFail('player/operation-failed',
                'SABR scheme plugin already cleaned up')
            }
            if (reloadRequested) {
              throw bridgeFail('player/operation-failed',
                'SABR reload already requested; the host must reload ' +
                'the player response before more segment requests')
            }
            continue
          }
          // The backoff outlasts the wait budget (withheld media):
          // spend the budget remainder before failing, so Shaka's
          // own retry does not re-POST inside the backoff window.
          const remainingMs = sessionRetryBudgetMs - waitedMs
          if (remainingMs > 0) await waitAbortable(remainingMs, controller.signal)
        }
        const received = parsed.segments
          .map(candidate => `${candidate.formatId ?? '?'}:` +
            (candidate.isInitialization ? 'init' : candidate.sequenceNumber))
          .join(', ') || 'none'
        const session = parsed.sabrError
          ? `; SABR_ERROR ${parsed.sabrError.type || '(unnamed)'} ` +
            `code ${parsed.sabrError.code}`
          : parsed.reloadPlayer ? '; RELOAD_PLAYER_RESPONSE'
          : parsed.redirect ? '; SABR_REDIRECT handshake did not ' +
            'yield the segment within the session retry budget'
          : parsed.backoffTimeMs != null
            ? `; backoff ${parsed.backoffTimeMs} ms` : ''
        throw bridgeFail('player/operation-failed',
          isLiveHead
            ? 'SABR UMP response carried no usable LIVE_METADATA live ' +
              `head for ${formatId ?? uri} (received: ${received})${session}`
            : `SABR UMP response carried no complete ${isInit ? 'init' : 'media'} ` +
              `segment for ${formatId ?? uri}` +
              (sequenceNumber != null && !isInit
                ? ` sequence ${sequenceNumber}` : '') +
              ` (received: ${received})${session}`)
      }
    })()
    promise.then(() => inFlight.delete(abort), () => inFlight.delete(abort))
    const AbortableOperation = shaka?.util?.AbortableOperation
    return typeof AbortableOperation === 'function'
      ? new AbortableOperation(promise, abort)
      : { promise, abort }
  }
  // In-place session update (see the factory doc): the next host
  // POST, including a backoff retry already waiting, carries the
  // new inputs. A changed poToken also resets the protection-status
  // memory, so an answer about the new token is news again.
  plugin.updateSabrData = patch => {
    if (cleanedUp) return false
    if (!patch || typeof patch !== 'object' || Array.isArray(patch)) {
      throw sabrInvalid('updateSabrData patch must be an object')
    }
    if (patch.scheme != null && patch.scheme !== data.scheme) {
      throw sabrInvalid('updateSabrData cannot change the SABR scheme')
    }
    for (const name of ['poToken', 'url', 'ustreamerConfig']) {
      if (patch[name] != null) {
        requireNonEmptyString(patch[name], name, 'player/invalid-argument')
      }
    }
    if (patch.clientInfo != null &&
        (typeof patch.clientInfo !== 'object' || Array.isArray(patch.clientInfo))) {
      throw sabrInvalid('clientInfo must be an object')
    }
    const { scheme: _scheme, ...rest } = patch
    data = withClientVersion(
      { ...data, ...rest },
      patch.innertubeClientVersion ?? data.innertubeClientVersion)
    if (patch.poToken != null) lastProtectionStatus = null
    return true
  }
  // Cleanup: abort every in-flight segment/init request (the host
  // hook sees its signal fire and the Shaka operation rejects), drop
  // the caches, and refuse later requests on this captured plugin:
  // its scheme is unregistered and its session inputs are stale.
  // Idempotent; setupSabr's cleanup calls this too.
  plugin.cleanup = () => {
    if (cleanedUp) return
    cleanedUp = true
    for (const abort of [...inFlight]) abort()
    inFlight.clear()
    segmentCache.clear()
    lastLiveSegments.clear()
    ownInitIndex?.dispose()
  }
  return plugin
}

/**
 * Registers the SABR manifest parser and scheme plugin for sabrData
 * on `shaka` and returns { cleanup, scheme, sabrData } with the
 * client version injected. cleanup unregisters both (when the shaka
 * build exposes the unregister calls) and is idempotent.
 * Options: segmentRequest, umpRequest (raw UMP host hook; without
 * one the host-injected hook from setSabrUmpRequest /
 * window.OpenTubeXHost.sabrUmpRequest is used, and with nothing
 * injected the plain-web transport POSTs from the page),
 * parseManifest, sabrManifestParser (parser factory), sabrSchemePlugin
 * (ready scheme plugin), manifestData (the JSON manifest, so the
 * parser need not decode the data: URI), innertubeClientVersion,
 * initIndexRequest / initIndexDocuments (raw init/index documents for
 * the parser and the scheme plugin, shared and cached; documents also
 * read from sabrData.initIndexDocuments), liveHeadRequest (live head
 * source; default asks the scheme plugin's scheme:live request),
 * onTransportFailure (called once, as (error, { mediaDelivered }),
 * when the plain-web UMP fetch is rejected, network or CORS, or a
 * transport/HTTP segment failure lands after media was delivered;
 * loadSabr uses it for its direct/manifest fallback, a standalone
 * caller decides itself; a ready sabrSchemePlugin cannot be wired
 * for it).
 * cleanup also aborts in-flight init/index requests and drops caches.
 */
export function setupSabr(shaka, sabrData, options = {}) {
  const {
    segmentRequest = null, umpRequest = null, parseManifest = null,
    sabrManifestParser = null, sabrSchemePlugin = null, manifestData = null,
    innertubeClientVersion = null, initIndexRequest = null,
    initIndexDocuments = null, onSabrEvent = null, liveHeadRequest = null,
    onTransportFailure = null
  } = options ?? {}
  for (const [value, name] of [
    [segmentRequest, 'sabrSegmentRequest'], [umpRequest, 'sabrUmpRequest'],
    [parseManifest, 'parseSabrManifest'],
    [sabrManifestParser, 'sabrManifestParser'], [sabrSchemePlugin, 'sabrSchemePlugin'],
    [initIndexRequest, 'sabrInitIndexRequest'], [onSabrEvent, 'onSabrEvent'],
    [liveHeadRequest, 'sabrLiveHeadRequest'],
    [onTransportFailure, 'onTransportFailure']
  ]) {
    requireFunction(value, name, 'player/invalid-argument')
  }
  const registerParser = shaka?.media?.ManifestParser?.registerParserByMime
  const registerScheme = shaka?.net?.NetworkingEngine?.registerScheme
  if (typeof registerParser !== 'function' || typeof registerScheme !== 'function') {
    throw bridgeFail('player/library-invalid',
      'shaka build has no ManifestParser.registerParserByMime / ' +
      'NetworkingEngine.registerScheme for SABR hosting')
  }
  const data = withClientVersion(sabrData, innertubeClientVersion)
  const initIndex = createSabrInitIndexResolver({
    documents: initIndexDocuments ?? data.initIndexDocuments ?? null,
    initIndexRequest, manifestData, sabrData: data
  })
  // No explicit hook: the host-injected one wins, resolved per
  // segment request so late injection still counts; with nothing
  // injected, the plain-web transport POSTs from the page itself
  // (null outside a real browser page, where the honest no-hook
  // rejection stands). A non-function injection is a broken host,
  // named as such instead of silently using the web transport.
  const webUmpRequest = !segmentRequest && !umpRequest
    ? plainWebSabrTransport(manifestData?.formats) : null
  const fallbackUmpRequest = (request, context) => {
    if (hostSabrUmpHook() || openTubeXHost()?.sabrUmpRequest != null ||
        !webUmpRequest) {
      return injectedSabrUmpRequest(request, context)
    }
    return webUmpRequest(request, context)
  }
  const schemePlugin = sabrSchemePlugin ?? createSabrSchemePlugin(data, {
    segmentRequest, umpRequest: umpRequest ?? fallbackUmpRequest,
    shaka, manifestData, onSabrEvent, onTransportFailure,
    requestInitIndex: initIndex.resolve,
    hasInitIndexSource: initIndex.hasSource
  })
  // No supplied init/index documents: the parser still derives VOD
  // segment references from the document the SABR session itself
  // answers an `&init` request with (init+index bytes, as the app's
  // SabrManifestParser fetches through its scheme plugin), so a host
  // that only supplies the UMP/segment hook can play a manifest with
  // no format.segments and no segmentDurationSec estimate. A hook
  // injected after this setup is too late for the manifest parse and
  // does not count here; it still wires segment requests.
  const hookInitIndex = !initIndex.hasSource &&
    !!(segmentRequest || umpRequest || hostSabrUmpHook() || webUmpRequest)
  const hookDocuments = new Map()
  const requestInitIndex = input => {
    if (!hookInitIndex) return initIndex.resolve(input)
    // The parser wraps the format as { format, scheme }.
    const format = input?.format ?? input
    const formatId = sabrFormatId(format)
    if (!hookDocuments.has(formatId)) {
      const kind = format.mimeType?.startsWith('audio/') ? 'audio' : 'video'
      const uri = `${data.scheme}:${kind}?formatId=` +
        `${encodeURIComponent(formatId)}&init`
      const promise = (async () => {
        const response = await schemePlugin(
          uri, { method: 'GET', headers: {} }, null, () => {}).promise
        return normalizeInitIndexDocument({ data: response.data }, {
          formatId, itag: format.itag ?? null,
          initRange: format.initRange ?? null,
          indexRange: format.indexRange ?? null
        })
      })()
      // A failed fetch must not wedge the format: a retry retries.
      promise.catch(() => hookDocuments.delete(formatId))
      hookDocuments.set(formatId, promise)
    }
    return hookDocuments.get(formatId)
  }
  const hasInitIndexSource = initIndex.hasSource || hookInitIndex
  // Live head through the scheme plugin itself, so the parser needs
  // no networking engine and the head answer publishes to the window.
  const requestLiveHead = liveHeadRequest ??
    (async ({ scheme, audioFormat, videoFormat }) => {
      const uri = `${scheme}:live?formatId=` +
        `${encodeURIComponent(sabrFormatId(audioFormat))}` +
        (videoFormat
          ? `&videoFormatId=${encodeURIComponent(sabrFormatId(videoFormat))}`
          : '')
      const response = await schemePlugin(
        uri, { method: 'GET', headers: {} }, null, () => {}).promise
      return decodeSabrLiveHeadData(response.data)
    })
  const parserFactory = sabrManifestParser ??
    (() => new SabrManifestParser({
      manifestData, parseManifest, requestInitIndex,
      hasInitIndexSource, sabrData: data, shaka,
      liveHeadRequest: requestLiveHead
    }))
  try {
    registerParser.call(shaka.media.ManifestParser, SABR_MANIFEST_MIME_TYPE, parserFactory)
  } catch (error) {
    initIndex.dispose()
    schemePlugin.cleanup?.()
    throw bridgeFail('player/operation-failed', 'SABR parser registration failed', error)
  }
  try {
    registerScheme.call(shaka.net.NetworkingEngine, data.scheme, schemePlugin)
  } catch (error) {
    schemePlugin.cleanup?.()
    initIndex.dispose()
    try {
      shaka.media.ManifestParser.unregisterParserByMime?.(SABR_MANIFEST_MIME_TYPE)
    } catch { /* gone */ }
    throw bridgeFail('player/operation-failed', 'SABR scheme registration failed', error)
  }
  let cleanedUp = false
  return {
    scheme: data.scheme,
    sabrData: data,
    requestInitIndex,
    hasInitIndexSource,
    // Fresh PO token (or url/ustreamerConfig) into the live scheme
    // plugin without re-registering; false when the supplied plugin
    // has no update path or this setup already cleaned up.
    updateSabrData: patch =>
      !cleanedUp && (schemePlugin.updateSabrData?.(patch) ?? false),
    cleanup() {
      if (cleanedUp) return
      cleanedUp = true
      schemePlugin.cleanup?.()
      initIndex.dispose()
      hookDocuments.clear()
      try { shaka.net.NetworkingEngine.unregisterScheme?.(data.scheme) } catch { /* gone */ }
      try {
        shaka.media.ManifestParser.unregisterParserByMime?.(SABR_MANIFEST_MIME_TYPE)
      } catch { /* gone */ }
    }
  }
}

// --- External media (loadExternal) ---
//
// Rust resolves an external document to one URL plus a kind
// (player.rs playback_source_from_external): embed (another player's
// page, the host iframes it; this player cannot drive it) or direct
// (a manifestSrc, the best legacyFormats stream, or a plain stream
// URL, with a mimeType when the source knew one). Only the direct
// kind reaches Shaka, through the same player.load(url, startTime,
// mimeType) the DASH/HLS path uses: Shaka picks its DASH/HLS parser
// by MIME type and plays a progressive file through native src=
// when the browser can play the type but no parser handles it.
// Classification is honest, never guessed past the evidence: the
// caller's mimeType wins, then a kind hint (hls/dash), then the URL
// path extension (or a data: URI's own MIME type). A page URL with
// no mimeType and no media extension, an embed, a non-http(s)/
// blob/data scheme, or a non-media MIME type rejects
// player/external-unsupported before anything is torn down, so the
// stream already playing survives a bad external request. Whether
// the browser can actually decode the media is Shaka's answer and
// surfaces as player/operation-failed, not a silent fallback.
const externalUnsupported = message =>
  bridgeFail('player/external-unsupported', message)

const EXTERNAL_MANIFEST_MIME_TYPES = new Set([
  'application/dash+xml', 'application/x-mpegurl',
  'application/vnd.apple.mpegurl', 'application/mpegurl'
])
const EXTERNAL_EXTENSION_MIME_TYPES = {
  mpd: 'application/dash+xml', m3u8: 'application/x-mpegurl',
  mp4: 'video/mp4', m4v: 'video/mp4', webm: 'video/webm',
  mov: 'video/quicktime', mkv: 'video/x-matroska', ogv: 'video/ogg',
  mp3: 'audio/mpeg', m4a: 'audio/mp4', oga: 'audio/ogg',
  ogg: 'audio/ogg', wav: 'audio/wav', flac: 'audio/flac', aac: 'audio/aac'
}

// Resolves { kind: 'direct', mimeType } for a playable external URL,
// or throws player/invalid-argument (malformed input) /
// player/external-unsupported (well-formed, not playable here).
function resolveExternalSource(url, { kind, embed, mimeType }) {
  const bad = message => invalidArgument(message, 'player/invalid-argument')
  requireNonEmptyString(url, 'url', 'player/invalid-argument')
  if (kind != null && typeof kind !== 'string') throw bad('kind must be a string')
  if (embed != null && typeof embed !== 'boolean') throw bad('embed must be a boolean')
  if (mimeType != null) requireNonEmptyString(mimeType, 'mimeType', 'player/invalid-argument')
  const normalizedKind = kind?.trim().toLowerCase() || null
  if (normalizedKind != null &&
      !['direct', 'embed', 'manifest', 'media', 'hls', 'dash'].includes(normalizedKind)) {
    throw bad(`unknown external kind: ${kind}`)
  }
  if (embed === true || normalizedKind === 'embed') {
    throw externalUnsupported(
      'external embed is another player\'s page: the host renders it ' +
      'in an iframe, the bridge player cannot load or control it')
  }
  let pathname = url
  let dataMimeType = null
  let parsed = null
  try { parsed = new URL(url) } catch { /* relative path, judged below */ }
  if (parsed) {
    if (!['http:', 'https:', 'blob:', 'data:'].includes(parsed.protocol)) {
      throw externalUnsupported(
        `external URL scheme ${parsed.protocol} is not playable here; ` +
        'the host must resolve it to an http(s) media or manifest URL')
    }
    // A data:/blob: pathname is payload/identity, not a file name:
    // never read a media extension out of it.
    pathname = parsed.protocol === 'http:' || parsed.protocol === 'https:'
      ? parsed.pathname : ''
    if (parsed.protocol === 'data:') {
      dataMimeType = url.slice(5).split(/[;,]/, 1)[0].trim().toLowerCase() || null
    }
  } else if (!/^(?:\/|\.\/|\.\.\/)/.test(url)) {
    throw bad('url must be an absolute URL or a root/relative media path')
  }

  const declared = (mimeType ?? dataMimeType)?.trim()
  const baseMimeType = declared?.split(';', 1)[0].trim().toLowerCase() || null
  const extension = pathname.split(/[?#]/, 1)[0]
    .match(/\.([a-z0-9]+)$/i)?.[1].toLowerCase()
  const byExtension = extension ? EXTERNAL_EXTENSION_MIME_TYPES[extension] : undefined
  const byKind = normalizedKind === 'hls' ? 'application/x-mpegurl'
    : normalizedKind === 'dash' ? 'application/dash+xml' : null

  if (baseMimeType && baseMimeType !== 'application/octet-stream') {
    if (!EXTERNAL_MANIFEST_MIME_TYPES.has(baseMimeType) &&
        !baseMimeType.startsWith('video/') && !baseMimeType.startsWith('audio/')) {
      throw externalUnsupported(
        `external MIME type ${baseMimeType} is not media or a DASH/HLS manifest`)
    }
    // Keep the caller's full type (codecs included) for media, so
    // Shaka's native canPlayType check sees it; manifests go by base.
    return {
      kind: 'direct',
      mimeType: EXTERNAL_MANIFEST_MIME_TYPES.has(baseMimeType) ? baseMimeType : declared
    }
  }
  const resolved = byKind ?? byExtension
  if (!resolved) {
    throw externalUnsupported(
      'external URL carries no mimeType and no media/manifest extension, ' +
      'so it cannot be told from a page URL; supply mimeType from the source')
  }
  return { kind: 'direct', mimeType: resolved }
}

// Direct/manifest source a loadSabr caller already has, for the
// plain-web UMP fetch-rejection fallback: an explicit fallbackSource
// (a URL string, or { url, mimeType, kind }) wins, then a
// fallbackSource / dashManifestUrl / hlsManifestUrl / manifestSrc /
// directUrl the caller embedded in the manifest or sabrData. An
// explicit source that cannot play is an invalid argument before
// anything is torn down; an embedded candidate that cannot play is
// skipped, since it was never promised as a fallback. Returns
// { url, mimeType } or null; never invents a source.
function resolveSabrFallbackSource(explicit, manifest, sabrData) {
  const resolve = candidate => {
    const source = typeof candidate === 'string'
      ? { url: candidate } : candidate
    if (!source || typeof source !== 'object' || Array.isArray(source)) {
      throw invalidArgument(
        'fallbackSource must be a URL string or { url, mimeType }',
        'player/invalid-argument')
    }
    const resolved = resolveExternalSource(source.url, {
      kind: source.kind, mimeType: source.mimeType
    })
    return { url: source.url, mimeType: resolved.mimeType }
  }
  if (explicit != null) {
    try {
      return resolve(explicit)
    } catch (error) {
      if (error instanceof BridgeError &&
          error.code === 'player/invalid-argument') throw error
      throw invalidArgument(
        `fallbackSource is not playable here: ${error.message}`,
        'player/invalid-argument')
    }
  }
  const embedded = []
  for (const holder of [manifest, sabrData]) {
    if (!holder || typeof holder !== 'object') continue
    if (holder.fallbackSource != null) embedded.push(holder.fallbackSource)
    if (typeof holder.dashManifestUrl === 'string') {
      embedded.push({ url: holder.dashManifestUrl,
        mimeType: 'application/dash+xml' })
    }
    if (typeof holder.dashUrl === 'string') {
      embedded.push({ url: holder.dashUrl, mimeType: 'application/dash+xml' })
    }
    if (typeof holder.hlsManifestUrl === 'string') {
      embedded.push({ url: holder.hlsManifestUrl,
        mimeType: 'application/x-mpegurl' })
    }
    if (typeof holder.hlsUrl === 'string') {
      embedded.push({ url: holder.hlsUrl, mimeType: 'application/x-mpegurl' })
    }
    for (const name of ['manifestSrc', 'directUrl']) {
      if (typeof holder[name] === 'string') {
        embedded.push({ url: holder[name],
          mimeType: holder.fallbackMimeType ?? holder.mimeType })
      }
    }
  }
  for (const candidate of embedded) {
    try { return resolve(candidate) } catch { /* not a usable fallback */ }
  }
  return null
}

/**
 * Creates a Shaka player bound to a <video> element.
 * Mirrors the surface FtShakaVideoPlayer.vue uses; policy stays in Rust.
 *
 * Idempotent per video element: while a player for `video` is alive (or
 * still being created), repeat calls return that same player and the
 * first call's options win; no second Shaka instance, no doubled
 * listeners. A failed creation is forgotten, so a retry really retries.
 * After destroy() the next call creates a fresh player. destroy() is
 * itself idempotent: listeners come off once, Shaka is destroyed once,
 * concurrent and repeat calls share one outcome, and no event fires
 * after it. load/loadSabr/loadExternal/unload/play/pause/seek and the
 * track/config/volume mutators after destroy reject or throw
 * BridgeError player/destroyed instead of touching a dead player.
 *
 * Every `video:*` event detail carries { currentTime, duration,
 * buffered } (null when not finite yet); ratechange adds playbackRate,
 * volumechange adds volume/muted, error adds the structured error.
 * Shaka `loaded`/`buffering` carry the same position fields. The host
 * forwards detail as-is; it never merges getState() into an event.
 * `video:timeupdate` is throttled to one event per
 * timeupdateIntervalMs (first one immediate); seeked and ended always
 * fire at once with the final position and restart the throttle clock.
 * The autoplay countdown (startAutoplayCountdown) is a host timer
 * only: Rust decides the next video and the duration, the bridge
 * ticks `autoplay:tick` every 250 ms (first tick immediate, like the
 * player's own countdown heading), then `autoplay:complete` once.
 * Pause, play, seeking or a pointer/key interaction on the video
 * element cancels it (`autoplay:cancel` with the reason), as do a
 * replacing start, load/loadSabr/loadExternal and unload; destroy
 * clears the timer silently, since no event fires after destroy.
 * Detail is plain data: { videoId, durationMs, remainingMs, seconds,
 * endsAt } plus `reason` on cancel. getState() carries the same
 * snapshot under `autoplayCountdown`, or null.
 * @param {object} options
 * @param {string} options.shakaUrl URL of the shaka-player build the app
 *   ships (ESM default export, or UMD landing on the `shaka` global)
 * @param {HTMLVideoElement} options.video
 * @param {object} [options.config] passed to player.configure() before load
 * @param {(type: string, detail: object) => void} [options.onEvent]
 *   receives every player and video event listed in README.md
 * @param {Function} [options.requestFilter] shaka networking request filter,
 *   supplied by Rust: (type, request) => void | Promise<void>
 * @param {Function} [options.responseFilter] shaka networking response filter,
 *   supplied by Rust: (type, response) => void | Promise<void>
 * @param {number} [options.timeupdateIntervalMs] timeupdate throttle, default 250; 0 disables
 * @param {Function} [options.sabrSetup] legacy host SABR plugin setup,
 *   called by loadSabr as (sabrData, { shaka, player, getManifest,
 *   video }) before the manifest loads; it registers the parser and
 *   scheme itself and may return a cleanup function or an object with
 *   cleanup(). When present it wins over the hosted registration below.
 * @param {Function} [options.sabrUmpRequest] host/Rust SABR fetch hook
 *   for the bridge-hosted scheme plugin: performs one
 *   VideoPlaybackAbrRequest POST and returns the raw UMP response,
 *   (request, { signal, progressUpdated }) => bytes | { data, ... };
 *   the bridge extracts the wanted segment. The request carries
 *   formatId/format, isInit, sequenceNumber, startTimeMs, resolution,
 *   videoFormatId and the session inputs (url, poToken,
 *   ustreamerConfig, clientInfo). When the host cannot pass it here
 *   (the Rust host passes only shakaUrl/video/onEvent), inject it
 *   with setSabrUmpRequest(fn) or window.OpenTubeXHost.sabrUmpRequest
 *   instead; explicit options win over the injected hook.
 * @param {Function} [options.sabrSegmentRequest] host/Rust SABR segment
 *   callback returning finished segment bytes instead of raw UMP;
 *   wins over sabrUmpRequest. Without either (and without
 *   sabrSchemePlugin/sabrSetup) segment requests reject
 *   player/sabr-unsupported.
 * @param {Function} [options.parseSabrManifest] host/Rust manifest
 *   builder for the bridge-hosted SabrManifestParser:
 *   (manifestData, { uri, config, playerInterface }) => shaka manifest.
 * @param {Function} [options.sabrManifestParser] factory for a real
 *   SABR manifest parser class, registered by MIME type as-is.
 * @param {Function} [options.sabrSchemePlugin] ready Shaka scheme
 *   plugin, registered for sabrData.scheme as-is.
 * @param {Function} [options.sabrInitIndexRequest] host/Rust raw
 *   init/index document callback: (request, { signal }) => document.
 *   The manifest builder receives it as requestInitIndex(format) and
 *   the scheme plugin answers `&init` requests from it.
 * @param {object|Array} [options.sabrInitIndexDocuments] raw
 *   init/index documents as plain data (base64 data), as Rust can
 *   also hand over per load in sabrData.initIndexDocuments.
 * @param {Function} [options.onSabrEvent] hears SABR session events
 *   (sabr:attestation-pending/-required, sabr:stream-protection,
 *   sabr:redirect, sabr:reload-player, sabr:error, sabr:backoff)
 *   with plain detail; they also go to options.onEvent. Status 2
 *   (attestation pending) is the cue to mint a fresh PO token.
 * @param {string} [options.innertubeClientVersion] Innertube session
 *   client version from the bridge config; also read from
 *   options.config.innertubeClientVersion (stripped before Shaka
 *   configure). Injected into sabrData.clientInfo.clientVersion and
 *   into forwarded segment requests. The bridge runs the
 *   SABR cleanup on the next load/loadSabr/loadExternal, on unload, on
 *   destroy, and when the SABR load fails.
 */
const playersByVideo = new WeakMap()
// Players this bridge itself created. browserGate names any other
// attached player as a caller override: attachPlayer(stub) followed
// by the runbook browserGate() call must not read as a phone run
// just because no override option was passed.
const bridgePlayers = new WeakSet()

export function createPlayer(options = {}) {
  const video = options?.video
  if (video && (typeof video === 'object' || typeof video === 'function')) {
    const existing = playersByVideo.get(video)
    if (existing) return existing
    const pending = createPlayerOnce(options, () => {
      if (playersByVideo.get(video) === pending) playersByVideo.delete(video)
    })
    playersByVideo.set(video, pending)
    // A failed creation must not wedge the element forever.
    pending.catch(() => {
      if (playersByVideo.get(video) === pending) playersByVideo.delete(video)
    })
    return pending
  }
  return createPlayerOnce(options, () => {})
}

async function createPlayerOnce(options, forget) {
  const {
    shakaUrl, video, config, onEvent, requestFilter, responseFilter,
    sabrSetup, sabrSegmentRequest, sabrUmpRequest, parseSabrManifest,
    sabrManifestParser, sabrSchemePlugin, sabrInitIndexRequest, sabrInitIndexDocuments,
    onSabrEvent, innertubeClientVersion, timeupdateIntervalMs = 250
  } = options ?? {}
  // Bridge config carrier, not a Shaka configure key: keep it out of
  // player.configure() below.
  const bridgeClientVersion = innertubeClientVersion ??
    config?.innertubeClientVersion ?? null
  if (bridgeClientVersion != null) {
    requireNonEmptyString(bridgeClientVersion, 'innertubeClientVersion',
      'player/invalid-argument')
  }
  requireNonEmptyString(shakaUrl, 'shakaUrl', 'player/invalid-argument')
  if (!video || typeof video.addEventListener !== 'function' ||
      typeof video.removeEventListener !== 'function' ||
      typeof video.play !== 'function' || typeof video.pause !== 'function') {
    throw invalidArgument('video must be a media element', 'player/invalid-argument')
  }
  requireFunction(onEvent, 'onEvent', 'player/invalid-argument')
  requireFunction(requestFilter, 'requestFilter', 'player/invalid-argument')
  requireFunction(responseFilter, 'responseFilter', 'player/invalid-argument')
  requireFunction(sabrSetup, 'sabrSetup', 'player/invalid-argument')
  requireFunction(sabrSegmentRequest, 'sabrSegmentRequest', 'player/invalid-argument')
  requireFunction(sabrUmpRequest, 'sabrUmpRequest', 'player/invalid-argument')
  requireFunction(parseSabrManifest, 'parseSabrManifest', 'player/invalid-argument')
  requireFunction(sabrManifestParser, 'sabrManifestParser', 'player/invalid-argument')
  requireFunction(sabrSchemePlugin, 'sabrSchemePlugin', 'player/invalid-argument')
  requireFunction(sabrInitIndexRequest, 'sabrInitIndexRequest', 'player/invalid-argument')
  requireFunction(onSabrEvent, 'onSabrEvent', 'player/invalid-argument')
  if (typeof timeupdateIntervalMs !== 'number' ||
      !Number.isFinite(timeupdateIntervalMs) || timeupdateIntervalMs < 0) {
    throw invalidArgument('timeupdateIntervalMs must be a finite number >= 0',
      'player/invalid-argument')
  }
  let shaka
  try {
    shaka = await importDefault(shakaUrl, 'shaka')
  } catch (error) {
    throw bridgeFail('player/library-missing', `Could not load shaka-player from ${shakaUrl}`, error)
  }
  if (typeof shaka?.Player !== 'function') {
    throw bridgeFail('player/library-invalid', `Module at ${shakaUrl} has no shaka.Player`)
  }
  let player
  try {
    shaka.polyfill?.installAll()
    player = new shaka.Player()
    await player.attach(video)
    // Fast start: begin at a low estimate so the first segment is
    // small and the first frame lands quickly, then let ABR climb
    // on a short switch interval. Segment retries stay short so a
    // slow instance relay fails over instead of buffering for
    // minutes. Caller config still wins key by key.
    player.configure({
      abr: { defaultBandwidthEstimate: 300000, switchInterval: 4 },
      streaming: {
        bufferingGoal: 30,
        rebufferingGoal: 0,
        retryParameters: { maxAttempts: 3, baseDelay: 500, backoffFactor: 1.5 }
      },
      manifest: {
        retryParameters: { maxAttempts: 3, baseDelay: 500, backoffFactor: 1.5 }
      }
    })
    if (config) {
      const { innertubeClientVersion: _bridgeOnly, ...shakaConfig } = config
      if (Object.keys(shakaConfig).length) player.configure(shakaConfig)
    }
  } catch (error) {
    try { await player?.destroy() } catch { /* already failing */ }
    throw bridgeFail('player/init-failed', 'Shaka player init failed', error)
  }

  let destroyed = false
  const emit = (type, detail = {}) => {
    if (destroyed) return
    try { onEvent?.(type, detail) } catch { /* Rust side gone */ }
  }
  const disposers = []
  try {
    for (const type of PLAYER_EVENTS) {
      const handler = event => emit(type, type === 'error'
        ? { ...positionView(video), error: errorView(event.detail) }
        : type === 'loaded' || type === 'buffering'
          ? { ...pick(event, ['buffering']), ...positionView(video) }
          : pick(event, ['buffering']))
      player.addEventListener(type, handler)
      disposers.push(() => player.removeEventListener(type, handler))
    }
    let lastTimeupdateAt = -Infinity
    for (const type of VIDEO_EVENTS) {
      const handler = () => {
        const now = Date.now()
        if (type === 'timeupdate') {
          if (now - lastTimeupdateAt < timeupdateIntervalMs) return
          lastTimeupdateAt = now
        }
        // seeked/ended carry the settled position at once and restart
        // the throttle, so the next timeupdate is not a duplicate.
        if (type === 'seeked' || type === 'ended') lastTimeupdateAt = now
        const detail = positionView(video)
        if (type === 'ratechange') detail.playbackRate = video.playbackRate
        if (type === 'volumechange') {
          detail.volume = video.volume
          detail.muted = video.muted
        }
        if (type === 'error') detail.error = errorView(video.error)
        emit(`video:${type}`, detail)
      }
      video.addEventListener(type, handler)
      disposers.push(() => video.removeEventListener(type, handler))
    }

    const engine = player.getNetworkingEngine()
    if (requestFilter) engine.registerRequestFilter(requestFilter)
    if (responseFilter) engine.registerResponseFilter(responseFilter)
    const onRetry = ({ error }) => emit('retry', { error: errorView(error) })
    engine.addEventListener('retry', onRetry)
    disposers.push(() => engine.removeEventListener('retry', onRetry))
  } catch (error) {
    destroyed = true
    disposers.forEach(dispose => { try { dispose() } catch { /* already failing */ } })
    try { await player.destroy() } catch { /* already failing */ }
    throw bridgeFail('player/init-failed', 'Shaka player init failed', error)
  }

  const byId = (tracks, id) => tracks.find(track => track.id === id) ?? null
  const assertAlive = () => {
    if (destroyed) throw bridgeFail('player/destroyed', 'Player already destroyed')
  }
  let destroyPromise = null
  // Cleanup returned by the host sabrSetup for the current SABR stream.
  let sabrCleanup = null
  // The same handle when it can take in-place session updates
  // (setupSabr's updateSabrData); null for a legacy cleanup-only one.
  let sabrHandle = null
  // The external source now loaded, as plain { kind, mimeType } for
  // getState(); the URL itself (often signed) is never kept or
  // reported. Cleared whenever another load, unload or destroy
  // supersedes it.
  let externalSource = null
  // One cleanup for whichever stream is current: the SABR scheme
  // registration and the external-source record go together, on the
  // next load/loadSabr/loadExternal, on unload, on destroy, and
  // when a SABR load fails. Shaka's own unload/destroy (and the
  // next player.load) drops the media itself.
  // Autoplay countdown host timer (see createPlayer doc). One at a
  // time; the interval is the only state, Rust owns the policy.
  let autoplayCountdown = null
  const autoplayView = (countdown, now = Date.now()) => {
    const remainingMs = Math.max(0, countdown.endsAt - now)
    return {
      videoId: countdown.videoId,
      durationMs: countdown.durationMs,
      remainingMs,
      seconds: Math.ceil(remainingMs / 1000),
      endsAt: countdown.endsAt
    }
  }
  const stopAutoplayCountdown = () => {
    if (!autoplayCountdown) return null
    const countdown = autoplayCountdown
    autoplayCountdown = null
    clearInterval(countdown.timer)
    return countdown
  }
  const cancelAutoplayCountdown = reason => {
    const countdown = stopAutoplayCountdown()
    if (!countdown) return false
    emit('autoplay:cancel', { ...autoplayView(countdown), reason })
    return true
  }
  // The user taking the video back cancels the countdown: pause,
  // replay, seeking, or touching/typing on the element itself.
  // (Clicks on Rust's own overlay never reach the video element.)
  for (const [type, reason] of [
    ['pause', 'pause'], ['play', 'play'], ['seeking', 'seek'],
    ['pointerdown', 'interaction'], ['keydown', 'interaction']
  ]) {
    const handler = () => cancelAutoplayCountdown(reason)
    video.addEventListener(type, handler)
    disposers.push(() => video.removeEventListener(type, handler))
  }
  // Bumped by every teardown, so a load still awaiting its setup or
  // Shaka's player.load can tell it was superseded by a newer
  // load/loadSabr/loadExternal, unload or destroy. Without it the
  // stale load's late rejection (Shaka aborts the interrupted load)
  // tore down the newer stream's SABR registration, and a slow
  // legacy sabrSetup resumed and loaded over the newer stream.
  let streamGeneration = 0
  const runStreamCleanup = cleanup => {
    try {
      if (typeof cleanup === 'function') cleanup()
      else cleanup?.cleanup?.()
    } catch { /* scheme already gone; the next load surfaces real errors */ }
  }
  const teardownCurrentStream = (reason = 'load') => {
    streamGeneration++
    cancelAutoplayCountdown(reason)
    const cleanup = sabrCleanup
    sabrCleanup = null
    sabrHandle = null
    externalSource = null
    runStreamCleanup(cleanup)
  }

  const api = {
    /** Load a DASH/HLS manifest (or a progressive file). startTime in seconds. */
    async load(url, startTime = null, mimeType = undefined) {
      requireNonEmptyString(url, 'url', 'player/invalid-argument')
      if (startTime != null &&
          (typeof startTime !== 'number' || !Number.isFinite(startTime))) {
        throw invalidArgument('startTime must be a finite number',
          'player/invalid-argument')
      }
      if (mimeType !== undefined) {
        requireNonEmptyString(mimeType, 'mimeType', 'player/invalid-argument')
      }
      assertAlive()
      teardownCurrentStream()
      const generation = streamGeneration
      try {
        const loaded = await player.load(url, startTime, mimeType)
        // Like loadExternal/loadSabr: a load superseded by a newer
        // load, unload or destroy must not report success for a
        // stream that is no longer (or never became) current, even
        // when Shaka resolves the interrupted load instead of
        // rejecting it LOAD_INTERRUPTED.
        if (generation !== streamGeneration) {
          throw bridgeFail('player/operation-failed',
            'Load superseded by a newer load, unload or destroy')
        }
        return loaded
      } catch (error) {
        if (error instanceof BridgeError) throw error
        throw bridgeFail('player/operation-failed', 'Shaka load failed', error)
      }
    },
    /**
     * Load external-platform media Rust resolved to one URL
     * (player.rs BridgeCommand::LoadExternal). `options` is
     * { kind, embed, mimeType, startTime }: kind 'embed' (or
     * embed: true, the shape Rust sends) is another player's page
     * and rejects player/external-unsupported for the host to
     * iframe; kind 'direct'/'manifest'/'media'/'hls'/'dash' loads
     * through Shaka with the resolved MIME type (caller's mimeType,
     * else the kind hint, else the URL extension), so DASH/HLS
     * manifests and progressive media files both play through the
     * one player. A bare kind string is accepted as shorthand.
     * Unsupported input rejects before teardown, leaving the
     * current stream playing; a supported load tears the SABR
     * registration down first, like load(), and a failed Shaka
     * load leaves no external source behind. Resolves to the plain
     * { kind: 'direct', mimeType } that was loaded; getState()
     * reports the same under `external` until the next
     * load/loadSabr/loadExternal, unload or destroy clears it.
     */
    async loadExternal(url, options = {}) {
      const { kind, embed, mimeType, startTime = null } =
        typeof options === 'string' ? { kind: options } : options ?? {}
      if (startTime != null &&
          (typeof startTime !== 'number' || !Number.isFinite(startTime) || startTime < 0)) {
        throw invalidArgument('startTime must be a finite number >= 0',
          'player/invalid-argument')
      }
      const source = resolveExternalSource(url, { kind, embed, mimeType })
      assertAlive()
      teardownCurrentStream()
      const generation = streamGeneration
      try {
        await player.load(url, startTime, source.mimeType)
      } catch (error) {
        if (error instanceof BridgeError) throw error
        throw bridgeFail('player/operation-failed', 'Shaka external load failed', error)
      }
      if (generation !== streamGeneration) {
        throw bridgeFail('player/operation-failed',
          'External load superseded by a newer load, unload or destroy')
      }
      externalSource = source
      return { ...source }
    },
    /**
     * Load a YouTube SABR stream. `manifest` is the plain JSON manifest
     * Rust built from getBasicInfo data ({ scheme, duration, formats,
     * captions, ... }, the shape SabrManifestParser parses); it crosses
     * to Shaka as a data: URI under SABR_MANIFEST_MIME_TYPE, exactly as
     * the app's createLocalSabrManifest does. `sabrData` is the plain
     * stream data for the scheme plugin ({ scheme, url, poToken,
     * ustreamerConfig, clientInfo }); functions such as mintPoToken
     * cannot cross from Rust, so the host injects its own. With
     * sabrData the bridge registers the manifest parser and the
     * segment scheme itself (setupSabr), forwarding to the
     * sabrUmpRequest / sabrSegmentRequest / parseSabrManifest /
     * sabrInitIndexRequest callbacks from createPlayer, overridable
     * per load here; without a parseSabrManifest the bridge parser
     * builds the VOD manifest itself (raw
     * init/index documents also ride in sabrData.initIndexDocuments
     * or sabrInitIndexDocuments); a legacy sabrSetup
     * still registers everything itself instead. The bridge config's
     * innertubeClientVersion (or a per-load one) is injected into
     * sabrData.clientInfo and forwarded segment requests. Without
     * sabrData the host must already have registered the parser and
     * scheme itself. When the page UMP fetch itself is rejected
     * (network or CORS) before any media segment arrived, or a
     * transport/HTTP segment failure lands after media was already
     * delivered, the player switches once to the direct/manifest
     * fallbackSource the caller already has (explicit option, else
     * one embedded in the manifest/sabrData; see
     * resolveSabrFallbackSource) and emits sabr:transport-fallback,
     * whether the failure lands during this load or on a segment
     * request after it resolved. A pre-media switch loads the
     * fallback at startTime; a mid-session switch loads it at the
     * video element's last currentTime, so playback resumes where
     * it died instead of restarting. The switch happens at most
     * once per loadSabr: the fallback is a plain direct/manifest
     * load with no SABR scheme behind it, so it cannot loop back.
     * With no fallback source the load rejects
     * player/sabr-transport-unavailable (and sabr:transport-failed
     * fires when it lands after the load resolved) instead of a
     * generic Shaka failure. Pre-media HTTP answers and host-hook
     * failures, aborts, and segment-less session answers (backoff,
     * SABR_ERROR, reload) never switch sources. Whether the SABR
     * session then plays is Shaka's and YouTube's answer, and no
     * test here proves real YouTube playback or that googlevideo
     * answers a cross-origin POST from the app origin.
     */
    async loadSabr(manifest, {
      startTime = null, sabrData = null, sabrSegmentRequest: loadSegmentRequest,
      sabrUmpRequest: loadUmpRequest,
      parseSabrManifest: loadParseManifest,
      sabrInitIndexRequest: loadInitIndexRequest,
      sabrInitIndexDocuments: loadInitIndexDocuments,
      onSabrEvent: loadOnSabrEvent,
      innertubeClientVersion: loadClientVersion,
      fallbackSource = null
    } = {}) {
      const bad = message => invalidArgument(message, 'player/invalid-argument')
      if (startTime != null &&
          (typeof startTime !== 'number' || !Number.isFinite(startTime))) {
        throw bad('startTime must be a finite number')
      }
      if (!manifest || typeof manifest !== 'object' || Array.isArray(manifest)) {
        throw bad('manifest must be an object')
      }
      requireNonEmptyString(manifest.scheme, 'manifest.scheme', 'player/invalid-argument')
      if (!Array.isArray(manifest.formats) || manifest.formats.length === 0) {
        throw bad('manifest.formats must be a non-empty array')
      }
      if (sabrData != null) {
        if (typeof sabrData !== 'object' || Array.isArray(sabrData)) {
          throw bad('sabrData must be an object')
        }
        requireNonEmptyString(sabrData.scheme, 'sabrData.scheme', 'player/invalid-argument')
        requireNonEmptyString(sabrData.url, 'sabrData.url', 'player/invalid-argument')
        if (sabrData.scheme !== manifest.scheme) {
          throw bad('sabrData.scheme must match manifest.scheme')
        }
      }
      requireFunction(loadSegmentRequest, 'sabrSegmentRequest', 'player/invalid-argument')
      requireFunction(loadUmpRequest, 'sabrUmpRequest', 'player/invalid-argument')
      requireFunction(loadParseManifest, 'parseSabrManifest', 'player/invalid-argument')
      requireFunction(loadInitIndexRequest, 'sabrInitIndexRequest',
        'player/invalid-argument')
      requireFunction(loadOnSabrEvent, 'onSabrEvent', 'player/invalid-argument')
      // Validated before teardown, like loadExternal: a malformed
      // explicit fallback must not kill the stream already playing.
      const fallback = resolveSabrFallbackSource(
        fallbackSource, manifest, sabrData)
      assertAlive()
      teardownCurrentStream()
      const generation = streamGeneration
      const superseded = () => generation !== streamGeneration
      const emitSabr = (type, detail) => {
        emit(type, detail)
        try { (loadOnSabrEvent ?? onSabrEvent)?.(type, detail) } catch { /* sink gone */ }
      }
      // Transport failure the scheme plugin gated and reports once:
      // a plain-web fetch rejection before any media segment, or a
      // transport/HTTP failure after media was delivered. It can
      // land while player.load below is still awaiting the manifest
      // parse, or on a segment request after that load already
      // resolved; both paths funnel into the one fallback switch,
      // and a superseded/destroyed stream never switches.
      let transportFailure = null
      let sabrLoadSettled = false
      let fallbackStarted = false
      const fallbackAfterTransportFailure = async () => {
        if (fallbackStarted || superseded() || destroyed) return undefined
        fallbackStarted = true
        const midSession = !!transportFailure?.mediaDelivered
        // Mid-session the playhead is the resume point; pre-media
        // currentTime can still hold the previous stream's
        // position, so only startTime is honest there.
        const resumeTime = midSession &&
          Number.isFinite(video.currentTime) && video.currentTime >= 0
          ? video.currentTime : startTime
        const detail = {
          scheme: manifest.scheme,
          reason: transportFailure?.error?.sabrTransportFailure ??
            'sabr-transport-failed-after-media',
          midSession,
          resumeTime
        }
        teardownCurrentStream()
        if (!fallback) {
          emitSabr('sabr:transport-failed', { ...detail, fallback: false })
          throw bridgeFail('player/sabr-transport-unavailable',
            'SABR UMP transport failed and no direct/manifest ' +
            'fallback source was supplied')
        }
        const fallbackGeneration = streamGeneration
        let loaded
        try {
          loaded = await player.load(fallback.url, resumeTime, fallback.mimeType)
        } catch (error) {
          emitSabr('sabr:transport-failed',
            { ...detail, fallback: true, fallbackFailed: true })
          throw bridgeFail('player/operation-failed',
            'SABR UMP transport failed and the direct/manifest ' +
            'fallback load failed', error)
        }
        if (fallbackGeneration !== streamGeneration) {
          throw bridgeFail('player/operation-failed',
            'SABR fallback load superseded by a newer load, unload or destroy')
        }
        emitSabr('sabr:transport-fallback',
          { ...detail, fallback: true, fallbackMimeType: fallback.mimeType })
        return loaded
      }
      const onTransportFailure = (error, { mediaDelivered = false } = {}) => {
        if (transportFailure || superseded() || destroyed) return
        transportFailure = { error, mediaDelivered }
        if (sabrLoadSettled) {
          // loadSabr already resolved; the switch (or its honest
          // failure event) is the outcome now, never an unhandled
          // rejection in the segment request that reported it.
          fallbackAfterTransportFailure().catch(() => {})
        }
      }
      if (sabrData != null) {
        const clientVersion = loadClientVersion ?? bridgeClientVersion
        let cleanup
        try {
          cleanup = sabrSetup
            ? await sabrSetup(withClientVersion(sabrData, clientVersion), {
              shaka, player, video,
              getManifest: () => player.getManifest?.() ?? null,
              initIndexRequest: loadInitIndexRequest ?? sabrInitIndexRequest ?? null,
              initIndexDocuments: loadInitIndexDocuments ??
                sabrInitIndexDocuments ?? sabrData.initIndexDocuments ?? null,
              // Resolved UMP hook for a legacy setup that registers
              // its own scheme plugin but still wants the host fetch.
              sabrUmpRequest: loadUmpRequest ?? sabrUmpRequest ??
                injectedSabrUmpRequest,
              onSabrEvent: (type, detail) => {
                emit(type, detail)
                ;(loadOnSabrEvent ?? onSabrEvent)?.(type, detail)
              }
            }) ?? null
            : setupSabr(shaka, sabrData, {
              segmentRequest: loadSegmentRequest ?? sabrSegmentRequest,
              umpRequest: loadUmpRequest ?? sabrUmpRequest,
              parseManifest: loadParseManifest ?? parseSabrManifest,
              sabrManifestParser,
              sabrSchemePlugin,
              initIndexRequest: loadInitIndexRequest ?? sabrInitIndexRequest,
              initIndexDocuments: loadInitIndexDocuments ?? sabrInitIndexDocuments,
              // Session/attestation events join the player event
              // stream Rust already reads; an explicit onSabrEvent
              // (per load, else createPlayer) hears them too.
              onSabrEvent: (type, detail) => {
                emit(type, detail)
                ;(loadOnSabrEvent ?? onSabrEvent)?.(type, detail)
              },
              manifestData: manifest,
              innertubeClientVersion: clientVersion,
              onTransportFailure
            })
        } catch (error) {
          if (error instanceof BridgeError) throw error
          throw bridgeFail('player/operation-failed', 'SABR setup failed', error)
        }
        if (superseded()) {
          // A newer load/unload/destroy owns the player now; undo
          // only this setup and never reach player.load.
          runStreamCleanup(cleanup)
          assertAlive()
          throw bridgeFail('player/operation-failed',
            'SABR load superseded by a newer load, unload or destroy')
        }
        sabrCleanup = cleanup
        sabrHandle = cleanup && typeof cleanup === 'object' ? cleanup : null
      }
      const uri = `data:${SABR_MANIFEST_MIME_TYPE},${encodeURIComponent(JSON.stringify(manifest))}`
      try {
        const loaded = await player.load(uri, startTime, SABR_MANIFEST_MIME_TYPE)
        sabrLoadSettled = true
        if (superseded()) {
          throw bridgeFail('player/operation-failed',
            'SABR load superseded by a newer load, unload or destroy')
        }
        // The transport failed during the load but Shaka still
        // resolved it (no segment will follow): switch now rather
        // than report a SABR load that cannot play.
        if (transportFailure) return await fallbackAfterTransportFailure()
        return loaded
      } catch (error) {
        sabrLoadSettled = true
        // Transport failure during the load: Shaka wraps the
        // segment failure in its own error, so the recorded
        // transport failure, not this error's shape, decides.
        if (!superseded() && transportFailure && !fallbackStarted) {
          return await fallbackAfterTransportFailure()
        }
        if (!superseded() && fallback && !fallbackStarted &&
            hasBridgeCode(error, 'player/sabr-unsupported')) {
          transportFailure = { error, mediaDelivered: false }
          return await fallbackAfterTransportFailure()
        }
        if (error instanceof BridgeError &&
            (error.code === 'player/sabr-transport-unavailable' ||
             fallbackStarted)) throw error
        // Only the current stream's failure tears its registration
        // down; a superseded load's late rejection must not
        // unregister the newer stream.
        if (!superseded()) teardownCurrentStream()
        if (error instanceof BridgeError) throw error
        throw bridgeFail('player/operation-failed', 'Shaka SABR load failed', error)
      }
    },
    /**
     * Swap SABR session inputs on the live stream (a PO token
     * minted after attestation-pending, a refreshed url or
     * ustreamerConfig) without reloading: the next segment POST,
     * including a backoff retry already waiting, carries them.
     * True when the current SABR setup accepted the patch, false
     * when no SABR stream is loaded or its setup has no update
     * path (legacy sabrSetup returning only a cleanup).
     */
    updateSabrData(patch) {
      assertAlive()
      if (!patch || typeof patch !== 'object' || Array.isArray(patch)) {
        throw invalidArgument('updateSabrData patch must be an object',
          'player/invalid-argument')
      }
      return sabrHandle?.updateSabrData?.(patch) ?? false
    },
    async unload() {
      assertAlive()
      teardownCurrentStream('unload')
      try {
        return await player.unload()
      } catch (error) {
        if (error instanceof BridgeError) throw error
        throw bridgeFail('player/operation-failed', 'Shaka unload failed', error)
      }
    },
    /** Idempotent: one teardown, shared by every caller. */
    destroy() {
      destroyPromise ??= (async () => {
        destroyed = true
        forget()
        teardownCurrentStream('destroy')
        if (attachedPlayer === api) attachedPlayer = null
        disposers.forEach(dispose => { try { dispose() } catch { /* keep tearing down */ } })
        try {
          await player.destroy()
        } catch (error) {
          throw bridgeFail('player/operation-failed', 'Shaka destroy failed', error)
        }
      })()
      return destroyPromise
    },

    /**
     * Starts (or replaces) the autoplay countdown. Options:
     * { durationMs } or { seconds }, optional videoId (plain data,
     * echoed in every event so Rust can match it), tickMs (default
     * 250, the player's own countdown cadence). Resolves to the
     * first tick's snapshot; completion is the autoplay:complete
     * event, never a promise, so a cancel cannot leave Rust
     * awaiting a timer that will not fire.
     */
    startAutoplayCountdown(options = {}) {
      assertAlive()
      const { videoId = null, tickMs = 250 } = options ?? {}
      const durationMs = options?.durationMs ??
        (options?.seconds != null ? options.seconds * 1000 : null)
      if (typeof durationMs !== 'number' || !Number.isFinite(durationMs) ||
          durationMs <= 0 || durationMs > 3_600_000) {
        throw invalidArgument(
          'autoplay countdown needs durationMs (or seconds) in (0, 3600000]',
          'player/invalid-argument')
      }
      if (typeof tickMs !== 'number' || !Number.isFinite(tickMs) ||
          tickMs <= 0 || tickMs > durationMs) {
        throw invalidArgument('tickMs must be in (0, durationMs]',
          'player/invalid-argument')
      }
      if (videoId != null && typeof videoId !== 'string') {
        throw invalidArgument('videoId must be a string',
          'player/invalid-argument')
      }
      cancelAutoplayCountdown('replaced')
      const countdown = {
        videoId, durationMs, endsAt: Date.now() + durationMs, timer: null
      }
      const tick = () => {
        if (autoplayCountdown !== countdown) return
        const view = autoplayView(countdown)
        if (view.remainingMs <= 0) {
          stopAutoplayCountdown()
          emit('autoplay:complete', view)
        } else {
          emit('autoplay:tick', view)
        }
      }
      countdown.timer = setInterval(tick, tickMs)
      // A countdown must not keep a Node host process alive on its own.
      countdown.timer?.unref?.()
      autoplayCountdown = countdown
      const view = autoplayView(countdown)
      emit('autoplay:tick', view)
      return view
    },
    /** Cancels the countdown, if any; true when one was running. */
    cancelAutoplayCountdown(reason = 'cancelled') {
      return cancelAutoplayCountdown(
        typeof reason === 'string' && reason ? reason : 'cancelled')
    },
    /** Current countdown snapshot, or null. Same shape as the events. */
    getAutoplayCountdown() {
      return autoplayCountdown ? autoplayView(autoplayCountdown) : null
    },

    play: () => {
      assertAlive(); cancelAutoplayCountdown('play'); return video.play()
    },
    pause: () => {
      assertAlive(); cancelAutoplayCountdown('pause'); return video.pause()
    },
    seek: seconds => {
      assertAlive()
      // Validate before cancelling the countdown: a malformed
      // SponsorBlock/Rust seek must not eat the autoplay queue or
      // write NaN into currentTime (the element throws raw there).
      if (typeof seconds !== 'number' || !Number.isFinite(seconds) ||
          seconds < 0) {
        throw invalidArgument('seek seconds must be a finite number >= 0',
          'player/invalid-argument')
      }
      cancelAutoplayCountdown('seek')
      let target = seconds
      try {
        const range = player.seekRange() ?? {}
        if (Number.isFinite(range.start) && Number.isFinite(range.end) &&
            range.end > range.start) {
          target = Math.min(range.end, Math.max(range.start, target))
        }
      } catch { /* no seek window reported; the raw target stands */ }
      video.currentTime = target
      return target
    },
    setVolume: volume => {
      assertAlive()
      if (typeof volume !== 'number' || !Number.isFinite(volume)) {
        throw invalidArgument('volume must be a finite number',
          'player/invalid-argument')
      }
      // Same clamp send() applies; the element throws raw outside 0..1.
      video.volume = Math.min(1, Math.max(0, volume))
    },
    setMuted: muted => {
      assertAlive()
      if (typeof muted !== 'boolean') {
        throw invalidArgument('muted must be a boolean', 'player/invalid-argument')
      }
      video.muted = muted
    },
    setPlaybackRate: rate => {
      assertAlive()
      if (typeof rate !== 'number' || !Number.isFinite(rate) || rate <= 0) {
        throw invalidArgument('playbackRate must be a finite number > 0',
          'player/invalid-argument')
      }
      video.playbackRate = rate
    },
    setLoop: loop => {
      assertAlive()
      if (typeof loop !== 'boolean') {
        throw invalidArgument('loop must be a boolean', 'player/invalid-argument')
      }
      video.loop = loop
    },
    retryStreaming: () => { assertAlive(); return player.retryStreaming() },
    goToLive: () => { assertAlive(); return player.goToLive() },
    // Audit vs FtShakaVideoPlayer.vue: these four were the Shaka
    // calls the original makes that the bridge did not expose.
    // getLoadMode decides native vs Shaka captions (SRC_EQUALS is
    // the progressive/external path); the enum value is reported by
    // name so Rust never hard-codes Shaka's numbering, null when
    // the build has no such call. getBufferedInfo feeds the stats
    // overlay; ranges are sanitized like bufferedView.
    getLoadMode() {
      if (typeof player.getLoadMode !== 'function') return null
      let mode
      try { mode = player.getLoadMode() } catch { return null }
      const names = shaka.Player?.LoadMode ?? {}
      return Object.keys(names).find(name => names[name] === mode) ?? mode ?? null
    },
    isEnded() {
      try {
        return typeof player.isEnded === 'function' ? !!player.isEnded() : null
      } catch { return null }
    },
    getBufferedInfo() {
      if (typeof player.getBufferedInfo !== 'function') return null
      let info
      try { info = player.getBufferedInfo() ?? {} } catch { return null }
      const ranges = list => (Array.isArray(list) ? list : []).map(range => ({
        start: Number.isFinite(range?.start) ? range.start : null,
        end: Number.isFinite(range?.end) ? range.end : null
      }))
      return {
        total: ranges(info.total), audio: ranges(info.audio),
        video: ranges(info.video), text: ranges(info.text)
      }
    },
    /** Storyboard thumbnails track (addThumbnailsTrack in the app). */
    async addThumbnailsTrack(url, mimeType = 'text/vtt') {
      requireNonEmptyString(url, 'url', 'player/invalid-argument')
      requireNonEmptyString(mimeType, 'mimeType', 'player/invalid-argument')
      assertAlive()
      if (typeof player.addThumbnailsTrack !== 'function') {
        throw bridgeFail('player/operation-failed',
          'This shaka build has no addThumbnailsTrack')
      }
      const generation = streamGeneration
      try {
        const track = await player.addThumbnailsTrack(url, mimeType)
        if (generation !== streamGeneration) {
          throw bridgeFail('player/operation-failed',
            'addThumbnailsTrack superseded by a newer load, unload or destroy')
        }
        return track
      } catch (error) {
        if (error instanceof BridgeError) throw error
        throw bridgeFail('player/operation-failed',
          'Shaka addThumbnailsTrack failed', error)
      }
    },

    /**
     * Snapshot of everything the renderer read off player + video
     * element. Plain JSON data like every bridge value: non-finite
     * numbers (live duration, unbounded seek range, pre-metadata
     * position) become null instead of Infinity/NaN, so a status
     * reader never has to special-case them.
     */
    getState() {
      const finiteOrNull = value => Number.isFinite(value) ? value : null
      const range = player.seekRange() ?? {}
      return {
        currentTime: finiteOrNull(video.currentTime),
        duration: finiteOrNull(video.duration),
        paused: video.paused,
        ended: video.ended,
        seeking: video.seeking,
        readyState: video.readyState,
        volume: video.volume,
        muted: video.muted,
        playbackRate: video.playbackRate,
        loop: video.loop,
        videoWidth: video.videoWidth,
        videoHeight: video.videoHeight,
        buffered: bufferedView(video),
        seekRange: { start: finiteOrNull(range.start), end: finiteOrNull(range.end) },
        isLive: player.isLive(),
        isDynamic: player.isDynamic(),
        isBuffering: player.isBuffering(),
        manifestType: player.getManifestType(),
        // { kind, mimeType } of the external source loadExternal
        // loaded, null for YouTube/SABR/plain loads and after
        // unload/destroy. No URL: external URLs are often signed.
        external: externalSource ? { ...externalSource } : null,
        autoplayCountdown: api.getAutoplayCountdown(),
        loadMode: api.getLoadMode(),
        isEnded: api.isEnded(),
        bufferedInfo: api.getBufferedInfo(),
        error: video.error ? errorView(video.error) : null
      }
    },

    getVariantTracks: () => player.getVariantTracks().map(variantView),
    /** Manual quality pick; also turns ABR off, as selectVariantTrack implies. */
    selectVariantTrack(id, clearBuffer = false) {
      assertAlive()
      const track = byId(player.getVariantTracks(), id)
      if (track) player.selectVariantTrack(track, clearBuffer)
      return !!track
    },
    setAutoQuality: enabled => {
      assertAlive(); return player.configure({ abr: { enabled } })
    },

    getAudioTracks: () => player.getAudioTracks().map(audioView),
    selectAudioTrack(id) {
      assertAlive()
      const track = byId(player.getAudioTracks(), id)
      if (track) player.selectAudioTrack(track)
      return !!track
    },

    getTextTracks: () => player.getTextTracks().map(textView),
    /** id null turns captions off. Unknown id is a no-op returning
     *  false; it must not fall through to selectTextTrack(null). */
    selectTextTrack(id) {
      assertAlive()
      if (id == null) {
        player.selectTextTrack(null)
        return true
      }
      const track = byId(player.getTextTracks(), id)
      if (track) player.selectTextTrack(track)
      return !!track
    },
    /** Adds an external caption track; resolves to its plain view.
     *  A load/unload/destroy landing while Shaka fetches the track
     *  supersedes it: the caption belongs to the old stream and
     *  must not report success against the new one. */
    async addTextTrack(url, language, kind = 'subtitles', mimeType = 'text/vtt', label = '') {
      requireNonEmptyString(url, 'url', 'player/invalid-argument')
      requireNonEmptyString(language, 'language', 'player/invalid-argument')
      requireNonEmptyString(kind, 'kind', 'player/invalid-argument')
      requireNonEmptyString(mimeType, 'mimeType', 'player/invalid-argument')
      if (typeof label !== 'string') {
        throw invalidArgument('label must be a string', 'player/invalid-argument')
      }
      assertAlive()
      const generation = streamGeneration
      try {
        const track = await player.addTextTrackAsync(
          url, language, kind, mimeType, null, label)
        if (generation !== streamGeneration) {
          throw bridgeFail('player/operation-failed',
            'addTextTrack superseded by a newer load, unload or destroy')
        }
        return textView(track)
      } catch (error) {
        if (error instanceof BridgeError) throw error
        throw bridgeFail('player/operation-failed', 'Shaka addTextTrack failed', error)
      }
    },
    /** Toggles picture-in-picture; false when unsupported. */
    async togglePictureInPicture() {
      assertAlive()
      const doc = video.ownerDocument ?? globalThis.document
      if (doc?.pictureInPictureElement) {
        await doc.exitPictureInPicture()
        return true
      }
      if (typeof video.requestPictureInPicture !== 'function') return false
      await video.requestPictureInPicture()
      return true
    },
    /** Toggles fullscreen on the video element; false when unsupported. */
    async toggleFullscreen() {
      assertAlive()
      const doc = video.ownerDocument ?? globalThis.document
      if (doc?.fullscreenElement) {
        await doc.exitFullscreen()
        return true
      }
      if (typeof video.requestFullscreen !== 'function') return false
      await video.requestFullscreen()
      return true
    },
    setSubtitleDelay: seconds => {
      assertAlive()
      if (typeof seconds !== 'number' || !Number.isFinite(seconds)) {
        throw invalidArgument('subtitleDelay must be a finite number',
          'player/invalid-argument')
      }
      return player.configure('textDisplayer.subtitleDelay', seconds)
    },

    /** Escape hatch for the configure() calls the renderer made (abr
     *  restrictions, streaming, textDisplayer). Config shape is Shaka's;
     *  the values are decided in Rust. */
    configure: (pathOrConfig, value) => {
      assertAlive(); return player.configure(pathOrConfig, value)
    },
    getConfiguration: () => player.getConfiguration(),
    getStats: () => player.getStats()
  }
  bridgePlayers.add(api)
  return api
}

// Accepts every shape a host can hand over: a module namespace
// ({ Innertube, Platform, UniversalCache }), a default export wrapping
// one, or the Innertube class alone. Returns null when none matches.
function normalizeLibrary(candidate) {
  if (!candidate || (typeof candidate !== 'object' && typeof candidate !== 'function')) return null
  const sources = [candidate, candidate.default]
    .filter(source => source && (typeof source === 'object' || typeof source === 'function'))
  let innertube = sources.find(source => typeof source.Innertube?.create === 'function')?.Innertube
  innertube ??= sources.find(source => typeof source.create === 'function')
  if (!innertube) return null
  const all = [...sources, innertube]
  const pickFrom = key => all.find(source => source[key] != null)?.[key]
  let poHook = null
  for (const key of ['poTokenHook', 'getPoToken', 'mintPoToken']) {
    const owner = all.find(source => typeof source[key] === 'function')
    if (owner) { poHook = { fn: owner[key], thisArg: owner }; break }
  }
  return {
    innertube,
    platform: pickFrom('Platform'),
    universalCache: pickFrom('UniversalCache'),
    poHook
  }
}

const normalizeOrInvalid = (candidate, what) => normalizeLibrary(candidate) ??
  (() => { throw bridgeFail('extractor/library-invalid', `${what} has no Innertube.create`) })()

// Resolution order: host `library`, then the `globalName` page global,
// then `youtubeiUrl` via dynamic import (falling back to the global a
// UMD build lands on), then the default `window.OpenTubeXYoutubei`.
async function resolveLibrary({ library, globalName, youtubeiUrl }) {
  if (library != null) return normalizeOrInvalid(library, 'options.library')
  if (globalName && globalThis[globalName] != null) {
    return normalizeOrInvalid(globalThis[globalName], `global ${globalName}`)
  }
  if (youtubeiUrl) {
    let mod, importError
    try {
      mod = await import(/* @vite-ignore */ youtubeiUrl)
    } catch (error) {
      importError = error
    }
    const imported = importError ? null : normalizeLibrary(mod)
    if (imported) return imported
    const fallback = (globalName ? globalThis[globalName] : undefined) ??
      globalThis.OpenTubeXYoutubei
    if (fallback != null) return normalizeOrInvalid(fallback, 'youtubei.js global')
    if (importError) {
      throw bridgeFail('extractor/library-missing',
        `Could not load youtubei.js from ${youtubeiUrl}`, importError)
    }
    if (mod && (Object.keys(mod).length || mod.default != null)) {
      throw bridgeFail('extractor/library-invalid',
        `Module at ${youtubeiUrl} has no Innertube.create`)
    }
    throw bridgeFail('extractor/library-missing',
      `Module at ${youtubeiUrl} exported nothing and set no global`)
  }
  if (globalThis.OpenTubeXYoutubei != null) {
    return normalizeOrInvalid(globalThis.OpenTubeXYoutubei, 'global OpenTubeXYoutubei')
  }
  throw bridgeFail('extractor/library-missing',
    'youtubei.js library not found: pass library, globalName or youtubeiUrl, ' +
    'or load it as window.OpenTubeXYoutubei')
}

// Plain format view for Rust: camelCase primitives plus the resolved
// URL (null when there is none); youtubei.js objects never cross.
const FORMAT_FIELDS = [
  ['itag', 'itag'], ['mime_type', 'mimeType'], ['bitrate', 'bitrate'],
  ['average_bitrate', 'averageBitrate'], ['width', 'width'],
  ['height', 'height'], ['quality_label', 'qualityLabel'],
  ['quality', 'quality'], ['fps', 'fps'],
  ['audio_quality', 'audioQuality'],
  ['audio_sample_rate', 'audioSampleRate'],
  ['audio_channels', 'audioChannels'],
  ['content_length', 'contentLength'],
  ['approx_duration_ms', 'approxDurationMs'],
  ['loudness_db', 'loudnessDb'], ['language', 'language'],
  // SABR manifest inputs (createLocalSabrManifest in the app): a SABR
  // format has no URL, so Rust needs these to build the manifest JSON.
  ['last_modified_ms', 'lastModifiedMs'], ['xtags', 'xtags'],
  ['is_drc', 'isDrc'], ['is_vb', 'isVoiceBoost'],
  ['is_original', 'isOriginal'], ['is_dubbed', 'isDubbed'],
  ['is_auto_dubbed', 'isAutoDubbed'], ['is_descriptive', 'isDescriptive'],
  ['is_secondary', 'isSecondary'],
  ['spatial_audio_type', 'spatialAudioType'],
  ['has_video', 'hasVideo'], ['has_audio', 'hasAudio'],
  ['has_text', 'hasText']
]

function formatView(format) {
  const view = {}
  for (const [from, to] of FORMAT_FIELDS) {
    if (format?.[from] !== undefined) view[to] = format[from]
  }
  for (const [from, to] of [['init_range', 'initRange'], ['index_range', 'indexRange']]) {
    const range = format?.[from]
    if (range && typeof range === 'object') {
      view[to] = { start: range.start, end: range.end }
    }
  }
  if (format?.audio_track?.display_name !== undefined) {
    view.label = format.audio_track.display_name
  }
  if (format?.color_info?.transfer_characteristics !== undefined) {
    view.colorTransferCharacteristics = format.color_info.transfer_characteristics
  }
  if (format?.color_info?.primaries !== undefined) {
    view.colorPrimaries = format.color_info.primaries
  }
  view.url = format?.url ?? null
  return view
}

/**
 * Creates an Innertube extractor. Mirrors the youtubei.js surface
 * helpers/api/local.js uses, but every method resolves to plain JSON:
 * responses are requested unparsed (parse: false) so all parsing of
 * Innertube payloads happens in Rust, not here.
 * @param {object} [options]
 * @param {object|Function} [options.library] host-loaded youtubei.js:
 *   namespace, default export, or the Innertube class alone
 * @param {string} [options.globalName] page global holding the library
 * @param {string} [options.youtubeiUrl] URL of the youtubei.js build the
 *   app ships, pulled in with dynamic import()
 * @param {boolean} [options.withPlayer] retrieve the player script so
 *   streaming URLs can be deciphered (slower; local.js createInnertube)
 * @param {string} [options.language] YouTube hl code
 * @param {string} [options.location] geolocation for content
 * @param {boolean} [options.safetyMode]
 * @param {string} [options.clientType] youtubei.js ClientType value
 * @param {boolean} [options.generateSessionLocally] default true, as local.js
 * @param {Function} [options.fetch] transport supplied by Rust; defaults to global fetch
 * @param {Function} [options.evalShim] Platform.shim.eval replacement
 *   (local.js installs its player-script evaluator); default is youtubei.js's own
 * @param {string} [options.poToken] session PO token (SessionOptions.po_token)
 * @param {Function} [options.poTokenHook] async (videoId, { context }) =>
 *   token; falls back to a poTokenHook/getPoToken/mintPoToken on the library
 */
export async function createExtractor(options = {}) {
  const {
    library, globalName, youtubeiUrl, withPlayer = false, language, location,
    safetyMode = false, clientType, generateSessionLocally = true,
    fetch: fetchFunc, evalShim, poToken, poTokenHook
  } = options ?? {}
  for (const [value, name] of [
    [globalName, 'globalName'], [youtubeiUrl, 'youtubeiUrl']
  ]) {
    if (value != null) requireNonEmptyString(value, name)
  }
  // Same token shape the mint entry points enforce (isPoToken,
  // below): a session token is copied into Innertube requests, so
  // an oversized or non-websafe one is refused, not forwarded.
  if (poToken != null && !isPoToken(poToken)) {
    throw invalidArgument('poToken must be a websafe PO token')
  }
  for (const [value, name] of [
    [fetchFunc, 'fetch'], [evalShim, 'evalShim'], [poTokenHook, 'poTokenHook']
  ]) {
    if (value != null && typeof value !== 'function') {
      throw invalidArgument(`${name} must be a function`)
    }
  }

  const resolved = await resolveLibrary({ library, globalName, youtubeiUrl })
  if (evalShim) {
    if (!resolved.platform?.shim || typeof resolved.platform.shim !== 'object') {
      throw bridgeFail('extractor/library-invalid',
        'evalShim needs a library exposing Platform.shim')
    }
    resolved.platform.shim.eval = evalShim
  }
  const poHook = poTokenHook ? { fn: poTokenHook, thisArg: undefined } : resolved.poHook

  let innertube
  try {
    innertube = await resolved.innertube.create({
      // local.js disables the session cache to avoid linking sessions
      enable_session_cache: false,
      retrieve_innertube_config: !generateSessionLocally,
      retrieve_player: !!withPlayer,
      lang: language,
      location,
      enable_safety_mode: !!safetyMode,
      client_type: clientType,
      fetch: fetchFunc,
      cache: withPlayer && typeof resolved.universalCache === 'function'
        ? new resolved.universalCache(false)
        : undefined,
      generate_session_locally: !!generateSessionLocally,
      po_token: poToken
    })
  } catch (error) {
    throw bridgeFail('extractor/init-failed', 'Innertube.create failed', error)
  }
  const session = innertube?.session
  if (!session) {
    throw bridgeFail('extractor/init-failed', 'Innertube.create returned no session')
  }

  const runPoHook = async videoId => {
    if (!poHook) return null
    let token
    try {
      token = await poHook.fn.call(poHook.thisArg, videoId, { context: session.context })
    } catch (error) {
      throw bridgeFail('extractor/po-token-failed', 'PO token hook failed', error)
    }
    if (token == null) return null
    // Same rule as a custom re-mint: an oversized or non-websafe
    // hook answer is not a token to hand the host or Innertube,
    // which copies it into requests. It never rides the error.
    if (!isPoToken(token)) {
      throw bridgeFail('extractor/po-token-failed',
        'PO token hook returned no usable token')
    }
    return token
  }

  /** Raw Innertube call: execute('/player', { videoId, client, ... }). */
  const execute = async (endpoint, payload = {}) => {
    requireNonEmptyString(endpoint, 'endpoint')
    try {
      return (await session.actions.execute(endpoint, { ...payload, parse: false }))?.data
    } catch (error) {
      throw bridgeFail('extractor/request-failed', `Innertube execute ${endpoint} failed`, error)
    }
  }

  /** Decipher a streaming/manifest URL with the retrieved player script. */
  const decipher = async url => {
    requireNonEmptyString(url, 'url')
    if (typeof session.player?.decipher !== 'function') {
      throw bridgeFail('extractor/no-player',
        'No player script retrieved; create the extractor with withPlayer: true')
    }
    try {
      return await session.player.decipher(url)
    } catch (error) {
      throw bridgeFail('extractor/request-failed', 'Could not decipher URL', error)
    }
  }

  const pageCall = async (name, argName, arg, call) => {
    requireNonEmptyString(arg, argName)
    let result
    try {
      result = await call()
    } catch (error) {
      throw bridgeFail('extractor/request-failed', `${name} failed`, error)
    }
    if (result == null) {
      throw bridgeFail('extractor/request-failed', `${name} returned nothing`)
    }
    return result.page ?? null
  }
  const plainCall = async (name, argName, arg, call) => {
    requireNonEmptyString(arg, argName)
    try {
      return await call()
    } catch (error) {
      throw bridgeFail('extractor/request-failed', `${name} failed`, error)
    }
  }

  return {
    execute,
    decipher,
    /** True when a PO token hook (option or library) is available. */
    hasPoTokenHook: !!poHook,
    /** Mint a PO token for videoId via the hook; null when there is none. */
    async getPoToken(videoId) {
      requireNonEmptyString(videoId, 'videoId')
      return runPoHook(videoId)
    },
    /** Session context (client version, visitorData, ...) for PO-token minting. */
    getContext: () => session.context,
    getSignatureTimestamp: () => session.player?.signature_timestamp,

    /**
     * local.js getBasicInfo path: playability, captions and streaming
     * data, with manifest/format URLs deciphered when withPlayer is set.
     * An explicit poToken wins over the hook; skipPoTokenHook disables it.
     */
    async getBasicInfo(videoId, { client, poToken: explicitPoToken, skipPoTokenHook = false } = {}) {
      requireNonEmptyString(videoId, 'videoId')
      if (explicitPoToken != null && !isPoToken(explicitPoToken)) {
        throw invalidArgument('poToken must be a websafe PO token')
      }
      let token = explicitPoToken
      if (token == null && !skipPoTokenHook) token = await runPoHook(videoId)
      let info
      try {
        info = await innertube.getBasicInfo(videoId, { client, po_token: token ?? undefined })
      } catch (error) {
        if (error instanceof BridgeError) throw error
        throw bridgeFail('extractor/request-failed', `getBasicInfo ${videoId} failed`, error)
      }
      const streaming = info?.streaming_data ?? null
      if (withPlayer && streaming) {
        try {
          const formats = [...(streaming.formats ?? []), ...(streaming.adaptive_formats ?? [])]
          for (const format of formats) {
            if (!format.url && format.signature_cipher &&
                typeof format.decipher === 'function') {
              if (!session.player) {
                throw bridgeFail('extractor/no-player',
                  'No player script retrieved; create the extractor with withPlayer: true')
              }
              format.url = await format.decipher(session.player)
            }
          }
          for (const key of ['dash_manifest_url', 'hls_manifest_url', 'server_abr_streaming_url']) {
            if (streaming[key]) streaming[key] = await decipher(streaming[key])
          }
        } catch (error) {
          if (error instanceof BridgeError) throw error
          throw bridgeFail('extractor/request-failed',
            'Could not decipher streaming URLs', error)
        }
      }
      return {
        playabilityStatus: info?.playability_status ?? null,
        basicInfo: info?.basic_info ?? null,
        captions: info?.captions ?? null,
        dashManifestUrl: streaming?.dash_manifest_url ?? null,
        hlsManifestUrl: streaming?.hls_manifest_url ?? null,
        // SABR session inputs for loadSabr: the deciphered server-ABR
        // URL (Rust appends cpn as a query parameter, as the app does),
        // the cpn itself, and the ustreamer config the SABR request
        // carries. All null when YouTube did not offer a SABR session.
        serverAbrStreamingUrl: streaming?.server_abr_streaming_url ?? null,
        cpn: info?.cpn ?? null,
        ustreamerConfig: info?.player_config?.media_common_config
          ?.media_ustreamer_request_config
          ?.video_playback_ustreamer_config ?? null,
        formats: (streaming?.formats ?? []).map(formatView),
        adaptiveFormats: (streaming?.adaptive_formats ?? []).map(formatView),
        streamingData: streaming
      }
    },

    // The remaining local.js entry points. youtubei.js parses them into
    // node trees; the bridge returns only the raw page payload underneath
    // so the parsing that matters happens in Rust.
    search: (query, options) => pageCall('search', 'query', query,
      () => innertube.search(query, options)),
    getChannel: channelId => pageCall('getChannel', 'channelId', channelId,
      () => innertube.getChannel(channelId)),
    getPlaylist: playlistId => pageCall('getPlaylist', 'playlistId', playlistId,
      () => innertube.getPlaylist(playlistId)),
    getComments: (videoId, sortBy) => pageCall('getComments', 'videoId', videoId,
      () => innertube.getComments(videoId, sortBy)),
    getHashtag: hashtag => pageCall('getHashtag', 'hashtag', hashtag,
      () => innertube.getHashtag(hashtag)),
    getPost: postId => pageCall('getPost', 'postId', postId,
      () => innertube.getPost(postId)),
    resolveURL: async url => {
      requireNonEmptyString(url, 'url')
      return execute('/navigation/resolve_url', { url })
    },
    getSearchSuggestions: query => plainCall('getSearchSuggestions', 'query', query,
      () => innertube.getSearchSuggestions(query)),
    translate: async (text, targetLanguage) => {
      requireNonEmptyString(targetLanguage, 'targetLanguage')
      return plainCall('translate', 'text', text,
        () => innertube.interact.translate(text, targetLanguage))
    }
  }
}

// PO token / BotGuard. Port of src/botGuardScript.js; the attestation
// minter is kept in module state so later tokens mint without a new
// BotGuard run, mirroring src/main/poTokenGenerator.js. The host MUST run
// this in an isolated webview/session with no user data, exactly as the
// Electron main process did; this module cannot isolate itself.
let poMinter = null
let poValidForSecs = 0
// When the kept attestation expires (epoch ms, counted from the
// start of the BotGuard run, as the shell host counts it). The
// shell enforces its own expiry, but on the plain web this module
// is the only keeper: without the instant, mintFromAttestation
// would reuse an attestation long past the lifetime GenerateIT
// granted, and a non-positive lifetime would be kept forever.
let poExpiresAtMs = 0
// Mint/discard generations: a discard (proxy/IP change) during an
// in-flight mint must not be undone by that mint storing its
// minter afterwards, and of two overlapping mints only the later
// one may store, so an older attestation cannot overwrite a newer.
let poMintSeq = 0
let poDiscardSeq = 0

const PO_REQUEST_TIMEOUT_MS = 10_000
const PO_RUN_BUDGET_MS = 25_000
// Longest attestation lifetime trusted from GenerateIT, matching
// the shell host's cap: a bogus lifetime must not keep one
// attestation alive effectively forever, and the re-mint delay
// derived from it must stay inside setTimeout's 32-bit range
// (a larger delay is reset to 1ms, which would spin the timer).
const PO_MAX_VALID_FOR_SECS = 86_400
// The interpreter answer is evaluated; cap it before eval. Real
// BotGuard interpreters are far below this.
const PO_MAX_INTERPRETER_CHARS = 4 * 1024 * 1024
// Mint input/output budgets, mirroring the shell/net caps: the
// content binding is a video id of the shape YouTube uses, the
// challenge program fits the whole-attestation budget, and a
// minted token is websafe base64 within the shell's token cap.
// Anything else is a broken or hostile answer, not a token to
// hand the host (which would copy it into every segment request).
const PO_MAX_PROGRAM_CHARS = 1024 * 1024
// Carried mint inputs, mirroring the net producer's serialized
// caps (MAX_CONTEXT_BYTES / MAX_YT_CONFIG_BYTES /
// MAX_ATTESTATION_BYTES in attestation.rs): on the plain web
// this bridge is the only mint entry, so without them a broken
// or hostile watch document could make the /att/get POST body
// (context verbatim), window.yt, or a sibling attestation field
// arbitrarily large even though program/T are capped above.
const PO_MAX_CONTEXT_CHARS = 256 * 1024
const PO_MAX_YT_CONFIG_CHARS = 1024 * 1024
const PO_MAX_ATTESTATION_CHARS = 1024 * 1024
const PO_MAX_INTEGRITY_TOKEN_CHARS = 64 * 1024
const PO_MAX_TOKEN_CHARS = 16 * 1024
// Response-body budgets, enforced while reading (see poRequest),
// not after an unbounded json()/text() has already taken the
// whole answer into memory: att/get matches the net producer's
// cap, and GenerateIT only carries the integrity token above
// plus two numbers, so half a mebibyte is generous headroom.
const PO_MAX_ATT_GET_BYTES = 1024 * 1024
const PO_MAX_GENERATE_IT_BYTES = 512 * 1024
// BotGuard returns a longer token when it does not trust the
// attestation: YouTube serves such a session about a minute of
// media, then withholds the rest pending attestation (SABR status
// 2). The Electron host (src/main/attestedPoToken.js) retries the
// BotGuard run up to 3 attempts and never keeps that minter;
// another run usually returns an attested (short) token.
const PO_MAX_ATTESTED_TOKEN_CHARS = 120
const PO_MAX_ATTEST_ATTEMPTS = 3

function requirePoVideoId(videoId) {
  if (typeof videoId !== 'string' || videoId.length > 64 ||
      !/^[A-Za-z0-9_-]+$/.test(videoId)) {
    throw invalidArgument(
      'videoId must be 1-64 characters of [A-Za-z0-9_-]',
      'po-token/invalid-argument')
  }
}

const isPoToken = token => typeof token === 'string' &&
  token.length <= PO_MAX_TOKEN_CHARS &&
  /^[A-Za-z0-9_-]+={0,2}$/.test(token)

// A plain object, as the Rust mint request's is_object checks
// judge it: an array is typeof 'object' but carries none of the
// fields the mint reads.
const isPoObject = value => value !== null &&
  typeof value === 'object' && !Array.isArray(value)

// Whether a carried mint input serializes within its cap. A
// circular or BigInt-bearing value is not JSON the watch page
// could have issued, so it fails here by field name instead of
// throwing raw out of the /att/get body stringify later; the
// value itself never rides the error.
function poWithinSerializedCap(value, cap) {
  try {
    return JSON.stringify(value).length <= cap
  } catch {
    return false
  }
}

// Parse a mint answer without letting the parser's error ride
// back: V8's JSON.parse message quotes an excerpt of the body,
// and these bodies carry challenge data and the integrity token.
function poParseJson(text) {
  try {
    return JSON.parse(text)
  } catch {
    throw new Error('BotGuard response is not valid JSON')
  }
}

// One mint request, answered as { ok, status, text } with the
// body capped at maxBytes while it is read: a hostile or broken
// endpoint must not
// stream an unbounded answer into the mint window inside the
// request timeout, only for a length check to refuse it after
// the fact. An error answer's body is never read at all; the
// caller reports the status only.
async function poRequest(deadline, url, init, maxBytes) {
  if (Date.now() >= deadline) {
    throw new Error(`BotGuard request to ${new URL(url).host} timed out`)
  }
  const controller = new AbortController()
  let timer
  const timeout = new Promise((_resolve, reject) => {
    timer = setTimeout(() => {
      controller.abort()
      reject(new Error(`BotGuard request to ${new URL(url).host} timed out`))
    }, Math.max(0, Math.min(PO_REQUEST_TIMEOUT_MS, deadline - Date.now())))
  })
  const read = async response => {
    if (!response.ok) {
      try { await response.body?.cancel() } catch { /* already gone */ }
      return { ok: false, status: response.status, text: '' }
    }
    const declared = Number(response.headers?.get?.('content-length'))
    const reader = response.body?.getReader?.()
    if (!reader) {
      // No stream to cap (older WebView, test doubles): the
      // answer is already whole, so the cap can only refuse it.
      let text
      if (typeof response.text === 'function') {
        text = await response.text()
      } else {
        // Same excerpt rule as poParseJson: a json() SyntaxError
        // quotes the body it failed on.
        try {
          text = JSON.stringify(await response.json())
        } catch {
          throw new Error('BotGuard response is not valid JSON')
        }
      }
      if (new TextEncoder().encode(text).length > maxBytes) {
        throw new Error('BotGuard response exceeds the size limit')
      }
      return { ok: true, status: response.status, text }
    }
    if (declared > maxBytes) {
      try { await reader.cancel() } catch { /* already gone */ }
      throw new Error('BotGuard response exceeds the size limit')
    }
    const chunks = []
    let total = 0
    for (;;) {
      const { done, value } = await reader.read()
      if (done) break
      total += value.length
      if (total > maxBytes) {
        try { await reader.cancel() } catch { /* already gone */ }
        controller.abort()
        throw new Error('BotGuard response exceeds the size limit')
      }
      chunks.push(value)
    }
    const bytes = new Uint8Array(total)
    let offset = 0
    for (const chunk of chunks) {
      bytes.set(chunk, offset)
      offset += chunk.length
    }
    return {
      ok: true, status: response.status,
      text: new TextDecoder().decode(bytes)
    }
  }
  try {
    // Anonymous and redirect-free, whatever the caller passed: a
    // followed 307/308 would re-send the att/get eacrToken (or the
    // GenerateIT body) to an unchecked Location, a followed
    // interpreter redirect would swap the host whose answer is
    // evaluated below, and no mint request may carry cookies. The
    // net crate's attestation producer holds the same line.
    return await Promise.race([fetch(url, {
      ...init, credentials: 'omit', redirect: 'error', signal: controller.signal
    }).then(read), timeout])
  } finally {
    clearTimeout(timer)
  }
}

// The vendored bgutils-js asset for one module, and only that asset:
// the shell's app-local spellings, the plain-web dist's relative or
// root-relative `bgutils/<key>.js`, or a local `file:` copy of that
// layout (Node harness/tests). Anything else would run remote or
// inline code at mint time (the old esm.sh CDN pin, data:, blob:),
// so it is refused; a swapped module is refused by the key check.
function isLocalBgutilsUrl(key, url) {
  const asset = `bgutils/${key}.js`
  if ([asset, `./${asset}`, `/${asset}`,
    `tauri://localhost/${asset}`, `asset://localhost/${asset}`,
    `http://tauri.localhost/${asset}`].includes(url)) return true
  try {
    const parsed = new URL(url)
    // A file: host is a remote share, not a local copy; the parser
    // normalizes the one local spelling, file://localhost, to an
    // empty host. Segments are decoded one by one, never as a whole
    // pathname: an encoded separator or NUL (%2f, %5c, %00) inside a
    // segment must not fabricate the asset suffix the loader would
    // not see, so the last two segments must be exactly the asset's
    // and no segment may decode to a separator or control character.
    if (parsed.protocol !== 'file:' || parsed.host ||
        parsed.search || parsed.hash) return false
    const segments = parsed.pathname.split('/')
      .map(segment => decodeURIComponent(segment))
    return segments[segments.length - 2] === 'bgutils' &&
      segments[segments.length - 1] === `${key}.js` &&
      segments.every(segment => !/[/\\\u0000-\u001f\u007f]/.test(segment))
  } catch {
    return false
  }
}

// Same app-local rule for the one library URL that crosses the
// JSON command channel (send mountExternal): a command must never
// name remote or inline code for the page to import. The direct
// JS API stays host-trusted; only the JSON boundary is pinned.
function isLocalShakaUrl(url) {
  if (['shaka-player.js', './shaka-player.js', '/shaka-player.js',
    'tauri://localhost/shaka-player.js',
    'asset://localhost/shaka-player.js',
    'http://tauri.localhost/shaka-player.js'].includes(url)) return true
  try {
    const parsed = new URL(url)
    if (parsed.protocol !== 'file:' || parsed.host ||
        parsed.search || parsed.hash) return false
    const segments = parsed.pathname.split('/')
      .map(segment => decodeURIComponent(segment))
    return segments[segments.length - 1] === 'shaka-player.js' &&
      segments.every(segment => !/[/\\\u0000-\u001f\u007f]/.test(segment))
  } catch {
    return false
  }
}

/**
 * Runs BotGuard and mints a content-bound PO token for videoId.
 * @param {object} options
 * @param {{botguard: string, utils: string, webpo: string}} [options.bgutilsUrls]
 *   App-local URLs of the vendored bgutils-js subpath builds the app
 *   ships as `bgutils/<key>.js` (see isLocalBgutilsUrl); a key the
 *   caller omits falls back to the host shell's injected
 *   window.OpenTubeXHost.bgutilsUrls (the webview/renderer injection
 *   point, like sabrUmpRequest), an explicit key always wins. A
 *   remote or inline URL (https://esm.sh/..., data:, blob:) is
 *   refused before any import, so minting never loads remote code.
 * @param {string} options.videoId
 * @param {object} options.context Innertube session context (extractor.getContext())
 * @param {object} options.initialAttestationData attestation data from the watch page
 * @param {object} options.ytConfig watch page yt config (BotGuard reads EVENT_ID)
 * @returns {Promise<string>} the PO token; later tokens via mintFromAttestation()
 */
async function mintPoTokenInner(options = {}, deadline) {
  const { videoId, context, initialAttestationData, ytConfig } = options ?? {}
  const poInvalid = message => invalidArgument(message, 'po-token/invalid-argument')
  requirePoVideoId(videoId)
  const hostBgutilsUrls = openTubeXHost()?.bgutilsUrls
  const bgutilsUrls = {}
  for (const key of ['botguard', 'utils', 'webpo']) {
    const url = options?.bgutilsUrls?.[key] ?? hostBgutilsUrls?.[key]
    requireNonEmptyString(url, `bgutilsUrls.${key}`, 'po-token/invalid-argument')
    bgutilsUrls[key] = url.trim()
    if (!isLocalBgutilsUrl(key, bgutilsUrls[key])) {
      throw poInvalid(
        `bgutilsUrls.${key} must be the app-local bgutils/${key}.js asset`)
    }
  }
  if (!isPoObject(context)) throw poInvalid('context must be an object')
  if (!isPoObject(initialAttestationData?.R)) {
    throw poInvalid('initialAttestationData.R must be an object')
  }
  if (!isPoObject(ytConfig)) throw poInvalid('ytConfig must be an object')
  for (const [name, value, cap] of [
    ['context', context, PO_MAX_CONTEXT_CHARS],
    ['initialAttestationData', initialAttestationData,
      PO_MAX_ATTESTATION_CHARS],
    ['ytConfig', ytConfig, PO_MAX_YT_CONFIG_CHARS]
  ]) {
    if (!poWithinSerializedCap(value, cap)) {
      throw poInvalid(`${name} exceeds the size limit`)
    }
  }
  if (typeof window === 'undefined') {
    throw bridgeFail('po-token/mint-failed',
      'PO-token minting needs a window in an isolated webview/session')
  }
  const mintSeq = ++poMintSeq
  const discardSeq = poDiscardSeq
  const mintStartedAtMs = Date.now()
  let botguardMod, utilsMod, webpoMod
  try {
    [botguardMod, utilsMod, webpoMod] = await Promise.all([
      import(/* @vite-ignore */ bgutilsUrls.botguard),
      import(/* @vite-ignore */ bgutilsUrls.utils),
      import(/* @vite-ignore */ bgutilsUrls.webpo)
    ])
  } catch (error) {
    throw bridgeFail('po-token/library-missing', 'Could not load bgutils-js', error)
  }
  const { BotGuardClient } = botguardMod ?? {}
  const { buildURL, GOOG_API_KEY } = utilsMod ?? {}
  const { WebPoMinter } = webpoMod ?? {}
  // GOOG_API_KEY is judged as the header value it becomes on the
  // GenerateIT request, like the att/get header values below: a
  // Headers constructor quotes an invalid value in its TypeError,
  // and bridgeFail appends that message, so a corrupt or swapped
  // utils module would otherwise ride the key back in the error.
  if (typeof BotGuardClient?.create !== 'function' || typeof buildURL !== 'function' ||
      typeof GOOG_API_KEY !== 'string' || GOOG_API_KEY.length > 256 ||
      !/^[!-~]+$/.test(GOOG_API_KEY) ||
      typeof WebPoMinter?.create !== 'function') {
    throw bridgeFail('po-token/library-invalid',
      'bgutils-js modules are missing BotGuardClient, buildURL/GOOG_API_KEY or WebPoMinter')
  }
  const requestKey = 'O43z0dpjhgX20SCx4KAo'

  let challengeData = initialAttestationData.R
  if (!challengeData.bgChallenge) throw bridgeFail('po-token/challenge-failed', 'Failed to get BotGuard challenge')
  let interpreterUrl = challengeData.bgChallenge.interpreterUrl?.privateDoNotAccessOrElseTrustedResourceUrlWrappedValue

  if (!interpreterUrl) {
    if (!isPoObject(context.client)) {
      throw poInvalid('context.client must be an object to fetch a BotGuard challenge')
    }
    // Judged here, as the net producer judges them, before any
    // request: without the eacrToken the POST cannot succeed, and
    // a missing or line-broken header value would otherwise go
    // out as the literal "undefined" or fail opaquely in fetch.
    // The visitor id is optional in the source, so an unusable
    // one is omitted rather than sent or fatal.
    const headerSafe = value => typeof value === 'string' &&
      /^[!-~]+$/.test(value)
    if (typeof initialAttestationData.T !== 'string' ||
        !initialAttestationData.T ||
        initialAttestationData.T.length > PO_MAX_TOKEN_CHARS) {
      throw poInvalid('initialAttestationData.T is missing, so /att/get cannot be asked')
    }
    if (!headerSafe(context.client.clientVersion) ||
        context.client.clientVersion.length > 256) {
      throw poInvalid('context.client.clientVersion is missing')
    }
    const visitorData = headerSafe(context.client.visitorData) &&
      context.client.visitorData.length <= PO_MAX_TOKEN_CHARS
      ? context.client.visitorData
      : null
    try {
      const answer = await poRequest(deadline,
        'https://www.youtube.com/youtubei/v1/att/get?prettyPrint=false&alt=json',
        {
          method: 'POST',
          headers: {
            Accept: '*/*',
            'Content-Type': 'application/json',
            ...(visitorData ? { 'X-Goog-Visitor-Id': visitorData } : {}),
            'X-Youtube-Client-Version': context.client.clientVersion,
            'X-Youtube-Client-Name': '1'
          },
          body: JSON.stringify({ engagementType: 'ENGAGEMENT_TYPE_UNBOUND', eacrToken: initialAttestationData.T, context })
        }, PO_MAX_ATT_GET_BYTES)
      // Status only: the URL and body can echo session tokens and
      // must never ride an error back to the host or a log.
      if (!answer.ok) throw new Error(`att/get failed with status ${answer.status}`)
      challengeData = poParseJson(answer.text)
    } catch (error) {
      throw bridgeFail('po-token/challenge-failed', 'Failed to get BotGuard challenge', error)
    }
    interpreterUrl = challengeData?.bgChallenge?.interpreterUrl?.privateDoNotAccessOrElseTrustedResourceUrlWrappedValue
    if (!interpreterUrl) throw bridgeFail('po-token/challenge-failed', 'Failed to get BotGuard challenge')
  }
  if (typeof interpreterUrl !== 'string') {
    throw bridgeFail('po-token/challenge-failed', 'BotGuard interpreter URL is not a string')
  }
  if (interpreterUrl.startsWith('//')) interpreterUrl = `https:${interpreterUrl}`
  // The interpreter answer is evaluated below, so its URL gets
  // the shell host's pin even when the challenge came straight
  // from a watch document or from the /att/get answer above
  // (which never passes the shell's validate_challenge): https
  // only, a YouTube/Google host on a dot boundary, no
  // credentials, non-default port, whitespace, or backslash a
  // URL parser might read differently. User-content domains
  // (googleusercontent.com) are deliberately absent, as in the
  // shell, and so is googleapis.com: its storage/Firebase hosts
  // serve raw user-uploaded files with no redirect, so a
  // challenge naming one would run uploaded code, not Google's
  // interpreter. The URL itself never rides the error.
  let parsedInterpreter
  try {
    parsedInterpreter = new URL(interpreterUrl)
  } catch {
    parsedInterpreter = null
  }
  const interpreterHost = parsedInterpreter?.hostname ?? ''
  if (!parsedInterpreter || parsedInterpreter.protocol !== 'https:' ||
      !['youtube.com', 'youtube-nocookie.com', 'google.com',
        'gstatic.com']
        .some(domain => interpreterHost === domain ||
          interpreterHost.endsWith(`.${domain}`)) ||
      parsedInterpreter.port || parsedInterpreter.username ||
      parsedInterpreter.password || interpreterUrl.length > 8192 ||
      /[\s\\]/.test(interpreterUrl)) {
    throw bridgeFail('po-token/challenge-failed',
      'BotGuard interpreter URL is not a YouTube https URL')
  }
  if (typeof challengeData.bgChallenge.program !== 'string' ||
      !challengeData.bgChallenge.program ||
      challengeData.bgChallenge.program.length > PO_MAX_PROGRAM_CHARS ||
      typeof challengeData.bgChallenge.globalName !== 'string' ||
      !challengeData.bgChallenge.globalName ||
      challengeData.bgChallenge.globalName.length > 256 ||
      !/^[!-~]+$/.test(challengeData.bgChallenge.globalName)) {
    throw bridgeFail('po-token/challenge-failed',
      'BotGuard challenge has no usable program/globalName')
  }

  let interpreterJavascript
  try {
    const answer = await poRequest(
      deadline, interpreterUrl, {}, PO_MAX_INTERPRETER_CHARS)
    // An error page is not interpreter code; evaluating it
    // would only fail later and less honestly.
    if (!answer.ok) {
      throw new Error(`interpreter failed with status ${answer.status}`)
    }
    interpreterJavascript = answer.text
  } catch (error) {
    throw bridgeFail('po-token/challenge-failed', 'Could not load BotGuard interpreter', error)
  }
  if (!interpreterJavascript ||
      interpreterJavascript.length > PO_MAX_INTERPRETER_CHARS) {
    throw bridgeFail('po-token/challenge-failed', 'Could not load BotGuard interpreter')
  }
  window.yt = { config_: ytConfig }
  // eslint-disable-next-line no-new-func
  new Function(interpreterJavascript)()

  const botGuard = await BotGuardClient.create({
    program: challengeData.bgChallenge.program,
    globalName: challengeData.bgChallenge.globalName,
    // In a browser window is the global the interpreter ran on; in a
    // jsdom harness window is a separate object and the interpreter
    // landed on globalThis. Use whichever actually holds the VM.
    globalObject: window[challengeData.bgChallenge.globalName] ? window : globalThis
  })
  const webPoSignalOutput = []
  // The snapshot shares the run budget instead of adding its own
  // 10s past it: three attested attempts under one deadline must
  // still settle inside the shell host's 30s poll.
  const botGuardResponse = await botGuard.snapshot({ webPoSignalOutput },
    Math.max(1, Math.min(10_000, deadline - Date.now())))

  const answer = await poRequest(deadline, buildURL('GenerateIT', true), {
    method: 'POST',
    credentials: 'omit',
    headers: {
      'content-type': 'application/json+protobuf',
      'x-goog-api-key': GOOG_API_KEY,
      'x-user-agent': 'grpc-web-javascript/0.1'
    },
    body: JSON.stringify([requestKey, botGuardResponse])
  }, PO_MAX_GENERATE_IT_BYTES)
  if (!answer.ok) throw new Error(`GenerateIT failed with status ${answer.status}`)
  const response = poParseJson(answer.text)
  if (typeof response?.[0] !== 'string' || !response[0] ||
      response[0].length > PO_MAX_INTEGRITY_TOKEN_CHARS) {
    throw bridgeFail('po-token/mint-failed', 'Could not get integrity token')
  }

  const minter = await WebPoMinter.create({ integrityToken: response[0] }, webPoSignalOutput)
  // Elapsed (response[2]) clamps at zero: a negative value would
  // extend the kept attestation past the lifetime GenerateIT
  // granted (3600 total, -86400 elapsed read as the capped full
  // day), and a negative total with a more negative elapsed
  // would keep an attestation that was never granted at all.
  const validForSecs = Math.min(PO_MAX_VALID_FOR_SECS,
    Math.max(0, Number(response[1]) -
      Math.max(0, Number(response[2]) || 0)) || 0)
  const token = await minter.mintAsWebsafeString(videoId)
  if (!isPoToken(token)) {
    // A minter that yields nothing is not a live attestation; drop it
    // so mintFromAttestation does not reuse it (unless a newer mint
    // has already superseded this one). The token itself is never
    // named in the error.
    if (mintSeq === poMintSeq) discardAttestation()
    throw bridgeFail('po-token/mint-failed', 'PO-token minting returned no token')
  }
  if (discardSeq !== poDiscardSeq) {
    // Discarded while minting (proxy/IP change): the token attests
    // the old route, so neither it nor its minter may live on.
    throw bridgeFail('po-token/mint-failed',
      'PO-token attestation was discarded during minting')
  }
  if (token.length > PO_MAX_ATTESTED_TOKEN_CHARS) {
    // Untrusted attestation: the token still buys about a minute,
    // so it is returned, but its minter must not be kept or reused
    // (mintPoToken retries a fresh BotGuard run instead).
    if (mintSeq === poMintSeq) discardAttestation()
    return token
  }
  // A lifetime already spent (non-positive, or shorter than the
  // run that earned it) is an expired attestation, as the core
  // and shell judge it: the token still returns, but its minter
  // is not kept for later videos.
  const expiresAtMs = mintStartedAtMs + validForSecs * 1000
  if (expiresAtMs <= Date.now()) {
    if (mintSeq === poMintSeq) discardAttestation()
    return token
  }
  if (mintSeq === poMintSeq) {
    poMinter = minter
    poValidForSecs = validForSecs
    poExpiresAtMs = expiresAtMs
  }
  return token
}

// Bound a mint promise by a deadline, not just its requests: the
// dynamic imports, BotGuardClient.create, WebPoMinter.create and
// mintAsWebsafeString awaits take no timeout, so a hung one left
// the caller (on the plain web, the only minter there is) pending
// forever, past the run budget the requests already obey. The
// hung work cannot be cancelled, so onTimeout invalidates it
// instead: a full mint bumps its generation so the late finish
// can neither store nor discard a minter, and a mint from the
// kept attestation drops that minter so the next call runs
// BotGuard again instead of hanging on the same one.
function poWithDeadline(promise, deadline, onTimeout) {
  let timer
  const timeout = new Promise((_resolve, reject) => {
    timer = setTimeout(() => {
      onTimeout()
      reject(bridgeFail('po-token/mint-failed', 'PO-token minting timed out'))
    }, Math.max(0, deadline - Date.now()))
  })
  return Promise.race([promise, timeout])
    .finally(() => clearTimeout(timer))
}

/**
 * mintPoTokenInner with every failure coded: plain errors from the
 * BotGuard run, its requests or the interpreter become
 * po-token/mint-failed instead of leaking raw. A long (untrusted)
 * token retries a fresh BotGuard run, up to PO_MAX_ATTEST_ATTEMPTS
 * in total, as the Electron host does; a failed retry keeps the
 * long token, which still serves about a minute pending
 * attestation, rather than failing playback outright. All
 * attempts share one PO_RUN_BUDGET_MS deadline: a fresh budget
 * per attempt let three slow runs stack to 75s, past the shell
 * host's 30s result poll, which then discarded the window and
 * retried on the other origin instead of ever seeing the token.
 * A discard during a retry is the one failure that does not
 * keep the long token: it attests the route just discarded.
 */
export async function mintPoToken(options = {}) {
  const deadline = Date.now() + PO_RUN_BUDGET_MS
  let token
  for (let attempt = 1; attempt <= PO_MAX_ATTEST_ATTEMPTS; attempt++) {
    if (token && Date.now() >= deadline) return token
    try {
      // The attempt takes the next generation when it starts;
      // only invalidate that generation on timeout, never a
      // newer concurrent mint that has since taken a later one.
      const seqBefore = poMintSeq
      token = await poWithDeadline(
        mintPoTokenInner(options, deadline), deadline,
        () => { if (poMintSeq === seqBefore + 1) poMintSeq++ })
    } catch (error) {
      if (token &&
          !String(error?.message).includes('discarded during minting')) {
        return token
      }
      if (error instanceof BridgeError) throw error
      throw bridgeFail('po-token/mint-failed', 'PO-token minting failed', error)
    }
    if (token.length <= PO_MAX_ATTESTED_TOKEN_CHARS) return token
  }
  return token
}

/** Mints from the current attestation without a BotGuard run; null if none. */
export async function mintFromAttestation(videoId) {
  requirePoVideoId(videoId)
  if (!poMinter) return null
  // Expired attestation: drop it and answer null, so the caller
  // runs BotGuard again instead of minting against a lifetime
  // GenerateIT no longer grants (the shell host's stale check).
  if (Date.now() >= poExpiresAtMs) {
    discardAttestation()
    return null
  }
  const minter = poMinter
  const expiresAtMs = poExpiresAtMs
  const discardSeq = poDiscardSeq
  try {
    const token = await poWithDeadline(
      minter.mintAsWebsafeString(videoId),
      Date.now() + PO_REQUEST_TIMEOUT_MS,
      () => { if (poMinter === minter) discardAttestation() })
    // Discarded while minting: the token attests the old route.
    if (discardSeq !== poDiscardSeq) return null
    // Expired while minting: same answer, and only this mint's
    // own minter is dropped (a newer mint may have replaced it).
    if (Date.now() >= expiresAtMs) {
      if (poMinter === minter) discardAttestation()
      return null
    }
    if (!isPoToken(token)) {
      throw bridgeFail('po-token/mint-failed', 'Minting from attestation returned no token')
    }
    if (token.length > PO_MAX_ATTESTED_TOKEN_CHARS) {
      // Same untrusted-attestation rule as a full mint: drop the
      // minter and answer null, so the caller runs BotGuard again
      // instead of reusing a session YouTube only half-serves.
      // Only this mint's own minter is dropped: a fresh mintPoToken
      // may have replaced it while this mint was in flight, and
      // that newer attestation is not this token's to discard.
      if (poMinter === minter) discardAttestation()
      return null
    }
    return token
  } catch (error) {
    if (error instanceof BridgeError) throw error
    throw bridgeFail('po-token/mint-failed', 'Minting from attestation failed', error)
  }
}

/** Seconds the current attestation stays valid, from the last mintPoToken. */
export const poTokenValidForSecs = () => poValidForSecs

/** Drops the attestation (e.g. after a proxy/IP change). */
export function discardAttestation() {
  poDiscardSeq++
  poMinter = null
  poValidForSecs = 0
  poExpiresAtMs = 0
}

// Bridge-side re-mint timer, only when the host asks for it: nothing
// here starts on its own. One timer at a time; scheduling again
// replaces the previous one. The token goes only to the host's
// onToken callback: it is never logged, put in an event, or named
// in an error.
let poRemintCancel = null

/** Cancels the scheduled re-mint timer, if any. Safe to call twice. */
export function cancelPoTokenRemint() {
  poRemintCancel?.()
}

/**
 * Schedules repeated PO-token re-mints for one video.
 * @param {object} options
 * @param {string} options.videoId
 * @param {(token: string, info: {videoId: string, mintedAt: number}) => void}
 *   options.onToken receives each fresh token; the only place it goes
 * @param {(error: BridgeError) => void} [options.onError] coded failure
 *   sink; without it a failure just stops (or, with intervalMs, retries)
 * @param {() => Promise<string|null>} [options.mint] custom mint, e.g. a
 *   full mintPoToken run; defaults to mintFromAttestation(videoId)
 * @param {number} [options.intervalMs] fixed repeat interval; also the
 *   retry cadence after a failure. Without it the delay is derived
 *   from the attestation lifetime and a failure stops the timer
 * @param {number} [options.delayMs] first-fire delay, overriding the above
 * @param {number} [options.validForSecs] attestation lifetime to derive
 *   the delay from; defaults to the kept attestation's time left
 * @param {number} [options.leadSecs=60] re-mint this long before expiry
 * @returns {{cancel: () => void}} idempotent cancel handle; cancelling
 *   during an in-flight mint drops that token instead of delivering it
 */
export function schedulePoTokenRemint(options = {}) {
  const invalid = message => invalidArgument(message, 'po-token/invalid-argument')
  const { videoId, onToken, onError, mint, intervalMs, delayMs, leadSecs = 60 } =
    options ?? {}
  // Same videoId shape the mint entry points require: a bad id
  // refused here fails fast, instead of arming a timer whose
  // default mint only rejects it at fire time (or whose onToken
  // info echoes it back unvalidated).
  requirePoVideoId(videoId)
  if (typeof onToken !== 'function') throw invalid('onToken must be a function')
  if (onError != null && typeof onError !== 'function') {
    throw invalid('onError must be a function')
  }
  if (mint != null && typeof mint !== 'function') throw invalid('mint must be a function')
  for (const [name, value] of [['intervalMs', intervalMs], ['delayMs', delayMs]]) {
    if (value != null && (!Number.isFinite(value) || value < 0)) {
      throw invalid(`${name} must be a finite number >= 0`)
    }
  }
  if (!Number.isFinite(leadSecs) || leadSecs < 0) {
    throw invalid('leadSecs must be a finite number >= 0')
  }
  // Default lifetime is the time left, not poValidForSecs (the
  // full lifetime poTokenValidForSecs reports): scheduling late,
  // e.g. on an attestation-pending cue, must still fire before
  // expiry instead of a full lifetime after scheduling. Capped at
  // the full lifetime so a clock rollback cannot stretch it.
  const validForSecs = options?.validForSecs ?? (poExpiresAtMs
    ? Math.min(poValidForSecs,
      Math.max(0, (poExpiresAtMs - Date.now()) / 1000))
    : poValidForSecs)
  if (!Number.isFinite(validForSecs) || validForSecs < 0) {
    throw invalid('validForSecs must be a finite number >= 0')
  }
  // Derived delay, clamped so a nearly-expired attestation re-mints
  // soon instead of spinning. No lifetime and no interval means the
  // host has not actually said when to re-mint: refuse, do not guess.
  const derivedMs = () => Math.max(1000, (validForSecs - leadSecs) * 1000)
  if (intervalMs == null && delayMs == null && validForSecs <= 0) {
    throw invalid('no attestation lifetime known: mint first, or pass ' +
      'intervalMs, delayMs, or validForSecs')
  }

  cancelPoTokenRemint()
  let timer = null
  let stopped = false
  const cancel = () => {
    stopped = true
    if (timer != null) clearTimeout(timer)
    timer = null
    if (poRemintCancel === cancel) poRemintCancel = null
  }
  const arm = ms => {
    // setTimeout resets a delay past 2^31-1 to 1ms; clamp instead
    // of letting a huge interval/lifetime spin the re-mint.
    timer = setTimeout(fire, Math.min(ms, 2_147_483_647))
    timer?.unref?.() // Node: never hold the process open for a re-mint
  }
  const fail = error => {
    const coded = error instanceof BridgeError
      ? error
      : bridgeFail('po-token/mint-failed', 'PO-token re-mint failed', error)
    try { onError?.(coded) } catch { /* host sink must not kill the timer */ }
    if (!stopped && intervalMs != null) arm(intervalMs)
    else cancel()
  }
  async function fire() {
    timer = null
    let token
    try {
      token = mint ? await mint() : await mintFromAttestation(videoId)
    } catch (error) {
      if (!stopped) fail(error)
      return
    }
    if (stopped) return // cancelled mid-mint: drop the token
    // Same token shape mintPoToken/mintFromAttestation enforce: a
    // custom mint's oversized or non-websafe answer is not a token
    // to hand the host, which copies it into every segment
    // request. The token itself never rides the error.
    if (!isPoToken(token)) {
      fail(bridgeFail('po-token/mint-failed',
        'PO-token re-mint returned no token (attestation gone?)'))
      return
    }
    try {
      onToken(token, { videoId, mintedAt: Date.now() })
    } catch (error) {
      fail(error)
      return
    }
    if (!stopped) arm(intervalMs ?? derivedMs())
  }
  poRemintCancel = cancel
  arm(delayMs ?? intervalMs ?? derivedMs())
  return { cancel }
}

// Rust-side contract (opentubex-web player.rs): commands arrive as one
// JSON string, events leave as one JSON string. attachPlayer binds the
// player createPlayer returned; send routes each command to it.
let attachedPlayer = null
let eventHandler = null

/** Binds the player send() routes to; null detaches. */
export function attachPlayer(player) {
  if (player != null && typeof player !== 'object') {
    throw invalidArgument('player must be an object or null', 'bridge/invalid-argument')
  }
  attachedPlayer = player ?? null
}

/** Registers the Rust event sink (one JSON string per event); null clears. */
export function onEvent(handler) {
  requireFunction(handler, 'handler', 'bridge/invalid-argument')
  eventHandler = handler ?? null
}

export function emitEvent(type, detail = {}) {
  requireNonEmptyString(type, 'type', 'bridge/invalid-argument')
  if (eventHandler) eventHandler(JSON.stringify({ ...detail, type }))
}

// --- External route host mount (mountExternalMedia) ---
//
// The /external-media route has no WatchShell: nothing put a <video>
// in a container, created the player, attached it for send(), or
// tore it down on route leave, so loadExternal had nowhere to land
// and an embed had no host at all. mountExternalMedia is that host,
// on the bridge side: it validates first (a bad request leaves the
// current mount playing, like loadExternal), replaces any previous
// mount, then either
//   direct: creates a <video> in the container, createPlayer on it,
//     attachPlayer so the existing send() commands drive it, and
//     loadExternal; or
//   embed:  puts the other player's page in an <iframe> (http/https
//     only). No player attaches: send() play/pause honestly reject
//     bridge/no-player, because the bridge cannot drive that page.
// Events are honest about what happened, never "playing" by fiat:
// external:mounted fires only after the direct load resolved (or,
// for embed, after the iframe is in the DOM with loaded: false;
// external:embed-loaded follows the iframe load event, which still
// does not claim playback), external:autoplay-blocked when the
// browser refused autoplay (the mount itself succeeded),
// external:error with the coded failure, external:unmounted once
// per teardown. Player/video events go to options.onEvent, or to
// the emitEvent JSON sink when no onEvent was given. No URL is kept
// in state or events: external URLs are often signed.
// unmountExternalMedia() is idempotent, destroys the player,
// detaches it only if it is still the attached one, and removes
// the element. A mount superseded by a newer mount/unmount while
// it was still loading tears itself down and rejects
// player/operation-failed instead of stealing the container back.
let externalMount = null
let externalMountGeneration = 0

/** Plain { kind, mimeType } of the current external mount, or null. */
export function getExternalMount() {
  return externalMount
    ? { kind: externalMount.kind, mimeType: externalMount.mimeType }
    : null
}

async function teardownExternalMount(mount, { notifyUnmounted = true } = {}) {
  if (!mount || mount.tornDown) return false
  mount.tornDown = true
  if (externalMount === mount) externalMount = null
  if (mount.onEmbedLoad) {
    mount.element?.removeEventListener?.('load', mount.onEmbedLoad)
  }
  let destroyError = null
  if (mount.player) {
    if (attachedPlayer === mount.player) attachedPlayer = null
    try { await mount.player.destroy() } catch (error) { destroyError = error }
  }
  try { mount.element?.remove?.() } catch { /* already out of the DOM */ }
  if (destroyError) {
    mount.notify('external:error', {
      kind: mount.kind, mimeType: mount.mimeType,
      error: { code: destroyError.code ?? null, message: String(destroyError.message ?? destroyError) }
    })
  }
  if (notifyUnmounted) {
    mount.notify('external:unmounted', { kind: mount.kind, mimeType: mount.mimeType })
  }
  return true
}

/** Tears the external mount down; resolves false when none existed. */
export async function unmountExternalMedia() {
  externalMountGeneration++
  return teardownExternalMount(externalMount)
}

/**
 * Mounts external media into a container element for the external
 * route. Options: { container, url, kind?, embed?, mimeType?,
 * startTime?, autoplay?, shakaUrl?, config?, onEvent?, title?,
 * className?, controls?, document?, requestFilter?,
 * responseFilter?, timeupdateIntervalMs? }. shakaUrl defaults to
 * window.OpenTubeXShakaUrl, else ./shaka-player.js, mirroring the
 * WatchShell host in app.rs. Resolves to { kind, mimeType,
 * autoplayBlocked }; rejects with the same BridgeError codes
 * loadExternal uses, after removing whatever it had put in the
 * container, so a failed mount never leaves a dead black box.
 */
export async function mountExternalMedia(options = {}) {
  const {
    container, url, kind, embed, mimeType, startTime = null,
    autoplay = false, config, onEvent: mountOnEvent, title, className,
    controls = true, document: docOption, requestFilter, responseFilter,
    timeupdateIntervalMs
  } = options ?? {}
  const bad = message => invalidArgument(message, 'player/invalid-argument')
  if (!container || typeof container !== 'object' ||
      (typeof container.replaceChildren !== 'function' &&
       typeof container.appendChild !== 'function')) {
    throw bad('container must be a DOM element')
  }
  requireFunction(mountOnEvent, 'onEvent', 'player/invalid-argument')
  requireFunction(requestFilter, 'requestFilter', 'player/invalid-argument')
  requireFunction(responseFilter, 'responseFilter', 'player/invalid-argument')
  if (startTime != null &&
      (typeof startTime !== 'number' || !Number.isFinite(startTime) || startTime < 0)) {
    throw bad('startTime must be a finite number >= 0')
  }
  for (const [value, name] of [[title, 'title'], [className, 'className']]) {
    if (value != null && typeof value !== 'string') throw bad(`${name} must be a string`)
  }
  // Classify before touching the current mount, exactly like
  // loadExternal: embed is mountable here (iframe), everything else
  // goes through the same honest resolution.
  const isEmbed = embed === true ||
    (typeof kind === 'string' && kind.trim().toLowerCase() === 'embed')
  let source
  if (isEmbed) {
    requireNonEmptyString(url, 'url', 'player/invalid-argument')
    if (kind != null && typeof kind !== 'string') throw bad('kind must be a string')
    let parsed = null
    try { parsed = new URL(url) } catch { /* judged below */ }
    if (!parsed || !['http:', 'https:'].includes(parsed.protocol)) {
      throw externalUnsupported(
        'external embed must be an http(s) player page to iframe')
    }
    source = { kind: 'embed', mimeType: null }
  } else {
    source = resolveExternalSource(url, { kind, embed, mimeType })
  }
  const doc = docOption ?? container.ownerDocument ?? globalThis.document
  if (!doc || typeof doc.createElement !== 'function') {
    throw bad('no document available to create the media element')
  }
  const shakaUrl = options.shakaUrl ??
    openTubeXHost()?.shakaUrl ?? globalThis.OpenTubeXShakaUrl ??
    './shaka-player.js'
  if (!isEmbed) requireNonEmptyString(shakaUrl, 'shakaUrl', 'player/invalid-argument')

  const notify = mountOnEvent
    ? (type, detail) => { try { mountOnEvent(type, detail) } catch { /* host gone */ } }
    : (type, detail) => emitEvent(type, detail)

  await unmountExternalMedia()
  const generation = ++externalMountGeneration
  const mount = {
    ...source, container, element: null, player: null,
    notify, onEmbedLoad: null, tornDown: false
  }
  externalMount = mount
  const superseded = () => generation !== externalMountGeneration || mount.tornDown
  try {
    const element = doc.createElement(isEmbed ? 'iframe' : 'video')
    mount.element = element
    element.className = className ?? (isEmbed ? 'external-embed' : 'player-video')
    element.title = title || 'Media player'
    if (isEmbed) {
      element.referrerPolicy = 'strict-origin-when-cross-origin'
      element.sandbox = 'allow-scripts allow-same-origin allow-presentation'
      element.allow = 'autoplay; fullscreen; picture-in-picture; encrypted-media'
      element.allowFullscreen = true
      mount.onEmbedLoad = () => {
        if (!mount.tornDown) notify('external:embed-loaded', { kind: 'embed', mimeType: null })
      }
      element.addEventListener?.('load', mount.onEmbedLoad)
    } else if (controls) {
      element.controls = true
    }
    if (typeof container.replaceChildren === 'function') {
      container.replaceChildren(element)
    } else {
      container.appendChild(element)
    }
    if (isEmbed) {
      // src last, after the load listener, so the event is not missed.
      element.src = url
      notify('external:mounted', { kind: 'embed', mimeType: null, loaded: false })
      return { kind: 'embed', mimeType: null, autoplayBlocked: false }
    }
    mount.player = await createPlayer({
      shakaUrl, video: element, config, onEvent: notify,
      requestFilter, responseFilter, timeupdateIntervalMs
    })
    if (superseded()) {
      throw bridgeFail('player/operation-failed',
        'External mount superseded by a newer mount or unmount')
    }
    attachPlayer(mount.player)
    await mount.player.loadExternal(url, { kind, embed, mimeType, startTime })
    if (superseded()) {
      throw bridgeFail('player/operation-failed',
        'External mount superseded by a newer mount or unmount')
    }
    let autoplayBlocked = false
    if (autoplay) {
      try {
        await mount.player.play()
      } catch (error) {
        autoplayBlocked = true
        notify('external:autoplay-blocked', {
          kind: source.kind, mimeType: source.mimeType,
          error: { code: error?.code ?? null, message: String(error?.message ?? error) }
        })
      }
    }
    notify('external:mounted', {
      kind: source.kind, mimeType: source.mimeType, autoplayBlocked
    })
    return { kind: source.kind, mimeType: source.mimeType, autoplayBlocked }
  } catch (error) {
    const wasCurrent = externalMount === mount && !mount.tornDown
    await teardownExternalMount(mount, { notifyUnmounted: false })
    if (wasCurrent) {
      notify('external:error', {
        kind: source.kind, mimeType: source.mimeType,
        error: {
          code: error?.code ?? null,
          message: String(error?.message ?? error)
        }
      })
    }
    throw error
  }
}

const bridgeInvalid = message => invalidArgument(message, 'bridge/invalid-argument')

function requireFinite(value, name) {
  if (typeof value !== 'number' || !Number.isFinite(value)) {
    throw bridgeInvalid(`${name} must be a finite number`)
  }
  return value
}

// --- Browser gate: phone + player checklist as one JSON report ---
//
// The renderer/web phase is not done on cargo green or endpoint checks:
// the dist build must be opened in a real phone browser and the player
// watched there. This is the harness for that run. On the phone, after
// opening a watch page in the dist build:
//   await window.OpenTubeXBridge.browserGate({ sampleMs: 2000 })
// then copy the returned object as JSON (or send the Rust command
// {"type":"browserGate","sampleMs":2000}, which works even with no
// player attached, so a broken attach still reports instead of hiding).
//
// Honesty rules, enforced in the shape: `passed` is always false and
// the verdict tops out at live-playback-observed-manual-pending,
// because the manual checklist can only be done by a human on the
// device. The checklist is split by surface (`surface` per check,
// `surfaces` in the report): tap play, seek, quality/captions,
// fullscreen/rotate and background/foreground are provable on a
// plain-web phone, but only on a playable non-SABR source (public
// Shaka stream, external/direct media); the real SABR 60-second
// watch is not. Plain web ships no UMP hook, so its SABR segment
// requests reject player/sabr-unsupported by design: asking a phone
// browser to watch SABR for 60 seconds there is asking for the
// impossible, and that rejection is neither a phone-gate failure
// nor a pass. That item belongs to a shell/host surface that
// injects sabrUmpRequest (Tauri shell, desktop or mobile, or an
// explicit host hook), wherever that shell runs. The SABR check is an offline mock (hand-built UMP bytes, a
// mock manifest parser, the no-hook rejection) and is labeled
// countsAsLivePlayback: false; it proves the bridge wiring runs in
// this browser, never that YouTube playback works. The injected host
// SABR hook is only checked for presence, never called, and no URL,
// PO token or session value is read into the report. Check failures
// are reported, not thrown; only invalid options throw
// bridge/invalid-argument. probeSupport is opt-in because Shaka's
// probeSupport() queries EME and may prompt; isBrowserSupported()
// is the plain check and runs whenever a shaka global is present.

const gateCheck = (id, status, detail) => ({ id, status, detail })

// Deep plain-JSON copy: non-finite numbers become null, functions and
// undefined drop out, circular references are named, long strings are
// capped. The report must survive JSON.stringify on the phone as-is.
function gateJsonValue(value, seen = new WeakSet()) {
  if (value == null || typeof value === 'boolean') return value ?? null
  if (typeof value === 'number') return Number.isFinite(value) ? value : null
  if (typeof value === 'string') return value.slice(0, 500)
  if (Array.isArray(value)) return value.map(item => gateJsonValue(item, seen))
  if (typeof value === 'object') {
    if (seen.has(value)) return '[circular]'
    seen.add(value)
    const out = {}
    for (const [key, item] of Object.entries(value)) {
      if (item !== undefined && typeof item !== 'function' &&
          typeof item !== 'symbol' && typeof item !== 'bigint') {
        out[key] = gateJsonValue(item, seen)
      }
    }
    seen.delete(value)
    return out
  }
  return null
}

const gateErrorDetail = error => ({
  code: error?.code ?? null,
  message: String(error?.message ?? error ?? '').slice(0, 300)
})

// Offline SABR mock: UMP extraction + segment cache through the real
// scheme plugin, the data: URI manifest parser, and the honest
// sabr-unsupported rejection when no host hook exists. No network,
// no session, and the result never counts as live playback.
async function sabrMockCheck() {
  const detail = { mock: true, countsAsLivePlayback: false }
  try {
    const varint = (out, value) => {
      let v = BigInt(value)
      do {
        let byte = Number(v & 0x7fn)
        v >>= 7n
        if (v) byte |= 0x80
        out.push(byte)
      } while (v)
    }
    const field = (out, number, value) => { varint(out, number << 3); varint(out, value) }
    const bytesField = (out, number, bytes) => {
      varint(out, (number << 3) | 2)
      varint(out, bytes.length)
      out.push(...bytes)
    }
    const umpVarint = value => value < 0x80 ? [value] : [0x80 | (value & 0x3f), value >> 6]
    const part = (type, payload) =>
      [...umpVarint(type), ...umpVarint(payload.length), ...payload]
    const formatId = []
    field(formatId, 1, 248)
    field(formatId, 2, 1700000000000)
    const header = []
    field(header, 1, 1) // headerId
    field(header, 9, 1) // sequenceNumber
    bytesField(header, 13, formatId)
    field(header, 14, 3) // expectedBytes
    const ump = new Uint8Array([
      ...part(20, header), ...part(21, [1, 9, 8, 7]), ...part(22, [1])
    ])
    let hookCalls = 0
    const plugin = createSabrSchemePlugin(
      { scheme: 'sabr-gate', url: 'mock://sabr-gate' },
      { umpRequest: async () => { hookCalls++; return { data: ump } } })
    try {
      const uri = 'sabr-gate:video?formatId=248-1700000000000-&sq=1&startTimeMs=0'
      const first = await plugin(uri, {}, 1).promise
      const second = await plugin(uri, {}, 1).promise
      detail.umpExtraction = {
        bytes: [...new Uint8Array(first.data)],
        hookCalls,
        secondFromCache: second.fromCache === true
      }
      if (detail.umpExtraction.bytes.join() !== '9,8,7' || hookCalls !== 1 ||
          !detail.umpExtraction.secondFromCache) {
        throw new Error('mock UMP segment did not extract and cache as expected')
      }
    } finally {
      plugin.cleanup()
    }
    const manifest = { scheme: 'sabr-gate', duration: 12, formats: [{ itag: 248 }] }
    const parser = new SabrManifestParser({
      parseManifest: async manifestData => ({ formats: manifestData.formats.length })
    })
    const built = await parser.start(
      `data:${SABR_MANIFEST_MIME_TYPE},${encodeURIComponent(JSON.stringify(manifest))}`, {})
    await parser.stop()
    detail.manifestParserMock = built?.formats === 1
    const noHook = createSabrSchemePlugin({ scheme: 'sabr-gate', url: 'mock://sabr-gate' })
    try {
      await noHook('sabr-gate:video?formatId=248-1700000000000-&sq=1', {}, 1).promise
      detail.unsupportedWithoutHook = false
    } catch (error) {
      detail.unsupportedWithoutHook = error?.code === 'player/sabr-unsupported'
    } finally {
      noHook.cleanup()
    }
    const ok = detail.manifestParserMock && detail.unsupportedWithoutHook
    return gateCheck('sabr-mock', ok ? 'mock-pass' : 'mock-fail', detail)
  } catch (error) {
    return gateCheck('sabr-mock', 'mock-fail', { ...detail, error: gateErrorDetail(error) })
  }
}

// [id, instruction, surface]: surface says where the item can
// honestly be proven. 'plain-web-phone' items need a playable
// non-SABR source on the phone (a SABR watch page there only proves
// the sabr-unsupported rejection); 'shell-or-host-hook' items need
// an injected sabrUmpRequest and cannot be run on plain web at all.
const GATE_MANUAL_CHECKLIST = [
  ['manual:tap-play',
    'Tap play on a playable non-SABR source (public Shaka stream or ' +
    'external/direct media): video moves and audio is audible ' +
    '(autoplay policy and muted state are only proven by the tap). ' +
    'On plain web a YouTube SABR watch page cannot prove this: ' +
    'segments reject player/sabr-unsupported with no host hook.',
    'plain-web-phone'],
  ['manual:seek',
    'Seek forward and back on that non-SABR source: position ' +
    'settles, buffering ends, playback resumes without a stuck ' +
    'spinner.',
    'plain-web-phone'],
  ['manual:quality-caption',
    'Switch quality and captions on a source that offers them: the ' +
    'picked track actually applies and captions render on the ' +
    'phone viewport.',
    'plain-web-phone'],
  ['manual:fullscreen-rotate',
    'Fullscreen and rotate: player fills the screen both ways, ' +
    'controls stay reachable, no clipped or overflowing UI.',
    'plain-web-phone'],
  ['manual:background-foreground',
    'Background the browser/app and return: playback state is sane ' +
    '(resumed or paused with position kept), no frozen frame.',
    'plain-web-phone'],
  ['manual:real-sabr-video',
    'Shell/host only, NOT plain-web phone: in a build that injects ' +
    'sabrUmpRequest (Tauri shell or explicit host hook), watch a ' +
    'real YouTube video through SABR for at least 60 seconds: note ' +
    'any sabr:attestation-*, sabr:error or player error event. ' +
    'Plain web has no UMP hook, so there every segment rejects ' +
    'player/sabr-unsupported; record that as the expected plain-web ' +
    'outcome, never as this item passed or failed, and do not ' +
    'spend the phone run trying. The offline SABR mock in this ' +
    'report does not prove this item either.',
    'shell-or-host-hook']
]

/**
 * Verdict for the external-route (for example Twitch) evidence, kept
 * in tiers so one kind of proof is never read as another:
 *   - an anonymous live fetch is proven only by fetch evidence that
 *     says so itself (anonymous, live, a 2xx/ok answer, and no
 *     credentials); an authenticated, VOD, failed, or merely claimed
 *     fetch proves nothing here;
 *   - a mount/load alone proves neither that fetch nor playback
 *     (an embed iframe loading is not the stream playing);
 *   - an advancing position proves playback advanced, but not that
 *     the fetch behind it was anonymous;
 *   - render evidence (element visible, sized, no sideways
 *     overflow) is caller-reported measurements only: the bridge
 *     cannot see the screen, so a complete-looking render report
 *     proves neither mount nor playback and stays manual-pending.
 * The four tiers are reported separately under `tiers` so a strong
 * tier never hides a failed or missing one; `evidenceTier` and
 * `verdict` keep the old single-label summary for existing readers.
 * Render/playback as a human sees and hears it (the player visible
 * at phone width, video moving, audio, controls, no overflow) is
 * manual-pending in every tier, so `passed` is always false: no
 * evidence object handed to this function can close the gate, and a
 * caller-supplied `passed` is ignored. The platform name is
 * caller-reported only; the bridge keeps no external URL, so it
 * cannot prove a mount was Twitch. Raw fetch/render evidence
 * (URLs, headers) is never echoed back.
 */
export function externalGateVerdict(evidence = {}) {
  const fetchEvidence = evidence?.fetch ?? null
  const mount = evidence?.mount ?? null
  const playback = evidence?.playback ?? null
  const render = evidence?.render ?? null
  const status = fetchEvidence?.status
  const fetchFailed = !!fetchEvidence &&
    (fetchEvidence.ok === false ||
      (typeof status === 'number' && status >= 400))
  const anonymousLiveFetchProven = !!fetchEvidence && !fetchFailed &&
    fetchEvidence.anonymous === true &&
    fetchEvidence.live === true &&
    fetchEvidence.authenticated !== true &&
    fetchEvidence.credentials !== 'include' &&
    (typeof status === 'number'
      ? status >= 200 && status < 300
      : fetchEvidence.ok === true)
  const playbackAdvancing = playback?.advancing === true &&
    !playback?.error &&
    typeof playback?.readyState === 'number' && playback.readyState >= 3
  // A mount counts only as the plain { kind, mimeType } the bridge
  // itself reports, with no error riding on it; a bare truthy value
  // or an errored mount is not a mounted player.
  const mountFailed = !!mount && typeof mount === 'object' && !!mount.error
  const mounted = !!mount && typeof mount === 'object' && !mountFailed &&
    typeof mount.kind === 'string' && !!mount.kind
  const dimension = value =>
    typeof value === 'number' && Number.isFinite(value) && value > 0
      ? value : null
  const renderView = render && typeof render === 'object' ? {
    visible: render.visible === true,
    width: dimension(render.width),
    height: dimension(render.height),
    horizontalOverflow: typeof render.horizontalOverflow === 'boolean'
      ? render.horizontalOverflow : null
  } : null
  const renderReported = !renderView ? 'not-run'
    : renderView.visible && renderView.width && renderView.height &&
        renderView.horizontalOverflow === false
      ? 'complete' : 'incomplete'
  const evidenceTier = playbackAdvancing
    ? 'playback-advancing-observed'
    : anonymousLiveFetchProven
      ? 'anonymous-live-fetch-observed'
      : mounted
        ? 'mounted-or-loaded-only'
        : 'none'
  return {
    passed: false,
    status: 'manual-pending',
    verdict: playbackAdvancing
      ? 'external-playback-advancing-observed-render-manual-pending'
      : anonymousLiveFetchProven
        ? 'external-anonymous-live-fetch-observed-render-manual-pending'
        : mounted
          ? 'external-mounted-only-render-manual-pending'
          : fetchFailed
            ? 'external-fetch-failed-render-manual-pending'
            : fetchEvidence
              ? 'external-fetch-not-anonymous-live-render-manual-pending'
              : 'external-not-run-render-manual-pending',
    evidenceTier,
    tiers: {
      fetch: {
        status: anonymousLiveFetchProven ? 'proven'
          : fetchFailed ? 'failed'
          : fetchEvidence ? 'not-proven' : 'not-run'
      },
      render: {
        status: 'manual-pending',
        reported: renderReported,
        evidence: renderView ? 'caller-reported' : 'none',
        ...(renderView ?? {}),
        countsAsRenderPlayback: false
      },
      mount: {
        status: mounted ? 'mounted-or-loaded-only'
          : mountFailed ? 'failed' : 'not-run',
        kind: mounted || mountFailed ? mount.kind ?? null : null,
        mimeType: mounted || mountFailed ? mount.mimeType ?? null : null
      },
      playback: {
        status: playbackAdvancing ? 'advancing-observed'
          : playback ? 'not-advancing' : 'not-run',
        advancing: playbackAdvancing
      }
    },
    platform: typeof evidence?.platform === 'string' && evidence.platform
      ? evidence.platform : null,
    platformEvidence: 'caller-reported',
    anonymousLiveFetch: anonymousLiveFetchProven
      ? 'proven'
      : fetchEvidence ? 'not-proven' : 'not-run',
    mount: mount
      ? { kind: mount.kind ?? null, mimeType: mount.mimeType ?? null }
      : null,
    playbackAdvancing,
    renderPlayback: 'manual-pending',
    countsAsRenderPlayback: false,
    manualPending: ['external-route'],
    note: 'fetch, render, mount, and advancing-position evidence ' +
      'are separate tiers; none of them is the human ' +
      'render/playback check, so passed stays false'
  }
}

/**
 * Runs the phone-browser gate and resolves to the versioned JSON
 * report described above. Options: player (defaults to the attached
 * player), shaka / video / window / navigator / document overrides
 * for harnesses, sampleMs (0-10000; when > 0 and a player is present,
 * state is sampled twice that far apart so advancing playback is
 * measured, not assumed from paused === false), probeSupport
 * (opt-in Shaka EME/media probe), externalPlatform /
 * externalFetch (caller-observed external-route evidence, judged
 * by externalGateVerdict; the external-route check stays manual
 * whatever they say). Overrides are named in `overridesUsed` and
 * withhold the live verdict: stub evidence is diagnostics, never
 * a phone run. Never claims a pass: see the honesty rules above.
 */
export async function browserGate(options = {}) {
  const {
    player = attachedPlayer, sampleMs = 0, probeSupport = false,
    externalPlatform = null, externalFetch = null
  } = options ?? {}
  if (typeof sampleMs !== 'number' || !Number.isFinite(sampleMs) ||
      sampleMs < 0 || sampleMs > 10000) {
    throw bridgeInvalid('sampleMs must be a finite number between 0 and 10000')
  }
  if (typeof probeSupport !== 'boolean') {
    throw bridgeInvalid('probeSupport must be a boolean')
  }
  if (externalPlatform != null &&
      (typeof externalPlatform !== 'string' || !externalPlatform)) {
    throw bridgeInvalid('externalPlatform must be a non-empty string')
  }
  if (externalFetch != null &&
      (typeof externalFetch !== 'object' || Array.isArray(externalFetch))) {
    throw bridgeInvalid('externalFetch must be an object')
  }
  const win = options?.window ?? globalThis.window ?? globalThis
  const nav = options?.navigator ?? win?.navigator ?? globalThis.navigator ?? null
  const doc = options?.document ?? win?.document ?? globalThis.document ?? null
  // Caller-supplied stand-ins are diagnostics, not phone evidence:
  // a stub window/player can manufacture every signal below, so
  // the report names each override used and the live verdict is
  // withheld while any is present. The runbook call
  // (browserGate({ sampleMs: 2000 }) in the dist app, or the send
  // JSON path) passes none.
  const overridesUsed = ['player', 'shaka', 'video', 'window',
    'navigator', 'document'].filter(name => options?.[name] != null)
  // The attached-player path is an override too when the player did
  // not come from createPlayer: attachPlayer accepts any object, so
  // a stub attached from the console would otherwise manufacture
  // the live verdict with overridesUsed empty. The dist app and
  // mountExternal attach the exact object createPlayer returned.
  if (player != null && options?.player == null &&
      !bridgePlayers.has(player)) {
    overridesUsed.unshift('player')
  }
  const checks = []

  const inBrowser = !!(win && doc && nav)
  checks.push(gateCheck('browser-context', inBrowser ? 'pass' : 'fail', {
    window: !!win, document: !!doc, navigator: !!nav,
    userAgent: nav?.userAgent ?? null,
    language: nav?.language ?? null,
    secureContext: win?.isSecureContext ?? null,
    visibilityState: doc?.visibilityState ?? null,
    online: nav?.onLine ?? null,
    connection: nav?.connection
      ? pick(nav.connection, ['effectiveType', 'downlink', 'saveData'])
      : null
  }))
  if (win?.isSecureContext !== true) {
    checks.push(gateCheck('secure-context', 'fail', {
      note: 'not a secure context (or not reported as one): ' +
        'MSE/EME and service workers may be blocked'
    }))
  }
  const scrollWidth = Math.max(doc?.documentElement?.scrollWidth ?? 0,
    doc?.body?.scrollWidth ?? 0) || null
  const viewport = {
    width: win?.innerWidth ?? null,
    height: win?.innerHeight ?? null,
    devicePixelRatio: win?.devicePixelRatio ?? null,
    visualWidth: win?.visualViewport?.width ?? null,
    visualScale: win?.visualViewport?.scale ?? null,
    screenWidth: win?.screen?.width ?? null,
    screenHeight: win?.screen?.height ?? null,
    orientation: win?.screen?.orientation?.type ?? null,
    maxTouchPoints: nav?.maxTouchPoints ?? null,
    userAgentMobile: nav?.userAgentData?.mobile ?? null,
    scrollWidth,
    fullscreenEnabled: doc?.fullscreenEnabled ?? null,
    pictureInPictureEnabled: doc?.pictureInPictureEnabled ?? null
  }
  // Phone-sized means the short side fits a phone in either
  // orientation (landscape watch pages are wider than 480) and the
  // long side is not a desktop/tablet window; touch is required so a
  // narrow desktop window cannot earn the pass, pinch zoom must be
  // reset, and the page must not scroll sideways. The short side
  // also has a floor (a 200x300 sliver is no phone) and the primary
  // pointer must be coarse, as the harness viewport check already
  // requires: a touchscreen laptop in a narrow window has touch
  // points but a fine primary pointer. The screen itself must be
  // phone-sized too: a narrow split-screen window (or an iframe) on
  // a tablet, or a touchscreen laptop in tablet mode where the
  // primary pointer really is coarse, fits every window test above
  // while the device is no phone, and screenWidth/screenHeight sat
  // in the report unchecked. Display scaling shrinks that screen
  // back into phone range in CSS pixels (a 1920x1080 touchscreen
  // laptop at 250% reports a 432x768 screen), so a client that
  // positively reports itself desktop -- userAgentData.mobile
  // false, or a Windows/Macintosh/CrOS/X11 user agent -- earns no
  // pass either, however phone-shaped its window and screen read.
  // Absence stays neutral: Safari has no userAgentData, and its
  // iPhone user agent names none of those desktop tokens.
  // Anything else is 'warn', not
  // 'fail': a desktop run is still useful diagnostics, it just
  // cannot support the phone verdict below.
  viewport.phoneViewport = viewport.width > 0 && viewport.height > 0 &&
    Math.min(viewport.width, viewport.height) >= 320 &&
    Math.min(viewport.width, viewport.height) <= 480 &&
    Math.max(viewport.width, viewport.height) >= 480 &&
    Math.max(viewport.width, viewport.height) <= 1024
  viewport.phoneScreen = viewport.screenWidth > 0 &&
    viewport.screenHeight > 0 &&
    Math.min(viewport.screenWidth, viewport.screenHeight) <= 480
  viewport.horizontalOverflow = scrollWidth != null && viewport.width > 0
    ? scrollWidth > viewport.width : null
  try {
    viewport.coarsePointer = typeof win?.matchMedia === 'function'
      ? win.matchMedia('(pointer: coarse)').matches === true : null
  } catch { viewport.coarsePointer = null }
  viewport.desktopClient = viewport.userAgentMobile === false ||
    (/\bWindows NT\b|\bMacintosh\b|\bCrOS\b|\bX11\b/
      .test(typeof nav?.userAgent === 'string' ? nav.userAgent : '') &&
      !/Android/i.test(nav.userAgent))
  const viewportOk = viewport.phoneViewport &&
    viewport.phoneScreen &&
    viewport.desktopClient !== true &&
    viewport.maxTouchPoints > 0 &&
    viewport.coarsePointer === true &&
    viewport.horizontalOverflow !== true &&
    (viewport.visualScale == null ||
      (viewport.visualScale >= 0.99 && viewport.visualScale <= 1.01))
  viewport.note = viewportOk
    ? 'phone-sized touch viewport on a phone-sized screen, ' +
      'no horizontal overflow'
    : 'not a phone viewport run: need short side 320-480, long ' +
      'side 480-1024, screen short side <= 480 (a narrow window ' +
      'on a tablet/laptop screen is not a phone), no desktop ' +
      'client report (userAgentData.mobile false or a desktop ' +
      'user agent; display scaling can shrink a laptop screen ' +
      'into phone range), touch points, coarse primary pointer, ' +
      'zoom reset, no horizontal overflow'
  checks.push(gateCheck('viewport', viewportOk ? 'pass' : 'warn', viewport))

  const mediaSource = win?.MediaSource ?? win?.ManagedMediaSource ?? null
  const codecProbes = {}
  if (typeof mediaSource?.isTypeSupported === 'function') {
    for (const mime of [
      'video/webm; codecs="vp9"', 'video/mp4; codecs="avc1.640028"',
      'video/webm; codecs="av01.0.08M.08"', 'audio/mp4; codecs="mp4a.40.2"',
      'audio/webm; codecs="opus"'
    ]) {
      try { codecProbes[mime] = !!mediaSource.isTypeSupported(mime) } catch {
        codecProbes[mime] = null
      }
    }
  }
  checks.push(gateCheck('media-source', mediaSource ? 'pass' : 'fail', {
    mediaSource: !!win?.MediaSource,
    managedMediaSource: !!win?.ManagedMediaSource,
    codecProbes
  }))

  let video = options?.video ?? null
  if (!video && typeof doc?.querySelector === 'function') {
    try { video = doc.querySelector('video') } catch { video = null }
  }
  const canPlay = {}
  if (typeof video?.canPlayType === 'function') {
    for (const mime of ['video/mp4', 'video/webm']) {
      try { canPlay[mime] = video.canPlayType(mime) || '' } catch { canPlay[mime] = null }
    }
  }
  checks.push(gateCheck('video-element', video ? 'pass' : 'warn', video ? {
    readyState: video.readyState ?? null,
    paused: video.paused ?? null,
    videoWidth: video.videoWidth ?? null,
    videoHeight: video.videoHeight ?? null,
    canPlayType: canPlay,
    note: 'element presence only; playback is judged by player-live'
  } : { note: 'no <video> found: open a watch page before running the gate' }))

  const shaka = options?.shaka ?? win?.shaka ?? globalThis.shaka ?? null
  if (!shaka?.Player) {
    checks.push(gateCheck('shaka', 'warn', {
      present: false,
      note: 'no shaka global: the bridge loads Shaka by URL, so this ' +
        'alone is not a failure; player-live is the real signal'
    }))
  } else {
    const detail = {
      present: true,
      version: shaka.version ?? shaka.Player.version ?? null,
      isBrowserSupported: typeof shaka.Player.isBrowserSupported === 'function'
        ? !!shaka.Player.isBrowserSupported() : null
    }
    checks.push(gateCheck('shaka',
      detail.isBrowserSupported === false ? 'fail'
        : detail.isBrowserSupported === true ? 'pass' : 'warn', detail))
    if (probeSupport && typeof shaka.Player.probeSupport === 'function') {
      try {
        const support = await shaka.Player.probeSupport()
        const trueKeys = obj => Object.entries(obj ?? {})
          .filter(([, value]) => value).map(([key]) => key).slice(0, 24)
        checks.push(gateCheck('shaka-probe-support', 'pass', {
          media: trueKeys(support?.media),
          drm: trueKeys(support?.drm),
          note: 'diagnostics only; EME support is not playback proof'
        }))
      } catch (error) {
        checks.push(gateCheck('shaka-probe-support', 'warn',
          { error: gateErrorDetail(error) }))
      }
    } else if (probeSupport) {
      checks.push(gateCheck('shaka-probe-support', 'warn', {
        note: 'probeSupport requested but this shaka build has no ' +
          'Player.probeSupport()'
      }))
    } else {
      // not-run, not manual: the opt-in probe is diagnostics a
      // human may choose, not a manual gate item still owed, so it
      // must not land in manualPending (or outside both surfaces).
      checks.push(gateCheck('shaka-probe-support', 'not-run', {
        note: 'skipped: probeSupport() queries EME and may prompt; ' +
          'rerun with { probeSupport: true } for codec/DRM diagnostics'
      }))
    }
  }

  checks.push(gateCheck('bridge-surface',
    win?.OpenTubeXBridge === OpenTubeXBridge ? 'pass' : 'warn', {
      windowGlobalInstalled: win?.OpenTubeXBridge === OpenTubeXBridge,
      note: 'warn means the module was imported without installing ' +
        'window.OpenTubeXBridge (harness import), not a player failure'
    }))

  const injected = openTubeXHost()?.sabrUmpRequest
  const hookPresent = !!hostSabrUmpHook()
  checks.push(gateCheck('host-sabr-hook',
    hookPresent ? 'pass' : injected != null ? 'fail' : 'warn', {
      injected: hookPresent,
      called: false,
      note: hookPresent
        ? 'presence only; the gate never calls the host hook'
        : injected != null
          ? 'window.OpenTubeXHost.sabrUmpRequest is injected but not a function'
          : 'no injected hook seen; an explicit createPlayer ' +
            'sabrUmpRequest/sabrSegmentRequest would not show here'
    }))

  // Live player status. A snapshot alone can lie (paused === false on
  // a frozen frame), so sampleMs measures the position delta.
  let liveObserved = false
  let externalMountEvidence = null
  let externalPlaybackEvidence = null
  if (!player || typeof player.getState !== 'function') {
    checks.push(gateCheck('player-live', 'warn', {
      attached: !!player,
      note: 'no attached player: open a watch page, let it load, rerun'
    }))
  } else {
    try {
      const first = player.getState()
      const videoFirstTime = video?.currentTime
      const videoFirstSeeking = video?.seeking === true
      let state = first
      let sample = { sampleMs, sampled: false }
      if (sampleMs > 0) {
        const firstVisibility = doc?.visibilityState ?? null
        await new Promise(resolve => setTimeout(resolve, sampleMs))
        state = player.getState()
        const delta = Number.isFinite(state.currentTime) &&
            Number.isFinite(first.currentTime)
          ? state.currentTime - first.currentTime : null
        // Advancing means the position moved at roughly playback
        // speed: a one-frame creep over the whole window is a frozen
        // frame, and a jump far past the window is a seek (or a
        // stub), not observed playback. Allow buffering slack below
        // and timer/rate slack above.
        const rate = Number.isFinite(state.playbackRate) &&
            state.playbackRate > 0 ? state.playbackRate : 1
        const expectedDeltaSec = (sampleMs / 1000) * rate
        // The player's own state is caller-shaped (a stub getState
        // advances on cue), so the page's actual <video> element
        // must advance with it and sit at the same position: a
        // player created on a detached fake element, or attached
        // beside a paused page video, observes no playback here.
        const videoDelta = Number.isFinite(video?.currentTime) &&
            Number.isFinite(videoFirstTime)
          ? video.currentTime - videoFirstTime : null
        // Advancing is not observed playback when nobody can see
        // the element: a display:none, visibility:hidden, opacity:0,
        // 1px, detached, or scrolled-offscreen <video> keeps
        // advancing with a real intrinsic frame, so the live
        // verdict also needs the element rendered at a watchable
        // size inside the viewport. Computed style / viewport
        // bounds are only judged where the host exposes them (a
        // real browser always does; a Node stub may not).
        let rect = null
        try {
          rect = typeof video?.getBoundingClientRect === 'function'
            ? video.getBoundingClientRect() : null
        } catch { rect = null }
        let style = null
        try {
          style = typeof win?.getComputedStyle === 'function' && video
            ? win.getComputedStyle(video) : null
        } catch { style = null }
        const rendered = {
          connected: video?.isConnected === true,
          width: Number.isFinite(rect?.width) ? rect.width : null,
          height: Number.isFinite(rect?.height) ? rect.height : null,
          inViewport: rect && Number.isFinite(win?.innerWidth) &&
              Number.isFinite(win?.innerHeight)
            ? rect.bottom > 0 && rect.right > 0 &&
              rect.top < win.innerHeight && rect.left < win.innerWidth
            : null,
          visibleStyle: style
            ? style.display !== 'none' &&
              style.visibility !== 'hidden' &&
              style.visibility !== 'collapse' &&
              !(Number.parseFloat(style.opacity) === 0)
            : null
        }
        rendered.ok = rendered.connected &&
          rendered.width >= 96 && rendered.height >= 54 &&
          rendered.inViewport !== false &&
          rendered.visibleStyle !== false
        const elementAdvancing = videoDelta != null &&
          videoDelta >= expectedDeltaSec * 0.25 &&
          videoDelta <= expectedDeltaSec * 2 + 0.25 &&
          video.paused === false && video.ended === false &&
          video.seeking !== true &&
          video.readyState >= 3 &&
          video.videoWidth > 0 && video.videoHeight > 0 &&
          Number.isFinite(state.currentTime) &&
          Math.abs(state.currentTime - video.currentTime) <= 1.5
        sample = {
          sampleMs, sampled: true,
          // A seek in progress at either end moves currentTime to
          // its target without playing through the window: the
          // delta then measures the jump, not observed playback,
          // however playback-shaped its size is.
          seeking: first.seeking === true || state.seeking === true ||
            videoFirstSeeking || video?.seeking === true,
          // Visibility is judged at both sample ends, like seeking:
          // the verdict-time check alone lets a page hidden for the
          // whole window earn the live verdict by becoming visible
          // again at the final moment, though nobody observed the
          // playback it measured.
          visibleAtSampleEnds: firstVisibility === 'visible' &&
            doc?.visibilityState === 'visible',
          currentTimeDeltaSec: delta,
          expectedDeltaSec,
          advancing: delta != null &&
            delta >= expectedDeltaSec * 0.25 &&
            delta <= expectedDeltaSec * 2 + 0.25,
          element: {
            currentTimeDeltaSec: videoDelta,
            advancing: elementAdvancing,
            rendered,
            agrees: elementAdvancing && rendered.ok
          }
        }
      }
      const bufferedAheadSec = Array.isArray(state.buffered) &&
          Number.isFinite(state.currentTime)
        ? Math.max(0, ...state.buffered
          .filter(range => Number.isFinite(range?.end))
          .map(range => range.end - state.currentTime), 0)
        : null
      const tracks = {}
      for (const [name, getter] of [
        ['variant', 'getVariantTracks'], ['audio', 'getAudioTracks'],
        ['text', 'getTextTracks']
      ]) {
        try {
          const list = typeof player[getter] === 'function' ? player[getter]() : null
          tracks[name] = Array.isArray(list)
            ? { count: list.length, active: list.find(track => track?.active) ?? null }
            : null
        } catch (error) {
          tracks[name] = { error: gateErrorDetail(error) }
        }
      }
      let stats = null
      try {
        stats = typeof player.getStats === 'function'
          ? pick(player.getStats(), [
            'width', 'height', 'streamBandwidth', 'estimatedBandwidth',
            'decodedFrames', 'droppedFrames', 'playTime', 'bufferingTime',
            'loadLatency'
          ]) : null
      } catch (error) {
        stats = { error: gateErrorDetail(error) }
      }
      const hasVideoFrame = state.videoWidth > 0 && state.videoHeight > 0
      const playing = state.paused === false && state.ended === false &&
        state.readyState >= 3 && Number.isFinite(state.currentTime) &&
        hasVideoFrame && !state.error
      // A single snapshot (sampleMs 0) never earns the live verdict:
      // paused === false on a frozen frame would otherwise read as
      // observed playback. Only a measured advance counts.
      liveObserved = playing && sample.sampled && sample.advancing &&
        sample.seeking !== true && sample.visibleAtSampleEnds === true &&
        sample.element?.agrees === true
      // External evidence for the tiered verdict below: the loaded
      // external source (kind/mimeType only, never the URL) and an
      // advancing position measured over the sample window. A
      // single snapshot is not advancing evidence.
      externalMountEvidence = state.external ?? null
      externalPlaybackEvidence = state.external
        ? {
            advancing: sample.sampled && sample.advancing &&
              sample.seeking !== true &&
              sample.element?.agrees === true,
            isLive: state.isLive === true,
            readyState: state.readyState ?? null,
            error: !!state.error
          }
        : null
      checks.push(gateCheck('player-live',
        state.error ? 'fail' : liveObserved ? 'pass' : 'warn', {
          state, bufferedAheadSec, tracks, stats, sample,
          classification: state.error ? 'error'
            : liveObserved ? 'playing-observed'
            : playing && sample.sampled &&
                sample.currentTimeDeltaSec > sample.expectedDeltaSec * 2 + 0.25
              ? 'position-jumped'
              : playing && sample.sampled && sample.advancing &&
                  sample.seeking
                ? 'seeking-not-playback'
              : playing && sample.sampled && sample.advancing &&
                  sample.visibleAtSampleEnds !== true
                ? 'page-hidden-during-sample'
              : playing && sample.sampled && sample.advancing &&
                  sample.element?.advancing &&
                  sample.element?.rendered?.ok === false
                ? 'video-element-not-rendered'
              : playing && sample.sampled && sample.advancing
                ? 'player-state-not-on-video-element'
              : playing && !sample.sampled ? 'playing-snapshot-not-sampled'
              : playing ? 'not-advancing'
              : sample.sampled && sample.advancing && !hasVideoFrame
                ? 'advancing-without-video-frame'
            : state.isBuffering ? 'buffering'
            : state.manifestType ? 'loaded-not-playing' : 'not-loaded',
          note: sample.sampled
            ? 'advancing is measured over sampleMs, not assumed'
            : 'single snapshot: rerun with { sampleMs: 2000 } to ' +
              'prove the position advances'
        }))
    } catch (error) {
      checks.push(gateCheck('player-live', 'fail', { error: gateErrorDetail(error) }))
    }
  }

  checks.push(await sabrMockCheck())
  // External route (for example a Twitch live stream): always a
  // manual check, whatever tier the evidence reached. An anonymous
  // live fetch, a mount, or an advancing position each prove only
  // their own tier; the human render/playback check is still owed,
  // so this can never turn the report into a pass.
  checks.push(gateCheck('external-route', 'manual', {
    ...externalGateVerdict({
      platform: externalPlatform,
      fetch: externalFetch,
      mount: externalMountEvidence ?? getExternalMount(),
      playback: externalPlaybackEvidence
    }),
    surface: 'plain-web-phone',
    instruction: 'Open the external route at phone width and ' +
      'confirm the player renders and plays (video moving, audio, ' +
      'controls, no horizontal overflow); fetch/mount/advancing ' +
      'evidence above does not replace watching it.'
  }))
  for (const [id, instruction, surface] of GATE_MANUAL_CHECKLIST) {
    checks.push(gateCheck(id, 'manual', { instruction, surface }))
  }

  const summary = {}
  for (const check of checks) summary[check.status] = (summary[check.status] ?? 0) + 1
  const blocked = checks.some(check =>
    check.status === 'fail' || check.status === 'mock-fail')
  return gateJsonValue({
    kind: 'opentubex-browser-gate',
    version: 1,
    generatedAt: new Date().toISOString(),
    // Which page produced this evidence (dist app vs harness page
    // must not be confusable in a copied JSON). Origin + pathname
    // only: query and hash can carry signed or personal values.
    page: {
      origin: typeof win?.location?.origin === 'string'
        ? win.location.origin : null,
      path: typeof win?.location?.pathname === 'string'
        ? win.location.pathname : null
    },
    passed: false,
    overridesUsed,
    // Playback advancing on a desktop window is not the phone gate:
    // the live verdict also needs the phone viewport check above,
    // and no caller-supplied stand-in behind any signal.
    verdict: blocked ? 'blocked'
      : liveObserved && viewportOk && doc?.visibilityState === 'visible'
        ? overridesUsed.length
          ? 'live-playback-observed-with-overrides-manual-pending'
          : 'live-playback-observed-manual-pending'
        : 'ready-for-manual-check',
    note: 'passed is always false here: the manual checklist ' +
      'decides the gate, not this report; plain-web-phone items ' +
      'are provable on a phone browser with a non-SABR source, ' +
      'while the 60-second real SABR watch needs a shell/host ' +
      'hook and cannot be run (or failed) on plain web',
    summary,
    manualPending: checks.filter(check => check.status === 'manual')
      .map(check => check.id),
    surfaces: {
      plainWebPhone: {
        manualPending: checks
          .filter(check => check.status === 'manual' &&
            check.detail?.surface === 'plain-web-phone')
          .map(check => check.id),
        note: 'provable in a phone browser on the plain-web dist, ' +
          'on a playable non-SABR source'
      },
      shellOrHostHook: {
        manualPending: checks
          .filter(check => check.status === 'manual' &&
            check.detail?.surface === 'shell-or-host-hook')
          .map(check => check.id),
        note: 'needs an injected sabrUmpRequest (Tauri shell or ' +
          'explicit host hook); plain web rejects SABR segments ' +
          'with player/sabr-unsupported, which is the expected ' +
          'plain-web outcome, not this item passed or failed'
      }
    },
    checks
  })
}

/**
 * Routes one Rust command JSON string to the attached player.
 * Commands mirror BridgeCommand in opentubex-web player.rs. Unknown
 * commands, malformed JSON and a missing player reject with BridgeError
 * (bridge/invalid-argument, bridge/no-player); a quality/caption pick
 * that matches no track resolves false instead of silently doing nothing.
 */
// Autoplay that cannot wedge the host in Buffering: a rejected
// play() (autoplay policy) retries muted once, and a second
// rejection reports paused so the host shows Play for a real tap.
// Load failures likewise emit an error event, because the host
// dispatch does not observe this promise.
async function tryAutoplay(player) {
  try {
    await player.play()
  } catch (error) {
    if (error?.name === 'NotAllowedError') {
      try {
        player.setMuted(true)
        await player.play()
        return
      } catch { player.setMuted(false) }
    }
    emitEvent('video:pause', { autoplayBlocked: true })
  }
}

// Load and autoplay together, with a watchdog: Shaka's load()
// promise only settles once initial segments arrive, so awaiting
// it before play() leaves a slow relay sitting in Buffering with
// no error and no play attempt. Starting play() alongside lets
// the media element begin the moment data lands; if load has not
// settled in 25s the host gets a visible error instead of an
// endless Loading state.
async function loadWithAutoplay(player, loadPromise, autoplay) {
  let settled = false
  const watchdog = setTimeout(() => {
    if (!settled) {
      emitEvent('error', {
        message: 'Playback is taking too long to start. ' +
          'The instance relay may be slow or unreachable; try again.'
      })
      emitEvent('video:pause', { autoplayBlocked: true })
    }
  }, 25000)
  if (autoplay) tryAutoplay(player)
  try {
    return await loadPromise
  } catch (error) {
    emitEvent('error', { message: error?.message ?? 'Playback load failed' })
    return false
  } finally {
    settled = true
    clearTimeout(watchdog)
  }
}

export async function send(json) {
  let command
  try {
    command = JSON.parse(json)
  } catch (error) {
    throw bridgeFail('bridge/invalid-argument', 'Bridge command is not valid JSON', error)
  }
  if (!command || typeof command.type !== 'string') {
    throw bridgeInvalid('Bridge command needs a string type')
  }
  // The gate must report even when attach failed, so it runs before
  // the no-player rejection; every other command still needs a player.
  if (command.type === 'browserGate') {
    if (command.probeSupport != null && typeof command.probeSupport !== 'boolean') {
      throw bridgeInvalid('probeSupport must be a boolean')
    }
    return browserGate({
      sampleMs: command.sampleMs ?? 0,
      probeSupport: command.probeSupport ?? false,
      externalPlatform: command.externalPlatform ?? null,
      externalFetch: command.externalFetch ?? null
    })
  }
  // External route host mount: mountExternal needs no attached
  // player (it creates and attaches one, or iframes an embed), and
  // unmountExternal must work for an embed, where no player ever
  // attaches. containerId defaults to the external route's host
  // element; shakaUrl defaults as in mountExternalMedia.
  if (command.type === 'mountExternal' || command.type === 'unmountExternal') {
    if (command.type === 'unmountExternal') return unmountExternalMedia()
    requireNonEmptyString(command.url, 'url', 'bridge/invalid-argument')
    if (command.embed != null && typeof command.embed !== 'boolean') {
      throw bridgeInvalid('embed must be a boolean')
    }
    for (const name of ['kind', 'mimeType', 'shakaUrl', 'title', 'containerId']) {
      if (command[name] != null) {
        requireNonEmptyString(command[name], name, 'bridge/invalid-argument')
      }
    }
    if (command.shakaUrl != null && !isLocalShakaUrl(command.shakaUrl.trim())) {
      throw bridgeInvalid(
        'shakaUrl must be the app-local shaka-player.js asset')
    }
    if (command.startTime != null) requireFinite(command.startTime, 'startTime')
    const containerId = command.containerId ?? 'external-media-bridge'
    const container = globalThis.document?.getElementById?.(containerId)
    if (!container) {
      throw bridgeInvalid(
        `mountExternal container #${containerId} is not in the document`)
    }
    return mountExternalMedia({
      container,
      url: command.url,
      kind: command.kind ?? undefined,
      embed: command.embed ?? undefined,
      mimeType: command.mimeType ?? undefined,
      startTime: command.startTime ?? 0,
      autoplay: !!command.autoplay,
      shakaUrl: command.shakaUrl ?? undefined,
      title: command.title ?? undefined
    })
  }
  const player = attachedPlayer
  if (!player) throw bridgeFail('bridge/no-player', 'No player attached to the bridge')
  switch (command.type) {
    case 'load': {
      requireNonEmptyString(command.manifestSrc, 'manifestSrc', 'bridge/invalid-argument')
      if (command.mimeType != null) {
        requireNonEmptyString(command.mimeType, 'mimeType', 'bridge/invalid-argument')
      }
      if (command.startTime != null) requireFinite(command.startTime, 'startTime')
      if (command.autoplay != null && typeof command.autoplay !== 'boolean') {
        throw bridgeInvalid('autoplay must be a boolean')
      }
      return loadWithAutoplay(player, player.load(
        command.manifestSrc, command.startTime ?? 0,
        command.mimeType ?? undefined), command.autoplay)
    }
    case 'loadSabr': {
      // Callbacks cannot cross as JSON: segment/manifest/init-index
      // callbacks are createPlayer options, and the UMP hook may
      // instead be host-injected (setSabrUmpRequest /
      // window.OpenTubeXHost.sabrUmpRequest); the client version and
      // the raw init/index documents (base64, in sabrData or here)
      // ride along as plain data.
      if (command.startTime != null) requireFinite(command.startTime, 'startTime')
      if (command.autoplay != null && typeof command.autoplay !== 'boolean') {
        throw bridgeInvalid('autoplay must be a boolean')
      }
      return loadWithAutoplay(player, player.loadSabr(command.manifest, {
        startTime: command.startTime ?? 0,
        sabrData: command.sabrData ?? null,
        sabrInitIndexDocuments: command.initIndexDocuments ?? undefined,
        innertubeClientVersion: command.innertubeClientVersion ?? undefined,
        // Direct/manifest source the caller already resolved, for
        // the plain-web UMP fetch-rejection fallback; plain data,
        // so it crosses JSON like sabrData does.
        fallbackSource: command.fallbackSource ??
          (command.fallbackUrl != null
            ? { url: command.fallbackUrl, mimeType: command.fallbackMimeType }
            : command.manifestSrc != null
              ? { url: command.manifestSrc, mimeType: command.mimeType }
              : undefined)
        }), command.autoplay)
    }
    case 'updateSabrData': {
      // Rust minted a fresh PO token (or refreshed the session
      // inputs) for the stream already playing: hand it to the
      // live scheme plugin instead of forcing a reload. Plain data
      // only, like loadSabr's sabrData.
      const patch = {}
      for (const name of ['poToken', 'url', 'ustreamerConfig',
        'innertubeClientVersion']) {
        if (command[name] != null) {
          requireNonEmptyString(command[name], name, 'bridge/invalid-argument')
          patch[name] = command[name]
        }
      }
      if (command.clientInfo != null) {
        if (typeof command.clientInfo !== 'object' ||
            Array.isArray(command.clientInfo)) {
          throw bridgeInvalid('clientInfo must be an object')
        }
        patch.clientInfo = command.clientInfo
      }
      if (Object.keys(patch).length === 0) {
        throw bridgeInvalid(
          'updateSabrData needs poToken, url, ustreamerConfig, ' +
          'innertubeClientVersion or clientInfo')
      }
      return player.updateSabrData(patch)
    }
    case 'loadExternal': {
      // Rust BridgeCommand::LoadExternal: { url, embed, mimeType,
      // startTime, autoplay }; kind is accepted too for hosts that
      // name it directly. Embed and unsupported media reject
      // player/external-unsupported from loadExternal, before
      // autoplay or any teardown.
      requireNonEmptyString(command.url, 'url', 'bridge/invalid-argument')
      if (command.embed != null && typeof command.embed !== 'boolean') {
        throw bridgeInvalid('embed must be a boolean')
      }
      if (command.kind != null) {
        requireNonEmptyString(command.kind, 'kind', 'bridge/invalid-argument')
      }
      if (command.mimeType != null) {
        requireNonEmptyString(command.mimeType, 'mimeType', 'bridge/invalid-argument')
      }
      if (command.startTime != null) requireFinite(command.startTime, 'startTime')
      return loadWithAutoplay(player, player.loadExternal(command.url, {
        kind: command.kind ?? undefined,
        embed: command.embed ?? undefined,
        mimeType: command.mimeType ?? undefined,
        startTime: command.startTime ?? 0
      }), command.autoplay)
    }
    case 'startAutoplayCountdown': {
      // Rust owns the next video and the interval; the bridge only
      // runs the timer and reports tick/cancel/complete as events.
      if (command.durationMs != null) requireFinite(command.durationMs, 'durationMs')
      if (command.seconds != null) requireFinite(command.seconds, 'seconds')
      if (command.tickMs != null) requireFinite(command.tickMs, 'tickMs')
      if (command.videoId != null &&
          typeof command.videoId !== 'string') {
        throw bridgeInvalid('videoId must be a string')
      }
      return player.startAutoplayCountdown({
        durationMs: command.durationMs ?? undefined,
        seconds: command.seconds ?? undefined,
        tickMs: command.tickMs ?? undefined,
        videoId: command.videoId ?? undefined
      })
    }
    case 'cancelAutoplayCountdown': {
      if (command.reason != null && typeof command.reason !== 'string') {
        throw bridgeInvalid('reason must be a string')
      }
      return player.cancelAutoplayCountdown(command.reason ?? undefined)
    }
    case 'play': return player.play()
    case 'pause': return player.pause()
    case 'seek': return player.seek(requireFinite(command.seconds, 'seconds'))
    case 'setRate': return player.setPlaybackRate(requireFinite(command.rate, 'rate'))
    case 'setVolume': {
      const volume = Math.min(1, Math.max(0, requireFinite(command.volume, 'volume')))
      player.setVolume(volume)
      if (typeof command.muted === 'boolean') player.setMuted(command.muted)
      return undefined
    }
    case 'setQuality': {
      // Shaka variant ids are manifest-local, never itags, so the
      // pick matches on picture size: the label's height is the
      // short side for portrait video, and 60fps/HDR labels carry
      // more than `${height}p`. Explicit height/fps from Rust win
      // over the parsed label.
      const label = typeof command.qualityLabel === 'string'
        ? command.qualityLabel : ''
      const parsed = /^(\d+)p(\d+)?/.exec(label.trim())
      const height = Number.isFinite(command.height) && command.height > 0
        ? command.height : parsed ? Number(parsed[1]) : null
      if (height == null) return player.setAutoQuality(true)
      const fps = Number.isFinite(command.fps) && command.fps > 0
        ? command.fps : parsed?.[2] ? Number(parsed[2]) : null
      const wantHdr = /\bHDR\b/i.test(label)
      const shortSide = t => Number.isFinite(t.width) && t.width > 0
        ? Math.min(t.width, t.height) : t.height
      // Exact dimensions when Rust sent them (portrait 1080x1920
      // vs landscape 1920x1080 share a short side); the label's
      // height alone matches the short side.
      const exact = Number.isFinite(command.width) && command.width > 0 &&
        Number.isFinite(command.height) && command.height > 0
      const candidates = player.getVariantTracks().filter(t => exact
        ? t.width === command.width && t.height === command.height
        : shortSide(t) === height)
      const score = t =>
        (fps == null || Math.round(t.frameRate ?? 0) === fps ? 2 : 0) +
        (wantHdr === (t.hdr != null && t.hdr !== 'SDR') ? 1 : 0)
      candidates.sort((a, b) =>
        score(b) - score(a) || (b.bandwidth ?? 0) - (a.bandwidth ?? 0))
      const track = candidates[0]
      return track ? player.selectVariantTrack(track.id) : false
    }
    case 'setCaption': {
      const label = command.label || null
      const language = command.language || null
      if (label == null && language == null) {
        return player.selectTextTrack(null)
      }
      const tracks = player.getTextTracks()
      const track =
        tracks.find(t =>
          (label == null || t.label === label) &&
          (language == null || t.language === language)) ??
        // The menu label and the manifest label differ (auto-
        // generated suffixes, translations); language is the key
        // that survives, then label alone.
        (language != null
          ? tracks.find(t => t.language === language) : null) ??
        (label != null ? tracks.find(t => t.label === label) : null)
      if (track) return player.selectTextTrack(track.id)
      // No text track in the manifest (direct/HLS/Invidious DASH):
      // add the caption file Rust picked, then select it.
      if (typeof command.url === 'string' && command.url) {
        const added = await player.addTextTrack(
          command.url, language ?? 'und', 'captions',
          command.mimeType || 'text/vtt', label ?? '')
        if (!added) return false
        if (player.selectTextTrack(added.id)) return true
        const now = player.getTextTracks().find(t =>
          (language != null && t.language === language) ||
          (label != null && t.label === label))
        return now ? player.selectTextTrack(now.id) : false
      }
      return false
    }
    case 'togglePictureInPicture': return player.togglePictureInPicture()
    case 'toggleFullscreen': return player.toggleFullscreen()
    case 'stop': return player.unload()
    default: throw bridgeInvalid(`Unknown bridge command: ${command.type}`)
  }
}

export const OpenTubeXBridge = {
  BridgeError, SABR_MANIFEST_MIME_TYPE, SabrManifestParser,
  createSabrSchemePlugin, createSabrInitIndexResolver, parseSabrUmpResponse,
  parseSabrSegmentIndex, parseSabrLiveHead,
  setupSabr, setSabrUmpRequest, createWebSabrUmpRequest,
  createPlayer, createExtractor,
  mintPoToken, mintFromAttestation, poTokenValidForSecs, discardAttestation,
  schedulePoTokenRemint, cancelPoTokenRemint,
  attachPlayer, onEvent, emitEvent, send, browserGate, externalGateVerdict,
  mountExternalMedia, unmountExternalMedia, getExternalMount
}

if (typeof window !== 'undefined') window.OpenTubeXBridge = OpenTubeXBridge
