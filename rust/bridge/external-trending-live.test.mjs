// Offline tests for external-trending-live.mjs: the SoundCloud,
// PeerTube, and Rumble trending fetch tier against a mock fetch.
// No network, and no YouTube host is ever requested.

import assert from 'node:assert/strict';
import test from 'node:test';

import { parseArgs, runTrending } from './external-trending-live.mjs';

const CLIENT_ID = 'a'.repeat(32);

function mockFetch(overrides = {}) {
  const seen = [];
  const fetchImpl = async (url) => {
    seen.push(url);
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
        Response.json({ collection: [{ track: {} }, { track: {} }] });
    }
    if (url.startsWith('https://tilvids.com/api/v1/videos')) {
      assert.ok(url.includes('sort=-trending'));
      return overrides.peertube ?? Response.json({ data: [{ id: 1 }] });
    }
    if (url === 'https://rumble.com/') {
      return overrides.rumble ??
        new Response('<div class="video-item"></div>', {
          headers: { 'content-type': 'text/html' },
        });
    }
    throw new Error(`unexpected request: ${new URL(url).host}`);
  };
  return { fetchImpl, seen };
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
});

test('clean fetches are fetch tier only, passed stays false', async () => {
  const { fetchImpl, seen } = mockFetch();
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
});

test('Rumble challenge and PeerTube 400 are honest errors, not passes', async () => {
  const { fetchImpl } = mockFetch({
    rumble: new Response(
      '<title>Just a moment...</title><div class="video-item"></div>',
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
