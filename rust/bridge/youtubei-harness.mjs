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
//     node rust/bridge/youtubei-harness.mjs [videoId] [--po] [--jsdom] [--sabr]
//       [--json] [--client-version <version>]
//
// --sabr additionally takes the deciphered serverAbrStreamingUrl,
// cpn, ustreamer config and adaptive formats from the with-player
// answer (the with-po-token answer when a token was minted, with
// that token in the SABR streamer context) and POSTs real SABR
// segment requests for the lowest-bitrate audio/video formats:
// first the initialization segment, then a media segment at time 0,
// applying redirect/playback-cookie/context/backoff handshake parts
// between attempts like SabrSchemePlugin. The captured audio+video
// init/media segments are then parsed in-process (ISO-BMFF box walk
// for MP4, EBML element walk for WebM) and reported as a structured
// `playback` verdict: whether each track is append-ready for a Shaka/
// MSE SourceBuffer (full mimeType with codecs, valid init segment
// before a valid media segment, complete bytes), plus an MSE probe
// of the environment. jsdom has no MediaSource, so append-ready is
// as far as this VM proves it: `playbackProven` stays false until a
// real browser/Shaka appends and decodes.
//
// --shaka goes one step further: the real shaka-player build
// (SHAKA_PATH) in a jsdom window, through bridge createPlayer +
// loadSabr, manifest shaped as Rust builds it, host sabrUmpRequest
// POSTing real VideoPlaybackAbrRequests (redirect/backoff applied
// and retried by the hook). jsdom has no MediaSource, so a labeled
// stub (mseStub: true) receives appendBuffer calls with real segment
// bytes; it decodes nothing and currentTime cannot advance, so
// `playbackProven` still needs a resolved load plus currentTime
// advancing and stays false here. Load outcome, sabr:* events, UMP
// requests and appended segment sizes are the measurement.
//
// --browser goes the last step this VM can: the same bridge +
// loadSabr in a real headless Chromium (CHROME_PATH, else the
// Playwright cache under ~/.cache/ms-playwright) with a real
// MediaSource, driven over CDP with no extra dependency. The page
// is served on 127.0.0.1 by this process; its sabrUmpRequest hook
// POSTs each segment request back here, where the same host hook
// as --shaka makes the real UMP POST and returns the raw bytes,
// mirroring the Tauri shell injection (the SABR URL and token stay
// in this Node process; the page gets a placeholder sabrData.url).
// playbackProven there means loadSabr resolved AND the real video
// element's currentTime advanced past 0.5 s with decoded frames
// (getVideoPlaybackQuality), sampled in the page. Headless
// Chromium is still not a packaged shell, a phone, or a fully
// attested session; the verdict says which browser ran.
//
// The protobuf/UMP wire
// code is a minimal port of rust/crates/opentubex-net/src/sabr.rs
// (field numbers from the googlevideo protos the app pins), so the
// harness needs no extra library. Only segment metadata is
// reported (itag, init/media, sequence, byte count, completeness,
// first box type); segment bytes, the SABR URL and the token never
// leave the process.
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
// the same streamingMode/counts measured on that answer), and
// `sabr` when --sabr ran (bytes/attempts/protection status plus the
// slim `playback` verdict; the full per-track box/EBML parse is in
// `steps['sabr-segment'].playback`). Without
// --json the same object is pretty-printed for a
// human. Bump schemaVersion on any field removal or meaning change.

import { readFile } from 'node:fs/promises'
import { join } from 'node:path'
import { pathToFileURL } from 'node:url'
import { createExtractor, createPlayer, mintPoToken, poTokenValidForSecs } from './player-bridge.js'

