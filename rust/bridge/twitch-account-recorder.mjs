// Evidence recorder for the Twitch account half: device-code
// sign-in, sending a chat message, redeeming channel points, and
// following a channel. Watching stays anonymous by default; this
// only records what an opted-in desktop session already did.
//
// It never touches the network and never talks to Twitch. The
// desktop session hands it a snapshot (fixture offline, live
// capture in a real session) and it reduces that snapshot to a
// verdict report. In a real session the snapshot is the
// skeleton twitch-account-desktop-console.js prints at finish()
// (state-derived statuses, identity ids as empty placeholders a
// human fills from the screen; the console JSON wrapping that
// skeleton as recorderSnapshot is accepted too), and the
// session runs this recorder over it when the app exits. Empty
// placeholders are not evidence: the verdict stays
// manual-pending until a human fills them.
//
//   node rust/bridge/twitch-account-recorder.mjs <snapshot.json>
//   node rust/bridge/twitch-account-recorder.mjs -   (stdin)
//
// Snapshot shape (every section optional, extra fields ignored):
//   {
//     "live": true,                    // only a real session sets this
//     "capturedAt": "2026-12-24T06:00:00Z",
//     "signIn": { "method": "device-code", "status": "signed-in",
//                 "user": { "id": "123", "login": "someuser" } },
//     "chat":   { "status": "sent",
//                 "messages": [{ "id": "msg-1", "channelLogin": "somechannel" }] },
//     "redeem": { "status": "redeemed",
//                 "redemptions": [{ "id": "red-1", "rewardId": "rew-1" }] },
//     "follow": { "status": "following",
//                 "follows": [{ "id": "456", "login": "somechannel" }] }
//   }
//
// Rules, same as the anonymous harnesses beside this file:
// - passed is true only with complete live evidence: live === true,
//   a parseable capturedAt that is not in the future, and all four
//   sections ok. A fixture, however clean, records passed false
//   and stays manual-pending.
// - An item without an id does not count: a chat message, a
//   redemption, or a follow with no identity is not evidence, and
//   duplicate ids count once. A reported error vetoes its section
//   even beside identified items.
// - Token/secret values are never printed or stored. The report is
//   built from a whitelist (ids, validated logins, allowlisted
//   statuses, counts); raw error text and unknown fields are
//   dropped, and secret-shaped fields are only counted.
// Exit code: 0 passed, 1 recorded but not passed, 2 bad input.

import { readFile } from 'node:fs/promises'
import { pathToFileURL } from 'node:url'

const SECRET_KEY =
  /token|secret|password|passwd|authorization|cookie|device_?code|user_?code|api_?key|credential|session|bearer|private_?key/i
const ID_PATTERN = /^[\w-]{1,64}$/
const LOGIN_PATTERN = /^[A-Za-z0-9_]{1,25}$/

const isObject = (value) =>
  value !== null && typeof value === 'object' && !Array.isArray(value)

// Ids are the only free-form strings the report carries, so they
// must look like ids; anything else (a pasted token, say) is not
// an identity and does not count.
const validId = (value) =>
  (typeof value === 'string' && ID_PATTERN.test(value)) ||
  (typeof value === 'number' && Number.isSafeInteger(value) && value > 0)
    ? String(value)
    : null

const validLogin = (value) =>
  typeof value === 'string' && LOGIN_PATTERN.test(value) ? value : null

function countSecrets (value, seen = new WeakSet()) {
  if (!value || typeof value !== 'object' || seen.has(value)) return 0
  seen.add(value)
  let count = 0
  for (const [key, entry] of Object.entries(value)) {
    if (SECRET_KEY.test(key) && entry != null && entry !== '') count++
    else count += countSecrets(entry, seen)
  }
  return count
}

const sectionOf = (snapshot, names) => {
  for (const name of names) {
    if (isObject(snapshot?.[name]) || Array.isArray(snapshot?.[name])) {
      return snapshot[name]
    }
  }
  return null
}

// A section may be a bare list, an object holding the list under
// one of its known keys, or a single result object.
function itemsOf (section, listKeys) {
  if (Array.isArray(section)) return section
  if (!isObject(section)) return []
  for (const key of listKeys) {
    if (Array.isArray(section[key])) return section[key]
  }
  return [section]
}

const statusOf = (section) =>
  isObject(section) && typeof section.status === 'string'
    ? section.status.toLowerCase()
    : null

const hasError = (section) =>
  isObject(section) &&
  (Boolean(section.error) ||
    (Array.isArray(section.errors) && section.errors.length > 0))

// Count distinct identified items. An item whose own status is
// present but not a success status is a failed attempt, not
// evidence, whatever id it carries.
function identified (items, idKeys, successStatuses) {
  const ids = new Set()
  for (const item of items) {
    if (!isObject(item)) continue
    const status = statusOf(item)
    if (status !== null && !successStatuses.includes(status)) continue
    for (const key of idKeys) {
      const id = validId(item[key])
      if (id) {
        ids.add(id)
        break
      }
    }
  }
  return [...ids]
}

function verdict (section, { listKeys, idKeys, successStatuses }) {
  if (section === null) {
    return { ok: false, items: 0, ids: [], status: null, reason: 'section missing' }
  }
  const status = statusOf(section)
  const items = itemsOf(section, listKeys)
  const ids = identified(items, idKeys, successStatuses)
  const base = {
    items: ids.length,
    ids,
    status: status !== null && successStatuses.includes(status)
      ? status
      : status === null
        ? null
        : 'not-success'
  }
  // An error on the section or on any item in it vetoes the
  // section, even beside identified items: a failed send that
  // still carries an id is not evidence the send worked.
  if (hasError(section) || items.some((item) => hasError(item))) {
    return { ...base, ok: false, reason: 'error reported' }
  }
  if (status !== null && !successStatuses.includes(status)) {
    return { ...base, ok: false, reason: 'status is not a success status' }
  }
  if (ids.length === 0) {
    // An empty-string id is the console skeleton's placeholder:
    // name it, so manual-pending reads as "a human has not
    // filled this in yet", not as a failed attempt.
    const placeholder = itemsOf(section, listKeys).some((item) =>
      isObject(item) && idKeys.some((key) => item[key] === ''))
    return {
      ...base, ok: false,
      reason: placeholder
        ? 'identity placeholder empty'
        : 'no item with an id'
    }
  }
  return { ...base, ok: true, reason: null }
}

