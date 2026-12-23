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
  'timeupdate', 'ratechange', 'volumechange', 'loadedmetadata', 'error'
]

// YouTube SABR (server ABR) has no DASH/HLS manifest and Shaka has no
// built-in SABR parser: the app feeds Shaka a JSON manifest under this
// MIME type (SabrManifestParser) and serves segments through a custom
// scheme plugin (SabrSchemePlugin). The bridge hosts that registration
// itself (setupSabr below); building the Shaka manifest, fetching a
// real SABR segment and supplying the raw init/index documents stay
// with the host/Rust callbacks and plain data it forwards to, because
// the googlevideo protocol code is not bundled here. Without them the
// hosted plugins fail with player/sabr-unsupported instead of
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
  'audioBandwidth', 'codecs', 'videoCodec', 'audioCodec', 'frameRate',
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
  buffered: bufferedView(video)
})

/**
 * Structured bridge failure. `code` is stable for Rust to match on;
 * JSON.stringify yields exactly { name, code, message }.
 * Codes: extractor/* (library-missing, library-invalid, init-failed,
 * invalid-argument, po-token-failed, request-failed, no-player),
 * player/* (library-missing, library-invalid, invalid-argument,
 * init-failed, operation-failed, destroyed, sabr-unsupported),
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
// unregisters both on cleanup. The two pieces that need the real
// protocol are callbacks, never reimplemented here:
//   parseManifest(manifestData, { uri, config, playerInterface })
//     -> a shaka.extern.Manifest (or supply sabrManifestParser, a
//     factory for a real parser class, instead)
//   segmentRequest(request, { signal, progressUpdated })
//     -> segment bytes / { data, uri?, headers?, timeMs? }
//     (or supply sabrSchemePlugin, a ready Shaka scheme plugin)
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

const sabrUnsupported = message => bridgeFail('player/sabr-unsupported', message)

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
    return {
      formatId: url.searchParams.get('formatId'),
      isInit: url.searchParams.has('init'),
      streamKind: url.host || url.pathname.replace(/^\//, '') || null
    }
  } catch {
    return { formatId: null, isInit: false, streamKind: null }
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

/**
 * Thin Shaka manifest parser for the SABR JSON manifest. It decodes
 * the data: URI Rust built (or fetches the manifest through Shaka's
 * networking engine), validates the shape, and delegates building the
 * Shaka manifest to parseManifest. With no delegate it rejects
 * player/sabr-unsupported: a segment scheme alone cannot invent
 * variants, segment indexes or a presentation timeline.
 */
export class SabrManifestParser {
  constructor({
    manifestData = null, parseManifest = null, initIndexRequest = null,
    initIndexDocuments = null, requestInitIndex = null, sabrData = null,
    hasInitIndexSource = null
  } = {}) {
    this._manifestData = manifestData
    this._parseManifest = parseManifest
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
    if (!this._parseManifest) {
      throw sabrUnsupported(
        `SABR manifest for scheme ${manifestData.scheme ?? '(unknown)'} received, ` +
        'but no host/Rust manifest parser was supplied ' +
        '(options.sabrManifestParser, options.parseSabrManifest or options.sabrSetup)' +
        (this._hasInitIndexSource
          ? '; raw init/index documents alone cannot build variants or a timeline'
          : ''))
    }
    // The manifest builder gets the raw init/index documents through
    // requestInitIndex(format): the documents Rust handed over, or
    // the host callback, shared and cached with the scheme plugin.
    const requestInitIndex = (format, options) => this._requestInitIndex(
      typeof format === 'object' && format !== null && !format.format
        ? { format, scheme: manifestData.scheme }
        : format,
      options)
    return this._parseManifest(manifestData, {
      uri, config: this._config, playerInterface,
      requestInitIndex, hasInitIndexSource: this._hasInitIndexSource
    })
  }

