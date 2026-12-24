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
//   a strict ISO 8601 capturedAt with a timezone that is neither
//   in the future nor stale (the recorder runs when the session
//   ends, so a capture older than 30 days is a replay, not this
//   session), no contradictory failure claim at the top level of
//   the snapshot, and all four sections ok. A fixture, however
//   clean, records passed false and stays manual-pending.
// - Every section must claim a success status itself: a bare item
//   list, or a list whose section carries no status, is not
//   evidence the action happened in this session (a follows list
//   exported from elsewhere reads the same). An item without an
//   id does not count either, and duplicate ids count once. A
//   reported error vetoes its section even beside identified
//   items, as does a contradictory ok/success false, failed
//   true, or failure status anywhere inside the section (any
//   key casing, under a *Status/*State name as well as the
//   bare ones, and an error named by suffix -- chatError,
//   lastError -- as well as by prefix), a phase/health
//   failure, a claim field holding a failure status as its
//   value (ok: 'failed'), an HTTP-style status
//   code of 400 or more however written, a nonzero failed
//   count, an is-prefixed
//   failure flag, a negated claim (notEnabled, unverified,
//   loggedOut, a status of not-enabled or logged-out), a
//   fixture/mock kind or mode label, a second
//   alias for the same section in any
//   shape, a malformed (non-list) item list, conflicting ids
//   for one item or the signed-in user, or a follow whose only
//   target is the signed-in user themself, by id or by login.
//   The CLI also refuses duplicate JSON keys: a second "chat"
//   key would silently overwrite a failed first one. Claim
//   names and values compare after accent folding, invisible-
//   character stripping, and entity/percent/backslash escape
//   decoding, so a zero-width, fullwidth, accented, or encoded
//   spelling of error/failed/false vetoes like the plain one,
//   and a failure status split by separators (fai-led) too.
//   A homoglyph spelling (a Cyrillic lookalike inside token
//   or failed), a label split by separators (t-o-k-e-n), a
//   label glued to its value by punctuation (token/<value>),
//   an enabled, delivered, or fulfilled false beside a
//   success, and a nested result of
//   fail, exception, or false veto or scrub the same way, as
//   do a short reversed label (yek, nip), a compound with one
//   half reversed (nekotAccess, hasDeliaf), and a spaced
//   leet or reversed spelling (t 0 k 3 n, d e l i a f), a
//   leet spelling with 2 for z or | for l (auth0r12at10n,
//   f41|ed), the compound labels and claim and failure
//   words in full in either spelling (m4573rk3y,
//   yekretsam, twj, result: 'gnitiawa', nidengis: false),
//   and a ROT13 spelling whole, spaced, separator-joined, or as
//   one half of a compound (gbxra, g b x r a, accessGbxra,
//   chatSnvyrq, result: 'snvyrq'), an Atbash spelling
//   the same ways (glpvm, g l p v m, accessGlpvm,
//   chatUzrovw, result: 'uzrovw'), a Caesar shift by
//   any amount the same ways (uplfo, u p l f o,
//   accessUplfo, chatGbjmfe, result: 'gbjmfe'), and a
//   base64 or hex spelling the same ways (dG9rZW4,
//   d G 9 r Z W 4, accessdG9rZW4, 746f6b656e,
//   result: 'ZmFpbGVk'), and a presentation-letter
//   spelling (small caps, squared capitals, or regional
//   indicators) of a label or failure.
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
//   in the snapshot is scrubbed rather than echoed, as is one
//   that is a substring, a separator-free joining, or a
//   base64 spelling of that secret, one embedding the whole
//   secret between padding or separators, its reversal, or
//   its ROT13, Atbash, or Caesar-shifted spelling;
//   a credential shape (Bearer/Basic/oauth, a JWT, a
//   labelled or query value)
//   sitting in a neutral field is collected the same way
//   (a JSON-quoted label, a whole Authorization/Cookie line,
//   a credential path segment, a percent- or entity-encoded
//   separator, URL userinfo, a bare provider token, a PEM
//   body -- the shapes the desktop consoles redact), and an
//   id that is itself a bare credential shape (a
//   Twitch stream key, a provider token) never counts. A
//   wrapper whose event or
//   click log is present but empty, or whose clicks show no
//   enabled chat-send, redeem, and follow, vetoes the pass:
//   the console skeleton only claims those statuses from
//   bracketed enabled clicks, so the log beside a passing
//   skeleton must show them, and its event log must show
//   the brackets themselves (signed-out or pending before
//   signed-in, unpressed before pressed, a chat count that
//   rose, a redeemable count that fell), not only a clean
//   ending inherited from before the session.
// Exit code: 0 passed, 1 recorded but not passed, 2 bad input.

import { createReadStream } from 'node:fs'
import { pathToFileURL } from 'node:url'

const SECRET_KEY =
  /token|secret|passkey|keystore|hmac|password|passwd|pass[-_]?word|passphrase|passcode|pincode|authorization|cookie|device[-_]?code|user[-_]?code|verification[-_]?code|auth[-_]?code|api[-_.]?key|client[-_.]?(?:id|key)|seed[-_]?code|credential|session|bearer|private[-_.]?key|one[-_]?time[-_]?code|oauth|jwt|otp|totp|mfa|2fa|two[-_]?factor|csrf|xsrf|signature|signing|encryption[-_]?key|master[-_]?key|access[-_]?key|verifier|nonce|assertion|attestation|digest|proof|entropy|magic[-_]?link|signed[-_]?url|presigned|(?:reset|invite)[-_]?link|(?:confirmation|activation|login|security|recovery|backup|authentication)[-_]?code|(?:recovery|backup|seed)[-_]?phrase|(?:stream|ssh|decryption|auth|login|recovery|backup|channel|device|user)[-_]?key|(?:channel|stream|redeem|gift|promo|invite|join|access)[-_]?code|(?:recovery|backup|master)[-_]?seed|webhook|dsn|(^|[-_])(?:auth|pass|pwd|pin|salt)($|[-_])/i
// The short names a device-code snapshot actually uses (code,
// passcode, pinCode, authValue, key, mfa, seed) at a word edge
// or camel boundary, without matching author, monkey,
// keyboard, or errorCode. Case-sensitive on purpose: the
// camel boundary is the capital letter itself.
const SECRET_KEY_SHORT =
  /(^|[-_])(?:[Aa]uth|[Pp]ass|[Pp]wd|[Pp]in|[Ss]alt|[Cc]ode|[Kk]ey|[Mm]fa|[Ss]eed|[Mm]nemonic|[Pp]rivate|[Ee]ncryption|[Dd]ecryption|[Hh]ash)($|[-_]|(?=[A-Z]))|(^|[-_])(?:AUTH|PASS|PWD|PIN|SALT|CODE|KEY|MFA|SEED|HASH|ENCRYPTION|DECRYPTION)($|[-_])/
// A camel or separated *Key, *Pin, *Salt, or *Seed tail is
// that credential (streamKey, userPin, recoverySeed), without
// matching monkey, keyboard, spin, or seedling; a public key
// is the one *Key that is not a secret. Zero-width and
// fullwidth spellings normalize to the name they pose as.
const SECRET_KEY_TAIL =
  /(?:[a-z]Key|[-_][Kk]ey|[-_]KEY|[a-z]Pin|[-_][Pp]in|[-_]PIN|[a-z]Salt|[-_][Ss]alt|[-_]SALT|[a-z]Seed|[-_][Ss]eed|[-_]SEED|[a-z]Hash|[-_][Hh]ash|[-_]HASH)$/
// Format characters (zero-width, bidi marks and isolates,
// soft hyphen), variation selectors, the combining grapheme
// joiner, and the Mongolian vowel separator carry no claim:
// any of them can split a label or a failure spelling past
// the patterns below, so all of them go, not a short list.
const INVISIBLE = /[\p{Cf}\u034f\u180e\u115f\u1160\u2800\u3164\ufe00-\ufe0f\u{e0100}-\u{e01ef}]/gu
// An encoded spelling names the same label or claim as its
// plain form: &#116;oken, %74oken, and tok\u0065n are the
// token label, &#102;ailed is the failure. Decode numeric
// entities, the separator entities, percent-encoded ASCII,
// and backslash escapes, a few rounds deep so a double
// encoding (%2574oken) unfolds too.
const decodeEscapes = (value) => {
  let out = value
  for (let round = 0; round < 8; round++) {
    const next = out
      .replace(/&#(?:x([0-9a-f]+)|(\d+));?/gi, (match, hex, dec) => {
        const code = parseInt(hex ?? dec, hex ? 16 : 10)
        return code <= 0x10ffff && !(code >= 0xd800 && code <= 0xdfff)
          ? String.fromCodePoint(code) : match
      })
      .replace(/&(?:equals|colon|tab|newline|sol|bsol|period|comma|semi|quest|num|percnt|commat|hyphen|lowbar|plus|ast|vert|excl|dollar|lpar|rpar|lsqb|rsqb|lcub|rcub|grave|apos|quot|amp|lt|gt|nbsp|shy|zwnj|zwj|lrm|rlm);?/gi, (match) =>
        ({ equals: '=', colon: ':', tab: '\t', newline: '\n', sol: '/', bsol: '\\', period: '.', comma: ',', semi: ';', quest: '?', num: '#', percnt: '%', commat: '@', hyphen: '-', lowbar: '_', plus: '+', ast: '*', vert: '|', excl: '!', dollar: '$', lpar: '(', rpar: ')', lsqb: '[', rsqb: ']', lcub: '{', rcub: '}', grave: '`', apos: "'", quot: '"', amp: '&', lt: '<', gt: '>', nbsp: ' ', shy: '', zwnj: '', zwj: '', lrm: '', rlm: '' })[
          match.replace(/[&;]/g, '').toLowerCase()])
      .replace(/(?:%[0-9a-f]{2})+/gi, (match) => {
        // A percent-encoded UTF-8 spelling (%EF%BD%94oken,
        // %D1%82oken) is the label it decodes to; a run that
        // is not valid UTF-8, or decodes to controls, is left
        // for the ASCII step below.
        try {
          const decoded = decodeURIComponent(match)
          return /[\x00-\x08\x0b\x0c\x0e-\x1f\x7f]/.test(decoded)
            ? match : decoded
        } catch { return match }
      })
      .replace(/%([0-9a-f]{2})/gi, (match, hex) => {
        const code = parseInt(hex, 16)
        return code >= 0x20 && code < 0x7f
          ? String.fromCharCode(code) : match
      })
      .replace(/\\u\{([0-9a-f]+)\}|\\U([0-9a-f]{8})|\\u([0-9a-f]{4})|\\x([0-9a-f]{2})|\\([0-7]{3})/gi,
        (match, braced, capital, plain, hex, octal) => {
          const code = parseInt(
            braced ?? capital ?? plain ?? hex ?? octal,
            octal ? 8 : 16)
          return code <= 0x10ffff &&
            !(code >= 0xd800 && code <= 0xdfff)
            ? String.fromCodePoint(code) : match
        })
    if (next === out) break
    out = next
  }
  return out
}
// A Cyrillic or Greek lookalike inside a label or claim
// (t\u043eken, f\u0430iled) names the same word as its Latin
// spelling; NFKD does not fold these, so fold them here.
const LOOKALIKES = { 'а': 'a', 'е': 'e', 'о': 'o', 'р': 'p', 'с': 'c', 'у': 'y', 'х': 'x', 'і': 'i', 'ј': 'j', 'ѕ': 's', 'һ': 'h', 'к': 'k', 'м': 'm', 'н': 'h', 'т': 't', 'в': 'b', 'А': 'A', 'В': 'B', 'Е': 'E', 'К': 'K', 'М': 'M', 'Н': 'H', 'О': 'O', 'Р': 'P', 'С': 'C', 'Т': 'T', 'Х': 'X', 'І': 'I', 'Ј': 'J', 'Ѕ': 'S', 'Һ': 'H', 'α': 'a', 'ε': 'e', 'ο': 'o', 'ρ': 'p', 'τ': 't', 'υ': 'u', 'χ': 'x', 'ι': 'i', 'κ': 'k', 'ν': 'v', 'μ': 'u', 'ω': 'w', 'ϲ': 'c', 'Α': 'A', 'Β': 'B', 'Ε': 'E', 'Η': 'H', 'Ι': 'I', 'Κ': 'K', 'Μ': 'M', 'Ν': 'N', 'Ο': 'O', 'Ρ': 'P', 'Τ': 'T', 'Χ': 'X', 'Ζ': 'Z', 'օ': 'o' }
// Presentation letters NFKD does not fold: small caps,
// squared, negative squared/circled capitals, and
// regional indicators read as the Latin letter they
// pose as, so a presentation-letter spelling
// of token or failed names the same label or failure.
const SMALL_CAPS = new Map(
  [0x1d00, 0x299, 0x1d04, 0x1d05, 0x1d07, 0xa730, 0x262,
    0x29c, 0x26a, 0x1d0a, 0x1d0b, 0x29f, 0x1d0d, 0x274, 0x1d0f,
    0x1d18, 0x280, 0xa731, 0x1d1b, 0x1d1c, 0x1d20, 0x1d21, 0x28f,
    0x1d22].map((point, index) =>
    [String.fromCodePoint(point),
      'abcdefghijklmnoprstuvwyz'[index]]))
