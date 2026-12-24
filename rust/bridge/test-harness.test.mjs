// test-harness.html offline drift guard: no browser, no network.
// The harness page is gate evidence machinery, so its initial JSON,
// its manual-item list, and its checklist must agree before anyone
// runs it on a phone; a drift between them would let a copied JSON
// omit a manual item still owed. This does not run the gate and
// proves nothing about a real phone: passed stays false.
import assert from 'node:assert/strict'
import { readFile } from 'node:fs/promises'
import test from 'node:test'

const html = await readFile(new URL('./test-harness.html', import.meta.url), 'utf8')

function idList (name) {
  const match = html.match(new RegExp(`const ${name} = \\[([\\s\\S]*?)\\]`))
  assert.ok(match, `${name} list present`)
  return [...match[1].matchAll(/'([^']+)'/g)].map(entry => entry[1])
}

test('initial gate JSON: passed false, manual items owed, surfaces split', () => {
  const match = html.match(/<pre id="gate-json">([\s\S]*?)<\/pre>/)
  assert.ok(match, 'gate-json block present')
  const gate = JSON.parse(match[1])
  assert.equal(gate.passed, false)
  assert.equal(gate.runAllCompleted, false)
  assert.equal(gate.runAllCompletedAt, null)
  assert.deepEqual(gate.page,
    { origin: null, path: null, queryOrHashPresent: null })
  assert.equal(gate.dist, null)

  const manualIds = idList('MANUAL_IDS')
  const checkIds = idList('CHECK_IDS')
  const shellIds = idList('SHELL_OR_DESKTOP_IDS')
  assert.deepEqual(gate.manualPending, manualIds)
  assert.deepEqual(Object.keys(gate.checks), checkIds)
  for (const id of checkIds) {
    assert.equal(gate.checks[id].status,
      manualIds.includes(id) ? 'manual-pending' : 'not-run', id)
    assert.ok(html.includes(`id="check-${id}"`), `checklist span for ${id}`)
  }
  // Every manual item is owed on exactly one surface, and the real
  // SABR watch is never a plain-web-phone item.
  assert.deepEqual(
    [...gate.surfaces.plainWebPhone.manualPending,
      ...gate.surfaces.shellOrDesktop.manualPending].sort(),
    [...manualIds].sort())
  assert.deepEqual(gate.surfaces.shellOrDesktop.manualPending, shellIds)
  assert.ok(!gate.surfaces.plainWebPhone.manualPending
    .includes('manual:real-sabr-video'))
})

