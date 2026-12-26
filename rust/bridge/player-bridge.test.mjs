// Unit tests for the extractor surface of player-bridge.js, against a
// mock youtubei.js library exposed the way a host page would load it.
// This does NOT exercise the real youtubei.js or YouTube; it proves the
// bridge resolves the host library, calls it with the documented
// arguments, returns plain data, and fails with structured errors.
//
// Run: node --test rust/bridge/player-bridge.test.mjs

import { after, test } from 'node:test'
import assert from 'node:assert/strict'
import { spawnSync } from 'node:child_process'
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { dirname, join } from 'node:path'
import { fileURLToPath, pathToFileURL } from 'node:url'
import {
  BridgeError, OpenTubeXBridge, SABR_MANIFEST_MIME_TYPE, SabrManifestParser,
  attachPlayer, createExtractor, createPlayer, createSabrInitIndexResolver,
  createSabrSchemePlugin, parseSabrUmpResponse, parseSabrSegmentIndex,
  parseSabrLiveHead,
  browserGate, externalGateVerdict, cancelPoTokenRemint, discardAttestation,
  emitEvent, mintFromAttestation,
  mintPoToken, onEvent, poTokenValidForSecs, schedulePoTokenRemint, send,
  setSabrUmpRequest, setupSabr, createWebSabrUmpRequest,
  mountExternalMedia, unmountExternalMedia, getExternalMount
} from './player-bridge.js'

// Mock bgutils-js modules as local files in the shipped
// `bgutils/<key>.js` layout: mintPoToken refuses remote/inline
// (data:) URLs, so mocks must be local assets like the vendor copy.
const mockBgutilsDirs = []
function mockBgutilsUrls(sources) {
  const dir = mkdtempSync(join(tmpdir(), 'opentubex-bgutils-'))
  mockBgutilsDirs.push(dir)
  mkdirSync(join(dir, 'bgutils'))
  const urls = {}
  for (const key of ['botguard', 'utils', 'webpo']) {
    const file = join(dir, 'bgutils', `${key}.js`)
    writeFileSync(file, sources[key])
    urls[key] = pathToFileURL(file).href
  }
  return urls
}
after(() => {
  for (const dir of mockBgutilsDirs) rmSync(dir, { recursive: true, force: true })
})

function mockLibrary({ poHook, createError, basicInfoError } = {}) {
  const calls = { create: [], getBasicInfo: [], poHook: [] }
  const session = {
    context: { client: { clientName: 'WEB', visitorData: 'visitor-1' } },
    player: {
      signature_timestamp: 12345,
      decipher: async url => `${url}&deciphered=1`
    },
    actions: {
      execute: async (endpoint, payload) => ({ data: { endpoint, payload } })
    }
  }
  const Innertube = {
    async create(options) {
      calls.create.push(options)
      if (createError) throw createError
      return {
        session,
        search: async query => ({ page: { kind: 'search', query } }),
        getChannel: async id => ({ page: { kind: 'channel', id } }),
        getPlaylist: async () => { throw new Error('HTTP 404') },
        getComments: async (id, sortBy) => ({ page: { kind: 'comments', id, sortBy } }),
        getHashtag: async tag => ({ page: { kind: 'hashtag', tag } }),
        getPost: async id => ({ page: { kind: 'post', id } }),
        getSearchSuggestions: async query => [`${query} one`],
        interact: { translate: async (text, lang) => `${text}->${lang}` },
        async getBasicInfo(videoId, options) {
          calls.getBasicInfo.push([videoId, options])
          if (basicInfoError) throw basicInfoError
          return {
            playability_status: { status: 'OK' },
            basic_info: { id: videoId, title: 'Mock video' },
            captions: { caption_tracks: [] },
            cpn: 'mock-cpn',
            player_config: {
              media_common_config: {
                media_ustreamer_request_config: {
                  video_playback_ustreamer_config: 'mock-ustreamer-config'
                }
              }
            },
            streaming_data: {
              dash_manifest_url: 'https://example.invalid/dash?sig=abc',
              hls_manifest_url: 'https://example.invalid/hls?sig=abc',
              server_abr_streaming_url: 'https://example.invalid/sabr?sig=abc',
              formats: [{
                itag: 18, mime_type: 'video/mp4', bitrate: 500000,
                width: 640, height: 360, quality_label: '360p', fps: 30,
                signature_cipher: 's=xyz',
                decipher: async player => {
                  assert.equal(player, session.player)
                  return 'https://example.invalid/format18'
                }
              }],
              adaptive_formats: [{
                itag: 140, mime_type: 'audio/mp4', bitrate: 128000,
                audio_quality: 'AUDIO_QUALITY_MEDIUM',
                url: 'https://example.invalid/format140'
              }, {
                // SABR-only shape: no url, no signature_cipher, but the
                // manifest inputs Rust needs are all present.
                itag: 248, mime_type: 'video/webm; codecs="vp9"',
                bitrate: 2500000, width: 1920, height: 1080, fps: 30,
                quality: 'hd1080', approx_duration_ms: '60000',
                last_modified_ms: '1700000000000', xtags: 'mock-xtags',
                init_range: { start: '0', end: '740' },
                index_range: { start: '741', end: '2000' },
                is_original: true, has_video: true, has_audio: false,
                has_text: false,
                color_info: {
                  transfer_characteristics: 'mock-transfer',
                  primaries: 'mock-primaries'
                }
              }]
            }
          }
        }
      }
    }
  }
  const library = { Innertube, Platform: { shim: {} } }
  if (poHook) {
    library.mintPoToken = async (videoId, arg) => {
      calls.poHook.push([videoId, arg])
      return poHook(videoId, arg)
    }
  }
  return { library, calls, session }
}

const rejectsWithCode = (promise, code) =>
  assert.rejects(promise, error => {
    assert.ok(error instanceof BridgeError, `expected BridgeError, got ${error}`)
    assert.equal(error.code, code)
    assert.deepEqual(JSON.parse(JSON.stringify(error)), {
      name: 'BridgeError', code, message: error.message
    })
    return true
  })

test('init from the default host global, no URL needed', async () => {
  const { library, calls } = mockLibrary()
  globalThis.OpenTubeXYoutubei = library
  try {
    const extractor = await createExtractor({ withPlayer: true, language: 'id' })
    assert.equal(calls.create.length, 1)
    assert.equal(calls.create[0].enable_session_cache, false)
    assert.equal(calls.create[0].retrieve_player, true)
    assert.equal(calls.create[0].lang, 'id')
    assert.equal(calls.create[0].generate_session_locally, true)
    assert.equal(extractor.hasPoTokenHook, false)
    assert.equal(extractor.getSignatureTimestamp(), 12345)
    assert.equal(await extractor.getPoToken('vid1'), null)
  } finally {
    delete globalThis.OpenTubeXYoutubei
  }
})

test('getBasicInfo: deciphered DASH/HLS URLs, format views, host PO hook', async () => {
  const { library, calls, session } = mockLibrary({ poHook: async () => 'po-token-1' })
  const extractor = await createExtractor({ library, withPlayer: true })
  assert.equal(extractor.hasPoTokenHook, true)

  const info = await extractor.getBasicInfo('vid1', { client: 'WEB' })
  assert.deepEqual(calls.poHook, [['vid1', { context: session.context }]])
  assert.deepEqual(calls.getBasicInfo, [['vid1', { client: 'WEB', po_token: 'po-token-1' }]])
  assert.equal(info.playabilityStatus.status, 'OK')
  assert.equal(info.basicInfo.title, 'Mock video')
  assert.equal(info.dashManifestUrl, 'https://example.invalid/dash?sig=abc&deciphered=1')
  assert.equal(info.hlsManifestUrl, 'https://example.invalid/hls?sig=abc&deciphered=1')
  assert.deepEqual(info.formats, [{
    itag: 18, mimeType: 'video/mp4', bitrate: 500000, width: 640, height: 360,
    qualityLabel: '360p', fps: 30,
    url: 'https://example.invalid/format18'
  }])
  assert.equal(info.adaptiveFormats[0].url, 'https://example.invalid/format140')
  // SABR session inputs, deciphered like the manifest URLs.
  assert.equal(info.serverAbrStreamingUrl,
    'https://example.invalid/sabr?sig=abc&deciphered=1')
  assert.equal(info.cpn, 'mock-cpn')
  assert.equal(info.ustreamerConfig, 'mock-ustreamer-config')
  assert.deepEqual(info.adaptiveFormats[1], {
    itag: 248, mimeType: 'video/webm; codecs="vp9"', bitrate: 2500000,
    width: 1920, height: 1080, quality: 'hd1080', fps: 30,
    approxDurationMs: '60000', lastModifiedMs: '1700000000000',
    xtags: 'mock-xtags',
    initRange: { start: '0', end: '740' },
    indexRange: { start: '741', end: '2000' },
    isOriginal: true, hasVideo: true, hasAudio: false, hasText: false,
    colorTransferCharacteristics: 'mock-transfer',
    colorPrimaries: 'mock-primaries',
    url: null
  })
  assert.equal(info.streamingData.dash_manifest_url, info.dashManifestUrl)
  // Plain data only: the whole result survives a JSON round trip.
  assert.deepEqual(JSON.parse(JSON.stringify(info.formats))[0].itag, 18)
})

test('explicit poToken wins over the hook; skipPoTokenHook disables it', async () => {
  const { library, calls } = mockLibrary({ poHook: async () => 'from-hook' })
  const extractor = await createExtractor({ library, withPlayer: true })
  await extractor.getBasicInfo('vid1', { poToken: 'explicit' })
  await extractor.getBasicInfo('vid2', { skipPoTokenHook: true })
  assert.equal(calls.poHook.length, 0)
  assert.equal(calls.getBasicInfo[0][1].po_token, 'explicit')
  assert.equal(calls.getBasicInfo[1][1].po_token, undefined)
})

test('options.poTokenHook and session poToken pass through', async () => {
  const { library, calls } = mockLibrary()
  const extractor = await createExtractor({
    library,
    poToken: 'session-token',
    poTokenHook: async videoId => `hook-${videoId}`
  })
  assert.equal(calls.create[0].po_token, 'session-token')
  assert.equal(await extractor.getPoToken('vid9'), 'hook-vid9')
})

// Every PO token entering the extractor gets the mint entry
// points' shape rule: an oversized or non-websafe session,
// explicit, or hook token is refused instead of being copied
// into Innertube requests, and never rides the error.
test('extractor PO tokens must be websafe and within the cap', async () => {
  for (const badToken of ['A'.repeat(16_385), 'bad token!', '', 42]) {
    const { library, calls } = mockLibrary({ poHook: async () => badToken })
    const extractor = await createExtractor({ library })
    await assert.rejects(extractor.getPoToken('vid1'), error => {
      assert.equal(error.code, 'extractor/po-token-failed')
      assert.ok(!error.message.includes('bad token'))
      assert.ok(!error.message.includes('AAAA'))
      return true
    })
    await rejectsWithCode(extractor.getBasicInfo('vid1'),
      'extractor/po-token-failed')
    assert.deepEqual(calls.getBasicInfo, [], 'bad hook token never reaches Innertube')
  }
  // A hook answering null is still "no token", not a failure.
  const noToken = await createExtractor({
    library: mockLibrary({ poHook: async () => null }).library
  })
  assert.equal(await noToken.getPoToken('vid1'), null)

  const session = mockLibrary()
  await rejectsWithCode(
    createExtractor({ library: session.library, poToken: 'bad token!' }),
    'extractor/invalid-argument')
  assert.deepEqual(session.calls.create, [], 'bad session token refused before init')

  const { library, calls } = mockLibrary({ poHook: async () => 'from-hook' })
  const extractor = await createExtractor({ library })
  await rejectsWithCode(
    extractor.getBasicInfo('vid1', { poToken: 'A'.repeat(16_385) }),
    'extractor/invalid-argument')
  assert.deepEqual(calls.poHook, [], 'bad explicit token fails before the hook')
  assert.deepEqual(calls.getBasicInfo, [])
})

test('host global holding the Innertube class alone, via globalName', async () => {
  const { library } = mockLibrary()
  globalThis.MyYoutubei = library.Innertube
  try {
    const extractor = await createExtractor({ globalName: 'MyYoutubei' })
    assert.equal(extractor.getContext().client.visitorData, 'visitor-1')
  } finally {
    delete globalThis.MyYoutubei
  }
})

test('execute stays raw and unparsed', async () => {
  const { library } = mockLibrary()
  const extractor = await createExtractor({ library })
  const data = await extractor.execute('/player', { videoId: 'vid1' })
  assert.deepEqual(data, { endpoint: '/player', payload: { parse: false, videoId: 'vid1' } })
})

test('structured errors: missing/invalid library, init, hook, request, argument', async () => {
  delete globalThis.OpenTubeXYoutubei
  await rejectsWithCode(createExtractor(), 'extractor/library-missing')
  await rejectsWithCode(createExtractor({ globalName: 'NotLoaded' }), 'extractor/library-missing')
  await rejectsWithCode(createExtractor({ library: {} }), 'extractor/library-invalid')
  const noPlatform = mockLibrary().library
  delete noPlatform.Platform
  await rejectsWithCode(
    createExtractor({ library: noPlatform, evalShim: () => {} }),
    'extractor/library-invalid'
  )
  await rejectsWithCode(
    createExtractor({ library: mockLibrary({ createError: new Error('boom') }).library }),
    'extractor/init-failed'
  )

  const hookFails = await createExtractor({
    library: mockLibrary({ poHook: async () => { throw new Error('botguard down') } }).library
  })
  await rejectsWithCode(hookFails.getBasicInfo('vid1'), 'extractor/po-token-failed')
  await rejectsWithCode(hookFails.getPoToken('vid1'), 'extractor/po-token-failed')

  const requestFails = await createExtractor({
    library: mockLibrary({ basicInfoError: new Error('HTTP 403') }).library
  })
  await rejectsWithCode(requestFails.getBasicInfo('vid1'), 'extractor/request-failed')
  await rejectsWithCode(requestFails.getBasicInfo(''), 'extractor/invalid-argument')
  await rejectsWithCode(requestFails.getBasicInfo(), 'extractor/invalid-argument')
})

test('decipher without a retrieved player is a structured error', async () => {
  const { library } = mockLibrary()
  library.Innertube.create = async () => ({
    session: { context: {}, actions: { execute: async () => ({ data: null }) } }
  })
  const extractor = await createExtractor({ library })
  await rejectsWithCode(extractor.decipher('https://example.invalid/x'), 'extractor/no-player')
})

test('surface is exported on OpenTubeXBridge', () => {
  assert.equal(OpenTubeXBridge.createExtractor, createExtractor)
  assert.equal(OpenTubeXBridge.BridgeError, BridgeError)
})

// --- Player surface, against a mock shaka global + fake media element ---
// The data: URL stands in for the shipped shaka build; importDefault
// falls back to the global exactly as with the UMD build in a browser.
const SHAKA_URL = 'data:text/javascript,export default undefined'

function mockShaka({ loadError, attachError, engineError } = {}) {
  const calls = {
    load: [], selectText: [], selectVariant: [], configure: [], filters: [],
    instances: 0, destroyCount: 0, lastPlayer: null,
    parsers: new Map(), schemes: new Map(), unregistered: []
  }
  class Player extends EventTarget {
    constructor() { super(); calls.instances++; calls.lastPlayer = this }
    async attach(video) { this.video = video; if (attachError) throw attachError }
    configure(...args) { calls.configure.push(args) }
    getNetworkingEngine() {
      if (engineError) throw engineError
      const engine = new EventTarget()
      engine.registerRequestFilter = fn => calls.filters.push(['request', fn])
      engine.registerResponseFilter = fn => calls.filters.push(['response', fn])
      return engine
    }
    async load(url, startTime, mimeType) {
      calls.load.push([url, startTime, mimeType])
      if (loadError) throw loadError
    }
    async unload() {}
    async destroy() { calls.destroyed = true; calls.destroyCount++ }
    seekRange() { return { start: 0, end: 100 } }
    isLive() { return false }
    isDynamic() { return true }
    isBuffering() { return false }
    getManifestType() { return 'dash' }
    getManifest() { return { mockManifest: true } }
    getVariantTracks() {
      return [
        { id: 1, active: true, width: 1280, height: 720, frameRate: 30, bandwidth: 1000 },
        { id: 2, active: false, width: 640, height: 360, frameRate: 30, bandwidth: 500 },
        { id: 3, active: false, width: 1920, height: 1080, frameRate: 30, bandwidth: 4000 },
        { id: 4, active: false, width: 1920, height: 1080, frameRate: 60, bandwidth: 6000 },
        { id: 5, active: false, width: 1920, height: 1080, frameRate: 60, hdr: 'PQ', bandwidth: 5000 },
        { id: 6, active: false, width: 1080, height: 1920, frameRate: 60, bandwidth: 6000 }
      ]
    }
    selectVariantTrack(track) { calls.selectVariant.push(track.id) }
    getAudioTracks() { return [{ id: 7, active: true, language: 'en' }] }
    selectAudioTrack() {}
    getTextTracks() {
      return this.textTracks ??= [
        { id: 11, active: false, language: 'en', label: 'English' },
        { id: 12, active: false, language: 'id', label: 'Indonesia' }
      ]
    }
    selectTextTrack(track) { calls.selectText.push(track?.id ?? null) }
    async addTextTrackAsync(url, language, kind, mimeType, codec, label) {
      const track = { id: 13, active: false, language, label }
      this.getTextTracks().push(track)
      return track
    }
    getConfiguration() { return {} }
    getStats() { return {} }
    getLoadMode() { return 3 }
    isEnded() { return false }
    getBufferedInfo() {
      return {
        total: [{ start: 0, end: 50 }], audio: [{ start: 0, end: Infinity }],
        video: [], text: []
      }
    }
    async addThumbnailsTrack(url, mimeType) {
      calls.thumbnails = [url, mimeType]
      return { id: 21 }
    }
    retryStreaming() {}
    goToLive() {}
  }
  Player.LoadMode = { DESTROYED: 0, NOT_LOADED: 1, MEDIA_SOURCE: 2, SRC_EQUALS: 3 }
  const shaka = {
    Player,
    polyfill: { installAll() {} },
    media: {
      // Just enough of Shaka's media classes for the bridge's minimal
      // SABR parser to build a manifest against; records what it was
      // handed so tests assert the shapes, not real Shaka behavior.
      PresentationTimeline: class {
        constructor(start, delay, isStatic) {
          Object.assign(this, {
            start, delay, isStatic, duration: null, notified: []
          })
        }
        setStatic(value) { this.static = value }
        setSegmentAvailabilityDuration(value) { this.availability = value }
        lockStartTime() { this.locked = true }
        setDuration(value) { this.duration = value }
        getDuration() { return this.duration }
        setClampLiveEdgeToSegments(value) { this.clampLiveEdge = value }
        notifyMaxSegmentDuration(value) { this.maxSegmentDuration = value }
        notifySegments(segments) { this.notified.push(...segments) }
        getSegmentAvailabilityStart() {
          return this.notified[0]?.startTime ?? 0
        }
      },
      SegmentReference: class {
        constructor(startTime, endTime, uris, startByte, endByte,
          initSegmentReference, timestampOffset, appendStart, appendEnd) {
          Object.assign(this, {
            startTime, endTime, uris, startByte, endByte,
            initSegmentReference, timestampOffset, appendStart, appendEnd
          })
        }
        getUris() { return this.uris() }
      },
      InitSegmentReference: class {
        constructor(uris, startByte, endByte, mediaQuality, drmInfo, initData) {
          Object.assign(this, { uris, startByte, endByte, mediaQuality, drmInfo, initData })
        }
        getUris() { return this.uris() }
      },
      SegmentIndex: class {
        constructor(references) { this.references = references }
        get(index) { return this.references[index] }
        release() { this.released = true }
        [Symbol.iterator]() { return this.references[Symbol.iterator]() }
        // Live-window merge: new references replace same-start ones,
        // references after the last merged one drop (re-timing), and
        // references ending at/before the window start evict.
        mergeAndEvict(references, windowStart) {
          if (references.length === 0) return
          const lastStart = references.at(-1).startTime
          this.references = this.references
            .filter(reference => reference.endTime > windowStart &&
              reference.startTime <= lastStart &&
              !references.some(added => added.startTime === reference.startTime))
            .concat(references)
            .sort((a, b) => a.startTime - b.startTime)
        }
        static forSingleSegment(startTime, endTime, uris) {
          return new this([{ startTime, endTime, getUris: () => uris }])
        }
      },
      ManifestParser: {
        registerParserByMime: (mime, factory) => calls.parsers.set(mime, factory),
        unregisterParserByMime: mime => {
          calls.unregistered.push(['parser', mime])
          calls.parsers.delete(mime)
        }
      }
    },
    net: {
      NetworkingEngine: {
        RequestType: { MANIFEST: 0, SEGMENT: 1 },
        registerScheme: (scheme, plugin) => calls.schemes.set(scheme, plugin),
        unregisterScheme: scheme => {
          calls.unregistered.push(['scheme', scheme])
          calls.schemes.delete(scheme)
        }
      }
    },
    util: {
      AbortableOperation: class {
        constructor(promise, abort) { this.promise = promise; this.abort = abort }
      }
    }
  }
  return { shaka, calls }
}

function fakeVideo() {
  const video = new EventTarget()
  Object.assign(video, {
    currentTime: 5, duration: 100, paused: true, ended: false, seeking: false,
    readyState: 4, volume: 0.8, muted: false, playbackRate: 1, loop: false,
    videoWidth: 1280, videoHeight: 720, error: null,
    buffered: { length: 1, start: () => 0, end: () => 50 },
    isConnected: true,
    getBoundingClientRect: () => ({
      width: 390, height: 219, top: 0, left: 0, right: 390, bottom: 219
    }),
    play: async () => { video.paused = false },
    pause: () => { video.paused = true }
  })
  return video
}

async function withMockPlayer(options, fn, playerOptions = {}) {
  const { shaka, calls } = mockShaka(options)
  const video = fakeVideo()
  const events = []
  globalThis.shaka = shaka
  try {
    const player = await createPlayer({
      shakaUrl: SHAKA_URL, video,
      onEvent: (type, detail) => events.push([type, detail]),
      requestFilter: () => {},
      ...playerOptions
    })
    return await fn({ player, video, calls, events })
  } finally {
    delete globalThis.shaka
  }
}

test('player: state, tracks, events, unknown caption id is a no-op', async () => {
  await withMockPlayer({}, async ({ player, video, calls, events }) => {
    assert.equal(player.getState().manifestType, 'dash')
    assert.deepEqual(player.getState().buffered, [{ start: 0, end: 50 }])
    // Status stays plain JSON on a live stream: non-finite position,
    // duration, buffered end and seek range read as null, never
    // Infinity/NaN, so the browser gate (and Rust) can print it as-is.
    video.duration = Infinity
    video.buffered = { length: 1, start: () => 0, end: () => Infinity }
    calls.lastPlayer.seekRange = () => ({ start: 0, end: Infinity })
    const liveState = player.getState()
    assert.equal(liveState.duration, null)
    assert.deepEqual(liveState.buffered, [{ start: 0, end: null }])
    assert.deepEqual(liveState.seekRange, { start: 0, end: null })
    assert.deepEqual(JSON.parse(JSON.stringify(liveState)), liveState)
    video.duration = 100
    video.buffered = { length: 1, start: () => 0, end: () => 50 }
    assert.equal(player.getVariantTracks()[0].height, 720)
    assert.equal(player.selectVariantTrack(99), false)
    assert.equal(player.selectVariantTrack(2), true)
    // Regression: an unknown caption id used to selectTextTrack(null),
    // silently turning captions off.
    assert.equal(player.selectTextTrack(99), false)
    assert.deepEqual(calls.selectText, [])
    assert.equal(player.selectTextTrack(12), true)
    assert.equal(player.selectTextTrack(null), true)
    assert.deepEqual(calls.selectText, [12, null])
    assert.equal(calls.filters.length, 1)
    video.dispatchEvent(new Event('play'))
    assert.deepEqual(events.at(-1), ['video:play', {
      currentTime: 5, duration: 100, paused: true, buffered: [{ start: 0, end: 50 }]
    }])
    await player.destroy()
    assert.equal(calls.destroyed, true)
  })
})

test('player: coded errors for bad args, missing/invalid library, init, load', async () => {
  await rejectsWithCode(createPlayer(), 'player/invalid-argument')
  await rejectsWithCode(
    createPlayer({ shakaUrl: SHAKA_URL, video: {} }), 'player/invalid-argument')
  await rejectsWithCode(
    createPlayer({ shakaUrl: 'node:no-such-module-xyz', video: fakeVideo() }),
    'player/library-missing')
  delete globalThis.shaka
  await rejectsWithCode(
    createPlayer({ shakaUrl: SHAKA_URL, video: fakeVideo() }), 'player/library-invalid')
  const attachFails = mockShaka({ attachError: new Error('no MSE') })
  globalThis.shaka = attachFails.shaka
  try {
    await rejectsWithCode(
      createPlayer({ shakaUrl: SHAKA_URL, video: fakeVideo() }), 'player/init-failed')
    assert.equal(attachFails.calls.destroyed, true)
  } finally {
    delete globalThis.shaka
  }
  await withMockPlayer({ loadError: new Error('HTTP 403') }, async ({ player }) => {
    await rejectsWithCode(player.load(''), 'player/invalid-argument')
    await rejectsWithCode(player.load('https://example.invalid/m.mpd'),
      'player/operation-failed')
  })
})

test('player events carry position/duration/buffered; timeupdate throttled', async () => {
  await withMockPlayer({}, async ({ player, video, calls, events }) => {
    const position = { currentTime: 5, duration: 100, paused: true, buffered: [{ start: 0, end: 50 }] }
    video.dispatchEvent(new Event('loadedmetadata'))
    assert.deepEqual(events.at(-1), ['video:loadedmetadata', position])
    // Throttle window is an hour here: only the first timeupdate lands.
    video.dispatchEvent(new Event('timeupdate'))
    video.currentTime = 6
    video.dispatchEvent(new Event('timeupdate'))
    video.dispatchEvent(new Event('timeupdate'))
    assert.deepEqual(events.filter(([type]) => type === 'video:timeupdate'),
      [['video:timeupdate', position]])
    // seeked/ended bypass the throttle with the settled position, and
    // restart the clock so a following timeupdate stays suppressed.
    video.currentTime = 42
    video.dispatchEvent(new Event('seeked'))
    assert.deepEqual(events.at(-1), ['video:seeked', { ...position, currentTime: 42 }])
    video.dispatchEvent(new Event('timeupdate'))
    assert.equal(events.filter(([type]) => type === 'video:timeupdate').length, 1)
    video.currentTime = 100
    video.dispatchEvent(new Event('ended'))
    assert.deepEqual(events.at(-1), ['video:ended', { ...position, currentTime: 100 }])
    // Fields the Rust parser reads, without any getState() merge.
    video.playbackRate = 1.5
    video.dispatchEvent(new Event('ratechange'))
    assert.equal(events.at(-1)[1].playbackRate, 1.5)
    video.volume = 0.3
    video.muted = true
    video.dispatchEvent(new Event('volumechange'))
    assert.deepEqual(
      { volume: events.at(-1)[1].volume, muted: events.at(-1)[1].muted },
      { volume: 0.3, muted: true })
    // Shaka loaded/buffering carry position too; live duration is null.
    video.duration = Infinity
    calls.lastPlayer.dispatchEvent(new Event('loaded'))
    assert.deepEqual(events.at(-1),
      ['loaded', { currentTime: 100, duration: null, paused: true, buffered: position.buffered }])
    const buffering = new Event('buffering')
    buffering.buffering = true
    calls.lastPlayer.dispatchEvent(buffering)
    assert.equal(events.at(-1)[1].buffering, true)
    assert.equal(events.at(-1)[1].currentTime, 100)
    // Structured errors: fixed fields for Shaka and MediaError alike.
    calls.lastPlayer.dispatchEvent(new CustomEvent('error', {
      detail: { severity: 2, category: 1, code: 1001, message: 'network', data: ['x'] }
    }))
    assert.deepEqual(events.at(-1)[1].error,
      { severity: 2, category: 1, code: 1001, message: 'network', data: ['x'] })
    video.error = { code: 4, message: 'src not supported' }
    video.dispatchEvent(new Event('error'))
    assert.deepEqual(events.at(-1)[1].error,
      { severity: null, category: null, code: 4, message: 'src not supported' })
    await player.destroy()
  }, { timeupdateIntervalMs: 3_600_000 })
  await rejectsWithCode(
    createPlayer({ shakaUrl: SHAKA_URL, video: fakeVideo(), timeupdateIntervalMs: -1 }),
    'player/invalid-argument')
})

test('createPlayer idempotent per video; destroy clean and idempotent', async () => {
  const { shaka, calls } = mockShaka()
  const video = fakeVideo()
  const events = []
  globalThis.shaka = shaka
  try {
    const options = {
      shakaUrl: SHAKA_URL, video,
      onEvent: (type, detail) => events.push([type, detail])
    }
    // Concurrent and repeat calls share one player; first options win.
    const [a, b] = await Promise.all([createPlayer(options), createPlayer(options)])
    const c = await createPlayer({ ...options, onEvent: () => events.push(['forged', {}]) })
    assert.equal(a, b)
    assert.equal(a, c)
    assert.equal(calls.instances, 1)
    video.dispatchEvent(new Event('play'))
    assert.deepEqual(events.map(([type]) => type), ['video:play'])
    // Destroy: one teardown however often called, detach from send(),
    // no events afterwards, dead-player calls fail structured.
    attachPlayer(a)
    await Promise.all([a.destroy(), a.destroy()])
    await a.destroy()
    assert.equal(calls.destroyCount, 1)
    await rejectsWithCode(send('{"type":"play"}'), 'bridge/no-player')
    video.dispatchEvent(new Event('play'))
    assert.equal(events.length, 1)
    await rejectsWithCode(a.load('https://example.invalid/m.mpd'), 'player/destroyed')
    assert.throws(() => a.play(), error => error.code === 'player/destroyed')
    // After destroy the same element gets a fresh player.
    const fresh = await createPlayer(options)
    assert.notEqual(fresh, a)
    assert.equal(calls.instances, 2)
    await fresh.destroy()
    assert.equal(calls.destroyCount, 2)
  } finally {
    attachPlayer(null)
    delete globalThis.shaka
  }
  // A failed creation is forgotten: the same element can retry.
  const video2 = fakeVideo()
  globalThis.shaka = mockShaka({ attachError: new Error('no MSE') }).shaka
  try {
    await rejectsWithCode(
      createPlayer({ shakaUrl: SHAKA_URL, video: video2 }), 'player/init-failed')
    globalThis.shaka = mockShaka().shaka
    const retried = await createPlayer({ shakaUrl: SHAKA_URL, video: video2 })
    await retried.destroy()
  } finally {
    delete globalThis.shaka
  }
  // Setup failure after attach (networking engine) also cleans up coded.
  const engineFails = mockShaka({ engineError: new Error('no engine') })
  globalThis.shaka = engineFails.shaka
  try {
    await rejectsWithCode(
      createPlayer({ shakaUrl: SHAKA_URL, video: fakeVideo() }), 'player/init-failed')
    assert.equal(engineFails.calls.destroyed, true)
  } finally {
    delete globalThis.shaka
  }
})

// The host sequence app.rs runs: load the bridge module (it installs
// window.OpenTubeXBridge), register the Rust event sink, createPlayer
// with the shipped shakaUrl, attachPlayer, then send() commands while
// position events leave as JSON strings. Shaka here is an ESM build
// handed over by URL with no page global, the other shape from the
// UMD-global mock above.
test('host flow: window global, ESM shaka by URL, periodic position JSON', async () => {
  globalThis.window = {}
  try {
    const mod = await import('./player-bridge.js?host-flow=1')
    const bridge = globalThis.window.OpenTubeXBridge
    assert.equal(bridge, mod.OpenTubeXBridge)
    delete globalThis.shaka
    const shakaSource = [
      'export default {',
      '  polyfill: { installAll() {} },',
      '  Player: class extends EventTarget {',
      '    async attach() { globalThis.__hostShakaCalls.push("attach") }',
      '    configure() {}',
      '    getNetworkingEngine() {',
      '      const engine = new EventTarget()',
      '      engine.registerRequestFilter = () => {}',
      '      engine.registerResponseFilter = () => {}',
      '      return engine',
      '    }',
      '    async load(url) { globalThis.__hostShakaCalls.push(`load:${url}`) }',
      '    async unload() {}',
      '    async destroy() { globalThis.__hostShakaCalls.push("destroy") }',
      '  }',
      '}'
    ].join('\n')
    globalThis.__hostShakaCalls = []
    const video = fakeVideo()
    const jsonEvents = []
    bridge.onEvent(json => jsonEvents.push(JSON.parse(json)))
    let now = 1_000
    const realNow = Date.now
    Date.now = () => now
    try {
      const player = await bridge.createPlayer({
        shakaUrl: `data:text/javascript,${encodeURIComponent(shakaSource)}`,
        video,
        onEvent: (type, detail) => bridge.emitEvent(type, detail)
      })
      bridge.attachPlayer(player)
      await bridge.send(JSON.stringify({
        type: 'load', manifestSrc: 'https://example.invalid/m.mpd', autoplay: true
      }))
      assert.deepEqual(globalThis.__hostShakaCalls,
        ['attach', 'load:https://example.invalid/m.mpd'])
      assert.equal(video.paused, false)
      // Periodic position: first timeupdate immediate, inside the
      // 250 ms window suppressed, after it the next one lands with
      // the fresh position, all as plain JSON for Rust.
      video.dispatchEvent(new Event('timeupdate'))
      now = 1_100
      video.currentTime = 6
      video.dispatchEvent(new Event('timeupdate'))
      now = 1_300
      video.currentTime = 7
      video.dispatchEvent(new Event('timeupdate'))
      assert.deepEqual(
        jsonEvents.filter(event => event.type === 'video:timeupdate'),
        [
          { type: 'video:timeupdate', currentTime: 5, duration: 100, paused: false, buffered: [{ start: 0, end: 50 }] },
          { type: 'video:timeupdate', currentTime: 7, duration: 100, paused: false, buffered: [{ start: 0, end: 50 }] }
        ])
      await player.destroy()
      assert.equal(globalThis.__hostShakaCalls.at(-1), 'destroy')
    } finally {
      Date.now = realNow
      bridge.attachPlayer(null)
      bridge.onEvent(null)
      delete globalThis.__hostShakaCalls
    }
  } finally {
    delete globalThis.window
  }
})