const foldPresentation = (value) => value
  .replace(
    /[\u{1f130}-\u{1f149}\u{1f150}-\u{1f169}\u{1f170}-\u{1f189}\u{1f1e6}-\u{1f1ff}]/gu,
    (ch) => {
      const point = ch.codePointAt(0)
      const start = point >= 0x1f1e6 ? 0x1f1e6
        : point >= 0x1f170 ? 0x1f170
        : point >= 0x1f150 ? 0x1f150 : 0x1f130
      return 'ABCDEFGHIJKLMNOPQRSTUVWXYZ'[point - start]
    })
  .replace(/[^\x00-\x7f]/gu,
    (ch) => SMALL_CAPS.get(ch) ?? ch)
const foldLookalikes = (value) => foldPresentation(
  value.replace(/[аеорсухіјѕһкмнтвАВЕКМНОРСТХІЈЅҺαεορτυχικνμωϲΑΒΕΗΙΚΜΝΟΡΤΧΖօ]/g, (ch) => LOOKALIKES[ch]))
const LABEL_WORDS = new Set(('token secret password passphrase passcode passwd ' +
  'apikey clientid clientsecret streamkey privatekey secretkey accesstoken ' +
  'refreshtoken authtoken idtoken devicecode verificationcode recoveryphrase ' +
  'seedphrase code key auth pass pin salt seed mnemonic webhook dsn hash hmac ' +
  'passkey cookie session credential nonce bearer jwt oauth csrf xsrf ' +
  'signature otp totp mfa authorization twofactor entropy encryption ' +
  'decryption').split(' '))
// A label split by separators (t-o-k-e-n, tok.en, t o k e n)
// names the same credential as its joined form; collapse only
// separator-joined words that join to a known label, so
// sign-in and channel-points keep their spelling.
const collapseLabels = (value) => value
  .replace(/\b[a-z0-9]+(?:[-_.+][a-z0-9]+)+\b/gi, (match) => {
    const segments = match.toLowerCase().split(/[-_.+]/)
    const joined = segments.join('')
    if (LABEL_WORDS.has(joined)) return joined
    // A segment that is already the label (token-planted,
    // secret.example) is label and value, not a split label:
    // leave it for the separator patterns, which redact the
    // value instead of joining it onto the label.
    if (segments.some((segment) => LABEL_WORDS.has(segment))) {
      return match
    }
    const prefix = ['token', 'secret', 'password', 'passphrase',
      'apikey', 'streamkey', 'privatekey', 'clientsecret',
      'clientid'].find((label) => joined.startsWith(label) &&
        joined.length > label.length)
    if (prefix) {
      const rest = joined.slice(prefix.length)
      // tok-en-value joins to a label field; tok-en-planted
      // joins to a label and its value, written back with the
      // separator the value patterns redact on.
      return /^(?:value|field|key|id|code|name|data|text|string|hash|digest|material|bytes|content|info|detail|entry|item|record)$/.test(rest)
        ? joined : `${prefix}=${rest}`
    }
    return /(?:token|secret|password|passphrase|apikey|streamkey|privatekey|clientsecret)$/.test(joined) &&
      /^[a-z]{1,12}(?:token|secret|password|passphrase|apikey|streamkey|privatekey|clientsecret)$/.test(joined)
      ? joined : match
  })
  .replace(/\b(?:[a-z]\s){2,}[a-z]\b/gi, (match) => {
    const joined = match.replace(/\s/g, '').toLowerCase()
    return LABEL_WORDS.has(joined) ? joined : match
  })
// Accents fold to their base letters (NFKD, then combining
// marks go, then NFC recomposes what is left, Hangul
// included): a combining or precomposed spelling of a label
// or failure (tóken, f\u0301ailed) compares as the plain one.
// A leetspeak, reversed, ROT13, or Atbash spelling names
// the same label or failure as its plain form: t0k3n,
// p@ssw0rd, nekot, gbxra, and glpvm are the token and
// password labels, f41led, deliaf, snvyrq, and uzrovw
// the failure. Fold a word only
// when the folded form is a known label, claim, or failure
// word (or carries one inside a
// compound), so ordinary numbers and titles (2024, h264,
// error404, Top 10) keep their spelling.
const LEET_WORDS = new Set(('token secret password passphrase passcode passwd ' +
  'apikey clientid clientsecret streamkey privatekey secretkey accesstoken ' +
  'refreshtoken authtoken idtoken devicecode verificationcode recoveryphrase ' +
  'seedphrase code key auth pass pin salt seed mnemonic webhook dsn hash hmac ' +
  'passkey cookie session credential credentials nonce bearer oauth csrf xsrf ' +
  'signature otp totp mfa authorization twofactor entropy encryption decryption ' +
  'access refresh client stream private recovery verification device channel ' +
  'login signing error errors errored fail failed failure failures exception fault ' +
  'denied rejected cancelled canceled expired timeout unauthorized forbidden ' +
  'pending blocked revoked invalid declined aborted skipped partial incomplete ' +
  'unconfirmed unsuccessful banned suspended deleted disabled inactive ' +
  'unavailable gone offline disconnected unknown fixture mock simulated dryrun ' +
  'replay truncated loading notfound false true success successful succeeded ' +
  'passed complete completed valid verified confirmed available status state ' +
  'result outcome verdict ok manualpending signedout notsignedin timedout ' +
  'ratelimited internalerror serviceunavailable toomanyrequests notok errorcode ' +
  'errorcount hasfailed isfailed haserror iserror issuccess isfixture ismock ' +
  'isreplay evidencetier httpstatus statuscode notenabled notready ' +
  'notconnected notverified unverified loggedout notloggedin ' +
  'notauthenticated unauthenticated notallowed notapproved unapproved ' +
  'notdone notcompleted notvisible invisible disallowed notonline ' +
  'notactive notvalid ' +
  // The compound labels and the claim and failure words in
  // full: m4573rk3y, yekretsam, twj, and dwp are the
  // masterkey, jwt, and pwd labels their plain spellings
  // already scrub as, and gnitiawa, nidengis, and 3n4813d
  // veto like awaiting, signedin, and enabled.
  'keystore pincode usercode authcode onetimecode jwt masterkey ' +
  'verifier assertion attestation digest proof magiclink signedurl ' +
  'presigned resetlink invitelink confirmationcode activationcode ' +
  'securitycode backupcode authenticationcode backupphrase sshkey ' +
  'authkey backupkey userkey redeemcode giftcode promocode ' +
  'invitecode joincode backupseed masterseed pwd done signedin ' +
  'issignedin loggedin authenticated authorized sent redeemed ' +
  'following isfollowing followed hasfollowed enabled active ready ' +
  'connected online visible clickable allowed granted accepted ' +
  'approved present exists found reachable working operational ' +
  'healthy awaiting queued processing inprogress started attempted ' +
  'notsent unsent unfollowed alreadysignedin codepending notwired ' +
  'notredeemed notfollowed sendnotconfirmed notattempted ' +
  'alreadyfollowing notfollowing liveincomplete notsuccess ' +
  'nonsuccess notclickable notgranted notaccepted notpresent ' +
  'notreachable notworking notoperational nothealthy notauthorized ' +
  'notcomplete notsuccessful failing fails crashed crash broken ' +
  'notavailable undelivered notdelivered unreachable halted stopped ' +
  'delivered fulfilled unfulfilled notfulfilled ' +
  'interrupted missing empty none notconfirmed issimulated ' +
  'problem fetch seedcode clientkey').split(' '))
const LEET_COMPOUND = new RegExp([...LEET_WORDS]
  .filter((word) => word.length >= 5).join('|'))
