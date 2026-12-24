// Anonymous live check of the external trending/home first page
// for every non-Twitch platform `external_home_requests` in
// rust/crates/opentubex-web/src/data.rs plans: SoundCloud,
// Odysee, Rumble, Dailymotion, Bilibili, media.ccc.de, PeerTube.
//
// One trending/home request per platform, sent the way the shell
// sends it (User-Agent: OpenTubeX, no Origin, no cookies, no
// account token), 15 s timeout, no retries. SoundCloud's api-v2
// additionally needs the web app's public `client_id`, scraped
// from its home-page scripts exactly as rust/shell/src/
// soundcloud.rs and external-platforms-harness.mjs do; that
// scrape is the only extra traffic, and the value stays in
// memory, never printed. Rumble gets one plain GET of its front
// page, so a Cloudflare challenge is reported as-is instead of
// being worked through the shell session.
//
// Only host + path, HTTP status, and the item count the matching
// parser would read are reported; no tokens or cookies.
//
// This is fetch-tier evidence only: every result and the report
// carry tier "fetch" and passed false, however clean the fetch
// was. A Rumble browser check (Cloudflare challenge) is an
// error, never a pass and never worked around. Render and
// playback stay manual-pending (see externalGateVerdict in
// player-bridge.js).
//
// Last live run 2026-12-24 13:04 MYT (05:04 UTC), one anonymous
// request per platform through the VM proxy
// (NODE_USE_ENV_PROXY=1), no account, no retries, exit 1.
// Every line below is tier "fetch", passed false:
//   soundcloud   HTTP 200, items=3 (mixed-selections home rows)
//   odysee       HTTP 200, items=20
//   rumble       HTTP 403, items=0, browser-check (Cloudflare
//                challenge), recorded as-is, not retried and
//                not worked around
//   dailymotion  HTTP 200, items=20
//   bilibili     HTTP 200, items=20
//   mediaccc     HTTP 200, items=478 (full conference list)
//   peertube     HTTP 200, items=20 (tilvids.com -trending)
// Render and playback were not exercised by this run and stay
// manual-pending; no platform passed the external gate.
//
//   node rust/bridge/external-trending-live.mjs [--json] [--dry-run]
//     [--only soundcloud,peertube,rumble]
//
// --dry-run prints the planned requests and exits without
// touching the network. A live run exits 0 when every checked
// platform answered HTTP 200 with at least one item, 1
// otherwise; a platform that blocks or errors is reported
// as-is, that is the point. The exit code judges the fetch
// only; passed stays false either way.

import {
  countRumbleSearchResults,
  isBrowserCheck,
} from './external-harness.mjs';

const TIMEOUT_MS = 15_000;
const HEADERS = { 'User-Agent': 'OpenTubeX', Accept: 'application/json' };
// Bodies are read under a cap and refused past it, never truncated
// into a parse: JSON answers and SoundCloud scripts at 8 MiB, the
// SoundCloud home page at 2 MiB, mirroring rust/shell/src/
// soundcloud.rs (MAX_RESOLVE_BYTES, MAX_SCRIPT_BYTES, MAX_HOME_BYTES).
const MAX_BODY_BYTES = 8 * 1024 * 1024;
const MAX_HOME_BYTES = 2 * 1024 * 1024;
async function readBounded(response, cap = MAX_BODY_BYTES) {
  if (!response.body?.getReader) {
    const text = await response.text();
    return text.length > cap ? null : text;
  }
  const reader = response.body.getReader();
  const chunks = [];
  let total = 0;
  for (;;) {
    const { done, value } = await reader.read();
    if (done) break;
    total += value.length;
    if (total > cap) {
      await reader.cancel().catch(() => {});
      return null;
    }
    chunks.push(value);
  }
  return Buffer.concat(chunks).toString('utf8');
}


