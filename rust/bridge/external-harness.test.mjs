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
  // A pasted credential in place of an option is never echoed.
  assert.throws(() => parseArgs(['--planted-secret']),
    (error) => !error.message.includes('planted'))
  assert.throws(() => parseArgs(['--odysee-channel', 'Odysee']), /@Name/)
  assert.throws(() => parseArgs(['--rumble-query', '  ']), /needs a value/)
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
    '{"items":[{"object_type":"video","url":"https://rumble.com/v1abc-x.html"},' +
    '{"object_type":"ad","url":"https://rumble.com/v2abc-y.html"},' +
    '{"object_type":"video"},' +
    '{"object_type":"video","url":"https://evil.example.test/v3abc-z.html"}]}' +
    '</script></rum-videos-grid>'
  assert.deepEqual(countRumbleChannelVideos(channel), { grids: 1, videos: 1 })
  const dupeGrid = '<rum-videos-grid><script>{"items":[' +
    '{"url":"/v1abc-x.html"},{"relative_url":"/v1abc-x.html"}]}' +
    '</script></rum-videos-grid>'
  assert.deepEqual(countRumbleChannelVideos(dupeGrid), { grids: 1, videos: 1 })

  // Duplicates count once, footer links settle nothing, and the
  // channel link may come from a later result than the first.
  const dupes =
    '<article class="video-item "><a href="/v1abc-x.html">' +
    '<h3 class="video-item--title">X</h3></a></article>' +
    '<article class="video-item "><a href="/v1abc-x.html"></a></article>' +
    '<article class="video-item "><a href="/v2def-y.html"></a>' +
    '<a href="/c/Later">L</a></article>' +
    '<article class="video-item "></article><a href="/v9zzz-footer.html">F</a>'
  assert.deepEqual(countRumbleSearchResults(dupes),
    { results: 2, firstTitle: 'X', firstChannelId: 'c/Later' })
})

test('run keeps the Rumble cookie across the redirect and never prints it', async () => {
  const seen = []
  const fetchImpl = async (url, options = {}) => {
    seen.push({ url, cookie: options.headers?.Cookie ?? null, body: options.body ?? null, redirect: options.redirect })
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
        '[{"object_type":"video","relative_url":"/v1abc-x.html"}]}' +
        '</script></rum-videos-grid>',
      { headers: { 'content-type': 'text/html' } })
    }
    if (url.includes('lighthouse')) {
      return Response.json([{ claimId: 'b'.repeat(40) }, { name: 'no id' }])
    }
    if (url.includes('m=resolve')) {
      return Response.json({ result: { 'lbry://@Odysee': { claim_id: 'a'.repeat(40), value_type: 'channel', name: '@Odysee' } } })
    }
    return Response.json({ result: { items: [{ claim_id: 'c'.repeat(40), signing_channel: { claim_id: 'a'.repeat(40) }, name: 'one', value: { title: 'One token=planted-title' } }] } })
  }
  const report = await run(parseArgs([]), fetchImpl)
  assert.equal(report.tier, 'fetch')
  assert.equal(report.passed, false)
  assert.equal(report.verdict.passed, false)
  assert.equal(report.verdict.rumble.searchOk, true)
  assert.equal(report.verdict.rumble.channelVideos, 1)
  assert.equal(report.verdict.odysee.channelItems, 1)
  assert.ok(seen.some(call => call.cookie === 'session=secret-value'))
  assert.ok(!JSON.stringify(report).includes('secret-value'))
  assert.ok(!JSON.stringify(report).includes('planted-title'))
  // No fetch follows a redirect to another host: Rumble hops
  // are walked by hand, Odysee answers are read as sent.
  assert.ok(seen.every(call => call.redirect === 'manual'))
  const rpc = seen.filter(call => call.body).map(call => JSON.parse(call.body).method)
  assert.deepEqual(rpc, ['resolve', 'claim_search'])
})