// 2 for z and | for i or l are leet spellings too:
// auth0r12at10n and f41|ed name authorization and failed.
const LEET = { 0: 'o', 1: 'il', 2: 'z', 3: 'e', 4: 'a', 5: 's', 6: 'g',
  7: 't', 8: 'b', 9: 'g', '@': 'a', $: 's', '!': 'i', '+': 't',
  '€': 'e', '|': 'il' }
const rot13 = (word) => word.replace(/[a-z]/g, (ch) =>
  String.fromCharCode((ch.charCodeAt(0) - 84) % 26 + 97))
const atbash = (word) => word.replace(/[a-z]/g, (ch) =>
  String.fromCharCode(219 - ch.charCodeAt(0)))
const caesar = (word, shift) => word.replace(/[a-z]/g, (ch) =>
  String.fromCharCode((ch.charCodeAt(0) - 97 + shift) % 26 + 97))
// A Caesar shift by any amount (uplfo, gbjmfe) names the
// same label or failure as its plain form, ROT13 being
// only the shift by thirteen. A shift keeps the gaps
// between successive letters, so one signature lookup
// finds the known word a spelling shifts to, instead of
// trying every shift; no two known words share a
// signature, and an ordinary word (author, video) shifts
// to none of them.
const caesarSignature = (word) => word.length + ':' +
  [...word].slice(1).map((ch, i) =>
    (ch.charCodeAt(0) - word.charCodeAt(i) + 26) % 26).join(',')
const CAESAR = new Map()
for (const word of LEET_WORDS) {
  if (word.length >= 3 && !CAESAR.has(caesarSignature(word))) {
    CAESAR.set(caesarSignature(word), word)
  }
}
const caesarWord = (word) =>
  /^[a-z]{3,}$/.test(word) && !LEET_WORDS.has(word)
    ? CAESAR.get(caesarSignature(word)) ?? null
    : null
// A base64 or hex spelling (dG9rZW4, ZmFpbGVk, 746f6b656e)
// names the same label or failure as its plain form, the
// way the secret value itself already scrubbed in those
// spellings. Exact decodings of known words only, so an
// ordinary identifier or hex colour keeps its spelling;
// base64 is case-sensitive, so its lookup keeps the case
// as written while hex compares lowercased.
const ENCODED = new Map()
for (const word of LEET_WORDS) {
  ENCODED.set(
    Buffer.from(word).toString('base64').replace(/=+$/, ''), word)
  ENCODED.set(Buffer.from(word).toString('hex'), word)
}
const encodedWord = (original, lower) =>
  ENCODED.get(original) ?? ENCODED.get(lower) ?? null
const leetForms = (word) => {
  let forms = ['']
  for (const ch of word) {
    const options = LEET[ch] ?? ch
    forms = forms.flatMap((form) => [...options].map((o) => form + o))
    if (forms.length > 64) return []
  }
  return forms
}
const foldWord = (lower, exactOnly, original = lower) => {
  if (LEET_WORDS.has(lower)) return null
  // Before the length cap: a long compound label in hex
  // (authenticationcode) runs past it and still decodes.
  const encoded = encodedWord(original, lower)
  if (encoded) return encoded
  if (lower.length < 2 || lower.length > 32) return null
  const candidates = []
  if (/[0123456789@$!+€|]/.test(lower)) {
    candidates.push(...leetForms(lower))
  }
  // A short reversed word (yek, nip, liaf) is the label or
  // failure it spells backwards; two letters (ko for ok)
  // stay unfolded, too close to ordinary codes.
  if (lower.length >= 3) {
    const reversed = [...lower].reverse().join('')
    candidates.push(reversed, ...leetForms(reversed))
    // ROT13 (gbxra, snvyrq) likewise; three letters minimum
    // for the same reason ko stays unfolded (bx is not ok).
    // Atbash (glpvm, uzrovw, pvb for key) the same way, and
    // a Caesar shift by any other amount (uplfo, gbjmfe).
    candidates.push(rot13(lower), atbash(lower))
    const shifted = caesarWord(lower)
    if (shifted) candidates.push(shifted)
  }
  // The whole word first: drowssap is password backwards,
  // not a compound ending in a reversed pass.
  const exact = candidates.find((candidate) =>
    LEET_WORDS.has(candidate))
  if (exact) return exact
  // A compound with one half reversed, ROT13, Atbash,
  // Caesar-shifted, or base64/hex-encoded (nekotAccess,
  // accessNekot, hasDeliaf, yekValue, accessGbxra,
  // xrlValue, accessGlpvm, pvbValue, accessUplfo,
  // uplfoValue, accessdG9rZW4, 746f6b656eValue) names the same
  // label or claim as its plain compound. A Caesar half
  // needs four letters: a three-letter half shifts to a
  // short label by chance too often (the exc of
  // exceptionMessage shifts to pin, which would fold the
  // exception claim away), while a whole three-letter
  // spelling (lfz) still folds.
  // Fold only when the transformed half is exactly a known
  // word, so author,
  // seedling, and nipple keep their spelling; a short label
  // keeps its camel boundary (yekValue folds to keyValue,
  // not keyvalue) only before a field word.
  if (!exactOnly && lower.length >= 6) {
    for (let i = 2; i <= lower.length - 2; i++) {
      const sides = [
        [[...lower.slice(0, i)].reverse().join(''),
          lower.slice(i), true],
        [[...lower.slice(i)].reverse().join(''),
          lower.slice(0, i), false],
        [rot13(lower.slice(0, i)), lower.slice(i), true],
        [rot13(lower.slice(i)), lower.slice(0, i), false],
        [atbash(lower.slice(0, i)), lower.slice(i), true],
        [atbash(lower.slice(i)), lower.slice(0, i), false],
        [i >= 4 ? caesarWord(lower.slice(0, i)) ?? '' : '',
          lower.slice(i), true],
        [lower.length - i >= 4
          ? caesarWord(lower.slice(i)) ?? '' : '',
          lower.slice(0, i), false],
        [original.length === lower.length
          ? encodedWord(original.slice(0, i), lower.slice(0, i)) ?? ''
          : '',
          lower.slice(i), true],
        [original.length === lower.length
          ? encodedWord(original.slice(i), lower.slice(i)) ?? ''
          : '',
          lower.slice(0, i), false]
      ]
      for (const [knownSide, rest, knownFirst] of sides) {
        if (knownSide.length < 3) continue
        const known = leetForms(knownSide)
          .find((form) => LEET_WORDS.has(form))
        // A two-letter rest beside a short known word is a
        // spurious split (de|liaf inside deliaf), not a
        // compound; deliafAt keeps its long known word.
        if (!known || (rest.length < 3 && known.length < 5)) {
          continue
        }
        const boundary = known.length >= 5 ||
          /^(?:value|code|field|phrase|word|name|data|text|string|material|bytes|content|info|detail|entry|item|record|hash|digest|id|key)$/
            .test(rest)
        const capital = (word) =>
          word[0].toUpperCase() + word.slice(1)
        const candidate = knownFirst
          ? known + (boundary ? capital(rest) : rest)
          : rest + (boundary ? capital(known) : known)
        if (candidate === lower) continue
        return leetForms(candidate).find((form) =>
          LEET_WORDS.has(form) || LEET_COMPOUND.test(form)) ??
          candidate
      }
    }
  }
  if (!exactOnly && LEET_COMPOUND.test(lower)) return null
  return candidates.find((candidate) =>
    !exactOnly && LEET_COMPOUND.test(candidate)) ?? null
}
const foldLeetReversed = (value) => value
  // A spaced spelling (t 0 k 3 n, d e l i a f) joins to
  // the label or failure it poses as, like the plain spaced
  // spelling collapseLabels already joins; a spaced run
  // joining to no known word (a b c, Top 10) stays as written.
  .replace(/\b[A-Za-z0-9@$!+€|](?:\s[A-Za-z0-9@$!+€|]){2,}\b/g,
    (match) => {
      const spaced = match.replace(/\s/g, '')
      const joined = spaced.toLowerCase()
      return LEET_WORDS.has(joined)
        ? joined
        : foldWord(joined, false, spaced) ?? match
    })
  // A separator-joined spelling (4pi-k3y, yek_ipa,
  // nekot-ssecca) joins to the label it poses as; exact
  // joined forms only, so sign-in and channel-points keep
  // their spelling.
  .replace(/\b[A-Za-z0-9@$!+€|]+(?:[-_.][A-Za-z0-9@$!+€|]+)+\b/g,
    (joined) => foldWord(
      joined.toLowerCase().replace(/[-_.]/g, ''), true,
      joined.replace(/[-_.]/g, '')) ?? joined)
  .replace(/[!+]?[A-Za-z0-9@$€|]+(?:[!+][A-Za-z0-9@$€|]+)*/g,
    (token) => foldWord(token.toLowerCase(), false, token) ?? token)
const stripInvisible = (value) => foldLeetReversed(
  foldLookalikes(decodeEscapes(
  value.normalize('NFKD').replace(INVISIBLE, '')
    .replace(/\p{Mn}/gu, ''))
  .normalize('NFKD').replace(INVISIBLE, '')
  .replace(/\p{Mn}/gu, '')).normalize('NFC'))
// Claim names compare normalized everywhere: casing,
// separators, dots, spaces, zero-width characters, and
// fullwidth spellings name the same claim (Chat, chat_send,
// a zero-width ch-at, a fullwidth error), never a silently
// ignored one.
const normalizeName = (name) =>
  stripInvisible(name).toLowerCase().replace(/[^a-z0-9]/g, '')
// Separators inside a claim value are spelling, not meaning:
// f a l s e, dry_run, and manual pending claim the same as
// false, dryrun, and manualpending.
const normClaim = (value) => typeof value === 'string'
  ? stripInvisible(value).trim().toLowerCase().replace(/[^a-z0-9]/g, '')
  : value
