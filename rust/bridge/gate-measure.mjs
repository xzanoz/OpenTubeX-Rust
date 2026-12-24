// Load comparison for the phone browser gate: new dist vs old build.
//
//   node rust/bridge/gate-measure.mjs \
//     --new http://127.0.0.1:8765/rust/crates/opentubex-web/dist/ \
//     --old https://yt.nazuaf.com/ [--runs 5] [--out gate-load.json] \
//     [--head <git-sha>]
//
// Pass --head with the recorded `git rev-parse HEAD` the dist was
// built from: without it the report carries a stampWarning, because
// numbers alone bind to no commit. Each run also stamps the SHA-256
// of the page and of the whole measured asset set, so a dist
// rebuilt between runs (or swapped after) cannot hide behind the
// same URLs and byte counts.
//
// This measures, it does not judge: Node fetch from this machine is
// not a phone browser (no rendering, no WASM compile, no radio), so
// the JSON always carries "passed": false and a caveat. It exists so
// the gate session records numbers from the same script and network
// instead of a claim. For a fair pair serve both builds the same way
// (same host/network); different origins are flagged, not hidden.
// Exit code is nonzero when any fetch failed, so a dead build cannot
// look fast by returning nothing.

import { createHash } from 'node:crypto'
import { writeFile } from 'node:fs/promises'
import { pathToFileURL } from 'node:url'

const sha256 = bytes =>
  createHash('sha256').update(new Uint8Array(bytes)).digest('hex')

const MAX_ASSETS = 200
const CONCURRENCY = 6

