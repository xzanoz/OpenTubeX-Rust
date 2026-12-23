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
//     node rust/bridge/youtubei-harness.mjs [videoId] [--po] [--jsdom] [--json]
//       [--client-version <version>]
//
// Without the env vars it tries the bare specifiers 'youtubei.js' /
// 'bgutils-js' (works if run from a dir whose node_modules has them).
// --help prints usage and exits; --dry-run prints the resolved config
// as JSON and exits. Neither loads a library or touches the network.
//
// Innertube client version: --client-version <version> (or
// --client-version=<version>) wins over the INNERTUBE_CLIENT_VERSION
// env var; unset means the library default. youtubei.js 18.3.0 has
// no session option for this: the WEB client version is read per
// request from session.context.client.clientVersion (request body
// context and the X-Youtube-Client-Version header; only non-WEB
// clients get their version overwritten from library constants, and
// this harness never selects one). So the harness writes the
// requested version into each extractor session's context right
// after createExtractor returns, before any extractor call, and
// fails the step if the context will not take it rather than
// silently measuring the default. Session bootstrap inside
// Innertube.create (local generation; player-script retrieval when
// withPlayer) still runs under the library default version.
// youtubei.js 18 ships no decipher evaluator (its default
// Platform.shim.eval throws "must provide your own JavaScript
// evaluator"), so the with-player step passes the native evaluator
// below explicitly via the bridge's evalShim option; the same function
// is the browser evaluator (there it needs a CSP allowing eval, e.g.
// the isolated webview, since it runs the extracted player script).
// --po additionally fetches the public watch page, extracts the
// attestation data, and attempts bridge mintPoToken. When minting
// succeeds the token is fed straight back, in-process only, into an
// anonymous with-player getBasicInfo (session poToken plus per-call
// poToken) as step `extractor-with-po-token`, measured exactly like
// the no-token step so the two streaming answers compare directly:
// does a minted token turn SABR-only into direct format URLs, or
// does the answer stay SABR? The token itself is never printed,
// only its length. Minting needs a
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
//
// --json is the mode for a Rust (or any programmatic) consumer: the
// same summary as a single line on stdout, nothing else printed. The
// shape is versioned (`schemaVersion: 1`, `kind:
// "opentubex-youtubei-harness"`, `anonymous: true`) and carries a
// derived `verdict` next to the raw `steps`, so the consumer does not
// re-derive policy from step internals: `videoOk` (basic info back
// with playability OK), `innertubeClientVersion` (`requested` version
// or null, its `source` of `arg`/`env`/`library-default`, and `used`,
// read back from the session context after injection, null when no
// session was created), `streamingMode` (`direct-urls`, `sabr-only`
// when 0 format URLs + 0 signature ciphers + a server-ABR URL,
// `ciphered-no-url`, `no-urls`, or `unknown` when that step failed),
// the counts behind it including `serverAbrStreamingUrlPresent`
// (the SABR route: whether a serverAbrStreamingUrl came back, never
// the URL itself), `searchOk`, and `poToken`
// (`attempted`/`ok`/`windowStub`, nulls when not attempted or not
// reached, plus `feedback` when a token was minted and fed back:
// the same streamingMode/counts measured on that answer). Without
// --json the same object is pretty-printed for a
// human. Bump schemaVersion on any field removal or meaning change.

import { readFile } from 'node:fs/promises'
import { join } from 'node:path'
import { pathToFileURL } from 'node:url'
import { createExtractor, mintPoToken, poTokenValidForSecs } from './player-bridge.js'

