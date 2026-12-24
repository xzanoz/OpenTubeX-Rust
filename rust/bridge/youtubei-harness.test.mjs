// youtubei-harness.mjs offline verdict guards: no browser, no
// network, no library load. The harness is a top-level script, so
// its pure verdict/parser functions are extracted and run against
// hand-built fixtures, the way test-harness.test.mjs guards the
// gate page. This proves the accounting, not a real SABR session.
import assert from 'node:assert/strict'
import { readFile } from 'node:fs/promises'
import test from 'node:test'

const source = await readFile(
  new URL('./youtubei-harness.mjs', import.meta.url), 'utf8')

function extractFunction (name) {
  const start = source.indexOf(`function ${name}(`)
  assert.ok(start >= 0, `${name} present`)
  const end = source.indexOf('\n}\n', start)
  assert.ok(end > start, `${name} ends`)
  return source.slice(start, end + 3)
}

const playedFromSamples = new Function(
  `${extractFunction('playedFromSamples')}; return playedFromSamples`)()

// Samples every 500 ms of wall time, as the --browser page takes.
const samples = (times, extra = {}) => times.map((currentTime, i) => ({
  currentTime, wallMs: i * 500, playbackRate: 1, paused: false, ...extra
}))

test('played time: a seek past 60 s is not a 60 s watch', () => {
  // 2 s played, one seek to 70 s, 2 s more: end minus start is
  // 72 s, watched time is about 4 s.
  const seeked = samples([0, 0.5, 1, 1.5, 2, 70, 70.5, 71, 71.5, 72])
  const result = playedFromSamples(seeked)
  assert.equal(result.seeksDetected, 1)
  assert.ok(result.playedSeconds < 5, `played ${result.playedSeconds}`)
  assert.ok(result.playedSeconds < 60)

  // A seek while paused counts nothing at all.
  const pausedSeek = samples([0, 65], { paused: true })
  assert.deepEqual(playedFromSamples(pausedSeek),
    { playedSeconds: 0, wallSeconds: 0, seeksDetected: 1 })

  // A backward seek is recorded and the replayed span counts
  // once per actual pass.
  const back = samples([10, 10.5, 11, 5, 5.5, 6])
  const backResult = playedFromSamples(back)
  assert.equal(backResult.seeksDetected, 1)
  assert.ok(backResult.playedSeconds < 2.5,
    `played ${backResult.playedSeconds}`)
})

test('played time: honest playback, stalls, and rate', () => {
  // 61 s at 1x in 500 ms steps clears the 60 s tier.
  const honest = samples(Array.from({ length: 123 }, (_, i) => i * 0.5))
  const honestResult = playedFromSamples(honest)
  assert.equal(honestResult.seeksDetected, 0)
  assert.ok(honestResult.playedSeconds >= 60,
    `played ${honestResult.playedSeconds}`)

  // A stall (currentTime frozen while wall time passes) counts
  // only the media time that moved.
  const stalled = samples([0, 0.5, 1, 1, 1, 1, 1.5, 2])
  assert.ok(playedFromSamples(stalled).playedSeconds < 2.5)

  // 2x playback counts media time at the reported rate, and a
  // rate claim cannot launder a jump made at 1x.
  const fast = samples(
    Array.from({ length: 32 }, (_, i) => i), { playbackRate: 2 })
  assert.ok(playedFromSamples(fast).playedSeconds >= 30)
  const laundered = [
    { currentTime: 0, wallMs: 0, playbackRate: 1, paused: false },
    { currentTime: 65, wallMs: 500, playbackRate: 16, paused: false },
    { currentTime: 73, wallMs: 1000, playbackRate: 16, paused: false }
  ]
  assert.ok(playedFromSamples(laundered).playedSeconds < 60)

  // Seek-threshold slack is never credited per sample: media
  // advancing 0.84 s per 0.5 s of wall at 1x is not a seek, but
  // it also cannot clear 60 s inside ~36 s of wall time.
  const slacky = samples(
    Array.from({ length: 73 }, (_, i) => i * 0.84))
  const slackyResult = playedFromSamples(slacky)
  assert.equal(slackyResult.seeksDetected, 0)
  assert.ok(slackyResult.playedSeconds <= 36.5,
    `played ${slackyResult.playedSeconds}`)

  // Garbage samples are skipped, never thrown on.
  assert.deepEqual(
    playedFromSamples([null, { currentTime: 'x' }, undefined]),
    { playedSeconds: 0, wallSeconds: 0, seeksDetected: 0 })
  assert.deepEqual(playedFromSamples([]),
    { playedSeconds: 0, wallSeconds: 0, seeksDetected: 0 })
  assert.deepEqual(playedFromSamples(null),
    { playedSeconds: 0, wallSeconds: 0, seeksDetected: 0 })

  // One long unobserved gap (sleep, suspended tab, clock jump)
  // credits at most 2 s, however far the media clock moved
  // inside it, and the move reads as a seek.
  const gap = [
    { currentTime: 0, wallMs: 0, playbackRate: 1, paused: false },
    { currentTime: 65, wallMs: 120000, playbackRate: 1, paused: false }
  ]
  const gapResult = playedFromSamples(gap)
  assert.equal(gapResult.seeksDetected, 1)
  assert.ok(gapResult.playedSeconds <= 2,
    `played ${gapResult.playedSeconds}`)
  assert.ok(gapResult.wallSeconds <= 2,
    `wall ${gapResult.wallSeconds}`)

  // At 2x the media clock clears 60 s in 30 s of wall time; the
  // wall accounting is what keeps that from proving a 60 s
  // session.
  assert.ok(playedFromSamples(fast).wallSeconds < 60)
})

