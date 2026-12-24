// Anonymous live harness for the external platforms SoundCloud,
// Bilibili, Dailymotion, PeerTube, and media.ccc.de.
//
// It mirrors the app's own fetch path, nothing else: the channel
// requests `external_fetch_requests` plans in
// rust/crates/opentubex-web/src/data.rs (plus the SoundCloud
// permalink follow-up round from `external_followup_requests`),
// sent the way the shell sends them (User-Agent: OpenTubeX,
// Accept: application/json, no Origin header, no cookies, no
// account token). SoundCloud's api-v2 additionally needs the web
// app's `client_id`, scraped from its home-page scripts exactly
// as rust/shell/src/soundcloud.rs does; the value stays in memory
// and is never printed, and neither is the Bilibili app-API
// signature. Only host + path, HTTP status, and item counts are
// reported.
//
//   node rust/bridge/external-platforms-harness.mjs [--json]
//     [--soundcloud <permalink>] [--bilibili <mid>]
//     [--dailymotion <user>] [--peertube <name@host>]
//     [--mediaccc <acronym>] [--dry-run]
//
// --dry-run prints the planned requests (redacted) and exits
// without touching the network. A live run exits 0 when every
// platform answered as the app expects, 1 otherwise; a platform
// that blocks or errors is reported as-is, that is the point.
// Fetch tier only: passed stays false however clean the run is.

const PAGE_SIZE = 20; // soundcloud_path / bilibili / dailymotion PAGE_SIZE
const TIMEOUT_MS = 30_000;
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


const defaults = {
  soundcloud: 'marshmello',
  bilibili: '2',
  dailymotion: 'dailymotion',
  peertube: 'thelinuxexperiment_channel@tilvids.com',
  mediaccc: '38c3',
};

export function parseArgs(argv) {
  const opts = { ...defaults, json: false, dryRun: false };
  for (let i = 0; i < argv.length; i++) {
    const arg = argv[i];
    if (arg === '--json') opts.json = true;
    else if (arg === '--dry-run') opts.dryRun = true;
    else if (arg === '--help') opts.help = true;
    else if (arg.startsWith('--') && arg.slice(2) in defaults) {
      const value = argv[++i];
      if (!value || value.startsWith('--')) {
        throw new Error(`${arg} needs a value`);
      }
      opts[arg.slice(2)] = value;
    } else throw new Error(`unknown argument: ${arg}`);
  }
  return opts;
}

// Items count only with the identity their parser keys on, and an
// error payload vetoes ok even beside items. An identity is a
// non-empty string or a positive number; 0, false, and an object
// in the id slot are schema drift, not an item.
const isId = (value) =>
  (typeof value === 'string' && value.trim() !== '') ||
  (typeof value === 'number' && Number.isFinite(value) && value > 0);
const countWith = (list, keys) =>
  Array.isArray(list)
    ? list.filter((item) => keys.some((k) => isId(item?.[k]))).length
    : 0;
// An errors field vetoes in any shape, not only as a list.
const hasErrors = (json) =>
  Array.isArray(json?.errors) ? json.errors.length > 0 : Boolean(json?.errors);
// The answer must name the target that was asked for: a clean
// page for another user or conference is not this target's
// proof, however many items it carries.
const sameTarget = (value, target) =>
  typeof value === 'string' &&
  value.toLowerCase() === String(target).toLowerCase();

// One anonymous GET. Returns { status, json } or throws with a
// message that carries no URL query (signatures stay unprinted).
async function getJson(url, label) {
  let response;
  try {
    response = await fetch(url, {
      headers: HEADERS,
      signal: AbortSignal.timeout(TIMEOUT_MS),
    });
  } catch (error) {
    throw new Error(`${label}: ${error.cause?.code || error.name || error.message}`);
  }
  const text = await readBounded(response);
  if (text === null) throw new Error(`${label}: response too large`);
  let json = null;
  try {
    json = JSON.parse(text);
  } catch {
    // Judged by the caller from the status alone.
  }
  return { status: response.status, json, bytes: text.length };
}

const pathOf = (url) => {
  const u = new URL(url);
  return `${u.host}${u.pathname}`;
};

// --- SoundCloud -------------------------------------------------
// external_fetch_requests: permalink -> api-v2 /resolve; the
// follow-up round names /users/<id>/tracks?limit=20&
// linked_partitioning=1. The shell appends the scraped client_id
// to both (without it api-v2 answers HTTP 401).

