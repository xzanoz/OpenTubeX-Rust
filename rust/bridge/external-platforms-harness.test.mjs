// Offline tests for external-platforms-harness.mjs against a
// mock global fetch: argument handling and the verdict rules
// that keep a swallowed error or an identity-less list from
// reading as a clean anonymous page. No network, no account.

import assert from 'node:assert/strict';
import test from 'node:test';

import { parseArgs, platforms } from './external-platforms-harness.mjs';

const run = Object.fromEntries(platforms);
const CLIENT_ID = 'a'.repeat(32);

function mockFetch(routes) {
  const seen = [];
  globalThis.fetch = async (url) => {
    seen.push(String(url));
    for (const [match, answer] of routes) {
      if (String(url).includes(match)) {
        return typeof answer === 'string'
          ? new Response(answer)
          : Response.json(answer);
      }
    }
    throw new Error(`unexpected request: ${new URL(url).host}`);
  };
  return seen;
}

test('parseArgs rejects a value-less option', () => {
  assert.equal(parseArgs([]).bilibili, '2');
  assert.throws(() => parseArgs(['--bilibili']), /needs a value/);
  assert.throws(() => parseArgs(['--bilibili', '--json']), /needs a value/);
  assert.throws(() => parseArgs(['--nope']), /unknown argument/);
});

test('SoundCloud track permalink and Bilibili empty live data fail', async () => {
  mockFetch([
    ['soundcloud.com/', '<script src="https://a-v2.sndcdn.com/assets/app.js"></script>'],
    ['a-v2.sndcdn.com', `client_id:"${CLIENT_ID}"`],
    ['api-v2.soundcloud.com/resolve', { id: 42, kind: 'track' }],
  ]);
  const track = await run.soundcloud('some-track');
  assert.deepEqual([track.ok, track.items], [false, 0]);

  mockFetch([
    ['app.bilibili.com', {
      code: 0,
      data: { archive: { item: [{ bvid: 'BV1xx411cAAA' }, {}] } },
    }],
    ['api.live.bilibili.com', { code: 0, data: {} }],
  ]);
  const bilibili = await run.bilibili('123456');
  assert.deepEqual([bilibili.ok, bilibili.items], [false, 1]);
});

test('private Dailymotion videos and error payloads do not count', async () => {
  mockFetch([
    ['api.dailymotion.com/user/example/videos', {
      list: [
        { id: 'x1', private: true },
        { id: 'x2', published: false },
        { title: 'no id' },
      ],
    }],
    ['api.dailymotion.com/user/example', { id: 'u1', username: 'example' }],
  ]);
  const dm = await run.dailymotion('example');
  assert.deepEqual([dm.ok, dm.items], [false, 0]);

  mockFetch([
    ['api.media.ccc.de', {
      error: 'gone',
      events: [{ guid: 'g1' }],
    }],
  ]);
  const ccc = await run.mediaccc('38c3');
  assert.deepEqual([ccc.ok, ccc.items], [false, 1]);

  const badTarget = await run.peertube('no-host');
  assert.equal(badTarget.ok, false);
  assert.match(badTarget.note, /name@host/);
});

test('junk identities and PeerTube error fields do not count', async () => {
  mockFetch([
    ['example.com/api/v1/video-channels/chan/videos',
      { error: 'gone', data: [{ uuid: {} }] }],
    ['example.com/api/v1/video-channels/chan', { id: {}, error: 'gone' }],
  ]);
  const peertube = await run.peertube('chan@example.com');
  assert.deepEqual([peertube.ok, peertube.items], [false, 0]);

  mockFetch([['api.media.ccc.de', { events: [{ guid: 0 }, { guid: false }] }]]);
  const ccc = await run.mediaccc('38c3');
  assert.deepEqual([ccc.ok, ccc.items], [false, 0]);

  mockFetch([
    ['api.dailymotion.com/user/example/videos', { list: [{ id: 0 }] }],
    ['api.dailymotion.com/user/example', { id: false }],
  ]);
  const dm = await run.dailymotion('example');
  assert.deepEqual([dm.ok, dm.items], [false, 0]);
});

test('oversized answers fail closed, never parse truncated', async () => {
  mockFetch([['api.media.ccc.de', 'x'.repeat(8 * 1024 * 1024 + 1)]]);
  await assert.rejects(run.mediaccc('38c3'), /response too large/);

  mockFetch([['soundcloud.com/', 'x'.repeat(2 * 1024 * 1024 + 1)]]);
  await assert.rejects(run.soundcloud('example'),
    /home page response too large/);
});

test('a clean answer for another target is not this target proof', async () => {
  mockFetch([
    ['https://soundcloud.com/', '<script src="https://a-v2.sndcdn.com/assets/app.js"></script>'],
    ['a-v2.sndcdn.com', `client_id:"${CLIENT_ID}"`],
    ['api-v2.soundcloud.com/resolve',
      { id: 42, kind: 'user', permalink: 'someoneelse' }],
  ]);
  assert.deepEqual(
    [(await run.soundcloud('example')).ok], [false]);

  mockFetch([
    ['app.bilibili.com', {
      code: 0,
      data: {
        card: { mid: '999' },
        archive: { item: [{ bvid: 'BV1xx411cAAA' }] },
      },
    }],
    ['api.live.bilibili.com', { code: 0, data: { 123456: {} } }],
  ]);
  const bilibili = await run.bilibili('123456');
  assert.deepEqual([bilibili.ok, bilibili.items], [false, 1]);

  mockFetch([
    ['api.dailymotion.com/user/example/videos', { list: [{ id: 'x1' }] }],
    ['api.dailymotion.com/user/example',
      { id: 'u1', username: 'someoneelse' }],
  ]);
  const dm = await run.dailymotion('example');
  assert.deepEqual([dm.ok, dm.items], [false, 1]);

  mockFetch([
    ['example.com/api/v1/video-channels/chan/videos',
      { data: [{ uuid: 'u-1' }] }],
    ['example.com/api/v1/video-channels/chan',
      { id: 1, name: 'other', host: 'example.com' }],
  ]);
  const peertube = await run.peertube('chan@example.com');
  assert.deepEqual([peertube.ok, peertube.items], [false, 1]);

  mockFetch([['api.media.ccc.de',
    { acronym: '37c3', events: [{ guid: 'g1' }] }]]);
  const ccc = await run.mediaccc('38c3');
  assert.deepEqual([ccc.ok, ccc.items], [false, 1]);

  // The same target, differing only in case, still passes.
  mockFetch([
    ['api.dailymotion.com/user/example/videos', { list: [{ id: 'x1' }] }],
    ['api.dailymotion.com/user/example',
      { id: 'u1', username: 'Example' }],
  ]);
  assert.equal((await run.dailymotion('example')).ok, true);
  mockFetch([['api.media.ccc.de',
    { acronym: '38C3', events: [{ guid: 'g1' }] }]]);
  assert.equal((await run.mediaccc('38c3')).ok, true);
});