test('loadSabr: unsupported manifest falls back to direct source', async () => {
  const manifest = {
    scheme: 'sabr0', duration: 60,
    formats: [{ itag: 248, mimeType: 'video/webm; codecs="vp9"', bitrate: 1 }],
    captions: []
  }
  const sabrData = { scheme: 'sabr0', url: 'https://example.invalid/sabr' }
  await withMockPlayer({}, async ({ player, calls, events }) => {
    const loads = []
    calls.lastPlayer.load = async (url, startTime, mimeType) => {
      loads.push([url, mimeType])
      if (loads.length === 1) {
        // Shaka wraps the parser's BridgeError; the code rides data.
        const wrapped = new Error('manifest parse failed')
        wrapped.data = [new BridgeError(
          'player/sabr-unsupported', 'no segment references')]
        throw wrapped
      }
    }
    await player.loadSabr(manifest, {
      sabrData,
      fallbackSource: {
        url: 'https://example.invalid/live.m3u8',
        mimeType: 'application/x-mpegURL'
      }
    })
    assert.deepEqual(loads[1],
      ['https://example.invalid/live.m3u8', 'application/x-mpegurl'])
    assert.ok(events.some(([type]) => type === 'sabr:transport-fallback'))
  })
})

test('extractor page methods: raw page out, coded failures, arg checks', async () => {
  const { library } = mockLibrary()
  const extractor = await createExtractor({ library })
  assert.deepEqual(await extractor.search('lofi'), { kind: 'search', query: 'lofi' })
  assert.deepEqual(await extractor.getComments('vid1', 'TOP_COMMENTS'),
    { kind: 'comments', id: 'vid1', sortBy: 'TOP_COMMENTS' })
  assert.deepEqual(await extractor.getSearchSuggestions('lo'), ['lo one'])
  assert.equal(await extractor.translate('halo', 'en'), 'halo->en')
  await rejectsWithCode(extractor.getPlaylist('pl1'), 'extractor/request-failed')
  await rejectsWithCode(extractor.search(''), 'extractor/invalid-argument')
  await rejectsWithCode(extractor.getChannel(), 'extractor/invalid-argument')
  await rejectsWithCode(extractor.translate('halo', ''), 'extractor/invalid-argument')
  await rejectsWithCode(extractor.resolveURL(''), 'extractor/invalid-argument')
})

test('send: routes Rust commands, applies muted, coded failures', async () => {
  attachPlayer(null)
  await rejectsWithCode(send('{"type":"play"}'), 'bridge/no-player')
  await withMockPlayer({}, async ({ player, video, calls }) => {
    attachPlayer(player)
    try {
      await rejectsWithCode(send('not json'), 'bridge/invalid-argument')
      await rejectsWithCode(send('{"type":"nope"}'), 'bridge/invalid-argument')
      await rejectsWithCode(send('{"type":"load"}'), 'bridge/invalid-argument')
      await rejectsWithCode(send('{"type":"seek","seconds":"x"}'), 'bridge/invalid-argument')
      await send(JSON.stringify({
        type: 'load', manifestSrc: 'https://example.invalid/m.mpd',
        startTime: 3, autoplay: true
      }))
      assert.deepEqual(calls.load, [['https://example.invalid/m.mpd', 3, undefined]])
      assert.equal(video.paused, false)
      await send(JSON.stringify({
        type: 'load', manifestSrc: 'data:application/sabr+json,%7B%7D',
        mimeType: 'application/sabr+json'
      }))
      assert.deepEqual(calls.load.at(-1),
        ['data:application/sabr+json,%7B%7D', 0, 'application/sabr+json'])
      await rejectsWithCode(
        send('{"type":"load","manifestSrc":"x","mimeType":3}'),
        'bridge/invalid-argument')
      await send('{"type":"setVolume","volume":2,"muted":true}')
      assert.equal(video.volume, 1)
      assert.equal(video.muted, true)
      assert.equal(await send('{"type":"setQuality","qualityLabel":"360p"}'), true)
      assert.deepEqual(calls.selectVariant, [2])
      assert.equal(await send('{"type":"setQuality","qualityLabel":"2160p"}'), false)
      // 60fps and HDR labels match on frameRate/hdr, not `${height}p`.
      assert.equal(await send('{"type":"setQuality","qualityLabel":"1080p60"}'), true)
      assert.equal(calls.selectVariant.at(-1), 4)
      assert.equal(await send('{"type":"setQuality","qualityLabel":"1080p60 HDR"}'), true)
      assert.equal(calls.selectVariant.at(-1), 5)
      // Portrait: exact dimensions pick 1080x1920 over 1920x1080.
      assert.equal(await send(JSON.stringify({
        type: 'setQuality', qualityLabel: '1080p60',
        width: 1080, height: 1920, fps: 60
      })), true)
      assert.equal(calls.selectVariant.at(-1), 6)
      // An itag alone never matches a Shaka variant id; it is auto.
      assert.equal(await send('{"type":"setQuality","itag":2}'), undefined)
      // A label that differs from the manifest label still selects
      // by language; empty strings count as absent.
      assert.equal(await send(
        '{"type":"setCaption","label":"English (auto-generated)","language":"id"}'), true)
      assert.equal(await send('{"type":"setCaption","label":"","language":"en"}'), true)
      assert.deepEqual(calls.selectText, [12, 11])
      // No matching text track: the caption URL Rust sent is added
      // (direct/HLS/Invidious DASH manifests carry none), then picked.
      assert.equal(await send(JSON.stringify({
        type: 'setCaption', label: 'Deutsch', language: 'de',
        url: 'https://example.invalid/de.vtt'
      })), true)
      assert.equal(calls.selectText.at(-1), 13)
      // Seek clamps to the seekable window (mock seekRange 0..100).
      await send('{"type":"seek","seconds":250}')
      assert.equal(video.currentTime, 100)
      // PiP/fullscreen: honest false without the element APIs,
      // true once the element offers them.
      assert.equal(await send('{"type":"togglePictureInPicture"}'), false)
      assert.equal(await send('{"type":"toggleFullscreen"}'), false)
      let pip = false
      let fullscreen = false
      video.requestPictureInPicture = async () => { pip = true }
      video.requestFullscreen = async () => { fullscreen = true }
      assert.equal(await send('{"type":"togglePictureInPicture"}'), true)
      assert.equal(await send('{"type":"toggleFullscreen"}'), true)
      assert.equal(pip && fullscreen, true)
    } finally {
      attachPlayer(null)
    }
  })
})

// SABR wiring against mocks only: the host sabrSetup stands in for the
// app's SabrManifestParser/SabrSchemePlugin registration, and the mock
// Shaka records the load. This proves the bridge hands Shaka the same
// data: URI + MIME type the app does and runs plugin cleanup; it does
// not prove a real SABR session or YouTube playback.
test('loadSabr: data URI manifest, host setup, cleanup lifecycle', async () => {
  const manifest = {
    scheme: 'sabr0', duration: 60,
    formats: [{ itag: 248, mimeType: 'video/webm', bitrate: 2500000 }],
    captions: []
  }
  const sabrData = {
    scheme: 'sabr0', url: 'https://example.invalid/sabr?cpn=mock-cpn',
    poToken: 'mock-token', ustreamerConfig: 'mock-ustreamer-config'
  }
  const setups = []
  const cleanups = []
  await withMockPlayer({}, async ({ player, video, calls }) => {
    attachPlayer(player)
    try {
      await send(JSON.stringify({
        type: 'loadSabr', manifest, sabrData, startTime: 2, autoplay: true
      }))
      assert.equal(setups.length, 1)
      assert.deepEqual(setups[0].sabrData, sabrData)
      assert.equal(typeof setups[0].ctx.shaka.Player, 'function')
      assert.equal(setups[0].ctx.video, video)
      assert.deepEqual(setups[0].ctx.getManifest(), { mockManifest: true })
      const [uri, startTime, mimeType] = calls.load.at(-1)
      assert.equal(mimeType, SABR_MANIFEST_MIME_TYPE)
      assert.equal(startTime, 2)
      assert.ok(uri.startsWith(`data:${SABR_MANIFEST_MIME_TYPE},`))
      assert.deepEqual(
        JSON.parse(decodeURIComponent(uri.slice(uri.indexOf(',') + 1))), manifest)
      assert.equal(video.paused, false)
      // A plain load tears the SABR scheme down first.
      await player.load('https://example.invalid/m.mpd')
      assert.deepEqual(cleanups, ['sabr0'])
      // Reloading SABR, then unload, then destroy: one cleanup each.
      await player.loadSabr(manifest, { sabrData })
      await player.loadSabr(manifest, { sabrData })
      assert.deepEqual(cleanups, ['sabr0', 'sabr0'])
      await player.unload()
      assert.deepEqual(cleanups, ['sabr0', 'sabr0', 'sabr0'])
      await player.loadSabr(manifest, { sabrData })
      await player.destroy()
      assert.equal(cleanups.length, 4)
    } finally {
      attachPlayer(null)
    }
  }, {
    sabrSetup: (data, ctx) => {
      setups.push({ sabrData: data, ctx })
      return { cleanup: () => cleanups.push(data.scheme) }
    }
  })

  // Validation and failure paths, still mock-only.
  await withMockPlayer({ loadError: new Error('HTTP 403') }, async ({ player }) => {
    await rejectsWithCode(player.loadSabr(null), 'player/invalid-argument')
    await rejectsWithCode(
      player.loadSabr({ scheme: 'sabr0', formats: [] }), 'player/invalid-argument')
    await rejectsWithCode(
      player.loadSabr(manifest, { sabrData: { ...sabrData, scheme: 'other' } }),
      'player/invalid-argument')
    // Failed Shaka load still cleans the scheme registration up.
    const before = cleanups.length
    await rejectsWithCode(
      player.loadSabr(manifest, { sabrData }), 'player/operation-failed')
    assert.equal(cleanups.length, before + 1)
    await player.destroy()
  }, {
    sabrSetup: data => ({ cleanup: () => cleanups.push(data.scheme) })
  })
  // No sabrData: host registered parser+scheme itself, bridge just loads.
  await withMockPlayer({}, async ({ player }) => {
    await player.loadSabr(manifest)
    await player.destroy()
  })
})

// Superseded SABR loads must not tear the newer stream down: Shaka
// aborts the interrupted player.load, and that late rejection used to
// run teardownCurrentStream() against the registration the newer
// loadSabr had just made (scheme unregistered mid-playback). The same
// ordering hole let a slow legacy sabrSetup resume after a plain load
// and load SABR over it. Mock Shaka only; no playback is proven.
test('loadSabr: superseded load cannot unregister or override the newer stream', async () => {
  const manifest = {
    scheme: 'sabr0', duration: 60,
    formats: [{ itag: 248, mimeType: 'video/webm', bitrate: 2500000 }],
    captions: []
  }
  const sabrData = { scheme: 'sabr0', url: 'https://example.invalid/sabr' }
  await withMockPlayer({}, async ({ player, calls }) => {
    let rejectFirstLoad
    let loads = 0
    calls.lastPlayer.load = () => ++loads === 1
      ? new Promise((_resolve, reject) => { rejectFirstLoad = reject })
      : Promise.resolve()
    const first = player.loadSabr(manifest, { sabrData })
    await new Promise(resolve => setTimeout(resolve, 0))
    await player.loadSabr(manifest, { sabrData })
    assert.ok(calls.schemes.has('sabr0'))
    const unregisteredBefore = calls.unregistered.length
    rejectFirstLoad(new Error('OPERATION_ABORTED'))
    await rejectsWithCode(first, 'player/operation-failed')
    assert.ok(calls.schemes.has('sabr0'), 'newer scheme still registered')
    assert.ok(calls.parsers.has(SABR_MANIFEST_MIME_TYPE), 'newer parser still registered')
    assert.equal(calls.unregistered.length, unregisteredBefore)
    await player.destroy()
  })

  // Slow legacy setup superseded by a plain load: its cleanup runs,
  // it rejects, and it never reaches player.load.
  let releaseSetup
  const cleanups = []
  await withMockPlayer({}, async ({ player, calls }) => {
    const stale = player.loadSabr(manifest, { sabrData })
    await new Promise(resolve => setTimeout(resolve, 0))
    await player.load('https://example.invalid/m.mpd')
    releaseSetup({ cleanup: () => cleanups.push('stale') })
    await rejectsWithCode(stale, 'player/operation-failed')
    assert.deepEqual(cleanups, ['stale'])
    assert.deepEqual(calls.load.map(([url]) => url),
      ['https://example.invalid/m.mpd'])
    await player.destroy()
  }, {
    sabrSetup: () => new Promise(resolve => { releaseSetup = resolve })
  })
})

// Bridge-hosted SABR: without a legacy sabrSetup the bridge registers
// the manifest parser and segment scheme itself, forwards segment
// requests to the host/Rust callback with the bridge config's
// innertubeClientVersion injected, and fails honestly
// (player/sabr-unsupported) when no callback was supplied. Mock Shaka
// only: no real SABR session or YouTube playback is proven here.
test('loadSabr hosted: registration, segment forwarding, client version, cleanup', async () => {
  const manifest = {
    scheme: 'sabr0', duration: 60,
    formats: [{ itag: 248, mimeType: 'video/webm', bitrate: 2500000 }],
    captions: []
  }
  const sabrData = {
    scheme: 'sabr0', url: 'https://example.invalid/sabr?cpn=mock-cpn',
    poToken: 'mock-token', ustreamerConfig: 'mock-ustreamer-config',
    clientInfo: { clientName: 1 }
  }
  const segmentRequests = []
  const parsedManifests = []
  await withMockPlayer({}, async ({ player, calls }) => {
    attachPlayer(player)
    try {
      await send(JSON.stringify({
        type: 'loadSabr', manifest, sabrData, startTime: 2, autoplay: true
      }))
      // Parser by MIME type and scheme plugin registered by the bridge;
      // the config carrier key never reaches Shaka configure().
      assert.equal(typeof calls.parsers.get(SABR_MANIFEST_MIME_TYPE), 'function')
      assert.equal(typeof calls.schemes.get('sabr0'), 'function')
      assert.deepEqual(calls.configure, [
        [{
          abr: { defaultBandwidthEstimate: 300000, switchInterval: 4 },
          manifest: { retryParameters: { maxAttempts: 3, baseDelay: 500, backoffFactor: 1.5 } },
          streaming: {
            bufferingGoal: 30, rebufferingGoal: 0,
            retryParameters: { maxAttempts: 3, baseDelay: 500, backoffFactor: 1.5 }
          }
        }],
        [{ abr: { enabled: true } }]
      ])
      // The hosted parser delegates manifest building to the callback.
      const parser = calls.parsers.get(SABR_MANIFEST_MIME_TYPE)()
      assert.ok(parser instanceof SabrManifestParser)
      parser.configure({ retryParameters: { maxAttempts: 2 } })
      const built = await parser.start(
        `data:${SABR_MANIFEST_MIME_TYPE},${encodeURIComponent(JSON.stringify(manifest))}`,
        {})
      assert.deepEqual(built, { builtFrom: 'sabr0' })
      assert.deepEqual(parsedManifests, [manifest])
      await parser.stop()
      // Segment request forwarded plain, client version injected into
      // clientInfo, the request field and the header; bytes come back
      // as a Shaka response.
      const operation = calls.schemes.get('sabr0')(
        'sabr0://video?formatId=248-0-', { method: 'GET', headers: {} }, 1, () => {})
      const response = await operation.promise
      assert.equal(segmentRequests.length, 1)
      const forwarded = segmentRequests[0]
      assert.equal(forwarded.scheme, 'sabr0')
      assert.equal(forwarded.url, sabrData.url)
      assert.equal(forwarded.innertubeClientVersion, '2.20261223.01.00')
      assert.deepEqual(forwarded.clientInfo,
        { clientName: 1, clientVersion: '2.20261223.01.00' })
      assert.equal(forwarded.headers['X-Youtube-Client-Version'], '2.20261223.01.00')
      assert.equal(forwarded.poToken, 'mock-token')
      assert.equal(response.uri, 'sabr0://video?formatId=248-0-')
      assert.deepEqual([...new Uint8Array(response.data)], [1, 2, 3])
      // Plain load unregisters scheme and parser.
      await player.load('https://example.invalid/m.mpd')
      assert.deepEqual(calls.unregistered,
        [['scheme', 'sabr0'], ['parser', SABR_MANIFEST_MIME_TYPE]])
      assert.equal(calls.schemes.size, 0)
      assert.equal(calls.parsers.size, 0)
      await player.destroy()
    } finally {
      attachPlayer(null)
    }
  }, {
    config: { innertubeClientVersion: '2.20261223.01.00', abr: { enabled: true } },
    sabrSegmentRequest: async request => {
      segmentRequests.push(request)
      return { data: new Uint8Array([1, 2, 3]) }
    },
    parseSabrManifest: async manifestData => {
      parsedManifests.push(manifestData)
      return { builtFrom: manifestData.scheme }
    }
  })

  // No callbacks at all: registration still happens, but the parser
  // and the scheme plugin reject sabr-unsupported instead of faking a
  // manifest or an empty segment; unload cleans the registration up.
  await withMockPlayer({}, async ({ player, calls }) => {
    await player.loadSabr(manifest, { sabrData })
    const parser = calls.parsers.get(SABR_MANIFEST_MIME_TYPE)()
    await rejectsWithCode(
      parser.start(`data:${SABR_MANIFEST_MIME_TYPE},%7B%7D`, {}),
      'player/sabr-unsupported')
    await rejectsWithCode(
      calls.schemes.get('sabr0')('sabr0://video', {}, 1).promise,
      'player/sabr-unsupported')
    await player.unload()
    assert.deepEqual(calls.unregistered,
      [['scheme', 'sabr0'], ['parser', SABR_MANIFEST_MIME_TYPE]])
    await player.destroy()
  })

  // Standalone setupSabr + createSabrSchemePlugin, per-load version
  // winning over sabrData's, abort reaching the callback signal.
  const { shaka, calls } = mockShaka()
  const hosted = setupSabr(shaka, sabrData, {
    innertubeClientVersion: '9.9.9',
    segmentRequest: (request, { signal }) => new Promise((_resolve, reject) => {
      assert.equal(request.innertubeClientVersion, '9.9.9')
      signal.addEventListener('abort', () => reject(new Error('host aborted')))
    })
  })
  assert.equal(hosted.sabrData.clientInfo.clientVersion, '9.9.9')
  const operation = calls.schemes.get('sabr0')('sabr0://audio', {}, 1)
  operation.abort()
  await rejectsWithCode(operation.promise, 'player/operation-failed')
  hosted.cleanup()
  hosted.cleanup() // idempotent
  assert.deepEqual(calls.unregistered,
    [['scheme', 'sabr0'], ['parser', SABR_MANIFEST_MIME_TYPE]])
  // A shaka build without the registration calls fails coded, and a
  // segment callback returning nothing is unsupported, not empty data.
  assert.throws(() => setupSabr({ Player: class {} }, sabrData),
    error => error.code === 'player/library-invalid')
  const emptyPlugin = createSabrSchemePlugin(sabrData, {
    segmentRequest: async () => null
  })
  await rejectsWithCode(emptyPlugin('sabr0://video', {}, 1).promise,
    'player/sabr-unsupported')
  assert.equal(OpenTubeXBridge.setupSabr, setupSabr)
  assert.equal(OpenTubeXBridge.SabrManifestParser, SabrManifestParser)
})

// Raw init/index documents: Rust hands them over as plain data
// (base64 in sabrData.initIndexDocuments, crossing the JSON command
// channel) or the host answers sabrInitIndexRequest. The manifest
// builder receives them through requestInitIndex(format) with
// init/index slices, the scheme plugin answers Shaka's `&init`
// requests from the same shared cache, cleanup aborts and drops it,
// and with no source at all init requests reject sabr-unsupported
// instead of inventing bytes. Mock Shaka only.
test('loadSabr init/index: host callback, Rust documents, cleanup, honest errors', async () => {
  const format = {
    itag: 248, lastModified: '1700000000000', mimeType: 'video/webm',
    bitrate: 2500000, initRange: { start: 0, end: 2 },
    indexRange: { start: 3, end: 4 }
  }
  const manifest = { scheme: 'sabr0', duration: 60, formats: [format], captions: [] }
  const sabrData = {
    scheme: 'sabr0', url: 'https://example.invalid/sabr?cpn=mock-cpn',
    poToken: 'mock-token', ustreamerConfig: 'mock-ustreamer-config'
  }
  const initUri = 'sabr0:video?formatId=248-1700000000000-&init'

  // Host callback: parser and scheme plugin share one fetch.
  const initRequests = []
  await withMockPlayer({}, async ({ player, calls }) => {
    await player.loadSabr(manifest, { sabrData })
    const parser = calls.parsers.get(SABR_MANIFEST_MIME_TYPE)()
    const built = await parser.start(
      `data:${SABR_MANIFEST_MIME_TYPE},${encodeURIComponent(JSON.stringify(manifest))}`, {})
    assert.deepEqual(built, { init: [1, 2, 3], index: [4, 5] })
    const response = await calls.schemes.get('sabr0')(initUri, {}, 1).promise
    assert.deepEqual([...new Uint8Array(response.data)], [1, 2, 3, 4, 5])
    assert.equal(initRequests.length, 1)
    assert.equal(initRequests[0].kind, 'init-index')
    assert.equal(initRequests[0].formatId, '248-1700000000000-')
    assert.equal(initRequests[0].itag, 248)
    assert.deepEqual(initRequests[0].initRange, { start: 0, end: 2 })
    assert.equal(initRequests[0].innertubeClientVersion, '2.20261223.01.00')
    // Cleanup (unload) drops the cache: the captured plugin now
    // fails honestly instead of serving the stale document.
    const plugin = calls.schemes.get('sabr0')
    await player.unload()
    assert.equal(calls.schemes.size, 0)
    await rejectsWithCode(plugin(initUri, {}, 1).promise,
      'player/operation-failed')
    await player.destroy()
  }, {
    config: { innertubeClientVersion: '2.20261223.01.00' },
    sabrInitIndexRequest: async request => {
      initRequests.push(request)
      return { data: new Uint8Array([1, 2, 3, 4, 5]) }
    },
    parseSabrManifest: async (manifestData, { requestInitIndex, hasInitIndexSource }) => {
      assert.equal(hasInitIndexSource, true)
      const doc = await requestInitIndex(manifestData.formats[0])
      const again = await requestInitIndex('248-1700000000000-')
      assert.equal(again, doc)
      return {
        init: [...new Uint8Array(doc.initData)],
        index: [...new Uint8Array(doc.indexData)]
      }
    }
  })

  // Documents from Rust as JSON data, no callbacks at all for
  // init/index or segments: `&init` is served, media segments still
  // reject sabr-unsupported.
  await withMockPlayer({}, async ({ player, calls }) => {
    attachPlayer(player)
    try {
      await send(JSON.stringify({
        type: 'loadSabr', manifest,
        sabrData: {
          ...sabrData,
          initIndexDocuments: [{
            itag: 248,
            data: Buffer.from([9, 8, 7, 6, 5]).toString('base64')
          }]
        }
      }))
      const response = await calls.schemes.get('sabr0')(initUri, {}, 1).promise
      assert.deepEqual([...new Uint8Array(response.data)], [9, 8, 7, 6, 5])
      await rejectsWithCode(
        calls.schemes.get('sabr0')(
          'sabr0:video?formatId=248-1700000000000-', {}, 1).promise,
        'player/sabr-unsupported')
      await player.destroy()
    } finally {
      attachPlayer(null)
    }
  })

  // No source: parser context says so, resolver and scheme plugin
  // reject sabr-unsupported naming the missing host input.
  await withMockPlayer({}, async ({ player, calls }) => {
    await player.loadSabr(manifest, { sabrData })
    const parser = calls.parsers.get(SABR_MANIFEST_MIME_TYPE)()
    await parser.start(
      `data:${SABR_MANIFEST_MIME_TYPE},${encodeURIComponent(JSON.stringify(manifest))}`, {})
    await rejectsWithCode(
      calls.schemes.get('sabr0')(initUri, {}, 1).promise,
      'player/sabr-unsupported')
    await player.destroy()
  }, {
    parseSabrManifest: async (_manifestData, { requestInitIndex, hasInitIndexSource }) => {
      assert.equal(hasInitIndexSource, false)
      await rejectsWithCode(requestInitIndex(format), 'player/sabr-unsupported')
      return {}
    }
  })

  // Cleanup aborts an in-flight init/index request; a truncated
  // document, an empty answer and a throwing callback fail coded.
  const { shaka, calls } = mockShaka()
  let hostSignal
  const hosted = setupSabr(shaka, sabrData, {
    manifestData: manifest,
    initIndexRequest: (_request, { signal }) => {
      hostSignal = signal
      return new Promise(() => {})
    }
  })
  assert.equal(hosted.hasInitIndexSource, true)
  const pending = hosted.requestInitIndex(format)
  hosted.cleanup()
  hosted.cleanup()
  assert.equal(hostSignal.aborted, true)
  await rejectsWithCode(pending, 'player/operation-failed')
  assert.deepEqual(calls.unregistered,
    [['scheme', 'sabr0'], ['parser', SABR_MANIFEST_MIME_TYPE]])
  const truncated = createSabrInitIndexResolver({
    manifestData: manifest,
    documents: [{ itag: 248, data: Buffer.from([1, 2]).toString('base64') }]
  })
  await rejectsWithCode(truncated.resolve(format), 'player/invalid-argument')
  const empty = createSabrInitIndexResolver({ initIndexRequest: async () => null })
  await rejectsWithCode(empty.resolve(format), 'player/sabr-unsupported')
  const throwing = createSabrInitIndexResolver({
    initIndexRequest: async () => { throw new Error('host down') }
  })
  await rejectsWithCode(throwing.resolve(format), 'player/operation-failed')
  assert.equal(OpenTubeXBridge.createSabrInitIndexResolver, createSabrInitIndexResolver)
})

// Hand-built UMP segment bytes (MEDIA_HEADER + MEDIA + MEDIA_END)
// for the mock host hooks below.
const protoVarint = (out, value) => {
  let v = BigInt(value)
  do {
    let byte = Number(v & 0x7fn)
    v >>= 7n
    if (v) byte |= 0x80
    out.push(byte)
  } while (v)
}
const protoField = (out, number, value) => {
  protoVarint(out, number << 3)
  protoVarint(out, value)
}
const protoBytes = (out, number, bytes) => {
  protoVarint(out, (number << 3) | 2)
  protoVarint(out, bytes.length)
  out.push(...bytes)
}
const umpVarint = value => value < 0x80 ? [value]
  : [0x80 | (value & 0x3f), value >> 6]
const umpPart = (type, payload) =>
  [...umpVarint(type), ...umpVarint(payload.length), ...payload]
// One complete segment as MEDIA_HEADER + MEDIA + MEDIA_END parts.
const umpSegment = (headerId, format, { isInit, sequence, data, startMs }) => {
  const formatId = []
  protoField(formatId, 1, format.itag)
  protoField(formatId, 2, Number(format.lastModified))
  if (format.xtags) protoBytes(formatId, 3, [...new TextEncoder().encode(format.xtags)])
  const header = []
  protoField(header, 1, headerId)
  if (isInit) protoField(header, 8, 1)
  if (sequence != null) protoField(header, 9, sequence)
  if (!isInit) {
    protoField(header, 11, startMs ?? (sequence - 1) * 6000)
    protoField(header, 12, 6000)
  }
  protoBytes(header, 13, formatId)
  protoField(header, 14, data.length)
  return [
    ...umpPart(20, header),
    ...umpPart(21, [...umpVarint(headerId), ...data]),
    ...umpPart(22, umpVarint(headerId))
  ]
}


// Bridge-built SABR playback path, mock Shaka + mock UMP host hook
// only: the minimal parser builds the VOD manifest (variants,
// timeline, segment references) from plain manifest data, and the
// scheme plugin extracts init/media segments from the raw UMP
// response the hook returns, caching segments sent ahead. This does
// not prove a real SABR session, Shaka decoding, or YouTube playback;
// the UMP bytes are hand-built here with the same part/field numbers
// the proven harness fetch measured.
test('loadSabr minimal parser + UMP hook: manifest, extraction, cache, honest errors', async () => {
  const audio = {
    itag: 140, lastModified: '1700000000000', mimeType: 'audio/mp4; codecs="mp4a.40.2"',
    bitrate: 128000, language: 'en', isOriginal: true,
    initRange: { start: 0, end: 3 }, indexRange: { start: 4, end: 5 }
  }
  const video = {
    itag: 248, lastModified: '1700000000000', mimeType: 'video/webm; codecs="vp9"',
    bitrate: 2500000, width: 1920, height: 1080, frameRate: 30,
    initRange: { start: 0, end: 3 }, indexRange: { start: 4, end: 5 }
  }
  const manifest = {
    scheme: 'sabr0', duration: 12, segmentDurationSec: 6,
    formats: [audio, video],
    captions: [{
      id: 'cap1', url: 'https://example.invalid/cap.vtt',
      label: 'English', language: 'en'
    }]
  }
  const sabrData = {
    scheme: 'sabr0', url: 'https://example.invalid/sabr?cpn=mock-cpn',
    poToken: 'mock-token', ustreamerConfig: 'mock-ustreamer-config'
  }
  const umpRequests = []
  await withMockPlayer({}, async ({ player, calls }) => {
    await player.loadSabr(manifest, { sabrData })
    const parser = calls.parsers.get(SABR_MANIFEST_MIME_TYPE)()
    parser.configure({})
    let filtered = null
    const built = await parser.start(
      `data:${SABR_MANIFEST_MIME_TYPE},${encodeURIComponent(JSON.stringify(manifest))}`,
      { filter: async m => { filtered = m } })
    assert.equal(filtered, built)
    assert.equal(built.type, 'SABR')
    assert.equal(built.presentationTimeline.duration, 12)
    assert.equal(built.presentationTimeline.static, true)
    assert.equal(built.variants.length, 1)
    assert.equal(built.variants[0].bandwidth, 2628000)
    assert.equal(built.variants[0].audio.codecs, 'mp4a.40.2')
    assert.equal(built.variants[0].video.codecs, 'vp9')
    assert.equal(built.textStreams.length, 1)
    assert.equal(built.textStreams[0].mimeType, 'text/vtt')
    const videoStream = built.variants[0].video
    await videoStream.createSegmentIndex()
    const references = videoStream.segmentIndex.references
    assert.deepEqual(references.map(r => [r.startTime, r.endTime]), [[0, 6], [6, 12]])
    assert.ok(references[0].getUris()[0].includes('formatId=248-1700000000000-'))
    assert.ok(references[0].getUris()[0].includes('&sq=1&startTimeMs=0'))
    assert.ok(references[0].getUris()[0].includes('&resolution=1080'))
    assert.ok(references[1].getUris()[0].includes('&sq=2&startTimeMs=6000'))
    // No init/index source: init data is not invented, Shaka asks the
    // scheme plugin for &init instead.
    assert.equal(references[0].initSegmentReference.initData, null)
    assert.ok(references[0].initSegmentReference.getUris()[0].endsWith('&init'))
    await parser.stop()

    const plugin = calls.schemes.get('sabr0')
    const init = await plugin(references[0].initSegmentReference.getUris()[0], {}, 1).promise
    assert.deepEqual([...new Uint8Array(init.data)], [10, 11, 12])
    assert.equal(umpRequests.at(-1).isInit, true)
    assert.deepEqual(umpRequests.at(-1).format,
      { itag: 248, lastModified: '1700000000000', xtags: '' })
    const first = await plugin(references[0].getUris()[0], {}, 1).promise
    assert.deepEqual([...new Uint8Array(first.data)], [21])
    assert.equal(first.fromCache, false)
    // Sequence 2 arrived ahead in the same UMP response: cached, so
    // the host hook is not called again for it.
    const hookCalls = umpRequests.length
    const second = await plugin(references[1].getUris()[0], {}, 1).promise
    assert.deepEqual([...new Uint8Array(second.data)], [22])
    assert.equal(second.fromCache, true)
    assert.equal(umpRequests.length, hookCalls)
    // Cleanup unregisters and kills the captured plugin: its stale
    // session must not serve segments after unload.
    await player.unload()
    await rejectsWithCode(plugin(references[1].getUris()[0], {}, 1).promise,
      'player/operation-failed')
    assert.equal(umpRequests.length, hookCalls)
    await player.destroy()
  }, {
    sabrUmpRequest: async request => {
      umpRequests.push(request)
      const format = request.format.itag === 140 ? audio : video
      if (request.isInit) {
        return new Uint8Array(umpSegment(1, format,
          { isInit: true, data: [10, 11, 12] }))
      }
      const sequence = request.sequenceNumber
      return {
        data: new Uint8Array([
          ...umpSegment(1, format, { sequence, data: [20 + sequence] }),
          // The server sends the next segment ahead in the same answer.
          ...umpSegment(2, format, { sequence: sequence + 1, data: [21 + sequence] })
        ])
      }
    }
  })

  // Explicit segment references win over the duration estimate, and
  // what the bridge cannot build rejects sabr-unsupported by name.
  const { shaka, calls } = mockShaka()
  const explicit = {
    ...manifest, segmentDurationSec: undefined,
    formats: [audio, video].map(format => ({
      ...format,
      segments: [{ startTime: 0, endTime: 12, sequenceNumber: 7, startTimeMs: 0 }]
    }))
  }
  const hosted = setupSabr(shaka, sabrData, { manifestData: explicit })
  const parser = calls.parsers.get(SABR_MANIFEST_MIME_TYPE)()
  parser.configure({})
  const built = await parser.start('data:application/sabr+json,%7B%7D', {})
  await built.variants[0].video.createSegmentIndex()
  assert.ok(built.variants[0].video.segmentIndex.references[0]
    .getUris()[0].includes('&sq=7'))
  hosted.cleanup()

  const noSegments = { ...manifest, segmentDurationSec: undefined }
  const bare = new SabrManifestParser({ manifestData: noSegments, shaka })
  bare.configure({})
  await assert.rejects(bare.start('data:application/sabr+json,%7B%7D', {}),
    error => error.code === 'player/sabr-unsupported' &&
      error.message.includes('segmentDurationSec'))
  // Live with no head source (no callback, no networking engine, no
  // manifest live.head) rejects instead of inventing a window.
  const live = new SabrManifestParser({
    manifestData: { ...manifest, live: { targetDurationSec: 6 } }, shaka
  })
  live.configure({})
  await assert.rejects(live.start('data:application/sabr+json,%7B%7D', {}),
    error => error.code === 'player/sabr-unsupported' &&
      error.message.includes('live head'))

  // An init/index document that cannot answer falls through to the
  // UMP hook instead of failing the &init request outright.
  const initFallback = createSabrSchemePlugin(sabrData, {
    initIndexDocuments: [{ itag: 999, data: Buffer.from([1]).toString('base64') }],
    umpRequest: async request => {
      assert.equal(request.isInit, true)
      return new Uint8Array(umpSegment(1, video, { isInit: true, data: [7, 8] }))
    }
  })
  const fallbackInit = await initFallback(
    'sabr0:video?formatId=248-1700000000000-&init', {}, 1).promise
  assert.deepEqual([...new Uint8Array(fallbackInit.data)], [7, 8])

  // Session answers and truncation fail honestly, without the SABR
  // URL or token in the message.
  const redirectOnly = createSabrSchemePlugin(sabrData, {
    umpRequest: async () => new Uint8Array(umpPart(43, [10, 3, 120, 121, 122]))
  })
  await assert.rejects(
    redirectOnly('sabr0:video?formatId=248-1700000000000-&sq=1&startTimeMs=0', {}, 1).promise,
    error => error.code === 'player/operation-failed' &&
      error.message.includes('SABR_REDIRECT') &&
      !error.message.includes('example.invalid') &&
      !error.message.includes('mock-token'))
  const parsed = parseSabrUmpResponse(new Uint8Array(
    umpSegment(1, video, { sequence: 3, data: [1, 2, 3] })))
  assert.equal(parsed.segments[0].complete, true)
  assert.equal(parsed.segments[0].startMs, 12000)
  assert.deepEqual([...new Uint8Array(parsed.segments[0].data)], [1, 2, 3])
  assert.throws(() => parseSabrUmpResponse(new Uint8Array([20, 5, 1])),
    error => error.code === 'player/operation-failed')
  assert.equal(OpenTubeXBridge.parseSabrUmpResponse, parseSabrUmpResponse)
})

