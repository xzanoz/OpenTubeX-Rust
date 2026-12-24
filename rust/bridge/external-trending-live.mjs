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
  const declared = Number(response.headers?.get?.('content-length'));
  if (declared > cap) {
    try { await response.body?.cancel?.(); } catch { /* already gone */ }
    return null;
  }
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


// The first-page request each external_home_* plan module names,
// with the item list its parser reads. Page size 20 everywhere
// the plan pages (PAGE_SIZE in the core platform modules).
const DM_VIDEO_FIELDS =
  'id,title,owner,owner.screenname,owner.username,owner.avatar_80_url,thumbnail_360_url,created_time,start_time,duration,views_total,mode,onair,private,published';

// Items count only with the identity their parser keys on, so a
// list of empty objects (schema drift, a swallowed error) is no
// list at all. An error payload vetoes ok even beside items.
const isId = (value) =>
  (typeof value === 'string' &&
    /^[A-Za-z0-9][\w.:-]{0,127}$/.test(value) &&
    !/^(0+|false|null|undefined|none|error)$/i.test(value)) ||
  (typeof value === 'number' && Number.isSafeInteger(value) && value > 0);
// A flood past any page these APIs serve is schema drift, not
// evidence: it counts as zero, never truncated into a page.
// The same identity listed twice is one item.
const MAX_ITEMS = 10_000;
// A leetspeak or reversed spelling names the same label or
// failure as its plain form: t0k3n, p@ssw0rd, and nekot are
// the token and password labels, f41led and deliaf the
// failure. Fold a word only when the folded form is a known
// label, claim, or failure word (or carries one inside a
// compound), so ordinary numbers and titles (2024, h264,
// error404, Top 10) keep their spelling.
const LEET_WORDS = new Set(('token secret password passphrase passcode passwd ' +
  'apikey clientid clientsecret streamkey privatekey secretkey accesstoken ' +
  'refreshtoken authtoken idtoken devicecode verificationcode recoveryphrase ' +
  'seedphrase code key auth pass pin salt seed mnemonic webhook dsn hash hmac ' +
  'passkey cookie session credential credentials nonce bearer oauth csrf xsrf ' +
  'signature otp totp mfa authorization twofactor entropy encryption decryption ' +
  'access refresh client stream private recovery verification device channel ' +
  'login signing error errors errored failed failure failures exception fault ' +
  'denied rejected cancelled canceled expired timeout unauthorized forbidden ' +
  'pending blocked revoked invalid declined aborted skipped partial incomplete ' +
  'unconfirmed unsuccessful banned suspended deleted disabled inactive ' +
  'unavailable gone offline disconnected unknown fixture mock simulated dryrun ' +
  'replay truncated loading notfound false true success successful succeeded ' +
  'passed complete completed valid verified confirmed available status state ' +
  'result outcome verdict ok manualpending signedout notsignedin timedout ' +
  'ratelimited internalerror serviceunavailable toomanyrequests notok errorcode ' +
  'errorcount hasfailed isfailed haserror iserror issuccess isfixture ismock ' +
  'isreplay evidencetier httpstatus statuscode').split(' '));
const LEET_COMPOUND = new RegExp([...LEET_WORDS]
  .filter((word) => word.length >= 5).join('|'));
const LEET = { 0: 'o', 1: 'il', 3: 'e', 4: 'a', 5: 's', 6: 'g', 7: 't',
  8: 'b', 9: 'g', '@': 'a', $: 's', '!': 'i', '+': 't' };
const leetForms = (word) => {
  let forms = [''];
  for (const ch of word) {
    const options = LEET[ch] ?? ch;
    forms = forms.flatMap((form) => [...options].map((o) => form + o));
    if (forms.length > 64) return [];
  }
  return forms;
};
const foldWord = (lower, exactOnly) => {
  if (lower.length < 2 || lower.length > 32 ||
      LEET_WORDS.has(lower) ||
      (!exactOnly && LEET_COMPOUND.test(lower))) return null;
  const candidates = [];
  if (/[013456789@$!+]/.test(lower)) {
    candidates.push(...leetForms(lower));
  }
  if (lower.length >= 4) {
    const reversed = [...lower].reverse().join('');
    candidates.push(reversed, ...leetForms(reversed));
  }
  return candidates.find((candidate) =>
    LEET_WORDS.has(candidate) ||
    (!exactOnly && LEET_COMPOUND.test(candidate))) ?? null;
};
const foldLeetReversed = (value) => value
  // A separator-joined spelling (4pi-k3y, yek_ipa,
  // nekot-ssecca) joins to the label it poses as; exact
  // joined forms only, so sign-in and channel-points keep
  // their spelling.
  .replace(/\b[A-Za-z0-9@$!+]+(?:[-_.][A-Za-z0-9@$!+]+)+\b/g,
    (joined) => foldWord(
      joined.toLowerCase().replace(/[-_.]/g, ''), true) ?? joined)
  .replace(/[!+]?[A-Za-z0-9@$]+(?:[!+][A-Za-z0-9@$]+)*/g,
    (token) => foldWord(token.toLowerCase(), false) ?? token);
