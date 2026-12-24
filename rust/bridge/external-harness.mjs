// Anonymous live harness for the Rumble and Odysee fetch paths.
//
// Unlike the unit tests (fixtures), this talks to the real services
// the way the Rust app does, with no account, no stored cookies, and
// no bypass. Bot checks / Cloudflare challenges are reported as-is;
// that is the point. Cookie values and tokens are never printed,
// only cookie names and counts.
//
// Paths mirrored, so a failure here names the app code it indicts:
// - Rumble search + channel page: `search` / `get_channel_with_page`
//   in rust/crates/opentubex-net/src/rumble_text.rs over its
//   SessionTransport (anonymous cookies kept in memory, redirects
//   followed by hand only to Rumble hosts, `Accept: text/html`,
//   15 s budget), and the channel plan of `external_fetch_requests`
//   in rust/crates/opentubex-web/src/data.rs (GET https://rumble.com/<id>).
//   Result counting mirrors `parse_video_results` /
//   `parse_channel_videos` at the marker level, not a full parse.
// - Odysee search: `search_params` in
//   rust/crates/opentubex-core/src/odysee.rs against the lighthouse
//   index. Odysee channel: `odysee_rpc_request` /
//   `odysee_channel_page_request` in data.rs (JSON-RPC POST to the
//   public proxy, `resolve` a reference, then `claim_search` its
//   first page). The public proxy needs no account token.
//
//   node rust/bridge/external-harness.mjs [--json]
//     [--rumble-query <q>] [--odysee-query <q>]
//     [--odysee-channel @Name[:prefix]]
//
// --help prints usage; --dry-run prints the resolved plan as JSON.
// Neither touches the network. Exit 0 means the harness ran (steps
// may have failed and say so); exit 2 means bad arguments. Fetch
// tier only: the report's passed stays false however clean it is.

const RUMBLE_ORIGIN = 'https://rumble.com'
const RUMBLE_HOSTS = ['rumble.com', 'www.rumble.com']
const ODYSEE_API_URL = 'https://api.na-backend.odysee.com/api/v1/proxy'
const ODYSEE_SEARCH_URL = 'https://lighthouse.odysee.tv/search'
const ODYSEE_PAGE_SIZE = 20
const TIMEOUT_MS = 15_000
const MAX_REDIRECTS = 10
const CHALLENGE_PREFIX_BYTES = 64_000
// Response bodies are read under a cap and refused past it, never
// truncated into a parse: a broken or hostile answer must not grow
// memory without bound inside the timeout. 8 MiB matches the
// shell's largest external answer cap (SoundCloud resolve/script).
const MAX_BODY_BYTES = 8 * 1024 * 1024
// Cookie caps mirrored from rumble_text.rs (MAX_SESSION_COOKIES,
// MAX_COOKIE_BYTES, MAX_SESSION_COOKIE_BYTES,
// MAX_SET_COOKIE_BYTES, MAX_SET_COOKIES_PER_RESPONSE).
const MAX_SESSION_COOKIES = 50
const MAX_COOKIE_BYTES = 4096
const MAX_SESSION_COOKIE_BYTES = 32 * 1024
const MAX_SET_COOKIE_BYTES = 8192
const MAX_SET_COOKIES_PER_RESPONSE = 64

// Bounded body read: the text, or null past the cap (the stream is
// cancelled, not drained). Throws only on a transport read error.
async function readBounded (response, cap = MAX_BODY_BYTES) {
  const declared = Number(response.headers?.get?.('content-length'))
  if (declared > cap) {
    await response.body?.cancel?.().catch(() => {})
    return null
  }
  if (!response.body?.getReader) {
    const text = await response.text()
    return Buffer.byteLength(text) > cap ? null : text
  }
  const reader = response.body.getReader()
  const chunks = []
  let total = 0
  for (;;) {
    const { done, value } = await reader.read()
    if (done) break
    total += value.length
    if (total > cap) {
      await reader.cancel().catch(() => {})
      return null
    }
    chunks.push(value)
  }
  return Buffer.concat(chunks).toString('utf8')
}

const DEFAULTS = {
  rumbleQuery: 'lofi',
  odyseeQuery: 'lofi',
  odyseeChannel: '@Odysee'
}

function usage () {
  return 'usage: node rust/bridge/external-harness.mjs [--json] [--dry-run] ' +
    '[--rumble-query <q>] [--odysee-query <q>] [--odysee-channel @Name[:prefix]]'
}

export function parseArgs (argv) {
  const config = { ...DEFAULTS, json: false, dryRun: false, help: false }
  const seen = new Set()
  for (let i = 0; i < argv.length; i++) {
    const arg = argv[i]
    const take = (name) => {
      // A repeated option must not silently replace the
      // earlier target or query with a later one.
      if (seen.has(name)) throw new Error(`${name} given twice`)
      seen.add(name)
      const value = argv[++i]
      if (value === undefined || value.startsWith('--') || !value.trim()) {
        throw new Error(`${name} needs a value`)
      }
      if (value.length > 254) throw new Error(`${name} value too long`)
      return value
    }
    if (arg === '--json') config.json = true
    else if (arg === '--dry-run') config.dryRun = true
    else if (arg === '--help' || arg === '-h') config.help = true
    else if (arg === '--rumble-query') config.rumbleQuery = take(arg)
    else if (arg === '--odysee-query') config.odyseeQuery = take(arg)
    else if (arg === '--odysee-channel') config.odyseeChannel = take(arg)
    // Never echo the argument: a pasted credential in place
    // of an option must not reach the terminal or a log.
    else throw new Error('unknown option')
  }
  if (!/^@[^\s/:]+(:[0-9a-fA-F]{1,40})?$/.test(config.odyseeChannel)) {
    throw new Error('--odysee-channel must look like @Name or @Name:prefix')
  }
  return config
}

// `is_browser_check` in rumble_text.rs: Cloudflare marks challenges
// with a header; its challenge pages name it in their head.
export function isBrowserCheck (status, headers, body) {
  if (headers.get('cf-mitigated') === 'challenge') return true
  if (status >= 200 && status < 300) return false
  if (!(headers.get('content-type') ?? '').includes('text/html')) return false
  const prefix = body.slice(0, CHALLENGE_PREFIX_BYTES).toLowerCase()
  return prefix.includes('challenges.cloudflare.com') ||
    prefix.includes('_cf_chl_opt') ||
    prefix.includes('<title>just a moment...</title>')
}

function errorText (error) {
  // Never echo a URL or body: a search URL holds the query, and a
  // transport error can carry either. Name and cause code only,
  // and only in the shape a transport error actually uses: a
  // planted cause code must not ride out as a credential.
  const name = /^[A-Za-z][A-Za-z0-9]{0,63}$/.test(error?.name ?? '')
    ? error.name : 'Error'
  const cause = error?.cause?.code ?? error?.cause?.name
  return typeof cause === 'string' &&
    /^[A-Za-z][A-Za-z0-9_-]{0,63}$/.test(cause)
    ? `${name} (${cause})` : name
}

