// gate-measure: local fixture only, no network beyond loopback.
import assert from 'node:assert/strict'
import { createServer } from 'node:http'
import test from 'node:test'
import { assetUrls, compareLoads, median } from './gate-measure.mjs'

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
