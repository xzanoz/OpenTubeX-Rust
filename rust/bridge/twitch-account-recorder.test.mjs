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