// Plain-web UMP transport: the bridge builds the
// VideoPlaybackAbrRequest itself and POSTs it with fetch, applying
// redirect / playback-cookie / context answers to the next request.
// Mock fetch only; whether googlevideo answers a cross-origin POST
// from the app origin (CORS) is not proven here.
test('createWebSabrUmpRequest: encode, session echo, allowlist, failures', async () => {
  const audio = {
    itag: 140, lastModified: '1700000000000', mimeType: 'audio/mp4',
    bitrate: 128000, isOriginal: true
  }
  const video = {
    itag: 248, lastModified: '1700000000000', mimeType: 'video/webm',
    bitrate: 2500000, width: 1920, height: 1080
  }
  const url = 'https://rr1---sn-example.googlevideo.com/videoplayback?cpn=mock'
  const redirectUrl =
    'https://rr2---sn-example.googlevideo.com/videoplayback?cpn=mock'
  const posts = []
  const answers = [
    // Redirect + policy cookie + context update, no segment yet:
    // the scheme plugin retries, the transport echoes the state.
    new Uint8Array([
      ...umpPart(43, (() => {
        const part = []
        protoBytes(part, 1, [...new TextEncoder().encode(redirectUrl)])
        return part
      })()),
      ...umpPart(35, (() => {
        const part = []
        protoField(part, 4, 0)
        protoBytes(part, 7, [9, 8, 7])
        return part
      })()),
      ...umpPart(57, (() => {
        const part = []
        protoField(part, 1, 3)
        protoBytes(part, 3, [1, 2])
        protoField(part, 4, 1)
        return part
      })())
    ]),
    new Uint8Array(umpSegment(1, video, { isInit: true, data: [10, 11] }))
  ]
  const fetchMock = async (postUrl, init) => {
    posts.push({ url: postUrl, init })
    const body = answers[posts.length - 1]
    return {
      ok: true, status: 200,
      headers: { get: () => String(body.length) },
      arrayBuffer: async () => body.buffer.slice(
        body.byteOffset, body.byteOffset + body.byteLength)
    }
  }
  const hook = createWebSabrUmpRequest({
    fetch: fetchMock, formats: [audio, video]
  })
  const request = {
    url, format: { itag: 248, lastModified: '1700000000000', xtags: '' },
    formatId: '248-1700000000000-', isInit: true, streamKind: 'video',
    sequenceNumber: null, startTimeMs: 0, resolution: 1080,
    uri: 'sabr0:video?formatId=248-1700000000000-&init',
    poToken: Buffer.from([5, 6]).toString('base64'),
    ustreamerConfig: Buffer.from([7]).toString('base64'),
    clientInfo: { clientName: 'WEB', clientVersion: '2.0' }
  }
  const first = await hook(request, {})
  assert.ok(first.length > 0)
  const second = await hook(request, {})
  assert.deepEqual([...second],
    umpSegment(1, video, { isInit: true, data: [10, 11] }))
  assert.equal(posts.length, 2)
  assert.ok(posts[0].url.startsWith(`${url}&rn=0`))
  // The redirect target serves the retry, rn keeps counting.
  assert.ok(posts[1].url.startsWith(`${redirectUrl}&rn=1`))
  assert.equal(posts[0].init.method, 'POST')
  assert.equal(posts[0].init.headers['content-type'],
    'application/x-protobuf')
  assert.equal(posts[0].init.headers.accept, 'application/vnd.yt-ump')
  assert.equal(posts[0].init.credentials, 'omit')
  // Selected pair rides the body: audio 140 seeded from the
  // manifest formats, video 248 wanted; the retry also echoes the
  // playback cookie and the active context.
  const bodyText = body => [...body].join(',')
  const formatBytes = itag => {
    const out = []
    protoField(out, 1, itag)
    protoField(out, 2, 1700000000000)
    return out.join(',')
  }
  assert.ok(bodyText(posts[0].init.body).includes(formatBytes(140)))
  assert.ok(bodyText(posts[0].init.body).includes(formatBytes(248)))
  assert.ok(!bodyText(posts[0].init.body).includes('9,8,7'))
  assert.ok(bodyText(posts[1].init.body).includes('9,8,7'))
  assert.ok(bodyText(posts[1].init.body).includes('1,2'))
  assert.equal(OpenTubeXBridge.createWebSabrUmpRequest,
    createWebSabrUmpRequest)

  // The PO token never POSTs off the googlevideo allowlist, and a
  // refused fetch (network/CORS) or HTTP error names itself without
  // the session URL.
  let fetched = 0
  const counting = createWebSabrUmpRequest({
    fetch: async () => { fetched++; throw new Error('no') },
    formats: [audio, video]
  })
  await assert.rejects(
    counting({ ...request, url: 'https://example.invalid/videoplayback' }, {}),
    error => error.code === 'player/invalid-argument' &&
      !error.message.includes('example.invalid'))
  assert.equal(fetched, 0)
  await assert.rejects(counting(request, {}),
    error => error.code === 'player/operation-failed' &&
      error.message.includes('CORS') &&
      !error.message.includes('googlevideo'))
  const httpFail = createWebSabrUmpRequest({
    fetch: async () => ({
      ok: false, status: 403, headers: { get: () => null },
      arrayBuffer: async () => new ArrayBuffer(0)
    }),
    formats: [audio, video]
  })
  await assert.rejects(httpFail(request, {}),
    error => error.code === 'player/operation-failed' &&
      error.message.includes('HTTP 403'))
  // Through the scheme plugin, a redirect-only answer retries
  // inside the same Shaka operation and the segment lands.
  const retryPosts = []
  const retryHook = createWebSabrUmpRequest({
    fetch: async postUrl => {
      retryPosts.push(postUrl)
      const body = retryPosts.length === 1
        ? new Uint8Array(umpPart(43, (() => {
            const part = []
            protoBytes(part, 1, [...new TextEncoder().encode(redirectUrl)])
            return part
          })()))
        : new Uint8Array(umpSegment(1, video,
            { sequence: 1, data: [21] }))
      return {
        ok: true, status: 200, headers: { get: () => null },
        arrayBuffer: async () => body.buffer.slice(
          body.byteOffset, body.byteOffset + body.byteLength)
      }
    },
    formats: [audio, video]
  })
  const plugin = createSabrSchemePlugin(
    { scheme: 'sabr0', url, poToken: request.poToken,
      ustreamerConfig: request.ustreamerConfig },
    { umpRequest: retryHook })
  const segment = await plugin(
    'sabr0:video?formatId=248-1700000000000-&sq=1&startTimeMs=0&resolution=1080',
    {}, 1).promise
  assert.deepEqual([...new Uint8Array(segment.data)], [21])
  assert.equal(retryPosts.length, 2)
  assert.ok(retryPosts[1].startsWith(`${redirectUrl}&rn=1`))
  plugin.cleanup()

  // No audio format known anywhere: named, not invented.
  const unpaired = createWebSabrUmpRequest({ fetch: fetchMock })
  await assert.rejects(unpaired(request, {}),
    error => error.code === 'player/operation-failed' &&
      error.message.includes('no selected audio format'))
})

// SABR transport failure: a plain-web UMP fetch rejection
// (network/CORS) before any media segment, and a transport/HTTP
// failure after media was delivered, each switch loadSabr once to
// the direct/manifest fallback the caller already has (pre-media
// at startTime, mid-session at the last currentTime), or reject
// player/sabr-transport-unavailable when it has none. Mock fetch /
// fake transport + mock Shaka only; this does not prove
// googlevideo answers (or refuses) a cross-origin POST from the
// app origin, and no P0 gate item passes on it.
test('loadSabr SABR transport failure: fallback, classified error, mid-session',
  async () => {
    const formats = [
      { itag: 140, lastModified: '1700000000000', mimeType: 'audio/mp4',
        bitrate: 128000, isOriginal: true },
      { itag: 248, lastModified: '1700000000000', mimeType: 'video/webm',
        bitrate: 2500000 }
    ]
    const manifest = { scheme: 'sabr0', duration: 60, formats, captions: [] }
    const sabrData = {
      scheme: 'sabr0',
      url: 'https://rr1---sn-example.googlevideo.com/videoplayback?cpn=mock',
      poToken: Buffer.from([5]).toString('base64'),
      ustreamerConfig: Buffer.from([7]).toString('base64')
    }
    const initUri = 'sabr0:video?formatId=248-1700000000000-&init'
    const savedWindow = globalThis.window
    const savedFetch = globalThis.fetch
    // The plain-web shape setupSabr detects: window is the global
    // and fetch is the page's, here a CORS-style rejection.
    globalThis.window = globalThis
    globalThis.fetch = async () => { throw new TypeError('Failed to fetch') }
    try {
      // Rejection during the load (Shaka wraps the segment failure
      // in its own error): the explicit DASH fallback loads instead
      // and loadSabr resolves, with the switch on the event stream.
      await withMockPlayer({}, async ({ player, calls, events }) => {
        let loads = 0
        calls.lastPlayer.load = async (url, startTime, mimeType) => {
          calls.load.push([url, startTime, mimeType])
          if (++loads > 1) return
          const plugin = calls.schemes.get('sabr0')
          await assert.rejects(
            plugin(initUri, { method: 'GET', headers: {} }, 1, () => {}).promise,
            error => error.sabrTransportFailure ===
              'plain-web-ump-fetch-rejected')
          throw new Error('Shaka wrapped segment failure')
        }
        await player.loadSabr(manifest, {
          sabrData, startTime: 3,
          fallbackSource: { url: 'https://example.invalid/fallback.mpd',
            mimeType: 'application/dash+xml' }
        })
        assert.deepEqual(calls.load.map(([url, startTime, mimeType]) =>
          [String(url).startsWith('data:'), startTime, mimeType]), [
          [true, 3, SABR_MANIFEST_MIME_TYPE],
          [false, 3, 'application/dash+xml']
        ])
        assert.equal(calls.load[1][0], 'https://example.invalid/fallback.mpd')
        assert.ok(!calls.schemes.has('sabr0'), 'SABR scheme torn down')
        const fallbackEvents = events.filter(
          ([type]) => type === 'sabr:transport-fallback')
        assert.equal(fallbackEvents.length, 1)
        assert.equal(fallbackEvents[0][1].reason,
          'plain-web-ump-fetch-rejected')
        assert.equal(fallbackEvents[0][1].fallbackMimeType,
          'application/dash+xml')
        assert.ok(!JSON.stringify(fallbackEvents).includes('example.invalid'))
        await player.destroy()
      })

      // Rejection on the first segment request after the load
      // already resolved: the embedded HLS fallback still switches.
      await withMockPlayer({}, async ({ player, calls, events }) => {
        await player.loadSabr(
          { ...manifest, hlsManifestUrl: 'https://example.invalid/live.m3u8' },
          { sabrData })
        const plugin = calls.schemes.get('sabr0')
        await assert.rejects(
          plugin(initUri, { method: 'GET', headers: {} }, 1, () => {}).promise,
          /network or CORS/)
        await new Promise(resolve => setTimeout(resolve, 0))
        assert.deepEqual(calls.load.at(-1),
          ['https://example.invalid/live.m3u8', null, 'application/x-mpegurl'])
        assert.equal(events.filter(
          ([type]) => type === 'sabr:transport-fallback').length, 1)
        await player.destroy()
      })

      // No fallback anywhere: classified rejection, not a generic
      // Shaka failure, and a malformed explicit fallback is refused
      // before anything loads.
      await withMockPlayer({}, async ({ player, calls, events }) => {
        await rejectsWithCode(player.loadSabr(manifest, {
          sabrData, fallbackSource: { url: 'https://example.invalid/page' }
        }), 'player/invalid-argument')
        assert.equal(calls.load.length, 0)
        let loads = 0
        calls.lastPlayer.load = async (url, startTime, mimeType) => {
          calls.load.push([url, startTime, mimeType])
          if (++loads > 1) return
          const plugin = calls.schemes.get('sabr0')
          await plugin(initUri, { method: 'GET', headers: {} }, 1, () => {})
            .promise.catch(() => {})
          throw new Error('Shaka wrapped segment failure')
        }
        await rejectsWithCode(
          player.loadSabr(manifest, { sabrData }),
          'player/sabr-transport-unavailable')
        assert.equal(calls.load.length, 1, 'no fallback load attempted')
        assert.equal(events.filter(
          ([type]) => type === 'sabr:transport-failed').length, 1)
        await player.destroy()
      })
    } finally {
      if (savedWindow === undefined) delete globalThis.window
      else globalThis.window = savedWindow
      globalThis.fetch = savedFetch
    }

    // After a media segment arrived, a later fetch rejection
    // switches once mid-session, resuming at the last currentTime
    // (42), not the load's startTime (3). A second request on the
    // torn-down plugin cannot switch again: no loop.
    const segmentAnswer = () => {
      const body = new Uint8Array(umpSegment(1, formats[1],
        { sequence: 1, data: [21] }))
      return {
        ok: true, status: 200, headers: { get: () => null },
        arrayBuffer: async () => body.buffer.slice(
          body.byteOffset, body.byteOffset + body.byteLength)
      }
    }
    const playOneSegmentThenFail = async (hook, resumeAt) => {
      await withMockPlayer({}, async ({ player, video, calls, events }) => {
        await player.loadSabr(manifest, {
          sabrData, sabrUmpRequest: hook, startTime: 3,
          fallbackSource: 'https://example.invalid/fallback.mpd'
        })
        const plugin = calls.schemes.get('sabr0')
        const segment = await plugin(
          'sabr0:video?formatId=248-1700000000000-&sq=1&startTimeMs=0',
          { method: 'GET', headers: {} }, 1, () => {}).promise
        assert.deepEqual([...new Uint8Array(segment.data)], [21])
        video.currentTime = resumeAt
        await assert.rejects(plugin(
          'sabr0:video?formatId=248-1700000000000-&sq=2&startTimeMs=5000',
          { method: 'GET', headers: {} }, 1, () => {}).promise)
        await new Promise(resolve => setTimeout(resolve, 0))
        assert.deepEqual(calls.load.at(-1),
          ['https://example.invalid/fallback.mpd', resumeAt,
            'application/dash+xml'])
        assert.equal(calls.load.length, 2, 'exactly one fallback load')
        assert.ok(!calls.schemes.has('sabr0'), 'SABR scheme torn down')
        const fallbackEvents = events.filter(
          ([type]) => type === 'sabr:transport-fallback')
        assert.equal(fallbackEvents.length, 1)
        assert.equal(fallbackEvents[0][1].midSession, true)
        assert.equal(fallbackEvents[0][1].resumeTime, resumeAt)
        // The captured plugin is cleaned up; asking it again is a
        // plain rejection and never a second switch.
        await assert.rejects(plugin(
          'sabr0:video?formatId=248-1700000000000-&sq=3&startTimeMs=10000',
          { method: 'GET', headers: {} }, 1, () => {}).promise)
        await new Promise(resolve => setTimeout(resolve, 0))
        assert.equal(calls.load.length, 2, 'fallback does not loop')
        assert.equal(events.filter(
          ([type]) => type === 'sabr:transport-fallback').length, 1)
        await player.destroy()
      })
    }
    let fetches = 0
    await playOneSegmentThenFail(createWebSabrUmpRequest({
      formats,
      fetch: async () => {
        if (++fetches > 1) throw new TypeError('Failed to fetch')
        return segmentAnswer()
      }
    }), 42)

    // Same switch when the mid-session answer is an HTTP failure
    // instead of a fetch rejection.
    fetches = 0
    await playOneSegmentThenFail(createWebSabrUmpRequest({
      formats,
      fetch: async () => {
        if (++fetches > 1) {
          return { ok: false, status: 403, headers: { get: () => null } }
        }
        return segmentAnswer()
      }
    }), 17)

    // And when the transport is the host hook itself failing
    // mid-session (the packaged path, no plain-web fetch).
    let hostCalls = 0
    await playOneSegmentThenFail(async () => {
      if (++hostCalls > 1) throw new Error('host POST answered HTTP 500')
      return new Uint8Array(umpSegment(1, formats[1],
        { sequence: 1, data: [21] }))
    }, 23)

    // Pre-media HTTP answers still never switch: only the fetch
    // rejection is recoverable before any segment arrived.
    await withMockPlayer({}, async ({ player, calls, events }) => {
      await player.loadSabr(manifest, {
        sabrData,
        sabrUmpRequest: createWebSabrUmpRequest({
          formats,
          fetch: async () => ({
            ok: false, status: 403, headers: { get: () => null }
          })
        }),
        fallbackSource: 'https://example.invalid/fallback.mpd'
      })
      const plugin = calls.schemes.get('sabr0')
      await assert.rejects(
        plugin(initUri, { method: 'GET', headers: {} }, 1, () => {}).promise,
        /HTTP 403/)
      await new Promise(resolve => setTimeout(resolve, 0))
      assert.equal(calls.load.length, 1, 'no fallback on pre-media HTTP')
      assert.equal(events.filter(([type]) =>
        type.startsWith('sabr:transport-')).length, 0)
      await player.destroy()
    })
  })

// Plain-web SSAP echo: a CUEPOINT_LIST break is reported as an
// ssapPlaybackInfo (field 24) on every later POST, as the net host
// reports it, because SABR withholds the segment that ends the
// break until a request does. Mock fetch only.
test('createWebSabrUmpRequest: cuepoint echo, dedupe, malformed skip',
  async () => {
    const audio = {
      itag: 140, lastModified: '1700000000000', mimeType: 'audio/mp4',
      bitrate: 128000, isOriginal: true
    }
    const video = {
      itag: 248, lastModified: '1700000000000', mimeType: 'video/webm',
      bitrate: 2500000
    }
    const protoDouble = (out, number, value) => {
      protoVarint(out, (number << 3) | 1)
      const view = new DataView(new ArrayBuffer(8))
      view.setFloat64(0, value, true)
      out.push(...new Uint8Array(view.buffer))
    }
    const cuepointList = (identifier, totalSec, playheadSec, ticks) => {
      const cuepoint = []
      protoDouble(cuepoint, 3, totalSec)
      protoDouble(cuepoint, 4, playheadSec)
      protoBytes(cuepoint, 6, [...new TextEncoder().encode(identifier)])
      const timeRange = []
      protoField(timeRange, 1, ticks)
      protoField(timeRange, 3, 1000)
      const entry = []
      protoBytes(entry, 1, cuepoint)
      protoBytes(entry, 4, timeRange)
      const list = []
      protoBytes(list, 1, entry)
      return umpPart(69, list)
    }
    const posts = []
    const answers = [
      // Break at (120 - 5) s, 30.5 s long; then the same break
      // re-sent with other times (first report stands), a break
      // with a non-finite duration (skipped), and an over-long
      // identifier (skipped).
      new Uint8Array(cuepointList('break-1', 30.5, 5, 120000)),
      new Uint8Array([
        ...cuepointList('break-1', 99, 0, 0),
        ...cuepointList('break-nan', NaN, 0, 0),
        ...cuepointList('x'.repeat(257), 1, 0, 0),
        ...umpSegment(1, video, { isInit: true, data: [10] })
      ]),
      new Uint8Array(umpSegment(1, video, { isInit: true, data: [10] }))
    ]
    const hook = createWebSabrUmpRequest({
      fetch: async (postUrl, init) => {
        posts.push(init.body)
        const body = answers[posts.length - 1]
        return {
          ok: true, status: 200, headers: { get: () => null },
          arrayBuffer: async () => body.buffer.slice(
            body.byteOffset, body.byteOffset + body.byteLength)
        }
      },
      formats: [audio, video]
    })
    const request = {
      url: 'https://rr1---sn-example.googlevideo.com/videoplayback?cpn=mock',
      format: { itag: 248, lastModified: '1700000000000', xtags: '' },
      formatId: '248-1700000000000-', isInit: true, streamKind: 'video',
      startTimeMs: 0, resolution: 1080,
      uri: 'sabr0:video?formatId=248-1700000000000-&init',
      poToken: Buffer.from([5]).toString('base64'),
      ustreamerConfig: Buffer.from([7]).toString('base64'),
      clientInfo: { clientName: 'WEB', clientVersion: '2.0' }
    }
    await hook(request, {})
    await hook(request, {})
    await hook(request, {})
    // The exact SsapPlaybackInfo the net host encodes for this
    // break: field 24 { 7: 'break-1', 8: 11, 10: 115000, 11: 30500 }.
    const info = []
    protoBytes(info, 7, [...new TextEncoder().encode('break-1')])
    protoField(info, 8, 11)
    protoField(info, 10, 115000)
    protoField(info, 11, 30500)
    const reported = []
    protoBytes(reported, 24, info)
    const bodyText = body => [...body].join(',')
    assert.ok(!bodyText(posts[0]).includes(reported.join(',')))
    assert.ok(bodyText(posts[1]).includes(reported.join(',')))
    // Still reported on the next POST, once, with the first times;
    // the skipped breaks never appear.
    assert.ok(bodyText(posts[2]).includes(reported.join(',')))
    assert.equal(bodyText(posts[2]).split(reported.join(',')).length, 2)
    assert.ok(!bodyText(posts[2]).includes(
      [...new TextEncoder().encode('break-nan')].join(',')))
    assert.ok(!bodyText(posts[2]).includes('120,120,120'))
  })

// Live SABR: the parser builds the app's live window from the head
// the scheme plugin reads out of LIVE_METADATA, segment indexes list
// estimated sq references, consecutive requests continue after the
// delivered segment, and a delivered segment that lands off-estimate
// re-times the window. Mock Shaka + hand-built UMP only; no real
// SABR session, decoding, or playback is proven.
test('SABR live manifest: head, window, continuation, retime, stop', async () => {
  const audio = {
    itag: 140, lastModified: '1700000000000', mimeType: 'audio/mp4; codecs="mp4a.40.2"',
    bitrate: 128000, language: 'en', isOriginal: true
  }
  const video = {
    itag: 248, lastModified: '1700000000000', mimeType: 'video/webm; codecs="vp9"',
    bitrate: 2500000, width: 1920, height: 1080, frameRate: 30
  }
  const manifest = {
    scheme: 'sabr-live', duration: 0,
    live: { targetDurationSec: 6 },
    formats: [audio, video],
    liveCaptions: [{
      itag: 999, lastModified: '1700000000000', label: 'English', language: 'en'
    }]
  }
  const liveMetadata = (sequence, timeMs) => {
    const payload = []
    protoField(payload, 3, sequence)
    protoField(payload, 4, timeMs)
    protoField(payload, 12, timeMs - 60000)
    protoField(payload, 13, 1000)
    protoField(payload, 14, timeMs - 12000)
    protoField(payload, 15, 1000)
    return umpPart(31, payload)
  }
  // Head parsing alone: seekable ticks become ms, junk is no head.
  const parsedHead = parseSabrUmpResponse(
    new Uint8Array(liveMetadata(100, 594000))).liveHead
  assert.deepEqual(
    [parsedHead.sequenceNumber, parsedHead.timeMs,
      parsedHead.minSeekableTimeMs, parsedHead.maxSeekableTimeMs],
    [100, 594000, 534000, 582000])
  assert.equal(parseSabrLiveHead({ headSequenceNumber: 0, headTimeMs: 1 }), null)
  assert.equal(OpenTubeXBridge.parseSabrLiveHead, parseSabrLiveHead)

  const requests = []
  const { shaka, calls } = mockShaka()
  const hosted = setupSabr(shaka,
    { scheme: 'sabr-live', url: 'https://example.invalid/sabr' }, {
      manifestData: manifest,
      umpRequest: async request => {
        requests.push(request)
        if (request.isLiveHead) {
          return new Uint8Array([
            ...liveMetadata(100, 594000),
            ...umpSegment(1, audio, { sequence: 100, data: [1], startMs: 594000 })
          ])
        }
        const format = request.format.itag === 140 ? audio : video
        if (format === video) {
          // Newer head plus a segment landing 5 s off its estimate.
          return new Uint8Array([
            ...liveMetadata(102, 606000),
            ...umpSegment(1, video, { sequence: 96, data: [9], startMs: 565000 })
          ])
        }
        const sequence = request.windowSequenceNumber
        return new Uint8Array(umpSegment(1, audio, {
          sequence, data: [sequence], startMs: 534000 + (sequence - 90) * 6000
        }))
      }
    })
  const parser = calls.parsers.get(SABR_MANIFEST_MIME_TYPE)()
  parser.configure({})
  const built = await parser.start('data:application/sabr+json,%7B%7D', {})
  // The head was asked for as an audio request at the live edge,
  // naming the video format, with no sequence number to match.
  assert.equal(requests[0].isLiveHead, true)
  assert.equal(requests[0].streamKind, 'audio')
  assert.equal(requests[0].sequenceNumber, null)
  assert.equal(requests[0].startTimeMs, Number.MAX_SAFE_INTEGER)
  assert.equal(requests[0].videoFormatId, '248-1700000000000-')
  assert.equal(built.startTime, null)
  assert.equal(built.presentationTimeline.static, false)
  assert.equal(built.presentationTimeline.clampLiveEdge, true)
  assert.equal(built.presentationTimeline.delay, 24)
  assert.equal(built.textStreams.length, 1)
  assert.equal(built.textStreams[0].mimeType, 'text/mp4')
  const { audio: audioStream, video: videoStream } = built.variants[0]
  await audioStream.createSegmentIndex()
  await videoStream.createSegmentIndex()
  await built.textStreams[0].createSegmentIndex()
  const audioRefs = audioStream.segmentIndex.references
  assert.deepEqual(audioRefs.map(r => [r.startTime, r.endTime]).slice(0, 2),
    [[534, 540], [540, 546]])
  assert.equal(audioRefs.at(-1).endTime, 600)
  assert.ok(audioRefs[0].getUris()[0].includes(
    '&windowGeneration=0&targetDurationMs=6000&startTimeMs=537000&sq=90'))
  assert.equal(audioRefs[0].initSegmentReference, null)
  assert.ok(built.textStreams[0].segmentIndex.references[0]
    .getUris()[0].startsWith('sabr-live:text?formatId=999-'))

  const plugin = calls.schemes.get('sabr-live')
  // First live request looks up by time (no sq to match); the next
  // consecutive one continues after the delivered segment.
  const first = await plugin(audioRefs[0].getUris()[0], {}, 1).promise
  assert.deepEqual([...new Uint8Array(first.data)], [90])
  assert.equal(requests.at(-1).sequenceNumber, null)
  assert.equal(requests.at(-1).windowSequenceNumber, 90)
  const second = await plugin(audioRefs[1].getUris()[0], {}, 1).promise
  assert.deepEqual([...new Uint8Array(second.data)], [91])
  assert.equal(requests.at(-1).sequenceNumber, 91)
  assert.equal(requests.at(-1).startTimeMs, 543000)

  // A newer head extends the window; the off-estimate delivered
  // segment then re-times and renumbers it (generation 1).
  const videoRefs = videoStream.segmentIndex.references
  const delivered = await plugin(videoRefs[5].getUris()[0], {}, 1).promise
  assert.deepEqual([...new Uint8Array(delivered.data)], [9])
  const retimed = videoStream.segmentIndex.references
  assert.ok(retimed.at(-1).getUris()[0].includes('&windowGeneration=1'))
  assert.ok(retimed.at(-1).getUris()[0].includes('&sq=102'))
  assert.ok(Math.abs(retimed.at(-1).startTime - 606) < 0.01)

  // After stop the window is unsubscribed: a later head changes
  // nothing, and cleanup kills the captured plugin.
  await parser.stop()
  const refCount = retimed.length
  await plugin('sabr-live:live?formatId=140-1700000000000-' +
    '&videoFormatId=248-1700000000000-', {}, 1).promise
  assert.equal(videoStream.segmentIndex.references.length, refCount)
  hosted.cleanup()
  await rejectsWithCode(
    plugin(audioRefs[0].getUris()[0], {}, 1).promise,
    'player/operation-failed')

  // A plain manifest head builds a window with no request source;
  // a missing target duration rejects by name.
  const plain = new SabrManifestParser({
    manifestData: {
      ...manifest,
      live: {
        targetDurationSec: 6,
        head: {
          sequenceNumber: 10, timeMs: 54000,
          minSeekableTimeMs: 0, maxSeekableTimeMs: 42000
        }
      }
    },
    shaka
  })
  plain.configure({})
  const plainBuilt = await plain.start('data:application/sabr+json,%7B%7D', {})
  assert.equal(plainBuilt.startTime, null)
  await plain.stop()
  const badTarget = new SabrManifestParser({
    manifestData: { ...manifest, live: { targetDurationSec: 0 } }, shaka
  })
  badTarget.configure({})
  await assert.rejects(
    badTarget.start('data:application/sabr+json,%7B%7D', {}),
    error => error.code === 'player/sabr-unsupported' &&
      error.message.includes('targetDurationSec'))
})

// Live window cap: the head is server data, so a seekable range or
// a sequence jump claiming millions of segments clamps to the
// newest 100,000 instead of building references until the host
// hangs, and a min-seekable past the head time still builds the
// one-segment window instead of crashing on an empty one.
test('SABR live window: huge seekable range and head jump clamp', async () => {
  const audio = {
    itag: 140, lastModified: '1700000000000', mimeType: 'audio/mp4; codecs="mp4a.40.2"',
    bitrate: 128000, language: 'en', isOriginal: true
  }
  const video = {
    itag: 248, lastModified: '1700000000000', mimeType: 'video/webm; codecs="vp9"',
    bitrate: 2500000, width: 1920, height: 1080, frameRate: 30
  }
  const manifestWithHead = (scheme, head) => ({
    scheme, duration: 0,
    live: { targetDurationSec: 6, head },
    formats: [audio, video]
  })
  const { shaka, calls } = mockShaka()

  const huge = new SabrManifestParser({
    manifestData: manifestWithHead('sabr-live-cap', {
      sequenceNumber: 2_000_000, timeMs: 12_000_000_000,
      minSeekableTimeMs: 0, maxSeekableTimeMs: 11_999_988_000
    }),
    shaka
  })
  huge.configure({})
  const hugeBuilt = await huge.start('data:application/sabr+json,%7B%7D', {})
  await hugeBuilt.variants[0].audio.createSegmentIndex()
  const hugeRefs = hugeBuilt.variants[0].audio.segmentIndex.references
  assert.equal(hugeRefs.length, 100_000)
  assert.ok(hugeRefs[0].getUris()[0].includes('&sq=1900001'))
  assert.ok(hugeRefs.at(-1).getUris()[0].includes('&sq=2000000'))
  await huge.stop()

  const future = new SabrManifestParser({
    manifestData: manifestWithHead('sabr-live-future', {
      sequenceNumber: 10, timeMs: 54_000,
      minSeekableTimeMs: 999_999_000, maxSeekableTimeMs: 999_999_000
    }),
    shaka
  })
  future.configure({})
  const futureBuilt = await future.start('data:application/sabr+json,%7B%7D', {})
  await futureBuilt.variants[0].audio.createSegmentIndex()
  const futureRefs = futureBuilt.variants[0].audio.segmentIndex.references
  assert.equal(futureRefs.length, 1)
  assert.ok(futureRefs[0].getUris()[0].includes('&sq=10'))
  await future.stop()

  // A later head jumping millions of sequences appends only the
  // newest capped range. No segment index is opened here: the mock
  // mergeAndEvict is quadratic, and the timeline's notified list
  // already proves what the window built.
  const liveMetadata = (sequence, timeMs) => {
    const payload = []
    protoField(payload, 3, sequence)
    protoField(payload, 4, timeMs)
    protoField(payload, 12, timeMs - 60_000)
    protoField(payload, 13, 1000)
    protoField(payload, 14, timeMs - 12_000)
    protoField(payload, 15, 1000)
    return umpPart(31, payload)
  }
  let headCalls = 0
  const hosted = setupSabr(shaka,
    { scheme: 'sabr-live-jump', url: 'https://example.invalid/sabr' }, {
      manifestData: manifestWithHead('sabr-live-jump', null),
      umpRequest: async request => {
        assert.equal(request.isLiveHead, true)
        headCalls++
        return new Uint8Array(headCalls === 1
          ? liveMetadata(100, 594_000)
          : liveMetadata(5_000_000, 30_000_000_000))
      }
    })
  const parser = calls.parsers.get(SABR_MANIFEST_MIME_TYPE)()
  parser.configure({})
  const built = await parser.start('data:application/sabr+json,%7B%7D', {})
  const notified = built.presentationTimeline.notified
  assert.equal(notified.length, 11)
  const plugin = calls.schemes.get('sabr-live-jump')
  await plugin('sabr-live-jump:live?formatId=140-1700000000000-' +
    '&videoFormatId=248-1700000000000-', {}, 1).promise
  assert.equal(notified.length, 11 + 100_000)
  assert.equal(notified[11].sequenceNumber, 4_900_001)
  assert.equal(notified.at(-1).sequenceNumber, 5_000_000)
  await parser.stop()
  hosted.cleanup()
})