const USAGE = `Usage: node rust/bridge/youtubei-harness.mjs [videoId] [options]

Anonymous real-library harness for the Innertube extractor + PO-token
bridge. No account, no cookies. Prints one JSON summary; tokens and
streaming URLs are never printed, only counts/lengths/presence.

Options:
  --json                     single-line JSON on stdout, nothing else
  --po                       also attempt PO-token mint + feedback call
  --jsdom                    stand up a jsdom window for --po minting
  --sabr                     also fetch real SABR audio+video init +
                             media segments and report a Shaka/MSE
                             append-readiness playback verdict (uses
                             the minted token when --po minted one)
  --shaka                    also run the real shaka-player build
                             (SHAKA_PATH package dir) in a jsdom
                             window through bridge createPlayer +
                             loadSabr, with a real SABR UMP host hook;
                             reports load outcome, sabr:* events and
                             whether currentTime advanced (jsdom has
                             no MediaSource, so decode stays unproven
                             there; uses the minted token when present)
  --browser                  also run bridge loadSabr in a real
                             headless Chromium (CHROME_PATH or the
                             Playwright cache) with a real
                             MediaSource; the page's UMP hook POSTs
                             back to this process, which makes the
                             real SABR POSTs. playbackProven needs
                             currentTime advancing with decoded
                             frames there (uses the minted token
                             when present)
  --client-version <version> Innertube WEB client version to inject
                             into each session context (wins over the
                             INNERTUBE_CLIENT_VERSION env var; unset
                             means the youtubei.js library default)
  --dry-run                  print resolved config as JSON, exit 0
  --help                     print this usage, exit 0

Env: YOUTUBEI_PATH, BGUTILS_PATH, JSDOM_PATH, SHAKA_PATH (package dirs),
CHROME_PATH (Chromium binary for --browser),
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
  } else if (['--json', '--po', '--jsdom', '--sabr', '--shaka', '--browser', '--dry-run', '--help'].includes(a)) {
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
    sabr: flags.has('--sabr'),
    shaka: flags.has('--shaka'),
    browser: flags.has('--browser'),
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

// Played time from timestamped currentTime samples, measured
// against the wall clock and playbackRate (the desktop-session
// console's accounting): a seek, forward, backward, or while
// paused, is recorded and never counted as watched time, and a
// stall counts only the media time that actually advanced. The
// 60 s verdict reads this, never end minus start, which a single
// seek past 60 s would satisfy. Pure and self-contained: the
// --browser page gets this same function injected to decide when
// to stop sampling, and the host re-derives the verdict from the
// raw samples the page returns.
function playedFromSamples(samples) {
  let playedSeconds = 0
  let wallSeconds = 0
  let seeksDetected = 0
  if (!Array.isArray(samples)) return { playedSeconds, wallSeconds, seeksDetected }
  for (let i = 1; i < samples.length; i++) {
    const prev = samples[i - 1]
    const cur = samples[i]
    if (![prev, cur].every(s => s &&
        Number.isFinite(s.currentTime) && s.currentTime >= 0 &&
        Number.isFinite(s.wallMs))) {
      continue
    }
    // Samples land every 500 ms; a longer gap (sleep, a suspended
    // tab, a clock jump) is unobserved time. Credit at most 2 s
    // of it, or one gap plus a seek inside it would read as a
    // sustained watch in a single step.
    const elapsed = Math.min(2,
      Math.max(0, (cur.wallMs - prev.wallMs) / 1000))
    if (!prev.paused) wallSeconds += elapsed
    const rate = Number.isFinite(prev.playbackRate) && prev.playbackRate > 0
      ? prev.playbackRate : 1
    const expected = prev.paused ? 0 : elapsed * rate
    const delta = cur.currentTime - prev.currentTime
    if (delta > expected + 0.35 || delta < -0.35) {
      seeksDetected++
      playedSeconds += Math.max(0, Math.min(delta, expected))
    } else if (delta > 0) {
      // The 0.35 s is seek-threshold slack, never credited: at
      // 500 ms sampling, crediting it per sample would let
      // 0.85 s of media per 0.5 s of wall clear 60 s in ~36 s.
      playedSeconds += Math.min(delta, expected)
    }
  }
  return { playedSeconds, wallSeconds, seeksDetected }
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
  const sabr = steps['sabr-segment']
  const shaka = steps['shaka-sabr']
  const browser = steps['browser-sabr']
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
    },
    // Present only when --sabr ran, like poToken.feedback above.
    ...(sabr
      ? {
          sabr: {
            attempted: true,
            ok: !!sabr.ok,
            poTokenUsed: sabr.poTokenUsed ?? null,
            initBytes: sabr.initBytes ?? null,
            mediaBytes: sabr.mediaBytes ?? null,
            attempts: sabr.attempts?.length ?? null,
            streamProtectionStatus: sabr.streamProtectionStatus ?? null,
            // Slim playback verdict; the full per-track parse is in
            // steps['sabr-segment'].playback. Additive, schema stays 1.
            ...(sabr.playback
              ? {
                  playback: {
                    status: sabr.playback.status,
                    appendReady: sabr.playback.appendReady,
                    playbackProven: sabr.playback.playbackProven,
                    mseAvailable: sabr.playback.mse.mediaSource,
                    blockers: sabr.playback.blockers,
                    tracks: Object.fromEntries(Object.entries(sabr.playback.tracks)
                      .map(([role, t]) => [role, {
                        itag: t.itag, mimeType: t.mimeType,
                        initValid: t.init.valid, mediaValid: t.media.valid,
                        appendReady: t.appendReady
                      }]))
                  }
                }
              : {})
          }
        }
      : {}),
    // Present only when --shaka ran. playbackProven needs a resolved
    // load AND currentTime advancing; anything less stays false.
    ...(shaka
      ? {
          shaka: {
            attempted: true,
            ok: !!shaka.ok,
            shakaVersion: shaka.shakaVersion ?? null,
            browserSupported: shaka.browserSupported ?? null,
            mediaSource: shaka.mediaSource ?? null,
            mseStub: shaka.mseStub ?? null,
            appendedSegments: shaka.appendedSegments?.length ?? null,
            appendedBytes: shaka.appendedSegments
              ?.reduce((sum, seg) => sum + (seg.bytes ?? 0), 0) ?? null,
            loadOk: shaka.loadOk ?? null,
            loadError: shaka.loadError ?? null,
            umpRequests: shaka.umpRequests?.length ?? null,
            sabrEvents: shaka.sabrEvents ?? null,
            streamProtectionStatus: shaka.streamProtectionStatus ?? null,
            currentTimeStart: shaka.currentTimeStart ?? null,
            currentTimeEnd: shaka.currentTimeEnd ?? null,
            currentTimeAdvanced: shaka.currentTimeAdvanced ?? null,
            playbackProven: shaka.playbackProven ?? null,
            blockers: shaka.blockers ?? null
          }
        }
      : {}),
    // Present only when --browser ran: real Chromium + MediaSource,
    // so playbackProven there is decode evidence, still not a
    // packaged shell, a phone, or an attested session.
    ...(browser
      ? {
          browser: {
            attempted: true,
            ok: !!browser.ok,
            chromeVersion: browser.chromeVersion ?? null,
            shakaVersion: browser.shakaVersion ?? null,
            mediaSource: browser.mediaSource ?? null,
            mseStub: browser.mseStub ?? null,
            loadOk: browser.loadOk ?? null,
            loadError: browser.loadError ?? null,
            umpRequests: browser.umpRequests?.length ?? null,
            sabrEvents: browser.sabrEvents ?? null,
            streamProtectionStatus: browser.streamProtectionStatus ?? null,
            currentTimeStart: browser.currentTimeStart ?? null,
            currentTimeEnd: browser.currentTimeEnd ?? null,
            currentTimeAdvanced: browser.currentTimeAdvanced ?? null,
            decodedFrames: browser.decodedFrames ?? null,
            videoWidth: browser.videoWidth ?? null,
            videoHeight: browser.videoHeight ?? null,
            playbackProven: browser.playbackProven ?? null,
            // Seek-proof played time behind the sustained tier;
            // currentTimeEnd - currentTimeStart is not it.
            playedSeconds: browser.playedSeconds ?? null,
            wallSeconds: browser.wallSeconds ?? null,
            seeksDetected: browser.seeksDetected ?? null,
            // Sustained playback is its own tier: decode proof
            // past 0.5 s must never be read as the 60 s session.
            sustained60sProven: browser.sustained60sProven ?? null,
            sustainedTargetSeconds:
              browser.sustainedTargetSeconds ?? null,
            manifestDuration: browser.manifestDuration ?? null,
            blockers: browser.blockers ?? null
          }
        }
      : {})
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
    // Measured detail a step attached to its failure (e.g. the SABR
    // attempts before the server refused); counts only, as elsewhere.
    ...(error.detail ?? {}),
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

// Latest with-player answer, kept in-process only as the --sabr
// step's input (its serverAbrStreamingUrl/ustreamer config are
// never printed); the with-po-token answer replaces it when present.
let sabrSource = null

await step('extractor-with-player', async () => {
  const extractor = await makeExtractor({ library: youtubei.mod, withPlayer: true, evalShim })
  const info = await extractor.getBasicInfo(videoId)
  sabrSource = { info, client: extractor.getContext()?.client ?? null }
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

// Held only in this process, only to feed the feedback and --sabr
// steps below; never printed, logged, or written anywhere.
let mintedToken = null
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
      sabrSource = { info, client: extractor.getContext()?.client ?? null }
      return {
        clientVersion: extractor.getContext()?.client?.clientVersion ?? null,
        evalShim: 'native-function',
        evalCalls,
        signatureTimestamp: extractor.getSignatureTimestamp() ?? null,
        tokenLength: mintedToken.length,
        ...measureInfo(info)
      }
    })
    if (!flags.has('--sabr') && !flags.has('--shaka') && !flags.has('--browser')) mintedToken = null
  }
}
// --- Real SABR segment fetch (--sabr) ---
//
// Minimal port of the wire code in rust/crates/opentubex-net/src/
// sabr.rs, which itself mirrors SabrSchemePlugin.js: one segment is
// one POST of a protobuf VideoPlaybackAbrRequest to the
// serverAbrStreamingUrl (rn request-number parameter), answered by
// a UMP part stream whose MEDIA_HEADER parts select the MEDIA
// payloads and whose other parts carry the session state the next
// request echoes (redirect URL, playback cookie, SABR contexts,
// backoff). Field numbers are the googlevideo protos' (the version
// package.json pins); hand-rolled wire format, no new dependency.
// Two requests are made, like Shaka's first two: the video
// initialization segment, then a media segment at player time 0
// with the audio format reported fully buffered. Handshake answers
// (no media yet) are applied and retried, at most 8 attempts total.

const SABR_PART = {
  MEDIA_HEADER: 20, MEDIA: 21, MEDIA_END: 22, NEXT_REQUEST_POLICY: 35,
  SABR_REDIRECT: 43, SABR_ERROR: 44, RELOAD_PLAYER_RESPONSE: 46,
  SABR_CONTEXT_UPDATE: 57, STREAM_PROTECTION_STATUS: 58
}
const SABR_MAX_RESPONSE_BYTES = 128 * 1024 * 1024 // sabrProtocol.js budget

function protoVarint(out, value) {
  let v = BigInt.asUintN(64, BigInt(value))
  do {
    let byte = Number(v & 0x7fn)
    v >>= 7n
    if (v) byte |= 0x80
    out.push(byte)
  } while (v)
}
const protoVarintField = (out, number, value) => {
  protoVarint(out, number << 3)
  protoVarint(out, value)
}
const protoBytesField = (out, number, bytes) => {
  protoVarint(out, (number << 3) | 2)
  protoVarint(out, bytes.length)
  for (const byte of bytes) out.push(byte)
}
const protoStringField = (out, number, text) =>
  protoBytesField(out, number, new TextEncoder().encode(text))

// Yields [fieldNumber, varintNumber | Uint8Array]; fixed32/64 fields
// are skipped (reported as null) since nothing here reads them.
function* protoFields(bytes) {
  let offset = 0
  const readVarint = () => {
    let value = 0n
    let shift = 0n
    for (;;) {
      if (offset >= bytes.length) throw new Error('truncated protobuf varint')
      const byte = bytes[offset++]
      value |= BigInt(byte & 0x7f) << shift
      if (!(byte & 0x80)) return value
      shift += 7n
      if (shift > 63n) throw new Error('protobuf varint too long')
    }
  }
  while (offset < bytes.length) {
    const tag = readVarint()
    const number = Number(tag >> 3n)
    switch (Number(tag & 7n)) {
      case 0: yield [number, Number(readVarint())]; break
      case 2: {
        const length = Number(readVarint())
        if (offset + length > bytes.length) throw new Error('truncated protobuf bytes field')
        yield [number, bytes.subarray(offset, offset + length)]
        offset += length
        break
      }
      case 5: offset += 4; yield [number, null]; break
      case 1: offset += 8; yield [number, null]; break
      default: throw new Error(`unsupported protobuf wire type ${Number(tag & 7n)}`)
    }
    if (offset > bytes.length) throw new Error('truncated protobuf fixed field')
  }
}
const protoField = (bytes, wanted) => {
  for (const [number, value] of protoFields(bytes)) {
    if (number === wanted) return value
  }
  return undefined
}

// UMP varint (sabr.rs read_ump_varint): the first byte's leading
// ones say how many bytes follow, value bits are little-endian.
function readUmpVarint(bytes, offset) {
  const first = bytes[offset]
  if (first === undefined) return null
  const length = first < 0x80 ? 1 : first < 0xc0 ? 2 : first < 0xe0 ? 3 : first < 0xf0 ? 4 : 5
  if (offset + length > bytes.length) return null
  let value = length === 5 ? 0 : first & (0xff >> length)
  let shift = length === 5 ? 0 : 8 - length
  for (let i = 1; i < length; i++) {
    value += bytes[offset + i] * 2 ** shift
    shift += 8
  }
  return [value, length]
}

const sabrFormatIdBytes = ({ itag, lastModified, xtags }) => {
  const out = []
  protoVarintField(out, 1, itag)
  if (lastModified) protoVarintField(out, 2, lastModified)
  if (xtags) protoStringField(out, 3, xtags)
  return Uint8Array.from(out)
}

function encodeSabrRequest({ audio, video, isInit, client, poTokenBytes, session, ustreamerConfig, playerTimeMs = 0 }) {
  const abrState = []
  if (video.height) {
    protoVarintField(abrState, 16, video.height) // stickyResolution
    protoVarintField(abrState, 21, video.height) // lastManualSelectedResolution
    protoVarintField(abrState, 18, video.width ?? 0)
    protoVarintField(abrState, 19, video.height)
  }
  protoVarintField(abrState, 22, 0) // viewport not flexible
  protoVarintField(abrState, 23, 0) // bandwidthEstimate, as at app start
  protoVarintField(abrState, 28, playerTimeMs) // playerTimeMs
  const rate = new DataView(new ArrayBuffer(4))
  rate.setFloat32(0, 1, true)
  protoVarint(abrState, (35 << 3) | 5) // playbackRate, fixed32
  for (const byte of new Uint8Array(rate.buffer)) abrState.push(byte)
  protoVarintField(abrState, 40, 0) // enabledTrackTypesBitfield (video request)
  protoVarintField(abrState, 46, audio.isDrc ? 1 : 0)
  protoVarintField(abrState, 76, audio.isVoiceBoost ? 1 : 0)

  const clientInfo = []
  const clientNameIds = { WEB: 1, MWEB: 2, ANDROID: 3, IOS: 5, TVHTML5: 7, WEB_EMBEDDED_PLAYER: 56 }
  if (client?.hl) protoStringField(clientInfo, 1, client.hl)
  if (client?.deviceMake) protoStringField(clientInfo, 12, client.deviceMake)
  if (client?.deviceModel) protoStringField(clientInfo, 13, client.deviceModel)
  if (clientNameIds[client?.clientName] != null) {
    protoVarintField(clientInfo, 16, clientNameIds[client.clientName])
  }
  if (client?.clientVersion) protoStringField(clientInfo, 17, client.clientVersion)
  if (client?.osName) protoStringField(clientInfo, 18, client.osName)
  if (client?.osVersion) protoStringField(clientInfo, 19, client.osVersion)

  const streamerContext = []
  protoBytesField(streamerContext, 1, Uint8Array.from(clientInfo))
  protoBytesField(streamerContext, 2, poTokenBytes)
  if (session.playbackCookie) protoBytesField(streamerContext, 3, session.playbackCookie)
  for (const [type, value] of session.contexts) {
    if (!session.activeContextTypes.has(type)) continue
    const context = []
    protoVarintField(context, 1, type)
    protoBytesField(context, 2, value)
    protoBytesField(streamerContext, 5, Uint8Array.from(context))
  }
  for (const type of session.contexts.keys()) {
    if (!session.activeContextTypes.has(type)) protoVarintField(streamerContext, 6, type)
  }

  const out = []
  protoBytesField(out, 1, Uint8Array.from(abrState))
  if (!isInit) {
    // The media request names the formats whose init it already has,
    // and reports the audio format fully buffered so only the wanted
    // video segment is sent (fillBufferedRanges in the app).
    protoBytesField(out, 2, sabrFormatIdBytes(audio))
    protoBytesField(out, 2, sabrFormatIdBytes(video))
    const fullAudio = []
    protoBytesField(fullAudio, 1, sabrFormatIdBytes(audio))
    protoVarintField(fullAudio, 2, 0)
    protoVarintField(fullAudio, 3, 2147483647)
    protoVarintField(fullAudio, 4, 2147483647)
    protoVarintField(fullAudio, 5, 2147483647)
    protoBytesField(out, 3, Uint8Array.from(fullAudio))
  }
  protoBytesField(out, 5, ustreamerConfig)
  protoBytesField(out, 16, sabrFormatIdBytes(audio))
  protoBytesField(out, 17, sabrFormatIdBytes(video))
  protoBytesField(out, 19, Uint8Array.from(streamerContext))
  return Uint8Array.from(out)
}

// Parse one UMP response, keeping every segment it carries (the app
// keeps only the wanted one; the harness reports all it received).
function parseSabrResponse(bytes) {
  const parsed = {
    segments: [], partTypes: {}, redirectUrl: null, backoffTimeMs: null,
    playbackCookie: null, contextUpdates: [], streamProtectionStatus: null,
    reloadPlayer: false, sabrError: null
  }
  const byHeaderId = new Map()
  let offset = 0
  while (offset < bytes.length) {
    const type = readUmpVarint(bytes, offset)
    if (!type) throw new Error('truncated UMP part type')
    offset += type[1]
    const size = readUmpVarint(bytes, offset)
    if (!size) throw new Error('truncated UMP part size')
    offset += size[1]
    if (size[0] > SABR_MAX_RESPONSE_BYTES) throw new Error('UMP part over the 128 MiB budget')
    if (offset + size[0] > bytes.length) throw new Error('truncated UMP part payload')
    const payload = bytes.subarray(offset, offset + size[0])
    offset += size[0]
    parsed.partTypes[type[0]] = (parsed.partTypes[type[0]] ?? 0) + 1
    switch (type[0]) {
      case SABR_PART.MEDIA_HEADER: {
        const segment = { chunks: [], bytes: 0, complete: false }
        for (const [number, value] of protoFields(payload)) {
          if (number === 1) segment.headerId = value
          else if (number === 8) segment.isInitialization = !!value
          else if (number === 9) segment.sequenceNumber = value
          else if (number === 11) segment.startMs = value
          else if (number === 12) segment.durationMs = value
          else if (number === 13) {
            segment.itag = protoField(value, 1) ?? null
            segment.lastModified = protoField(value, 2) ?? 0
          } else if (number === 14) segment.expectedBytes = value
        }
        byHeaderId.set(segment.headerId, segment)
        parsed.segments.push(segment)
        break
      }
      case SABR_PART.MEDIA: {
        const headerId = readUmpVarint(payload, 0)
        const segment = headerId && byHeaderId.get(headerId[0])
        if (segment) {
          segment.chunks.push(payload.subarray(headerId[1]))
          segment.bytes += payload.length - headerId[1]
        }
        break
      }
      case SABR_PART.MEDIA_END: {
        const headerId = readUmpVarint(payload, 0)
        const segment = headerId && byHeaderId.get(headerId[0])
        if (segment) segment.complete = true
        break
      }
      case SABR_PART.NEXT_REQUEST_POLICY:
        parsed.backoffTimeMs = protoField(payload, 4) ?? null
        parsed.playbackCookie = protoField(payload, 7) ?? null
        break
      case SABR_PART.SABR_REDIRECT: {
        const url = protoField(payload, 1)
        parsed.redirectUrl = url ? new TextDecoder().decode(url) : null
        break
      }
      case SABR_PART.SABR_ERROR: {
        const kind = protoField(payload, 1)
        parsed.sabrError = {
          type: kind ? new TextDecoder().decode(kind) : '',
          code: protoField(payload, 2) ?? 0
        }
        break
      }
      case SABR_PART.RELOAD_PLAYER_RESPONSE:
        parsed.reloadPlayer = true
        break
      case SABR_PART.SABR_CONTEXT_UPDATE: {
        const contextType = protoField(payload, 1)
        if (contextType != null) {
          parsed.contextUpdates.push({
            type: contextType,
            value: protoField(payload, 3) ?? new Uint8Array(),
            sendByDefault: !!protoField(payload, 4),
            keepExisting: protoField(payload, 5) === 2
          })
        }
        break
      }
      case SABR_PART.STREAM_PROTECTION_STATUS:
        parsed.streamProtectionStatus = protoField(payload, 1) ?? null
        break
    }
  }
  return parsed
}

const segmentView = segment => {
  const first = segment.chunks[0]
  // First box type of an MP4 segment (ftyp/moov/moof...), or the
  // EBML magic of a WebM one: proof the bytes are media, not an
  // error page. Anything non-printable reports null.
  let firstBox = null
  if (first?.length >= 8) {
    const box = String.fromCharCode(...first.subarray(4, 8))
    if (/^[ -~]{4}$/.test(box)) firstBox = box
    else if (first[0] === 0x1a && first[1] === 0x45 && first[2] === 0xdf && first[3] === 0xa3) {
      firstBox = 'ebml'
    }
  }
  return {
    itag: segment.itag ?? null,
    isInitialization: !!segment.isInitialization,
    sequenceNumber: segment.sequenceNumber ?? null,
    startMs: segment.startMs ?? null,
    durationMs: segment.durationMs ?? null,
    bytes: segment.bytes,
    expectedBytes: segment.expectedBytes ?? null,
    complete: segment.complete,
    firstBox
  }
}

// --- Segment parse + Shaka/MSE append-readiness verdict ---
//
// Shaka opens one SourceBuffer per track from the manifest mimeType
// (codecs included) and appends the initialization segment before
// media segments; without MediaSource (jsdom, Node) nothing can be
// appended or decoded here. So this proves the furthest honest
// point: both segments parse as the container/codec the mimeType
// claims, are complete, and are in append order. Segment bytes stay
// in-process; only structure, counts and sizes are reported.

const concatChunks = segment => {
  const bytes = new Uint8Array(segment.bytes)
  let offset = 0
  for (const chunk of segment.chunks) { bytes.set(chunk, offset); offset += chunk.length }
  return bytes
}
const u32 = (b, o) => ((b[o] << 24) | (b[o + 1] << 16) | (b[o + 2] << 8) | b[o + 3]) >>> 0
const u64 = (b, o) => Number((BigInt(u32(b, o)) << 32n) | BigInt(u32(b, o + 4)))
const ascii = (b, o, n) => String.fromCharCode(...b.subarray(o, o + n))

// ISO-BMFF box walk. Containers are recursed (stsd after its 8-byte
// full-box header + entry count); every box must fit its parent and
// the top level must consume the segment exactly.
function parseMp4(bytes) {
  const info = { container: 'mp4', boxes: [], errors: [] }
  const containers = new Set(['moov', 'trak', 'mdia', 'minf', 'stbl', 'mvex', 'moof',
    'traf', 'edts', 'dinf', 'udta', 'mfra'])
  const walk = (start, end, depth) => {
    // Corrupt nesting is 8 bytes a level: without a cap it
    // overflows the stack instead of reporting a parse error.
    if (depth > 16) { info.errors.push('box nesting deeper than 16'); return }
    let offset = start
    while (offset < end) {
      if (offset + 8 > end) { info.errors.push(`truncated box header at ${offset}`); return }
      let size = u32(bytes, offset)
      const type = ascii(bytes, offset + 4, 4)
      let header = 8
      if (size === 1) { size = u64(bytes, offset + 8); header = 16 }
      else if (size === 0) size = end - offset
      if (size < header || offset + size > end) {
        info.errors.push(`box ${type} size ${size} overruns parent at ${offset}`)
        return
      }
      if (depth === 0) info.boxes.push(type)
      const body = offset + header
      const boxEnd = offset + size
      if (type === 'ftyp') {
        info.majorBrand = ascii(bytes, body, 4)
        info.compatibleBrands = []
        for (let o = body + 8; o + 4 <= boxEnd; o += 4) info.compatibleBrands.push(ascii(bytes, o, 4))
      } else if (type === 'mvhd' || type === 'mdhd') {
        const v = bytes[body]
        const o = body + 4 + (v === 1 ? 16 : 8)
        info[type === 'mvhd' ? 'movieTimescale' : 'mediaTimescale'] = u32(bytes, o)
        info[type === 'mvhd' ? 'movieDuration' : 'mediaDuration'] =
          v === 1 ? u64(bytes, o + 4) : u32(bytes, o + 4)
      } else if (type === 'hdlr') info.handler = ascii(bytes, body + 8, 4)
      else if (type === 'avcC') {
        // SPS/PPS counts after configVersion/profile/compat/level/lengthSize.
        info.avcCBytes = size - header
        info.spsCount = bytes[body + 5] & 0x1f
        let o = body + 6
        for (let i = 0; i < info.spsCount && o + 2 <= boxEnd; i++) {
          o += 2 + ((bytes[o] << 8) | bytes[o + 1])
        }
        info.ppsCount = o < boxEnd ? bytes[o] : null
      } else if (type === 'mfhd') info.fragmentSequence = u32(bytes, body + 4)
      else if (type === 'tfhd') {
        info.trackId = u32(bytes, body + 4)
        info.tfhdFlags = u32(bytes, body) & 0xffffff
      } else if (type === 'tfdt') {
        info.baseDecodeTime = bytes[body] === 1 ? u64(bytes, body + 4) : u32(bytes, body + 4)
      } else if (type === 'trun') {
        info.sampleCount = (info.sampleCount ?? 0) + u32(bytes, body + 4)
      } else if (type === 'mdat') info.mdatBytes = size - header
      if (containers.has(type)) walk(body, boxEnd, depth + 1)
      else if (type === 'stsd') {
        info.sampleEntry = boxEnd - body >= 16 ? ascii(bytes, body + 12, 4) : null
        walk(body + 8, boxEnd, depth + 1)
      } else if (['avc1', 'mp4a', 'vp09', 'av01'].includes(type)) {
        info.sampleEntry = type
        // Codec config box sits after the fixed sample-entry fields
        // (78 bytes video, 28 audio); scan child boxes from there.
        walk(body + (type === 'mp4a' ? 28 : 78), boxEnd, depth + 1)
      } else if (type === 'esds') info.esdsBytes = size - header
      else if (type === 'trex') info.trexTrackId = u32(bytes, body + 4)
      offset = boxEnd
    }
    if (offset !== end) info.errors.push(`box walk ended at ${offset}, parent ends ${end}`)
  }
  walk(0, bytes.length, 0)
  return info
}

// EBML element walk (WebM). IDs keep their length-marker bits, sizes
// strip them; all-ones size means unknown (Segment/Cluster run to
// the end of what was captured). Only structure is reported.
function parseWebm(bytes) {
  const info = { container: 'webm', elements: [], errors: [] }
  const names = {
    0x1a45dfa3: 'EBML', 0x18538067: 'Segment', 0x114d9b74: 'SeekHead',
    0x1549a966: 'Info', 0x1654ae6b: 'Tracks', 0xae: 'TrackEntry',
    0x1f43b675: 'Cluster', 0xe7: 'Timestamp', 0xa3: 'SimpleBlock',
    0x4282: 'DocType', 0x86: 'CodecID', 0x63a2: 'CodecPrivate',
    0x83: 'TrackType', 0x2ad7b1: 'TimestampScale', 0x4489: 'Duration'
  }
  const containers = new Set(['EBML', 'Segment', 'SeekHead', 'Info', 'Tracks',
    'TrackEntry', 'Cluster'])
  const vint = (offset, keepMarker) => {
    const first = bytes[offset]
    if (first === undefined) return null
    let length = 1
    while (length <= 8 && !(first & (0x80 >> (length - 1)))) length++
    if (length > 8 || offset + length > bytes.length) return null
    let value = keepMarker ? first : first & (0xff >> length)
    let unknown = !keepMarker && value === (0xff >> length)
    for (let i = 1; i < length; i++) {
      value = value * 256 + bytes[offset + i]
      if (bytes[offset + i] !== 0xff) unknown = false
    }
    return { value, length, unknown }
  }
  const walk = (start, end, depth) => {
    if (depth > 16) { info.errors.push('element nesting deeper than 16'); return }
    let offset = start
    while (offset < end) {
      const id = vint(offset, true)
      const size = id && vint(offset + id.length, false)
      if (!id || !size) { info.errors.push(`truncated EBML element at ${offset}`); return }
      const name = names[id.value] ?? `0x${id.value.toString(16)}`
      const body = offset + id.length + size.length
      let elemEnd = size.unknown ? end : body + size.value
      if (elemEnd > end) {
        // Streaming WebM: Segment (in the init segment) and Cluster
        // declare the whole stream's size, of which this segment is
        // only the captured prefix. Clamp and record, not an error;
        // any other element overrunning its parent is corruption.
        if (name !== 'Segment' && name !== 'Cluster') {
          info.errors.push(`element ${name} size ${size.value} overruns parent at ${offset}`)
          return
        }
        info[`${name.toLowerCase()}DeclaredBytes`] = size.value
        elemEnd = end
      }
      if (depth === 0) info.elements.push(name)
      if (name === 'DocType') info.docType = ascii(bytes, body, size.value)
      else if (name === 'CodecID') info.codecId = ascii(bytes, body, size.value)
      else if (name === 'CodecPrivate') {
        info.codecPrivateBytes = size.value
        info.codecPrivateHead = size.value >= 8 ? ascii(bytes, body, 8) : null
      } else if (name === 'TrackType') info.trackType = bytes[body]
      else if (name === 'TimestampScale' || name === 'Timestamp') {
        let v = 0
        for (let i = 0; i < size.value; i++) v = v * 256 + bytes[body + i]
        info[name === 'Timestamp' ? 'clusterTimestamp' : 'timestampScale'] = v
      } else if (name === 'SimpleBlock') {
        info.blockCount = (info.blockCount ?? 0) + 1
        info.blockBytes = (info.blockBytes ?? 0) + size.value
        if (info.firstBlockKeyframe == null && size.value >= 4) {
          info.firstBlockKeyframe = !!(bytes[body + 3] & 0x80)
          info.firstBlockTimecode = (bytes[body + 1] << 8) | bytes[body + 2]
          if (info.firstBlockTimecode >= 0x8000) info.firstBlockTimecode -= 0x10000
        }
      }
      if (containers.has(name)) walk(body, elemEnd, depth + 1)
      offset = elemEnd
      if (size.unknown) break
    }
  }
  walk(0, bytes.length, 0)
  return info
}

// WebM init starts with the EBML header, media with a Cluster.
const parseSegment = bytes =>
  (bytes[0] === 0x1a && bytes[1] === 0x45 && bytes[2] === 0xdf && bytes[3] === 0xa3) ||
  (bytes[0] === 0x1f && bytes[1] === 0x43 && bytes[2] === 0xb6 && bytes[3] === 0x75)
    ? parseWebm(bytes)
    : parseMp4(bytes)

// One track's append-readiness: complete init before complete media,
// both parsing as the container/codec the full mimeType claims.
function trackVerdict(role, format, init, media) {
  const mimeType = format.codecs
    ? `${format.mimeType}; codecs="${format.codecs}"`
    : format.mimeType
  const view = (segment, isInit) => {
    if (!segment) return { present: false, valid: false, errors: ['segment not received'] }
    const parsed = parseSegment(concatChunks(segment))
    const errors = [...parsed.errors]
    if (!segment.complete) errors.push('MEDIA_END not received')
    if (segment.expectedBytes != null && segment.bytes !== segment.expectedBytes) {
      errors.push(`bytes ${segment.bytes} != MediaHeader ${segment.expectedBytes}`)
    }
    if (parsed.container === 'mp4') {
      if (isInit) {
        if (parsed.boxes[0] !== 'ftyp' || !parsed.boxes.includes('moov')) {
          errors.push(`init boxes ${parsed.boxes.join(',')} lack ftyp+moov`)
        }
        if (!parsed.sampleEntry) errors.push('no stsd sample entry')
        if (parsed.handler !== (role === 'video' ? 'vide' : 'soun')) {
          errors.push(`handler ${parsed.handler} does not match ${role}`)
        }
        if (parsed.trexTrackId == null) errors.push('no mvex/trex: not a fragmented init')
        if (format.codecs?.startsWith('avc1') &&
            !(parsed.sampleEntry === 'avc1' && parsed.spsCount > 0 && parsed.ppsCount > 0)) {
          errors.push('avc1 mimeType without avcC SPS/PPS in init')
        }
        if (format.codecs?.startsWith('mp4a') && !parsed.esdsBytes) {
          errors.push('mp4a mimeType without esds in init')
        }
      } else {
        if (!parsed.boxes.includes('moof') || !parsed.boxes.includes('mdat')) {
          errors.push(`media boxes ${parsed.boxes.join(',')} lack moof+mdat`)
        }
        if (!(parsed.sampleCount > 0)) errors.push('trun sample count is 0/missing')
        if (!(parsed.mdatBytes > 0)) errors.push('mdat is empty/missing')
        if (parsed.baseDecodeTime == null) errors.push('no tfdt base decode time')
      }
    } else if (isInit) {
      if (parsed.docType !== 'webm') errors.push(`DocType ${parsed.docType} is not webm`)
      if (!parsed.codecId) errors.push('no Tracks CodecID')
      if (format.codecs === 'opus' &&
          !(parsed.codecId === 'A_OPUS' && parsed.codecPrivateHead === 'OpusHead')) {
        errors.push('opus mimeType without A_OPUS + OpusHead CodecPrivate')
      }
    } else {
      if (!parsed.elements.includes('Cluster')) errors.push('no Cluster element')
      if (!(parsed.blockCount > 0)) errors.push('no SimpleBlock in Cluster')
    }
    return {
      present: true, valid: errors.length === 0, errors,
      bytes: segment.bytes, expectedBytes: segment.expectedBytes ?? null,
      complete: segment.complete, sequenceNumber: segment.sequenceNumber ?? null,
      startMs: segment.startMs ?? null, durationMs: segment.durationMs ?? null,
      ...parsed
    }
  }
  const initView = view(init, true)
  const mediaView = view(media, false)
  const checks = {
    mimeTypeWithCodecs: !!format.codecs,
    initValid: initView.valid,
    mediaValid: mediaView.valid,
    mediaStartsAtZero: media?.startMs === 0,
    appendOrder: ['init', 'media']
  }
  return {
    role, itag: format.itag, mimeType, codecs: format.codecs ?? null,
    bitrate: format.bitrate,
    init: initView, media: mediaView, checks,
    appendReady: checks.mimeTypeWithCodecs && checks.initValid &&
      checks.mediaValid && checks.mediaStartsAtZero
  }
}

// MSE probe: reuse a real jsdom window when --po --jsdom stood one
// up, otherwise load jsdom (JSDOM_PATH or bare) just to probe. The
// window stub is not a browser and is never probed as one.
async function probeMse(mimeTypes) {
  const probe = { environment: 'node', jsdomVersion: null, mediaSource: false,
    sourceBuffer: false, isTypeSupported: {}, canPlayType: {} }
  let win = typeof globalThis.window !== 'undefined' &&
    globalThis.window !== globalThis && globalThis.window.document?.createElement
    ? globalThis.window
    : null
  if (win) probe.environment = 'jsdom-window'
  else {
    try {
      const loaded = await loadPackage('JSDOM_PATH', 'jsdom')
      probe.jsdomVersion = loaded.version
      win = new loaded.mod.JSDOM('<!DOCTYPE html><body></body>').window
      probe.environment = 'jsdom'
    } catch (error) {
      probe.environment = 'node-no-jsdom'
      probe.error = String(error.message ?? error).slice(0, 200)
    }
  }
  for (const [role, mimeType] of Object.entries(mimeTypes)) {
    probe.isTypeSupported[role] = null
    probe.canPlayType[role] = null
  }
  if (!win) return probe
  probe.mediaSource = typeof win.MediaSource === 'function'
  probe.sourceBuffer = typeof win.SourceBuffer === 'function'
  for (const [role, mimeType] of Object.entries(mimeTypes)) {
    if (probe.mediaSource) {
      try { probe.isTypeSupported[role] = !!win.MediaSource.isTypeSupported(mimeType) }
      catch { probe.isTypeSupported[role] = null }
    }
    try {
      probe.canPlayType[role] =
        win.document.createElement(role).canPlayType(mimeType) || ''
    } catch { probe.canPlayType[role] = null }
  }
  return probe
}

function playbackVerdict({ audioFormat, videoFormat, captured, mse }) {
  const tracks = {
    audio: trackVerdict('audio', audioFormat, captured['audio:init'], captured['audio:media']),
    video: trackVerdict('video', videoFormat, captured['video:init'], captured['video:media'])
  }
  const appendReady = tracks.audio.appendReady && tracks.video.appendReady
  const blockers = []
  if (!appendReady) blockers.push('segments-not-append-ready')
  if (!mse.mediaSource) blockers.push(`no-mediasource-in-${mse.environment}`)
  blockers.push('shaka-not-run', 'appendbuffer-not-run', 'decode-not-proven')
  return {
    status: appendReady
      ? 'segments-append-ready-playback-unproven'
      : 'segments-not-append-ready',
    appendReady,
    // Never true here: no MSE append, no Shaka, no decode in Node/jsdom.
    playbackProven: false,
    shakaRun: false,
    decodeProven: false,
    mse,
    tracks,
    blockers
  }
}

if (flags.has('--sabr')) {
  await step('sabr-segment', async () => {
    const info = sabrSource?.info
    const detail = {
      poTokenUsed: !!mintedToken,
      attempts: [],
      initBytes: null,
      mediaBytes: null,
      streamProtectionStatus: null
    }
    // First complete init/media per selected track, bytes in-process
    // only, for the playback verdict; mse is probed once formats are
    // known. A failure still reports whatever was captured.
    const captured = {}
    let mse = null
    const finish = () => {
      detail.playback = playbackVerdict({
        audioFormat: detail.audioFormat, videoFormat: detail.videoFormat,
        captured, mse: mse ?? { environment: 'not-probed', mediaSource: false }
      })
      return detail
    }
    const fail = message => {
      const error = new Error(message)
      error.detail = detail.audioFormat ? finish() : detail
      throw error
    }
    if (!info?.serverAbrStreamingUrl) {
      fail('no serverAbrStreamingUrl in the with-player answer; nothing to fetch from')
    }
    const formats = (info.adaptiveFormats ?? []).filter(f => !f.hasText)
    const byBitrate = (a, b) => (a.bitrate ?? Infinity) - (b.bitrate ?? Infinity)
    const audio = formats.filter(f => f.mimeType?.startsWith('audio/')).sort(byBitrate)[0]
    const videos = formats.filter(f => f.mimeType?.startsWith('video/'))
    const video = (videos.filter(f => f.mimeType.includes('avc1')).length
      ? videos.filter(f => f.mimeType.includes('avc1'))
      : videos).sort(byBitrate)[0]
    if (!audio || !video) fail(`no audio/video adaptive format pair (audio ${!!audio}, video ${!!video})`)
    const pick = f => ({
      itag: f.itag,
      lastModified: Number(f.lastModifiedMs) || 0,
      xtags: f.xtags ?? null,
      mimeType: f.mimeType?.split(';')[0] ?? null,
      // Codec string for the MSE SourceBuffer mimeType Shaka opens.
      codecs: f.mimeType?.match(/codecs="([^"]+)"/)?.[1] ?? null,
      bitrate: f.bitrate ?? null,
      width: f.width ?? null,
      height: f.height ?? null,
      isDrc: !!f.isDrc,
      isVoiceBoost: !!f.isVoiceBoost
    })
    detail.audioFormat = pick(audio)
    detail.videoFormat = pick(video)
    mse = await probeMse({
      audio: detail.audioFormat.codecs
        ? `${detail.audioFormat.mimeType}; codecs="${detail.audioFormat.codecs}"`
        : detail.audioFormat.mimeType,
      video: detail.videoFormat.codecs
        ? `${detail.videoFormat.mimeType}; codecs="${detail.videoFormat.codecs}"`
        : detail.videoFormat.mimeType
    })

    const startUrl = new URL(info.serverAbrStreamingUrl)
    if (info.cpn) startUrl.searchParams.set('cpn', info.cpn)
    const session = {
      url: startUrl.toString(), requestNumber: 0, playbackCookie: null,
      contexts: new Map(), activeContextTypes: new Set()
    }
    const poTokenBytes = mintedToken
      ? Uint8Array.from(Buffer.from(mintedToken.replace(/-/g, '+').replace(/_/g, '/'), 'base64'))
      : new Uint8Array()
    const ustreamerConfig = info.ustreamerConfig
      ? Uint8Array.from(Buffer.from(info.ustreamerConfig, 'base64'))
      : new Uint8Array()
    detail.ustreamerConfigBytes = ustreamerConfig.length

    let phase = 'init'
    let backoffWaitMs = 0
    for (let attempt = 0; attempt < 8; attempt++) {
      if (backoffWaitMs > 0) {
        if (backoffWaitMs > 30000) {
          fail(`SABR backoff ${backoffWaitMs} ms exceeds the harness 30 s wait cap ` +
            `before any ${phase} segment completed`)
        }
        await new Promise(resolve => setTimeout(resolve, backoffWaitMs))
        backoffWaitMs = 0
      }
      const url = new URL(session.url)
      url.searchParams.set('rn', String(session.requestNumber++))
      const body = encodeSabrRequest({
        audio: detail.audioFormat, video: detail.videoFormat,
        isInit: phase === 'init', client: sabrSource.client,
        poTokenBytes, session, ustreamerConfig
      })
      let response
      try {
        response = await fetch(url, {
          method: 'POST',
          headers: {
            'content-type': 'application/x-protobuf',
            'accept-encoding': 'identity',
            accept: 'application/vnd.yt-ump'
          },
          body,
          signal: AbortSignal.timeout(30000)
        })
      } catch (error) {
        fail(`SABR ${phase} request failed: ${error.message}`)
      }
      const bytes = new Uint8Array(await response.arrayBuffer())
      const record = {
        phase, httpStatus: response.status, responseBytes: bytes.length,
        requestBytes: body.length
      }
      detail.attempts.push(record)
      if (!response.ok) fail(`SABR ${phase} request answered HTTP ${response.status}`)
      if (bytes.length > SABR_MAX_RESPONSE_BYTES) fail('SABR response over the 128 MiB budget')
      let parsed
      try {
        parsed = parseSabrResponse(bytes)
      } catch (error) {
        fail(`SABR ${phase} response did not parse: ${error.message}`)
      }
      record.partTypes = parsed.partTypes
      record.segments = parsed.segments.map(segmentView)
      record.backoffTimeMs = parsed.backoffTimeMs
      record.redirect = !!parsed.redirectUrl
      record.contextUpdates = parsed.contextUpdates.length
      record.streamProtectionStatus = parsed.streamProtectionStatus
      if (parsed.streamProtectionStatus != null) {
        detail.streamProtectionStatus = parsed.streamProtectionStatus
      }
      // Apply the session state this answer carries, as the app does.
      if (parsed.redirectUrl) session.url = parsed.redirectUrl
      if (parsed.playbackCookie) session.playbackCookie = parsed.playbackCookie
      for (const update of parsed.contextUpdates) {
        if (!update.value.length) continue
        if (!(update.keepExisting && session.contexts.has(update.type))) {
          session.contexts.set(update.type, update.value)
        }
        if (update.sendByDefault) session.activeContextTypes.add(update.type)
      }
      if (parsed.sabrError) {
        fail(`SABR_ERROR type ${parsed.sabrError.type} code ${parsed.sabrError.code}`)
      }
      if (parsed.reloadPlayer) fail('SABR answered RELOAD_PLAYER_RESPONSE')
      const complete = parsed.segments.filter(s => s.complete && s.bytes > 0)
      const init = complete.find(s => s.isInitialization && s.itag === video.itag)
      const media = complete.find(s => !s.isInitialization && s.itag === video.itag)
      if (init && detail.initBytes == null) {
        detail.initBytes = init.bytes
        detail.initSegment = segmentView(init)
      }
      if (media && detail.mediaBytes == null) {
        detail.mediaBytes = media.bytes
        detail.mediaSegment = segmentView(media)
      }
      for (const [role, format] of [['audio', audio], ['video', video]]) {
        for (const segment of complete) {
          if (segment.itag !== format.itag) continue
          const key = `${role}:${segment.isInitialization ? 'init' : 'media'}`
          captured[key] ??= segment
        }
      }
      if (detail.initBytes != null && detail.mediaBytes != null) return finish()
      if (parsed.streamProtectionStatus === 3 && !complete.length) {
        fail('STREAM_PROTECTION_STATUS 3 (attestation required): the PO token ' +
          (mintedToken ? 'minted for this run' : '(none was sent)') + ' was not accepted')
      }
      if (phase === 'init' && detail.initBytes != null) phase = 'media'
      backoffWaitMs = parsed.backoffTimeMs ?? 0
    }
    fail(`SABR gave no complete ${detail.initBytes == null ? 'init' : 'media'} segment ` +
      `for itag ${video.itag} in ${detail.attempts.length} attempts`)
  })
  if (!flags.has('--shaka') && !flags.has('--browser')) mintedToken = null
}


// Manifest + host UMP hook shared by the --shaka (jsdom) and
// --browser (real Chromium) steps: same manifest shape Rust builds
// and same session handling, so the two runs differ only in the
// environment that appends/decodes.
function sabrManifestAndHook(info, detail, scheme) {
  // Manifest as Rust builds it from the bridge format view
  // (sabr_manifest_format): no segmentDurationSec on VOD answers,
  // so the bridge parser must derive references from the init/index
  // document it asks the scheme plugin for.
  const adaptive = (info.adaptiveFormats ?? [])
    .filter(f => !f.hasText && f.itag !== 387 && f.mimeType && f.initRange && f.indexRange)
  const manifestFormat = f => Object.fromEntries(Object.entries({
    itag: f.itag,
    lastModified: f.lastModifiedMs != null ? String(f.lastModifiedMs) : undefined,
    mimeType: f.mimeType,
    xtags: f.xtags ?? undefined,
    bitrate: f.bitrate,
    initRange: f.initRange,
    indexRange: f.indexRange,
    width: f.width,
    height: f.height,
    frameRate: f.fps,
    quality: f.qualityLabel,
    language: f.language,
    audioSampleRate: f.audioSampleRate,
    audioChannels: f.audioChannels,
    isDrc: f.isDrc,
    isVoiceBoost: f.isVoiceBoost,
    label: f.label
  }).filter(([, v]) => v !== undefined))
  const durations = adaptive.map(f => f.approxDurationMs).filter(ms => ms > 0)
  const manifest = {
    scheme,
    duration: durations.length ? Math.min(...durations) / 1000 : 0,
    formats: adaptive.map(manifestFormat),
    // Captions omitted: these steps measure SABR media, and a caption
    // fetch would add a second network path to the result.
    captions: []
  }
  detail.manifestFormats = manifest.formats.length
  detail.manifestDuration = manifest.duration

  const startUrl = new URL(info.serverAbrStreamingUrl)
  if (info.cpn) startUrl.searchParams.set('cpn', info.cpn)
  const session = {
    url: startUrl.toString(), requestNumber: 0, playbackCookie: null,
    contexts: new Map(), activeContextTypes: new Set()
  }
  const poTokenBytes = mintedToken
    ? Uint8Array.from(Buffer.from(mintedToken.replace(/-/g, '+').replace(/_/g, '/'), 'base64'))
    : new Uint8Array()
  const ustreamerConfig = info.ustreamerConfig
    ? Uint8Array.from(Buffer.from(info.ustreamerConfig, 'base64'))
    : new Uint8Array()
  const byBitrate = (a, b) => (a.bitrate ?? Infinity) - (b.bitrate ?? Infinity)
  const pick = f => ({
    itag: f.itag,
    lastModified: Number(f.lastModifiedMs) || 0,
    xtags: f.xtags ?? null,
    width: f.width ?? null,
    height: f.height ?? null,
    isDrc: !!f.isDrc,
    isVoiceBoost: !!f.isVoiceBoost
  })
  const lowestAudio = adaptive.filter(f => f.mimeType.startsWith('audio/')).sort(byBitrate)[0]
  const lowestVideo = adaptive.filter(f => f.mimeType.startsWith('video/')).sort(byBitrate)[0]
  if (!lowestAudio || !lowestVideo) {
    throw new Error(`no audio/video adaptive format pair (audio ${!!lowestAudio}, video ${!!lowestVideo})`)
  }

  // Host UMP hook: one real POST per scheme-plugin request, session
  // state (redirect, playback cookie, contexts, backoff) applied
  // from each answer before the next, exactly as the --sabr step.
  // The raw UMP bytes go back to the bridge, which extracts the
  // wanted segment and emits the sabr:* session events.
  const sabrUmpRequest = async (request, { signal } = {}) => {
    // The cap bounds a runaway hook, but must not be what stops
    // a sustained measurement: 65 s of audio+video at short
    // segment durations, plus init/index and retries, passes 60
    // requests easily. 240 still bounds the run.
    if (detail.umpRequests.length >= 240) {
      throw new Error('harness UMP request cap (240) reached')
    }
    // Exact format, not just itag: one itag can carry several
    // variants (original/DRC/voice-boost) told apart only by
    // lastModified+xtags, and the bridge matches the returned
    // segment by full formatId. An itag-only pick asks the server
    // for a sibling variant and the wanted segment never arrives
    // (measured 2026-12-24: DRC 251 init retried 6x against the
    // original 251 the hook had requested).
    const wanted = adaptive.find(f =>
      f.itag === request.format?.itag &&
      String(f.lastModifiedMs ?? '0') === String(request.format?.lastModified ?? '0') &&
      (f.xtags ?? '') === (request.format?.xtags ?? '')) ??
      adaptive.find(f => f.itag === request.format?.itag)
    const audio = wanted?.mimeType.startsWith('audio/') ? pick(wanted) : pick(lowestAudio)
    const video = wanted?.mimeType.startsWith('video/') ? pick(wanted) : pick(lowestVideo)
    const record = {
      formatId: request.formatId ?? null,
      itag: request.format?.itag ?? null,
      isInit: !!request.isInit,
      sequenceNumber: request.sequenceNumber ?? null,
      startTimeMs: request.startTimeMs ?? null,
      attempts: 0,
      httpStatus: null,
      responseBytes: null,
      streamProtectionStatus: null
    }
    detail.umpRequests.push(record)
    // The host applies redirect/backoff handshake answers and
    // retries the POST (bridge contract); the final UMP bytes go
    // back to the bridge for segment extraction + sabr:* events.
    for (let attempt = 0; attempt < 4; attempt++) {
      record.attempts++
      const url = new URL(session.url)
      url.searchParams.set('rn', String(session.requestNumber++))
      const body = encodeSabrRequest({
        audio, video,
        isInit: !!request.isInit,
        client: sabrSource.client,
        poTokenBytes, session, ustreamerConfig,
        playerTimeMs: request.startTimeMs ?? 0
      })
      const response = await fetch(url, {
        method: 'POST',
        headers: {
          'content-type': 'application/x-protobuf',
          'accept-encoding': 'identity',
          accept: 'application/vnd.yt-ump'
        },
        body,
        signal: signal ?? AbortSignal.timeout(30000)
      })
      const bytes = new Uint8Array(await response.arrayBuffer())
      record.httpStatus = response.status
      record.responseBytes = bytes.length
      if (!response.ok) throw new Error(`SABR UMP request answered HTTP ${response.status}`)
      if (bytes.length > SABR_MAX_RESPONSE_BYTES) {
        throw new Error('SABR response over the 128 MiB budget')
      }
      const parsed = parseSabrResponse(bytes)
      record.streamProtectionStatus = parsed.streamProtectionStatus
      record.segments = parsed.segments.map(segmentView)
      record.redirect = !!parsed.redirectUrl
      record.backoffTimeMs = parsed.backoffTimeMs
      if (parsed.streamProtectionStatus != null) {
        detail.streamProtectionStatus = parsed.streamProtectionStatus
      }
      if (parsed.redirectUrl) session.url = parsed.redirectUrl
      if (parsed.playbackCookie) session.playbackCookie = parsed.playbackCookie
      for (const update of parsed.contextUpdates) {
        if (!update.value.length) continue
        if (!(update.keepExisting && session.contexts.has(update.type))) {
          session.contexts.set(update.type, update.value)
        }
        if (update.sendByDefault) session.activeContextTypes.add(update.type)
      }
      const complete = parsed.segments.some(seg => seg.complete && seg.bytes > 0)
      if (!complete && attempt < 3 &&
          (parsed.redirectUrl || parsed.backoffTimeMs > 0)) {
        if (parsed.backoffTimeMs > 0 && parsed.backoffTimeMs <= 30000) {
          await new Promise(resolve => setTimeout(resolve, parsed.backoffTimeMs))
        }
        continue
      }
      return { data: bytes.buffer.slice(bytes.byteOffset, bytes.byteOffset + bytes.byteLength) }
    }
    throw new Error('SABR UMP handshake did not settle in 4 attempts')
  }
  return { manifest, startUrl, sabrUmpRequest }
}

// --- Real Shaka + SABR load (--shaka) ---
//
// The furthest this VM goes toward end-to-end playback: the real
// shaka-player build the app pins, in a jsdom window, driven through
// bridge createPlayer + loadSabr with the manifest shape Rust builds
// (sabr_manifest_format in opentubex-web) and a host sabrUmpRequest
// hook that POSTs real VideoPlaybackAbrRequests (the --sabr wire code
// above, session state applied between answers). jsdom has no
// MediaSource, so Shaka cannot append or decode here: load outcome,
// sabr:* events, UMP requests Shaka actually made, and currentTime
// samples are the measurement, and playbackProven needs a resolved
// load plus currentTime advancing. A failed load is a result, not a
// harness failure, so the step returns its detail either way.
if (flags.has('--shaka')) {
  await step('shaka-sabr', async () => {
    const info = sabrSource?.info
    const detail = {
      poTokenUsed: !!mintedToken,
      environment: 'jsdom',
      shakaVersion: null,
      browserSupported: null,
      mediaSource: false,
      mseStub: false,
      appendedSegments: [],
      loadOk: false,
      loadError: null,
      umpRequests: [],
      events: [],
      sabrEvents: [],
      streamProtectionStatus: null,
      currentTimeStart: null,
      currentTimeEnd: null,
      currentTimeAdvanced: false,
      playbackProven: false,
      blockers: []
    }
    const fail = message => {
      const error = new Error(message)
      error.detail = detail
      throw error
    }
    if (!info?.serverAbrStreamingUrl) {
      fail('no serverAbrStreamingUrl in the with-player answer; nothing to load')
    }

    // A real jsdom window: reuse the --po --jsdom one when it exists,
    // replace the mint window stub, else stand one up. Shaka's UMD
    // build reads self/window/document at import time, so the globals
    // must be in place before createPlayer imports it.
    let win = typeof globalThis.window !== 'undefined' &&
      globalThis.window !== globalThis &&
      globalThis.window.document?.createElement
      ? globalThis.window
      : null
    if (!win) {
      const { JSDOM } = await loadPackage('JSDOM_PATH', 'jsdom').then(r => r.mod)
      win = new JSDOM(
        '<!DOCTYPE html><html><head><title></title></head><body></body></html>',
        { url: 'https://www.youtube.com/', pretendToBeVisual: true }).window
    }
    globalThis.window = win
    globalThis.self = win
    globalThis.document = win.document
    for (const key of Object.getOwnPropertyNames(win)) {
      if (key in globalThis) continue
      try { globalThis[key] = win[key] } catch { /* accessor refused */ }
    }
    detail.mediaSource = typeof win.MediaSource === 'function'
    if (!detail.mediaSource) detail.blockers.push('no-mediasource-in-jsdom')
    // Shaka reads navigator for device detection; Node's navigator
    // lacks the fields it probes, jsdom's has them.
    try {
      Object.defineProperty(globalThis, 'navigator',
        { value: win.navigator, configurable: true })
    } catch { /* keep Node navigator */ }
    // No MediaSource in jsdom: install a labeled stub so Shaka's
    // streaming engine, the bridge SABR parser/scheme and the real
    // UMP hook still run and appendBuffer receives real segment
    // bytes. The stub decodes nothing and currentTime cannot
    // advance, so playbackProven stays false; appendedSegments is
    // the measurement. Never installed when a real MediaSource
    // exists.
    const msInstances = []
    if (!detail.mediaSource) {
      detail.mseStub = true
      detail.blockers.push('mse-stub-no-decode')
      class HarnessSourceBuffer extends EventTarget {
        constructor(mimeType) {
          super()
          this.mimeType = mimeType
          this.mode = 'segments'
          this.updating = false
          this.buffered = { length: 0, start: () => 0, end: () => 0 }
          this.timestampOffset = 0
          this.appendWindowStart = 0
          this.appendWindowEnd = Infinity
        }
        appendBuffer(data) {
          detail.appendedSegments.push({
            mimeType: this.mimeType,
            bytes: data.byteLength ?? data.length ?? null
          })
          this.updating = true
          setTimeout(() => {
            this.updating = false
            this.dispatchEvent(new Event('updateend'))
          }, 0)
        }
        remove() {
          this.updating = true
          setTimeout(() => {
            this.updating = false
            this.dispatchEvent(new Event('updateend'))
          }, 0)
        }
        abort() {}
        changeType(mimeType) { this.mimeType = mimeType }
      }
      class HarnessMediaSource extends EventTarget {
        constructor() {
          super()
          msInstances.push(this)
          this.readyState = 'closed'
          this.duration = NaN
          this.sourceBuffers = []
          this.activeSourceBuffers = this.sourceBuffers
        }
        addSourceBuffer(mimeType) {
          const buffer = new HarnessSourceBuffer(mimeType)
          this.sourceBuffers.push(buffer)
          return buffer
        }
        removeSourceBuffer(buffer) {
          this.sourceBuffers = this.sourceBuffers.filter(b => b !== buffer)
          this.activeSourceBuffers = this.sourceBuffers
        }
        endOfStream() { this.readyState = 'ended' }
        static isTypeSupported(mimeType) {
          return /^(video|audio)\/(mp4|webm)/.test(mimeType)
        }
      }
      win.MediaSource = HarnessMediaSource
      globalThis.MediaSource = HarnessMediaSource
      win.SourceBuffer = HarnessSourceBuffer
      globalThis.SourceBuffer = HarnessSourceBuffer
      // jsdom URL.createObjectURL is unimplemented; Shaka only needs
      // an opaque blob: string to hand the video element.
      let objectUrls = 0
      win.URL.createObjectURL = () => `blob:harness-${++objectUrls}`
      win.URL.revokeObjectURL = () => {}
      globalThis.URL = win.URL
    }
    // The stub never fires sourceopen by itself (no media element
    // load behind it); open each instance Shaka creates.
    const sourceOpenPoller = setInterval(() => {
      for (const ms of msInstances) {
        if (ms.readyState === 'closed') {
          ms.readyState = 'open'
          ms.dispatchEvent(new Event('sourceopen'))
        }
      }
    }, 50)

    const shakaDir = process.env.SHAKA_PATH
    const shakaUrl = shakaDir
      ? pathToFileURL(join(shakaDir, 'dist', 'shaka-player.compiled.js')).href
      : import.meta.resolve('shaka-player')
    summary.library.shakaUrl = shakaDir ? 'SHAKA_PATH/dist/shaka-player.compiled.js' : 'bare:shaka-player'
    // Same module createPlayer imports (cached); read version/support
    // off it so the verdict names the build that ran.
    const shakaMod = await import(shakaUrl)
    const shaka = shakaMod.default ?? globalThis.shaka ?? win.shaka
    detail.shakaVersion = shaka?.Player?.version ?? null
    try { shaka?.polyfill?.installAll() } catch { /* createPlayer retries */ }
    detail.browserSupported = (() => {
      try { return !!shaka?.Player?.isBrowserSupported() } catch { return false }
    })()
    if (!detail.browserSupported) detail.blockers.push('shaka-browser-unsupported')

    const scheme = 'sabr-harness'
    let manifest, startUrl, sabrUmpRequest
    try {
      ;({ manifest, startUrl, sabrUmpRequest } =
        sabrManifestAndHook(info, detail, scheme))
    } catch (error) {
      fail(error.message)
    }

    const video = win.document.createElement('video')
    video.muted = true
    // jsdom track lists exist without addEventListener; Shaka listens
    // on any list present and dies on the stub. Hide those lists.
    for (const key of ['audioTracks', 'videoTracks', 'textTracks']) {
      const tracks = video[key]
      if (tracks && typeof tracks.addEventListener !== 'function') {
        try {
          Object.defineProperty(video, key,
            { value: undefined, configurable: true })
        } catch { /* Shaka will report it */ }
      }
    }
    win.document.body.appendChild(video)
    const onEvent = (type, detailEvent) => {
      if (detail.events.length < 200) {
        detail.events.push({
          type,
          ...(type.startsWith('sabr:')
            ? { streamProtectionStatus: detailEvent?.streamProtectionStatus ?? null }
            : {}),
          ...(type === 'error' || type === 'video:error'
            ? { error: detailEvent?.error ?? null }
            : {}),
          currentTime: detailEvent?.currentTime ?? null
        })
      }
      if (type.startsWith('sabr:')) detail.sabrEvents.push(type)
    }

    let player = null
    try {
      player = await createPlayer({
        shakaUrl,
        video,
        sabrUmpRequest,
        onEvent,
        config: {
          ...(sabrSource.client?.clientVersion
            ? { innertubeClientVersion: sabrSource.client.clientVersion }
            : {}),
          // Small goals: the stub reports nothing buffered, so Shaka
          // would otherwise fetch the whole presentation.
          streaming: { bufferingGoal: 10, rebufferingGoal: 2 }
        }
      })
      detail.createPlayerOk = true
    } catch (error) {
      detail.createPlayerOk = false
      detail.loadError = {
        code: error.code ?? null,
        message: String(error.message ?? error).slice(0, 500)
      }
      detail.blockers.push('create-player-failed')
      clearInterval(sourceOpenPoller)
      return detail
    }

    detail.currentTimeStart = video.currentTime
    try {
      await Promise.race([
        player.loadSabr(manifest, {
          sabrData: {
            scheme,
            url: startUrl.toString(),
            ...(mintedToken ? { poToken: mintedToken } : {}),
            ustreamerConfig: info.ustreamerConfig ?? undefined
          }
        }),
        new Promise((_resolve, reject) => setTimeout(
          () => reject(new Error('loadSabr did not settle in 90 s')), 90000))
      ])
      detail.loadOk = true
    } catch (error) {
      detail.loadError = {
        code: error.code ?? null,
        message: String(error.message ?? error).slice(0, 500)
      }
      detail.blockers.push('load-failed')
    }
    detail.stateAfterLoad = (() => {
      try {
        const state = player.getState()
        const variants = player.getVariantTracks()
        return {
          duration: state.duration ?? null,
          currentTime: state.currentTime ?? null,
          buffered: state.buffered ?? null,
          seekRange: state.seekRange ?? null,
          manifestType: state.manifestType ?? null,
          variantCount: variants.length,
          activeVariant: variants.find(v => v.active) ?? null
        }
      } catch { return null }
    })()

    // Play + sample: currentTime advancing is the only playback proof
    // that counts; jsdom play() is unimplemented and says so.
    try {
      await player.play()
      detail.playOk = true
    } catch (error) {
      detail.playOk = false
      detail.playError = String(error.message ?? error).slice(0, 300)
    }
    const samples = []
    for (let i = 0; i < 30; i++) {
      samples.push(video.currentTime)
      // Enough appended segments prove the engine ran; do not drain
      // the whole presentation through the stub.
      if (detail.loadOk && detail.appendedSegments.length >= 6 &&
          samples.length >= 4) break
      await new Promise(resolve => setTimeout(resolve, 500))
    }
    detail.currentTimeSamples = samples
    detail.currentTimeEnd = video.currentTime
    detail.currentTimeAdvanced =
      detail.currentTimeEnd - detail.currentTimeStart > 0.5
    if (!detail.currentTimeAdvanced) detail.blockers.push('currenttime-not-advanced')
    detail.playbackProven = detail.loadOk && detail.currentTimeAdvanced
    try { await player.destroy() } catch { /* measurement already taken */ }
    clearInterval(sourceOpenPoller)
    return detail
  })
  if (!flags.has('--browser')) mintedToken = null
}


// --- Real Chromium + SABR playback (--browser) ---
//
// The decode step jsdom cannot do: bridge createPlayer + loadSabr
// in headless Chromium with a real MediaSource, so Shaka appends
// real SABR segments and the browser decodes them. This process
// serves the page on 127.0.0.1 and plays the Tauri host: the page's
// sabrUmpRequest hook POSTs each segment request back to /ump,
// where the shared host hook makes the real UMP POST. The SABR URL
// and any PO token stay in this process (the page's sabrData.url is
// a placeholder the hook ignores). Chromium is driven over CDP
// (Node's WebSocket, no new dependency): CHROME_PATH, else the
// newest Playwright-cache Chromium. playbackProven needs a resolved
// load, currentTime advancing past 0.5 s, and decoded frames
// reported by getVideoPlaybackQuality, all sampled in the page.
// That is decode evidence in headless Chromium on this VM, not a
// packaged shell, a phone, or a fully attested session.
if (flags.has('--browser')) {
  await step('browser-sabr', async () => {
    const detail = {
      poTokenUsed: !!mintedToken,
      environment: 'headless-chromium',
      chromeVersion: null,
      chromeSource: null,
      shakaVersion: null,
      shakaSource: null,
      browserSupported: null,
      mediaSource: false,
      mseStub: false,
      loadOk: false,
      loadError: null,
      umpRequests: [],
      events: [],
      sabrEvents: [],
      streamProtectionStatus: null,
      currentTimeStart: null,
      currentTimeEnd: null,
      currentTimeSamples: [],
      currentTimeAdvanced: false,
      playedSeconds: null,
      wallSeconds: null,
      seeksDetected: null,
      manifestDuration: null,
      decodedFrames: null,
      droppedFrames: null,
      videoWidth: null,
      videoHeight: null,
      readyState: null,
      buffered: null,
      playbackProven: false,
      sustained60sProven: false,
      sustainedTargetSeconds: null,
      blockers: []
    }
    const fail = message => {
      const error = new Error(message)
      error.detail = detail
      throw error
    }
    const info = sabrSource?.info
    if (!info?.serverAbrStreamingUrl) {
      fail('no serverAbrStreamingUrl in the with-player answer; nothing to load')
    }
    const { createServer } = await import('node:http')
    const { spawn } = await import('node:child_process')
    const { mkdtemp, readdir, readFile: readLocal, rm, stat } =
      await import('node:fs/promises')
    const { homedir, tmpdir } = await import('node:os')
    const { dirname } = await import('node:path')
    const { fileURLToPath } = await import('node:url')
    const bridgeDir = dirname(fileURLToPath(import.meta.url))

    const scheme = 'sabr-harness'
    let manifest, sabrUmpRequest
    try {
      ;({ manifest, sabrUmpRequest } = sabrManifestAndHook(info, detail, scheme))
    } catch (error) {
      fail(error.message)
    }

    // Shaka build: the pinned package when the host points at it,
    // else the build the web dist ships (what the app would load).
    const shakaCandidates = [
      ...(process.env.SHAKA_PATH
        ? [[join(process.env.SHAKA_PATH, 'dist', 'shaka-player.compiled.js'),
            'SHAKA_PATH/dist/shaka-player.compiled.js']]
        : []),
      [join(bridgeDir, '..', 'crates', 'opentubex-web', 'dist', 'shaka-player.js'),
        'rust/crates/opentubex-web/dist/shaka-player.js']
    ]
    let shakaBytes = null
    for (const [path, source] of shakaCandidates) {
      try {
        shakaBytes = await readLocal(path)
        detail.shakaSource = source
        break
      } catch { /* next candidate */ }
    }
    if (!shakaBytes) {
      detail.blockers.push('shaka-build-not-found')
      fail('no Shaka build found (set SHAKA_PATH or build the web dist)')
    }
    const bridgeBytes = await readLocal(join(bridgeDir, 'player-bridge.js'))

    // Chromium binary: CHROME_PATH wins, else the Playwright cache.
    let chromePath = process.env.CHROME_PATH ?? null
    detail.chromeSource = chromePath ? 'CHROME_PATH' : null
    if (!chromePath) {
      const cache = join(homedir(), '.cache', 'ms-playwright')
      const names = await readdir(cache).catch(() => [])
      const builds = names
        .filter(name => /^chromium(_headless_shell)?-\d+$/.test(name))
        .sort((a, b) => Number(b.split('-').at(-1)) - Number(a.split('-').at(-1)))
      for (const name of builds) {
        for (const rel of [
          join(name, 'chrome-linux64', 'chrome'),
          join(name, 'chrome-headless-shell-linux64', 'chrome-headless-shell')
        ]) {
          try {
            await stat(join(cache, rel))
            chromePath = join(cache, rel)
            detail.chromeSource = `playwright-cache/${rel}`
            break
          } catch { /* next layout */ }
        }
        if (chromePath) break
      }
    }
    if (!chromePath) {
      detail.blockers.push('chrome-not-found')
      fail('no Chromium binary found (set CHROME_PATH)')
    }

    const pageHtml = `<!doctype html>
