// Offline tests for external-trending-live.mjs: the SoundCloud,
// PeerTube, and Rumble trending fetch tier against a mock fetch.
// No network, and no YouTube host is ever requested.

import assert from 'node:assert/strict';
import test from 'node:test';

import { parseArgs, runTrending } from './external-trending-live.mjs';

const CLIENT_ID = 'a'.repeat(32);

function mockFetch(overrides = {}) {
  const seen = [];
  const seenOptions = [];
  const fetchImpl = async (url, options = {}) => {
    seen.push(url);
    seenOptions.push(options);
    if (url === 'https://soundcloud.com/') {
      return new Response(
        '<script src="https://a-v2.sndcdn.com/assets/app.js"></script>',
        { headers: { 'content-type': 'text/html' } },
      );
    }
    if (url === 'https://a-v2.sndcdn.com/assets/app.js') {
      return new Response(`client_id:"${CLIENT_ID}"`);
    }
    if (url.startsWith('https://api-v2.soundcloud.com/mixed-selections')) {
      assert.ok(url.includes(`client_id=${CLIENT_ID}`));
      return overrides.soundcloud ??
        Response.json({ collection: [
          { kind: 'selection', items: { collection: [{ kind: 'track', id: 1 }] } },
          { kind: 'selection', items: { collection: [{ kind: 'playlist', id: 2 }] } },
          { kind: 'selection', items: { collection: [] } },
        ] });
    }
    if (url.startsWith('https://tilvids.com/api/v1/videos')) {
      assert.ok(url.includes('sort=-trending'));
      return overrides.peertube ?? Response.json({ data: [{ uuid: 'u-1' }, { name: 'no id' }] });
    }
    if (url === 'https://rumble.com/') {
      return overrides.rumble ??
        new Response(
        '<article class="video-item "><a href="/v1abc-x.html"></a></article>',
        {
          headers: { 'content-type': 'text/html' },
        });
    }
    throw new Error(`unexpected request: ${new URL(url).host}`);
  };
  return { fetchImpl, seen, seenOptions };
}

test('parseArgs --only selects known platforms only', () => {
  assert.deepEqual(
    parseArgs(['--only', 'soundcloud,peertube,rumble']).only,
    ['soundcloud', 'peertube', 'rumble'],
  );
  assert.throws(() => parseArgs(['--only', 'youtube']), /unknown platform/);
  assert.throws(() => parseArgs(['--only']), /needs a/);
  // An empty selection must not run zero platforms and exit 0.
  assert.throws(() => parseArgs(['--only', ',']), /needs a/);
  assert.throws(() => parseArgs(['--nope']), /unknown argument/);
  // A pasted credential is never echoed back as a name.
  assert.throws(() => parseArgs(['--only', 'planted-secret']),
    (error) => !error.message.includes('planted'));
  assert.throws(() => parseArgs(['--planted-secret']),
    (error) => !error.message.includes('planted'));
});

test('clean fetches are fetch tier only, passed stays false', async () => {
  const { fetchImpl, seen, seenOptions } = mockFetch();
  const report = await runTrending(
    ['soundcloud', 'peertube', 'rumble'],
    fetchImpl,
  );
  assert.equal(report.tier, 'fetch');
  assert.equal(report.passed, false);
  assert.deepEqual(
    report.results.map((r) => [r.platform, r.ok, r.items, r.passed, r.error]),
    [
      ['soundcloud', true, 2, false, null],
      ['rumble', true, 1, false, null],
      ['peertube', true, 1, false, null],
    ],
  );
  assert.ok(report.results.every((r) => r.tier === 'fetch'));
  assert.ok(!JSON.stringify(report).includes(CLIENT_ID));
  assert.ok(seen.every((url) => !new URL(url).host.includes('youtube')));
  // No fetch follows a redirect to another host, the
  // SoundCloud scrape included.
  assert.ok(seenOptions.every((options) => options.redirect === 'manual'));
});

test('Rumble challenge and PeerTube 400 are honest errors, not passes', async () => {
  const { fetchImpl } = mockFetch({
    rumble: new Response(
      '<title>Just a moment...</title>' +
        '<article class="video-item "><a href="/v1abc-x.html"></a></article>',
      {
        status: 403,
        headers: {
          'content-type': 'text/html',
          'cf-mitigated': 'challenge',
        },
      },
    ),
    peertube: Response.json({ error: 'bad sort' }, { status: 400 }),
    soundcloud: Response.json({}, { status: 404 }),
  });
  const report = await runTrending(
    ['soundcloud', 'peertube', 'rumble'],
    fetchImpl,
  );
  assert.equal(report.passed, false);
  const byPlatform = Object.fromEntries(
    report.results.map((r) => [r.platform, r]),
  );
  assert.equal(byPlatform.rumble.ok, false);
  assert.equal(byPlatform.rumble.browserCheck, true);
  assert.match(byPlatform.rumble.error, /browser-check/);
  assert.equal(byPlatform.peertube.ok, false);
  assert.equal(byPlatform.peertube.error, 'HTTP 400');
  assert.equal(byPlatform.soundcloud.ok, false);
  assert.equal(byPlatform.soundcloud.error, 'HTTP 404');
  assert.ok(report.results.every((r) => r.passed === false));
});

test('junk identities are not items', async () => {
  const fetchImpl = async (url) => {
    if (url.includes('bilibili')) {
      return Response.json({ code: 0, data: { list: [{ bvid: {} }] } });
    }
    if (url.includes('media.ccc')) {
      return Response.json({ conferences: [{ acronym: false }] });
    }
    if (url.includes('dailymotion')) {
      return Response.json({ list: [{ id: 0 }] });
    }
    throw new Error(`unexpected request: ${new URL(url).host}`);
  };
  const report = await runTrending(
    ['bilibili', 'mediaccc', 'dailymotion'], fetchImpl);
  assert.equal(report.passed, false);
  assert.ok(report.results.every((r) => !r.ok && r.items === 0));
});