const USAGE = `Usage: node rust/bridge/youtubei-harness.mjs [videoId] [options]

Anonymous real-library harness for the Innertube extractor + PO-token
bridge. No account, no cookies. Prints one JSON summary; tokens and
streaming URLs are never printed, only counts/lengths/presence.

Options:
  --json                     single-line JSON on stdout, nothing else
  --po                       also attempt PO-token mint + feedback call
  --jsdom                    stand up a jsdom window for --po minting
  --client-version <version> Innertube WEB client version to inject
                             into each session context (wins over the
                             INNERTUBE_CLIENT_VERSION env var; unset
                             means the youtubei.js library default)
  --dry-run                  print resolved config as JSON, exit 0
  --help                     print this usage, exit 0

Env: YOUTUBEI_PATH, BGUTILS_PATH, JSDOM_PATH (package dirs),
INNERTUBE_CLIENT_VERSION. Exit 0: harness ran (steps may have
failed). Exit 2: bad arguments or the library could not be loaded.`

const args = process.argv.slice(2)
const flags = new Set()
let videoId = null
let argClientVersion = null
let argError = null
for (let i = 0; i < args.length; i++) {
  const a = args[i]
  if (a === '--client-version') {
    argClientVersion = args[++i] ?? null
    if (argClientVersion == null) argError ??= '--client-version needs a version value'
  } else if (a.startsWith('--client-version=')) {
    argClientVersion = a.slice('--client-version='.length)
  } else if (['--json', '--po', '--jsdom', '--dry-run', '--help'].includes(a)) {
    flags.add(a)
  } else if (a.startsWith('--')) {
    // A typo'd flag must not silently measure the wrong thing.
    argError ??= `unknown option: ${a}`
  } else if (videoId == null) {
    videoId = a
  } else {
    argError ??= `unexpected argument: ${a}`
  }
}
videoId ??= 'jNQXAC9IVRw' // "Me at the zoo", public
const jsonMode = flags.has('--json')

const requestedClientVersion = argClientVersion ?? process.env.INNERTUBE_CLIENT_VERSION ?? null
const clientVersionSource = argClientVersion != null
  ? 'arg'
  : process.env.INNERTUBE_CLIENT_VERSION != null ? 'env' : 'library-default'
if (!argError && requestedClientVersion != null &&
    !/^[A-Za-z0-9][A-Za-z0-9._-]{0,63}$/.test(requestedClientVersion)) {
  argError = `invalid Innertube client version: ${JSON.stringify(requestedClientVersion)}`
}

if (flags.has('--help')) {
  console.log(USAGE)
  process.exit(0)
}
if (argError) {
  if (jsonMode) {
    console.log(JSON.stringify({
      schemaVersion: 1, kind: 'opentubex-youtubei-harness', anonymous: true,
      error: argError
    }))
  } else {
    console.error(`${argError}\n\n${USAGE}`)
  }
  process.exit(2)
}
if (flags.has('--dry-run')) {
  console.log(JSON.stringify({
    schemaVersion: 1,
    kind: 'opentubex-youtubei-harness',
    anonymous: true,
    dryRun: true,
    videoId,
    po: flags.has('--po'),
    jsdom: flags.has('--jsdom'),
    innertubeClientVersion: { requested: requestedClientVersion, source: clientVersionSource }
  }, null, jsonMode ? 0 : 2))
  process.exit(0)
}

// Read back from the first session context after injection; stays
// null when no session was ever created (e.g. library load failed).
let usedClientVersion = null

const summary = {
  schemaVersion: 1,
  kind: 'opentubex-youtubei-harness',
  anonymous: true,
  videoId,
  node: process.version,
  innertubeClientVersion: { requested: requestedClientVersion, source: clientVersionSource },
  steps: {}
}

// The verdict is derived only from what the steps measured; a failed
// or unattempted step stays unknown/null instead of reading as a
// negative result. In particular `sabr-only` needs all three measured
// facts (0 URLs, 0 ciphers, server-ABR URL present): 0 URLs alone
// could just be undeciphered ciphers.
function streamingModeOf(measured) {
  if (!measured?.ok) return 'unknown'
  if (measured.formatsWithUrl > 0) return 'direct-urls'
  if (measured.serverAbrStreamingUrlLength > 0 &&
      measured.formatsWithSignatureCipher === 0) return 'sabr-only'
  return measured.formatsWithSignatureCipher > 0 ? 'ciphered-no-url' : 'no-urls'
}

