// Unit tests for the extractor surface of player-bridge.js, against a
// mock youtubei.js library exposed the way a host page would load it.
// This does NOT exercise the real youtubei.js or YouTube; it proves the
// bridge resolves the host library, calls it with the documented
// arguments, returns plain data, and fails with structured errors.
//
// Run: node --test rust/bridge/player-bridge.test.mjs

import { test } from 'node:test'
import assert from 'node:assert/strict'
import {
  BridgeError, OpenTubeXBridge, attachPlayer, createExtractor, createPlayer,
  discardAttestation, emitEvent, mintFromAttestation, mintPoToken, onEvent,
  poTokenValidForSecs, send
} from './player-bridge.js'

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
            streaming_data: {
              dash_manifest_url: 'https://example.invalid/dash?sig=abc',
              hls_manifest_url: 'https://example.invalid/hls?sig=abc',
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

function mockShaka({ loadError, attachError } = {}) {
  const calls = { load: [], selectText: [], selectVariant: [], configure: [], filters: [] }
  class Player extends EventTarget {
    async attach(video) { this.video = video; if (attachError) throw attachError }
    configure(...args) { calls.configure.push(args) }
    getNetworkingEngine() {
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
    async destroy() { calls.destroyed = true }
    seekRange() { return { start: 0, end: 100 } }
    isLive() { return false }
    isDynamic() { return true }
    isBuffering() { return false }
    getManifestType() { return 'dash' }
    getVariantTracks() {
      return [
        { id: 1, active: true, height: 720, bandwidth: 1000 },
        { id: 2, active: false, height: 360, bandwidth: 500 }
      ]
    }
    selectVariantTrack(track) { calls.selectVariant.push(track.id) }
    getAudioTracks() { return [{ id: 7, active: true, language: 'en' }] }
    selectAudioTrack() {}
    getTextTracks() {
      return [
        { id: 11, active: false, language: 'en', label: 'English' },
        { id: 12, active: false, language: 'id', label: 'Indonesia' }
      ]
    }
    selectTextTrack(track) { calls.selectText.push(track?.id ?? null) }
    async addTextTrackAsync(url, language) { return { id: 13, language, label: url } }
    getConfiguration() { return {} }
    getStats() { return {} }
    retryStreaming() {}
    goToLive() {}
  }
  return { shaka: { Player, polyfill: { installAll() {} } }, calls }
}

function fakeVideo() {
  const video = new EventTarget()
  Object.assign(video, {
    currentTime: 5, duration: 100, paused: true, ended: false, seeking: false,
    readyState: 4, volume: 0.8, muted: false, playbackRate: 1, loop: false,
    videoWidth: 1280, videoHeight: 720, error: null,
    buffered: { length: 1, start: () => 0, end: () => 50 },
    play: async () => { video.paused = false },
    pause: () => { video.paused = true }
  })
  return video
}

async function withMockPlayer(options, fn) {
  const { shaka, calls } = mockShaka(options)
  const video = fakeVideo()
  const events = []
  globalThis.shaka = shaka
  try {
    const player = await createPlayer({
      shakaUrl: SHAKA_URL, video,
      onEvent: (type, detail) => events.push([type, detail]),
      requestFilter: () => {}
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
    assert.deepEqual(events.at(-1), ['video:play', {}])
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
      await send('{"type":"setVolume","volume":2,"muted":true}')
      assert.equal(video.volume, 1)
      assert.equal(video.muted, true)
      assert.equal(await send('{"type":"setQuality","qualityLabel":"360p"}'), true)
      assert.deepEqual(calls.selectVariant, [2])
      assert.equal(await send('{"type":"setQuality","qualityLabel":"2160p"}'), false)
      // Label and language must both match when both are given.
      assert.equal(await send('{"type":"setCaption","label":"English","language":"id"}'), false)
      assert.equal(await send('{"type":"setCaption","language":"id"}'), true)
      assert.deepEqual(calls.selectText, [12])
    } finally {
      attachPlayer(null)
    }
  })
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
  // bgutilsUrls point nowhere: reaching the import would change the code,
  // so invalid-argument proves validation ran first and nothing minted.
  const nowhere = { botguard: 'node:nope-a', utils: 'node:nope-b', webpo: 'node:nope-c' }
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
