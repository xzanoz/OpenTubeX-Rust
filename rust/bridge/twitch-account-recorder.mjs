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
//   a strict ISO 8601 capturedAt with a timezone that is not in
//   the future, and all four sections ok. A fixture, however
//   clean, records passed false and stays manual-pending.
// - Every section must claim a success status itself: a bare item
//   list, or a list whose section carries no status, is not
//   evidence the action happened in this session (a follows list
//   exported from elsewhere reads the same). An item without an
//   id does not count either, and duplicate ids count once. A
//   reported error vetoes its section even beside identified
//   items, as does a contradictory ok/success false or failed
//   true on the section or any item in it.
// - Input is bounded: the CLI refuses a snapshot over 2 MiB and a
//   section over 1000 items fails closed instead of being
//   truncated, so a huge or deeply nested snapshot cannot crash
//   the recorder or smuggle an error past the veto.
// - Token/secret values are never printed or stored. The report is
//   built from a whitelist (ids, validated logins, allowlisted
//   statuses, counts); raw error text and unknown fields are
//   dropped, and secret-shaped fields are only counted.
// Exit code: 0 passed, 1 recorded but not passed, 2 bad input.

import { readFile, stat } from 'node:fs/promises'
import { pathToFileURL } from 'node:url'

const SECRET_KEY =
  /token|secret|password|passwd|authorization|cookie|device[-_]?code|user[-_]?code|api[-_]?key|client[-_]?id|credential|session|bearer|private[-_]?key|one[-_]?time[-_]?code/i
const ID_PATTERN = /^[\w-]{1,64}$/
const LOGIN_PATTERN = /^[A-Za-z0-9_]{1,25}$/
const MAX_ITEMS = 1000
const MAX_INPUT_BYTES = 2 * 1024 * 1024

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

// Iterative with a node budget: a deeply nested snapshot must
// not overflow the stack, and past the budget the count is a
// floor, never a reason to keep walking forever.
function countSecrets (value) {
  const seen = new WeakSet()
  const stack = [value]
  let count = 0
  let budget = 100_000
  while (stack.length > 0 && budget-- > 0) {
    const current = stack.pop()
    if (!current || typeof current !== 'object' || seen.has(current)) {
      continue
    }
    seen.add(current)
    for (const [key, entry] of Object.entries(current)) {
      if (SECRET_KEY.test(key) && entry != null && entry !== '') count++
      else if (entry && typeof entry === 'object') stack.push(entry)
    }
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

// errors may arrive as a string or object, not only a list, and
// a success status beside ok/success false or failed true is a
// contradiction: either way the section does not pass.
const hasError = (section) =>
  isObject(section) &&
  (Boolean(section.error) ||
    (Array.isArray(section.errors)
      ? section.errors.length > 0
      : Boolean(section.errors)) ||
    section.ok === false ||
    section.success === false ||
    section.failed === true)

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
  const shownStatus = status !== null && successStatuses.includes(status)
    ? status
    : status === null
      ? null
      : 'not-success'
  // Fail closed rather than truncate: an error veto sitting past
  // the cap must not be skipped into a pass.
  if (items.length > MAX_ITEMS) {
    return {
      ok: false, items: 0, ids: [], status: shownStatus,
      reason: 'too many items'
    }
  }
  const ids = identified(items, idKeys, successStatuses)
  const base = { items: ids.length, ids, status: shownStatus }
  // An error on the section or on any item in it vetoes the
  // section, even beside identified items: a failed send that
  // still carries an id is not evidence the send worked.
  if (hasError(section) || items.some((item) => hasError(item))) {
    return { ...base, ok: false, reason: 'error reported' }
  }
  if (status === null) {
    return { ...base, ok: false, reason: 'status missing' }
  }
  if (!successStatuses.includes(status)) {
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

// Only the shape the desktop console emits (toISOString) or the
// same instant written with a numeric offset. Loose strings the
// Date parser would guess at, a missing timezone, and rolled-
// over components (2026-02-30 silently becoming March) are not
// a capture time.
const CAPTURED_AT_PATTERN =
  /^(\d{4})-(\d{2})-(\d{2})T(\d{2}):(\d{2}):(\d{2})(?:\.(\d{1,9}))?(Z|[+-]\d{2}:\d{2})$/

function parseCapturedAt (value) {
  const match = typeof value === 'string'
    ? CAPTURED_AT_PATTERN.exec(value)
    : null
  if (!match) return null
  const [, year, month, day, hour, minute, second, fraction, zone] = match
  const millis = fraction ? Number(fraction.slice(0, 3).padEnd(3, '0')) : 0
  const offsetMinutes = zone === 'Z'
    ? 0
    : (zone[0] === '-' ? -1 : 1) *
      (Number(zone.slice(1, 3)) * 60 + Number(zone.slice(4, 6)))
  const epoch = Date.UTC(
    Number(year), Number(month) - 1, Number(day),
    Number(hour), Number(minute), Number(second), millis) -
    offsetMinutes * 60_000
  const parsed = new Date(value)
  if (parsed.getTime() !== epoch) return null
  // Date.UTC rolls over the same way the parser does, so also
  // read the components back: any drift means the snapshot
  // named a day or hour that never was.
  const stated = new Date(epoch + offsetMinutes * 60_000)
  const roundTrips =
    stated.getUTCFullYear() === Number(year) &&
    stated.getUTCMonth() === Number(month) - 1 &&
    stated.getUTCDate() === Number(day) &&
    stated.getUTCHours() === Number(hour) &&
    stated.getUTCMinutes() === Number(minute) &&
    stated.getUTCSeconds() === Number(second)
  return roundTrips ? parsed : null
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
  const captured = parseCapturedAt(input.capturedAt)
  // A capture time in the future is a fixture or a forged
  // snapshot, not a session that already happened; a small
  // clock skew between the session machine and this one is
  // the only allowance.
  const capturedAt =
    captured && captured.getTime() <= Date.now() + 5 * 60_000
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
            const chunks = []
            let bytes = 0
            process.stdin.on('data', (chunk) => {
              bytes += chunk.length
              if (bytes > MAX_INPUT_BYTES) {
                process.stdin.destroy()
                reject(new Error('snapshot too large'))
                return
              }
              chunks.push(chunk)
            })
            process.stdin.on('end', () =>
              resolve(Buffer.concat(chunks).toString('utf8')))
            process.stdin.on('error', reject)
          })
        : await (async () => {
            if ((await stat(arg)).size > MAX_INPUT_BYTES) {
              throw new Error('snapshot too large')
            }
            return readFile(arg, 'utf8')
          })()
      const report = recordTwitchAccountEvidence(JSON.parse(text))
      console.log(JSON.stringify(report, null, 2))
      process.exitCode = report.passed ? 0 : 1
    } catch (error) {
      // Never echo the input: a snapshot can carry secrets.
      console.error(error?.message === 'snapshot too large'
        ? 'twitch-account-recorder: snapshot too large'
        : 'twitch-account-recorder: snapshot is not readable JSON')
      process.exitCode = 2
    }
  }
}
