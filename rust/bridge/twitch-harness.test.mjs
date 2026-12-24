// Offline tests for the Twitch channel load-more cursor page in
// twitch-harness.mjs against a mock fetch. No network, no account:
// only the public Client-ID header the app itself sends, no
// Authorization, no cookies. Fetch tier only, passed always false.

import assert from 'node:assert/strict'
import { spawnSync } from 'node:child_process'
import { dirname, join } from 'node:path'
import test from 'node:test'
import { fileURLToPath } from 'node:url'

import {
  checkChannelLoadMore,
  harnessOk,
  isValidCursor,
  nextCursor,
  runRequest
} from './twitch-harness.mjs'

const harness = join(dirname(fileURLToPath(import.meta.url)), 'twitch-harness.mjs')

function mockFetch (connection, init, extra = {}) {
  const seen = []
  const fetchImpl = async (url, options = {}) => {
    seen.push({ url, options })
    return Response.json(
      { data: { user: { login: 'somechannel', videos: connection, clips: connection } }, ...extra },
      init
    )
  }
  return { fetchImpl, seen }
}

const page = (hasNextPage, cursors) => ({
  pageInfo: { hasNextPage },
  edges: cursors.map((cursor, i) => ({ cursor, node: { id: `id-${i}` } }))
})

test('clean load-more page is fetch tier only, passed stays false', async () => {
  const { fetchImpl, seen } = mockFetch(page(true, ['first', 'last|:=+/.-_1']))
  const result = await checkChannelLoadMore('somechannel', 'prev-cursor', fetchImpl)
  assert.equal(result.tier, 'fetch')
  assert.equal(result.passed, false)
  assert.equal(result.ok, true)
  assert.equal(result.items, 2)
  assert.equal(result.nextCursor, 'last|:=+/.-_1')
  assert.equal(result.error, null)

  assert.equal(seen.length, 1)
  const { url, options } = seen[0]
  assert.equal(url, 'https://gql.twitch.tv/gql')
  assert.equal(options.credentials, 'omit')
  // A redirect is never followed with the GraphQL body and
  // Client-ID header to another host.
  assert.equal(options.redirect, 'manual')
  assert.deepEqual(Object.keys(options.headers).sort(), ['Client-ID', 'Content-Type'])
  const body = JSON.parse(options.body)
  assert.deepEqual(body.variables, { login: 'somechannel', cursor: 'prev-cursor' })
  assert.ok(body.query.includes('videos(first: 30, after: $cursor, sort: TIME)'))
  assert.ok(body.query.includes('pageInfo { hasNextPage }'))
  assert.ok(!body.query.includes('prev-cursor'))
})

test('clips load-more uses the clips list; last page has no next cursor', async () => {
  const { fetchImpl, seen } = mockFetch(page(false, ['only']))
  const result = await checkChannelLoadMore('somechannel', 'prev', fetchImpl, true)
  assert.equal(result.ok, true)
  assert.equal(result.passed, false)
  assert.equal(result.nextCursor, null)
  assert.ok(JSON.parse(seen[0].options.body).query.includes(
    'clips(first: 30, after: $cursor, criteria: { period: ALL_TIME, sort: VIEWS_DESC })'
  ))
})

test('invalid cursor never reaches the network; errors are not passes', async () => {
  for (const cursor of ['', 'has space', 'a'.repeat(301), null]) {
    assert.equal(isValidCursor(cursor), false)
    const { fetchImpl, seen } = mockFetch(page(true, ['x']))
    const result = await checkChannelLoadMore('somechannel', cursor, fetchImpl)
    assert.deepEqual(
      [result.ok, result.passed, result.tier, result.nextCursor, seen.length],
      [false, false, 'fetch', null, 0]
    )
  }
  // next_cursor in twitch_platform.rs: only exact true continues.
  assert.equal(nextCursor(page('true', ['x'])), null)
  assert.equal(nextCursor(page(true, ['has space'])), null)
  assert.equal(nextCursor(null), null)

  const { fetchImpl } = mockFetch(page(true, ['x']), { status: 500 })
  const failed = await checkChannelLoadMore('somechannel', 'prev', fetchImpl)
  assert.deepEqual(
    [failed.ok, failed.passed, failed.httpStatus, failed.nextCursor],
    [false, false, 500, null]
  )
})

