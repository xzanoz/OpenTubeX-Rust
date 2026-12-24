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
//   true anywhere inside the section, a second alias for the
//   same section, a malformed (non-list) item list, or a follow
//   whose only target is the signed-in user themself.
// - Input is bounded: the CLI reads the snapshot as a stream and
//   refuses it over 2 MiB (a growing file or a device such as
//   /dev/zero cannot slip past a size check), a section over
//   1000 items fails closed instead of being truncated, and the
//   secret/error scans have an entry budget past which the
//   verdict fails closed instead of passing unscanned.
// - Token/secret values are never printed or stored. The report is
//   built from a whitelist (ids, validated logins, allowlisted
//   statuses, counts); raw error text and unknown fields are
//   dropped, secret-shaped fields are only counted, and a
//   whitelisted id or login that equals a secret value elsewhere
//   in the snapshot is scrubbed rather than echoed.
// Exit code: 0 passed, 1 recorded but not passed, 2 bad input.

import { createReadStream } from 'node:fs'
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

// Iterative with an entry budget: a deeply nested snapshot must
// not overflow the stack, and one huge object must not bypass
// the budget by holding every entry itself. Past the budget the
// scan is incomplete and the verdict fails closed; the count is
// then a floor. Secret values short enough to pose as an id or
// login are kept (in memory only) so the whitelist scrub below
// can refuse to echo one.
function scanSecrets (value) {
  const seen = new WeakSet()
  const stack = [value]
  const values = new Set()
  let count = 0
  let budget = 100_000
  let complete = true
  while (stack.length > 0 && complete) {
    const current = stack.pop()
    if (!current || typeof current !== 'object' || seen.has(current)) {
      continue
    }
    seen.add(current)
    for (const [key, entry] of Object.entries(current)) {
      if (budget-- <= 0) {
        complete = false
        break
      }
      if (SECRET_KEY.test(key) && entry != null && entry !== '') {
        count++
        if ((typeof entry === 'string' && entry.length <= 64) ||
            typeof entry === 'number') {
          values.add(String(entry))
        }
      }
      if (entry && typeof entry === 'object') stack.push(entry)
    }
  }
  return { count, values, complete }
}

// A contradictory failure field anywhere inside a section --
// nested in an item's result object, a second item list, the
// signed-in user -- vetoes the section, not only one sitting on
// the section or an item itself. Same entry budget as the
// secret scan; past it the section fails closed unscanned.
function deepError (section) {
  const seen = new WeakSet()
  const stack = [section]
  let budget = 100_000
  while (stack.length > 0) {
    const current = stack.pop()
    if (!current || typeof current !== 'object' || seen.has(current)) {
      continue
    }
    seen.add(current)
    for (const [key, entry] of Object.entries(current)) {
      if (budget-- <= 0) return 'overflow'
      if ((key === 'error' && Boolean(entry)) ||
          (key === 'errors' && (Array.isArray(entry)
            ? entry.length > 0
            : Boolean(entry))) ||
          (key === 'ok' && entry === false) ||
          (key === 'success' && entry === false) ||
          (key === 'failed' && entry === true)) {
        return 'error'
      }
      if (entry && typeof entry === 'object') stack.push(entry)
    }
  }
  return null
}

const sectionOf = (snapshot, names) => {
  for (const name of names) {
    if (isObject(snapshot?.[name]) || Array.isArray(snapshot?.[name])) {
      return snapshot[name]
    }
  }
  return null
}

// Two aliases for one section (chat beside chatSend) are
// ambiguous evidence: whichever one is clean, the other may
// carry the failure, so the section does not pass at all.
const duplicateSection = (snapshot, names) =>
  names.filter((name) =>
    isObject(snapshot?.[name]) || Array.isArray(snapshot?.[name])).length > 1

// A section may be a bare list, an object holding the list under
// one of its known keys, or a single result object. Every known
// list key present is read (an error in the second list is not
// skipped because the first was clean), and a known list key
// holding a non-list is malformed, not silently ignored.
function itemsOf (section, listKeys) {
  if (Array.isArray(section)) return { items: section, malformed: false }
  if (!isObject(section)) return { items: [], malformed: false }
  const present = listKeys.filter((key) =>
    Object.prototype.hasOwnProperty.call(section, key))
  if (present.length === 0) return { items: [section], malformed: false }
  return {
    items: present.flatMap((key) =>
      Array.isArray(section[key]) ? section[key] : []),
    malformed: present.some((key) => !Array.isArray(section[key]))
  }
}

const statusOf = (section) =>
  isObject(section) && typeof section.status === 'string'
    ? section.status.toLowerCase()
    : null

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

