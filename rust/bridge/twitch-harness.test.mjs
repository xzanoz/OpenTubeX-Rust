// Offline tests for the Twitch channel load-more cursor page in
// twitch-harness.mjs against a mock fetch. No network, no account:
// only the public Client-ID header the app itself sends, no
// Authorization, no cookies. Fetch tier only, passed always false.

import assert from 'node:assert/strict'
import test from 'node:test'

import { checkChannelLoadMore, isValidCursor, nextCursor } from './twitch-harness.mjs'

function mockFetch (connection, init) {
  const seen = []
  const fetchImpl = async (url, options = {}) => {
    seen.push({ url, options })
    return Response.json(
      { data: { user: { videos: connection, clips: connection } } },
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
  assert.deepEqual([failed.ok, failed.passed, failed.httpStatus], [false, false, 500])
})
