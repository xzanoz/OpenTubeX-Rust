// OpenTubeX thin JS bridge (phase 7). The ONLY JavaScript that stays in the
// Rust port, per Zan's decision of 2026-12-22: Shaka Player DASH/HLS
// playback, the Innertube/youtubei.js extractor, and PO-token/BotGuard.
// Everything around it (UI, controls, SponsorBlock, parsing, settings,
// quality/caption policy, network filters) is Rust. See README.md.
//
// No library is bundled here. The caller (Rust/WASM or the Tauri shell)
// loads this module and passes the URLs of the shaka-player, youtubei.js
// and bgutils-js builds it ships; they are pulled in with dynamic import().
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
export async function createPlayer({ shakaUrl, video, config, onEvent, requestFilter, responseFilter }) {
  const shaka = await importDefault(shakaUrl, 'shaka')
  shaka.polyfill?.installAll()
  const player = new shaka.Player()
  await player.attach(video)
  if (config) player.configure(config)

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
    load: (url, startTime = null, mimeType = undefined) => player.load(url, startTime, mimeType),
    unload: () => player.unload(),
    async destroy() {
      disposers.forEach(dispose => dispose())
      await player.destroy()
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
    /** id null turns captions off. */
    selectTextTrack(id) {
      player.selectTextTrack(id == null ? null : byId(player.getTextTracks(), id))
    },
    /** Adds an external caption track; resolves to its plain view. */
    async addTextTrack(url, language, kind = 'subtitles', mimeType = 'text/vtt', label = '') {
      return textView(await player.addTextTrackAsync(url, language, kind, mimeType, null, label))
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

/**
 * Creates an Innertube extractor. Mirrors the youtubei.js surface
 * helpers/api/local.js uses, but every method resolves to plain JSON:
 * responses are requested unparsed (parse: false) so all parsing of
 * Innertube payloads happens in Rust, not here.
 * @param {object} options
 * @param {string} options.youtubeiUrl URL of the youtubei.js ESM build the app ships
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
 */
export async function createExtractor({
  youtubeiUrl, withPlayer = false, language, location, safetyMode = false,
  clientType, generateSessionLocally = true, fetch: fetchFunc, evalShim
}) {
  const yt = await import(/* @vite-ignore */ youtubeiUrl)
  if (evalShim) yt.Platform.shim.eval = evalShim
  const innertube = await yt.Innertube.create({
    // local.js disables the session cache to avoid linking sessions
    enable_session_cache: false,
    retrieve_innertube_config: !generateSessionLocally,
    retrieve_player: !!withPlayer,
    lang: language,
    location,
    enable_safety_mode: !!safetyMode,
    client_type: clientType,
    fetch: fetchFunc,
    cache: withPlayer ? new yt.UniversalCache(false) : undefined,
    generate_session_locally: !!generateSessionLocally
  })
  const { session } = innertube

  /** Raw Innertube call: execute('/player', { videoId, client, ... }). */
  const execute = async (endpoint, payload = {}) =>
    (await session.actions.execute(endpoint, { parse: false, ...payload })).data

  return {
    execute,
    /** Session context (client version, visitorData, ...) for PO-token minting. */
    getContext: () => session.context,
    getSignatureTimestamp: () => session.player?.signature_timestamp,
    /** Decipher a streaming/manifest URL with the retrieved player script. */
    decipher: url => session.player.decipher(url),

    /** local.js getBasicInfo path: playability + deciphered streaming data. */
    async getBasicInfo(videoId, { client, poToken } = {}) {
      const info = await innertube.getBasicInfo(videoId, { client, po_token: poToken })
      const streaming = info.streaming_data
      if (streaming && session.player) {
        for (const format of [...(streaming.formats ?? []), ...(streaming.adaptive_formats ?? [])]) {
          if (!format.url && format.signature_cipher) format.url = await format.decipher(session.player)
        }
        if (streaming.dash_manifest_url) streaming.dash_manifest_url = await session.player.decipher(streaming.dash_manifest_url)
        if (streaming.hls_manifest_url) streaming.hls_manifest_url = await session.player.decipher(streaming.hls_manifest_url)
        if (streaming.server_abr_streaming_url) streaming.server_abr_streaming_url = await session.player.decipher(streaming.server_abr_streaming_url)
      }
      return {
        playabilityStatus: info.playability_status,
        basicInfo: info.basic_info,
        streamingData: streaming ?? null,
        captions: info.captions ?? null
      }
    },

    // The remaining local.js entry points. youtubei.js parses them into
    // node trees; the bridge returns only the raw page payload underneath
    // so the parsing that matters happens in Rust.
    search: async (query, options) => (await innertube.search(query, options)).page,
    getChannel: async channelId => (await innertube.getChannel(channelId)).page,
    getPlaylist: async playlistId => (await innertube.getPlaylist(playlistId)).page,
    getComments: async (videoId, sortBy) => (await innertube.getComments(videoId, sortBy)).page,
    getHashtag: async hashtag => (await innertube.getHashtag(hashtag)).page,
    getPost: async postId => (await innertube.getPost(postId)).page,
    resolveURL: url => execute('/navigation/resolve_url', { url }),
    getSearchSuggestions: query => innertube.getSearchSuggestions(query),
    translate: (text, targetLanguage) => innertube.interact.translate(text, targetLanguage)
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
export async function mintPoToken({ bgutilsUrls, videoId, context, initialAttestationData, ytConfig }) {
  const [{ BotGuardClient }, { buildURL, GOOG_API_KEY }, { WebPoMinter }] = await Promise.all([
    import(/* @vite-ignore */ bgutilsUrls.botguard),
    import(/* @vite-ignore */ bgutilsUrls.utils),
    import(/* @vite-ignore */ bgutilsUrls.webpo)
  ])
  const deadline = Date.now() + PO_RUN_BUDGET_MS
  const requestKey = 'O43z0dpjhgX20SCx4KAo'

  let challengeData = initialAttestationData.R
  if (!challengeData.bgChallenge) throw new Error('Failed to get BotGuard challenge')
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
    if (!challengeData.bgChallenge) throw new Error('Failed to get BotGuard challenge')
    interpreterUrl = challengeData.bgChallenge.interpreterUrl.privateDoNotAccessOrElseTrustedResourceUrlWrappedValue
  }
  if (interpreterUrl.startsWith('//')) interpreterUrl = `https:${interpreterUrl}`

  const interpreterJavascript = await poRequest(deadline, interpreterUrl, {}, response => response.text())
  if (!interpreterJavascript) throw new Error('Could not load VM.')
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
  if (typeof response[0] !== 'string') throw new Error('Could not get integrity token')

  poMinter = await WebPoMinter.create({ integrityToken: response[0] }, webPoSignalOutput)
  poValidForSecs = response[1] - (response[2] ?? 0)
  return poMinter.mintAsWebsafeString(videoId)
}

/** Mints from the current attestation without a BotGuard run; null if none. */
export async function mintFromAttestation(videoId) {
  return poMinter ? poMinter.mintAsWebsafeString(videoId) : null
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

export function attachPlayer(player) {
  attachedPlayer = player
}

export function onEvent(handler) {
  eventHandler = handler
}

export function emitEvent(type, detail) {
  if (eventHandler) eventHandler(JSON.stringify({ type, ...detail }))
}

export async function send(json) {
  const command = JSON.parse(json)
  const player = attachedPlayer
  if (!player) throw new Error('No player attached to the bridge')
  switch (command.type) {
    case 'load': return player.load(command.manifestSrc, command.startTime ?? 0)
    case 'play': return player.play()
    case 'pause': return player.pause()
    case 'seek': return player.seek(command.seconds)
    case 'setRate': return player.setPlaybackRate(command.rate)
    case 'setVolume': return player.setVolume(command.volume, command.muted)
    case 'setQuality': {
      if (command.itag == null && command.qualityLabel == null) {
        return player.setAutoQuality(true)
      }
      const track = player.getVariantTracks().find(t =>
        (command.itag != null && t.id === command.itag) ||
        (command.qualityLabel != null && `${t.height}p` === command.qualityLabel))
      return track ? player.selectVariantTrack(track.id) : undefined
    }
    case 'setCaption': {
      if (command.label == null && command.language == null) {
        return player.selectTextTrack(null)
      }
      const track = player.getTextTracks().find(t =>
        t.label === command.label || t.language === command.language)
      return track ? player.selectTextTrack(track.id) : undefined
    }
    case 'stop': return player.unload()
    default: throw new Error(`Unknown bridge command: ${command.type}`)
  }
}

export const OpenTubeXBridge = {
  createPlayer, createExtractor, mintPoToken, mintFromAttestation,
  poTokenValidForSecs, discardAttestation, attachPlayer, onEvent, emitEvent, send
}

if (typeof window !== 'undefined') window.OpenTubeXBridge = OpenTubeXBridge
