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
  // A declared length past the cap is refused before reading;
  // a lying header is still caught by the reader count below.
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


const defaults = {
  soundcloud: 'marshmello',
  bilibili: '2',
  dailymotion: 'dailymotion',
  peertube: 'thelinuxexperiment_channel@tilvids.com',
  mediaccc: '38c3',
};

export function parseArgs(argv) {
  const opts = { ...defaults, json: false, dryRun: false };
  const seen = new Set();
  for (let i = 0; i < argv.length; i++) {
    const arg = argv[i];
    if (arg === '--json') opts.json = true;
    else if (arg === '--dry-run') opts.dryRun = true;
    else if (arg === '--help') opts.help = true;
    else if (arg.startsWith('--') && arg.slice(2) in defaults) {
      // A repeated target must not silently replace the
      // earlier one the run was asked to check.
      if (seen.has(arg)) throw new Error(`${arg} given twice`);
      seen.add(arg);
      const value = argv[++i];
      if (!value || value.startsWith('--')) {
        throw new Error(`${arg} needs a value`);
      }
      // No platform target is longer than a hostname; a longer
      // value is a pasted credential or junk, never echoed.
      if (value.length > 254) throw new Error(`${arg} value too long`);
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
  (typeof value === 'string' &&
    /^[A-Za-z0-9][\w.:-]{0,127}$/.test(value) &&
    !/^(0+|false|null|undefined|none|error)$/i.test(value)) ||
  (typeof value === 'number' && Number.isSafeInteger(value) && value > 0);
// An error payload vetoes in any shape and spelling the APIs
// use: error/errorMessage/error_code beside items, an errors
// list, a detail message, a non-success code, a failure
// status/state, a failed flag, or an ok/success/passed false
// (or 0) is not a clean answer however many items ride along.
// Generic code/detail only veto at the top of a document: a
// nested language code or detail field is metadata, not an
// error. Inside an item the check runs deep, so an error in
// its owner/channel/result object excludes that item; a
// document-level call stays shallow, so one bad item beside
// clean ones excludes only itself.
// A leetspeak, reversed, ROT13, or Atbash spelling names
// the same label or failure as its plain form: t0k3n,
// p@ssw0rd, nekot, gbxra, and glpvm are the token and
// password labels, f41led, deliaf, snvyrq, and uzrovw
// the failure. Fold a word only when the folded form is a known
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
const rot13 = (word) => word.replace(/[a-z]/g, (ch) =>
  String.fromCharCode((ch.charCodeAt(0) - 84) % 26 + 97));
const atbash = (word) => word.replace(/[a-z]/g, (ch) =>
  String.fromCharCode(219 - ch.charCodeAt(0)));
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
  // Three letters minimum, as in the recorder: pvb and
  // xrl are key, but a two-letter word stays unfolded.
  if (lower.length >= 3) {
    candidates.push(rot13(lower), atbash(lower));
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
  'suspended', 'deleted', 'disabled', 'inactive',
  'not-active', 'manual-pending', 'fixture', 'fetch',
  'unavailable', 'gone', 'internal-error',
  'service-unavailable', 'too-many-requests',
]);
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
  if (!json || typeof json !== 'object') return false;
  for (const [key, value] of Object.entries(json)) {
    if (budget.left-- <= 0) return true;
    const name = normalizeName(key);
    const present = Array.isArray(value) ? value.length > 0 : Boolean(value);
    if (name === 'errorcode') {
      if (present &&
          !['0', 'ok', 'success', 'none'].includes(
            normClaim(String(value)))) {
        return true;
      }
    } else if (['errorcount', 'errorscount', 'failurecount',
      'failurescount'].includes(name)) {
      if (Number(value) > 0) return true;
    } else if (((name.startsWith('err') || name === 'haserror' ||
        name === 'iserror' ||
        name.startsWith('failure') || name.startsWith('exception') ||
        name.startsWith('fault')) && present &&
        name !== 'errorfree') ||
        (['ok', 'success', 'successful', 'issuccess', 'succeeded',
          'passed', 'complete', 'completed', 'done', 'verified',
          'confirmed', 'authenticated', 'authorized', 'valid',
          'available'].includes(name) &&
          (value === false || value === 0 ||
            (typeof value === 'string' &&
              ['false', 'no', 'off', '0'].includes(
                normClaim(value))))) ||
        (['truncated', 'incomplete', 'partial', 'cancelled',
          'canceled', 'expired', 'denied', 'rejected', 'revoked',
          'blocked', 'skipped', 'aborted', 'declined', 'banned',
          'suspended', 'disabled', 'deleted', 'errored',
          'unsuccessful', 'unconfirmed', 'notconfirmed',
          'pending', 'loading', 'inactive', 'notfound',
          'unavailable', 'gone', 'fixture', 'isfixture',
          'mock', 'simulated', 'dryrun', 'replay'].includes(name) &&
          (value === true || value === 1 ||
            (typeof value === 'string' &&
              ['true', 'yes', 'on', '1'].includes(
                normClaim(value))))) ||
        (['failed', 'hasfailed', 'isfailed', 'failedat'].includes(name) &&
          present &&
          !(typeof value === 'string' &&
            ['false', 'no', 'off', '0'].includes(
              normClaim(value)))) ||
        ((name === 'status' || name === 'state' ||
            name === 'result' || name === 'outcome' ||
            name === 'verdict') && failureStatus(value)) ||
        ((name === 'evidencetier' || name === 'tier') &&
          normClaim(value) !== 'live' &&
          normClaim(value) !== 'fetch') ||
        (top && name === 'detail' && present) ||
        (top && name === 'code' && value != null &&
          !['0', '200', 'ok', 'success'].includes(
            normClaim(String(value))))) {
      return true;
    }
  }
  return false;
}
function hasErrors(json, deep = false) {
  // Iterative with an entry budget, like the recorder beside
  // this file: past the budget the answer is excluded
  // unscanned rather than counted clean. A document-level
  // call walks container objects at any depth (an error in
  // result.meta.a.b is still the document's error) but not
  // arrays: item lists stay per-item, so one bad item beside
  // clean ones excludes only itself. Inside an item the
  // walk runs through arrays too.
  const seen = new WeakSet();
  const stack = [[json, true]];
  const budget = { left: 100_000 };
  while (stack.length > 0) {
    const [current, top] = stack.pop();
    if (!current || typeof current !== 'object' || seen.has(current)) {
      continue;
    }
    seen.add(current);
    if (!Array.isArray(current) && errorFields(current, top, budget)) {
      return true;
    }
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
// A page that answers with more items than any of these APIs
// page at (conference talks included) is schema drift or a
// flood, not evidence: it counts as zero, never truncated
// into a clean page.
const MAX_ITEMS = 10_000;
// Distinct identities only: the same item listed twice is one
// item of evidence, however often the page repeats it, and an
// item naming itself under two id keys (bvid beside aid, uuid
// beside id) links those names, so a second listing under
// either name is still the same item.
function countIdentities(idSets) {
  if (idSets.length > MAX_ITEMS) return 0;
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
}
const countWith = (list, keys) =>
  Array.isArray(list) && list.length <= MAX_ITEMS
    ? countIdentities(list
        .filter((item) => !hasErrors(item, true))
        .map((item) => keys
          .filter((k) => isId(item?.[k]))
          .map((k) => `${k}:${item[k]}`))
        .filter((ids) => ids.length > 0))
    : 0;
const countDistinct = (items, idOf) =>
  items.length > MAX_ITEMS
    ? 0
    : new Set(items.map(idOf).filter((id) => id != null).map(String)).size;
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
  typeof value === 'string' && value.length <= 100 &&
  /^@?[A-Za-z0-9._-]+$/.test(value);
const shownTarget = (value) =>
  typeof value === 'string' && value.length <= 254 &&
  (isPlainTarget(value) || /^[A-Za-z0-9._-]+@[A-Za-z0-9.-]+$/.test(value))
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
    const code = error.cause?.code;
    throw new Error(`${label}: ${typeof code === 'string' &&
      /^[A-Z][A-Z0-9_]{1,63}$/.test(code) ? code : 'fetch failed'}`);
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
    const code = error.cause?.code;
    throw new Error(`home page: ${typeof code === 'string' &&
      /^[A-Z][A-Z0-9_]{1,63}$/.test(code) ? code : 'fetch failed'}`);
  }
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
  // Latest scripts first, as the shell scrape does. The whole
  // scrape is capped too, not only each script: 32 scripts at
  // the per-body cap would otherwise pull a quarter gigabyte
  // hunting one client_id.
  let downloaded = 0;
  for (const url of scripts.reverse().slice(0, 32)) {
    if (downloaded >= 32 * 1024 * 1024) break;
    try {
      const script = await fetch(url, {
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
  const items = Array.isArray(tracks.json?.collection) &&
      tracks.json.collection.length <= MAX_ITEMS
    ? countDistinct(tracks.json.collection.filter((item) =>
        isId(item?.id) && !hasErrors(item, true) &&
        (item.kind == null || item.kind === 'track') &&
        (item.user_id == null || String(item.user_id) === String(userId)) &&
        (item.user?.id == null || String(item.user.id) === String(userId)) &&
        (item.user?.permalink == null ||
          sameTarget(item.user.permalink, permalink.replace(/^@/, ''))),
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
  if (!/^[0-9]{1,20}$/.test(String(mid))) {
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
  // Known means an actual live status for this uid (the
  // live_status the app parser reads, 0 offline or 1 live),
  // not any non-empty object keyed by the mid.
  const liveStatus = liveEntry?.live_status ?? liveEntry?.liveStatus;
  const liveKnown =
    live.json?.code === 0 &&
    liveEntry != null &&
    typeof liveEntry === 'object' &&
    !Array.isArray(liveEntry) &&
    (liveStatus === 0 || liveStatus === 1) &&
    (liveEntry.uid == null || String(liveEntry.uid) === String(mid));
  return {
    ok:
      space.status === 200 &&
      space.json?.code === 0 &&
      !hasErrors(space.json) &&
      !hasErrors(space.json?.data) &&
      !hasErrors(space.json?.data?.card) &&
      !hasErrors(space.json?.data?.archive) &&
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
  const items = Array.isArray(page.json?.list) &&
      page.json.list.length <= MAX_ITEMS
    ? countDistinct(page.json.list.filter((item) => {
        const ownerId = item?.owner != null &&
          typeof item.owner === 'object' ? item.owner.id : item?.owner;
        const ownerName = item?.['owner.username'] ??
          (item?.owner != null && typeof item.owner === 'object'
            ? item.owner.username
            : undefined);
        return isId(item?.id) && !hasErrors(item, true) &&
          !(item.private === true || item.private === 1 ||
            (typeof item.private === 'string' &&
              ['true', 'yes', '1'].includes(
                item.private.trim().toLowerCase()))) &&
          !(item.published === false || item.published === 0 ||
            (typeof item.published === 'string' &&
              ['false', 'no', '0'].includes(
                item.published.trim().toLowerCase()))) &&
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
  if (typeof id !== 'string' || id.length > 354) {
    return { ok: false, steps: [], items: 0, note: 'target must be name@host' };
  }
  const at = id.lastIndexOf('@');
  const name = id.slice(0, at);
  const host = id.slice(at + 1);
  // A PeerTube instance is a public hostname; an IP literal or
  // a local name would point the anonymous fetch at the local
  // network instead of an instance. Labels are validated one
  // by one: a hex label is an IP literal in disguise (the URL
  // parser reads 0x7f.0.0.1 as 127.0.0.1), an all-numeric
  // suffix is an address, and empty or hyphen-edged labels
  // are not hostnames at all.
  const labels = host.split('.');
  if (!isPlainTarget(name) || name.startsWith('@') ||
      host.length > 253 || labels.length < 2 ||
      labels.some((label) =>
        !/^[A-Za-z0-9](?:[A-Za-z0-9-]{0,61}[A-Za-z0-9])?$/.test(label) ||
        /^0x[0-9a-f]+$/i.test(label)) ||
      /^[0-9]+$/.test(labels.at(-1)) ||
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
  const items = Array.isArray(page.json?.data) &&
      page.json.data.length <= MAX_ITEMS
    ? countIdentities(page.json.data.filter((item) => {
        const itemChannel = item?.channel;
        const channelName = itemChannel != null &&
          typeof itemChannel.name === 'string' &&
          typeof itemChannel.host === 'string'
          ? `${itemChannel.name}@${itemChannel.host}`
          : null;
        return ['uuid', 'shortUUID', 'id'].some((k) => isId(item?.[k])) &&
          !hasErrors(item, true) &&
          (item.channelId == null || channel.json?.id == null ||
            String(item.channelId) === String(channel.json.id)) &&
          (itemChannel?.id == null || channel.json?.id == null ||
            String(itemChannel.id) === String(channel.json.id)) &&
          (itemChannel == null || channelName !== null ||
            itemChannel.id != null) &&
          (channelName === null || sameTarget(channelName, id));
      }).map((item) => ['uuid', 'shortUUID', 'id']
        .filter((k) => isId(item[k]))
        .map((k) => `${k}:${item[k]}`)))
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
      !hasErrors(channel.json?.account) &&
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
          tier: 'fetch',
          passed: false,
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
      // Only this file's own bounded messages are reported; an
      // unexpected error's text could carry a request URL and
      // the credential riding in its query.
      const known =
        /^[a-z ]+: ([A-Z][A-Z0-9_]*|fetch failed|response too large)$/.test(
          error.message) ||
        /^home page( HTTP \d+| response too large)?$/.test(error.message) ||
        error.message === 'SoundCloud client ID not found';
      results.push({
        platform: name,
        target: shownTarget(opts[name]),
        ok: false,
        steps: [],
        items: 0,
        note: known ? error.message : 'fetch failed',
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
  try {
    await main();
  } catch (error) {
    // Argument errors only, and their messages never echo the
    // argument; a stack trace would add nothing but noise.
    console.error(error.message);
    process.exitCode = 2;
  }
}