const isSecretKey = (key) => {
  // A dotted or spaced spelling (api.key, client id) names
  // the same field as its hyphenated one.
  const name = stripInvisible(key).replace(/[\s.]+/g, '-')
  // A separator-split spelling (t-o-k-e-n) joins to the same
  // field name; test the joined form beside the written one.
  const joined = foldLeetReversed(name.replace(/[-_]/g, ''))
  if (/^public[-_]?key$/i.test(name) ||
      /^publickey$/i.test(joined)) return false
  return SECRET_KEY.test(name) || SECRET_KEY_SHORT.test(name) ||
    SECRET_KEY_TAIL.test(name) || SECRET_KEY.test(joined) ||
    SECRET_KEY_SHORT.test(joined) || SECRET_KEY_TAIL.test(joined)
}
// The scan stores case-folded secret values; an id or login
// matches in any case it is written in.
const secretMatch = (secrets, value) => {
  const lower = value.toLowerCase()
  if (secrets.values.has(value) || secrets.values.has(lower)) {
    return true
  }
  // A head, tail, or middle slice of a secret, long enough
  // to be that secret and not a coincidence, is still it.
  if (value.length >= 8 &&
      secrets.longs.some((secret) => secret.includes(lower))) {
    return true
  }
  // The converse embedding leaks the same way: an id or
  // login carrying the whole secret (or one split fragment,
  // word, joined, encoded, or reversed spelling of it)
  // between padding or separators is that secret echoed.
  // Substring lookup against the collected set keeps this
  // bounded by the id length, not the snapshot size.
  if (!secrets.lengths) {
    secrets.lengths = [...new Set([...secrets.values]
      .map((entry) => entry.length)
      .filter((length) => length >= 4 && length <= 64))]
  }
  for (const form of [value, lower, lower.replace(/[^a-z0-9]/g, '')]) {
    for (const length of secrets.lengths) {
      for (let i = 0; i + length <= form.length; i++) {
        if (secrets.values.has(form.slice(i, i + length))) return true
      }
    }
  }
  return false
}
const ID_PATTERN = /^[\w-]{1,64}$/
const LOGIN_PATTERN = /^[A-Za-z0-9_]{1,25}$/
const MAX_ITEMS = 1000
const MAX_INPUT_BYTES = 2 * 1024 * 1024

const isObject = (value) =>
  value !== null && typeof value === 'object' && !Array.isArray(value)

// Ids are the only free-form strings the report carries, so they
// must look like ids; anything else (a pasted token, say) is not
// an identity and does not count.
const CREDENTIAL_ID =
  /^(?:live_\d+_[A-Za-z0-9_-]{8,}|gh[pousr]_[A-Za-z0-9]{20,}|github_pat_[A-Za-z0-9_]{20,}|AKIA[0-9A-Z]{16}|AIza[A-Za-z0-9_-]{35}|xox[baprs]-[A-Za-z0-9-]{10,}|sk_(?:live|test)_[A-Za-z0-9]{16,}|sk-[A-Za-z0-9_-]{20,})$/
