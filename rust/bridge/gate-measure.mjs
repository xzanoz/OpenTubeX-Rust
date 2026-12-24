// Load comparison for the phone browser gate: new dist vs old build.
//
//   node rust/bridge/gate-measure.mjs \
//     --new http://127.0.0.1:8765/rust/crates/opentubex-web/dist/ \
//     --old https://yt.nazuaf.com/ [--runs 5] [--out gate-load.json] \
//     [--head <git-sha>] [--evidence phone-events.json]
//
// --evidence names a JSON file of timestamped phone-session
// events ([{type, at, currentTime, paused, ...}] or {events:[...]},
// at in milliseconds, currentTime in seconds)
// recorded by whoever ran the phone gate. The automatable part
// of the manual player items is detected from it (tap then
// playing with advancing time; seek both ways then resuming;
// hidden then visible with a sane state; fullscreen/rotate and
// quality/caption changes) and reported under
// interactionEvidence. Detection is supporting evidence only:
// every item stays manual-pending in stillManual, passed stays
// false, and the verdict/warnings are computed exactly as
// without evidence, because audible audio, rendered captions,
// reachable controls, and a non-frozen frame are human calls.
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
import { readFile, writeFile } from 'node:fs/promises'
import { pathToFileURL } from 'node:url'

const sha256 = bytes =>
  createHash('sha256').update(new Uint8Array(bytes)).digest('hex')