test('challenge, stream claim, and RPC error never read as ok', async () => {
  const seen = []
  const fetchImpl = async (url, options = {}) => {
    seen.push(url)
    if (url.includes('rumble.com')) {
      return new Response(
        '<title>Just a moment...</title>' +
        '<article class="video-item "><a href="/v1abc-x.html"></a></article>',
        {
          status: 403,
          headers: { 'content-type': 'text/html', 'cf-mitigated': 'challenge' }
        })
    }
    if (url.includes('lighthouse')) return Response.json([{}, { claimId: 'nope' }])
    if (url.includes('m=resolve')) {
      // A stream claim is not the channel, however valid its id,
      // and a secret-shaped value_type is never echoed back.
      return Response.json({ result: { 'lbry://@Odysee': {
        claim_id: 'a'.repeat(40),
        value_type: 'stream token=planted-type',
        name: 'some-video'
      } } })
    }
    throw new Error('channel page must not run without a channel claim')
  }
  const report = await run(parseArgs([]), fetchImpl)
  assert.equal(report.passed, false)
  assert.equal(report.verdict.rumble.searchOk, false)
  assert.equal(report.verdict.rumble.browserCheck, true)
  assert.equal(report.verdict.rumble.channelOk, null)
  assert.equal(report.verdict.odysee.searchOk, false)
  assert.equal(report.verdict.odysee.resolveOk, false)
  assert.equal(report.verdict.odysee.channelPageOk, null)
  assert.ok(!JSON.stringify(report).includes('planted-type'))
  assert.ok(!seen.some(url => url.includes('claim_search')))

  // An RPC error vetoes even a valid channel claim riding along.
  const errored = async (url) => {
    if (url.includes('rumble.com')) {
      return new Response('', { status: 403 })
    }
    if (url.includes('lighthouse')) {
      return Response.json([{ claimId: 'b'.repeat(40) }])
    }
    if (url.includes('m=resolve')) {
      return Response.json({
        error: { message: 'proxy unavailable' },
        result: { 'lbry://@Odysee': {
          claim_id: 'a'.repeat(40), value_type: 'channel', name: '@Odysee'
        } }
      })
    }
    throw new Error('channel page must not run after an RPC error')
  }
  const second = await run(parseArgs([]), errored)
  assert.equal(second.verdict.odysee.searchOk, true)
  assert.equal(second.verdict.odysee.resolveOk, false)
  assert.equal(second.verdict.odysee.channelPageOk, null)

  // A resolve answer naming a different channel does not drive
  // the channel page for the channel that was asked for.
  const wrongChannel = async (url) => {
    if (url.includes('rumble.com')) return new Response('', { status: 403 })
    if (url.includes('lighthouse')) {
      return Response.json([{ claimId: 'b'.repeat(40) }])
    }
    if (url.includes('m=resolve')) {
      return Response.json({ result: { 'lbry://@Odysee': {
        claim_id: 'a'.repeat(40), value_type: 'channel', name: '@Other'
      } } })
    }
    throw new Error('channel page must not run for another channel')
  }
  const third = await run(parseArgs([]), wrongChannel)
  assert.equal(third.verdict.odysee.resolveOk, false)
  assert.equal(third.verdict.odysee.channelPageOk, null)

  // A channel page whose items are signed by another channel is
  // not this channel's page, however valid their claim ids, and
  // a secret-shaped value_type is dropped, never echoed.
  const wrongOwner = async (url) => {
    if (url.includes('rumble.com')) {
      return new Response('', {
        status: 403,
        headers: { server: 'Authorization: Token planted-auth ' +
          'Cookie: a=x; b=planted-cookie nonce=planted-nonce ' +
          'https://user:planted-pass@example.invalid/?code=planted-code ' +
          'eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxIn0.planted-jwt' }
      })
    }
    if (url.includes('lighthouse')) {
      return Response.json([{ claimId: 'b'.repeat(40) }])
    }
    if (url.includes('m=resolve')) {
      return Response.json({ result: { 'lbry://@Odysee': {
        claim_id: 'a'.repeat(40), value_type: 'channel', name: '@Odysee'
      } } })
    }
    return Response.json({ result: { items: [{
      claim_id: 'c'.repeat(40),
      signing_channel: { claim_id: 'd'.repeat(40) },
      value: { title: 'Other channel video' }
    }] } })
  }
  const fourth = await run(parseArgs([]), wrongOwner)
  assert.equal(fourth.verdict.odysee.resolveOk, true)
  assert.equal(fourth.verdict.odysee.channelPageOk, false)
  assert.equal(fourth.verdict.odysee.channelItems, 0)
  assert.ok(!JSON.stringify(fourth).includes('planted'))
})

