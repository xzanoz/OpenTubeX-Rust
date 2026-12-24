// Offline tests for the P0-5 external/Twitch desktop render
// harness: desktop-session.sh --external (dry-run plan only) and
// external-desktop-console.js driven against a fake DOM. No
// network, no account, and neither piece may claim a pass: the
// live desktop run stays a human checklist.

import assert from 'node:assert/strict'
import { spawnSync } from 'node:child_process'
import { copyFileSync, mkdtempSync, readFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { dirname, join } from 'node:path'
import test from 'node:test'
import { fileURLToPath } from 'node:url'
import vm from 'node:vm'

import { parseArgs, platforms } from './external-platforms-harness.mjs'

const dir = dirname(fileURLToPath(import.meta.url))
const repo = join(dir, '..', '..')
const snippet = readFileSync(join(dir, 'external-desktop-console.js'), 'utf8')
const shell = readFileSync(join(dir, 'desktop-session.sh'), 'utf8')

function rustPlatformIds () {
  const source = readFileSync(join(repo,
    'rust/crates/opentubex-core/src/find_platform_by_host.rs'), 'utf8')
  const table = source.slice(source.indexOf('PLATFORM_METADATA'),
    source.indexOf('PLATFORM_ICONS'))
  return [...table.matchAll(/platform\(\s*"([a-z]+)"/g)].map(m => m[1])
}

test('platform list matches PLATFORM_METADATA in shell and snippet', () => {
  const ids = rustPlatformIds()
  assert.equal(ids.length, 8)
  const inSnippet = snippet.match(/const platforms = \[([\s\S]*?)\]/)[1]
  assert.deepEqual([...inSnippet.matchAll(/'([a-z]+)'/g)].map(m => m[1]), ids)
  const inShell = shell.match(/external_platforms='([^']+)'/)[1].split(' ')
  assert.deepEqual(inShell, ids)
})

test('snippet selectors exist in the Rust screens it observes', () => {
  const screens = [
    'rust/crates/opentubex-web/src/app.rs',
    'rust/crates/opentubex-web/src/screens/external.rs',
    'rust/crates/opentubex-web/src/screens/external_home.rs'
  ].map(path => readFileSync(join(repo, path), 'utf8')).join('\n')
  for (const cls of [
    'platform-page', 'platform-note', 'externalHomePage', 'twitchPage',
    'externalMediaPage', 'externalItemCard', 'externalLoadMore',
    'externalEmpty', 'externalStatus', 'externalLoadMoreError',
    'externalPlayError', 'externalHomeSearch', 'twitchSearch',
    'externalPlayButton', 'externalPlatform', 'externalEmbedFrame',
    'externalCardList', 'externalChannelPage'
  ]) {
    assert.ok(screens.includes(cls), `${cls} missing from Rust screens`)
    assert.ok(snippet.includes(cls), `${cls} unused by snippet`)
  }
  // Anonymous session: the recorder reads no credential surface.
  assert.ok(!/localStorage|sessionStorage|document\.cookie|Authorization/
    .test(snippet))
  assert.match(snippet, /passed: false/)
  assert.match(snippet, /manual-pending/)
})

test('desktop-session --external dry-run lists every route, stays honest', () => {
  const run = spawnSync('sh',
    [join(dir, 'desktop-session.sh'), '--dry-run', '--external'],
    { encoding: 'utf8' })
  assert.equal(run.status, 0, run.stderr)
  assert.match(run.stdout, /anonymous, no sign-in/)
  assert.match(run.stdout, /manual-pending/)
  // Anonymous is not unredacted: app output is redacted and
  // capped into app.log and the profile is deleted on exit.
  assert.match(run.stdout, /app\.log \(redacted, capped\)/)
  assert.match(run.stdout, /profile deleted on exit/)
  assert.ok(!/passed: true/.test(run.stdout))
  for (const id of rustPlatformIds()) {
    assert.ok(run.stdout.includes(`#/platform/${id}`), id)
    const page = id === 'twitch'
      ? '#/twitch' : `#/external-home?platform=${id}`
    assert.ok(run.stdout.includes(page), page)
  }
  const bad = spawnSync('sh',
    [join(dir, 'desktop-session.sh'), '--external', 'abcdefghijk'],
    { encoding: 'utf8' })
  assert.equal(bad.status, 2)
  // The default Watch session plan is unchanged by the new mode.
  const watch = spawnSync('sh',
    [join(dir, 'desktop-session.sh'), '--dry-run'], { encoding: 'utf8' })
  assert.equal(watch.status, 0, watch.stderr)
  assert.match(watch.stdout, /#\/watch\//)
  assert.match(watch.stdout, /app\.log \(redacted, capped\)/)
  assert.match(watch.stdout, /profile deleted on exit/)
  assert.ok(!watch.stdout.includes('#/platform/'))
})

// Fake DOM: one mutable scene describes what the current hash
// renders; querySelector answers from it by selector name.
function runSnippet () {
  let now = 1_000_000
  let tick = null
  const scene = { cards: 0 }
  const el = (textContent = '', extra = {}) => ({ textContent, ...extra })
  const document = {
    addEventListener () {},
    querySelector (selector) {
      if (selector.includes('h1') || selector.includes('h2')) {
        return scene.heading ? el(scene.heading) : null
      }
      switch (selector) {
        case '.platform-note':
          return scene.note ? el('Watching needs no account.') : null
        case '.externalHomePage':
          return scene.homeState
            ? el('', { dataset: { state: scene.homeState, mode: 'home' } })
            : null
        case '.externalLoadMore':
          return scene.loadMore === undefined
            ? null : el('', { disabled: !scene.loadMore })
        case '.externalEmpty':
          return scene.empty ? el(scene.empty) : null
        case '.externalStatus[role="alert"]':
          return scene.alert ? el(scene.alert) : null
        case '.externalHomePage[aria-busy="true"], ' +
            '.twitchPage[aria-busy="true"], ' +
            '.externalCardList[aria-busy="true"], ' +
            '.externalChannelPage[aria-busy="true"]':
          return scene.loading ? el('Loading') : null
        case '.externalHomeSearch input, .twitchSearch input':
          return scene.search ? el() : null
        case '.externalMediaPage':
          return scene.media ? el() : null
        case '.externalEmbedFrame':
          return scene.embed ? el() : null
        case '.externalPlayButton':
          return scene.media ? el() : null
        case '.externalMediaPage .externalPlatform':
          return scene.media ? el(scene.media) : null
        case 'video, audio':
          return scene.video ?? null
        default:
          return null
      }
    },
    querySelectorAll (selector) {
      return selector === '.externalItemCard'
        ? Array.from({ length: scene.cards }) : []
    }
  }
  const listeners = {}
  const context = {
    console: { log () {} },
    document,
    location: { hash: '' },
    addEventListener (name, handler) { listeners[name] = handler },
    setInterval: callback => { tick = callback; return 1 },
    clearInterval () {},
    Date: class extends Date { static now () { return now } }
  }
  context.window = context
  vm.createContext(context)
  const greeting = vm.runInContext(snippet, context)
  return {
    context, scene, greeting, listeners,
    tick: () => tick(),
    advanceClock: ms => { now += ms }
  }
}

// Drive the 16-step walk with a clean scene per step.
function walkClean ({ context, scene, tick }) {
  for (let i = 0; i < 16; i++) {
    const hash = context.location.hash
    Object.assign(scene, {
      cards: 0, note: false, homeState: null, loadMore: undefined,
      empty: null, alert: null, loading: false, search: false,
      heading: 'Platform'
    })
    if (hash.startsWith('#/platform/')) {
      scene.note = true
    } else if (hash === '#/twitch') {
      Object.assign(scene, { cards: 5, search: true, loadMore: true })
    } else {
      Object.assign(scene, {
        cards: 2, search: true, loadMore: false, homeState: 'cards'
      })
    }
    tick()
  }
}

test('recorder walks landing and home per platform, then media', () => {
  const { context, scene, greeting, tick, advanceClock } = runSnippet()
  assert.match(greeting, /do not sign in/)
  walkClean({ context, scene, tick })
  const report = context.__externalDesktop
  assert.equal(report.steps.length, 16)
  assert.ok(report.steps.every(step => step.rendered && !step.timedOut))
  assert.equal(report.steps[0].noAccountNote, true)
  assert.equal(report.steps[1].page, 'twitch')
  assert.equal(report.steps[1].cards, 5)
  assert.equal(report.steps[2].platform, 'soundcloud')
  assert.equal(report.passed, false)
  assert.equal(report.verdict, 'manual-pending')
  assert.equal(report.anonymous, true)
  assert.equal(report.walkComplete, true)

  // A card the human opens and plays is appended with its clock.
  context.location.hash = '#/external-media?url=https%3A%2F%2Fexample.invalid%2Fv'
  Object.assign(scene, {
    media: 'Twitch', cards: 0, note: false, homeState: null,
    video: { paused: false, currentTime: 10 }
  })
  tick()
  advanceClock(1000)
  scene.video.currentTime = 11
  tick()
  advanceClock(1000)
  scene.video.currentTime = 12
  tick()
  const done = report.finish()
  assert.equal(done.media.length, 1)
  assert.equal(done.media[0].platform, 'Twitch')
  assert.equal(done.media[0].playedSeconds, 2)
  assert.equal(done.media[0].embedFrame, false)
  assert.equal(done.passed, false)
})

test('alert and timeout steps are recorded, never rendered', () => {
  const { context, scene, tick, advanceClock } = runSnippet()
  // Landing settles, Twitch answers with an error alert.
  Object.assign(scene, { heading: 'Twitch', note: true })
  tick()
  Object.assign(scene, {
    note: false, alert: 'This page could not be loaded from Twitch.'
  })
  tick()
  // Next landing never settles: 30 s cap records the timeout.
  Object.assign(scene, { alert: null, loading: true, heading: null })
  tick()
  assert.equal(context.__externalDesktop.steps.length, 2)
  advanceClock(31_000)
  tick()
  const [landing, twitch, timeout] = context.__externalDesktop.steps
  assert.equal(landing.rendered, true)
  assert.equal(twitch.rendered, false)
  assert.match(twitch.alert, /could not be loaded/)
  assert.equal(timeout.timedOut, true)
  assert.equal(timeout.rendered, false)
  assert.equal(context.__externalDesktop.walkComplete, false)
  context.__externalDesktop.finish()
})

test('stale DOM cannot settle the next step; empty is not rendered', () => {
  const { context, scene, tick } = runSnippet()
  // Twitch landing renders its note.
  Object.assign(scene, { heading: 'Twitch', note: true, cards: 0 })
  tick()
  // Hash moved to #/twitch but the landing DOM is still on
  // screen: the note must not settle the Twitch page.
  tick()
  assert.equal(context.__externalDesktop.steps.length, 1)
  // Twitch answers with an empty list: settled, never rendered.
  Object.assign(scene, {
    note: false, cards: 0, empty: 'No live streams.', homeState: 'empty'
  })
  tick()
  const twitch = context.__externalDesktop.steps[1]
  assert.equal(twitch.page, 'twitch')
  assert.equal(twitch.rendered, false)
  assert.equal(twitch.empty, 'No live streams.')
  // Next landing: stale cards from a home page cannot settle it;
  // only its own no-account note can.
  Object.assign(scene, { empty: null, homeState: null, cards: 7 })
  tick()
  assert.equal(context.__externalDesktop.steps.length, 2)
  Object.assign(scene, { cards: 0, note: true, heading: 'SoundCloud' })
  tick()
  const landing = context.__externalDesktop.steps[2]
  assert.deepEqual([landing.platform, landing.page, landing.rendered],
    ['soundcloud', 'landing', true])
  context.__externalDesktop.finish()
})

test('secret-shaped text and hash queries never reach the report', () => {
  const { context, scene, tick, listeners } = runSnippet()
  walkClean({ context, scene, tick })
  const report = context.__externalDesktop
  // A clean complete walk is still not a pass.
  assert.deepEqual(
    [report.passed, report.verdict, report.walkComplete],
    [false, 'manual-pending', true])

  // Manual screen: secret-shaped heading, alert, and hash query.
  context.location.hash =
    '#/external-home?platform=rumble&access_token=planted-r'
  Object.assign(scene, {
    cards: 3, heading: 'Results password is planted-pw client_id=planted-cid password=planted-u session_id=planted-session deviceCode=planted-device verification_code=planted-verification passwd=planted-passwd',
    alert: 'failed token=planted-s Authorization: Bearer planted-t ' +
      'Authorization: Basic planted-basic api key: planted-key ' +
      'token: is planted-tok secret key is planted-secret ' +
      'Authorization: Token planted-auth Cookie: a=x; b=planted-cookie ' +
      'https://user:planted-pass@example.invalid/?code=planted-code' +
      '&key=planted-key2&sig=planted-sig nonce=planted-nonce ' +
      'eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxIn0.planted-jwt ' +
      'code: planted-bare key: planted-barekey auth: planted-bareauth ' +
      'pass: planted-barepass one-time code planted-otp ' +
      'recovery phrase planted-rp1 planted-rp2 ' +
      'ghp_' + 'A'.repeat(36) + ' verifier=planted-verifier ' +
      'password: "planted-q1 planted-q2'
  })
  tick()
  const manual = report.steps.at(-1)
  assert.deepEqual([manual.page, manual.rendered, manual.hash],
    ['manual', false, '#/external-home'])

  // Media opened by hand: the query names the item and can carry
  // credentials; only the path is evidence. Two ticks, one entry.
  context.location.hash = '#/external-media?url=' +
    'https%3A%2F%2Fexample.invalid%2Fv%3Ftoken%3Dplanted-v&cookie=planted-w'
  Object.assign(scene, {
    media: 'Twitch', cards: 0, alert: null, heading: 'Watch',
    video: { paused: false, currentTime: 10 }
  })
  tick()
  scene.video.currentTime = 11
  tick()
  assert.equal(report.media.length, 1)
  assert.equal(report.media[0].hash, '#/external-media')

  listeners.error({ message: 'boom oauth:planted-x', type: 'error' })
  // Backup/invite codes, a bare or suffixed sid, and Bilibili's
  // session cookies are credentials under their own names;
  // inside is not a sid and keeps its value.
  listeners.error({
    message: 'backup_code=planted-backup backup_codes: planted-backups ' +
      'invite_code=planted-invite sid=planted-sid my_sid=planted-mysid ' +
      'connect.sid=planted-connect SESSDATA=planted-sess ' +
      'bili_jct=planted-jct "backup_codes":"planted-bq" ' +
      '"SESSDATA":"planted-sq" "sid":"planted-sidq" inside: keepme',
    type: 'error'
  })
  listeners.unhandledrejection(
    { reason: new Error('refresh_token=planted-y') })

  const done = report.finish()
  const json = JSON.stringify(done)
  assert.ok(!json.includes('planted'), json)
  assert.ok(json.includes('inside: keepme'), json)
  assert.ok(!json.includes('ghp_'), json)
  assert.deepEqual([done.passed, done.verdict], [false, 'manual-pending'])
})

test('error flood, long text, and junk dataset values are bounded', () => {
  const { context, scene, tick, listeners } = runSnippet()
  walkClean({ context, scene, tick })
  const report = context.__externalDesktop
  for (let i = 0; i < 150; i++) {
    listeners.error({ message: `boom ${i} ${'x'.repeat(1000)}`, type: 'error' })
  }
  assert.equal(report.errors.length, 100)
  assert.equal(report.truncated, true)
  assert.ok(report.errors.every(e => e.message.length <= 500))

  context.location.hash = '#/external-home?platform=rumble'
  Object.assign(scene, {
    cards: 3, heading: 'h'.repeat(1000), alert: null,
    homeState: 'token=planted-state', empty: null
  })
  tick()
  const manual = report.steps.at(-1)
  assert.equal(manual.heading.length, 500)
  assert.equal(manual.homeState, null)
  assert.equal(manual.homeMode, 'home')
  assert.ok(!JSON.stringify(report).includes('planted-state'))
  report.finish()
})

test('shell redacts and caps app output and deletes every profile', () => {
  // One redacted, capped pipeline for every session, and no raw
  // fallback when a fifo is unavailable.
  assert.match(shell,
    /sed -u -E "\$redact" < "\$fifo" \| awk -v cap=33554432/)
  assert.ok(!/tee "\$log_dir\/app\.log" < "\$fifo"/.test(shell))
  assert.ok(!/"\$bin" > "\$log_dir\/app\.log"/.test(shell))
  assert.match(shell, /refusing to launch this session/)
  // Profile deletion is not gated on the account/cast sessions.
  assert.ok(!/if \[ "\$twitch_account" = 1 \] \|\| \[ "\$cast" = 1 \]; then\n  case \$log_dir/.test(shell))
  assert.match(shell, /profile: deleted \(no session token, cast pairing, or platform cookie/)
  // The recorder verdict needs the evidence file to back it.
  assert.match(shell, /grep -q '"passed": true'/)
  assert.match(shell, /grep -q '"passed": false'/)

  // The cap drains instead of blocking: past it, lines are
  // discarded, a marker is written, and later output (secret
  // or not) never reaches the log.
  const cap = shell.match(/^app_log_cap='(.*)'$/m)[1]
  const input = Array.from({ length: 10 }, () => '1234567890').join('\n') +
    '\nplanted-after-cap\n'
  const run = spawnSync('awk', ['-v', 'cap=30', cap],
    { input, encoding: 'utf8' })
  assert.equal(run.status, 0, run.stderr)
  assert.ok(!run.stdout.includes('planted-after-cap'))
  assert.match(run.stdout, /app\.log truncated at 30 bytes/)
  const kept = run.stdout.split('\n')
    .filter(line => line && !line.startsWith('[app.log truncated'))
  assert.ok(kept.join('\n').length <= 30, run.stdout)
})

// The fetch harness, driven offline with a mocked fetch: error
// payloads veto beside items on every platform, items naming
// another owner do not count, and malformed targets never
// reach the network. Watching stays anonymous throughout.
async function runPlatform (name, target, handler) {
  const original = globalThis.fetch
  const urls = []
  const options = []
  globalThis.fetch = async (url, opts) => {
    urls.push(String(url))
    options.push(opts)
    return handler(String(url))
  }
  try {
    const run = platforms.find(([platform]) => platform === name)[1]
    return { result: await run(target), urls, options }
  } finally {
    globalThis.fetch = original
  }
}

const jsonResponse = (json, status = 200) => new Response(
  JSON.stringify(json),
  { status, headers: { 'content-type': 'application/json' } })

const soundcloudHandler = (resolve, tracks) => (url) => {
  if (url === 'https://soundcloud.com/') {
    return new Response(
      '<script src="https://a-v2.sndcdn.com/assets/x.js"></script>')
  }
  if (url.includes('sndcdn')) {
    return new Response(`client_id:"${'A'.repeat(32)}"`)
  }
  return jsonResponse(url.includes('/resolve') ? resolve : tracks)
}

test('harness error payloads veto beside items on every platform', async () => {
  const cases = [
    ['soundcloud', 'someone', soundcloudHandler(
      { id: 7, kind: 'user', permalink: 'someone', error: 'bad' },
      { collection: [{ id: 1 }] })],
    ['soundcloud', 'someone', soundcloudHandler(
      { id: 7, kind: 'user', permalink: 'someone' },
      { collection: [{ id: 1 }], error: 'bad' })],
    ['bilibili', '2', (url) => jsonResponse(url.includes('live')
      ? { code: 0, data: { 2: { liveStatus: 0 } }, errors: ['bad'] }
      : { code: 0, data: { card: { mid: 2 }, archive: { item: [{ bvid: 'BV1' }] } } })],
    ['dailymotion', 'someone', (url) => jsonResponse(url.includes('/videos')
      ? { list: [{ id: 'v1' }], errors: ['bad'] }
      : { id: 'u1', username: 'someone' })],
    ['peertube', 'chan@example.com', (url) => jsonResponse(
      url.includes('/videos')
        ? { data: [{ uuid: 'x' }], total: 1, errors: ['bad'] }
        : { id: 3, name: 'chan', host: 'example.com' })],
    ['mediaccc', '38c3', () => jsonResponse(
      { acronym: '38c3', events: [{ guid: 'g1' }], errors: ['bad'] })]
  ]
  for (const [name, target, handler] of cases) {
    const { result } = await runPlatform(name, target, handler)
    assert.equal(result.ok, false, name)
  }
})

test('harness items naming another owner do not count', async () => {
  const soundcloud = await runPlatform('soundcloud', 'someone',
    soundcloudHandler(
      { id: 7, kind: 'user', permalink: 'someone' },
      { collection: [{ id: 1, user_id: 8 }] }))
  assert.deepEqual([soundcloud.result.ok, soundcloud.result.items], [false, 0])

  const dailymotion = await runPlatform('dailymotion', 'someone',
    (url) => jsonResponse(url.includes('/videos')
      ? { list: [{ id: 'v1', owner: 'other' }] }
      : { id: 'u1', username: 'someone' }))
  assert.deepEqual(
    [dailymotion.result.ok, dailymotion.result.items], [false, 0])

  const peertube = await runPlatform('peertube', 'chan@example.com',
    (url) => jsonResponse(url.includes('/videos')
      ? {
          data: [{
            uuid: 'x',
            channel: { name: 'other', host: 'example.com' }
          }],
          total: 1
        }
      : { id: 3, name: 'chan', host: 'example.com' }))
  assert.deepEqual([peertube.result.ok, peertube.result.items], [false, 0])

  // The same shapes with the right owner, or none named, pass
  // the fetch tier (passed itself stays false in main()).
  const clean = await runPlatform('dailymotion', 'someone',
    (url) => jsonResponse(url.includes('/videos')
      ? { list: [{ id: 'v1', owner: 'u1' }, { id: 'v2' }] }
      : { id: 'u1', username: 'someone' }))
  assert.deepEqual([clean.result.ok, clean.result.items], [true, 2])
})

test('harness malformed targets and empty live status fail closed', async () => {
  // A mid that could inject signed-query fields, and a PeerTube
  // host pointing at the local network, fetch nothing at all.
  for (const [name, target] of [
    ['bilibili', '2&ps=1'],
    ['peertube', 'chan@127.0.0.1'],
    ['peertube', 'chan@box.local']
  ]) {
    const { result, urls } = await runPlatform(name, target,
      () => { throw new Error('must not fetch') })
    assert.deepEqual([result.ok, urls.length], [false, 0], target)
  }
  const bilibili = await runPlatform('bilibili', '2',
    (url) => jsonResponse(url.includes('live')
      ? { code: 0, data: { 2: {} } }
      : {
          code: 0,
          data: { card: { mid: 2 }, archive: { item: [{ bvid: 'BV1' }] } }
        }))
  assert.equal(bilibili.result.ok, false)
})

test('harness CLI runs from a path with a space', () => {
  const dirWithSpace = mkdtempSync(join(tmpdir(), 'otx harness-'))
  const copy = join(dirWithSpace, 'external-platforms-harness.mjs')
  copyFileSync(join(dir, 'external-platforms-harness.mjs'), copy)
  const run = spawnSync(process.execPath, [copy, '--dry-run'],
    { encoding: 'utf8' })
  assert.equal(run.status, 0, run.stderr)
  assert.match(run.stdout, /"anonymous": true/)
})

test('harness nested errors, bad codes, and duplicate items do not pass', async () => {
  // An error inside the Bilibili live entry, or a non-success
  // code beside items, vetoes however clean the rest reads.
  const bilibili = await runPlatform('bilibili', '2',
    (url) => jsonResponse(url.includes('live')
      ? { code: 0, data: { 2: { error: 'no such uid', liveStatus: 0 } } }
      : {
          code: 0,
          data: { card: { mid: 2 }, archive: { item: [{ bvid: 'BV1' }] } }
        }))
  assert.equal(bilibili.result.ok, false)

  const mediaccc = await runPlatform('mediaccc', '38c3',
    () => jsonResponse({ acronym: '38c3', code: 500, events: [{ guid: 'g1' }] }))
  assert.equal(mediaccc.result.ok, false)

  // The same item repeated is one item, and an item carrying
  // its own error, or a non-track kind, is not a track.
  const dupes = await runPlatform('mediaccc', '38c3',
    () => jsonResponse({
      acronym: '38c3',
      events: [{ guid: 'g1' }, { guid: 'g1' }, { guid: 'g2', error: 'x' }]
    }))
  assert.deepEqual([dupes.result.ok, dupes.result.items], [true, 1])

  const playlist = await runPlatform('soundcloud', 'someone',
    soundcloudHandler(
      { id: 7, kind: 'user', permalink: 'someone' },
      { collection: [{ id: 1, kind: 'playlist' }, { id: 2, error: 'x' }] }))
  assert.deepEqual([playlist.result.ok, playlist.result.items], [false, 0])
})

test('harness never follows redirects or fetches a smuggled target', async () => {
  // Every fetch, scrape included, refuses redirects: a platform
  // must not bounce the anonymous request to another host.
  const peertube = await runPlatform('peertube', 'chan@example.com',
    (url) => jsonResponse(url.includes('/videos')
      ? { data: [{ uuid: 'x' }], total: 1 }
      : { id: 3, name: 'chan', host: 'example.com' }))
  assert.equal(peertube.result.ok, true)
  assert.ok(peertube.options.every((opts) => opts.redirect === 'manual'))

  const soundcloud = await runPlatform('soundcloud', 'someone',
    soundcloudHandler(
      { id: 7, kind: 'user', permalink: 'someone' },
      { collection: [{ id: 1, kind: 'track' }] }))
  assert.equal(soundcloud.result.ok, true)
  assert.ok(soundcloud.options.every((opts) => opts.redirect === 'manual'))

  // A 3xx answer is judged as the non-200 it is.
  const redirected = await runPlatform('mediaccc', '38c3',
    () => new Response(null, { status: 302 }))
  assert.equal(redirected.result.ok, false)

  // Targets carrying URL punctuation fetch nothing at all, and
  // an unknown CLI argument is never echoed back.
  for (const [name, target] of [
    ['soundcloud', 'someone?client_id=planted'],
    ['dailymotion', 'someone/videos'],
    ['mediaccc', '38c3&token=planted'],
    ['peertube', 'chan name@example.com']
  ]) {
    const { result, urls } = await runPlatform(name, target,
      () => { throw new Error('must not fetch') })
    assert.deepEqual([result.ok, urls.length], [false, 0], target)
    assert.ok(!result.note.includes('planted'), target)
  }
  assert.throws(
    () => parseArgs(['--token=planted-secret']),
    (error) => !error.message.includes('planted'))
})

test('harness claim-shaped errors veto; nested item errors exclude', async () => {
  // status/success/ok/failed/error_code/errorMessage beside
  // items are error payloads in other spellings, not clean pages.
  for (const extra of [
    { status: 'error' }, { success: false }, { ok: false },
    { ok: 0 }, { failed: true }, { error_code: 500 },
    { errorMessage: 'gone' }, { state: 'banned' }
  ]) {
    const { result } = await runPlatform('mediaccc', '38c3',
      () => jsonResponse({ acronym: '38c3', events: [{ guid: 'g1' }], ...extra }))
    assert.equal(result.ok, false, JSON.stringify(extra))
  }
  // An error nested in a known container vetoes the document;
  // an error nested inside one item excludes only that item.
  const card = await runPlatform('bilibili', '2',
    (url) => jsonResponse(url.includes('live')
      ? { code: 0, data: { 2: { error_code: 500, liveStatus: 0 } } }
      : {
          code: 0,
          data: {
            card: { mid: 2, error: 'gone' },
            archive: { item: [{ bvid: 'BV1' }] }
          }
        }))
  assert.equal(card.result.ok, false)

  const nestedItem = await runPlatform('mediaccc', '38c3',
    () => jsonResponse({
      acronym: '38c3',
      events: [
        { guid: 'g1', result: { error: 'gone' } },
        { guid: 'g2' }
      ]
    }))
  assert.deepEqual([nestedItem.result.ok, nestedItem.result.items], [true, 1])

  const failedTrack = await runPlatform('soundcloud', 'someone',
    soundcloudHandler(
      { id: 7, kind: 'user', permalink: 'someone' },
      { collection: [{ id: 1, kind: 'track', state: 'failed' }] }))
  assert.deepEqual([failedTrack.result.ok, failedTrack.result.items], [false, 0])
})

test('harness linked identities count once; floods count as zero', async () => {
  // One upload named by bvid and aid, listed again by aid only,
  // is one item; same for a PeerTube uuid beside its id.
  const bilibili = await runPlatform('bilibili', '2',
    (url) => jsonResponse(url.includes('live')
      ? { code: 0, data: { 2: { liveStatus: 0 } } }
      : {
          code: 0,
          data: {
            card: { mid: 2 },
            archive: { item: [{ bvid: 'BV1', aid: 9 }, { aid: 9 }] }
          }
        }))
  assert.deepEqual([bilibili.result.ok, bilibili.result.items], [true, 1])

  const peertube = await runPlatform('peertube', 'chan@example.com',
    (url) => jsonResponse(url.includes('/videos')
      ? { data: [{ uuid: 'u1', id: 5 }, { id: 5 }], total: 2 }
      : { id: 3, name: 'chan', host: 'example.com' }))
  assert.deepEqual([peertube.result.ok, peertube.result.items], [true, 1])

  const flood = await runPlatform('mediaccc', '38c3',
    () => jsonResponse({
      acronym: '38c3',
      events: Array.from({ length: 10_001 }, (_, i) => ({ guid: `g${i}` }))
    }))
  assert.deepEqual([flood.result.ok, flood.result.items], [false, 0])
})

test('harness hex-IP hosts and oversized targets fetch nothing', async () => {
  // 0x7f.0.0.1 is 127.0.0.1 to the URL parser; empty and
  // hyphen-edged labels are not hostnames either.
  for (const target of [
    'chan@0x7f.0.0.1', 'chan@0x7f.1', 'chan@a..b.com',
    'chan@-bad-.com', `chan@${'a'.repeat(250)}.com`,
    `${'a'.repeat(101)}@example.com`
  ]) {
    const { result, urls } = await runPlatform('peertube', target,
      () => { throw new Error('must not fetch') })
    assert.deepEqual([result.ok, urls.length], [false, 0], target)
  }
  const long = await runPlatform('soundcloud', 'a'.repeat(101),
    () => { throw new Error('must not fetch') })
  assert.deepEqual([long.result.ok, long.urls.length], [false, 0])
  assert.throws(
    () => parseArgs(['--soundcloud', 'a'.repeat(255)]),
    (error) => /value too long/.test(error.message) &&
      !error.message.includes('aaa'))
  const mid = await runPlatform('bilibili', '2'.repeat(21),
    () => { throw new Error('must not fetch') })
  assert.deepEqual([mid.result.ok, mid.urls.length], [false, 0])
})

test('a page error during a step vetoes its rendered claim', () => {
  const { context, scene, tick, listeners } = runSnippet()
  Object.assign(scene, {
    heading: 'password: "planted horse" Bearer: planted-bearer',
    note: true, cards: 0
  })
  listeners.error({ message: 'boom', type: 'error' })
  tick()
  const report = context.__externalDesktop
  assert.equal(report.steps[0].rendered, false)
  // The next step, with no new error, renders on its own.
  Object.assign(scene, { note: false, cards: 3, heading: 'Twitch' })
  tick()
  assert.equal(report.steps[1].rendered, true)
  assert.ok(!JSON.stringify(report).includes('planted'))
  assert.deepEqual([report.passed, report.verdict],
    [false, 'manual-pending'])
  report.finish()
})

test('error flood past the cap still vetoes; media counts its errors', () => {
  const { context, scene, tick, listeners } = runSnippet()
  walkClean({ context, scene, tick })
  const report = context.__externalDesktop
  // The stored list caps at 100, but the veto counts every
  // error: a flood cannot make later errors invisible.
  for (let i = 0; i < 150; i++) {
    listeners.error({ message: `boom ${i}`, type: 'error' })
  }
  context.location.hash = '#/external-home?platform=rumble'
  Object.assign(scene, {
    cards: 3, heading: 'Rumble', alert: null, empty: null,
    note: false, homeState: 'cards'
  })
  tick()
  assert.equal(report.steps.at(-1).rendered, false)
  listeners.error({ message: 'one more past the cap', type: 'error' })
  scene.cards = 4
  tick()
  assert.equal(report.steps.at(-1).rendered, false)
  assert.equal(report.errors.length, 100)
  assert.equal(report.truncated, true)

  // A media entry carries the page errors seen while it was
  // open, however clean its clock and alert read.
  context.location.hash = '#/external-media?url=https%3A%2F%2Fexample.invalid%2Fv'
  Object.assign(scene, {
    media: 'Twitch', cards: 0, heading: 'Watch',
    video: { paused: false, currentTime: 10 }
  })
  tick()
  listeners.error({ message: 'player boom', type: 'error' })
  scene.video.currentTime = 11
  tick()
  assert.equal(report.media.at(-1).pageErrors, 1)
  report.finish()
})

test('whitespace-separated and path-shaped secrets never reach the report', () => {
  const { context, scene, tick, listeners } = runSnippet()
  walkClean({ context, scene, tick })
  const report = context.__externalDesktop
  context.location.hash = '#/external-home?platform=rumble'
  Object.assign(scene, {
    cards: 3,
    heading: 'token\tplanted-tab stream_key=planted-stream ' +
      'seed=planted-seed webhook=planted-hook dsn=planted-dsn ' +
      'tok\u200ben=planted-zw tok\u200een=planted-lrm ' +
      'tok\u2066en=planted-iso tok\ufe0fen=planted-vs',
    alert: 'Cookie\t: a=planted-cookie password\tplanted-pw ' +
      '//user:planted-relative@example.invalid/ ' +
      'https://user:p@planted-tail@example.invalid/ ' +
      'https://example.invalid/reset/planted-path ' +
      'eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxIn0',
    empty: null, note: false, homeState: 'cards'
  })
  tick()
  listeners.error({ message: 'token:\nplanted-newline', type: 'error' })
  // A credential as a hash path segment is redacted too; only
  // the route shape is evidence.
  context.location.hash = '#/reset/planted-hash'
  Object.assign(scene, {
    media: 'Twitch', cards: 0, alert: null, heading: 'Watch',
    video: { paused: false, currentTime: 10 }
  })
  tick()
  assert.equal(report.media.at(-1).hash, '#/reset/[redacted]')
  context.location.hash = '#//user:planted-hash2@example.invalid/'
  tick()
  assert.equal(report.media.at(-1).hash, '#//[redacted]@example.invalid/')
  const json = JSON.stringify(report.finish())
  assert.ok(!json.includes('planted'), json)
  assert.ok(!json.includes('eyJhbGci'), json)
})

test('a seek is not played; mixed screens and new secrets do not pass', () => {
  const { context, scene, tick, advanceClock } = runSnippet()
  walkClean({ context, scene, tick })
  const report = context.__externalDesktop

  // Cards beside an empty body, then beside an error body
  // state, are two screens mixed: settled, never rendered.
  context.location.hash = '#/external-home?platform=rumble'
  Object.assign(scene, {
    cards: 3, heading: 'Rumble', alert: null, empty: 'No items.',
    note: false, homeState: 'empty'
  })
  tick()
  assert.equal(report.steps.at(-1).rendered, false)
  Object.assign(scene, {
    heading: 'Rumble again', empty: null, homeState: 'error'
  })
  tick()
  assert.equal(report.steps.at(-1).rendered, false)

  // A forward seek inside one tick is not watching; playing
  // at the playback rate is.
  context.location.hash = '#/external-media?url=https%3A%2F%2Fexample.invalid%2Fv'
  Object.assign(scene, {
    media: 'Twitch', cards: 0, heading: 'Watch', alert: null,
    empty: null, homeState: null,
    video: { paused: false, currentTime: 10, playbackRate: 1 }
  })
  tick()
  advanceClock(500)
  scene.video.currentTime = 11.9
  tick()
  assert.equal(report.media.at(-1).playedSeconds, 0)
  advanceClock(500)
  scene.video.currentTime = 12.4
  tick()
  assert.equal(report.media.at(-1).playedSeconds, 0.5)
  scene.video.playbackRate = 2
  advanceClock(500)
  scene.video.currentTime = 13.4
  tick()
  assert.equal(report.media.at(-1).playedSeconds, 1.5)

  // Bare stream keys, percent-encoded labels, an escaped
  // quote inside a quoted secret, and a secret named in a
  // sentence never reach the report.
  scene.media = null
  context.location.hash = '#/external-home?platform=twitch'
  Object.assign(scene, {
    cards: 2, homeState: 'cards',
    heading: 'live_123456_planted-stream token%3Dplanted-pct ' +
      'password: "planted \\" planted-tail"',
    alert: 'token is planted-a planted-b'
  })
  tick()
  assert.ok(!JSON.stringify(report.finish()).includes('planted'))
})

test('fullwidth, entity, and hash secrets never reach the report', () => {
  const { context, scene, tick, listeners } = runSnippet()
  walkClean({ context, scene, tick })
  const report = context.__externalDesktop
  listeners.error({
    message: 'ｔｏｋｅｎ：planted-fw Ｂｅａｒｅｒ planted-bearer ' +
      'token&#61;planted-entity hash: planted-hash ' +
      'token -> planted-arrow client.id=planted-dot ' +
      'token&#61planted-nosemi tok\u{e0100}en=planted-vs ' +
      't\u0301oken=planted-combining t\u00f3ken=planted-accent ' +
      '&#116;oken=planted-entity %74oken=planted-percent ' +
      '%2574oken=planted-double tok\\u0065n=planted-backslash ' +
      'code：planted-code hashtag: keepme',
    type: 'error'
  })
  const json = JSON.stringify(report.finish())
  assert.ok(!json.includes('planted'), json)
  assert.ok(json.includes('hashtag: keepme'), json)
})

test('homoglyph, presentation, separator-split, and glued secrets never reach the report', () => {
  const { context, scene, tick, listeners } = runSnippet()
  walkClean({ context, scene, tick })
  const report = context.__externalDesktop
  listeners.error({
    message: 't\u043eken=planted-1 tok-en=planted-2 ' +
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
      'author=keepme',
    type: 'error'
  })
  const json = JSON.stringify(report.finish())
  assert.ok(!json.includes('planted'), json)
  assert.ok(json.includes('hashtag: keepme'), json)
  assert.ok(json.includes('saltwater=keepme'), json)
  assert.ok(json.includes('author=keepme'), json)
})

test('leetspeak and reversed secrets never reach the report', () => {
  const { context, scene, tick, listeners } = runSnippet()
  walkClean({ context, scene, tick })
  const report = context.__externalDesktop
  listeners.error({
    message: 'Top 10 hits 2024 h264 author=keepme ' +
      't0k3n=planted-1 nekot=planted-2 ' +
      '53cr37=planted-5 terces=planted-6 ' +
      '4pi-k3y=planted-7 yek_ipa=planted-8 ' +
      't-0-k-e-n=planted-9 n-e-k-o-t=planted-a ' +
      'b34r3r planted-b reraeb planted-c ' +
      'p@ssw0rd=planted-3 drowssap=planted-4',
    type: 'error'
  })
  const json = JSON.stringify(report.finish())
  assert.ok(!json.includes('planted'), json)
  assert.ok(json.includes('Top 10 hits 2024 h264'), json)
  assert.ok(json.includes('author=keepme'), json)
})
