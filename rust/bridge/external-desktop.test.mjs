// Offline tests for the P0-5 external/Twitch desktop render
// harness: desktop-session.sh --external (dry-run plan only) and
// external-desktop-console.js driven against a fake DOM. No
// network, no account, and neither piece may claim a pass: the
// live desktop run stays a human checklist.

import assert from 'node:assert/strict'
import { spawnSync } from 'node:child_process'
import { readFileSync } from 'node:fs'
import { dirname, join } from 'node:path'
import test from 'node:test'
import { fileURLToPath } from 'node:url'
import vm from 'node:vm'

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
  const context = {
    console: { log () {} },
    document,
    location: { hash: '' },
    addEventListener () {},
    setInterval: callback => { tick = callback; return 1 },
    clearInterval () {},
    Date: class extends Date { static now () { return now } }
  }
  context.window = context
  vm.createContext(context)
  const greeting = vm.runInContext(snippet, context)
  return {
    context, scene, greeting,
    tick: () => tick(),
    advanceClock: ms => { now += ms }
  }
}

test('recorder walks landing and home per platform, then media', () => {
  const { context, scene, greeting, tick } = runSnippet()
  assert.match(greeting, /do not sign in/)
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
  scene.video.currentTime = 11
  tick()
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