// VOD segment lists derived from the init/index document itself:
// MP4 sidx for the audio format, WebM cues for the video format, with
// no format.segments and no segmentDurationSec estimate to lean on.
// Hand-built index bytes + mock Shaka only; no real SABR session,
// decoding, or playback is proven.
// Offline UMP hardening, mirroring the net parser: wrapped proto
// ints do not alias wanted values, server error text is reduced
// to an identifier, metadata and non-contributing MEDIA frames
// charge a budget, bytes after MEDIA_END stay out of the finished
// segment, and a live head with a negative or inverted window is
// not trusted.
test('SABR UMP parser: wrapped ints, error kind, budgets, head shape', () => {
  const headerWithItag = itag => {
    const formatId = []
    protoField(formatId, 1, itag)
    protoField(formatId, 2, 1700000000000)
    const header = []
    protoField(header, 1, 1)
    protoField(header, 9, 2)
    protoField(header, 11, 6000)
    protoField(header, 12, 6000)
    protoBytes(header, 13, formatId)
    protoField(header, 14, 3)
    return [
      ...umpPart(20, header),
      ...umpPart(21, [1, 1, 2, 3]),
      ...umpPart(22, [1])
    ]
  }
  assert.equal(
    parseSabrUmpResponse(new Uint8Array(headerWithItag(248)))
      .segments[0].formatId,
    '248-1700000000000-')
  assert.equal(
    parseSabrUmpResponse(new Uint8Array(headerWithItag(2 ** 32 + 248)))
      .segments[0].formatId,
    null)

  const protection = []
  protoField(protection, 1, 2 ** 32 + 3)
  assert.equal(
    parseSabrUmpResponse(new Uint8Array(umpPart(58, protection)))
      .streamProtectionStatus,
    null)

  const errorWithKind = kind => {
    const payload = []
    protoBytes(payload, 1, [...new TextEncoder().encode(kind)])
    protoField(payload, 2, 7)
    return parseSabrUmpResponse(new Uint8Array(umpPart(44, payload))).sabrError
  }
  assert.deepEqual(errorWithKind('SABR_ERROR_X'),
    { type: 'SABR_ERROR_X', code: 7 })
  assert.deepEqual(errorWithKind('bad kind! '.repeat(20)),
    { type: 'unknown', code: 7 })

  // Redirects, empty MEDIA frames, and data-bearing MEDIA frames
  // for no selected header all charge the same budget: none of
  // them contributes segment bytes the media cap could bound.
  for (const part of [umpPart(43, []), umpPart(21, [1]),
    umpPart(21, [99, 120])]) {
    const body = []
    for (let i = 0; i <= 4096; i++) body.push(...part)
    assert.throws(() => parseSabrUmpResponse(new Uint8Array(body)),
      error => error.code === 'player/operation-failed' &&
        error.message.includes('too many metadata parts'))
  }

  // MEDIA after MEDIA_END does not join the finished segment.
  const finished = parseSabrUmpResponse(new Uint8Array(
    [...headerWithItag(248), ...umpPart(21, [1, 99, 98])])).segments[0]
  assert.equal(finished.byteLength, 3)
  assert.deepEqual([...new Uint8Array(finished.data)], [1, 2, 3])

  assert.equal(
    parseSabrLiveHead({ headSequenceNumber: 100, headTimeMs: -1 }), null)
  const inverted = parseSabrLiveHead({
    headSequenceNumber: 100, headTimeMs: 594000,
    minSeekableTimeTicks: 590000, minSeekableTimescale: 1000,
    maxSeekableTimeTicks: 582000, maxSeekableTimescale: 1000
  })
  assert.deepEqual(
    [inverted.minSeekableTimeMs, inverted.maxSeekableTimeMs],
    [594000, 594000])
})

test('SABR VOD segments from sidx/cues: derivation, fallback, honest errors', async () => {
  const u32 = value => [(value >>> 24) & 255, (value >>> 16) & 255,
    (value >>> 8) & 255, value & 255]
  const u16 = value => [(value >>> 8) & 255, value & 255]
  const sidx = (version, timescale, earliest, refs) => {
    const body = [
      version, 0, 0, 0, ...u32(1), ...u32(timescale),
      ...(version === 0 ? u32(earliest) : [...u32(0), ...u32(earliest)]),
      ...(version === 0 ? u32(0) : [...u32(0), ...u32(0)]),
      ...u16(0), ...u16(refs.length),
      ...refs.flatMap(([size, duration]) => [...u32(size), ...u32(duration), ...u32(0x80000000)])
    ]
    return [...u32(body.length + 8), ...new TextEncoder().encode('sidx'), ...body]
  }
  const ebml = (id, payload) => [...id, 0x80 | payload.length, ...payload]
  const ebmlUint = value => {
    const bytes = []
    do { bytes.unshift(value & 255); value = Math.floor(value / 256) } while (value > 0)
    return bytes
  }
  const float64 = value => {
    const view = new DataView(new ArrayBuffer(8))
    view.setFloat64(0, value)
    return [...new Uint8Array(view.buffer)]
  }
  const webmInit = [
    ...ebml([0x1a, 0x45, 0xdf, 0xa3], [0x42, 0x86, 0x81, 0x01]),
    0x18, 0x53, 0x80, 0x67, 0xff, // Segment, unknown size
    ...ebml([0x15, 0x49, 0xa9, 0x66], [
      ...ebml([0x2a, 0xd7, 0xb1], ebmlUint(1000000)),
      ...ebml([0x44, 0x89], float64(12000))
    ])
  ]
  const segmentOffset = ebml([0x1a, 0x45, 0xdf, 0xa3], [0, 0, 0, 0]).length + 5
  const cuePoint = (time, cluster) => ebml([0xbb], [
    ...ebml([0xb3], ebmlUint(time)),
    ...ebml([0xb7], [
      ...ebml([0x87], ebmlUint(1)),
      ...ebml([0xf1], ebmlUint(cluster))
    ])
  ])
  const cues = ebml([0x1c, 0x53, 0xbb, 0x6b],
    [...cuePoint(0, 1000), ...cuePoint(4000, 3000), ...cuePoint(8000, 6000)])

  // Pure derivation: sidx v1 earliest time, cues byte ranges.
  const v1 = parseSabrSegmentIndex({
    mimeType: 'audio/mp4', indexOffset: 100,
    indexData: new Uint8Array(sidx(1, 90000, 90000, [[50, 450000], [60, 630000]]))
  })
  assert.deepEqual(v1.map(r => [r.startTime, r.endTime, r.sequenceNumber, r.startTimeMs]),
    [[1, 6, 1, 1000], [6, 13, 2, 6000]])
  assert.equal(v1[0].startByte, 100 + sidx(1, 90000, 90000, [[50, 450000], [60, 630000]]).length)
  assert.equal(v1[1].endByte, v1[1].startByte + 59)
  const fromCues = parseSabrSegmentIndex({
    mimeType: 'video/webm', initData: new Uint8Array(webmInit),
    indexData: new Uint8Array(cues), duration: 99
  })
  assert.deepEqual(fromCues.map(r => [r.startTime, r.endTime]),
    [[0, 4], [4, 8], [8, 12]]) // Info duration ends the last cue
  assert.deepEqual(fromCues.map(r => [r.startByte, r.endByte]), [
    [segmentOffset + 1000, segmentOffset + 2999],
    [segmentOffset + 3000, segmentOffset + 5999],
    [segmentOffset + 6000, null]
  ])
  assert.equal(OpenTubeXBridge.parseSabrSegmentIndex, parseSabrSegmentIndex)
  // Malformed indexes reject by name instead of estimating.
  for (const bad of [
    { mimeType: 'audio/mp4', indexData: new Uint8Array(sidx(0, 0, 0, [[10, 10]])) },
    { mimeType: 'audio/mp4', indexData: new Uint8Array([0, 0, 0, 8, 102, 116, 121, 112]) },
    { mimeType: 'video/webm', initData: new Uint8Array(webmInit),
      indexData: new Uint8Array(cues.slice(0, -3)) }
  ]) {
    assert.throws(() => parseSabrSegmentIndex(bad),
      error => error.code === 'player/sabr-unsupported')
  }

  // Manifest integration: neither format carries segments or an
  // estimate; the documents alone build the segment indexes.
  const mp4Init = [...u32(16), ...new TextEncoder().encode('ftyp'), 0, 0, 0, 0, 0, 0, 0, 0]
  const mp4Index = sidx(0, 1000, 0, [[100, 5000], [140, 7000]])
  const documentFor = (itag, init, index) => ({
    itag,
    data: Buffer.from([...init, ...index]).toString('base64'),
    initRange: { start: 0, end: init.length - 1 },
    indexRange: { start: init.length, end: init.length + index.length - 1 }
  })
  const manifest = {
    scheme: 'sabr0', duration: 12,
    formats: [
      { itag: 140, lastModified: '1700000000000', bitrate: 128000,
        mimeType: 'audio/mp4; codecs="mp4a.40.2"', language: 'en', isOriginal: true,
        initRange: { start: 0, end: mp4Init.length - 1 },
        indexRange: { start: mp4Init.length, end: mp4Init.length + mp4Index.length - 1 } },
      { itag: 248, lastModified: '1700000000000', bitrate: 2500000,
        mimeType: 'video/webm; codecs="vp9"', width: 1920, height: 1080,
        initRange: { start: 0, end: webmInit.length - 1 },
        indexRange: { start: webmInit.length, end: webmInit.length + cues.length - 1 } }
    ]
  }
  const { shaka } = mockShaka()
  const parser = new SabrManifestParser({
    manifestData: manifest, shaka,
    initIndexDocuments: [documentFor(140, mp4Init, mp4Index),
      documentFor(248, webmInit, cues)]
  })
  parser.configure({})
  const built = await parser.start('data:application/sabr+json,%7B%7D', {})
  const { audio, video } = built.variants[0]
  await audio.createSegmentIndex()
  await video.createSegmentIndex()
  const audioRefs = audio.segmentIndex.references
  assert.deepEqual(audioRefs.map(r => [r.startTime, r.endTime]), [[0, 5], [5, 12]])
  assert.equal(audioRefs[0].startByte, mp4Init.length + mp4Index.length)
  assert.equal(audioRefs[1].endByte, audioRefs[1].startByte + 139)
  assert.equal(audioRefs[0].appendEnd, 12)
  assert.ok(audioRefs[1].getUris()[0].includes('&sq=2&startTimeMs=5000'))
  assert.deepEqual([...new Uint8Array(audioRefs[0].initSegmentReference.initData)],
    mp4Init)
  const videoRefs = video.segmentIndex.references
  assert.deepEqual(videoRefs.map(r => [r.startTime, r.endTime]), [[0, 4], [4, 8], [8, 12]])
  assert.ok(videoRefs[2].getUris()[0].includes('&sq=3&startTimeMs=8000'))
  assert.equal(videoRefs[2].endByte, null)
  await parser.stop()

  // A garbage index with an estimate falls back to the estimate; the
  // same garbage without one rejects instead of inventing segments.
  const garbage = [documentFor(140, mp4Init, [1, 2, 3, 4]),
    documentFor(248, webmInit, [1, 2, 3, 4])]
  const estimated = new SabrManifestParser({
    manifestData: { ...manifest, segmentDurationSec: 6 }, shaka,
    initIndexDocuments: garbage
  })
  estimated.configure({})
  const estimatedBuilt = await estimated.start('data:application/sabr+json,%7B%7D', {})
  await estimatedBuilt.variants[0].video.createSegmentIndex()
  assert.deepEqual(
    estimatedBuilt.variants[0].video.segmentIndex.references
      .map(r => [r.startTime, r.endTime]),
    [[0, 6], [6, 12]])
  await estimated.stop()
  const bare = new SabrManifestParser({
    manifestData: manifest, shaka, initIndexDocuments: garbage
  })
  bare.configure({})
  const bareBuilt = await bare.start('data:application/sabr+json,%7B%7D', {})
  await rejectsWithCode(bareBuilt.variants[0].audio.createSegmentIndex(),
    'player/sabr-unsupported')
  await bare.stop()
})

// No supplied init/index documents and no segment estimate: the
// parser fetches the init+index document through the scheme plugin /
// host hook itself (the app's SabrManifestParser does the same), so a
// host supplying only sabrUmpRequest/sabrSegmentRequest can play a
// plain VOD manifest. A hook failure surfaces as itself, not as a
// missing-references manifest defect. Mock Shaka + mock documents.
test('SABR init/index via host hook: derivation and honest hook errors', async () => {
  const u32 = value => [(value >>> 24) & 255, (value >>> 16) & 255,
    (value >>> 8) & 255, value & 255]
  const u16 = value => [(value >>> 8) & 255, value & 255]
  const sidx = refs => {
    const body = [0, 0, 0, 0, ...u32(1), ...u32(1000), ...u32(0), ...u32(0),
      ...u16(0), ...u16(refs.length),
      ...refs.flatMap(([size, duration]) =>
        [...u32(size), ...u32(duration), ...u32(0x80000000)])]
    return [...u32(body.length + 8), ...new TextEncoder().encode('sidx'), ...body]
  }
  const init = [...u32(16), ...new TextEncoder().encode('ftyp'),
    0, 0, 0, 0, 0, 0, 0, 0]
  const index = sidx([[100, 5000], [140, 7000]])
  const documentBytes = new Uint8Array([...init, ...index])
  const format = (itag, mimeType, extra = {}) => ({
    itag, lastModified: '1700000000000', bitrate: 128000, mimeType,
    initRange: { start: 0, end: init.length - 1 },
    indexRange: { start: init.length, end: init.length + index.length - 1 },
    ...extra
  })
  const manifest = {
    scheme: 'sabr0', duration: 12,
    formats: [
      format(140, 'audio/mp4; codecs="mp4a.40.2"', { language: 'en', isOriginal: true }),
      format(137, 'video/mp4; codecs="avc1.640028"', { width: 1920, height: 1080 })
    ]
  }
  const sabrData = { scheme: 'sabr0', url: 'https://example.invalid/sabr' }

  const { shaka, calls } = mockShaka()
  const hookRequests = []
  const hosted = setupSabr(shaka, sabrData, {
    manifestData: manifest,
    segmentRequest: async request => {
      hookRequests.push(request)
      return { data: documentBytes.buffer.slice(0) }
    }
  })
  assert.equal(hosted.hasInitIndexSource, true)
  const parser = calls.parsers.get(SABR_MANIFEST_MIME_TYPE)()
  parser.configure({})
  const built = await parser.start(`data:${SABR_MANIFEST_MIME_TYPE},%7B%7D`, {})
  const { audio, video } = built.variants[0]
  await audio.createSegmentIndex()
  await video.createSegmentIndex()
  assert.deepEqual(audio.segmentIndex.references.map(r => [r.startTime, r.endTime]),
    [[0, 5], [5, 12]])
  assert.deepEqual(video.segmentIndex.references.map(r => [r.startTime, r.endTime]),
    [[0, 5], [5, 12]])
  // One &init hook fetch per format, naming the format it serves.
  assert.deepEqual(hookRequests.map(r => [r.format?.itag, r.isInit]),
    [[140, true], [137, true]])
  await parser.stop()
  hosted.cleanup()

  // The hook failing (redirect handshake, attestation, network) is
  // the reported error, not a generic missing-references rejection.
  const failing = mockShaka()
  const hostedFailing = setupSabr(failing.shaka, sabrData, {
    manifestData: manifest,
    segmentRequest: async () => { throw new Error('host SABR down') }
  })
  const failingParser = failing.calls.parsers.get(SABR_MANIFEST_MIME_TYPE)()
  failingParser.configure({})
  const failingBuilt = await failingParser.start(
    `data:${SABR_MANIFEST_MIME_TYPE},%7B%7D`, {})
  await assert.rejects(
    failingBuilt.variants[0].audio.createSegmentIndex(),
    error => error.code === 'player/operation-failed' &&
      error.message.includes('host SABR down'))
  await failingParser.stop()
  hostedFailing.cleanup()
})

// Host injection: the Rust host creates the player with only
// { shakaUrl, video, onEvent } and loadSabr crosses send() as JSON, so
// the UMP hook arrives out of band via setSabrUmpRequest or
// window.OpenTubeXHost.sabrUmpRequest, resolved per segment request.
// Mock Shaka + mock UMP bytes only; no real SABR session is proven.
test('loadSabr host injection: late setSabrUmpRequest, OpenTubeXHost, precedence', async () => {
  const format = { itag: 248, lastModified: '1700000000000' }
  const manifest = {
    scheme: 'sabr0', duration: 12, segmentDurationSec: 6,
    formats: [{
      ...format, mimeType: 'video/webm; codecs="vp9"', bitrate: 2500000,
      width: 1920, height: 1080, initRange: { start: 0, end: 3 },
      indexRange: { start: 4, end: 5 }
    }],
    captions: []
  }
  const sabrData = {
    scheme: 'sabr0', url: 'https://example.invalid/sabr?cpn=mock-cpn',
    poToken: 'mock-token', ustreamerConfig: 'mock-ustreamer-config'
  }
  const segmentUri = sequence =>
    `sabr0://video?formatId=248-1700000000000-&sq=${sequence}` +
    `&startTimeMs=${(sequence - 1) * 6000}`
  const umpHook = (seen, byte) => async request => {
    seen.push(request)
    return new Uint8Array(umpSegment(1, format,
      { sequence: request.sequenceNumber, data: [byte] }))
  }
  assert.throws(() => setSabrUmpRequest('not-a-function'),
    error => error.code === 'player/invalid-argument')
  assert.equal(OpenTubeXBridge.setSabrUmpRequest, setSabrUmpRequest)
  try {
    // No sabr callback at createPlayer, exactly like the Rust host.
    await withMockPlayer({}, async ({ player, calls }) => {
      attachPlayer(player)
      try {
        await send(JSON.stringify({ type: 'loadSabr', manifest, sabrData }))
        const plugin = calls.schemes.get('sabr0')
        // Nothing injected yet: honest unsupported, naming the fix.
        await assert.rejects(plugin(segmentUri(1), {}, 1).promise,
          error => error.code === 'player/sabr-unsupported' &&
            error.message.includes('setSabrUmpRequest'))
        // Injecting after loadSabr wires the already-registered
        // scheme plugin up (late binding at request time).
        const seen = []
        setSabrUmpRequest(umpHook(seen, 9))
        const first = await plugin(segmentUri(1), {}, 1).promise
        assert.deepEqual([...new Uint8Array(first.data)], [9])
        assert.equal(seen[0].formatId, '248-1700000000000-')
        assert.equal(seen[0].url, sabrData.url)
        assert.equal(seen[0].poToken, 'mock-token')
        // Clearing the setter falls back to the page-global host hook.
        setSabrUmpRequest(null)
        const globalSeen = []
        globalThis.OpenTubeXHost = { sabrUmpRequest: umpHook(globalSeen, 7) }
        const second = await plugin(segmentUri(2), {}, 1).promise
        assert.deepEqual([...new Uint8Array(second.data)], [7])
        assert.equal(globalSeen.length, 1)
        await player.destroy()
      } finally {
        attachPlayer(null)
      }
    })

    // An explicit createPlayer hook wins over the injected one, and a
    // legacy sabrSetup receives the resolved hook in its context.
    const injectedSeen = []
    setSabrUmpRequest(umpHook(injectedSeen, 3))
    const explicitSeen = []
    await withMockPlayer({}, async ({ player, calls }) => {
      await player.loadSabr(manifest, { sabrData })
      const response = await calls.schemes.get('sabr0')(segmentUri(1), {}, 1).promise
      assert.deepEqual([...new Uint8Array(response.data)], [5])
      assert.equal(explicitSeen.length, 1)
      assert.equal(injectedSeen.length, 0)
      await player.destroy()
    }, { sabrUmpRequest: umpHook(explicitSeen, 5) })
    let setupCtx = null
    await withMockPlayer({}, async ({ player }) => {
      await player.loadSabr(manifest, { sabrData })
      assert.equal(typeof setupCtx.sabrUmpRequest, 'function')
      const raw = await setupCtx.sabrUmpRequest(
        { sequenceNumber: 1 }, { signal: undefined })
      assert.deepEqual([...raw],
        umpSegment(1, format, { sequence: 1, data: [3] }))
      assert.equal(injectedSeen.length, 1)
      await player.destroy()
    }, { sabrSetup: (_data, ctx) => { setupCtx = ctx; return { cleanup() {} } } })
  } finally {
    setSabrUmpRequest(null)
    delete globalThis.OpenTubeXHost
  }
})

// The shell injects on window, which is a separate object from
// globalThis in a harness: the bridge must read window.OpenTubeXHost
// too, call the hook as a host method, and name a non-function
// injection honestly instead of pretending nothing was injected.
test('loadSabr host injection: window.OpenTubeXHost distinct from globalThis', async () => {
  const format = { itag: 248, lastModified: '1700000000000' }
  const manifest = {
    scheme: 'sabr0', duration: 12, segmentDurationSec: 6,
    formats: [{
      ...format, mimeType: 'video/webm; codecs="vp9"', bitrate: 2500000,
      width: 1920, height: 1080, initRange: { start: 0, end: 3 },
      indexRange: { start: 4, end: 5 }
    }],
    captions: []
  }
  const sabrData = {
    scheme: 'sabr0', url: 'https://example.invalid/sabr?cpn=mock-cpn',
    poToken: 'mock-token', ustreamerConfig: 'mock-ustreamer-config'
  }
  const uri = seq => `sabr0://video?formatId=248-1700000000000-&sq=${seq}` +
    `&startTimeMs=${(seq - 1) * 6000}`
  setSabrUmpRequest(null)
  delete globalThis.OpenTubeXHost
  globalThis.window = {
    OpenTubeXHost: {
      byte: 6,
      async sabrUmpRequest(request) {
        return new Uint8Array(umpSegment(1, format,
          { sequence: request.sequenceNumber, data: [this.byte] }))
      }
    }
  }
  try {
    await withMockPlayer({}, async ({ player, calls }) => {
      attachPlayer(player)
      try {
        await send(JSON.stringify({ type: 'loadSabr', manifest, sabrData }))
        const plugin = calls.schemes.get('sabr0')
        const first = await plugin(uri(1), {}, 1).promise
        assert.deepEqual([...new Uint8Array(first.data)], [6])
        globalThis.window.OpenTubeXHost.sabrUmpRequest = 'not-a-function'
        await assert.rejects(plugin(uri(2), {}, 1).promise,
          error => error.code === 'player/sabr-unsupported' &&
            error.message.includes('not a function'))
        await player.destroy()
      } finally {
        attachPlayer(null)
      }
    })
  } finally {
    delete globalThis.window
  }
})

// SABR session/attestation events + cleanup abort, mock UMP only.
// A status-2 (attestation pending) answer that still carries the
// segment used to be dropped, so the host never knew to mint a fresh
// PO token before media is withheld. Now it reaches onSabrEvent and
// the player event stream on every status-2/3 answer (deduping by
// status stranded the session at 2 when the first minted token was
// still pending), with no URL or token in the detail; cleanup
// aborts in-flight segment requests.
test('loadSabr attestation events, no dedupe at 2/3, cleanup aborts', async () => {
  const format = { itag: 248, lastModified: '1700000000000' }
  const manifest = {
    scheme: 'sabr0', duration: 12, segmentDurationSec: 6,
    formats: [{
      ...format, mimeType: 'video/webm; codecs="vp9"', bitrate: 2500000,
      width: 1920, height: 1080, initRange: { start: 0, end: 3 },
      indexRange: { start: 4, end: 5 }
    }],
    captions: []
  }
  const sabrData = {
    scheme: 'sabr0', url: 'https://example.invalid/sabr?cpn=mock-cpn',
    poToken: 'mock-token', ustreamerConfig: 'mock-ustreamer-config'
  }
  const uri = seq => `sabr0://video?formatId=248-1700000000000-&sq=${seq}` +
    `&startTimeMs=${(seq - 1) * 6000}`
  // STREAM_PROTECTION_STATUS part: field 1 status, field 2 maxRetries.
  const protection = (status, maxRetries) => {
    const payload = []
    protoField(payload, 1, status)
    protoField(payload, 2, maxRetries)
    return umpPart(58, payload)
  }
  const statuses = [2, 2, 3, 1]
  const sabrEvents = []
  await withMockPlayer({}, async ({ player, calls, events }) => {
    await player.loadSabr(manifest, { sabrData })
    const plugin = calls.schemes.get('sabr0')
    for (let seq = 1; seq <= 4; seq++) {
      const response = await plugin(uri(seq), {}, 1).promise
      assert.deepEqual([...new Uint8Array(response.data)], [seq])
    }
    // Status 2 repeats per answer (each is a mint cue about the
    // current token); 3 and the return to 1 follow.
    assert.deepEqual(sabrEvents.map(([type]) => type), [
      'sabr:attestation-pending', 'sabr:attestation-pending',
      'sabr:attestation-required', 'sabr:stream-protection'
    ])
    assert.deepEqual(sabrEvents[0][1], {
      scheme: 'sabr0', formatId: '248-1700000000000-', isInit: false,
      sequenceNumber: 1, streamProtectionStatus: 2,
      streamProtectionMaxRetries: 5, attestationPending: true,
      attestationRequired: false
    })
    assert.equal(sabrEvents[2][1].attestationRequired, true)
    assert.ok(!JSON.stringify(sabrEvents).includes('example.invalid'))
    assert.ok(!JSON.stringify(sabrEvents).includes('mock-token'))
    // The same events ride the player event stream Rust reads.
    assert.deepEqual(
      events.filter(([type]) => type.startsWith('sabr:')).map(([type]) => type),
      sabrEvents.map(([type]) => type))
    await player.destroy()
  }, {
    onSabrEvent: (type, detail) => sabrEvents.push([type, detail]),
    sabrUmpRequest: async request => new Uint8Array([
      ...protection(statuses[request.sequenceNumber - 1], 5),
      ...umpSegment(1, format,
        { sequence: request.sequenceNumber, data: [request.sequenceNumber] })
    ])
  })
  assert.equal(parseSabrUmpResponse(new Uint8Array(protection(2, 7)))
    .streamProtectionMaxRetries, 7)

  // Redirect-only answers retry inside the operation (bounded):
  // the host hook is re-called per round, each round emits, and
  // only the exhausted budget rejects operation-failed.
  const sessionEvents = []
  let redirectCalls = 0
  const redirectOnly = createSabrSchemePlugin(sabrData, {
    onSabrEvent: (type, detail) => sessionEvents.push([type, detail]),
    umpRequest: async () => {
      redirectCalls++
      return new Uint8Array(umpPart(43, [10, 3, 120, 121, 122]))
    }
  })
  await rejectsWithCode(redirectOnly(uri(1), {}, 1).promise,
    'player/operation-failed')
  assert.equal(redirectCalls, 7) // first POST + 6 session retries
  assert.deepEqual(sessionEvents.map(([type]) => type),
    Array(7).fill('sabr:redirect'))
  assert.ok(!JSON.stringify(sessionEvents).includes('xyz'))

  // Cleanup aborts an in-flight segment request: the host signal
  // fires, the operation rejects, and the plugin stays dead.
  let hostSignal
  const hanging = createSabrSchemePlugin(sabrData, {
    umpRequest: (_request, { signal }) => {
      hostSignal = signal
      return new Promise(() => {})
    }
  })
  const pending = hanging(uri(1), {}, 1)
  hanging.cleanup()
  hanging.cleanup()
  assert.equal(hostSignal.aborted, true)
  await rejectsWithCode(pending.promise, 'player/operation-failed')
  await rejectsWithCode(hanging(uri(1), {}, 1).promise,
    'player/operation-failed')

  // A throwing event sink never breaks segment delivery.
  const noisy = createSabrSchemePlugin(sabrData, {
    onSabrEvent: () => { throw new Error('sink gone') },
    umpRequest: async () => new Uint8Array([
      ...protection(2, 1),
      ...umpSegment(1, format, { sequence: 1, data: [4] })
    ])
  })
  assert.deepEqual(
    [...new Uint8Array((await noisy(uri(1), {}, 1).promise).data)], [4])

  // Cleanup landing after the host answered but before the plugin
  // continuation runs: no segment, no session event for the dead
  // scheme.
  const lateEvents = []
  const late = createSabrSchemePlugin(sabrData, {
    onSabrEvent: (type, detail) => lateEvents.push([type, detail]),
    umpRequest: async () => new Uint8Array([
      ...protection(2, 1),
      ...umpSegment(1, format, { sequence: 1, data: [5] })
    ])
  })
  const latePending = late(uri(1), {}, 1)
  late.cleanup()
  await rejectsWithCode(latePending.promise, 'player/operation-failed')
  assert.deepEqual(lateEvents, [])

  // Cleanup while a segmentRequest result's arrayBuffer() hangs
  // still cancels the delivery.
  const buffering = createSabrSchemePlugin(sabrData, {
    segmentRequest: async () => ({ arrayBuffer: () => new Promise(() => {}) })
  })
  const bufferingPending = buffering(uri(1), {}, 1)
  await new Promise(resolve => setTimeout(resolve, 10))
  buffering.cleanup()
  await rejectsWithCode(bufferingPending.promise, 'player/operation-failed')
})


// Attestation completion + session retries, mock UMP only: a token
// minted after status 2 reaches the live plugin (updateSabrData /
// send updateSabrData) without a reload, segment-less backoff /
// redirect / context answers retry inside the operation after the
// backoff elapses, a reload answer aborts peers and fails later
// requests fast, and cleanup cancels a backoff wait. No real SABR
// session or playback is proven.
test('loadSabr session retry, token update, reload fail-fast, cleanup in backoff', async () => {
  const format = { itag: 248, lastModified: '1700000000000' }
  const manifest = {
    scheme: 'sabr0', duration: 12, segmentDurationSec: 6,
    formats: [{
      ...format, mimeType: 'video/webm; codecs="vp9"', bitrate: 2500000,
      width: 1920, height: 1080, initRange: { start: 0, end: 3 },
      indexRange: { start: 4, end: 5 }
    }],
    captions: []
  }
  const sabrData = {
    scheme: 'sabr0', url: 'https://example.invalid/sabr?cpn=mock-cpn',
    poToken: 'old-token', ustreamerConfig: 'mock-ustreamer-config'
  }
  const uri = seq => `sabr0://video?formatId=248-1700000000000-&sq=${seq}` +
    `&startTimeMs=${(seq - 1) * 6000}`
  const protection = status => {
    const payload = []
    protoField(payload, 1, status)
    protoField(payload, 2, 5)
    return umpPart(58, payload)
  }
  const backoff = ms => {
    const payload = []
    protoField(payload, 4, ms)
    return umpPart(35, payload)
  }
  const segment = (seq, byte) =>
    umpSegment(1, format, { sequence: seq, data: [byte] })

  // Backoff, then redirect, then context update, then the segment:
  // one Shaka operation, four host POSTs, retryAttempt counting up,
  // and the token updated during the backoff rides the retry.
  const seen = []
  const answers = [
    () => new Uint8Array([...protection(2), ...backoff(15)]),
    () => new Uint8Array(umpPart(43, [10, 3, 120, 121, 122])),
    () => new Uint8Array(umpPart(57, [8, 1])),
    request => new Uint8Array([
      ...protection(1), ...segment(request.sequenceNumber, 9)])
  ]
  const sabrEvents = []
  await withMockPlayer({}, async ({ player, calls }) => {
    attachPlayer(player)
    try {
      await player.loadSabr(manifest, { sabrData })
      const plugin = calls.schemes.get('sabr0')
      const pending = plugin(uri(1), {}, 1).promise
      // The mint lands while the backoff wait runs.
      await new Promise(resolve => setTimeout(resolve, 5))
      assert.equal(await send(JSON.stringify(
        { type: 'updateSabrData', poToken: 'fresh-token' })), true)
      const response = await pending
      assert.deepEqual([...new Uint8Array(response.data)], [9])
      assert.deepEqual(seen.map(r => r.retryAttempt), [0, 1, 2, 3])
      assert.equal(seen[0].poToken, 'old-token')
      assert.equal(seen[1].poToken, 'fresh-token')
      assert.equal(seen[3].sabrData.poToken, 'fresh-token')
      assert.deepEqual(sabrEvents.map(([type]) => type), [
        'sabr:attestation-pending', 'sabr:backoff', 'sabr:redirect',
        'sabr:stream-protection'
      ])
      // Validation: empty patch and bad types reject coded; a patch
      // with no SABR stream loaded reports false, not success.
      await rejectsWithCode(send('{"type":"updateSabrData"}'),
        'bridge/invalid-argument')
      await rejectsWithCode(
        send('{"type":"updateSabrData","poToken":3}'),
        'bridge/invalid-argument')
      assert.throws(() => player.updateSabrData(null),
        error => error.code === 'player/invalid-argument')
      await player.unload()
      assert.equal(player.updateSabrData({ poToken: 'late' }), false)
      await player.destroy()
    } finally {
      attachPlayer(null)
    }
  }, {
    onSabrEvent: (type, detail) => sabrEvents.push([type, detail]),
    sabrUmpRequest: async request => {
      seen.push(request)
      return answers[seen.length - 1](request)
    }
  })

  // Backoff past the wait budget: the budget remainder is spent,
  // then the rejection stands without another POST inside the
  // backoff window.
  let budgetCalls = 0
  const withheld = createSabrSchemePlugin(sabrData, {
    sessionRetryBudgetMs: 20,
    umpRequest: async () => {
      budgetCalls++
      return new Uint8Array([...protection(2), ...backoff(60_000)])
    }
  })
  const started = Date.now()
  await assert.rejects(withheld(uri(1), {}, 1).promise,
    error => error.code === 'player/operation-failed' &&
      error.message.includes('backoff 60000 ms'))
  assert.equal(budgetCalls, 1)
  assert.ok(Date.now() - started >= 15, 'waited the budget remainder')
  assert.ok(Date.now() - started < 5000, 'did not wait the full backoff')

  // Reload: peers abort, later requests fail fast with no host
  // POST, and a token update does not revive the dead session.
  let reloadCalls = 0
  const reloading = createSabrSchemePlugin(sabrData, {
    umpRequest: request => {
      reloadCalls++
      return request.sequenceNumber === 1
        ? Promise.resolve(new Uint8Array(umpPart(46, [8, 1])))
        : new Promise(() => {})
    }
  })
  const peer = reloading(uri(2), {}, 1)
  await assert.rejects(reloading(uri(1), {}, 1).promise,
    error => error.code === 'player/operation-failed' &&
      error.message.includes('RELOAD_PLAYER_RESPONSE'))
  await rejectsWithCode(peer.promise, 'player/operation-failed')
  assert.equal(reloading.updateSabrData({ poToken: 'fresh-token' }), true)
  await assert.rejects(reloading(uri(3), {}, 1).promise,
    error => error.message.includes('reload already requested'))
  assert.equal(reloadCalls, 2)
  reloading.cleanup()
  assert.equal(reloading.updateSabrData({ poToken: 'x' }), false)
  assert.throws(() => createSabrSchemePlugin(sabrData, {})
    .updateSabrData({ scheme: 'other' }),
  error => error.code === 'player/invalid-argument')

  // Cleanup during a backoff wait cancels the operation at once.
  const waiting = createSabrSchemePlugin(sabrData, {
    umpRequest: async () => new Uint8Array(backoff(60_000)),
    sessionRetryBudgetMs: 60_000
  })
  const waitingPending = waiting(uri(1), {}, 1)
  await new Promise(resolve => setTimeout(resolve, 10))
  waiting.cleanup()
  await rejectsWithCode(waitingPending.promise, 'player/operation-failed')

  // Parsed session flags ride parseSabrUmpResponse plainly.
  const parsed = parseSabrUmpResponse(new Uint8Array(
    [...backoff(250), ...umpPart(57, [8, 1])]))
  assert.equal(parsed.nextRequestPolicy, true)
  assert.equal(parsed.backoffTimeMs, 250)
  assert.equal(parsed.contextUpdate, true)
})

test('emitEvent: type cannot be overridden by detail', () => {
  const seen = []
  onEvent(json => seen.push(JSON.parse(json)))
  try {
    emitEvent('loaded', { type: 'forged', duration: 9 })
    assert.deepEqual(seen, [{ type: 'loaded', duration: 9 }])
  } finally {
    onEvent(null)
  }
})

