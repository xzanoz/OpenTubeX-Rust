// Offline tests for external-harness.mjs: argument handling, the
// browser-check mirror, marker counting, and one full run against a
// mock fetch (redirect + cookie session, RPC shapes). No network.

import assert from 'node:assert/strict'
import test from 'node:test'

import {
  countRumbleChannelVideos,
  countRumbleSearchResults,
  isBrowserCheck,
  parseArgs,
  run
} from './external-harness.mjs'

test('parseArgs defaults and rejects bad input', () => {
  assert.equal(parseArgs([]).odyseeChannel, '@Odysee')
  assert.equal(parseArgs(['--json']).json, true)
  assert.throws(() => parseArgs(['--nope']), /unknown option/)
  assert.throws(() => parseArgs(['--odysee-channel', 'Odysee']), /@Name/)
})

test('isBrowserCheck mirrors rumble_text.rs', () => {
  const headers = (init) => new Headers(init)
  assert.equal(isBrowserCheck(403, headers({ 'cf-mitigated': 'challenge' }), ''), true)
  assert.equal(isBrowserCheck(200, headers({ 'content-type': 'text/html' }),
    '<title>Just a moment...</title>'), false)
  assert.equal(isBrowserCheck(403, headers({ 'content-type': 'text/html' }),
    '<title>Just a moment...</title>'), true)
  assert.equal(isBrowserCheck(404, headers({ 'content-type': 'text/html' }),
    '<title>Not found</title>'), false)
})

test('marker counting reads search and channel pages', () => {
  const search = '<article class="video-item "><a href="/v1abc-example.html">' +
    '<h3 class="video-item--title">Example</h3></a>' +
    '<a class="video-item--by-a" href="/c/ExampleChannel">Example</a></article>'
  assert.deepEqual(countRumbleSearchResults(search),
    { results: 1, firstTitle: 'Example', firstChannelId: 'c/ExampleChannel' })
  const channel = '<rum-videos-grid><script type="application/json">' +
    '{"items":[{"object_type":"video"},{"object_type":"ad"}]}</script></rum-videos-grid>'
  assert.deepEqual(countRumbleChannelVideos(channel), { grids: 1, videos: 1 })
})

test('run keeps the Rumble cookie across the redirect and never prints it', async () => {
  const seen = []
  const fetchImpl = async (url, options = {}) => {
    seen.push({ url, cookie: options.headers?.Cookie ?? null, body: options.body ?? null })
    if (url.includes('/search/video') && !options.headers?.Cookie) {
      return new Response('', {
        status: 302,
        headers: { location: url, 'set-cookie': 'session=secret-value; Path=/' }
      })
    }
    if (url.includes('/search/video')) {
      return new Response('<article class="video-item "><a href="/v1abc-x.html">' +
        '<h3 class="video-item--title">X</h3></a><a href="/c/Example">E</a></article>',
      { headers: { 'content-type': 'text/html' } })
    }
    if (url.endsWith('/c/Example')) {
      return new Response('<rum-videos-grid><script>{"items":' +
        '[{"object_type":"video"}]}</script></rum-videos-grid>',
      { headers: { 'content-type': 'text/html' } })
    }
    if (url.includes('lighthouse')) {
      return Response.json([{ name: 'hit' }])
    }
    if (url.includes('m=resolve')) {
      return Response.json({ result: { 'lbry://@Odysee': { claim_id: 'a'.repeat(40), value_type: 'channel' } } })
    }
    return Response.json({ result: { items: [{ name: 'one', value: { title: 'One' } }] } })
  }
  const report = await run(parseArgs([]), fetchImpl)
  assert.equal(report.verdict.rumble.searchOk, true)
  assert.equal(report.verdict.rumble.channelVideos, 1)
  assert.equal(report.verdict.odysee.channelItems, 1)
  assert.ok(seen.some(call => call.cookie === 'session=secret-value'))
  assert.ok(!JSON.stringify(report).includes('secret-value'))
  const rpc = seen.filter(call => call.body).map(call => JSON.parse(call.body).method)
  assert.deepEqual(rpc, ['resolve', 'claim_search'])
})
