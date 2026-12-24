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
    return Buffer.byteLength(text) > cap ? null : text;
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
    // Never echo the argument: a pasted credential in place of
    // an option must not reach the terminal or a log.
    } else throw new Error('unknown argument');
  }
  return opts;
}

// Items count only with the identity their parser keys on, and an
// error payload vetoes ok even beside items. An identity is a
// whitespace-free string or a positive safe integer; 0, false,
// 1.5, and an object in the id slot are schema drift, not an item.
const isId = (value) =>
  (typeof value === 'string' && value !== '' && !/\s/.test(value)) ||
  (typeof value === 'number' && Number.isSafeInteger(value) && value > 0);
// An error payload vetoes in any shape and spelling the APIs
// use: error beside items, an errors list, a detail message, or
// a non-success code is not a clean answer however many items
// ride along. The same check runs on nested documents and on
// each item, not only the top level.
const hasErrors = (json) =>
  Boolean(json?.error) || Boolean(json?.detail) ||
  (Array.isArray(json?.errors) ? json.errors.length > 0 : Boolean(json?.errors)) ||
  (json?.code != null &&
    !['0', '200', 'ok', 'success'].includes(String(json.code).toLowerCase()));
// Distinct identities only: the same item listed twice is one
// item of evidence, however often the page repeats it.
const countWith = (list, keys) =>
  Array.isArray(list)
    ? new Set(list
        .filter((item) => !hasErrors(item))
        .map((item) => keys.map((k) => item?.[k]).find(isId))
        .filter((id) => id !== undefined)
        .map(String)).size
    : 0;
const countDistinct = (items, idOf) =>
  new Set(items.map(idOf).filter((id) => id != null).map(String)).size;
// The answer must name the target that was asked for: a clean
// page for another user or conference is not this target's
// proof, however many items it carries.
const sameTarget = (value, target) =>
  typeof value === 'string' &&
  value.toLowerCase() === String(target).toLowerCase();
// A target is a plain platform name, never a URL or a query:
// anything carrying whitespace or URL punctuation could smuggle
// credentials into the request or the report, so it fetches
// nothing and is never echoed back as-is.
const isPlainTarget = (value) =>
  typeof value === 'string' && /^@?[A-Za-z0-9._-]+$/.test(value);
const shownTarget = (value) =>
  isPlainTarget(value) || /^[A-Za-z0-9._-]+@[A-Za-z0-9.-]+$/.test(value)
    ? value
    : '[redacted]';
const badTarget = (note) => ({ ok: false, steps: [], items: 0, note });

