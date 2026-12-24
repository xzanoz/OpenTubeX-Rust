// gate-measure: local fixture only, no network beyond loopback.
import assert from 'node:assert/strict'
import { execFile } from 'node:child_process'
import { createServer } from 'node:http'
import test from 'node:test'
import { assetUrls, compareLoads, externalAssetCount, median, parseArgs, summarizeInteractionEvidence } from './gate-measure.mjs'

// Pages must be served as text/html or measureOnce records a
// failure; assets must not be, or they read as SPA fallbacks.
const htmlRes = body => new Response(body,
  { headers: { 'content-type': 'text/html' } })
const okPage = async url => url.includes('app.js')
  ? new Response('x')
  : htmlRes('<script src="app.js"></script>')

test('assetUrls keeps same-origin refs, drops external/data/hash', () => {
  const html = '<script src="/a.js"></script><link rel="stylesheet" href="b.css">' +
    '<script src="https://cdn.example/x.js"></script>' +
    '<img src="data:image/png;base64,AA"><a href="#top">x</a>' +
    '<script src="/a.js"></script>' +
    "<script type=module>import init from './app.js'; init('./app_bg.wasm')</script>"
  assert.deepEqual(assetUrls(html, 'http://127.0.0.1:9/app/'),
    ['http://127.0.0.1:9/a.js', 'http://127.0.0.1:9/app/b.css',
     'http://127.0.0.1:9/app/app.js', 'http://127.0.0.1:9/app/app_bg.wasm'])
})

test('median', () => {
  assert.equal(median([3, 1, 2]), 2)
  assert.equal(median([4, 1, 2, 3]), 2.5)
})

test('compareLoads measures both, passed stays false, failures surface', async () => {
  const server = createServer((req, res) => {
    if (req.url === '/new/' || req.url === '/old/') {
      res.setHeader('content-type', 'text/html')
      res.end(`<script src="${req.url}app.js"></script>`)
    } else if (req.url === '/new/app.js') res.end('x'.repeat(100))
    else if (req.url === '/old/app.js') { res.statusCode = 404; res.end('no') }
    else { res.statusCode = 404; res.end() }
  })
  await new Promise(resolve => server.listen(0, '127.0.0.1', resolve))
  try {
    const base = `http://127.0.0.1:${server.address().port}`
    const report = await compareLoads({
      newUrl: `${base}/new/`, oldUrl: `${base}/old/`, runs: 2 })
    assert.equal(report.passed, false)
    assert.equal(report.verdict, 'measured-with-failures-manual-pending')
    assert.equal(report.sameOrigin, true)
    assert.equal(report.new.runs.length, 2)
    assert.equal(report.new.failures.length, 0)
    assert.ok(report.new.medianTotalBytes > 100)
    assert.equal(report.old.failures.length, 2)
    assert.equal(report.old.failures[0].status, 404)
  } finally { server.close() }
})

test('dead asset is a recorded failure, report still produced', async () => {
  const fetchImpl = async url => {
    if (url.endsWith('/')) {
      return htmlRes('<script src="app.js"></script>')
    }
    throw new Error('connection refused')
  }
  const report = await compareLoads({
    newUrl: 'http://127.0.0.1:9/new/', oldUrl: 'http://127.0.0.1:9/old/',
    runs: 1, fetchImpl })
  assert.equal(report.passed, false)
  assert.equal(report.new.failures.length, 1)
  assert.equal(report.new.failures[0].status, 0)
  assert.match(report.new.failures[0].error, /connection refused/)
})

test('zero assets, truncation, and same URL are flagged', async () => {
  const many = Array.from({ length: 250 },
    (_, i) => `<script src="a${i}.js"></script>`).join('')
  const fetchImpl = async url => url.endsWith('.js')
    ? new Response('x')
    : htmlRes(url.includes('/many/') ? many : '<p>shell</p>')
  const report = await compareLoads({
    newUrl: 'http://127.0.0.1:9/many/', oldUrl: 'http://127.0.0.1:9/many/',
    runs: 1, fetchImpl })
  assert.match(report.warning, /same URL/)
  assert.match(report.assetWarning, /asset cap/)
  assert.equal(report.new.runs[0].assetsTruncated, true)
  const shell = await compareLoads({
    newUrl: 'http://127.0.0.1:9/shell/', oldUrl: 'http://127.0.0.1:9/other/',
    runs: 1, fetchImpl })
  assert.match(shell.assetWarning, /zero assets/)
})

test('query page rejected; same build via redirect is flagged', async () => {
  // A ?query can make the server hand back a different build
  // than the plain URL serves while the report records only
  // origin + pathname, so query page URLs fail before any fetch.
  await assert.rejects(compareLoads({
    newUrl: 'http://127.0.0.1:9/dist/?a=1',
    oldUrl: 'http://127.0.0.1:9/dist/?b=2', runs: 1,
    fetchImpl: okPage }), /must not carry a \?query/)
  const server = createServer((req, res) => {
    if (req.url === '/new/') {
      res.statusCode = 302
      res.setHeader('location', '/old/')
      res.end()
    } else if (req.url.endsWith('/')) {
      res.setHeader('content-type', 'text/html')
      res.end('<script src="app.js"></script>')
    } else res.end('x')
  })
  await new Promise(resolve => server.listen(0, '127.0.0.1', resolve))
  try {
    const base = `http://127.0.0.1:${server.address().port}`
    const byRedirect = await compareLoads({
      newUrl: `${base}/new/`, oldUrl: `${base}/old/`, runs: 1 })
    assert.equal(byRedirect.passed, false)
    assert.match(byRedirect.warning, /same URL/)
    const distinct = await compareLoads({
      newUrl: `${base}/old/`, oldUrl: `${base}/other/`, runs: 1 })
    assert.equal(distinct.warning, undefined)
  } finally { server.close() }
})

test('report URLs carry no query string', async () => {
  const fetchImpl = async url => url.includes('app.js')
    ? new Response('no', { status: 404 })
    : htmlRes('<script src="app.js?sig=planted-sig"></script>')
  const report = await compareLoads({
    newUrl: 'http://127.0.0.1:9/new/',
    oldUrl: 'http://127.0.0.1:9/old/', runs: 1, fetchImpl })
  assert.equal(report.passed, false)
  assert.ok(!JSON.stringify(report).includes('planted-'))
  assert.equal(report.newUrl, 'http://127.0.0.1:9/new/')
})

test('parseArgs rejects mistyped flags', () => {
  assert.throws(() => parseArgs(['--new', 'a', '--old', 'b', '--run', '3']),
    /unknown flag --run/)
  assert.deepEqual(parseArgs(['--new', 'a', '--old', 'b']),
    { new: 'a', old: 'b' })
})

test('index document is the same build as its directory', async () => {
  const ok = okPage
  const report = await compareLoads({
    newUrl: 'http://127.0.0.1:9/dist/',
    oldUrl: 'http://127.0.0.1:9/dist/index.html', runs: 1, fetchImpl: ok })
  assert.equal(report.passed, false)
  assert.match(report.warning, /same URL/)
})

test('invalid or non-http URLs are rejected before any fetch', async () => {
  let fetches = 0
  const fetchImpl = async () => { fetches++; return new Response('x') }
  await assert.rejects(compareLoads({
    newUrl: 'not-a-url', oldUrl: 'http://127.0.0.1:9/old/',
    runs: 1, fetchImpl }), /--new must be an http\(s\) URL/)
  await assert.rejects(compareLoads({
    newUrl: 'http://127.0.0.1:9/new/', oldUrl: 'file:///tmp/old/',
    runs: 1, fetchImpl }), /--old must be an http\(s\) URL/)
  assert.equal(fetches, 0)
})

test('exactly at the asset cap is complete, not truncated', async () => {
  const page = count => Array.from({ length: count },
    (_, i) => `<script src="a${i}.js"></script>`).join('')
  const atCap = await compareLoads({
    newUrl: 'http://127.0.0.1:9/new/', oldUrl: 'http://127.0.0.1:9/old/',
    runs: 1, fetchImpl: async url => url.endsWith('.js')
      ? new Response('x') : htmlRes(page(200)) })
  assert.equal(atCap.passed, false)
  assert.equal(atCap.new.runs[0].assetsTruncated, false)
  assert.equal(atCap.assetWarning, undefined)
  const overCap = await compareLoads({
    newUrl: 'http://127.0.0.1:9/new/', oldUrl: 'http://127.0.0.1:9/old/',
    runs: 1, fetchImpl: async url => url.endsWith('.js')
      ? new Response('x') : htmlRes(page(201)) })
  assert.equal(overCap.new.runs[0].assetsTruncated, true)
  assert.match(overCap.assetWarning, /asset cap/)
})

test('SPA fallback and empty assets are failures, not successes', async () => {
  const fallback = async url => url.endsWith('/')
    ? htmlRes('<script src="app.js"></script>' +
        "<script>init('./app_bg.wasm')</script>")
    : new Response('<html>fallback shell</html>',
        { headers: { 'content-type': 'text/html' } })
  const report = await compareLoads({
    newUrl: 'http://127.0.0.1:9/new/', oldUrl: 'http://127.0.0.1:9/old/',
    runs: 1, fetchImpl: fallback })
  assert.equal(report.passed, false)
  assert.equal(report.new.failures.length, 2)
  assert.ok(report.new.failures.some(f => /SPA fallback/.test(f.error)))
  assert.ok(report.new.failures.some(f => /magic bytes/.test(f.error)))
  const empty = async url => url.endsWith('/')
    ? htmlRes("<script>init('./a.wasm')</script>")
    : new Response(new ArrayBuffer(0),
        { headers: { 'content-type': 'application/wasm' } })
  const emptyReport = await compareLoads({
    newUrl: 'http://127.0.0.1:9/new/', oldUrl: 'http://127.0.0.1:9/old/',
    runs: 1, fetchImpl: empty })
  assert.equal(emptyReport.new.failures.length, 1)
  assert.match(emptyReport.new.failures[0].error, /empty asset/)
})

test('assetUrls sees srcset, unquoted, bare, absolute, parent refs', () => {
  const html = '<img srcset="hero.png 1x, hero2x.png 2x">' +
    '<img srcset="data:image/png;base64,AA 1x">' +
    '<script src=plain.js></script>' +
    "<script>import 'assets/chunk.js'; import '/abs.js'; " +
    "import '../shared.js'</script>"
  assert.deepEqual(assetUrls(html, 'http://127.0.0.1:9/app/'),
    ['http://127.0.0.1:9/app/plain.js',
     'http://127.0.0.1:9/app/hero.png',
     'http://127.0.0.1:9/app/hero2x.png',
     'http://127.0.0.1:9/app/assets/chunk.js',
     'http://127.0.0.1:9/abs.js',
     'http://127.0.0.1:9/shared.js'])
})