// Presentation letters NFKD does not fold: small caps,
// squared, negative squared/circled capitals, and
// regional indicators read as the Latin letter they
// pose as, so a presentation-letter spelling
// of token or failed names the same label or failure.
const SMALL_CAPS = new Map(
  [0x1d00, 0x299, 0x1d04, 0x1d05, 0x1d07, 0xa730, 0x262,
    0x29c, 0x26a, 0x1d0a, 0x1d0b, 0x29f, 0x1d0d, 0x274, 0x1d0f,
    0x1d18, 0x280, 0xa731, 0x1d1b, 0x1d1c, 0x1d20, 0x1d21, 0x28f,
    0x1d22].map((point, index) =>
    [String.fromCodePoint(point),
      'abcdefghijklmnoprstuvwyz'[index]]))
const foldPresentation = (value) => value
  .replace(
    /[\u{1f130}-\u{1f149}\u{1f150}-\u{1f169}\u{1f170}-\u{1f189}\u{1f1e6}-\u{1f1ff}]/gu,
    (ch) => {
      const point = ch.codePointAt(0)
      const start = point >= 0x1f1e6 ? 0x1f1e6
        : point >= 0x1f170 ? 0x1f170
        : point >= 0x1f150 ? 0x1f150 : 0x1f130
      return 'ABCDEFGHIJKLMNOPQRSTUVWXYZ'[point - start]
    })
  .replace(/[^\x00-\x7f]/gu,
    (ch) => SMALL_CAPS.get(ch) ?? ch)
const stripInvisible = (value) => foldLeetReversed(
  foldPresentation(value.normalize('NFKC'))
    .replace(/[\p{Cf}\u034f\u180e\u115f\u1160\u2800\u3164\ufe00-\ufe0f\u{e0100}-\u{e01ef}]/gu, ''));
// Claim names compare normalized, as in the recorder: casing,
// separators, dots, spaces, invisible characters, and
// fullwidth spellings name the same claim.
const normalizeName = (name) =>
  stripInvisible(name).toLowerCase().replace(/[-_.\s]/g, '');
const normClaim = (value) => typeof value === 'string'
  ? stripInvisible(value).trim().toLowerCase() : value;
