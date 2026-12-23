// Real-library harness for the Innertube extractor + PO-token bridge.
//
// Unlike player-bridge.test.mjs (mocks), this loads the real youtubei.js
// and bgutils-js builds the app pins (youtubei.js ^18.3.0, bgutils-js
// ^4.0.3; see README.md) and runs them through ./player-bridge.js in
// Node: anonymous session, no account, no cookies, no bypass. Bot
// checks / PO-token failures are reported as-is; that is the point.
//
// The bridge bundles no library, so neither does this harness. Point it
// at an install the host provides, e.g. from a scratch dir:
//
//   npm install --ignore-scripts youtubei.js@18.3.0 bgutils-js@4.0.3
//   YOUTUBEI_PATH=/path/to/node_modules/youtubei.js \
//   BGUTILS_PATH=/path/to/node_modules/bgutils-js \
//     node rust/bridge/youtubei-harness.mjs [videoId] [--po] [--jsdom]
//
// Without the env vars it tries the bare specifiers 'youtubei.js' /
// 'bgutils-js' (works if run from a dir whose node_modules has them).
// youtubei.js 18 ships no decipher evaluator (its default
// Platform.shim.eval throws "must provide your own JavaScript
// evaluator"), so the with-player step passes the native evaluator
// below explicitly via the bridge's evalShim option; the same function
// is the browser evaluator (there it needs a CSP allowing eval, e.g.
// the isolated webview, since it runs the extracted player script).
// --po additionally fetches the public watch page, extracts the
// attestation data, and attempts bridge mintPoToken. Minting needs a
// real window (isolated webview in the app); in Node pass --jsdom with
// jsdom resolvable (JSDOM_PATH or bare 'jsdom') to stand one up,
// exactly as bgutils-js's own Node example does. Without it the mint
// step runs against a minimal window stub (windowStub: true in the
// summary) and records however far BotGuard gets; a stub fingerprint
// is expected to be refused an integrity token.
//
// Output is one JSON summary. Tokens and streaming URLs are never
// printed in full, only lengths/counts. Exit 0 means the harness ran
// (individual steps may have failed and say so); exit 2 means the real
// library could not be loaded at all.

import { readFile } from 'node:fs/promises'
import { join } from 'node:path'
import { pathToFileURL } from 'node:url'
import { createExtractor, mintPoToken, poTokenValidForSecs } from './player-bridge.js'

const args = process.argv.slice(2)
const flags = new Set(args.filter(a => a.startsWith('--')))
const videoId = args.find(a => !a.startsWith('--')) ?? 'jNQXAC9IVRw' // "Me at the zoo", public

const summary = { videoId, node: process.version, steps: {} }

function errView(error) {
  const chain = []
  for (let e = error; e; e = e.cause) {
    chain.push({
      name: e.name ?? 'Error',
      code: e.code ?? null,
      message: String(e.message ?? e).slice(0, 500)
    })
    if (chain.length > 4) break
  }
  const text = chain.map(c => c.message).join(' ')
  return {
    ok: false,
    ...(error.windowStub != null ? { windowStub: error.windowStub } : {}),
    errors: chain,
    botCheckSuspected: /sign in to confirm|not a bot|LOGIN_REQUIRED|bot/i.test(text)
  }
}

async function step(name, fn) {
  const started = Date.now()
  try {
    const detail = await fn()
    summary.steps[name] = { ok: true, ms: Date.now() - started, ...detail }
  } catch (error) {
    summary.steps[name] = { ms: Date.now() - started, ...errView(error) }
  }
  return summary.steps[name]
}

// Resolve a host-provided package dir (env) or fall back to the bare
// specifier. Returns { mod, version, dir }.
async function loadPackage(envName, bare, subpath = '') {
  const dir = process.env[envName]
  if (!dir) return { mod: await import(bare + subpath), version: null, dir: null }
  let version = null
  try {
    version = JSON.parse(await readFile(join(dir, 'package.json'), 'utf8')).version
  } catch { /* version is reporting only */ }
  // Import through the package entry the host would ship: for a dir we
  // cannot rely on exports resolution from here, so use the known
  // dist layout of the pinned builds.
  const entry = subpath
    ? join(dir, 'dist', 'exports', `${subpath.slice(1)}.js`)
    : join(dir, 'dist', 'src', 'platform', 'node.js')
  return { mod: await import(pathToFileURL(entry).href), version, dir }
}

let youtubei
try {
  youtubei = await loadPackage('YOUTUBEI_PATH', 'youtubei.js')
} catch (error) {
  summary.library = errView(error)
  console.log(JSON.stringify(summary, null, 2))
  process.exit(2)
}
summary.library = {
  youtubeiVersion: youtubei.version,
  youtubeiDir: youtubei.dir,
  exports: Object.keys(youtubei.mod).filter(k => /innertube|platform|cache/i.test(k))
}

let context = null
await step('extractor-no-player', async () => {
  const extractor = await createExtractor({ library: youtubei.mod })
  context = extractor.getContext()
  const info = await extractor.getBasicInfo(videoId)
  return {
    clientVersion: context?.client?.clientVersion ?? null,
    hasVisitorData: !!context?.client?.visitorData,
    playability: info.playabilityStatus?.status ?? null,
    playabilityReason: info.playabilityStatus?.reason ?? null,
    title: info.basicInfo?.title ?? null,
    author: info.basicInfo?.author ?? null,
    formats: info.formats.length,
    adaptiveFormats: info.adaptiveFormats.length
  }
})

