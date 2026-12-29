// Same-origin external-platform relay for the plain web build.
//
// Three platforms cannot be fetched from a browser origin
// (verified 27 Dec 2026):
// - SoundCloud's api-v2 requires the web app's client_id and
//   sends no CORS headers, so the browser fetch is rejected
//   outright even with a valid ID. The Tauri shell scrapes the
//   ID itself (rust/shell/src/soundcloud.rs); this Worker
//   scrapes it server-side and forwards the planned api-v2 GET.
// - Bilibili's APIs answer a foreign Origin with 403 and no
//   CORS headers. The shell proxy (rust/shell/src/
//   bilibili_proxy.rs) and this Worker forward the GET with no
//   origin at all, which Bilibili answers normally.
// - Odysee's public JSON-RPC proxy sends
//   Access-Control-Allow-Origin on the POST answer but not on
//   the preflight, so the browser blocks the application/json
//   POST before it is sent. This Worker forwards it.
//
// - Rumble pages present a bot challenge and no CORS headers,
//   so browsing needs the shell session; its oEmbed endpoint
//   answers server-side and names the embed ID, so playback of
//   a known watch page relays through here. Bilibili bans
//   Cloudflare Worker egress IPs (412 risk control, verified
//   27 Dec 2026), so since 27 Dec 2026 the app sends Bilibili
//   to a small PHP proxy on the nazuaf.com hosting instead
//   (relay/bilibili-proxy-snippet.php); the /bilibili-api route
//   below is no longer called by the app.
//
// The other platform-menu APIs (Twitch GraphQL, Dailymotion,
// media.ccc.de, PeerTube/SepiaSearch, Odysee lighthouse) send
// CORS headers and are fetched directly. Dailymotion playback
// is the exception: its embed needs the site owner's Player ID
// (403 without one, verified 28 Dec 2026), so the app plays
// the HLS master a small proxy on the nazuaf.com hosting
// fetches (relay/dailymotion-proxy-snippet.php; the manifest
// director refuses this Worker's egress), with variant
// playlists rewritten to the /dailymotion-stream route below
// because dmcdn sends no CORS headers.
//
// Deployed as Worker `yt-uji-external-relay` on the routes
// `yt-uji.nazuaf.com/soundcloud-api/*`,
// `yt-uji.nazuaf.com/bilibili-api/*`,
// `yt-uji.nazuaf.com/bilibili-stream`,
// `yt-uji.nazuaf.com/odysee-api/*`,
// `yt-uji.nazuaf.com/rumble-api/*`, and
// `yt-uji.nazuaf.com/dailymotion-stream` (Cloudflare free tier).
// Deploy with every route listed: `wrangler deploy
// external-relay.js --name yt-uji-external-relay
// --compatibility-date 2026-11-24` plus one `--route` per
// pattern above, or wrangler drops the unlisted routes
// (learned 28 Dec 2026, restored the same minute).
// A web deployment without this relay answers the app's relay
// paths with its own static 404, which the app names honestly
// instead of pretending the platform answered.
//
// Safety mirrors the shell: only the hosts, paths, and methods
// the app plans are forwarded, bodies are size-capped, no
// cookies are sent or forwarded, and the SoundCloud client ID
// never appears in a response this Worker builds.

const MAX_API_BYTES = 16 * 1024 * 1024
const USER_AGENT =
  'Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0 Safari/537.36'

function jsonError(status, message) {
  return new Response(JSON.stringify({ errors: [{ error_message: message }] }), {
    status,
    headers: { 'Content-Type': 'application/json' },
  })
}

async function readCapped(response, cap) {
  const text = await response.text()
  if (text.length > cap) throw new Error('response too large')
  return text
}

function passThrough(answer) {
  return new Response(answer.body, {
    status: answer.status,
    headers: {
      'Content-Type': 'application/json',
      'Cache-Control': answer.status === 200 ? 'public, max-age=60' : 'no-store',
    },
  })
}

// --- SoundCloud -------------------------------------------------