// Reports name origin + pathname only: a query string can
// carry a signed asset or a token, and neither belongs in
// gate evidence. Fetching still uses the full URL.
export function reportUrl (url) {
  try {
    const parsed = new URL(url)
    return parsed.origin + parsed.pathname
  } catch { return 'invalid-url' }
}
const redact = (value) => String(value)
  // An error message can embed the fetched URL whole; its query
  // or userinfo must not ride into the evidence (reportUrl
  // already strips both from the recorded URLs).
  .replace(/(https?:\/\/)[^\s/@]+@/gi, '$1[redacted]@')
  .replace(/(https?:\/\/[^\s?#]+)\?[^\s]*/gi, '$1?[redacted]')
  .replace(/\bBearer\s+[A-Za-z0-9._-]+/gi, 'Bearer [redacted]')
  .replace(/oauth:[A-Za-z0-9_-]+/gi, 'oauth:[redacted]')
  .replace(/\b[\w-]*(token|password|authorization|cookie|secret|user_code|device_code|api_key|session|credential)(["' :=]+)[^\s"',}]+/gi,
    '$1$2[redacted]')

export function assetUrls(html, pageUrl) {
  const urls = new Set()
  // src/href on load tags, plus quoted relative .js/.css/.wasm/.json
  // paths: the dist index boots via an inline module
  // (import './opentubex-web.js'; init('./opentubex-web_bg.wasm')),
  // and missing the wasm would understate the new build by ~5 MB.
  const refs = [
    ...[...html.matchAll(/<(?:script|link|img|source)\b[^>]*?(?:src|href)\s*=\s*(?:["']([^"']+)["']|([^\s>]+))/gi)]
      .map(match => match[1] ?? match[2]),
    // srcset candidates are named assets too; a data: srcset is
    // skipped whole (its commas are payload, not separators, and
    // a data image is not a network asset anyway).
    ...[...html.matchAll(/<(?:img|source)\b[^>]*?srcset\s*=\s*["']([^"']+)["']/gi)]
      .flatMap(match => match[1].includes('data:')
        ? []
        : match[1].split(',').map(c => c.trim().split(/\s+/)[0]).filter(Boolean)),
    // Quoted code/style/wasm paths in any relative spelling
    // (./, ../, bare, root-absolute), not only ./: missing one
    // understates that build exactly like missing the wasm.
    ...[...html.matchAll(/["']((?:\.\.?\/|\/)?[\w@][\w\-./@]*\.(?:js|css|wasm|json)(?:\?[^"']*)?)["']/gi)]
      .map(match => match[1])
  ]
  for (const ref of refs) {
    let url
    try { url = new URL(ref, pageUrl) } catch { continue }
    if (url.origin !== new URL(pageUrl).origin) continue
    if (!/^https?:$/.test(url.protocol)) continue
    url.hash = ''
    urls.add(url.href)
    // One past the cap as a sentinel: measureOnce can then tell
    // exactly-at-cap (complete) from over-cap (truncated).
    if (urls.size > MAX_ASSETS) break
  }
  return [...urls]
}

export function median(values) {
  const sorted = [...values].sort((a, b) => a - b)
  const mid = Math.floor(sorted.length / 2)
  return sorted.length % 2 ? sorted[mid] : (sorted[mid - 1] + sorted[mid]) / 2
}

async function fetchBytes(url, fetchImpl, keepBody = false) {
  const start = performance.now()
  try {
    // A hung server must become a recorded failure, not a hung
    // gate session: bound each fetch (page or asset) at 30s.
    const response = await fetchImpl(url, {
      cache: 'no-store',
      signal: AbortSignal.timeout(30000)
    })
    const headersMs = performance.now() - start
    const body = await response.arrayBuffer()
    return {
      url, status: response.status, bytes: body.byteLength,
      sha256: sha256(body),
      contentType: response.headers?.get?.('content-type') ?? null,
      // After a redirect the assets belong to the final URL, not
      // the requested one; record it so the pair is auditable.
      ...(keepBody ? { body, finalUrl: response.url || url } : {}),
      headersMs: Math.round(headersMs),
      totalMs: Math.round(performance.now() - start)
    }
  } catch (error) {
    // A dead build or asset is a recorded failure (status 0), not
    // an aborted report: the JSON must still exist, carry the
    // failure, and exit nonzero, instead of vanishing and inviting
    // a rerun until it happens to look clean.
    return {
      url, status: 0, bytes: 0,
      error: redact(error?.message ?? error),
      ...(keepBody ? { body: new ArrayBuffer(0), finalUrl: url } : {}),
      headersMs: Math.round(performance.now() - start),
      totalMs: Math.round(performance.now() - start)
    }
  }
}

export async function measureOnce(pageUrl, fetchImpl = fetch) {
  const start = performance.now()
  const page = await fetchBytes(pageUrl, fetchImpl, true)
  const failures = page.status === 200 ? [] : [page]
  let assets = []
  let assetsTruncated = false
  if (page.status === 200) {
    const html = new TextDecoder().decode(page.body)
    const found = assetUrls(html, page.finalUrl)
    // assetUrls returns one sentinel past the cap; only over-cap
    // means the byte total is a floor, not the build size.
    assetsTruncated = found.length > MAX_ASSETS
    const queue = found.slice(0, MAX_ASSETS)
      .filter(url => url !== page.finalUrl)
    const results = []
    let next = 0
    await Promise.all(Array.from(
      { length: Math.min(CONCURRENCY, queue.length) }, async () => {
        while (next < queue.length) results.push(await fetchBytes(queue[next++], fetchImpl))
      }))
    assets = results.sort((a, b) => a.url.localeCompare(b.url))
    // A 200 is not the asset: an SPA fallback answers a missing
    // .js/.wasm with the HTML shell, and an empty 200 is a broken
    // asset either way. Both counted as success (and the fallback
    // shell's bytes as build size) before this.
    for (const asset of assets) {
      if (asset.status !== 200) continue
      const path = new URL(asset.url).pathname
      if (asset.bytes === 0) asset.error = 'empty asset (0 bytes)'
      else if (/text\/html/i.test(asset.contentType ?? '') &&
        /\.(?:js|mjs|css|wasm|json|map|png|jpe?g|gif|webp|svg|ico|woff2?|ttf|mp4|webm|mp3|ya?ml|txt)$/i.test(path)) {
        asset.error = `content-type ${asset.contentType} for a ` +
          'non-HTML asset (SPA fallback?)'
      }
    }
    failures.push(...assets.filter(
      asset => asset.status !== 200 || asset.error))
  }
  return {
    pageUrl: reportUrl(pageUrl),
    finalUrl: reportUrl(page.finalUrl),
    // Content stamps: page hash, per-wasm hash, and one hash over
    // the page plus every measured asset (URL + body hash, sorted).
    // Same URLs and byte counts with different bytes (a rebuilt or
    // swapped dist) change these; a failed page fetch stamps null,
    // never the hash of an empty body.
    pageSha256: page.status ? page.sha256 : null,
    wasmAssets: assets
      .filter(asset => /\.wasm$/i.test(new URL(asset.url).pathname))
      .map(asset => ({
        url: reportUrl(asset.url), bytes: asset.bytes,
        sha256: asset.status ? asset.sha256 : null
      })),
    contentSha256: sha256(new TextEncoder().encode([
      `${reportUrl(page.finalUrl)} ${page.status ? page.sha256 : 'fetch-failed'}`,
      ...assets.map(asset =>
        `${reportUrl(asset.url)} ${asset.status ? asset.sha256 : 'fetch-failed'}`)
    ].join('\n'))),
    totalMs: Math.round(performance.now() - start),
    html: { status: page.status, bytes: page.bytes, headersMs: page.headersMs },
    assetCount: assets.length,
    assetsTruncated,
    assetBytes: assets.reduce((sum, asset) => sum + asset.bytes, 0),
    totalBytes: page.bytes + assets.reduce((sum, asset) => sum + asset.bytes, 0),
    failures: failures.map(({ url, status, error }) =>
      ({ url: reportUrl(url), status, ...(error ? { error } : {}) }))
  }
}

export async function compareLoads(
  { newUrl, oldUrl, runs = 5, head = null, fetchImpl = fetch }) {
  for (const [label, url] of [['--new', newUrl], ['--old', oldUrl]]) {
    let parsed
    try { parsed = new URL(url) } catch {
      throw new Error(`${label} must be an http(s) URL`)
    }
    if (!/^https?:$/.test(parsed.protocol)) {
      throw new Error(`${label} must be an http(s) URL`)
    }
    // Credentials in the URL would be sent on every fetch and then
    // stripped from the report, so the evidence would describe a
    // different request than the one measured. A fragment is never
    // sent at all: a hash-route URL measures only the shell while
    // reading like the routed page. Both fail before any fetch.
    if (parsed.username || parsed.password) {
      throw new Error(`${label} must not carry userinfo (user:pass@)`)
    }
    if (parsed.hash) {
      throw new Error(`${label} must not carry a #fragment; ` +
        'fragments are never fetched, so it would measure the shell')
    }
  }
  if (head !== null && !/^[0-9a-f]{7,40}$/i.test(head)) {
    throw new Error('--head must be a git commit hash (7-40 hex chars)')
  }
  if (!Number.isInteger(runs) || runs < 1 || runs > 20) {
    throw new Error('--runs must be an integer 1..20')
  }
  const samples = { new: [], old: [] }
  for (let run = 0; run < runs; run++) {
    // Alternate order each run so a warming network/server does not
    // systematically favour whichever build goes second.
    const order = run % 2
      ? [['old', oldUrl], ['new', newUrl]]
      : [['new', newUrl], ['old', oldUrl]]
    for (const [label, url] of order) samples[label].push(await measureOnce(url, fetchImpl))
  }
  const summarize = list => ({
    runs: list,
    medianTotalMs: median(list.map(run => run.totalMs)),
    medianTotalBytes: median(list.map(run => run.totalBytes)),
    failures: list.flatMap(run => run.failures)
  })
  const summary = { new: summarize(samples.new), old: summarize(samples.old) }
  const sameOrigin = new URL(newUrl).origin === new URL(oldUrl).origin
  // Comparing a build against itself proves nothing, and the exact
  // string check alone was evadable: the same page with a different
  // query, or a new URL redirecting onto the old one, produced a
  // clean verdict with no warning. Identity is origin + pathname
  // (the reportUrl form, trailing slash ignored), checked on both
  // the requested URLs and the final URLs after redirects. The
  // index document is the same build as its directory, so
  // /dist/ vs /dist/index.html is flagged too.
  // Percent-encoded spellings (%64ist for dist) reach the same
  // directory on a static server, so identity decodes the path
  // before comparing; the reported URLs keep their spelling.
  const identity = url => {
    try {
      const parsed = new URL(reportUrl(url))
      let path = parsed.pathname
      try { path = decodeURIComponent(path) } catch { /* keep raw */ }
      return parsed.origin + path
        .replace(/\/index\.html?$/i, '').replace(/\/+$/, '')
    } catch { return reportUrl(url) }
  }
  const sameBuild = identity(newUrl) === identity(oldUrl) ||
    summary.new.runs.some(run => summary.old.runs.some(
      other => identity(run.finalUrl) === identity(other.finalUrl)))
  // A dist rebuilt (or a server swapped) between runs makes the
  // median a mix of two builds under one label; the per-run
  // content stamp makes that visible instead of silent.
  const contentChanged = ['new', 'old'].some(label =>
    new Set(summary[label].runs.map(run => run.contentSha256)).size > 1)
  // A redirect to another origin means the numbers describe the
  // redirect target, not the requested build; sameOrigin above is
  // computed from the requested URLs and would hide that.
  const redirected = [['new', newUrl], ['old', oldUrl]].some(
    ([label, url]) => summary[label].runs.some(run =>
      new URL(run.finalUrl).origin !== new URL(url).origin))
  return {
    schemaVersion: 1,
    kind: 'opentubex-gate-load-comparison',
    generatedAt: new Date().toISOString(),
    // A measurement is evidence for the gate, never the gate itself.
    passed: false,
    verdict: 'measured-manual-pending',
    caveat: 'Node fetch from this machine: HTML + same-origin assets ' +
      'named in the initial HTML only (lazy chunks, fonts, and CSS ' +
      'url() assets are not counted), decoded bytes (fetch ' +
      'decompresses, so this is not wire size), no rendering/WASM ' +
      'compile/phone radio. Compare medians only when both builds ' +
      'were served the same way; the phone session still decides.',
    sameOrigin,
    head: head?.toLowerCase() ?? null,
    ...(head ? {} : {
      stampWarning: 'no --head stamp: this report is not bound to ' +
        'a commit; rerun with --head <git rev-parse HEAD> for the ' +
        'dist that was measured'
    }),
    ...(contentChanged ? {
      contentWarning: 'content changed between runs of the same ' +
        'build (per-run contentSha256 differs): a rebuild or swap ' +
        'mid-measurement mixes two builds into one median'
    } : {}),
    ...(redirected ? {
      redirectWarning: 'a build redirected to a different origin ' +
        'than requested: the numbers describe the redirect target, ' +
        'not the requested URL'
    } : {}),
    ...(sameBuild ? {
      warning: 'new and old resolve to the same URL (origin + ' +
        'pathname, after any redirect): this compares a build ' +
        'against itself and proves nothing'
    } : !sameOrigin ? {
      warning: 'new and old are different origins: network/host ' +
        'differences are inside these numbers'
    } : {}),
    // A run that found no assets (JS-bootstrapped shell) or hit the
    // asset cap understates that build; flag it instead of letting
    // a small totalBytes read as a fast, light build.
    ...(['new', 'old'].some(label => summary[label].runs.some(
      run => run.assetCount === 0 || run.assetsTruncated)) ? {
      assetWarning: 'at least one run found zero assets or hit the ' +
        `${MAX_ASSETS}-asset cap: its byte total understates that build`
    } : {}),
    newUrl: reportUrl(newUrl), oldUrl: reportUrl(oldUrl), runs,
    ...summary,
    deltaMedianTotalMs: summary.new.medianTotalMs - summary.old.medianTotalMs,
    deltaMedianTotalBytes: summary.new.medianTotalBytes - summary.old.medianTotalBytes
  }
}

const USAGE = 'usage: gate-measure.mjs --new <url> --old <url> ' +
  '[--runs 5] [--out file.json] [--head <git-sha>]'

export function parseArgs(argv) {
  const args = {}
  for (let i = 0; i < argv.length; i += 2) {
    // A flag where the value belongs (--new --old <url>) is a
    // missing value, not a URL named "--old" that fails later
    // with a confusing message or, for --out, a file to write.
    if (!argv[i]?.startsWith('--') || argv[i + 1] === undefined ||
        argv[i + 1].startsWith('--')) {
      throw new Error(USAGE)
    }
    // A mistyped flag (--run, --outt) must fail loudly, not silently
    // fall back to defaults and produce evidence for other settings.
    if (!['new', 'old', 'runs', 'out', 'head'].includes(argv[i].slice(2))) {
      throw new Error(`unknown flag ${argv[i]}; ${USAGE}`)
    }
    if (argv[i].slice(2) in args) {
      throw new Error(`duplicate flag ${argv[i]}; ${USAGE}`)
    }
    args[argv[i].slice(2)] = argv[i + 1]
  }
  if (!args.new || !args.old) throw new Error('--new and --old URLs are required')
  // Number() would quietly accept 0x5, 5.0, and ' 5 ' as run counts
  // nobody typed on purpose; evidence settings are decimal digits.
  if (args.runs !== undefined && !/^[0-9]+$/.test(args.runs)) {
    throw new Error('--runs must be an integer 1..20')
  }
  if (args.head !== undefined && !/^[0-9a-f]{7,40}$/i.test(args.head)) {
    throw new Error('--head must be a git commit hash (7-40 hex chars)')
  }
  return args
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  try {
    const args = parseArgs(process.argv.slice(2))
    const report = await compareLoads({
      newUrl: args.new, oldUrl: args.old,
      runs: args.runs === undefined ? 5 : Number(args.runs),
      head: args.head ?? null
    })
    const json = JSON.stringify(report, null, 2)
    if (args.out) await writeFile(args.out, json + '\n')
    console.log(json)
    if (report.new.failures.length || report.old.failures.length) process.exitCode = 1
  } catch (error) {
    console.error(`gate-measure: ${error.message}`)
    process.exitCode = 2
  }
}