// Server free text kept for diagnosis (titles, header values)
// is redacted first, as in the desktop console recorders:
// Basic as well as Bearer, or the scheme word is eaten and the
// credential behind it survives.
// A leetspeak, reversed, ROT13, or Atbash spelling names
// the same label or failure as its plain form: t0k3n,
// p@ssw0rd, nekot, gbxra, and glpvm are the token and
// password labels, f41led, deliaf, snvyrq, and uzrovw
// the failure. Fold a word only when the folded form is a known
// label, claim, or failure word (or carries one inside a
// compound), so ordinary numbers and titles (2024, h264,
// error404, Top 10) keep their spelling.
const LEET_WORDS = new Set(('token secret password passphrase passcode passwd ' +
  'apikey clientid clientsecret streamkey privatekey secretkey accesstoken ' +
  'refreshtoken authtoken idtoken devicecode verificationcode recoveryphrase ' +
  'seedphrase code key auth pass pin salt seed mnemonic webhook dsn hash hmac ' +
  'passkey cookie session credential credentials nonce bearer oauth csrf xsrf ' +
  'signature otp totp mfa authorization twofactor entropy encryption decryption ' +
  'access refresh client stream private recovery verification device channel ' +
  'login signing error errors errored failed failure failures exception fault ' +
  'denied rejected cancelled canceled expired timeout unauthorized forbidden ' +
  'pending blocked revoked invalid declined aborted skipped partial incomplete ' +
  'unconfirmed unsuccessful banned suspended deleted disabled inactive ' +
  'unavailable gone offline disconnected unknown fixture mock simulated dryrun ' +
  'replay truncated loading notfound false true success successful succeeded ' +
  'passed complete completed valid verified confirmed available status state ' +
  'result outcome verdict ok manualpending signedout notsignedin timedout ' +
  'ratelimited internalerror serviceunavailable toomanyrequests notok errorcode ' +
  'errorcount hasfailed isfailed haserror iserror issuccess isfixture ismock ' +
  'isreplay evidencetier httpstatus statuscode').split(' '))
const LEET_COMPOUND = new RegExp([...LEET_WORDS]
  .filter((word) => word.length >= 5).join('|'))
const LEET = { 0: 'o', 1: 'il', 3: 'e', 4: 'a', 5: 's', 6: 'g', 7: 't',
  8: 'b', 9: 'g', '@': 'a', $: 's', '!': 'i', '+': 't' }
const rot13 = (word) => word.replace(/[a-z]/g, (ch) =>
  String.fromCharCode((ch.charCodeAt(0) - 84) % 26 + 97))
const atbash = (word) => word.replace(/[a-z]/g, (ch) =>
  String.fromCharCode(219 - ch.charCodeAt(0)))
const leetForms = (word) => {
  let forms = ['']
  for (const ch of word) {
    const options = LEET[ch] ?? ch
    forms = forms.flatMap((form) => [...options].map((o) => form + o))
    if (forms.length > 64) return []
  }
  return forms
}
const foldWord = (lower, exactOnly) => {
  if (lower.length < 2 || lower.length > 32 ||
      LEET_WORDS.has(lower) ||
      (!exactOnly && LEET_COMPOUND.test(lower))) return null
  const candidates = []
  if (/[013456789@$!+]/.test(lower)) {
    candidates.push(...leetForms(lower))
  }
  if (lower.length >= 4) {
    const reversed = [...lower].reverse().join('')
    candidates.push(reversed, ...leetForms(reversed))
  }
  // Three letters minimum, as in the recorder: pvb and
  // xrl are key, but a two-letter word stays unfolded.
  if (lower.length >= 3) {
    candidates.push(rot13(lower), atbash(lower))
  }
  return candidates.find((candidate) =>
    LEET_WORDS.has(candidate) ||
    (!exactOnly && LEET_COMPOUND.test(candidate))) ?? null
}
const foldLeetReversed = (value) => value
  // A separator-joined spelling (4pi-k3y, yek_ipa,
  // nekot-ssecca) joins to the label it poses as, and so
  // does the plain label split the same way (t-o-k-e-n,
  // a-p-i-k-e-y): exact joined forms only, so sign-in and
  // channel-points keep their spelling.
  .replace(/\b[A-Za-z0-9@$!+]+(?:[-_.][A-Za-z0-9@$!+]+)+\b/g,
    (joined) => {
      const stripped = joined.toLowerCase().replace(/[-_.]/g, '')
      return LEET_WORDS.has(stripped)
        ? stripped : foldWord(stripped, true) ?? joined
    })
  .replace(/[!+]?[A-Za-z0-9@$]+(?:[!+][A-Za-z0-9@$]+)*/g,
    (token) => foldWord(token.toLowerCase(), false) ?? token)