  stop() {
    this._config = null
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

/**
 * The bridge's Shaka scheme plugin for one SABR stream. Every segment
 * request Shaka makes on sabrData.scheme is forwarded as plain data
 * to segmentRequest (the host/Rust callback) with the SABR session
 * inputs and the injected client version; the callback's bytes become
 * the Shaka response. Without a callback each request rejects
 * player/sabr-unsupported. Returns a Shaka AbortableOperation when
 * the shaka instance provides one, else a plain { promise, abort }.
 */
export function createSabrSchemePlugin(sabrData, {
  segmentRequest = null, innertubeClientVersion = null, shaka = null,
  initIndexRequest = null, initIndexDocuments = null,
  requestInitIndex = null, manifestData = null, hasInitIndexSource = null
} = {}) {
  const data = withClientVersion(sabrData, innertubeClientVersion)
  const ownInitIndex = requestInitIndex ? null : createSabrInitIndexResolver({
    documents: initIndexDocuments ?? data.initIndexDocuments ?? null,
    initIndexRequest, manifestData, sabrData: data
  })
  const resolveInitIndex = requestInitIndex ?? ownInitIndex.resolve
  const initIndexAvailable = hasInitIndexSource ??
    (requestInitIndex ? true : ownInitIndex.hasSource)
  const plugin = (uri, request, requestType, progressUpdated) => {
    const controller = new AbortController()
    let rejectAbort
    const aborted = new Promise((_resolve, reject) => { rejectAbort = reject })
    const promise = (async () => {
      const startedAt = Date.now()
      const { formatId, isInit, streamKind } = parseSabrUri(uri)
      // Shaka's manifest parser asks for `&init` first: answer from
      // the raw init/index document Rust/host supplied when there is
      // one (the full document, as the app's init cache returns; the
      // parser slices init/index by range). Without a document
      // source the segment callback still gets the request.
      if (isInit && initIndexAvailable) {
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
      }
      if (!segmentRequest) {
        throw sabrUnsupported(
          `SABR ${isInit ? 'init/index' : 'segment'} request on scheme ${data.scheme} ` +
          'has no host/Rust callback (options.sabrSegmentRequest' +
          (isInit ? ', sabrData.initIndexDocuments or options.sabrInitIndexRequest' : '') +
          ' or options.sabrSetup)')
      }
      const headers = { ...(request?.headers ?? {}) }
      if (data.innertubeClientVersion) {
        headers['X-Youtube-Client-Version'] = data.innertubeClientVersion
      }
      let result
      try {
        result = await Promise.race([
          segmentRequest({
            scheme: data.scheme,
            uri,
            formatId,
            isInit,
            streamKind,
            url: data.url,
            method: request?.method ?? 'GET',
            headers,
            body: request?.body ?? null,
            requestType: requestType ?? null,
            innertubeClientVersion: data.innertubeClientVersion ?? null,
            clientInfo: data.clientInfo ?? null,
            poToken: data.poToken ?? null,
            ustreamerConfig: data.ustreamerConfig ?? null,
            sabrData: data
          }, { signal: controller.signal, progressUpdated }),
          aborted
        ])
      } catch (error) {
        if (error instanceof BridgeError) throw error
        throw bridgeFail('player/operation-failed',
          'SABR segment request failed', error)
      }
      if (result == null) {
        throw sabrUnsupported(`SABR segment request for ${uri} returned nothing`)
      }
      return {
        uri: result.uri ?? uri,
        originalUri: uri,
        data: await segmentDataBuffer(result, uri),
        headers: result.headers ?? {},
        timeMs: result.timeMs ?? (Date.now() - startedAt),
        fromCache: false
      }
    })()
    const abort = () => {
      controller.abort()
      rejectAbort(bridgeFail('player/operation-failed', 'SABR segment request aborted'))
    }
    const AbortableOperation = shaka?.util?.AbortableOperation
    return typeof AbortableOperation === 'function'
      ? new AbortableOperation(promise, abort)
      : { promise, abort }
  }
  // Standalone cleanup: abort in-flight init/index requests and drop
  // the document cache (setupSabr's cleanup does this for the shared
  // resolver it hosts).
  plugin.cleanup = () => ownInitIndex?.dispose()
  return plugin
}

/**
 * Registers the SABR manifest parser and scheme plugin for sabrData
 * on `shaka` and returns { cleanup, scheme, sabrData } with the
 * client version injected. cleanup unregisters both (when the shaka
 * build exposes the unregister calls) and is idempotent.
 * Options: segmentRequest, parseManifest, sabrManifestParser (parser
 * factory), sabrSchemePlugin (ready scheme plugin), manifestData
 * (the JSON manifest, so the parser need not decode the data: URI),
 * innertubeClientVersion, initIndexRequest / initIndexDocuments
 * (raw init/index documents for the parser and the scheme plugin,
 * shared and cached; documents also read from
 * sabrData.initIndexDocuments). cleanup also aborts in-flight
 * init/index requests and drops their cache.
 */
export function setupSabr(shaka, sabrData, options = {}) {
  const {
    segmentRequest = null, parseManifest = null, sabrManifestParser = null,
    sabrSchemePlugin = null, manifestData = null, innertubeClientVersion = null,
    initIndexRequest = null, initIndexDocuments = null
  } = options ?? {}
  for (const [value, name] of [
    [segmentRequest, 'sabrSegmentRequest'], [parseManifest, 'parseSabrManifest'],
    [sabrManifestParser, 'sabrManifestParser'], [sabrSchemePlugin, 'sabrSchemePlugin'],
    [initIndexRequest, 'sabrInitIndexRequest']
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
  const parserFactory = sabrManifestParser ??
    (() => new SabrManifestParser({
      manifestData, parseManifest, requestInitIndex: initIndex.resolve,
      hasInitIndexSource: initIndex.hasSource, sabrData: data
    }))
  registerParser.call(shaka.media.ManifestParser, SABR_MANIFEST_MIME_TYPE, parserFactory)
  try {
    registerScheme.call(shaka.net.NetworkingEngine, data.scheme,
      sabrSchemePlugin ?? createSabrSchemePlugin(data, {
        segmentRequest, shaka, manifestData,
        requestInitIndex: initIndex.resolve,
        hasInitIndexSource: initIndex.hasSource
      }))
  } catch (error) {
    initIndex.dispose()
    shaka.media.ManifestParser.unregisterParserByMime?.(SABR_MANIFEST_MIME_TYPE)
    throw bridgeFail('player/operation-failed', 'SABR scheme registration failed', error)
  }
  let cleanedUp = false
  return {
    scheme: data.scheme,
    sabrData: data,
    requestInitIndex: initIndex.resolve,
    hasInitIndexSource: initIndex.hasSource,
    cleanup() {
      if (cleanedUp) return
      cleanedUp = true
      initIndex.dispose()
      try { shaka.net.NetworkingEngine.unregisterScheme?.(data.scheme) } catch { /* gone */ }
      try {
        shaka.media.ManifestParser.unregisterParserByMime?.(SABR_MANIFEST_MIME_TYPE)
      } catch { /* gone */ }
    }
  }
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
 * after it. load/unload/play/pause/seek after destroy reject or throw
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
 * @param {Function} [options.sabrSegmentRequest] host/Rust SABR segment
 *   callback for the bridge-hosted scheme plugin:
 *   (request, { signal, progressUpdated }) => bytes | { data, ... }.
 *   Without it (and without sabrSchemePlugin/sabrSetup) segment
 *   requests reject player/sabr-unsupported.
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
 * @param {string} [options.innertubeClientVersion] Innertube session
 *   client version from the bridge config; also read from
 *   options.config.innertubeClientVersion (stripped before Shaka
 *   configure). Injected into sabrData.clientInfo.clientVersion and
 *   into forwarded segment requests. The bridge runs the
 *   SABR cleanup on the next load/loadSabr, on unload, on destroy, and
 *   when the SABR load fails.
 */
const playersByVideo = new WeakMap()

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
    sabrSetup, sabrSegmentRequest, parseSabrManifest, sabrManifestParser,
    sabrSchemePlugin, sabrInitIndexRequest, sabrInitIndexDocuments,
    innertubeClientVersion, timeupdateIntervalMs = 250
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
  requireFunction(parseSabrManifest, 'parseSabrManifest', 'player/invalid-argument')
  requireFunction(sabrManifestParser, 'sabrManifestParser', 'player/invalid-argument')
  requireFunction(sabrSchemePlugin, 'sabrSchemePlugin', 'player/invalid-argument')
  requireFunction(sabrInitIndexRequest, 'sabrInitIndexRequest', 'player/invalid-argument')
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
  const teardownSabr = () => {
    const cleanup = sabrCleanup
    sabrCleanup = null
    try {
      if (typeof cleanup === 'function') cleanup()
      else cleanup?.cleanup?.()
    } catch { /* scheme already gone; the next load surfaces real errors */ }
  }

  const api = {
    /** Load a DASH/HLS manifest (or a progressive file). startTime in seconds. */
    async load(url, startTime = null, mimeType = undefined) {
      requireNonEmptyString(url, 'url', 'player/invalid-argument')
      assertAlive()
      teardownSabr()
      try {
        return await player.load(url, startTime, mimeType)
      } catch (error) {
        if (error instanceof BridgeError) throw error
        throw bridgeFail('player/operation-failed', 'Shaka load failed', error)
      }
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
     * sabrSegmentRequest / parseSabrManifest / sabrInitIndexRequest
     * callbacks from createPlayer, overridable per load here (raw
     * init/index documents also ride in sabrData.initIndexDocuments
     * or sabrInitIndexDocuments); a legacy sabrSetup
     * still registers everything itself instead. The bridge config's
     * innertubeClientVersion (or a per-load one) is injected into
     * sabrData.clientInfo and forwarded segment requests. Without
     * sabrData the host must already have registered the parser and
     * scheme itself. This only wires the plugins up: whether the
     * SABR session then plays is Shaka's and YouTube's answer, and no
     * test here proves real YouTube playback.
     */
    async loadSabr(manifest, {
      startTime = null, sabrData = null, sabrSegmentRequest: loadSegmentRequest,
      parseSabrManifest: loadParseManifest,
      sabrInitIndexRequest: loadInitIndexRequest,
      sabrInitIndexDocuments: loadInitIndexDocuments,
      innertubeClientVersion: loadClientVersion
    } = {}) {
      const bad = message => invalidArgument(message, 'player/invalid-argument')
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
      requireFunction(loadParseManifest, 'parseSabrManifest', 'player/invalid-argument')
      requireFunction(loadInitIndexRequest, 'sabrInitIndexRequest',
        'player/invalid-argument')
      assertAlive()
      teardownSabr()
      if (sabrData != null) {
        const clientVersion = loadClientVersion ?? bridgeClientVersion
        try {
          sabrCleanup = sabrSetup
            ? await sabrSetup(withClientVersion(sabrData, clientVersion), {
              shaka, player, video,
              getManifest: () => player.getManifest?.() ?? null,
              initIndexRequest: loadInitIndexRequest ?? sabrInitIndexRequest ?? null,
              initIndexDocuments: loadInitIndexDocuments ??
                sabrInitIndexDocuments ?? sabrData.initIndexDocuments ?? null
            }) ?? null
            : setupSabr(shaka, sabrData, {
              segmentRequest: loadSegmentRequest ?? sabrSegmentRequest,
              parseManifest: loadParseManifest ?? parseSabrManifest,
              sabrManifestParser,
              sabrSchemePlugin,
              initIndexRequest: loadInitIndexRequest ?? sabrInitIndexRequest,
              initIndexDocuments: loadInitIndexDocuments ?? sabrInitIndexDocuments,
              manifestData: manifest,
              innertubeClientVersion: clientVersion
            })
        } catch (error) {
          if (error instanceof BridgeError) throw error
          throw bridgeFail('player/operation-failed', 'SABR setup failed', error)
        }
      }
      const uri = `data:${SABR_MANIFEST_MIME_TYPE},${encodeURIComponent(JSON.stringify(manifest))}`
      try {
        return await player.load(uri, startTime, SABR_MANIFEST_MIME_TYPE)
      } catch (error) {
        teardownSabr()
        if (error instanceof BridgeError) throw error
        throw bridgeFail('player/operation-failed', 'Shaka SABR load failed', error)
      }
    },
    async unload() {
      assertAlive()
      teardownSabr()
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
        teardownSabr()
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

    play: () => { assertAlive(); return video.play() },
    pause: () => { assertAlive(); return video.pause() },
    seek: seconds => { assertAlive(); video.currentTime = seconds },
    setVolume: volume => { video.volume = volume },
    setMuted: muted => { video.muted = muted },
    setPlaybackRate: rate => { video.playbackRate = rate },
    setLoop: loop => { video.loop = loop },
    retryStreaming: () => player.retryStreaming(),
    goToLive: () => player.goToLive(),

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
        manifestType: player.getManifestType()
      }
    },

    getVariantTracks: () => player.getVariantTracks().map(variantView),
    /** Manual quality pick; also turns ABR off, as selectVariantTrack implies. */
    selectVariantTrack(id, clearBuffer = false) {
      const track = byId(player.getVariantTracks(), id)
      if (track) player.selectVariantTrack(track, clearBuffer)
      return !!track
    },
    setAutoQuality: enabled => player.configure({ abr: { enabled } }),

    getAudioTracks: () => player.getAudioTracks().map(audioView),
    selectAudioTrack(id) {
      const track = byId(player.getAudioTracks(), id)
      if (track) player.selectAudioTrack(track)
      return !!track
    },

    getTextTracks: () => player.getTextTracks().map(textView),
    /** id null turns captions off. Unknown id is a no-op returning
     *  false; it must not fall through to selectTextTrack(null). */
    selectTextTrack(id) {
      if (id == null) {
        player.selectTextTrack(null)
        return true
      }
      const track = byId(player.getTextTracks(), id)
      if (track) player.selectTextTrack(track)
      return !!track
    },
    /** Adds an external caption track; resolves to its plain view. */
    async addTextTrack(url, language, kind = 'subtitles', mimeType = 'text/vtt', label = '') {
      requireNonEmptyString(url, 'url', 'player/invalid-argument')
      requireNonEmptyString(language, 'language', 'player/invalid-argument')
      try {
        return textView(await player.addTextTrackAsync(url, language, kind, mimeType, null, label))
      } catch (error) {
        throw bridgeFail('player/operation-failed', 'Shaka addTextTrack failed', error)
      }
    },
    setSubtitleDelay: seconds => player.configure('textDisplayer.subtitleDelay', seconds),

    /** Escape hatch for the configure() calls the renderer made (abr
     *  restrictions, streaming, textDisplayer). Config shape is Shaka's;
     *  the values are decided in Rust. */
    configure: (pathOrConfig, value) => player.configure(pathOrConfig, value),
    getConfiguration: () => player.getConfiguration(),
    getStats: () => player.getStats()
  }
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
    [globalName, 'globalName'], [youtubeiUrl, 'youtubeiUrl'], [poToken, 'poToken']
  ]) {
    if (value != null) requireNonEmptyString(value, name)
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
    try {
      return await poHook.fn.call(poHook.thisArg, videoId, { context: session.context }) ?? null
    } catch (error) {
      throw bridgeFail('extractor/po-token-failed', 'PO token hook failed', error)
    }
  }

  /** Raw Innertube call: execute('/player', { videoId, client, ... }). */
  const execute = async (endpoint, payload = {}) => {
    requireNonEmptyString(endpoint, 'endpoint')
    try {
      return (await session.actions.execute(endpoint, { parse: false, ...payload }))?.data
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

const PO_REQUEST_TIMEOUT_MS = 10_000
const PO_RUN_BUDGET_MS = 25_000

async function poRequest(deadline, url, init, read) {
  const controller = new AbortController()
  let timer
  const timeout = new Promise((_resolve, reject) => {
    timer = setTimeout(() => {
      controller.abort()
      reject(new Error(`BotGuard request to ${new URL(url).host} timed out`))
    }, Math.max(0, Math.min(PO_REQUEST_TIMEOUT_MS, deadline - Date.now())))
  })
  try {
    return await Promise.race([fetch(url, { ...init, signal: controller.signal }).then(read), timeout])
  } finally {
    clearTimeout(timer)
  }
}

/**
 * Runs BotGuard and mints a content-bound PO token for videoId.
 * @param {object} options
 * @param {{botguard: string, utils: string, webpo: string}} options.bgutilsUrls
 *   URLs of the bgutils-js subpath builds the app ships
 * @param {string} options.videoId
 * @param {object} options.context Innertube session context (extractor.getContext())
 * @param {object} options.initialAttestationData attestation data from the watch page
 * @param {object} options.ytConfig watch page yt config (BotGuard reads EVENT_ID)
 * @returns {Promise<string>} the PO token; later tokens via mintFromAttestation()
 */
async function mintPoTokenInner(options = {}) {
  const { bgutilsUrls, videoId, context, initialAttestationData, ytConfig } = options ?? {}
  const poInvalid = message => invalidArgument(message, 'po-token/invalid-argument')
  requireNonEmptyString(videoId, 'videoId', 'po-token/invalid-argument')
  for (const key of ['botguard', 'utils', 'webpo']) {
    requireNonEmptyString(bgutilsUrls?.[key], `bgutilsUrls.${key}`, 'po-token/invalid-argument')
  }
  if (!context || typeof context !== 'object') throw poInvalid('context must be an object')
  if (!initialAttestationData?.R || typeof initialAttestationData.R !== 'object') {
    throw poInvalid('initialAttestationData.R must be an object')
  }
  if (!ytConfig || typeof ytConfig !== 'object') throw poInvalid('ytConfig must be an object')
  if (typeof window === 'undefined') {
    throw bridgeFail('po-token/mint-failed',
      'PO-token minting needs a window in an isolated webview/session')
  }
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
  if (typeof BotGuardClient?.create !== 'function' || typeof buildURL !== 'function' ||
      GOOG_API_KEY == null || typeof WebPoMinter?.create !== 'function') {
    throw bridgeFail('po-token/library-invalid',
      'bgutils-js modules are missing BotGuardClient, buildURL/GOOG_API_KEY or WebPoMinter')
  }
  const deadline = Date.now() + PO_RUN_BUDGET_MS
  const requestKey = 'O43z0dpjhgX20SCx4KAo'

  let challengeData = initialAttestationData.R
  if (!challengeData.bgChallenge) throw bridgeFail('po-token/challenge-failed', 'Failed to get BotGuard challenge')
  let interpreterUrl = challengeData.bgChallenge.interpreterUrl?.privateDoNotAccessOrElseTrustedResourceUrlWrappedValue

  if (!interpreterUrl) {
    challengeData = await poRequest(deadline,
      'https://www.youtube.com/youtubei/v1/att/get?prettyPrint=false&alt=json',
      {
        method: 'POST',
        credentials: 'omit',
        headers: {
          Accept: '*/*',
          'Content-Type': 'application/json',
          'X-Goog-Visitor-Id': context.client.visitorData,
          'X-Youtube-Client-Version': context.client.clientVersion,
          'X-Youtube-Client-Name': '1'
        },
        body: JSON.stringify({ engagementType: 'ENGAGEMENT_TYPE_UNBOUND', eacrToken: initialAttestationData.T, context })
      },
      async response => {
        if (!response.ok) throw new Error(`Request to ${response.url} failed with status ${response.status}\n${await response.text()}`)
        return response.json()
      })
    if (!challengeData.bgChallenge) throw bridgeFail('po-token/challenge-failed', 'Failed to get BotGuard challenge')
    interpreterUrl = challengeData.bgChallenge.interpreterUrl.privateDoNotAccessOrElseTrustedResourceUrlWrappedValue
  }
  if (interpreterUrl.startsWith('//')) interpreterUrl = `https:${interpreterUrl}`

  const interpreterJavascript = await poRequest(deadline, interpreterUrl, {}, response => response.text())
  if (!interpreterJavascript) throw bridgeFail('po-token/challenge-failed', 'Could not load BotGuard interpreter')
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
  const botGuardResponse = await botGuard.snapshot({ webPoSignalOutput }, 10_000)

  const response = await poRequest(deadline, buildURL('GenerateIT', true), {
    method: 'POST',
    credentials: 'omit',
    headers: {
      'content-type': 'application/json+protobuf',
      'x-goog-api-key': GOOG_API_KEY,
      'x-user-agent': 'grpc-web-javascript/0.1'
    },
    body: JSON.stringify([requestKey, botGuardResponse])
  }, r => r.json())
  if (typeof response[0] !== 'string') throw bridgeFail('po-token/mint-failed', 'Could not get integrity token')

  poMinter = await WebPoMinter.create({ integrityToken: response[0] }, webPoSignalOutput)
  poValidForSecs = Math.max(0, Number(response[1]) - (Number(response[2]) || 0)) || 0
  return poMinter.mintAsWebsafeString(videoId)
}

/**
 * mintPoTokenInner with every failure coded: plain errors from the
 * BotGuard run, its requests or the interpreter become
 * po-token/mint-failed instead of leaking raw.
 */
export async function mintPoToken(options = {}) {
  try {
    return await mintPoTokenInner(options)
  } catch (error) {
    if (error instanceof BridgeError) throw error
    throw bridgeFail('po-token/mint-failed', 'PO-token minting failed', error)
  }
}

/** Mints from the current attestation without a BotGuard run; null if none. */
export async function mintFromAttestation(videoId) {
  requireNonEmptyString(videoId, 'videoId', 'po-token/invalid-argument')
  if (!poMinter) return null
  try {
    return await poMinter.mintAsWebsafeString(videoId)
  } catch (error) {
    throw bridgeFail('po-token/mint-failed', 'Minting from attestation failed', error)
  }
}

/** Seconds the current attestation stays valid, from the last mintPoToken. */
export const poTokenValidForSecs = () => poValidForSecs

/** Drops the attestation (e.g. after a proxy/IP change). */
export function discardAttestation() {
  poMinter = null
  poValidForSecs = 0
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

const bridgeInvalid = message => invalidArgument(message, 'bridge/invalid-argument')

function requireFinite(value, name) {
  if (typeof value !== 'number' || !Number.isFinite(value)) {
    throw bridgeInvalid(`${name} must be a finite number`)
  }
  return value
}

/**
 * Routes one Rust command JSON string to the attached player.
 * Commands mirror BridgeCommand in opentubex-web player.rs. Unknown
 * commands, malformed JSON and a missing player reject with BridgeError
 * (bridge/invalid-argument, bridge/no-player); a quality/caption pick
 * that matches no track resolves false instead of silently doing nothing.
 */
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
  const player = attachedPlayer
  if (!player) throw bridgeFail('bridge/no-player', 'No player attached to the bridge')
  switch (command.type) {
    case 'load': {
      requireNonEmptyString(command.manifestSrc, 'manifestSrc', 'bridge/invalid-argument')
      if (command.mimeType != null) {
        requireNonEmptyString(command.mimeType, 'mimeType', 'bridge/invalid-argument')
      }
      const loaded = await player.load(
        command.manifestSrc, command.startTime ?? 0, command.mimeType ?? undefined)
      if (command.autoplay) await player.play()
      return loaded
    }
    case 'loadSabr': {
      // Callbacks cannot cross as JSON: segment/manifest/init-index
      // callbacks are createPlayer options; the client version and
      // the raw init/index documents (base64, in sabrData or here)
      // ride along as plain data.
      const loaded = await player.loadSabr(command.manifest, {
        startTime: command.startTime ?? 0,
        sabrData: command.sabrData ?? null,
        sabrInitIndexDocuments: command.initIndexDocuments ?? undefined,
        innertubeClientVersion: command.innertubeClientVersion ?? undefined
      })
      if (command.autoplay) await player.play()
      return loaded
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
      if (command.itag == null && command.qualityLabel == null) {
        return player.setAutoQuality(true)
      }
      const track = player.getVariantTracks().find(t =>
        (command.itag != null && t.id === command.itag) ||
        (command.qualityLabel != null && `${t.height}p` === command.qualityLabel))
      return track ? player.selectVariantTrack(track.id) : false
    }
    case 'setCaption': {
      if (command.label == null && command.language == null) {
        return player.selectTextTrack(null)
      }
      const track = player.getTextTracks().find(t =>
        (command.label == null || t.label === command.label) &&
        (command.language == null || t.language === command.language))
      return track ? player.selectTextTrack(track.id) : false
    }
    case 'stop': return player.unload()
    default: throw bridgeInvalid(`Unknown bridge command: ${command.type}`)
  }
}

export const OpenTubeXBridge = {
  BridgeError, SABR_MANIFEST_MIME_TYPE, SabrManifestParser,
  createSabrSchemePlugin, createSabrInitIndexResolver, setupSabr,
  createPlayer, createExtractor,
  mintPoToken, mintFromAttestation, poTokenValidForSecs, discardAttestation,
  attachPlayer, onEvent, emitEvent, send
}

if (typeof window !== 'undefined') window.OpenTubeXBridge = OpenTubeXBridge