const validId = (value) =>
  (typeof value === 'string' && ID_PATTERN.test(value) &&
    !CREDENTIAL_ID.test(value) &&
    !/^(0+|false|null|undefined|none|error)$/i.test(value)) ||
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
  // Seen is tracked per taint: an object first met in the clear
  // and later under a secret key still has its leaves collected.
  const seenClean = new WeakSet()
  const seenTainted = new WeakSet()
  const stack = [[value, false]]
  const values = new Set()
  const longs = []
  let count = 0
  let budget = 100_000
  let complete = true
  const collect = (entry) => {
    // A secret split into a list of fragments is still that
    // secret joined: the concatenation posing as an id is
    // scrubbed, not only each fragment alone.
    if (Array.isArray(entry) &&
        entry.every(part => typeof part === 'string' ||
          typeof part === 'number')) {
      collect(entry.join(''))
      return
    }
    // Trimmed and case-folded too: a secret recorded with
    // padding or in another case is still that secret when
    // it poses as an id or login, however long the padding
    // makes the recorded value.
    if (typeof entry === 'string') {
      const trimmed = entry.trim()
      if (trimmed.length <= 64) {
        if (entry.length <= 64) values.add(entry)
        values.add(trimmed.toLowerCase())
      } else {
        // A longer secret truncated to an id (64) or login
        // (25) length is still that secret's head.
        values.add(trimmed.slice(0, 64).toLowerCase())
        values.add(trimmed.slice(0, 25).toLowerCase())
      }
      // A passphrase's words are the secret too: one word of
      // it posing as an id or login is scrubbed, not echoed
      // as the whole phrase's harmless-looking fragment.
      // Hyphen and underscore separate fragments the same
      // way spaces do: one segment of a joined token is
      // still that token's fragment.
      for (const word of trimmed.slice(0, 10_000)
        .split(/[^A-Za-z0-9]+/)) {
        if (word.length >= 4 && word.length <= 64) {
          values.add(word.toLowerCase())
        }
      }
      // The words joined without their separators pose as
      // one id just as the spaced phrase poses as a login.
      const joined = trimmed.replace(/[^A-Za-z0-9]/g, '')
      if (joined.length >= 4) {
        values.add(joined.slice(0, 64).toLowerCase())
      }
      // A reversed secret posing as an id is still that
      // secret, readable backwards in the evidence.
      if (trimmed.length >= 4 && trimmed.length <= 64) {
        values.add([...trimmed].reverse().join('').toLowerCase())
      }
      if (joined.length >= 4) {
        values.add([...joined].reverse().join('')
          .slice(0, 64).toLowerCase())
      }
      // A ROT13, Atbash, or Caesar-shifted secret posing
      // as an id is still that secret, readable with the
      // alphabet shifted or flipped.
      if (trimmed.length >= 4 && trimmed.length <= 64) {
        values.add(rot13(trimmed.toLowerCase()))
        values.add(atbash(trimmed.toLowerCase()))
        for (let shift = 1; shift < 26; shift++) {
          values.add(caesar(trimmed.toLowerCase(), shift))
        }
      }
      if (joined.length >= 4) {
        values.add(rot13(joined.toLowerCase()).slice(0, 64))
        values.add(atbash(joined.toLowerCase()).slice(0, 64))
        for (let shift = 1; shift < 26; shift++) {
          values.add(caesar(joined.toLowerCase(), shift).slice(0, 64))
        }
      }
      if (trimmed.length >= 8) {
        longs.push(trimmed.slice(0, 10_000).toLowerCase())
      }
      // Base64 is an id-shaped spelling too, in either
      // direction, padding or not.
      if (trimmed.length <= 48) {
        const encoded = Buffer.from(trimmed).toString('base64')
        values.add(encoded)
        values.add(encoded.replace(/=+$/, ''))
        values.add(Buffer.from(trimmed).toString('base64url'))
      }
      if (/^[A-Za-z0-9_-]{8,64}={0,2}$/.test(trimmed)) {
        const decoded = Buffer.from(trimmed, 'base64url')
          .toString('utf8')
        if (/^[\x21-\x7e]+$/.test(decoded)) {
          values.add(decoded.toLowerCase())
        }
      }
      // Hex is an id-shaped spelling of the same secret, in
      // either direction: the secret hex-encoded posing as
      // an id, or a hex-recorded secret whose plain form
      // poses as one.
      if (trimmed.length <= 32) {
        values.add(Buffer.from(trimmed).toString('hex'))
      }
      if (/^(?:[0-9a-f]{2}){2,32}$/i.test(trimmed)) {
        const decoded = Buffer.from(trimmed, 'hex').toString('utf8')
        if (/^[\x21-\x7e]+$/.test(decoded)) {
          values.add(decoded.toLowerCase())
        }
      }
    } else if (typeof entry === 'number' ||
        typeof entry === 'boolean') {
      values.add(String(entry))
      values.add(String(entry).toLowerCase())
    }
  }
  while (stack.length > 0 && complete) {
    const [current, tainted] = stack.pop()
    if (!current || typeof current !== 'object') continue
    const seen = tainted ? seenTainted : seenClean
    if (seen.has(current)) continue
    seen.add(current)
    for (const [key, entry] of Object.entries(current)) {
      if (budget-- <= 0) {
        complete = false
        break
      }
      const secret = isSecretKey(key) &&
        entry != null && entry !== ''
      if (secret) {
        count++
        collect(entry)
      } else if (!tainted && typeof entry === 'string') {
        // A credential shape in a neutral field (a note
        // quoting a Bearer header, a homepage URL carrying
        // ?token=, a camel compound label such as
        // tokenValue= or nekotAccess= folded to it) is still
        // that credential: collect the value so it cannot
        // ride out as a whitelisted id. A metadata tail
        // (tokenCount=, passwordLength=) names no value.
        const shapes = foldLeetReversed(collapseLabels(
          stripInvisible(entry.slice(0, 10_000)))).matchAll(
          /\b(?:Bearer|Basic)(?:\s*[:\-/._|]\s*|\s+)([A-Za-z0-9._~+/=-]+)|oauth(?:[:\-/._|]|\s+)([A-Za-z0-9._~+/=-]+)|\b(eyJ[A-Za-z0-9_-]+\.[A-Za-z0-9_-]+(?:\.[A-Za-z0-9_-]+)?)|\b(?:gh[pousr]_[A-Za-z0-9]{20,}|github_pat_[A-Za-z0-9_]{20,}|AKIA[0-9A-Z]{16}|AIza[A-Za-z0-9_-]{35}|xox[baprs]-[A-Za-z0-9-]{10,}|sk_(?:live|test)_[A-Za-z0-9]{16,}|sk-[A-Za-z0-9_-]{20,}|live_\d+_[A-Za-z0-9_-]{8,})|-----BEGIN[^-]*-----([\s\S]*?)(?:-----END[^-]*-----|$)|[A-Za-z][A-Za-z0-9+.-]*:\/\/[^/\s":@]+:([^\s"@]+)@|\/(?:reset|invite|magic[-_]?link|verify|verification|confirm|confirmation|recovery|token|secret|webhook|auth|session|signed|presigned)\/([^\s/"'?&#]+)|[?&](?:code|otp|sig|signature|auth|key|token|access_token|refresh_token|api_key|client_secret|client_id|password|session|secret|hmac|salt|passkey|seed|mnemonic|webhook|dsn|hash|pin|csrf|xsrf|nonce|jwt|bearer|oauth|credential|two_factor|2fa|entropy|encryption|decryption)=([^&\s"]+)|\b(?:authorization|set[-_]?cookie|cookie)["']?\s*[:=]\s*"?([^\n\r]+)|\b(?:token|secret|api[-_ ]?key|client[-_ ]?id|password|session|auth|code|key|hash|hmac|salt|passkey|seed|mnemonic|webhook|dsn|pin|otp|csrf|nonce|jwt|bearer|oauth|credential|entropy)(?:%3d|%3a|&#61;?|&#x3d;?|&#58;?|&#x3a;?|&equals;?|&colon;?)([^\s&%"']+)|["']?\b(?:access[-_]?token|refresh[-_]?token|token|secret|api[-_.]?key|client[-_.]?secret|client[-_.]?id|password|passwd|passphrase|session[-_]?id|sessionid|device[-_]?code|verification[-_]?code|stream[-_.]?key|private[-_.]?key|secret[-_.]?key|nonce|csrf|xsrf|signature|credential|bearer|jwt|oauth|otp|totp|pin|code|key|auth|pass|seed|mnemonic|webhook|dsn|hash|hmac|passkey|salt|two[-_]?factor|2fa|entropy|encryption|decryption|keystore|pin[-_]?code|user[-_]?code|auth[-_]?code|one[-_]?time[-_]?code|master[-_]?key|verifier|assertion|attestation|digest|proof|magic[-_]?link|signed[-_]?url|presigned|reset[-_]?link|invite[-_]?link|confirmation[-_]?code|activation[-_]?code|security[-_]?code|backup[-_]?code|authentication[-_]?code|backup[-_]?phrase|seed[-_]?phrase|seed[-_]?code|client[-_]?key|encryption[-_]?key|decryption[-_]?key|access[-_]?key|login[-_]?key|recovery[-_]?key|channel[-_]?key|device[-_]?key|ssh[-_]?key|auth[-_]?key|backup[-_]?key|user[-_]?key|channel[-_]?code|stream[-_]?code|access[-_]?code|redeem[-_]?code|gift[-_]?code|promo[-_]?code|invite[-_]?code|join[-_]?code|recovery[-_]?seed|backup[-_]?seed|master[-_]?seed|pwd)["']?(?:\s+(?:->|=>)\s+|\s*[:=\-/._|#@+(\[{<>\u2236\u02d0\ua789]+\s*|[,;](?!\s))["']?([^\s"',}]+)|\b(?:token|secret|password|passphrase|streamkey|privatekey|apikey|clientsecret|clientid)(?:Value|Access|Client|Field|Data|Text|String|Material|Bytes|Content|Info|Detail|Entry|Item|Record|Hash|Digest|Key|Id|Code|Name)\s*[:=]\s*["']?([^\s"',}]+)|["']?\b(?:token|secret|password|passphrase|api[-_.]?key|stream[-_.]?key|private[-_.]?key|hmac|passkey|salt|code|key|auth|seed|mnemonic)["']?\s+["']?([^\s"',}]{12,}|[^\s"',}]*[0-9_-][^\s"',}]*)/gi)
        let shaped = false
        for (const match of shapes) {
          shaped = true
          collect(match.slice(1).find(Boolean) ?? match[0])
        }
        if (shaped) count++
      }
      // A secret held as a list or object ({value: ...}) taints
      // its leaves: they are secret values under neutral keys.
      if (tainted) collect(entry)
      if (entry && typeof entry === 'object') {
        stack.push([entry, tainted || secret])
      }
    }
  }
  return { count, values, longs, complete }
}

// A contradictory failure field anywhere inside a section --
// nested in an item's result object, a second item list, the
// signed-in user -- vetoes the section, not only one sitting on
// the section or an item itself. Same entry budget as the
// secret scan; past it the section fails closed unscanned.
const FAILURE_STATUSES = new Set([
  'failed', 'failure', 'error', 'denied', 'rejected', 'cancelled',
  'canceled', 'expired', 'timeout', 'timed-out', 'unauthorized',
  'forbidden', 'not-found', 'pending', 'blocked', 'revoked',
  'invalid', 'declined', 'aborted', 'skipped', 'partial',
  'incomplete', 'unconfirmed', 'not-confirmed', 'unsuccessful',
  'errored', 'not-ok', 'banned', 'suspended', 'deleted',
  'disabled', 'awaiting', 'queued', 'processing', 'in-progress',
  'started', 'attempted',
  'unknown', 'disconnected', 'offline', 'rate-limited',
  'not-sent', 'unsent', 'unfollowed',
  // The desktop console's own non-success statuses: one nested
  // beside a success claim contradicts it, wherever it sits.
  'signed-out', 'not-signed-in', 'already-signed-in',
  'code-pending', 'not-wired', 'not-redeemed', 'not-followed',
  'send-not-confirmed', 'not-attempted', 'already-following',
  'not-following', 'inactive', 'not-active',
  'manual-pending', 'fixture', 'fetch', 'live-incomplete',
  'not-success', 'non-success', 'unavailable', 'gone',
  'internal-error', 'service-unavailable', 'too-many-requests',
  // The short and plain spellings of the same endings: a
  // nested result of fail, exception, or false beside a
  // success status contradicts it like failed does.
  // The negated spelling of a positive claim is the same
  // ending as its failure flag: not-enabled beside a success
  // is enabled false, logged-out is signed-out.
  'not-enabled', 'not-ready', 'not-connected', 'not-online',
  'not-visible', 'invisible', 'not-clickable', 'not-allowed',
  'disallowed', 'not-granted', 'not-accepted', 'not-approved',
  'unapproved', 'not-present', 'not-reachable', 'not-working',
  'not-operational', 'not-healthy', 'not-verified', 'unverified',
  'not-authenticated', 'unauthenticated', 'not-authorized',
  'not-logged-in', 'logged-out', 'not-done', 'not-completed',
  'not-complete', 'not-valid', 'not-successful', 'not-active',
  'fail', 'failing', 'fails', 'exception', 'crashed', 'crash',
  'broken', 'not-available', 'undelivered', 'not-delivered',
  'unfulfilled', 'not-fulfilled',
  'unreachable', 'not-reachable', 'halted', 'stopped',
  'interrupted', 'missing', 'empty', 'none', 'false'
])
// A failure status with words around it ('denied by server',
// 'unsuccessful attempt', 'expired token') is still that
// failure: match a known status as a hyphen-bounded part of
// the normalized phrase, not only as the whole string. The
// boundary keeps 'unblocked' from reading as 'blocked'.
const isFailureStatus = (value) => {
  if (typeof value !== 'string') return false
  const normalized = stripInvisible(value).toLowerCase()
    .replace(/[^a-z0-9]+/g, '-').replace(/^-|-$/g, '')
  // Separators inside the status are spelling too: fai-led
  // and signedout name failed and signed-out. Exact stripped
  // equality only, so unblocked still is not blocked.
  const stripped = normalized.replace(/-/g, '')
  return [...FAILURE_STATUSES].some((status) =>
    normalized === status ||
    stripped === status.replace(/-/g, '') ||
    normalized.startsWith(`${status}-`) ||
    normalized.endsWith(`-${status}`) ||
    normalized.includes(`-${status}-`))
}
// An HTTP-style code as a number, its spelling, or a reason
// phrase naming it ('HTTP 403', '403 Forbidden'): the code is
// the failure it names however it is written.
const httpCode = (entry) => typeof entry === 'number'
  ? entry
  : typeof entry === 'string'
    ? Number(entry.match(/(?:^|\D)([1-5]\d\d)(?!\d)/)?.[1])
    : NaN
// Boolean claim fields: false (or the string 'false') under any
// of these names contradicts a success status in the section.
// Boolean failure flags: true (or 'true'/'yes'/1) under any of
// these names contradicts a success status just as a failure
// status does; a truncated record is incomplete evidence.
const FAILURE_FIELDS = new Set([
  'truncated', 'incomplete', 'partial', 'cancelled', 'canceled',
  'expired', 'denied', 'rejected', 'revoked', 'blocked',
  'skipped', 'aborted', 'declined', 'banned', 'suspended',
  'disabled', 'deleted', 'errored', 'unsuccessful',
  'unconfirmed', 'notconfirmed', 'pending', 'loading',
  'awaiting', 'queued', 'processing', 'inprogress',
  'disconnected', 'offline', 'ratelimited', 'notsent',
  'unsent', 'unfollowed', 'signedout', 'notsignedin',
  'alreadysignedin',
  'notfollowing', 'alreadyfollowing', 'inactive', 'notfound',
  'invalid', 'unauthorized', 'forbidden', 'timedout',
  'notredeemed', 'notfollowed',
  'unavailable', 'gone',
  // A snapshot labelling itself fixture, mock, simulated, a
  // dry run, or a replay contradicts the live claim beside
  // it, wherever the label sits.
  'fixture', 'isfixture', 'mock', 'ismock', 'simulated',
  'issimulated', 'dryrun', 'replay', 'isreplay'
])
const CLAIM_FIELDS = new Set([
  'ok', 'success', 'successful', 'issuccess', 'succeeded',
  'passed', 'verdict', 'complete', 'completed', 'valid',
  'available',
  'done', 'signedin', 'issignedin', 'loggedin', 'authenticated',
  'authorized', 'verified', 'confirmed', 'sent', 'redeemed',
  // Delivered and fulfilled are success statuses below, so
  // their false beside a sent/redeemed status contradicts
  // it like sent/redeemed false does; the negated spellings
  // (undelivered, notFulfilled) veto through isFailureField.
  'delivered', 'fulfilled',
  'following', 'isfollowing', 'followed', 'hasfollowed',
  // A control or session named not-enabled, not-ready, or
  // not-connected is the disabled claim in its positive
  // spelling: enabled false beside a success, or on the
  // click the skeleton claims from, vetoes like disabled.
  'enabled', 'active', 'ready', 'connected', 'online',
  'visible', 'clickable', 'allowed', 'granted', 'accepted',
  'approved', 'present', 'exists', 'found', 'reachable',
  'working', 'operational', 'healthy', 'access'
])

// A negated claim name is the failure flag of its positive
// form: notEnabled, nonVerified, and unverified true veto
// like enabled, verified false. The denial of a failure
// (notFailed, unblocked) is not negated this way: failed and
// blocked are not claim fields, so those stay clean.
const isFailureField = (bare) => FAILURE_FIELDS.has(bare) ||
  bare === 'loggedout' || bare === 'invisible' ||
  bare === 'inaccessible' || bare === 'disallowed' ||
  ((bare.startsWith('not') || bare.startsWith('non')) &&
    CLAIM_FIELDS.has(bare.slice(3))) ||
  (bare.startsWith('un') && CLAIM_FIELDS.has(bare.slice(2)))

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
      // Key casing and separators are the snapshot author's
      // choice, not evidence: Error, FAILED, and error_code
      // veto exactly like their lowercase forms.
      const name = normalizeName(key)
      // isPending, hasFailed, wasDenied name the same claim
      // as their bare forms.
      const bare = name.replace(/^(?:is|has|was)(?=[a-z])/, '')
      const present = Array.isArray(entry)
        ? entry.length > 0
        : Boolean(entry)
      if (((name.startsWith('err') || name === 'haserror' ||
            name === 'iserror' || name.startsWith('failure') ||
            name.startsWith('exception') ||
            name.startsWith('fault') ||
            // An error named by suffix (chatError, lastError,
            // sendFailure) is the same claim as its prefixed
            // form; noError is its denial, not a claim.
            ((name.endsWith('error') || name.endsWith('failure') ||
              name.endsWith('exception') || name.endsWith('fault')) &&
              name !== 'noerror') ||
            name === 'problem') && present &&
            name !== 'errorfree' && name !== 'errorcode' &&
            // A zero error count is a clean count, and a false
            // hasError is a denial, not a failure claim.
            !((name === 'errorcount' || name === 'errorscount' ||
                name === 'failurecount' || name === 'failurescount') &&
              Number(entry) === 0)) ||
          (name === 'errorcode' && present &&
            !['0', 'ok', 'success', 'none'].includes(
              normClaim(String(entry)))) ||
          (CLAIM_FIELDS.has(bare) &&
            (entry === false || entry === 0 ||
              (typeof entry === 'string' &&
                ['false', 'no', 'off', '0', 'nope', 'nottrue', 'untrue', 'negative'].includes(
                  normClaim(entry))))) ||
          (isFailureField(bare) &&
            (entry === true || entry === 1 ||
              (typeof entry === 'string' &&
                ['true', 'yes', 'on', '1', 'yep', 'yeah', 'affirmative'].includes(
                  normClaim(entry))))) ||
          // A claim field holding a failure status as its
          // value (ok: 'failed', complete: 'pending',
          // pending: 'pending') contradicts the success
          // beside it exactly as a status field would.
          ((CLAIM_FIELDS.has(bare) || isFailureField(bare)) &&
            isFailureStatus(entry)) ||
          // A failed claim named by suffix (chatFailed, and
          // chatDeliaf folded to it) vetoes like the bare
          // form; notFailed and neverFailed are its denial.
          ((bare === 'failedat' ||
              (bare.endsWith('failed') &&
                !bare.endsWith('notfailed') &&
                !bare.endsWith('neverfailed'))) && present &&
            !(typeof entry === 'string' &&
              ['false', 'no', 'off', '0', 'nope', 'nottrue', 'untrue', 'negative'].includes(
                normClaim(entry)))) ||
          ((name === 'status' || name === 'state' ||
              name === 'result' || name === 'outcome' ||
              name === 'verdict' || name === 'phase' ||
              name === 'health' || name === 'stage' ||
              // sendStatus, followState, redeemResult name
              // the same claim with the section in front.
              name.endsWith('status') || name.endsWith('state') ||
              name.endsWith('result') || name.endsWith('outcome')) &&
            isFailureStatus(entry)) ||
          // An HTTP-style code beside a success status is the
          // failure it names, as a number or its spelling.
          ((name === 'httpstatus' || name === 'statuscode' ||
              name === 'resultcode' || name === 'responsecode' ||
              name === 'httpcode' || name === 'httpstatuscode' ||
              name === 'responsestatus' ||
              name === 'status' || name === 'state') &&
            httpCode(entry) >= 400) ||
          ((name === 'failedcount' || name === 'deniedcount' ||
              name === 'rejectedcount' || name === 'cancelledcount' ||
              name === 'canceledcount') &&
            Number(entry) > 0) ||
          // A kind or mode labelling the evidence fixture,
          // mock, simulated, a replay, or a dry run
          // contradicts the live claim beside it; other
          // kinds and modes (track, home) name no claim.
          ((name === 'kind' || name === 'mode') &&
            [entry].flat().some((value) =>
              typeof value === 'string' &&
              ['fixture', 'mock', 'simulated', 'replay', 'dryrun',
                'manualpending', 'fetch', 'liveincomplete']
                .includes(normClaim(value)))) ||
          // A section (or the snapshot) labelling its own
          // evidence anything but live contradicts a live pass.
          ((name === 'evidencetier' || name === 'tier') &&
            normClaim(entry) !== 'live')) {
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
// carry the failure, so the section does not pass at all. An
// alias in a malformed shape ('failed' as a bare string) is
// still a second claim about the section, not an absence, and
// neither is a casing/separator variant (Chat, chat_send):
// names compare normalized, so a variant beside the real
// section is a second claim, never silently ignored.
const duplicateSection = (snapshot, names) => {
  const wanted = new Set(names.map(normalizeName))
  return Object.keys(snapshot ?? {}).filter((name) =>
    wanted.has(normalizeName(name)) && snapshot[name] != null).length > 1
}

// A section may be a bare list, an object holding the list under
// one of its known keys, or a single result object. Every known
// list key present is read (an error in the second list is not
// skipped because the first was clean), and a known list key
// holding a non-list is malformed, not silently ignored.
function itemsOf (section, listKeys) {
  // The cap is checked on the lengths before any list is
  // copied: a huge list is refused, not materialized first.
  if (Array.isArray(section)) {
    return section.length > MAX_ITEMS
      ? { items: [], malformed: false, tooMany: true }
      : { items: section, malformed: false, tooMany: false }
  }
  if (!isObject(section)) {
    return { items: [], malformed: false, tooMany: false }
  }
  const present = listKeys.filter((key) =>
    Object.prototype.hasOwnProperty.call(section, key))
  if (present.length === 0) {
    return { items: [section], malformed: false, tooMany: false }
  }
  const total = present.reduce((sum, key) =>
    sum + (Array.isArray(section[key]) ? section[key].length : 0), 0)
  if (total > MAX_ITEMS) {
    return { items: [], malformed: false, tooMany: true }
  }
  return {
    items: present.flatMap((key) =>
      Array.isArray(section[key]) ? section[key] : []),
    malformed: present.some((key) => !Array.isArray(section[key])),
    tooMany: false
  }
}

const statusOf = (section) =>
  isObject(section) && typeof section.status === 'string'
    ? section.status.toLowerCase()
    : null

// Count distinct identified items. An item whose own status is
// present but not a success status is a failed attempt, not
// evidence, whatever id it carries. An item naming two
// different ids (id beside a different userId, say) is
// ambiguous identity and does not count at all: picking the
// first would let the second name the signed-in user unseen.
function identified (items, idKeys, successStatuses, loginKeys = []) {
  const entries = []
  const seen = new Set()
  for (const item of items) {
    if (!isObject(item)) continue
    const status = statusOf(item)
    if (status !== null && !successStatuses.includes(status)) continue
    const candidates = [...new Set(
      idKeys.map((key) => validId(item[key])).filter(Boolean))]
    if (candidates.length !== 1 || seen.has(candidates[0])) continue
    // Two different logins for one item are ambiguous identity
    // the same way two ids are; the same login in another case
    // is one identity (Twitch logins are case-insensitive).
    const logins = []
    for (const login of loginKeys
      .map((key) => validLogin(item[key])).filter(Boolean)) {
      if (!logins.some((kept) =>
        kept.toLowerCase() === login.toLowerCase())) {
        logins.push(login)
      }
    }
    if (logins.length > 1) continue
    seen.add(candidates[0])
    entries.push({ id: candidates[0], logins })
  }
  return entries
}

function verdict (section,
  { listKeys, idKeys, successStatuses, duplicate, loginKeys = [] }) {
  if (section === null) {
    return {
      ok: false, items: 0, ids: [], entries: [], status: null,
      ...(loginKeys.length ? { logins: [] } : {}),
      reason: 'section missing'
    }
  }
  const status = statusOf(section)
  const { items, malformed, tooMany } = itemsOf(section, listKeys)
  const shownStatus = status !== null && successStatuses.includes(status)
    ? status
    : status === null
      ? null
      : 'not-success'
  // Fail closed rather than truncate: an error veto sitting past
  // the cap must not be skipped into a pass.
  if (tooMany) {
    return {
      ok: false, items: 0, ids: [], entries: [], status: shownStatus,
      ...(loginKeys.length ? { logins: [] } : {}),
      reason: 'too many items'
    }
  }
  const entries = identified(items, idKeys, successStatuses, loginKeys)
  const ids = entries.map((entry) => entry.id)
  const base = {
    items: ids.length, ids, entries, status: shownStatus,
    ...(loginKeys.length
      ? { logins: entries.flatMap((entry) => entry.logins) }
      : {})
  }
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
  // Every id the section names for the user (user.id,
  // user.userId, section userId, section id) must name the
  // same person; two different valid ids are ambiguous
  // identity, and the follow-self check must not run against
  // only one of them. Logins likewise, username included.
  const candidates = [...new Set([
    validId(user.id),
    validId(user.userId),
    malformedUser ? null : validId(section.userId),
    malformedUser || user === section ? null : validId(section.id)
  ].filter(Boolean))]
  const id = candidates.length === 1 ? candidates[0] : null
  const logins = []
  for (const login of [
    validLogin(user.login),
    validLogin(user.username),
    user === section ? null : validLogin(section.login),
    user === section ? null : validLogin(section.username)
  ].filter(Boolean)) {
    if (!logins.some((kept) =>
      kept.toLowerCase() === login.toLowerCase())) {
      logins.push(login)
    }
  }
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
              : candidates.length > 1
                ? 'conflicting user id'
                : logins.length > 1
                  ? 'conflicting user login'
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
    // A login claimed two ways is not echoed either way; the
    // claimed set still feeds the follow-self check internally
    // and is deleted before the report is returned.
    login: logins.length === 1 ? logins[0] : null,
    claimedLogins: logins,
    reason
  }
}

// Only the shape the desktop console emits (toISOString, three
// fraction digits) or the same instant written with a numeric
// offset. Loose strings the Date parser would guess at, a
// missing timezone, a longer fraction the parser would silently
// truncate, an offset no timezone has, and rolled-over
// components (2026-02-30 silently becoming March) are not a
// capture time.
const CAPTURED_AT_PATTERN =
  /^(\d{4})-(\d{2})-(\d{2})T(\d{2}):(\d{2}):(\d{2})(?:\.(\d{3}))?(Z|[+-]\d{2}:\d{2})$/

function parseCapturedAt (value) {
  const match = typeof value === 'string'
    ? CAPTURED_AT_PATTERN.exec(value)
    : null
  if (!match) return null
  const [, year, month, day, hour, minute, second, fraction, zone] = match
  const millis = fraction ? Number(fraction) : 0
  const offsetMinutes = zone === 'Z'
    ? 0
    : (zone[0] === '-' ? -1 : 1) *
      (Number(zone.slice(1, 3)) * 60 + Number(zone.slice(4, 6)))
  // Real offsets run -12:00 to +14:00 with minutes under 60.
  if (Number(zone.slice(4, 6)) > 59 ||
      offsetMinutes < -12 * 60 || offsetMinutes > 14 * 60) {
    return null
  }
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
  const signInNames = ['signIn', 'sign_in', 'deviceCodeSignIn']
  const chatNames = ['chat', 'chatSend', 'sendChat']
  const redeemNames = ['redeem', 'channelPointsRedeem', 'redemption']
  const followNames = ['follow', 'follows']
  // The console JSON wraps the skeleton as recorderSnapshot;
  // only the skeleton is evidence, the wrapper's state log is
  // not read as evidence. A malformed recorderSnapshot, or one
  // beside top-level evidence fields, is ambiguous about which
  // snapshot is the evidence, so neither is read.
  const hasWrapper = isObject(snapshot) &&
    Object.prototype.hasOwnProperty.call(snapshot, 'recorderSnapshot') &&
    snapshot.recorderSnapshot != null
  const evidenceNames = new Set(
    ['live', 'capturedAt', ...signInNames, ...chatNames,
      ...redeemNames, ...followNames].map(normalizeName))
  const topLevelEvidence = hasWrapper &&
    Object.keys(snapshot).some((name) =>
      evidenceNames.has(normalizeName(name)) && snapshot[name] != null)
  const ambiguousWrapper = hasWrapper &&
    (!isObject(snapshot.recorderSnapshot) || topLevelEvidence)
  const input = ambiguousWrapper
    ? {}
    : hasWrapper
      ? snapshot.recorderSnapshot
      : isObject(snapshot) ? snapshot : {}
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
      loginKeys: ['login', 'channelLogin', 'targetLogin',
        'username', 'channelName', 'targetName'],
      successStatuses: ['following', 'followed', 'success', 'ok'],
      duplicate: duplicateSection(input, followNames)
    })
  }
  // A whitelisted id or login that equals a secret value in the
  // same snapshot is that secret, whatever field it rode in on:
  // scrub it instead of echoing it into the evidence. The
  // wrapper is scanned for secret values too (its state log is
  // not evidence and its fields are not counted, but a secret
  // sitting there must not ride out as a skeleton id).
  const secrets = scanSecrets(input)
  if (hasWrapper && !ambiguousWrapper) {
    const wrapper = scanSecrets(snapshot)
    for (const value of wrapper.values) secrets.values.add(value)
    secrets.longs.push(...wrapper.longs)
    secrets.complete = secrets.complete && wrapper.complete
  }
  for (const section of Object.values(sections)) {
    const kept = section.ids.filter((id) => !secretMatch(secrets, id))
    if (kept.length !== section.ids.length) {
      section.ids = kept
      section.items = kept.length
      if (section.entries) {
        section.entries = section.entries.filter(
          (entry) => !secretMatch(secrets, entry.id))
      }
      if (section.ok && kept.length === 0) {
        section.ok = false
        section.reason = 'identity matches a secret field'
      }
    }
    if (section.logins) {
      // Only the reported logins are scrubbed; entry logins stay
      // intact for the follow-self check and are never reported.
      section.logins = (section.entries ?? [])
        .flatMap((entry) => entry.logins)
        .filter((login) => !secretMatch(secrets, login))
    }
  }
  if (sections.signIn.login && secretMatch(secrets, sections.signIn.login)) {
    sections.signIn.login = null
  }
  // An incomplete scan cannot clear any identity it carries: an
  // id past the budget could be the unscanned secret itself, so
  // no id or login is echoed from such a snapshot at all.
  if (!secrets.complete) {
    for (const section of Object.values(sections)) {
      section.ids = []
      section.items = 0
      section.entries = []
      if (section.logins) section.logins = []
      if (section.reason !== 'section missing') {
        section.ok = false
        section.reason = 'snapshot too large to verify'
      }
    }
    sections.signIn.login = null
  }
  // Following only yourself is not the session's follow of a
  // channel, however the target was labelled: by any id key,
  // or by a login matching the signed-in login (Twitch logins
  // are case-insensitive). Checked after secret scrubbing, so
  // a scrubbed second target cannot leave only yourself.
  const selfLogins = new Set(
    (sections.signIn.claimedLogins ?? []).map(
      (login) => login.toLowerCase()))
  if (sections.follow.ok && sections.follow.entries.length > 0 &&
      sections.follow.entries.every((entry) =>
        sections.signIn.ids.includes(entry.id) ||
        entry.logins.some(
          (login) => selfLogins.has(login.toLowerCase())))) {
    sections.follow.ok = false
    sections.follow.reason = 'follow target is the signed-in user'
  }
  for (const section of Object.values(sections)) {
    delete section.entries
    delete section.claimedLogins
  }
  const captured = parseCapturedAt(input.capturedAt)
  // A capture time in the future is a fixture or a forged
  // snapshot, not a session that already happened; a small
  // clock skew between the session machine and this one is
  // the only allowance. A stale capture is a replay of an old
  // session: the recorder runs when the app exits and a human
  // fills the placeholders from that screen, so 30 days is
  // already generous.
  const now = Date.now()
  const capturedAt =
    captured && captured.getTime() <= now + 5 * 60_000 &&
    captured.getTime() >= now - 30 * 24 * 60 * 60_000
      ? captured.toISOString()
      : null
  const allOk = Object.values(sections).every((section) => section.ok)
  const live = input.live === true
  // A contradictory claim at the snapshot's top level -- an
  // error, passed false, a non-success verdict -- vetoes the
  // pass even beside four clean sections. The console wrapper
  // is not read this way: it legitimately carries passed false
  // and manual-pending around the skeleton.
  // A live:false (or isLive:false) claim anywhere outside the
  // four sections -- top level or nested in a meta container --
  // contradicts live:true beside it. Inside a section an
  // isLive field can name a channel's stream state, so the
  // sections themselves are not read this way. A second
  // capturedAt spelling beside the first is ambiguous capture
  // time, like a duplicate section.
  const sectionNames = new Set(
    [...signInNames, ...chatNames, ...redeemNames, ...followNames]
      .map(normalizeName))
  const liveClaimVeto = (() => {
    const seen = new WeakSet()
    const stack = Object.entries(input)
      .filter(([name]) => !sectionNames.has(normalizeName(name)))
      .map(([, value]) => value)
    // The top-level keys themselves are claims too.
    for (const [name, value] of Object.entries(input)) {
      if (['live', 'islive'].includes(normalizeName(name)) &&
          (value === false || value === 0 ||
            (typeof value === 'string' &&
              ['false', 'no', 'off', '0', 'nope', 'nottrue', 'untrue', 'negative'].includes(
                normClaim(value))))) return true
    }
    let budget = 100_000
    while (stack.length > 0) {
      const current = stack.pop()
      if (!current || typeof current !== 'object' ||
          seen.has(current)) continue
      seen.add(current)
      for (const [key, value] of Object.entries(current)) {
        if (budget-- <= 0) return true
        const name = normalizeName(key)
        if ((name === 'live' || name === 'islive') &&
            (value === false || value === 0 ||
              (typeof value === 'string' &&
                ['false', 'no', 'off', '0', 'nope', 'nottrue', 'untrue', 'negative'].includes(
                  normClaim(value))))) return true
        if (value && typeof value === 'object') stack.push(value)
      }
    }
    return false
  })()
  const duplicateCapturedAt = Object.keys(input)
    .filter((name) => normalizeName(name) === 'capturedat' &&
      input[name] != null).length > 1
  const topLevelClaim =
    deepError(input) !== null || liveClaimVeto ||
    duplicateCapturedAt ||
    (typeof input.verdict === 'string' &&
      !['accounthalfpassed', 'passed', 'ok', 'success']
        .includes(normClaim(input.verdict))) ||
    // A snapshot that labels its own evidence anything but
    // live (fixture, fetch, manual-pending) contradicts the
    // live claim beside it, however clean the sections read.
    (Object.prototype.hasOwnProperty.call(input, 'evidenceTier') &&
      normClaim(input.evidenceTier) !== 'live')
  // The wrapper's own error fields veto too: the console
  // legitimately wraps the skeleton in passed false and
  // manual-pending, but a session that recorded page errors,
  // or an error/failure claim beside the skeleton, is not a
  // clean pass however complete the skeleton reads. The
  // claim may sit nested in a session object beside the
  // skeleton, not only at the wrapper's top level; the
  // passed/verdict exemption is the top level's alone.
  const wrapperEntryVeto = (key, value, top) => {
    const name = normalizeName(key)
    const bare = name.replace(/^(?:is|has|was)(?=[a-z])/, '')
    const present = Array.isArray(value)
      ? value.length > 0 : Boolean(value)
    return (((name.startsWith('err') ||
        name.startsWith('failure') || name.startsWith('exception') ||
        ((name.endsWith('error') || name.endsWith('failure') ||
          name.endsWith('exception')) && name !== 'noerror') ||
        name === 'problem') &&
        present && name !== 'errorfree' &&
        !((name === 'errorcount' || name === 'errorscount') &&
          Number(value) === 0)) ||
      // A wrapper labelling its own evidence fixture/fetch,
      // truncated, or not-ok contradicts the live skeleton
      // inside it. passed/verdict are exempt at the top
      // level only: the console legitimately wraps the
      // skeleton in passed false and manual-pending.
      (name === 'evidencetier' && normClaim(value) !== 'live') ||
      (name === 'verdict' && typeof value === 'string' &&
        normClaim(value) !== (top ? 'manualpending' : 'passed')) ||
      ((name === 'result' || name === 'outcome') &&
        isFailureStatus(value)) ||
      (isFailureField(bare) &&
        (value === true || value === 1 ||
          (typeof value === 'string' &&
            ['true', 'yes', 'on', '1', 'yep', 'yeah', 'affirmative'].includes(
              normClaim(value))))) ||
      // The top-level passed/verdict exemption above covers
      // this too: manual-pending around the skeleton is the
      // console's own verdict, not a nested failure claim.
      ((CLAIM_FIELDS.has(bare) || isFailureField(bare)) &&
        !(top && (name === 'passed' || name === 'verdict')) &&
        isFailureStatus(value)) ||
      ((name === 'phase' || name === 'health' ||
          name === 'stage') && isFailureStatus(value)) ||
      ((name === 'httpstatus' || name === 'statuscode' ||
          name === 'resultcode' || name === 'responsecode' ||
          name === 'httpcode' || name === 'httpstatuscode' ||
          name === 'responsestatus') &&
        httpCode(value) >= 400) ||
      ((name === 'failedcount' || name === 'deniedcount' ||
          name === 'rejectedcount') && Number(value) > 0) ||
      ((name === 'kind' || name === 'mode') &&
        [value].flat().some((entry) =>
          typeof entry === 'string' &&
          ['fixture', 'mock', 'simulated', 'replay', 'dryrun',
            'manualpending', 'fetch', 'liveincomplete']
            .includes(normClaim(entry)))) ||
      ((CLAIM_FIELDS.has(bare) || name === 'live' ||
          name === 'islive') &&
        !(top && (name === 'passed' || name === 'verdict')) &&
        (value === false || value === 0 ||
          (typeof value === 'string' &&
            ['false', 'no', 'off', '0', 'nope', 'nottrue', 'untrue', 'negative'].includes(
              normClaim(value))))) ||
      ((name === 'status' || name === 'state' ||
          name.endsWith('status') || name.endsWith('state') ||
          name.endsWith('result') || name.endsWith('outcome')) &&
        isFailureStatus(value)))
  }
  const wrapperClaim = (() => {
    if (!hasWrapper || ambiguousWrapper) return false
    // Nested beside the skeleton, budgeted like the other
    // scans: past the budget the wrapper is unscanned and
    // the verdict fails closed. The event and click logs
    // are read below, not as claim fields: an early
    // signed-out or unpressed state is the session's
    // history, not its ending.
    const seen = new WeakSet()
    const stack = [[snapshot, true]]
    let budget = 100_000
    while (stack.length > 0) {
      const [current, top] = stack.pop()
      if (!current || typeof current !== 'object' ||
          seen.has(current)) continue
      seen.add(current)
      for (const [key, value] of Object.entries(current)) {
        if (budget-- <= 0) return true
        if (top && (key === 'recorderSnapshot' ||
            key === 'events' || key === 'clicks')) continue
        if (wrapperEntryVeto(key, value, top)) return true
        if (value && typeof value === 'object') {
          stack.push([value, false])
        }
      }
    }
    // The event log is the session the skeleton claims to
    // summarize: its last account state must be signed in,
    // its last follow state pressed, and no chat error may
    // still stand at the end. A skeleton hand-edited past
    // a signed-out, unpressed, or errored ending does not
    // pass on the wrapper that recorded that ending.
    // A present but non-list event log is a malformed ending,
    // not an absent one: {signedOut:true} in place of the list
    // must not read as no events at all. Claim spellings count
    // the same way they do everywhere else in this file.
    if (snapshot.events != null && !Array.isArray(snapshot.events)) {
      return true
    }
    // A present but empty log is a session that recorded
    // nothing: the skeleton beside it could not have claimed
    // its statuses from that session. An absent log is the
    // skeleton alone, judged on its own claims.
    if (Array.isArray(snapshot.events) &&
        snapshot.events.filter(isObject).length === 0) {
      return true
    }
    if (snapshot.clicks != null) {
      if (!Array.isArray(snapshot.clicks)) return true
      // A click that itself claims failure (disabled, an
      // error, failed true, ok false, a failure status) is
      // not the enabled click the skeleton claims from: the
      // same deep veto a section gets decides, not a shorter
      // list a failed click can slip past.
      const clickedKind = (kind) => snapshot.clicks.some((click) =>
        isObject(click) && click.kind === kind &&
        deepError(click) === null)
      if (!clickedKind('chat-send') || !clickedKind('redeem') ||
          !clickedKind('follow')) {
        return true
      }
    }
    const events = Array.isArray(snapshot.events)
      ? snapshot.events.filter(isObject)
      : []
    if (events.length === 0) return false
    const truthy = (value) => value === true || value === 1 ||
      (typeof value === 'string' &&
        ['true', 'yes', 'on', '1', 'yep', 'yeah', 'affirmative'].includes(normClaim(value)))
    const falsy = (value) => value === false || value === 0 ||
      (typeof value === 'string' &&
        ['false', 'no', 'off', '0', 'nope', 'nottrue', 'untrue', 'negative'].includes(normClaim(value)))
    let accountOk = false
    let followOk = false
    let chatError = null
    // The ending alone can be inherited from before the
    // session (already signed in, already following) or
    // hand-edited past actions that never landed (a chat
    // count that never rose, a redeemable count that never
    // fell): the log must show each bracket, as the console
    // skeleton claims its statuses from them.
    let accountBracketed = false
    let followBracketed = false
    let chatBracketed = false
    let redeemBracketed = false
    let previousAccount = null
    let previousPressed = null
    let previousMessages = null
    let previousRedeemable = null
    for (const rawEvent of events) {
      // Keys compare normalized, and two spellings of one
      // claim in a single event are ambiguous, not a clear:
      // chatError beside a zero-width twin holding null must
      // not read as the error going away.
      const event = {}
      for (const [key, value] of Object.entries(rawEvent)) {
        const name = normalizeName(key)
        if (Object.prototype.hasOwnProperty.call(event, name)) {
          return true
        }
        event[name] = value
        if (((name.startsWith('err') || name.endsWith('error') ||
              name.endsWith('failure')) && name !== 'noerror') &&
            !((name === 'errorcount' || name === 'errorscount') &&
              Number(value) === 0)) {
          chatError = value
        }
      }
      // An out claim in the same event as signedIn is the
      // contradiction it reads as, not a clear signed-in.
      const account = truthy(event.signedout) ||
          truthy(event.loggedout) || truthy(event.notsignedin) ||
          truthy(event.notloggedin) ||
          truthy(event.signincodepending) ||
          truthy(event.signannotwired) ? 'out'
        : truthy(event.signedin) ? 'in' : null
      if (account !== null) {
        if (account === 'in' && previousAccount === 'out') {
          accountBracketed = true
        }
        if (account === 'out') accountBracketed = false
        previousAccount = account
        accountOk = account === 'in'
      }
      if (truthy(event.followpressed)) {
        if (previousPressed === false) followBracketed = true
        previousPressed = true
        followOk = true
      } else if (falsy(event.followpressed)) {
        followBracketed = false
        previousPressed = false
        followOk = false
      }
      if (typeof event.chatmessages === 'number') {
        if (previousMessages !== null &&
            event.chatmessages > previousMessages) {
          chatBracketed = true
        }
        previousMessages = event.chatmessages
      }
      if (typeof event.redeemenabled === 'number') {
        if (previousRedeemable !== null &&
            event.redeemenabled < previousRedeemable) {
          redeemBracketed = true
        }
        previousRedeemable = event.redeemenabled
      }
    }
    return !accountOk || !followOk || Boolean(chatError) ||
      !accountBracketed || !followBracketed ||
      !chatBracketed || !redeemBracketed
  })()
  // Complete live evidence is the only pass: a fixture snapshot,
  // a live snapshot missing its capture time, any section not
  // ok, or a secret scan that ran out of budget before it could
  // clear the snapshot all stay manual-pending.
  const passed = live && capturedAt !== null && allOk &&
    secrets.complete && !topLevelClaim && !wrapperClaim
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