async function scrapeSoundCloudClientId() {
  const home = await fetch('https://soundcloud.com/', {
    headers: HEADERS,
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
      const script = await fetch(url, {
        headers: HEADERS,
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

async function soundcloud(permalink) {
  const clientId = await scrapeSoundCloudClientId();
  const resolveUrl =
    'https://api-v2.soundcloud.com/resolve?url=' +
    encodeURIComponent(`https://soundcloud.com/${encodeURIComponent(permalink)}`) +
    `&client_id=${clientId}`;
  const resolved = await getJson(resolveUrl, 'resolve');
  const steps = [{ request: pathOf(resolveUrl), status: resolved.status }];
  const userId = resolved.json?.id;
  // A track or playlist permalink resolves too; only a user may
  // drive the /users/<id>/tracks page, or its id could name an
  // unrelated user whose tracks would read as this permalink's.
  if (resolved.status !== 200 || !isId(userId) ||
      resolved.json?.kind !== 'user' ||
      !sameTarget(resolved.json?.permalink, permalink.replace(/^@/, '')) ||
      hasErrors(resolved.json)) {
    return { ok: false, steps, items: 0, note: 'resolve gave no user' };
  }
  const tracksUrl =
    `https://api-v2.soundcloud.com/users/${encodeURIComponent(userId)}/tracks` +
    `?limit=${PAGE_SIZE}&linked_partitioning=1&client_id=${clientId}`;
  const tracks = await getJson(tracksUrl, 'tracks');
  steps.push({ request: pathOf(tracksUrl), status: tracks.status });
  const items = countWith(tracks.json?.collection, ['id']);
  return {
    ok: tracks.status === 200 && items > 0 && !hasErrors(tracks.json),
    steps,
    items,
    note: `user id resolved, ${items} tracks on first page`,
  };
}

// --- Bilibili ---------------------------------------------------
// external_fetch_requests (videos tab): the signed app-API space
// answer (card + first uploads) and the live-room status. The
// signature is the app secret MD5 from bilibili_space_url in
// data.rs; it is computed here and never printed.

import { createHash } from 'node:crypto';

function bilibiliSpaceUrl(mid) {
  const query =
    `appkey=1d8b6e7d45233436&build=7000000&mobi_app=android` +
    `&platform=android&ps=${PAGE_SIZE}&ts=1700000000&vmid=${mid}`;
  const sign = createHash('md5')
    .update(`${query}560c52ccd288fed045859ed18bffd973`)
    .digest('hex');
  return `https://app.bilibili.com/x/v2/space?${query}&sign=${sign}`;
}

async function bilibili(mid) {
  const spaceUrl = bilibiliSpaceUrl(mid);
  const space = await getJson(spaceUrl, 'space');
  const steps = [{ request: pathOf(spaceUrl), status: space.status }];
  const items = countWith(space.json?.data?.archive?.item, ['bvid', 'aid']);
  const liveUrl =
    `https://api.live.bilibili.com/room/v1/Room/` +
    `get_status_info_by_uids?uids%5B%5D=${mid}`;
  const live = await getJson(liveUrl, 'live status');
  steps.push({ request: pathOf(liveUrl), status: live.status });
  // The live answer must name this uid: an empty data object is
  // an unknown uid, not a known offline room.
  const liveKnown =
    live.json?.code === 0 &&
    live.json?.data?.[mid] != null &&
    typeof live.json.data[mid] === 'object';
  return {
    ok:
      space.status === 200 &&
      space.json?.code === 0 &&
      sameTarget(
        space.json?.data?.card?.mid == null
          ? null
          : String(space.json.data.card.mid),
        mid) &&
      items > 0 &&
      live.status === 200 &&
      liveKnown,
    steps,
    items,
    note:
      `space code ${typeof space.json?.code === 'number' ? space.json.code : 'unknown'}, ` +
      `${items} uploads on first page, live status code ` +
      `${typeof live.json?.code === 'number' ? live.json.code : 'unknown'}`,
  };
}

// --- Dailymotion ------------------------------------------------
// dm::channel_request + dm::user_page_request (videos tab) from
// opentubex-core, field lists included.

const DM_USER_FIELDS =
  'id,username,screenname,url,avatar_360_url,cover_url,description,followers_total,status';
const DM_VIDEO_FIELDS =
  'id,title,owner,owner.screenname,owner.username,owner.avatar_80_url,thumbnail_360_url,created_time,start_time,duration,views_total,mode,onair,private,published';

async function dailymotion(user) {
  const channelUrl =
    `https://api.dailymotion.com/user/${encodeURIComponent(user)}` +
    `?fields=${encodeURIComponent(DM_USER_FIELDS)}`;
  const channel = await getJson(channelUrl, 'channel');
  const steps = [{ request: pathOf(channelUrl), status: channel.status }];
  const pageUrl =
    `https://api.dailymotion.com/user/${encodeURIComponent(user)}/videos` +
    `?fields=${encodeURIComponent(DM_VIDEO_FIELDS)}&sort=recent` +
    `&limit=${PAGE_SIZE}&page=1`;
  const page = await getJson(pageUrl, 'videos page');
  steps.push({ request: pathOf(pageUrl), status: page.status });
  // parse_video drops private and unpublished videos; count the
  // same list the app would render, not the raw page.
  const items = Array.isArray(page.json?.list)
    ? page.json.list.filter(
        (item) => isId(item?.id) && item.private !== true &&
          item.published !== false,
      ).length
    : 0;
  return {
    ok:
      channel.status === 200 && isId(channel.json?.id) &&
      sameTarget(channel.json?.username, user) &&
      !channel.json?.error && page.status === 200 && items > 0 &&
      !page.json?.error,
    steps,
    items,
    note: `channel resolved, ${items} videos on first page`,
  };
}

// --- PeerTube ---------------------------------------------------
// external_fetch_requests: the instance's video-channel document
// and its first videos page.

async function peertube(id) {
  const at = id.lastIndexOf('@');
  const name = id.slice(0, at);
  const host = id.slice(at + 1);
  if (!name || !/^[A-Za-z0-9.-]+$/.test(host) || !host.includes('.')) {
    return { ok: false, steps: [], items: 0, note: 'target must be name@host' };
  }
  const base = `https://${host}/api/v1/video-channels/${encodeURIComponent(name)}`;
  const channel = await getJson(base, 'channel');
  const steps = [{ request: pathOf(base), status: channel.status }];
  const pageUrl = `${base}/videos?start=0&count=20&sort=-publishedAt`;
  const page = await getJson(pageUrl, 'videos page');
  steps.push({ request: pathOf(pageUrl), status: page.status });
  const items = countWith(page.json?.data, ['uuid', 'shortUUID', 'id']);
  return {
    ok:
      channel.status === 200 && isId(channel.json?.id) &&
      sameTarget(
        typeof channel.json?.name === 'string' &&
          typeof channel.json?.host === 'string'
          ? `${channel.json.name}@${channel.json.host}`
          : null,
        id) &&
      !channel.json?.detail && !channel.json?.error &&
      page.status === 200 && items > 0 &&
      !page.json?.detail && !page.json?.error,
    steps,
    items,
    note:
      isId(channel.json?.id)
        ? `channel resolved, ${items} videos on first page (total ${typeof page.json?.total === 'number' ? page.json.total : 'unknown'})`
        : 'channel not resolved',
  };
}

// --- media.ccc.de -----------------------------------------------
// mediaccc_conference_url in screens/external.rs: one conference
// document carrying its talks.

async function mediaccc(acronym) {
  const url = `https://api.media.ccc.de/public/conferences/${encodeURIComponent(acronym)}`;
  const conference = await getJson(url, 'conference');
  const steps = [{ request: pathOf(url), status: conference.status }];
  const items = countWith(conference.json?.events, ['guid']);
  return {
    ok: conference.status === 200 && items > 0 &&
      sameTarget(conference.json?.acronym, acronym) &&
      !conference.json?.error,
    steps,
    items,
    note: `${items} talks in the conference document`,
  };
}

export const platforms = [
  ['soundcloud', soundcloud],
  ['bilibili', bilibili],
  ['dailymotion', dailymotion],
  ['peertube', peertube],
  ['mediaccc', mediaccc],
];

async function main() {
  const opts = parseArgs(process.argv.slice(2));
  if (opts.help) {
    console.log(
      'usage: node external-platforms-harness.mjs [--json] [--dry-run] ' +
        '[--soundcloud <permalink>] [--bilibili <mid>] [--dailymotion <user>] ' +
        '[--peertube <name@host>] [--mediaccc <acronym>]',
    );
    return;
  }
  if (opts.dryRun) {
    console.log(
      JSON.stringify(
        {
          anonymous: true,
          targets: Object.fromEntries(
            platforms.map(([name]) => [name, opts[name]]),
          ),
          note: 'planned requests are built per platform at run time; ' +
            'SoundCloud client_id and the Bilibili signature are ' +
            'computed in memory and never printed',
        },
        null,
        2,
      ),
    );
    return;
  }

  const results = [];
  for (const [name, run] of platforms) {
    try {
      const result = await run(opts[name]);
      results.push({ platform: name, target: opts[name], ...result });
    } catch (error) {
      results.push({
        platform: name,
        target: opts[name],
        ok: false,
        steps: [],
        items: 0,
        note: error.message,
      });
    }
  }

  if (opts.json) {
    console.log(
      JSON.stringify(
        {
          harness: 'opentubex-external-platforms-harness',
          tier: 'fetch',
          passed: false,
          anonymous: true,
          results,
        },
        null,
        2,
      ),
    );
  } else {
    for (const result of results) {
      const steps = result.steps
        .map((step) => `${step.request} -> HTTP ${step.status}`)
        .join('; ');
      console.log(
        `${result.platform} (${result.target}): ${result.ok ? 'OK' : 'FAILED'}` +
          `${steps ? ` [${steps}]` : ''} items=${result.items} ${result.note}` +
          ' (tier=fetch passed=false)',
      );
    }
  }
  process.exitCode = results.every((result) => result.ok) ? 0 : 1;
}

if (import.meta.url === `file://${process.argv[1]}`) {
  await main();
}