function buildVerdict(steps) {
  const noPlayer = steps['extractor-no-player']
  const withPlayer = steps['extractor-with-player']
  const po = steps['po-token-mint']
  const feedback = steps['extractor-with-po-token']
  const measured = withPlayer?.ok ? withPlayer : null
  return {
    videoOk: !!(noPlayer?.ok && noPlayer.playability === 'OK'),
    playability: withPlayer?.playability ?? noPlayer?.playability ?? null,
    innertubeClientVersion: {
      requested: requestedClientVersion,
      source: clientVersionSource,
      used: usedClientVersion
    },
    streamingMode: streamingModeOf(withPlayer),
    formatsWithUrl: measured?.formatsWithUrl ?? null,
    formatsWithSignatureCipher: measured?.formatsWithSignatureCipher ?? null,
    serverAbrStreamingUrlPresent: measured
      ? measured.serverAbrStreamingUrlLength > 0
      : null,
    searchOk: !!steps.search?.ok,
    poToken: {
      attempted: !!po,
      ok: po ? !!po.ok : null,
      windowStub: po?.windowStub ?? null,
      // Present only when a token was minted and fed back, so the
      // no-token verdict shape is unchanged; a failed feedback call
      // still reports attempted with streamingMode 'unknown'.
      ...(feedback
        ? {
            feedback: {
              attempted: true,
              ok: !!feedback.ok,
              playability: feedback.playability ?? null,
              streamingMode: streamingModeOf(feedback),
              formatsWithUrl: feedback.ok ? feedback.formatsWithUrl : null,
              formatsWithSignatureCipher: feedback.ok
                ? feedback.formatsWithSignatureCipher
                : null,
              serverAbrStreamingUrlPresent: feedback.ok
                ? feedback.serverAbrStreamingUrlLength > 0
                : null
            }
          }
        : {})
    }
  }
}

// One measurement shape for every getBasicInfo answer, token or not,
// so steps compare field for field. Counts and lengths only: URLs
// and tokens never leave the process.
function measureInfo(info) {
  const all = [...info.formats, ...info.adaptiveFormats]
  const abrUrl = info.streamingData?.server_abr_streaming_url ?? ''
  return {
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
    // server-ABR streaming URL (deciphered via evalShim). Presence
    // of a pot= parameter is reported as a boolean: youtubei.js
    // Player.decipher appends pot only when the URL is not already
    // a SABR URL (sabr=1), so this says whether the token rode
    // along in the URL itself.
    serverAbrStreamingUrlLength: abrUrl.length,
    serverAbrUrlHasPot: /[?&]pot=/.test(abrUrl),
    formatUrlsWithPot: all.filter(f => f.url && /[?&]pot=/.test(f.url)).length
  }
}

function emit() {
  summary.verdict = buildVerdict(summary.steps)
  console.log(jsonMode ? JSON.stringify(summary) : JSON.stringify(summary, null, 2))
}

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
  let pkg = {}
  try {
    pkg = JSON.parse(await readFile(join(dir, 'package.json'), 'utf8'))
    version = pkg.version
  } catch { /* version is reporting only */ }
  // Import through the package entry the host would ship: for a dir we
  // cannot rely on exports resolution from here, so read the entry from
  // package.json (exports/main), falling back to the known dist layout
  // of the pinned youtubei.js build.
  const dot = pkg.exports?.['.'] ?? pkg.exports
  const declared = subpath
    ? pkg.exports?.[subpath]
    : (typeof dot === 'string' ? dot : dot?.import ?? dot?.default ?? pkg.main)
  const entry = declared
    ? join(dir, typeof declared === 'string' ? declared : declared.import ?? declared.default)
    : subpath
      ? join(dir, 'dist', 'exports', `${subpath.slice(1)}.js`)
      : join(dir, 'dist', 'src', 'platform', 'node.js')
  return { mod: await import(pathToFileURL(entry).href), version, dir }
}