// The first-page request each external_home_* plan module names,
// with the item list its parser reads. Page size 20 everywhere
// the plan pages (PAGE_SIZE in the core platform modules).
const DM_VIDEO_FIELDS =
  'id,title,owner,owner.screenname,owner.username,owner.avatar_80_url,thumbnail_360_url,created_time,start_time,duration,views_total,mode,onair,private,published';

// Items count only with the identity their parser keys on, so a
// list of empty objects (schema drift, a swallowed error) is no
// list at all. An error payload vetoes ok even beside items.
const isId = (value) =>
  (typeof value === 'string' && value.trim() !== '') ||
  (typeof value === 'number' && Number.isFinite(value) && value > 0);
const countWith = (list, key) =>
  Array.isArray(list)
    ? list.filter((item) => isId(item?.[key])).length
    : 0;
const isClaimId = (value) =>
  typeof value === 'string' && /^[0-9a-f]{40}$/.test(value);

export const plans = [
  {
    platform: 'soundcloud',
    // soundcloud_trending_plan: api-v2 /mixed-selections home rows.
    url:
      'https://api-v2.soundcloud.com/mixed-selections?limit=20&linked_partitioning=1',
    needsClientId: true,
    items: (json) =>
      Array.isArray(json?.collection)
        ? json.collection.filter(
            (row) =>
              isId(row?.track?.id) || isId(row?.playlist?.id) ||
              (Array.isArray(row?.items?.collection) &&
                row.items.collection.some(
                  (item) => isId(item?.id) &&
                    (item.kind === 'track' || item.kind === 'playlist'),
                )),
          ).length
        : 0,
    error: (json) => (Array.isArray(json?.errors) ? json.errors.length > 0 : Boolean(json?.errors)) ? 'api-v2 errors' : null,
  },
  {
    platform: 'odysee',
    // odysee_home_request: claim_search POST to the public proxy.
    url: 'https://api.na-backend.odysee.com/api/v1/proxy?m=claim_search',
    body: {
      jsonrpc: '2.0',
      method: 'claim_search',
      params: {
        claim_type: ['stream'],
        stream_types: ['video', 'audio'],
        has_source: true,
        not_tags: ['c:unlisted', 'c:private', 'c:members-only'],
        order_by: ['trending_group', 'trending_mixed'],
        page: 1,
        page_size: 20,
      },
    },
    items: (json) =>
      Array.isArray(json?.result?.items)
        ? json.result.items.filter((item) => isClaimId(item?.claim_id)).length
        : 0,
    error: (json) => (json?.error ? 'RPC error' : null),
  },
  {
    platform: 'rumble',
    // rumble_home_plan: the front page HTML, video-item blocks.
    url: 'https://rumble.com/',
    accept: 'text/html',
    items: (_json, text) => countRumbleSearchResults(text).results,
  },
  {
    platform: 'dailymotion',
    // dailymotion_home_request: public video list, sort=trending.
    url:
      'https://api.dailymotion.com/videos' +
      `?fields=${encodeURIComponent(DM_VIDEO_FIELDS)}` +
      '&sort=trending&limit=20&page=1',
    items: (json) =>
      Array.isArray(json?.list)
        ? json.list.filter(
            (item) =>
              isId(item?.id) && item.private !== true &&
              item.published !== false,
          ).length
        : 0,
    error: (json) => (json?.error ? 'API error' : null),
  },
  {
    platform: 'bilibili',
    // bilibili_home_request(Popular): web API popular list.
    url: 'https://api.bilibili.com/x/web-interface/popular?pn=1&ps=20',
    items: (json) => countWith(json?.data?.list, 'bvid'),
    error: (json) =>
      json && json.code !== 0
        ? `API code ${typeof json.code === 'number' ? json.code : 'unknown'}`
        : null,
  },
  {
    platform: 'mediaccc',
    // ccc_home_request: the full conference list.
    url: 'https://api.media.ccc.de/public/conferences',
    items: (json) => countWith(json?.conferences, 'acronym'),
    error: (json) => (json?.error ? 'API error' : null),
  },
  {
    platform: 'peertube',
    // peertube_trending_url: -trending on the default instance
    // (tilvids.com; SepiaSearch is a search index, no video list).
    url:
      'https://tilvids.com/api/v1/videos' +
      '?start=0&count=20&sort=-trending&nsfw=false',
    items: (json) =>
      Array.isArray(json?.data)
        ? json.data.filter(
            (item) => isId(item?.uuid) || isId(item?.shortUUID) || isId(item?.id),
          ).length
        : 0,
    error: (json) => (json?.detail || json?.error ? 'API error' : null),
  },
];