test('po-token: validation rejects before any import or mint; no attestation is null', async () => {
  discardAttestation()
  assert.equal(poTokenValidForSecs(), 0)
  assert.equal(await mintFromAttestation('vid1'), null)
  await rejectsWithCode(mintFromAttestation(''), 'po-token/invalid-argument')
  // The content binding is a video id of YouTube's shape, capped
  // like the shell's: anything else never reaches a minter.
  for (const videoId of ['vid 1', 'vid/1', 'v'.repeat(65)]) {
    await rejectsWithCode(mintFromAttestation(videoId),
      'po-token/invalid-argument')
  }
  // bgutilsUrls point nowhere: reaching the import would change the code,
  // so invalid-argument proves validation ran first and nothing minted.
  const nowhere = {
    botguard: './bgutils/botguard.js', utils: './bgutils/utils.js',
    webpo: './bgutils/webpo.js'
  }
  await rejectsWithCode(mintPoToken({ bgutilsUrls: nowhere }),
    'po-token/invalid-argument')
  await rejectsWithCode(mintPoToken({
    bgutilsUrls: nowhere, videoId: 'vid1', context: {},
    initialAttestationData: {}, ytConfig: {}
  }), 'po-token/invalid-argument')
  await rejectsWithCode(mintPoToken({
    bgutilsUrls: nowhere, videoId: 'vid1', context: {},
    initialAttestationData: { R: {} }, ytConfig: {}
  }), 'po-token/mint-failed') // no window in Node: refuses, never mints here
})

// Carried mint inputs keep the net producer's serialized caps on
// the plain-web path too, and an array is not the object the Rust
// mint request requires: each is refused invalid-argument before
// any import, request, or window check (a valid mint in Node stops
// at mint-failed instead), and the oversized value never rides
// the error.
test('po-token: carried mint inputs are size-capped plain objects', async () => {
  const bgutilsUrls = {
    botguard: './bgutils/botguard.js', utils: './bgutils/utils.js',
    webpo: './bgutils/webpo.js'
  }
  const base = {
    bgutilsUrls, videoId: 'vid1', context: {},
    initialAttestationData: { R: {} }, ytConfig: {}
  }
  const circular = {}
  circular.self = circular
  for (const bad of [
    { context: { pad: 'x'.repeat(256 * 1024) } },
    { initialAttestationData: { R: {}, pad: 'x'.repeat(1024 * 1024) } },
    { ytConfig: { pad: 'x'.repeat(1024 * 1024) } },
    { context: [] },
    { initialAttestationData: { R: [] } },
    { ytConfig: [] },
    { context: circular }
  ]) {
    await assert.rejects(mintPoToken({ ...base, ...bad }), error =>
      error.code === 'po-token/invalid-argument' &&
      !error.message.includes('xxxx'))
  }
})

// Minting loads only the vendored app-local bgutils-js assets: the
// old esm.sh CDN pin and every other remote/inline/swapped URL is
// refused invalid-argument before any import, while each local
// spelling passes validation (and then stops at the no-window
// refusal in Node, proving nothing was imported here either).
test('po-token: remote bgutilsUrls refused, local assets only', async () => {
  const base = {
    videoId: 'vid1', context: {},
    initialAttestationData: { R: {} }, ytConfig: {}
  }
  const local = {
    botguard: './bgutils/botguard.js', utils: './bgutils/utils.js',
    webpo: './bgutils/webpo.js'
  }
  for (const bad of [
    'https://esm.sh/bgutils-js@4.0.3/botguard',
    'https://cdn.jsdelivr.net/npm/bgutils-js@4.0.3/dist/exports/botguard.js',
    'https://example.invalid/bgutils/botguard.js',
    '//esm.sh/bgutils-js@4.0.3/botguard',
    'data:text/javascript,export const BotGuardClient = {}',
    'blob:https://example.invalid/id',
    'node:fs',
    './bgutils/utils.js', // swapped module
    './bgutils/botguard.js?x=1',
    '../bgutils/botguard.js',
    'tauri://localhost/other/botguard.js',
    'file:///tmp/evil/botguard.js',
    // Query/hash on any local spelling: only the bare asset loads.
    './bgutils/botguard.js#x',
    'bgutils/botguard.js?x=1',
    '/bgutils/botguard.js#x',
    'tauri://localhost/bgutils/botguard.js?x=1',
    'asset://localhost/bgutils/botguard.js#x',
    'http://tauri.localhost/bgutils/botguard.js?x=1',
    'file:///app/bgutils/botguard.js?x=1',
    'file:///app/bgutils/botguard.js#x',
    // Backslashes are not separators in the app-local spellings, and
    // in a file: URL the parser resolves them, landing on the
    // swapped module here.
    '.\\bgutils\\botguard.js',
    'bgutils\\botguard.js',
    'tauri://localhost\\bgutils\\botguard.js',
    'file:///app/bgutils\\..\\utils.js',
    // Encoded traversal that resolves to another module, or stays a
    // non-canonical relative spelling.
    'file:///app/bgutils/botguard.js/%2e%2e/utils.js',
    './bgutils/%2e%2e/bgutils/botguard.js',
    // Uppercase scheme/host is not an accepted app-local spelling
    // (file: is the exception below: the URL parser lowercases it).
    'TAURI://LOCALHOST/bgutils/botguard.js',
    'Asset://Localhost/bgutils/botguard.js',
    'HTTP://TAURI.LOCALHOST/bgutils/botguard.js',
    // A port is a different origin/server, even the default one:
    // only the exact shell spellings load.
    'http://tauri.localhost:8080/bgutils/botguard.js',
    'http://tauri.localhost:80/bgutils/botguard.js',
    'tauri://localhost:8080/bgutils/botguard.js',
    'asset://localhost:8080/bgutils/botguard.js',
    // file: with a host is not a local copy (UNC/remote share);
    // only the empty/localhost host the parser normalizes away is.
    'file://evil.example/app/bgutils/botguard.js',
    'file://127.0.0.1/app/bgutils/botguard.js',
    // Encoded file: tricks: a swapped module in disguise, encoded
    // separators fabricating the asset suffix in one segment, NUL
    // bytes, and an invalid UTF-8 escape.
    'file:///app/bgutils/%75tils.js',
    'file:///tmp/evil.js%2f..%2fbgutils%2fbotguard.js',
    'file:///app/bgutils%2fbotguard.js',
    'file:///app/bgutils/utils.js%00/bgutils/botguard.js',
    'file:///app%00/bgutils/botguard.js',
    'file:///app/bgutils/%c0%afbotguard.js',
    // Protocol-relative resolves against the page origin's scheme
    // to a host named bgutils: never the vendored asset.
    '//bgutils/botguard.js',
    '///bgutils/botguard.js',
    // Trimming covers the ends only; an inner space is not the asset.
    './bgutils/botguard.js x'
  ]) {
    await rejectsWithCode(
      mintPoToken({ ...base, bgutilsUrls: { ...local, botguard: bad } }),
      'po-token/invalid-argument')
  }
  // Host-injected remote URLs are refused the same way.
  globalThis.window = {
    OpenTubeXHost: {
      bgutilsUrls: { ...local, webpo: 'https://esm.sh/bgutils-js@4.0.3/webpo' }
    }
  }
  try {
    await rejectsWithCode(mintPoToken(base), 'po-token/invalid-argument')
  } finally {
    delete globalThis.window
  }
  for (const spelling of [
    './bgutils/botguard.js', 'bgutils/botguard.js', '/bgutils/botguard.js',
    'tauri://localhost/bgutils/botguard.js',
    'asset://localhost/bgutils/botguard.js',
    'http://tauri.localhost/bgutils/botguard.js',
    // Surrounding whitespace is trimmed before the check.
    '  ./bgutils/botguard.js  ',
    '\ttauri://localhost/bgutils/botguard.js\n',
    // file: spellings the URL parser itself canonicalizes onto the
    // vendored asset: uppercase scheme, localhost host, encoded
    // traversal that resolves back to it, backslash separators, and
    // percent-encoded characters inside the asset's own segments.
    'FILE:///app/bgutils/botguard.js',
    'file://localhost/app/bgutils/botguard.js',
    'file:///app/bgutils/%2e%2e/bgutils/botguard.js',
    'file:///app\\bgutils\\botguard.js',
    'file:///app/bgutils/botguard%2ejs',
    'file:///app/bgutils/%62otguard.js'
  ]) {
    await rejectsWithCode(
      mintPoToken({ ...base, bgutilsUrls: { ...local, botguard: spelling } }),
      'po-token/mint-failed') // valid URL, no window in Node
  }
})

// BotGuardClient.create must get the object that actually holds the
// interpreter VM as globalObject: window in a browser, globalThis in
// the jsdom harness, where window is a separate object and the
// interpreter lands on globalThis. Mock bgutils-js via local files and
// a mock interpreter fetch; no network, no real BotGuard.
test('po-token: globalObject is window, or globalThis when the VM landed there', async () => {
  const bgutilsUrls = mockBgutilsUrls({
    botguard: `
      export const BotGuardClient = {
        async create(options) {
          globalThis.__bgCreateOptions = options
          return {
            async snapshot({ webPoSignalOutput }) {
              webPoSignalOutput.push('signal')
              return 'botguard-response'
            }
          }
        }
      }`,
    utils: `
      export const GOOG_API_KEY = 'mock-key'
      export const buildURL = () => 'https://example.invalid/GenerateIT'`,
    webpo: `
      export const WebPoMinter = {
        async create({ integrityToken }, signal) {
          globalThis.__webPoCreate = [integrityToken, signal]
          return { mintAsWebsafeString: async videoId => \`token-for-\${videoId}\` }
        }
      }`
  })
  const realFetch = globalThis.fetch
  try {
    for (const [interpreter, holder] of [
      ['window.MockBgVm = { vm: true }', 'window'],
      ['globalThis.MockBgVm = { vm: true }', 'globalThis']
    ]) {
      const windowObject = {}
      globalThis.window = windowObject
      delete globalThis.MockBgVm
      globalThis.fetch = async url => url.includes('interpreter')
        ? { ok: true, status: 200, text: async () => interpreter }
        : { ok: true, status: 200, json: async () => ['integrity-token', 3700, 100] }
      const token = await mintPoToken({
        bgutilsUrls,
        videoId: 'vid1',
        context: { client: { visitorData: 'visitor-1', clientVersion: 'mock' } },
        initialAttestationData: {
          R: {
            bgChallenge: {
              program: 'mock-program',
              globalName: 'MockBgVm',
              interpreterUrl: {
                privateDoNotAccessOrElseTrustedResourceUrlWrappedValue:
                  'https://www.youtube.com/interpreter.js'
              }
            }
          }
        },
        ytConfig: {}
      })
      assert.equal(token, 'token-for-vid1')
      assert.equal(poTokenValidForSecs(), 3600)
      assert.deepEqual(globalThis.__webPoCreate, ['integrity-token', ['signal']])
      const { globalObject, globalName, program } = globalThis.__bgCreateOptions
      assert.equal(globalName, 'MockBgVm')
      assert.equal(program, 'mock-program')
      assert.equal(globalObject, holder === 'window' ? windowObject : globalThis)
      assert.deepEqual(globalObject.MockBgVm, { vm: true })
      discardAttestation()
    }
  } finally {
    globalThis.fetch = realFetch
    delete globalThis.window
    delete globalThis.MockBgVm
    delete globalThis.__bgCreateOptions
    delete globalThis.__webPoCreate
    discardAttestation()
  }
})

// GOOG_API_KEY rides the GenerateIT request as a header value, and
// a Headers constructor quotes an invalid value in its TypeError,
// which bridgeFail would append to the coded error: a corrupt or
// swapped utils module must be library-invalid before any request,
// and the key must never ride the error back to the host or a log.
test('po-token: unusable GOOG_API_KEY is library-invalid, never quoted', async () => {
  const realFetch = globalThis.fetch
  let fetches = 0
  globalThis.window = {}
  // Like a real fetch, building the headers is where an invalid
  // value throws (quoting it); the interpreter answer is local.
  globalThis.fetch = async (url, init) => {
    fetches++
    if (String(url).includes('interpreter')) {
      return { ok: true, status: 200, text: async () => 'window.MockBgVm = {}' }
    }
    new Headers(init.headers)
    return { ok: true, status: 200, json: async () => ['integrity-token', 3700, 100] }
  }
  try {
    for (const badKey of ['mock-secret\nInjected: 1', '', 'has space', 42,
      'x'.repeat(257)]) {
      const bgutilsUrls = mockBgutilsUrls({
        botguard: `
          export const BotGuardClient = {
            async create() {
              return { async snapshot() { return 'botguard-response' } }
            }
          }`,
        utils: `
          export const GOOG_API_KEY = ${JSON.stringify(badKey)}
          export const buildURL = () => 'https://example.invalid/GenerateIT'`,
        webpo: `
          export const WebPoMinter = {
            async create() {
              return { mintAsWebsafeString: async () => 'mock-token' }
            }
          }`
      })
      await assert.rejects(mintPoToken({
        bgutilsUrls,
        videoId: 'vid1',
        context: {},
        initialAttestationData: {
          R: {
            bgChallenge: {
              program: 'mock-program',
              globalName: 'MockBgVm',
              interpreterUrl: {
                privateDoNotAccessOrElseTrustedResourceUrlWrappedValue:
                  'https://www.youtube.com/interpreter.js'
              }
            }
          }
        },
        ytConfig: {}
      }), error => {
        assert.equal(error.code, 'po-token/library-invalid')
        assert.ok(!error.message.includes('mock-secret'),
          `error quoted the key: ${error.message}`)
        return true
      })
    }
    assert.equal(fetches, 0)
  } finally {
    globalThis.fetch = realFetch
    delete globalThis.window
    discardAttestation()
  }
})

// bgutilsUrls may arrive by host injection
// (window.OpenTubeXHost.bgutilsUrls, the webview/renderer path) with
// an explicit key winning per key; challenge failures are coded
// po-token/challenge-failed and never carry the response body or a
// session token; an empty minted token is mint-failed, not a token.
test('po-token: host bgutilsUrls, coded challenge errors, empty token', async () => {
  const urlsFor = token => mockBgutilsUrls({
    botguard: `
      export const BotGuardClient = {
        async create() {
          return { async snapshot() { return 'botguard-response' } }
        }
      }`,
    utils: `
      export const GOOG_API_KEY = 'mock-key'
      export const buildURL = () => 'https://example.invalid/GenerateIT'`,
    webpo: `
      export const WebPoMinter = {
        async create() {
          return { mintAsWebsafeString: async () => ${JSON.stringify(token)} }
        }
      }`
  })
  const challenge = {
    R: {
      bgChallenge: {
        program: 'mock-program',
        globalName: 'MockBgVm',
        interpreterUrl: {
          privateDoNotAccessOrElseTrustedResourceUrlWrappedValue:
            'https://www.youtube.com/interpreter.js'
        }
      }
    }
  }
  const base = {
    videoId: 'vid1',
    context: { client: { visitorData: 'visitor-1', clientVersion: 'mock' } },
    initialAttestationData: challenge,
    ytConfig: {}
  }
  const realFetch = globalThis.fetch
  globalThis.window = { OpenTubeXHost: { bgutilsUrls: urlsFor('host-token') } }
  try {
    globalThis.fetch = async url => url.includes('interpreter')
      ? { ok: true, status: 200, text: async () => 'window.MockBgVm = {}' }
      : { ok: true, status: 200, json: async () => ['integrity-token', 3700, 100] }
    // No bgutilsUrls at all: the injected host URLs are used.
    assert.equal(await mintPoToken(base), 'host-token')
    discardAttestation()
    // One explicit key (padded, trimmed before import) wins over the
    // host's; the other two still come from the host.
    assert.equal(await mintPoToken({
      ...base,
      bgutilsUrls: { webpo: `  ${urlsFor('explicit-token').webpo}  ` }
    }), 'explicit-token')
    discardAttestation()

    // att/get failure: coded, status named, body/token never echoed.
    const noInterpreter = {
      ...base,
      initialAttestationData: {
        R: { bgChallenge: { program: 'p', globalName: 'MockBgVm' } },
        T: 'eacr-secret'
      }
    }
    globalThis.fetch = async () => ({
      ok: false, status: 403,
      url: 'https://example.invalid/att?token=eacr-secret',
      text: async () => 'denied eacr-secret',
      json: async () => ({})
    })
    await assert.rejects(mintPoToken(noInterpreter), error =>
      error.code === 'po-token/challenge-failed' &&
      error.message.includes('403') &&
      !error.message.includes('eacr-secret'))
    // Malformed JSON: the parser's own message quotes a body
    // excerpt, so it must not ride the coded error either (the
    // GenerateIT body starts with the integrity token).
    globalThis.fetch = async () => ({
      ok: true, status: 200, text: async () => '["att-secret",@]'
    })
    await assert.rejects(mintPoToken(noInterpreter), error =>
      error.code === 'po-token/challenge-failed' &&
      !error.message.includes('att-secret'))
    globalThis.fetch = async url => url.includes('interpreter')
      ? { ok: true, status: 200, text: async () => 'window.MockBgVm = {}' }
      : { ok: true, status: 200, text: async () => '["it-secret",@]' }
    await assert.rejects(mintPoToken(base), error =>
      error.code === 'po-token/mint-failed' &&
      !error.message.includes('it-secret'))
    // A fetched challenge without an interpreter is challenge-failed,
    // not a raw TypeError dressed as mint-failed.
    globalThis.fetch = async () => ({ ok: true, status: 200, json: async () => ({}) })
    await rejectsWithCode(mintPoToken(noInterpreter), 'po-token/challenge-failed')
    // No context.client to fetch a challenge with: invalid-argument.
    await rejectsWithCode(
      mintPoToken({ ...noInterpreter, context: {} }),
      'po-token/invalid-argument')

    // Empty minted token: mint-failed, attestation dropped.
    globalThis.window.OpenTubeXHost.bgutilsUrls = urlsFor('')
    globalThis.fetch = async url => url.includes('interpreter')
      ? { ok: true, status: 200, text: async () => 'window.MockBgVm = {}' }
      : { ok: true, status: 200, json: async () => ['integrity-token', 3700, 100] }
    await rejectsWithCode(mintPoToken(base), 'po-token/mint-failed')
    assert.equal(await mintFromAttestation('vid1'), null)
    assert.equal(poTokenValidForSecs(), 0)
  } finally {
    globalThis.fetch = realFetch
    delete globalThis.window
    discardAttestation()
  }
})

// Live-mint branches the tests above do not reach: fetching the
// challenge via att/get when the watch page carried no interpreter
// URL (protocol-relative URL normalized), reusing the attestation
// for later videos, and the remaining coded failures (library
// missing/invalid, interpreter load, no integrity token, plain
// BotGuard/minter throws wrapped). Mock fetch + local mock modules only.
test('po-token: att/get challenge fetch, attestation reuse, remaining failures', async () => {
  const bgutilsUrls = mockBgutilsUrls({
    botguard: `
      export const BotGuardClient = {
        async create() {
          if (globalThis.__poBgFail) throw new Error('botguard create down')
          return { async snapshot({ webPoSignalOutput }) {
            webPoSignalOutput.push('signal')
            return 'botguard-response'
          } }
        }
      }`,
    utils: `
      export const GOOG_API_KEY = 'mock-key'
      export const buildURL = () => 'https://example.invalid/GenerateIT'`,
    webpo: `
      export const WebPoMinter = {
        async create() {
          return { mintAsWebsafeString: async videoId => {
            if (globalThis.__poMint === 'throw') throw new Error('minter down')
            if (globalThis.__poMint === 'empty') return ''
            return \`token-for-\${videoId}\`
          } }
        }
      }`
  })
  const context = { client: { visitorData: 'visitor-1', clientVersion: 'mock' } }
  const base = { bgutilsUrls, videoId: 'vid1', context, ytConfig: {} }
  const withInterpreter = url => ({
    R: { bgChallenge: { program: 'p', globalName: 'MockBgVm',
      interpreterUrl: { privateDoNotAccessOrElseTrustedResourceUrlWrappedValue: url } } }
  })
  const realFetch = globalThis.fetch
  globalThis.window = {}
  try {
    // No interpreterUrl: att/get is POSTed with the session headers
    // and eacrToken, its protocol-relative interpreter URL is
    // normalized to https, and a lifetime already past clamps to 0.
    const fetches = []
    let generateItAnswer = ['integrity-token', 50, 100]
    globalThis.fetch = async (url, init) => {
      fetches.push([url, init])
      if (url.includes('att/get')) {
        return { ok: true, status: 200, json: async () => ({ bgChallenge: {
          program: 'p', globalName: 'MockBgVm',
          interpreterUrl: { privateDoNotAccessOrElseTrustedResourceUrlWrappedValue:
            '//www.youtube.com/interpreter.js' }
        } }) }
      }
      if (url.includes('interpreter')) {
        return { ok: true, status: 200, text: async () => 'window.MockBgVm = {}' }
      }
      return { ok: true, status: 200, json: async () => generateItAnswer }
    }
    assert.equal(await mintPoToken({
      ...base,
      initialAttestationData: {
        R: { bgChallenge: { program: 'p', globalName: 'MockBgVm' } },
        T: 'eacr-token'
      }
    }), 'token-for-vid1')
    assert.equal(poTokenValidForSecs(), 0)
    // A lifetime already past is an expired attestation: the
    // token returns, but its minter is not kept for later videos.
    assert.equal(await mintFromAttestation('vid2'), null)
    assert.match(fetches[0][0], /youtubei\/v1\/att\/get/)
    assert.equal(fetches[0][1].method, 'POST')
    assert.equal(fetches[0][1].headers['X-Goog-Visitor-Id'], 'visitor-1')
    assert.equal(fetches[0][1].headers['X-Youtube-Client-Version'], 'mock')
    assert.deepEqual(JSON.parse(fetches[0][1].body), {
      engagementType: 'ENGAGEMENT_TYPE_UNBOUND', eacrToken: 'eacr-token', context
    })
    assert.equal(fetches[1][0], 'https://www.youtube.com/interpreter.js')
    // Every mint request is anonymous and redirect-free: a
    // followed 307/308 would re-send the eacrToken body to an
    // unchecked Location, and the interpreter answer is evaluated.
    for (const [, init] of fetches) {
      assert.equal(init.credentials, 'omit')
      assert.equal(init.redirect, 'error')
    }

    // Attestation reuse: a fresh mint with a live lifetime is
    // kept, later videos mint with no new fetch, and a
    // throwing/empty minter is coded mint-failed, not a raw error or
    // an empty token; the attestation survives both.
    generateItAnswer = ['integrity-token', 3700, 100]
    assert.equal(await mintPoToken({
      ...base,
      initialAttestationData:
        withInterpreter('https://www.youtube.com/interpreter.js')
    }), 'token-for-vid1')
    assert.equal(poTokenValidForSecs(), 3600)
    const fetchCount = fetches.length
    assert.equal(await mintFromAttestation('vid2'), 'token-for-vid2')
    assert.equal(fetches.length, fetchCount)
    globalThis.__poMint = 'throw'
    await rejectsWithCode(mintFromAttestation('vid2'), 'po-token/mint-failed')
    globalThis.__poMint = 'empty'
    await rejectsWithCode(mintFromAttestation('vid2'), 'po-token/mint-failed')
    delete globalThis.__poMint
    assert.equal(await mintFromAttestation('vid2'), 'token-for-vid2')
    discardAttestation()

    // att/get inputs are judged before any request, as the net
    // producer judges them: no eacrToken or an unusable
    // clientVersion never reaches the network (and never goes
    // out as a literal "undefined" header), while a missing
    // visitorData only omits its optional header.
    const noInterpreter = {
      R: { bgChallenge: { program: 'p', globalName: 'MockBgVm' } }
    }
    const beforeInvalid = fetches.length
    await rejectsWithCode(mintPoToken({
      ...base, initialAttestationData: noInterpreter
    }), 'po-token/invalid-argument')
    await rejectsWithCode(mintPoToken({
      ...base,
      context: { client: { visitorData: 'v', clientVersion: 'bad\r\nx' } },
      initialAttestationData: { ...noInterpreter, T: 'eacr-token' }
    }), 'po-token/invalid-argument')
    assert.equal(fetches.length, beforeInvalid)
    assert.equal(await mintPoToken({
      ...base,
      context: { client: { clientVersion: 'mock' } },
      initialAttestationData: { ...noInterpreter, T: 'eacr-token' }
    }), 'token-for-vid1')
    assert.equal(
      fetches[beforeInvalid][1].headers['X-Goog-Visitor-Id'], undefined)
    discardAttestation()

    // Remaining coded failures, still no network.
    const challenge = withInterpreter('https://www.youtube.com/interpreter.js')
    await rejectsWithCode(mintPoToken({
      ...base, initialAttestationData: { R: {} }
    }), 'po-token/challenge-failed')
    await rejectsWithCode(mintPoToken({
      ...base, initialAttestationData: withInterpreter(123)
    }), 'po-token/challenge-failed')
    // The interpreter answer is evaluated, so only an https URL
    // on a YouTube/Google host (the shell's pin, which the
    // /att/get answer never passes) without credentials or a
    // non-default port may name it, and a challenge without
    // program/globalName fails before any fetch or eval.
    const beforeBadInterpreter = fetches.length
    for (const bad of ['http://www.youtube.com/interpreter.js',
      'data:text/javascript,evil()',
      'https://user:secret@www.youtube.com/interpreter.js',
      'https://example.invalid/interpreter.js',
      'https://evilyoutube.com/interpreter.js',
      'https://youtube.com.example.invalid/interpreter.js',
      'https://storage.googleapis.com.evil.invalid/interpreter.js',
      // Real storage/Firebase hosts serve user-uploaded files
      // raw with no redirect; googleapis.com is not pinned, as
      // in the shell and net pins.
      'https://storage.googleapis.com/bucket/interpreter.js',
      'https://bucket.storage.googleapis.com/interpreter.js',
      'https://firebasestorage.googleapis.com/v0/b/bucket/o/interpreter.js?alt=media',
      'https://www.googleapis.com/download/storage/v1/b/bucket/o/interpreter.js?alt=media',
      'https://www.googleusercontent.com/interpreter.js',
      'https://www.youtube.com:8443/interpreter.js']) {
      await rejectsWithCode(mintPoToken({
        ...base, initialAttestationData: withInterpreter(bad)
      }), 'po-token/challenge-failed')
    }
    assert.equal(fetches.length, beforeBadInterpreter)
    await rejectsWithCode(mintPoToken({
      ...base,
      initialAttestationData: { R: { bgChallenge: {
        interpreterUrl: { privateDoNotAccessOrElseTrustedResourceUrlWrappedValue:
          'https://www.youtube.com/interpreter.js' }
      } } }
    }), 'po-token/challenge-failed')
    // An interpreter error page is not evaluated as code.
    globalThis.fetch = async () => ({
      ok: false, status: 403, text: async () => 'window.MockBgVm = {}'
    })
    await rejectsWithCode(mintPoToken({ ...base, initialAttestationData: challenge }),
      'po-token/challenge-failed')
    await rejectsWithCode(mintPoToken({
      ...base,
      bgutilsUrls: {
        botguard: './bgutils/botguard.js', utils: './bgutils/utils.js',
        webpo: './bgutils/webpo.js'
      },
      initialAttestationData: challenge
    }), 'po-token/library-missing')
    const emptyModule = 'export const nothing = true'
    await rejectsWithCode(mintPoToken({
      ...base,
      bgutilsUrls: mockBgutilsUrls({
        botguard: emptyModule, utils: emptyModule, webpo: emptyModule
      }),
      initialAttestationData: challenge
    }), 'po-token/library-invalid')
    globalThis.fetch = async () => { throw new Error('connection refused') }
    await rejectsWithCode(mintPoToken({ ...base, initialAttestationData: challenge }),
      'po-token/challenge-failed')
    globalThis.fetch = async () => ({ ok: true, status: 200, text: async () => '' })
    await rejectsWithCode(mintPoToken({ ...base, initialAttestationData: challenge }),
      'po-token/challenge-failed')
    // Interpreter loads but GenerateIT returns no integrity token.
    globalThis.fetch = async url => url.includes('interpreter')
      ? { ok: true, status: 200, text: async () => 'window.MockBgVm = {}' }
      : { ok: true, status: 200, json: async () => [null, 3700, 100] }
    await rejectsWithCode(mintPoToken({ ...base, initialAttestationData: challenge }),
      'po-token/mint-failed')
    assert.equal(await mintFromAttestation('vid1'), null)
    // Plain BotGuard throw is wrapped, never leaked raw.
    globalThis.__poBgFail = true
    await rejectsWithCode(mintPoToken({ ...base, initialAttestationData: challenge }),
      'po-token/mint-failed')
  } finally {
    globalThis.fetch = realFetch
    delete globalThis.window
    delete globalThis.__poBgFail
    delete globalThis.__poMint
    discardAttestation()
  }
})

// The kept attestation expires: mintFromAttestation reuses it
// inside the GenerateIT lifetime, answers null and drops it past
// that lifetime (the plain-web bridge is the only keeper there;
// the shell host enforces the same stale check), and a mint that
// only lands after expiry is dropped the same way. The clock is
// stubbed forward instead of sleeping through a real lifetime.
test('po-token: attestation expiry stops mint-from-attestation', async () => {
  const bgutilsUrls = mockBgutilsUrls({
    botguard: `
      export const BotGuardClient = {
        async create() {
          return { async snapshot({ webPoSignalOutput }) {
            webPoSignalOutput.push('signal')
            return 'botguard-response'
          } }
        }
      }`,
    utils: `
      export const GOOG_API_KEY = 'mock-key'
      export const buildURL = () => 'https://example.invalid/GenerateIT'`,
    webpo: `
      export const WebPoMinter = {
        async create() {
          return { mintAsWebsafeString: async videoId => {
            if (globalThis.__poHoldMint) await globalThis.__poHoldMint
            return \`token-for-\${videoId}\`
          } }
        }
      }`
  })
  const base = {
    bgutilsUrls, videoId: 'vid1',
    context: { client: { clientVersion: 'mock' } }, ytConfig: {},
    initialAttestationData: { R: { bgChallenge: {
      program: 'p', globalName: 'MockBgVm',
      interpreterUrl: { privateDoNotAccessOrElseTrustedResourceUrlWrappedValue:
        'https://www.youtube.com/interpreter.js' }
    } } }
  }
  const realFetch = globalThis.fetch
  const realNow = Date.now
  globalThis.window = {}
  try {
    globalThis.fetch = async url => url.includes('interpreter')
      ? { ok: true, status: 200, text: async () => 'window.MockBgVm = {}' }
      : { ok: true, status: 200, json: async () => ['integrity-token', 3700, 100] }
    assert.equal(await mintPoToken(base), 'token-for-vid1')
    assert.equal(await mintFromAttestation('vid2'), 'token-for-vid2')
    const mintedAt = realNow()
    Date.now = () => mintedAt + 3601_000
    assert.equal(await mintFromAttestation('vid2'), null)
    assert.equal(poTokenValidForSecs(), 0)
    Date.now = realNow

    // Expiry landing while a mint-from-attestation is in flight.
    assert.equal(await mintPoToken(base), 'token-for-vid1')
    let release
    globalThis.__poHoldMint = new Promise(resolve => { release = resolve })
    const inFlight = mintFromAttestation('vid2')
    const heldAt = realNow()
    Date.now = () => heldAt + 3601_000
    release()
    assert.equal(await inFlight, null)
    assert.equal(poTokenValidForSecs(), 0)
  } finally {
    Date.now = realNow
    globalThis.fetch = realFetch
    delete globalThis.window
    delete globalThis.__poHoldMint
    discardAttestation()
  }
})

// A mint-from-attestation still in flight when a fresh mintPoToken
// replaces the minter (no discard between) must not drop the new
// attestation when its own long, untrusted token finally lands:
// only the minter it minted from is its to discard, the same
// guard mintPoTokenInner already applies to itself.
test('po-token: stale mint-from-attestation cannot discard the new minter', async () => {
  const bgutilsUrls = mockBgutilsUrls({
    botguard: `
      export const BotGuardClient = {
        async create() {
          return { async snapshot({ webPoSignalOutput }) {
            webPoSignalOutput.push('signal')
            return 'botguard-response'
          } }
        }
      }`,
    utils: `
      export const GOOG_API_KEY = 'mock-key'
      export const buildURL = () => 'https://example.invalid/GenerateIT'`,
    webpo: `
      export const WebPoMinter = {
        async create() {
          const id = ++globalThis.__poMinterSeq
          return { mintAsWebsafeString: async videoId => {
            if (id === 1 && globalThis.__poHoldMint) {
              await globalThis.__poHoldMint
              return 'x'.repeat(121)
            }
            return \`token-\${id}-for-\${videoId}\`
          } }
        }
      }`
  })
  const base = {
    bgutilsUrls, videoId: 'vid1',
    context: { client: { clientVersion: 'mock' } }, ytConfig: {},
    initialAttestationData: { R: { bgChallenge: {
      program: 'p', globalName: 'MockBgVm',
      interpreterUrl: { privateDoNotAccessOrElseTrustedResourceUrlWrappedValue:
        'https://www.youtube.com/interpreter.js' }
    } } }
  }
  const realFetch = globalThis.fetch
  globalThis.window = {}
  globalThis.__poMinterSeq = 0
  try {
    globalThis.fetch = async url => url.includes('interpreter')
      ? { ok: true, status: 200, text: async () => 'window.MockBgVm = {}' }
      : { ok: true, status: 200, json: async () => ['integrity-token', 3700, 100] }
    assert.equal(await mintPoToken(base), 'token-1-for-vid1')
    let release
    globalThis.__poHoldMint = new Promise(resolve => { release = resolve })
    const stale = mintFromAttestation('vid1')
    // A fresh BotGuard run replaces the minter while the stale
    // mint is still waiting on the old one.
    assert.equal(await mintPoToken(base), 'token-2-for-vid1')
    release()
    assert.equal(await stale, null)
    // The new attestation survives the stale long token.
    assert.equal(await mintFromAttestation('vid2'), 'token-2-for-vid2')
  } finally {
    globalThis.fetch = realFetch
    delete globalThis.window
    delete globalThis.__poMinterSeq
    delete globalThis.__poHoldMint
    discardAttestation()
  }
})