test('duplicate targets and claim-shaped errors veto', async () => {
  assert.throws(
    () => parseArgs(['--bilibili', '1', '--bilibili', '2']),
    /given twice/);
  for (const payload of [
    { acronym: '38c3', ok: 'False', events: [{ guid: 'g1' }] },
    { acronym: '38c3', truncated: true, events: [{ guid: 'g1' }] },
    { acronym: '38c3', status: 'failed.', events: [{ guid: 'g1' }] },
    { acronym: '38c3', events: [{ guid: 'a/b' }] },
  ]) {
    mockFetch([['api.media.ccc.de', payload]]);
    const result = await run.mediaccc('38c3');
    assert.equal(result.ok, false, JSON.stringify(payload));
  }
});

test('container errors, junk ids, and string flags do not pass', async () => {
  for (const payload of [
    { acronym: '38c3', meta: { error: 'gone' }, events: [{ guid: 'g1' }] },
    { acronym: '38c3', status: 'internal_error', events: [{ guid: 'g1' }] },
    { acronym: '38c3', successful: false, events: [{ guid: 'g1' }] },
    { acronym: '38c3', result: 'failed', events: [{ guid: 'g1' }] },
    { acronym: '38c3', events: [{ guid: '0' }] },
    { acronym: '38c3', events: [{ guid: 'error' }] },
  ]) {
    mockFetch([['api.media.ccc.de', payload]]);
    const result = await run.mediaccc('38c3');
    assert.equal(result.ok, false, JSON.stringify(payload));
  }
  // Private/unpublished in string form are still not rendered.
  mockFetch([
    ['api.dailymotion.com/user/example/videos', {
      list: [{ id: 'x1', private: 'true', published: 'false' }],
    }],
    ['api.dailymotion.com/user/example', { id: 'u1', username: 'example' }],
  ]);
  assert.deepEqual(
    [(await run.dailymotion('example')).items], [0]);
  // A live entry must name an actual live status for this uid.
  for (const entry of [{ foo: 1 }, { uid: 999, liveStatus: 0 }]) {
    mockFetch([
      ['app.bilibili.com', {
        code: 0,
        data: {
          card: { mid: 2 },
          archive: { item: [{ bvid: 'BV1' }] },
        },
      }],
      ['api.live.bilibili.com', { code: 0, data: { 2: entry } }],
    ]);
    assert.equal((await run.bilibili('2')).ok, false, JSON.stringify(entry));
  }
});

test('deep container errors, status phrases, fixture labels veto', async () => {
  // An error nested past the old depth cap, a failure status
  // with words around it, and a fixture/not-live label at the
  // document top each veto beside clean items.
  for (const extra of [
    { meta: { a: { b: { c: { d: { e: { error: 'x' } } } } } } },
    { status: 'denied by server' },
    { fixture: true },
    { live: false },
  ]) {
    mockFetch([['api.media.ccc.de', {
      acronym: '38c3', events: [{ guid: 'g1' }], ...extra,
    }]]);
    assert.equal((await run.mediaccc('38c3')).ok, false,
      JSON.stringify(extra));
  }
});

test('normalized claim spellings veto like their plain forms', async () => {
  for (const extra of [
    { 'ｃｏｄｅ': 403 },
    { 'de\u200btail': 'gone' },
    { 'ｅｒｒｏｒ': 'gone' },
    { status: 'ｄｅｎｉｅｄ by server' },
    { ok: 'ｆａｌｓｅ' },
    { meta: { 'error.message': 'gone' } },
    { '3rr0r': 'gone' },
    { rorre: 'gone' },
    { st4tus: 'f41led' },
    { sutats: 'deliaf' },
    { ok: 'f41se' },
    { f41led: true },
    { deliaf: true },
    { reebe: 'gone' },
    { viili: 'gone' },
    { uzrovw: true },
    { hgzgfh: 'uzrovw' },
    { ok: 'uzohv' },
    { ['\ua731\u1d1b\u1d00\u1d1b\u1d1c\ua731']: 'failed' },
    { status: '\u{1f155}\u{1f150}\u{1f158}\u{1f15b}\u{1f154}\u{1f153}' },
    { ['\u{1f1ea}\u{1f1f7}\u{1f1f7}\u{1f1f4}\u{1f1f7}']: 'gone' },
  ]) {
    mockFetch([['api.media.ccc.de', {
      acronym: '38c3', events: [{ guid: 'g1' }], ...extra,
    }]]);
    assert.equal((await run.mediaccc('38c3')).ok, false,
      JSON.stringify(extra));
  }
});