const FAILURE_STATUSES = new Set([
  'error', 'errored', 'failed', 'failure', 'unsuccessful',
  'denied', 'rejected', 'cancelled', 'canceled', 'expired',
  'timeout', 'timed-out', 'unauthorized', 'forbidden',
  'not-found', 'not-ok', 'pending', 'blocked', 'revoked',
  'invalid', 'declined', 'aborted', 'skipped', 'partial',
  'incomplete', 'unconfirmed', 'not-confirmed', 'unknown',
  'disconnected', 'offline', 'rate-limited', 'banned',
  'suspended', 'deleted', 'disabled', 'inactive', 'not-active',
  'manual-pending', 'fixture', 'unavailable', 'gone',
  'internal-error', 'service-unavailable', 'too-many-requests',
]);
// An error payload vetoes beside items in any shape the APIs
// use, not only the one field each plan names: error/errors/
// detail, a non-success code, a failure status/state, a
// failed/truncated flag, or an ok/success/passed false.
// A failure status with words around it ('denied by server')
// is still that failure: match a known status as a
// hyphen-bounded part of the normalized phrase.
const failureStatus = (value) => {
  if (typeof value !== 'string') return false;
  const normalized = stripInvisible(value).toLowerCase()
    .replace(/[^a-z0-9]+/g, '-').replace(/^-|-$/g, '');
  return [...FAILURE_STATUSES].some((status) =>
    normalized === status ||
    normalized.startsWith(`${status}-`) ||
    normalized.endsWith(`-${status}`) ||
    normalized.includes(`-${status}-`));
};
function errorFields(json, top, budget = { left: 100_000 }) {
  if (!json || typeof json !== 'object' || Array.isArray(json)) {
    return false;
  }
  for (const [key, value] of Object.entries(json)) {
    if (budget.left-- <= 0) return true;
    const name = normalizeName(key);
    const present = Array.isArray(value) ? value.length > 0 : Boolean(value);
    const falseClaim = value === false || value === 0 ||
      (typeof value === 'string' &&
        ['false', 'no', 'off', '0'].includes(normClaim(value)));
    const trueFlag = value === true || value === 1 ||
      (typeof value === 'string' &&
        ['true', 'yes', 'on', '1'].includes(normClaim(value)));
    if ((name.startsWith('err') || name === 'haserror' ||
          name === 'iserror' || name.startsWith('failure') ||
          name.startsWith('exception') || name.startsWith('fault')) &&
        present && name !== 'errorfree' &&
        !((name === 'errorcount' || name === 'errorscount' ||
            name === 'failurecount' || name === 'failurescount') &&
          Number(value) === 0) &&
        !(name === 'errorcode' &&
          ['0', 'ok', 'success', 'none'].includes(
            normClaim(String(value))))) {
      return true;
    }
    if (['ok', 'success', 'successful', 'issuccess', 'succeeded',
        'passed', 'complete', 'completed', 'done', 'verified',
        'confirmed', 'authenticated', 'authorized', 'valid',
        'available'].includes(name) && falseClaim) return true;
    if (['failed', 'truncated', 'incomplete', 'partial',
      'cancelled', 'canceled', 'expired', 'denied', 'rejected',
      'revoked', 'blocked', 'skipped', 'aborted', 'declined',
      'pending', 'loading', 'inactive', 'banned', 'suspended',
      'disabled', 'deleted', 'errored', 'unsuccessful',
      'unconfirmed', 'notconfirmed', 'notfound', 'unavailable',
      'gone', 'fixture', 'isfixture', 'mock', 'simulated',
      'dryrun', 'replay'].includes(name) &&
        trueFlag) return true;
    if ((name === 'status' || name === 'state' ||
          name === 'result' || name === 'outcome' ||
          name === 'verdict') && failureStatus(value)) {
      return true;
    }
    if ((name === 'evidencetier' || name === 'tier') &&
        normClaim(value) !== 'live' &&
        normClaim(value) !== 'fetch') return true;
    if (top && name === 'detail' && present) return true;
    if (top && name === 'code' && value != null &&
        !['0', '200', 'ok', 'success'].includes(
          normClaim(String(value)))) return true;
  }
  return false;
}
// A document-level call walks container objects at any depth
// (an error in result.meta.a.b is still the document's
// error) but not arrays: item lists stay per-item, so one
// bad item beside clean ones excludes only itself. Inside
// an item the walk runs through arrays too, so an error in
// its owner/channel/result object excludes that item. Past
// the entry budget the answer is excluded unscanned rather
// than counted clean.
function hasErrorPayload(json, deep = false) {
  const seen = new WeakSet();
  const stack = [[json, true]];
  const budget = { left: 100_000 };
  while (stack.length > 0) {
    const [current, top] = stack.pop();
    if (!current || typeof current !== 'object' || seen.has(current)) {
      continue;
    }
    seen.add(current);
    if (!Array.isArray(current) &&
        errorFields(current, top, budget)) return true;
    // live:false vetoes only at the document top: inside an
    // item it can name a stream state (PeerTube isLive), and
    // an item root is not the document top.
    if (!deep && top && !Array.isArray(current)) {
      for (const [key, value] of Object.entries(current)) {
        const name = normalizeName(key);
        if ((name === 'live' || name === 'islive') &&
            (value === false || value === 0 ||
              (typeof value === 'string' &&
                ['false', 'no', 'off', '0'].includes(
                  normClaim(value))))) return true;
      }
    }
    for (const value of Object.values(current)) {
      if (budget.left-- <= 0) return true;
      if (value && typeof value === 'object' &&
          (deep || !Array.isArray(value))) {
        stack.push([value, false]);
      }
    }
  }
  return false;
}
const countDistinct = (list, idOf) =>
  Array.isArray(list) && list.length <= MAX_ITEMS
    ? new Set(list.filter((item) => !hasErrorPayload(item, true))
        .map(idOf).filter((id) => id != null).map(String)).size
    : 0;
const countWith = (list, key) =>
  countDistinct(list, (item) => (isId(item?.[key]) ? item[key] : null));
const isClaimId = (value) =>
  typeof value === 'string' && /^[0-9a-f]{40}$/.test(value);

