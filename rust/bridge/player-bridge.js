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

function errorView(error) {
  if (!error || typeof error !== 'object') return { message: String(error) }
  return pick(error, ['severity', 'category', 'code', 'data', 'message'])
}

/**
 * Structured bridge failure. `code` is stable for Rust to match on;
 * JSON.stringify yields exactly { name, code, message }.
 * Codes: extractor/* (library-missing, library-invalid, init-failed,
 * invalid-argument, po-token-failed, request-failed, no-player),
 * player/* (library-missing, library-invalid, invalid-argument,
 * init-failed, operation-failed), po-token/* (invalid-argument,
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

/**
 * Creates a Shaka player bound to a <video> element.
 * Mirrors the surface FtShakaVideoPlayer.vue uses; policy stays in Rust.
 * @param {object} options
 * @param {string} options.shakaUrl URL of the shaka-player ESM build the app ships
 * @param {HTMLVideoElement} options.video
 * @param {object} [options.config] passed to player.configure() before load
 * @param {(type: string, detail: object) => void} [options.onEvent]
 *   receives every player and video event listed in README.md
 * @param {Function} [options.requestFilter] shaka networking request filter,
 *   supplied by Rust: (type, request) => void | Promise<void>
 * @param {Function} [options.responseFilter] shaka networking response filter,
 *   supplied by Rust: (type, response) => void | Promise<void>
 */
export async function createPlayer(options = {}) {
  const { shakaUrl, video, config, onEvent, requestFilter, responseFilter } = options ?? {}
  requireNonEmptyString(shakaUrl, 'shakaUrl', 'player/invalid-argument')
  if (!video || typeof video.addEventListener !== 'function' ||
      typeof video.removeEventListener !== 'function' ||
      typeof video.play !== 'function' || typeof video.pause !== 'function') {
    throw invalidArgument('video must be a media element', 'player/invalid-argument')
  }
  requireFunction(onEvent, 'onEvent', 'player/invalid-argument')
  requireFunction(requestFilter, 'requestFilter', 'player/invalid-argument')
  requireFunction(responseFilter, 'responseFilter', 'player/invalid-argument')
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
    if (config) player.configure(config)
  } catch (error) {
    try { await player?.destroy() } catch { /* already failing */ }
    throw bridgeFail('player/init-failed', 'Shaka player init failed', error)
  }

  const emit = (type, detail = {}) => { try { onEvent?.(type, detail) } catch { /* Rust side gone */ } }
  const disposers = []
  for (const type of PLAYER_EVENTS) {
    const handler = event => emit(type, type === 'error'
      ? { error: errorView(event.detail) }
      : pick(event, ['buffering']))
    player.addEventListener(type, handler)
    disposers.push(() => player.removeEventListener(type, handler))
  }
  for (const type of VIDEO_EVENTS) {
    const handler = () => emit(`video:${type}`, type === 'error' ? { error: errorView(video.error) } : {})
    video.addEventListener(type, handler)
    disposers.push(() => video.removeEventListener(type, handler))
  }

  const engine = player.getNetworkingEngine()
  if (requestFilter) engine.registerRequestFilter(requestFilter)
  if (responseFilter) engine.registerResponseFilter(responseFilter)
  const onRetry = ({ error }) => emit('retry', { error: errorView(error) })
  engine.addEventListener('retry', onRetry)
  disposers.push(() => engine.removeEventListener('retry', onRetry))

  const byId = (tracks, id) => tracks.find(track => track.id === id) ?? null

  return {
    /** Load a DASH/HLS manifest (or a progressive file). startTime in seconds. */
    async load(url, startTime = null, mimeType = undefined) {
      requireNonEmptyString(url, 'url', 'player/invalid-argument')
      try {
        return await player.load(url, startTime, mimeType)
      } catch (error) {
        throw bridgeFail('player/operation-failed', 'Shaka load failed', error)
      }
    },
    async unload() {
      try {
        return await player.unload()
      } catch (error) {
        throw bridgeFail('player/operation-failed', 'Shaka unload failed', error)
      }
    },
    async destroy() {
      disposers.forEach(dispose => dispose())
      try {
        await player.destroy()
      } catch (error) {
        throw bridgeFail('player/operation-failed', 'Shaka destroy failed', error)
      }
    },

    play: () => video.play(),
    pause: () => video.pause(),
    seek: seconds => { video.currentTime = seconds },
    setVolume: volume => { video.volume = volume },
    setMuted: muted => { video.muted = muted },
    setPlaybackRate: rate => { video.playbackRate = rate },
    setLoop: loop => { video.loop = loop },
    retryStreaming: () => player.retryStreaming(),
    goToLive: () => player.goToLive(),

    /** Snapshot of everything the renderer read off player + video element. */
    getState() {
      const buffered = []
      for (let i = 0; i < video.buffered.length; i++) {
        buffered.push({ start: video.buffered.start(i), end: video.buffered.end(i) })
      }
      return {
        currentTime: video.currentTime,
        duration: video.duration,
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
        buffered,
        seekRange: player.seekRange(),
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
  ['loudness_db', 'loudnessDb'], ['language', 'language']
]

function formatView(format) {
  const view = {}
  for (const [from, to] of FORMAT_FIELDS) {
    if (format?.[from] !== undefined) view[to] = format[from]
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
    globalObject: window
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
      const loaded = await player.load(command.manifestSrc, command.startTime ?? 0)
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
  BridgeError, createPlayer, createExtractor, mintPoToken, mintFromAttestation,
  poTokenValidForSecs, discardAttestation, attachPlayer, onEvent, emitEvent, send
}

if (typeof window !== 'undefined') window.OpenTubeXBridge = OpenTubeXBridge
