// Paste into the shell devtools console (debug build only: the
// release build has no devtools menu) BEFORE opening Watch. It wraps
// bridge emitEvent to record sabr:* events with their
// streamProtectionStatus, polls the SABR status line and the video
// clock once a second, then navigates to the Watch page so the mint
// trigger happens after the hooks are in. Press play when the player
// appears and let it run at least 60 seconds; the snippet finishes
// on its own after 65 s of actual playback or 240 s of wall time,
// restores emitEvent, and prints one JSON block to save as
// console.json next to the session logs.
//
// It records no token and no streaming URL. CORS refusals are not
// visible to page JavaScript (they are console-only, and the mint
// runs in a hidden isolated window), so copy any CORS console line
// verbatim by hand; "none seen" here is not a CORS pass. The verdict
// is always manual-pending: a human closes the session, not this.
(() => {
  const videoId = '__VIDEO_ID__'
  if (window.__desktopSession) return 'already recording'
  const started = Date.now()
  const at = () => Math.round((Date.now() - started) / 100) / 10
  const report = {
    kind: 'opentubex-desktop-session',
    videoId,
    anonymous: true,
    passed: false,
    verdict: 'manual-pending',
    sabrEvents: [],
    statusLine: [],
    errors: [],
    playedSeconds: 0,
    mint: 'not-observed'
  }
  window.__desktopSession = report

  // The bridge object may be a stub until Watch mounts; wrap
  // emitEvent as soon as the real one appears, and re-wrap if the
  // mount replaces it.
  let wrapped = null
  const wrap = () => {
    const bridge = window.OpenTubeXBridge
    if (!bridge || typeof bridge.emitEvent !== 'function') return
    if (bridge.emitEvent === wrapped) return
    const inner = bridge.emitEvent
    wrapped = (type, detail = {}) => {
      if (String(type).startsWith('sabr:')) {
        report.sabrEvents.push({
          t: at(), type,
          streamProtectionStatus: detail.streamProtectionStatus ?? null,
          sabrError: detail.sabrError ?? null
        })
        console.log('[desktop-session]', type, detail)
      }
      return inner(type, detail)
    }
    bridge.emitEvent = wrapped
    report.restoreEmitEvent = () => { bridge.emitEvent = inner }
  }
  wrap()

  addEventListener('error', e =>
    report.errors.push({ t: at(), message: String(e.message || e.type) }))
  addEventListener('unhandledrejection', e =>
    report.errors.push({ t: at(), message: String(e.reason?.message || e.reason) }))
  document.addEventListener('securitypolicyviolation', e =>
    report.errors.push({ t: at(), message: `CSP ${e.violatedDirective} ${e.blockedURI}` }))

  let lastStatus = null
  let lastTime = null
  const finish = why => {
    clearInterval(timer)
    report.restoreEmitEvent?.()
    delete report.restoreEmitEvent
    const codes = report.statusLine.flatMap(s => s.codes)
    report.mint = codes.includes('minting')
      ? (codes.some(c => c === 'attestation-failed' || c === 'mint-retries-exhausted')
          ? 'failed (status line)'
          : 'answered (status line; accepted only if status 1 seen)')
      : 'not-observed'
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
      lastStatus = codes.join(',')
      if (codes.length) {
        report.statusLine.push({ t: at(), codes, text: el.textContent.trim() })
        console.log('[desktop-session] status', codes)
      }
    }
    const video = document.querySelector('video')
    if (video && !video.paused && lastTime != null) {
      const delta = video.currentTime - lastTime
      if (delta > 0 && delta < 2) report.playedSeconds += delta
    }
    lastTime = video?.currentTime ?? null
    if (report.playedSeconds >= 65) finish('played >= 65 s')
    else if (Date.now() - started > 240000) finish('240 s wall time')
  }, 1000)

  location.hash = `#/watch/${videoId}`
  return 'recording: press play when the player appears, watch >= 60 s'
})()