let youtubei
try {
  youtubei = await loadPackage('YOUTUBEI_PATH', 'youtubei.js')
} catch (error) {
  summary.library = errView(error)
  emit()
  process.exit(2)
}
summary.library = {
  youtubeiVersion: youtubei.version,
  youtubeiDir: youtubei.dir,
  exports: Object.keys(youtubei.mod).filter(k => /innertube|platform|cache/i.test(k))
}

// Every session the harness creates goes through here so the
// requested client version is injected into its context before the
// first call (see header). Injection failure fails the step: a run
// that silently measured the library default would read as a result
// for the requested version.
async function makeExtractor(options) {
  const extractor = await createExtractor(options)
  const client = extractor.getContext()?.client
  if (requestedClientVersion != null) {
    if (!client || typeof client !== 'object') {
      throw new Error('session context has no client object to inject clientVersion into')
    }
    client.clientVersion = requestedClientVersion
    if (client.clientVersion !== requestedClientVersion) {
      throw new Error(
        `clientVersion injection did not stick (context still ${client.clientVersion})`)
    }
  }
  usedClientVersion ??= client?.clientVersion ?? null
  return extractor
}

let context = null
await step('extractor-no-player', async () => {
  const extractor = await makeExtractor({ library: youtubei.mod })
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
  const extractor = await makeExtractor({ library: youtubei.mod, withPlayer: true, evalShim })
  const info = await extractor.getBasicInfo(videoId)
  return {
    clientVersion: extractor.getContext()?.client?.clientVersion ?? null,
    evalShim: 'native-function',
    evalCalls,
    signatureTimestamp: extractor.getSignatureTimestamp() ?? null,
    ...measureInfo(info)
  }
})

await step('search', async () => {
  const extractor = await makeExtractor({ library: youtubei.mod })
  const page = await extractor.search('big buck bunny')
  return {
    clientVersion: extractor.getContext()?.client?.clientVersion ?? null,
    pageKeys: page && typeof page === 'object' ? Object.keys(page).slice(0, 10) : null
  }
})

if (flags.has('--po')) {
  // Held only in this process, only to feed the step below; never
  // printed, logged, or written anywhere.
  let mintedToken = null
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
        referrer: 'https://www.youtube.com/',
        // The BotGuard interpreter is appended as a <script> element;
        // without this jsdom never executes it and minting fails with
        // "BotGuard unavailable". Only Google's interpreter runs here,
        // in this isolated anonymous harness process.
        runScripts: 'dangerously',
        pretendToBeVisual: true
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
      mintedToken = token
      return { windowStub, tokenLength: token.length, validForSecs: poTokenValidForSecs() }
    } catch (error) {
      error.windowStub = windowStub
      throw error
    }
  })

  if (mintedToken) {
    // Feed the minted token back anonymously: session poToken (so
    // Player.decipher can append pot= to non-SABR URLs) plus the
    // per-call poToken (youtubei.js sends it as
    // serviceIntegrityDimensions.poToken on the player request).
    // Same measurement as extractor-with-player; whichever way
    // YouTube answers, direct URLs or still SABR, is the result.
    await step('extractor-with-po-token', async () => {
      const extractor = await makeExtractor({
        library: youtubei.mod, withPlayer: true, evalShim, poToken: mintedToken
      })
      const info = await extractor.getBasicInfo(videoId, { poToken: mintedToken })
      return {
        clientVersion: extractor.getContext()?.client?.clientVersion ?? null,
        evalShim: 'native-function',
        evalCalls,
        signatureTimestamp: extractor.getSignatureTimestamp() ?? null,
        tokenLength: mintedToken.length,
        ...measureInfo(info)
      }
    })
    mintedToken = null
  }
}

emit()