test('sustained verdict reads played time, not end minus start', () => {
  // Wiring guard: the host derivation and the page stop
  // condition both go through the seek-proof accounting.
  assert.match(source, /detail\.sustained60sProven = !!detail\.playbackProven &&\s*\n\s*detail\.playedSeconds >= 60 && detail\.wallSeconds >= 60/)
  assert.match(source, /played\.playedSeconds >= result\.sustainedTargetSeconds/)
  assert.ok(!/sustained60sProven = !!detail\.playbackProven &&\s*\n\s*detail\.currentTimeEnd/.test(source))
  // The too-short blocker needs the manifest duration the page
  // measured; it must reach the host detail.
  assert.match(source, /manifestDuration: page\.manifestDuration \?\? null/)
})

test('segment parsers report deep nesting instead of overflowing', () => {
  const start = source.indexOf('const concatChunks')
  const end = source.indexOf('// WebM init starts')
  assert.ok(start >= 0 && end > start, 'parser block present')
  const { parseMp4, parseWebm } = new Function(
    `${source.slice(start, end)}; return { parseMp4, parseWebm }`)()

  // 100 nested moov boxes, 8 bytes a level.
  let mp4 = new Uint8Array(8)
  const box = (type, payload) => {
    const out = new Uint8Array(8 + payload.length)
    new DataView(out.buffer).setUint32(0, out.length)
    out.set([...type].map(c => c.charCodeAt(0)), 4)
    out.set(payload, 8)
    return out
  }
  mp4 = box('moov', new Uint8Array(0))
  for (let i = 0; i < 100; i++) mp4 = box('moov', mp4)
  const mp4Info = parseMp4(mp4)
  assert.ok(mp4Info.errors.some(e => e.includes('nesting')),
    JSON.stringify(mp4Info.errors))

  // 100 nested Segment elements (declared sizes, so the walk
  // recurses instead of clamping to the parent).
  const element = payload => {
    const size = payload.length
    const header = size < 127
      ? [0x80 | size]
      : [0x40 | (size >> 8), size & 0xff]
    return Uint8Array.from(
      [0x18, 0x53, 0x80, 0x67, ...header, ...payload])
  }
  let webm = element(new Uint8Array(0))
  for (let i = 0; i < 100; i++) webm = element(webm)
  const webmInfo = parseWebm(webm)
  assert.ok(webmInfo.errors.some(e => e.includes('nesting')),
    JSON.stringify(webmInfo.errors))
})