const pathOf = (url) => {
  const u = new URL(url);
  return `${u.host}${u.pathname}`;
};

// SoundCloud web-app client_id scrape, mirrored from
// external-platforms-harness.mjs (shell: soundcloud.rs). The
// value is returned to the caller and never printed.
async function scrapeSoundCloudClientId(fetchImpl) {
  const home = await fetchImpl('https://soundcloud.com/', {
    headers: HEADERS,
    // Redirects are never followed, as in
    // external-platforms-harness.mjs: another host's answer
    // is not this platform's evidence, and a bounce must not
    // point the anonymous fetch at a local address.
    redirect: 'manual',
    signal: AbortSignal.timeout(TIMEOUT_MS),
  });
  if (!home.ok) throw new Error(`home page HTTP ${home.status}`);
  const html = await readBounded(home, MAX_HOME_BYTES);
  if (html === null) throw new Error('home page response too large');
  const scripts = [];
  for (const match of html.matchAll(/<script[^>]*\ssrc="([^"]+)"/g)) {
    const url = match[1];
    if (
      url.startsWith('https://a-v2.sndcdn.com/assets/') &&
      url.endsWith('.js') &&
      !scripts.includes(url)
    ) {
      scripts.push(url);
    }
  }
  // Latest scripts first, as the shell scrape does.
  for (const url of scripts.reverse().slice(0, 32)) {
    try {
      const script = await fetchImpl(url, {
        headers: HEADERS,
        redirect: 'manual',
        signal: AbortSignal.timeout(TIMEOUT_MS),
      });
      if (!script.ok) continue;
      const body = await readBounded(script);
      if (body === null) continue;
      const found = body.match(/client_id\s*:\s*"([A-Za-z0-9]{32})"/);
      if (found) return found[1];
    } catch {
      // A failed script is skipped, like the shell scrape.
    }
  }
  throw new Error('SoundCloud client ID not found');
}

export async function checkTrending(plan, fetchImpl = fetch) {
  let url = plan.url;
  if (plan.needsClientId) {
    url += `&client_id=${await scrapeSoundCloudClientId(fetchImpl)}`;
  }
  const response = await fetchImpl(url, {
    method: plan.body ? 'POST' : 'GET',
    headers: plan.body
      ? { ...HEADERS, 'Content-Type': 'application/json' }
      : { ...HEADERS, Accept: plan.accept ?? HEADERS.Accept },
    redirect: 'manual',
    body: plan.body ? JSON.stringify(plan.body) : undefined,
    signal: AbortSignal.timeout(TIMEOUT_MS),
  });
  const text = await readBounded(response);
  if (text === null) throw new Error('response too large');
  let json = null;
  try {
    json = JSON.parse(text);
  } catch {
    // Judged by status and the text item count alone.
  }
  const items = plan.items(json, text) ?? 0;
  // A browser check is an honest error, not a pass, even when the
  // challenge page happens to carry item-shaped markup.
  const browserCheck =
    plan.platform === 'rumble' &&
    isBrowserCheck(response.status, response.headers, text);
  const payloadError = json ? plan.error?.(json) ?? null : null;
  const ok =
    !browserCheck && !payloadError && response.status === 200 && items > 0;
  return {
    platform: plan.platform,
    request: pathOf(plan.url),
    tier: 'fetch',
    passed: false,
    status: response.status,
    items,
    ok,
    browserCheck,
    error: ok
      ? null
      : browserCheck
        ? 'browser-check (Cloudflare challenge)'
        : response.status !== 200
          ? `HTTP ${response.status}`
          : payloadError ?? 'no items in answer',
  };
}

