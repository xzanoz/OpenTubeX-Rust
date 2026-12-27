// Same-origin SoundCloud relay for the plain web build.
//
// SoundCloud's api-v2 requires the web app's client_id and sends
// no CORS headers, so a browser fetch to it is rejected outright
// (verified 27 Dec 2026: HTTP 200 with a valid client_id still
// carries no Access-Control-Allow-Origin). The Tauri shell
// scrapes the ID itself (rust/shell/src/soundcloud.rs); this
// Worker is the web host's half of the same job: it scrapes the
// ID server-side, forwards the planned api-v2 GET, and passes
// the JSON answer back same-origin, where the app's
// soundcloud_relay_url / soundcloud_relay_document read it.
//
// Deployed as Worker `yt-uji-soundcloud-relay` on the route
// `yt-uji.nazuaf.com/soundcloud-api/*` (Cloudflare free tier).
// A web deployment without this relay answers the app's relay
// path with its own static 404, which the app names honestly
// instead of pretending SoundCloud answered.
//
// Safety mirrors the shell scrape: only the api-v2 paths the app
// plans are forwarded, only https SoundCloud page/script hosts
// are read for the ID, bodies are size-capped, no cookies are
// sent or forwarded, and the client ID never appears in a
// response this Worker builds.

const API_ORIGIN = 'https://api-v2.soundcloud.com'
const HOME_URL = 'https://soundcloud.com/'
const PREFIX = '/soundcloud-api'
const CLIENT_ID_TTL_MS = 12 * 60 * 60 * 1000
const MAX_HOME_BYTES = 2 * 1024 * 1024
const MAX_SCRIPT_BYTES = 8 * 1024 * 1024
const MAX_SCRIPTS = 32
const MAX_API_BYTES = 16 * 1024 * 1024
const USER_AGENT =
  'Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0 Safari/537.36'

// The api-v2 paths the app plans (trending, search, channel,
// playlist, track, resolve); anything else is not relayed.
const ALLOWED_PATH =
  /^\/(mixed-selections|search\/(tracks|users|playlists)|users\/\d+(\/(tracks|playlists))?|playlists\/\d+|tracks\/\d+|resolve)$/

let cachedClientId = null
let cachedAt = 0

async function readCapped(response, cap) {
  const text = await response.text()
  if (text.length > cap) throw new Error('response too large')
  return text
}

async function scrapeClientId() {
  const home = await fetch(HOME_URL, {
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

async function apiGet(path, search, rejected) {
  const id = await clientId(rejected)
  const params = new URLSearchParams(search)
  params.delete('client_id')
  params.set('client_id', id)
  const response = await fetch(`${API_ORIGIN}${path}?${params}`, {
    headers: { 'User-Agent': USER_AGENT, Accept: 'application/json' },
  })
  const body = await readCapped(response, MAX_API_BYTES)
  return { status: response.status, body, id }
}

function jsonError(status, message) {
  return new Response(JSON.stringify({ errors: [{ error_message: message }] }), {
    status,
    headers: { 'Content-Type': 'application/json' },
  })
}

export default {
  async fetch(request) {
    const url = new URL(request.url)
    if (request.method !== 'GET' || !url.pathname.startsWith(`${PREFIX}/`)) {
      return jsonError(404, 'not found')
    }
    const path = url.pathname.slice(PREFIX.length)
    if (!ALLOWED_PATH.test(path)) {
      return jsonError(404, 'not relayed')
    }
    try {
      let answer = await apiGet(path, url.search, null)
      if (answer.status === 401 || answer.status === 403) {
        // The cached ID was rejected; scrape once more, like
        // api() in soundcloud.js.
        answer = await apiGet(path, url.search, answer.id)
      }
      return new Response(answer.body, {
        status: answer.status,
        headers: {
          'Content-Type': 'application/json',
          'Cache-Control':
            answer.status === 200 ? 'public, max-age=60' : 'no-store',
        },
      })
    } catch {
      return jsonError(502, 'SoundCloud relay failed')
    }
  },
}
