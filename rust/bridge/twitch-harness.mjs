// Anonymous live harness for the external/Twitch fetch path.
//
// The Rust app does not use a Twitch library: `external_fetch_requests`
// in rust/crates/opentubex-web/src/data.rs builds plain POST specs for
// https://gql.twitch.tv/gql (Client-ID + Content-Type headers only, no
// account token) and app.rs sends them with browser fetch,
// credentials: 'omit'. This harness replays those exact specs in Node
// (global fetch, no dependencies, no account, no cookies) and reports
// status, item counts, and which fields came back. Client-ID values,
// tokens, and cookies are never printed; there is no token to print.
//
//   node rust/bridge/twitch-harness.mjs [--login <login>]
//     [--category <slug>] [--search <query>] [--clips]
//     [--help] [--dry-run]
//
// Default run: the Twitch home plan (top streams via the TV client,
// top games via the website client), then the channel plan for the
// first stream's broadcaster (or --login). --category/--search add
// those plans from data.rs. Behind a proxy that Node must honor, run
// with NODE_USE_ENV_PROXY=1 (Node 24+); the app itself relies on the
// browser/shell transport for that.
//
// Exit code 0 only when every request answers HTTP 200 with no
// GraphQL errors, the home lists are non-empty, and the channel
// plan ran and found its channel. Failures (blocked network,
// integrity wall, schema drift) are reported as-is. The report
// is fetch-tier evidence: passed stays false however clean it is.
//
// checkChannelLoadMore below is the channel videos/clips load-more
// page (cursor from the previous page), exported for the offline
// test in twitch-harness.test.mjs; the CLI run above does not chain
// it yet. It is fetch-tier evidence only: tier "fetch" and passed
// false however clean the page, like external-trending-live.mjs;
// render and playback stay manual-pending.

const GQL_URL = 'https://gql.twitch.tv/gql'
// Public client IDs, copied from twitch_gql_request in data.rs: the
// website client reads signed-out data, the TV client the lists that
// need no integrity token. Neither is an account credential.
const CLIENT_IDS = {
  tv: 'ue6666qo983tsx6so1t0vnawi233wa',
  web: 'kimne78kx3ncx6brgo4mv6wki5h1ko'
}

// Field sets copied verbatim from data.rs (TWITCH_*_FIELDS).
const CHANNEL_FIELDS =
  'id login displayName profileImageURL(width: 300) bannerImageURL description followers { totalCount }'
const VIDEO_FIELDS =
  'id title publishedAt createdAt lengthSeconds viewCount previewThumbnailURL(width: 640, height: 360) game { displayName slug }'
const CLIP_FIELDS =
  'slug title createdAt durationSeconds viewCount thumbnailURL(width: 480, height: 272) game { displayName slug }'
const STREAM_FIELDS =
  'id title createdAt viewersCount previewImageURL(width: 640, height: 360) game { displayName slug } archiveVideo { id }'
const CATEGORY_FIELDS =
  'slug displayName viewersCount boxArtURL(width: 285, height: 380)'
const BROADCASTER_FIELDS = 'id login displayName profileImageURL(width: 70)'

function gqlRequest(name, query, variables, tvClient) {
  return {
    name,
    client: tvClient ? 'tv' : 'web',
    url: GQL_URL,
    headers: {
      'Client-ID': tvClient ? CLIENT_IDS.tv : CLIENT_IDS.web,
      'Content-Type': 'application/json'
    },
    body: { query, variables }
  }
}

// The plans below mirror external_fetch_requests in data.rs.
const homeStreams = () =>
  gqlRequest(
    'home-streams',
    `query { streams(first: 30) { edges { node { ${STREAM_FIELDS} broadcaster { ${BROADCASTER_FIELDS} } } } } }`,
    {},
    true
  )
const homeGames = () =>
  gqlRequest(
    'home-games',
    `query { games(first: 100) { edges { node { ${CATEGORY_FIELDS} } } } }`,
    {},
    false
  )
const channel = (login, clips = false) =>
  gqlRequest(
    `channel:${login}`,
    clips
      ? `query($id: ID, $login: String) { user(id: $id, login: $login) { ${CHANNEL_FIELDS} clips(first: 30, criteria: { period: ALL_TIME, sort: VIEWS_DESC }) { edges { node { ${CLIP_FIELDS} } } } } }`
      : `query($id: ID, $login: String) { user(id: $id, login: $login) { ${CHANNEL_FIELDS} stream { ${STREAM_FIELDS} } videos(first: 30, sort: TIME) { edges { node { ${VIDEO_FIELDS} } } } } }`,
    { login },
    true
  )