test('empty nodes and GraphQL errors are not a clean page', async () => {
  const empty = {
    pageInfo: { hasNextPage: true },
    edges: [{ cursor: 'x', node: {} }, { cursor: 'y', node: null }]
  }
  const { fetchImpl } = mockFetch(empty)
  const result = await checkChannelLoadMore('somechannel', 'prev', fetchImpl)
  assert.deepEqual([result.ok, result.items, result.nextCursor], [false, 0, null])

  const errored = mockFetch(page(true, ['x']), undefined, {
    errors: [{ message: 'integrity check failed token=planted-value ' +
      'password is planted-pw client_id=planted-cid ' +
      'Authorization: Basic planted-basic api key: planted-key ' +
      'token: is planted-tok secret key is planted-secret ' +
      'Authorization: Token planted-auth Cookie: a=x; b=planted-cookie ' +
      'https://user:planted-pass@example.invalid/?code=planted-code' +
      '&key=planted-key&sig=planted-sig nonce=planted-nonce ' +
      'eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxIn0.planted-jwt ' +
      'code: planted-bare seed phrase planted-sp1 planted-sp2 ' +
      'password: "planted-q1 planted-q2' }]
  })
  const failed = await checkChannelLoadMore(
    'somechannel', 'prev', errored.fetchImpl)
  assert.deepEqual([failed.ok, failed.nextCursor], [false, null])
  assert.match(failed.graphqlErrors[0], /integrity/)
  assert.ok(!failed.graphqlErrors[0].includes('planted'),
    failed.graphqlErrors[0])

  // A malformed errors field beside a clean page still vetoes.
  const malformed = mockFetch(page(true, ['x']), undefined, {
    errors: 'integrity check failed'
  })
  const vetoed = await checkChannelLoadMore(
    'somechannel', 'prev', malformed.fetchImpl)
  assert.deepEqual([vetoed.ok, vetoed.nextCursor], [false, null])

  // A clean page for a different user is not this channel's proof.
  const wrongUser = async () => Response.json({ data: { user: {
    login: 'someoneelse',
    videos: page(false, ['x'])
  } } })
  const wrong = await checkChannelLoadMore('somechannel', 'prev', wrongUser)
  assert.deepEqual([wrong.ok, wrong.passed, wrong.nextCursor],
    [false, false, null])
})

test('verdict requires the channel route; bad arguments exit 2 offline', () => {
  const home = [
    { name: 'home-streams', httpStatus: 200, items: 30, graphqlErrors: [] },
    { name: 'home-games', httpStatus: 200, items: 100, graphqlErrors: [] }
  ]
  // Home lists alone never pass: the channel route was skipped.
  assert.equal(harnessOk(home), false)
  // A channel answer alone never passes either: the home lists
  // are part of the verdict, not optional decoration.
  assert.equal(harnessOk([{
    name: 'channel:somechannel', httpStatus: 200, items: 0,
    found: true, graphqlErrors: []
  }]), false)
  assert.equal(harnessOk([home[0], {
    name: 'channel:somechannel', httpStatus: 200, items: 0,
    found: true, graphqlErrors: []
  }]), false)
  assert.equal(harnessOk([...home, {
    name: 'channel:somechannel', httpStatus: 200, items: 0,
    found: true, graphqlErrors: []
  }]), true)
  assert.equal(harnessOk([...home, {
    name: 'channel:somechannel', httpStatus: 200, items: 3,
    found: false, graphqlErrors: []
  }]), false)

  for (const argv of [['--bogus'], ['--login'], ['--login', 'has space']]) {
    const run = spawnSync(process.execPath, [harness, ...argv],
      { encoding: 'utf8' })
    assert.equal(run.status, 2, argv.join(' '))
  }
  // A pasted credential in place of an option is never echoed.
  const planted = spawnSync(process.execPath,
    [harness, '--planted-secret'], { encoding: 'utf8' })
  assert.equal(planted.status, 2)
  assert.ok(!planted.stderr.includes('planted'))
  const dry = spawnSync(process.execPath,
    [harness, '--dry-run', '--login', 'somechannel'], { encoding: 'utf8' })
  assert.equal(dry.status, 0, dry.stderr)
  assert.match(dry.stdout, /channel:somechannel/)
})

