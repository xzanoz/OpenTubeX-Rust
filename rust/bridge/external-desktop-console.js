// Paste into the shell devtools console (debug build only: the
// release build has no devtools menu) for the P0-5 external/Twitch
// desktop render session. It walks every external platform the
// "Platform lain" menu offers, in the platform metadata's order:
// the landing page (#/platform/<id>, which must state watching
// needs no account), then the page its open button leads to
// (#/twitch for Twitch, #/external-home?platform=<id> for the
// rest). Each step waits for the screen to settle (cards, empty,
// or an error alert; 30 s at most) and records what rendered:
// heading, card count, load-more presence, search box, and the
// error or empty text. A platform that answers with a
// challenge or an error is recorded as exactly that, never
// rounded up to rendered.
//
// After the walk it keeps recording: open one card per platform,
// press play, and let it run; media pages (.externalMediaPage)
// and played seconds from the media clock (<video>, or <audio>
// for SoundCloud tracks) are appended as they
// are seen (played seconds advance no faster than the
// playback rate, so a seek is not watching), and a search
// submitted by hand is snapshotted the
// same way. Call __externalDesktop.finish() at the end and save
// the printed JSON as external-console.json next to the session
// logs. Do not sign in anywhere: watching needs no account, and
// Twitch chat send, rewards, and follow are account features
// outside this anonymous session. The "Platform lain" menu click
// itself is a human checklist item; this snippet navigates by
// hash to the same destinations the menu lands on and says so in
// the report. It reads no token, cookie, or storage; free text
// it keeps (heading, empty, alert, errors) is redacted for
// anything token-shaped first and bounded (500 chars; at most
// 100 errors, 300 manual steps, 100 media entries, past which
// truncated is set; errors past the cap still count, so an
// error flood cannot exhaust the rendered veto, and a media
// entry carries its own page-error count), and hashes are
// recorded without
// their query string, which can name the item or carry a
// credential. The verdict is always manual-pending: a human
// closes the session, not this.
(() => {
  if (window.__externalDesktop) return 'already recording'
  // Platform ids in PLATFORM_METADATA order
  // (rust/crates/opentubex-core/src/find_platform_by_host.rs);
  // external-desktop.test.mjs fails if this list drifts from it.
  const platforms = [
    'twitch', 'soundcloud', 'odysee', 'rumble',
    'dailymotion', 'bilibili', 'mediaccc', 'peertube'
  ]
  const steps = platforms.flatMap(id => [
    { platform: id, page: 'landing', hash: `#/platform/${id}` },
    {
      platform: id,
      page: id === 'twitch' ? 'twitch' : 'home',
      hash: id === 'twitch' ? '#/twitch' : `#/external-home?platform=${id}`
    }
  ])
  const started = Date.now()
  const at = () => Math.round((Date.now() - started) / 100) / 10
  const report = {
    kind: 'opentubex-external-desktop-session',
    anonymous: true,
    passed: false,
    verdict: 'manual-pending',
    menu: 'not-observed (human checklist: open "Platform lain" by hand)',
    walkComplete: false,
    truncated: false,
    steps: [],
    media: [],
    errors: []
  }
  window.__externalDesktop = report

  // Same belt and braces as the Twitch account recorder: a kept
  // error or alert line must not smuggle a credential into the
  // evidence. Bearer/Basic first, so the authorization pattern
  // cannot eat the scheme word and leave the credential behind.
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
  // Errors are capped like every other kept list: a page error
  // loop must not grow the evidence without bound.
  // Stored errors cap at 100; the count never does. The
  // rendered veto compares counts, so a flood past the cap
  // cannot make later errors invisible to it.
  let totalErrors = 0
  const pushError = message => {
    totalErrors += 1
    if (report.errors.length >= 100) { report.truncated = true; return }
    report.errors.push({ t: at(), message: redact(message) })
  }
  // Recorded hash is the path only; the full hash stays internal
  // for step matching, where the platform query matters.
  const recordedHash = hash =>
    redact(hash.split('?')[0].slice(0, 200))

  addEventListener('error', e => pushError(String(e.message || e.type)))
  addEventListener('unhandledrejection', e =>
    pushError(String(e.reason?.message || e.reason)))
  document.addEventListener('securitypolicyviolation', e =>
    pushError(`CSP ${e.violatedDirective} ${e.blockedURI}`))

  const text = selector =>
    redact(document.querySelector(selector)?.textContent.trim() || null)
  const snapshot = () => {
    const home = document.querySelector('.externalHomePage')
    const loadMore = document.querySelector('.externalLoadMore')
    return {
      hash: location.hash,
      heading: text('.platform-page h1') || text('.externalHomePage h2') ||
        text('.twitchPage h2') || text('.externalMediaPage h2'),
      noAccountNote: (text('.platform-note') || '')
        .includes('Watching needs no account') || null,
      // Dataset values are app enums; only that shape is kept,
      // anything else is dropped rather than echoed.
      homeState: /^[a-z][a-z-]{0,31}$/.test(home?.dataset.state ?? '')
        ? home.dataset.state : null,
      homeMode: /^[a-z][a-z-]{0,31}$/.test(home?.dataset.mode ?? '')
        ? home.dataset.mode : null,
      cards: document.querySelectorAll('.externalItemCard').length,
      searchBox: Boolean(document.querySelector(
        '.externalHomeSearch input, .twitchSearch input')),
      loadMore: loadMore ? !loadMore.disabled : null,
      empty: text('.externalEmpty'),
      alert: text('.externalStatus[role="alert"]') ||
        text('.externalLoadMoreError') || text('.externalPlayError'),
      // aria-busy, not role=status: a ready Rumble channel
      // keeps a role=status line ("Rumble page loaded.").
      loading: Boolean(document.querySelector(
        '.externalHomePage[aria-busy="true"], ' +
        '.twitchPage[aria-busy="true"], ' +
        '.externalCardList[aria-busy="true"], ' +
        '.externalChannelPage[aria-busy="true"]')) ||
        home?.dataset.state === 'loading'
    }
  }
  // Settled is page-specific, so the previous screen's DOM cannot
  // settle the next step before it renders: a landing settles on
  // its no-account note, a home/Twitch page on cards, empty, or
  // an alert (the landing note still on screen settles neither).
  // An empty list settles but is not rendered: a challenge or
  // error swallowed into an empty list must not read as a list.
  const settled = (page, snap) => !snap.loading && (page === 'landing'
    ? Boolean(snap.alert || snap.noAccountNote)
    : Boolean(snap.cards > 0 || snap.empty || snap.alert ||
        (page === 'manual' && snap.noAccountNote)))
  // Cards beside an empty or error body state are two screens
  // mixed (stale DOM), not a rendered list.
  const rendered = (page, snap) => !snap.alert && !snap.empty &&
    snap.homeState !== 'error' && snap.homeState !== 'empty' &&
    (page === 'landing'
    ? Boolean(snap.noAccountNote)
    : snap.cards > 0 || (page === 'manual' && Boolean(snap.noAccountNote)))

  let stepIndex = -1
  let stepStarted = 0
  let lastHash = null
  let lastSignature = null
  let media = null
  let mediaHash = null
  let lastTime = null
  let lastTickAt = null
  // Errors recorded while a step was on screen veto that
  // step's rendered claim, however many cards it shows.
  let errorsAtLastRecord = 0
  let errorsAtMediaStart = 0
  const advance = snap => {
    stepIndex += 1
    if (stepIndex >= steps.length) {
      report.walkComplete = true
      // Baseline for manual snapshots: the last walked screen
      // itself is not recorded twice, but a load-more on it is.
      if (snap) {
        lastHash = snap.hash
        lastSignature = [snap.hash, snap.cards, snap.alert, snap.empty,
          snap.heading, snap.homeState, snap.loadMore, snap.searchBox,
          snap.noAccountNote].join('|')
      }
      console.log('[external-desktop] list walk done; open one card ' +
        'per platform, press play, then __externalDesktop.finish()')
      return
    }
    stepStarted = Date.now()
    location.hash = steps[stepIndex].hash
    console.log('[external-desktop] step', steps[stepIndex].platform,
      steps[stepIndex].page, steps[stepIndex].hash)
  }
  report.finish = () => {
    clearInterval(timer)
    console.log('[external-desktop] done; save this JSON as ' +
      'external-console.json')
    console.log(JSON.stringify(report, null, 2))
    return report
  }
  const timer = setInterval(() => {
    const tickAt = Date.now()
    const elapsed = lastTickAt === null
      ? 0.5 : (tickAt - lastTickAt) / 1000
    lastTickAt = tickAt
    const snap = snapshot()
    // Media the human opened by hand, on any platform.
    if (document.querySelector('.externalMediaPage')) {
      if (!media || mediaHash !== snap.hash) {
        mediaHash = snap.hash
        media = {
          t: at(), hash: recordedHash(snap.hash), heading: snap.heading,
          platform: text('.externalMediaPage .externalPlatform'),
          playButton: Boolean(document.querySelector('.externalPlayButton')),
          // An embed iframe (Twitch) exposes no clock to this
          // page, so playedSeconds stays 0 for it and the human
          // record of moving picture is the evidence.
          embedFrame: false,
          playedSeconds: 0, alert: snap.alert, pageErrors: 0
        }
        errorsAtMediaStart = totalErrors
        if (report.media.length < 100) report.media.push(media)
        else report.truncated = true
        lastTime = null
      }
      media.alert = snap.alert
      media.pageErrors = totalErrors - errorsAtMediaStart
      media.embedFrame = Boolean(
        document.querySelector('.externalEmbedFrame'))
      const mediaEl = document.querySelector('video, audio')
      if (mediaEl && !mediaEl.paused && lastTime != null) {
        const delta = mediaEl.currentTime - lastTime
        // Played seconds advance at the playback rate, not
        // faster: a seek forward is not watching, however
        // small each jump is kept.
        const rate = mediaEl.playbackRate > 0 ? mediaEl.playbackRate : 1
        if (delta > 0 && delta <= elapsed * rate + 0.75) {
          media.playedSeconds += delta
        }
      }
      lastTime = mediaEl?.currentTime ?? null
    } else {
      media = null
      mediaHash = null
      lastTime = null
    }
    if (stepIndex >= 0 && stepIndex < steps.length) {
      const step = steps[stepIndex]
      if (snap.hash !== step.hash) return
      const timedOut = Date.now() - stepStarted > 30000
      if (!settled(step.page, snap) && !timedOut) return
      report.steps.push({
        t: at(), ...step, timedOut, ...snap,
        hash: recordedHash(snap.hash),
        rendered: !timedOut &&
          totalErrors === errorsAtLastRecord &&
          rendered(step.page, snap)
      })
      errorsAtLastRecord = totalErrors
      console.log('[external-desktop] recorded', step.platform,
        step.page, 'cards', snap.cards,
        snap.alert ? `alert: ${snap.alert}` : '')
      advance(snap)
      return
    }
    // After the walk, snapshot settled screens the human reaches
    // by hand (a submitted search, a channel page) once each.
    if (stepIndex >= steps.length && settled('manual', snap) &&
        !document.querySelector('.externalMediaPage')) {
      const signature = [snap.hash, snap.cards, snap.alert, snap.empty,
        snap.heading, snap.homeState, snap.loadMore, snap.searchBox,
        snap.noAccountNote].join('|')
      if (signature !== lastSignature) {
        lastSignature = signature
        lastHash = snap.hash
        if (report.steps.length >= 300) { report.truncated = true; return }
        report.steps.push({
          t: at(), platform: null, page: 'manual', timedOut: false,
          ...snap, hash: recordedHash(snap.hash),
          rendered: totalErrors === errorsAtLastRecord &&
            rendered('manual', snap)
        })
        errorsAtLastRecord = totalErrors
      }
    }
  }, 500)
  advance()
  return 'recording: list walk runs itself; do not sign in; ' +
    'then open one card per platform and press play'
})()