// JSON.parse keeps only the last of duplicate keys, so a
// failed "chat" section followed by a clean second "chat"
// would record as clean. Scan the raw text (already known to
// parse) for a repeated key in any object, decoding string
// escapes so "chat" and "\u0063hat" collide as they should.
function hasDuplicateKeys (text) {
  const stack = []
  let i = 0
  const completeValue = () => {
    if (stack.length > 0) stack[stack.length - 1].state = 'comma'
  }
  const readString = () => {
    let value = ''
    i++ // opening quote
    while (text[i] !== '"') {
      if (text[i] === '\\') {
        const esc = text[++i]
        value += esc === 'u'
          ? String.fromCharCode(parseInt(text.slice(i + 1, i + 5), 16))
          : { n: '\n', t: '\t', r: '\r', b: '\b', f: '\f' }[esc] ?? esc
        i += esc === 'u' ? 5 : 1
      } else {
        value += text[i++]
      }
    }
    i++ // closing quote
    return value
  }
  while (i < text.length) {
    const ch = text[i]
    if (ch === ' ' || ch === '\n' || ch === '\r' || ch === '\t') {
      i++
    } else if (ch === '{' || ch === '[') {
      if (stack.length >= 1000) throw new Error('snapshot too deep')
      stack.push({
        object: ch === '{',
        keys: new Set(),
        state: ch === '{' ? 'key' : 'value'
      })
      i++
    } else if (ch === '}' || ch === ']') {
      stack.pop()
      i++
      completeValue()
    } else if (ch === ':') {
      stack[stack.length - 1].state = 'value'
      i++
    } else if (ch === ',') {
      const top = stack[stack.length - 1]
      top.state = top.object ? 'key' : 'value'
      i++
    } else if (ch === '"') {
      const top = stack[stack.length - 1]
      const value = readString()
      if (top?.object && top.state === 'key') {
        if (top.keys.has(value)) return true
        top.keys.add(value)
        top.state = 'colon'
      } else {
        completeValue()
      }
    } else {
      // Number, true, false, or null: read to the delimiter.
      while (i < text.length && !',}] \n\r\t'.includes(text[i])) i++
      completeValue()
    }
  }
  return false
}

const usage =
  'Usage: node rust/bridge/twitch-account-recorder.mjs <snapshot.json | ->'

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const [arg, ...extra] = process.argv.slice(2)
  if ((arg === '--help' || arg === '-h') && extra.length === 0) {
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
      const snapshot = JSON.parse(text)
      if (hasDuplicateKeys(text)) {
        throw new Error('snapshot has duplicate keys')
      }
      const report = recordTwitchAccountEvidence(snapshot)
      console.log(JSON.stringify(report, null, 2))
      process.exitCode = report.passed ? 0 : 1
    } catch (error) {
      // Never echo the input: a snapshot can carry secrets.
      console.error(error?.message === 'snapshot too large'
        ? 'twitch-account-recorder: snapshot too large'
        : error?.message === 'snapshot has duplicate keys'
          ? 'twitch-account-recorder: snapshot has duplicate keys'
          : error?.message === 'snapshot too deep'
            ? 'twitch-account-recorder: snapshot too deep'
            : 'twitch-account-recorder: snapshot is not readable JSON')
      process.exitCode = 2
    }
  }
}
