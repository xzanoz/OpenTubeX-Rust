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
  nextCursor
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
  edges: cursors.map((cursor) => ({ cursor, node: { id: cursor } }))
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
      'token: is planted-tok secret key is planted-secret' }]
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