test('percent-encoded spelling of the same build is flagged', async () => {
  const ok = okPage
  const report = await compareLoads({
    newUrl: 'http://127.0.0.1:9/dist/',
    oldUrl: 'http://127.0.0.1:9/%64ist/', runs: 1, fetchImpl: ok })
  assert.equal(report.passed, false)
  assert.match(report.warning, /same URL/)
})

test('parseArgs rejects duplicate flags', () => {
  assert.throws(
    () => parseArgs(['--new', 'a', '--old', 'b', '--runs', '1', '--runs', '20']),
    /duplicate flag --runs/)
})

test('head stamp binds the report; missing or bad head is flagged', async () => {
  const ok = okPage
  const stamped = await compareLoads({
    newUrl: 'http://127.0.0.1:9/new/', oldUrl: 'http://127.0.0.1:9/old/',
    runs: 1, head: 'ABCDEF0123456789', fetchImpl: ok })
  assert.equal(stamped.passed, false)
  assert.equal(stamped.head, 'abcdef0123456789')
  assert.equal(stamped.stampWarning, undefined)
  const unstamped = await compareLoads({
    newUrl: 'http://127.0.0.1:9/new/', oldUrl: 'http://127.0.0.1:9/old/',
    runs: 1, fetchImpl: ok })
  assert.equal(unstamped.head, null)
  assert.match(unstamped.stampWarning, /no --head stamp/)
  let fetches = 0
  await assert.rejects(compareLoads({
    newUrl: 'http://127.0.0.1:9/new/', oldUrl: 'http://127.0.0.1:9/old/',
    runs: 1, head: 'not-a-sha!',
    fetchImpl: async () => { fetches++; return new Response('x') } }),
  /--head must be a git commit hash/)
  assert.equal(fetches, 0)
  assert.throws(() => parseArgs(
    ['--new', 'a', '--old', 'b', '--head', 'xyz']), /--head/)
})

test('content stamp changes with bytes, flags a mid-run rebuild', async () => {
  let body = '\0asm' + 'a'.repeat(70000)
  const fetchImpl = async url => url.endsWith('/')
    ? htmlRes("<script>init('./app_bg.wasm')</script>")
    : new Response(body, { headers: { 'content-type': 'application/wasm' } })
  const stable = await compareLoads({
    newUrl: 'http://127.0.0.1:9/new/', oldUrl: 'http://127.0.0.1:9/old/',
    runs: 2, fetchImpl })
  assert.equal(stable.passed, false)
  assert.equal(stable.contentWarning, undefined)
  assert.match(stable.new.runs[0].pageSha256, /^[0-9a-f]{64}$/)
  assert.equal(stable.new.runs[0].wasmAssets.length, 1)
  assert.equal(stable.new.runs[0].wasmAssets[0].bytes, 70004)
  assert.match(stable.new.runs[0].wasmAssets[0].sha256, /^[0-9a-f]{64}$/)
  assert.equal(stable.new.runs[0].contentSha256,
    stable.new.runs[1].contentSha256)
  // Same URL, same byte count, different bytes after the first
  // pair: the median would mix two builds, so it is flagged.
  let calls = 0
  const swapping = async url => {
    if (++calls > 4) body = '\0asm' + 'b'.repeat(70000)
    return fetchImpl(url)
  }
  const swapped = await compareLoads({
    newUrl: 'http://127.0.0.1:9/new/', oldUrl: 'http://127.0.0.1:9/old/',
    runs: 2, fetchImpl: swapping })
  assert.match(swapped.contentWarning, /content changed between runs/)
})