const SOUNDCLOUD_API = 'https://api-v2.soundcloud.com'
const SOUNDCLOUD_HOME = 'https://soundcloud.com/'
const CLIENT_ID_TTL_MS = 12 * 60 * 60 * 1000
const MAX_HOME_BYTES = 2 * 1024 * 1024
const MAX_SCRIPT_BYTES = 8 * 1024 * 1024
const MAX_SCRIPTS = 32

// The api-v2 paths the app plans (trending, search, channel,
// playlist, track, resolve, plus the custom player's related
// tracks, timestamped comments, and transcoding stream
// endpoints); anything else is not relayed.
const SOUNDCLOUD_PATH =
  /^\/(mixed-selections|search\/(tracks|users|playlists)|users\/\d+(\/(tracks|playlists))?|playlists\/\d+|tracks\/\d+(\/(related|comments))?|resolve|media\/soundcloud:tracks:\d+\/[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}\/stream\/(hls|progressive))$/

let cachedClientId = null
let cachedAt = 0

async function scrapeClientId() {
  const home = await fetch(SOUNDCLOUD_HOME, {
    headers: { 'User-Agent': USER_AGENT },
    redirect: 'follow',
  })
  if (!home.ok) throw new Error('home page fetch failed')
  const html = await readCapped(home, MAX_HOME_BYTES)
  const scripts = [
    ...html.matchAll(/https:\/\/a-v2\.sndcdn\.com\/assets\/[A-Za-z0-9._-]+\.js/g),
  ].map((match) => match[0])
  // The ID sits in a late app bundle, as in soundcloud.js.
  for (const script of scripts.slice(-MAX_SCRIPTS).reverse()) {
    const response = await fetch(script, {
      headers: { 'User-Agent': USER_AGENT },
    })
    if (!response.ok) continue
    const body = await readCapped(response, MAX_SCRIPT_BYTES)
    const match =
      body.match(/client_id[:=]"([A-Za-z0-9]{32})"/) ??
      body.match(/"client_id":"([A-Za-z0-9]{32})"/)
    if (match) return match[1]
  }
  throw new Error('client ID not found')
}

async function clientId(rejected) {
  const fresh = Date.now() - cachedAt < CLIENT_ID_TTL_MS
  if (cachedClientId && fresh && cachedClientId !== rejected) {
    return cachedClientId
  }
  cachedClientId = await scrapeClientId()
  cachedAt = Date.now()
  return cachedClientId
}

async function soundcloudGet(path, search, rejected) {
  const id = await clientId(rejected)
  const params = new URLSearchParams(search)
  params.delete('client_id')
  params.set('client_id', id)
  const response = await fetch(`${SOUNDCLOUD_API}${path}?${params}`, {
    headers: { 'User-Agent': USER_AGENT, Accept: 'application/json' },
  })
  const body = await readCapped(response, MAX_API_BYTES)
  return { status: response.status, body, id }
}

async function soundcloud(request, url) {
  const path = url.pathname.slice('/soundcloud-api'.length)
  if (request.method !== 'GET' || !SOUNDCLOUD_PATH.test(path)) {
    return jsonError(404, 'not relayed')
  }
  let answer = await soundcloudGet(path, url.search, null)
  if (answer.status === 401 || answer.status === 403) {
    // The cached ID was rejected; scrape once more, like api()
    // in soundcloud.js.
    answer = await soundcloudGet(path, url.search, answer.id)
  }
  return passThrough(answer)
}

// --- Bilibili ---------------------------------------------------

// The three API hosts the shell proxy allowlists.
const BILIBILI_HOSTS = new Set([
  'api.bilibili.com',
  'api.live.bilibili.com',
  'app.bilibili.com',
])
const MAX_BILIBILI_BYTES = 8 * 1024 * 1024

