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
//   node rust/bridge/external-trending-live.mjs [--json] [--dry-run]
//
// --dry-run prints the planned requests and exits without
// touching the network. A live run exits 0 when every platform
// answered HTTP 200 with at least one item, 1 otherwise; a
// platform that blocks or errors is reported as-is, that is
// the point.

const TIMEOUT_MS = 15_000;
const HEADERS = { 'User-Agent': 'OpenTubeX', Accept: 'application/json' };

// The first-page request each external_home_* plan module names,
// with the item list its parser reads. Page size 20 everywhere
// the plan pages (PAGE_SIZE in the core platform modules).
const DM_VIDEO_FIELDS =
  'id,title,owner,owner.screenname,owner.username,owner.avatar_80_url,thumbnail_360_url,created_time,start_time,duration,views_total,mode,onair,private,published';

const plans = [
  {
    platform: 'soundcloud',
    // soundcloud_trending_plan: api-v2 /charts, top, all music.
    url:
      'https://api-v2.soundcloud.com/charts?kind=top' +
      `&genre=${encodeURIComponent('soundcloud:genres:all-music')}` +
      '&limit=20&linked_partitioning=1',
    needsClientId: true,
    items: (json) => json?.collection?.length,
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
    items: (json) => json?.result?.items?.length,
  },
  {
    platform: 'rumble',
    // rumble_home_plan: the front page HTML, video-item blocks.
    url: 'https://rumble.com/',
    accept: 'text/html',
    items: (_json, text) =>
      text.match(/class="[^"]*\bvideo-item\b(?!-)[^"]*"/g)?.length ?? 0,
  },
  {
    platform: 'dailymotion',
    // dailymotion_home_request: public video list, sort=trending.
    url:
      'https://api.dailymotion.com/videos' +
      `?fields=${encodeURIComponent(DM_VIDEO_FIELDS)}` +
      '&sort=trending&limit=20&page=1',
    items: (json) => json?.list?.length,
  },
  {
    platform: 'bilibili',
    // bilibili_home_request(Popular): web API popular list.
    url: 'https://api.bilibili.com/x/web-interface/popular?pn=1&ps=20',
    items: (json) => json?.data?.list?.length,
  },
  {
    platform: 'mediaccc',
    // ccc_home_request: the full conference list.
    url: 'https://api.media.ccc.de/public/conferences',
    items: (json) => json?.conferences?.length,
  },
  {
    platform: 'peertube',
    // peertube_trending_url: -trending on the default search
    // server (sepiasearch.org), NSFW excluded.
    url:
      'https://sepiasearch.org/api/v1/videos' +
      '?start=0&count=20&sort=-trending&nsfw=false',
    items: (json) => json?.data?.length,
  },
];

const pathOf = (url) => {
  const u = new URL(url);
  return `${u.host}${u.pathname}`;
};

// SoundCloud web-app client_id scrape, mirrored from
// external-platforms-harness.mjs (shell: soundcloud.rs). The
// value is returned to the caller and never printed.
async function scrapeSoundCloudClientId() {
  const home = await fetch('https://soundcloud.com/', {
    headers: HEADERS,
    signal: AbortSignal.timeout(TIMEOUT_MS),
  });
  if (!home.ok) throw new Error(`home page HTTP ${home.status}`);
  const html = await home.text();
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
      const found = (await script.text()).match(
        /client_id\s*:\s*"([A-Za-z0-9]{32})"/,
      );
      if (found) return found[1];
    } catch {
      // A failed script is skipped, like the shell scrape.
    }
  }
  throw new Error('SoundCloud client ID not found');
}

async function check(plan) {
  let url = plan.url;
  if (plan.needsClientId) {
    url += `&client_id=${await scrapeSoundCloudClientId()}`;
  }
  const response = await fetch(url, {
    method: plan.body ? 'POST' : 'GET',
    headers: plan.body
      ? { ...HEADERS, 'Content-Type': 'application/json' }
      : { ...HEADERS, Accept: plan.accept ?? HEADERS.Accept },
    body: plan.body ? JSON.stringify(plan.body) : undefined,
    signal: AbortSignal.timeout(TIMEOUT_MS),
  });
  const text = await response.text();
  let json = null;
  try {
    json = JSON.parse(text);
  } catch {
    // Judged by status and the text item count alone.
  }
  const items = plan.items(json, text) ?? 0;
  return {
    platform: plan.platform,
    request: pathOf(plan.url),
    status: response.status,
    items,
    ok: response.status === 200 && items > 0,
  };
}

async function main() {
  const args = process.argv.slice(2);
  for (const arg of args) {
    if (arg !== '--json' && arg !== '--dry-run') {
      throw new Error(`unknown argument: ${arg}`);
    }
  }
  if (args.includes('--dry-run')) {
    console.log(
      JSON.stringify(
        {
          anonymous: true,
          requests: plans.map((plan) => ({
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

  const results = [];
  for (const plan of plans) {
    try {
      results.push(await check(plan));
    } catch (error) {
      results.push({
        platform: plan.platform,
        request: pathOf(plan.url),
        status: null,
        items: 0,
        ok: false,
        note: error.cause?.code || error.name || error.message,
      });
    }
  }

  if (args.includes('--json')) {
    console.log(
      JSON.stringify(
        { harness: 'opentubex-external-trending-live', anonymous: true, results },
        null,
        2,
      ),
    );
  } else {
    for (const result of results) {
      console.log(
        `${result.platform}: ${result.ok ? 'OK' : 'FAILED'} ` +
          `${result.request} -> HTTP ${result.status ?? 'none'} ` +
          `items=${result.items}${result.note ? ` ${result.note}` : ''}`,
      );
    }
  }
  process.exitCode = results.every((result) => result.ok) ? 0 : 1;
}

await main();