test('runbook reaches a real phone honestly', () => {
  // 127.0.0.1 on the phone is the phone itself: the runbook must
  // name the port-forward/secure-context route and the remote
  // console, or the phone run cannot be done as written.
  assert.match(html, /adb reverse tcp:8765 tcp:8765/)
  assert.match(html, /not a secure context/)
  assert.match(html, /remote DevTools/)
  assert.match(html, /manual-pending/)
  // passed cannot be flipped from the console.
  assert.match(html,
    /Object\.defineProperty\(gate, 'passed', \{ value: false/)
  // The internal gate object is never handed out: __bridgeGate is a
  // getter returning a fresh copy, so the console cannot replace the
  // whole object or mutate checks/manualPending between publishes
  // and copy that as harness output.
  assert.match(html,
    /Object\.defineProperty\(window, '__bridgeGate', \{/)
  assert.match(html, /get: \(\) => JSON\.parse\(JSON\.stringify\(gate\)\)/)
  assert.ok(!html.includes('window.__bridgeGate = gate'))
})

test('no false pass: secure context, clean downgrade, dist stamp', () => {
  // LAN http cannot earn the viewport pass.
  assert.match(html,
    /phoneScreen && !desktopClient && noOverflow &&\s*metaOk && touch && coarsePointer && zoomReset && isSecureContext/)
  // A narrow window on a tablet/laptop screen is not a phone:
  // the screen's short side is judged and published, not just
  // the window's.
  assert.match(html,
    /Math\.min\(screen\.width, screen\.height\) <= 480/)
  assert.match(html, /screenWidth: screen\?\.width \?\? null/)
  // Display scaling can shrink a touchscreen laptop's screen
  // into phone range in CSS pixels, so a client reporting itself
  // desktop (userAgentData.mobile false, or a desktop user
  // agent) earns no viewport pass; the report is published too.
  assert.match(html,
    /const desktopClient = navigator\.userAgentData\?\.mobile === false \|\|/)
  assert.match(html, /Windows NT\\b\|\\bMacintosh\\b\|\\bCrOS\\b\|\\bX11\\b/)
  assert.match(html,
    /userAgentMobile: navigator\.userAgentData\?\.mobile \?\? null/)
  // Evidence binds to the browser and the dist actually checked.
  assert.match(html, /gate\.environment = \{/)
  assert.match(html, /secureContext: isSecureContext/)
  assert.match(html, /gate\.dist = stamp/)
  assert.match(html, /dist\.wasm\.bytes/)
  // A load problem after clean-load passed downgrades it, and an
  // unavailable resource observer cannot earn the clean pass.
  assert.match(html,
    /gate\.loadProblems\.length && gate\.checks\.clean\.status === 'pass'/)
  assert.match(html, /resourceObserverOk && gate\.loadProblems\.length === 0/)
  // Same locale file served for both names fails; a paused player
  // at currentTime > 0.5 is not playing.
  assert.match(html, /locale names not distinct/)
  assert.match(html, /video\.currentTime > 0\.5 && !video\.paused/)
  // Screenshots must be unzoomed and full width.
  assert.match(html, /zoomed or cropped snapshot/)
  // responseStatus is not Baseline: without the property the
  // observer notes nothing, so clean must not be earnable there.
  assert.match(html,
    /'responseStatus' in PerformanceResourceTiming\.prototype/)
  // No /favicon.ico request whose 404 would poison clean-load.
  assert.match(html, /<link rel="icon" href="data:,">/)
  // Verdict is computed after the clean downgrade, never before:
  // automated-observed must not sit beside a clean FAIL.
  assert.ok(html.indexOf('gate.loadProblems.length &&') <
    html.indexOf('gate.verdict ='),
  'verdict computed after clean downgrade')
})

test('run-all resets stale automated passes before it runs', () => {
  // Passes from before a dist rebuild or an earlier aborted run
  // must not combine with a fresh run-all (or a late settle
  // overwriting a timeout FAIL) into automated-observed: run-all
  // resets every automated check, extractor/bgutils included, and
  // clears the stamps, before its first step. loadProblems is
  // kept, so a rerun cannot forget a load problem since page load.
  const reset = html.indexOf(
    'for (const id of CHECK_IDS.filter(id => !MANUAL_IDS.includes(id)))')
  assert.ok(reset > -1, 'run-all reset loop present')
  assert.ok(reset < html.indexOf('for (const [buttonId, checkIds, timeoutMs] of steps)'),
    'reset happens before the first run-all step')
  assert.match(html, /gate\.checks\[id\] = \{ status: 'not-run' \}/)
  assert.match(html, /gate\.dist = null/)
  assert.ok(!html.includes('gate.loadProblems = []'),
    'loadProblems never cleared')
  // The reset must not touch manual items or flip passed.
  assert.match(html, /Object\.defineProperty\(gate, 'passed', \{ value: false/)
})

test('no false pass: run-all coherence, exact 404, stamp, height', () => {
  // automated-observed needs one whole run-all plus extractor and
  // bgutils after it; rerunning a run-all check by its own button
  // (or a late settle after a run-all timeout) clears it, so stale
  // passes from before a rebuild cannot combine into the verdict.
  assert.match(html,
    /runAllOk && runAllCompletedAt &&\s*RUN_ALL_IDS\.every\(id => gate\.checks\[id\]\.status === 'pass'\) &&\s*gate\.dist\?\.wasm\?\.sha256 && gate\.dist\?\.indexSha256 &&[\s\S]*?resourceObserverOk &&\s*gate\.loadProblems\.length === 0 &&[\s\S]*?gate\.checks\.extractor\.status === 'pass'/)
  assert.match(html,
    /if \(!inRunAll && RUN_ALL_IDS\.includes\(id\)\) \{\s*runAllOk = false\s*runAllCompletedAt = null\s*\}/)
  assert.match(html, /gate\.runAllCompleted = runAllOk/)
  // The deliberate missing-Shaka import is excused by exact URL
  // only, not by any same-named file anywhere.
  assert.ok(html.includes(
    "new URL('./missing-shaka-player.js', location.href).href"))
  assert.ok(!html.includes("detail.includes(EXPECTED_404)"))
  // A stamp that cannot be bound to --verify earns no dist pass,
  // and a second wasm makes the singular stamp ambiguous.
  assert.match(html, /dist stamp incomplete/)
  assert.match(html, /more than one wasm/)
  assert.match(html, /new TextEncoder\(\)\.encode\(html\)\.length/)
  // A short wide window is not a phone viewport, and neither is
  // a tall narrow strip past any phone's long side.
  assert.match(html,
    /innerWidth >= 320 && innerWidth <= 480 &&\s*innerHeight >= 480 && innerHeight <= 1024/)
})

test('no false pass: CSP first-wins, fallback HEAD, 404 token, buffer', () => {
  // Browsers honor the first CSP directive; a last-wins parser
  // passed "script-src *; script-src 'self' ..." and ignored
  // script-src-elem/attr overriding script-src with a host source.
  assert.match(html, /tokens\[0\]\.toLowerCase\(\) in directives/)
  assert.ok(!html.includes('Object.fromEntries((csps[0]'),
    'CSP directives are not last-wins')
  assert.match(html, /directives\['script-src-elem'\]/)
  assert.match(html, /directives\['script-src-attr'\]/)
  assert.match(html, /const hostSource = s => !s\.startsWith\("'"\)/)
  // A missing dist asset answered by an SPA fallback shell at
  // 200 text/html is not reachable.
  assert.match(html, /content-type \$\{type\} \(SPA fallback\?\)/)
  // srcset candidates are local references the dist check HEADs.
  assert.match(html, /\\bsrcset\\s\*=/)
  // The deliberate-404 excuse is an exact final token, not a
  // substring that also excuses missing-shaka-player.js-malicious.
  assert.match(html,
    /detail\.split\(' '\)\.at\(-1\) === EXPECTED_404_URL/)
  assert.ok(!html.includes('detail.includes(EXPECTED_404_URL)'))
  // A full resource-timing buffer drops same-origin statuses
  // before the observer sees them; grow it and fail clean if it
  // still fills.
  assert.match(html, /performance\.setResourceTimingBufferSize\?\.\(1000\)/)
  assert.match(html, /resourcetimingbufferfull/)
  assert.match(html, /noteLoadProblem\('resource-buffer-full'/)
})

test('no false pass: hash stamp, URL redaction, observer held', () => {
  // Dist evidence binds to content, not just size + timestamp: the
  // index and the wasm are SHA-256 stamped, the wasm is GET and
  // magic-checked, and a missing hash (no crypto.subtle outside a
  // secure context) fails the dist check as an incomplete stamp.
  assert.match(html, /crypto\.subtle\.digest\('SHA-256', bytes\)/)
  assert.match(html, /stamp\.indexSha256 = await sha256Hex\(/)
  assert.match(html, /sha256: await sha256Hex\(body\)/)
  assert.match(html, /missing \\\\0asm magic bytes/)
  assert.match(html, /!stamp\.wasm\?\.sha256 \|\| !stamp\.indexSha256/)
  assert.match(html, /sha256sum/)
  // The index itself must be served as HTML, not a 200 JSON/text
  // body that merely parses like a shell.
  assert.match(html, /is not text\/html/)
  // Load-problem details are redacted to origin + pathname before
  // they enter the copied JSON; query/userinfo/data payloads stay
  // out. The deliberate-404 excuse still compares the raw detail.
  assert.match(html, /function redactUrls \(text\)/)
  assert.match(html, /const safe = redactUrls\(detail\)/)
  assert.match(html, /detail: safe/)
  assert.ok(!html.includes('gate.loadProblems.push({ kind, detail,'),
    'raw load-problem detail is never stored')
  // The resource observer is held in a variable for the page
  // lifetime and its state is published; a flagged harness URL is
  // recorded as such instead of reading as a plain run.
  assert.match(html, /let resourceObserver = null/)
  assert.match(html, /resourceObserver = new PerformanceObserver\(/)
  assert.match(html, /resourceObserver\.observe\(\{ type: 'resource', buffered: true \}\)/)
  assert.match(html, /gate\.observer = \{/)
  assert.match(html, /queryOrHashPresent: Boolean\(location\.search \|\| location\.hash\)/)
  // gate-measure runbook command carries the HEAD stamp.
  assert.match(html, /--head &lt;recorded HEAD&gt;/)
})

test('no false pass: head metas, worker-src, external refs, stamp assets', () => {
  // A commented-out or body-placed CSP/viewport meta is not the
  // policy/layout the browser applies; only uncommented head
  // metas are judged, and references read the same stripped text.
  assert.match(html, /html\.replace\(\/<!--\[\\s\\S\]\*\?-->\/g, ''\)/)
  assert.match(html, /cleanHtml\.match\(\/<head\\b/)
  assert.match(html, /headHtml\.match\(\/<meta\\b/)
  assert.ok(!html.includes('html.match(/<meta'),
    'metas are never read from the raw index text')
  // worker-src/child-src load script too; a host source there
  // runs remote code however tight script-src reads.
  assert.match(html, /directives\['worker-src'\]/)
  assert.match(html, /directives\['child-src'\]/)
  assert.match(html, /workerSources\.some\(s => hostSource\(s\) && s !== 'blob:'\)/)
  // Cross-origin load references and same-origin references
  // outside dist/ fail the dist check instead of being dropped
  // from the asset list unchecked.
  assert.match(html, /dist index loads a cross-origin reference/)
  assert.match(html, /parsed\.pathname\.startsWith\(distPath\)/)
  // Inline import('https://cdn.../x.js') is not a src/href
  // attribute: the cross-origin loop must scan code references
  // too, or a CDN bundle evades the dist check (the local filter
  // below drops https: refs as links).
  const loadRefs = html.slice(html.indexOf('const loadRefs = ['),
    html.indexOf('for (const ref of loadRefs)'))
  assert.ok(loadRefs.length > 0, 'loadRefs list present')
  assert.match(loadRefs, /from\|import\|init\|importScripts/)
  assert.match(loadRefs, /new\\s\+\(\?:URL\|Worker\)/)
  // Fetches bypass the HTTP cache and a redirect off the recorded
  // path fails: stale or swapped bytes cannot earn the pass.
  assert.match(html, /cache: 'no-store'/)
  assert.match(html, /dist index redirected to/)
  assert.match(html, /redirected to \$\{redactUrls\(res\.url\)\}/)
  // Code assets are GET and hash-stamped, HEAD assets need a
  // positive content-length, and an incomplete asset stamp
  // fails the dist check.
  assert.match(html, /stamp\.assets\.push\(/)
  assert.match(html, /stamp\.assets\.some\(asset => !asset\.bytes \|\| !asset\.sha256\)/)
  assert.match(html, /no positive content-length/)
  // Same-origin status 0 (no HTTP response) is a load problem,
  // and run-all settles before clean-load is judged so async
  // observer/CSP delivery lands first.
  assert.match(html, /entry\.responseStatus === 0/)
  assert.ok(html.indexOf('setTimeout(resolve, 500)') <
    html.indexOf('evaluateClean()', html.indexOf('setTimeout(resolve, 500)')),
  'settle before clean judgement')
  // A touchscreen laptop in a narrow window is not a phone.
  assert.match(html, /matchMedia\('\(pointer: coarse\)'\)\.matches/)
})

test('no false pass: encoded traversal, junk payloads, stalled player', () => {
  // %2e%2e%2f resolves outside dist/ in the URL parser while the
  // plain ../ test never sees it; the decoded spelling is judged.
  assert.match(html, /decoded = decodeURIComponent\(rel\)/)
  assert.match(html, /decoded\.startsWith\('\.\.\/'\)/)
  // A locale answered by an SPA fallback shell is not a locale.
  assert.match(html,
    /text\\\/html\/i\.test\(res\.headers\.get\('content-type'\)/)
  // Fetch pass needs real video items, not any non-empty array;
  // extractor pass needs result items, not any non-empty object,
  // and binds the exact youtubei.js build that ran.
  assert.match(html, /item\?\.type === 'video'/)
  assert.match(html, /typeof item\?\.videoId === 'string'/)
  assert.match(html, /const ok = res\.ok && videos > 0/)
  assert.match(html, /page\?\.results\?\.length/)
  assert.match(html, /page\?\.contents\?\.length/)
  assert.match(html, /search returned no result items; not a pass/)
  assert.match(html, /real search via \$\{youtubeiUrl\}/)
  // A seeked/stalled frame past 0.5s is not playback: time must
  // still advance when sampled a second later.
  assert.match(html, /const advanced = video\.currentTime - sampledAt/)
  assert.match(html, /advanced >= 0\.25/)
})

test('no false pass: extractor pin, session order, plain secure page', () => {
  // A console-added select option pointing at a fake local
  // youtubei.js must not earn automated-observed: the verdict
  // binds the extractor detail to the two pinned CDN builds.
  assert.match(html, /const EXTRACTOR_URLS = \[/)
  assert.match(html, /https:\/\/esm\.sh\/youtubei\.js@18\.3\.0\/web/)
  assert.match(html,
    /EXTRACTOR_URLS\.some\(url =>\s*gate\.checks\.extractor\.detail ===/)
  // Extractor/bgutils passes from before the run-all that earned
  // the verdict mix two sessions; both must be stamped at or
  // after run-all completed, and the stamp clears with runAllOk.
  assert.match(html,
    /gate\.checks\.extractor\.at >= runAllCompletedAt/)
  assert.match(html, /gate\.checks\.bgutils\.at >= runAllCompletedAt/)
  assert.match(html,
    /runAllCompletedAt = ok \? new Date\(\)\.toISOString\(\) : null/)
  // A flagged query/hash URL or an insecure origin earns no
  // automated-observed, and every dist asset hash must stand.
  assert.match(html, /isSecureContext && !gate\.page\.queryOrHashPresent/)
  assert.match(html,
    /gate\.dist\.assets\.every\(asset => asset\.bytes && asset\.sha256\)/)
})

test('no false pass: speculation rules in the dist index are refs', () => {
  // Speculation rules prerender/prefetch the documents their
  // JSON urls lists name; no src/href scan sees those addresses,
  // so a shell prerendering a cross-origin page passed the dist
  // reference checks untouched. The extracted urls must join
  // both the local reference list and the cross-origin load list.
  assert.match(html, /const speculationRefs = /)
  assert.ok(html.includes('["\']speculationrules["\']'))
  assert.ok(html.includes('"urls"\\s*:\\s*\\['))
  const refs = html.slice(html.indexOf('const refs = ['),
    html.indexOf('const loadRefs = ['))
  assert.match(refs, /\.\.\.speculationRefs/)
  const loadRefs = html.slice(html.indexOf('const loadRefs = ['),
    html.indexOf('for (const ref of loadRefs)'))
  assert.match(loadRefs, /\.\.\.speculationRefs/)
})


test('dist copy gates its own serving, repo copy gates beside it', () => {
  // build-dist.sh syncs this page byte-identical to the unlisted
  // dist/test-harness.html beside index.html/player-bridge.js:
  // the static bridge import resolves in both homes, and DIST
  // follows the home, so a phone opening the dist serving gates
  // that same dist (SHA stamp included), not a repo path it
  // cannot reach.
  assert.match(html, /from '\.\/player-bridge\.js'/)
  assert.match(html,
    /location\.pathname\.endsWith\('\/rust\/bridge\/test-harness\.html'\)\s*\? '\.\.\/crates\/opentubex-web\/dist\/'\s*: '\.\/'/)
  assert.match(html, /unlisted <code>dist\/test-harness\.html<\/code>/)
  assert.match(html, /SHA-256 dist stamp/)
})