test('error payload beside items is an error, not a pass', async () => {
  const { fetchImpl } = mockFetch({
    soundcloud: Response.json({
      errors: [{ error_message: 'unauthorized' }],
      collection: [
        { kind: 'selection', items: { collection: [{ kind: 'track', id: 1 }] } },
      ],
    }),
    peertube: Response.json({ detail: 'instance unavailable', data: [{ uuid: 'u' }] }),
  });
  const report = await runTrending(['soundcloud', 'peertube'], fetchImpl);
  assert.equal(report.passed, false);
  assert.deepEqual(
    report.results.map((r) => [r.platform, r.ok, r.items, r.error]),
    [
      ['soundcloud', false, 1, 'api-v2 errors'],
      ['peertube', false, 1, 'API error'],
    ],
  );
});

test('oversized trending answer is an error, never a pass', async () => {
  const fetchImpl = async () =>
    new Response('x'.repeat(8 * 1024 * 1024 + 1));
  const report = await runTrending(['peertube'], fetchImpl);
  assert.equal(report.passed, false);
  assert.deepEqual(
    [report.results[0].ok, report.results[0].error],
    [false, 'response too large']);
});

test('duplicates, floods, generic errors, and empty selection fail', async () => {
  assert.throws(
    () => parseArgs(['--only', 'rumble', '--only', 'peertube']),
    /given twice/);
  await assert.rejects(runTrending([], async () => {
    throw new Error('must not fetch');
  }), /no platforms/);

  const dupes = async () => Response.json({
    list: [{ id: 'a' }, { id: 'a' }, { id: 'b', error: 'gone' }],
  });
  const report = await runTrending(['dailymotion'], dupes);
  assert.deepEqual(
    [report.results[0].ok, report.results[0].items], [true, 1]);

  const errored = async () => Response.json({
    ok: false, list: [{ id: 'a' }],
  });
  const vetoed = await runTrending(['dailymotion'], errored);
  assert.equal(vetoed.results[0].ok, false);

  const flood = async () => Response.json({
    list: Array.from({ length: 10_001 }, (_, i) => ({ id: String(i) })),
  });
  const flooded = await runTrending(['dailymotion'], flood);
  assert.deepEqual(
    [flooded.results[0].ok, flooded.results[0].items], [false, 0]);
});

test('container and nested item errors veto; linked ids count once', async () => {
  const odysee = async () => Response.json({
    result: {
      error: 'gone',
      items: [{ claim_id: 'a'.repeat(40) }],
    },
  });
  const vetoed = await runTrending(['odysee'], odysee);
  assert.deepEqual(
    [vetoed.results[0].ok, vetoed.results[0].passed], [false, false]);

  const peertube = async () => Response.json({
    data: [
      { uuid: 'u1', id: 7, channel: { error: 'gone' } },
      { uuid: 'u2', id: 8 },
      { id: 8 },
    ],
  });
  const report = await runTrending(['peertube'], peertube);
  assert.deepEqual(
    [report.results[0].ok, report.results[0].items], [true, 1]);

  const mediaccc = async () => Response.json({
    conferences: [{ acronym: 'error' }, { acronym: '0' }],
  });
  const junk = await runTrending(['mediaccc'], mediaccc);
  assert.deepEqual(
    [junk.results[0].ok, junk.results[0].items], [false, 0]);
});

test('deep container errors, status phrases, fixture labels veto', async () => {
  for (const extra of [
    { meta: { a: { b: { c: { d: { e: { error: 'x' } } } } } } },
    { status: 'denied by server' },
    { fixture: true },
    { live: false },
  ]) {
    const fetchImpl = async () =>
      Response.json({ data: [{ uuid: 'u1' }], ...extra });
    const report = await runTrending(['peertube'], fetchImpl);
    assert.equal(report.results[0].ok, false, JSON.stringify(extra));
    assert.equal(report.passed, false);
  }
  // A PeerTube VOD item naming isLive:false is stream state,
  // not a not-live claim about the evidence.
  const vod = async () =>
    Response.json({ data: [{ uuid: 'u1', isLive: false }] });
  const report = await runTrending(['peertube'], vod);
  assert.deepEqual(
    [report.results[0].ok, report.results[0].items], [true, 1]);
});

test('normalized claim spellings veto like their plain forms', async () => {
  for (const extra of [
    { 'ｃｏｄｅ': 403 },
    { 'de\u200btail': 'gone' },
    { 'ｅｒｒｏｒ': 'gone' },
    { status: 'ｄｅｎｉｅｄ by server' },
    { ok: 'ｆａｌｓｅ' },
    { '3rr0r': 'gone' },
    { rorre: 'gone' },
    { st4tus: 'f41led' },
    { sutats: 'deliaf' },
    { ok: 'f41se' },
    { f41led: true },
    { deliaf: true },
    { ['\ua731\u1d1b\u1d00\u1d1b\u1d1c\ua731']: 'failed' },
    { status: '\u{1f155}\u{1f150}\u{1f158}\u{1f15b}\u{1f154}\u{1f153}' },
    { ['\u{1f1ea}\u{1f1f7}\u{1f1f7}\u{1f1f4}\u{1f1f7}']: 'gone' },
  ]) {
    const fetchImpl = async () =>
      Response.json({ data: [{ uuid: 'u1' }], ...extra });
    const report = await runTrending(['peertube'], fetchImpl);
    assert.equal(report.results[0].ok, false, JSON.stringify(extra));
    assert.equal(report.passed, false);
  }
});