test('oversized body and error floods are bounded, never ok', async () => {
  const oversized = async () => new Response('x'.repeat(8 * 1024 * 1024 + 1))
  const big = await checkChannelLoadMore('somechannel', 'prev', oversized)
  assert.deepEqual([big.ok, big.passed, big.error, big.nextCursor],
    [false, false, 'response too large', null])

  const flood = async () => Response.json({
    data: { user: { login: 'somechannel', videos: { edges: [] } } },
    errors: Array.from({ length: 25 }, (_, i) => ({
      message: `error ${i} ${'y'.repeat(500)}`
    }))
  })
  const flooded = await checkChannelLoadMore('somechannel', 'prev', flood)
  assert.equal(flooded.ok, false)
  assert.equal(flooded.graphqlErrors.length, 10)
  assert.ok(flooded.graphqlErrors.every(message => message.length <= 200))
})

test('non-scalar sample fields are dropped, never echoed', async () => {
  // A broken or hostile answer can put an object in a title,
  // login, or count slot; the report sample is scalars only.
  const home = await runRequest(
    { name: 'home-streams', client: 'tv', url: 'https://gql.twitch.tv/gql', headers: {}, body: {} },
    async () => Response.json({ data: { streams: { edges: [{ node: {
      id: '1',
      title: { token: 'planted-title' },
      viewersCount: { value: 'planted-count' },
      broadcaster: { login: ['planted-login'] },
      game: { displayName: 'Game' }
    } }] } } }))
  const { data: _homeData, ...homeReport } = home
  assert.deepEqual(homeReport.sample,
    { login: null, title: null, viewersCount: null, game: 'Game' })
  assert.ok(!JSON.stringify(homeReport).includes('planted'))

  const channel = await runRequest(
    { name: 'channel:somechannel', client: 'tv', url: 'https://gql.twitch.tv/gql', headers: {}, body: {} },
    async () => Response.json({ data: { user: {
      login: 'somechannel',
      followers: { totalCount: { value: 'planted-followers' } },
      videos: { edges: [] }
    } } }))
  const { data: _channelData, ...channelReport } = channel
  assert.equal(channelReport.followers, null)
  assert.ok(!JSON.stringify(channelReport).includes('planted'))
})

test('duplicate nodes, invalid login, and secret shapes fail closed', async () => {
  const dupes = {
    pageInfo: { hasNextPage: false },
    edges: [
      { cursor: 'a', node: { id: '1' } },
      { cursor: 'b', node: { id: '1' } },
      { cursor: 'c', node: { id: 'has space' } }
    ]
  }
  const { fetchImpl } = mockFetch(dupes)
  const result = await checkChannelLoadMore('somechannel', 'prev', fetchImpl)
  assert.deepEqual([result.ok, result.items], [true, 1])

  let fetched = false
  const invalid = await checkChannelLoadMore(
    'planted-secret', 'prev', async () => { fetched = true })
  assert.deepEqual([invalid.ok, fetched], [false, false])
  assert.ok(!JSON.stringify(invalid).includes('planted'))

  const home = await runRequest(
    { name: 'home-streams', client: 'tv', url: 'https://gql.twitch.tv/gql', headers: {}, body: {} },
    async () => Response.json({ data: { streams: { edges: [{ node: {
      id: '1',
      title: 'session_id=planted-session deviceCode=planted-device ' +
        'verification_code=planted-code passwd=planted-passwd',
      broadcaster: { login: 'somechannel' }
    } }] } } }))
  assert.ok(!JSON.stringify(home.sample).includes('planted'))

  const dry = spawnSync(process.execPath,
    [harness, '--dry-run', '--search', 'planted-query'],
    { encoding: 'utf8' })
  assert.equal(dry.status, 0, dry.stderr)
  assert.ok(!dry.stdout.includes('planted'))
})