<html><head><meta charset="utf-8"><link rel="icon" href="data:,"><title>SABR browser harness</title></head>
<body>
<video id="v" muted playsinline width="854" height="480"></video>
<script type="module">
import { createPlayer } from '/player-bridge.js'
const result = {
  userAgent: navigator.userAgent,
  mediaSource: typeof MediaSource === 'function',
  codecSupport: {},
  events: [],
  sabrEvents: [],
  loadOk: false,
  loadError: null,
  playOk: false,
  playError: null,
  streamProtectionStatus: null,
  currentTimeSamples: []
}
window.__sabrProgress = result
const finish = async () => {
  window.__sabrResult = result
  try {
    await fetch('/result', {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify(result)
    })
  } catch { /* CDP polling is the fallback */ }
}
try {
  const config = await (await fetch('/config.json')).json()
  for (const format of config.manifest.formats) {
    if (format.mimeType && result.codecSupport[format.mimeType] == null) {
      result.codecSupport[format.mimeType] =
        result.mediaSource && MediaSource.isTypeSupported(format.mimeType)
    }
  }
  const video = document.getElementById('v')
  const onEvent = (type, detailEvent) => {
    if (result.events.length < 200) {
      result.events.push({
        type,
        currentTime: detailEvent?.currentTime ?? null,
        streamProtectionStatus: detailEvent?.streamProtectionStatus ?? null,
        error: detailEvent?.error ?? null
      })
    }
    if (type.startsWith('sabr:')) result.sabrEvents.push(type)
    // Last protection status the session reported, so the host
    // verdict is not blind to it (it stayed null before).
    if (detailEvent?.streamProtectionStatus != null) {
      result.streamProtectionStatus = detailEvent.streamProtectionStatus
    }
  }
  const sabrUmpRequest = async request => {
    const response = await fetch('/ump', {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({
        formatId: request.formatId ?? null,
        format: request.format ?? null,
        isInit: !!request.isInit,
        sequenceNumber: request.sequenceNumber ?? null,
        startTimeMs: request.startTimeMs ?? null
      })
    })
    if (!response.ok) {
      const text = await response.text().catch(() => '')
      throw new Error('host UMP hook answered HTTP ' + response.status +
        (text ? ': ' + text.slice(0, 300) : ''))
    }
    return { data: await response.arrayBuffer() }
  }
  const player = await createPlayer({
    shakaUrl: '/shaka.js',
    video,
    sabrUmpRequest,
    onEvent,
    config: {
      ...(config.innertubeClientVersion
        ? { innertubeClientVersion: config.innertubeClientVersion }
        : {}),
      // Decode proof, not a quality contest: cap the variant so a
      // software decoder on a small VM is not the bottleneck, and
      // keep buffering goals small like the jsdom step.
      restrictions: { maxHeight: 480 },
      streaming: { bufferingGoal: 10, rebufferingGoal: 2 }
    }
  })
  result.createPlayerOk = true
  result.shakaVersion = window.shaka?.Player?.version ?? null
  result.browserSupported = (() => {
    try { return !!window.shaka?.Player?.isBrowserSupported() } catch { return false }
  })()
  result.currentTimeStart = video.currentTime
  try {
    await Promise.race([
      player.loadSabr(config.manifest, {
        sabrData: { scheme: config.scheme, url: 'https://example.invalid/sabr-host-hook' }
      }),
      new Promise((_resolve, reject) => setTimeout(
        () => reject(new Error('loadSabr did not settle in 90 s')), 90000))
    ])
    result.loadOk = true
  } catch (error) {
    result.loadError = {
      code: error.code ?? null,
      message: String(error.message ?? error).slice(0, 500)
    }
  }
  try {
    const state = player.getState()
    const variants = player.getVariantTracks()
    result.stateAfterLoad = {
      duration: state.duration ?? null,
      currentTime: state.currentTime ?? null,
      buffered: state.buffered ?? null,
      seekRange: state.seekRange ?? null,
      manifestType: state.manifestType ?? null,
      variantCount: variants.length,
      activeVariant: variants.find(v => v.active) ?? null
    }
  } catch { result.stateAfterLoad = null }
  try {
    // play() can stay pending forever when load failed and no data
    // ever arrives; race it so the report still lands.
    await Promise.race([
      player.play(),
      new Promise((_resolve, reject) => setTimeout(
        () => reject(new Error('play() did not settle in 10 s')), 10000))
    ])
    result.playOk = true
  } catch (error) {
    result.playError = String(error.message ?? error).slice(0, 300)
  }
  // Sample until playback is sustained, not just started: past
  // 65 s when the video is that long (the unattested-session
  // withholding window the app notes), else to near the end. The
  // target comes from the manifest duration, never
  // video.duration: under MSE that value is the buffered end and
  // grows as segments append, so a target derived from it is met
  // after the first segments and sampling stops at a few seconds
  // (the 2.398 s run). The target is seconds advanced from the
  // start position, not an absolute currentTime. A stall is
  // reported as sampled, not retried around.
  const manifestDuration = config.manifest.duration || 0
  result.manifestDuration = manifestDuration || null
  result.sustainedTargetSeconds = manifestDuration > 0
    ? Math.min(65, Math.max(0,
        manifestDuration - 1.5 - result.currentTimeStart))
    : 65
  // Same accounting the host verdict re-derives from these raw
  // samples: a seek must neither stop sampling early nor count
  // toward the 60 s, so the stop condition reads played time,
  // not currentTime minus start.
  const playedFromSamples = ${playedFromSamples.toString()}
  const deadline = Date.now() + 180000
  while (Date.now() < deadline) {
    result.currentTimeSamples.push({
      currentTime: video.currentTime,
      wallMs: Date.now(),
      playbackRate: video.playbackRate,
      paused: video.paused
    })
    const quality = video.getVideoPlaybackQuality?.()
    result.decodedFrames = quality?.totalVideoFrames ?? null
    result.droppedFrames = quality?.droppedVideoFrames ?? null
    const played = playedFromSamples(result.currentTimeSamples)
    result.playedSeconds = played.playedSeconds
    result.wallSeconds = played.wallSeconds
    result.seeksDetected = played.seeksDetected
    if (video.ended ||
        (played.playedSeconds > 2 && (result.decodedFrames ?? 0) > 0 &&
          played.playedSeconds >= result.sustainedTargetSeconds &&
          played.wallSeconds >= result.sustainedTargetSeconds)) break
    if (!result.loadOk && result.currentTimeSamples.length >= 4) break
    await new Promise(resolve => setTimeout(resolve, 500))
  }
  result.sustained60sProven = !!result.loadOk &&
    (result.playedSeconds ?? 0) >= 60 &&
    (result.wallSeconds ?? 0) >= 60 && (result.decodedFrames ?? 0) > 0
  result.ended = video.ended
  result.duration = video.duration
  result.currentTimeEnd = video.currentTime
  result.videoWidth = video.videoWidth
  result.videoHeight = video.videoHeight
  result.readyState = video.readyState
  result.paused = video.paused
  result.buffered = Array.from({ length: video.buffered.length }, (_v, i) => ({
    start: video.buffered.start(i),
    end: video.buffered.end(i)
  }))
  try {
    await Promise.race([
      player.destroy(),
      new Promise(resolve => setTimeout(resolve, 10000))
    ])
  } catch { /* measurement taken */ }
} catch (error) {
  result.fatalError = {
    code: error.code ?? null,
    message: String(error.message ?? error).slice(0, 500)
  }
}
await finish()
</script>
</body></html>`

    let resolveResult
    const resultPromise = new Promise(resolve => { resolveResult = resolve })
    const server = createServer(async (req, res) => {
      try {
        if (req.url === '/' && req.method === 'GET') {
          res.writeHead(200, { 'content-type': 'text/html; charset=utf-8' })
          res.end(pageHtml)
        } else if (req.url === '/player-bridge.js') {
          res.writeHead(200, { 'content-type': 'text/javascript' })
          res.end(bridgeBytes)
        } else if (req.url === '/shaka.js') {
          res.writeHead(200, { 'content-type': 'text/javascript' })
          res.end(shakaBytes)
        } else if (req.url === '/config.json') {
          res.writeHead(200, { 'content-type': 'application/json' })
          res.end(JSON.stringify({
            manifest,
            scheme,
            innertubeClientVersion: sabrSource.client?.clientVersion ?? null
          }))
        } else if (req.url === '/ump' && req.method === 'POST') {
          const chunks = []
          for await (const chunk of req) chunks.push(chunk)
          const request = JSON.parse(Buffer.concat(chunks).toString('utf8'))
          const { data } = await sabrUmpRequest(request, {})
          res.writeHead(200, { 'content-type': 'application/octet-stream' })
          res.end(Buffer.from(data))
        } else if (req.url === '/result' && req.method === 'POST') {
          const chunks = []
          for await (const chunk of req) chunks.push(chunk)
          resolveResult(JSON.parse(Buffer.concat(chunks).toString('utf8')))
          res.writeHead(200, { 'content-type': 'application/json' })
          res.end('{}')
        } else {
          res.writeHead(404)
          res.end()
        }
      } catch (error) {
        res.writeHead(502, { 'content-type': 'text/plain' })
        res.end(String(error.message ?? error).slice(0, 500))
      }
    })
    await new Promise(resolve => server.listen(0, '127.0.0.1', resolve))
    const pageUrl = `http://127.0.0.1:${server.address().port}/`

    const profileDir = await mkdtemp(join(
      await stat(join(homedir(), '.cache')).then(() => join(homedir(), '.cache'), () => tmpdir()),
      'opentubex-sabr-chrome-'))
    const chrome = spawn(chromePath, [
      '--headless=new',
      '--no-sandbox',
      '--disable-dev-shm-usage',
      '--no-first-run',
      '--mute-audio',
      '--autoplay-policy=no-user-gesture-required',
      '--window-size=854,600',
      '--remote-debugging-port=0',
      `--user-data-dir=${profileDir}`,
      'about:blank'
    ], { stdio: ['ignore', 'pipe', 'pipe'] })
    let chromeStderr = ''
    const devToolsUrl = new Promise((resolve, reject) => {
      const timer = setTimeout(
        () => reject(new Error('Chromium DevTools endpoint did not appear in 30 s')), 30000)
      chrome.stderr.on('data', chunk => {
        chromeStderr = (chromeStderr + chunk).slice(-4000)
        const match = chromeStderr.match(/DevTools listening on (ws:\/\/\S+)/)
        if (match) {
          clearTimeout(timer)
          resolve(match[1])
        }
      })
      chrome.on('exit', code => {
        clearTimeout(timer)
        reject(new Error(`Chromium exited (${code}) before DevTools was ready`))
      })
    })

    // Minimal CDP client over Node's WebSocket: attach to the page
    // target, navigate, and collect console/exception evidence while
    // the page posts its result back to /result.
    const consoleLog = []
    let ws = null
    try {
      ws = new WebSocket(await devToolsUrl)
      await new Promise((resolve, reject) => {
        ws.addEventListener('open', resolve, { once: true })
        ws.addEventListener('error', reject, { once: true })
      })
      let nextId = 1
      const pending = new Map()
      ws.addEventListener('message', event => {
        const message = JSON.parse(event.data)
        if (message.id != null && pending.has(message.id)) {
          const { resolve, reject } = pending.get(message.id)
          pending.delete(message.id)
          if (message.error) reject(new Error(JSON.stringify(message.error).slice(0, 300)))
          else resolve(message.result)
        } else if (message.method === 'Runtime.consoleAPICalled' ||
            message.method === 'Runtime.exceptionThrown' ||
            message.method === 'Log.entryAdded') {
          if (consoleLog.length < 50) {
            consoleLog.push(JSON.stringify(
              message.params?.exceptionDetails?.exception?.description ??
              message.params?.entry?.text ??
              message.params?.args?.map(arg => arg.value ?? arg.description) ??
              message.method).slice(0, 300))
          }
        }
      })
      const cdp = (method, params = {}, sessionId = undefined) => new Promise((resolve, reject) => {
        const id = nextId++
        pending.set(id, { resolve, reject })
        ws.send(JSON.stringify({ id, method, params, ...(sessionId ? { sessionId } : {}) }))
      })
      const version = await cdp('Browser.getVersion')
      detail.chromeVersion = version.product ?? null
      detail.chromeUserAgent = version.userAgent ?? null
      const { targetInfos } = await cdp('Target.getTargets')
      const pageTarget = targetInfos.find(target => target.type === 'page')
      if (!pageTarget) throw new Error('Chromium exposed no page target')
      const { sessionId } = await cdp('Target.attachToTarget',
        { targetId: pageTarget.targetId, flatten: true })
      await cdp('Page.enable', {}, sessionId)
      await cdp('Runtime.enable', {}, sessionId)
      await cdp('Log.enable', {}, sessionId).catch(() => {})
      await cdp('Page.navigate', { url: pageUrl }, sessionId)

      // Page budget: load race 90 s + play race 10 s + sampling
      // 180 s = 280 s; the host wait must cover all of it or a
      // legitimate sustained run reads as a page timeout.
      let page = await Promise.race([
        resultPromise,
        new Promise(resolve => setTimeout(() => resolve(null), 300000))
      ])
      if (!page) {
        // The page hung somewhere its own races did not cover; pull
        // its progress object over CDP so the failure still names
        // the load error and events instead of only the timeout.
        detail.blockers.push('browser-page-timeout')
        try {
          const evaluated = await cdp('Runtime.evaluate', {
            expression: 'JSON.stringify(window.__sabrProgress ?? null)',
            returnByValue: true
          }, sessionId)
          page = JSON.parse(evaluated.result?.value ?? 'null')
        } catch { page = null }
        if (!page) throw new Error('browser page did not report a result in 300 s')
        page.timedOut = true
      }
      Object.assign(detail, {
        userAgent: page.userAgent ?? null,
        mediaSource: !!page.mediaSource,
        codecSupport: page.codecSupport ?? {},
        shakaVersion: page.shakaVersion ?? null,
        browserSupported: page.browserSupported ?? null,
        createPlayerOk: page.createPlayerOk ?? false,
        timedOut: !!page.timedOut,
        loadOk: !!page.loadOk,
        loadError: page.loadError ?? page.fatalError ?? null,
        playOk: !!page.playOk,
        playError: page.playError ?? null,
        stateAfterLoad: page.stateAfterLoad ?? null,
        events: page.events ?? [],
        sabrEvents: page.sabrEvents ?? [],
        currentTimeStart: page.currentTimeStart ?? null,
        currentTimeEnd: page.currentTimeEnd ?? null,
        currentTimeSamples: page.currentTimeSamples ?? [],
        decodedFrames: page.decodedFrames ?? null,
        droppedFrames: page.droppedFrames ?? null,
        videoWidth: page.videoWidth ?? null,
        videoHeight: page.videoHeight ?? null,
        readyState: page.readyState ?? null,
        paused: page.paused ?? null,
        ended: page.ended ?? null,
        duration: page.duration ?? null,
        buffered: page.buffered ?? null,
        manifestDuration: page.manifestDuration ?? null,
        sustainedTargetSeconds: page.sustainedTargetSeconds ?? null,
        streamProtectionStatus: page.streamProtectionStatus ?? null
      })
    } catch (error) {
      detail.blockers.push('browser-run-failed')
      detail.loadError ??= { code: null, message: String(error.message ?? error).slice(0, 500) }
      detail.chromeStderrTail = chromeStderr.slice(-1000) || null
    } finally {
      detail.consoleLog = consoleLog
      try { ws?.close() } catch { /* already closed */ }
      chrome.kill('SIGTERM')
      await Promise.race([
        new Promise(resolve => chrome.on('exit', resolve)),
        new Promise(resolve => setTimeout(resolve, 5000))
      ]).catch(() => {})
      if (chrome.exitCode == null) chrome.kill('SIGKILL')
      server.close()
      await rm(profileDir, { recursive: true, force: true }).catch(() => {})
    }

    if (!detail.mediaSource) detail.blockers.push('no-mediasource-in-browser')
    if (!detail.loadOk) detail.blockers.push('load-failed')
    // Derived host-side from the raw timestamped samples, not
    // the page's own claim and not end minus start: a seek past
    // 60 s, or a paused seek, advances currentTime without any
    // of it being watched.
    const played = playedFromSamples(
      Array.isArray(detail.currentTimeSamples)
        ? detail.currentTimeSamples : [])
    detail.playedSeconds = played.playedSeconds
    detail.wallSeconds = played.wallSeconds
    detail.seeksDetected = played.seeksDetected
    detail.currentTimeAdvanced = detail.playedSeconds > 0.5
    if (!detail.currentTimeAdvanced) detail.blockers.push('currenttime-not-advanced')
    if (!(detail.decodedFrames > 0)) detail.blockers.push('no-decoded-frames')
    detail.playbackProven = detail.loadOk && detail.currentTimeAdvanced &&
      detail.decodedFrames > 0 && !detail.mseStub
    // A 60 s session needs 60 s actually played with decoded
    // frames in the real browser. A video shorter than that can
    // never prove it, however clean the decode.
    detail.sustained60sProven = !!detail.playbackProven &&
      detail.playedSeconds >= 60 && detail.wallSeconds >= 60
    if (detail.manifestDuration > 0 && detail.manifestDuration < 61.5) {
      detail.blockers.push('video-too-short-for-60s')
    } else if (detail.playbackProven && !detail.sustained60sProven) {
      detail.blockers.push('sustained-60s-not-reached')
    }
    return detail
  })
  mintedToken = null
}

emit()