test('userinfo and fragment URLs are rejected before any fetch', async () => {
  let fetches = 0
  const fetchImpl = async () => { fetches++; return new Response('x') }
  await assert.rejects(compareLoads({
    newUrl: 'http://user:pass@127.0.0.1:9/new/',
    oldUrl: 'http://127.0.0.1:9/old/', runs: 1, fetchImpl }),
  /--new must not carry userinfo/)
  await assert.rejects(compareLoads({
    newUrl: 'http://127.0.0.1:9/new/',
    oldUrl: 'http://127.0.0.1:9/old/#/watch', runs: 1, fetchImpl }),
  /--old must not carry a #fragment/)
  assert.equal(fetches, 0)
})

test('cross-origin redirect is flagged, passed stays false', async () => {
  const target = createServer((req, res) => {
    if (req.url.endsWith('/')) {
      res.setHeader('content-type', 'text/html')
      res.end('<script src="app.js"></script>')
    } else res.end('x')
  })
  await new Promise(resolve => target.listen(0, '127.0.0.1', resolve))
  const source = createServer((req, res) => {
    if (req.url === '/new/') {
      res.statusCode = 302
      res.setHeader('location',
        `http://127.0.0.1:${target.address().port}/elsewhere/`)
      res.end()
    } else if (req.url.endsWith('/')) {
      res.setHeader('content-type', 'text/html')
      res.end('<script src="app.js"></script>')
    } else res.end('x')
  })
  await new Promise(resolve => source.listen(0, '127.0.0.1', resolve))
  try {
    const report = await compareLoads({
      newUrl: `http://127.0.0.1:${source.address().port}/new/`,
      oldUrl: `http://127.0.0.1:${source.address().port}/old/`,
      runs: 1 })
    assert.equal(report.passed, false)
    assert.match(report.redirectWarning, /different origin/)
  } finally { source.close(); target.close() }
})

test('parseArgs rejects missing values and non-decimal runs', () => {
  assert.throws(() => parseArgs(['--new', '--old', 'b']), /usage:/)
  assert.throws(() => parseArgs(
    ['--new', 'a', '--old', 'b', '--runs', '0x5']), /--runs/)
  assert.throws(() => parseArgs(
    ['--new', 'a', '--old', 'b', '--runs', '5.0']), /--runs/)
  assert.deepEqual(parseArgs(
    ['--new', 'a', '--old', 'b', '--runs', '5', '--head', 'abcdef0']),
  { new: 'a', old: 'b', runs: '5', head: 'abcdef0' })
})

test('external assets and <base> are flagged, not silently dropped', async () => {
  const html = '<base href="https://cdn.example/app/">' +
    '<script src="https://cdn.example/bundle.js"></script>' +
    '<script src="app.js"></script>'
  assert.equal(externalAssetCount(html, 'http://127.0.0.1:9/new/'), 1)
  const fetchImpl = async url => url.includes('app.js')
    ? new Response('x') : htmlRes(html)
  const report = await compareLoads({
    newUrl: 'http://127.0.0.1:9/new/', oldUrl: 'http://127.0.0.1:9/old/',
    runs: 1, fetchImpl })
  assert.equal(report.passed, false)
  assert.equal(report.new.runs[0].externalAssetCount, 1)
  assert.equal(report.new.runs[0].baseHref, true)
  assert.match(report.externalWarning, /cross-origin assets/)
  assert.match(report.baseWarning, /<base href>/)
})

test('non-HTML page and bad wasm magic are failures', async () => {
  const jsonPage = await compareLoads({
    newUrl: 'http://127.0.0.1:9/new/', oldUrl: 'http://127.0.0.1:9/old/',
    runs: 1,
    fetchImpl: async () => new Response('{"error":"nope"}',
      { headers: { 'content-type': 'application/json' } }) })
  assert.equal(jsonPage.passed, false)
  assert.match(jsonPage.new.failures[0].error, /is not text\/html/)
  assert.equal(jsonPage.new.runs[0].assetCount, 0)
  const badWasm = await compareLoads({
    newUrl: 'http://127.0.0.1:9/new/', oldUrl: 'http://127.0.0.1:9/old/',
    runs: 1,
    fetchImpl: async url => url.endsWith('/')
      ? htmlRes("<script>init('./app_bg.wasm')</script>")
      : new Response('x'.repeat(100),
          { headers: { 'content-type': 'application/wasm' } }) })
  assert.equal(badWasm.new.failures.length, 1)
  assert.match(badWasm.new.failures[0].error, /magic bytes/)
})

test('asset redirect to another origin is flagged', async () => {
  const target = createServer((req, res) => res.end('x'.repeat(10)))
  await new Promise(resolve => target.listen(0, '127.0.0.1', resolve))
  const source = createServer((req, res) => {
    if (req.url.endsWith('/')) {
      res.setHeader('content-type', 'text/html')
      res.end('<script src="app.js"></script>')
    } else if (req.url.includes('/new/')) {
      res.statusCode = 302
      res.setHeader('location',
        `http://127.0.0.1:${target.address().port}/app.js`)
      res.end()
    } else res.end('x')
  })
  await new Promise(resolve => source.listen(0, '127.0.0.1', resolve))
  try {
    const base = `http://127.0.0.1:${source.address().port}`
    const report = await compareLoads({
      newUrl: `${base}/new/`, oldUrl: `${base}/old/`, runs: 1 })
    assert.equal(report.passed, false)
    assert.equal(report.new.runs[0].redirectedAssetCount, 1)
    assert.match(report.redirectWarning, /different origin/)
  } finally { source.close(); target.close() }
})

test('doubled slash is the same build; fragment stays out of errors', async () => {
  const report = await compareLoads({
    newUrl: 'http://127.0.0.1:9/dist/',
    oldUrl: 'http://127.0.0.1:9//dist/', runs: 1, fetchImpl: okPage })
  assert.equal(report.passed, false)
  assert.match(report.warning, /same URL/)
  const failed = await compareLoads({
    newUrl: 'http://127.0.0.1:9/new/', oldUrl: 'http://127.0.0.1:9/old/',
    runs: 1,
    fetchImpl: async () => {
      throw new Error('fetch failed https://example.invalid/x#planted-frag')
    } })
  assert.ok(!JSON.stringify(failed).includes('planted-frag'))
})

test('inline dynamic imports are measured or counted external', async () => {
  // A bundle loaded by import('https://cdn...') is not a src/href
  // attribute: it used to vanish from both the asset list and the
  // external count, so a CDN-shipping build read as the lighter
  // self-contained one with no externalWarning. Backtick and
  // protocol-relative spellings vanished the same way.
  const html = "<script type=module>import 'https://cdn.example/bundle.js';" +
    "import(`./chunk.js`); import('//cdn2.example/style.css')</script>"
  assert.deepEqual(assetUrls(html, 'http://127.0.0.1:9/app/'),
    ['http://127.0.0.1:9/app/chunk.js'])
  assert.equal(externalAssetCount(html, 'http://127.0.0.1:9/app/'), 2)
  const report = await compareLoads({
    newUrl: 'http://127.0.0.1:9/new/', oldUrl: 'http://127.0.0.1:9/old/',
    runs: 1,
    fetchImpl: async url => url.includes('chunk.js')
      ? new Response('x') : htmlRes(html) })
  assert.equal(report.passed, false)
  assert.equal(report.new.runs[0].externalAssetCount, 2)
  assert.equal(report.new.runs[0].assetCount, 1)
  assert.match(report.externalWarning, /cross-origin assets/)
})

test('oversized body is a recorded failure, not an OOM', async () => {
  const chunk = new Uint8Array(1024 * 1024)
  const fetchImpl = async () => new Response(new ReadableStream({
    pull (controller) { controller.enqueue(chunk) }
  }), { headers: { 'content-type': 'text/html' } })
  const report = await compareLoads({
    newUrl: 'http://127.0.0.1:9/new/', oldUrl: 'http://127.0.0.1:9/old/',
    runs: 1, fetchImpl })
  assert.equal(report.passed, false)
  assert.match(report.new.failures[0].error, /byte cap/)
  assert.equal(report.new.runs[0].pageSha256, null)
})

test('commented-out references are not measured or counted external', async () => {
  const html = '<!-- <script src="ghost.js"></script>' +
    '<script src="https://cdn.example/ghost.js"></script> -->' +
    '<script src="app.js"></script>'
  assert.deepEqual(assetUrls(html, 'http://127.0.0.1:9/app/'),
    ['http://127.0.0.1:9/app/app.js'])
  assert.equal(externalAssetCount(html, 'http://127.0.0.1:9/app/'), 0)
})

test('verdict carries warnings; clean only with stamp and no warnings', async () => {
  // Clean needs the whole runbook shape: head stamp, 5 runs, a
  // wasm asset in the new build, and bytes that differ from the
  // old build (identical bytes are a copy compared to itself).
  const withWasm = async url => url.endsWith('.wasm')
    ? new Response('\0asm' + 'x'.repeat(70000),
        { headers: { 'content-type': 'application/wasm' } })
    : url.includes('app.js')
      ? new Response(url.includes('/old/') ? 'y' : 'x')
      : htmlRes('<script src="app.js"></script>' +
          "<script>init('./app_bg.wasm')</script>")
  const clean = await compareLoads({
    newUrl: 'http://127.0.0.1:9/new/', oldUrl: 'http://127.0.0.1:9/old/',
    runs: 5, head: 'abcdef0', fetchImpl: withWasm })
  assert.equal(clean.passed, false)
  assert.equal(clean.verdict, 'measured-manual-pending')
  assert.equal(clean.wasmWarning, undefined)
  assert.equal(clean.runsWarning, undefined)
  const unstamped = await compareLoads({
    newUrl: 'http://127.0.0.1:9/new/', oldUrl: 'http://127.0.0.1:9/old/',
    runs: 1, fetchImpl: okPage })
  assert.equal(unstamped.passed, false)
  assert.equal(unstamped.verdict, 'measured-with-warnings-manual-pending')
  const same = await compareLoads({
    newUrl: 'http://127.0.0.1:9/dist/', oldUrl: 'http://127.0.0.1:9/dist/',
    runs: 1, head: 'abcdef0', fetchImpl: okPage })
  assert.equal(same.verdict, 'measured-with-warnings-manual-pending')
  // Fewer than the runbook 5 runs, or a new build naming no wasm,
  // each withhold the clean verdict on their own.
  const fewRuns = await compareLoads({
    newUrl: 'http://127.0.0.1:9/new/', oldUrl: 'http://127.0.0.1:9/old/',
    runs: 1, head: 'abcdef0', fetchImpl: withWasm })
  assert.match(fewRuns.runsWarning, /only 1 run/)
  assert.equal(fewRuns.verdict, 'measured-with-warnings-manual-pending')
  const noWasm = await compareLoads({
    newUrl: 'http://127.0.0.1:9/new/', oldUrl: 'http://127.0.0.1:9/old/',
    runs: 5, head: 'abcdef0', fetchImpl: okPage })
  assert.match(noWasm.wasmWarning, /no real \.wasm asset/)
  assert.equal(noWasm.verdict, 'measured-with-warnings-manual-pending')
})

test('loopback aliases are the same build; poster/object/srcset counted', async () => {
  const report = await compareLoads({
    newUrl: 'http://localhost:9/dist/', oldUrl: 'http://127.0.0.1:9/dist/',
    runs: 1, head: 'abcdef0', fetchImpl: okPage })
  assert.equal(report.passed, false)
  assert.match(report.warning, /same URL/)
  assert.equal(report.verdict, 'measured-with-warnings-manual-pending')
  const html = '<video poster="hero.jpg"></video>' +
    '<object data="movie.mp4"></object>' +
    '<img srcset="data:image/png;base64,AA 1x, real.png 2x">'
  assert.deepEqual(assetUrls(html, 'http://127.0.0.1:9/app/'),
    ['http://127.0.0.1:9/app/hero.jpg',
     'http://127.0.0.1:9/app/movie.mp4',
     'http://127.0.0.1:9/app/real.png'])
})

test('same-origin redirect to another path is flagged', async () => {
  const server = createServer((req, res) => {
    if (req.url === '/new/') {
      res.statusCode = 302
      res.setHeader('location', '/elsewhere/')
      res.end()
    } else if (req.url.endsWith('/')) {
      res.setHeader('content-type', 'text/html')
      res.end('<script src="app.js"></script>')
    } else if (req.url === '/old/app.js') {
      res.statusCode = 302
      res.setHeader('location', '/old/other.js')
      res.end()
    } else res.end('x')
  })
  await new Promise(resolve => server.listen(0, '127.0.0.1', resolve))
  try {
    const base = `http://127.0.0.1:${server.address().port}`
    const report = await compareLoads({
      newUrl: `${base}/new/`, oldUrl: `${base}/old/`,
      runs: 1, head: 'abcdef0' })
    assert.equal(report.passed, false)
    assert.match(report.redirectWarning, /different origin or path/)
    assert.equal(report.verdict, 'measured-with-warnings-manual-pending')
    // The old build's asset hop to another same-origin path counts too.
    assert.equal(report.old.runs[0].redirectedAssetCount, 1)
  } finally { server.close() }
})

test('loads named inside JS/CSS are flagged, not silently uncounted', async () => {
  // A tiny loader importing its bundle from a CDN, plus a lazy
  // same-origin chunk and a CSS url() font, used to vanish from
  // both totals: the initial HTML named none of them, so the
  // build read as the lighter self-contained one with the clean
  // verdict. References to already-measured files and data
  // fetch() calls are not loads of build weight and stay clean.
  const fetchImpl = async url => {
    if (url.endsWith('.wasm')) {
      return new Response('\0asm' + 'x'.repeat(70000),
        { headers: { 'content-type': 'application/wasm' } })
    }
    if (url.endsWith('app.js')) {
      return new Response(
        "import 'https://cdn.example/bundle.js';" +
        "import('./lazy-chunk.js');" +
        "import('./app_bg.wasm');" +
        "fetch('https://api.example/search?q=lofi')")
    }
    if (url.endsWith('style.css')) {
      return new Response('@font-face{src:url(./font.woff2)}' +
        '@import "https://cdn.example/theme.css";')
    }
    return htmlRes('<script src="app.js"></script>' +
      '<link rel="stylesheet" href="style.css">' +
      "<script>init('./app_bg.wasm')</script>")
  }
  const report = await compareLoads({
    newUrl: 'http://127.0.0.1:9/new/', oldUrl: 'http://127.0.0.1:9/old/',
    runs: 5, head: 'abcdef0', fetchImpl })
  assert.equal(report.passed, false)
  assert.equal(report.verdict, 'measured-with-warnings-manual-pending')
  assert.equal(report.new.runs[0].externalAssetCount, 2)
  assert.equal(report.new.runs[0].unmeasuredAssetCount, 2)
  assert.match(report.externalWarning, /cross-origin assets/)
  assert.match(report.unmeasuredWarning, /not in its total/)
  // The same shape with no hidden loads keeps the clean verdict:
  // the scan flags loads, not the mere presence of JS/CSS.
  const clean = await compareLoads({
    newUrl: 'http://127.0.0.1:9/new/', oldUrl: 'http://127.0.0.1:9/old/',
    runs: 5, head: 'abcdef0',
    fetchImpl: async url => url.endsWith('.wasm')
      ? new Response('\0asm' + 'x'.repeat(70000),
          { headers: { 'content-type': 'application/wasm' } })
      : url.endsWith('app.js')
        ? new Response(url.includes('/old/')
            ? "import('./app_bg.wasm')//old"
            : "import('./app_bg.wasm')")
        : htmlRes('<script src="app.js"></script>' +
            "<script>init('./app_bg.wasm')</script>") })
  assert.equal(clean.passed, false)
  assert.equal(clean.verdict, 'measured-manual-pending')
  assert.equal(clean.new.runs[0].unmeasuredAssetCount, 0)
  assert.equal(clean.unmeasuredWarning, undefined)
})

test('extensionless inline imports are measured or counted external', async () => {
  // import 'https://esm.sh/lit' and import('./lazy-chunk') name
  // no .js, so the quoted-path pattern missed both: a CDN bundle
  // read as no external load and the clean verdict stood. A bare
  // specifier resolves through the import map, not the page URL,
  // and a ${} template names no single file; neither is fetched.
  const html = "<script type=module>import 'https://esm.sh/lit';" +
    "import('./lazy-chunk'); import { x } from '../shared';" +
    "import 'lit'; import(`./chunk-${name}.js`)</script>"
  assert.deepEqual(assetUrls(html, 'http://127.0.0.1:9/app/'),
    ['http://127.0.0.1:9/app/lazy-chunk', 'http://127.0.0.1:9/shared'])
  assert.equal(externalAssetCount(html, 'http://127.0.0.1:9/app/'), 1)
  const report = await compareLoads({
    newUrl: 'http://127.0.0.1:9/new/', oldUrl: 'http://127.0.0.1:9/old/',
    runs: 5, head: 'abcdef0',
    fetchImpl: async url => url.endsWith('.wasm')
      ? new Response('\0asm' + 'x'.repeat(70000),
          { headers: { 'content-type': 'application/wasm' } })
      : url.includes('app.js')
        ? new Response('x')
        : htmlRes('<script src="app.js"></script>' +
            "<script>init('./app_bg.wasm')</script>" +
            (url.includes('/new/')
              ? "<script type=module>import 'https://esm.sh/lit'</script>"
              : '')) })
  assert.equal(report.passed, false)
  assert.equal(report.new.runs[0].externalAssetCount, 1)
  assert.match(report.externalWarning, /cross-origin assets/)
  assert.equal(report.verdict, 'measured-with-warnings-manual-pending')
})

test('oversized body without a reader is a recorded failure', async () => {
  const fetchImpl = async url => ({
    status: 200, url, body: null,
    headers: { get: () => 'text/html' },
    arrayBuffer: async () => new ArrayBuffer(64 * 1024 * 1024 + 1)
  })
  const report = await compareLoads({
    newUrl: 'http://127.0.0.1:9/new/', oldUrl: 'http://127.0.0.1:9/old/',
    runs: 1, head: 'abcdef0', fetchImpl })
  assert.equal(report.passed, false)
  assert.match(report.new.failures[0].error, /byte cap/)
  assert.equal(report.new.runs[0].pageSha256, null)
})

test('importmap, SVG/input images, imagesrcset, style loads count external', async () => {
  const page = 'http://127.0.0.1:9/app/'
  // A bare specifier gets its address from the import map: an
  // extensionless CDN value there is a cross-origin load no
  // import statement spells out.
  assert.equal(externalAssetCount(
    '<script type="importmap">{"imports":{"lit":"https://esm.sh/lit"}}</script>' +
    '<script type="module">import "lit"</script>', page), 1)
  assert.equal(externalAssetCount(
    '<svg><image href="https://cdn.example/big.png"/></svg>', page), 1)
  assert.equal(externalAssetCount(
    '<input type="image" src="https://cdn.example/big.png">', page), 1)
  assert.equal(externalAssetCount(
    '<link rel="preload" as="image" ' +
    'imagesrcset="https://cdn.example/big.png 1x">', page), 1)
  assert.equal(externalAssetCount(
    '<style>@import url(https://cdn.example/theme);</style>', page), 1)
  // localhost. and 0.0.0.0 are the loopback server too: the
  // same build across those spellings is flagged, not clean.
  const wasm = new Uint8Array([0, 0x61, 0x73, 0x6d, 1, 0, 0, 0])
  const fetchImpl = async url => url.endsWith('.wasm')
    ? new Response(wasm, { headers: { 'content-type': 'application/wasm' } })
    : htmlRes("<script>init('./app_bg.wasm')</script>")
  for (const newUrl of ['http://localhost.:8765/dist/',
    'http://0.0.0.0:8765/dist/']) {
    const report = await compareLoads({
      newUrl, oldUrl: 'http://127.0.0.1:8765/dist/',
      runs: 5, head: 'abc1234', fetchImpl })
    assert.equal(report.verdict, 'measured-with-warnings-manual-pending',
      newUrl)
    assert.match(report.warning, /same URL/)
  }
  // A credential riding in a content-type parameter, or a bare
  // provider token in an error, never reaches the report.
  const leak = await compareLoads({
    newUrl: 'http://127.0.0.1:9/new/', oldUrl: 'http://127.0.0.1:9/old/',
    runs: 1,
    fetchImpl: async () => new Response('{}', {
      headers: {
        'content-type': 'application/json; access_token=plantedsecret123'
      } }) })
  assert.ok(!JSON.stringify(leak).includes('plantedsecret123'))
  const bare = await compareLoads({
    newUrl: 'http://127.0.0.1:9/new/', oldUrl: 'http://127.0.0.1:9/old/',
    runs: 1,
    fetchImpl: async () => {
      throw new Error('failed ghp_' + 'A'.repeat(36))
    } })
  assert.ok(!JSON.stringify(bare).includes('ghp_'))
})

test('inert or fake wasm references do not satisfy the wasm check', async () => {
  // A wasm path in visible text, a template, noscript, a
  // data-src attribute, a JSON-LD block, or the ignored inline
  // body of a src script loads nothing in a JS phone browser;
  // each used to earn the clean verdict for a wasm-less build.
  const page = 'http://127.0.0.1:9/app/'
  for (const html of [
    "<p>init('./app_bg.wasm')</p>",
    "<template><script>init('./app_bg.wasm')</script></template>",
    "<template><template><script>init('./app_bg.wasm')</script>" +
      '</template></template>',
    "<noscript><script>init('./app_bg.wasm')</script></noscript>",
    '<script data-src="app_bg.wasm"></script>',
    '<script type="application/ld+json">' +
      '{"wasm":"./app_bg.wasm"}</script>',
    "<script src=\"app.js\">init('./app_bg.wasm')</script>"
  ]) {
    assert.ok(!assetUrls(html, page).some(url => url.endsWith('.wasm')),
      html)
  }
  const report = await compareLoads({
    newUrl: 'http://127.0.0.1:9/new/', oldUrl: 'http://127.0.0.1:9/old/',
    runs: 5, head: 'abcdef0',
    fetchImpl: async url => url.includes('app.js')
      ? new Response(url.includes('/old/') ? 'y' : 'x')
      : htmlRes('<script src="app.js"></script>' +
          "<p>init('./app_bg.wasm')</p>") })
  assert.equal(report.passed, false)
  assert.equal(report.new.runs[0].wasmAssets.length, 0)
  assert.match(report.wasmWarning, /no real \.wasm asset/)
  assert.equal(report.verdict, 'measured-with-warnings-manual-pending')
})

test('meta refresh, frame, entity URL, unquoted srcset are caught', async () => {
  const page = 'http://127.0.0.1:9/app/'
  assert.equal(externalAssetCount(
    '<frameset><frame src="https://cdn.example/heavy.html"></frameset>',
    page), 1)
  assert.equal(externalAssetCount(
    '<script src="https&#58;//cdn.example/x.js"></script>', page), 1)
  assert.deepEqual(assetUrls('<img srcset=hero.png>', page),
    ['http://127.0.0.1:9/app/hero.png'])
  // An out-of-range numeric entity is a broken reference, not
  // a crashed gate session with no report at all.
  assert.equal(assetUrls(
    '<script src="&#999999999;.js"></script>', page).length, 1)
  const report = await compareLoads({
    newUrl: 'http://127.0.0.1:9/new/', oldUrl: 'http://127.0.0.1:9/old/',
    runs: 5, head: 'abcdef0',
    fetchImpl: async url => url.endsWith('.wasm')
      ? new Response('\0asm' + 'x'.repeat(70000),
          { headers: { 'content-type': 'application/wasm' } })
      : url.includes('app.js')
        ? new Response(url.includes('/old/') ? 'y' : 'x')
        : htmlRes('<script src="app.js"></script>' +
            "<script>init('./app_bg.wasm')</script>" +
            (url.includes('/new/')
              ? '<meta http-equiv="refresh" ' +
                'content="0; url=https://elsewhere.example/">'
              : '')) })
  assert.equal(report.passed, false)
  assert.equal(report.new.runs[0].metaRefresh, true)
  assert.match(report.refreshWarning, /meta refresh/)
  assert.equal(report.verdict, 'measured-with-warnings-manual-pending')
})

test('worker, service worker, and element-src loads are flagged', async () => {
  // None of these name an import or an attribute in the HTML:
  // a SharedWorker, a service worker registration, and a created
  // element's src assignment each shipped the bundle from a CDN
  // under the clean verdict. location.href is navigation and
  // stays clean.
  for (const js of [
    "new SharedWorker('https://cdn.example/worker.js')",
    "navigator.serviceWorker.register('https://cdn.example/sw.js')",
    "const s=document.createElement('script');" +
      "s.src='https://cdn.example/bundle'",
    "const i=new Image();i.src='https://cdn.example/big.png'",
    "el.setAttribute('src','https://cdn.example/bundle')"
  ]) {
    const report = await compareLoads({
      newUrl: 'http://127.0.0.1:9/new/', oldUrl: 'http://127.0.0.1:9/old/',
      runs: 5, head: 'abcdef0',
      fetchImpl: async url => url.endsWith('.wasm')
        ? new Response('\0asm' + 'x'.repeat(70000),
            { headers: { 'content-type': 'application/wasm' } })
        : url.includes('app.js')
          ? new Response(url.includes('/old/') ? 'y' : js)
          : htmlRes('<script src="app.js"></script>' +
              "<script>init('./app_bg.wasm')</script>") })
    assert.equal(report.passed, false, js)
    assert.equal(report.new.runs[0].externalAssetCount, 1, js)
    assert.equal(report.verdict,
      'measured-with-warnings-manual-pending', js)
  }
  const nav = await compareLoads({
    newUrl: 'http://127.0.0.1:9/new/', oldUrl: 'http://127.0.0.1:9/old/',
    runs: 5, head: 'abcdef0',
    fetchImpl: async url => url.endsWith('.wasm')
      ? new Response('\0asm' + 'x'.repeat(70000),
          { headers: { 'content-type': 'application/wasm' } })
      : url.includes('app.js')
        ? new Response(url.includes('/old/')
            ? 'y' : "location.href='https://example.com/watch'")
        : htmlRes('<script src="app.js"></script>' +
            "<script>init('./app_bg.wasm')</script>") })
  assert.equal(nav.new.runs[0].externalAssetCount, 0)
  assert.equal(nav.verdict, 'measured-manual-pending')
})

test('identical copy under another URL is flagged; CLI exit carries verdict', async () => {
  const fetchImpl = async url => url.endsWith('.wasm')
    ? new Response('\0asm' + 'x'.repeat(70000),
        { headers: { 'content-type': 'application/wasm' } })
    : url.includes('app.js')
      ? new Response('x')
      : htmlRes('<script src="app.js"></script>' +
          "<script>init('./app_bg.wasm')</script>")
  const copy = await compareLoads({
    newUrl: 'http://127.0.0.1:9/new/', oldUrl: 'http://127.0.0.1:9/copy/',
    runs: 5, head: 'abcdef0', fetchImpl })
  assert.equal(copy.passed, false)
  assert.match(copy.sameContentWarning, /identical bytes/)
  assert.equal(copy.verdict, 'measured-with-warnings-manual-pending')
  assert.equal(copy.new.runs[0].contentFingerprint,
    copy.old.runs[0].contentFingerprint)
  // The CLI exit code must not read a warned measurement as
  // success, and a clean one still exits 0 with passed false.
  const server = createServer((req, res) => {
    if (req.url.endsWith('.wasm')) {
      res.setHeader('content-type', 'application/wasm')
      res.end(Buffer.concat([Buffer.from([0, 0x61, 0x73, 0x6d]),
        Buffer.alloc(70000)]))
    } else if (req.url.includes('app.js')) {
      res.end(req.url.includes('/old/') ? 'y' : 'x')
    } else {
      res.setHeader('content-type', 'text/html')
      res.end('<script src="app.js"></script>' +
        "<script>init('./app_bg.wasm')</script>")
    }
  })
  await new Promise(resolve => server.listen(0, '127.0.0.1', resolve))
  const run = args => new Promise(resolve => execFile(process.execPath,
    [new URL('./gate-measure.mjs', import.meta.url).pathname, ...args],
    (error, stdout) => resolve({ code: error?.code ?? 0, stdout })))
  try {
    const base = `http://127.0.0.1:${server.address().port}`
    const clean = await run(['--new', `${base}/new/`, '--old',
      `${base}/old/`, '--runs', '5', '--head', 'abcdef0'])
    assert.equal(clean.code, 0)
    assert.equal(JSON.parse(clean.stdout).passed, false)
    const same = await run(['--new', `${base}/new/`, '--old',
      `${base}/new/`, '--runs', '5', '--head', 'abcdef0'])
    assert.equal(same.code, 1)
    assert.equal(JSON.parse(same.stdout).passed, false)
  } finally { server.close() }
})

test('duplicate spellings, stub wasm, HTML-body JS earn no clean verdict', async () => {
  // One file under query/percent spellings is one load; counting
  // every spelling inflated a build total by repetition. The
  // page naming itself is not an asset either.
  assert.deepEqual(assetUrls(
    '<script src="app.js?v=1"></script>' +
    '<script src="app.js?v=2"></script>' +
    '<script src="%61pp.js"></script>' +
    '<link rel="canonical" href="other.html">' +
    '<a href="index.html">self</a><script src="./"></script>',
    'http://127.0.0.1:9/app/'),
    ['http://127.0.0.1:9/app/app.js?v=1'])
  // Inline style url() loads like a style block, and a canonical
  // link loads nothing.
  assert.equal(externalAssetCount(
    '<div style="background:url(https://cdn.example/big.png)"></div>' +
    '<link rel="canonical" href="https://cdn.example/app/">',
    'http://127.0.0.1:9/app/'), 1)
  const base = {
    newUrl: 'http://127.0.0.1:9/new/', oldUrl: 'http://127.0.0.1:9/old/',
    runs: 5, head: 'abcdef0' }
  // A stub wasm beside a JS shell is not the Rust dist.
  const stub = await compareLoads({ ...base,
    fetchImpl: async url => url.endsWith('.wasm')
      ? new Response('\0asm' + 'x'.repeat(96),
          { headers: { 'content-type': 'application/wasm' } })
      : url.includes('app.js')
        ? new Response(url.includes('/old/') ? 'y' : 'x')
        : htmlRes('<script src="app.js"></script>' +
            "<script>init('./app_bg.wasm')</script>") })
  assert.equal(stub.passed, false)
  assert.match(stub.wasmWarning, /stub-sized/)
  assert.equal(stub.verdict, 'measured-with-warnings-manual-pending')
  // The SPA fallback shell served as text/plain evaded the
  // content-type check; the HTML body itself is the failure.
  const fallback = await compareLoads({ ...base,
    fetchImpl: async url => url.endsWith('.wasm')
      ? new Response('\0asm' + 'x'.repeat(70000),
          { headers: { 'content-type': 'application/wasm' } })
      : url.includes('app.js')
        ? new Response(url.includes('/old/')
            ? 'y' : '<!doctype html><html>shell</html>',
            { headers: { 'content-type': 'text/plain' } })
        : htmlRes('<script src="app.js"></script>' +
            "<script>init('./app_bg.wasm')</script>") })
  assert.equal(fallback.passed, false)
  assert.match(fallback.new.failures[0].error, /HTML body/)
  assert.equal(fallback.verdict,
    'measured-with-failures-manual-pending')
  // A computed boot load names no countable file.
  const dynamic = await compareLoads({ ...base,
    fetchImpl: async url => url.endsWith('.wasm')
      ? new Response('\0asm' + 'x'.repeat(70000),
          { headers: { 'content-type': 'application/wasm' } })
      : url.includes('app.js')
        ? new Response(url.includes('/old/') ? 'y' : 'x')
        : htmlRes('<script src="app.js"></script>' +
            "<script>init('./app_bg.wasm');" +
            'import(`./${name}.js`)</script>') })
  assert.equal(dynamic.passed, false)
  assert.equal(dynamic.new.runs[0].dynamicLoadCount, 1)
  assert.match(dynamic.dynamicWarning, /computed address/)
  assert.equal(dynamic.verdict,
    'measured-with-warnings-manual-pending')
  // The same computed load inside a fetched JS asset (the dist
  // bridge loads its player/extractor with import(url)) named no
  // literal reference, so it vanished from every count and the
  // verdict read clean. An empty import() in a comment is not a
  // load and must not warn the other build.
  const fetchedDynamic = await compareLoads({ ...base,
    fetchImpl: async url => url.endsWith('.wasm')
      ? new Response('\0asm' + 'x'.repeat(70000),
          { headers: { 'content-type': 'application/wasm' } })
      : url.includes('app.js')
        ? new Response(url.includes('/old/')
            ? '// pulled in with dynamic import()'
            : "const u = './bundle.js'; import(u)")
        : htmlRes('<script src="app.js"></script>' +
            "<script>init('./app_bg.wasm')</script>") })
  assert.equal(fetchedDynamic.passed, false)
  assert.equal(fetchedDynamic.new.runs[0].dynamicLoadCount, 1)
  assert.equal(fetchedDynamic.new.runs[0].externalAssetCount, 0)
  assert.equal(fetchedDynamic.new.runs[0].unmeasuredAssetCount, 0)
  assert.equal(fetchedDynamic.old.runs[0].dynamicLoadCount, 0)
  assert.match(fetchedDynamic.dynamicWarning, /inline, handler, or fetched/)
  assert.equal(fetchedDynamic.verdict,
    'measured-with-warnings-manual-pending')
  // A copy of the old build plus one dummy asset is still the
  // old build compared against itself.
  const copyPlus = await compareLoads({ ...base,
    fetchImpl: async url => url.endsWith('.wasm')
      ? new Response('\0asm' + 'x'.repeat(70000),
          { headers: { 'content-type': 'application/wasm' } })
      : url.includes('app.js')
        ? new Response('x')
        : htmlRes('<script src="app.js"></script>' +
            (url.includes('/new/')
              ? "<script>init('./app_bg.wasm')</script>" : '')) })
  assert.equal(copyPlus.passed, false)
  assert.match(copyPlus.sameContentWarning, /identical bytes/)
  assert.equal(copyPlus.verdict,
    'measured-with-warnings-manual-pending')
})

test('query redirect flagged; --out never overwrites evidence', async () => {
  const server = createServer((req, res) => {
    if (req.url === '/new/') {
      res.statusCode = 302
      res.setHeader('location', '/new/?build=light')
      res.end()
    } else if (req.url.endsWith('.wasm')) {
      res.setHeader('content-type', 'application/wasm')
      res.end(Buffer.concat([Buffer.from([0, 0x61, 0x73, 0x6d]),
        Buffer.alloc(70000)]))
    } else if (req.url.includes('app.js')) {
      res.end(req.url.includes('/old/') ? 'y' : 'x')
    } else {
      res.setHeader('content-type', 'text/html')
      res.end('<script src="app.js"></script>' +
        "<script>init('./app_bg.wasm')</script>")
    }
  })
  await new Promise(resolve => server.listen(0, '127.0.0.1', resolve))
  const run = args => new Promise(resolve => execFile(process.execPath,
    [new URL('./gate-measure.mjs', import.meta.url).pathname, ...args],
    (error, stdout, stderr) =>
      resolve({ code: error?.code ?? 0, stdout, stderr })))
  try {
    const base = `http://127.0.0.1:${server.address().port}`
    const report = await compareLoads({
      newUrl: `${base}/new/`, oldUrl: `${base}/old/`,
      runs: 5, head: 'abcdef0' })
    assert.equal(report.passed, false)
    assert.equal(report.new.runs[0].queryRedirect, true)
    assert.match(report.redirectWarning, /redirect target/)
    assert.equal(report.verdict,
      'measured-with-warnings-manual-pending')
    // Rerunning into the same --out file must not erase the
    // earlier report; the JSON still prints, the exit is 2.
    const { mkdtemp, readFile } = await import('node:fs/promises')
    const { tmpdir } = await import('node:os')
    const dir = await mkdtemp(`${tmpdir()}/gate-measure-`)
    const out = `${dir}/gate-load.json`
    const args = ['--new', `${base}/old/`, '--old',
      `${base}/other/`, '--runs', '5', '--head', 'abcdef0',
      '--out', out]
    const first = await run(args)
    assert.equal(first.code, 0)
    const kept = await readFile(out, 'utf8')
    const second = await run(args)
    assert.equal(second.code, 2)
    assert.equal(JSON.parse(second.stdout).passed, false)
    assert.equal(await readFile(out, 'utf8'), kept)
  } finally { server.close() }
})

test('Refresh header navigates the phone like a meta refresh', async () => {
  // Node fetch ignores a Refresh response header, a phone
  // browser does not: the measured shell is one it leaves, so
  // the clean verdict must not stand. The target URL itself is
  // not evidence and stays out of the report.
  const report = await compareLoads({
    newUrl: 'http://127.0.0.1:9/new/', oldUrl: 'http://127.0.0.1:9/old/',
    runs: 5, head: 'abcdef0',
    fetchImpl: async url => url.endsWith('.wasm')
      ? new Response('\0asm' + 'x'.repeat(70000),
          { headers: { 'content-type': 'application/wasm' } })
      : url.includes('app.js')
        ? new Response(url.includes('/old/') ? 'y' : 'x')
        : new Response('<script src="app.js"></script>' +
            "<script>init('./app_bg.wasm')</script>",
            { headers: { 'content-type': 'text/html',
              ...(url.includes('/new/')
                ? { refresh: '0; url=https://elsewhere.example/' }
                : {}) } }) })
  assert.equal(report.passed, false)
  assert.equal(report.new.runs[0].metaRefresh, true)
  assert.equal(report.old.runs[0].metaRefresh, false)
  assert.match(report.refreshWarning, /Refresh header/)
  assert.ok(!JSON.stringify(report).includes('elsewhere.example'))
  assert.equal(report.verdict, 'measured-with-warnings-manual-pending')
})

test('speculative loads are counted: prefetch, prerender, rules, Link', async () => {
  // A phone fetches prefetch/prerender targets, speculation-rule
  // documents, and Link-header preloads in the background; none
  // named a load attribute the scans counted, so that weight (or
  // a whole cross-origin bundle) vanished under the clean
  // verdict. Inert copies and broken JSON load nothing.
  const page = 'http://127.0.0.1:9/app/'
  assert.deepEqual(assetUrls(
    '<link rel="prefetch" href="heavy.js">', page),
    ['http://127.0.0.1:9/app/heavy.js'])
  assert.equal(externalAssetCount(
    '<link rel="prerender" href="https://cdn.example/heavy">',
    page), 1)
  const rules = '<script type="speculationrules">' +
    '{"prerender":[{"urls":["https://cdn.example/heavy"]}],' +
    '"prefetch":[{"urls":["chunk.js"]}]}</script>'
  assert.deepEqual(assetUrls(rules, page),
    ['http://127.0.0.1:9/app/chunk.js'])
  assert.equal(externalAssetCount(rules, page), 1)
  assert.equal(externalAssetCount(
    '<template>' + rules + '</template>', page), 0)
  assert.deepEqual(assetUrls(
    '<script type="speculationrules">not json</script>', page), [])
  const base = {
    newUrl: 'http://127.0.0.1:9/new/', oldUrl: 'http://127.0.0.1:9/old/',
    runs: 5, head: 'abcdef0' }
  const shell = link => async url => url.endsWith('.wasm')
    ? new Response('\0asm' + 'x'.repeat(70000),
        { headers: { 'content-type': 'application/wasm' } })
    : url.includes('chunk.js')
      ? new Response('zzzz')
      : url.includes('app.js')
        ? new Response(url.includes('/old/') ? 'y' : 'x')
        : new Response('<script src="app.js"></script>' +
            "<script>init('./app_bg.wasm')</script>",
            { headers: { 'content-type': 'text/html',
              ...(url.includes('/new/') && link ? { link } : {}) } })
  // Cross-origin Link preload: flagged external, warned verdict,
  // and its signed query never rides into the report.
  const external = await compareLoads({ ...base,
    fetchImpl: shell('<https://cdn.example/bundle.js?token=sekret>; ' +
      'rel=preload; as=script') })
  assert.equal(external.passed, false)
  assert.equal(external.new.runs[0].externalAssetCount, 1)
  assert.match(external.externalWarning, /cross-origin assets/)
  assert.ok(!JSON.stringify(external).includes('sekret'))
  assert.equal(external.verdict,
    'measured-with-warnings-manual-pending')
  // Same-origin Link prefetch is measured like the same <link>
  // tag; a canonical Link loads nothing and stays uncounted.
  const counted = await compareLoads({ ...base,
    fetchImpl: shell('<chunk.js>; rel=prefetch, ' +
      '<https://cdn.example/app/>; rel="canonical"') })
  assert.equal(counted.passed, false)
  assert.equal(counted.new.runs[0].externalAssetCount, 0)
  assert.equal(counted.new.runs[0].assetCount, 3)
  assert.equal(counted.verdict, 'measured-manual-pending')
})

test('XHR-loaded code assets are flagged like fetch-loaded ones', async () => {
  // codeRefs knew fetch('...js') but not the older spelling of
  // the same load, XMLHttpRequest.open(method, url): a fetched
  // loader pulling its bundle (or a lazy chunk) over XHR read
  // as self-contained under the clean verdict. XHR to a data
  // endpoint is app behavior, like fetch of data, and stays
  // clean.
  const base = {
    newUrl: 'http://127.0.0.1:9/new/', oldUrl: 'http://127.0.0.1:9/old/',
    runs: 5, head: 'abcdef0' }
  const shell = js => async url => url.endsWith('.wasm')
    ? new Response('\0asm' + 'x'.repeat(70000),
        { headers: { 'content-type': 'application/wasm' } })
    : url.includes('app.js')
      ? new Response(url.includes('/old/') ? 'y' : js)
      : htmlRes('<script src="app.js"></script>' +
          "<script>init('./app_bg.wasm')</script>")
  const xhr = await compareLoads({ ...base,
    fetchImpl: shell(
      "const a=new XMLHttpRequest();" +
      "a.open('GET','https://cdn.example/bundle.js');a.send();" +
      "const b=new XMLHttpRequest();" +
      "b.open('GET','./lazy-chunk.js');b.send()") })
  assert.equal(xhr.passed, false)
  assert.equal(xhr.new.runs[0].externalAssetCount, 1)
  assert.equal(xhr.new.runs[0].unmeasuredAssetCount, 1)
  assert.match(xhr.externalWarning, /cross-origin assets/)
  assert.equal(xhr.verdict, 'measured-with-warnings-manual-pending')
  const data = await compareLoads({ ...base,
    fetchImpl: shell(
      "const a=new XMLHttpRequest();" +
      "a.open('GET','https://api.example/search?q=lofi');a.send()") })
  assert.equal(data.passed, false)
  assert.equal(data.new.runs[0].externalAssetCount, 0)
  assert.equal(data.verdict, 'measured-manual-pending')
})

test('computed element-src loads are flagged like computed imports', async () => {
  // Literal element loads (s.src = 'https://cdn/...') are flagged
  // by codeRefs and computed imports by countDynamicLoads, but
  // the lazy-load spelling between them was neither: a heavy
  // image named only in data-src (loads nothing by itself) and
  // assigned from a variable, plus setAttribute('src', url),
  // read as a self-contained build under the clean verdict.
  // location.href is navigation and a == comparison loads
  // nothing; neither may inflate the count.
  const base = {
    newUrl: 'http://127.0.0.1:9/new/', oldUrl: 'http://127.0.0.1:9/old/',
    runs: 5, head: 'abcdef0' }
  const report = await compareLoads({ ...base,
    fetchImpl: async url => url.endsWith('.wasm')
      ? new Response('\0asm' + 'x'.repeat(70000),
          { headers: { 'content-type': 'application/wasm' } })
      : url.includes('app.js')
        ? new Response(url.includes('/old/')
            ? 'y'
            : "const i=document.querySelector('img');" +
              'i.src=i.dataset.src;' +
              "el.setAttribute('src',bundleUrl);" +
              'location.href=nextPage;' +
              'if (i.src == current) {}')
        : htmlRes('<script src="app.js"></script>' +
            "<script>init('./app_bg.wasm')</script>" +
            '<img data-src="https://cdn.example/heavy.png">') })
  assert.equal(report.passed, false)
  assert.equal(report.new.runs[0].dynamicLoadCount, 2)
  assert.equal(report.new.runs[0].externalAssetCount, 0)
  assert.equal(report.new.runs[0].unmeasuredAssetCount, 0)
  assert.equal(report.old.runs[0].dynamicLoadCount, 0)
  assert.match(report.dynamicWarning, /element src\/href/)
  assert.equal(report.verdict, 'measured-with-warnings-manual-pending')
})

test('quoted url() in an inline style is counted like unquoted', async () => {
  // style="background:url(https://cdn.example/big.png)" was
  // counted, but the idiomatic quoted spelling
  // style="background:url('https://cdn.example/big.png')" ended
  // the attribute capture at the inner quote, before the
  // address: a cross-origin hero image (or a same-origin one)
  // vanished from both totals under the clean verdict. Either
  // nesting of the two quote kinds loads the same file.
  const page = 'http://127.0.0.1:9/app/'
  assert.equal(externalAssetCount(
    '<div style="background:url(\'https://cdn.example/big.png\')"></div>',
    page), 1)
  assert.equal(externalAssetCount(
    "<div style='background:url(\"https://cdn.example/big.png\")'></div>",
    page), 1)
  assert.deepEqual(assetUrls(
    '<div style="background:url(\'hero.png\')"></div>', page),
    ['http://127.0.0.1:9/app/hero.png'])
  const report = await compareLoads({
    newUrl: 'http://127.0.0.1:9/new/', oldUrl: 'http://127.0.0.1:9/old/',
    runs: 5, head: 'abcdef0',
    fetchImpl: async url => url.endsWith('.wasm')
      ? new Response('\0asm' + 'x'.repeat(70000),
          { headers: { 'content-type': 'application/wasm' } })
      : url.includes('app.js')
        ? new Response(url.includes('/old/') ? 'y' : 'x')
        : htmlRes('<script src="app.js"></script>' +
            "<script>init('./app_bg.wasm')</script>" +
            (url.includes('/new/')
              ? '<div style="background:' +
                "url('https://cdn.example/big.png')\"></div>"
              : '')) })
  assert.equal(report.passed, false)
  assert.equal(report.new.runs[0].externalAssetCount, 1)
  assert.equal(report.old.runs[0].externalAssetCount, 0)
  assert.match(report.externalWarning, /cross-origin assets/)
  assert.equal(report.verdict, 'measured-with-warnings-manual-pending')
})

test('handler, comment-gap, bracket, and computed loads are caught', async () => {
  // Load spellings the scans missed, each earning the clean
  // verdict for a build shipping weight from a CDN: an inline
  // event handler (no script block at all), a comment between
  // the load keyword and its string, the bracket assignment
  // s['src'], a literal .poster assignment, and the computed
  // template/concat spellings in every load API except import()
  // (the only one held to that rule). Inert handlers, a literal
  // address after a comment, and location navigation stay clean.
  const base = {
    newUrl: 'http://127.0.0.1:9/new/', oldUrl: 'http://127.0.0.1:9/old/',
    runs: 5, head: 'abcdef0' }
  const shell = (extraHtml = '', js = 'x') => async url =>
    url.endsWith('.wasm')
      ? new Response('\0asm' + 'x'.repeat(70000),
          { headers: { 'content-type': 'application/wasm' } })
      : url.includes('app.js')
        ? new Response(url.includes('/old/') ? 'y' : js)
        : htmlRes('<script src="app.js"></script>' +
            "<script>init('./app_bg.wasm')</script>" +
            (url.includes('/new/') ? extraHtml : ''))
  for (const [label, fetchImpl] of [
    ['handler import', shell(
      '<body onload="import(\'https://cdn.example/bundle.js\')">')],
    ['handler toggle', shell(
      '<details open ontoggle="import(\'https://esm.sh/lit\')">')],
    ['fetched import comment', shell('',
      "import /*c*/ 'https://cdn.example/bundle.js'")],
    ['inline extensionless import comment', shell(
      "<script type=module>import /*c*/ 'https://esm.sh/lit'</script>")],
    ['worker comment', shell('',
      "new /*c*/ Worker(/*c*/'https://cdn.example/worker.js')")],
    ['bracket src', shell('',
      "const s=document.createElement('script');" +
      "s['src']='https://cdn.example/bundle'")],
    ['poster literal', shell('',
      "v.poster='https://cdn.example/big.jpg'")]
  ]) {
    const report = await compareLoads({ ...base, fetchImpl })
    assert.equal(report.passed, false, label)
    assert.equal(report.new.runs[0].externalAssetCount, 1, label)
    assert.equal(report.verdict,
      'measured-with-warnings-manual-pending', label)
  }
  for (const [label, fetchImpl] of [
    ['src concat', shell('',
      "const s=document.createElement('script');" +
      "s.src='https://'+'cdn.example/bundle'")],
    ['src template', shell(
      '<script>const i=new Image();' +
      'i.src=`https://cdn.example/${name}.png`</script>')],
    ['worker concat', shell('',
      "new Worker('https://'+'cdn.example/worker.js')")],
    ['setAttribute template', shell(
      "<script>el.setAttribute('src'," +
      '`https://cdn.example/${name}`)</script>')],
    ['bracket variable', shell('', "s['src']=bundleUrl")],
    ['handler dynamic', shell(
      '<img src="app.js" onerror="this.src=this.dataset.fallback">')]
  ]) {
    const report = await compareLoads({ ...base, fetchImpl })
    assert.equal(report.passed, false, label)
    assert.ok(report.new.runs[0].dynamicLoadCount >= 1, label)
    assert.match(report.dynamicWarning, /computed address/, label)
    assert.equal(report.verdict,
      'measured-with-warnings-manual-pending', label)
  }
  for (const [label, fetchImpl] of [
    ['inert handler', shell(
      '<template><body onload="import(' +
      '\'https://cdn.example/x.js\')"></template>')],
    ['literal after comment', shell(
      "<script>import(/*c*/'./app_bg.wasm')</script>")],
    ['location concat', shell('', "location.href='https://'+host")],
    ['location bracket', shell('', "location['href']=nextPage")]
  ]) {
    const report = await compareLoads({ ...base, fetchImpl })
    assert.equal(report.passed, false, label)
    assert.equal(report.new.runs[0].externalAssetCount, 0, label)
    assert.equal(report.new.runs[0].dynamicLoadCount, 0, label)
    assert.equal(report.verdict, 'measured-manual-pending', label)
  }
})

test('SVG xlink:href loads are counted, not clean', async () => {
  // xlink:href is how SVG script/image/use/feImage name their
  // load; the colon kept it outside the src/href attribute
  // boundary, so a CDN bundle named only there vanished from
  // both totals under the clean verdict.
  const page = 'http://127.0.0.1:9/app/'
  assert.equal(externalAssetCount(
    '<svg><script xlink:href="https://cdn.example/bundle.js">' +
    '</script></svg>', page), 1)
  assert.equal(externalAssetCount(
    '<svg><image xlink:href="https://cdn.example/heavy.png">' +
    '</image></svg>', page), 1)
  assert.deepEqual(assetUrls(
    '<svg><use xlink:href="./sprite.svg#icon"></use></svg>', page),
    ['http://127.0.0.1:9/app/sprite.svg'])
  // Lookalikes load nothing: a data- attribute and a link.
  assert.equal(externalAssetCount(
    '<svg><image data-xlink:href="https://cdn.example/x.png">' +
    '</image><a xlink:href="https://cdn.example/page">x</a></svg>',
    page), 0)
  const report = await compareLoads({
    newUrl: 'http://127.0.0.1:9/new/', oldUrl: 'http://127.0.0.1:9/old/',
    runs: 5, head: 'abcdef0',
    fetchImpl: async url => url.endsWith('.wasm')
      ? new Response('\0asm' + 'x'.repeat(70000),
          { headers: { 'content-type': 'application/wasm' } })
      : url.includes('app.js')
        ? new Response(url.includes('/old/') ? 'y' : 'x')
        : htmlRes('<script src="app.js"></script>' +
            "<script>init('./app_bg.wasm')</script>" +
            (url.includes('/new/')
              ? '<svg><script ' +
                'xlink:href="https://cdn.example/bundle.js">' +
                '</script></svg>'
              : '')) })
  assert.equal(report.passed, false)
  assert.equal(report.new.runs[0].externalAssetCount, 1)
  assert.match(report.externalWarning, /cross-origin/)
  assert.equal(report.verdict, 'measured-with-warnings-manual-pending')
})

test('worklet addModule loads are counted, not clean', async () => {
  // Worklet.addModule(url) loads a module script like a worker,
  // but named no import, worker, or element src: a bundle
  // shipped only through audioWorklet/paintWorklet.addModule
  // vanished from both totals under the clean verdict, in
  // fetched and inline scripts, extensionless included, and
  // its computed spellings counted as no dynamic load either.
  // The bracket spelling and a bare extensionless inline
  // address (a relative URL, not a bare specifier) evaded the
  // same way.
  const base = {
    newUrl: 'http://127.0.0.1:9/new/', oldUrl: 'http://127.0.0.1:9/old/',
    runs: 5, head: 'abcdef0' }
  const shell = (extraHtml = '', js = 'x') => async url =>
    url.endsWith('.wasm')
      ? new Response('\0asm' + 'x'.repeat(70000),
          { headers: { 'content-type': 'application/wasm' } })
      : url.includes('app.js')
        ? new Response(url.includes('/old/') ? 'y' : js)
        : url.endsWith('/w')
          ? new Response('z'.repeat(10))
          : htmlRes('<script src="app.js"></script>' +
              "<script>init('./app_bg.wasm')</script>" +
              (url.includes('/new/') ? extraHtml : ''))
  for (const [label, fetchImpl, field] of [
    ['fetched audio worklet', shell('',
      "ctx.audioWorklet.addModule('https://cdn.example/w.js')"),
      'externalAssetCount'],
    ['fetched paint worklet extensionless', shell('',
      "CSS.paintWorklet.addModule('https://cdn.example/w')"),
      'externalAssetCount'],
    ['inline extensionless', shell(
      "<script>ctx.audioWorklet.addModule('https://cdn.example/w')" +
      '</script>'), 'externalAssetCount'],
    ['handler extensionless', shell(
      '<body onload="ctx.audioWorklet.addModule(' +
      "'https://cdn.example/w')\">"), 'externalAssetCount'],
    ['same-origin lazy', shell('',
      "ctx.audioWorklet.addModule('./lazy-worklet.js')"),
      'unmeasuredAssetCount'],
    ['literal after comment', shell('',
      "ctx.audioWorklet.addModule(/*c*/'./lazy-worklet.js')"),
      'unmeasuredAssetCount'],
    ['fetched bracket', shell('',
      "ctx.audioWorklet['addModule']('https://cdn.example/w')"),
      'externalAssetCount']
  ]) {
    const report = await compareLoads({ ...base, fetchImpl })
    assert.equal(report.passed, false, label)
    assert.equal(report.new.runs[0][field], 1, label)
    assert.equal(report.new.runs[0].dynamicLoadCount, 0, label)
    assert.equal(report.verdict,
      'measured-with-warnings-manual-pending', label)
  }
  for (const [label, fetchImpl] of [
    ['variable', shell('', 'ctx.audioWorklet.addModule(moduleUrl)')],
    ['template', shell('',
      'ctx.audioWorklet.addModule(`https://cdn.example/${name}`)')],
    ['concat', shell('',
      "ctx.audioWorklet.addModule('https://' + host)")],
    ['bracket variable', shell('',
      "ctx.audioWorklet['addModule'](moduleUrl)")]
  ]) {
    const report = await compareLoads({ ...base, fetchImpl })
    assert.equal(report.passed, false, label)
    assert.ok(report.new.runs[0].dynamicLoadCount >= 1, label)
    assert.match(report.dynamicWarning, /computed address/, label)
    assert.equal(report.verdict,
      'measured-with-warnings-manual-pending', label)
  }
  // A worklet module that is the already-measured bundle adds
  // no uncounted weight and stays clean.
  const report = await compareLoads({ ...base, fetchImpl: shell('',
    "ctx.audioWorklet.addModule('./app.js')") })
  assert.equal(report.passed, false)
  assert.equal(report.new.runs[0].externalAssetCount, 0)
  assert.equal(report.new.runs[0].unmeasuredAssetCount, 0)
  assert.equal(report.new.runs[0].dynamicLoadCount, 0)
  assert.equal(report.verdict, 'measured-manual-pending')
  // A bare extensionless inline address is a relative URL:
  // measured as an asset (app.js, wasm, and w), not dropped
  // as a bare specifier and not flagged unmeasured.
  const bare = await compareLoads({ ...base, fetchImpl: shell(
    "<script>ctx.audioWorklet.addModule('w')</script>") })
  assert.equal(bare.new.runs[0].assetCount, 3)
  assert.equal(bare.new.runs[0].externalAssetCount, 0)
  assert.equal(bare.new.runs[0].unmeasuredAssetCount, 0)
  assert.equal(bare.new.runs[0].dynamicLoadCount, 0)
  assert.equal(bare.verdict, 'measured-manual-pending')
})

test('image-set string candidates are counted, not clean', async () => {
  // image-set() names candidates as bare strings as well as
  // url(): image-set("https://cdn.example/hero.png" 1x) loads
  // the same file, but no url() token appears, so a hero image
  // shipped only there (fetched CSS, <style> block, or inline
  // style) vanished from both totals under the clean verdict.
  // A type("...") descriptor string names no file and must
  // not be fetched as an asset.
  const page = 'http://127.0.0.1:9/app/'
  assert.equal(externalAssetCount(
    '<style>.h{background:' +
    'image-set("https://cdn.example/hero.png" 1x)}</style>', page), 1)
  assert.deepEqual(assetUrls(
    '<div style=\'background:' +
    'image-set("hero.png" 1x, "hero2x.png" 2x)\'></div>', page),
    ['http://127.0.0.1:9/app/hero.png',
     'http://127.0.0.1:9/app/hero2x.png'])
  assert.deepEqual(assetUrls(
    '<style>.h{background:' +
    'image-set("hero.avif" type("image/avif"))}</style>', page),
    ['http://127.0.0.1:9/app/hero.avif'])
  const report = await compareLoads({
    newUrl: 'http://127.0.0.1:9/new/', oldUrl: 'http://127.0.0.1:9/old/',
    runs: 5, head: 'abcdef0',
    fetchImpl: async url => url.endsWith('.wasm')
      ? new Response('\0asm' + 'x'.repeat(70000),
          { headers: { 'content-type': 'application/wasm' } })
      : url.endsWith('style.css')
        ? new Response(url.includes('/old/')
            ? 'y'
            : '.h{background:' +
              'image-set("https://cdn.example/hero.png" 1x)}')
        : url.includes('app.js')
          ? new Response(url.includes('/old/') ? 'y' : 'x')
          : htmlRes('<script src="app.js"></script>' +
              '<link rel="stylesheet" href="style.css">' +
              "<script>init('./app_bg.wasm')</script>") })
  assert.equal(report.passed, false)
  assert.equal(report.new.runs[0].externalAssetCount, 1)
  assert.equal(report.old.runs[0].externalAssetCount, 0)
  assert.match(report.externalWarning, /cross-origin assets/)
  assert.equal(report.verdict, 'measured-with-warnings-manual-pending')
})

test('declarative shadow DOM loads are counted, not clean', async () => {
  // A plain <template> is inert until cloned, but
  // shadowrootmode makes the parser attach the content as a
  // shadow root with no JS: an <img>/stylesheet/script inside
  // loads like light DOM, and stripping it with the inert
  // templates hid that weight from both totals. A plain
  // template nested inside the shadow content stays inert.
  const page = 'http://127.0.0.1:9/app/'
  const shadow = '<div><template shadowrootmode="open">' +
    '<img src="https://cdn.example/hero.png">' +
    '<link rel="stylesheet" href="https://cdn.example/x.css">' +
    "<script>import('https://cdn.example/bundle')</script>" +
    '<template><img src="https://cdn.example/inert.png"></template>' +
    '</template></div>'
  assert.equal(externalAssetCount(shadow, page), 3)
  assert.deepEqual(assetUrls(
    '<div><template shadowrootmode="closed">' +
    '<img src="hero.png"></template></div>', page),
    ['http://127.0.0.1:9/app/hero.png'])
  assert.equal(externalAssetCount(
    '<template><img src="https://cdn.example/hero.png"></template>',
    page), 0)
  const report = await compareLoads({
    newUrl: 'http://127.0.0.1:9/new/', oldUrl: 'http://127.0.0.1:9/old/',
    runs: 5, head: 'abcdef0',
    fetchImpl: async url => url.endsWith('.wasm')
      ? new Response('\0asm' + 'x'.repeat(70000),
          { headers: { 'content-type': 'application/wasm' } })
      : url.includes('app.js')
        ? new Response(url.includes('/old/') ? 'y' : 'x')
        : htmlRes('<script src="app.js"></script>' +
            "<script>init('./app_bg.wasm')</script>" +
            (url.includes('/old/') ? '' : shadow)) })
  assert.equal(report.passed, false)
  assert.equal(report.new.runs[0].externalAssetCount, 3)
  assert.equal(report.old.runs[0].externalAssetCount, 0)
  assert.match(report.externalWarning, /cross-origin assets/)
  assert.equal(report.verdict, 'measured-with-warnings-manual-pending')
})

test('iframe srcdoc document loads are counted, not clean', async () => {
  // An <iframe srcdoc> value is a document the browser
  // entity-decodes and parses in place: an <img>, inline
  // import, or style url() inside loads like one in the page,
  // but the entity-encoded spelling names no tag the outer
  // scans see, so that weight vanished from both totals under
  // the clean verdict, and a computed import inside was no
  // dynamic load either. The same attribute on a <div> is not
  // a document and loads nothing, and a srcdoc inside a plain
  // <template> is never rendered.
  const page = 'http://127.0.0.1:9/app/'
  const srcdoc = '<iframe srcdoc="&lt;img ' +
    'src=&quot;https://cdn.example/hero.png&quot;&gt;' +
    '&lt;script&gt;import(&#39;https://cdn.example/bundle.js' +
    '&#39;)&lt;/script&gt;' +
    '&lt;style&gt;body{background:' +
    'url(https://cdn.example/bg.png)}&lt;/style&gt;"></iframe>'
  assert.equal(externalAssetCount(srcdoc, page), 3)
  assert.deepEqual(assetUrls(
    '<iframe srcdoc="&lt;img src=&quot;hero.png&quot;&gt;">' +
    '</iframe>', page),
    ['http://127.0.0.1:9/app/hero.png'])
  assert.equal(externalAssetCount(
    '<div srcdoc="&lt;img ' +
    'src=&quot;https://cdn.example/hero.png&quot;&gt;"></div>',
    page), 0)
  assert.equal(externalAssetCount(
    `<template>${srcdoc}</template>`, page), 0)
  const report = await compareLoads({
    newUrl: 'http://127.0.0.1:9/new/', oldUrl: 'http://127.0.0.1:9/old/',
    runs: 5, head: 'abcdef0',
    fetchImpl: async url => url.endsWith('.wasm')
      ? new Response('\0asm' + 'x'.repeat(70000),
          { headers: { 'content-type': 'application/wasm' } })
      : url.includes('app.js')
        ? new Response(url.includes('/old/') ? 'y' : 'x')
        : htmlRes('<script src="app.js"></script>' +
            "<script>init('./app_bg.wasm')</script>" +
            (url.includes('/old/') ? '' : srcdoc +
              '<iframe srcdoc="&lt;script&gt;import(&#39;./&#39;' +
              ' + name)&lt;/script&gt;"></iframe>')) })
  assert.equal(report.passed, false)
  assert.equal(report.new.runs[0].externalAssetCount, 3)
  assert.equal(report.old.runs[0].externalAssetCount, 0)
  assert.equal(report.new.runs[0].dynamicLoadCount, 1)
  assert.equal(report.old.runs[0].dynamicLoadCount, 0)
  assert.match(report.externalWarning, /cross-origin assets/)
  assert.match(report.dynamicWarning, /computed address/)
  assert.equal(report.verdict, 'measured-with-warnings-manual-pending')
})


test('interaction evidence detects shapes, never discharges manual items', async () => {
  const events = [
    { type: 'pointerdown', at: 0 },
    { type: 'playing', at: 100, currentTime: 1, paused: false },
    { type: 'timeupdate', at: 1100, currentTime: 2, paused: false },
    // Seek forward, resume; seek back, resume.
    { type: 'seeking', at: 1200, currentTime: 30, paused: false },
    { type: 'playing', at: 1300, currentTime: 30, paused: false },
    { type: 'timeupdate', at: 2300, currentTime: 31, paused: false },
    { type: 'seeking', at: 2400, currentTime: 5, paused: false },
    { type: 'playing', at: 2500, currentTime: 5, paused: false },
    { type: 'timeupdate', at: 3500, currentTime: 6, paused: false },
    { type: 'qualitychange', at: 3600 },
    { type: 'cuechange', at: 3700 },
    { type: 'fullscreenchange', at: 3800, fullscreen: true },
    { type: 'resize', at: 3900, innerWidth: 844, innerHeight: 390 },
    { type: 'resize', at: 4000, innerWidth: 390, innerHeight: 844 },
    { type: 'fullscreenchange', at: 4100, fullscreen: false },
    { type: 'visibilitychange', at: 4200, visibilityState: 'hidden' },
    { type: 'visibilitychange', at: 5200, visibilityState: 'visible' },
    { type: 'timeupdate', at: 5300, currentTime: 7, paused: false },
    { type: 'timeupdate', at: 6300, currentTime: 8, paused: false }
  ]
  const summary = summarizeInteractionEvidence(events)
  assert.equal(summary.passed, false)
  assert.equal(summary.status, 'manual-pending')
  assert.deepEqual(Object.values(summary.detected),
    [true, true, true, true, true])
  // Detected or not, every item is still owed by a human.
  assert.deepEqual(summary.stillManual,
    Object.keys(summary.detected))
  // Extra fields (URLs, tokens) never ride into the summary.
  const dirty = summarizeInteractionEvidence(
    [{ type: 'tap', at: 0, url: 'https://x.test/?token=secret' }])
  assert.ok(!JSON.stringify(dirty).includes('secret'))

  // Partial shapes detect nothing: tap without advancing time,
  // one-way seek, hidden without return, frozen after visible.
  const partial = summarizeInteractionEvidence([
    { type: 'tap', at: 0 },
    { type: 'playing', at: 100, currentTime: 10, paused: false },
    { type: 'seeking', at: 200, currentTime: 40, paused: false },
    { type: 'timeupdate', at: 1200, currentTime: 40, paused: false },
    { type: 'visibilitychange', at: 1300, visibilityState: 'hidden' },
    { type: 'visibilitychange', at: 2300, visibilityState: 'visible' },
    { type: 'timeupdate', at: 3300, currentTime: 40, paused: false }
  ])
  assert.deepEqual(Object.values(partial.detected),
    [false, false, false, false, false])
  assert.throws(() => summarizeInteractionEvidence({ nope: [] }),
    /evidence must be/)

  // Full detection changes neither passed nor the verdict.
  const fetchImpl = async url => url.endsWith('.js')
    ? new Response('x'.repeat(70000))
    : htmlRes('<script src="app.js"></script>' +
      "<script>import('./app_bg.wasm')</script>")
  const base = { newUrl: 'http://127.0.0.1:9/new/',
    oldUrl: 'http://127.0.0.1:9/old/', runs: 1, fetchImpl }
  const without = await compareLoads(base)
  const withEvidence = await compareLoads(
    { ...base, interactionEvidence: events })
  assert.equal(withEvidence.passed, false)
  assert.equal(withEvidence.verdict, without.verdict)
  assert.equal(withEvidence.interactionEvidence.status, 'manual-pending')
  assert.equal(parseArgs(['--new', 'http://a.test/', '--old',
    'http://b.test/', '--evidence', 'phone.json']).evidence, 'phone.json')
})