// Mint hardening: a bogus GenerateIT lifetime is capped (an
// uncapped one would overflow setTimeout's 32-bit delay in the
// re-mint timer and reset it to 1ms), an oversized interpreter
// answer is refused before eval, and a discard during an
// in-flight mint is not undone by that mint storing its minter.
test('po-token: lifetime cap, oversized interpreter, discard during mint', async () => {
  const bgutilsUrls = mockBgutilsUrls({
    botguard: `
      export const BotGuardClient = {
        async create() {
          return { async snapshot() {
            globalThis.__poSnapshotEntered?.()
            await globalThis.__poSnapshotGate
            return 'botguard-response'
          } }
        }
      }`,
    utils: `
      export const GOOG_API_KEY = 'mock-key'
      export const buildURL = () => 'https://example.invalid/GenerateIT'`,
    webpo: `
      export const WebPoMinter = {
        async create() {
          return { mintAsWebsafeString: async videoId => \`token-for-\${videoId}\` }
        }
      }`
  })
  const base = {
    bgutilsUrls, videoId: 'vid1',
    context: { client: { visitorData: 'visitor-1', clientVersion: 'mock' } },
    ytConfig: {},
    initialAttestationData: { R: { bgChallenge: {
      program: 'p', globalName: 'MockBgVm',
      interpreterUrl: { privateDoNotAccessOrElseTrustedResourceUrlWrappedValue:
        'https://www.youtube.com/interpreter.js' }
    } } }
  }
  const realFetch = globalThis.fetch
  globalThis.window = {}
  try {
    globalThis.fetch = async url => url.includes('interpreter')
      ? { ok: true, status: 200, text: async () => 'window.MockBgVm = {}' }
      : { ok: true, status: 200, json: async () => ['integrity-token', 1e12, 0] }
    assert.equal(await mintPoToken(base), 'token-for-vid1')
    assert.equal(poTokenValidForSecs(), 86_400)
    discardAttestation()

    // A negative elapsed (response[2]) must not extend the kept
    // attestation past the granted lifetime: 3600 total with
    // -86400 elapsed is one hour, not the capped full day.
    globalThis.fetch = async url => url.includes('interpreter')
      ? { ok: true, status: 200, text: async () => 'window.MockBgVm = {}' }
      : { ok: true, status: 200, json: async () => ['integrity-token', 3600, -86_400] }
    assert.equal(await mintPoToken(base), 'token-for-vid1')
    assert.equal(poTokenValidForSecs(), 3600)
    discardAttestation()

    let fetches = 0
    globalThis.fetch = async () => {
      fetches++
      return { ok: true, status: 200, text: async () => 'x'.repeat(4 * 1024 * 1024 + 1) }
    }
    await rejectsWithCode(mintPoToken(base), 'po-token/challenge-failed')
    assert.equal(fetches, 1, 'oversized interpreter never reaches GenerateIT')

    globalThis.fetch = async url => url.includes('interpreter')
      ? { ok: true, status: 200, text: async () => 'window.MockBgVm = {}' }
      : { ok: true, status: 200, json: async () => ['integrity-token', 3700, 100] }
    let release
    globalThis.__poSnapshotGate = new Promise(resolve => { release = resolve })
    const entered = new Promise(resolve => { globalThis.__poSnapshotEntered = resolve })
    const minting = mintPoToken(base)
    await entered
    discardAttestation()
    release()
    await rejectsWithCode(minting, 'po-token/mint-failed')
    assert.equal(await mintFromAttestation('vid1'), null)
    assert.equal(poTokenValidForSecs(), 0)
  } finally {
    globalThis.fetch = realFetch
    delete globalThis.window
    delete globalThis.__poSnapshotGate
    delete globalThis.__poSnapshotEntered
    discardAttestation()
  }
})

// A long token means BotGuard does not trust the attestation
// (YouTube half-serves the session, SABR status 2): the Electron
// host retries the BotGuard run up to 3 attempts and never keeps
// that minter. The bridge must do the same, or one untrusted mint
// poisons every later mintFromAttestation.
test('po-token: long untrusted token retries BotGuard, minter not kept', async () => {
  const longToken = 'a'.repeat(121)
  const bgutilsUrls = mockBgutilsUrls({
    botguard: `
      export const BotGuardClient = {
        async create() {
          globalThis.__poAttempts = (globalThis.__poAttempts ?? 0) + 1
          if (globalThis.__poFailFrom &&
              globalThis.__poAttempts >= globalThis.__poFailFrom) {
            throw new Error('botguard create down')
          }
          return { async snapshot() { return 'botguard-response' } }
        }
      }`,
    utils: `
      export const GOOG_API_KEY = 'mock-key'
      export const buildURL = () => 'https://example.invalid/GenerateIT'`,
    webpo: `
      export const WebPoMinter = {
        async create() {
          const attempt = globalThis.__poAttempts
          return { mintAsWebsafeString: async videoId =>
            globalThis.__poLongFor === videoId ||
            attempt <= (globalThis.__poLongAttempts ?? 0)
              ? 'a'.repeat(121)
              : \`token-for-\${videoId}\` }
        }
      }`
  })
  const base = {
    bgutilsUrls, videoId: 'vid1',
    context: { client: { visitorData: 'visitor-1', clientVersion: 'mock' } },
    ytConfig: {},
    initialAttestationData: { R: { bgChallenge: {
      program: 'p', globalName: 'MockBgVm',
      interpreterUrl: { privateDoNotAccessOrElseTrustedResourceUrlWrappedValue:
        'https://www.youtube.com/interpreter.js' }
    } } }
  }
  const realFetch = globalThis.fetch
  globalThis.window = {}
  globalThis.fetch = async url => url.includes('interpreter')
    ? { ok: true, status: 200, text: async () => 'window.MockBgVm = {}' }
    : { ok: true, status: 200, json: async () => ['integrity-token', 3700, 100] }
  try {
    // Long, long, then attested: three BotGuard runs, short token
    // returned and its minter kept for later videos.
    globalThis.__poAttempts = 0
    globalThis.__poLongAttempts = 2
    assert.equal(await mintPoToken(base), 'token-for-vid1')
    assert.equal(globalThis.__poAttempts, 3)
    assert.equal(await mintFromAttestation('vid2'), 'token-for-vid2')
    discardAttestation()

    // Always long: stops at 3 attempts, returns the long token
    // (about a minute of media beats none), keeps no minter.
    globalThis.__poAttempts = 0
    globalThis.__poLongAttempts = 99
    assert.equal(await mintPoToken(base), longToken)
    assert.equal(globalThis.__poAttempts, 3)
    assert.equal(await mintFromAttestation('vid1'), null)
    assert.equal(poTokenValidForSecs(), 0)

    // A failed retry keeps the earlier long token instead of
    // failing the mint outright.
    globalThis.__poAttempts = 0
    globalThis.__poLongAttempts = 99
    globalThis.__poFailFrom = 2
    assert.equal(await mintPoToken(base), longToken)
    assert.equal(globalThis.__poAttempts, 2)
    delete globalThis.__poFailFrom
    discardAttestation()

    // mintFromAttestation yielding a long token drops the
    // attestation and answers null, so the caller re-attests.
    globalThis.__poAttempts = 0
    globalThis.__poLongAttempts = 0
    globalThis.__poLongFor = 'vid2'
    assert.equal(await mintPoToken(base), 'token-for-vid1')
    assert.equal(await mintFromAttestation('vid2'), null)
    assert.equal(await mintFromAttestation('vid1'), null)
    assert.equal(poTokenValidForSecs(), 0)
  } finally {
    globalThis.fetch = realFetch
    delete globalThis.window
    delete globalThis.__poAttempts
    delete globalThis.__poLongAttempts
    delete globalThis.__poLongFor
    delete globalThis.__poFailFrom
    discardAttestation()
  }
})

// Mint answers are capped while streaming, not after an unbounded
// text()/json() has taken them whole; the attested retries share
// one run budget instead of stacking a fresh one per attempt; and
// a discard during a retry does not hand back the earlier long
// token, which attests the discarded route.
test('po-token: capped answers, one retry budget, discard wins', async () => {
  const longToken = 'a'.repeat(121)
  const bgutilsUrls = mockBgutilsUrls({
    botguard: `
      export const BotGuardClient = {
        async create() {
          globalThis.__poAttempts = (globalThis.__poAttempts ?? 0) + 1
          return { async snapshot() {
            globalThis.__poSnapshotHook?.(globalThis.__poAttempts)
            await globalThis.__poSnapshotGate
            return 'botguard-response'
          } }
        }
      }`,
    utils: `
      export const GOOG_API_KEY = 'mock-key'
      export const buildURL = () => 'https://example.invalid/GenerateIT'`,
    webpo: `
      export const WebPoMinter = {
        async create() {
          return { mintAsWebsafeString: async () => {
            globalThis.__poMintHook?.()
            return 'a'.repeat(121)
          } }
        }
      }`
  })
  const base = {
    bgutilsUrls, videoId: 'vid1',
    context: { client: { visitorData: 'visitor-1', clientVersion: 'mock' } },
    ytConfig: {},
    initialAttestationData: { R: { bgChallenge: {
      program: 'p', globalName: 'MockBgVm',
      interpreterUrl: { privateDoNotAccessOrElseTrustedResourceUrlWrappedValue:
        'https://www.youtube.com/interpreter.js' }
    } } }
  }
  const realFetch = globalThis.fetch
  const realNow = Date.now
  globalThis.window = {}
  try {
    // Interpreter stream past the 4 MiB cap: cancelled mid-read,
    // coded challenge-failed, GenerateIT never reached.
    let cancelled = false
    let fetches = 0
    globalThis.fetch = async () => {
      fetches++
      let chunks = 0
      return {
        ok: true, status: 200,
        headers: { get: () => null },
        body: {
          cancel: async () => { cancelled = true },
          getReader: () => ({
            cancel: async () => { cancelled = true },
            read: async () => chunks++ < 5
              ? { done: false, value: new Uint8Array(1024 * 1024) }
              : { done: true }
          })
        }
      }
    }
    await rejectsWithCode(mintPoToken(base), 'po-token/challenge-failed')
    assert.equal(fetches, 1)
    assert.equal(cancelled, true)

    globalThis.fetch = async url => url.includes('interpreter')
      ? { ok: true, status: 200, text: async () => 'window.MockBgVm = {}' }
      : { ok: true, status: 200, json: async () => ['integrity-token', 3700, 100] }

    // First attempt long but slow: the shared budget is spent, so
    // no second BotGuard run starts and the long token is kept.
    let offset = 0
    Date.now = () => realNow() + offset
    globalThis.__poAttempts = 0
    globalThis.__poMintHook = () => { offset = 30_000 }
    assert.equal(await mintPoToken(base), longToken)
    assert.equal(globalThis.__poAttempts, 1)
    Date.now = realNow
    delete globalThis.__poMintHook
    discardAttestation()

    // Discard during the retry: the earlier long token attests
    // the discarded route and must not be handed back.
    globalThis.__poAttempts = 0
    let release
    let entered
    const gate = new Promise(resolve => { release = resolve })
    const secondEntered = new Promise(resolve => { entered = resolve })
    globalThis.__poSnapshotHook = attempt => {
      if (attempt === 2) {
        globalThis.__poSnapshotGate = gate
        entered()
      }
    }
    const minting = mintPoToken(base)
    await secondEntered
    discardAttestation()
    release()
    await rejectsWithCode(minting, 'po-token/mint-failed')
    assert.equal(await mintFromAttestation('vid1'), null)
  } finally {
    Date.now = realNow
    globalThis.fetch = realFetch
    delete globalThis.window
    delete globalThis.__poAttempts
    delete globalThis.__poSnapshotHook
    delete globalThis.__poSnapshotGate
    delete globalThis.__poMintHook
    discardAttestation()
  }
})

// The run budget bounds the whole mint, not just its requests: a
// BotGuardClient.create (or a kept minter) that never settles used
// to leave mintPoToken/mintFromAttestation pending forever, which
// on the plain web stuck playback's minting flag with no error.
// Mock timers only; the hung work is released afterwards and must
// not store or revive an attestation.
test('po-token: hung BotGuard/minter settles as timed out, stores nothing', async t => {
  const bgutilsUrls = mockBgutilsUrls({
    botguard: `
      export const BotGuardClient = {
        async create() {
          globalThis.__poCreateEntered?.()
          await globalThis.__poCreateGate
          return { async snapshot() { return 'botguard-response' } }
        }
      }`,
    utils: `
      export const GOOG_API_KEY = 'mock-key'
      export const buildURL = () => 'https://example.invalid/GenerateIT'`,
    webpo: `
      export const WebPoMinter = {
        async create() {
          return { mintAsWebsafeString: async videoId => {
            await globalThis.__poMintGate
            return \`token-for-\${videoId}\`
          } }
        }
      }`
  })
  const base = {
    bgutilsUrls, videoId: 'vid1',
    context: { client: { visitorData: 'visitor-1', clientVersion: 'mock' } },
    ytConfig: {},
    initialAttestationData: { R: { bgChallenge: {
      program: 'p', globalName: 'MockBgVm',
      interpreterUrl: { privateDoNotAccessOrElseTrustedResourceUrlWrappedValue:
        'https://www.youtube.com/interpreter.js' }
    } } }
  }
  const realFetch = globalThis.fetch
  const flush = async cond => {
    for (let i = 0; i < 100 && !cond(); i++) {
      await new Promise(resolve => setImmediate(resolve))
    }
    assert.ok(cond(), 'condition not met in time')
  }
  globalThis.window = {}
  globalThis.fetch = async url => url.includes('interpreter')
    ? { ok: true, status: 200, text: async () => 'window.MockBgVm = {}' }
    : { ok: true, status: 200, json: async () => ['integrity-token', 3700, 100] }
  try {
    // Full mint hung in BotGuardClient.create: the 25s budget
    // settles it coded, and releasing the hung run afterwards
    // stores no minter.
    let releaseCreate
    let entered = false
    globalThis.__poCreateGate = new Promise(resolve => { releaseCreate = resolve })
    globalThis.__poCreateEntered = () => { entered = true }
    t.mock.timers.enable({ apis: ['setTimeout', 'Date'] })
    try {
      const minting = mintPoToken(base)
      const rejected = assert.rejects(minting, error =>
        error instanceof BridgeError &&
        error.code === 'po-token/mint-failed' &&
        error.message.includes('timed out'))
      await flush(() => entered)
      t.mock.timers.tick(25_000)
      await rejected
      releaseCreate()
      await flush(() => true)
      assert.equal(await mintFromAttestation('vid1'), null)
      assert.equal(poTokenValidForSecs(), 0)
    } finally {
      t.mock.timers.reset()
    }
    delete globalThis.__poCreateGate
    delete globalThis.__poCreateEntered

    // Kept minter hung in mintAsWebsafeString: bounded by the
    // request timeout, dropped, and its late token revives
    // nothing.
    assert.equal(await mintPoToken(base), 'token-for-vid1')
    assert.equal(poTokenValidForSecs(), 3600)
    let releaseMint
    globalThis.__poMintGate = new Promise(resolve => { releaseMint = resolve })
    t.mock.timers.enable({ apis: ['setTimeout', 'Date'] })
    try {
      const minting = mintFromAttestation('vid1')
      const rejected = assert.rejects(minting, error =>
        error instanceof BridgeError &&
        error.code === 'po-token/mint-failed' &&
        error.message.includes('timed out'))
      t.mock.timers.tick(10_000)
      await rejected
      assert.equal(poTokenValidForSecs(), 0)
      releaseMint()
      await flush(() => true)
      assert.equal(await mintFromAttestation('vid1'), null)
    } finally {
      t.mock.timers.reset()
    }
  } finally {
    globalThis.fetch = realFetch
    delete globalThis.window
    delete globalThis.__poCreateGate
    delete globalThis.__poCreateEntered
    delete globalThis.__poMintGate
    discardAttestation()
  }
})

// youtubei-harness.mjs --json is the structured mode a Rust consumer
// parses: one line, versioned, with a derived verdict. Exercised here
// against a mock library in the pinned dist layout (no network, no
// real youtubei.js): playability OK, adaptive formats with neither
// url nor signature_cipher, and a server-ABR URL, i.e. the SABR-only
// shape the anonymous live run measured.
test('harness --json: single-line versioned summary, SABR-only verdict', () => {
  const dir = mkdtempSync(join(tmpdir(), 'opentubex-harness-'))
  try {
    mkdirSync(join(dir, 'dist', 'src', 'platform'), { recursive: true })
    writeFileSync(join(dir, 'package.json'), '{"version":"0.0.0-mock"}')
    writeFileSync(join(dir, 'dist', 'src', 'platform', 'node.js'), `
      export const Platform = { shim: {} }
      export const Innertube = {
        async create() {
          return {
            session: {
              context: { client: { clientVersion: 'mock', visitorData: 'v' } },
              player: { signature_timestamp: 1, decipher: async url => url }
            },
            async getBasicInfo(videoId) {
              return {
                playability_status: { status: 'OK' },
                basic_info: { id: videoId, title: 'Mock', author: 'Mock' },
                streaming_data: {
                  formats: [],
                  adaptive_formats: [{ itag: 140 }, { itag: 248 }],
                  server_abr_streaming_url: 'https://example.invalid/sabr?sig=secret'
                }
              }
            },
            async search() { return { page: { contents: [] } } }
          }
        }
      }
    `)
    const harness = join(dirname(fileURLToPath(import.meta.url)), 'youtubei-harness.mjs')
    const run = spawnSync(process.execPath, [harness, '--json'], {
      encoding: 'utf8',
      env: { ...process.env, YOUTUBEI_PATH: dir }
    })
    assert.equal(run.status, 0, run.stderr)
    assert.equal(run.stdout.trim().split('\n').length, 1)
    assert.ok(!run.stdout.includes('example.invalid'), 'streaming URLs are never printed')
    const summary = JSON.parse(run.stdout)
    assert.equal(summary.schemaVersion, 1)
    assert.equal(summary.kind, 'opentubex-youtubei-harness')
    assert.equal(summary.anonymous, true)
    assert.deepEqual(summary.verdict, {
      videoOk: true,
      playability: 'OK',
      innertubeClientVersion: {
        requested: null, source: 'library-default', used: 'mock'
      },
      streamingMode: 'sabr-only',
      formatsWithUrl: 0,
      formatsWithSignatureCipher: 0,
      serverAbrStreamingUrlPresent: true,
      searchOk: true,
      poToken: { attempted: false, ok: null, windowStub: null }
    })
  } finally {
    rmSync(dir, { recursive: true, force: true })
  }
})

test('harness --json: unloadable library still emits structured JSON, exit 2', () => {
  const harness = join(dirname(fileURLToPath(import.meta.url)), 'youtubei-harness.mjs')
  const run = spawnSync(process.execPath, [harness, '--json'], {
    encoding: 'utf8',
    env: { ...process.env, YOUTUBEI_PATH: join(tmpdir(), 'opentubex-no-such-library') }
  })
  assert.equal(run.status, 2, run.stderr)
  const summary = JSON.parse(run.stdout)
  assert.equal(summary.schemaVersion, 1)
  assert.equal(summary.library.ok, false)
  // Nothing was measured, so the verdict says unknown, not a negative.
  assert.equal(summary.verdict.videoOk, false)
  assert.equal(summary.verdict.streamingMode, 'unknown')
  assert.equal(summary.verdict.formatsWithUrl, null)
  assert.deepEqual(summary.verdict.poToken,
    { attempted: false, ok: null, windowStub: null })
})

test('harness --browser: dry-run lists it, mock run reports it unproven', () => {
  const harness = join(dirname(fileURLToPath(import.meta.url)), 'youtubei-harness.mjs')
  const dry = spawnSync(process.execPath, [harness, '--dry-run', '--browser'], {
    encoding: 'utf8'
  })
  assert.equal(dry.status, 0, dry.stderr)
  assert.equal(JSON.parse(dry.stdout).browser, true)
  // Mock library whose adaptive formats carry no mimeType/ranges:
  // the browser step must report attempted + playbackProven false,
  // never a stubbed success, and must not launch Chromium for it.
  const dir = mkdtempSync(join(tmpdir(), 'opentubex-harness-'))
  try {
    mkdirSync(join(dir, 'dist', 'src', 'platform'), { recursive: true })
    writeFileSync(join(dir, 'package.json'), '{"version":"0.0.0-mock"}')
    writeFileSync(join(dir, 'dist', 'src', 'platform', 'node.js'), `
      export const Platform = { shim: {} }
      export const Innertube = {
        async create() {
          return {
            session: {
              context: { client: { clientVersion: 'mock', visitorData: 'v' } },
              player: { signature_timestamp: 1, decipher: async url => url }
            },
            async getBasicInfo(videoId) {
              return {
                playability_status: { status: 'OK' },
                basic_info: { id: videoId, title: 'Mock', author: 'Mock' },
                streaming_data: {
                  formats: [],
                  adaptive_formats: [{ itag: 140 }, { itag: 248 }],
                  server_abr_streaming_url: 'https://example.invalid/sabr?sig=secret'
                }
              }
            },
            async search() { return { page: { contents: [] } } }
          }
        }
      }
    `)
    const run = spawnSync(process.execPath, [harness, '--json', '--browser'], {
      encoding: 'utf8',
      env: { ...process.env, YOUTUBEI_PATH: dir, CHROME_PATH: join(dir, 'no-chrome') }
    })
    assert.equal(run.status, 0, run.stderr)
    assert.ok(!run.stdout.includes('example.invalid'), 'streaming URLs are never printed')
    const summary = JSON.parse(run.stdout)
    assert.equal(summary.verdict.browser.attempted, true)
    assert.equal(summary.verdict.browser.ok, false)
    assert.equal(summary.verdict.browser.playbackProven, false)
    assert.equal(summary.verdict.browser.mseStub, false)
    assert.equal(summary.steps['browser-sabr'].playbackProven, false)
  } finally {
    rmSync(dir, { recursive: true, force: true })
  }
})

// Bridge-side re-mint timer: host-requested only, token goes solely to
// onToken, failures are coded and never carry a token.
test('po-token remint timer: repeats, replaces, cancels, coded failures', async () => {
  assert.equal(OpenTubeXBridge.schedulePoTokenRemint, schedulePoTokenRemint)
  assert.equal(OpenTubeXBridge.cancelPoTokenRemint, cancelPoTokenRemint)
  const waitFor = async (cond, ms = 2000) => {
    const deadline = Date.now() + ms
    while (!cond() && Date.now() < deadline) {
      await new Promise(resolve => setTimeout(resolve, 2))
    }
    assert.ok(cond(), 'condition not met in time')
  }
  const throwsCode = (fn, code) => assert.throws(fn,
    error => error instanceof BridgeError && error.code === code)

  // Validation: no videoId/onToken, or no lifetime and no interval,
  // refuses instead of guessing a cadence.
  discardAttestation()
  throwsCode(() => schedulePoTokenRemint({ onToken: () => {} }),
    'po-token/invalid-argument')
  throwsCode(() => schedulePoTokenRemint({ videoId: 'vid1', intervalMs: 5 }),
    'po-token/invalid-argument')
  throwsCode(() => schedulePoTokenRemint({ videoId: 'vid1', onToken: () => {} }),
    'po-token/invalid-argument')
  throwsCode(() => schedulePoTokenRemint(
    { videoId: 'vid1', onToken: () => {}, intervalMs: -1 }),
    'po-token/invalid-argument')
  // The videoId shape the mint entry points require, refused at
  // schedule time instead of at fire time.
  for (const videoId of ['bad id!', 'x'.repeat(65)]) {
    throwsCode(() => schedulePoTokenRemint(
      { videoId, onToken: () => {}, intervalMs: 5 }),
      'po-token/invalid-argument')
  }

  try {
    // Repeats on the host interval; token only via onToken.
    const tokens = []
    let mints = 0
    const handle = schedulePoTokenRemint({
      videoId: 'vid1', intervalMs: 5,
      mint: async () => `fresh-${++mints}`,
      onToken: (token, info) => {
        assert.equal(info.videoId, 'vid1')
        assert.equal(typeof info.mintedAt, 'number')
        tokens.push(token)
      }
    })
    await waitFor(() => tokens.length >= 3)
    handle.cancel()
    handle.cancel() // idempotent
    const delivered = tokens.length
    await new Promise(resolve => setTimeout(resolve, 30))
    assert.equal(tokens.length, delivered, 'no delivery after cancel')

    // Scheduling again replaces the previous timer.
    const first = []
    const second = []
    schedulePoTokenRemint({
      videoId: 'vid1', intervalMs: 5, delayMs: 50,
      mint: async () => 'first-token', onToken: token => first.push(token)
    })
    schedulePoTokenRemint({
      videoId: 'vid1', intervalMs: 5,
      mint: async () => 'second-token', onToken: token => second.push(token)
    })
    await waitFor(() => second.length >= 2)
    cancelPoTokenRemint()
    assert.deepEqual(first, [], 'replaced timer never fires')

    // Cancel during an in-flight mint drops the token.
    const dropped = []
    let release
    const slow = schedulePoTokenRemint({
      videoId: 'vid1', delayMs: 1, validForSecs: 3600,
      mint: () => new Promise(resolve => { release = () => resolve('late-token') }),
      onToken: token => dropped.push(token)
    })
    await waitFor(() => release !== undefined)
    slow.cancel()
    release()
    await new Promise(resolve => setTimeout(resolve, 20))
    assert.deepEqual(dropped, [])

    // Failure without intervalMs: coded onError, timer stops, and the
    // error never contains a token value.
    const errors = []
    let attempts = 0
    schedulePoTokenRemint({
      videoId: 'vid1', delayMs: 1, validForSecs: 3600,
      mint: async () => { attempts++; throw new Error('botguard down') },
      onToken: () => assert.fail('no token on failure'),
      onError: error => errors.push(error)
    })
    await waitFor(() => errors.length === 1)
    await new Promise(resolve => setTimeout(resolve, 30))
    assert.equal(attempts, 1, 'no retry without an interval')
    assert.ok(errors[0] instanceof BridgeError)
    assert.equal(errors[0].code, 'po-token/mint-failed')
    assert.ok(!JSON.stringify(errors[0]).includes('token-for'))

    // Empty mint (attestation gone) is a coded failure, not a token;
    // with intervalMs it retries and can recover.
    const recovered = []
    const emptyErrors = []
    let calls = 0
    const retrying = schedulePoTokenRemint({
      videoId: 'vid1', intervalMs: 5,
      mint: async () => (++calls === 1 ? null : 'recovered-token'),
      onToken: token => recovered.push(token),
      onError: error => emptyErrors.push(error)
    })
    await waitFor(() => recovered.length >= 1)
    retrying.cancel()
    assert.equal(emptyErrors.length, 1)
    assert.equal(emptyErrors[0].code, 'po-token/mint-failed')

    // A custom mint's oversized or non-websafe answer is not a
    // token to hand the host: coded failure, onToken never called,
    // and the answer itself never rides the error.
    for (const badToken of ['A'.repeat(16_385), 'bad token!']) {
      const badErrors = []
      schedulePoTokenRemint({
        videoId: 'vid1', delayMs: 1, validForSecs: 3600,
        mint: async () => badToken,
        onToken: () => assert.fail('no delivery of a bad token'),
        onError: error => badErrors.push(error)
      })
      await waitFor(() => badErrors.length === 1)
      assert.equal(badErrors[0].code, 'po-token/mint-failed')
      assert.ok(!JSON.stringify(badErrors[0]).includes('bad token'))
      assert.ok(!JSON.stringify(badErrors[0]).includes('AAAA'))
    }
  } finally {
    cancelPoTokenRemint()
    discardAttestation()
  }
})

// Remint paths the timer test above does not reach: the default mint
// (mintFromAttestation on a live attestation), the delay derived
// from the attestation lifetime instead of an interval, and host
// callbacks that throw. Mock bgutils/fetch only, no network.
test('po-token remint: default mint, derived delay, throwing callbacks', async () => {
  const waitFor = async (cond, ms = 3000) => {
    const deadline = Date.now() + ms
    while (!cond() && Date.now() < deadline) {
      await new Promise(resolve => setTimeout(resolve, 2))
    }
    assert.ok(cond(), 'condition not met in time')
  }
  const throwsCode = fn => assert.throws(fn,
    error => error instanceof BridgeError && error.code === 'po-token/invalid-argument')
  for (const bad of [
    { mint: 'nope' }, { onError: 'nope' }, { delayMs: Infinity },
    { leadSecs: -1 }, { validForSecs: NaN }
  ]) {
    throwsCode(() => schedulePoTokenRemint(
      { videoId: 'vid1', onToken: () => {}, intervalMs: 5, ...bad }))
  }

  try {
    // Derived delay: lifetime 61s with the default 60s lead fires
    // after ~1s (the clamp floor), not immediately.
    const derived = []
    const derivedHandle = schedulePoTokenRemint({
      videoId: 'vid1', validForSecs: 61,
      mint: async () => 'derived-token',
      onToken: token => derived.push(token)
    })
    await new Promise(resolve => setTimeout(resolve, 100))
    assert.deepEqual(derived, [], 'derived delay is not immediate')
    await waitFor(() => derived.length >= 1)
    derivedHandle.cancel()
    assert.deepEqual(derived, ['derived-token'])

    // Default mint from a live attestation: after a real (mocked)
    // mint, scheduling with no interval/delay is allowed because the
    // lifetime is known, and with an interval the attestation minter
    // delivers without any custom mint function.
      const realFetch = globalThis.fetch
    globalThis.window = {}
    globalThis.fetch = async url => url.includes('interpreter')
      ? { ok: true, status: 200, text: async () => 'window.MockBgVm = {}' }
      : { ok: true, status: 200, json: async () => ['integrity-token', 3700, 100] }
    try {
      assert.equal(await mintPoToken({
        bgutilsUrls: mockBgutilsUrls({
          botguard: `export const BotGuardClient = { async create() {
            return { async snapshot() { return 'botguard-response' } } } }`,
          utils: `export const GOOG_API_KEY = 'mock-key'
            export const buildURL = () => 'https://example.invalid/GenerateIT'`,
          webpo: `export const WebPoMinter = { async create() {
            return { mintAsWebsafeString: async videoId => \`token-for-\${videoId}\` } } }`
        }),
        videoId: 'vid1',
        context: { client: { visitorData: 'visitor-1', clientVersion: 'mock' } },
        initialAttestationData: { R: { bgChallenge: {
          program: 'p', globalName: 'MockBgVm',
          interpreterUrl: { privateDoNotAccessOrElseTrustedResourceUrlWrappedValue:
            'https://www.youtube.com/interpreter.js' }
        } } },
        ytConfig: {}
      }), 'token-for-vid1')
    } finally {
      globalThis.fetch = realFetch
      delete globalThis.window
    }
    assert.equal(poTokenValidForSecs(), 3600)
    const scheduled = []
    schedulePoTokenRemint({ videoId: 'vid1', onToken: token => scheduled.push(token) })
    await new Promise(resolve => setTimeout(resolve, 30))
    assert.deepEqual(scheduled, [], 'known lifetime schedules, does not fire at once')
    const delivered = []
    schedulePoTokenRemint({
      videoId: 'vid1', intervalMs: 5, onToken: token => delivered.push(token)
    })
    await waitFor(() => delivered.length >= 2)
    cancelPoTokenRemint()
    assert.ok(delivered.every(token => token === 'token-for-vid1'))
    discardAttestation()

    // onToken throwing is a coded failure that retries on the
    // interval; onError throwing does not kill the timer either.
    const errors = []
    const recovered = []
    let deliveries = 0
    const retrying = schedulePoTokenRemint({
      videoId: 'vid1', intervalMs: 5,
      mint: async () => 'fresh-token',
      onToken: token => {
        if (++deliveries === 1) throw new Error('host sink down')
        recovered.push(token)
      },
      onError: error => { errors.push(error); throw new Error('error sink down') }
    })
    await waitFor(() => recovered.length >= 1)
    retrying.cancel()
    assert.equal(errors.length, 1)
    assert.ok(errors[0] instanceof BridgeError)
    assert.equal(errors[0].code, 'po-token/mint-failed')
    let attempts = 0
    const failing = schedulePoTokenRemint({
      videoId: 'vid1', intervalMs: 5,
      mint: async () => { attempts++; throw new Error('botguard down') },
      onToken: () => assert.fail('no token on failure'),
      onError: () => { throw new Error('error sink down') }
    })
    await waitFor(() => attempts >= 3)
    failing.cancel()
  } finally {
    cancelPoTokenRemint()
    discardAttestation()
  }
})

// Scheduling the re-mint late (e.g. on an attestation-pending cue)
// must derive the delay from the attestation time left, not the
// full lifetime poTokenValidForSecs() reports: with 59s left of a
// 120s lifetime and the default 60s lead, the timer is already due
// (1s floor), not a minute past expiry. Mock bgutils/fetch only.
test('po-token remint: late schedule derives from time left, not lifetime', async () => {
  const realFetch = globalThis.fetch
  const realNow = Date.now
  globalThis.window = {}
  globalThis.fetch = async url => url.includes('interpreter')
    ? { ok: true, status: 200, text: async () => 'window.MockBgVm = {}' }
    : { ok: true, status: 200, json: async () => ['integrity-token', 220, 100] }
  try {
    assert.equal(await mintPoToken({
      bgutilsUrls: mockBgutilsUrls({
        botguard: `export const BotGuardClient = { async create() {
          return { async snapshot() { return 'botguard-response' } } } }`,
        utils: `export const GOOG_API_KEY = 'mock-key'
          export const buildURL = () => 'https://example.invalid/GenerateIT'`,
        webpo: `export const WebPoMinter = { async create() {
          return { mintAsWebsafeString: async videoId => \`token-for-\${videoId}\` } } }`
      }),
      videoId: 'vid1',
      context: { client: { visitorData: 'visitor-1', clientVersion: 'mock' } },
      initialAttestationData: { R: { bgChallenge: {
        program: 'p', globalName: 'MockBgVm',
        interpreterUrl: { privateDoNotAccessOrElseTrustedResourceUrlWrappedValue:
          'https://www.youtube.com/interpreter.js' }
      } } },
      ytConfig: {}
    }), 'token-for-vid1')
    assert.equal(poTokenValidForSecs(), 120)
    // 61s of the lifetime are already spent when the host schedules.
    const mintedAt = realNow()
    Date.now = () => mintedAt + 61_000
    const delivered = []
    const handle = schedulePoTokenRemint({
      videoId: 'vid1',
      mint: async () => 'fresh-token',
      onToken: token => delivered.push(token)
    })
    Date.now = realNow
    const deadline = realNow() + 2500
    while (!delivered.length && realNow() < deadline) {
      await new Promise(resolve => setTimeout(resolve, 5))
    }
    handle.cancel()
    assert.deepEqual(delivered, ['fresh-token'])
  } finally {
    Date.now = realNow
    globalThis.fetch = realFetch
    delete globalThis.window
    cancelPoTokenRemint()
    discardAttestation()
  }
})

