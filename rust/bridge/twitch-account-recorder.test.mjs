// Offline tests for twitch-account-recorder.mjs: fixture
// snapshots only, no network, no account. A clean fixture still
// records passed false; only complete live evidence passes, and
// planted token/secret values never reach the report.

import assert from 'node:assert/strict'
import { spawnSync } from 'node:child_process'
import { existsSync, mkdtempSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { dirname, join } from 'node:path'
import test from 'node:test'
import { fileURLToPath } from 'node:url'

import { recordTwitchAccountEvidence } from './twitch-account-recorder.mjs'

const recorder = join(
  dirname(fileURLToPath(import.meta.url)), 'twitch-account-recorder.mjs')

const complete = (extra = {}) => ({
  capturedAt: new Date().toISOString(),
  signIn: {
    method: 'device-code',
    status: 'signed-in',
    user: { id: '123', login: 'someuser' }
  },
  chat: { status: 'sent', messages: [{ id: 'msg-1' }] },
  redeem: { status: 'redeemed', redemptions: [{ id: 'red-1' }] },
  follow: { status: 'following', follows: [{ id: '456' }] },
  ...extra
})

test('clean fixture records every section ok but passed stays false', () => {
  const report = recordTwitchAccountEvidence(complete())
  assert.equal(report.passed, false)
  assert.equal(report.verdict, 'manual-pending')
  assert.equal(report.evidenceTier, 'fixture')
  for (const section of Object.values(report.sections)) {
    assert.deepEqual([section.ok, section.items, section.reason], [true, 1, null])
  }
  assert.equal(report.sections.signIn.login, 'someuser')
})

test('complete live evidence passes; any gap keeps passed false', () => {
  const live = recordTwitchAccountEvidence(complete({ live: true }))
  assert.deepEqual(
    [live.passed, live.verdict, live.evidenceTier],
    [true, 'account-half-passed', 'live'])

  const noTime = recordTwitchAccountEvidence(
    complete({ live: true, capturedAt: 'not a date' }))
  assert.deepEqual(
    [noTime.passed, noTime.evidenceTier, noTime.capturedAt],
    [false, 'live-incomplete', null])

  const missing = complete({ live: true })
  delete missing.follow
  const report = recordTwitchAccountEvidence(missing)
  assert.equal(report.passed, false)
  assert.deepEqual(
    [report.sections.follow.ok, report.sections.follow.reason],
    [false, 'section missing'])
})

test('items without an id do not count; duplicates count once', () => {
  const report = recordTwitchAccountEvidence(complete({
    live: true,
    chat: { status: 'sent', messages: [{ text: 'hello' }, { id: '' }] },
    redeem: { status: 'redeemed', redemptions: [{ rewardId: 'rew-1' }] },
    follow: {
      status: 'following',
      follows: [{ login: 'somechannel' }, { id: '456' }, { id: '456' }]
    }
  }))
  assert.equal(report.passed, false)
  assert.deepEqual(
    [report.sections.chat.ok, report.sections.chat.items], [false, 0])
  assert.deepEqual(
    [report.sections.redeem.ok, report.sections.redeem.items], [false, 0])
  assert.deepEqual(
    [report.sections.follow.ok, report.sections.follow.items], [true, 1])
})

test('denied sign-in, wrong method, and errors veto their section', () => {
  const denied = recordTwitchAccountEvidence(complete({
    signIn: {
      method: 'device-code', status: 'denied',
      user: { id: '123', login: 'someuser' }
    }
  }))
  assert.deepEqual(
    [denied.sections.signIn.ok, denied.sections.signIn.status],
    [false, 'not-success'])

  const password = recordTwitchAccountEvidence(complete({
    signIn: {
      method: 'password', status: 'signed-in',
      user: { id: '123', login: 'someuser' }
    }
  }))
  assert.deepEqual(
    [password.sections.signIn.ok, password.sections.signIn.method],
    [false, null])

  const errored = recordTwitchAccountEvidence(complete({
    chat: {
      status: 'sent',
      messages: [{ id: 'msg-1' }],
      error: 'send failed'
    }
  }))
  assert.deepEqual(
    [errored.sections.chat.ok, errored.sections.chat.reason],
    [false, 'error reported'])
})

test('token and secret values never reach the report', () => {
  const snapshot = complete({ live: true })
  snapshot.signIn.accessToken = 'planted-access-token'
  snapshot.signIn.refreshToken = 'planted-refresh-token'
  snapshot.signIn.deviceCode = 'planted-device-code'
  snapshot.chat.error = 'failed with planted-access-token inside'
  snapshot.redeem.clientSecret = 'planted-client-secret'
  const report = recordTwitchAccountEvidence(snapshot)
  const text = JSON.stringify(report)
  for (const planted of [
    'planted-access-token', 'planted-refresh-token',
    'planted-device-code', 'planted-client-secret'
  ]) {
    assert.ok(!text.includes(planted), planted)
  }
  assert.equal(report.secretsDropped, 4)
  assert.equal(report.passed, false)
})

test('secret-shaped fields anywhere are dropped, never echoed', () => {
  const snapshot = complete({ live: true })
  // Alternate spellings, nested containers, and item-level fields:
  // the whitelist report must carry none of them, only the count.
  snapshot.auth = {
    access_token: 'planted-a',
    nested: [{ Authorization: 'Bearer planted-b' }],
    cookie: 'planted-c'
  }
  snapshot.chat.messages[0].refresh_token = 'planted-d'
  snapshot.chat.token = ''
  snapshot.redeem.redemptions[0].password = 'planted-e'
  snapshot.follow.follows[0].user_code = 'planted-f'
  snapshot.signIn.user.device_code = 'planted-g'
  snapshot.client_secret = { value: 'planted-h' }
  snapshot.client_id = 'planted-h'
  snapshot.follow.clientId = 'planted-i'
  snapshot.self = snapshot
  const report = recordTwitchAccountEvidence(snapshot)
  const text = JSON.stringify(report)
  assert.ok(!text.includes('planted-'), text)
  // The auth container itself is secret-shaped, beside its fields.
  assert.equal(report.secretsDropped, 11)
  // Dropping secrets is not a veto: the evidence itself is clean.
  assert.equal(report.passed, true)

  // A secret smuggled through a whitelisted field fails validation
  // instead of riding into the report.
  const smuggled = recordTwitchAccountEvidence(complete({
    live: true,
    signIn: {
      method: 'device-code', status: 'signed-in',
      user: { id: '123', login: 'planted login!' }
    },
    chat: {
      status: 'sent token=planted-i',
      messages: [{ id: 'planted.token.value' }]
    }
  }))
  assert.ok(!JSON.stringify(smuggled).includes('planted'))
  assert.equal(smuggled.sections.signIn.login, null)
  assert.deepEqual(
    [smuggled.sections.chat.ok, smuggled.sections.chat.status,
      smuggled.sections.chat.items],
    [false, 'not-success', 0])
  assert.equal(smuggled.passed, false)
})

test('malformed ids are no id; truthy live is not live evidence', () => {
  const badIds = [null, 0, -1, 1.5, 2 ** 53, true, {}, [],
    'a b', 'a.b.c', 'x'.repeat(65)]
  const report = recordTwitchAccountEvidence(complete({
    live: true,
    signIn: {
      method: 'device-code', status: 'signed-in',
      user: { login: 'someuser' }
    },
    chat: {
      status: 'sent',
      messages: [...badIds.map(id => ({ id })), 'msg-9', null]
    },
    redeem: { status: 'redeemed', redemptions: badIds.map(id => ({ id })) },
    follow: { status: 'following', follows: badIds.map(id => ({ id })) }
  }))
  assert.equal(report.passed, false)
  for (const section of Object.values(report.sections)) {
    assert.deepEqual([section.ok, section.items], [false, 0])
  }
  assert.equal(report.sections.chat.reason, 'no item with an id')
  assert.equal(report.sections.signIn.reason, 'no signed-in user id')

  // A valid fallback id key still counts when the primary is junk.
  const fallback = recordTwitchAccountEvidence(complete({
    chat: {
      status: 'sent',
      messages: [{ id: 'bad id!', messageId: 'msg-2' }, { messageId: 'msg-2' }]
    }
  }))
  assert.deepEqual(
    [fallback.sections.chat.ok, fallback.sections.chat.ids],
    [true, ['msg-2']])

  // Only boolean true is a live capture; a clean fixture with a
  // truthy stand-in stays fixture-tier and passed false.
  for (const live of ['true', 1, 'yes']) {
    const fixture = recordTwitchAccountEvidence(complete({ live }))
    assert.deepEqual(
      [fixture.passed, fixture.verdict, fixture.evidenceTier],
      [false, 'manual-pending', 'fixture'], String(live))
  }
  for (const snapshot of [null, [], 'planted-token', 42]) {
    const empty = recordTwitchAccountEvidence(snapshot)
    assert.deepEqual([empty.passed, empty.secretsDropped], [false, 0])
    assert.ok(!JSON.stringify(empty).includes('planted'))
  }
})

test('item-level errors veto; future capture and secret keys do not pass', () => {
  const itemError = recordTwitchAccountEvidence(complete({
    live: true,
    chat: { status: 'sent', messages: [{ id: 'msg-1', error: 'send failed' }] },
    redeem: { status: 'redeemed', redemptions: [{ id: 'red-1', errors: ['no'] }] },
    signIn: {
      method: 'device-code', status: 'signed-in',
      user: { id: '123', login: 'someuser', error: 'denied' }
    }
  }))
  assert.equal(itemError.passed, false)
  for (const name of ['signIn', 'chat', 'redeem']) {
    assert.deepEqual(
      [itemError.sections[name].ok, itemError.sections[name].reason],
      [false, 'error reported'], name)
  }
  const future = recordTwitchAccountEvidence(complete({
    live: true, capturedAt: '2999-01-01T00:00:00Z'
  }))
  assert.deepEqual([future.passed, future.capturedAt], [false, null])
  const keyed = complete({ live: true })
  keyed.apiKey = 'planted-api-key'
  keyed.sessionId = 'planted-session'
  keyed.credential = 'planted-credential'
  const report = recordTwitchAccountEvidence(keyed)
  assert.equal(report.secretsDropped, 3)
  assert.ok(!JSON.stringify(report).includes('planted-'))
})

test('CLI records a snapshot file and stdin; bad input exits 2', () => {
  const dir = mkdtempSync(join(tmpdir(), 'twitch-recorder-'))
  const file = join(dir, 'snapshot.json')
  writeFileSync(file, JSON.stringify(complete({ live: true })))
  const run = spawnSync(process.execPath, [recorder, file],
    { encoding: 'utf8' })
  assert.equal(run.status, 0, run.stderr)
  assert.equal(JSON.parse(run.stdout).passed, true)

  const fixture = spawnSync(process.execPath, [recorder, '-'], {
    encoding: 'utf8',
    input: JSON.stringify(complete())
  })
  assert.equal(fixture.status, 1, fixture.stderr)
  assert.equal(JSON.parse(fixture.stdout).passed, false)

  for (const argv of [[], ['--bogus', 'extra'], [join(dir, 'absent.json')]]) {
    const bad = spawnSync(process.execPath, [recorder, ...argv],
      { encoding: 'utf8' })
    assert.equal(bad.status, 2, argv.join(' '))
  }
  const notJson = spawnSync(process.execPath, [recorder, '-'], {
    encoding: 'utf8',
    input: 'planted-access-token is not json'
  })
  assert.equal(notJson.status, 2)
  assert.ok(!notJson.stderr.includes('planted-access-token'))
  assert.ok(!notJson.stdout.includes('planted-access-token'))
})

test('console skeleton placeholders stay manual-pending until filled', () => {
  // Exactly what the console finish() prints: live, success
  // statuses from state, identity ids empty, no secret fields.
  const skeleton = {
    live: true,
    capturedAt: new Date().toISOString(),
    signIn: { method: 'device-code', status: 'signed-in', user: { id: '' } },
    chat: { status: 'sent', messages: [{ id: '' }] },
    redeem: { status: 'redeemed', redemptions: [{ id: '' }] },
    follow: { status: 'following', follows: [{ id: '' }] }
  }
  const report = recordTwitchAccountEvidence(skeleton)
  assert.deepEqual(
    [report.passed, report.verdict, report.evidenceTier, report.secretsDropped],
    [false, 'manual-pending', 'live-incomplete', 0])
  for (const section of Object.values(report.sections)) {
    assert.deepEqual([section.ok, section.items, section.reason],
      [false, 0, 'identity placeholder empty'])
  }

  // The console JSON wrapping the skeleton records the same,
  // and nothing in the wrapper (state log, planted fields) is
  // read as evidence or echoed.
  const wrapped = recordTwitchAccountEvidence({
    kind: 'opentubex-twitch-account-desktop-session',
    tokenRecorded: false,
    accessToken: 'planted-wrapper-token',
    events: [{ signedIn: true }],
    recorderSnapshot: skeleton
  })
  assert.deepEqual([wrapped.passed, wrapped.verdict, wrapped.secretsDropped],
    [false, 'manual-pending', 0])
  assert.ok(!JSON.stringify(wrapped).includes('planted-wrapper-token'))

  // A human filling the placeholders from the screen is the
  // only step left; then the same skeleton passes.
  const filled = structuredClone(skeleton)
  filled.signIn.user.id = '123'
  filled.chat.messages[0].id = 'msg-1'
  filled.redeem.redemptions[0].id = 'red-1'
  filled.follow.follows[0].id = '456'
  assert.equal(recordTwitchAccountEvidence(filled).passed, true)
})

test('a section without a success status is not evidence', () => {
  // A bare follows/messages list, or one whose section claims no
  // status, may predate the session; only the console skeleton's
  // state-derived success status counts, ids notwithstanding.
  const report = recordTwitchAccountEvidence(complete({
    live: true,
    chat: [{ id: 'msg-1' }],
    redeem: { redemptions: [{ id: 'red-1' }] },
    follow: { follows: [{ id: '456' }] }
  }))
  assert.equal(report.passed, false)
  for (const name of ['chat', 'redeem', 'follow']) {
    assert.deepEqual(
      [report.sections[name].ok, report.sections[name].reason,
        report.sections[name].items],
      [false, 'status missing', 1], name)
  }
})

test('contradictory failure fields veto beside a success status', () => {
  const report = recordTwitchAccountEvidence(complete({
    live: true,
    chat: {
      status: 'sent', messages: [{ id: 'msg-1' }], errors: 'send failed'
    },
    redeem: {
      status: 'redeemed',
      redemptions: [{ id: 'red-1', ok: false }]
    },
    follow: {
      status: 'following', follows: [{ id: '456' }], failed: true
    },
    signIn: {
      method: 'device-code', status: 'signed-in', success: false,
      user: { id: '123', login: 'someuser' }
    }
  }))
  assert.equal(report.passed, false)
  for (const section of Object.values(report.sections)) {
    assert.deepEqual([section.ok, section.reason],
      [false, 'error reported'])
  }
})

test('capturedAt must be strict ISO 8601 with a timezone', () => {
  for (const capturedAt of [
    '2026-12-24', 'Dec 24 2026', '2026-12-24T06:00:00',
    '2026-02-30T00:00:00Z', '2026-12-24T25:00:00Z',
    '2026-12-24T06:00:00+08:99', 1766553600000,
    // A fraction longer than toISOString emits would be
    // truncated by the parser, and no timezone has these
    // offsets.
    new Date().toISOString().replace(/Z$/, '123456Z'),
    '2026-12-24T06:00:00+14:01', '2026-12-24T06:00:00-12:01',
    // A stale capture is a replay of an old session.
    new Date(Date.now() - 31 * 24 * 60 * 60_000).toISOString(),
    '1970-01-01T00:00:00Z'
  ]) {
    const report = recordTwitchAccountEvidence(
      complete({ live: true, capturedAt }))
    assert.deepEqual([report.passed, report.capturedAt],
      [false, null], String(capturedAt))
  }
  // The same instant with a numeric offset is the console shape
  // written from another timezone, and still passes.
  const now = new Date()
  const shifted = new Date(now.getTime() + 8 * 60 * 60_000)
    .toISOString().replace(/Z$/, '+08:00')
  const offset = recordTwitchAccountEvidence(
    complete({ live: true, capturedAt: shifted }))
  assert.deepEqual([offset.passed, offset.capturedAt],
    [true, now.toISOString()])
})

test('oversized sections and deep nesting fail closed, never crash', () => {
  const many = recordTwitchAccountEvidence(complete({
    live: true,
    chat: {
      status: 'sent',
      messages: Array.from({ length: 1001 }, (_, i) => ({ id: `msg-${i}` }))
    }
  }))
  assert.deepEqual(
    [many.passed, many.sections.chat.ok, many.sections.chat.reason],
    [false, false, 'too many items'])

  // A secret buried 50k objects deep is counted, not echoed, and
  // the walk does not overflow the stack.
  const snapshot = complete({ live: true })
  let deep = snapshot
  for (let i = 0; i < 50_000; i++) {
    deep.next = {}
    deep = deep.next
  }
  deep['x-api-key'] = 'planted-deep-key'
  deep['device-code'] = 'planted-deep-code'
  const report = recordTwitchAccountEvidence(snapshot)
  assert.equal(report.passed, true)
  assert.equal(report.secretsDropped, 2)
  assert.ok(!JSON.stringify(report).includes('planted-deep'))
})

test('CLI refuses an oversized snapshot without echoing it', () => {
  const planted = 'planted-oversized-token'
  const run = spawnSync(process.execPath, [recorder, '-'], {
    encoding: 'utf8',
    input: JSON.stringify({ live: true, pad: planted.repeat(100_000) })
  })
  assert.equal(run.status, 2)
  assert.match(run.stderr, /snapshot too large/)
  assert.ok(!run.stderr.includes(planted))
  assert.ok(!run.stdout.includes(planted))

  const dir = mkdtempSync(join(tmpdir(), 'twitch-recorder-'))
  const file = join(dir, 'snapshot.json')
  writeFileSync(file, JSON.stringify({ pad: planted.repeat(100_000) }))
  const fromFile = spawnSync(process.execPath, [recorder, file],
    { encoding: 'utf8' })
  assert.equal(fromFile.status, 2)
  assert.match(fromFile.stderr, /snapshot too large/)
  assert.ok(!fromFile.stderr.includes(planted))
})

test('duplicate aliases, second lists, and nested errors do not pass', () => {
  // A clean first alias beside a failed second alias is ambiguous
  // evidence, not a pass.
  const duplicate = complete({ live: true })
  duplicate.chatSend = { status: 'failed', error: 'send failed' }
  const dupReport = recordTwitchAccountEvidence(duplicate)
  assert.deepEqual(
    [dupReport.passed, dupReport.sections.chat.ok,
      dupReport.sections.chat.reason],
    [false, false, 'duplicate section'])

  // An error in the second item list, nested in an item result,
  // or behind a malformed (non-list) list key vetoes its section.
  const secondList = recordTwitchAccountEvidence(complete({
    live: true,
    chat: {
      status: 'sent',
      messages: [{ id: 'msg-1' }],
      sent: [{ id: 'msg-2', error: 'send failed' }]
    }
  }))
  assert.deepEqual(
    [secondList.passed, secondList.sections.chat.reason],
    [false, 'error reported'])

  const nested = recordTwitchAccountEvidence(complete({
    live: true,
    redeem: {
      status: 'redeemed',
      redemptions: [{ id: 'red-1', result: { error: 'denied' } }]
    }
  }))
  assert.deepEqual(
    [nested.passed, nested.sections.redeem.reason],
    [false, 'error reported'])

  const malformed = recordTwitchAccountEvidence(complete({
    live: true,
    chat: { status: 'sent', id: 'msg-1', messages: { id: 'msg-9' } }
  }))
  assert.deepEqual(
    [malformed.passed, malformed.sections.chat.reason],
    [false, 'malformed item list'])

  // The signed-in user's own failed status, a malformed user,
  // and following only yourself are not evidence either.
  const userFailed = recordTwitchAccountEvidence(complete({
    live: true,
    signIn: {
      method: 'device-code', status: 'signed-in',
      user: { id: '123', login: 'someuser', status: 'failed' }
    }
  }))
  assert.deepEqual(
    [userFailed.passed, userFailed.sections.signIn.ok], [false, false])

  const malformedUser = recordTwitchAccountEvidence(complete({
    live: true,
    signIn: {
      method: 'device-code', status: 'signed-in',
      user: 'someuser', userId: '123'
    }
  }))
  assert.deepEqual(
    [malformedUser.passed, malformedUser.sections.signIn.reason],
    [false, 'no signed-in user id'])

  const followSelf = recordTwitchAccountEvidence(complete({
    live: true,
    follow: { status: 'following', follows: [{ userId: '123' }] }
  }))
  assert.deepEqual(
    [followSelf.passed, followSelf.sections.follow.reason],
    [false, 'follow target is the signed-in user'])
})

test('a secret value posing as an id or login is scrubbed, not echoed', () => {
  const snapshot = complete({ live: true })
  snapshot.accessToken = 'planted-secret-as-id'
  snapshot.chat.messages[0].id = 'planted-secret-as-id'
  snapshot.refreshToken = 'someuser'
  const report = recordTwitchAccountEvidence(snapshot)
  assert.equal(report.passed, false)
  assert.deepEqual(
    [report.sections.chat.ok, report.sections.chat.ids,
      report.sections.chat.reason],
    [false, [], 'identity matches a secret field'])
  assert.equal(report.sections.signIn.login, null)
  assert.ok(!JSON.stringify(report).includes('planted-secret-as-id'))
})

test('an unscannable snapshot fails closed; CLI caps a device stream', () => {
  // One huge object must not bypass the scan entry budget: past
  // it the secret scan is incomplete and nothing passes.
  const snapshot = complete({ live: true })
  snapshot.pad = Object.fromEntries(
    Array.from({ length: 100_001 }, (_, i) => [`k${i}`, i]))
  const report = recordTwitchAccountEvidence(snapshot)
  assert.deepEqual(
    [report.passed, report.secretsScanComplete], [false, false])
  // No identity is echoed from a snapshot the scan could not
  // clear, however clean the sections looked.
  for (const section of Object.values(report.sections)) {
    assert.deepEqual([section.ok, section.ids, section.reason],
      [false, [], 'snapshot too large to verify'])
  }
  assert.equal(report.sections.signIn.login, null)
  assert.ok(!JSON.stringify(report).includes('someuser'))

  // A device whose stat size is 0 is still capped by the
  // streamed read, instead of being read without bound.
  if (existsSync('/dev/zero')) {
    const run = spawnSync(process.execPath, [recorder, '/dev/zero'],
      { encoding: 'utf8', timeout: 10_000 })
    assert.equal(run.status, 2)
    assert.match(run.stderr, /snapshot too large/)
  }
})

test('failure fields veto in any casing, nesting, or alias shape', () => {
  for (const mutate of [
    (s) => { s.chat.Error = 'send failed' },
    (s) => { s.chat.FAILED = true },
    (s) => { s.chat.error_code = 500 },
    (s) => { s.redeem.redemptions[0].result = { status: 'failed' } },
    (s) => { s.chat.messages[0].result = { state: 'denied' } },
    (s) => { s.chatSend = 'failed' },
    (s) => {
      s.chat = 'failed'
      s.chatSend = { status: 'sent', messages: [{ id: 'msg-1' }] }
    }
  ]) {
    const snapshot = complete({ live: true })
    mutate(snapshot)
    const report = recordTwitchAccountEvidence(snapshot)
    assert.equal(report.passed, false)
    assert.ok(Object.values(report.sections).some((section) => !section.ok))
  }
  // A zero error code is a success code, not a veto.
  const clean = complete({ live: true })
  clean.chat.errorCode = 0
  assert.equal(recordTwitchAccountEvidence(clean).passed, true)
})

test('secret values in containers and the wrapper are scrubbed', () => {
  for (const mutate of [
    (s) => { s.accessToken = ['msg-1'] },
    (s) => { s.accessToken = { value: 'msg-1' } },
    (s) => { s.auth = 'msg-1' },
    (s) => { s.oauth = 'msg-1' },
    (s) => { s.verificationCode = 'msg-1' }
  ]) {
    const snapshot = complete({ live: true })
    mutate(snapshot)
    const report = recordTwitchAccountEvidence(snapshot)
    assert.deepEqual(
      [report.passed, report.sections.chat.ok, report.sections.chat.ids],
      [false, false, []])
    assert.ok(!JSON.stringify(report).includes('msg-1'))
  }
  // A secret in the console wrapper is not counted as skeleton
  // evidence, but it must not ride out as a skeleton id either.
  const wrapped = recordTwitchAccountEvidence({
    accessToken: 'msg-1',
    recorderSnapshot: complete({ live: true })
  })
  assert.deepEqual(
    [wrapped.passed, wrapped.secretsDropped, wrapped.sections.chat.ids],
    [false, 0, []])
  assert.ok(!JSON.stringify(wrapped).includes('msg-1'))
  // A malformed wrapper, or evidence beside the wrapper, is
  // ambiguous about which snapshot counts: neither is read.
  for (const snapshot of [
    { ...complete({ live: true }), recorderSnapshot: 'failed' },
    { ...complete({ live: true }), recorderSnapshot: complete({ live: true }) }
  ]) {
    const report = recordTwitchAccountEvidence(snapshot)
    assert.equal(report.passed, false)
    assert.equal(report.sections.chat.reason, 'section missing')
  }
})

test('conflicting ids and follow-by-login are not evidence', () => {
  // One item naming two ids does not count, so a follow item
  // cannot hide the signed-in user behind a second id key.
  const conflict = recordTwitchAccountEvidence(complete({
    live: true,
    follow: { status: 'following', follows: [{ id: '456', userId: '123' }] },
    chat: { status: 'sent', messages: [{ id: 'msg-1', messageId: 'msg-2' }] }
  }))
  assert.deepEqual(
    [conflict.passed, conflict.sections.follow.items,
      conflict.sections.chat.items],
    [false, 0, 0])
  // The same id under two keys is one identity and counts.
  const agreed = recordTwitchAccountEvidence(complete({
    live: true,
    follow: { status: 'following', follows: [{ id: '456', channelId: 456 }] }
  }))
  assert.equal(agreed.passed, true)
  assert.deepEqual(agreed.sections.follow.logins, [])

  const signInConflict = complete({ live: true })
  signInConflict.signIn.userId = '999'
  signInConflict.follow.follows = [{ id: '999' }]
  const report = recordTwitchAccountEvidence(signInConflict)
  assert.deepEqual(
    [report.passed, report.sections.signIn.reason],
    [false, 'conflicting user id'])

  // Following only your own login, under another id, is still
  // following yourself; logins compare case-insensitively.
  const followLogin = recordTwitchAccountEvidence(complete({
    live: true,
    follow: {
      status: 'following',
      follows: [{ id: '456', login: 'SomeUser' }]
    }
  }))
  assert.deepEqual(
    [followLogin.passed, followLogin.sections.follow.reason],
    [false, 'follow target is the signed-in user'])
})

test('CLI refuses duplicate JSON keys instead of overwriting', () => {
  const clean = JSON.stringify(complete({ live: true }))
  // A failed chat section overwritten by a clean second key,
  // including through a unicode-escaped spelling of the key.
  for (const input of [
    clean.replace('"chat":',
      '"chat":{"status":"failed","error":"x"},"chat":'),
    clean.replace('"chat":',
      '"\\u0063hat":{"status":"failed"},"chat":')
  ]) {
    const run = spawnSync(process.execPath, [recorder, '-'],
      { encoding: 'utf8', input })
    assert.equal(run.status, 2)
    assert.match(run.stderr, /duplicate keys/)
    assert.ok(!run.stdout.includes('account-half-passed'))
  }
  // Braces and quotes inside string values are not keys.
  const tricky = complete({ live: true })
  tricky.chat.messages[0].text = '{"chat": "failed"}'
  const run = spawnSync(process.execPath, [recorder, '-'],
    { encoding: 'utf8', input: JSON.stringify(tricky) })
  assert.equal(run.status, 0, run.stderr)
  assert.equal(JSON.parse(run.stdout).passed, true)
})

test('a contradictory top-level claim vetoes four clean sections', () => {
  for (const mutate of [
    (s) => { s.error = 'session failed' },
    (s) => { s.passed = false },
    (s) => { s.verdict = 'manual-pending' },
    (s) => { s.verdict = false },
    (s) => { s.evidenceTier = 'fixture' },
    (s) => { s.state = 'signed-out' }
  ]) {
    const snapshot = complete({ live: true })
    mutate(snapshot)
    const report = recordTwitchAccountEvidence(snapshot)
    assert.equal(report.passed, false)
    assert.equal(report.verdict, 'manual-pending')
    // The sections themselves stay ok; the claim above them is
    // what blocks the pass.
    assert.ok(Object.values(report.sections).every((x) => x.ok))
  }
  // The console wrapper legitimately carries passed false and
  // manual-pending around the skeleton; that still passes once
  // the skeleton is complete.
  const wrapped = recordTwitchAccountEvidence({
    passed: false,
    verdict: 'manual-pending',
    errors: [],
    recorderSnapshot: complete({ live: true })
  })
  assert.equal(wrapped.passed, true)
})

test('derived failure fields veto beside a success status', () => {
  for (const mutate of [
    (s) => { s.chat.errorMessage = 'send failed' },
    (s) => { s.chat.hasError = true },
    (s) => { s.chat.errorCount = 1 },
    (s) => { s.chat.success = 'false' },
    (s) => { s.signIn.signedIn = false },
    (s) => { s.follow.following = false },
    (s) => { s.redeem.redemptions[0].complete = false },
    (s) => { s.chat.messages[0].state = 'send-not-confirmed' },
    (s) => { s.follow.follows[0].status = 'already-following' }
  ]) {
    const snapshot = complete({ live: true })
    mutate(snapshot)
    assert.equal(recordTwitchAccountEvidence(snapshot).passed, false)
  }
  // Clean denials are not failure claims.
  const clean = complete({ live: true })
  clean.chat.hasError = false
  clean.chat.errorCount = 0
  clean.chat.errorCode = 'ok'
  assert.equal(recordTwitchAccountEvidence(clean).passed, true)
})

test('signing, csrf, code, and pass secrets are scrubbed as ids', () => {
  for (const key of [
    'signingKey', 'csrf', 'confirmationCode', 'pass', 'signature'
  ]) {
    const snapshot = complete({ live: true })
    snapshot[key] = 'msg-1'
    const report = recordTwitchAccountEvidence(snapshot)
    assert.deepEqual(
      [report.passed, report.sections.chat.ids], [false, []], key)
    assert.ok(!JSON.stringify(report).includes('msg-1'), key)
  }
})

test('conflicting logins are ambiguous identity, case is not', () => {
  const signIn = complete({ live: true })
  signIn.signIn.login = 'otheruser'
  const report = recordTwitchAccountEvidence(signIn)
  assert.deepEqual(
    [report.passed, report.sections.signIn.reason, report.sections.signIn.login],
    [false, 'conflicting user login', null])

  const follow = complete({ live: true })
  follow.follow.follows = [{
    id: '456', login: 'somechannel', channelLogin: 'otherchan'
  }]
  const followReport = recordTwitchAccountEvidence(follow)
  assert.deepEqual(
    [followReport.passed, followReport.sections.follow.items],
    [false, 0])

  // The same login in another case is one identity.
  const cased = complete({ live: true })
  cased.signIn.login = 'SomeUser'
  cased.follow.follows = [{
    id: '456', login: 'SomeChannel', channelLogin: 'somechannel'
  }]
  const casedReport = recordTwitchAccountEvidence(cased)
  assert.equal(casedReport.passed, true)
  assert.deepEqual(casedReport.sections.follow.logins, ['SomeChannel'])
})

test('short secret names and case variants are scrubbed as ids', () => {
  for (const key of [
    'code', 'passcode', 'pinCode', 'authValue', 'key', 'mfa',
    'seed', 'recoveryPhrase'
  ]) {
    const snapshot = complete({ live: true })
    snapshot[key] = 'msg-1'
    const report = recordTwitchAccountEvidence(snapshot)
    assert.deepEqual(
      [report.passed, report.sections.chat.ids], [false, []], key)
    assert.ok(!JSON.stringify(report).includes('msg-1'), key)
  }
  // The same secret in another case, or padded, still matches.
  for (const value of ['MSG-1', ' msg-1 ']) {
    const snapshot = complete({ live: true })
    snapshot.accessToken = value
    const report = recordTwitchAccountEvidence(snapshot)
    assert.deepEqual(
      [report.passed, report.sections.chat.ids], [false, []], value)
  }
  // Near-miss field names are not secrets: an author or a
  // zero error code beside clean evidence still passes.
  const clean = complete({ live: true })
  clean.author = 'msg-1'
  clean.errorCode = 0
  assert.equal(recordTwitchAccountEvidence(clean).passed, true)
})

test('zero claims, failure stamps, and login claims veto', () => {
  for (const mutate of [
    (s) => { s.chat.ok = 0 },
    (s) => { s.chat.success = '0' },
    (s) => { s.chat.hasFailed = true },
    (s) => { s.chat.failedAt = '2026-12-24T00:00:00Z' },
    (s) => { s.chat.exceptionMessage = 'boom' },
    (s) => { s.chat.messages[0].result = { status: 'incomplete' } },
    (s) => { s.chat.messages[0].result = { status: 'send not confirmed' } },
    (s) => { s.signIn.loggedIn = false },
    (s) => { s.signIn.authenticated = false },
    (s) => { s.passed = 0 }
  ]) {
    const snapshot = complete({ live: true })
    mutate(snapshot)
    assert.equal(recordTwitchAccountEvidence(snapshot).passed, false)
  }
})

test('every named user id and login must agree', () => {
  for (const mutate of [
    (s) => { s.signIn.user.userId = '999' },
    (s) => { s.signIn.id = '999' },
    (s) => { s.signIn.user.username = 'otheruser' },
    (s) => { s.signIn.username = 'otheruser' }
  ]) {
    const snapshot = complete({ live: true })
    mutate(snapshot)
    snapshot.follow.follows = [{ id: '999', login: 'otheruser' }]
    const report = recordTwitchAccountEvidence(snapshot)
    assert.equal(report.passed, false)
    assert.equal(report.sections.signIn.ok, false)
  }
  // The same identity under every name still passes.
  const agreed = complete({ live: true })
  agreed.signIn.user.userId = '123'
  agreed.signIn.id = 123
  agreed.signIn.user.username = 'SomeUser'
  assert.equal(recordTwitchAccountEvidence(agreed).passed, true)
})

test('wrapper errors and alias variants beside the skeleton veto', () => {
  for (const wrapper of [
    { error: 'session failed' },
    { errors: [{ message: 'boom' }] },
    { status: 'failed' },
    { Chat: { status: 'failed' } },
    { chat_send: { status: 'sent', messages: [{ id: 'msg-1' }] } }
  ]) {
    const report = recordTwitchAccountEvidence({
      ...wrapper,
      recorderSnapshot: complete({ live: true })
    })
    assert.equal(report.passed, false, JSON.stringify(wrapper))
  }
  // The console's own clean wrapper still passes.
  const clean = recordTwitchAccountEvidence({
    passed: false,
    verdict: 'manual-pending',
    errors: [],
    recorderSnapshot: complete({ live: true })
  })
  assert.equal(clean.passed, true)

  // A casing variant beside the real section is a duplicate
  // claim, and the section itself reports not-ok.
  const snapshot = complete({ live: true })
  snapshot.Chat = { status: 'failed' }
  const report = recordTwitchAccountEvidence(snapshot)
  assert.deepEqual(
    [report.passed, report.sections.chat.ok, report.sections.chat.reason],
    [false, false, 'duplicate section'])
})

test('claim spellings, failure flags, and wrapper labels veto', () => {
  for (const mutate of [
    (s) => { s.chat.success = 'False' },
    (s) => { s.chat.ok = ' no ' },
    (s) => { s.truncated = true },
    (s) => { s.chat.incomplete = true },
    (s) => { s.chat.cancelled = 'yes' },
    (s) => { s.chat.messages[0].result = { status: 'failed.' } },
    (s) => { s.chat.status = 'sent'; s.evidenceTier = 'fixture' },
    // A secret padded past the id length still scrubs the id
    // it equals once trimmed.
    (s) => { s.token = `${' '.repeat(10)}msg-1${' '.repeat(70)}` }
  ]) {
    const snapshot = complete({ live: true })
    mutate(snapshot)
    const report = recordTwitchAccountEvidence(snapshot)
    assert.equal(report.passed, false)
  }
  const padded = complete({ live: true })
  padded.token = `${' '.repeat(10)}msg-1${' '.repeat(70)}`
  assert.ok(!JSON.stringify(
    recordTwitchAccountEvidence(padded)).includes('msg-1'))
  for (const wrapper of [
    { evidenceTier: 'fixture' },
    { truncated: true },
    { ok: false },
    { signedIn: false }
  ]) {
    const report = recordTwitchAccountEvidence({
      passed: false, verdict: 'manual-pending', errors: [],
      ...wrapper,
      recorderSnapshot: complete({ live: true })
    })
    assert.equal(report.passed, false, JSON.stringify(wrapper))
  }
})

test('result claims, junk ids, and wrapper verdicts veto the pass', () => {
  for (const mutate of [
    (s) => { s.chat.result = 'failed' },
    (s) => { s.chat.verdict = 'manual-pending' },
    (s) => { s.chat.evidenceTier = 'fixture' },
    (s) => { s.chat.detail = { state: 'send-failed' } },
    (s) => { s.chat.successful = false },
    (s) => { s.chat.errMsg = 'boom' },
    (s) => { s.chat.notFound = true },
    (s) => { s.chat.messages = [{ id: '0' }] },
    (s) => { s.passkey = 'msg-1' },
    (s) => { s.keystore = 'msg-1' },
  ]) {
    const snapshot = complete({ live: true })
    mutate(snapshot)
    assert.equal(recordTwitchAccountEvidence(snapshot).passed, false)
  }
  // A long secret truncated to id length is still scrubbed.
  const truncated = complete({ live: true })
  truncated.token = 'm'.repeat(64) + 'tail'
  truncated.chat.messages = [{ id: 'm'.repeat(64) }]
  const scrubbed = recordTwitchAccountEvidence(truncated)
  assert.deepEqual(
    [scrubbed.passed, scrubbed.sections.chat.ids], [false, []])
  // A wrapper claiming failed beside a complete skeleton vetoes.
  const wrapped = recordTwitchAccountEvidence({
    recorderSnapshot: complete({ live: true }),
    verdict: 'failed'
  })
  assert.equal(wrapped.passed, false)
})

test('wrapper ending and nested claims veto; phrase words scrub', () => {
  const wrap = (extra) => ({
    passed: false, verdict: 'manual-pending', errors: [],
    ...extra, recorderSnapshot: complete({ live: true })
  })
  // A failure claim nested beside the skeleton, not only at
  // the wrapper's top level, contradicts the pass.
  for (const extra of [
    { session: { error: 'boom' } },
    { session: { passed: false } },
    // The event log's ending is the session: signed back
    // out, unfollowed, never followed, or a chat error
    // still standing each veto a hand-completed skeleton.
    { events: [
      { signedIn: true, followPressed: true, chatError: null },
      { signedOut: true, followPressed: true, chatError: null }] },
    { events: [
      { signedIn: true, followPressed: true, chatError: null },
      { signedIn: true, followPressed: false, chatError: null }] },
    { events: [{ signedIn: true, chatError: null }] },
    { events: [
      { signedIn: true, followPressed: true, chatError: 'failed' }] }
  ]) {
    assert.equal(recordTwitchAccountEvidence(wrap(extra)).passed,
      false, JSON.stringify(extra))
  }
  // History is not the ending: signed out and unpressed
  // before signing in and following, with the chat count
  // rising and the redeemable count falling, still passes.
  assert.equal(recordTwitchAccountEvidence(wrap({
    events: [
      { signedOut: true, followPressed: false, chatError: 'x',
        chatMessages: 2, redeemEnabled: 1 },
      { signedIn: true, followPressed: true, chatError: null,
        chatMessages: 3, redeemEnabled: 0 }]
  })).passed, true)

  // One word of a passphrase posing as a message id is that
  // secret's fragment: scrubbed, and the section not ok.
  const phrase = complete({ live: true, password: 'hunter2 correct horse' })
  phrase.chat.messages = [{ id: 'hunter2' }]
  const scrubbed = recordTwitchAccountEvidence(phrase)
  assert.deepEqual(
    [scrubbed.passed, scrubbed.sections.chat.ids], [false, []])
  assert.ok(!JSON.stringify(scrubbed).includes('hunter2'))
})

test('failure status phrases veto; secret segments scrub', () => {
  // A failure status with words around it is still that
  // failure, nested in a section or beside the skeleton in
  // the wrapper: it vetoes beside otherwise clean evidence.
  for (const mutate of [
    (s) => {
      s.chat.messages.push(
        { id: 'msg-2', result: { status: 'denied by server' } })
    },
    (s) => { s.redeem.redemptions[0].outcome = 'unsuccessful attempt' },
    (s) => { s.signIn.user.state = 'expired token' },
    (s) => { s.follow.follows[0].result = { status: 'pending confirmation' } }
  ]) {
    const snapshot = complete({ live: true })
    mutate(snapshot)
    assert.equal(recordTwitchAccountEvidence(snapshot).passed, false)
  }
  const wrapped = recordTwitchAccountEvidence({
    passed: false, verdict: 'manual-pending', errors: [],
    session: { status: 'denied by server' },
    recorderSnapshot: complete({ live: true })
  })
  assert.equal(wrapped.passed, false)
  // A status merely containing a failure word inside another
  // word is not that failure.
  const clean = complete({ live: true })
  clean.chat.messages[0].result = { status: 'unblocked' }
  assert.equal(recordTwitchAccountEvidence(clean).passed, true)

  // One hyphen or underscore segment of a joined secret
  // posing as an id or login is that secret's fragment:
  // scrubbed, never echoed.
  const byId = complete({ live: true })
  byId.accessToken = 'live-plantedsecret9-tail'
  byId.chat.messages = [{ id: 'plantedsecret9' }]
  const idReport = recordTwitchAccountEvidence(byId)
  assert.deepEqual(
    [idReport.passed, idReport.sections.chat.ids], [false, []])
  assert.ok(!JSON.stringify(idReport).includes('plantedsecret9'))

  const byLogin = complete({ live: true })
  byLogin.accessToken = 'live_plantedsecret9_tail'
  byLogin.signIn.user.login = 'plantedsecret9'
  const loginReport = recordTwitchAccountEvidence(byLogin)
  assert.equal(loginReport.sections.signIn.login, null)
  assert.ok(!JSON.stringify(loginReport).includes('plantedsecret9'))

  // Second-factor names are secret-shaped in any spelling.
  for (const key of ['2faCode', 'twoFactor', 'mfacode']) {
    const snapshot = complete({ live: true })
    snapshot[key] = 'msg-1'
    const report = recordTwitchAccountEvidence(snapshot)
    assert.deepEqual(
      [report.passed, report.sections.chat.ids], [false, []], key)
  }
})

test('live/fixture labels, wrapper ending shapes, new secret shapes veto', () => {
  // A snapshot labelling itself fixture, a dry run, or not
  // live (top level or nested outside the sections)
  // contradicts live:true beside four clean sections.
  for (const extra of [
    { fixture: true }, { dryRun: true }, { isLive: false },
    { meta: { live: false } }, { meta: { simulated: true } },
    { captured_at: '2020-01-01T00:00:00Z' }
  ]) {
    const report = recordTwitchAccountEvidence(
      complete({ live: true, ...extra }))
    assert.equal(report.passed, false, JSON.stringify(extra))
  }
  // The wrapper's ending in a malformed or string-spelled
  // shape is still that ending, not an absent log.
  for (const events of [
    { signedOut: true },
    [{ signedIn: true, followPressed: true },
      { followPressed: 'false' }],
    [{ signedIn: true, followPressed: true },
      { signedOut: 'yes' }]
  ]) {
    const report = recordTwitchAccountEvidence(
      { recorderSnapshot: complete({ live: true }), events })
    assert.equal(report.passed, false, JSON.stringify(events))
  }
  // Verifier/nonce/magic-link values, a secret split into
  // fragments, and a hex spelling are secrets posing as an
  // id: scrubbed, never echoed.
  const cases = [
    { verifier: 'plantedsecret9' },
    { nonce: 'plantedsecret9' },
    { magicLink: 'https://x.example/login?t=plantedsecret9' },
    { token: ['planted', 'secret9'] },
    { token: Buffer.from('plantedsecret9').toString('hex') }
  ]
  for (const extra of cases) {
    const snapshot = complete({ live: true, ...extra })
    snapshot.chat.messages = [{ id: 'plantedsecret9' }]
    const report = recordTwitchAccountEvidence(snapshot)
    assert.deepEqual(
      [report.passed, report.sections.chat.ids], [false, []],
      JSON.stringify(extra))
    assert.ok(!JSON.stringify(report).includes('plantedsecret9'))
  }
  const hexId = complete({ live: true, token: 'plantedsecret9' })
  hexId.chat.messages = [{
    id: Buffer.from('plantedsecret9').toString('hex') }]
  const hexReport = recordTwitchAccountEvidence(hexId)
  assert.deepEqual(
    [hexReport.passed, hexReport.sections.chat.ids], [false, []])
})

test('phase, http code, failed count, is-flag, fixture kind veto', () => {
  // Failure claims in shapes beside the success status veto
  // the section, or the whole pass at the top level.
  for (const mutate of [
    (s) => { s.chat.failedCount = 1 },
    (s) => { s.chat.phase = 'failed' },
    (s) => { s.chat.health = 'error' },
    (s) => { s.chat.httpStatus = 500 },
    (s) => { s.chat.resultCode = '503' },
    (s) => { s.chat.isPending = true },
    (s) => { s.kind = 'fixture' },
    (s) => { s.mode = 'mock' },
    (s) => { s.chat.kind = 'simulated' }
  ]) {
    const snapshot = complete({ live: true })
    mutate(snapshot)
    assert.equal(recordTwitchAccountEvidence(snapshot).passed, false)
  }
  // The same fields clean, and near-miss names, do not veto.
  const clean = complete({ live: true })
  Object.assign(clean.chat, {
    failedCount: 0, phase: 'complete', health: 'ok',
    httpStatus: 200, isPending: false, kind: 'track', mode: 'home'
  })
  assert.equal(recordTwitchAccountEvidence(clean).passed, true)
})

test('stream-key shapes scrub; secret slices and spellings scrub', () => {
  // Credential names a Twitch session actually carries are
  // secret-shaped, so their value posing as a follow id is
  // scrubbed; near-miss names are not secrets.
  for (const key of [
    'streamKey', 'sshKey', 'decryptionKey', 'recoverySeed',
    'userPin', 'channelCode', 'tok\u200ben', 'tok\u200een',
    'tok\u2066en', 'tok\ufe0fen'
  ]) {
    const snapshot = complete({ live: true })
    snapshot[key] = '456'
    const report = recordTwitchAccountEvidence(snapshot)
    assert.deepEqual(
      [report.passed, report.sections.follow.ids], [false, []], key)
  }
  for (const key of ['publicKey', 'monkey', 'keyboard', 'spin']) {
    const snapshot = complete({ live: true })
    snapshot[key] = '456'
    assert.equal(recordTwitchAccountEvidence(snapshot).passed, true, key)
  }
  // A head, tail, joined, or base64 spelling of a secret
  // posing as an id is that secret, not an identity.
  const cases = [
    ['A'.repeat(40) + 'B'.repeat(60), 'A'.repeat(40)],
    ['A'.repeat(60) + 'tailsecret123456', 'tailsecret123456'],
    ['abcd efgh ijkl', 'abcdefghijkl'],
    ['hello-secret', Buffer.from('hello-secret').toString('base64url')]
  ]
  for (const [secret, id] of cases) {
    const snapshot = complete({ live: true, accessToken: secret })
    snapshot.follow.follows = [{ id }]
    const report = recordTwitchAccountEvidence(snapshot)
    assert.deepEqual(
      [report.passed, report.sections.follow.ids], [false, []], id)
    assert.ok(!JSON.stringify(report).includes(id))
  }
})

test('wrapper log present but empty or clickless vetoes the pass', () => {
  const wrap = (extra) => ({
    passed: false, verdict: 'manual-pending', errors: [],
    ...extra, recorderSnapshot: complete({ live: true })
  })
  const events = [
    { signedOut: true, followPressed: false, chatError: null,
      chatMessages: 2, redeemEnabled: 1 },
    { signedIn: true, followPressed: true, chatError: null,
      chatMessages: 3, redeemEnabled: 0 }]
  const clicks = [
    { kind: 'chat-send', disabled: false },
    { kind: 'redeem', disabled: false },
    { kind: 'follow', disabled: false }
  ]
  // The console skeleton only claims its statuses from
  // bracketed enabled clicks in a recorded session, so a
  // present-but-empty log, or clicks missing an enabled
  // chat-send, redeem, or follow, cannot back a pass.
  for (const extra of [
    { events: [], clicks },
    { events, clicks: [] },
    { events, clicks: clicks.slice(0, 2) },
    { events, clicks: [...clicks.slice(0, 2),
      { kind: 'follow', disabled: true }] },
    { events, clicks: 'follow' }
  ]) {
    assert.equal(recordTwitchAccountEvidence(wrap(extra)).passed,
      false, JSON.stringify(extra))
  }
  assert.equal(
    recordTwitchAccountEvidence(wrap({ events, clicks })).passed, true)
})

test('suffix claims, neutral secrets, credential ids, flat logs veto', () => {
  // An error or failure named by suffix, a *Status failure,
  // an invalid/timed-out flag, and an HTTP code under its
  // other names veto beside otherwise clean evidence.
  for (const extra of [
    { chat: { status: 'sent', messages: [{ id: 'msg-1' }],
      chatError: 'send failed' } },
    { chat: { status: 'sent',
      messages: [{ id: 'msg-1', sendStatus: 'failed' }] } },
    { redeem: { status: 'redeemed', redemptions: [{ id: 'red-1' }],
      lastError: 'nope', problem: 'denied' } },
    { follow: { status: 'following', follows: [{ id: '456' }],
      invalid: true } },
    { chat: { status: 'sent', messages: [{ id: 'msg-1' }],
      timedOut: true, httpCode: 500 } },
    { redeem: { status: 'redeemed', redemptions: [{ id: 'red-1' }],
      notRedeemed: true, responseStatus: 503 } }
  ]) {
    assert.equal(
      recordTwitchAccountEvidence(complete({ live: true, ...extra }))
        .passed,
      false, JSON.stringify(extra))
  }

  // A credential shape in a neutral field, a dotted or
  // spaced secret key, and an id that is itself a bare
  // credential are scrubbed or refused, never echoed.
  for (const extra of [
    { note: 'Authorization: Bearer planted-neutral' },
    { homepage: 'https://x.invalid/?token=planted-neutral' },
    { 'api.key': 'planted-neutral' },
    { 'client id': 'planted-neutral' }
  ]) {
    const snapshot = complete({ live: true, ...extra })
    snapshot.chat.messages = [{ id: 'planted-neutral' }]
    const report = recordTwitchAccountEvidence(snapshot)
    assert.deepEqual([report.passed, report.sections.chat.ids],
      [false, []], JSON.stringify(extra))
    assert.ok(!JSON.stringify(report).includes('planted-neutral'))
  }
  for (const id of ['live_123456_planted-stream',
    'ghp_' + 'A'.repeat(36)]) {
    const snapshot = complete({ live: true })
    snapshot.chat.messages = [{ id }]
    const report = recordTwitchAccountEvidence(snapshot)
    assert.deepEqual([report.passed, report.sections.chat.ids],
      [false, []], id)
    assert.ok(!JSON.stringify(report).includes(id))
  }

  // A wrapper log with only a clean ending -- already signed
  // in, already following, counts that never moved -- does
  // not back the skeleton beside it, however the clicks read.
  const wrap = (events) => ({
    passed: false, verdict: 'manual-pending', errors: [], events,
    clicks: [{ kind: 'chat-send' }, { kind: 'redeem' },
      { kind: 'follow' }],
    recorderSnapshot: complete({ live: true })
  })
  assert.equal(recordTwitchAccountEvidence(wrap([
    { signedIn: true, followPressed: true, chatError: null,
      chatMessages: 3, redeemEnabled: 0 }
  ])).passed, false)
  assert.equal(recordTwitchAccountEvidence(wrap([
    { signedOut: true, followPressed: false, chatError: null,
      chatMessages: 3, redeemEnabled: 0 },
    { signedIn: true, followPressed: true, chatError: null,
      chatMessages: 3, redeemEnabled: 0 }
  ])).passed, false)
})

test('embedded secrets scrub; obfuscated claims veto', () => {
  // An id or login embedding the whole secret between
  // padding or separators, its reversal, or fragments split
  // across a secret object is that secret echoed, not an
  // identity; a zero-width Bearer label still names one.
  for (const [extra, id] of [
    [{ token: 'abcd1234secret' }, 'xxabcd1234secretyy'],
    [{ token: 'abcd1234secret' }, 'abcd-1234-secret'],
    [{ token: 'abcd1234secret' }, 'terces4321dcba'],
    [{ token: { a: 'abcd1234', b: 'efgh5678' } },
      'abcd1234efgh5678'],
    [{ note: 'Bear\u200ber planted-neutral' }, 'planted-neutral']
  ]) {
    const snapshot = complete({ live: true, ...extra })
    snapshot.chat.messages = [{ id }]
    const report = recordTwitchAccountEvidence(snapshot)
    assert.deepEqual([report.passed, report.sections.chat.ids],
      [false, []], id)
    assert.ok(!JSON.stringify(report).includes(id), id)
  }
  const loginEmbed = complete({ live: true, token: 'abc123' })
  loginEmbed.signIn.user.login = 'xabc123y'
  assert.equal(
    recordTwitchAccountEvidence(loginEmbed).sections.signIn.login,
    null)

  // Invisible-character and fullwidth spellings of a failure
  // claim veto exactly like the plain spelling, in a section,
  // at the top level, and as a duplicate section alias.
  for (const extra of [
    { chat: { status: 'sent', messages: [{ id: 'msg-1' }],
      'e\u200brror': 'send failed' } },
    { chat: { status: 'sent', messages: [{ id: 'msg-1' }],
      'chatErr\u200eor': 'send failed' } },
    { chat: { status: 'sent', messages: [{ id: 'msg-1' }],
      '\uff45\uff52\uff52\uff4f\uff52': 'send failed' } },
    { chat: { status: 'sent', messages: [{ id: 'msg-1' }],
      sendStatus: 'fail\u200bed' } },
    { chat: { status: 'sent', messages: [{ id: 'msg-1' }],
      sendStatus: 'fai\u200eled' } },
    { chat: { status: 'sent', messages: [{ id: 'msg-1' }],
      sendStatus: 'fail\ufe0fed' } },
    { chat: { status: 'sent', messages: [{ id: 'msg-1' }],
      ok: '\u200bfalse' } },
    { kind: 'fixt\u200bure' },
    { 'ch\u200bat': 'failed' },
    { meta: { isLive: '\u200bfalse' } }
  ]) {
    assert.equal(
      recordTwitchAccountEvidence(complete({ live: true, ...extra }))
        .passed,
      false, JSON.stringify(extra))
  }

  // The wrapper log reads the same way: a click disabled or
  // errored under an obfuscated key is not an enabled click,
  // a standing generic error vetoes, and two spellings of
  // chatError in one event do not clear each other.
  const events = [
    { signedOut: true, followPressed: false, chatError: null,
      chatMessages: 1, redeemEnabled: 2 },
    { signedIn: true, followPressed: true, chatError: null,
      chatMessages: 2, redeemEnabled: 1 }
  ]
  const clicks = [{ kind: 'chat-send' }, { kind: 'redeem' },
    { kind: 'follow' }]
  const wrap = (over) => ({
    passed: false, verdict: 'manual-pending', errors: [],
    events, clicks, recorderSnapshot: complete({ live: true }),
    ...over
  })
  assert.equal(recordTwitchAccountEvidence(wrap({})).passed, true)
  for (const over of [
    { clicks: [{ kind: 'chat-send', 'dis\u200babled': true },
      ...clicks.slice(1)] },
    { clicks: [{ kind: 'chat-send', error: 'send failed' },
      ...clicks.slice(1)] },
    { events: [events[0], { ...events[1], error: 'boom' }] },
    { events: [events[0],
      { ...events[1], chatError: 'boom', 'chat\u200bError': null }] }
  ]) {
    assert.equal(recordTwitchAccountEvidence(wrap(over)).passed,
      false, JSON.stringify(over))
  }
})

test('claim failure values veto; neutral console shapes scrub', () => {
  // A claim field holding a failure status as its value, an
  // HTTP code written as a reason phrase, and a fixture kind
  // in a list veto beside otherwise clean evidence; a claim
  // holding a success value does not.
  for (const extra of [
    { chat: { status: 'sent', messages: [{ id: 'msg-1' }],
      ok: 'failed' } },
    { chat: { status: 'sent', messages: [{ id: 'msg-1' }],
      complete: 'pending' } },
    { passed: 'failed' },
    { chat: { status: 'sent', messages: [{ id: 'msg-1' }],
      statusCode: 'HTTP 403' } },
    { chat: { status: 'sent', messages: [{ id: 'msg-1' }],
      kind: ['fixture'] } }
  ]) {
    assert.equal(
      recordTwitchAccountEvidence(complete({ live: true, ...extra }))
        .passed,
      false, JSON.stringify(extra))
  }
  assert.equal(recordTwitchAccountEvidence(complete({
    live: true,
    chat: { status: 'sent', messages: [{ id: 'msg-1' }],
      ok: 'success', complete: 'complete' }
  })).passed, true)

  // The shapes the desktop consoles redact, sitting in a
  // neutral field, are collected the same way: a JSON-quoted
  // label, a whole Authorization/Cookie line, a credential
  // path segment, a percent- or entity-encoded separator,
  // URL userinfo, a bare code/hash label, and a PEM body.
  // A hash field is a secret field under any of its names.
  for (const extra of [
    { note: '{"token":"planted-neutral"}' },
    { note: 'Authorization: Token planted-neutral' },
    { note: 'Cookie: planted-neutral' },
    { note: 'https://x.invalid/reset/planted-neutral' },
    { note: 'token%3Dplanted-neutral' },
    { note: 'token&#61;planted-neutral' },
    { note: 'token&#61planted-neutral' },
    { note: 'token -> planted-neutral' },
    { note: 'client.id=planted-neutral' },
    { note: 'tok\u{e0100}en=planted-neutral' },
    { note: 'https://user:planted-neutral@x.invalid/' },
    { note: 'code: planted-neutral' },
    { note: 'hash: planted-neutral' },
    { note: '-----BEGIN PRIVATE KEY----- planted-neutral ' +
      '-----END PRIVATE KEY-----' },
    { hash: 'planted-neutral' },
    { myHash: 'planted-neutral' }
  ]) {
    const snapshot = complete({ live: true, ...extra })
    snapshot.chat.messages = [{ id: 'planted-neutral' }]
    const report = recordTwitchAccountEvidence(snapshot)
    assert.deepEqual([report.passed, report.sections.chat.ids],
      [false, []], JSON.stringify(extra))
    assert.ok(!JSON.stringify(report).includes('planted-neutral'))
  }
})

test('encoded labels scrub; encoded claims and failed clicks veto', () => {
  // An accented or encoded spelling of the token label in a
  // neutral field is collected like the plain one, double
  // encoding included, so the value cannot ride out as an id.
  for (const note of [
    't\u0301oken=planted-neutral',
    't\u00f3ken=planted-neutral',
    '&#116;oken=planted-neutral',
    '&#x74;oken=planted-neutral',
    '%74oken=planted-neutral',
    '%2574oken=planted-neutral',
    'tok\\u0065n=planted-neutral',
    'tok\\x65n=planted-neutral'
  ]) {
    const snapshot = complete({ live: true, note })
    snapshot.chat.messages = [{ id: 'planted-neutral' }]
    const report = recordTwitchAccountEvidence(snapshot)
    assert.deepEqual([report.passed, report.sections.chat.ids],
      [false, []], note)
    assert.ok(!JSON.stringify(report).includes('planted-neutral'))
  }

  // The same spellings on a failure claim veto beside clean
  // sections, as do separators inside the claim itself.
  for (const extra of [
    { chat: { status: 'sent', messages: [{ id: 'msg-1' }],
      ok: 'f\u0301ailed' } },
    { chat: { status: 'sent', messages: [{ id: 'msg-1' }],
      ok: '&#102;ailed' } },
    { chat: { status: 'sent', messages: [{ id: 'msg-1' }],
      ok: '%66ailed' } },
    { chat: { status: 'sent', messages: [{ id: 'msg-1' }],
      ok: 'fai-led' } },
    { chat: { status: 'sent', messages: [{ id: 'msg-1' }],
      ok: 'f a l s e' } },
    { chat: { status: 'sent', messages: [{ id: 'msg-1' }],
      kind: 'dry_run' } },
    { kind: 'manual pending' },
    { chat: { status: 'sent', messages: [{ id: 'msg-1' }],
      '&#101;rror': 'boom' } },
    { chat: { status: 'sent', messages: [{ id: 'msg-1' }],
      'e\u0301rror': 'boom' } },
    // Following only yourself under a username label is the
    // follow-self the login label already vetoed.
    { follow: { status: 'following',
      follows: [{ id: '999', username: 'someuser' }] } }
  ]) {
    assert.equal(
      recordTwitchAccountEvidence(complete({ live: true, ...extra }))
        .passed,
      false, JSON.stringify(extra))
  }
  assert.equal(recordTwitchAccountEvidence(complete({
    live: true,
    note: 'hashtag: keepme, 100% coverage',
    follow: { status: 'following',
      follows: [{ id: '456', username: 'somechannel' }] }
  })).passed, true)

  // A wrapper click that itself claims failure is not the
  // enabled click the skeleton claims from; clean clicks
  // beside the skeleton still pass.
  const wrap = (clicks) => recordTwitchAccountEvidence({
    passed: false,
    verdict: 'manual-pending',
    recorderSnapshot: complete({ live: true }),
    clicks
  }).passed
  assert.equal(wrap([
    { kind: 'chat-send', disabled: false, failed: true },
    { kind: 'redeem', disabled: false, ok: false },
    { kind: 'follow', disabled: false, status: 'failed' }
  ]), false)
  assert.equal(wrap([
    { kind: 'chat-send', disabled: false },
    { kind: 'redeem', disabled: false },
    { kind: 'follow', disabled: false }
  ]), true)
})

test('homoglyph, separator-split, and glued labels never echo a secret', () => {
  // A Cyrillic lookalike, a separator-split label, a missing
  // label (hmac, salt, passkey, 2fa), and a label glued to its
  // value by punctuation name the same credential as the plain
  // token label, as a secret key and in a neutral field alike.
  for (const extra of [
    { 't\u043eken': 'planted-secret-9' },
    { 't-o-k-e-n': 'planted-secret-9' },
    { 't o k e n': 'planted-secret-9' },
    { hmac: 'planted-secret-9' },
    { salt: 'planted-secret-9' },
    { passkey: 'planted-secret-9' },
    { decryption: 'planted-secret-9' },
    { note: 't\u043eken=planted-secret-9' },
    { note: 'tok-en=planted-secret-9' },
    { note: 't o k e n: planted-secret-9' },
    { note: 'hmac=planted-secret-9' },
    { note: 'salt: planted-secret-9' },
    { note: '2fa=planted-secret-9' },
    { note: 'token/planted-secret-9' },
    { note: 'token-planted-secret-9' },
    { note: 'token.planted-secret-9' },
    { note: 'token_planted-secret-9' },
    { note: 'token ( planted-secret-9 )' },
    { note: 'token . planted-secret-9' },
    { note: 'token&sol;planted-secret-9' },
    { note: '%25252574oken=planted-secret-9' },
    { note: '%EF%BD%94oken=planted-secret-9' },
    { note: '\\164oken=planted-secret-9' },
    { note: 'client+id=planted-secret-9' },
    { note: 'token planted-secret-9' }
  ]) {
    const snapshot = complete({ live: true, ...extra })
    snapshot.chat.messages = [{ id: 'planted-secret-9' }]
    const report = recordTwitchAccountEvidence(snapshot)
    assert.deepEqual([report.passed, report.sections.chat.ids],
      [false, []], JSON.stringify(extra))
    assert.ok(!JSON.stringify(report).includes('planted-secret-9'),
      JSON.stringify(extra))
  }
  // Word-edged neighbours of those labels are not credentials.
  assert.equal(recordTwitchAccountEvidence(complete({
    live: true,
    note: 'author=keepme keyboard=keepme hashtag: keepme ' +
      'saltwater=keepme codebase=keepme sign-in channel-points'
  })).passed, true)
})

test('enabled false and short failure spellings veto the pass', () => {
  for (const extra of [
    { chat: { status: 'sent', messages: [{ id: 'msg-1' }],
      enabled: false } },
    { chat: { status: 'sent', messages: [{ id: 'msg-1' }],
      result: 'fail' } },
    { chat: { status: 'sent', messages: [{ id: 'msg-1' }],
      result: 'false' } },
    { chat: { status: 'sent', messages: [{ id: 'msg-1' }],
      result: 'exception' } },
    { chat: { status: 'sent', messages: [{ id: 'msg-1' }],
      result: 'f\u0430iled' } },
    { chat: { status: 'sent', messages: [{ id: 'msg-1' }],
      ok: 'f\u0430lse' } },
    { chat: { status: 'sent', messages: [{ id: 'msg-1' }],
      ok: 'nope' } },
    { chat: { status: 'sent', messages: [{ id: 'msg-1' }],
      ok: 'false!' } },
    { chat: { status: 'sent', messages: [{ id: 'msg-1' }],
      httpStatus: 'HTTP403' } },
    { chat: { status: 'sent', messages: [{ id: 'msg-1' }],
      httpStatus: '403Forbidden' } },
    { chat: { status: 'sent', messages: [{ id: 'msg-1' }],
      ready: false, connected: false } }
  ]) {
    assert.equal(
      recordTwitchAccountEvidence(complete({ live: true, ...extra }))
        .passed,
      false, JSON.stringify(extra))
  }
  // A click named not-enabled is not the enabled click the
  // skeleton claims from.
  const wrap = (clicks) => recordTwitchAccountEvidence({
    passed: false,
    verdict: 'manual-pending',
    recorderSnapshot: complete({ live: true }),
    clicks
  }).passed
  assert.equal(wrap([
    { kind: 'chat-send', enabled: false },
    { kind: 'redeem', enabled: false },
    { kind: 'follow', enabled: false }
  ]), false)
  assert.equal(wrap([
    { kind: 'chat-send', enabled: true },
    { kind: 'redeem', enabled: true },
    { kind: 'follow', enabled: true }
  ]), true)
})

test('leetspeak and reversed labels scrub; leet claims veto', () => {
  // A leetspeak or reversed label names the same credential
  // as its plain form, as a secret key and in a neutral field.
  for (const extra of [
    { 't0k3n': 'planted-secret-9' },
    { nekot: 'planted-secret-9' },
    { 'p@ssw0rd': 'planted-secret-9' },
    { drowssap: 'planted-secret-9' },
    { '4pi-k3y': 'planted-secret-9' },
    { yek_ipa: 'planted-secret-9' },
    { 't-0-k-e-n': 'planted-secret-9' },
    { 'n-e-k-o-t': 'planted-secret-9' },
    { note: 't0k3n=planted-secret-9' },
    { note: 'nekot=planted-secret-9' },
    { note: '53cr37=planted-secret-9' },
    { note: 'terces=planted-secret-9' },
    { note: 'b34r3r planted-secret-9' },
    { note: 'reraeb planted-secret-9' },
    // Short reversed labels, a compound with one half
    // reversed, spaced spellings, and a camel compound
    // label in a neutral field name the same credential.
    { yek: 'planted-secret-9' },
    { nip: 'planted-secret-9' },
    { pto: 'planted-secret-9' },
    { nekotAccess: 'planted-secret-9' },
    { accessNekot: 'planted-secret-9' },
    { tercesClient: 'planted-secret-9' },
    { yekValue: 'planted-secret-9' },
    { note: 'yek=planted-secret-9' },
    { note: 'nekotAccess=planted-secret-9' },
    { note: 'tokenValue=planted-secret-9' },
    { note: 'n e k o t = planted-secret-9' },
    { note: 't 0 k 3 n = planted-secret-9' },
    { note: 's€cret=planted-secret-9' }
  ]) {
    const snapshot = complete({ live: true, ...extra })
    snapshot.chat.messages = [{ id: 'planted-secret-9' }]
    const report = recordTwitchAccountEvidence(snapshot)
    assert.deepEqual([report.passed, report.sections.chat.ids],
      [false, []], JSON.stringify(extra))
    assert.ok(!JSON.stringify(report).includes('planted-secret-9'),
      JSON.stringify(extra))
  }
  // The same spellings on a failure claim veto beside clean
  // sections.
  for (const extra of [
    { chat: { status: 'sent', messages: [{ id: 'msg-1' }],
      '3rr0r': 'boom' } },
    { chat: { status: 'sent', messages: [{ id: 'msg-1' }],
      rorre: 'boom' } },
    { chat: { status: 'sent', messages: [{ id: 'msg-1' }],
      f41led: true } },
    { chat: { status: 'sent', messages: [{ id: 'msg-1' }],
      deliaf: true } },
    { chat: { st4tus: 'f41led', messages: [{ id: 'msg-1' }] } },
    { chat: { sutats: 'deliaf', messages: [{ id: 'msg-1' }] } },
    { chat: { status: 'sent', messages: [{ id: 'msg-1' }],
      ok: 'f41se' } },
    { chat: { status: 'sent', messages: [{ id: 'msg-1' }],
      ok: 'eslaf' } },
    // A compound with one half reversed, a spaced spelling,
    // and the short fail in either spelling veto the same.
    { chat: { status: 'sent', messages: [{ id: 'msg-1' }],
      hasDeliaf: true } },
    { chat: { status: 'sent', messages: [{ id: 'msg-1' }],
      deliafAt: '2026-01-01' } },
    { chat: { status: 'sent', messages: [{ id: 'msg-1' }],
      chatDeliaf: true } },
    { chat: { status: 'sent', messages: [{ id: 'msg-1' }],
      'd e l i a f': true } },
    { chat: { status: 'sent', messages: [{ id: 'msg-1' }],
      'f 4 1 l e d': true } },
    { chat: { status: 'sent', messages: [{ id: 'msg-1' }],
      result: 'd e l i a f' } },
    { chat: { status: 'sent', messages: [{ id: 'msg-1' }],
      result: 'f 4 1 l e d' } },
    { chat: { status: 'sent', messages: [{ id: 'msg-1' }],
      result: 'liaf' } },
    { chat: { status: 'sent', messages: [{ id: 'msg-1' }],
      result: 'f41l' } }
  ]) {
    assert.equal(
      recordTwitchAccountEvidence(complete({ live: true, ...extra }))
        .passed,
      false, JSON.stringify(extra))
  }
  // Ordinary numbers and lookalike neighbours are not labels
  // or failures: the clean snapshot still passes, even with
  // the kept value posing as the chat id, a metadata tail on
  // a label, and a notFailed denial beside the success.
  const neighbours = complete({
    live: true,
    note: 'Top 10 hits 2024 h264 1080p error404 author=keepme ' +
      'keyboard=keepme sign-in channel-points evil nip ' +
      'nipple=keepme deescalate=keepme a b c ' +
      'tokenCount=keepme passwordLength=keepme',
    nipple: 'keepme',
    deescalate: 'keepme',
    seedling: 'keepme',
    authorship: 'keepme',
    chat: { status: 'sent', messages: [{ id: 'keepme' }],
      notFailed: true, chatFailed: false, hasNotFailed: true }
  })
  assert.equal(recordTwitchAccountEvidence(neighbours).passed, true)
})

test('ROT13 labels scrub; ROT13 claims veto', () => {
  // A ROT13 spelling names the same credential as its plain
  // form, as a secret key and in a neutral field: whole,
  // short, spaced, separator-joined, and as one half of a
  // compound.
  for (const extra of [
    { gbxra: 'planted-secret-9' },
    { cnffjbeq: 'planted-secret-9' },
    { xrl: 'planted-secret-9' },
    { cva: 'planted-secret-9' },
    { 'ncv-xrl': 'planted-secret-9' },
    { 'g-b-x-r-a': 'planted-secret-9' },
    { accessGbxra: 'planted-secret-9' },
    { npprffToken: 'planted-secret-9' },
    { xrlValue: 'planted-secret-9' },
    { note: 'gbxra=planted-secret-9' },
    { note: 'frperg=planted-secret-9' },
    { note: 'ornere planted-secret-9' },
    { note: 'g b x r a = planted-secret-9' },
    { note: 'accessGbxra=planted-secret-9' }
  ]) {
    const snapshot = complete({ live: true, ...extra })
    snapshot.chat.messages = [{ id: 'planted-secret-9' }]
    const report = recordTwitchAccountEvidence(snapshot)
    assert.deepEqual([report.passed, report.sections.chat.ids],
      [false, []], JSON.stringify(extra))
    assert.ok(!JSON.stringify(report).includes('planted-secret-9'),
      JSON.stringify(extra))
  }
  // The secret itself in ROT13 posing as an id or login
  // is scrubbed the same way its reversal already was,
  // embedded joined form included.
  for (const id of ['cynagrq-frperg-9', 'xxcynagrqfrperg9xx']) {
    const byId = complete({ live: true, token: 'planted-secret-9' })
    byId.chat.messages = [{ id }]
    const report = recordTwitchAccountEvidence(byId)
    assert.deepEqual([report.passed, report.sections.chat.ids],
      [false, []], id)
    assert.ok(!JSON.stringify(report).includes(id), id)
  }
  const byLogin = complete({ live: true, token: 'plantedsecret' })
  byLogin.signIn.user.login = 'cynagrqfrperg'
  const loginReport = recordTwitchAccountEvidence(byLogin)
  assert.equal(loginReport.sections.signIn.login, null)
  assert.ok(!JSON.stringify(loginReport).includes('cynagrqfrperg'))
  // The same spelling on a failure claim vetoes beside clean
  // sections, as a field name, a compound half, a spaced
  // name, and a claim value.
  for (const extra of [
    { chat: { status: 'sent', messages: [{ id: 'msg-1' }],
      reebe: 'boom' } },
    { chat: { status: 'sent', messages: [{ id: 'msg-1' }],
      snvyrq: true } },
    { chat: { status: 'sent', messages: [{ id: 'msg-1' }],
      chatSnvyrq: true } },
    { chat: { status: 'sent', messages: [{ id: 'msg-1' }],
      unfSnvyrq: true } },
    { chat: { status: 'sent', messages: [{ id: 'msg-1' }],
      's n v y r q': true } },
    { chat: { fgnghf: 'snvyrq', messages: [{ id: 'msg-1' }] } },
    { chat: { status: 'sent', messages: [{ id: 'msg-1' }],
      ok: 'snyfr' } },
    { chat: { status: 'sent', messages: [{ id: 'msg-1' }],
      result: 'snvy' } },
    { chat: { status: 'sent', messages: [{ id: 'msg-1' }],
      kind: 'svkgher' } }
  ]) {
    assert.equal(
      recordTwitchAccountEvidence(complete({ live: true, ...extra }))
        .passed,
      false, JSON.stringify(extra))
  }
  // Ordinary words whose ROT13 is no known label or claim
  // keep their spelling: the clean snapshot still passes,
  // even with the kept value posing as the chat id.
  const neighbours = complete({
    live: true,
    note: 'bar one fur gel author=keepme keyboard=keepme ' +
      'generated=keepme sign-in channel-points',
    authorship: 'keepme',
    chat: { status: 'sent', messages: [{ id: 'keepme' }] }
  })
  assert.equal(recordTwitchAccountEvidence(neighbours).passed, true)
})

test('Atbash labels scrub; Atbash claims veto', () => {
  // An Atbash spelling names the same credential as its
  // plain form, as a secret key and in a neutral field:
  // whole, short, spaced, separator-joined, and as one
  // half of a compound.
  for (const extra of [
    { glpvm: 'planted-secret-9' },
    { kzhhdliw: 'planted-secret-9' },
    { pvb: 'planted-secret-9' },
    { krm: 'planted-secret-9' },
    { 'zkr-pvb': 'planted-secret-9' },
    { 'g-l-p-v-m': 'planted-secret-9' },
    { accessGlpvm: 'planted-secret-9' },
    { zxxvhhToken: 'planted-secret-9' },
    { pvbValue: 'planted-secret-9' },
    { note: 'glpvm=planted-secret-9' },
    { note: 'hvxivg=planted-secret-9' },
    { note: 'yvzivi planted-secret-9' },
    { note: 'g l p v m = planted-secret-9' },
    { note: 'accessGlpvm=planted-secret-9' }
  ]) {
    const snapshot = complete({ live: true, ...extra })
    snapshot.chat.messages = [{ id: 'planted-secret-9' }]
    const report = recordTwitchAccountEvidence(snapshot)
    assert.deepEqual([report.passed, report.sections.chat.ids],
      [false, []], JSON.stringify(extra))
    assert.ok(!JSON.stringify(report).includes('planted-secret-9'),
      JSON.stringify(extra))
  }
  // The secret itself in Atbash posing as an id or login
  // is scrubbed the same way its reversal already was.
  const byId = complete({ live: true, token: 'planted-secret-9' })
  byId.chat.messages = [{ id: 'kozmgvw-hvxivg-9' }]
  assert.deepEqual(
    [recordTwitchAccountEvidence(byId).passed,
      recordTwitchAccountEvidence(byId).sections.chat.ids],
    [false, []])
  const byLogin = complete({ live: true, token: 'plantedsecret' })
  byLogin.signIn.user.login = 'kozmgvwhvxivg'
  const loginReport = recordTwitchAccountEvidence(byLogin)
  assert.equal(loginReport.sections.signIn.login, null)
  assert.ok(!JSON.stringify(loginReport).includes('kozmgvwhvxivg'))
  // The same spelling on a failure claim vetoes beside
  // clean sections, as a field name, a compound half, a
  // spaced name, and a claim value.
  for (const extra of [
    { chat: { status: 'sent', messages: [{ id: 'msg-1' }],
      viili: 'boom' } },
    { chat: { status: 'sent', messages: [{ id: 'msg-1' }],
      uzrovw: true } },
    { chat: { status: 'sent', messages: [{ id: 'msg-1' }],
      chatUzrovw: true } },
    { chat: { status: 'sent', messages: [{ id: 'msg-1' }],
      szhuzrovw: true } },
    { chat: { status: 'sent', messages: [{ id: 'msg-1' }],
      'u z r o v w': true } },
    { chat: { hgzgfh: 'uzrovw', messages: [{ id: 'msg-1' }] } },
    { chat: { status: 'sent', messages: [{ id: 'msg-1' }],
      ok: 'uzohv' } },
    { chat: { status: 'sent', messages: [{ id: 'msg-1' }],
      result: 'uzro' } },
    { chat: { status: 'sent', messages: [{ id: 'msg-1' }],
      kind: 'urcgfiv' } }
  ]) {
    assert.equal(
      recordTwitchAccountEvidence(complete({ live: true, ...extra }))
        .passed,
      false, JSON.stringify(extra))
  }
  // Ordinary words whose Atbash is no known label or
  // claim keep their spelling: the clean snapshot still
  // passes, even with the kept value posing as the chat
  // id.
  const neighbours = complete({
    live: true,
    note: 'bar one fur gel over live author=keepme ' +
      'keyboard=keepme generated=keepme sign-in ' +
      'channel-points',
    authorship: 'keepme',
    chat: { status: 'sent', messages: [{ id: 'keepme' }] }
  })
  assert.equal(recordTwitchAccountEvidence(neighbours).passed, true)
})

test('Caesar labels scrub; Caesar claims veto', () => {
  // A Caesar shift by an amount other than thirteen names
  // the same credential as its plain form (uplfo is token
  // shifted by one), as a secret key and in a neutral
  // field: whole, short, spaced, separator-joined, and as
  // one half of a compound.
  for (const extra of [
    { uplfo: 'planted-secret-9' },
    { qbttxpse: 'planted-secret-9' },
    { lfz: 'planted-secret-9' },
    { qjo: 'planted-secret-9' },
    { 'bqj-lfz': 'planted-secret-9' },
    { 'u-p-l-f-o': 'planted-secret-9' },
    { accessUplfo: 'planted-secret-9' },
    { bddfttToken: 'planted-secret-9' },
    { uplfoValue: 'planted-secret-9' },
    { note: 'uplfo=planted-secret-9' },
    { note: 'tfdsfu=planted-secret-9' },
    { note: 'cfbsfs planted-secret-9' },
    { note: 'u p l f o = planted-secret-9' },
    { note: 'accessUplfo=planted-secret-9' }
  ]) {
    const snapshot = complete({ live: true, ...extra })
    snapshot.chat.messages = [{ id: 'planted-secret-9' }]
    const report = recordTwitchAccountEvidence(snapshot)
    assert.deepEqual([report.passed, report.sections.chat.ids],
      [false, []], JSON.stringify(extra))
    assert.ok(!JSON.stringify(report).includes('planted-secret-9'),
      JSON.stringify(extra))
  }
  // The secret itself Caesar-shifted posing as an id or
  // login is scrubbed the same way its ROT13 spelling
  // already was, embedded joined form included.
  for (const id of ['qmboufe-tfdsfu-9', 'xxqmboufetfdsfu9xx']) {
    const byId = complete({ live: true, token: 'planted-secret-9' })
    byId.chat.messages = [{ id }]
    const report = recordTwitchAccountEvidence(byId)
    assert.deepEqual([report.passed, report.sections.chat.ids],
      [false, []], id)
    assert.ok(!JSON.stringify(report).includes(id), id)
  }
  const byLogin = complete({ live: true, token: 'plantedsecret' })
  byLogin.signIn.user.login = 'qmboufetfdsfu'
  const loginReport = recordTwitchAccountEvidence(byLogin)
  assert.equal(loginReport.sections.signIn.login, null)
  assert.ok(!JSON.stringify(loginReport).includes('qmboufetfdsfu'))
  // The same spelling on a failure claim vetoes beside
  // clean sections, as a field name, a compound half, a
  // spaced name, and a claim value.
  for (const extra of [
    { chat: { status: 'sent', messages: [{ id: 'msg-1' }],
      fssps: 'boom' } },
    { chat: { status: 'sent', messages: [{ id: 'msg-1' }],
      gbjmfe: true } },
    { chat: { status: 'sent', messages: [{ id: 'msg-1' }],
      chatGbjmfe: true } },
    { chat: { status: 'sent', messages: [{ id: 'msg-1' }],
      ibtGbjmfe: true } },
    { chat: { status: 'sent', messages: [{ id: 'msg-1' }],
      'g b j m f e': true } },
    { chat: { tubuvt: 'gbjmfe', messages: [{ id: 'msg-1' }] } },
    { chat: { status: 'sent', messages: [{ id: 'msg-1' }],
      ok: 'gbmtf' } },
    { chat: { status: 'sent', messages: [{ id: 'msg-1' }],
      result: 'gbjm' } },
    { chat: { status: 'sent', messages: [{ id: 'msg-1' }],
      kind: 'gjyuvsf' } }
  ]) {
    assert.equal(
      recordTwitchAccountEvidence(complete({ live: true, ...extra }))
        .passed,
      false, JSON.stringify(extra))
  }
  // Ordinary words that shift to no known label or claim
  // keep their spelling: the clean snapshot still passes,
  // even with the kept value posing as the chat id.
  const neighbours = complete({
    live: true,
    note: 'bar one fur gel over live video author=keepme ' +
      'keyboard=keepme generated=keepme sign-in ' +
      'channel-points',
    authorship: 'keepme',
    chat: { status: 'sent', messages: [{ id: 'keepme' }] }
  })
  assert.equal(recordTwitchAccountEvidence(neighbours).passed, true)
})

test('compound leet and reversed labels scrub; compound claims veto', () => {
  // The compound labels and the claim and failure words in
  // full, in leet (2 for z, | for l) or reversed spelling,
  // name the same credential or claim as their plain forms,
  // which already scrubbed or vetoed.
  for (const extra of [
    { m4573rk3y: 'planted-secret-9' },
    { yekretsam: 'planted-secret-9' },
    { twj: 'planted-secret-9' },
    { jw7: 'planted-secret-9' },
    { dwp: 'planted-secret-9' },
    { '84ckupc0d3': 'planted-secret-9' },
    { edocpukcab: 'planted-secret-9' },
    { auth0r12at10n: 'planted-secret-9' },
    { 's|gning': 'planted-secret-9' },
    { seedphrase: 'planted-secret-9' },
    { '533dphr453': 'planted-secret-9' },
    { k3y570r3: 'planted-secret-9' },
    { erotsyek: 'planted-secret-9' },
    { note: 'twj=planted-secret-9' },
    // The same labels quoted in a note, and the seed-code
    // and client-key labels in any spelling, collect the
    // value the same way.
    { note: 'masterkey=planted-secret-9' },
    { note: 'm4573rk3y=planted-secret-9' },
    { note: 'backup-code=planted-secret-9' },
    { note: 'seedphrase=planted-secret-9' },
    { note: 'dwp=planted-secret-9' },
    { seedcode: 'planted-secret-9' },
    { '533dc0d3': 'planted-secret-9' },
    { clientkey: 'planted-secret-9' },
    { yektneilc: 'planted-secret-9' }
  ]) {
    const snapshot = complete({ live: true, ...extra })
    snapshot.chat.messages = [{ id: 'planted-secret-9' }]
    const report = recordTwitchAccountEvidence(snapshot)
    assert.deepEqual([report.passed, report.sections.chat.ids],
      [false, []], JSON.stringify(extra))
    assert.ok(!JSON.stringify(report).includes('planted-secret-9'),
      JSON.stringify(extra))
  }
  for (const extra of [
    { chat: { status: 'sent', messages: [{ id: 'msg-1' }],
      result: 'gnitiawa' } },
    { chat: { status: 'sent', messages: [{ id: 'msg-1' }],
      result: '4w4171n6' } },
    { chat: { status: 'sent', messages: [{ id: 'msg-1' }],
      nidengis: false } },
    { chat: { status: 'sent', messages: [{ id: 'msg-1' }],
      '3n4813d': false } },
    { chat: { status: 'sent', messages: [{ id: 'msg-1' }],
      result: 'deueuq' } },
    { chat: { status: 'sent', messages: [{ id: 'msg-1' }],
      pr0813m: true } },
    { chat: { status: 'sent', messages: [{ id: 'msg-1' }],
      'f41|ed': true } },
    { chat: { status: 'sent', messages: [{ id: 'msg-1' }],
      result: 'un4u7h0r123d' } },
    { chat: { status: 'sent', messages: [{ id: 'msg-1' }],
      result: 'f37ch' } },
    { chat: { status: 'sent', messages: [{ id: 'msg-1' }],
      result: 'hctef' } }
  ]) {
    assert.equal(
      recordTwitchAccountEvidence(complete({ live: true, ...extra }))
        .passed,
      false, JSON.stringify(extra))
  }
  // Ordinary numbers, a bare pipe, and words carrying a
  // claim word inside a longer plain word keep their
  // spelling: the clean snapshot still passes.
  const neighbours = complete({
    live: true,
    note: 'a | b 2024 h264 presentation=keepme restarted=keepme',
    presentation: 'keepme',
    restarted: 'keepme',
    chat: { status: 'sent', messages: [{ id: 'keepme' }] }
  })
  assert.equal(recordTwitchAccountEvidence(neighbours).passed, true)
})

test('negated claims veto like their positive form denied', () => {
  // notEnabled, unverified, and loggedOut true beside a
  // success status are enabled, verified, and signed-in
  // denied in their negated spelling, as a field name (any
  // prefix, reversed, or ROT13) and as a status value.
  for (const extra of [
    { chat: { status: 'sent', messages: [{ id: 'msg-1' }],
      notEnabled: true } },
    { chat: { status: 'sent', messages: [{ id: 'msg-1' }],
      isNotReady: true } },
    { chat: { status: 'sent', messages: [{ id: 'msg-1' }],
      nonVerified: true } },
    { chat: { status: 'sent', messages: [{ id: 'msg-1' }],
      unverified: 'yes' } },
    { chat: { status: 'sent', messages: [{ id: 'msg-1' }],
      loggedOut: true } },
    { chat: { status: 'sent', messages: [{ id: 'msg-1' }],
      invisible: true, disallowed: 1 } },
    { chat: { status: 'sent', messages: [{ id: 'msg-1' }],
      delbaneton: true } },
    { chat: { status: 'sent', messages: [{ id: 'msg-1' }],
      abgranoyrq: true } },
    { chat: { status: 'sent',
      messages: [{ id: 'msg-1', detail: { status: 'not-enabled' } }] } },
    { chat: { status: 'sent',
      messages: [{ id: 'msg-1', detail: { status: 'logged out' } }] } },
    { chat: { status: 'sent', messages: [{ id: 'msg-1' }],
      result: 'unverified' } },
    { signIn: { method: 'device-code', status: 'signed-in',
      loggedOut: true, user: { id: '123', login: 'someuser' } } }
  ]) {
    assert.equal(
      recordTwitchAccountEvidence(complete({ live: true, ...extra }))
        .passed,
      false, JSON.stringify(extra))
  }
  // The denial of a failure is not a negated claim, and a
  // negated claim denied is the positive claim: both clean.
  assert.equal(recordTwitchAccountEvidence(complete({
    live: true,
    chat: { status: 'sent',
      messages: [{ id: 'msg-1', detail: { status: 'unblocked' } }],
      notEnabled: false, notFailed: true, unverified: false }
  })).passed, true)

  // The wrapper reads the same way: a not-enabled click is
  // not the enabled click the skeleton claims from, and an
  // event ending logged out (beside its own signedIn) is a
  // signed-out ending, not a pass.
  const events = [
    { signedOut: true, followPressed: false, chatError: null,
      chatMessages: 1, redeemEnabled: 2 },
    { signedIn: true, followPressed: true, chatError: null,
      chatMessages: 2, redeemEnabled: 1 }
  ]
  const clicks = [{ kind: 'chat-send' }, { kind: 'redeem' },
    { kind: 'follow' }]
  const wrap = (over) => ({
    passed: false, verdict: 'manual-pending', errors: [],
    events, clicks, recorderSnapshot: complete({ live: true }),
    ...over
  })
  assert.equal(recordTwitchAccountEvidence(wrap({})).passed, true)
  for (const over of [
    { notEnabled: true },
    { clicks: [{ kind: 'chat-send', notEnabled: true },
      ...clicks.slice(1)] },
    { events: [events[0], { ...events[1], loggedOut: true }] }
  ]) {
    assert.equal(recordTwitchAccountEvidence(wrap(over)).passed,
      false, JSON.stringify(over))
  }
})

test('delivered and fulfilled false veto like sent and redeemed', () => {
  // Delivered and fulfilled are success statuses this
  // recorder accepts, so denying either beside a sent or
  // redeemed status contradicts it, in plain, negated,
  // status, and obfuscated spellings alike.
  for (const extra of [
    { chat: { status: 'sent', messages: [{ id: 'msg-1' }],
      delivered: false } },
    { chat: { status: 'delivered', messages: [{ id: 'msg-1' }],
      delivered: 'false' } },
    { chat: { status: 'sent', messages: [{ id: 'msg-1' }],
      notDelivered: true } },
    { redeem: { status: 'redeemed', redemptions: [{ id: 'red-1' }],
      fulfilled: false } },
    { redeem: { status: 'fulfilled', redemptions: [{ id: 'red-1' }],
      unfulfilled: true } },
    { redeem: { status: 'redeemed',
      redemptions: [{ id: 'red-1', result: { status: 'unfulfilled' } }] } },
    { redeem: { status: 'redeemed',
      redemptions: [{ id: 'red-1', result: { status: 'not-fulfilled' } }] } },
    { chat: { status: 'sent', messages: [{ id: 'msg-1' }],
      d3l1v3r3d: false } },
    { chat: { status: 'sent', messages: [{ id: 'msg-1' }],
      dereviled: false } },
    { chat: { status: 'sent', messages: [{ id: 'msg-1' }],
      qryvirerq: false } },
    { redeem: { status: 'redeemed', redemptions: [{ id: 'red-1' }],
      gvmgjmmfe: false } },
    { redeem: { status: 'redeemed', redemptions: [{ id: 'red-1' }],
      ufouroovw: false } }
  ]) {
    assert.equal(
      recordTwitchAccountEvidence(complete({ live: true, ...extra }))
        .passed,
      false, JSON.stringify(extra))
  }
  // The same claims affirmed, and their negations denied,
  // are clean; the wrapper reads them the same way.
  assert.equal(recordTwitchAccountEvidence(complete({
    live: true,
    chat: { status: 'delivered', messages: [{ id: 'msg-1' }],
      delivered: true, undelivered: false },
    redeem: { status: 'fulfilled', redemptions: [{ id: 'red-1' }],
      fulfilled: true, notFulfilled: false }
  })).passed, true)
  const events = [
    { signedOut: true, followPressed: false, chatError: null,
      chatMessages: 1, redeemEnabled: 2 },
    { signedIn: true, followPressed: true, chatError: null,
      chatMessages: 2, redeemEnabled: 1 }
  ]
  const clicks = [{ kind: 'chat-send' }, { kind: 'redeem' },
    { kind: 'follow' }]
  const wrap = (over) => ({
    passed: false, verdict: 'manual-pending', errors: [],
    events, clicks, recorderSnapshot: complete({ live: true }),
    ...over
  })
  assert.equal(recordTwitchAccountEvidence(wrap({})).passed, true)
  for (const over of [
    { delivered: false },
    { clicks: [{ kind: 'chat-send', delivered: false },
      ...clicks.slice(1)] }
  ]) {
    assert.equal(recordTwitchAccountEvidence(wrap(over)).passed,
      false, JSON.stringify(over))
  }
})

test('base64 and hex labels scrub; base64 and hex claims veto', () => {
  // A base64 or hex spelling names the same credential as
  // its plain form, as a secret key and in a neutral field:
  // whole (padding or not, hex in either case), short,
  // spaced, separator-joined, and as one half of a compound.
  for (const extra of [
    { 'dG9rZW4=': 'planted-secret-9' },
    { dG9rZW4: 'planted-secret-9' },
    { 'cGFzc3dvcmQ=': 'planted-secret-9' },
    { a2V5: 'planted-secret-9' },
    { '746f6b656e': 'planted-secret-9' },
    { '746F6B656E': 'planted-secret-9' },
    { '6b6579': 'planted-secret-9' },
    { 'd G 9 r Z W 4': 'planted-secret-9' },
    { 'dG9r-ZW4': 'planted-secret-9' },
    { '746f-6b65-6e': 'planted-secret-9' },
    { accessdG9rZW4: 'planted-secret-9' },
    { dG9rZW4Value: 'planted-secret-9' },
    { access746f6b656e: 'planted-secret-9' },
    { '746f6b656eValue': 'planted-secret-9' },
    { note: 'dG9rZW4=planted-secret-9' },
    { note: '746f6b656e: planted-secret-9' }
  ]) {
    const snapshot = complete({ live: true, ...extra })
    snapshot.chat.messages = [{ id: 'planted-secret-9' }]
    const report = recordTwitchAccountEvidence(snapshot)
    assert.deepEqual([report.passed, report.sections.chat.ids],
      [false, []], JSON.stringify(extra))
    assert.ok(!JSON.stringify(report).includes('planted-secret-9'),
      JSON.stringify(extra))
  }
  // The same spelling on a failure claim vetoes beside
  // clean sections, as a field name, a compound half, a
  // spaced value, and a claim value.
  for (const extra of [
    { chat: { status: 'sent', messages: [{ id: 'msg-1' }],
      'ZXJyb3I=': 'boom' } },
    { chat: { status: 'sent', messages: [{ id: 'msg-1' }],
      '6572726f72': 'boom' } },
    { chat: { status: 'sent', messages: [{ id: 'msg-1' }],
      chatZmFpbGVk: true } },
    { chat: { status: 'sent', messages: [{ id: 'msg-1' }],
      result: 'ZmFpbGVk' } },
    { chat: { status: 'sent', messages: [{ id: 'msg-1' }],
      result: '6661696c6564' } },
    { chat: { status: 'sent', messages: [{ id: 'msg-1' }],
      result: 'Z m F p b G V k' } },
    { chat: { status: 'sent', messages: [{ id: 'msg-1' }],
      ok: 'ZmFsc2U=' } },
    { chat: { status: 'sent', messages: [{ id: 'msg-1' }],
      kind: 'Zml4dHVyZQ==' } }
  ]) {
    assert.equal(
      recordTwitchAccountEvidence(complete({ live: true, ...extra }))
        .passed,
      false, JSON.stringify(extra))
  }
  // Ordinary identifiers and hex that decode to no known
  // label or claim keep their spelling: the clean snapshot
  // still passes, even with the kept value posing as the
  // chat id.
  const neighbours = complete({
    live: true,
    note: 'author=keepme keyboard=keepme deadbeef=keepme ' +
      'cafe1234=keepme sign-in channel-points',
    deadbeef: 'keepme',
    cafe1234: 'keepme',
    chat: { status: 'sent', messages: [{ id: 'keepme' }] }
  })
  assert.equal(recordTwitchAccountEvidence(neighbours).passed, true)
})

test('presentation-letter labels scrub; presentation claims veto', () => {
  // Small caps, squared, negative circled/squared, and
  // regional-indicator letters read as the Latin label they
  // pose as, as a secret key and in a neutral field.
  for (const extra of [
    { ['\u1d1b\u1d0f\u1d0b\u1d07\u0274']: 'planted-secret-9' },
    { ['\u{1f143}\u{1f13e}\u{1f13a}\u{1f134}\u{1f13d}']: 'planted-secret-9' },
    { ['\u{1f163}\u{1f15e}\u{1f15a}\u{1f154}\u{1f15d}']: 'planted-secret-9' },
    { ['\u{1f183}\u{1f17e}\u{1f17a}\u{1f174}\u{1f17d}']: 'planted-secret-9' },
    { ['\u{1f1f9}\u{1f1f4}\u{1f1f0}\u{1f1ea}\u{1f1f3}']: 'planted-secret-9' },
    { note: '\u1d1b\u1d0f\u1d0b\u1d07\u0274' + '=planted-secret-9' },
    { note: '\u{1f1f9}\u{1f1f4}\u{1f1f0}\u{1f1ea}\u{1f1f3}' + ': planted-secret-9' }
  ]) {
    const snapshot = complete({ live: true, ...extra })
    snapshot.chat.messages = [{ id: 'planted-secret-9' }]
    const report = recordTwitchAccountEvidence(snapshot)
    assert.deepEqual([report.passed, report.sections.chat.ids],
      [false, []], JSON.stringify(extra))
    assert.ok(!JSON.stringify(report).includes('planted-secret-9'),
      JSON.stringify(extra))
  }
  // The same spelling on a failure claim vetoes beside
  // clean sections, as a field name and as a claim value.
  for (const extra of [
    { chat: { status: 'sent', messages: [{ id: 'msg-1' }],
      ['\u{1f1ea}\u{1f1f7}\u{1f1f7}\u{1f1f4}\u{1f1f7}']: 'boom' } },
    { chat: { status: 'sent', messages: [{ id: 'msg-1' }],
      ['\ua731\u1d1b\u1d00\u1d1b\u1d1c\ua731']: 'failed' } },
    { chat: { status: 'sent', messages: [{ id: 'msg-1' }],
      result: '\ua730\u1d00\u026a\u029f\u1d07\u1d05' } },
    { chat: { status: 'sent', messages: [{ id: 'msg-1' }],
      result: '\u{1f155}\u{1f150}\u{1f158}\u{1f15b}\u{1f154}\u{1f153}' } }
  ]) {
    assert.equal(
      recordTwitchAccountEvidence(complete({ live: true, ...extra }))
        .passed,
      false, JSON.stringify(extra))
  }
  // Ordinary words keep their spelling: the clean snapshot
  // still passes.
  const neighbours = complete({
    live: true,
    note: 'author=keepme keyboard=keepme sign-in channel-points',
    chat: { status: 'sent', messages: [{ id: 'keepme' }] }
  })
  assert.equal(recordTwitchAccountEvidence(neighbours).passed, true)
})