// One anonymous GET. Returns { status, json } or throws with a
// message that carries no URL query (signatures stay unprinted).
// Redirects are never followed: a platform (or a PeerTube
// instance a target names) must not bounce the anonymous fetch
// to another host, let alone a local one, and a 3xx answer is
// judged as the non-200 it is.
async function getJson(url, label) {
  let response;
  try {
    response = await fetch(url, {
      headers: HEADERS,
      redirect: 'manual',
      signal: AbortSignal.timeout(TIMEOUT_MS),
    });
  } catch (error) {
    // Never the message: it can carry the request URL, and with
    // it the SoundCloud client_id or the Bilibili signature.
    throw new Error(`${label}: ${error.cause?.code || error.name || 'fetch failed'}`);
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
  let home;
  try {
    home = await fetch('https://soundcloud.com/', {
      headers: HEADERS,
      redirect: 'manual',
      signal: AbortSignal.timeout(TIMEOUT_MS),
    });
  } catch (error) {
    throw new Error(`home page: ${error.cause?.code || error.name || 'fetch failed'}`);
  }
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

async function soundcloud(permalink) {
  if (!isPlainTarget(permalink)) {
    return badTarget('target must be a plain permalink');
  }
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
  // A track naming another owner is not this user's track,
  // however the page was scoped; an unnamed owner still counts.
  // A playlist or user in the collection is not a track, and an
  // item carrying its own error is not a clean track either.
  const items = Array.isArray(tracks.json?.collection)
    ? countDistinct(tracks.json.collection.filter((item) =>
        isId(item?.id) && !hasErrors(item) &&
        (item.kind == null || item.kind === 'track') &&
        (item.user_id == null || String(item.user_id) === String(userId)) &&
        (item.user?.id == null || String(item.user.id) === String(userId)),
      ), (item) => item.id)
    : 0;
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
  // The mid rides unencoded in the signed query, as the app
  // builds it; anything but digits could inject query fields
  // into a request the signature then blesses.
  if (!/^[0-9]+$/.test(String(mid))) {
    return { ok: false, steps: [], items: 0, note: 'target must be a numeric mid' };
  }
  const spaceUrl = bilibiliSpaceUrl(mid);
  const space = await getJson(spaceUrl, 'space');
  const steps = [{ request: pathOf(spaceUrl), status: space.status }];
  const items = countWith(space.json?.data?.archive?.item, ['bvid', 'aid']);
  const liveUrl =
    `https://api.live.bilibili.com/room/v1/Room/` +
    `get_status_info_by_uids?uids%5B%5D=${mid}`;
  const live = await getJson(liveUrl, 'live status');
  steps.push({ request: pathOf(liveUrl), status: live.status });
  // The live answer must name this uid with an actual status:
  // an empty data object, or an empty per-uid object, is an
  // unknown uid, not a known offline room.
  const liveEntry = live.json?.data?.[mid];
  const liveKnown =
    live.json?.code === 0 &&
    liveEntry != null &&
    typeof liveEntry === 'object' &&
    !Array.isArray(liveEntry) &&
    Object.keys(liveEntry).length > 0;
  return {
    ok:
      space.status === 200 &&
      space.json?.code === 0 &&
      !hasErrors(space.json) &&
      !hasErrors(space.json?.data) &&
      !hasErrors(live.json) &&
      !hasErrors(liveEntry) &&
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
  if (!isPlainTarget(user)) {
    return badTarget('target must be a plain username');
  }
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
  // same list the app would render, not the raw page. A video
  // naming another owner (by id or username) is not this
  // channel's video; an unnamed owner still counts.
  const items = Array.isArray(page.json?.list)
    ? countDistinct(page.json.list.filter((item) => {
        const ownerId = item?.owner != null &&
          typeof item.owner === 'object' ? item.owner.id : item?.owner;
        const ownerName = item?.['owner.username'] ??
          (item?.owner != null && typeof item.owner === 'object'
            ? item.owner.username
            : undefined);
        return isId(item?.id) && !hasErrors(item) &&
          item.private !== true &&
          item.published !== false &&
          (ownerId == null || channel.json?.id == null ||
            String(ownerId) === String(channel.json.id)) &&
          (ownerName == null || sameTarget(ownerName, user));
      }), (item) => item.id)
    : 0;
  return {
    ok:
      channel.status === 200 && isId(channel.json?.id) &&
      sameTarget(channel.json?.username, user) &&
      !hasErrors(channel.json) && page.status === 200 && items > 0 &&
      !hasErrors(page.json),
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
  // A PeerTube instance is a public hostname; an IP literal or
  // a local name would point the anonymous fetch at the local
  // network instead of an instance.
  if (!isPlainTarget(name) || name.startsWith('@') ||
      !/^[A-Za-z0-9.-]+$/.test(host) || !host.includes('.') ||
      /^[0-9.]+$/.test(host) ||
      /(^|\.)(localhost|local|internal)$/i.test(host)) {
    return { ok: false, steps: [], items: 0, note: 'target must be name@host' };
  }
  const base = `https://${host}/api/v1/video-channels/${encodeURIComponent(name)}`;
  const channel = await getJson(base, 'channel');
  const steps = [{ request: pathOf(base), status: channel.status }];
  const pageUrl = `${base}/videos?start=0&count=20&sort=-publishedAt`;
  const page = await getJson(pageUrl, 'videos page');
  steps.push({ request: pathOf(pageUrl), status: page.status });
  // A video naming another channel (by id or name@host) is not
  // this channel's video; an unnamed channel still counts.
  const items = Array.isArray(page.json?.data)
    ? countDistinct(page.json.data.filter((item) => {
        const itemChannel = item?.channel;
        const channelName = itemChannel != null &&
          typeof itemChannel.name === 'string' &&
          typeof itemChannel.host === 'string'
          ? `${itemChannel.name}@${itemChannel.host}`
          : null;
        return ['uuid', 'shortUUID', 'id'].some((k) => isId(item?.[k])) &&
          !hasErrors(item) &&
          (item.channelId == null || channel.json?.id == null ||
            String(item.channelId) === String(channel.json.id)) &&
          (itemChannel?.id == null || channel.json?.id == null ||
            String(itemChannel.id) === String(channel.json.id)) &&
          (channelName === null || sameTarget(channelName, id));
      }), (item) => ['uuid', 'shortUUID', 'id']
        .map((k) => item[k]).find(isId))
    : 0;
  return {
    ok:
      channel.status === 200 && isId(channel.json?.id) &&
      sameTarget(
        typeof channel.json?.name === 'string' &&
          typeof channel.json?.host === 'string'
          ? `${channel.json.name}@${channel.json.host}`
          : null,
        id) &&
      !hasErrors(channel.json) &&
      page.status === 200 && items > 0 &&
      !hasErrors(page.json),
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
  if (!isPlainTarget(acronym)) {
    return badTarget('target must be a plain acronym');
  }
  const url = `https://api.media.ccc.de/public/conferences/${encodeURIComponent(acronym)}`;
  const conference = await getJson(url, 'conference');
  const steps = [{ request: pathOf(url), status: conference.status }];
  const items = countWith(conference.json?.events, ['guid']);
  return {
    ok: conference.status === 200 && items > 0 &&
      sameTarget(conference.json?.acronym, acronym) &&
      !hasErrors(conference.json),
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
            platforms.map(([name]) => [name, shownTarget(opts[name])]),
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
      results.push({
        platform: name, target: shownTarget(opts[name]), ...result
      });
    } catch (error) {
      results.push({
        platform: name,
        target: shownTarget(opts[name]),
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
          capturedAt: new Date().toISOString(),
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

// pathToFileURL, not string interpolation: a checkout path
// with a space or non-ASCII character must still run main
// instead of exiting 0 having done nothing.
import { pathToFileURL } from 'node:url';

if (process.argv[1] &&
    import.meta.url === pathToFileURL(process.argv[1]).href) {
  await main();
}