// Browser gate (phone + player): the report the parent runs in a real
// phone browser. Here it runs against stubs only, so the strongest
// verdict available is live-playback-observed-manual-pending and
// passed stays false; the SABR check is an offline mock and must
// never count as live playback, call the host hook, or leak a token.
test('browserGate: no browser/player is blocked, SABR mock is not a pass', async () => {
  attachPlayer(null)
  delete globalThis.window
  delete globalThis.shaka
  let hookCalls = 0
  setSabrUmpRequest(async () => { hookCalls++; return { data: new Uint8Array() } })
  try {
    const report = await browserGate()
    assert.equal(report.kind, 'opentubex-browser-gate')
    assert.equal(report.version, 1)
    assert.equal(report.passed, false)
    assert.equal(report.verdict, 'blocked')
    assert.deepEqual(JSON.parse(JSON.stringify(report)), report)
    const byId = Object.fromEntries(report.checks.map(check => [check.id, check]))
    assert.equal(byId['browser-context'].status, 'fail')
    assert.equal(byId['player-live'].status, 'warn')
    assert.equal(byId['host-sabr-hook'].status, 'pass')
    assert.equal(byId['host-sabr-hook'].detail.called, false)
    assert.equal(hookCalls, 0, 'gate must never call the host SABR hook')
    assert.equal(byId['sabr-mock'].status, 'mock-pass')
    assert.equal(byId['sabr-mock'].detail.mock, true)
    assert.equal(byId['sabr-mock'].detail.countsAsLivePlayback, false)
    assert.deepEqual(byId['sabr-mock'].detail.umpExtraction.bytes, [9, 8, 7])
    assert.equal(byId['sabr-mock'].detail.umpExtraction.hookCalls, 1)
    assert.equal(byId['sabr-mock'].detail.umpExtraction.secondFromCache, true)
    assert.equal(byId['sabr-mock'].detail.unsupportedWithoutHook, true)
    assert.ok(report.manualPending.includes('manual:real-sabr-video'))
    assert.ok(report.manualPending.includes('manual:tap-play'))
    // Surface split (P0-3): the 60-second real SABR watch needs a
    // shell/host hook and is never a plain-web-phone item, even
    // with a hook injected here; the player items are plain-web
    // phone items on a non-SABR source. Neither list is a pass.
    assert.deepEqual(report.surfaces.shellOrHostHook.manualPending,
      ['manual:real-sabr-video'])
    assert.deepEqual(report.surfaces.plainWebPhone.manualPending, [
      'external-route', 'manual:tap-play', 'manual:seek',
      'manual:quality-caption', 'manual:fullscreen-rotate',
      'manual:background-foreground'
    ])
    assert.equal(byId['manual:real-sabr-video'].status, 'manual')
    assert.equal(byId['manual:real-sabr-video'].detail.surface,
      'shell-or-host-hook')
    assert.match(byId['manual:real-sabr-video'].detail.instruction,
      /NOT plain-web phone/)
    assert.match(byId['manual:real-sabr-video'].detail.instruction,
      /player\/sabr-unsupported/)
    assert.equal(byId['manual:tap-play'].detail.surface, 'plain-web-phone')
    assert.match(byId['manual:tap-play'].detail.instruction, /non-SABR/)
    assert.equal(byId['external-route'].detail.surface, 'plain-web-phone')
    assert.match(report.surfaces.shellOrHostHook.note,
      /not this item passed or failed/)
    // Every manual item is in exactly one surface list.
    assert.deepEqual(
      [...report.surfaces.plainWebPhone.manualPending,
       ...report.surfaces.shellOrHostHook.manualPending].sort(),
      [...report.manualPending].sort())
    assert.ok(!JSON.stringify(report).includes('mock-token'))
    // send() routes the gate with no player attached, so a broken
    // attach still reports; invalid options stay coded.
    const viaSend = await send('{"type":"browserGate"}')
    assert.equal(viaSend.kind, 'opentubex-browser-gate')
    assert.equal(viaSend.passed, false)
    await rejectsWithCode(browserGate({ sampleMs: -1 }), 'bridge/invalid-argument')
    await rejectsWithCode(browserGate({ sampleMs: 99999 }), 'bridge/invalid-argument')
    await rejectsWithCode(
      send('{"type":"browserGate","probeSupport":"yes"}'), 'bridge/invalid-argument')
    assert.equal(OpenTubeXBridge.browserGate, browserGate)
  } finally {
    setSabrUmpRequest(null)
  }
  // getState carries the media error for the gate, null when healthy.
  await withMockPlayer({}, async ({ player, video }) => {
    // A player createPlayer returned, attached the way the dist
    // app attaches it, is not a caller override.
    attachPlayer(player)
    try {
      const attached = await browserGate()
      assert.deepEqual(attached.overridesUsed, [])
      assert.equal(attached.passed, false)
    } finally {
      attachPlayer(null)
    }
    assert.equal(player.getState().error, null)
    video.error = { code: 4, message: 'src not supported' }
    assert.deepEqual(player.getState().error,
      { severity: null, category: null, code: 4, message: 'src not supported' })
    await player.destroy()
  })
})

test('browserGate: stub phone, advancing sample, frozen/error/paused states', async () => {
  const video = fakeVideo()
  video.paused = false
  const win = {
    innerWidth: 390, innerHeight: 844, devicePixelRatio: 3,
    isSecureContext: true,
    location: {
      origin: 'http://127.0.0.1:8765',
      pathname: '/rust/crates/opentubex-web/dist/',
      search: '?sig=must-not-ride', hash: '#/watch?v=must-not-ride'
    },
    screen: { width: 390, height: 844, orientation: { type: 'portrait-primary' } },
    matchMedia: query => ({ matches: query === '(pointer: coarse)' }),
    getComputedStyle: () => ({
      display: 'block', visibility: 'visible', opacity: '1'
    }),
    MediaSource: { isTypeSupported: mime => !mime.includes('av01') },
    OpenTubeXBridge
  }
  const nav = {
    userAgent: 'MockPhone', language: 'id', onLine: true, maxTouchPoints: 5,
    connection: { effectiveType: '4g', downlink: 10, saveData: false }
  }
  const doc = {
    visibilityState: 'visible', fullscreenEnabled: true,
    pictureInPictureEnabled: true, querySelector: () => video
  }
  let probeCalls = 0
  const shaka = {
    version: 'mock-shaka',
    Player: {
      isBrowserSupported: () => true,
      probeSupport: async () => {
        probeCalls++
        return {
          media: { 'video/webm; codecs="vp9"': true, 'video/mp4': false },
          drm: { 'com.widevine.alpha': true }
        }
      }
    }
  }
  const state = {
    currentTime: 5, duration: 100, paused: false, ended: false,
    seeking: false, readyState: 4, volume: 0.8, muted: false,
    playbackRate: 1, loop: false, videoWidth: 1280, videoHeight: 720,
    buffered: [{ start: 0, end: 50 }],
    seekRange: { start: 0, end: 100 },
    isLive: false, isDynamic: true, isBuffering: false,
    manifestType: 'sabr', error: null
  }
  const player = {
    getState: () => ({ ...state }),
    getVariantTracks: () => [{ id: 1, active: true, height: 720, bandwidth: 1000 }],
    getAudioTracks: () => [{ id: 7, active: true, language: 'en' }],
    getTextTracks: () => [],
    getStats: () => ({
      width: 1280, height: 720, streamBandwidth: 1000,
      estimatedBandwidth: 5000000, decodedFrames: 120, droppedFrames: 0,
      playTime: 5, bufferingTime: 0.1, loadLatency: 0.2,
      switchHistory: [{ secret: 'must-not-ride' }]
    })
  }
  const gate = options => browserGate({
    player, shaka, video, window: win, navigator: nav, document: doc, ...options
  })
  const byId = report => Object.fromEntries(report.checks.map(check => [check.id, check]))

  // Advancing position over the sample window: strongest verdict the
  // gate may give, still not a pass, probeSupport untouched by default.
  setTimeout(() => { state.currentTime = 5.04; video.currentTime = 5.04 }, 10)
  const live = await gate({ sampleMs: 40 })
  assert.equal(live.passed, false)
  // Stub stand-ins manufacture every signal, so the report names
  // them and withholds the plain live verdict: this JSON must not
  // read as a real-phone run. The runbook call passes no overrides.
  assert.deepEqual(live.overridesUsed,
    ['player', 'shaka', 'video', 'window', 'navigator', 'document'])
  assert.equal(live.verdict,
    'live-playback-observed-with-overrides-manual-pending')
  assert.equal(byId(live)['player-live'].status, 'pass')
  assert.equal(byId(live)['player-live'].detail.classification, 'playing-observed')
  assert.equal(byId(live)['player-live'].detail.sample.advancing, true)
  assert.equal(
    byId(live)['player-live'].detail.sample.element.rendered.ok, true)
  assert.equal(byId(live)['player-live'].detail.bufferedAheadSec, 44.96)
  assert.equal(byId(live)['viewport'].status, 'pass')
  assert.equal(byId(live)['viewport'].detail.phoneViewport, true)
  assert.equal(byId(live)['player-live'].detail.tracks.variant.active.height, 720)
  assert.equal(byId(live)['player-live'].detail.stats.decodedFrames, 120)
  assert.ok(!JSON.stringify(live).includes('must-not-ride'))
  assert.equal(byId(live)['shaka'].status, 'pass')
  // Skipped opt-in probe: not-run, never a manual item owed, so
  // manualPending is exactly the two surface lists combined.
  assert.equal(byId(live)['shaka-probe-support'].status, 'not-run')
  assert.ok(!live.manualPending.includes('shaka-probe-support'))
  assert.deepEqual(
    [...live.surfaces.plainWebPhone.manualPending,
     ...live.surfaces.shellOrHostHook.manualPending].sort(),
    [...live.manualPending].sort())
  assert.equal(probeCalls, 0)
  assert.equal(byId(live)['media-source'].detail.codecProbes['video/webm; codecs="vp9"'], true)
  assert.equal(byId(live)['viewport'].detail.maxTouchPoints, 5)
  assert.deepEqual(JSON.parse(JSON.stringify(live)), live)
  // No host hook on this stub (the plain-web phone shape): the SABR
  // item still sits on the shell surface, not failed on the phone,
  // and the strongest verdict still leaves passed false.
  assert.equal(byId(live)['host-sabr-hook'].status, 'warn')
  assert.deepEqual(live.surfaces.shellOrHostHook.manualPending,
    ['manual:real-sabr-video'])
  assert.ok(!live.surfaces.plainWebPhone.manualPending
    .includes('manual:real-sabr-video'))

  // The report names the page that produced it (origin + path
  // only), so dist-app evidence cannot be confused with a harness
  // run and no query/hash value rides along.
  assert.deepEqual(live.page, {
    origin: 'http://127.0.0.1:8765',
    path: '/rust/crates/opentubex-web/dist/'
  })
  assert.ok(!JSON.stringify(live).includes('must-not-ride'))

  // A single snapshot (sampleMs 0) of a playing player is not
  // observed playback: no live verdict without a measured advance.
  const snapshot = await gate()
  assert.equal(byId(snapshot)['player-live'].status, 'warn')
  assert.equal(byId(snapshot)['player-live'].detail.classification,
    'playing-snapshot-not-sampled')
  assert.equal(snapshot.verdict, 'ready-for-manual-check')
  assert.equal(snapshot.passed, false)

  // Pinch zoomed out is not the layout a phone user gets either.
  win.visualViewport = { width: 780, scale: 0.5 }
  const zoomedOut = await gate()
  assert.equal(byId(zoomedOut)['viewport'].status, 'warn')
  delete win.visualViewport

  // Opt-in probe: summarized true-keys only.
  const probed = await gate({ probeSupport: true })
  assert.equal(probeCalls, 1)
  assert.deepEqual(byId(probed)['shaka-probe-support'].detail.media,
    ['video/webm; codecs="vp9"'])
  assert.deepEqual(byId(probed)['shaka-probe-support'].detail.drm,
    ['com.widevine.alpha'])

  // Frozen frame: paused === false but the position does not move.
  const frozen = await gate({ sampleMs: 20 })
  assert.equal(byId(frozen)['player-live'].status, 'warn')
  assert.equal(byId(frozen)['player-live'].detail.classification, 'not-advancing')
  assert.equal(frozen.verdict, 'ready-for-manual-check')
  assert.equal(frozen.passed, false)

  // A one-frame creep over the window is not advancing, and a jump
  // far past it is a seek, not observed playback.
  setTimeout(() => { state.currentTime += 0.001 }, 10)
  const creep = await gate({ sampleMs: 40 })
  assert.equal(byId(creep)['player-live'].detail.sample.advancing, false)
  assert.equal(byId(creep)['player-live'].detail.classification, 'not-advancing')
  setTimeout(() => { state.currentTime += 5 }, 10)
  const jumped = await gate({ sampleMs: 40 })
  assert.equal(byId(jumped)['player-live'].detail.sample.advancing, false)
  assert.equal(byId(jumped)['player-live'].detail.classification, 'position-jumped')
  assert.equal(jumped.verdict, 'ready-for-manual-check')

  // Advancing playback on a desktop window cannot earn the phone
  // verdict; landscape phone size can, sideways overflow cannot.
  win.innerWidth = 1920
  win.innerHeight = 1080
  video.currentTime = state.currentTime
  setTimeout(() => { state.currentTime += 0.04; video.currentTime += 0.04 }, 10)
  const desktop = await gate({ sampleMs: 40 })
  assert.equal(byId(desktop)['viewport'].status, 'warn')
  assert.equal(byId(desktop)['viewport'].detail.phoneViewport, false)
  assert.equal(byId(desktop)['player-live'].status, 'pass')
  assert.equal(desktop.verdict, 'ready-for-manual-check')
  win.innerWidth = 844
  win.innerHeight = 390
  const landscape = await gate()
  assert.equal(byId(landscape)['viewport'].status, 'pass')
  doc.documentElement = { scrollWidth: 999 }
  const overflow = await gate()
  assert.equal(byId(overflow)['viewport'].status, 'warn')
  assert.equal(byId(overflow)['viewport'].detail.horizontalOverflow, true)
  delete doc.documentElement
  // A sliver window is no phone, and a touchscreen laptop's fine
  // primary pointer is not a phone pointer either.
  win.innerWidth = 200
  win.innerHeight = 300
  const sliver = await gate()
  assert.equal(byId(sliver)['viewport'].status, 'warn')
  assert.equal(byId(sliver)['viewport'].detail.phoneViewport, false)
  win.innerWidth = 390
  win.innerHeight = 844
  win.matchMedia = () => ({ matches: false })
  const finePointer = await gate()
  assert.equal(byId(finePointer)['viewport'].status, 'warn')
  assert.equal(byId(finePointer)['viewport'].detail.coarsePointer, false)
  win.matchMedia = query => ({ matches: query === '(pointer: coarse)' })
  // A phone-sized window on a big screen is still no phone: a
  // tablet split-screen (or a touchscreen laptop in tablet mode,
  // where the primary pointer really is coarse) fits every window
  // test, so advancing playback there earns no live verdict.
  win.screen = { width: 1280, height: 800 }
  video.currentTime = state.currentTime
  setTimeout(() => { state.currentTime += 0.04; video.currentTime += 0.04 }, 10)
  const bigScreen = await gate({ sampleMs: 40 })
  assert.equal(byId(bigScreen)['viewport'].status, 'warn')
  assert.equal(byId(bigScreen)['viewport'].detail.phoneViewport, true)
  assert.equal(byId(bigScreen)['viewport'].detail.phoneScreen, false)
  assert.equal(byId(bigScreen)['player-live'].status, 'pass')
  assert.equal(bigScreen.verdict, 'ready-for-manual-check')
  assert.equal(bigScreen.passed, false)
  win.screen = { width: 390, height: 844 }
  // Display scaling shrinks that laptop screen into phone range
  // in CSS pixels (1920x1080 at 250% reports 432x768) while its
  // tablet-mode pointer stays coarse: every size test passes, so
  // a client reporting itself desktop (userAgentData.mobile
  // false, or a desktop user agent alone) must still earn no
  // viewport pass and no live verdict.
  win.screen = { width: 432, height: 768 }
  nav.userAgent = 'Mozilla/5.0 (Windows NT 10.0; Win64; x64) ' +
    'AppleWebKit/537.36 Chrome/140.0 Safari/537.36'
  nav.userAgentData = { mobile: false, platform: 'Windows' }
  video.currentTime = state.currentTime
  setTimeout(() => { state.currentTime += 0.04; video.currentTime += 0.04 }, 10)
  const scaledLaptop = await gate({ sampleMs: 40 })
  assert.equal(byId(scaledLaptop)['viewport'].status, 'warn')
  assert.equal(byId(scaledLaptop)['viewport'].detail.phoneViewport, true)
  assert.equal(byId(scaledLaptop)['viewport'].detail.phoneScreen, true)
  assert.equal(byId(scaledLaptop)['viewport'].detail.desktopClient, true)
  assert.equal(byId(scaledLaptop)['viewport'].detail.userAgentMobile, false)
  assert.equal(byId(scaledLaptop)['player-live'].status, 'pass')
  assert.equal(scaledLaptop.verdict, 'ready-for-manual-check')
  assert.equal(scaledLaptop.passed, false)
  // Each desktop report blocks on its own; absence (Safari has no
  // userAgentData) stays neutral and the phone shape passes again.
  nav.userAgent = 'MockPhone'
  const mobileFalse = await gate()
  assert.equal(byId(mobileFalse)['viewport'].status, 'warn')
  assert.equal(byId(mobileFalse)['viewport'].detail.desktopClient, true)
  delete nav.userAgentData
  nav.userAgent = 'Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 ' +
    'Chrome/140.0 Safari/537.36'
  const desktopUa = await gate()
  assert.equal(byId(desktopUa)['viewport'].status, 'warn')
  assert.equal(byId(desktopUa)['viewport'].detail.desktopClient, true)
  assert.equal(byId(desktopUa)['viewport'].detail.userAgentMobile, null)
  nav.userAgent = 'MockPhone'
  win.screen = { width: 390, height: 844 }
  const phoneAgain = await gate()
  assert.equal(byId(phoneAgain)['viewport'].status, 'pass')
  assert.equal(byId(phoneAgain)['viewport'].detail.desktopClient, false)

  // Advancing without a video frame (audio-only or frameless) and
  // advancing in a hidden page earn no live verdict.
  state.videoWidth = 0
  video.currentTime = state.currentTime
  setTimeout(() => { state.currentTime += 0.04; video.currentTime += 0.04 }, 10)
  const frameless = await gate({ sampleMs: 40 })
  assert.equal(byId(frameless)['player-live'].status, 'warn')
  assert.equal(byId(frameless)['player-live'].detail.classification,
    'advancing-without-video-frame')
  assert.equal(frameless.verdict, 'ready-for-manual-check')
  assert.equal(frameless.passed, false)
  state.videoWidth = 1280
  doc.visibilityState = 'hidden'
  video.currentTime = state.currentTime
  setTimeout(() => { state.currentTime += 0.04; video.currentTime += 0.04 }, 10)
  const hidden = await gate({ sampleMs: 40 })
  assert.equal(byId(hidden)['player-live'].status, 'warn')
  assert.equal(byId(hidden)['player-live'].detail.classification,
    'page-hidden-during-sample')
  assert.equal(hidden.verdict, 'ready-for-manual-check')
  assert.equal(hidden.passed, false)
  // Hidden for the sample window but visible again at the final
  // moment is the same unobserved playback: visibility judged
  // only at verdict time let it earn the live verdict.
  video.currentTime = state.currentTime
  setTimeout(() => {
    state.currentTime += 0.04
    video.currentTime += 0.04
    doc.visibilityState = 'visible'
  }, 10)
  const hiddenThenVisible = await gate({ sampleMs: 40 })
  assert.equal(byId(hiddenThenVisible)['player-live'].status, 'warn')
  assert.equal(byId(hiddenThenVisible)['player-live'].detail.classification,
    'page-hidden-during-sample')
  assert.equal(
    byId(hiddenThenVisible)['player-live'].detail.sample.visibleAtSampleEnds,
    false)
  assert.equal(hiddenThenVisible.verdict, 'ready-for-manual-check')
  assert.equal(hiddenThenVisible.passed, false)

  // A seek in progress moves currentTime to its target without
  // playing through the sample window: a playback-shaped delta
  // while seeking is the jump, not observed playback.
  state.seeking = true
  video.seeking = true
  video.currentTime = state.currentTime
  setTimeout(() => { state.currentTime += 0.04; video.currentTime += 0.04 }, 10)
  const seeking = await gate({ sampleMs: 40 })
  assert.equal(byId(seeking)['player-live'].status, 'warn')
  assert.equal(byId(seeking)['player-live'].detail.classification,
    'seeking-not-playback')
  assert.equal(byId(seeking)['player-live'].detail.sample.seeking, true)
  assert.equal(seeking.verdict, 'ready-for-manual-check')
  assert.equal(seeking.passed, false)
  state.seeking = false
  video.seeking = false

  // A stub attached through attachPlayer is still a stand-in: the
  // runbook call passes no player option, so without provenance
  // this manufactured the plain live verdict with overridesUsed
  // empty. It must be named, and the verdict capped.
  attachPlayer(player)
  try {
    video.currentTime = state.currentTime
    setTimeout(() => { state.currentTime += 0.04; video.currentTime += 0.04 }, 10)
    const attachedStub = await browserGate({
      shaka, video, window: win, navigator: nav, document: doc,
      sampleMs: 40
    })
    assert.deepEqual(attachedStub.overridesUsed,
      ['player', 'shaka', 'video', 'window', 'navigator', 'document'])
    assert.equal(attachedStub.verdict,
      'live-playback-observed-with-overrides-manual-pending')
    assert.equal(attachedStub.passed, false)
  } finally {
    attachPlayer(null)
  }

  // Player state advancing beside a page <video> that does not
  // advance with it (detached fake element, paused page video)
  // observes no playback on this page.
  video.currentTime = state.currentTime
  setTimeout(() => { state.currentTime += 0.04 }, 10)
  const detached = await gate({ sampleMs: 40 })
  assert.equal(byId(detached)['player-live'].status, 'warn')
  assert.equal(byId(detached)['player-live'].detail.classification,
    'player-state-not-on-video-element')
  assert.equal(byId(detached)['player-live'].detail.sample.element.agrees,
    false)
  assert.equal(detached.verdict, 'ready-for-manual-check')
  assert.equal(detached.passed, false)

  // Advancing on an element nobody can see is not observed
  // playback either: display:none, a 1px box, and a box scrolled
  // wholly offscreen all keep advancing with a real frame, so
  // each withholds the live verdict as not-rendered.
  const renderedRect = video.getBoundingClientRect
  const visibleStyle = win.getComputedStyle
  for (const hide of [
    () => {
      win.getComputedStyle = () => ({
        display: 'none', visibility: 'visible', opacity: '1'
      })
    },
    () => {
      video.getBoundingClientRect = () => ({
        width: 1, height: 1, top: 0, left: 0, right: 1, bottom: 1
      })
    },
    () => {
      video.getBoundingClientRect = () => ({
        width: 390, height: 219, top: 900, left: 0, right: 390,
        bottom: 1119
      })
    }
  ]) {
    hide()
    video.currentTime = state.currentTime
    setTimeout(() => { state.currentTime += 0.04; video.currentTime += 0.04 }, 10)
    const notRendered = await gate({ sampleMs: 40 })
    assert.equal(byId(notRendered)['player-live'].status, 'warn')
    assert.equal(byId(notRendered)['player-live'].detail.classification,
      'video-element-not-rendered')
    assert.equal(
      byId(notRendered)['player-live'].detail.sample.element.rendered.ok,
      false)
    assert.equal(notRendered.verdict, 'ready-for-manual-check')
    assert.equal(notRendered.passed, false)
    video.getBoundingClientRect = renderedRect
    win.getComputedStyle = visibleStyle
  }

  // Paused after load, then a media error: warn, then blocked.
  state.paused = true
  const paused = await gate()
  assert.equal(byId(paused)['player-live'].detail.classification, 'loaded-not-playing')
  state.error = { severity: null, category: null, code: 4, message: 'src not supported' }
  const errored = await gate()
  assert.equal(byId(errored)['player-live'].status, 'fail')
  assert.equal(errored.verdict, 'blocked')
  assert.equal(errored.passed, false)
})

// External/Twitch gate verdict tiers: an anonymous live fetch,
// render measurements, a mount, and an advancing position each
// prove only their own tier. Render/playback stays manual-pending
// and passed stays false in every tier, including the strongest.
test('externalGateVerdict: fetch/render/mount/playback tiers never pass', async () => {
  const cases = [
    [{}, 'none', 'not-run',
      'external-not-run-render-manual-pending'],
    // Anonymous live fetch proven: that tier only.
    [{ platform: 'twitch',
       fetch: { anonymous: true, live: true, status: 200 } },
     'anonymous-live-fetch-observed', 'proven',
     'external-anonymous-live-fetch-observed-render-manual-pending'],
    [{ fetch: { anonymous: true, live: true, ok: true,
                credentials: 'omit' } },
     'anonymous-live-fetch-observed', 'proven',
     'external-anonymous-live-fetch-observed-render-manual-pending'],
    // Authenticated, credentialed, VOD, failed, or bare claims are
    // not an anonymous live fetch, however they are labeled.
    [{ platform: 'twitch',
       fetch: { anonymous: false, live: true, status: 200 } },
     'none', 'not-proven',
     'external-fetch-not-anonymous-live-render-manual-pending'],
    [{ fetch: { anonymous: true, live: true, status: 200,
                credentials: 'include' } },
     'none', 'not-proven',
     'external-fetch-not-anonymous-live-render-manual-pending'],
    [{ fetch: { anonymous: true, live: false, status: 200 } },
     'none', 'not-proven',
     'external-fetch-not-anonymous-live-render-manual-pending'],
    [{ fetch: { anonymous: true, live: true, status: 403, ok: true } },
     'none', 'not-proven',
     'external-fetch-failed-render-manual-pending'],
    [{ fetch: { anonymous: true, live: true } },
     'none', 'not-proven',
     'external-fetch-not-anonymous-live-render-manual-pending'],
    // A mount (embed included) proves neither fetch nor playback.
    [{ mount: { kind: 'embed', mimeType: null } },
     'mounted-or-loaded-only', 'not-run',
     'external-mounted-only-render-manual-pending'],
    // Advancing playback is the strongest tier and still not a
    // pass; it also does not prove the fetch was anonymous.
    [{ platform: 'twitch',
       mount: { kind: 'direct', mimeType: 'application/x-mpegurl' },
       playback: { advancing: true, isLive: true, readyState: 4 } },
     'playback-advancing-observed', 'not-run',
     'external-playback-advancing-observed-render-manual-pending'],
    // Frozen, errored, or not-ready playback earns no tier.
    [{ mount: { kind: 'direct', mimeType: 'application/x-mpegurl' },
       playback: { advancing: false, isLive: true, readyState: 4 } },
     'mounted-or-loaded-only', 'not-run',
     'external-mounted-only-render-manual-pending'],
    [{ playback: { advancing: true, readyState: 4, error: true } },
     'none', 'not-run', 'external-not-run-render-manual-pending'],
    [{ playback: { advancing: true, readyState: 2 } },
     'none', 'not-run', 'external-not-run-render-manual-pending']
  ]
  for (const [evidence, tier, fetchState, verdict] of cases) {
    const result = externalGateVerdict(evidence)
    assert.equal(result.passed, false, verdict)
    assert.equal(result.status, 'manual-pending', verdict)
    assert.equal(result.evidenceTier, tier, verdict)
    assert.equal(result.anonymousLiveFetch, fetchState, verdict)
    assert.equal(result.verdict, verdict)
    assert.equal(result.renderPlayback, 'manual-pending', verdict)
    assert.equal(result.countsAsRenderPlayback, false, verdict)
    assert.deepEqual(result.manualPending, ['external-route'], verdict)
    // Tiers stay separate even when the summary label picks one:
    // render is manual-pending in every case above (none of them
    // supplies render evidence), whatever the other tiers say.
    assert.deepEqual(Object.keys(result.tiers),
      ['fetch', 'render', 'mount', 'playback'], verdict)
    assert.equal(result.tiers.render.status, 'manual-pending', verdict)
    assert.equal(result.tiers.render.reported, 'not-run', verdict)
    assert.equal(result.tiers.playback.advancing,
      result.playbackAdvancing, verdict)
  }
  // Contradictory tiers all stay visible at once: advancing
  // playback does not hide a failed fetch or an errored mount,
  // and a complete caller-reported render report neither mounts
  // nor plays nor passes anything.
  const mixed = externalGateVerdict({
    passed: true,
    fetch: { anonymous: true, live: true, status: 403 },
    render: { visible: true, width: 390, height: 219,
              horizontalOverflow: false, passed: true,
              url: 'https://example.invalid/shot?sig=secret' },
    mount: { kind: 'direct', mimeType: 'application/x-mpegurl',
             error: { code: 1001 } },
    playback: { advancing: true, isLive: true, readyState: 4 }
  })
  assert.equal(mixed.passed, false)
  assert.equal(mixed.tiers.fetch.status, 'failed')
  assert.deepEqual(mixed.tiers.render, {
    status: 'manual-pending', reported: 'complete',
    evidence: 'caller-reported', visible: true, width: 390,
    height: 219, horizontalOverflow: false,
    countsAsRenderPlayback: false
  })
  assert.equal(mixed.tiers.mount.status, 'failed')
  assert.equal(mixed.tiers.playback.status, 'advancing-observed')
  assert.ok(!JSON.stringify(mixed).includes('secret'))
  // Render alone, however complete, is no mount/playback tier;
  // hidden, unsized, or overflowing render reports are incomplete.
  const renderOnly = externalGateVerdict({
    render: { visible: true, width: 390, height: 219,
              horizontalOverflow: false }
  })
  assert.equal(renderOnly.passed, false)
  assert.equal(renderOnly.evidenceTier, 'none')
  assert.equal(renderOnly.tiers.mount.status, 'not-run')
  assert.equal(renderOnly.tiers.playback.status, 'not-run')
  for (const render of [
    { visible: false, width: 390, height: 219, horizontalOverflow: false },
    { visible: true, width: 0, height: 219, horizontalOverflow: false },
    { visible: true, width: 390, height: 219, horizontalOverflow: true },
    { visible: true, width: 390, height: 219 }
  ]) {
    const result = externalGateVerdict({ render })
    assert.equal(result.tiers.render.reported, 'incomplete')
    assert.equal(result.tiers.render.status, 'manual-pending')
    assert.equal(result.passed, false)
  }
  // A bare or kind-less mount value is not a mounted player.
  for (const mount of [true, {}, { mimeType: 'video/mp4' }]) {
    const result = externalGateVerdict({ mount })
    assert.equal(result.tiers.mount.status, 'not-run')
    assert.equal(result.evidenceTier, 'none')
    assert.equal(result.passed, false)
  }
  assert.equal(OpenTubeXBridge.externalGateVerdict, externalGateVerdict)
  // Raw fetch evidence is never echoed (URLs can be signed).
  const withUrl = externalGateVerdict({
    platform: 'twitch',
    fetch: { anonymous: true, live: true, status: 200,
             url: 'https://example.invalid/live.m3u8?sig=secret' }
  })
  assert.ok(!JSON.stringify(withUrl).includes('secret'))
  assert.equal(withUrl.platformEvidence, 'caller-reported')

  // Through browserGate: even advancing external playback plus a
  // proven anonymous live fetch leaves external-route manual and
  // passed false; without fetch evidence the fetch stays unproven.
  const state = {
    currentTime: 5, duration: null, paused: false, ended: false,
    readyState: 4, playbackRate: 1, buffered: [{ start: 0, end: 30 }],
    isLive: true, isBuffering: false, manifestType: 'hls', error: null,
    external: { kind: 'direct', mimeType: 'application/x-mpegurl' }
  }
  const player = { getState: () => ({ ...state }) }
  const video = fakeVideo()
  video.paused = false
  const byId = report =>
    Object.fromEntries(report.checks.map(check => [check.id, check]))
  setTimeout(() => { state.currentTime = 5.04; video.currentTime = 5.04 }, 10)
  const proven = await browserGate({
    player, video, sampleMs: 40, externalPlatform: 'twitch',
    externalFetch: { anonymous: true, live: true, status: 200 }
  })
  assert.equal(proven.passed, false)
  assert.ok(proven.manualPending.includes('external-route'))
  assert.equal(byId(proven)['external-route'].status, 'manual')
  assert.equal(byId(proven)['external-route'].detail.evidenceTier,
    'playback-advancing-observed')
  assert.equal(byId(proven)['external-route'].detail.anonymousLiveFetch,
    'proven')
  assert.equal(byId(proven)['external-route'].detail.renderPlayback,
    'manual-pending')
  assert.deepEqual(
    Object.fromEntries(Object.entries(
      byId(proven)['external-route'].detail.tiers)
      .map(([tier, detail]) => [tier, detail.status])),
    { fetch: 'proven', render: 'manual-pending',
      mount: 'mounted-or-loaded-only', playback: 'advancing-observed' })
  video.currentTime = state.currentTime
  setTimeout(() => { state.currentTime += 0.04; video.currentTime += 0.04 }, 10)
  const noFetch = await browserGate({
    player, video, sampleMs: 40, externalPlatform: 'twitch'
  })
  assert.equal(noFetch.passed, false)
  assert.equal(byId(noFetch)['external-route'].detail.anonymousLiveFetch,
    'not-run')
  assert.equal(byId(noFetch)['external-route'].detail.evidenceTier,
    'playback-advancing-observed')
  // The send() JSON path carries the same evidence and validation.
  const viaSend = await send(JSON.stringify({
    type: 'browserGate', externalPlatform: 'twitch',
    externalFetch: { anonymous: true, live: true, status: 200 }
  }))
  assert.equal(viaSend.passed, false)
  assert.equal(byId(viaSend)['external-route'].detail.anonymousLiveFetch,
    'proven')
  await rejectsWithCode(
    browserGate({ externalFetch: 'yes' }), 'bridge/invalid-argument')
  await rejectsWithCode(
    browserGate({ externalPlatform: '' }), 'bridge/invalid-argument')
})

