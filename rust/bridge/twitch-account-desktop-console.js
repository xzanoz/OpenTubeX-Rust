// Paste into the shell devtools console (debug build only: the
// release build has no devtools menu) for the optional Twitch
// account desktop session (desktop-session.sh --twitch-account).
// Watching needs no account; this session only proves the account
// features a human chooses to exercise: sign-in, sending one chat
// message, redeeming one channel-points reward, and following.
//
// Privacy is the point of this recorder. It never reads a token,
// cookie, or web storage, and it records none of the values that
// could carry one: not the signed-in account name, not the device
// sign-in code, not the chat draft or any chat message text, and
// not the points balance. What it records is state a screenshot
// would show anyway: signed out / code pending / signed in,
// whether the composer, redeem, and follow controls are enabled,
// chat and reward counts, the follow toggle's pressed state, and
// which of those controls the human clicked (by category, never
// by label or value). Error and note text is kept bounded
// (500 chars, at most 100 errors), with anything token-shaped
// redacted first. The hash is recorded without its
// query string. The verdict is always manual-pending: a human
// closes the session, not this. Call
// __twitchAccountDesktop.finish() at the end and save the printed
// JSON as twitch-account-console.json next to the session logs.
// finish() also prints a recorder snapshot skeleton (also kept
// as report.recorderSnapshot): the section statuses derived
// from the recorded state, with every identity id left as an
// empty placeholder for a human to fill from the screen. No
// secret field is ever written into it. Save it as
// twitch-account-snapshot.json; the session then runs
// twitch-account-recorder.mjs over it, and empty placeholders
// keep that verdict manual-pending.
(() => {
  if (window.__twitchAccountDesktop) return 'already recording'
  const started = Date.now()
  const at = () => Math.round((Date.now() - started) / 100) / 10
  const report = {
    kind: 'opentubex-twitch-account-desktop-session',
    anonymous: false,
    account: 'twitch (optional; watching needs no account)',
    tokenRecorded: false,
    passed: false,
    verdict: 'manual-pending',
    events: [],
    clicks: [],
    errors: []
  }
  window.__twitchAccountDesktop = report

  // Belt and braces for the few free-text fields kept below: an
  // error line must not smuggle a credential into the evidence.
  // Bearer/Basic first: otherwise the authorization pattern eats
  // the scheme word and leaves the credential behind. Same
  // redactor as external-desktop-console.js: the account
  // session's free text gets no weaker treatment than the
  // anonymous one's.
  // An encoded spelling names the same label as its plain
  // form: &#116;oken, %74oken, and tok\u0065n are the token
  // label. Decode numeric entities, the separator entities,
  // percent-encoded ASCII, and backslash escapes, a few
  // rounds deep so a double encoding (%2574oken) unfolds too,
  // as the recorder's claim scan already does. A homoglyph
  // label, a label split by separators (t-o-k-e-n), and a
  // label glued to its value by punctuation (token/<value>)
  // redact like the plain label.
  const decodeEscapes = value => {
    let out = value
    for (let round = 0; round < 8; round++) {
      const next = out
        .replace(/&#(?:x([0-9a-f]+)|(\d+));?/gi, (match, hex, dec) => {
          const code = parseInt(hex ?? dec, hex ? 16 : 10)
          return code <= 0x10ffff &&
            !(code >= 0xd800 && code <= 0xdfff)
            ? String.fromCodePoint(code) : match
        })
        .replace(/&(?:equals|colon|tab|newline|sol|bsol|period|comma|semi|quest|num|percnt|commat|hyphen|lowbar|plus|ast|vert|excl|dollar|lpar|rpar|lsqb|rsqb|lcub|rcub|grave|apos|quot|amp|lt|gt|nbsp|shy|zwnj|zwj|lrm|rlm);?/gi, match =>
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
  // A leetspeak or reversed spelling names the same label or
  // failure as its plain form: t0k3n, p@ssw0rd, and nekot are
  // the token and password labels, f41led and deliaf the
  // failure. Fold a word only when the folded form is a known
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
    return candidates.find((candidate) =>
      LEET_WORDS.has(candidate) ||
      (!exactOnly && LEET_COMPOUND.test(candidate))) ?? null
  }
  const foldLeetReversed = (value) => value
    // A separator-joined spelling (4pi-k3y, yek_ipa,
    // nekot-ssecca) joins to the label it poses as; exact
    // joined forms only, so sign-in and channel-points keep
    // their spelling.
    .replace(/\b[A-Za-z0-9@$!+]+(?:[-_.][A-Za-z0-9@$!+]+)+\b/g,
      (joined) => foldWord(
        joined.toLowerCase().replace(/[-_.]/g, ''), true) ?? joined)
    .replace(/[!+]?[A-Za-z0-9@$]+(?:[!+][A-Za-z0-9@$]+)*/g,
      (token) => foldWord(token.toLowerCase(), false) ?? token)
  const redact = value => value == null ? null
    : foldLeetReversed(collapseLabels(foldLookalikes(decodeEscapes(
    value.slice(0, 2000)
      // Fullwidth and accented spellings name the same label
      // or scheme as their plain forms (a fullwidth token
      // label, Bearer, or colon; tóken with a precomposed or
      // combining accent): fold both before any pattern runs.
      // Format characters (zero-width, bidi marks and
      // isolates) and variation selectors split a label or a
      // credential past every pattern below; they carry no
      // evidence. NFC at the end recomposes what the accent
      // folding left, Hangul included.
      .normalize('NFKD')
      .replace(/[\p{Cf}\u034f\u180e\u115f\u1160\u2800\u3164\ufe00-\ufe0f\u{e0100}-\u{e01ef}]/gu, '')
      .replace(/\p{Mn}/gu, ''))
    .normalize('NFKD')
    .replace(/[\p{Cf}\u034f\u180e\u115f\u1160\u2800\u3164\ufe00-\ufe0f\u{e0100}-\u{e01ef}]/gu, '')
    .replace(/\p{Mn}/gu, '')
    .normalize('NFC'))))
    .replace(/\b(Bearer|Basic)(?:\s*[:\-/._|]\s*|\s+)[A-Za-z0-9._~+/=-]+/gi, '$1 [redacted]')
    .replace(/oauth(?:[:\-/._|]|\s+)[A-Za-z0-9._~+/=-]+/gi,
      'oauth:[redacted]')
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
    .replace(/(\/(?:reset|invite|magic[-_]?link|verify|verification|confirm|confirmation|recovery|token|secret|webhook|auth|session|signed|presigned)\/)[^\s/"'?&#]+/gi,
      '$1[redacted]')
    .replace(/\b(authorization["'\s]*[:=]["'\s]*)(?!(?:Bearer|Basic)\b)[^\n\r]*/gi,
      '$1[redacted]')
    .replace(/\b(cookie["'\s]*[:=]["'\s]*)[^\n\r]*/gi,
      '$1[redacted]')
    .replace(/([?&](?:code|otp|sig|signature|auth|key|token|access_token|refresh_token|api_key|client_secret|client_id|password|session|secret|hmac|salt|passkey|seed|mnemonic|webhook|dsn|hash|pin|csrf|xsrf|nonce|jwt|bearer|oauth|credential|two_factor|2fa|entropy|encryption|decryption)=)[^&\s"]+/gi,
      '$1[redacted]')
    // A percent-encoded separator hides the same label:
    // token%3D<value> in a heading is that token kept.
    .replace(/\b(token|secret|api[-_. ]?key|client[-_. ]?id|password|session|auth|code|key|hmac|salt|passkey|seed|mnemonic|webhook|dsn|hash|pin|otp|csrf|nonce|jwt|bearer|oauth|credential|entropy)(%3d|%3a)([^\s&%"']+)/gi,
      '$1$2[redacted]')
    // An unquoted passphrase or recovery phrase is spaces
    // and all: eating only its first word leaves the rest.
    // Quoted values are left to the quoted pattern below.
    .replace(/\b(pass(?:word|phrase))(["']?\s*(?:[:=]\s*|(?:is|was)\s+|\s+))(?!\s*["'])[^\n\r}]+/gi,
      '$1$2[redacted]')
    .replace(/\b((?:recovery|seed)[-_ ]phrase|mnemonic|private[-_. ]key)(?:["']?\s*(?:[:=]\s*|(?:is|was)\s+)|\s+)(?!\s*["'])[^\n\r}]+/gi,
      '$1 [redacted]')
    // A secret named in a sentence is spaces and all the
    // same way: 'token is <words>' keeps only its first
    // word under the generic pattern below.
    .replace(/\b((?:access|refresh|auth|id)[-_ ]?token|token|secret|api[-_. ]?key|client[-_. ]?secret|stream[-_. ]?key)(["']?\s*(?:is|was)\s+)(?!\s*["'])[^\n\r}]+/gi,
      '$1$2[redacted]')
    // Bare labels too: a device code reported as plain
    // "code:", "key:", "auth:", "pass:", or "sid:" is still a
    // credential. Word-edged, so author/keyboard survive.
    .replace(/\b(code|key|auth|pass|sid|mnemonic|seed|webhook|dsn|hash|salt|hmac|passkey|encryption|decryption)(["']?\s*(?:(?:[:=\-/._|#@+(\[{<>\u2236\u02d0\ua789]\s*|[,;](?!\s))|(?:is|was)\s+|(?:->|=>)\s*))(["'])(?:\\[\s\S]|(?!\3)[\s\S])*?(?:\3|$)/gi,
      '$1$2$3[redacted]$3')
    .replace(/\b(code|key|auth|pass|sid|mnemonic|seed|webhook|dsn|hash|salt|hmac|passkey|encryption|decryption)((?:["':=\s\-/._|#@+(\[{<>\u2236\u02d0\ua789]+|[,;](?!\s))(?:(?:is|was)["':=\s]+|(?:->|=>)\s*)?)(?!\[?redacted\])[^\s"',}]+/gi,
      '$1$2[redacted]')
    // Backup and invite codes, and Bilibili's session
    // cookies (SESSDATA, bili_jct), are credentials under
    // their own names, as is a suffixed session id (my_sid).
    // A quoted secret value can contain spaces, and an
    // unterminated quote (or one past the kept-text cap)
    // must not leave its later words behind.
    .replace(/\b([\w-]*(?:api[-_. ]?key|(?:stream|ssh|access|signing|encryption|decryption|auth|login|recovery|backup|webhook|channel|device|user|master)[-_ ]?key|key(?:store|pair)|pass[-_ ]?word|(?:recovery|backup|master)[-_ ]?seed|webhook|dsn|sessdata|bili[_-]?jct|[-_.]sid|client[-_. ]?id|(?:user|device|verification|auth|confirmation|security|recovery|login|backup|invite)[-_ ]?code|one[-_ ]?time[-_ ]?code|(?:recovery|seed)[-_ ]?phrase|secret[-_. ]?key|private[-_. ]?key|hmac|passkey|two[-_ ]?factor|2fa|entropy|token|pass(?:word|wd|phrase|code)|pwd|pin(?:code)?|otp|totp|mfa|authorization|cookie|secret|session|credential|nonce|bearer|jwt|oauth|csrf|xsrf|signature|response|verifier|assertion|attestation|digest|proof|magic[-_ ]?link|signed[-_ ]?url|presigned[-_ ]?url|(?:reset|invite)[-_ ]?link)[A-Za-z0-9]*)(["']?\s*(?:(?:[:=\-/._|#@+(\[{<>\u2236\u02d0\ua789]\s*|[,;](?!\s))|(?:is|was)\s+|(?:->|=>)\s*))(["'])(?:\\[\s\S]|(?!\3)[\s\S])*?(?:\3|$)/gi,
      '$1$2$3[redacted]$3')
    .replace(/\b([\w-]*(?:api[-_. ]?key|(?:stream|ssh|access|signing|encryption|decryption|auth|login|recovery|backup|webhook|channel|device|user|master)[-_ ]?key|key(?:store|pair)|pass[-_ ]?word|(?:recovery|backup|master)[-_ ]?seed|webhook|dsn|sessdata|bili[_-]?jct|[-_.]sid|client[-_. ]?id|(?:user|device|verification|auth|confirmation|security|recovery|login|backup|invite)[-_ ]?code|one[-_ ]?time[-_ ]?code|(?:recovery|seed)[-_ ]?phrase|secret[-_. ]?key|private[-_. ]?key|hmac|passkey|two[-_ ]?factor|2fa|entropy|token|pass(?:word|wd|phrase|code)|pwd|pin(?:code)?|otp|totp|mfa|authorization|cookie|secret|session|credential|nonce|bearer|jwt|oauth|csrf|xsrf|signature|response|verifier|assertion|attestation|digest|proof|magic[-_ ]?link|signed[-_ ]?url|presigned[-_ ]?url|(?:reset|invite)[-_ ]?link)[A-Za-z0-9]*)((?:["':=\s\-/._|#@+(\[{<>\u2236\u02d0\ua789]+|[,;](?!\s))(?:(?:is|was)["':=\s]+|(?:->|=>)\s*)?)(?!\[?redacted\])[^\s"',}]+/gi,
      '$1$2[redacted]').slice(0, 500)
  // Stored errors cap at 100; the count never does, so the
  // skeleton's errorCount is the session's real total.
  let totalErrors = 0
  const pushError = message => {
    totalErrors += 1
    if (report.errors.length >= 100) { report.truncated = true; return }
    report.errors.push({ t: at(), message: redact(message) })
  }
  const text = selector =>
    redact(document.querySelector(selector)?.textContent.trim() || null)
  const present = selector => Boolean(document.querySelector(selector))
  const count = selector => document.querySelectorAll(selector).length
  const enabled = selector => {
    const el = document.querySelector(selector)
    return el ? !el.disabled : null
  }

  const snapshot = () => {
    const follow = document.querySelector('.twitchFollow button')
    return {
      // Path only: the query can name the channel, and nothing
      // in it is needed to prove the account state.
      hash: redact(location.hash.split('?')[0].slice(0, 200)),
      signedIn: present('.twitchAccountName'),
      signedOut: present('.twitchAccountSignedOut'),
      signInCodePending: present('.twitchAccountPending'),
      signInNotWired: present('.twitchAccountNotWired'),
      accountButtonEnabled: enabled('.twitchAccount button'),
      chatPresent: present('.twitchChat'),
      chatStatus: text('.twitchChatStatus'),
      chatError: text('.twitchChatError'),
      chatMessages: count('.twitchChatMessage'),
      chatComposerEnabled: enabled('.twitchChatComposer input'),
      chatSendEnabled: enabled('.twitchChatComposer button'),
      rewardsPresent: present('.twitchRewards'),
      rewardsBalanceShown: present('.twitchRewardsBalance'),
      rewardsEmpty: text('.twitchRewardsEmpty'),
      rewards: count('.twitchReward'),
      redeemEnabled: [...document.querySelectorAll('.twitchReward button')]
        .filter(button => !button.disabled).length,
      followPresent: Boolean(follow),
      followPressed: follow
        ? follow.getAttribute('aria-pressed') === 'true' : null,
      followEnabled: follow ? !follow.disabled : null,
      followNote: text('.twitchFollowNote')
    }
  }

  // Which account control the human used, by category only. The
  // click itself proves nothing succeeded; the state snapshots
  // around it (signed in, message count, redeemable count,
  // pressed state) are the evidence. The baseline state at the
  // click moment stays internal (parallel to report.clicks):
  // event times are tenth-second, too coarse to order a click
  // against the event that confirms it.
  const clickBaselines = []
  document.addEventListener('click', event => {
    const button = event.target?.closest?.(
      '.twitchAccount button, .twitchChatComposer button, ' +
      '.twitchReward button, .twitchFollow button')
    if (!button) return
    const kind = button.closest('.twitchAccount') ? 'account'
      : button.closest('.twitchChatComposer') ? 'chat-send'
        : button.closest('.twitchReward') ? 'redeem' : 'follow'
    if (report.clicks.length < 100) {
      report.clicks.push({ t: at(), kind, disabled: Boolean(button.disabled) })
      clickBaselines.push(
        { events: report.events.length, state: snapshot() })
    } else report.truncated = true
  }, true)

  addEventListener('error', e => pushError(String(e.message || e.type)))
  addEventListener('unhandledrejection', e =>
    pushError(String(e.reason?.message || e.reason)))
  document.addEventListener('securitypolicyviolation', e =>
    pushError(`CSP ${e.violatedDirective} ${e.blockedURI}`))

  let lastSignature = null
  const record = () => {
    const snap = snapshot()
    const signature = JSON.stringify(snap)
    if (signature === lastSignature) return
    lastSignature = signature
    if (report.events.length >= 300) {
      report.truncated = true
      return
    }
    report.events.push({ t: at(), ...snap })
    console.log('[twitch-account] signedIn', snap.signedIn,
      'chatMessages', snap.chatMessages,
      'redeemEnabled', snap.redeemEnabled,
      'followPressed', snap.followPressed)
  }
  const timer = setInterval(record, 500)
  record()

  // Recorder snapshot skeleton: statuses from state alone, ids
  // as empty placeholders. A section only claims its success
  // status when the recorded state brackets the human's click
  // (message count up after send, redeemable count down after
  // redeem, pressed state seen, signed-in state seen); anything
  // else stays a non-success status the recorder will not pass,
  // however the placeholders are filled.
  const clicked = kind =>
    report.clicks.some(c => c.kind === kind && !c.disabled)
  // Any enabled click of the kind can be the one the state
  // confirms: a first send that failed and a second that
  // landed is still a sent session.
  const bracketed = (kind, key, confirms) =>
    report.clicks.some((click, index) => {
      if (click.kind !== kind || click.disabled) return false
      const { events, state } = clickBaselines[index]
      return report.events.slice(events)
        .some(event => confirms(state[key], event[key]))
    })
  // Sign-in status from the last event that showed an account
  // state at all: signing in and later signing out (or back
  // to a pending code) is not a signed-in session, however
  // clean the earlier state read. Navigating to a page with
  // no account element shows none of them and changes nothing.
  const accountStatus = () => {
    // Signed in from the first recorded state is state the
    // session inherited, not its device-code sign-in (the
    // follow section's already-following, for sign-in): only
    // a signed-in state reached from a signed-out, pending,
    // or not-wired one claims the sign-in.
    let bracketedSignIn = false
    let previous = null
    let last = 'signed-out'
    for (const event of report.events) {
      const state = event.signedIn ? 'signed-in'
        : event.signInCodePending ? 'code-pending'
          : event.signInNotWired ? 'not-wired'
            : event.signedOut ? 'signed-out' : null
      if (state === null) continue
      if (state === 'signed-in' && previous !== null &&
          previous !== 'signed-in') bracketedSignIn = true
      if (state !== 'signed-in') bracketedSignIn = false
      previous = state
      last = state
    }
    return last === 'signed-in' && !bracketedSignIn
      ? 'already-signed-in'
      : last
  }
  // A follow bracketed by unpressed -> pressed, then undone
  // (pressed false again), is not a following session.
  const followConfirmed = () =>
    report.clicks.some((click, index) => {
      if (click.kind !== 'follow' || click.disabled) return false
      const { events, state } = clickBaselines[index]
      if (state.followPressed === true) return false
      const confirm = report.events
        .findIndex((event, i) =>
          i >= events && event.followPressed === true)
      return confirm !== -1 &&
        !report.events.slice(confirm + 1)
          .some(event => event.followPressed === false)
    })
  const skeleton = () => ({
    live: true,
    capturedAt: new Date().toISOString(),
    // The skeleton carries the session's own blemishes, so
    // saving it alone cannot launder an errored or truncated
    // session into a clean pass once ids are filled. A chat
    // error still on screen at finish is one of them.
    ...(totalErrors || report.events.at(-1)?.chatError
      ? {
          errorCount: totalErrors +
            (report.events.at(-1)?.chatError ? 1 : 0)
        }
      : {}),
    ...(report.truncated ? { truncated: true } : {}),
    note: 'Fill each empty id from the screen only if it is ' +
      'shown; leave it empty otherwise. Never add a credential, ' +
      'sign-in code, account name, or chat text.',
    signIn: {
      method: 'device-code',
      status: accountStatus(),
      user: { id: '' }
    },
    chat: {
      status: bracketed('chat-send', 'chatMessages', (a, b) => b > a)
        ? 'sent'
        : clicked('chat-send') ? 'send-not-confirmed' : 'not-attempted',
      messages: [{ id: '' }]
    },
    redeem: {
      status: bracketed('redeem', 'redeemEnabled', (a, b) => b < a)
        ? 'redeemed'
        : clicked('redeem') ? 'redeem-not-confirmed' : 'not-attempted',
      redemptions: [{ id: '' }]
    },
    follow: {
      // Pressed alone is not the session's doing: a channel
      // already followed before the session reads the same.
      // Only a click bracketed by unpressed -> pressed claims
      // the follow; already-following stays a non-success
      // status the recorder will not pass.
      status: followConfirmed()
        ? 'following'
        : report.events.some(e => e.followPressed === true)
          ? 'already-following'
          : clicked('follow') ? 'not-following' : 'not-attempted',
      follows: [{ id: '' }]
    }
  })

  report.finish = () => {
    clearInterval(timer)
    record()
    report.recorderSnapshot = skeleton()
    console.log('[twitch-account] done; save this JSON as ' +
      'twitch-account-console.json')
    console.log(JSON.stringify(report, null, 2))
    console.log('[twitch-account] recorder snapshot skeleton; ' +
      'save this JSON as twitch-account-snapshot.json and fill ' +
      'the empty ids from the screen (empty stays manual-pending)')
    console.log(JSON.stringify(report.recorderSnapshot, null, 2))
    return report
  }
  return 'recording Twitch account state only (no token, code, ' +
    'account name, or chat text); sign in by hand, then chat, ' +
    'redeem, follow, then __twitchAccountDesktop.finish()'
})()
