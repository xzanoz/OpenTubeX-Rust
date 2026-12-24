// gate-measure: local fixture only, no network beyond loopback.
import assert from 'node:assert/strict'
import { createServer } from 'node:http'
import test from 'node:test'
import { assetUrls, compareLoads, median, parseArgs } from './gate-measure.mjs'

test('assetUrls keeps same-origin refs, drops external/data/hash', () => {
  const html = '<script src="/a.js"></script><link href="b.css">' +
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
    assert.equal(report.verdict, 'measured-manual-pending')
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
      return new Response('<script src="app.js"></script>', { status: 200 })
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
  const fetchImpl = async url => new Response(
    url.includes('/many/') ? many : '<p>shell</p>', { status: 200 })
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

test('same build via query or redirect is flagged, passed stays false', async () => {
  const ok = async () => new Response('<script src="app.js"></script>')
  const byQuery = await compareLoads({
    newUrl: 'http://127.0.0.1:9/dist/?a=1',
    oldUrl: 'http://127.0.0.1:9/dist/?b=2', runs: 1, fetchImpl: ok })
  assert.equal(byQuery.passed, false)
  assert.match(byQuery.warning, /same URL/)
  const server = createServer((req, res) => {
    if (req.url === '/new/') {
      res.statusCode = 302
      res.setHeader('location', '/old/')
      res.end()
    } else res.end('<script src="app.js"></script>')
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
    : new Response('<script src="app.js?sig=planted-sig"></script>')
  const report = await compareLoads({
    newUrl: 'http://127.0.0.1:9/new/?token=planted-url',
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
  const ok = async () => new Response('<script src="app.js"></script>')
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
    runs: 1, fetchImpl: async () => new Response(page(200)) })
  assert.equal(atCap.passed, false)
  assert.equal(atCap.new.runs[0].assetsTruncated, false)
  assert.equal(atCap.assetWarning, undefined)
  const overCap = await compareLoads({
    newUrl: 'http://127.0.0.1:9/new/', oldUrl: 'http://127.0.0.1:9/old/',
    runs: 1, fetchImpl: async () => new Response(page(201)) })
  assert.equal(overCap.new.runs[0].assetsTruncated, true)
  assert.match(overCap.assetWarning, /asset cap/)
})

test('SPA fallback and empty assets are failures, not successes', async () => {
  const fallback = async url => url.endsWith('/')
    ? new Response('<script src="app.js"></script>' +
        "<script>init('./app_bg.wasm')</script>")
    : new Response('<html>fallback shell</html>',
        { headers: { 'content-type': 'text/html' } })
  const report = await compareLoads({
    newUrl: 'http://127.0.0.1:9/new/', oldUrl: 'http://127.0.0.1:9/old/',
    runs: 1, fetchImpl: fallback })
  assert.equal(report.passed, false)
  assert.equal(report.new.failures.length, 2)
  assert.match(report.new.failures[0].error, /SPA fallback/)
  const empty = async url => url.endsWith('/')
    ? new Response("<script>init('./a.wasm')</script>")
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
  const ok = async () => new Response('<script src="app.js"></script>')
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
