// Offline tests for the optional Twitch account desktop session:
// desktop-session.sh --twitch-account (dry-run plan and the shell
// redactor) and twitch-account-desktop-console.js driven against
// a fake DOM. No network, no account, and neither piece may claim
// a pass or record a credential: the live run stays a human
// checklist, and watching needs no account.

import assert from 'node:assert/strict'
import { spawnSync } from 'node:child_process'
import { readFileSync } from 'node:fs'
import { dirname, join } from 'node:path'
import test from 'node:test'
import { fileURLToPath } from 'node:url'
import vm from 'node:vm'

import { recordTwitchAccountEvidence } from './twitch-account-recorder.mjs'

const dir = dirname(fileURLToPath(import.meta.url))
const repo = join(dir, '..', '..')
const snippet = readFileSync(
  join(dir, 'twitch-account-desktop-console.js'), 'utf8')
const shell = readFileSync(join(dir, 'desktop-session.sh'), 'utf8')

test('snippet selectors exist in the Rust screen it observes', () => {
  const screen = readFileSync(join(repo,
    'rust/crates/opentubex-web/src/screens/external.rs'), 'utf8')
  for (const cls of [
    'twitchAccount', 'twitchAccountName', 'twitchAccountSignedOut',
    'twitchAccountPending', 'twitchAccountNotWired', 'twitchChat',
    'twitchChatStatus', 'twitchChatError', 'twitchChatMessage',
    'twitchChatComposer', 'twitchRewards', 'twitchRewardsBalance',
    'twitchRewardsEmpty', 'twitchReward', 'twitchFollow',
    'twitchFollowNote'
  ]) {
    assert.ok(screen.includes(cls), `${cls} missing from Rust screen`)
    assert.ok(snippet.includes(cls), `${cls} unused by snippet`)
  }
  // The recorder reads no credential surface and claims no pass.
  assert.ok(!/localStorage|sessionStorage|document\.cookie/.test(snippet))
  assert.match(snippet, /tokenRecorded: false/)
  assert.match(snippet, /passed: false/)
  assert.match(snippet, /manual-pending/)
})