test('Odysee channel prefix must match the resolved claim id', async () => {
  // Same name, different claim id: the prefix asked for is
  // what tells same-named channels apart, so a resolve answer
  // whose id does not carry it is another channel, and its
  // page must not run. A matching prefix (any case) resolves.
  for (const [claimId, resolveOk] of [
    ['b'.repeat(40), false],
    ['a'.repeat(40), true]
  ]) {
    const fetchImpl = async (url) => {
      if (url.includes('rumble.com')) return new Response('', { status: 403 })
      if (url.includes('lighthouse')) return Response.json([])
      if (url.includes('m=resolve')) {
        return Response.json({ result: { 'lbry://@Odysee#AAA': {
          claim_id: claimId, value_type: 'channel', name: '@Odysee'
        } } })
      }
      if (!resolveOk) {
        throw new Error('channel page must not run for another channel')
      }
      return Response.json({ result: { items: [{
        claim_id: 'c'.repeat(40),
        signing_channel: { claim_id: claimId },
        name: 'one'
      }] } })
    }
    const report = await run(
      parseArgs(['--odysee-channel', '@Odysee:AAA']), fetchImpl)
    assert.equal(report.verdict.odysee.resolveOk, resolveOk)
    assert.equal(report.verdict.odysee.channelPageOk,
      resolveOk ? true : null)
  }
})

test('cookie jar is capped and scoped; oversized body fails closed', async () => {
  const seen = []
  const fetchImpl = async (url, options = {}) => {
    seen.push({ url, cookie: options.headers?.Cookie ?? null })
    if (url.includes('/search/video') && !options.headers?.Cookie) {
      const headers = new Headers({ location: url })
      for (let i = 0; i < 55; i++) {
        headers.append('set-cookie', `c${i}=v${i}; Path=/`)
      }
      headers.append('set-cookie', 'session=keep; Path=/')
      headers.append('set-cookie', 'scoped=channel-only; Path=/c')
      headers.append('set-cookie', 'evil=drop; Domain=evil.example.test; Path=/')
      headers.append('set-cookie', 'gone=1; Path=/')
      headers.append('set-cookie', 'gone=; Max-Age=0; Path=/')
      headers.append('set-cookie', `huge=${'x'.repeat(5000)}; Path=/`)
      return new Response('', { status: 302, headers })
    }
    if (url.includes('/search/video')) {
      return new Response('<article class="video-item "><a href="/v1abc-x.html">' +
        '<h3 class="video-item--title">X</h3></a><a href="/c/Example">E</a></article>',
      { headers: { 'content-type': 'text/html' } })
    }
    if (url.endsWith('/c/Example')) {
      return new Response('<rum-videos-grid><script>{"items":' +
        '[{"object_type":"video","relative_url":"/v1abc-x.html"}]}' +
        '</script></rum-videos-grid>',
      { headers: { 'content-type': 'text/html' } })
    }
    if (url.includes('lighthouse')) return Response.json([])
    return Response.json({ error: { message: 'no' } })
  }
  const report = await run(parseArgs([]), fetchImpl)
  const searchCookie = seen.filter(c => c.url.includes('/search/video'))[1].cookie
  const channelCookie = seen.find(c => c.url.endsWith('/c/Example')).cookie
  // Path-scoped cookie stays off the search page, rides the channel.
  assert.ok(!searchCookie.includes('scoped='))
  assert.ok(channelCookie.includes('scoped=channel-only'))
  for (const dropped of ['evil=', 'gone=', 'huge=']) {
    assert.ok(!searchCookie.includes(dropped), dropped)
    assert.ok(!channelCookie.includes(dropped), dropped)
  }
  assert.ok(searchCookie.split('; ').length <= 50)
  const names = report.steps[0].cookieNames
  assert.ok(names.length <= 50 && !names.includes('evil') &&
    !names.includes('gone') && !names.includes('huge'))
  assert.ok(!JSON.stringify(report).includes('channel-only'))

  const oversized = async (url) => {
    if (url.includes('rumble.com')) {
      return new Response('x'.repeat(8 * 1024 * 1024 + 1),
        { headers: { 'content-type': 'text/html' } })
    }
    if (url.includes('lighthouse')) return Response.json([])
    return Response.json({ error: { message: 'no' } })
  }
  const big = await run(parseArgs([]), oversized)
  assert.equal(big.steps[0].ok, false)
  assert.equal(big.steps[0].error, 'response too large')
  assert.equal(big.passed, false)
})

