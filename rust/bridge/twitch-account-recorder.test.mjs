// Offline tests for twitch-account-recorder.mjs: fixture
// snapshots only, no network, no account. A clean fixture still
// records passed false; only complete live evidence passes, and
// planted token/secret values never reach the report.

import assert from 'node:assert/strict'
import { spawnSync } from 'node:child_process'
import { mkdtempSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { dirname, join } from 'node:path'
import test from 'node:test'
import { fileURLToPath } from 'node:url'

import { recordTwitchAccountEvidence } from './twitch-account-recorder.mjs'

const recorder = join(
  dirname(fileURLToPath(import.meta.url)), 'twitch-account-recorder.mjs')

const complete = (extra = {}) => ({
  capturedAt: '2026-12-24T06:00:00Z',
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
  snapshot.self = snapshot
  const report = recordTwitchAccountEvidence(snapshot)
  const text = JSON.stringify(report)
  assert.ok(!text.includes('planted-'), text)
  assert.equal(report.secretsDropped, 8)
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
    capturedAt: '2026-12-24T06:00:00Z',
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