test('desktop-session --twitch-account dry-run plan, exclusions', () => {
  const run = spawnSync('sh',
    [join(dir, 'desktop-session.sh'), '--dry-run', '--twitch-account'],
    { encoding: 'utf8' })
  assert.equal(run.status, 0, run.stderr)
  assert.match(run.stdout, /Twitch account \(optional sign-in/)
  assert.match(run.stdout, /watching needs no account/)
  assert.match(run.stdout, /profile deleted on exit/)
  assert.match(run.stdout, /manual-pending/)
  assert.ok(!/passed: true/.test(run.stdout))
  // The session closes the chain: it runs the recorder over the
  // saved skeleton and records the evidence verdict.
  assert.match(run.stdout, /twitch-account-snapshot\.json/)
  assert.match(run.stdout, /twitch-account-evidence\.json/)
  assert.match(shell, /twitch-account-recorder\.mjs" "\$snapshot"/)
  assert.match(shell, /empty identity placeholders are not evidence/)
  // Separate sessions, and no VIDEO_ID: both refused, exit 2.
  for (const args of [
    ['--twitch-account', '--external'],
    ['--twitch-account', 'abcdefghijk']
  ]) {
    const bad = spawnSync('sh',
      [join(dir, 'desktop-session.sh'), ...args], { encoding: 'utf8' })
    assert.equal(bad.status, 2, args.join(' '))
  }
  // The anonymous external session plan is unchanged.
  const external = spawnSync('sh',
    [join(dir, 'desktop-session.sh'), '--dry-run', '--external'],
    { encoding: 'utf8' })
  assert.equal(external.status, 0, external.stderr)
  assert.match(external.stdout, /anonymous, no sign-in/)
})

test('shell redactor strips token-shaped app output', () => {
  const pattern = shell.match(/^redact='(.*)'$/m)[1]
    .replaceAll(`'"'"'`, `'`)
  const input = 'oauth:abc123 token=sekret "access_token": "sekret2" ' +
    'Authorization: Bearer abc.def Authorization: Basic dXNlcjpwYXNz ' +
    'ACCESS_TOKEN=sekret3 ' +
    'password=hunter2 secret=sekret4 cookie=sekret5 session=sekret6 ' +
    'password is hunter2 password is: hunter3 token: is sekret9 ' +
    'secret key is sekret10 private key: sekret11 client id: sekret12 ' +
    'client_id=sekret8 device_code=ABCD-EFGH device code: WXYZ-1234 ' +
    'api_key=sekret7 api key: sekret13 ' +
    'https://user:planted-urlpass@example.invalid/x ' +
    'eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxIn0.planted-jwt-sig ' +
    'Authorization: Token planted-auth-token ' +
    'Cookie: a=planted-cookie-a; b=planted-cookie-b ' +
    'https://example.invalid/?code=planted-code&key=planted-key' +
    '&sig=planted-sig&next=/home nonce=planted-nonce ' +
    'twitch chat error'
  const run = spawnSync('sed', ['-E', pattern],
    { input, encoding: 'utf8' })
  assert.equal(run.status, 0, run.stderr)
  for (const secret of [
    'abc123', 'sekret', 'sekret2', 'abc.def', 'dXNlcjpwYXNz', 'sekret3',
    'hunter2', 'hunter3', 'sekret9', 'sekret10', 'sekret11', 'sekret12',
    'sekret4', 'sekret5', 'sekret6', 'ABCD-EFGH', 'WXYZ-1234',
    'sekret7', 'sekret13', 'sekret8', 'planted-urlpass',
    'planted-jwt-sig', 'planted-auth-token', 'planted-cookie-a',
    'planted-cookie-b', 'planted-code', 'planted-key',
    'planted-sig', 'planted-nonce'
  ]) {
    assert.ok(!run.stdout.includes(secret), `${secret} survived redaction`)
  }
  assert.match(run.stdout, /twitch chat error/)
  // Non-secret query parameters survive the query redaction.
  assert.match(run.stdout, /next=\/home/)
})

// Fake DOM: one mutable scene; buttons know their section so the
// click classifier can be driven the way a human drives it.
function runSnippet (initialScene = {}) {
  let tick = null
  let click = null
  const scene = {
    signedIn: false, pending: false, notWired: false,
    accountDisabled: false, chat: false, chatError: null,
    messages: 0, composerDisabled: true, rewards: false,
    balance: false, redeemButtons: [], follow: false,
    followPressed: false, followDisabled: false,
    ...initialScene
  }
  const button = (kind, disabled = false) => ({
    disabled,
    getAttribute: name => name === 'aria-pressed'
      ? String(scene.followPressed) : null,
    closest: selector => selector.includes(kind) ||
      selector.includes('button') ? (selector.includes('button') &&
        selector.includes(',') ? button(kind, disabled) : {}) : null
  })
  const el = (textContent = '', extra = {}) => ({ textContent, ...extra })
  const document = {
    addEventListener (name, handler) {
      if (name === 'click') click = handler
      else documentListeners[name] = handler
    },
    querySelector (selector) {
      switch (selector) {
        case '.twitchAccountName':
          return scene.signedIn
            ? el('Signed in to Twitch as SecretName') : null
        case '.twitchAccountSignedOut':
          return scene.signedIn ? null : el('Signed out of Twitch.')
        case '.twitchAccountPending':
          return scene.pending
            ? el('Enter this code at https://example.invalid: ABCD-EFGH')
            : null
        case '.twitchAccountNotWired':
          return scene.notWired ? el('not wired') : null
        case '.twitchAccount button':
          return button('twitchAccount', scene.accountDisabled)
        case '.twitchChat': return scene.chat ? el() : null
        case '.twitchChatStatus': return null
        case '.twitchChatError':
          return scene.chatError ? el(scene.chatError) : null
        case '.twitchChatComposer input':
          return scene.chat
            ? el('', { disabled: scene.composerDisabled }) : null
        case '.twitchChatComposer button':
          return scene.chat
            ? button('twitchChatComposer', scene.composerDisabled) : null
        case '.twitchRewards': return scene.rewards ? el() : null
        case '.twitchRewardsBalance':
          return scene.balance ? el('Points: 12345') : null
        case '.twitchRewardsEmpty': return null
        case '.twitchFollow button':
          return scene.follow
            ? button('twitchFollow', scene.followDisabled) : null
        case '.twitchFollowNote': return null
        default: return null
      }
    },
    querySelectorAll (selector) {
      if (selector === '.twitchChatMessage') {
        return Array.from({ length: scene.messages },
          () => el('someone: secret chat text'))
      }
      if (selector === '.twitchReward') {
        return Array.from({ length: scene.redeemButtons.length },
          () => el())
      }
      if (selector === '.twitchReward button') {
        return scene.redeemButtons.map(
          disabled => button('twitchReward', disabled))
      }
      return []
    }
  }
  const listeners = {}
  const documentListeners = {}
  const context = {
    console: { log () {} },
    document,
    location: { hash: '#/twitch' },
    addEventListener (name, handler) { listeners[name] = handler },
    setInterval: callback => { tick = callback; return 1 },
    clearInterval () {}
  }
  context.window = context
  vm.createContext(context)
  const greeting = vm.runInContext(snippet, context)
  return {
    context, scene, greeting, listeners, documentListeners,
    tick: () => tick(),
    clickKind: kind => click({ target: button(kind) })
  }
}

test('recorder tracks sign-in/chat/redeem/follow state, no secrets', () => {
  const { context, scene, greeting, tick, clickKind } = runSnippet()
  assert.match(greeting, /no token/)
  const report = context.__twitchAccountDesktop
  assert.equal(report.events.length, 1)
  assert.equal(report.events[0].signedOut, true)
  assert.equal(report.events[0].signedIn, false)

  // Sign-in: code pending, then signed in. Neither the code nor
  // the account name may enter the report.
  clickKind('twitchAccount')
  scene.pending = true
  tick()
  scene.pending = false
  scene.signedIn = true
  tick()

  // Live channel: chat arrives, composer enabled, one send.
  context.location.hash =
    '#/external-media?url=https%3A%2F%2Fwww.twitch.tv%2Fsomeone'
  Object.assign(scene, {
    chat: true, messages: 2, composerDisabled: false,
    rewards: true, balance: true, redeemButtons: [false, true],
    follow: true
  })
  tick()
  clickKind('twitchChatComposer')
  scene.messages = 3
  tick()

  // Redeem the enabled reward; it stops being redeemable.
  clickKind('twitchReward')
  scene.redeemButtons = [true, true]
  tick()

  // Follow flips the pressed state.
  clickKind('twitchFollow')
  scene.followPressed = true
  tick()

  // An error line carrying credentials is redacted, not kept raw.
  scene.chatError = 'failed Authorization: Bearer abc.def Authorization: Basic dXNlcjpwYXNz token=xyz password is hunter2 client_id=sekret8 api key: sekret13 token: is sekret9 Authorization: Token planted-auth ' +
    'Cookie: a=x; b=planted-cookie nonce=planted-nonce ' +
    'https://user:planted-pass@example.invalid/?code=planted-code' +
    '&key=planted-key&sig=planted-sig ' +
    'eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxIn0.planted-jwt' +
    ' session_id=planted-session deviceCode=planted-device verification_code=planted-verification passwd=planted-passwd'
  tick()
  const errorEvent = report.events.at(-1)
  // The error clears before finish; one still on screen at
  // finish would ride into the skeleton as errorCount.
  scene.chatError = null
  tick()

  const done = report.finish()
  assert.deepEqual([...done.clicks.map(c => c.kind)],
    ['account', 'chat-send', 'redeem', 'follow'])
  const states = done.events
  assert.ok(states.some(e => e.signInCodePending))
  assert.ok(states.some(e => e.signedIn && e.chatMessages === 3 &&
    e.chatComposerEnabled && e.redeemEnabled === 1))
  assert.ok(states.some(e => e.redeemEnabled === 0 && e.rewards === 2))
  assert.equal(states.at(-1).followPressed, true)
  assert.equal(states.at(-1).hash, '#/external-media')
  assert.ok(!errorEvent.chatError.includes('abc.def'))
  assert.ok(!errorEvent.chatError.includes('xyz'))
  assert.ok(!errorEvent.chatError.includes('hunter2'))
  assert.ok(!errorEvent.chatError.includes('sekret8'))
  assert.ok(!errorEvent.chatError.includes('dXNlcjpwYXNz'))
  assert.ok(!errorEvent.chatError.includes('sekret13'))
  assert.ok(!errorEvent.chatError.includes('sekret9'))
  assert.ok(!errorEvent.chatError.includes('planted'))
  const json = JSON.stringify(done)
  for (const secret of [
    'SecretName', 'ABCD-EFGH', 'secret chat text', '12345', 'someone'
  ]) {
    assert.ok(!json.includes(secret), `${secret} leaked into report`)
  }
  assert.equal(done.passed, false)
  assert.equal(done.verdict, 'manual-pending')
  assert.equal(done.tokenRecorded, false)
  assert.equal(done.anonymous, false)

  // The recorder skeleton: state-derived success statuses, every
  // identity id an empty placeholder, no secret-shaped field.
  const skeleton = done.recorderSnapshot
  assert.equal(skeleton.live, true)
  assert.ok(!Number.isNaN(Date.parse(skeleton.capturedAt)))
  assert.deepEqual(
    [skeleton.signIn.method, skeleton.signIn.status,
      skeleton.chat.status, skeleton.redeem.status,
      skeleton.follow.status],
    ['device-code', 'signed-in', 'sent', 'redeemed', 'following'])
  assert.deepEqual(
    [skeleton.signIn.user.id, skeleton.chat.messages[0].id,
      skeleton.redeem.redemptions[0].id, skeleton.follow.follows[0].id],
    ['', '', '', ''])
  assert.ok(!/"(accessToken|refreshToken|token|secret|password|authorization|cookie|deviceCode|userCode)":/i
    .test(JSON.stringify(skeleton)))
  for (const secret of ['SecretName', 'ABCD-EFGH', 'secret chat text']) {
    assert.ok(!JSON.stringify(skeleton).includes(secret), secret)
  }

  // Chain closed honestly: the recorder over the untouched
  // skeleton (or the console JSON wrapping it) stays
  // manual-pending on the empty placeholders, and only a human
  // filling the ids from the screen can pass it.
  for (const input of [skeleton, done]) {
    const evidence = recordTwitchAccountEvidence(input)
    assert.deepEqual(
      [evidence.passed, evidence.verdict, evidence.secretsDropped],
      [false, 'manual-pending', 0])
    for (const section of Object.values(evidence.sections)) {
      assert.deepEqual([section.ok, section.reason],
        [false, 'identity placeholder empty'])
    }
  }
  const filled = structuredClone(skeleton)
  filled.signIn.user.id = '123'
  filled.chat.messages[0].id = 'msg-1'
  filled.redeem.redemptions[0].id = 'red-1'
  filled.follow.follows[0].id = '456'
  assert.equal(recordTwitchAccountEvidence(filled).passed, true)
})

test('skeleton claims no success the state did not bracket', () => {
  // Signed out, nothing clicked: no success status anywhere.
  const idle = runSnippet()
  const idleSkeleton = idle.context.__twitchAccountDesktop
    .finish().recorderSnapshot
  assert.deepEqual(
    [idleSkeleton.signIn.status, idleSkeleton.chat.status,
      idleSkeleton.redeem.status, idleSkeleton.follow.status],
    ['signed-out', 'not-attempted', 'not-attempted', 'not-attempted'])
  assert.equal(recordTwitchAccountEvidence(idleSkeleton).verdict,
    'manual-pending')

  // Clicks without the confirming state change stay unconfirmed,
  // and filling ids cannot pass a non-success status.
  const attempt = runSnippet()
  Object.assign(attempt.scene, {
    signedIn: true, chat: true, messages: 2, composerDisabled: false,
    rewards: true, redeemButtons: [false], follow: true
  })
  attempt.tick()
  attempt.clickKind('twitchChatComposer')
  attempt.clickKind('twitchReward')
  attempt.clickKind('twitchFollow')
  attempt.tick()
  const skeleton = attempt.context.__twitchAccountDesktop
    .finish().recorderSnapshot
  assert.deepEqual(
    [skeleton.chat.status, skeleton.redeem.status, skeleton.follow.status],
    ['send-not-confirmed', 'redeem-not-confirmed', 'not-following'])
  skeleton.signIn.user.id = '123'
  skeleton.chat.messages[0].id = 'msg-1'
  skeleton.redeem.redemptions[0].id = 'red-1'
  skeleton.follow.follows[0].id = '456'
  const evidence = recordTwitchAccountEvidence(skeleton)
  assert.deepEqual([evidence.passed, evidence.verdict],
    [false, 'manual-pending'])

  // Already following before the session is state, not the
  // session's follow: the skeleton must not claim it.
  const already = runSnippet()
  Object.assign(already.scene, { follow: true, followPressed: true })
  already.tick()
  const alreadySkeleton = already.context.__twitchAccountDesktop
    .finish().recorderSnapshot
  assert.equal(alreadySkeleton.follow.status, 'already-following')
})

test('error flood and long error text are bounded', () => {
  const { context, scene, tick, listeners } = runSnippet()
  const report = context.__twitchAccountDesktop
  for (let i = 0; i < 150; i++) {
    listeners.error({ message: `boom ${i} ${'x'.repeat(1000)}`, type: 'error' })
  }
  assert.equal(report.errors.length, 100)
  assert.equal(report.truncated, true)
  assert.ok(report.errors.every(e => e.message.length <= 500))

  Object.assign(scene, { chat: true, chatError: 'e'.repeat(1000) })
  tick()
  assert.equal(report.events.at(-1).chatError.length, 500)
  assert.equal(report.passed, false)
  const done = report.finish()
  // The skeleton carries the flood with it: filling its ids
  // cannot launder a truncated, errored session into a pass.
  // Every error counts, stored or past the cap, plus the
  // chat error still on screen.
  assert.equal(done.recorderSnapshot.errorCount, 151)
  assert.equal(done.recorderSnapshot.truncated, true)
  const filled = structuredClone(done.recorderSnapshot)
  filled.signIn.status = 'signed-in'
  filled.signIn.user.id = '123'
  filled.chat.status = 'sent'
  filled.chat.messages[0].id = 'msg-1'
  filled.redeem.status = 'redeemed'
  filled.redeem.redemptions[0].id = 'red-1'
  filled.follow.status = 'following'
  filled.follow.follows[0].id = '456'
  assert.equal(recordTwitchAccountEvidence(filled).passed, false)
})

test('later sign-out, unfollow, and final chat error do not pass', () => {
  const { context, scene, tick, clickKind } = runSnippet()
  Object.assign(scene, {
    signedIn: true, chat: true, messages: 1, composerDisabled: false,
    rewards: true, redeemButtons: [false], follow: true
  })
  tick()
  clickKind('twitchFollow')
  scene.followPressed = true
  tick()
  // Undone before finish: signed back out, unfollowed, and a
  // chat error (with a quoted secret) still on screen.
  scene.signedIn = false
  scene.followPressed = false
  scene.chatError = 'failed code: planted-bare ' +
    'password: "planted horse Bearer: planted-b'
  tick()
  const done = context.__twitchAccountDesktop.finish()
  const skeleton = done.recorderSnapshot
  assert.equal(skeleton.signIn.status, 'signed-out')
  assert.notEqual(skeleton.follow.status, 'following')
  assert.equal(skeleton.errorCount, 1)
  assert.ok(!JSON.stringify(done).includes('planted'))
  skeleton.signIn.user.id = '123'
  skeleton.chat.messages[0].id = 'msg-1'
  skeleton.redeem.redemptions[0].id = 'red-1'
  skeleton.follow.follows[0].id = '456'
  assert.equal(recordTwitchAccountEvidence(skeleton).passed, false)
})

test('already signed in, second clicks, CSP, and parity redaction', () => {
  // Signed in from the first recorded state is inherited
  // state, not this session's device-code sign-in.
  const already = runSnippet({ signedIn: true })
  const alreadySkeleton = already.context.__twitchAccountDesktop
    .finish().recorderSnapshot
  assert.equal(alreadySkeleton.signIn.status, 'already-signed-in')
  alreadySkeleton.signIn.user.id = '123'
  alreadySkeleton.chat.status = 'sent'
  alreadySkeleton.chat.messages[0].id = 'msg-1'
  alreadySkeleton.redeem.status = 'redeemed'
  alreadySkeleton.redeem.redemptions[0].id = 'red-1'
  alreadySkeleton.follow.status = 'following'
  alreadySkeleton.follow.follows[0].id = '456'
  assert.equal(
    recordTwitchAccountEvidence(alreadySkeleton).passed, false)

  // A first send/follow that did not land and a second that
  // did is still a sent/following session.
  const retry = runSnippet()
  Object.assign(retry.scene, {
    chat: true, messages: 2, composerDisabled: false,
    rewards: true, redeemButtons: [false], follow: true
  })
  retry.tick()
  retry.scene.signedIn = true
  retry.tick()
  retry.clickKind('twitchChatComposer')
  retry.tick()
  retry.clickKind('twitchChatComposer')
  retry.scene.messages = 3
  retry.tick()
  retry.clickKind('twitchFollow')
  retry.scene.followPressed = true
  retry.tick()
  retry.clickKind('twitchFollow')
  retry.scene.followPressed = false
  retry.tick()
  retry.clickKind('twitchFollow')
  retry.scene.followPressed = true
  retry.tick()
  const retrySkeleton = retry.context.__twitchAccountDesktop
    .finish().recorderSnapshot
  assert.deepEqual(
    [retrySkeleton.signIn.status, retrySkeleton.chat.status,
      retrySkeleton.follow.status],
    ['signed-in', 'sent', 'following'])

  // A CSP violation is a recorded error, and the account
  // console redacts the shapes the anonymous one does:
  // zero-width labels, oauth with punctuation, protocol-
  // relative userinfo, credential paths and query names,
  // stream keys, and secrets named in a sentence.
  const csp = runSnippet()
  csp.documentListeners.securitypolicyviolation({
    violatedDirective: 'connect-src',
    blockedURI: 'https://x.invalid/?token=planted-csp'
  })
  Object.assign(csp.scene, {
    chat: true,
    chatError: 'tok\u200ben=planted-zw tok\u200een=planted-lrm ' +
      'tok\u2066en=planted-iso tok\ufe0fen=planted-vs ' +
      'oauth:planted.oauth ' +
      '//user:planted-rel@x.invalid/ https://x.invalid/reset/planted-path ' +
      '?refresh_token=planted-query stream_key=planted-stream ' +
      'seed=planted-seed webhook=planted-hook ' +
      'live_123456_planted-live token%3Dplanted-pct'
  })
  csp.tick()
  // Backup/invite codes, a bare or suffixed sid, and Bilibili's
  // session cookies redact the same way; inside keeps its value.
  csp.scene.chatError =
    'backup_code=planted-backup backup_codes: planted-backups ' +
    'invite_code=planted-invite sid=planted-sid my_sid=planted-mysid ' +
    'connect.sid=planted-connect SESSDATA=planted-sess ' +
    'bili_jct=planted-jct "backup_codes":"planted-bq" ' +
    '"SESSDATA":"planted-sq" "sid":"planted-sidq" inside: keepme'
  csp.tick()
  const done = csp.context.__twitchAccountDesktop.finish()
  assert.equal(done.errors.length, 1)
  assert.equal(done.recorderSnapshot.errorCount, 2)
  assert.ok(!JSON.stringify(done).includes('planted'),
    JSON.stringify(done))
  assert.ok(JSON.stringify(done).includes('inside: keepme'),
    JSON.stringify(done))
})

test('fullwidth, entity, and hash secrets never reach the report', () => {
  const run = runSnippet()
  Object.assign(run.scene, {
    chat: true,
    chatError: 'ｔｏｋｅｎ：planted-fw Ｂｅａｒｅｒ planted-bearer ' +
      'token&#61;planted-entity hash: planted-hash ' +
      'token -> planted-arrow client.id=planted-dot ' +
      'token&#61planted-nosemi tok\u{e0100}en=planted-vs ' +
      't\u0301oken=planted-combining t\u00f3ken=planted-accent ' +
      '&#116;oken=planted-entity %74oken=planted-percent ' +
      '%2574oken=planted-double tok\\u0065n=planted-backslash ' +
      'code：planted-code hashtag: keepme'
  })
  run.tick()
  const json = JSON.stringify(run.context.__twitchAccountDesktop.finish())
  assert.ok(!json.includes('planted'), json)
  assert.ok(json.includes('hashtag: keepme'), json)
})

test('homoglyph, presentation, separator-split, and glued secrets never reach the report', () => {
  const run = runSnippet()
  Object.assign(run.scene, {
    chat: true,
    chatError: 't\u043eken=planted-1 tok-en=planted-2 ' +
      't o k e n: planted-4 hmac=planted-5 ' +
      'passkey=planted-6 salt: planted-7 ' +
      '2fa=planted-8 token/planted-9 ' +
      'token-planted-a token.planted-b ' +
      'token_planted-c token ( planted-d ) ' +
      'token . planted-3 token&sol;planted-e ' +
      '%25252574oken=planted-f %EF%BD%94oken=planted-g ' +
      'client+id=planted-h ' +
      '\u1d1b\u1d0f\u1d0b\u1d07\u0274=planted-smallcaps ' +
      '\u{1f143}\u{1f13e}\u{1f13a}\u{1f134}\u{1f13d}=planted-squared ' +
      '\u{1f163}\u{1f15e}\u{1f15a}\u{1f154}\u{1f15d}=planted-negcircled ' +
      '\u{1f1f9}\u{1f1f4}\u{1f1f0}\u{1f1ea}\u{1f1f3}=planted-regional ' +
      'hashtag: keepme saltwater=keepme ' +
      'author=keepme'
  })
  run.tick()
  const json = JSON.stringify(run.context.__twitchAccountDesktop.finish())
  assert.ok(!json.includes('planted'), json)
  assert.ok(json.includes('hashtag: keepme'), json)
  assert.ok(json.includes('saltwater=keepme'), json)
  assert.ok(json.includes('author=keepme'), json)
})

test('leetspeak and reversed secrets never reach the report', () => {
  const run = runSnippet()
  Object.assign(run.scene, {
    chat: true,
    chatError: 'Top 10 hits 2024 h264 author=keepme ' +
      't0k3n=planted-1 nekot=planted-2 ' +
      '53cr37=planted-5 terces=planted-6 ' +
      '4pi-k3y=planted-7 yek_ipa=planted-8 ' +
      't-0-k-e-n=planted-9 n-e-k-o-t=planted-a ' +
      'b34r3r planted-b reraeb planted-c ' +
      'p@ssw0rd=planted-3 drowssap=planted-4'
  })
  run.tick()
  const json = JSON.stringify(run.context.__twitchAccountDesktop.finish())
  assert.ok(!json.includes('planted'), json)
  assert.ok(json.includes('Top 10 hits 2024 h264'), json)
  assert.ok(json.includes('author=keepme'), json)
})