test('duplicate options, floods, and dot-dot channels fail closed', () => {
  assert.throws(
    () => parseArgs(['--rumble-query', 'a', '--rumble-query', 'b']),
    /given twice/)
  assert.throws(
    () => parseArgs(['--rumble-query', 'x'.repeat(255)]),
    /too long/)
  const flood = '<article class="video-item "><a href="/v1abc-x.html"></a></article>'
    .repeat(10_001)
  assert.equal(countRumbleSearchResults(flood).results, 0)
  const dotdot = '<article class="video-item "><a href="/v1abc-x.html"></a>' +
    '<a href="/c/..">x</a></article>'
  assert.equal(countRumbleSearchResults(dotdot).firstChannelId, null)
})

test('nested Odysee errors, flood grids, quoted secrets fail closed', async () => {
  const claim = 'a'.repeat(40)
  const fetchImpl = async (url) => {
    if (url.includes('rumble.com/search')) {
      return new Response(
        '<article class="video-item "><a href="/v1abc-x.html"></a>' +
        '<h3 class="video-item--title">code: planted-bare ' +
        'password: "planted horse Bearer: planted-bearer</h3>' +
        '<a href="/c/Example">E</a></article>',
        { headers: { 'content-type': 'text/html' } })
    }
    if (url.includes('rumble.com/c/Example')) {
      const flood = JSON.stringify({
        items: Array.from({ length: 10_001 }, (_, i) => ({ url: `/v${i}-x` }))
      })
      return new Response(
        `<rum-videos-grid><script>${flood}</script></rum-videos-grid>` +
        '<rum-videos-grid><script>{"items":[{"url":"/v1abc-x"}]}' +
        '</script></rum-videos-grid>',
        { headers: { 'content-type': 'text/html' } })
    }
    if (url.includes('lighthouse')) {
      return Response.json([{ claimId: claim, status: 'failed' }])
    }
    if (url.includes('m=resolve')) {
      return Response.json({ result: { 'lbry://@Odysee': {
        claim_id: claim, value_type: 'channel', name: '@Odysee',
        errors: ['gone']
      } } })
    }
    throw new Error('channel page must not run after a claim error')
  }
  const report = await run(parseArgs([]), fetchImpl)
  assert.equal(report.passed, false)
  assert.equal(report.verdict.rumble.channelOk, false)
  assert.equal(report.verdict.rumble.channelVideos, 0)
  assert.equal(report.verdict.odysee.searchOk, false)
  assert.equal(report.verdict.odysee.resolveOk, false)
  assert.ok(!JSON.stringify(report).includes('planted'))
})

test('nested container errors, status phrases, bare tokens do not pass', async () => {
  const claim = 'a'.repeat(40)
  const fetchImpl = async url => {
    url = String(url)
    if (url.includes('rumble.com/search')) {
      return new Response(
        '<article class="video-item"><a href="/v1abc-x.html"></a>' +
        '<h3 class="video-item--title">ghp_' + 'A'.repeat(36) +
        ' verifier=plantedverifier</h3>' +
        '<a href="/c/chan"></a></article>',
        { headers: { 'content-type': 'text/html' } })
    }
    if (url.includes('rumble.com/c/')) {
      return new Response(
        '<rum-videos-grid><script>{"items":' +
        '[{"object_type":"video","url":"/v1abc-x.html"}]}' +
        '</script></rum-videos-grid>',
        { headers: { 'content-type': 'text/html' } })
    }
    if (url.includes('lighthouse')) return Response.json([{ claimId: claim }])
    if (url.includes('m=resolve')) {
      // An error nested in result.meta beside a clean claim
      // vetoes the resolve; the channel page must not run.
      return Response.json({ result: {
        'lbry://@Odysee': {
          claim_id: claim, value_type: 'channel', name: '@Odysee' },
        meta: { status: 'denied by server' } } })
    }
    throw new Error('channel page must not run after a nested error')
  }
  const report = await run(parseArgs([]), fetchImpl)
  assert.equal(report.passed, false)
  assert.equal(report.verdict.odysee.resolveOk, false)
  assert.equal(report.verdict.odysee.channelPageOk, null)
  assert.ok(!JSON.stringify(report).includes('planted'))
  assert.ok(!JSON.stringify(report).includes('ghp_'))
})