async function bilibili(request, url) {
  const rest = url.pathname.slice('/bilibili-api/'.length)
  const slash = rest.indexOf('/')
  const host = slash === -1 ? rest : rest.slice(0, slash)
  const path = slash === -1 ? '/' : rest.slice(slash)
  if (request.method !== 'GET' || !BILIBILI_HOSTS.has(host)) {
    return jsonError(404, 'not relayed')
  }
  // No Origin and no Referer, like the shell proxy: Bilibili
  // rejects a foreign origin and answers a bare GET normally.
  const response = await fetch(`https://${host}${path}${url.search}`, {
    headers: {
      'User-Agent': USER_AGENT,
      Accept: 'application/json',
      Referer: 'https://www.bilibili.com/',
      'Accept-Language': 'zh-CN,zh;q=0.9,en;q=0.8',
    },
    redirect: 'manual',
  })
  const body = await readCapped(response, MAX_BILIBILI_BYTES)
  return passThrough({ status: response.status, body })
}

// --- Bilibili stream --------------------------------------------

// The progressive MP4 the playurl API names lives on a CDN
// that answers 403 unless the request carries a bilibili.com
// referer, which a browser cannot forge (and the external
// player iframe shows a warning screen instead of many
// videos). This route forwards the stream server-side with
// that referer and passes Range through for seeking. Only
// Bilibili CDN hosts and .mp4 paths are relayed, plus the
// player's poster image on hdslb: a <video poster> fetch
// carries the page's referer, which hdslb answers 403
// (verified 27 Dec 2026), so the poster rides this route too.
async function bilibiliStream(request, url) {
  const target = url.searchParams.get('url') ?? ''
  let parsed
  try {
    parsed = new URL(target)
  } catch {
    return jsonError(404, 'not relayed')
  }
  const host = parsed.hostname
  const cdn =
    host.endsWith('.bilivideo.com') ||
    (host.startsWith('upos-') && host.endsWith('.akamaized.net'))
  const poster =
    host.endsWith('.hdslb.com') &&
    /\.(?:jpg|jpeg|png|webp)$/.test(parsed.pathname)
  if (
    request.method !== 'GET' ||
    url.pathname !== '/bilibili-stream' ||
    parsed.protocol !== 'https:' ||
    (!(cdn && parsed.pathname.endsWith('.mp4')) && !poster)
  ) {
    return jsonError(404, 'not relayed')
  }
  const headers = {
    'User-Agent': USER_AGENT,
    Referer: 'https://www.bilibili.com/',
  }
  const range = request.headers.get('Range')
  if (range) headers.Range = range
  const response = await fetch(parsed, { headers, redirect: 'follow' })
  const out = new Headers()
  for (const name of [
    'Content-Type',
    'Content-Length',
    'Content-Range',
    'Accept-Ranges',
  ]) {
    const value = response.headers.get(name)
    if (value) out.set(name, value)
  }
  out.set(
    'Cache-Control',
    poster && response.status === 200 ? 'public, max-age=86400' : 'no-store',
  )
  return new Response(response.body, { status: response.status, headers: out })
}

// --- Odysee -----------------------------------------------------

const ODYSEE_METHODS = new Set(['claim_search', 'resolve'])
const MAX_ODYSEE_BODY_BYTES = 1024 * 1024

async function odysee(request, url) {
  const method = url.searchParams.get('m')
  if (
    request.method !== 'POST' ||
    url.pathname !== '/odysee-api/proxy' ||
    !ODYSEE_METHODS.has(method)
  ) {
    return jsonError(404, 'not relayed')
  }
  const body = await readCapped(request, MAX_ODYSEE_BODY_BYTES)
  const response = await fetch(
    `https://api.na-backend.odysee.com/api/v1/proxy?m=${method}`,
    {
      method: 'POST',
      headers: { 'User-Agent': USER_AGENT, 'Content-Type': 'application/json' },
      body,
    },
  )
  const answer = await readCapped(response, MAX_API_BYTES)
  return passThrough({ status: response.status, body: answer })
}

// --- Rumble oEmbed ----------------------------------------------

