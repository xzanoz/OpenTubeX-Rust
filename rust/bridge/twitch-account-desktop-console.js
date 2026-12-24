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
  // the scheme word and leaves the credential behind.
  const redact = value => value == null ? null : value.slice(0, 2000)
    .replace(/\b(Bearer|Basic)(?:\s*:\s*|\s+)[A-Za-z0-9._~+/=-]+/gi, '$1 [redacted]')
    .replace(/oauth:[A-Za-z0-9_-]+/gi, 'oauth:[redacted]')
    // The shapes the shell redactor in desktop-session.sh
    // already strips: a bare JWT, URL userinfo, an
    // Authorization scheme other than Bearer/Basic (the
    // pattern below would eat only the scheme word and leave
    // the credential), a whole Cookie header (every pair,
    // not only the first; both eat to end of line, since
    // stopping at a quote would expose a quoted secret
    // whose label was eaten), and credential query parameters.
    .replace(/\beyJ[A-Za-z0-9_-]+\.[A-Za-z0-9_-]+\.[A-Za-z0-9_-]+/g,
      '[redacted]')
    // A PEM block is a secret whole: header, body, and an
    // unterminated body alike, never only its first line.
    .replace(/-----BEGIN[^-]*-----[\s\S]*?(?:-----END[^-]*-----|$)/g,
      '[redacted]')
    .replace(/([A-Za-z][A-Za-z0-9+.-]*:\/\/)[^/@\s"]+@/g, '$1[redacted]@')
    .replace(/\b(authorization["' ]*[:=]["' ]*)(?!(?:Bearer|Basic)\b)[^\n\r]*/gi,
      '$1[redacted]')
    .replace(/\b(cookie["' ]*[:=]["' ]*)[^\n\r]*/gi,
      '$1[redacted]')
    .replace(/([?&](?:code|otp|sig|signature|auth|key)=)[^&\s"]+/gi,
      '$1[redacted]')
    // An unquoted passphrase or recovery phrase is spaces
    // and all: eating only its first word leaves the rest.
    // Quoted values are left to the quoted pattern below.
    .replace(/\b(pass(?:word|phrase))(["']?\s*(?:[:=]\s*|(?:is|was)\s+))(?!\s*["'])[^\n\r}]+/gi,
      '$1$2[redacted]')
    .replace(/\b((?:recovery|seed)[-_ ]phrase|mnemonic|private[-_ ]key)(?:["']?\s*(?:[:=]\s*|(?:is|was)\s+)|\s+)(?!\s*["'])[^\n\r}]+/gi,
      '$1 [redacted]')
    // Bare labels too: a device code reported as plain
    // "code:", "key:", "auth:", or "pass:" is still a
    // credential. Word-edged, so author/keyboard survive.
    .replace(/\b(code|key|auth|pass|mnemonic)(["']?\s*(?:[:=]\s*|(?:is|was)\s+))(["'])(?:(?!\3)[\s\S])*?(?:\3|$)/gi,
      '$1$2$3[redacted]$3')
    .replace(/\b(code|key|auth|pass|mnemonic)(["' :=]+(?:(?:is|was)["' :=]+)?)[^\s"',}]+/gi,
      '$1$2[redacted]')
    // A quoted secret value can contain spaces, and an
    // unterminated quote (or one past the kept-text cap)
    // must not leave its later words behind.
    .replace(/\b([\w-]*(?:api[-_ ]?key|client[-_ ]?id|(?:user|device|verification|auth|confirmation|security|recovery|login)[-_ ]?code|one[-_ ]?time[-_ ]?code|(?:recovery|seed)[-_ ]?phrase|secret[-_ ]?key|private[-_ ]?key|token|pass(?:word|wd|phrase|code)|pwd|pin(?:code)?|otp|totp|mfa|authorization|cookie|secret|session|credential|nonce|bearer|jwt|oauth|csrf|xsrf|signature|response)[\w-]*)(["']?\s*(?:[:=]\s*|(?:is|was)\s+))(["'])(?:(?!\3)[\s\S])*?(?:\3|$)/gi,
      '$1$2$3[redacted]$3')
    .replace(/\b([\w-]*(?:api[-_ ]?key|client[-_ ]?id|(?:user|device|verification|auth|confirmation|security|recovery|login)[-_ ]?code|one[-_ ]?time[-_ ]?code|(?:recovery|seed)[-_ ]?phrase|secret[-_ ]?key|private[-_ ]?key|token|pass(?:word|wd|phrase|code)|pwd|pin(?:code)?|otp|totp|mfa|authorization|cookie|secret|session|credential|nonce|bearer|jwt|oauth|csrf|xsrf|signature)[\w-]*)(["' :=]+(?:(?:is|was)["' :=]+)?)[^\s"',}]+/gi,
      '$1$2[redacted]').slice(0, 500)
  const pushError = message => {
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
  const bracketed = (kind, key, confirms) => {
    const index = report.clicks.findIndex(c => c.kind === kind && !c.disabled)
    if (index === -1) return false
    const { events, state } = clickBaselines[index]
    return report.events.slice(events)
      .some(event => confirms(state[key], event[key]))
  }
  // Sign-in status from the last event that showed an account
  // state at all: signing in and later signing out (or back
  // to a pending code) is not a signed-in session, however
  // clean the earlier state read. Navigating to a page with
  // no account element shows none of them and changes nothing.
  const accountStatus = () => {
    for (let i = report.events.length - 1; i >= 0; i--) {
      const event = report.events[i]
      if (event.signedIn) return 'signed-in'
      if (event.signInCodePending) return 'code-pending'
      if (event.signInNotWired) return 'not-wired'
      if (event.signedOut) return 'signed-out'
    }
    return 'signed-out'
  }
  // A follow bracketed by unpressed -> pressed, then undone
  // (pressed false again), is not a following session.
  const followConfirmed = () => {
    const index = report.clicks
      .findIndex(c => c.kind === 'follow' && !c.disabled)
    if (index === -1) return false
    const { events, state } = clickBaselines[index]
    if (state.followPressed === true) return false
    const confirm = report.events
      .findIndex((event, i) => i >= events && event.followPressed === true)
    return confirm !== -1 &&
      !report.events.slice(confirm + 1)
        .some(event => event.followPressed === false)
  }
  const skeleton = () => ({
    live: true,
    capturedAt: new Date().toISOString(),
    // The skeleton carries the session's own blemishes, so
    // saving it alone cannot launder an errored or truncated
    // session into a clean pass once ids are filled. A chat
    // error still on screen at finish is one of them.
    ...(report.errors.length || report.events.at(-1)?.chatError
      ? {
          errorCount: report.errors.length +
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
