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
  // value behind them. A percent-encoded, homoglyph, or
  // small-cap letter inside the label hides it the same way.
  for (const title of [
    'ｔｏｋｅｎ：planted-fw',
    'tok%65n=planted-percent-letter',
    't\u03bfken=planted-greek',
    'p\u0430ssword=planted-cyrillic',
    '\u1d1b\u1d0f\u1d0b\u1d07\u0274=planted-smallcaps',
    '\u{1f143}\u{1f13e}\u{1f13a}\u{1f134}\u{1f13d}=planted-squared',
    '\u{1f163}\u{1f15e}\u{1f15a}\u{1f154}\u{1f15d}=planted-negcircled',
    '\u{1f183}\u{1f17e}\u{1f17a}\u{1f174}\u{1f17d}=planted-negsquared',
    '\u{1f1f9}\u{1f1f4}\u{1f1f0}\u{1f1ea}\u{1f1f3}=planted-regional',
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
    { 'st\u0430tus': 'failed' },
    { 'st%61tus': 'failed' },
    { ['\ua731\u1d1b\u1d00\u1d1b\u1d1c\ua731']: 'failed' },
    { status: '\u{1f155}\u{1f150}\u{1f158}\u{1f15b}\u{1f154}\u{1f153}' },
    { ['\u{1f1ea}\u{1f1f7}\u{1f1f7}\u{1f1f4}\u{1f1f7}']: 'gone' },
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

test('redirects away, inert markers, external links do not pass', async () => {
  // Markers in a comment, script, or template, a video shape
  // in plain text, and a video link on another host are not
  // search results; a grid in a comment is not a channel page.
  const article = '<article class="video-item ">' +
    '<a href="/v1abc-x.html"></a><a href="/c/chan"></a></article>'
  for (const html of [
    `<!-- ${article} -->`,
    `<script>const x = '${article}'</script>`,
    `<template>${article}</template>`,
    '<article class="video-item ">see /v1abc-x.html</article>',
    '<article class="video-item ">' +
      '<a href="https://evil.example.test/v1abc-x.html"></a></article>'
  ]) {
    assert.equal(countRumbleSearchResults(html).results, 0, html)
  }
  assert.equal(countRumbleChannelVideos(
    '<!-- <rum-videos-grid><script>{"items":' +
    '[{"url":"/v1abc-x.html"}]}</script></rum-videos-grid> -->').videos, 0)

  const claim = 'a'.repeat(40)
  const rest = async (url) => {
    if (url.includes('lighthouse')) {
      return Response.json([{ claimId: claim }])
    }
    if (url.includes('m=resolve')) {
      return Response.json({ result: { 'lbry://@Odysee': {
        claim_id: claim, value_type: 'channel', name: '@Odysee' } } })
    }
    return Response.json({ result: { items: [{
      claim_id: 'c'.repeat(40),
      signing_channel: { claim_id: claim }, name: 'one' }] } })
  }
  const page = (body) => new Response(body,
    { headers: { 'content-type': 'text/html' } })
  const grid = '<rum-videos-grid><script>{"items":' +
    '[{"object_type":"video","url":"/v1abc-x.html"}]}' +
    '</script></rum-videos-grid>'

  // Search redirected home (or to another query) is not a
  // search, and its channel is not followed; a channel
  // redirected to another channel is not that channel.
  for (const [searchTarget, channelTarget, searchOk, channelOk] of [
    ['https://rumble.com/', null, false, null],
    ['https://rumble.com/search/video?q=other', null, false, null],
    [null, 'https://rumble.com/c/Other', true, false],
    // Canonical hops still pass: www, trailing slash, a tab
    // under the same channel.
    ['https://www.rumble.com/search/video/?q=lofi',
      'https://rumble.com/c/chan/videos', true, true]
  ]) {
    const fetchImpl = async (url) => {
      url = String(url)
      if (url === 'https://rumble.com/search/video?q=lofi' &&
          searchTarget) {
        return new Response('', {
          status: 302, headers: { location: searchTarget } })
      }
      if (url.includes('/search/video')) return page(article)
      if (url === 'https://rumble.com/') return page(article)
      if (url.endsWith('/c/chan') && channelTarget) {
        return new Response('', {
          status: 302, headers: { location: channelTarget } })
      }
      if (url.includes('rumble.com/c/')) return page(grid)
      return rest(url)
    }
    const report = await run(parseArgs([]), fetchImpl)
    assert.equal(report.verdict.rumble.searchOk, searchOk, searchTarget)
    assert.equal(report.verdict.rumble.channelOk, channelOk,
      channelTarget)
    assert.equal(report.passed, false)
  }
})

test('Odysee non-stream, private, and claim-shaped errors do not pass', async () => {
  const claim = 'a'.repeat(40)
  const item = (extra) => ({
    claim_id: 'c'.repeat(40),
    signing_channel: { claim_id: claim }, name: 'one', ...extra
  })
  const fetchFor = (pageDoc, resolveDoc) => async (url) => {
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
      return Response.json(resolveDoc ?? { result: {
        'lbry://@Odysee': {
          claim_id: claim, value_type: 'channel', name: '@Odysee' } } })
    }
    return Response.json(pageDoc)
  }
  // The channel claim itself, a channel/non-video claim, a
  // private item, and error claims in container arrays and
  // is/has/status-code spellings are not a public video page.
  for (const bad of [
    item({ claim_id: claim }),
    item({ value_type: 'channel' }),
    item({ value: { stream_type: 'document' } }),
    item({ value: { tags: ['c:private'] } }),
    item({ meta: [{ error: 'gone' }] }),
    item({ hasError: true }),
    item({ isBlocked: true }),
    item({ statusCode: 500 }),
    item({ status: 'signedout' }),
    item({ status: 'timedout' }),
    item({ success: 'failed' }),
    item({ meta: { code: 403 } })
  ]) {
    const report = await run(parseArgs([]),
      fetchFor({ result: { items: [bad] } }))
    assert.equal(report.verdict.odysee.channelPageOk, false,
      JSON.stringify(bad))
    assert.equal(report.verdict.odysee.channelItems, 0)
  }
  // A clean stream item beside a bad one still counts once:
  // item lists stay per-item.
  const mixed = await run(parseArgs([]), fetchFor({ result: { items: [
    item({ hasError: true }),
    item({ claim_id: 'd'.repeat(40), value_type: 'stream',
      value: { stream_type: 'video', tags: ['lofi'] } })
  ] } }))
  assert.equal(mixed.verdict.odysee.channelPageOk, true)
  assert.equal(mixed.verdict.odysee.channelItems, 1)

  // An error in a resolve container array, or a status code
  // on the document, vetoes the resolve beside a clean claim.
  for (const doc of [
    { result: {
      'lbry://@Odysee': {
        claim_id: claim, value_type: 'channel', name: '@Odysee' },
      meta: [{ error: 'gone' }] } },
    { statusCode: 500, result: {
      'lbry://@Odysee': {
        claim_id: claim, value_type: 'channel', name: '@Odysee' } } }
  ]) {
    const report = await run(parseArgs([]),
      fetchFor({ result: { items: [] } }, doc))
    assert.equal(report.verdict.odysee.resolveOk, false)
    assert.equal(report.verdict.odysee.channelPageOk, null)
  }
})

test('split, encoded, and weak-label secrets do not survive', async () => {
  for (const title of [
    't-o-k-e-n=planted-split',
    'a-p-i-k-e-y=planted-split-api',
    'tok&#101;n=planted-entity-letter',
    'token&#32;planted-entity-space',
    'toke\u0301n=planted-combining',
    'access_token%3Dplanted-percent',
    'refresh_token%253Dplanted-double-percent',
    'hmac=planted-hmac',
    'private=planted-private',
    'verification=planted-verification',
    'pass phrase: planted-phrase horse',
    'webhook url: https://example.invalid/planted-webhook',
    'login link: https://example.invalid/planted-login',
    'connection string: planted-connection',
    'credential is planted-credential horse',
    'https://example.invalid/password/planted-path',
    'https://example.invalid/activate/planted-activate'
  ]) {
    const html = '<article class="video-item ">' +
      '<a href="/v1abc-x.html"></a>' +
      `<h3 class="video-item--title">${title}</h3>` +
      '<a href="/c/Example">E</a></article>'
    assert.ok(!countRumbleSearchResults(html).firstTitle
      .includes('planted'), title)
  }
  // A weak label with only a space after it is a title word.
  const plain = '<article class="video-item ">' +
    '<a href="/v1abc-x.html"></a>' +
    '<h3 class="video-item--title">Private Dance</h3></article>'
  assert.equal(countRumbleSearchResults(plain).firstTitle,
    'Private Dance')

  // A credential set as a cookie name, and one pasted as the
  // Odysee channel, are echoed redacted, never as given.
  const fetchImpl = async (url, options = {}) => {
    url = String(url)
    if (url.includes('/search/video') && !options.headers?.Cookie) {
      return new Response('', {
        status: 302,
        headers: {
          location: url,
          'set-cookie': 'ghp_' + 'A'.repeat(36) + '=1; Path=/'
        }
      })
    }
    if (url.includes('rumble.com')) {
      return new Response(
        '<article class="video-item"><a href="/v1abc-x.html"></a>' +
        '<a href="/c/chan"></a></article>',
        { headers: { 'content-type': 'text/html' } })
    }
    if (url.includes('lighthouse')) return Response.json([])
    return Response.json({ error: { message: 'no' } })
  }
  const report = await run(
    parseArgs(['--odysee-channel', '@token=planted-channel']),
    fetchImpl)
  assert.ok(!JSON.stringify(report).includes('ghp_'))
  assert.ok(!JSON.stringify(report).includes('planted-channel'))
})