async function rumble(request, url) {
  const target = url.searchParams.get('url') ?? ''
  let parsed
  try {
    parsed = new URL(target)
  } catch {
    return jsonError(404, 'not relayed')
  }
  const slug = parsed.pathname.slice(1)
  if (
    request.method !== 'GET' ||
    url.pathname !== '/rumble-api/oembed' ||
    parsed.protocol !== 'https:' ||
    (parsed.hostname !== 'rumble.com' && parsed.hostname !== 'www.rumble.com') ||
    !slug.startsWith('v') ||
    !slug.endsWith('.html') ||
    slug.includes('/')
  ) {
    return jsonError(404, 'not relayed')
  }
  const response = await fetch(
    `https://rumble.com/api/Media/oembed.json?url=${encodeURIComponent(
      `https://rumble.com${parsed.pathname}`,
    )}`,
    { headers: { 'User-Agent': USER_AGENT, Accept: 'application/json' } },
  )
  const body = await readCapped(response, MAX_API_BYTES)
  return passThrough({ status: response.status, body })
}

// --- Dailymotion stream -----------------------------------------

// Variant playlists and fMP4 segments on dmcdn answer any
// client but send no CORS headers, so the browser player
// cannot fetch them cross-origin. This route forwards them
// same-origin: playlists get their relative segment names
// rewritten back through here, segments pass Range through
// for seeking. Only dmcdn hosts and media paths are relayed.
async function dailymotionStream(request, url) {
  const target = url.searchParams.get('url') ?? ''
  let parsed
  try {
    parsed = new URL(target)
  } catch {
    return jsonError(404, 'not relayed')
  }
  const playlist = parsed.pathname.endsWith('.m3u8')
  if (
    request.method !== 'GET' ||
    url.pathname !== '/dailymotion-stream' ||
    parsed.protocol !== 'https:' ||
    !parsed.hostname.endsWith('.dmcdn.net') ||
    !(playlist || /\.(?:m4s|mp4)$/.test(parsed.pathname))
  ) {
    return jsonError(404, 'not relayed')
  }
  const headers = {
    'User-Agent': USER_AGENT,
    Referer: 'https://www.dailymotion.com/',
  }
  const range = request.headers.get('Range')
  if (range && !playlist) headers.Range = range
  const response = await fetch(parsed, { headers, redirect: 'follow' })
  if (!playlist) {
    const out = new Headers()
    for (const name of [
      'Content-Type',
      'Content-Length',
      'Content-Range',
      'Accept-Ranges',
    ]) {
      const value = response.headers.get(name)
      if (value) out.set(name, value)
    }
    out.set('Cache-Control', 'no-store')
    return new Response(response.body, { status: response.status, headers: out })
  }
  const text = await readCapped(response, MAX_API_BYTES)
  const relay = (value) => {
    const absolute = new URL(value, parsed)
    return absolute.hostname.endsWith('.dmcdn.net')
      ? `/dailymotion-stream?url=${encodeURIComponent(absolute)}`
      : value
  }
  const body = text
    .split('\n')
    .map((line) => {
      const trimmed = line.trim()
      if (!trimmed) return line
      if (trimmed.startsWith('#')) {
        return line.replace(/URI="([^"]+)"/, (_, uri) => `URI="${relay(uri)}"`)
      }
      return relay(trimmed)
    })
    .join('\n')
  return new Response(body, {
    status: response.status,
    headers: {
      'Content-Type': 'application/vnd.apple.mpegurl',
      'Cache-Control': 'no-store',
    },
  })
}

export default {
  async fetch(request) {
    const url = new URL(request.url)
    try {
      if (url.pathname.startsWith('/soundcloud-api/')) {
        return await soundcloud(request, url)
      }
      if (url.pathname.startsWith('/bilibili-api/')) {
        return await bilibili(request, url)
      }
      if (url.pathname === '/bilibili-stream') {
        return await bilibiliStream(request, url)
      }
      if (url.pathname.startsWith('/odysee-api/')) {
        return await odysee(request, url)
      }
      if (url.pathname.startsWith('/rumble-api/')) {
        return await rumble(request, url)
      }
      if (url.pathname === '/dailymotion-stream') {
        return await dailymotionStream(request, url)
      }
      return jsonError(404, 'not found')
    } catch {
      return jsonError(502, 'external relay failed')
    }
  },
}