const category = (slug) =>
  gqlRequest(
    `category:${slug}`,
    `query($slug: String!) { game(slug: $slug) { ${CATEGORY_FIELDS} description followersCount streams(first: 30) { edges { node { ${STREAM_FIELDS} broadcaster { ${BROADCASTER_FIELDS} } } } } } }`,
    { slug },
    true
  )
const search = (query) =>
  gqlRequest(
    'search',
    `query($query: String!) { searchFor(userQuery: $query, platform: "web", target: { index: VOD, limit: 20 }) { videos { items { ${VIDEO_FIELDS} owner { ${BROADCASTER_FIELDS} } } } } }`,
    { query },
    true
  )

// Load-more cursor rules mirrored from twitch_platform.rs in
// opentubex-core: CURSOR_PATTERN (is_valid_cursor), PAGE_FIELDS,
// tab_fields, and next_cursor (only pageInfo.hasNextPage === true
// and a valid last-edge cursor continue; anything else is the
// last page).
export const isValidCursor = (cursor) =>
  typeof cursor === 'string' &&
  cursor.length >= 1 &&
  cursor.length <= 300 &&
  /^[\w|:=+/.-]+$/.test(cursor)

export function nextCursor (connection) {
  if (connection?.pageInfo?.hasNextPage !== true) return null
  const last = connection.edges?.at(-1)?.cursor
  return isValidCursor(last) ? last : null
}

// tab_fields with a cursor: the next channel videos/clips page,
// cursor sent as a variable, never interpolated into the query.
export function channelLoadMore (login, cursor, clips = false) {
  const list = clips
    ? `clips(first: 30, after: $cursor, criteria: { period: ALL_TIME, sort: VIEWS_DESC }) { pageInfo { hasNextPage } edges { cursor node { ${CLIP_FIELDS} } } }`
    : `videos(first: 30, after: $cursor, sort: TIME) { pageInfo { hasNextPage } edges { cursor node { ${VIDEO_FIELDS} } } }`
  return gqlRequest(
    `channel-load-more:${login}`,
    `query($login: String, $cursor: String) { user(login: $login) { login ${list} } }`,
    { login, cursor },
    true
  )
}

// Only nodes carrying their identity count as items: a page of
// empty nodes is schema drift, not a rendered list. Streams and
// videos carry id, games and clips carry slug.
const MAX_ITEMS = 10_000
const isNodeId = (value) =>
  typeof value === 'string' && /^[A-Za-z0-9][\w-]{0,127}$/.test(value) &&
  !/^(0+|false|null|undefined|none|error)$/i.test(value)
// A node carrying its own error claim is not an item, however
// valid its id: error/errors beside the node, a failure
// status/state, or an ok/success/successful false.
const FAILURE_STATUSES = new Set([
  'error', 'errored', 'failed', 'failure', 'unsuccessful',
  'denied', 'rejected', 'cancelled', 'canceled', 'expired',
  'timeout', 'unauthorized', 'forbidden', 'not-found',
  'pending', 'blocked', 'revoked', 'invalid', 'unavailable',
  'internal-error', 'service-unavailable', 'too-many-requests'
])
const failureStatus = (value) =>
  typeof value === 'string' &&
  FAILURE_STATUSES.has(value.toLowerCase()
    .replace(/[^a-z0-9]+/g, '-').replace(/^-|-$/g, ''))
const hasErrorShape = (obj) =>
  Boolean(obj) && typeof obj === 'object' && !Array.isArray(obj) &&
  (Boolean(obj.error) ||
    (Array.isArray(obj.errors) ? obj.errors.length > 0
      : Boolean(obj.errors)) ||
    obj.ok === false || obj.success === false ||
    obj.successful === false || obj.succeeded === false ||
    failureStatus(obj.status) || failureStatus(obj.state))