function verdict (section, { listKeys, idKeys, successStatuses, duplicate }) {
  if (section === null) {
    return { ok: false, items: 0, ids: [], status: null, reason: 'section missing' }
  }
  const status = statusOf(section)
  const { items, malformed } = itemsOf(section, listKeys)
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
  if (duplicate) {
    return { ...base, ok: false, reason: 'duplicate section' }
  }
  if (malformed) {
    return { ...base, ok: false, reason: 'malformed item list' }
  }
  // An error anywhere inside the section vetoes it, even beside
  // identified items: a failed send that still carries an id is
  // not evidence the send worked.
  const deep = deepError(section)
  if (deep === 'overflow') {
    return { ...base, ok: false, reason: 'section too large' }
  }
  if (deep === 'error') {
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
    const placeholder = items.some((item) =>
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
function signInVerdict (section, duplicate) {
  if (section === null || Array.isArray(section)) {
    return {
      ok: false, items: 0, ids: [], status: null,
      method: null, login: null, reason: 'section missing'
    }
  }
  // A present but malformed user is not a signed-in user, and
  // the section-level id fallback does not rescue it.
  const malformedUser =
    Object.prototype.hasOwnProperty.call(section, 'user') &&
    !isObject(section.user)
  const user = isObject(section.user)
    ? section.user
    : malformedUser ? {} : section
  const id = validId(user.id ?? (malformedUser ? undefined : section.userId))
  const status = statusOf(section)
  const userStatus = user === section ? null : statusOf(user)
  const method = section.method === 'device-code' ? 'device-code' : null
  const deep = deepError(section)
  const reason = duplicate
    ? 'duplicate section'
    : deep === 'overflow'
      ? 'section too large'
      : deep === 'error'
        ? 'error reported'
        : userStatus !== null && !SIGN_IN_SUCCESS.includes(userStatus)
          ? 'status is not a success status'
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
  const signInNames = ['signIn', 'sign_in', 'deviceCodeSignIn']
  const chatNames = ['chat', 'chatSend', 'sendChat']
  const redeemNames = ['redeem', 'channelPointsRedeem', 'redemption']
  const followNames = ['follow', 'follows']
  const sections = {
    signIn: signInVerdict(
      sectionOf(input, signInNames), duplicateSection(input, signInNames)),
    chat: verdict(sectionOf(input, chatNames), {
      listKeys: ['messages', 'sent', 'items'],
      idKeys: ['id', 'messageId'],
      successStatuses: ['sent', 'delivered', 'success', 'ok'],
      duplicate: duplicateSection(input, chatNames)
    }),
    redeem: verdict(sectionOf(input, redeemNames), {
      listKeys: ['redemptions', 'redeemed', 'items'],
      idKeys: ['id', 'redemptionId'],
      successStatuses: ['redeemed', 'fulfilled', 'complete', 'completed', 'success', 'ok'],
      duplicate: duplicateSection(input, redeemNames)
    }),
    follow: verdict(sectionOf(input, followNames), {
      listKeys: ['follows', 'followed', 'items'],
      idKeys: ['id', 'channelId', 'userId', 'targetId'],
      successStatuses: ['following', 'followed', 'success', 'ok'],
      duplicate: duplicateSection(input, followNames)
    })
  }
  // A whitelisted id or login that equals a secret value in the
  // same snapshot is that secret, whatever field it rode in on:
  // scrub it instead of echoing it into the evidence.
  const secrets = scanSecrets(input)
  for (const section of Object.values(sections)) {
    const kept = section.ids.filter((id) => !secrets.values.has(id))
    if (kept.length !== section.ids.length) {
      section.ids = kept
      section.items = kept.length
      if (section.ok && kept.length === 0) {
        section.ok = false
        section.reason = 'identity matches a secret field'
      }
    }
  }
  if (sections.signIn.login && secrets.values.has(sections.signIn.login)) {
    sections.signIn.login = null
  }
  // An incomplete scan cannot clear any identity it carries: an
  // id past the budget could be the unscanned secret itself, so
  // no id or login is echoed from such a snapshot at all.
  if (!secrets.complete) {
    for (const section of Object.values(sections)) {
      section.ids = []
      section.items = 0
      if (section.reason !== 'section missing') {
        section.ok = false
        section.reason = 'snapshot too large to verify'
      }
    }
    sections.signIn.login = null
  }
  // Following only yourself is not the session's follow of a
  // channel, however the id was labelled (userId included).
  if (sections.follow.ok && sections.signIn.ids.length > 0 &&
      sections.follow.ids.every((id) =>
        sections.signIn.ids.includes(id))) {
    sections.follow.ok = false
    sections.follow.reason = 'follow target is the signed-in user'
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
  // a live snapshot missing its capture time, any section not
  // ok, or a secret scan that ran out of budget before it could
  // clear the snapshot all stay manual-pending.
  const passed = live && capturedAt !== null && allOk && secrets.complete
  return {
    schemaVersion: 1,
    kind: 'opentubex-twitch-account-evidence',
    platform: 'twitch',
    passed,
    verdict: passed ? 'account-half-passed' : 'manual-pending',
    evidenceTier: passed ? 'live' : live ? 'live-incomplete' : 'fixture',
    capturedAt,
    secretsDropped: secrets.count,
    secretsScanComplete: secrets.complete,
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
      // Streamed with a byte cap for file and stdin alike: a
      // size check first would race a growing file and miss a
      // device or fifo whose stat size is 0. Throwing inside
      // the iteration destroys the stream.
      const text = await (async () => {
        const stream = arg === '-' ? process.stdin : createReadStream(arg)
        const chunks = []
        let bytes = 0
        for await (const chunk of stream) {
          const buffer = Buffer.isBuffer(chunk) ? chunk : Buffer.from(chunk)
          bytes += buffer.length
          if (bytes > MAX_INPUT_BYTES) {
            throw new Error('snapshot too large')
          }
          chunks.push(buffer)
        }
        return Buffer.concat(chunks).toString('utf8')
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