export const plans = [
  {
    platform: 'soundcloud',
    // soundcloud_trending_plan: api-v2 /mixed-selections home rows.
    url:
      'https://api-v2.soundcloud.com/mixed-selections?limit=20&linked_partitioning=1',
    needsClientId: true,
    items: (json) => countDistinct(json?.collection, (row) => {
      if (isId(row?.track?.id) && !hasErrorPayload(row.track, true)) {
        return `track:${row.track.id}`;
      }
      if (isId(row?.playlist?.id) &&
          !hasErrorPayload(row.playlist, true)) {
        return `playlist:${row.playlist.id}`;
      }
      const item = Array.isArray(row?.items?.collection) &&
        row.items.collection.length <= MAX_ITEMS
        ? row.items.collection.find(
            (entry) => isId(entry?.id) &&
              !hasErrorPayload(entry, true) &&
              (entry.kind === 'track' || entry.kind === 'playlist'))
        : null;
      return item ? `${item.kind}:${item.id}` : null;
    }),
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
    items: (json) => countDistinct(json?.result?.items,
      (item) => (isClaimId(item?.claim_id) ? item.claim_id : null)),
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
    items: (json) => countDistinct(json?.list, (item) =>
      isId(item?.id) &&
        !(item.private === true || item.private === 1 ||
          (typeof item.private === 'string' &&
            ['true', 'yes', '1'].includes(
              item.private.trim().toLowerCase()))) &&
        !(item.published === false || item.published === 0 ||
          (typeof item.published === 'string' &&
            ['false', 'no', '0'].includes(
              item.published.trim().toLowerCase())))
        ? item.id : null),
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
    items: (json) => {
      if (!Array.isArray(json?.data) || json.data.length > MAX_ITEMS) {
        return 0;
      }
      // An item naming itself under two id keys links those
      // names, so a second listing under either is one item.
      const idSets = json.data
        .filter((item) => !hasErrorPayload(item, true))
        .map((item) => ['uuid', 'shortUUID', 'id']
          .filter((key) => isId(item?.[key]))
          .map((key) => `${key}:${item[key]}`))
        .filter((ids) => ids.length > 0);
      const parent = idSets.map((_, i) => i);
      const find = (i) => {
        while (parent[i] !== i) {
          parent[i] = parent[parent[i]];
          i = parent[i];
        }
        return i;
      };
      const owner = new Map();
      idSets.forEach((ids, i) => {
        for (const id of ids) {
          if (owner.has(id)) parent[find(i)] = find(owner.get(id));
          else owner.set(id, i);
        }
      });
      return new Set(idSets.map((_, i) => find(i))).size;
    },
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
      url.length <= 2048 &&
      url.startsWith('https://a-v2.sndcdn.com/assets/') &&
      url.endsWith('.js') &&
      !scripts.includes(url)
    ) {
      scripts.push(url);
    }
  }
  // Latest scripts first, as the shell scrape does. The
  // whole scrape is capped too, not only each script.
  let downloaded = 0;
  for (const url of scripts.reverse().slice(0, 32)) {
    if (downloaded >= 32 * 1024 * 1024) break;
    try {
      const script = await fetchImpl(url, {
        headers: HEADERS,
        redirect: 'manual',
        signal: AbortSignal.timeout(TIMEOUT_MS),
      });
      if (!script.ok) continue;
      const body = await readBounded(script);
      if (body === null) continue;
      downloaded += body.length;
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
  const payloadError = json
    ? plan.error?.(json) ??
      (hasErrorPayload(json) ? 'API error' : null)
    : null;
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
  const opts = { json: false, dryRun: false, only: null, help: false };
  for (let i = 0; i < argv.length; i++) {
    const arg = argv[i];
    if (arg === '--json') opts.json = true;
    else if (arg === '--dry-run') opts.dryRun = true;
    else if (arg === '--help' || arg === '-h') opts.help = true;
    else if (arg === '--only') {
      // A repeated --only must not silently drop the
      // platforms the first one asked to check.
      if (opts.only) throw new Error('--only given twice');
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
  // Checking nothing is not a clean run.
  if (selected.length === 0) throw new Error('no platforms selected');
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
          : (() => {
              const name = /^[A-Za-z][A-Za-z0-9]{0,63}$/
                .test(error.name ?? '') ? error.name : 'Error';
              const code = error.cause?.code ?? error.cause?.name;
              return typeof code === 'string' &&
                /^[A-Za-z][A-Za-z0-9_-]{0,63}$/.test(code)
                ? `${name} (${code})` : name;
            })(),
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
  if (opts.help) {
    console.log(
      'usage: node external-trending-live.mjs [--json] [--dry-run] ' +
        '[--only soundcloud,peertube,rumble]');
    return;
  }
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
  try {
    await main();
  } catch (error) {
    // Argument errors only; their messages never echo the
    // argument, and a stack trace would add nothing.
    console.error(error.message);
    process.exitCode = 2;
  }
}