const SIGN_IN_SUCCESS =
  ['signed-in', 'authorized', 'complete', 'completed', 'success', 'ok']

// Sign-in is not an item list: the signed-in user is the one
// identified item, and only a completed device-code flow counts.
function signInVerdict (section) {
  if (section === null || Array.isArray(section)) {
    return {
      ok: false, items: 0, ids: [], status: null,
      method: null, login: null, reason: 'section missing'
    }
  }
  const user = isObject(section.user) ? section.user : section
  const id = validId(user.id ?? section.userId)
  const status = statusOf(section)
  const method = section.method === 'device-code' ? 'device-code' : null
  const reason = hasError(section) || hasError(user)
    ? 'error reported'
    : method === null
      ? 'method is not device-code'
      : status === null || !SIGN_IN_SUCCESS.includes(status)
        ? 'status is not a success status'
        : id === null
          ? (user.id === '' || section.userId === ''
              ? 'identity placeholder empty'
              : 'no signed-in user id')
          : null
  return {
    ok: reason === null,
    items: id ? 1 : 0,
    ids: id ? [id] : [],
    status: status !== null && SIGN_IN_SUCCESS.includes(status)
      ? status
      : status === null
        ? null
        : 'not-success',
    method,
    login: validLogin(user.login),
    reason
  }
}

export function recordTwitchAccountEvidence (snapshot) {
  // The console JSON wraps the skeleton as recorderSnapshot;
  // only the skeleton is evidence, the wrapper's state log (and
  // any field in it) is not read.
  const input = isObject(snapshot?.recorderSnapshot)
    ? snapshot.recorderSnapshot
    : isObject(snapshot) ? snapshot : {}
  const sections = {
    signIn: signInVerdict(
      sectionOf(input, ['signIn', 'sign_in', 'deviceCodeSignIn'])),
    chat: verdict(sectionOf(input, ['chat', 'chatSend', 'sendChat']), {
      listKeys: ['messages', 'sent', 'items'],
      idKeys: ['id', 'messageId'],
      successStatuses: ['sent', 'delivered', 'success', 'ok']
    }),
    redeem: verdict(
      sectionOf(input, ['redeem', 'channelPointsRedeem', 'redemption']), {
        listKeys: ['redemptions', 'redeemed', 'items'],
        idKeys: ['id', 'redemptionId'],
        successStatuses: ['redeemed', 'fulfilled', 'complete', 'completed', 'success', 'ok']
      }),
    follow: verdict(sectionOf(input, ['follow', 'follows']), {
      listKeys: ['follows', 'followed', 'items'],
      idKeys: ['id', 'channelId', 'userId', 'targetId'],
      successStatuses: ['following', 'followed', 'success', 'ok']
    })
  }
  const captured = typeof input.capturedAt === 'string'
    ? new Date(input.capturedAt)
    : null
  // A capture time in the future is a fixture or a forged
  // snapshot, not a session that already happened; a small
  // clock skew between the session machine and this one is
  // the only allowance.
  const capturedAt =
    captured && !Number.isNaN(captured.getTime()) &&
      captured.getTime() <= Date.now() + 5 * 60_000
      ? captured.toISOString()
      : null
  const allOk = Object.values(sections).every((section) => section.ok)
  const live = input.live === true
  // Complete live evidence is the only pass: a fixture snapshot,
  // a live snapshot missing its capture time, or any section not
  // ok all stay manual-pending.
  const passed = live && capturedAt !== null && allOk
  return {
    schemaVersion: 1,
    kind: 'opentubex-twitch-account-evidence',
    platform: 'twitch',
    passed,
    verdict: passed ? 'account-half-passed' : 'manual-pending',
    evidenceTier: passed ? 'live' : live ? 'live-incomplete' : 'fixture',
    capturedAt,
    secretsDropped: countSecrets(input),
    sections,
    caveat:
      'recorded from a desktop-session snapshot; this recorder ' +
      'makes no network or account calls, watching stays ' +
      'anonymous, and passed needs complete live evidence'
  }
}

const usage =
  'Usage: node rust/bridge/twitch-account-recorder.mjs <snapshot.json | ->'

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const [arg, ...extra] = process.argv.slice(2)
  if (arg === '--help' || arg === '-h') {
    console.log(usage)
  } else if (!arg || extra.length > 0) {
    console.error(usage)
    process.exitCode = 2
  } else {
    try {
      const text = arg === '-'
        ? await new Promise((resolve, reject) => {
            let data = ''
            process.stdin.setEncoding('utf8')
            process.stdin.on('data', (chunk) => { data += chunk })
            process.stdin.on('end', () => resolve(data))
            process.stdin.on('error', reject)
          })
        : await readFile(arg, 'utf8')
      const report = recordTwitchAccountEvidence(JSON.parse(text))
      console.log(JSON.stringify(report, null, 2))
      process.exitCode = report.passed ? 0 : 1
    } catch {
      // Never echo the input: a snapshot can carry secrets.
      console.error('twitch-account-recorder: snapshot is not readable JSON')
      process.exitCode = 2
    }
  }
}