test('singular errors, errored nodes, and id-less channels do not pass', async () => {
  const home = await runRequest(
    { name: 'home-streams', client: 'tv', url: 'https://gql.twitch.tv/gql', headers: {}, body: {} },
    async () => Response.json({
      error: { message: 'boom password: "planted horse"' },
      data: { streams: { edges: [
        { node: { id: '1', title: 'Bearer: planted-bearer' } },
        { node: { id: '2', status: 'failed' } },
        { node: { id: '0' } }
      ] } }
    }))
  assert.equal(home.items, 1)
  assert.equal(home.graphqlErrors.length, 1)
  assert.ok(!JSON.stringify(home.sample).includes('planted'))
  assert.ok(!home.graphqlErrors[0].includes('planted'))
  assert.equal(harnessOk([
    { name: 'home-streams', httpStatus: 200, items: home.items,
      graphqlErrors: home.graphqlErrors },
    { name: 'home-games', httpStatus: 200, items: 1, graphqlErrors: [] },
    { name: 'channel:somechannel', httpStatus: 200, items: 0,
      found: true, graphqlErrors: [] }
  ]), false)
  // An unknown result name is not evidence either.
  assert.equal(harnessOk([
    { name: 'home-streams', httpStatus: 200, items: 1, graphqlErrors: [] },
    { name: 'home-games', httpStatus: 200, items: 1, graphqlErrors: [] },
    { name: 'channel:somechannel', httpStatus: 200, items: 0,
      found: true, graphqlErrors: [] },
    { name: 'mystery', httpStatus: 200, items: 1, graphqlErrors: [] }
  ]), false)

  // A login echoed back without a valid user id is not found.
  const channel = await runRequest(
    { name: 'channel:somechannel', client: 'tv', url: 'https://gql.twitch.tv/gql', headers: {}, body: {} },
    async () => Response.json({ data: { user: {
      login: 'somechannel', videos: { edges: [] }
    } } }))
  assert.equal(channel.found, false)
})

test('normalized error claims and console-shaped secrets veto', async () => {
  // A node carrying a normalized error claim, a failure status
  // phrase, or a string-false ok is not an item.
  for (const node of [
    { id: '1', 'ｅｒｒｏｒ': 'gone' },
    { id: '1', status: 'denied by server' },
    { id: '1', ok: 'false' },
    { id: '1', failed: true },
    { id: '1', '3rr0r': 'gone' },
    { id: '1', rorre: 'gone' },
    { id: '1', st4tus: 'f41led' },
    { id: '1', sutats: 'deliaf' },
    { id: '1', ok: 'f41se' },
    { id: '1', f41led: true },
    { id: '1', deliaf: true },
    { id: '1', ['\ua731\u1d1b\u1d00\u1d1b\u1d1c\ua731']: 'failed' },
    { id: '1', status: '\ua730\u1d00\u026a\u029f\u1d07\u1d05' },
    { id: '1', ['\u{1f1ea}\u{1f1f7}\u{1f1f7}\u{1f1f4}\u{1f1f7}']: 'gone' }
  ]) {
    const { fetchImpl } = mockFetch({
      pageInfo: { hasNextPage: true },
      edges: [{ cursor: 'x', node }]
    })
    const result = await checkChannelLoadMore(
      'somechannel', 'prev', fetchImpl)
    assert.deepEqual([result.ok, result.items], [false, 0],
      JSON.stringify(node))
  }
  // GraphQL errors under a fullwidth key veto, and their text
  // gets the desktop console redaction (arrow separator,
  // dotted label, stream key).
  const { fetchImpl } = mockFetch(page(true, ['x']), undefined, {
    'Ｅｒｒｏｒｓ': [{ message: 'token -> planted-arrow ' +
      'client.id=planted-dot live_123456_planted-live ' +
      't0k3n=planted-leet nekot=planted-reversed ' +
      '\u1d1b\u1d0f\u1d0b\u1d07\u0274=planted-smallcaps ' +
      '\u{1f143}\u{1f13e}\u{1f13a}\u{1f134}\u{1f13d}=planted-squared ' +
      '\u{1f1f9}\u{1f1f4}\u{1f1f0}\u{1f1ea}\u{1f1f3}=planted-regional' }]
  })
  const vetoed = await checkChannelLoadMore(
    'somechannel', 'prev', fetchImpl)
  assert.equal(vetoed.ok, false)
  assert.equal(vetoed.graphqlErrors.length, 1)
  assert.ok(!vetoed.graphqlErrors[0].includes('planted'),
    vetoed.graphqlErrors[0])
})