const MAX_ASSETS = 200
const CONCURRENCY = 6
// Per-body cap: a hung or hostile server streaming without end
// must become a recorded failure, not an out-of-memory gate
// session. The 30s timeout bounds time, not bytes.
const MAX_BODY_BYTES = 64 * 1024 * 1024
// The Rust dist wasm is ~1.2 MB. A stub wasm (magic bytes plus a
// few filler bytes) beside a JS-only shell used to satisfy the
// wasm check and earn the clean verdict; below this floor the
// new build is treated as naming no real wasm.
const MIN_WASM_BYTES = 64 * 1024
// Whitespace and comments between load-syntax tokens:
// import /*c*/ 'https://cdn.example/bundle.js' and
// new Worker(/*c*/ '...') are the same loads with a comment in
// the gap, and a \s*-only pattern missed both spellings.
const GAP = String.raw`(?:\s|/\*[\s\S]*?\*/|//[^\n]*\n)*`
const GAP1 = String.raw`(?:\s|/\*[\s\S]*?\*/|//[^\n]*\n)+`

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
  .replace(/(https?:\/\/[^\s?#]+)[?#][^\s]*/gi, '$1?[redacted]')
  .replace(/\b(Bearer|Basic)\s+[A-Za-z0-9._~+/=-]+/gi, '$1 [redacted]')
  .replace(/oauth:[A-Za-z0-9_-]+/gi, 'oauth:[redacted]')
  // Bare credential formats need no label to be secrets: a
  // provider token pasted into an error or header value is
  // still that token in the evidence.
  .replace(/\b(?:gh[pousr]_[A-Za-z0-9]{20,}|github_pat_[A-Za-z0-9_]{20,}|AKIA[0-9A-Z]{16}|AIza[A-Za-z0-9_-]{35}|xox[baprs]-[A-Za-z0-9-]{10,}|sk_(?:live|test)_[A-Za-z0-9]{16,}|sk-[A-Za-z0-9_-]{20,}|eyJ[A-Za-z0-9_-]+\.[A-Za-z0-9_-]+\.[A-Za-z0-9_-]+)/g,
    '[redacted]')
  .replace(/\b[\w-]*(token|password|passwd|passphrase|authorization|cookie|secret|user[-_]?code|device[-_]?code|api[-_]?key|client[-_]?id|session|credential|nonce|verifier|assertion|digest|proof|response|signature|magic[-_]?link|signed[-_]?url|presigned[-_]?url|reset[-_]?link|invite[-_]?link)(["' :=]+)[^\s"',}]+/gi,
    '$1$2[redacted]')

// Attribute values are entity-decoded by the browser before
// loading: src="https&#58;//cdn.example/x.js" is a cross-origin
// load, but the raw spelling resolves as a same-origin path and
// the external count missed it.
const codePoint = value => value <= 0x10ffff &&
  !(value >= 0xd800 && value <= 0xdfff)
  ? String.fromCodePoint(value) : '�'
const decodeEntities = value => value
  .replace(/&#x([0-9a-f]+);/gi, (_, hex) =>
    codePoint(parseInt(hex, 16)))
  .replace(/&#([0-9]+);/g, (_, dec) =>
    codePoint(parseInt(dec, 10)))
  .replace(/&(amp|lt|gt|quot|apos|colon|sol|tab|newline);/gi, (_, name) =>
    ({ amp: '&', lt: '<', gt: '>', quot: '"', apos: "'",
       colon: ':', sol: '/', tab: '\t', newline: '\n' })[name.toLowerCase()])

// References a JS-enabled phone browser never loads: comments,
// <template> content (inert until cloned), <noscript> (parsed
// as text when JS runs), <textarea>/<title>/<xmp> text, iframe
// fallback content, and everything after <plaintext>. Counting
// them let a fake './app_bg.wasm' mention inside any of those
// satisfy the wasm requirement for a build that loads no wasm.
// A declarative shadow DOM template is the exception: with
// shadowrootmode the parser attaches its content as a shadow
// root with no JS at all, so an <img> or stylesheet link inside
// loads exactly like one in the light DOM, and stripping it
// like a plain template hid that weight from both totals.
function inertStripped(html) {
  html = html.replace(/<!--[\s\S]*?-->/g, '')
  let out = ''
  let rest = html
  for (;;) {
    const open = /<template\b[^>]*>/i.exec(rest)
    if (!open) { out += rest; break }
    out += rest.slice(0, open.index)
    let depth = 1
    let end = -1
    let closeStart = -1
    const tag = /<\/?template\b[^>]*>/gi
    tag.lastIndex = open.index + open[0].length
    let match
    while ((match = tag.exec(rest))) {
      depth += match[0].startsWith('</') ? -1 : 1
      if (!depth) { end = tag.lastIndex; closeStart = match.index; break }
    }
    if (end === -1) break
    if (/[\s/]shadowrootmode\s*=/i.test(open[0])) {
      out += inertStripped(
        rest.slice(open.index + open[0].length, closeStart))
    }
    rest = rest.slice(end)
  }
  return out
    .replace(/<(noscript|textarea|title|xmp)\b[^>]*>[\s\S]*?<\/\1\s*>/gi, '')
    .replace(/(<iframe\b(?:[^>"']|"[^"]*"|'[^']*')*>)[\s\S]*?<\/iframe\s*>/gi, '$1')
    .replace(/<plaintext\b[\s\S]*$/i, '')
}

// Inline code that actually runs: a JS-typed (or untyped) script
// block without src. A src script's inline body is ignored by
// the browser, and a JSON-LD/importmap block is data, so a wasm
// path mentioned in either loads nothing.
function inlineScripts(html) {
  const blocks = []
  for (const match of html.matchAll(
    /<script\b([^>]*)>([\s\S]*?)<\/script\s*>/gi)) {
    const attrs = match[1]
    if (/(?:^|[\s/])(?:src|xlink:href)\s*=/i.test(attrs)) continue
    const type = /(?:^|[\s/])type\s*=\s*(?:["']([^"']*)["']|([^\s>]+))/i
      .exec(attrs)
    const kind = (type?.[1] ?? type?.[2] ?? '').trim().toLowerCase()
    if (kind && !['module', 'text/javascript', 'application/javascript',
      'text/ecmascript', 'application/ecmascript'].includes(kind)) continue
    blocks.push(match[2])
  }
  return blocks
}

// Inline event handlers run the same code as an inline script:
// <body onload="import('https://cdn.example/bundle.js')"> and
// <details open ontoggle=...> load with no script block at all,
// so scanning only <script> bodies let a handler-shipped bundle
// vanish from both totals under the clean verdict. The handler
// value is entity-decoded like any attribute before it runs.
// Callers pass inert-stripped HTML, so a handler inside a
// template/noscript (never wired up) counts for nothing.
function handlerScripts(html) {
  const blocks = []
  for (const tag of html.matchAll(
    /<[a-z](?:[^>"']|"[^"]*"|'[^']*')*>/gi)) {
    for (const attr of tag[0].matchAll(
      /[\s/]on[a-z]+\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s>]+))/gi)) {
      blocks.push(decodeEntities(attr[1] ?? attr[2] ?? attr[3]))
    }
  }
  return blocks
}

// An <iframe srcdoc> value is a whole document the browser
// entity-decodes and parses in place: an <img>, stylesheet, or
// inline import inside it loads exactly like one in the page,
// but the idiomatic entity-encoded spelling (&lt;img
// src=&quot;...&quot;&gt;) names no tag any scan above sees,
// so that weight vanished from both totals under the clean
// verdict (and a literal src= inside the value was misread as
// the iframe's own). Only an iframe's srcdoc is a document; the
// same attribute on any other element loads nothing. Callers
// pass inert-stripped HTML, so a srcdoc inside a template or
// noscript (never rendered) counts for nothing.
function srcdocDocs(html) {
  const docs = []
  for (const tag of html.matchAll(
    /<iframe\b(?:[^>"']|"[^"]*"|'[^']*')*>/gi)) {
    const attr = /[\s/]srcdoc\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s>]+))/i
      .exec(tag[0])
    if (attr) docs.push(decodeEntities(attr[1] ?? attr[2] ?? attr[3]))
  }
  return docs
}

// The srcdoc value is scanned as its own document, so blank it
// in the outer page: left in place, its inner src=/onload=
// spellings are misread as the iframe tag's own attributes.
function withoutSrcdoc(html) {
  return html.replace(/<iframe\b(?:[^>"']|"[^"]*"|'[^']*')*>/gi,
    tag => tag.replace(
      /([\s/]srcdoc\s*=\s*)(?:"[^"]*"|'[^']*'|[^\s>]+)/gi, '$1""'))
}

const inlineCode = html => {
  const docs = srcdocDocs(html)
  const clean = withoutSrcdoc(html)
  return [...inlineScripts(clean), ...handlerScripts(clean),
    ...docs.flatMap(doc => inlineCode(inertStripped(doc)))]
}

function assetRefs(html) {
  html = inertStripped(html)
  const srcdocs = srcdocDocs(html)
  html = withoutSrcdoc(html)
  const scripts = inlineCode(html)
  // src/href on load tags, plus quoted relative .js/.css/.wasm/.json
  // paths: the dist index boots via an inline module
  // (import './opentubex-web.js'; init('./opentubex-web_bg.wasm')),
  // and missing the wasm would understate the new build by ~5 MB.
  return [
    // poster (video) and data (object) load bytes too; a tag/attr
    // list without them understated a build shipping its weight
    // there. So do an image input, the SVG image/use/feImage
    // references, a frame/portal document, and a background
    // image, which load exactly like an <img>. The attribute
    // name needs a boundary: data-src/data-href load nothing,
    // and counting them let a data-src wasm satisfy the gate.
    // SVG loads also spell it xlink:href (script/image/use/
    // feImage); the colon kept it outside the boundary above,
    // so a CDN bundle named only there vanished from both
    // totals under the clean verdict.
    ...[...html.matchAll(/<(?:script|img|source|iframe|frame|portal|fencedframe|video|audio|embed|track|object|input|image|use|feimage|body|table|td|th)\b[^>]*?[\s/](?:src|(?:xlink:)?href|poster|data|background)\s*=\s*(?:["']([^"']+)["']|([^\s>]+))/gi)]
      .map(match => decodeEntities(match[1] ?? match[2])),
    // A <link> loads only for load rels: rel=canonical/alternate/
    // author name another document for crawlers and readers, and
    // counting one fetched that document as build weight (or
    // failed the run when it 404ed) for a file no phone loads.
    ...[...html.matchAll(/<link\b[^>]*>/gi)].flatMap(match => {
      const tag = match[0]
      const rel = /(?:^|[\s/])rel\s*=\s*(?:["']([^"']*)["']|([^\s>]+))/i
        .exec(tag)
      const kinds = (rel?.[1] ?? rel?.[2] ?? '').toLowerCase().split(/\s+/)
      // prefetch/prerender load too, just speculatively: a heavy
      // chunk or whole page named only there vanished from both
      // totals while the phone fetched it in the background.
      if (!kinds.some(kind => ['stylesheet', 'preload',
        'modulepreload', 'prefetch', 'prerender', 'icon',
        'apple-touch-icon', 'apple-touch-startup-image',
        'manifest', 'mask-icon'].includes(kind))) return []
      const href = /(?:^|[\s/])href\s*=\s*(?:["']([^"']+)["']|([^\s>]+))/i
        .exec(tag)
      return href ? [decodeEntities(href[1] ?? href[2])] : []
    }),
    // An inline style loads like a <style> block: a hero image in
    // style="background:url(...)" named no attribute or block the
    // scans above see, so it vanished from both totals. The
    // capture must respect the attribute delimiter: the idiomatic
    // url('...') spelling ended a ["']...["'] capture at the
    // inner quote, before the address, and vanished the same way.
    ...[...html.matchAll(/<[a-z][^>]*?[\s/]style\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s>]+))/gi)]
      .flatMap(match => codeRefs(
        decodeEntities(match[1] ?? match[2] ?? match[3]), true)),
    // srcset candidates are named assets too, and a preload
    // link's imagesrcset names the same candidates. A data:
    // candidate is not a network asset and its commas are
    // payload, but skipping the whole srcset also dropped the
    // real candidates beside it; strip data: URIs first, then
    // split what is left.
    ...[...html.matchAll(/<(?:img|source|link)\b[^>]*?[\s/](?:imagesrcset|srcset)\s*=\s*(?:["']([^"']+)["']|([^\s>]+))/gi)]
      .flatMap(match => {
        // Candidate = URL (no whitespace; a data: URL keeps its
        // commas) plus descriptors up to the next comma. An
        // unquoted srcset is one candidate and loads the same.
        const urls = []
        let rest = decodeEntities(match[1] ?? match[2])
        while (rest.trim()) {
          rest = rest.replace(/^[\s,]+/, '')
          const url = rest.split(/\s+/)[0].replace(/,$/, '')
          if (url && !/^data:/i.test(url)) urls.push(url)
          const comma = rest.indexOf(',', url.length)
          rest = comma === -1 ? '' : rest.slice(comma + 1)
        }
        return urls
      }),
    // Quoted code/style/wasm paths in any spelling (./, ../,
    // bare, root-absolute, absolute, protocol-relative, backtick
    // template literal), not only ./: a bundle loaded by inline
    // import('https://cdn.../x.js') or import(`./chunk.js`) is
    // not a src/href attribute, and missing it understates that
    // build (and hides the cross-origin load) exactly like
    // missing the wasm. Inline script blocks only: the same
    // string in visible text, a data attribute, or a JSON-LD
    // block loads nothing, and scanning the whole page let a
    // text mention of './app_bg.wasm' pass as the wasm load.
    ...scripts.flatMap(block =>
      [...block.matchAll(/["'`]((?:(?:https?:)?\/\/[\w\-./@%~+:\[\]]+|(?:\.\.?\/|\/)?[\w@~][\w\-./@%~+]*)\.(?:m?js|css|wasm|json)(?:[?#][^"'`]*)?)["'`]/gi)]
        .map(match => match[1])),
    // Extensionless import specifiers are loads too:
    // import 'https://esm.sh/lit' and import('./lazy-chunk')
    // name no .js, so the quoted-path pattern above missed both,
    // and a CDN bundle read as no external load at all. Only
    // path/URL spellings count; a bare specifier ('lit') resolves
    // through the import map, not against the page URL, and a
    // template with ${} names no single file to fetch.
    ...scripts.flatMap(block =>
      [...block.matchAll(new RegExp(
        String.raw`\b(?:from|import|importScripts)${GAP}\(?${GAP}["'\`]([^"'\`]+)["'\`]`,
        'g'))]
        .map(match => match[1])
        .filter(ref => !ref.includes('${') &&
          (/^(?:https?:)?\/\//i.test(ref) || /^\.\.?\//.test(ref) ||
            ref.startsWith('/')))),
    // Load syntax inside an inline script (a worker, a service
    // worker, a created element's src) loads like the same code
    // in a fetched asset; only path/URL/file spellings count, a
    // bare word is not an address. A worklet module address is
    // a URL, not a bare specifier, so addModule('w') is the
    // relative file w and counts even bare and extensionless,
    // as it already did inside a fetched asset.
    ...scripts.flatMap(block => codeRefs(block, false)
      .filter(ref => !ref.includes('${') &&
        (/^(?:https?:)?\/\//i.test(ref) || ref.includes('/') ||
          /\.[a-z0-9]+(?:[?#].*)?$/i.test(ref)))),
    ...scripts.flatMap(block => addModuleRefs(block)
      .filter(ref => !ref.includes('${'))),
    // An import map is where a bare specifier gets its address:
    // {"imports":{"lit":"https://esm.sh/lit"}} names an
    // extensionless CDN load no import statement spells out, so
    // the map's values (imports and scopes alike) are load
    // references. An unparseable map names nothing measurable.
    ...[...html.matchAll(/<script\b[^>]*\btype\s*=\s*["']importmap["'][^>]*>([\s\S]*?)<\/script>/gi)]
      .flatMap(match => {
        try {
          const map = JSON.parse(match[1])
          const values = []
          const collect = table => {
            if (table && typeof table === 'object') {
              for (const value of Object.values(table)) {
                if (typeof value === 'string') values.push(value)
                else collect(value)
              }
            }
          }
          collect(map.imports)
          collect(map.scopes)
          return values
        } catch { return [] }
      }),
    // A <style> block loads like a stylesheet: @import and
    // url() references inside it, extensionless included, are
    // the same uncounted weight as in a fetched CSS asset.
    ...[...html.matchAll(/<style\b[^>]*>([\s\S]*?)<\/style>/gi)]
      .flatMap(match => codeRefs(match[1], true)),
    // Speculation rules are prefetch/prerender in JSON form:
    // {"prerender":[{"urls":[...]}]} makes the phone fetch (or
    // fully render) those documents in the background, and no
    // tag/attribute scan above ever sees the addresses. Only
    // explicit urls lists name a file; href_matches patterns
    // name none. An unparseable block loads nothing.
    ...[...html.matchAll(/<script\b[^>]*\btype\s*=\s*["']speculationrules["'][^>]*>([\s\S]*?)<\/script>/gi)]
      .flatMap(match => {
        try {
          const urls = []
          const collect = value => {
            if (Array.isArray(value)) value.forEach(collect)
            else if (value && typeof value === 'object') {
              for (const [key, entry] of Object.entries(value)) {
                if (key === 'urls' && Array.isArray(entry)) {
                  urls.push(...entry.filter(url =>
                    typeof url === 'string'))
                } else collect(entry)
              }
            }
          }
          collect(JSON.parse(match[1]))
          return urls
        } catch { return [] }
      }),
    // The srcdoc documents extracted above load their own
    // assets against this page's URL; scan each as a page.
    // Every decode shrinks the text, so nesting terminates.
    ...srcdocs.flatMap(doc => assetRefs(doc))
  ]
}

// Measured identity is origin + decoded pathname: the same file
// spelled app.js?v=1, app.js?v=2, and %61pp.js is one load of one
// file, and counting every spelling let a build inflate (or a
// comparison deflate) its total by repeating references.
function assetKey(url) {
  const parsed = new URL(url)
  let path = parsed.pathname
  try { path = decodeURIComponent(path) } catch { /* keep raw */ }
  return parsed.origin + path
}

export function assetUrls(html, pageUrl) {
  const urls = new Map()
  // The page naming itself (index.html, ./) is not an asset:
  // counting it again inflates the total with the shell twice.
  const pageKey = assetKey(pageUrl)
    .replace(/\/index\.html?$/i, '').replace(/\/+$/, '')
  for (const ref of assetRefs(html)) {
    let url
    try { url = new URL(ref, pageUrl) } catch { continue }
    if (url.origin !== new URL(pageUrl).origin) continue
    if (!/^https?:$/.test(url.protocol)) continue
    url.hash = ''
    const key = assetKey(url.href)
    if (key.replace(/\/index\.html?$/i, '').replace(/\/+$/, '') ===
        pageKey) continue
    if (!urls.has(key)) urls.set(key, url.href)
    // One past the cap as a sentinel: measureOnce can then tell
    // exactly-at-cap (complete) from over-cap (truncated).
    if (urls.size > MAX_ASSETS) break
  }
  return [...urls.values()]
}

// Cross-origin load references are not measured (the caveat says
// same-origin only), but silently dropping them lets a build
// that ships its bundle from a CDN read as the lighter build.
// Count them so the report can flag the understatement.
function externalAssetUrls(html, pageUrl) {
  const urls = new Set()
  for (const ref of assetRefs(html)) {
    let url
    try { url = new URL(ref, pageUrl) } catch { continue }
    if (!/^https?:$/.test(url.protocol)) continue
    if (url.origin === new URL(pageUrl).origin) continue
    url.hash = ''
    urls.add(assetKey(url.href))
    // Capped like the same-origin set: past the cap the count is
    // a floor that already withholds the clean verdict, and an
    // unbounded set is memory a hostile page controls.
    if (urls.size > MAX_ASSETS) break
  }
  return urls
}

export function externalAssetCount(html, pageUrl) {
  return externalAssetUrls(html, pageUrl).size
}

// A worklet module loads like a worker script:
// audioWorklet.addModule('https://cdn.example/worklet.js')
// (paint/animation/layout worklets spell it the same) named
// no import, worker, or element src, so a bundle shipped
// only there vanished from both totals under the clean
// verdict, extensionless and same-origin lazy alike. The
// bracket spelling audioWorklet['addModule'](...) loads the
// same module and vanished too.
function addModuleRefs(text) {
  return [...text.matchAll(new RegExp(
    String.raw`(?:\baddModule|\[${GAP}["'\`]addModule["'\`]${GAP}\])` +
    String.raw`${GAP}\(${GAP}["'\`]([^"'\`]+)["'\`]`,
    'g'))].map(match => match[1])
}

// Load references named inside a fetched JS/CSS asset, not the
// initial HTML: a tiny loader importing its bundle from a CDN, or
// a lazy same-origin chunk, otherwise vanishes from both the byte
// total and the external count, and that build reads as the
// lighter self-contained one with a clean verdict. Only load
// syntax counts (import/from/importScripts/new URL/new Worker,
// worklet addModule, fetch/XHR of a code asset, CSS
// @import/url()); a bare string that merely looks like a path
// is not a load. fetch()/XHR of data stays
// unflagged: calling an API is app behavior, not build weight.
function codeRefs(text, isCss) {
  const refs = []
  if (isCss) {
    for (const match of text.matchAll(
      /@import\s+(?:url\(\s*)?["']?([^"')\s]+)/gi)) refs.push(match[1])
    for (const match of text.matchAll(
      /url\(\s*["']?([^"')]+)["']?\s*\)/gi)) refs.push(match[1].trim())
    // image-set() also names candidates as bare strings:
    // image-set("https://cdn.example/hero.png" 1x) loads the
    // same file as the url() spelling, but no url() token
    // appears, so a hero image shipped only there vanished
    // from both totals under the clean verdict. Only quoted
    // strings at the top level are candidates; a type("...")
    // or format("...") descriptor string names no file.
    for (const match of text.matchAll(/\bimage-set\(/gi)) {
      let depth = 1
      let i = match.index + match[0].length
      while (i < text.length && depth > 0) {
        const ch = text[i]
        if (ch === '(') depth++
        else if (ch === ')') depth--
        else if (depth === 1 && (ch === '"' || ch === "'")) {
          const end = text.indexOf(ch, i + 1)
          if (end === -1) break
          refs.push(text.slice(i + 1, end))
          i = end
        }
        i++
      }
    }
    return refs
  }
  for (const match of text.matchAll(new RegExp(
    String.raw`\b(?:from|import|importScripts)${GAP}\(?${GAP}["'\`]([^"'\`]+)["'\`]`,
    'g'))) {
    refs.push(match[1])
  }
  for (const match of text.matchAll(new RegExp(
    String.raw`\bnew${GAP1}(?:URL|Worker|SharedWorker)${GAP}\(${GAP}["'\`]([^"'\`]+)["'\`]`,
    'g'))) {
    refs.push(match[1])
  }
  for (const match of text.matchAll(new RegExp(
    String.raw`\bserviceWorker${GAP}\.${GAP}register${GAP}\(${GAP}["'\`]([^"'\`]+)["'\`]`,
    'g'))) {
    refs.push(match[1])
  }
  refs.push(...addModuleRefs(text))
  // A created element loads when its src/href/srcset/poster is
  // set: const s = document.createElement('script');
  // s.src = 'https://cdn.example/bundle' named no import and no
  // attribute, so the CDN bundle vanished from both totals.
  // The bracket spelling s['src'] = ... and a literal .poster
  // assignment load exactly the same way and vanished too.
  // location.href is navigation, not a load of build weight.
  for (const match of text.matchAll(new RegExp(
    String.raw`(?:\.${GAP}(?:src|href|srcset|poster)|\[${GAP}["'\`](?:src|href|srcset|poster)["'\`]${GAP}\])${GAP}\+?=${GAP}["'\`]([^"'\`]+)["'\`]`,
    'g'))) {
    if (text.slice(Math.max(0, match.index - 8), match.index)
      .endsWith('location')) continue
    refs.push(match[1].trim().split(/[\s,]+/)[0])
  }
  for (const match of text.matchAll(new RegExp(
    String.raw`\bsetAttribute${GAP}\(${GAP}["'\`](?:src|href|srcset|poster)["'\`]${GAP},${GAP}["'\`]([^"'\`]+)["'\`]`,
    'g'))) {
    refs.push(match[1].trim().split(/[\s,]+/)[0])
  }
  // XMLHttpRequest.open(method, url) loads a code asset exactly
  // like fetch(url): naming only fetch let an XHR-loaded CDN
  // bundle vanish from both totals under the clean verdict.
  for (const match of text.matchAll(new RegExp(
    String.raw`(?:\bfetch${GAP}\(|\.open${GAP}\(${GAP}["'\`][A-Za-z]+["'\`]${GAP},)${GAP}["'\`]([^"'\`]+\.(?:m?js|css|wasm|json)(?:[?#][^"'\`]*)?)["'\`]`,
    'g'))) {
    refs.push(match[1])
  }
  return refs
}

// Computed load addresses in a script, inline or fetched: a
// template/concatenated import, an import/worker/service-worker/
// worklet-module registration from a variable, an element
// src/href/srcset/poster assigned from a variable (the
// lazy-load spelling
// img.src = img.dataset.src, or setAttribute('src', url)).
// The same computed spellings in the other load APIs counted
// for nothing: s.src = 'https://' + host, a template-literal
// element src, new Worker('https://' + host), and the bracket
// assignment s['src'] = url each shipped an uncounted bundle
// under the clean verdict, while only import() was held to
// the template/concat rule. Literal spellings are measured or
// flagged by the reference scans; computed ones name no file
// any scan can fetch or count, so they are flagged instead.
// An empty import() (the usual comment spelling) loads nothing
// and is not counted, and neither is location.href navigation
// or a == comparison.
function countDynamicLoads(text) {
  // The lookahead also excludes /: otherwise the GAP before it
  // backtracks off a comment and a literal address after the
  // comment (import(/*c*/ './chunk.js')) reads as computed.
  const computed =
    String.raw`(?:\`[^\`]*\$\{|["'][^"']*["']${GAP}\+|(?![\s"'\`)/]))`
  const calls = [...text.matchAll(new RegExp(
    String.raw`\b(?:import|importScripts)${GAP}\(${GAP}${computed}` +
    String.raw`|\bnew${GAP1}(?:Worker|SharedWorker)${GAP}\(${GAP}${computed}` +
    String.raw`|\bserviceWorker${GAP}\.${GAP}register${GAP}\(${GAP}${computed}` +
    String.raw`|(?:\baddModule|\[${GAP}["'\`]addModule["'\`]${GAP}\])` +
    String.raw`${GAP}\(${GAP}${computed}` +
    String.raw`|\bsetAttribute${GAP}\(${GAP}["'\`](?:src|href|srcset|poster)["'\`]${GAP},${GAP}${computed}`,
    'g'))].length
  const assignments = [...text.matchAll(new RegExp(
    String.raw`(?:\.${GAP}(?:src|href|srcset|poster)|\[${GAP}["'\`](?:src|href|srcset|poster)["'\`]${GAP}\])${GAP}\+?=(?![=>])${GAP}${computed}`,
    'g'))]
    .filter(match => !text.slice(Math.max(0, match.index - 8),
      match.index).endsWith('location')).length
  return calls + assignments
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
    // Stream with a cap instead of arrayBuffer(): an endless or
    // huge body is a recorded failure, not an OOM. The first
    // bytes ride along so a .wasm asset can be magic-checked and
    // an HTML fallback body sniffed without keeping every body.
    const chunks = []
    let total = 0
    const reader = response.body?.getReader?.()
    if (reader) {
      for (;;) {
        const { done, value } = await reader.read()
        if (done) break
        total += value.byteLength
        if (total > MAX_BODY_BYTES) {
          await reader.cancel().catch(() => {})
          return {
            url, status: response.status, bytes: total, sha256: null,
            contentType: response.headers?.get?.('content-type') ?? null,
            finalUrl: response.url || url,
            error: `body exceeds the ${MAX_BODY_BYTES}-byte cap`,
            headersMs: Math.round(headersMs),
            totalMs: Math.round(performance.now() - start)
          }
        }
        chunks.push(value)
      }
    } else {
      const whole = new Uint8Array(await response.arrayBuffer())
      total = whole.byteLength
      // The no-reader fallback gets the same cap verdict as the
      // streamed path: an oversized body is a recorded failure,
      // never a measured asset, however it arrived.
      if (total > MAX_BODY_BYTES) {
        return {
          url, status: response.status, bytes: total, sha256: null,
          contentType: response.headers?.get?.('content-type') ?? null,
          finalUrl: response.url || url,
          error: `body exceeds the ${MAX_BODY_BYTES}-byte cap`,
          headersMs: Math.round(headersMs),
          totalMs: Math.round(performance.now() - start)
        }
      }
      chunks.push(whole)
    }
    const body = new Uint8Array(total)
    let offset = 0
    for (const chunk of chunks) { body.set(chunk, offset); offset += chunk.byteLength }
    return {
      url, status: response.status, bytes: body.byteLength,
      sha256: sha256(body),
      head: [...body.slice(0, 16)],
      contentType: response.headers?.get?.('content-type') ?? null,
      // A Refresh header navigates a browser like a meta
      // refresh, but Node fetch ignores it: presence only, the
      // target URL is not evidence and stays out of the report.
      refreshHeader: Boolean(response.headers?.get?.('refresh')),
      // Raw Link header, parsed by measureOnce for the page
      // only; it never enters the report, so a signed preload
      // URL in it stays out of the evidence like any query.
      linkHeader: response.headers?.get?.('link') ?? null,
      // After a redirect the bytes belong to the final URL, not
      // the requested one; record it so the pair is auditable
      // (page and assets alike).
      finalUrl: response.url || url,
      ...(keepBody ? { body: body.buffer } : {}),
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
      finalUrl: url,
      ...(keepBody ? { body: new ArrayBuffer(0) } : {}),
      headersMs: Math.round(performance.now() - start),
      totalMs: Math.round(performance.now() - start)
    }
  }
}

// Load references a page response names in its Link header
// (<chunk.js>; rel=preload, <https://cdn/...>; rel=prefetch):
// the phone preloads/prefetches/prerenders them exactly like
// the same <link> tags, but Node fetch only hands the header
// over, so a bundle named only there vanished from both the
// byte total and the external count under the clean verdict.
// Other rels (canonical, author) load nothing, as in the HTML.
function linkHeaderRefs(header) {
  if (!header) return []
  const refs = []
  for (const match of header.matchAll(
    /<([^>]+)>((?:\s*;\s*[^;,<]+)*)/g)) {
    const rel = /(?:^|;)\s*rel\s*=\s*(?:"([^"]*)"|([^;\s]+))/i
      .exec(match[2])
    const kinds = (rel?.[1] ?? rel?.[2] ?? '').toLowerCase()
      .split(/\s+/)
    if (kinds.some(kind => ['preload', 'modulepreload',
      'prefetch', 'prerender'].includes(kind))) {
      refs.push(match[1].trim())
    }
  }
  return refs
}

export async function measureOnce(pageUrl, fetchImpl = fetch) {
  const start = performance.now()
  const page = await fetchBytes(pageUrl, fetchImpl, true)
  // A 200 page served as anything but HTML (JSON error body,
  // text/plain from a misconfigured server) is not the app shell
  // a browser would run; parsing asset names out of it would
  // measure a fiction.
  if (page.status === 200 && !page.error &&
      !/text\/html/i.test(page.contentType ?? '')) {
    // The header value is server free text: a credential
    // riding in its parameters is redacted like any error.
    page.error = `content-type ${redact(page.contentType ?? '(none)')} is not text/html`
  }
  const failures = page.status === 200 && !page.error ? [] : [page]
  let assets = []
  let assetsTruncated = false
  const externalUrls = new Set()
  const unmeasuredUrls = new Set()
  let baseHref = false
  let metaRefresh = false
  let dynamicLoadCount = 0
  if (page.status === 200 && !page.error) {
    const html = new TextDecoder().decode(page.body)
    for (const url of externalAssetUrls(html, page.finalUrl)) {
      externalUrls.add(url)
    }
    // A <base> retargets every relative reference; resolving
    // them against the page URL then measures the wrong files.
    // Inert copies (template/noscript) retarget nothing.
    const live = inertStripped(html)
    baseHref = /<base\b[^>]*?[\s/]href\s*=/i.test(live)
    // A meta refresh (or the equivalent Refresh header, which
    // Node fetch ignores) navigates the phone away from the
    // measured page: the numbers describe a shell the browser
    // leaves, not the build it ends up running.
    metaRefresh = page.refreshHeader ||
      /<meta\b[^>]*?[\s/]http-equiv\s*=\s*(?:["']\s*refresh\s*["']|refresh\b)/i
        .test(live)
    // A boot script loading through a computed address
    // (import(`./${name}.js`), import('./a' + b), a worker from a
    // variable) names no file any scan can fetch or count, so the
    // bundle it loads vanished under the clean verdict. Literal
    // spellings are measured above; computed ones are flagged.
    // Fetched JS assets add theirs below: the dist bridge itself
    // loads its player/extractor with import(url), and scanning
    // only the inline boot script let that weight vanish. Inline
    // event handlers are boot code too, and inert copies
    // (template/noscript) run nothing, so both go through the
    // same stripped inline-code scan as the reference scans.
    dynamicLoadCount = inlineCode(live).reduce(
      (count, block) => count + countDynamicLoads(block), 0)
    const found = assetUrls(html, page.finalUrl)
    // Link-header loads merge into the same measured set as the
    // HTML references (same-origin counted, cross-origin
    // flagged, the page naming itself skipped), under the same
    // cap: header-only weight is still build weight.
    const normalize = url => assetKey(url)
      .replace(/\/index\.html?$/i, '').replace(/\/+$/, '')
    const foundKeys = new Set(found.map(assetKey))
    for (const ref of linkHeaderRefs(page.linkHeader)) {
      let url
      try { url = new URL(ref, page.finalUrl) } catch { continue }
      if (!/^https?:$/.test(url.protocol)) continue
      url.hash = ''
      if (url.origin !== new URL(page.finalUrl).origin) {
        if (externalUrls.size <= MAX_ASSETS) {
          externalUrls.add(assetKey(url.href))
        }
      } else if (normalize(url.href) !== normalize(page.finalUrl) &&
          !foundKeys.has(assetKey(url.href))) {
        foundKeys.add(assetKey(url.href))
        found.push(url.href)
      }
    }
    // assetUrls returns one sentinel past the cap; only over-cap
    // means the byte total is a floor, not the build size.
    assetsTruncated = found.length > MAX_ASSETS
    const queue = found.slice(0, MAX_ASSETS)
      .filter(url => url !== page.finalUrl)
    const results = []
    let next = 0
    // Measured identity is origin + pathname: a lazy reference to
    // an already-measured file under a query spelling is counted
    // already, not an unmeasured asset.
    const measured = new Set([page.finalUrl, ...queue].map(assetKey))
    await Promise.all(Array.from(
      { length: Math.min(CONCURRENCY, queue.length) }, async () => {
        while (next < queue.length) {
          const url = queue[next++]
          const isCode = /\.(?:m?js|css)$/i.test(new URL(url).pathname)
          const asset = await fetchBytes(url, fetchImpl, isCode)
          if (isCode && asset.body?.byteLength) {
            const text = new TextDecoder().decode(asset.body)
            if (!/\.css$/i.test(new URL(url).pathname)) {
              dynamicLoadCount += countDynamicLoads(text)
            }
            for (const ref of codeRefs(
              text, /\.css$/i.test(new URL(url).pathname))) {
              let parsed
              try { parsed = new URL(ref, url) } catch { continue }
              if (!/^https?:$/.test(parsed.protocol)) continue
              parsed.hash = ''
              if (parsed.origin !== new URL(page.finalUrl).origin) {
                externalUrls.add(assetKey(parsed.href))
              } else if (!measured.has(assetKey(parsed.href))) {
                unmeasuredUrls.add(assetKey(parsed.href))
              }
            }
          }
          // The body was kept only for the scan above; retaining
          // every JS/CSS body until the report is built would
          // hold the whole build in memory for nothing.
          delete asset.body
          results.push(asset)
        }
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
      else if (/\.wasm$/i.test(path) &&
        !(asset.head?.[0] === 0 && asset.head?.[1] === 0x61 &&
          asset.head?.[2] === 0x73 && asset.head?.[3] === 0x6d)) {
        // Hash and byte count alone cannot tell a wasm from any
        // other same-size body the server handed back.
        asset.error = 'missing \\0asm magic bytes'
      }
      else if (/\.(?:m?js|css|wasm|json|map|png|jpe?g|gif|webp|ico|woff2?|ttf|mp4|webm|mp3)$/i.test(path) &&
        /^\s*(?:<!doctype\s+html|<html[\s>]|<head[\s>]|<body[\s>])/i.test(
          String.fromCharCode(...(asset.head ?? []))
            .replace(/^\ufeff/, ''))) {
        // The fallback shell served as text/plain (or with no
        // content-type at all) evaded the header check below:
        // the body itself says it is HTML, whatever the header
        // claims, and a .js/.css/.json asset cannot be.
        asset.error = 'HTML body for a non-HTML asset (SPA fallback?)'
      }
      else if (/text\/html/i.test(asset.contentType ?? '') &&
        /\.(?:js|mjs|css|wasm|json|map|png|jpe?g|gif|webp|svg|ico|woff2?|ttf|mp4|webm|mp3|ya?ml|txt)$/i.test(path)) {
        asset.error = `content-type ${redact(asset.contentType)} for a ` +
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
    pageSha256: page.sha256 ?? null,
    wasmAssets: assets
      .filter(asset => /\.wasm$/i.test(new URL(asset.url).pathname))
      .map(asset => ({
        url: reportUrl(asset.url), bytes: asset.bytes,
        sha256: asset.sha256 ?? null
      })),
    contentSha256: sha256(new TextEncoder().encode([
      `${reportUrl(page.finalUrl)} ${page.sha256 ?? 'fetch-failed'}`,
      ...assets.map(asset =>
        `${reportUrl(asset.url)} ${asset.sha256 ?? 'fetch-failed'}`)
    ].join('\n'))),
    // URL-free twin of the stamp above: page hash plus the
    // sorted asset hashes. A copy of the new dist served at
    // another path or host has a different contentSha256 but
    // the same fingerprint, and comparing it against itself
    // proves nothing however clean the fetches look.
    contentFingerprint: sha256(new TextEncoder().encode([
      page.sha256 ?? 'fetch-failed',
      ...assets.map(asset => asset.sha256 ?? 'fetch-failed').sort()
    ].join('\n'))),
    externalAssetCount: externalUrls.size,
    // Same-origin load references named inside fetched JS/CSS
    // that the initial HTML never named (lazy chunks, CSS
    // url() fonts/images): their bytes are not in the total.
    unmeasuredAssetCount: unmeasuredUrls.size,
    baseHref,
    metaRefresh,
    dynamicLoadCount,
    // A redirect that adds or changes the query lets the server
    // pick a different build by query while the report (origin +
    // pathname only) reads as the plain URL that was requested.
    queryRedirect: new URL(page.finalUrl).search !==
      new URL(pageUrl).search,
    assetSha256: assets.map(asset => asset.sha256 ?? 'fetch-failed')
      .sort(),
    // Assets that redirected (another origin, or another path on
    // this origin) were counted at their target's bytes under the
    // requested name; a same-origin hop to a different file is
    // the same mislabel as a cross-origin one.
    redirectedAssetCount: assets.filter(asset =>
      new URL(asset.finalUrl).origin !== new URL(page.finalUrl).origin ||
      new URL(asset.finalUrl).pathname !== new URL(asset.url).pathname ||
      new URL(asset.finalUrl).search !== new URL(asset.url).search).length,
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


// Manual player items whose event shape a recording can show.
// Detection never earns the item: see the header note.
export const INTERACTION_MANUAL_IDS = [
  'manual:tap-play', 'manual:seek', 'manual:quality-caption',
  'manual:fullscreen-rotate', 'manual:background-foreground'
]
const MAX_EVIDENCE_EVENTS = 10000

export function summarizeInteractionEvidence(input) {
  const raw = Array.isArray(input) ? input
    : Array.isArray(input?.events) ? input.events : null
  if (!raw) {
    throw new Error('evidence must be a JSON array of events ' +
      'or an object with an events array')
  }
  const truncated = raw.length > MAX_EVIDENCE_EVENTS
  // Keep only the fields detection reads, in time order; a
  // recording carrying URLs/tokens in other fields must not
  // ride into gate evidence through this summary.
  const events = raw.slice(0, MAX_EVIDENCE_EVENTS)
    .filter(event => event && typeof event === 'object' &&
      typeof event.type === 'string' &&
      Number.isFinite(event.at))
    .map(event => ({
      type: event.type.toLowerCase(),
      at: event.at,
      currentTime: Number.isFinite(event.currentTime)
        ? event.currentTime : null,
      paused: typeof event.paused === 'boolean' ? event.paused : null,
      visibilityState: typeof event.visibilityState === 'string'
        ? event.visibilityState : null,
      fullscreen: typeof event.fullscreen === 'boolean'
        ? event.fullscreen : null,
      innerWidth: Number.isFinite(event.innerWidth)
        ? event.innerWidth : null,
      innerHeight: Number.isFinite(event.innerHeight)
        ? event.innerHeight : null
    }))
    .sort((a, b) => a.at - b.at)
  const samplesAfter = (index, paused) => events
    .slice(index + 1)
    .filter(event => event.currentTime !== null &&
      (paused === undefined || event.paused === paused))
  // Consecutive unpaused samples advancing at playback speed:
  // a later seek jump between samples is not advancing playback,
  // and neither is a position racing ahead of the clock.
  const advances = (index, floor = 0.25) => {
    let prev = null
    for (const event of events.slice(index + 1)) {
      if (['seeking', 'seeked', 'pause'].includes(event.type)) {
        prev = null
        continue
      }
      if (event.currentTime === null || event.paused !== false) continue
      if (prev) {
        const delta = event.currentTime - prev.currentTime
        const elapsed = (event.at - prev.at) / 1000
        if (delta >= floor && delta <= elapsed + 1) return true
      }
      prev = event
    }
    return false
  }
  // Tap: a tap/pointerdown, then playing, then unpaused samples
  // whose position actually advances (a tap that only unpauses
  // a stalled frame is not playback).
  let tapPlay = false
  events.forEach((event, index) => {
    if (!['tap', 'pointerdown', 'click'].includes(event.type)) return
    const playing = events.findIndex((later, at) =>
      at > index && later.type === 'playing')
    if (playing !== -1 && advances(playing)) tapPlay = true
  })
  // Seek: seeking/seeked landing at least 1s from the position
  // before it, then playing again with advancing samples (no
  // stuck spinner). Both directions, as the checklist asks.
  const seekDirections = new Set()
  events.forEach((event, index) => {
    if (!['seeking', 'seeked'].includes(event.type) ||
        event.currentTime === null) return
    const before = events.slice(0, index)
      .filter(prior => prior.currentTime !== null).at(-1)
    if (!before || Math.abs(event.currentTime - before.currentTime) < 1) {
      return
    }
    const playing = events.findIndex((later, at) =>
      at > index && later.type === 'playing')
    if (playing !== -1 && advances(playing)) {
      seekDirections.add(
        event.currentTime > before.currentTime ? 'forward' : 'back')
    }
  })
  // Visibility: hidden, then visible, then a sane state: either
  // explicitly paused, or unpaused samples advancing (a frozen
  // frame behind a playing flag does not count).
  let backgroundForeground = false
  events.forEach((event, index) => {
    const hidden = event.type === 'visibilitychange' &&
      event.visibilityState === 'hidden'
    if (!hidden) return
    const visible = events.findIndex((later, at) => at > index &&
      later.type === 'visibilitychange' &&
      later.visibilityState === 'visible')
    if (visible === -1) return
    if (samplesAfter(visible, true).length || advances(visible)) {
      backgroundForeground = true
    }
  })
  // Fullscreen both ways plus an orientation flip (event, or a
  // resize swapping which side is longer); quality and caption
  // changes both named. Render/reachability stay human.
  const fullscreenSeen = new Set(events
    .filter(event => event.type === 'fullscreenchange' &&
      event.fullscreen !== null)
    .map(event => event.fullscreen))
  const sized = events.filter(event =>
    event.innerWidth !== null && event.innerHeight !== null)
  const rotated = events.some(event =>
    event.type === 'orientationchange') ||
    (sized.some(event => event.innerWidth > event.innerHeight) &&
      sized.some(event => event.innerHeight > event.innerWidth))
  const detected = {
    'manual:tap-play': tapPlay,
    'manual:seek': seekDirections.has('forward') &&
      seekDirections.has('back'),
    'manual:quality-caption':
      events.some(event => ['qualitychange', 'trackchange',
        'variantchange'].includes(event.type)) &&
      events.some(event => ['captionchange', 'cuechange',
        'texttrackchange'].includes(event.type)),
    'manual:fullscreen-rotate':
      fullscreenSeen.has(true) && fullscreenSeen.has(false) && rotated,
    'manual:background-foreground': backgroundForeground
  }
  return {
    passed: false,
    status: 'manual-pending',
    eventCount: events.length,
    ...(truncated ? { truncated: true } : {}),
    detected,
    // Always every item, detected or not: detection supports the
    // human record, it does not discharge it.
    stillManual: [...INTERACTION_MANUAL_IDS],
    note: 'detected event shapes are supporting evidence only; ' +
      'audible audio, rendered captions, reachable controls, ' +
      'and a non-frozen frame remain human checks on the phone'
  }
}

export async function compareLoads(
  { newUrl, oldUrl, runs = 5, head = null, fetchImpl = fetch,
    interactionEvidence = null }) {
  // Summarized before any fetch so a malformed evidence file
  // fails the run instead of riding along unexamined; the
  // summary itself never touches verdict/warnings below.
  const evidenceSummary = interactionEvidence === null
    ? null : summarizeInteractionEvidence(interactionEvidence)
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
    // A query can make the server hand back a different (lighter)
    // build than the plain URL serves, and the report strips
    // queries, so the evidence would read as the plain build.
    if (parsed.search) {
      throw new Error(`${label} must not carry a ?query; ` +
        'the report records origin + pathname only, so a query ' +
        'build would read as the plain one')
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
      // localhost, 127.0.0.1, 0.0.0.0, and [::1] on the same
      // port are the same server wearing four names, and a
      // trailing-dot host is the same host (localhost. included,
      // so the dot comes off before the loopback check):
      // comparing a build against itself across those spellings
      // evaded the same-build warning and read as a merely
      // different-origin pair with a clean verdict.
      const bareHost = parsed.hostname.replace(/\.$/, '')
      const host = ['localhost', '127.0.0.1', '0.0.0.0', '[::1]']
        .includes(bareHost) ? 'loopback' : bareHost
      const origin = `${parsed.protocol}//${host}` +
        (parsed.port ? `:${parsed.port}` : '')
      // A doubled slash reaches the same directory on a static
      // server, so identity collapses it before comparing.
      return origin + path.replace(/\/{2,}/g, '/')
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
  // A redirect to another origin, or to another path on the same
  // origin, means the numbers describe the redirect target, not
  // the requested build; sameOrigin above is computed from the
  // requested URLs and would hide both. identity() normalizes
  // trailing slash and index.html, so /dist -> /dist/ stays clean.
  const redirected = [['new', newUrl], ['old', oldUrl]].some(
    ([label, url]) => summary[label].runs.some(run =>
      identity(run.finalUrl) !== identity(url) ||
      run.queryRedirect || run.redirectedAssetCount > 0))
  const externalAssets = ['new', 'old'].some(label =>
    summary[label].runs.some(run => run.externalAssetCount > 0))
  const unmeasuredAssets = ['new', 'old'].some(label =>
    summary[label].runs.some(run => run.unmeasuredAssetCount > 0))
  const baseHref = ['new', 'old'].some(label =>
    summary[label].runs.some(run => run.baseHref))
  const metaRefresh = ['new', 'old'].some(label =>
    summary[label].runs.some(run => run.metaRefresh))
  const dynamicLoads = ['new', 'old'].some(label =>
    summary[label].runs.some(run => run.dynamicLoadCount > 0))
  // Identical bytes under two URLs are one build compared
  // against itself, whatever the paths or hosts say: the
  // same-build identity check only catches the same address,
  // not a copy of the dist served elsewhere.
  const fingerprints = label =>
    new Set(summary[label].runs.map(run => run.contentFingerprint))
  const identicalContent = !summary.new.failures.length &&
    !summary.old.failures.length &&
    summary.new.runs.every(run => run.assetCount > 0) &&
    summary.old.runs.every(run => run.assetCount > 0) &&
    fingerprints('new').size === 1 && fingerprints('old').size === 1 &&
    [...fingerprints('new')][0] === [...fingerprints('old')][0]
  // One dummy asset (or a stub wasm) added to a copy of the other
  // build breaks the identical fingerprint while changing
  // nothing measured: if every asset hash of one side appears in
  // the other, it is that build plus decoration, not a new build
  // that happens to share a vendor chunk.
  const containsAll = (big, small) => {
    const counts = new Map()
    for (const hash of big) counts.set(hash, (counts.get(hash) ?? 0) + 1)
    return small.every(hash => {
      const left = counts.get(hash) ?? 0
      if (!left) return false
      counts.set(hash, left - 1)
      return true
    })
  }
  const copyPlusDecoration = !summary.new.failures.length &&
    !summary.old.failures.length &&
    summary.new.runs[0].assetCount > 0 &&
    summary.old.runs[0].assetCount > 0 &&
    (containsAll(summary.new.runs[0].assetSha256,
      summary.old.runs[0].assetSha256) ||
     containsAll(summary.old.runs[0].assetSha256,
      summary.new.runs[0].assetSha256))
  const sameContent = identicalContent || copyPlusDecoration
  const anyFailures = summary.new.failures.length > 0 ||
    summary.old.failures.length > 0
  const assetIssue = ['new', 'old'].some(label =>
    summary[label].runs.some(
      run => run.assetCount === 0 || run.assetsTruncated))
  // The new build is the Rust dist: a run naming no wasm asset is
  // a broken or JS-only shell whose byte total understates the
  // build the gate is about, however clean its fetches look. The
  // old build legitimately ships no wasm, so only `new` is held.
  const newNoWasm = summary.new.runs.some(run =>
    Math.max(0, ...run.wasmAssets.map(asset => asset.bytes)) <
      MIN_WASM_BYTES)
  // The runbook measures 5 runs; a median of one lucky fetch is
  // an anecdote, so fewer runs cannot earn the clean verdict.
  const tooFewRuns = runs < 5
  // The verdict string itself must carry the warnings: a reader
  // (or script) that checks only verdict/passed must not see the
  // clean measured-manual-pending beside a same-build comparison,
  // a redirect, uncounted external assets, a mid-run content
  // change, an understated asset set, or no commit stamp. The
  // different-origin pair is the normal runbook shape and stays
  // in its warning field without renaming the verdict.
  const hasWarnings = sameBuild || sameContent || contentChanged ||
    redirected || externalAssets || unmeasuredAssets || baseHref ||
    metaRefresh || dynamicLoads || assetIssue || newNoWasm ||
    tooFewRuns || !head
  return {
    schemaVersion: 1,
    kind: 'opentubex-gate-load-comparison',
    generatedAt: new Date().toISOString(),
    // A measurement is evidence for the gate, never the gate itself.
    passed: false,
    verdict: anyFailures
      ? 'measured-with-failures-manual-pending'
      : hasWarnings
        ? 'measured-with-warnings-manual-pending'
        : 'measured-manual-pending',
    caveat: 'Node fetch from this machine: HTML + same-origin assets ' +
      'named in the initial HTML or its Link header only (lazy ' +
      'chunks, fonts, and CSS ' +
      'url() assets named inside fetched JS/CSS are flagged as ' +
      'unmeasured, and computed loads in inline, handler, or fetched ' +
      'scripts ' +
      'are flagged as dynamic, neither counted), decoded bytes (fetch ' +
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
      redirectWarning: 'a build (or one of its assets) redirected ' +
        'to a different origin or path than requested: the numbers ' +
        'describe the redirect target, not the requested URL'
    } : {}),
    ...(externalAssets ? {
      externalWarning: 'a build loads cross-origin assets that ' +
        'are not counted in its byte total (see ' +
        'externalAssetCount per run): its total understates it ' +
        'against a self-contained build'
    } : {}),
    ...(unmeasuredAssets ? {
      unmeasuredWarning: 'a build names same-origin load ' +
        'references inside its fetched JS/CSS that the initial ' +
        'HTML never named (lazy chunks, CSS url() assets; see ' +
        'unmeasuredAssetCount per run): their bytes are not in ' +
        'its total, so the total understates that build'
    } : {}),
    ...(baseHref ? {
      baseWarning: 'a build ships a <base href>: relative ' +
        'references were resolved against the page URL, not the ' +
        'base, so the measured asset set may be the wrong files'
    } : {}),
    ...(metaRefresh ? {
      refreshWarning: 'a build ships a meta refresh or Refresh ' +
        'header: the phone browser navigates away from the measured ' +
        'page, so the numbers describe a shell it leaves, not the ' +
        'build it runs'
    } : {}),
    ...(dynamicLoads ? {
      dynamicWarning: 'a build script (inline, handler, or fetched) ' +
        'loads through a computed address (template/concatenated ' +
        'import, import/worker/worklet or element src/href from a ' +
        'variable; see ' +
        'dynamicLoadCount per run): that ' +
        'load names no file this script can count, so the total ' +
        'understates that build'
    } : {}),
    ...(sameContent ? {
      sameContentWarning: 'new and old served identical bytes, ' +
        'or one contains every asset of the other (a copy plus ' +
        'decoration): this compares a build against itself and ' +
        'proves nothing'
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
    ...(assetIssue ? {
      assetWarning: 'at least one run found zero assets or hit the ' +
        `${MAX_ASSETS}-asset cap: its byte total understates that build`
    } : {}),
    ...(newNoWasm ? {
      wasmWarning: 'the new build named no real .wasm asset in ' +
        `at least one run (none, or only stub-sized under ` +
        `${MIN_WASM_BYTES} bytes): a Rust dist without its wasm ` +
        'is a broken or JS-only shell, and its byte total ' +
        'understates the build'
    } : {}),
    ...(tooFewRuns ? {
      runsWarning: `only ${runs} run(s): the runbook measures 5, ` +
        'and a median of fewer is not gate evidence'
    } : {}),
    ...(evidenceSummary ? { interactionEvidence: evidenceSummary } : {}),
    newUrl: reportUrl(newUrl), oldUrl: reportUrl(oldUrl), runs,
    ...summary,
    deltaMedianTotalMs: summary.new.medianTotalMs - summary.old.medianTotalMs,
    deltaMedianTotalBytes: summary.new.medianTotalBytes - summary.old.medianTotalBytes
  }
}

const USAGE = 'usage: gate-measure.mjs --new <url> --old <url> ' +
  '[--runs 5] [--out file.json] [--head <git-sha>] ' +
  '[--evidence phone-events.json]'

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
    if (!['new', 'old', 'runs', 'out', 'head', 'evidence']
      .includes(argv[i].slice(2))) {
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
    let interactionEvidence = null
    if (args.evidence) {
      const text = await readFile(args.evidence, 'utf8')
      if (text.length > 1024 * 1024) {
        throw new Error('--evidence file exceeds 1 MB')
      }
      try { interactionEvidence = JSON.parse(text) } catch {
        throw new Error('--evidence file is not valid JSON')
      }
    }
    const report = await compareLoads({
      newUrl: args.new, oldUrl: args.old,
      runs: args.runs === undefined ? 5 : Number(args.runs),
      head: args.head ?? null,
      interactionEvidence
    })
    const json = JSON.stringify(report, null, 2)
    console.log(json)
    // Never overwrite an earlier report: rerunning until a clean
    // verdict replaces a warned one is cherry-picking with the
    // evidence file as the eraser. Keep or rename the old file.
    if (args.out) {
      await writeFile(args.out, json + '\n', { flag: 'wx' })
    }
    // Exit status carries the verdict too: a script that checks
    // only $? must not read a warned or failed measurement as
    // success. The JSON above is still written either way.
    if (report.verdict !== 'measured-manual-pending') process.exitCode = 1
  } catch (error) {
    console.error(`gate-measure: ${error.message}`)
    process.exitCode = 2
  }
}