test('console-shaped secrets and normalized claims fail closed', async () => {
  // The harness redactor is the desktop console's: fullwidth,
  // entity, invisible, path, and stream-key shapes, plus an
  // arrow/dash separator and a dotted label, never keep the
  // value behind them.
  for (const title of [
    'ｔｏｋｅｎ：planted-fw',
    'token&#61planted-entity',
    'tok\u{e0100}en=planted-vs',
    'token -> planted-arrow',
    'token - planted-dash',
    'client.id=planted-dot',
    'live_123456_planted-live',
    'https://example.invalid/reset/planted-path',
    '//user:planted-rel@example.invalid/',
    't0k3n=planted-leet',
    'nekot=planted-reversed',
    'p@ssw0rd=planted-leet-pass',
    'drowssap=planted-reversed-pass',
    'gbxra=planted-rot13',
    'glpvm=planted-atbash',
    'pvb=planted-atbash-key',
    'zkr-pvb=planted-atbash-api',
    'yvzivi planted-atbash-bearer'
  ]) {
    const html = '<article class="video-item ">' +
      '<a href="/v1abc-x.html"></a>' +
      `<h3 class="video-item--title">${title}</h3>` +
      '<a href="/c/Example">E</a></article>'
    assert.ok(!countRumbleSearchResults(html).firstTitle
      .includes('planted'), title)
  }
  // A normalized code/detail/error claim vetoes the resolve
  // beside a clean claim, like its plain spelling.
  const claim = 'a'.repeat(40)
  for (const extra of [
    { 'ｃｏｄｅ': 403 },
    { 'de\u200btail': 'gone' },
    { result: { meta: { 'ｅｒｒｏｒ': 'gone' } } },
    { '3rr0r': 'gone' },
    { rorre: 'gone' },
    { st4tus: 'f41led' },
    { sutats: 'deliaf' },
    { reebe: 'gone' },
    { viili: 'gone' },
    { hgzgfh: 'uzrovw' }
  ]) {
    const fetchImpl = async (url) => {
      url = String(url)
      if (url.includes('rumble.com/search')) {
        return new Response(
          '<article class="video-item"><a href="/v1abc-x.html"></a>' +
          '<h3 class="video-item--title">X</h3>' +
          '<a href="/c/chan"></a></article>',
          { headers: { 'content-type': 'text/html' } })
      }
      if (url.includes('rumble.com/c/')) {
        return new Response(
          '<rum-videos-grid><script>{"items":' +
          '[{"object_type":"video","url":"/v1abc-x.html"}]}' +
          '</script></rum-videos-grid>',
          { headers: { 'content-type': 'text/html' } })
      }
      if (url.includes('lighthouse')) {
        return Response.json([{ claimId: claim }])
      }
      if (url.includes('m=resolve')) {
        const doc = { result: {
          'lbry://@Odysee': {
            claim_id: claim, value_type: 'channel', name: '@Odysee' } } }
        if (extra.result) doc.result.meta = extra.result.meta
        else Object.assign(doc, extra)
        return Response.json(doc)
      }
      throw new Error('channel page must not run after a claim error')
    }
    const report = await run(parseArgs([]), fetchImpl)
    assert.equal(report.verdict.odysee.resolveOk, false,
      JSON.stringify(extra))
  }
})