const edges = (node) => {
  if (!Array.isArray(node?.edges) || node.edges.length > MAX_ITEMS) {
    return []
  }
  // The same node listed twice is one item of evidence, and
  // a flood of edges is schema drift, not a rendered list.
  const seen = new Set()
  return node.edges.map((e) => e?.node).filter((n) => {
    const id = n?.id ?? n?.slug
    if (!isNodeId(id) || seen.has(id) || hasErrorShape(n)) return false
    seen.add(id)
    return true
  })
}
// Server free text (GraphQL messages, a non-JSON body head,
// sample titles and names) is kept for diagnosis, but anything
// secret-shaped in it is redacted first, as in the desktop
// console recorders. Basic as well as Bearer: an authorization
// pattern alone eats the scheme word and leaves the credential.
const redact = (value) => String(value)
  .replace(/\b(Bearer|Basic)(?:\s*:\s*|\s+)[A-Za-z0-9._~+/=-]+/gi, '$1 [redacted]')
  .replace(/oauth:[A-Za-z0-9_-]+/gi, 'oauth:[redacted]')
  // The shapes the shell redactor in desktop-session.sh
  // already strips: a bare JWT, URL userinfo, an
  // Authorization scheme other than Bearer/Basic (the
  // pattern below would eat only the scheme word and leave
  // the credential), a whole Cookie header (every pair,
  // not only the first; both eat to end of line, since
  // stopping at a quote would expose a quoted secret
  // whose label was eaten), and credential query parameters.
  .replace(/\beyJ[A-Za-z0-9_-]+\.[A-Za-z0-9_-]+\.[A-Za-z0-9_-]+/g,
    '[redacted]')
  // A PEM block is a secret whole: header, body, and an
  // unterminated body alike, never only its first line.
  .replace(/-----BEGIN[^-]*-----[\s\S]*?(?:-----END[^-]*-----|$)/g,
    '[redacted]')
  .replace(/([A-Za-z][A-Za-z0-9+.-]*:\/\/)[^/@\s"]+@/g, '$1[redacted]@')
  .replace(/\b(authorization["' ]*[:=]["' ]*)(?!(?:Bearer|Basic)\b)[^\n\r]*/gi,
    '$1[redacted]')
  .replace(/\b(cookie["' ]*[:=]["' ]*)[^\n\r]*/gi,
    '$1[redacted]')
  .replace(/([?&](?:code|otp|sig|signature|auth|key)=)[^&\s"]+/gi,
    '$1[redacted]')
  // An unquoted passphrase or recovery phrase is spaces
  // and all: eating only its first word leaves the rest.
  // Quoted values are left to the quoted pattern below.
  .replace(/\b(pass(?:word|phrase))(["']?\s*(?:[:=]\s*|(?:is|was)\s+))(?!\s*["'])[^\n\r}]+/gi,
    '$1$2[redacted]')
  .replace(/\b((?:recovery|seed)[-_ ]phrase|mnemonic|private[-_ ]key)(?:["']?\s*(?:[:=]\s*|(?:is|was)\s+)|\s+)(?!\s*["'])[^\n\r}]+/gi,
    '$1 [redacted]')
  // Bare labels too: a device code reported as plain
  // "code:", "key:", "auth:", or "pass:" is still a
  // credential. Word-edged, so author/keyboard survive.
  .replace(/\b(code|key|auth|pass|mnemonic)(["']?\s*(?:[:=]\s*|(?:is|was)\s+))(["'])(?:(?!\3)[\s\S])*?(?:\3|$)/gi,
    '$1$2$3[redacted]$3')
  .replace(/\b(code|key|auth|pass|mnemonic)(["' :=]+(?:(?:is|was)["' :=]+)?)[^\s"',}]+/gi,
    '$1$2[redacted]')
  // A quoted secret value can contain spaces, and an
  // unterminated quote (or one past the kept-text cap)
  // must not leave its later words behind.
  .replace(/\b([\w-]*(?:api[-_ ]?key|client[-_ ]?id|(?:user|device|verification|auth|confirmation|security|recovery|login)[-_ ]?code|one[-_ ]?time[-_ ]?code|(?:recovery|seed)[-_ ]?phrase|secret[-_ ]?key|private[-_ ]?key|token|pass(?:word|wd|phrase|code)|pwd|pin(?:code)?|otp|totp|mfa|authorization|cookie|secret|session|credential|nonce|bearer|jwt|oauth|csrf|xsrf|signature|response)[\w-]*)(["']?\s*(?:[:=]\s*|(?:is|was)\s+))(["'])(?:(?!\3)[\s\S])*?(?:\3|$)/gi,
    '$1$2$3[redacted]$3')
  .replace(/\b([\w-]*(?:api[-_ ]?key|client[-_ ]?id|(?:user|device|verification|auth|confirmation|security|recovery|login)[-_ ]?code|one[-_ ]?time[-_ ]?code|(?:recovery|seed)[-_ ]?phrase|secret[-_ ]?key|private[-_ ]?key|token|pass(?:word|wd|phrase|code)|pwd|pin(?:code)?|otp|totp|mfa|authorization|cookie|secret|session|credential|nonce|bearer|jwt|oauth|csrf|xsrf|signature)[\w-]*)(["' :=]+(?:(?:is|was)["' :=]+)?)[^\s"',}]+/gi,
    '$1$2[redacted]')
// Sample fields are scalars: a string is redacted, a finite
// number kept, and anything else (an object or list a broken
// or hostile answer put in a title/login/count slot, secret
// fields and all) is dropped instead of echoed into the report.
const redactText = (value) =>
  typeof value === 'string'
    ? redact(value.slice(0, 2000)).slice(0, 200)
    : Number.isFinite(value) ? value : null
// Response bodies are read under a cap and refused past it, never
// truncated into a parse (8 MiB, the shell's largest external
// answer cap). Server free text kept in the report is bounded the
// same way: sample fields and GraphQL messages at 200 chars,
// at most 10 messages.
const MAX_BODY_BYTES = 8 * 1024 * 1024
async function readBounded (response) {
  const declared = Number(response.headers?.get?.('content-length'))
  if (declared > MAX_BODY_BYTES) {
    await response.body?.cancel?.().catch(() => {})
    return null
  }
  if (!response.body?.getReader) {
    const text = await response.text()
    return Buffer.byteLength(text) > MAX_BODY_BYTES ? null : text
  }
  const reader = response.body.getReader()
  const chunks = []
  let total = 0
  for (;;) {
    const { done, value } = await reader.read()
    if (done) break
    total += value.length
    if (total > MAX_BODY_BYTES) {
      await reader.cancel().catch(() => {})
      return null
    }
    chunks.push(value)
  }
  return Buffer.concat(chunks).toString('utf8')
}
const present = (obj, keys) => keys.filter((k) => obj?.[k] != null && obj[k] !== '')

function summarize(name, data) {
  if (!data || typeof data !== 'object') return { items: 0 }
  if (name === 'home-streams') {
    const streams = edges(data.streams)
    const first = streams[0]
    return {
      items: streams.length,
      fields: present(first, ['id', 'title', 'viewersCount', 'createdAt', 'previewImageURL']),
      broadcasterFields: present(first?.broadcaster, ['id', 'login', 'displayName']),
      gameFields: present(first?.game, ['displayName', 'slug']),
      sample: first && {
        login: first.broadcaster?.login,
        title: first.title,
        viewersCount: first.viewersCount,
        game: first.game?.displayName
      }
    }
  }
  if (name === 'home-games') {
    const games = edges(data.games)
    return {
      items: games.length,
      fields: present(games[0], ['slug', 'displayName', 'viewersCount', 'boxArtURL']),
      sample: games[0] && {
        slug: games[0].slug,
        displayName: games[0].displayName,
        viewersCount: games[0].viewersCount
      }
    }
  }
  if (name.startsWith('channel:')) {
    const user = data.user
    const videos = edges(user?.videos).length ? edges(user?.videos) : edges(user?.clips)
    return {
      items: videos.length,
      // A channel with no VODs is a valid answer, not a failure:
      // the gate checks the requested channel was found (logins
      // compare case-insensitively), items stays honest.
      found:
        isNodeId(user?.id) && !hasErrorShape(user) &&
        typeof user?.login === 'string' &&
        user.login.toLowerCase() === name.slice('channel:'.length).toLowerCase(),
      fields: present(user, ['id', 'login', 'displayName', 'profileImageURL', 'description']),
      followers: Number.isFinite(user?.followers?.totalCount)
        ? user.followers.totalCount
        : null,
      live: user?.stream != null,
      videoFields: present(videos[0], ['id', 'title', 'publishedAt', 'lengthSeconds', 'viewCount']),
      sample: user && { login: user.login, displayName: user.displayName }
    }
  }
  if (name.startsWith('category:')) {
    const game = data.game
    return {
      items: edges(game?.streams).length,
      found: isNodeId(game?.slug) && !hasErrorShape(game) &&
        game.slug === name.slice('category:'.length),
      fields: present(game, ['slug', 'displayName', 'viewersCount', 'boxArtURL', 'followersCount']),
      sample: game && { slug: game.slug, displayName: game.displayName }
    }
  }
  if (name === 'search') {
    const raw = data.searchFor?.videos?.items
    const seen = new Set()
    const items = Array.isArray(raw) && raw.length <= MAX_ITEMS
      ? raw.filter((item) => {
          if (!isNodeId(item?.id) || seen.has(item.id) ||
              hasErrorShape(item)) return false
          seen.add(item.id)
          return true
        })
      : []
    return {
      items: items.length,
      fields: present(items[0], ['id', 'title', 'viewCount']),
      sample: items[0] && { title: items[0].title, owner: items[0].owner?.login }
    }
  }
  return { items: 0 }
}

async function run(request, fetchImpl = fetch) {
  const started = Date.now()
  try {
    const response = await fetchImpl(request.url, {
      method: 'POST',
      headers: request.headers,
      body: JSON.stringify(request.body),
      credentials: 'omit',
      // Never follow a redirect: the GraphQL body and
      // Client-ID header must not be replayed to another
      // host, and its answer is not Twitch's evidence.
      redirect: 'manual',
      signal: AbortSignal.timeout(30000)
    })
    const text = await readBounded(response)
    if (text === null) {
      return {
        name: request.name,
        client: request.client,
        httpStatus: response.status,
        ms: Date.now() - started,
        items: 0,
        graphqlErrors: [],
        error: 'response too large'
      }
    }
    let doc = null
    try {
      doc = JSON.parse(text)
    } catch {
      // Non-JSON answer (proxy block page, integrity wall): report the
      // status and a short plain-text head, never the whole body.
    }
    const summary = doc
      ? summarize(request.name, doc.data)
      : { items: 0, nonJsonBodyHead: redact(text.slice(0, 200)) }
    if (summary.sample) {
      for (const key of Object.keys(summary.sample)) {
        summary.sample[key] = redactText(summary.sample[key])
      }
    }
    return {
      name: request.name,
      client: request.client,
      httpStatus: response.status,
      ms: Date.now() - started,
      // A malformed errors field is still an error, never a
      // pass, and neither is a singular error beside clean
      // data (on the document or inside its data container).
      graphqlErrors: [
        ...(Array.isArray(doc?.errors) ? doc.errors
          : doc?.errors ? [doc.errors] : []),
        ...(doc?.error ? [doc.error] : []),
        ...(doc?.data?.error ? [doc.data.error] : [])
      ]
        .slice(0, 10)
        .map((e) => redactText(String(e?.message ?? e))),
      ...summary,
      data: doc?.data ?? null
    }
  } catch (error) {
    return {
      name: request.name,
      client: request.client,
      httpStatus: null,
      ms: Date.now() - started,
      items: 0,
      // Name and cause code only: a transport message can
      // carry the request URL and its query.
      error: (() => {
        const name = /^[A-Za-z][A-Za-z0-9]{0,63}$/.test(error?.name ?? '')
          ? error.name : 'Error'
        const code = error?.cause?.code
        return typeof code === 'string' &&
          /^[A-Za-z][A-Za-z0-9_-]{0,63}$/.test(code)
          ? `${name} (${code})` : name
      })()
    }
  }
}

// Exported for the offline test: one request against a mock
// fetch, report fields as main() prints them (data stripped
// there, never printed).
export { run as runRequest }

// One anonymous load-more page. An invalid cursor never reaches
// the network. passed stays false even on a clean page: this is
// fetch-tier evidence only, not a render/playback pass.
export async function checkChannelLoadMore (login, cursor, fetchImpl = fetch, clips = false) {
  const validLogin = typeof login === 'string' &&
    /^[A-Za-z0-9_]{1,25}$/.test(login)
  const base = {
    // An invalid login is never echoed: it could be a pasted
    // credential, and it never reaches the network either.
    name: `channel-load-more:${validLogin ? login : '[redacted]'}`,
    tier: 'fetch',
    passed: false,
    anonymous: true,
    accountTokenSent: false,
    cookiesSent: false
  }
  if (!validLogin) {
    return { ...base, ok: false, httpStatus: null, items: 0, nextCursor: null, error: 'invalid login' }
  }
  if (!isValidCursor(cursor)) {
    return { ...base, ok: false, httpStatus: null, items: 0, nextCursor: null, error: 'invalid cursor' }
  }
  const result = await run(channelLoadMore(login, cursor, clips), fetchImpl)
  const connection = clips
    ? result.data?.user?.clips
    : result.data?.user?.videos
  const items = edges(connection).length
  // The page must belong to the channel that was asked for;
  // another user's page is not this channel's load-more proof.
  const owner = result.data?.user?.login
  const ok =
    result.httpStatus === 200 &&
    !result.error &&
    !(result.graphqlErrors?.length > 0) &&
    typeof owner === 'string' &&
    owner.toLowerCase() === login.toLowerCase() &&
    items > 0
  return {
    ...base,
    ok,
    httpStatus: result.httpStatus,
    items,
    // A failed page hands out no cursor to continue from.
    nextCursor: ok ? nextCursor(connection) : null,
    graphqlErrors: result.graphqlErrors ?? [],
    error: ok ? null : result.error ?? 'load-more page not clean'
  }
}

// The CLI verdict: both home lists and the channel plan ran,
// every request clean, and the channel was found. A home page
// whose first stream carries no broadcaster login must not skip
// the channel route and still pass on the home lists alone, and
// a channel answer alone must not pass without the home lists.
export function harnessOk (results) {
  return (
    results.some((r) => r.name === 'home-streams') &&
    results.some((r) => r.name === 'home-games') &&
    results.some((r) => r.name.startsWith('channel:')) &&
    results.every(
      (r) =>
        (r.name === 'home-streams' || r.name === 'home-games' ||
          r.name === 'search' || r.name.startsWith('channel:') ||
          r.name.startsWith('category:')) &&
        r.httpStatus === 200 &&
        !r.error &&
        !(r.graphqlErrors?.length > 0) &&
        r.found !== false &&
        (r.name.startsWith('channel:') ? r.found === true : r.items > 0)
    )
  )
}

async function main () {
  const args = process.argv.slice(2)
  const usage =
    'Usage: node rust/bridge/twitch-harness.mjs [--login <login>] [--category <slug>] [--search <query>] [--clips] [--dry-run]'
  if (args.includes('--help') || args.includes('-h')) {
    console.log(usage)
    process.exit(0)
  }
  // Strict arguments: an unknown flag or a value-less option is
  // a usage error, never a silent fall back to another plan.
  const values = {}
  for (let i = 0; i < args.length; i++) {
    const arg = args[i]
    if (arg === '--clips' || arg === '--dry-run') continue
    if (['--login', '--category', '--search'].includes(arg)) {
      const value = args[++i]
      if (!value || value.startsWith('--') || values[arg] !== undefined) {
        console.error(`${arg} needs one value\n${usage}`)
        process.exit(2)
      }
      values[arg] = value
    } else {
      // Never echo the argument: a pasted credential in
      // place of an option must not reach a log.
      console.error(`unknown option\n${usage}`)
      process.exit(2)
    }
  }
  if (values['--login'] && !/^[A-Za-z0-9_]{1,25}$/.test(values['--login'])) {
    console.error(`--login must be a Twitch login\n${usage}`)
    process.exit(2)
  }
  if (values['--category'] &&
      !/^[A-Za-z0-9][A-Za-z0-9_-]{0,99}$/.test(values['--category'])) {
    console.error(`--category must be a category slug\n${usage}`)
    process.exit(2)
  }
  if (values['--search'] && values['--search'].length > 100) {
    console.error(`--search value too long\n${usage}`)
    process.exit(2)
  }

  const planned = [homeStreams(), homeGames()]
  if (values['--category']) planned.push(category(values['--category']))
  if (values['--search']) planned.push(search(values['--search']))
  if (args.includes('--dry-run')) {
    const channelPlan = values['--login']
      ? channel(values['--login'], args.includes('--clips'))
      : {
          name: 'channel:<first-stream-broadcaster>',
          client: 'tv',
          url: GQL_URL
        }
    console.log(
      JSON.stringify(
        [...planned, channelPlan].map(({ name, client, url }) => ({
          name,
          client,
          url
        })),
        null,
        2
      )
    )
    process.exit(0)
  }

  const results = []
  for (const request of planned) results.push(await run(request))

  // Channel plan: --login, else the first home stream's broadcaster,
  // so the default run also proves the channel path on a live login.
  const derived =
    results[0]?.data?.streams?.edges?.[0]?.node?.broadcaster?.login
  const login = values['--login'] ??
    (typeof derived === 'string' &&
      /^[A-Za-z0-9_]{1,25}$/.test(derived) ? derived : null)
  if (login) results.push(await run(channel(login, args.includes('--clips'))))

  const ok = harnessOk(results)
  const report = {
    harness: 'twitch-harness',
    tier: 'fetch',
    passed: false,
    anonymous: true,
    accountTokenSent: false,
    cookiesSent: false,
    ok,
    results: results.map(({ data, ...rest }) => rest)
  }
  console.log(JSON.stringify(report, null, 2))
  process.exit(ok ? 0 : 1)
}

if (import.meta.url === `file://${process.argv[1]}`) {
  await main()
}