// Fullwidth spellings name the same label or scheme as
// their plain forms (a fullwidth token label, Bearer, or
// colon), and an HTML-entity or percent-encoded letter,
// space, or separator hides the same assignment
// (tok&#101;n, tok%65n, token&#32;, access_token%3D): normalize
// all before any pattern runs, as the recorder's claim
// scan already does. A Cyrillic or Greek homoglyph, or a
// small-cap, squared, or regional-indicator letter, names
// the same label too (a Greek omicron inside token, a
// Cyrillic a inside password or status): fold those
// lookalikes to the Latin letter they
// pose as, by code point so the map itself cannot be
// mistyped. Format characters (zero-width, bidi
// marks and isolates), variation selectors, and combining
// marks split a label or a credential past every pattern
// below; they carry no evidence.
const CONFUSABLES = new Map([
  // Cyrillic lookalikes, lower then upper.
  ...[0x430, 0x435, 0x43e, 0x440, 0x441, 0x445, 0x443, 0x456,
    0x458, 0x455].map((point, i) =>
    [String.fromCodePoint(point), 'aeopcxyijs'[i]]),
  ...[0x410, 0x412, 0x415, 0x41a, 0x41c, 0x41d, 0x41e, 0x420,
    0x421, 0x422, 0x425, 0x406, 0x408, 0x405].map((point, i) =>
    [String.fromCodePoint(point), 'ABEKMHOPCTXIJS'[i]]),
  // Greek lookalikes, lower then upper.
  ...[0x3bf, 0x3b1, 0x3b5, 0x3b9, 0x3ba, 0x3bd, 0x3c1, 0x3c4,
    0x3c5, 0x3c7, 0x3c9, 0x3c2].map((point, i) =>
    [String.fromCodePoint(point), 'oaeikvptuxwc'[i]]),
  ...[0x391, 0x392, 0x395, 0x397, 0x399, 0x39a, 0x39c, 0x39d,
    0x39f, 0x3a1, 0x3a4, 0x3a7, 0x396].map((point, i) =>
    [String.fromCodePoint(point), 'ABEHIKMNOPTXZ'[i]]),
  // Small-cap letters (no q or x form exists).
  ...[0x1d00, 0x299, 0x1d04, 0x1d05, 0x1d07, 0xa730, 0x262,
    0x29c, 0x26a, 0x1d0a, 0x1d0b, 0x29f, 0x1d0d, 0x274, 0x1d0f,
    0x1d18, 0x280, 0xa731, 0x1d1b, 0x1d1c, 0x1d20, 0x1d21, 0x28f,
    0x1d22].map((point, i) =>
    [String.fromCodePoint(point), 'abcdefghijklmnoprstuvwyz'[i]]),
  // Squared, negative circled/squared, and regional-
  // indicator capitals, which NFKC leaves as they are.
  ...[0x1f130, 0x1f150, 0x1f170, 0x1f1e6].flatMap((start) =>
    [...'ABCDEFGHIJKLMNOPQRSTUVWXYZ'].map((letter, i) =>
      [String.fromCodePoint(start + i), letter]))
])
const normalizeFreeText = (value) => {
  // Decompose first, or NFKC composes a combining mark
  // back into the letter it was splitting (toke + acute).
  let text = String(value).normalize('NFD')
    .replace(/[\p{Mn}\p{Me}]/gu, '').normalize('NFKC')
    .replace(/&equals;?/gi, '=').replace(/&colon;?/gi, ':')
    .replace(/&#(x[0-9a-f]+|\d+);?/gi, (entity, code) => {
      const point = code[0] === 'x' || code[0] === 'X'
        ? parseInt(code.slice(1), 16) : Number(code)
      return point === 9 || point === 10 || point === 13 ||
        (point >= 32 && point <= 126)
        ? String.fromCharCode(point) : entity
    })
    .replace(/[^\x00-\x7f]/gu, (ch) => CONFUSABLES.get(ch) ?? ch)
  // Twice, so a double-encoded separator (%253D) or letter
  // (tok%2565n) also lands. Any printable ASCII, not only
  // the separator: a percent-encoded letter inside the
  // label hides the assignment the same way.
  for (let pass = 0; pass < 2; pass++) {
    text = text.replace(/%([0-9a-f]{2})/gi, (encoded, hex) => {
      const point = parseInt(hex, 16)
      return point === 9 || (point >= 32 && point <= 126)
        ? String.fromCharCode(point) : encoded
    })
  }
  return text.replace(
    /[\p{Cf}\p{Mn}\p{Me}\u034f\u180e\u115f\u1160\u2800\u3164\ufe00-\ufe0f\u{e0100}-\u{e01ef}]/gu, '')
}
const redact = (value) => foldLeetReversed(normalizeFreeText(value))
  .replace(/\b(Bearer|Basic)(?:\s*:\s*|\s+)[A-Za-z0-9._~+/=-]+/gi, '$1 [redacted]')
  .replace(/oauth:[A-Za-z0-9._~+/=-]+/gi, 'oauth:[redacted]')
  // The shapes the shell redactor in desktop-session.sh
  // already strips: a bare JWT, URL userinfo, an auth
  // scheme other than Bearer/Basic (the
  // pattern below would eat only the scheme word and leave
  // the credential), a whole Cookie header (every pair,
  // not only the first; both eat to end of line, since
  // stopping at a quote would expose a quoted secret
  // whose label was eaten), and credential query parameters.
  .replace(/\beyJ[A-Za-z0-9_-]+\.[A-Za-z0-9_-]+(?:\.[A-Za-z0-9_-]+)?/g,
    '[redacted]')
  // Bare credential formats need no label to be secrets: a
  // provider token in a heading or alert is still that
  // token in the evidence.
  .replace(/\b(?:gh[pousr]_[A-Za-z0-9]{20,}|github_pat_[A-Za-z0-9_]{20,}|AKIA[0-9A-Z]{16}|AIza[A-Za-z0-9_-]{35}|xox[baprs]-[A-Za-z0-9-]{10,}|sk_(?:live|test)_[A-Za-z0-9]{16,}|sk-[A-Za-z0-9_-]{20,}|live_\d+_[A-Za-z0-9_-]{8,})/g,
    '[redacted]')
  // A PEM block is a secret whole: header, body, and an
  // unterminated body alike, never only its first line.
  .replace(/-----BEGIN[^-]*-----[\s\S]*?(?:-----END[^-]*-----|$)/g,
    '[redacted]')
  .replace(/([A-Za-z][A-Za-z0-9+.-]*:\/\/)[^/\s"]+@/g, '$1[redacted]@')
  .replace(/(^|[\s"'(\[#=;:<>])\/\/[^/\s"]+@/g, '$1//[redacted]@')
  // A credential in a path segment needs no label either:
  // /reset/<token> is that token in the evidence.
  .replace(/(\/(?:reset|invite|magic[-_]?link|verify|verification|confirm|confirmation|recovery|token|secret|webhook|auth|session|signed|presigned|password|passwd|credentials?|activate|activation|redeem|share|otp|pin)\/)[^\s/"'?&#]+/gi,
    '$1[redacted]')
  .replace(/\b(authorization["'\s]*[:=]["'\s]*)(?!(?:Bearer|Basic)\b)[^\n\r]*/gi,
    '$1[redacted]')
  .replace(/\b(cookie["'\s]*[:=]["'\s]*)[^\n\r]*/gi,
    '$1[redacted]')
  .replace(/([?&](?:code|otp|sig|signature|auth|key|token|access_token|refresh_token|api_key|client_secret|password|session|secret)=)[^&\s"]+/gi,
    '$1[redacted]')
  // An unquoted passphrase or recovery phrase is spaces
  // and all: eating only its first word leaves the rest.
  // Quoted values are left to the quoted pattern below.
  .replace(/\b(pass(?:word|phrase|[-_ ]phrase))(["']?\s*(?:[:=]\s*|(?:is|was)\s+|\s+))(?!\s*["'])[^\n\r}]+/gi,
    '$1$2[redacted]')
  .replace(/\b((?:recovery|seed)[-_ ]phrase|mnemonic|private[-_. ]key)(?:["']?\s*(?:[:=]\s*|(?:is|was)\s+)|\s+)(?!\s*["'])[^\n\r}]+/gi,
    '$1 [redacted]')
  // A secret named in a sentence is spaces and all the
  // same way: 'token is <words>' keeps only its first
  // word under the generic pattern below.
  .replace(/\b((?:access|refresh|auth|id)[-_ ]?token|token|secret|api[-_. ]?key|client[-_. ]?secret|stream[-_. ]?key|credential|session|cookie|nonce|signature|otp|totp|mfa|csrf|xsrf|jwt|bearer|code|key|auth|pass)(["']?\s*(?:is|was)\s+)(?!\s*["'])[^\n\r}]+/gi,
    '$1$2[redacted]')
  // Weak labels name a credential only with an assignment
  // behind them (private=, refresh:, verification=): a
  // space after them is an ordinary title word.
  .replace(/\b(private|refresh|verification|recovery|access|entropy)(["']?\s*[:=]\s*)(["'])(?:\\[\s\S]|(?!\3)[\s\S])*?(?:\3|$)/gi,
    '$1$2$3[redacted]$3')
  .replace(/\b(private|refresh|verification|recovery|access|entropy)(["']?\s*[:=]\s*)[^\s"',}]+/gi,
    '$1$2[redacted]')
  // Bare labels too: a device code reported as plain
  // "code:", "key:", "auth:", or "pass:" is still a
  // credential. Word-edged, so author/keyboard survive.
  .replace(/\b(code|key|auth|pass(?![-_ ]phrase\b)|mnemonic|seed|hash)(["']?\s*(?:[:=]\s*|(?:is|was)\s+|(?:->|=>)\s*|[-|/]\s+))(["'])(?:\\[\s\S]|(?!\3)[\s\S])*?(?:\3|$)/gi,
    '$1$2$3[redacted]$3')
  .replace(/\b(code|key|auth|pass(?![-_ ]phrase\b)|mnemonic|seed|hash)(["':=\s]+(?:(?:is|was)["':=\s]+|(?:->|=>)\s*|[-|/]\s+)?)[^\s"',}]+/gi,
    '$1$2[redacted]')
  // A quoted secret value can contain spaces, and an
  // unterminated quote (or one past the kept-text cap)
  // must not leave its later words behind.
  .replace(/\b([\w-]*(?:api[-_. ]?key|(?:stream|ssh|access|signing|encryption|decryption|auth|login|recovery|backup|webhook|channel|device|user|master)[-_ ]?key|key(?:store|pair)|pass[-_ ]?word|(?:recovery|backup|master)[-_ ]?seed|webhook(?:[-_ ]?(?:url|link))?|dsn|client[-_. ]?id|(?:user|device|verification|auth|confirmation|security|recovery|login)[-_ ]?code|one[-_ ]?time[-_ ]?code|(?:recovery|seed)[-_ ]?phrase|secret[-_. ]?key|private[-_. ]?key|token|pass(?:word|wd|phrase|code)|pwd|pin(?:code)?|otp|totp|mfa|authorization|cookie|secret|session|credential|nonce|bearer|jwt|oauth|csrf|xsrf|signature|response|verifier|assertion|attestation|digest|proof|magic[-_ ]?link|signed[-_ ]?url|presigned[-_ ]?url|(?:reset|invite|login|sign[-_ ]?in)[-_ ]?link|hmac|2fa|two[-_ ]?factor|connection[-_ ]?string|(?:database|db)[-_ ]?url)[\w-]*)(["']?\s*(?:[:=]\s*|(?:is|was)\s+|(?:->|=>)\s*|[-|/]\s+))(["'])(?:\\[\s\S]|(?!\3)[\s\S])*?(?:\3|$)/gi,
    '$1$2$3[redacted]$3')
  .replace(/\b([\w-]*(?:api[-_. ]?key|(?:stream|ssh|access|signing|encryption|decryption|auth|login|recovery|backup|webhook|channel|device|user|master)[-_ ]?key|key(?:store|pair)|pass[-_ ]?word|(?:recovery|backup|master)[-_ ]?seed|webhook(?:[-_ ]?(?:url|link))?|dsn|client[-_. ]?id|(?:user|device|verification|auth|confirmation|security|recovery|login)[-_ ]?code|one[-_ ]?time[-_ ]?code|(?:recovery|seed)[-_ ]?phrase|secret[-_. ]?key|private[-_. ]?key|token|pass(?:word|wd|phrase|code)|pwd|pin(?:code)?|otp|totp|mfa|authorization|cookie|secret|session|credential|nonce|bearer|jwt|oauth|csrf|xsrf|signature|response|verifier|assertion|attestation|digest|proof|magic[-_ ]?link|signed[-_ ]?url|presigned[-_ ]?url|(?:reset|invite|login|sign[-_ ]?in)[-_ ]?link|hmac|2fa|two[-_ ]?factor|connection[-_ ]?string|(?:database|db)[-_ ]?url)[\w-]*)(["':=\s]+(?:(?:is|was)["':=\s]+|(?:->|=>)\s*|[-|/]\s+)?)[^\s"',}]+/gi,
    '$1$2[redacted]')
const headerText = (value) =>
  value == null ? null : redact(value).slice(0, 80)

function shortTitle (value) {
  const text = redact(String(value ?? '')).replace(/\s+/g, ' ').trim()
  return text ? text.slice(0, 80) : null
}

// The anonymous Rumble session: cookies Rumble sets are kept in
// memory and sent back, redirects followed by hand so a redirect can
// set the cookie the next hop needs, only to Rumble hosts. The jar
// mirrors rumble_text.rs: name/value validation, Domain/Path
// scoping, expiry deletion, and the caps above, so a hostile or
// broken answer cannot grow it, scope a cookie outside Rumble, or
// keep a deleted cookie alive. Values are never printed.
class RumbleSession {
  constructor (fetchImpl) {
    this.fetch = fetchImpl
    this.cookies = new Map() // domain|path|name -> cookie, values unprinted
    this.hops = []
  }

  cookieNames () {
    // A cookie name is server free text too: a credential
    // set as the name must not ride out as a name.
    return [...new Set([...this.cookies.values()]
      .map(c => redact(c.name)))].sort()
  }

  cookieHeader (url) {
    const sending = [...this.cookies.values()].filter(cookie =>
      (cookie.hostOnly
        ? url.hostname === cookie.domain
        : url.hostname === cookie.domain ||
          url.hostname.endsWith(`.${cookie.domain}`)) &&
      (url.pathname === cookie.path ||
        (url.pathname.startsWith(cookie.path) &&
          (cookie.path.endsWith('/') ||
            url.pathname[cookie.path.length] === '/'))))
    return sending.length
      ? sending.map(c => `${c.name}=${c.value}`).join('; ')
      : null
  }

  storeCookies (setCookies, host) {
    for (const header of setCookies.slice(0, MAX_SET_COOKIES_PER_RESPONSE)) {
      if (typeof header !== 'string' || header.length > MAX_SET_COOKIE_BYTES) {
        continue
      }
      const segments = header.split(';')
      const pair = segments[0]
      const eq = pair.indexOf('=')
      if (eq <= 0) continue
      const name = pair.slice(0, eq).trim()
      let value = pair.slice(eq + 1).trim()
      if (value.startsWith('"') && value.endsWith('"') && value.length > 1) {
        value = value.slice(1, -1)
      }
      // Token name; printable value with no quote, separator, or
      // backslash, as in rumble_text.rs: it goes back out verbatim.
      if (!/^[!#$%&'*+\-.^_`|~0-9A-Za-z]+$/.test(name) ||
          !/^[\x21-\x7e]*$/.test(value) || /["\\]/.test(value) ||
          name.length > 128 || name.length + value.length > MAX_COOKIE_BYTES) {
        continue
      }
      let domain = null
      let path = '/'
      let expired = false
      for (const attribute of segments.slice(1)) {
        const [rawKey, ...rest] = attribute.split('=')
        const key = rawKey.trim().toLowerCase()
        const attrValue = rest.join('=').trim()
        if (key === 'domain') domain = attrValue.replace(/^\./, '').toLowerCase()
        else if (key === 'path' && attrValue.startsWith('/')) path = attrValue
        else if (key === 'max-age' && Number(attrValue) <= 0) expired = true
        else if (key === 'expires' && Date.parse(attrValue) <= Date.now()) {
          expired = true
        }
      }
      // A Domain outside Rumble, or one the setting host is not
      // under, is dropped as a browser drops it.
      if (domain !== null &&
          (!RUMBLE_HOSTS.includes(domain) ||
            (host !== domain && !host.endsWith(`.${domain}`)))) {
        continue
      }
      const cookie = {
        name, value, domain: domain ?? host, hostOnly: domain === null, path
      }
      const key = `${cookie.domain}|${path}|${name}`
      this.cookies.delete(key)
      if (expired) continue
      this.cookies.set(key, cookie)
      // Oldest first when a cap needs the room.
      let total = [...this.cookies.values()]
        .reduce((sum, c) => sum + c.name.length + c.value.length, 0)
      while (this.cookies.size > MAX_SESSION_COOKIES ||
             total > MAX_SESSION_COOKIE_BYTES) {
        const [oldestKey, oldest] = this.cookies.entries().next().value
        this.cookies.delete(oldestKey)
        total -= oldest.name.length + oldest.value.length
      }
    }
  }

  async getPage (url) {
    let current = url
    for (let hop = 0; hop <= MAX_REDIRECTS; hop++) {
      const parsed = new URL(current)
      const host = parsed.hostname
      if (parsed.protocol !== 'https:' ||
          !RUMBLE_HOSTS.includes(host)) {
        return { ok: false, error: 'redirect left Rumble hosts', hops: [...this.hops] }
      }
      const headers = { Accept: 'text/html' }
      const cookie = this.cookieHeader(new URL(current))
      if (cookie) headers.Cookie = cookie
      let response
      try {
        response = await this.fetch(current, {
          headers,
          redirect: 'manual',
          signal: AbortSignal.timeout(TIMEOUT_MS)
        })
      } catch (error) {
        return { ok: false, error: errorText(error), hops: [...this.hops] }
      }
      this.storeCookies(response.headers.getSetCookie?.() ?? [], host)
      this.hops.push(response.status)
      const location = response.headers.get('location')
      if (response.status >= 300 && response.status < 400 && location) {
        // The redirect body is not evidence; cancel, never drain it.
        await response.body?.cancel().catch(() => {})
        try {
          current = new URL(location, current).href
        } catch {
          return {
            ok: false, status: response.status,
            error: 'redirect location was not a URL',
            hops: [...this.hops]
          }
        }
        continue
      }
      let body
      try {
        body = await readBounded(response)
      } catch (error) {
        return {
          ok: false,
          status: response.status,
          browserCheck: isBrowserCheck(response.status, response.headers, ''),
          cfMitigated: headerText(response.headers.get('cf-mitigated')),
          server: headerText(response.headers.get('server')),
          error: `body read failed: ${errorText(error)}`,
          hops: [...this.hops]
        }
      }
      if (body === null) {
        return {
          ok: false,
          status: response.status,
          browserCheck: isBrowserCheck(response.status, response.headers, ''),
          cfMitigated: headerText(response.headers.get('cf-mitigated')),
          server: headerText(response.headers.get('server')),
          error: 'response too large',
          hops: [...this.hops]
        }
      }
      return {
        ok: response.ok,
        status: response.status,
        browserCheck: isBrowserCheck(response.status, response.headers, body),
        cfMitigated: headerText(response.headers.get('cf-mitigated')),
        server: headerText(response.headers.get('server')),
        bytes: body.length,
        body,
        // Internal only, never printed: the caller checks the
        // redirects landed on the page that was asked for.
        finalUrl: current,
        hops: [...this.hops]
      }
    }
    return { ok: false, error: `more than ${MAX_REDIRECTS} redirects`, hops: [...this.hops] }
  }
}

// Marker-level mirrors of parse_video_results / parse_channel_videos:
// enough to say the page carried readable results, not a full parse.
// Markers inside a comment or template are not rendered
// results; a search article inside a script is not either.
// The channel grid's own script is its evidence, so scripts
// stay for that count.
const stripInert = (html, scripts = false) => {
  const visible = html
    .replace(/<!--[\s\S]*?(?:-->|$)/g, '')
    .replace(/<template\b[^>]*>[\s\S]*?(?:<\/template\s*>|$)/gi, '')
  return scripts
    ? visible.replace(/<script\b[^>]*>[\s\S]*?(?:<\/script\s*>|$)/gi, '')
    : visible
}
export function countRumbleSearchResults (html) {
  const blocks = stripInert(html, true)
    .split(/<article\b[^>]*class="[^"]*\bvideo-item\b/).slice(1)
  // A flood of result-shaped blocks is not a search page:
  // fail closed instead of counting it as evidence.
  if (blocks.length > 10_000) {
    return { results: 0, firstTitle: null, firstChannelId: null }
  }
  const seen = new Set()
  let firstTitle = null
  let firstChannelId = null
  for (const raw of blocks) {
    // One article only: links after </article> (footer, related
    // rails) are not this result, and a repeated video counts
    // once, as parse_video_results dedupes by id.
    const block = raw.split(/<\/article\b/i)[0]
    // The video link itself, on Rumble or relative: a
    // /v<id> shape in text or on another host is no result.
    const id = block.match(
      /href\s*=\s*["'](?:https:\/\/(?:www\.)?rumble\.com)?\/v([0-9a-zA-Z]{1,20})[-.]/i)?.[1]
    if (!id || seen.has(id)) continue
    seen.add(id)
    if (!firstTitle) {
      firstTitle = shortTitle(
        block.match(/<h3\b[^>]*class="[^"]*\bvideo-item--title\b[^"]*"[^>]*>([\s\S]*?)<\/h3>/)
          ?.[1]?.replace(/<[^>]+>/g, ' '))
    }
    if (!firstChannelId) {
      const channel = block.match(
        /href="\/(c|user)\/([A-Za-z0-9_][A-Za-z0-9_.-]{0,99})/)
      firstChannelId = channel && !channel[2].includes('..')
        ? `${channel[1]}/${channel[2]}` : null
    }
  }
  return { results: seen.size, firstTitle, firstChannelId }
}

export function countRumbleChannelVideos (html) {
  const seen = new Set()
  let grids = 0
  for (const match of stripInert(html).matchAll(/<rum-videos-grid\b[^>]*>\s*<script\b[^>]*>([\s\S]*?)<\/script>/g)) {
    grids++
    try {
      const items = JSON.parse(match[1]).items
      // A flood grid beside a clean one is still a flood:
      // fail closed instead of counting the clean grid alone.
      if (Array.isArray(items) && items.length > 10_000) {
        return { grids, videos: 0 }
      }
      if (Array.isArray(items)) {
        // parse_listed_video also needs a Rumble video link:
        // an entry with no url, or one off Rumble, is no video.
        // The same video listed twice counts once, by its id.
        for (const item of items) {
          if (item?.object_type !== 'video' &&
              item?.object_type !== undefined) continue
          for (const link of [item?.url, item?.relative_url]) {
            const id = typeof link === 'string' && link.match(
              /^(?:https:\/\/(?:www\.)?rumble\.com)?\/v([0-9a-zA-Z]{1,20})[-.]/)?.[1]
            if (id) { seen.add(id); break }
          }
        }
      }
    } catch { /* an unreadable grid counts as no videos, as in Rust */ }
  }
  return { grids, videos: seen.size }
}

// A redirect that lands elsewhere (home, login, another
// channel, another query) is not the page that was asked
// for, however result-shaped its body is. The final URL
// itself is never printed; only this verdict is.
function onRequestedPage (finalUrl, paths, query = null) {
  try {
    const url = new URL(finalUrl)
    const path = url.pathname.toLowerCase()
    return paths.some(expected =>
      path === expected || path.startsWith(`${expected}/`)) &&
      (query === null || url.searchParams.get('q') === query)
  } catch { return false }
}

async function rumbleSteps (config, fetchImpl) {
  const session = new RumbleSession(fetchImpl)
  const steps = []
  // URLSearchParams encoding, as encode_query in rumble_text.rs.
  const query = new URLSearchParams({ q: config.rumbleQuery }).toString()
  const search = await session.getPage(`${RUMBLE_ORIGIN}/search/video?${query}`)
  const step = {
    step: 'rumble-search',
    ok: false,
    status: search.status ?? null,
    hops: search.hops,
    browserCheck: search.browserCheck ?? false,
    cfMitigated: search.cfMitigated ?? null,
    server: search.server ?? null,
    bytes: search.bytes ?? null,
    cookieNames: session.cookieNames(),
    error: search.error ?? null
  }
  let channelId = null
  if (search.body && !search.browserCheck) {
    const counted = countRumbleSearchResults(search.body)
    const onPage = onRequestedPage(
      search.finalUrl, ['/search/video'], config.rumbleQuery)
    step.results = counted.results
    step.firstTitle = counted.firstTitle
    // A channel named by some other page is not followed.
    channelId = onPage ? counted.firstChannelId : null
    step.firstChannelId = channelId ? redact(channelId) : null
    if (!onPage) step.error ??= 'redirected away from requested page'
    step.ok = search.status === 200 && counted.results > 0 &&
      onPage && !step.error
  }
  steps.push(step)

  if (channelId) {
    const page = await session.getPage(`${RUMBLE_ORIGIN}/${channelId}`)
    const channelStep = {
      step: 'rumble-channel',
      channelId: redact(channelId),
      ok: false,
      status: page.status ?? null,
      hops: page.hops,
      browserCheck: page.browserCheck ?? false,
      cfMitigated: page.cfMitigated ?? null,
      bytes: page.bytes ?? null,
      cookieNames: session.cookieNames(),
      error: page.error ?? null
    }
    if (page.body && !page.browserCheck) {
      const counted = countRumbleChannelVideos(page.body)
      // /c/<name> and /user/<name> name the same channel;
      // a tab under it is still its page, another name is not.
      const name = channelId.split('/')[1].toLowerCase()
      const onPage = onRequestedPage(
        page.finalUrl, [`/c/${name}`, `/user/${name}`])
      channelStep.grids = counted.grids
      channelStep.videos = counted.videos
      if (!onPage) {
        channelStep.error ??= 'redirected away from requested page'
      }
      channelStep.ok = page.status === 200 && counted.videos > 0 &&
        onPage && !channelStep.error
    }
    steps.push(channelStep)
  }
  return steps
}

async function odyseeRpc (fetchImpl, method, params) {
  // odysee_rpc_request in data.rs, verbatim shape.
  const response = await fetchImpl(`${ODYSEE_API_URL}?m=${method}`, {
    method: 'POST',
    // Never follow a redirect to another host and read its
    // answer as Odysee's; a 3xx is judged as the non-200 it is.
    redirect: 'manual',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ jsonrpc: '2.0', method, params }),
    signal: AbortSignal.timeout(TIMEOUT_MS)
  })
  const text = await readBounded(response)
  let doc = null
  try { doc = text === null ? null : JSON.parse(text) } catch { /* not JSON */ }
  return { status: response.status, doc, tooLarge: text === null }
}

// is_claim_id / is_channel_claim in odysee.rs.
const isClaimId = (value) =>
  typeof value === 'string' && /^[0-9a-f]{40}$/.test(value)

// An error claim in any shape the proxy uses vetoes the step
// or excludes the item: error/errors beside the payload, a
// non-success errorCode/code, a failure status/state, or an
// ok/success/successful false.
const stripInvisible = (value) =>
  foldLeetReversed(normalizeFreeText(value))
// Claim names compare normalized, as in the recorder: casing,
// separators, dots, spaces, invisible characters, and
// fullwidth spellings name the same claim.
const normalizeName = (name) =>
  stripInvisible(name).toLowerCase().replace(/[-_.\s]/g, '')
const normClaim = (value) => typeof value === 'string'
  ? stripInvisible(value).trim().toLowerCase() : value
const FAILURE_STATUSES = new Set([
  'error', 'errored', 'failed', 'failure', 'unsuccessful',
  'denied', 'rejected', 'cancelled', 'canceled', 'expired',
  'timeout', 'unauthorized', 'forbidden', 'not-found',
  'pending', 'blocked', 'revoked', 'invalid', 'unavailable',
  'internal-error', 'service-unavailable', 'too-many-requests',
  'fixture', 'manual-pending', 'not-ok', 'unconfirmed',
  'unknown', 'offline', 'disconnected', 'rate-limited',
  'declined', 'aborted', 'skipped', 'partial', 'incomplete',
  'banned', 'suspended', 'deleted', 'disabled', 'inactive',
  'gone', 'timed-out', 'fail', 'signed-out', 'not-signed-in',
  'loading', 'truncated', 'mock', 'simulated', 'dry-run',
  'replay'
])
const FAILURE_COMPACT = new Set(
  [...FAILURE_STATUSES].map(status => status.replace(/-/g, '')))
// A failure status with words around it ('denied by server')
// is still that failure, as in the Twitch recorder: match a
// known status as a hyphen-bounded part of the phrase. The
// compact spelling (timedout, signedout, notfound) is the
// same status with its separators dropped.
const failureStatus = (value) => {
  if (typeof value !== 'string') return false
  const normalized = stripInvisible(value).toLowerCase()
    .replace(/[^a-z0-9]+/g, '-').replace(/^-|-$/g, '')
  return FAILURE_COMPACT.has(normalized.replace(/-/g, '')) ||
    [...FAILURE_STATUSES].some((status) =>
      normalized.startsWith(`${status}-`) ||
      normalized.endsWith(`-${status}`) ||
      normalized.includes(`-${status}-`))
}
// The error may sit nested in a container (result.meta, an
// item's value object) beside otherwise clean items, in any
// claim spelling: a false ok/success, a fixture label, a
// failure status phrase. Item lists stay per-item, so those
// arrays are not walked here; a container array (meta: [{…}])
// is walked like the object it wraps. Past the entry budget
// the shape is unscanned and vetoes rather than passing clean.
function hasErrorShape (obj, top = false) {
  if (!obj || typeof obj !== 'object') return false
  const seen = new WeakSet()
  const stack = Array.isArray(obj)
    ? obj.map(entry => [entry, top]) : [[obj, top]]
  let budget = 100_000
  while (stack.length > 0) {
    const [current, isTop] = stack.pop()
    if (!current || typeof current !== 'object' ||
        Array.isArray(current) || seen.has(current)) continue
    seen.add(current)
    for (const [key, value] of Object.entries(current)) {
      if (budget-- <= 0) return true
      const name = normalizeName(key)
      const present = Array.isArray(value)
        ? value.length > 0 : Boolean(value)
      const falseClaim = value === false || value === 0 ||
        (typeof value === 'string' &&
          ['false', 'no', 'off', '0'].includes(
            normClaim(value)))
      const trueFlag = value === true || value === 1 ||
        (typeof value === 'string' &&
          ['true', 'yes', 'on', '1'].includes(
            normClaim(value)))
      if (((name.startsWith('err') || name.startsWith('failure') ||
            name.startsWith('exception')) && present &&
            name !== 'errorfree' &&
            !(name === 'errorcode' &&
              ['0', 'ok', 'success', 'none'].includes(
                normClaim(String(value)))) &&
            !((name === 'errorcount' || name === 'errorscount') &&
              Number(value) === 0)) ||
          (['ok', 'success', 'successful', 'issuccess',
            'succeeded', 'passed', 'complete', 'completed',
            'done', 'verified', 'confirmed', 'valid',
            'available'].includes(name) &&
            (falseClaim || failureStatus(value))) ||
          // live:false vetoes only at the document/result top:
          // inside an item it can name a stream state.
          (isTop && (name === 'live' || name === 'islive') &&
            falseClaim) ||
          // is/has spellings name the same flag: isBlocked,
          // hasError, isMock, hasFailed.
          (['fixture', 'mock', 'simulated', 'error', 'failed',
            'failure', 'dryrun', 'replay', 'truncated',
            'incomplete', 'partial', 'pending', 'blocked',
            'denied', 'rejected', 'revoked', 'expired',
            'cancelled', 'canceled', 'skipped', 'aborted',
            'declined', 'banned', 'suspended', 'disabled',
            'deleted', 'inactive', 'unavailable', 'gone']
            .includes(name.replace(/^(?:is|has)/, '')) &&
            trueFlag) ||
          ((name === 'failedcount' || name === 'failurescount') &&
            Number(value) > 0) ||
          ((name === 'status' || name === 'state' ||
              name === 'result' || name === 'outcome' ||
              name === 'verdict' || name === 'statuscode' ||
              name === 'httpstatus') &&
            (failureStatus(value) || Number(value) >= 400)) ||
          // A nested error code is the error it names; a
          // nested language or country code is not, so only
          // an HTTP-shaped or failure-word code vetoes here.
          (name === 'code' &&
            (Number(value) >= 400 || failureStatus(value))) ||
          ((name === 'evidencetier' || name === 'tier') &&
            normClaim(value) !== 'live' &&
            normClaim(value) !== 'fetch') ||
          // A generic code/detail at the document top is the
          // error it names, in any claim spelling.
          (isTop && name === 'detail' && present) ||
          (isTop && name === 'code' && value != null &&
            !['0', '200', 'ok', 'success'].includes(
              normClaim(String(value))))) {
        return true
      }
      if (Array.isArray(value)) {
        if (!['items', 'hits', 'results', 'claims'].includes(name)) {
          if (value.length > budget) return true
          for (const entry of value) stack.push([entry, false])
        }
      } else if (value && typeof value === 'object') {
        stack.push([value, false])
      }
    }
  }
  return false
}

function rpcError (doc) {
  // Fixed text, never the server's message: an error body can
  // echo request data, and the verdict only needs the veto.
  // The error may sit on the document or inside its result
  // container, beside otherwise clean items.
  return hasErrorShape(doc, true) ||
    hasErrorShape(doc?.result, true)
    ? 'RPC error' : null
}

async function odyseeSteps (config, fetchImpl) {
  const steps = []
  // search_params in odysee.rs, videos, first page.
  const params = new URLSearchParams({
    s: config.odyseeQuery,
    size: String(ODYSEE_PAGE_SIZE),
    from: '0',
    claimType: 'file',
    nsfw: 'false',
    free_only: 'true',
    mediaType: 'video,audio'
  })
  const searchStep = { step: 'odysee-search', ok: false, status: null, error: null }
  try {
    const response = await fetchImpl(`${ODYSEE_SEARCH_URL}?${params}`, {
      redirect: 'manual',
      signal: AbortSignal.timeout(TIMEOUT_MS)
    })
    searchStep.status = response.status
    const text = await readBounded(response)
    let hits = null
    try { hits = text === null ? null : JSON.parse(text) } catch { /* not JSON */ }
    if (text === null) {
      searchStep.error = 'response too large'
    } else if (Array.isArray(hits)) {
      // odysee_search_ids keeps only hits with a valid claimId,
      // deduped; a hit list of anything else loads no results.
      const ids = hits.length > 10_000 ? [] : [...new Set(
        hits.filter(hit => !hasErrorShape(hit))
          .map(hit => hit?.claimId).filter(isClaimId))]
      searchStep.hits = ids.length
      searchStep.ok = response.status === 200 && ids.length > 0
    } else {
      searchStep.error = 'search answer was not a hit list'
    }
  } catch (error) {
    searchStep.error = errorText(error)
  }
  steps.push(searchStep)

  // external_fetch_requests for an Odysee channel by reference:
  // resolve first, then the channel page round once the claim ID
  // is known (odysee_channel_page_request, videos tab).
  const resolveUrl = `lbry://${config.odyseeChannel.replace(':', '#')}`
  const resolveStep = {
    // The channel is free text a credential could be pasted
    // into, like the queries: echoed redacted, used as given.
    step: 'odysee-resolve', channel: redact(config.odyseeChannel),
    ok: false, status: null, error: null
  }
  let claimId = null
  try {
    const { status, doc, tooLarge } = await odyseeRpc(fetchImpl, 'resolve', { urls: [resolveUrl] })
    resolveStep.status = status
    const claim = doc?.result?.[resolveUrl]
    // Only a channel claim (is_channel_claim) may drive the
    // channel page; a stream claim or a malformed id is not a
    // resolved channel, and an RPC error vetoes the step even
    // when a claim rode along with it.
    // The claim must be the channel that was asked for, not
    // some other channel riding in the resolve answer. The
    // name alone does not settle it when a prefix was given:
    // the prefix is what tells same-named channels apart, so
    // the claim id must carry it.
    const [wantedName, wantedPrefix] = config.odyseeChannel.split(':')
    const wanted = wantedName.toLowerCase()
    const isChannel = claim?.value_type === 'channel' &&
      isClaimId(claim?.claim_id) &&
      (!wantedPrefix ||
        claim.claim_id.startsWith(wantedPrefix.toLowerCase())) &&
      typeof claim?.name === 'string' &&
      claim.name.toLowerCase() === wanted &&
      !hasErrorShape(claim)
    claimId = isChannel && !rpcError(doc) ? claim.claim_id : null
    resolveStep.claimFound = Boolean(isChannel)
    // value_type is server free text: only a claim-type-shaped
    // word is diagnostic, anything else is dropped, not echoed.
    resolveStep.claimType =
      typeof claim?.value_type === 'string' &&
      /^[a-z][a-z_-]{0,31}$/.test(claim.value_type)
        ? claim.value_type
        : null
    resolveStep.error = tooLarge ? 'response too large'
      : rpcError(doc) ?? (hasErrorShape(claim) ? 'resolve error' : null)
    resolveStep.ok = status === 200 && resolveStep.claimFound &&
      Boolean(claimId)
  } catch (error) {
    resolveStep.error = errorText(error)
  }
  steps.push(resolveStep)

  if (claimId) {
    const pageStep = { step: 'odysee-channel-page', ok: false, status: null, error: null }
    try {
      const { status, doc, tooLarge } = await odyseeRpc(fetchImpl, 'claim_search', {
        channel_ids: [claimId],
        claim_type: ['stream'],
        order_by: ['release_time'],
        page: 1,
        page_size: ODYSEE_PAGE_SIZE,
        stream_types: ['video', 'audio'],
        has_source: true,
        not_tags: ['c:unlisted', 'c:private', 'c:members-only']
      })
      pageStep.status = status
      const items = doc?.result?.items
      pageStep.error = tooLarge ? 'response too large' : rpcError(doc)
      if (Array.isArray(items)) {
        // Only this channel's own stream claims count
        // (signing_channel, as odysee_author reads it):
        // another channel's page, the channel claim itself,
        // a non-stream claim, or a private/unlisted/members
        // item the request excluded is not this channel's
        // public video proof. Absent type fields stay
        // allowed, as in the Rumble grid count.
        const itemTags = item => [item?.tags, item?.value?.tags]
          .flatMap(tags => Array.isArray(tags) ? tags : [tags])
          .filter(tag => typeof tag === 'string')
          .map(tag => tag.toLowerCase())
        const streamType = item =>
          item?.value?.stream_type ?? item?.stream_type
        const valid = items.length > 10_000 ? [] : [...new Map(
          items.filter(item => isClaimId(item?.claim_id) &&
            item.claim_id !== claimId &&
            (item?.value_type === undefined ||
              item.value_type === 'stream') &&
            (streamType(item) === undefined ||
              ['video', 'audio'].includes(streamType(item))) &&
            !itemTags(item).some(tag =>
              ['c:unlisted', 'c:private', 'c:members-only']
                .includes(tag)) &&
            !hasErrorShape(item) &&
            !hasErrorShape(item?.signing_channel) &&
            item?.signing_channel?.claim_id === claimId)
            .map(item => [item.claim_id, item])).values()]
        pageStep.items = valid.length
        pageStep.firstTitle = shortTitle(
          valid[0]?.value?.title ?? valid[0]?.name)
        pageStep.ok = status === 200 && valid.length > 0 && !pageStep.error
      }
    } catch (error) {
      pageStep.error = errorText(error)
    }
    steps.push(pageStep)
  }
  return steps
}

export async function run (config, fetchImpl = fetch) {
  const steps = [
    ...await rumbleSteps(config, fetchImpl),
    ...await odyseeSteps(config, fetchImpl)
  ]
  const byName = Object.fromEntries(steps.map(step => [step.step, step]))
  return {
    schemaVersion: 1,
    kind: 'opentubex-external-harness',
    tier: 'fetch',
    passed: false,
    anonymous: true,
    steps,
    verdict: {
      passed: false,
      rumble: {
        searchOk: byName['rumble-search']?.ok ?? false,
        results: byName['rumble-search']?.results ?? null,
        browserCheck: steps.some(step =>
          step.step.startsWith('rumble') && step.browserCheck),
        channelOk: byName['rumble-channel']?.ok ?? null,
        channelVideos: byName['rumble-channel']?.videos ?? null
      },
      odysee: {
        searchOk: byName['odysee-search']?.ok ?? false,
        hits: byName['odysee-search']?.hits ?? null,
        resolveOk: byName['odysee-resolve']?.ok ?? false,
        channelPageOk: byName['odysee-channel-page']?.ok ?? null,
        channelItems: byName['odysee-channel-page']?.items ?? null
      }
    }
  }
}

if (import.meta.url === `file://${process.argv[1]}`) {
  let config
  try {
    config = parseArgs(process.argv.slice(2))
  } catch (error) {
    console.error(`${error.message}\n${usage()}`)
    process.exit(2)
  }
  if (config.help) {
    console.log(usage())
  } else if (config.dryRun) {
    // Queries are free text a credential could be pasted
    // into; the plan names the channel redacted, never the
    // queries.
    console.log(JSON.stringify({
      ...config, rumbleQuery: '[redacted]',
      odyseeQuery: '[redacted]',
      odyseeChannel: redact(config.odyseeChannel),
      network: false
    }))
  } else {
    const report = await run(config)
    console.log(config.json ? JSON.stringify(report) : JSON.stringify(report, null, 2))
  }
}
