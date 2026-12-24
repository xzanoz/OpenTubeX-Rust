// Paste into the shell devtools console (debug build only: the
// release build has no devtools menu) BEFORE opening Watch. It wraps
// bridge emitEvent to record sabr:* events with their
// streamProtectionStatus, polls the SABR status line and the video
// clock once a second, then navigates to the Watch page so the mint
// trigger happens after the hooks are in. Press play when the player
// appears and let it run at least 60 seconds; the snippet finishes
// on its own after 65 s of actual playback or 240 s of wall time,
// restores emitEvent, and prints one JSON block to save as
// console.json next to the session logs. Played time is measured
// against the wall clock and playbackRate, so a seek (forward,
// backward, or while paused) is recorded as a seek and never
// counted as watched time; a stall counts only the media time
// that actually advanced.
//
// It records no token and no streaming URL: sabr:* events keep
// only whitelisted scalar fields. CORS refusals are not visible
// to page JavaScript (they are console-only, and the mint runs in
// a hidden isolated window), so copy any CORS console line
// verbatim by hand; "none seen" here is not a CORS pass. The
// verdict is always manual-pending: a human closes the session,
// not this.
(() => {
  const videoId = '__VIDEO_ID__'
  if (window.__desktopSession && !window.__desktopSession.finished) {
    return 'already recording'
  }
  const started = Date.now()
  const at = () => Math.round((Date.now() - started) / 100) / 10
  const report = {
    kind: 'opentubex-desktop-session',
    videoId,
    anonymous: true,
    passed: false,
    verdict: 'manual-pending',
    finished: false,
    sabrEvents: [],
    statusLine: [],
    errors: [],
    playedSeconds: 0,
    wallSeconds: 0,
    seeksDetected: 0,
    startCurrentTime: null,
    maxCurrentTime: null,
    duration: null,
    mint: 'not-observed'
  }
  window.__desktopSession = report

  // The bridge object may be a stub until Watch mounts; wrap
  // emitEvent as soon as the real one appears, and re-wrap if the
  // mount replaces it. Restore only while our wrapper is still
  // installed, so a newer emitEvent is never clobbered.
  let wrapped = null
  let wrappedBridge = null
  let wrappedInner = null
  const wrap = () => {
    const bridge = window.OpenTubeXBridge
    if (!bridge || typeof bridge.emitEvent !== 'function') return
    if (bridge === wrappedBridge && bridge.emitEvent === wrapped) return
    const inner = bridge.emitEvent
    wrappedBridge = bridge
    wrappedInner = inner
    wrapped = (type, detail) => {
      if (String(type).startsWith('sabr:')) {
        const d = detail && typeof detail === 'object' ? detail : {}
        report.sabrEvents.push({
          t: at(), type,
          streamProtectionStatus: d.streamProtectionStatus ?? null,
          sabrError: d.sabrError ?? null,
          backoffTimeMs: d.backoffTimeMs ?? null,
          reloadPlayer: d.reloadPlayer ?? null,
          redirect: d.redirect ?? null
        })
        console.log('[desktop-session]', type,
          d.streamProtectionStatus ?? '')
      }
      return inner(type, detail)
    }
    bridge.emitEvent = wrapped
  }
  wrap()

  const onError = e =>
    report.errors.push({ t: at(), message: String(e.message || e.type) })
  const onRejection = e =>
    report.errors.push({ t: at(), message: String(e.reason?.message || e.reason) })
  const onCsp = e =>
    report.errors.push({ t: at(), message: `CSP ${e.violatedDirective} ${e.blockedURI}` })
  addEventListener('error', onError)
  addEventListener('unhandledrejection', onRejection)
  document.addEventListener('securitypolicyviolation', onCsp)

  let lastStatus = null
  let lastVideo = null
  let lastTime = null
  let lastWall = null
  const finish = why => {
    if (report.finished) return report
    report.finished = true
    clearInterval(timer)
    removeEventListener('error', onError)
    removeEventListener('unhandledrejection', onRejection)
    document.removeEventListener('securitypolicyviolation', onCsp)
    if (wrappedBridge && wrappedBridge.emitEvent === wrapped) {
      wrappedBridge.emitEvent = wrappedInner
    }
    report.playedSeconds = Math.round(report.playedSeconds * 10) / 10
    report.wallSeconds = Math.round(report.wallSeconds * 10) / 10
    const codes = report.statusLine.flatMap(s => s.codes)
    const statuses = report.sabrEvents
      .map(e => e.streamProtectionStatus).filter(s => s != null)
    // A failure code is a failure even when the minting code was
    // never polled (mint started and failed between samples, or
    // before this snippet ran). Minting alone is not an answer:
    // only an accepted status, or a pending/required answer seen
    // after minting, says the mint answered.
    if (codes.some(c => c === 'attestation-failed' ||
        c === 'mint-retries-exhausted')) {
      report.mint = 'failed (status line)'
    } else if (codes.includes('attestation-accepted') ||
        statuses.includes(1)) {
      report.mint = 'answered (attestation accepted, status 1 seen)'
    } else if (codes.includes('minting') &&
        // Pending/required only counts after minting was seen:
        // the status-2 answer that triggered the mint must not
        // be read back as the mint's own answer.
        (report.statusLine.some((s, i) =>
            (s.codes.includes('attestation-pending') ||
              s.codes.includes('attestation-required')) &&
            report.statusLine.slice(0, i)
              .some(p => p.codes.includes('minting'))) ||
          report.sabrEvents.some(e =>
            (e.streamProtectionStatus === 2 ||
              e.streamProtectionStatus === 3) &&
            e.t > (report.statusLine
              .find(s => s.codes.includes('minting'))?.t ?? Infinity)))) {
      report.mint = 'answered (attestation pending/required after minting)'
    } else if (codes.includes('minting')) {
      report.mint = 'minting observed, no answer recorded'
    } else {
      report.mint = 'not-observed'
    }
    report.finishedBecause = why
    console.log('[desktop-session] done; save this JSON as console.json')
    console.log(JSON.stringify(report, null, 2))
    return report
  }
  const timer = setInterval(() => {
    wrap()
    const el = document.querySelector('[data-sabr-status]')
    const codes = (el?.dataset.sabrStatus || '').split(',').filter(Boolean)
    if (codes.join(',') !== lastStatus) {
      // Record the line clearing too: a status that disappears
      // is evidence, not a gap to hide.
      if (lastStatus !== null || codes.length) {
        report.statusLine.push({
          t: at(), codes, text: el ? el.textContent.trim() : ''
        })
        console.log('[desktop-session] status', codes)
      }
      lastStatus = codes.join(',')
    }
    const video = document.querySelector('video')
    const now = Date.now()
    if (video) {
      if (video !== lastVideo) {
        // A replaced element starts a new clock; never diff
        // across elements.
        lastVideo = video
        lastTime = null
        lastWall = null
        if (report.startCurrentTime == null) {
          report.startCurrentTime = video.currentTime
        }
      }
      if (Number.isFinite(video.duration) && video.duration > 0) {
        report.duration = video.duration
      }
      report.maxCurrentTime = Math.max(
        report.maxCurrentTime ?? video.currentTime, video.currentTime)
      if (lastTime != null && lastWall != null) {
        // Polls land every second; a longer gap (sleep, a
        // suspended tab, a clock jump) is unobserved, so credit
        // at most 2 s of it. Wall time counts only unpaused
        // intervals: at 2x the media clock reaches 65 s in half
        // the session time this recording is meant to prove.
        const elapsed = Math.min(2, Math.max(0, (now - lastWall) / 1000))
        if (!video.paused) report.wallSeconds += elapsed
        const rate = Number.isFinite(video.playbackRate) &&
          video.playbackRate > 0 ? video.playbackRate : 0
        const expected = video.paused ? 0 : elapsed * rate
        const delta = video.currentTime - lastTime
        if (delta > expected + 0.35 || delta < -0.35) {
          report.seeksDetected++
          report.playedSeconds += Math.max(0, Math.min(delta, expected))
        } else if (delta > 0) {
          // Normal advance or a partial stall: count only the
          // media time that moved, capped at the wall-clock
          // expectation. The 0.35 s above is seek-threshold
          // slack, never credited per poll, or it would add up
          // to a 60 s verdict well inside 60 s of wall time.
          report.playedSeconds += Math.min(delta, expected)
        }
      }
      lastTime = video.currentTime
      lastWall = now
    } else {
      lastVideo = null
      lastTime = null
      lastWall = null
    }
    if (report.playedSeconds >= 65 && report.wallSeconds >= 65) {
      finish('played >= 65 s')
    } else if (now - started > 240000) finish('240 s wall time')
  }, 1000)

  location.hash = `#/watch/${videoId}`
  return 'recording: press play when the player appears, watch >= 60 s'
})()
