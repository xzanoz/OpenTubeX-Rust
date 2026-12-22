// Unit tests for the extractor surface of player-bridge.js, against a
// mock youtubei.js library exposed the way a host page would load it.
// This does NOT exercise the real youtubei.js or YouTube; it proves the
// bridge resolves the host library, calls it with the documented
// arguments, returns plain data, and fails with structured errors.
//
// Run: node --test rust/bridge/player-bridge.test.mjs

import { test } from 'node:test'
import assert from 'node:assert/strict'
import { BridgeError, OpenTubeXBridge, createExtractor } from './player-bridge.js'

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