export function parseArgs(argv) {
  const opts = { json: false, dryRun: false, only: null };
  for (let i = 0; i < argv.length; i++) {
    const arg = argv[i];
    if (arg === '--json') opts.json = true;
    else if (arg === '--dry-run') opts.dryRun = true;
    else if (arg === '--only') {
      const value = argv[++i];
      if (!value || value.startsWith('--')) {
        throw new Error('--only needs a comma-separated platform list');
      }
      opts.only = value.split(',').map((name) => name.trim()).filter(Boolean);
      if (opts.only.length === 0) {
        throw new Error('--only needs a comma-separated platform list');
      }
      const known = plans.map((plan) => plan.platform);
      for (const name of opts.only) {
        if (!known.includes(name)) {
          // Never echo the name: a pasted credential in
          // place of a platform must not reach a log.
          throw new Error(`unknown platform (known: ${known.join(', ')})`);
        }
      }
    } else throw new Error('unknown argument');
  }
  return opts;
}

export async function runTrending(only = null, fetchImpl = fetch) {
  const selected = only
    ? plans.filter((plan) => only.includes(plan.platform))
    : plans;
  const results = [];
  for (const plan of selected) {
    try {
      results.push(await checkTrending(plan, fetchImpl));
    } catch (error) {
      results.push({
        platform: plan.platform,
        request: pathOf(plan.url),
        tier: 'fetch',
        passed: false,
        status: null,
        items: 0,
        ok: false,
        browserCheck: false,
        // Name and cause code only, as in external-harness.mjs:
        // a transport error can carry the request URL.
        error: error.message === 'response too large' ||
            error.message === 'home page response too large'
          ? error.message
          : error.cause?.code || error.cause?.name
            ? `${error.name} (${error.cause.code ?? error.cause.name})`
            : error.name || 'Error',
      });
    }
  }
  return {
    harness: 'opentubex-external-trending-live',
    anonymous: true,
    tier: 'fetch',
    passed: false,
    caveat:
      'anonymous fetch tier only; render and playback stay ' +
      'manual-pending, so passed is always false',
    results,
  };
}

async function main() {
  const opts = parseArgs(process.argv.slice(2));
  const selected = opts.only
    ? plans.filter((plan) => opts.only.includes(plan.platform))
    : plans;
  if (opts.dryRun) {
    console.log(
      JSON.stringify(
        {
          anonymous: true,
          tier: 'fetch',
          passed: false,
          requests: selected.map((plan) => ({
            platform: plan.platform,
            method: plan.body ? 'POST' : 'GET',
            request: pathOf(plan.url),
          })),
          note:
            'one trending/home request per platform; SoundCloud ' +
            'client_id is scraped in memory and never printed',
        },
        null,
        2,
      ),
    );
    return;
  }

  const report = await runTrending(opts.only);
  if (opts.json) {
    console.log(JSON.stringify(report, null, 2));
  } else {
    for (const result of report.results) {
      console.log(
        `${result.platform}: ${result.ok ? 'OK' : 'FAILED'} ` +
          `${result.request} -> HTTP ${result.status ?? 'none'} ` +
          `items=${result.items}` +
          `${result.error ? ` error=${result.error}` : ''} ` +
          `(tier=fetch passed=false)`,
      );
    }
  }
  process.exitCode = report.results.every((result) => result.ok) ? 0 : 1;
}

if (import.meta.url === `file://${process.argv[1]}`) {
  await main();
}
