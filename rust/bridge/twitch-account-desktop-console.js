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
// by label or value). Error and note text is kept, with anything
// token-shaped redacted first. The hash is recorded without its
// query string. The verdict is always manual-pending: a human
// closes the session, not this. Call
// __twitchAccountDesktop.finish() at the end and save the printed
// JSON as twitch-account-console.json next to the session logs.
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
  // Bearer first: otherwise the authorization pattern eats the
  // word Bearer as its value and leaves the token behind.
  const redact = value => value == null ? null : value
    .replace(/\bBearer\s+[A-Za-z0-9._-]+/gi, 'Bearer [redacted]')
    .replace(/oauth:[A-Za-z0-9_-]+/gi, 'oauth:[redacted]')
    .replace(/\b(access_token|refresh_token|id_token|token|password|authorization)(["' :=]+)[^\s"',}]+/gi,
      '$1$2[redacted]')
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
      hash: location.hash.split('?')[0],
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
  // pressed state) are the evidence.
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
    }
  }, true)

  addEventListener('error', e =>
    report.errors.push({ t: at(), message: redact(String(e.message || e.type)) }))
  addEventListener('unhandledrejection', e =>
    report.errors.push({
      t: at(), message: redact(String(e.reason?.message || e.reason))
    }))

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
  report.finish = () => {
    clearInterval(timer)
    record()
    console.log('[twitch-account] done; save this JSON as ' +
      'twitch-account-console.json')
    console.log(JSON.stringify(report, null, 2))
    return report
  }
  return 'recording Twitch account state only (no token, code, ' +
    'account name, or chat text); sign in by hand, then chat, ' +
    'redeem, follow, then __twitchAccountDesktop.finish()'
})()