// Native decipher evaluator for Platform.shim.eval: youtubei.js hands
// over the extracted player script (data.output) with a top-level
// `return process(n, sp, s)` appended, so evaluating it as a function
// body yields the { sig, n } result Player.decipher expects. Identical
// in Node and in the browser; no interpreter dependency either way.
let evalCalls = 0
const evalShim = data => {
  evalCalls++
  // eslint-disable-next-line no-new-func
  return new Function(data.output)()
}

await step('extractor-with-player', async () => {
  const extractor = await createExtractor({ library: youtubei.mod, withPlayer: true, evalShim })
  const info = await extractor.getBasicInfo(videoId)
  const all = [...info.formats, ...info.adaptiveFormats]
  return {
    evalShim: 'native-function',
    evalCalls,
    signatureTimestamp: extractor.getSignatureTimestamp() ?? null,
    playability: info.playabilityStatus?.status ?? null,
    playabilityReason: info.playabilityStatus?.reason ?? null,
    formats: info.formats.length,
    adaptiveFormats: info.adaptiveFormats.length,
    formatsWithUrl: all.filter(f => f.url).length,
    // Ciphered formats the bridge could not (or did not) decipher
    // would still carry signature_cipher in the raw streaming data;
    // 0 urls + 0 ciphers + a server-ABR URL below is SABR-only.
    formatsWithSignatureCipher: [
      ...(info.streamingData?.formats ?? []),
      ...(info.streamingData?.adaptive_formats ?? [])
    ].filter(f => f.signature_cipher).length,
    dashManifestUrlLength: info.dashManifestUrl?.length ?? 0,
    hlsManifestUrlLength: info.hlsManifestUrl?.length ?? 0,
    // Without a PO token YouTube may answer SABR-only: adaptive
    // formats with neither url nor signature_cipher, and only this
    // server-ABR streaming URL (deciphered above via evalShim).
    serverAbrStreamingUrlLength: info.streamingData?.server_abr_streaming_url?.length ?? 0
  }
})

await step('search', async () => {
  const extractor = await createExtractor({ library: youtubei.mod })
  const page = await extractor.search('big buck bunny')
  return { pageKeys: page && typeof page === 'object' ? Object.keys(page).slice(0, 10) : null }
})

if (flags.has('--po')) {
  await step('po-token-mint', async () => {
    const bg = await loadPackage('BGUTILS_PATH', 'bgutils-js', '/botguard')
    summary.library.bgutilsVersion = bg.version
    const bgDir = bg.dir
    const subUrl = name => bgDir
      ? pathToFileURL(join(bgDir, 'dist', 'exports', `${name}.js`)).href
      : `bgutils-js/${name}`
    const { parseLooseJSON } = await import(subUrl('utils'))

    // Public watch page, anonymous: attestation + yt config, the same
    // inputs the Electron main process scraped (src/botGuardScript.js).
    // Extraction mirrors getHTMLPage in src/renderer/helpers/api/local.js:
    // ytcfg is JSON, but the ytAtN attestation is a loose JS object
    // literal (single quotes, \x escapes), so it needs bgutils-js's
    // parseLooseJSON; JSON.parse on it fails at position 1.
    const res = await fetch(`https://www.youtube.com/watch?v=${videoId}`, {
      headers: { 'accept-language': 'en-US,en;q=0.9' }
    })
    const html = await res.text()
    const attestation = html.match(/window\.ytAtN\(\s*({[\s\S]*?})\s*\)/)?.[1]
    const ytConfig = html.match(/ytcfg\.set\(({.+?})\);/s)?.[1]
    if (!res.ok || !attestation || !ytConfig) {
      throw new Error(
        `watch page HTTP ${res.status}, attestation ${attestation ? 'found' : 'missing'}, ` +
        `ytConfig ${ytConfig ? 'found' : 'missing'} (bot wall / consent page?)`)
    }

    if (flags.has('--jsdom') && typeof globalThis.window === 'undefined') {
      const { JSDOM } = await loadPackage('JSDOM_PATH', 'jsdom').then(r => r.mod)
      const dom = new JSDOM('<!DOCTYPE html><html><head><title></title></head><body></body></html>', {
        url: 'https://www.youtube.com/',
        referrer: 'https://www.youtube.com/'
      })
      Object.assign(globalThis, {
        window: dom.window,
        document: dom.window.document,
        location: dom.window.location,
        origin: dom.window.origin
      })
      if (!Reflect.has(globalThis, 'navigator')) {
        Object.defineProperty(globalThis, 'navigator', { value: dom.window.navigator })
      }
    }

    // No jsdom: stand up the smallest window the bridge and the
    // BotGuard interpreter will run against, so the mint attempt
    // itself is exercised end to end. This is not a browser
    // fingerprint and GenerateIT is expected to refuse it; the
    // summary says windowStub so the failure is read that way.
    const windowStub = typeof globalThis.window === 'undefined'
    if (windowStub) {
      globalThis.window = globalThis
      globalThis.self ??= globalThis
      globalThis.location ??= new URL('https://www.youtube.com/')
      globalThis.document ??= {
        cookie: '',
        referrer: '',
        location: globalThis.location,
        documentElement: {},
        body: {},
        head: {},
        createElement: () => ({ style: {}, getContext: () => null }),
        addEventListener() {},
        querySelector: () => null,
        getElementsByTagName: () => []
      }
    }

    try {
      const token = await mintPoToken({
        bgutilsUrls: { botguard: subUrl('botguard'), utils: subUrl('utils'), webpo: subUrl('webpo') },
        videoId,
        context,
        initialAttestationData: parseLooseJSON(attestation),
        ytConfig: JSON.parse(ytConfig)
      })
      return { windowStub, tokenLength: token.length, validForSecs: poTokenValidForSecs() }
    } catch (error) {
      error.windowStub = windowStub
      throw error
    }
  })
}

console.log(JSON.stringify(summary, null, 2))