// External media against the mock Shaka only: loadExternal classifies
// direct media and DASH/HLS manifests onto the same player.load the
// YouTube path uses, rejects embed/page/unsupported input with
// player/external-unsupported before any teardown, and cleans the
// SABR registration and its own state up on the next load, unload
// and destroy. No real external stream is fetched or decoded here.
test('loadExternal: direct media, HLS/DASH, mimeType and kind hints', async () => {
  await withMockPlayer({}, async ({ player, video, calls }) => {
    attachPlayer(player)
    try {
      // Extension inference, query string and all.
      assert.deepEqual(
        await player.loadExternal('https://cdn.example.invalid/movie.mp4?sig=x'),
        { kind: 'direct', mimeType: 'video/mp4' })
      assert.deepEqual(calls.load.at(-1),
        ['https://cdn.example.invalid/movie.mp4?sig=x', null, 'video/mp4'])
      assert.deepEqual(player.getState().external,
        { kind: 'direct', mimeType: 'video/mp4' })
      assert.deepEqual(
        await player.loadExternal('https://cdn.example.invalid/live.m3u8', 'hls'),
        { kind: 'direct', mimeType: 'application/x-mpegurl' })
      assert.deepEqual(
        await player.loadExternal('https://cdn.example.invalid/manifest.mpd',
          { startTime: 12 }),
        { kind: 'direct', mimeType: 'application/dash+xml' })
      assert.deepEqual(calls.load.at(-1),
        ['https://cdn.example.invalid/manifest.mpd', 12, 'application/dash+xml'])
      // No extension: the source's mimeType (legacyFormats shape)
      // and a kind hint each carry the classification, codecs kept.
      assert.deepEqual(
        await player.loadExternal('https://cdn.example.invalid/videoplayback?id=1',
          { kind: 'direct', mimeType: 'video/webm; codecs="vp9"' }),
        { kind: 'direct', mimeType: 'video/webm; codecs="vp9"' })
      assert.deepEqual(
        await player.loadExternal('https://cdn.example.invalid/hls/playlist',
          { kind: 'hls' }),
        { kind: 'direct', mimeType: 'application/x-mpegurl' })
      // Manifest mimeType parameters are dropped to the base type
      // Shaka registers its parsers under; data:/blob: need theirs.
      assert.deepEqual(
        await player.loadExternal('data:application/dash+xml,%3CMPD%2F%3E'),
        { kind: 'direct', mimeType: 'application/dash+xml' })
      assert.deepEqual(
        await player.loadExternal('blob:https://example.invalid/1234',
          { mimeType: 'audio/mpeg' }),
        { kind: 'direct', mimeType: 'audio/mpeg' })
      // The Rust command shape, autoplay included.
      assert.deepEqual(
        await send(JSON.stringify({
          type: 'loadExternal', videoId: 'ext1',
          url: 'https://cdn.example.invalid/track.mp3', embed: false,
          mimeType: null, startTime: 3, autoplay: true
        })),
        { kind: 'direct', mimeType: 'audio/mpeg' })
      assert.deepEqual(calls.load.at(-1),
        ['https://cdn.example.invalid/track.mp3', 3, 'audio/mpeg'])
      assert.equal(video.paused, false)
      await rejectsWithCode(send('{"type":"loadExternal"}'),
        'bridge/invalid-argument')
      await rejectsWithCode(
        send('{"type":"loadExternal","url":"https://x.invalid/a.mp4","embed":"yes"}'),
        'bridge/invalid-argument')
      await player.destroy()
    } finally {
      attachPlayer(null)
    }
  })
})

test('loadExternal: embed and unsupported input reject coded, stream untouched', async () => {
  const cleanups = []
  await withMockPlayer({}, async ({ player, calls }) => {
    const manifest = {
      scheme: 'sabr0', duration: 60,
      formats: [{ itag: 248, mimeType: 'video/webm', bitrate: 2500000 }],
      captions: []
    }
    await player.loadSabr(manifest, {
      sabrData: { scheme: 'sabr0', url: 'https://example.invalid/sabr' }
    })
    const loadsBefore = calls.load.length
    // Embed, by kind and by the embed flag Rust sends.
    await rejectsWithCode(
      player.loadExternal('https://player.example.invalid/embed/1', 'embed'),
      'player/external-unsupported')
    await rejectsWithCode(
      player.loadExternal('https://player.example.invalid/embed/1', { embed: true }),
      'player/external-unsupported')
    // A page URL with nothing to classify it by, a non-media MIME
    // type, and a scheme the host must resolve first.
    await rejectsWithCode(
      player.loadExternal('https://www.twitch.tv/somechannel'),
      'player/external-unsupported')
    await rejectsWithCode(
      player.loadExternal('https://example.invalid/watch',
        { mimeType: 'text/html' }),
      'player/external-unsupported')
    await rejectsWithCode(
      player.loadExternal('rtmp://example.invalid/live/stream'),
      'player/external-unsupported')
    await rejectsWithCode(
      player.loadExternal('blob:https://example.invalid/1234'),
      'player/external-unsupported')
    // Malformed input is invalid-argument, not unsupported.
    await rejectsWithCode(player.loadExternal(''), 'player/invalid-argument')
    await rejectsWithCode(
      player.loadExternal('https://cdn.example.invalid/a.mp4', 'weird'),
      'player/invalid-argument')
    await rejectsWithCode(
      player.loadExternal('https://cdn.example.invalid/a.mp4', { startTime: -1 }),
      'player/invalid-argument')
    // Nothing was torn down or loaded over the SABR stream.
    assert.deepEqual(cleanups, [])
    assert.equal(calls.load.length, loadsBefore)
    assert.equal(player.getState().external, null)
    await player.destroy()
    assert.deepEqual(cleanups, ['sabr0'])
  }, {
    sabrSetup: data => ({ cleanup: () => cleanups.push(data.scheme) })
  })
})

test('loadExternal: cleanup on next load, unload, destroy; failed load clears', async () => {
  const cleanups = []
  await withMockPlayer({}, async ({ player }) => {
    const manifest = {
      scheme: 'sabr0', duration: 60,
      formats: [{ itag: 248, mimeType: 'video/webm', bitrate: 2500000 }],
      captions: []
    }
    const sabrData = { scheme: 'sabr0', url: 'https://example.invalid/sabr' }
    // A supported external load tears the SABR scheme down first.
    await player.loadSabr(manifest, { sabrData })
    await player.loadExternal('https://cdn.example.invalid/a.webm')
    assert.deepEqual(cleanups, ['sabr0'])
    assert.deepEqual(player.getState().external,
      { kind: 'direct', mimeType: 'video/webm' })
    // A plain load and an unload each clear the external record.
    await player.load('https://example.invalid/m.mpd')
    assert.equal(player.getState().external, null)
    await player.loadExternal('https://cdn.example.invalid/a.webm')
    await player.unload()
    assert.equal(player.getState().external, null)
    // Destroy clears it too, and loadExternal after destroy is coded.
    await player.loadExternal('https://cdn.example.invalid/a.webm')
    await player.destroy()
    assert.equal(player.getState().external, null)
    await rejectsWithCode(
      player.loadExternal('https://cdn.example.invalid/a.webm'),
      'player/destroyed')
  }, {
    sabrSetup: data => ({ cleanup: () => cleanups.push(data.scheme) })
  })

  // A Shaka load failure is operation-failed and leaves no
  // external source recorded.
  await withMockPlayer({ loadError: new Error('HTTP 403') }, async ({ player }) => {
    await rejectsWithCode(
      player.loadExternal('https://cdn.example.invalid/a.mp4'),
      'player/operation-failed')
    assert.equal(player.getState().external, null)
    await player.destroy()
  })
})

// External route host mount against the mock Shaka + a fake DOM:
// mountExternalMedia puts a <video> (direct) or <iframe> (embed) in
// the container, attaches the player so send() drives it, emits
// external:mounted only after the load resolves (embed: loaded
// false until the iframe load event, never a playback claim), and
// unmount destroys/detaches/removes exactly once. A bad request
// leaves the current mount untouched; a failed load leaves no dead
// element behind. No real external stream is fetched here.
function fakeContainer() {
  const container = {
    children: [],
    replaceChildren(...children) { container.children = children },
    ownerDocument: null
  }
  const document = {
    createElement(tag) {
      if (tag === 'video') {
        const video = fakeVideo()
        video.tagName = 'VIDEO'
        video.remove = () => {
          container.children = container.children.filter(child => child !== video)
        }
        return video
      }
      const element = new EventTarget()
      element.tagName = tag.toUpperCase()
      element.remove = () => {
        container.children = container.children.filter(child => child !== element)
      }
      return element
    }
  }
  container.ownerDocument = document
  return { container, document }
}

test('mountExternalMedia: direct mount, send() drives it, unmount cleans up', async () => {
  const { shaka, calls } = mockShaka()
  const { container } = fakeContainer()
  const events = []
  globalThis.shaka = shaka
  try {
    assert.equal(getExternalMount(), null)
    assert.equal(await unmountExternalMedia(), false)
    const mounted = await mountExternalMedia({
      container, shakaUrl: SHAKA_URL,
      url: 'https://cdn.example.invalid/movie.mp4?sig=x', autoplay: true,
      onEvent: (type, detail) => events.push([type, detail])
    })
    assert.deepEqual(mounted,
      { kind: 'direct', mimeType: 'video/mp4', autoplayBlocked: false })
    assert.deepEqual(getExternalMount(), { kind: 'direct', mimeType: 'video/mp4' })
    assert.equal(container.children.length, 1)
    assert.equal(container.children[0].tagName, 'VIDEO')
    assert.equal(container.children[0].controls, true)
    assert.equal(container.children[0].paused, false)
    // Mounted only after the load, and no signed URL in the event.
    assert.deepEqual(events.at(-1), ['external:mounted',
      { kind: 'direct', mimeType: 'video/mp4', autoplayBlocked: false }])
    // The attached player is the one send() routes to.
    await send('{"type":"pause"}')
    assert.equal(container.children[0].paused, true)
    // A bad replacement request leaves this mount playing.
    await rejectsWithCode(mountExternalMedia({
      container, shakaUrl: SHAKA_URL, url: 'https://www.twitch.tv/somechannel'
    }), 'player/external-unsupported')
    assert.deepEqual(getExternalMount(), { kind: 'direct', mimeType: 'video/mp4' })
    assert.equal(container.children.length, 1)
    // Unmount: destroy once, detach, element gone, event once.
    assert.equal(await unmountExternalMedia(), true)
    assert.equal(await unmountExternalMedia(), false)
    assert.equal(calls.destroyCount, 1)
    assert.equal(container.children.length, 0)
    assert.equal(getExternalMount(), null)
    assert.deepEqual(events.filter(([type]) => type === 'external:unmounted'),
      [['external:unmounted', { kind: 'direct', mimeType: 'video/mp4' }]])
    await rejectsWithCode(send('{"type":"play"}'), 'bridge/no-player')
  } finally {
    await unmountExternalMedia()
    attachPlayer(null)
    delete globalThis.shaka
  }
})

test('mountExternalMedia: embed iframes honestly, replace and send() mount', async () => {
  const { shaka, calls } = mockShaka()
  const { container, document } = fakeContainer()
  const events = []
  globalThis.shaka = shaka
  globalThis.document = { getElementById: id =>
    id === 'external-media-bridge' ? container : null }
  try {
    const mounted = await mountExternalMedia({
      container, url: 'https://player.example.invalid/embed/1',
      embed: true, title: 'External player',
      onEvent: (type, detail) => events.push([type, detail])
    })
    assert.deepEqual(mounted, { kind: 'embed', mimeType: null, autoplayBlocked: false })
    const iframe = container.children[0]
    assert.equal(iframe.tagName, 'IFRAME')
    assert.equal(iframe.src, 'https://player.example.invalid/embed/1')
    assert.equal(iframe.title, 'External player')
    assert.equal(iframe.allowFullscreen, true)
    // Mounted is not loaded, and loaded is not playing.
    assert.deepEqual(events.at(-1), ['external:mounted',
      { kind: 'embed', mimeType: null, loaded: false }])
    iframe.dispatchEvent(new Event('load'))
    assert.deepEqual(events.at(-1), ['external:embed-loaded',
      { kind: 'embed', mimeType: null }])
    // No player attaches for an embed: send() says so, unmount works.
    await rejectsWithCode(send('{"type":"play"}'), 'bridge/no-player')
    assert.equal(await send('{"type":"unmountExternal"}'), true)
    assert.equal(container.children.length, 0)
    iframe.dispatchEvent(new Event('load'))
    assert.equal(events.filter(([type]) => type === 'external:embed-loaded').length, 1)
    // Non-http(s) embed is unsupported, container untouched.
    await rejectsWithCode(mountExternalMedia({
      container, url: 'javascript:alert(1)', embed: true
    }), 'player/external-unsupported')
    assert.equal(container.children.length, 0)
    // The Rust JSON path: mountExternal into #external-media-bridge,
    // then a direct remount replaces the embed (and vice versa).
    globalThis.OpenTubeXShakaUrl = SHAKA_URL
    assert.deepEqual(await send(JSON.stringify({
      type: 'mountExternal', url: 'https://cdn.example.invalid/live.m3u8',
      autoplay: true
    })), { kind: 'direct', mimeType: 'application/x-mpegurl', autoplayBlocked: false })
    // A JSON command may not name remote/inline code to import.
    for (const shakaUrl of ['https://evil.example/x.js',
      'data:text/javascript,export default 1', '//evil.example/x.js']) {
      await rejectsWithCode(send(JSON.stringify({
        type: 'mountExternal', url: 'https://cdn.example.invalid/live.m3u8',
        shakaUrl
      })), 'bridge/invalid-argument')
    }
    delete globalThis.OpenTubeXShakaUrl
    assert.equal(container.children[0].tagName, 'VIDEO')
    await mountExternalMedia({
      container, url: 'https://player.example.invalid/embed/2', kind: 'embed'
    })
    assert.equal(container.children[0].tagName, 'IFRAME')
    assert.equal(calls.destroyCount, 1)
    await rejectsWithCode(
      send('{"type":"mountExternal","url":"https://x.invalid/a.mp4","containerId":"nope"}'),
      'bridge/invalid-argument')
    assert.equal(document.createElement('video').tagName, 'VIDEO')
  } finally {
    await unmountExternalMedia()
    attachPlayer(null)
    delete globalThis.shaka
    delete globalThis.document
  }
})

test('mountExternalMedia: failed load and autoplay block are honest', async () => {
  const { container } = fakeContainer()
  const events = []
  globalThis.shaka = mockShaka({ loadError: new Error('HTTP 403') }).shaka
  try {
    await rejectsWithCode(mountExternalMedia({
      container, shakaUrl: SHAKA_URL,
      url: 'https://cdn.example.invalid/movie.mp4',
      onEvent: (type, detail) => events.push([type, detail])
    }), 'player/operation-failed')
    // No dead element, no mount, no attached player, coded event.
    assert.equal(container.children.length, 0)
    assert.equal(getExternalMount(), null)
    await rejectsWithCode(send('{"type":"play"}'), 'bridge/no-player')
    assert.equal(events.at(-1)[0], 'external:error')
    assert.equal(events.at(-1)[1].error.code, 'player/operation-failed')
    assert.equal(events.some(([type]) => type === 'external:mounted'), false)
  } finally {
    await unmountExternalMedia()
    attachPlayer(null)
    delete globalThis.shaka
  }

  // Autoplay refused: mount still succeeds, blocked is reported,
  // and the video stays paused instead of claiming playback.
  const { shaka } = mockShaka()
  globalThis.shaka = shaka
  try {
    const { container: container2, document } = fakeContainer()
    const originalCreate = document.createElement
    document.createElement = tag => {
      const element = originalCreate(tag)
      if (tag === 'video') {
        element.play = async () => { throw new Error('NotAllowedError') }
      }
      return element
    }
    const events2 = []
    const mounted = await mountExternalMedia({
      container: container2, shakaUrl: SHAKA_URL, autoplay: true,
      url: 'https://cdn.example.invalid/movie.mp4',
      onEvent: (type, detail) => events2.push([type, detail])
    })
    assert.equal(mounted.autoplayBlocked, true)
    assert.equal(container2.children[0].paused, true)
    assert.deepEqual(events2.map(([type]) => type),
      ['external:autoplay-blocked', 'external:mounted'])
    await unmountExternalMedia()
  } finally {
    await unmountExternalMedia()
    attachPlayer(null)
    delete globalThis.shaka
  }
  await withMockPlayer({}, async ({ player, calls }) => {
    assert.equal(player.getLoadMode(), 'SRC_EQUALS')
    assert.equal(player.isEnded(), false)
    assert.deepEqual(player.getBufferedInfo(), {
      total: [{ start: 0, end: 50 }], audio: [{ start: 0, end: null }],
      video: [], text: []
    })
    const state = player.getState()
    assert.equal(state.loadMode, 'SRC_EQUALS')
    assert.equal(state.isEnded, false)
    assert.deepEqual(JSON.parse(JSON.stringify(state)), state)
    assert.deepEqual(await player.addThumbnailsTrack('https://example.invalid/sb.vtt'),
      { id: 21 })
    assert.deepEqual(calls.thumbnails, ['https://example.invalid/sb.vtt', 'text/vtt'])
    await rejectsWithCode(player.addThumbnailsTrack(''), 'player/invalid-argument')
    await player.destroy()
    assert.equal(player.getState().loadMode, 'SRC_EQUALS')
  })
  assert.equal(OpenTubeXBridge.mountExternalMedia, mountExternalMedia)
  assert.equal(OpenTubeXBridge.unmountExternalMedia, unmountExternalMedia)
  assert.equal(OpenTubeXBridge.getExternalMount, getExternalMount)
})

test('mountExternalMedia: unmount during load wins, mount rejects', async () => {
  const { shaka, calls } = mockShaka()
  const { container } = fakeContainer()
  let releaseLoad
  shaka.Player.prototype.load = () =>
    new Promise(resolve => { releaseLoad = resolve })
  globalThis.shaka = shaka
  try {
    const mounting = mountExternalMedia({
      container, shakaUrl: SHAKA_URL,
      url: 'https://cdn.example.invalid/movie.mp4'
    })
    // Let createPlayer finish and the load start, then leave route.
    await new Promise(resolve => setTimeout(resolve, 10))
    assert.equal(container.children.length, 1)
    assert.equal(await unmountExternalMedia(), true)
    releaseLoad()
    await rejectsWithCode(mounting, 'player/operation-failed')
    assert.equal(container.children.length, 0)
    assert.equal(getExternalMount(), null)
    assert.equal(calls.destroyCount, 1)
    await rejectsWithCode(send('{"type":"play"}'), 'bridge/no-player')
  } finally {
    await unmountExternalMedia()
    attachPlayer(null)
    delete globalThis.shaka
  }
})

// Autoplay countdown host timer, Node mock timers only: Rust picks
// the next video and duration, the bridge ticks and reports
// tick/cancel/complete, and pause/seek/interaction take it back.
test('autoplay countdown: tick, complete, cancel paths, cleanup', async t => {
  await withMockPlayer({}, async ({ player, video, events }) => {
    t.mock.timers.enable({ apis: ['setInterval', 'Date'] })
    try {
      const autoplay = () => events.filter(([type]) => type.startsWith('autoplay:'))
      // Start: first tick immediate, then every 250 ms, seconds ceil.
      const first = player.startAutoplayCountdown({ seconds: 2, videoId: 'next-1' })
      assert.deepEqual(first, {
        videoId: 'next-1', durationMs: 2000, remainingMs: 2000,
        seconds: 2, endsAt: first.endsAt
      })
      assert.deepEqual(autoplay().at(-1), ['autoplay:tick', first])
      assert.deepEqual(player.getState().autoplayCountdown, first)
      t.mock.timers.tick(250)
      assert.equal(autoplay().at(-1)[1].remainingMs, 1750)
      assert.equal(autoplay().at(-1)[1].seconds, 2)
      t.mock.timers.tick(1750)
      assert.deepEqual(autoplay().at(-1)[0], 'autoplay:complete')
      assert.equal(autoplay().at(-1)[1].remainingMs, 0)
      assert.equal(autoplay().at(-1)[1].seconds, 0)
      assert.equal(player.getAutoplayCountdown(), null)
      const settled = autoplay().length
      t.mock.timers.tick(5000)
      assert.equal(autoplay().length, settled)

      // Each take-back path cancels exactly once, with its reason,
      // and no complete ever follows.
      const paths = [
        ['pause', () => video.dispatchEvent(new Event('pause'))],
        ['seek', () => video.dispatchEvent(new Event('seeking'))],
        ['interaction', () => video.dispatchEvent(new Event('pointerdown'))],
        ['interaction', () => video.dispatchEvent(new Event('keydown'))],
        ['play', () => video.dispatchEvent(new Event('play'))],
        ['pause', () => player.pause()],
        ['seek', () => player.seek(3)],
        ['cancelled', () => assert.equal(player.cancelAutoplayCountdown(), true)]
      ]
      for (const [reason, act] of paths) {
        player.startAutoplayCountdown({ durationMs: 1000, videoId: 'next-2' })
        act()
        assert.equal(autoplay().at(-1)[0], 'autoplay:cancel')
        assert.equal(autoplay().at(-1)[1].reason, reason)
        assert.equal(autoplay().at(-1)[1].videoId, 'next-2')
        assert.equal(player.getAutoplayCountdown(), null)
      }
      assert.equal(player.cancelAutoplayCountdown(), false)
      t.mock.timers.tick(5000)
      assert.equal(autoplay().filter(([type]) => type === 'autoplay:complete').length, 1)

      // Replacing start cancels the old one; only the new completes.
      player.startAutoplayCountdown({ durationMs: 1000, videoId: 'old' })
      player.startAutoplayCountdown({ durationMs: 500, videoId: 'new' })
      assert.deepEqual(
        autoplay().filter(([type]) => type === 'autoplay:cancel').at(-1)[1].reason,
        'replaced')
      t.mock.timers.tick(500)
      assert.equal(autoplay().at(-1)[0], 'autoplay:complete')
      assert.equal(autoplay().at(-1)[1].videoId, 'new')

      // send() commands, validation, and unload/load cleanup.
      attachPlayer(player)
      try {
        const view = await send(JSON.stringify({
          type: 'startAutoplayCountdown', seconds: 3, videoId: 'next-3'
        }))
        assert.equal(view.remainingMs, 3000)
        assert.equal(await send('{"type":"cancelAutoplayCountdown","reason":"toggle-off"}'), true)
        assert.equal(autoplay().at(-1)[1].reason, 'toggle-off')
        await rejectsWithCode(
          send('{"type":"startAutoplayCountdown","seconds":"3"}'),
          'bridge/invalid-argument')
        await rejectsWithCode(
          send('{"type":"startAutoplayCountdown"}'), 'player/invalid-argument')
      } finally {
        attachPlayer(null)
      }
      assert.throws(() => player.startAutoplayCountdown({ durationMs: 0 }),
        error => error.code === 'player/invalid-argument')
      assert.throws(
        () => player.startAutoplayCountdown({ durationMs: 100, tickMs: 200 }),
        error => error.code === 'player/invalid-argument')
      player.startAutoplayCountdown({ durationMs: 1000 })
      await player.unload()
      assert.equal(autoplay().at(-1)[1].reason, 'unload')
      player.startAutoplayCountdown({ durationMs: 1000 })
      await player.load('https://example.invalid/m.mpd')
      assert.equal(autoplay().at(-1)[1].reason, 'load')
      // Destroy clears the timer silently: no cancel, no complete.
      player.startAutoplayCountdown({ durationMs: 1000 })
      const beforeDestroy = autoplay().length
      await player.destroy()
      t.mock.timers.tick(5000)
      assert.equal(autoplay().length, beforeDestroy)
      assert.throws(() => player.startAutoplayCountdown({ durationMs: 1000 }),
        error => error.code === 'player/destroyed')
    } finally {
      t.mock.timers.reset()
    }
  })
})

// State-machine holes the earlier tests did not close, mock Shaka
// only: a plain load/addTextTrack/addThumbnailsTrack superseded by
// unload must not report success for the dead stream (loadExternal
// and loadSabr already guarded this), mutators after destroy must
// fail player/destroyed instead of touching the dead player, a
// malformed seek must not eat the autoplay countdown, volume/rate
// are validated/clamped like send() does, aborting a settled SABR
// operation is not an unhandled rejection, and a near-zero
// segmentDurationSec cannot hang the manifest builder.
test('player/SABR: superseded load+captions, destroyed mutators, seek guard, caps', async () => {
  await withMockPlayer({}, async ({ player, video, calls }) => {
    let releaseLoad
    calls.lastPlayer.load = () => new Promise(resolve => { releaseLoad = resolve })
    const staleLoad = player.load('https://example.invalid/a.mpd')
    await player.unload()
    releaseLoad('loaded-a')
    await rejectsWithCode(staleLoad, 'player/operation-failed')

    let releaseText
    let textCalls = 0
    calls.lastPlayer.addTextTrackAsync = () => {
      textCalls++
      return new Promise(resolve => { releaseText = resolve })
    }
    const staleText = player.addTextTrack('https://example.invalid/c.vtt', 'en')
    await player.unload()
    releaseText({ id: 13, language: 'en', label: 'stale' })
    await rejectsWithCode(staleText, 'player/operation-failed')

    let releaseThumbs
    calls.lastPlayer.addThumbnailsTrack = () =>
      new Promise(resolve => { releaseThumbs = resolve })
    const staleThumbs = player.addThumbnailsTrack('https://example.invalid/t.vtt')
    await player.unload()
    releaseThumbs({ id: 21 })
    await rejectsWithCode(staleThumbs, 'player/operation-failed')

    // Malformed seek: coded, currentTime untouched, countdown kept;
    // a real seek still cancels it.
    player.startAutoplayCountdown({ durationMs: 60_000, videoId: 'next' })
    for (const bad of [NaN, Infinity, -1, '3']) {
      assert.throws(() => player.seek(bad),
        error => error.code === 'player/invalid-argument')
    }
    assert.equal(video.currentTime, 5)
    assert.equal(player.getAutoplayCountdown().videoId, 'next')
    player.seek(3)
    assert.equal(video.currentTime, 3)
    assert.equal(player.getAutoplayCountdown(), null)

    player.setVolume(2)
    assert.equal(video.volume, 1)
    player.setVolume(-1)
    assert.equal(video.volume, 0)
    assert.throws(() => player.setVolume(NaN),
      error => error.code === 'player/invalid-argument')
    assert.throws(() => player.setPlaybackRate(0),
      error => error.code === 'player/invalid-argument')
    assert.throws(() => player.setMuted('yes'),
      error => error.code === 'player/invalid-argument')

    await player.destroy()
    const destroyed = error => error.code === 'player/destroyed'
    assert.throws(() => player.selectTextTrack(null), destroyed)
    assert.throws(() => player.selectVariantTrack(1), destroyed)
    assert.throws(() => player.selectAudioTrack(7), destroyed)
    assert.throws(() => player.setVolume(0.5), destroyed)
    assert.throws(() => player.setPlaybackRate(1), destroyed)
    assert.throws(() => player.configure('abr.enabled', true), destroyed)
    assert.throws(() => player.setAutoQuality(true), destroyed)
    assert.throws(() => player.setSubtitleDelay(1), destroyed)
    assert.throws(() => player.retryStreaming(), destroyed)
    assert.throws(() => player.goToLive(), destroyed)
    await rejectsWithCode(
      player.addTextTrack('https://example.invalid/c.vtt', 'en'),
      'player/destroyed')
    assert.equal(textCalls, 1, 'destroyed addTextTrack never reaches Shaka')
  })

  // Abort after an operation already settled without racing the
  // abort promise (no-hook rejection here; cached segment is the
  // same shape): no unhandled rejection for the host to die on.
  const unhandled = []
  const onUnhandled = error => unhandled.push(error)
  process.on('unhandledRejection', onUnhandled)
  try {
    const plugin = createSabrSchemePlugin(
      { scheme: 'sabr0', url: 'https://example.invalid/sabr' }, {})
    const operation = plugin('sabr0://video?formatId=248-&sq=1&startTimeMs=0', {}, 1)
    await rejectsWithCode(operation.promise, 'player/sabr-unsupported')
    operation.abort()
    await new Promise(resolve => setTimeout(resolve, 20))
    assert.deepEqual(unhandled, [])
  } finally {
    process.removeListener('unhandledRejection', onUnhandled)
  }

  // Near-zero segmentDurationSec: coded rejection, not a hang
  // building billions of references.
  const { shaka } = mockShaka()
  const parser = new SabrManifestParser({
    shaka,
    manifestData: {
      scheme: 'sabr0', duration: 3600, segmentDurationSec: 1e-9,
      formats: [
        { itag: 140, mimeType: 'audio/mp4; codecs="mp4a.40.2"', bitrate: 1 },
        {
          itag: 248, mimeType: 'video/webm; codecs="vp9"', bitrate: 1,
          width: 1, height: 1
        }
      ],
      captions: []
    }
  })
  await rejectsWithCode(parser.start('data:application/sabr+json,%7B%7D', {}),
    'player/sabr-unsupported')
})

// desktop-session.sh is the packaged-desktop mint + SABR session:
// its --dry-run plan and the console snippet it generates are the
// contract a human run follows. The plan must stay anonymous,
// manual-pending, and build dist before shell; the snippet must
// record sabr:* events with streamProtectionStatus and never claim
// a pass. Neither proves a live session happened.
test('desktop session: dry-run plan and console snippet stay honest', () => {
  const dir = dirname(fileURLToPath(import.meta.url))
  const run = spawnSync('sh', [join(dir, 'desktop-session.sh'), '--dry-run'], {
    encoding: 'utf8'
  })
  assert.equal(run.status, 0, run.stderr)
  assert.match(run.stdout, /anonymous, no sign-in/)
  assert.match(run.stdout, /build-dist\.sh --verify/)
  assert.match(run.stdout, /manual-pending/)
  assert.ok(!/passed: true/.test(run.stdout))
  const bad = spawnSync('sh', [join(dir, 'desktop-session.sh'), '--dry-run', 'nope'], {
    encoding: 'utf8'
  })
  assert.equal(bad.status, 2)
  const snippet = readFileSync(join(dir, 'desktop-session-console.js'), 'utf8')
  assert.match(snippet, /sabr:/)
  assert.match(snippet, /streamProtectionStatus/)
  assert.match(snippet, /data-sabr-status/)
  assert.match(snippet, /passed: false/)
  assert.match(snippet, /__VIDEO_ID__/)
  // Ambiguous invocations must fail, not silently pick a video or
  // a log dir: the summary would name evidence for the wrong run.
  for (const argv of [
    ['--dry-run', 'aaaaaaaaaaa', 'bbbbbbbbbbb'],
    ['--log-dir']
  ]) {
    const runBad = spawnSync('sh', [join(dir, 'desktop-session.sh'), ...argv], {
      encoding: 'utf8'
    })
    assert.equal(runBad.status, 2, argv.join(' '))
  }
  // A reused log dir would mix profiles and evidence across runs.
  const reused = mkdtempSync(join(tmpdir(), 'opentubex-session-'))
  try {
    writeFileSync(join(reused, 'summary.txt'), 'old run')
    const runReused = spawnSync('sh', [
      join(dir, 'desktop-session.sh'), '--log-dir', reused
    ], { encoding: 'utf8' })
    assert.equal(runReused.status, 2)
    assert.match(runReused.stderr, /not empty/)
  } finally {
    rmSync(reused, { recursive: true, force: true })
  }
})

// The console snippet is the 60 s evidence recorder, so run it
// against a fake DOM/clock: a seek must not count as watched
// time, minting alone must not read as an answered mint, and a
// failure code must read as failed even when the minting code
// was never polled.
test('desktop session console: seek, mint verdict, cleanup', async () => {
  const { createContext, runInContext } = await import('node:vm')
  const dir = dirname(fileURLToPath(import.meta.url))
  const snippet = readFileSync(join(dir, 'desktop-session-console.js'), 'utf8')
    .replaceAll('__VIDEO_ID__', 'aaaaaaaaaaa')

  const runScenario = steps => {
    let now = 0
    let tick = null
    const statusEl = { dataset: { sabrStatus: '' }, textContent: '' }
    const video = {
      currentTime: 0, duration: 600, paused: false, playbackRate: 1
    }
    const emitted = []
    const bridge = {
      emitEvent: (type, detail) => emitted.push([type, detail])
    }
    const sandbox = {
      console: { log: () => {} },
      Date: { now: () => now },
      setInterval: fn => { tick = fn; return 1 },
      clearInterval: () => { tick = null },
      addEventListener: () => {},
      removeEventListener: () => {},
      document: {
        addEventListener: () => {},
        removeEventListener: () => {},
        querySelector: sel =>
          sel === 'video' ? video : statusEl
      },
      location: { hash: '' }
    }
    sandbox.window = sandbox
    sandbox.OpenTubeXBridge = bridge
    createContext(sandbox)
    runInContext(snippet, sandbox)
    for (const step of steps) {
      now += 1000
      if (step.codes != null) {
        statusEl.dataset.sabrStatus = step.codes
        statusEl.textContent = step.codes
      }
      if (step.time != null) video.currentTime = step.time
      if (step.paused != null) video.paused = step.paused
      if (step.emit) bridge.emitEvent(step.emit[0], step.emit[1])
      tick?.()
    }
    return { report: sandbox.__desktopSession, bridge, emitted, sandbox }
  }

  // 3 s played, a +10 s seek, 2 s more, then wall-clock finish:
  // played time excludes the seek and minting alone is no answer.
  const seekSteps = [
    { codes: 'minting', time: 0 },
    { time: 1 }, { time: 2 }, { time: 3 },
    { time: 13 }, { time: 14 }, { time: 15 }
  ]
  for (let i = 0; i < 240; i++) seekSteps.push({ paused: true })
  const seekRun = runScenario(seekSteps)
  assert.equal(seekRun.report.finished, true)
  assert.equal(seekRun.report.seeksDetected, 1)
  assert.ok(seekRun.report.playedSeconds <= 6,
    `seek counted as played: ${seekRun.report.playedSeconds}`)
  assert.equal(seekRun.report.mint,
    'minting observed, no answer recorded')
  assert.equal(seekRun.report.passed, false)

  // Pending before minting is the trigger, not the answer;
  // pending after minting is. A null detail must not throw.
  const answered = runScenario([
    { codes: 'attestation-pending', time: 0 },
    { codes: 'attestation-pending,minting', time: 1,
      emit: ['sabr:attestation-pending', null] },
    { codes: 'attestation-pending', time: 2 },
    ...Array.from({ length: 240 }, () => ({ paused: true }))
  ])
  assert.match(answered.report.mint, /^answered/)
  assert.equal(answered.report.sabrEvents.length, 1)
  assert.equal(answered.report.sabrEvents[0].streamProtectionStatus, null)

  // Failure with no minting ever polled still reads as failed.
  const failed = runScenario([
    { codes: 'attestation-failed', time: 0 },
    ...Array.from({ length: 240 }, () => ({ paused: true }))
  ])
  assert.equal(failed.report.mint, 'failed (status line)')
  // Status line clearing is recorded, not dropped.
  const cleared = runScenario([
    { codes: 'active', time: 0 },
    { codes: '', time: 1 },
    ...Array.from({ length: 240 }, () => ({ paused: true }))
  ])
  assert.equal(
    JSON.stringify(cleared.report.statusLine.map(s => s.codes)),
    JSON.stringify([['active'], []]))
})

test('load/loadSabr reject bad startTime/mimeType before teardown', async () => {
  const cleanups = []
  await withMockPlayer({}, async ({ player, calls }) => {
    const manifest = {
      scheme: 'sabr0', duration: 60,
      formats: [{ itag: 248, mimeType: 'video/webm', bitrate: 2500000 }],
      captions: []
    }
    await player.loadSabr(manifest, {
      sabrData: { scheme: 'sabr0', url: 'https://example.invalid/sabr' }
    })
    const loadsBefore = calls.load.length
    await rejectsWithCode(
      player.load('https://example.invalid/m.mpd', Infinity),
      'player/invalid-argument')
    await rejectsWithCode(
      player.load('https://example.invalid/m.mpd', 0, 42),
      'player/invalid-argument')
    await rejectsWithCode(
      player.loadSabr(manifest, { startTime: '5' }),
      'player/invalid-argument')
    assert.deepEqual(cleanups, [])
    assert.equal(calls.load.length, loadsBefore)
    await player.load('https://example.invalid/live.mpd', -30)
    assert.equal(calls.load.at(-1)[1], -30)
    await player.destroy()
  }, {
    sabrSetup: data => ({ cleanup: () => cleanups.push(data.scheme) })
  })
})
