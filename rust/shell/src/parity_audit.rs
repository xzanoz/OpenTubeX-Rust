//! Desktop-shell parity audit: Electron `src/main` versus this Tauri
//! shell, first audited at HEAD `67ad864`, refreshed at `b363f29`
//! (web tabs, SABR ranges/segments, data shell), `94ccaa8`
//! (tray preferences, context menu, session/permission/proxy,
//! power save), `2a1bb36` (external routes, PO remint timers,
//! RSS ETag validators, presentation state, and registration of
//! the power-save/background-refresh/cancel-closing commands),
//! `84bf502` (renderer power-save calls, deep-link plugin,
//! proxy startup, native context menu, external media load,
//! presentation host, per-window tray submenus), and `ab8ee9d`
//! (`main` built in `setup` so the stored proxy reaches it,
//! external bridge host), and `76f5cad` (external embed and
//! SoundCloud/Rumble/Bilibili fetch plans, shell
//! `soundcloud_client_id`/`bilibili_fetch` commands, tray
//! background-refresh invoke, PO webview host, SABR UMP host
//! injection, mobile CI gates), and `3a5adbb` (P0 only: the
//! bgutils injection, plain-web `sabrUmpRequest`, attestation
//! `/att/get`, and VOD segment status of the Innertube/SABR
//! item and `NEXT_GAPS`; the other items stand as audited at
//! `76f5cad` and were not re-audited), `1d00f9f`
//! (external/Twitch and RSS items and their `NEXT_GAPS`
//! entries only), and `fc9a484` (the stale `NEXT_GAPS`
//! entries and their items only: bgutilsUrls injection,
//! attestation producer, macos-proxy, Twitch chat,
//! gen/android, and the RSS shell command), and `9b29650`
//! (the stale `NEXT_GAPS` entries and their items only:
//! the renderer RSS shell invoke from `4487fff`, the SABR
//! Chromium decode proof, and the test counts), and
//! `56d21cc` (the Innertube/SABR, external/Twitch, and
//! mobile items and their `NEXT_GAPS` entries only: SABR
//! live window and segment-index parsing, the structured
//! reload signal, LOGIN_REQUIRED classification/backoff,
//! the plain-web UMP notice, Twitch account carrier
//! wiring, `po_token_status`, and the CI macOS queue and
//! gen/apple artifact), `e6e67a4` (the attestation
//! producer caller, external home/search and the Twitch
//! shell callbacks, and the five live-proof P0 gates
//! only; the other items stand as last audited), and
//! `4c6f27c` (stale-documentation refresh only: the
//! SoundCloud/PeerTube/Rumble trending endpoint fixes
//! from `96dd1a3`, formatted at `4c6f27c`, and the
//! current test counts; no item was re-audited and no
//! P0 status rose), and `86dde2b` (the external
//! load-more/Twitch wording and its `NEXT_GAPS` entry
//! only, after `f16d4bc` wired non-Twitch home/search
//! load-more; no status rose and the test counts were
//! not recounted), and `9ac8078` (stale-documentation
//! refresh only: Twitch continuation load-more wired
//! in code at `9ac8078`, and the last known test
//! counts; no item was re-audited and no P0 status
//! rose), and `de4e891` (documentation alignment
//! only here: the attestation failure surface, the
//! watch renderer's `po_token_status` caller gating
//! minting, SABR live-head decode in net UMP, Rumble
//! browser-check detection with challenge/fetch
//! user-agent alignment, and the harness manual
//! items split by surface; no item was re-audited
//! and no P0 status rose), `908110d`
//! (documentation alignment only here: mint
//! validation, the SABR 60-second harness, the phone
//! gate, emulator CI, and the external desktop
//! recorder, all code/harness, not live evidence; no
//! item was re-audited and no P0 status rose), and
//! `c8870cf` (shell test compile fix only:
//! `GenerateArgs` has no `Debug`), `00a70cd`
//! (documentation alignment only here: mint input
//! caps, the SABR played-time verdict and UMP
//! session-metadata budget, gate/external recorder
//! verdicts keeping `passed: false` on incomplete
//! evidence, and CI Apple secrets scoped to the
//! macOS leg), `7ab1118` (documentation
//! alignment only here: the Twitch account
//! evidence recorder,
//! rust/bridge/twitch-account-recorder.mjs, offline
//! snapshot-to-verdict for sign-in/send/redeem/
//! follow, `passed` only on complete live evidence,
//! no live account run recorded and watching still
//! needing no account), and `34f7282`
//! (documentation alignment only here: the shell
//! `ytdlp_download_move` exists and the renderer
//! invokes it and the shell queue now drains in
//! queuePosition order in code, in-memory only and
//! not proven on a desktop; `twitch_account_validate` is wired and
//! called by the renderer, not proven live; the
//! custom theme editor edits `customThemes` and
//! web `apply_theme` applies its background and
//! accent in code, other tokens still built-in;
//! the sync pairing payload codec exists in core,
//! HPKE key transfer not wired; the Google Cast
//! mDNS TXT parser exists in core, with no UI
//! wiring; and build-workflow artifact uploads set
//! `if-no-files-found: error`; no item was
//! re-audited and no P0 status rose), and `de5527f`
//! (documentation alignment only here: the shell
//! downloads queue is real in code and in-memory
//! only, not proven on a desktop, and web
//! `apply_theme` reads `customThemes` and applies
//! its background and accent in code, other tokens
//! still built-in and no live proof; the stale
//! move/theme entries are gone, no item was
//! re-audited and no P0 status rose), and `e10b84c`
//! (documentation alignment only here, after
//! `6d04506`: the Twitch account console chains
//! into the recorder, the shell keeps a refresh
//! token and refreshes once on a 401, follows
//! have one source of truth, downloads gained
//! shell log/open/remove-file commands, the
//! pairing comparison code uses an inlined
//! SHA-256 in core with still no caller, and the
//! Cast TXT parser is the single core source for
//! shell discovery; no live run recorded, no item
//! was re-audited and no P0 status rose), and
//! `c5d898f` (documentation alignment only here,
//! after `10dd9ed`: the shell downloads queue
//! persists unfinished jobs and restores them,
//! Twitch follows sync with the account and
//! pending follow/unfollow changes are resent,
//! the pairing transfer exists in core with
//! renderer caller functions but no shell HPKE
//! adapter or pairing handler, so the app still
//! reports pairing unavailable, custom theme
//! tokens beyond background and accent apply
//! when present and valid; no live run
//! recorded, no item was re-audited and no P0
//! status rose), and `4fa19d7` (documentation
//! alignment only here: the Google Cast/FCast
//! picker invokes the shell `remote_cast_discover`
//! for discovery and start/stop, receivers choosable,
//! remote commands in shell, no physical run yet, and
//! the shell discovery boundary caps and cleans
//! LAN answers with one browse per protocol under
//! a caller deadline and fixed error categories;
//! the bridge PO-token mint retries a fresh
//! BotGuard run up to 3 attempts on a long
//! untrusted token, discarding that minter; the
//! net SABR UMP metadata budget charges
//! non-contributing MEDIA and MEDIA_END parts;
//! the gate harness exposes `__bridgeGate` only
//! as a getter returning a fresh copy, `passed`
//! still false; and the build workflow hardened
//! Android keystore handling and checks release
//! asset counts before publishing; no live run
//! recorded, no item was re-audited and no P0
//! status rose), `d4671ce` (documentation
//! alignment only here: cast start/status/
//! control/stop commands the picker invokes,
//! bridge mint redirect/cookie refusal and
//! header validation, the bridge UMP metadata
//! budget, gate clean-load honesty, and CI
//! tvos triggers with an iOS simulator floor;
//! no live run recorded and no P0 status
//! rose), `f824542` (documentation alignment
//! only here: the pairing shell seam, cast
//! destroy stop, bridge mint stream caps, the
//! gate reset, Basic/`client_id` recorder
//! redaction, and CI signing secrets withheld
//! on pull-request runs; no live run recorded
//! and no P0 status rose), and `8dd408b`
//! (documentation alignment only here: cast
//! control UI, FCast playback state, cast
//! reply sanitizing, the manual-pending
//! `desktop-session.sh --cast` checklist, and
//! CI checkouts without persisted credentials;
//! no receiver run recorded and no P0 status
//! rose), `3e7efa6` (documentation
//! alignment only here: cast sessions hold
//! power-save while playing or buffering for
//! DLNA and Google Cast/FCast, resynced after
//! start/stop/control; paused or interrupted
//! downloads resume in code, a waiting job
//! rebuilding its launch with yt-dlp
//! `--continue` so a partial file resumes
//! where that is safe and a refused resume
//! staying paused; and external/Twitch bridge
//! recorder and harness hardening: capped response
//! bodies refused past the cap, the Rumble
//! harness cookie jar mirroring the Rust caps
//! and Domain/Path/expiry scoping, bounded
//! free text and error/sample lists, and
//! `client_id` counted among the Twitch
//! account recorder's dropped secrets; no
//! desktop or live account run recorded and
//! no P0 status rose), and `77b82fd`
//! (documentation alignment only here: shell
//! mint challenge validation mirrors the bridge
//! caps so a deterministically refused challenge
//! fails before the mint window opens; net SABR
//! proto singular fields are last-one-wins and
//! SABR_ERROR payloads charge the UMP metadata
//! budget; the external harness verdict requires
//! the answer to name the requested target and
//! gate-measure flags a same-build comparison;
//! cast and playback power-save holds are keyed
//! apart; a stored custom-theme `isDark` wins
//! over background luminance; and CI requires 1
//! unsigned tvOS IPA among the release assets
//! before publishing; no live run recorded and
//! no P0 status rose), and `fed41db`
//! (documentation alignment only here: shell
//! mint caps per attestation with refresh-margin
//! discard, slot token shape judged in the
//! shell, and wider mint-error redaction; net
//! SABR refused-token status latching,
//! malformed parts applying nothing, request
//! budget covering wire overhead, and UMP
//! varint saturation; gate verdicts earned
//! only by one whole run-all with an exact
//! expected-404 excuse, complete dist stamp,
//! and phone viewport, and gate-measure
//! http(s)-only, duplicate-flag, index-identity,
//! and asset-cap honesty; the Twitch account
//! recorder bounded and failing closed, with
//! deep error vetoes, duplicate-alias and
//! self-follow refusal, and secret-equal id
//! scrubbing; desktop sessions redacting and
//! capping app output and deleting the session
//! profile on exit; cast start replies keeping
//! only id, name, sanitized status, and fixed
//! errors; History paginating at 100 per page;
//! and CI requiring exactly 38 non-empty
//! release assets, bounded emulator `adb`
//! calls with the same pid after the deep
//! link, and available iOS simulators only;
//! no live run recorded and no P0 status
//! rose), and `3cfb678` (documentation
//! alignment only here: downloads now run
//! into a per-job temporary folder in code
//! (`--paths temp:<folder>` beside the
//! finished file, system-temp fallback,
//! owner-marked, reused on restore, stale
//! folders swept, only validated folders
//! removed), shell mint challenge parity
//! with wider mint-error redaction, net
//! SABR media-chunk and init-index walk
//! caps with wrong-wire-type and
//! negative-sequence refusal, gate and
//! recorder verdict hardening, pairing
//! secret redaction and wiping in core,
//! and CI permission scopes with an
//! iPhone-only simulator pick; no live or
//! desktop run recorded and no P0 status
//! rose), and `4175834` (documentation
//! alignment only here: shell mint caps judged
//! before allocation, net SABR/UMP response and
//! reload-latch caps with truncated or
//! overlapping EBML media values refused, gate
//! dist SHA-256 stamps and gate-measure per-run
//! content stamps with a no-`--head` warning,
//! recorder failure-claim vetoes and
//! distinct-identity counting, downloads queue
//! safety (capped persisted queue file, a
//! symlinked queue file replaced not followed,
//! duplicate queue positions renumbered, a job
//! paused before any pid exists pauses) on top
//! of the per-job temporary folder, and CI
//! per-step `timeout-minutes` bounds on top of
//! the `3cfb678` permission scopes; pairing
//! secret redaction landed at `3cfb678` and
//! pairing still reports unavailable; no live
//! or desktop run recorded and no P0 status
//! rose), and `b9d836b` (documentation
//! alignment only here: the mint poll script
//! extracts only known slot fields and caps
//! each before serializing; net SABR/UMP
//! stored-metadata bounds across responses,
//! declared-length media refusal, and strict
//! UTF-8 `xtags`/redirect handling; gate
//! verdict recheck and gate-measure body caps
//! with unmeasured cross-origin assets counted;
//! external claim-shaped error vetoes, linked
//! identities counted once, flood pages counted
//! as zero, and hex-IP or oversized targets
//! refused; Twitch recorder normalized
//! duplicate sections, conflicting user
//! identity, wrapper error vetoes, and
//! secret-equal id/login scrubbing; pairing
//! private key an opaque redacted zeroized
//! type with the evaluated `hpke` crate not
//! added and pairing still unavailable;
//! downloads restore opening only regular
//! files so a planted FIFO cannot hang it; and
//! CI release APK/IPA structure checks, dex
//! magic in every dex entry, and stale-install
//! removal in the smoke scripts; no live or
//! desktop run recorded and no P0 status
//! rose), `1df54ca` (documentation-label
//! refresh only here: HEAD label, test counts,
//! and CI state; no item was re-audited and no
//! P0 status rose), and `b6270b9`
//! (documentation alignment only here: mint
//! worker respawn, SABR policy parsing, gate
//! and recorder vetoes, pairing PSK pinning, a
//! downloads claim guard, and CI scope
//! tightening, all code, harness, and CI
//! configuration only; watching still needs no
//! account, YouTube stays in front with the
//! external platforms behind the one "Platform
//! lain" menu, no live run recorded, and no P0
//! status rose), and `21ef57c`
//! (documentation alignment only here: bounded
//! attestation fetch wait, SABR caps judged
//! before copying, gate and recorder vetoes,
//! pairing size pins, downloads output and
//! destination caps, and CI step timeouts, all
//! code, harness, and CI configuration only;
//! pairing still reports unavailable, the plain
//! web still has no UMP host hook, watching
//! still needs no account, YouTube stays in
//! front with the external platforms behind
//! the one "Platform lain" menu, no live run
//! recorded, and no P0 status rose), and
//! `557f4b9` (documentation alignment only
//! here: mint single attest, SABR error
//! precedence, gate and recorder vetoes, the
//! pairing sync-server exchange client now
//! real code with no caller yet, downloads
//! caps, and CI timeouts, all code, harness,
//! and CI configuration only; the pairing
//! wiring, shell `pairing_action`/
//! `pairing_status` commands plus renderer
//! invoke and poll, is planned and being
//! worked by the coordinator and is not in
//! this HEAD, the approver QR side is still
//! a gap, pairing still reports unavailable
//! in the renderer, the plain web still has
//! no UMP host hook, watching still needs no
//! account, YouTube stays in front with the
//! external platforms behind the one
//! "Platform lain" menu, no live or desktop
//! run recorded, and no P0 status rose), and
//! `6bce197`/`98eca78`/`afb8d16`/`550ec3d`
//! (documentation alignment only here: shell
//! `pairing_action`/`pairing_status` commands
//! plus renderer invoke and poll, the approver
//! QR claim/approve side with encrypted device
//! info and a claim kept for retry after a
//! failed seal or approve, SABR cuepoints
//! parsed under caps and echoed in segment
//! requests, gate and recorder vetoes, and
//! iOS/tvOS CI asserting simulator tests ran;
//! pairing is shell-only, plain web still
//! reports it unavailable, none of it is proven
//! live against a sync server or on a desktop,
//! watching still needs no account, YouTube
//! stays in front with the external platforms
//! behind the one "Platform lain" menu, no
//! live or desktop run recorded, and no P0
//! status rose), `58b3c59` (documentation
//! alignment only here: pairing receiver QR,
//! mint host pinning, SABR duplicate
//! MEDIA_HEADER id, gate provenance, recorder
//! vetoes, window gates, and CI emulator
//! asserts; no live run recorded and no P0
//! status rose), and `003f2ba`
//! (documentation alignment only here: web
//! UMP request-format validation, mint bgutils
//! URLs stored in this platform's asset
//! spelling, pairing inviter cancel deleting
//! the registered session, the bridge live
//! verdict requiring a rendered watchable
//! video element, recorder encoded-label
//! decoding, downloads live snapshot merging
//! into the renderer carrier, DLNA SSDP
//! LAN-sender-only discovery, and CI
//! concurrency groups for the remaining
//! workflows; all code, harness, and CI
//! configuration only, watching still needs
//! no account, YouTube stays in front with
//! the external platforms behind the one
//! "Platform lain" menu, yt.nazuaf.com not
//! switched to the Rust build, no live or
//! desktop run recorded and no P0 status
//! rose), and `aec6e72` (documentation labels
//! refreshed only here: HEAD and test counts;
//! the audio muxer is missing, not unproven,
//! `plan_cast_mux` plan only with split
//! video/audio cast streams refused; no item
//! was re-audited, watching still needs no
//! account, YouTube stays in front with the
//! external platforms behind the one
//! "Platform lain" menu, all five P0s stay
//! open, and no P0 status rose), `d54e7023`
//! (documentation alignment only here: the cast
//! FFmpeg mux wired in code, so the audio muxer
//! is no longer missing, with no physical
//! receiver run recorded; UMP web cuepoint echo,
//! mint mobile probe cache, pairing extra server
//! fields, gate desktop client, recorder label
//! decoding, SABR cuepoint bounds, and downloads
//! TLS denylist, all code and harness only), and
//! `2cbab159` (documentation alignment only
//! here: mint remint remaining-time handling,
//! SABR live-head carry, gate seeking veto,
//! recorder leet and reversed label decoding,
//! pairing busy retry, downloads camelCase
//! redaction, cast mDNS LAN-only discovery, and
//! CodeQL cache mode, all code, harness, and CI
//! configuration only; watching still needs no
//! account, YouTube stays in front with the
//! external platforms behind the one "Platform
//! lain" menu, yt.nazuaf.com not switched to the
//! Rust build, the repository README not
//! replaced, all five P0s stay open, and no P0
//! status rose), and `1ef282db`
//! (documentation label refresh only here, over
//! the P0-hardening batches after `2cbab159`:
//! mint, SABR, gate, recorder, pairing,
//! downloads, cast, external, and CI pins, all
//! code, harness, and CI configuration only; the
//! iOS/tvOS structural gaps below are stated as
//! they are, no item was re-audited, and no P0
//! status rose).
//! Test counts from the coordinator brief
//! for `1ef282db`, not recounted here: web 476,
//! net 204, and bridge 258/258 in total. The
//! remote was still `c4f0d78` in that brief, and
//! no CI result for `1ef282db` is recorded
//! here; in
//! the latest CI reported before `afb8d16`
//! Conflicts, rust, web, and tvos succeeded
//! and the rest were still running or queued
//! when reported; running or queued is not a
//! pass, that report is not a result for
//! `1ef282db`, and none of that closes a P0
//! below.
//!
//! This module is documentation plus the pure decisions the wiring
//! uses (`menu_spec`, `menu_item_visible`, `tauri_accelerator`,
//! `classify_launch_args`). Nothing here calls Tauri, the OS, or
//! the network.
//!
//! Headline finding, refreshed at `76f5cad` and, for the
//! stale `NEXT_GAPS` entries, at `4c6f27c`: the shell wires the
//! application menu, multi-window tab hosts with per-window
//! tab-session persistence, the tray with per-window submenus
//! (rebuilt on signature change; Tauri replaces a tray menu on
//! Linux too, only removal is unsupported) and its preferences,
//! system notifications, classified deep links with the
//! deep-link plugin initialized (macOS open-url handled) and
//! the scheme claimed in `tauri.conf.json`, a native context
//! menu covering link/image/edit/search items, external media
//! load, a presentation host, the stored proxy applied at
//! creation to `main` and later windows (macOS 14+ only
//! there, via the default `macos-proxy` feature; never
//! retroactively), renderer power-save calls on play/pause,
//! the tray background-refresh invoke, external fetch plans
//! and embed playback, the SABR UMP host hook, and mobile
//! build gates. Since `76f5cad` the renderer also triggers
//! the PO mint (`po_token_generate` in the shell, the bridge
//! `mintPoToken` on the plain web) and `tray_cancel_closing`,
//! so neither is a P0 any more. What remains, ranked P0-P3
//! in `NEXT_GAPS`: the SABR mint has its bgutils source
//! (the shell injects `window.OpenTubeXHost.bgutilsUrls`
//! naming the vendored bgutils-js 4.0.3 dist assets, and
//! the plain web falls back to the same bundle in its
//! dist), but attestation is wired in code: the shell
//! `attestation_produce` command calls the net crate's raw
//! attestation producer (watch-page ytAtN/ytcfg plus the
//! `/att/get` fallback) and the renderer merges its output
//! into the watch document so `sabr_mint_request` can fill;
//! a live packaged mint is still unproven; external home/search for the non-Twitch
//! platforms and the Twitch account shell callbacks are
//! wired since `56d21cc` (see the external item), which
//! closes code gaps only, not live proof;
//! the plain web has no `sabrUmpRequest`
//! host and rejects SABR segments (since `56d21cc` the
//! watch page says so in plain language, naming a
//! fallback stream when one plays), tray media
//! items/new-window/selectable icons/quit confirmation, menu
//! locale/shortcut overrides/blocked-window rule, session
//! user-agent/webRequest/spellchecker,
//! RSS conditional refresh is wired in the renderer (in
//! the Tauri shell it invokes the shell `rss_refresh_feed`
//! command; on the plain web it fetches conditionally
//! itself), but there is no live-desktop proof, mobile
//! has no device run or signed build, and live-desktop
//! proof (deep-link delivery, PO mint, SABR/UMP playback
//! in a packaged shell, presentation transitions) is
//! missing. The five live-proof P0 gates in
//! `RUST-MIGRATION.md` all five stay open at `1ef282db`:
//! (1) a PO-token mint inside the packaged app,
//! with live proof still missing;
//! (2) YouTube/SABR playback end to end, sustained and
//! fully attested; (3) the real-phone browser gate and
//! the yt.nazuaf.com switch-over it unlocks (not yet
//! redirected); (4) mobile
//! and tvOS installs on a device or emulator/simulator;
//! (5) external platforms and Twitch rendered and
//! played live; the SoundCloud/PeerTube/Rumble
//! trending endpoints were fixed in code at `96dd1a3`
//! (formatted at `4c6f27c`) after the earlier live
//! check failed on the old endpoints, with no new live
//! or desktop proof claimed, and continuation
//! load-more is wired in code for the non-Twitch and Twitch
//! home/search routes (`f16d4bc`, Twitch at `9ac8078`), not yet proven
//! live, so it closes none of the five
//! P0 gates. Coordinator brief counts for
//! `1ef282db`, not recounted here: web 476 tests
//! (net 204; bridge 258/258) close none of them.
//! No CI result for `1ef282db` is recorded here;
//! the latest CI reported before `afb8d16`
//! (Conflicts, rust, web, and tvos succeeded, the
//! rest still running or queued when reported) is
//! not a result for `1ef282db` and closes none of
//! them.
//! A headless-Chromium harness run did decode
//! real SABR segments (`currentTime` 2.398 s,
//! `playbackProven: true`), but `STREAM_PROTECTION_STATUS`
//! stayed 2 (attestation pending), so that proof does
//! not close either P0. SABR ranges/segments and the
//! data shell landed in the web/net crates and shell
//! commands; their shell-side limits are audited below,
//! playback itself is not shell parity.
//!
//! Tauri facts checked against Context7 (`/tauri-apps/tauri`,
//! 2026-12-23, injection rechecked 2026-12-24): renderer
//! injection is `WebviewWindowBuilder::initialization_script`
//! (runs before the page loads) or `eval` on the window;
//! menus are built in `setup` (`MenuBuilder`,
//! `app.set_menu`), a webview proxy is creation-time only
//! (`WebviewWindowBuilder::proxy_url` / static `WindowConfig`
//! `proxy_url`, `http://` or `socks5://` only, no bypass list,
//! macOS needs the `macos-proxy` feature, macOS 14+), custom schemes use
//! `Builder::register_uri_scheme_protocol` (handler gets an
//! `http::Request`, returns an `http::Response`; origin differs per
//! platform), and global shortcuts live in the separate
//! `tauri-plugin-global-shortcut` plugin, not in Tauri core.
//! Accelerator strings follow muda's parser (the menu backend):
//! `CmdOrCtrl`, `Cmd`, `Ctrl`, `Alt`, `Shift` modifiers and named
//! keys such as `Tab`, `Enter`, `Left`, `F11`, `Comma`, or a literal
//! `+` for the plus key. Tray icon replacement is
//! `TrayIcon::set_icon` / `set_icon_templated` (the latter sets
//! the icon and draws it as a macOS template in one call;
//! `set_icon_as_template` is deprecated since Tauri 2.13 in its
//! favor, checked against Context7 `/tauri-apps/tauri`
//! 2026-12-23).

use opentubex_core::deep_links::get_link_url;
use opentubex_core::keyboard_shortcuts::get_electron_accelerator;

/// How far the Rust shell is from the Electron behavior in one area.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParityStatus {
    /// Present and wired in the shell.
    Wired,
    /// A working subset is wired; named Electron behavior is absent.
    Partial,
    /// Pure logic exists in `opentubex-core`; the shell never calls it.
    CoreOnly,
    /// No equivalent in the shell or core wiring.
    Missing,
    /// Electron does not do this either; do not add it for parity.
    NotApplicable,
    /// Needs a platform decision or dependency before it can be wired.
    Blocked,
}

/// One audited area.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ParityItem {
    pub area: &'static str,
    /// What Electron does, with the source file.
    pub electron: &'static str,
    /// What the Rust shell does today.
    pub shell_rust: &'static str,
    pub status: ParityStatus,
    /// The next concrete step, or the honest limit.
    pub next_step: &'static str,
}

/// The audit. Line counts are from the Electron sources at audit time.
pub const PARITY_AUDIT: &[ParityItem] = &[
    ParityItem {
        area: "Tabs and windows",
        electron: "Per-window tab strips with incognito tabs, previews, \
                   closed-tab/window restore, multi-select, and tab \
                   sync (src/main/tabs/, TabManager.js alone is 3,120 \
                   lines; menu entries in setMenu, src/main/index.js).",
        shell_rust: "Tabs live in the renderer; the shell opens real \
                     tab-host windows (window_open/list/focus/close, \
                     app hash routes only, capped) and routes menu \
                     tab actions to the focused window. No incognito \
                     window, tab previews, multi-select, or tab sync.",
        status: ParityStatus::Partial,
        next_step: "Incognito windows and closed-window restore are \
                    the next shell pieces; previews/multi-select/\
                    sync are renderer tab-strip work.",
    },
    ParityItem {
        area: "Tab session restore and startup behavior",
        electron: "TabSessionStore persists per-window sessions; \
                   startupBehavior picks loadAllTabs, \
                   restoreTabLoadState, loadLastActiveTab, \
                   loadLandingPage, or emptySession; closed windows \
                   reopen with their session (ClosedWindowHistory.js).",
        shell_rust: "Per-window tab sessions persist through \
                     tab_session_save/load/clear (incognito tabs \
                     never reach disk, stale active id repaired); \
                     startup behavior stays a renderer decision on \
                     the loaded list. Closed windows do not reopen \
                     with their session.",
        status: ParityStatus::Partial,
        next_step: "Closed-window history: remember a closed \
                    window's session file and offer reopen from \
                    the File menu, like ClosedWindowHistory.js.",
    },
    ParityItem {
        area: "Application menu",
        electron: "setMenu builds File/Edit/View/Navigate/Tabs/Window \
                   (plus the macOS app menu), labels from the main \
                   translator, accelerators from the configured \
                   keyboardShortcuts setting, most actions suppressed \
                   for shortcut-blocked windows (src/main/index.js).",
        shell_rust: "Menu built in setup from menu_spec() with \
                     default accelerators; window actions run in \
                     the shell, tab/navigation actions emit \
                     `app-menu` to the focused window. Labels are \
                     English (last locale-key segment), user \
                     shortcut overrides are not read, Trending \
                     and Most Popular always show, and there is \
                     no macOS app menu or shortcut-blocked-window \
                     rule (Electron's TABS_SET_SHORTCUTS_BLOCKED \
                     set). menu_item_visible() below is the pure \
                     Trending/Popular decision; lib.rs does not \
                     call it yet.",
        status: ParityStatus::Partial,
        next_step: "P2: read locale + keyboardShortcuts + \
                    backendPreference/backendFallback settings, \
                    filter menu_spec() through menu_item_visible, \
                    rebuild on setting change, and add the \
                    blocked-window set.",
    },
    ParityItem {
        area: "Context menu",
        electron: "Custom context menu with tab items, open-in-new-tab/\
                   incognito/window for in-app links, save/copy image, \
                   external search, and shareable-URL rewriting \
                   (src/main/contextMenu.js, 946 lines).",
        shell_rust: "Native context menu in lib.rs \
                     (context_menu_spec): open in-app link in \
                     tab/incognito tab/window, select-all/cut/\
                     copy/paste when the edit flags allow, save/\
                     copy image and copy image address, copy \
                     YouTube link for shareable routes \
                     (youtube_link_for_route) or copy external \
                     http(s) link, search selection in tab/window \
                     with Electron's 100-char limit. Tab actions \
                     emit `context-menu` to the renderer; window/\
                     download/clipboard items run in the shell. \
                     Not ported: tab-strip items (pin/move/group/\
                     close, need the renderer tab model), external \
                     search engines, Invidious copy link (needs \
                     the backend preference), translated labels. \
                     Lossy: unavailable edit items are omitted \
                     where Electron disables them (Tauri predefined \
                     items cannot be disabled), and the selection \
                     label truncates by chars, not graphemes.",
        status: ParityStatus::Partial,
        next_step: "P2: tab-strip items, external search, and \
                    Invidious copy link once the renderer hands \
                    the shell its tab model and backend \
                    preference; prove the menu on a desktop build.",
    },
    ParityItem {
        area: "Tray, dock, and taskbar media controls",
        electron: "Tray icon/menu with per-window submenus, media \
                   items, new-window item, selectable/monochrome \
                   icons (SET_TRAY_ICON), hide-to-tray, dock and \
                   Windows thumbnail-toolbar media buttons \
                   (src/main/tray.js, dockMedia.js).",
        shell_rust: "Tray icon with tooltip, left-click toggle \
                     (main, else first tab host), and a context \
                     menu rebuilt on signature change \
                     (tray.rs refresh/build_tray_menu): one \
                     submenu per shell window (title, Show/Hide, \
                     Close), separator, Show/Hide All Windows \
                     only when they would do something, Quit. \
                     Preferences wired: useTrayIcon/\
                     hideToTrayOnClose/Minimize read at startup \
                     and on every settings write, hide-on-close/\
                     minimize honored per window, disabling \
                     restores hidden windows, tray_state/\
                     tray_set_visible/tray_toggle registered. \
                     Labels English only; titles refresh on \
                     right click/focus/hide/show/open/close, \
                     not on title change (Tauri has no such \
                     event). No media items, new-window item \
                     (lib.rs window creation is private and the \
                     renderer ignores an emitted new-window id), \
                     selectable/monochrome icons, dock, \
                     thumbnail toolbar, or quit confirmation. \
                     tray_set_background_refresh is invoked by \
                     the renderer feed-fetch transitions \
                     (app.rs refcount), and tray_cancel_closing \
                     is invoked from the renderer close flow \
                     (app.rs note_tray_cancel_closing).",
        status: ParityStatus::Partial,
        next_step: "Media items need the media-session state \
                    the renderer owns; new-window needs lib.rs \
                    to expose window creation to tray.rs; \
                    selectable icons need the SET_TRAY_ICON \
                    command plus icon cache and set_icon/\
                    set_icon_templated.",
    },
    ParityItem {
        area: "System notifications",
        electron: "notifications.js shows system notifications with \
                   title/body capped at 200/500 chars.",
        shell_rust: "tauri-plugin-notification registered in lib.rs; \
                     tray::notify applies the same caps and is called \
                     when a download finishes.",
        status: ParityStatus::Wired,
        next_step: "Call notify from the other Electron notification \
                    sites (subscription refresh, etc.) as those flows \
                    land in the renderer.",
    },
    ParityItem {
        area: "Keyboard shortcuts (in-app)",
        electron: "Menu accelerators plus renderer shortcuts from \
                   DefaultKeyboardShortcuts with user overrides \
                   (src/constants.js); no shortcut fires in a \
                   shortcut-blocked window.",
        shell_rust: "Menu accelerators come from the default \
                     shortcuts through tauri_accelerator(); user \
                     overrides in the keyboardShortcuts setting \
                     are not read, and no window is shortcut-\
                     blocked.",
        status: ParityStatus::Partial,
        next_step: "Merge configured overrides over the defaults \
                    when building the menu; keep the blocked-\
                    window rule as a shell-side set.",
    },
    ParityItem {
        area: "Global shortcuts",
        electron: "None. globalShortcut is never registered in \
                   src/main (it appears only in the test mock list); \
                   every shortcut is a menu accelerator or renderer \
                   key handling.",
        shell_rust: "None, matching Electron.",
        status: ParityStatus::NotApplicable,
        next_step: "Do not add tauri-plugin-global-shortcut for \
                    parity; it would be new behavior, and on Wayland \
                    it cannot work the same way anyway.",
    },
    ParityItem {
        area: "Power save blocker",
        electron: "Renderer IPC starts one prevent-display-sleep \
                   blocker per window during playback; DLNA cast \
                   holds prevent-app-suspension (powerSaveBlockerIpc.js, \
                   castIpc.js).",
        shell_rust: "One shared OS inhibitor in tray.rs (Linux \
                     systemd-inhibit, Windows SetThreadExecutionState, \
                     macOS IOKit assertion; other platforms error), \
                     held per window label and released when a \
                     window is destroyed. The renderer invokes \
                     power_save_blocker_start/stop on play/pause \
                     (opentubex-web player.rs). Google Cast/FCast \
                     sessions hold it under a cast holder label \
                     while playing or buffering, synced after \
                     every session call and on window destroy \
                     (cast_discovery.rs); DLNA cast_start/cast_stop \
                     in lib.rs hold/release under the DLNA cast \
                     holder label; the inhibitor is unproven on \
                     a real desktop.",
        status: ParityStatus::Partial,
        next_step: "P1: prove the inhibitor on Linux/Windows/\
                    macOS desktops, including a real cast \
                    session holding and releasing it.",
    },
    ParityItem {
        area: "Custom protocol handlers",
        electron: "Privileged app:// (bundle files, allowlist + CSP), \
                   downloadmedia:// (streaming), and imagecache:// \
                   (cached images with auth) schemes \
                   (protocol.registerSchemesAsPrivileged/handle in \
                   src/main/index.js).",
        shell_rust: "No scheme is registered; Tauri serves the \
                     frontend itself, and downloads/cast use plain \
                     commands and a local media proxy.",
        status: ParityStatus::Missing,
        next_step: "app:// needs no port (Tauri asset serving covers \
                    it, with its own CSP in tauri.conf.json). \
                    downloadmedia:// and imagecache:// only matter \
                    if the renderer starts requesting those URLs; \
                    register them then via register_uri_scheme_protocol, \
                    noting the per-platform origin difference.",
    },
    ParityItem {
        area: "Deep links (opentubex://)",
        electron: "registerProtocolClient claims opentubex:// after \
                   the first window shows (skipped for portable \
                   builds); links normalize to http(s) web links only, \
                   freetube:// included, Qt-style https// repaired; \
                   second-instance honors --new-window and \
                   openDeepLinksInNewWindow (deepLinks.js, index.js).",
        shell_rust: "First-launch and second-instance args are \
                     classified with classify_launch_args(): only \
                     normalized http(s) links survive, --new-window \
                     keeps its link, openDeepLinksInNewWindow is \
                     read from the settings datastore, and the link \
                     is queued per window (`deep-link` event plus \
                     deep_link_take). tauri-plugin-deep-link is a \
                     dependency and lib.rs handles macOS/mobile \
                     on_open_url and get_current through the same \
                     classify/deliver path; Windows/Linux arrive \
                     as second-instance arguments. The scheme is \
                     claimed in tauri.conf.json plugins.deep-link \
                     (desktop schemes + mobile custom scheme), \
                     with no portable-build skip like Electron's \
                     registerProtocolClient. The renderer \
                     listens for `deep-link` and calls \
                     deep_link_take on startup; OS delivery is \
                     not yet proven on a packaged desktop.",
        status: ParityStatus::Partial,
        next_step: "P1: verify an OS-delivered link reaches \
                    deep_link_take on packaged Linux/Windows/\
                    macOS builds, and decide the portable-build \
                    claim skip before packaging ships it.",
    },
    ParityItem {
        area: "Session, permissions, proxy, and request hooks",
        electron: "Default session with permission allowlist \
                   (fullscreen, clipboard write, video-only media, \
                   file system), proxy settings, fixed user agent, \
                   webRequest header/CORS/error hooks, spellchecker \
                   disabled, and an isolated potoken partition \
                   (src/main/index.js, poTokenGenerator.js).",
        shell_rust: "Permission handler wired (tray.rs \
                     permission_handler via Builder::\
                     on_permission_request; lossy, Tauri gives no \
                     origin or directory flag). Proxy settings, \
                     validation, and proxy_enable/disable/state \
                     in tray.rs, registered in lib.rs. Since \
                     ab8ee9d lib.rs builds desktop `main` itself \
                     in setup (build_main_window, config entry's \
                     create flag flipped off, hidden until \
                     geometry restores) and passes the validated \
                     stored proxy to WebviewWindowBuilder::\
                     proxy_url, same as open_app_window for later \
                     windows; an invalid setting is logged and \
                     the shell starts direct. Mobile keeps the \
                     config-created window and no session proxy. \
                     No fixed user agent, CONSENT/SOCS cookies, \
                     webRequest header/CORS/error hooks, or \
                     spellchecker switch; the isolated po-token \
                     window exists, without Electron's partition \
                     session. main_window_proxy_plan() below is \
                     the pure startup decision; lib.rs does not \
                     call it and re-validates in \
                     validated_proxy_url (which also accepts a \
                     known-default port where validate_proxy_url \
                     demands an explicit one).",
        status: ParityStatus::Partial,
        next_step: "P1 proxy: macos-proxy is now a default \
                    feature with a runtime macOS 14+ guard, so \
                    proxied windows and mint apply on macOS 14+ \
                    and log direct below it; desktop proof on a \
                    real Mac is still missing. Tauri takes \
                    the proxy only at window creation, so unlike \
                    Electron's session.setProxy + \
                    closeAllConnections, proxy_enable/disable \
                    never retargets open windows, there is no \
                    bypass list, https/socks4 settings are \
                    refused, and userinfo credentials are \
                    unverified per platform webview. P2: fixed \
                    user agent, request hooks, spellchecker. \
                    P3: dedupe the two proxy validators. Do not \
                    claim Electron's permission model carries over.",
    },
    ParityItem {
        area: "Datastore and settings data",
        electron: "NeDB datastores with IPC CRUD, sync, backup, and \
                   import/export (datastoreIpc.js, datastoreSync.js, \
                   backupArchive.js).",
        shell_rust: "datastore_documents/upsert/remove commands over \
                     the Rust datastore; the shell reads individual \
                     settings (openDeepLinksInNewWindow). No sync, \
                     backup archive, or import/export wiring. The \
                     sync pairing payload codec and transfer \
                     exist in core (sync_pairing_payload.rs, \
                     sync_pairing_transfer.rs) with renderer \
                     caller functions for invite, receiver, \
                     seal, and open (screens/misc.rs), and the \
                     shell HPKE adapter, pairing_action/ \
                     pairing_status commands, and approver \
                     claim/approve exist in code (pairing.rs) \
                     with the renderer invoking and polling \
                     in the Tauri shell; plain web still \
                     reports pairing unavailable, and none \
                     of it is proven live against a sync \
                     server or on a desktop. The custom theme \
                     editor edits customThemes and web \
                     apply_theme applies its background, accent, \
                     and the remaining custom tokens when \
                     present and valid in code; missing or \
                     broken fields keep the built-in palette \
                     value.",
        status: ParityStatus::Partial,
        next_step: "Renderer data screens decide what is missing; \
                    sync/backup need their own design, not a shell \
                    command copy; prove pairing against a \
                    live sync server on a desktop and verify \
                    custom theme tokens in a live browser \
                    before claiming either works end to end.",
    },
    ParityItem {
        area: "Downloads and yt-dlp",
        electron: "Download queue with pause/resume/cancel and \
                   downloadmedia:// streaming (downloadQueue.js).",
        shell_rust: "download_start/list/cancel/pause/resume/remove \
                     plus ytdlp_* commands; finished downloads \
                     notify. The shell ytdlp_download_move command \
                     exists, the renderer move-earlier/ \
                     move-later actions invoke it, and the shell \
                     queue is real in code: start_download queues \
                     past 4 active and drain follows \
                     queuePosition, so a move changes start order, \
                     and shell log/open/remove-file commands \
                     (ytdlp_download_log/open/remove_file) are \
                     invoked by the renderer. The queue \
                     persists unfinished jobs to \
                     yt-dlp-download-queue.json in the app data \
                     folder and restores them (a job running \
                     at close returns paused as interrupted); \
                     a paused or interrupted job resumes in \
                     code, a waiting job rebuilding its \
                     launch with yt-dlp --continue so a \
                     partial file resumes where that is \
                     safe and a refused resume staying \
                     paused, not proven on a desktop. \
                     Partial files go to a per-job \
                     temporary folder in code \
                     (prepare_temporary_folder in \
                     ytdlp.rs: `--paths temp:<folder>` \
                     beside the finished file, \
                     system-temp fallback, owner-marked, \
                     reused on restore, stale folders \
                     swept, only validated folders \
                     removed), also not proven on a \
                     desktop. No downloadmedia:// scheme.",
        status: ParityStatus::Partial,
        next_step: "Verify the shell queue, move drain order, \
                    persisted restore/resume, and \
                    temporary-folder reuse and cleanup \
                    across restarts on a real desktop; \
                    scheme only if the renderer requests \
                    those URLs.",
    },
    ParityItem {
        area: "Cast and external playback",
        electron: "DLNA, Chromecast, and FCast senders with media \
                   servers and power-save hold (castIpc.js, \
                   dlnaCast.js, chromecast.js, fcast.js).",
        shell_rust: "cast_discover/select_device/start/stop commands \
                     over the Rust cast code for DLNA, and the \
                     watch cast menu invokes them; DLNA and \
                     Google Cast/FCast hold power-save while \
                     casting (see blocker item). The \
                     Google Cast mDNS TXT parser in core \
                     (cast_mdns_txt.rs) is used by shell \
                     discovery, the shell registers \
                     remote_cast_discover (cast_discovery.rs) \
                     for Google Cast/FCast mDNS discovery, \
                     and since 4fa19d7 the renderer picker \
                     invokes it for discovery and start/stop: \
                     receivers are choosable, remote \
                     start/status/control/stop commands \
                     exist in shell (UI toggle), no \
                     physical receiver run yet, and the shell caps \
                     and cleans LAN answers (at most 64 \
                     receivers, deduplicated, bounded \
                     control-free fields, usable unicast \
                     address and port), runs one browse per \
                     protocol under a caller deadline, and \
                     returns fixed error categories without \
                     OS detail. The cast FFmpeg mux is \
                     wired in code at d54e7023 \
                     (native_media.rs), so split \
                     video/audio streams are no longer \
                     refused for want of a muxer; no \
                     physical receiver run is recorded.",
        status: ParityStatus::Partial,
        next_step: "Remote start/status/control/stop commands \
                    exist in shell and the cast FFmpeg \
                    mux is wired in code; prove \
                    discovery, muxing, and \
                    playback on physical DLNA/Chromecast/\
                    FCast receivers to claim parity; CI \
                    cannot prove either on a LAN.",
    },
    ParityItem {
        area: "Innertube and SABR data path",
        electron: "Renderer youtubei.js with PO token generation in \
                   an isolated partition: src/botGuardScript.js \
                   bundles bgutils-js (^4.0.3 in package.json) \
                   and src/main/poTokenGenerator.js runs it \
                   there; the renderer scrapes the watch/home \
                   page for window.ytAtN attestation data and \
                   yt config (src/renderer/helpers/api/\
                   local.js), and botGuardScript falls back to \
                   POST youtubei/v1/att/get only when the \
                   attestation carries no interpreter URL.",
        shell_rust: "Mint dispatch is wired: the watch tick \
                     (opentubex-web screens/misc.rs \
                     sabr_tick_commands) services mint \
                     decisions through Player::\
                     po_token_mint_command, and mint_po_token \
                     invokes the shell po_token_generate \
                     (po_token.rs isolated webview, remint \
                     timers) in Tauri or the bridge \
                     mintPoToken in the page itself on the \
                     plain web, never falling back from a \
                     failed shell mint to the renderer. (1) \
                     bgutils inject is wired: lib.rs \
                     ump_host_injection_script (inside \
                     renderer_injection_script) injects \
                     window.OpenTubeXHost.bgutilsUrls naming \
                     the app-local tauri://localhost/bgutils/ \
                     assets unless a host already set it, the \
                     bridge and renderer read it per key \
                     (player-bridge.js mintPoToken, app.rs \
                     host_bgutils_urls/bgutils_urls_config, \
                     settings carrier first), and on the \
                     plain web each unconfigured key falls \
                     back to the vendored bundle in the dist \
                     (./bgutils/<key>.js). The bundle ships: \
                     scanned bgutils-js 4.0.3 is vendored at \
                     rust/bridge/vendor/bgutils-js-4.0.3/, \
                     build-dist.sh copies it to dist/bgutils/, \
                     and po_token.rs defaults and restricts \
                     the minting window to those app-local \
                     assets (remote URLs refused, validated \
                     in po_token.rs and player.rs). (2) \
                     Attestation /att/get: the bridge port \
                     keeps Electron's shape, requiring \
                     initialAttestationData.R and ytConfig \
                     and POSTing youtubei/v1/att/get \
                     (credentials omit, status-only errors) \
                     only when bgChallenge has no \
                     interpreterUrl. The producer now \
                     exists: opentubex-net attestation.rs \
                     (produce_raw_attestation/\
                     fetch_watch_attestation) fetches the \
                     watch page anonymously, extracts \
                     ytAtN/ytcfg, and completes a challenge \
                     without an interpreter URL through \
                     /att/get, and the shell attestation_produce \
                     command now calls it while the \
                     renderer merges its output into the \
                     watch document (data.rs \
                     merge_raw_attestation_into_player_document), \
                     so sabr_mint_request can fill, and \
                     since de4e891 a failed produce shows \
                     a fixed-code failure notice above the \
                     player (app.rs attestation_failure_ \
                     view, bounded retry, cleared on \
                     leaving the video) while the watch \
                     renderer calls po_token_status once \
                     and gates minting on it (unsupported \
                     platforms play without a PO token \
                     instead of minting); a live \
                     packaged mint is still unproven, so \
                     the wiring exists in code and live \
                     proof is missing. (3) \
                     sabrUmpRequest plain web: lib.rs \
                     injects the hook into every shell \
                     renderer, forwarding to the registered \
                     sabr_ump_request (net UmpHost, https \
                     allowlist for youtubei/googlevideo, \
                     size caps, anonymous POST); the plain \
                     web gets no injection and no fetch \
                     fallback, so bridge segment requests \
                     reject player/sabr-unsupported and \
                     plain-web minting runs BotGuard in the \
                     page, not an isolated session; since \
                     56d21cc the watch page shows a \
                     plain-language notice instead of only \
                     the raw host error (app.rs \
                     plain_web_ump_notice: fallback stream \
                     playing, or none can and the desktop \
                     app is the way), which names the gap \
                     without closing it. (4) Segments: the \
                     bridge builds a minimal VOD manifest \
                     from explicit format segments, the \
                     init/index document's sidx/cues \
                     (parseSabrSegmentIndex), or a \
                     segmentDurationSec estimate, and since \
                     56d21cc a live manifest \
                     (live.targetDurationSec) builds the \
                     live window over the LIVE_METADATA \
                     head (SabrLiveWindow, head/window/ \
                     continuation/retime mock-tested in \
                     player-bridge.test.mjs; since \
                     de4e891 the net UMP path also decodes \
                     the live head itself (ump.rs \
                     SabrLiveHead/live_head_only, \
                     unit-tested); no live SABR \
                     stream has played for real), \
                     extracts init/media segments from raw \
                     UMP answers, and caches sent-ahead \
                     segments; net ump.rs builds the \
                     protobuf request, retries handshake \
                     answers up to 8 attempts with backoff \
                     capped at 30 s, and the shell learns \
                     the audio/video pair in prepare_ump_host \
                     (video before audio errors instead of \
                     inventing a format). A harness fetched \
                     real segments (ump.rs header), and its \
                     `--browser` run (rust/bridge/\
                     youtubei-harness.mjs, recorded in \
                     rust/bridge/README.md) played them in \
                     headless Chromium through the bridge: \
                     anonymous, no PO token, `currentTime` \
                     reached 2.398 s with decoded frames \
                     and `playbackProven: true`. That is \
                     decode proof, not a closed P0: \
                     `STREAM_PROTECTION_STATUS` stayed 2 \
                     (attestation pending), the proven run \
                     was a short video buffered from 2 UMP \
                     answers, sustained long-video playback \
                     is not live-verified, and no real mint \
                     or SABR playback is proven in a \
                     desktop or packaged shell build; \
                     bufferedRanges are not player-accurate, \
                     RELOAD_PLAYER_RESPONSE is a structured \
                     signal since 56d21cc (net UmpHost \
                     latches UmpHostSignal::ReloadPlayer \
                     for the retired URL, the bridge emits \
                     sabr:reload-player from the raw bytes; \
                     no live reload has been exercised), \
                     LOGIN_REQUIRED is classified in net \
                     innertube.rs (bot check versus age/ \
                     sign-in, one attested retry at most, \
                     retry_delay backoff with Retry-After; \
                     classification only, it mints nothing \
                     while attestation is unproven live), and \
                     there is no Electron partition \
                     session, referer/CORS header rewrite, \
                     or copied user agent.",
        status: ParityStatus::Partial,
        next_step: "P0 live proof: run the packaged \
                    desktop session so the wired \
                    attestation_produce merge and mint are \
                    proven live, bgutilsUrls injection \
                    notwithstanding. P0 plain \
                    web: decide a sabrUmpRequest host for \
                    it (a proxy the page may POST through) \
                    or keep the honest sabr-unsupported \
                    rejection (the plain-language notice \
                    landed at 56d21cc). P1: prove a real \
                    mint plus sustained VOD and live \
                    segment playback in a desktop build \
                    (the Chromium harness decode proof \
                    above is anonymous and attestation- \
                    pending, status 2; the live window \
                    and segment-index parsing are \
                    mock-tested only); do not claim \
                    SABR parity from segment unit tests.",
    },
    ParityItem {
        area: "External routes (Twitch and friends)",
        electron: "External platform routes browse and play media \
                   from other platforms in the renderer.",
        shell_rust: "external_view in opentubex-web app.rs \
                     fetches channel/playlist/category/search \
                     through external_fetch_requests plans \
                     (data.rs: Twitch, Dailymotion, PeerTube, \
                     media.ccc, Odysee by claim or reference \
                     and its playlists, SoundCloud by numeric \
                     id or permalink, Rumble, Bilibili \
                     including series) over plain \
                     webview fetch, screens/external.rs renders \
                     them, external cards link the hash routes, \
                     and the media route mounts the embed/direct \
                     bridge host (frame-src https: in \
                     tauri.conf.json). Since e6e67a4 the \
                     non-Twitch platforms also have a generic \
                     home/search route (ExternalTarget::Home, \
                     screens/external_home.rs \
                     ExternalHomeScreen, reached from the \
                     Platform lain platform page): an empty \
                     query loads the home list and a submitted \
                     query reloads it as search results, for \
                     SoundCloud, Bilibili, Dailymotion, \
                     PeerTube, media.ccc, Odysee (lighthouse \
                     hits plus the claim follow-up), and \
                     Rumble, planned and folded in data.rs \
                     external_home_requests/\
                     external_home_document over the same \
                     external_fetch path; Twitch keeps its \
                     own live/categories/search screen. \
                     SoundCloud api-v2, \
                     Bilibili API, and Rumble page GETs route \
                     through fetch_external_shell_get \
                     (screens/external.rs, called from app.rs) \
                     to the shell soundcloud_client_id, \
                     bilibili_fetch, and rumble_fetch commands; \
                     a challenged Rumble answer opens the shell \
                     challenge window (pass_rumble_challenge, \
                     session cookies in the shell) and retries \
                     once, and the plain web gets an honest \
                     error instead. A live Twitch stream mounts \
                     the chat panel (TwitchChatPanel in \
                     screens/external.rs, read anonymously \
                     over the IRC WebSocket signed out, as \
                     TwitchChat.vue does) and the rewards \
                     panel, the account row, and the follow \
                     toggle, and the Twitch page mounts the \
                     account row. Since 5abca00 the Twitch \
                     account is wired in the shell \
                     (rust/shell/src/twitch_account.rs: \
                     device-code sign-in start/poll/cancel, \
                     validate, sign-out, channel rewards, \
                     redeem, set-follow (one follow source: \
                     the account when signed in, the local \
                     followedChannels list otherwise, merged \
                     once per account), a stored refresh \
                     token refreshed once on a 401, and \
                     send-chat; the token never reaches the \
                     renderer), and app.rs \
                     twitch_shell_state supplies account, \
                     rewards, and the sign-in/sign-out/\
                     send/redeem/follow callbacks as Some \
                     inside the shell; on the plain web the \
                     callbacks stay None and the screens \
                     render their honest not-wired states, \
                     with only the twitchAccount carrier \
                     identity showing (categories are \
                     Twitch-only in the original too). Live \
                     proof in a desktop build is still \
                     missing: no platform has a recorded \
                     home/search, open/challenge/play, or \
                     Twitch sign-in/send/redeem/follow run, \
                     and live playback there is unproven. \
                     The SoundCloud/PeerTube/Rumble \
                     trending endpoints were fixed in code \
                     at 96dd1a3 (formatted at 4c6f27c) after \
                     the earlier anonymous live check failed \
                     on the old endpoints; no new live or \
                     desktop proof is claimed. Continuation \
                     load-more is wired in code for the \
                     non-Twitch home/search route \
                     (app.rs load_more_external_home, \
                     data.rs external_home_next_requests; \
                     f16d4bc) and for Twitch live/search \
                     by cursor (data.rs \
                     twitch_page_requests, app.rs \
                     load_more_external; 9ac8078), not yet \
                     proven live. The external/Twitch \
                     bridge recorders and harnesses \
                     bound their evidence (capped \
                     response bodies refused past \
                     the cap, Rumble cookie jar \
                     mirroring the Rust caps and \
                     scoping, bounded free text and \
                     error/sample lists); harness \
                     hardening only, still no \
                     desktop render/playback or \
                     live Twitch account run.",
        status: ParityStatus::Partial,
        next_step: "P1: prove one platform end to end in a \
                    desktop build first (Rumble: home/search, \
                    open a channel, pass the challenge, \
                    play), with a screenshot; then the \
                    SoundCloud/Bilibili shell invokes and \
                    one Twitch device-code sign-in plus \
                    send/redeem/follow the same way. The \
                    home/search and Twitch wiring is code, \
                    not proof; do not raise this past \
                    Partial on unit tests alone.",
    },
    ParityItem {
        area: "RSS conditional refresh",
        electron: "Subscription RSS feeds refresh with conditional \
                   requests so unchanged feeds cost no body.",
        shell_rust: "Wired in the renderer, not CoreOnly: \
                     with useRssFeeds each Home/Subscriptions \
                     channel fetch in opentubex-web app.rs is \
                     conditional on the persisted feed cache \
                     (persist.rs FeedCacheEntry etag/\
                     last_modified, rss:<feedUrl>): stored \
                     validators go out as If-None-Match/\
                     If-Modified-Since, a 304 serves the cached \
                     rows and folds validators, and a fresh \
                     body replaces rows and validators wholesale \
                     (rss_conditional_headers/rss_feed_outcome, \
                     unit-tested). In the Tauri shell the \
                     renderer invokes the shell \
                     rss_refresh_feed command (app.rs \
                     fetch_rss_feed/rss_shell_args/ \
                     rss_shell_outcome; rss_refresh.rs, \
                     registered in lib.rs), which runs \
                     opentubex-net refresh_rss_feed outside \
                     the webview for the two feed shapes it \
                     validates, and a shell failure is the \
                     channel's error, never a silent web \
                     retry; on the plain web the renderer \
                     makes the conditional fetch itself. No \
                     live desktop run proves a second \
                     refresh actually sends the validators \
                     and is answered 304.",
        status: ParityStatus::Partial,
        next_step: "P1: prove it live in a desktop build: \
                    refresh one subscribed feed twice and record \
                    If-None-Match/If-Modified-Since on the second \
                    request and the 304 serving cached rows. \
                    The two paths are per platform (shell \
                    command in Tauri, conditional fetch on \
                    the plain web), so keep their validator \
                    and 304 behavior in step rather than \
                    deleting one.",
    },
    ParityItem {
        area: "Player presentation state",
        electron: "Theatre/fullscreen/PiP/miniplayer layouts with \
                   defaultViewingMode applied on first load.",
        shell_rust: "State machine landed at 2a1bb36 in \
                     opentubex-web player.rs (enter/leave_\
                     presentation remember the inline return \
                     layout, apply_default_viewing_mode arms \
                     transient layouts for first load). Native \
                     fullscreen/PiP requests from the host are not \
                     proven in a real browser or desktop build.",
        status: ParityStatus::Partial,
        next_step: "Prove theatre/fullscreen/PiP transitions in \
                    the browser gate and a desktop build; the \
                    state machine alone is not presentation parity.",
    },
    ParityItem {
        area: "Mobile (Android/iOS)",
        electron: "Capacitor Android and iOS apps (android/, ios/) \
                   beside the Electron desktop build; tvOS is a \
                   native Swift app (tvos/).",
        shell_rust: "One Tauri shell: run() behind \
                     cfg_attr(mobile, tauri::mobile_entry_point), \
                     library crate (staticlib/cdylib/rlib), \
                     desktop-only menu/tray cfg-gated out, \
                     deep-link mobile scheme claimed in \
                     tauri.conf.json, bundle android/iOS config \
                     present. CI hard gates (.github/workflows/\
                     rust.yml): Android cargo check plus a debug \
                     APK built from the committed gen/android \
                     project (CI only generates it if missing) \
                     and an iOS cargo check plus an unsigned \
                     simulator build with gen/apple generated \
                     in-job on macOS, not yet committed \
                     (since 56d21cc CI uploads that generated \
                     gen/apple project, build output excluded, \
                     as an artifact for review and committing \
                     like gen/android, and the macOS shell leg \
                     and iOS job share one FIFO queue per ref \
                     with queue: max, so a waiting job stays \
                     pending in the open instead of being \
                     replaced; pending is not a pass; at \
                     e6e67a4 android succeeded and iOS and \
                     the macOS shell leg were still \
                     pending). \
                     No emulator, simulator, or device run, no \
                     signed release/IPA, other Android ABIs \
                     unbuilt. Mobile limits: config-created \
                     window with no session proxy, the PO \
                     webview refuses Android and iOS (no \
                     isolated mint window on either; since \
                     56d21cc the registered po_token_status \
                     command reports supported: false with \
                     the play-without-po-token fallback, and \
                     the watch renderer calls it once and \
                     gates minting on it), tray \
                     and app menu are \
                     desktop-only, and OS deep-link delivery is \
                     unproven. tvOS has no Tauri target at \
                     all, so no Rust tvOS build exists to \
                     test; the CI tvos job builds nothing \
                     Rust-side and the Swift tvos/ app stays \
                     authoritative until Zan decides \
                     keep-native-or-drop.",
        status: ParityStatus::Partial,
        next_step: "P1: run the debug APK and simulator build on \
                    an emulator/simulator (then a device), prove \
                    deep-link delivery and playback there, and \
                    decide signing before any release claim. \
                    tvOS stays native or is dropped by decision, \
                    not by silence.",
    },
];

/// The remaining gaps at HEAD `b6270b9`, ranked P0 (SABR
/// playback cannot start in a shipped build) through P3
/// (polish and dedupe). Each entry is (priority, area in
/// `PARITY_AUDIT`, file evidence), in priority order. The
/// stale entries (bgutilsUrls, attestation, macos-proxy,
/// Twitch chat, gen/android, RSS) were refreshed at
/// `fc9a484`, the RSS renderer invoke, the SABR
/// Chromium decode proof, and the test counts at
/// `9b29650`, the SABR live window/segment-index,
/// reload signal, LOGIN_REQUIRED backoff, plain-web
/// notice, Twitch account carrier, `po_token_status`,
/// and CI queue/gen/apple artifact at `56d21cc`, and
/// the attestation producer caller (wired by
/// then, live mint unproven), external
/// home/search, the Twitch shell
/// callbacks, and the CI state at `e6e67a4`, refreshed
/// for stale wording only at `4c6f27c`, and at
/// `9ac8078` for the Twitch load-more wording, and
/// at `de4e891` for the attestation failure surface,
/// `po_token_status` caller, SABR live-head decode,
/// and Rumble browser-check/user-agent alignment, at
/// `908110d` for the P0 proof-path hardening wording
/// (mint validation, SABR 60-second harness, phone
/// gate, emulator CI, external desktop recorder;
/// code/harness only, not live evidence), and at
/// `c8870cf` for the shell test compile fix, and
/// at `00a70cd` for the mint caps, SABR played-time
/// verdict, gate/external recorder verdicts, and CI
/// secret scoping, at `7ab1118` for the Twitch
/// account evidence recorder (rust/bridge/
/// twitch-account-recorder.mjs, harness only, no
/// live account run), at `34f7282`
/// for twitch_account_validate wired but
/// not proven live, the sync
/// pairing payload codec without HPKE wiring, the
/// cast TXT parser without UI wiring, and the
/// build-workflow artifact `if-no-files-found:
/// error`, and at `de5527f` for the real
/// in-memory shell downloads queue (not proven on
/// a desktop) and apply_theme reading customThemes
/// (background and accent in code, other tokens
/// still built-in, no live proof), with the stale
/// move/theme entries removed, and at `6d04506`
/// (clippy fix `e10b84c`) for the Twitch account
/// console-to-recorder chain, the stored refresh
/// token, the single follow source, the downloads
/// log/open/remove-file shell commands, the
/// pairing SHA-256 comparison code (still no
/// caller), and the Cast TXT parser as the single
/// core source for shell discovery, all code and
/// harness only with no live run, and at
/// `10dd9ed`/`c5d898f` for the persisted
/// downloads queue, Twitch follows sync and
/// pending follow resend, the pairing transfer
/// and renderer caller without a shell HPKE
/// adapter or handler, and custom theme tokens
/// applying when present and valid, and at
/// `4fa19d7` for the Google Cast/FCast picker
/// wired to the shell `remote_cast_discover`
/// command for discovery and start/stop (receivers
/// choosable, remote commands in shell, no physical
/// run yet, LAN answers capped and cleaned), the
/// bridge PO-token retry on a long untrusted
/// token, the net SABR UMP budget charging
/// non-contributing MEDIA and MEDIA_END parts,
/// the gate harness getter-only `__bridgeGate`,
/// and the build-workflow keystore and release
/// asset-count hardening, all code and
/// harness only with no live run, and at
/// `fed41db` for the mint caps and error
/// redaction, SABR status latch and malformed
/// parts, gate and recorder verdicts, desktop
/// session output redaction and profile
/// deletion, cast start-reply sanitizing,
/// History pagination, and the exact
/// release-asset and emulator/simulator CI
/// checks, documentation alignment only with
/// no live run and no P0 status rose, and at
/// `3cfb678` for the downloads temporary
/// folder in code, mint challenge parity and
/// wider mint-error redaction, SABR
/// media-chunk/init-index caps, gate and
/// recorder verdict hardening, pairing
/// secret redaction and wiping, and CI
/// permission scopes with an iPhone-only
/// simulator pick, documentation alignment
/// only with no live or desktop run and no
/// P0 status rose, and at `4175834` for the
/// mint caps before allocation, SABR/UMP caps,
/// gate dist stamps, recorder vetoes,
/// downloads queue safety on top of the
/// per-job temporary folder, and CI per-step
/// timeouts, documentation alignment only with
/// no live or desktop run and no P0 status
/// rose, and at `b9d836b` for the mint slot
/// field extraction, SABR/UMP caps, gate and
/// recorder verdicts, pairing key type,
/// downloads FIFO guard, and CI asset checks,
/// documentation alignment only with no live
/// or desktop run and no P0 status rose, and
/// at `1df54ca` for documentation labels only
/// (HEAD, test counts, and CI state), with no
/// item re-audited and no P0 status rose, and
/// at `b6270b9` for mint worker respawn, SABR
/// policy parsing, gate and recorder vetoes,
/// pairing PSK pinning, a downloads claim
/// guard, and CI scope tightening, code,
/// harness, and CI configuration only with no
/// live run and no P0 status rose;
/// at `557f4b9` for mint single attest, SABR
/// error precedence, gate and recorder
/// vetoes, the pairing exchange client with
/// no caller yet (the `pairing_action`/
/// `pairing_status` shell commands plus
/// renderer invoke and poll are planned and
/// being worked by the coordinator, not in
/// this HEAD, and the approver QR side is
/// still a gap), downloads caps, and CI
/// timeouts, code, harness, and CI
/// configuration only with no live or
/// desktop run and no P0 status rose, and at
/// `6bce197`/`98eca78`/`afb8d16`/`550ec3d`
/// for the pairing shell commands plus
/// renderer invoke and poll, the approver
/// claim/approve side with encrypted device
/// info and retry of a kept claim, SABR
/// cuepoints, gate and recorder vetoes, and
/// iOS/tvOS CI test-count assertions, code,
/// harness, and CI configuration only with
/// no live or desktop run and no P0 status
/// rose, and at `58b3c59` for the pairing
/// receiver QR, mint host pinning, SABR
/// duplicate MEDIA_HEADER id, gate
/// provenance, recorder vetoes, window gates,
/// and CI emulator asserts, and at `003f2ba`
/// for web UMP request-format validation,
/// mint bgutils platform spelling, pairing
/// inviter cancel, the gate rendered-video
/// verdict, recorder encoded-label decoding,
/// downloads live snapshot merging, DLNA SSDP
/// LAN-sender-only discovery, and CI
/// concurrency groups, code, harness, and CI
/// configuration only with no live or
/// desktop run and no P0 status rose, and at
/// `aec6e72` for the documentation label and
/// test-count refresh only here, at `d54e7023`
/// for the cast FFmpeg mux wired in code (no
/// physical receiver run recorded) and the rest
/// of that code and harness batch, and at
/// `2cbab159` for mint remint remaining-time
/// handling, SABR live-head carry, gate seeking
/// veto, recorder leet and reversed label
/// decoding, pairing busy retry, downloads
/// camelCase redaction, cast mDNS LAN-only
/// discovery, and CodeQL cache mode, code,
/// harness, and CI configuration only, with
/// yt.nazuaf.com not switched to the Rust build,
/// the repository README not replaced, all five
/// P0s staying open, no item re-audited and no
/// P0 status rose, and at `1ef282db` for the
/// documentation label refresh only here over
/// the P0-hardening batches after `2cbab159`,
/// with the iOS/tvOS structural gaps stated as
/// they are, no item re-audited and no P0
/// status rose;
/// coordinator brief test counts for
/// `1ef282db`, not recounted here: web 476,
/// net 204, bridge 258/258,
/// bridge Twitch account tests 14/14 last
/// known; the
/// SoundCloud/PeerTube/Rumble trending endpoint fixes
/// from `96dd1a3` replace the endpoints that failed the
/// earlier live check, with no new live or desktop
/// proof claimed, and continuation load-more is
/// wired in code for the non-Twitch home/search
/// route and Twitch live/search, not yet proven live;
/// no CI result for `1ef282db` is recorded here
/// (remote still `c4f0d78` in the brief),
/// and in the latest CI reported before
/// `afb8d16` Conflicts, rust, web, and tvos
/// succeeded and the rest were still running or
/// queued when reported, which is not a pass for
/// the rest and not a result for `1ef282db`); the
/// rest stand
/// as last audited. Closed and therefore absent: the
/// renderer PO-mint dispatch (opentubex-web
/// screens/misc.rs, player.rs), the tray_cancel_closing
/// invoke (app.rs), the bgutilsUrls source (shell
/// injection in lib.rs ump_host_injection_script plus
/// the plain-web dist fallback in app.rs
/// bgutils_urls_config), the renderer RSS shell invoke
/// (app.rs fetch_rss_feed), the Twitch account identity
/// and, since `5abca00`, its shell rewards and
/// sign-in/sign-out/send/redeem/follow callbacks
/// (live proof remains below), the live-manifest
/// rejection (bridge SabrLiveWindow; live proof remains
/// below), and, since `e6e67a4`, generic external
/// home/search for the non-Twitch platforms (live
/// proof remains below). One P0 code entry is closed by the
/// attestation wiring; what is left is the plain web
/// still having no UMP host, named below, plus the
/// live-proof gates. The five live-proof P0 gates in
/// `RUST-MIGRATION.md` are a wider ranking than these
/// two code entries and all five stay open: (1) PO
/// mint in the packaged app (live proof of the wired
/// attestation chain plus the Innertube P1), (2) SABR playback end to
/// end, sustained and fully attested (the plain-web
/// P0 and Innertube P1 below), (3) the real-phone
/// browser gate and yt.nazuaf.com switch-over (a
/// renderer gate with no shell entry below), (4)
/// mobile/tvOS device installs (the mobile P1 below),
/// and (5) external/Twitch live rendering and playback
/// (the external P1 below). The Chromium decode proof
/// (`currentTime` 2.398 s, `playbackProven: true`,
/// `STREAM_PROTECTION_STATUS` 2) is recorded in the
/// Innertube P1, not as a P0 closure.
pub const NEXT_GAPS: &[(&str, &str, &str)] = &[
    ("P0", "Innertube and SABR data path",
     "The plain web has a fetch UMP transport (the sabrUmpRequest hook, createWebSabrUmpRequest in rust/bridge/player-bridge.js, SabrUmpHost::Web in rust/crates/opentubex-web/src/player.rs), but its CORS path to googlevideo is unproven in a real browser and a rejected fetch has no runtime fallback to a direct or manifest source, so the player can fail outright on plain web; plain-web BotGuard would also run in the page, not an isolated session. Code only, audited at e6b57cce; no live plain-web or phone SABR run, so this gap stands."),
    ("P1", "Session, permissions, proxy, and request hooks",
     "macOS proxy applies only on macOS 14+ (macos-proxy is default-on in rust/shell/Cargo.toml, gated helper in po_token.rs macos_proxy_supported_for/proxy_url_supported); below 14 windows log direct, and no real-Mac proof exists yet; proxy_enable/disable cannot retarget open windows (creation-time proxy_url only)."),
    ("P1", "Deep links (opentubex://)",
     "Plugin initialized, scheme claimed in rust/shell/tauri.conf.json, macOS on_open_url handled in rust/shell/src/lib.rs, but OS delivery to deep_link_take is unproven on packaged builds and there is no portable-build claim skip."),
    ("P1", "Power save blocker",
     "Renderer play/pause calls wired (opentubex-web player.rs), but the inhibitor in rust/shell/src/tray.rs is unproven on a real Linux/Windows/macOS desktop."),
    ("P1", "RSS conditional refresh",
     "Conditional refresh is wired in opentubex-web app.rs/persist.rs (persisted ETag/Last-Modified, 304 serves cached rows); in the Tauri shell the renderer invokes the shell rss_refresh_feed command (app.rs fetch_rss_feed, rust/shell/src/rss_refresh.rs calling opentubex-net refresh_rss_feed) and on the plain web it fetches conditionally itself, but neither path is proven live in a desktop build."),
    ("P1", "Innertube and SABR data path",
     "SABR live and segment indexes are code, not proof (live-proof P0 gates 1 and 2): the bridge (rust/bridge/player-bridge.js buildMinimalSabrManifest, parseSabrSegmentIndex, SabrLiveWindow over the LIVE_METADATA head), the net live-head decode (ump.rs SabrLiveHead/live_head_only since de4e891), the attestation failure surface and po_token_status mint gating in the watch renderer (de4e891), and the structured reload signal (net UmpHostSignal::ReloadPlayer in rust/crates/opentubex-net/src/ump.rs, bridge sabr:reload-player) are mock/unit-tested only, LOGIN_REQUIRED classification and retry backoff (rust/crates/opentubex-net/src/innertube.rs) mint nothing on their own while a live attested mint is unproven, and no live SABR stream or live reload has played for real. The harness --browser run (rust/bridge/youtubei-harness.mjs, rust/bridge/README.md) decoded real SABR segments in headless Chromium (currentTime 2.398 s, playbackProven true) anonymously with no PO token, but STREAM_PROTECTION_STATUS stayed 2, sustained long-video playback is not live-verified, and no real mint or SABR/UMP playback is proven in a desktop or packaged shell build. At 003f2ba validated bgutils URLs are stored in this platform's asset spelling (http://tauri.localhost on Windows/Android, tauri://localhost elsewhere, rust/shell/src/po_token.rs) so the mint import origin matches what Tauri serves, and the bridge live verdict requires the video element rendered at a watchable size inside the viewport (rust/bridge/player-bridge.js), so a hidden, 1px, detached, or offscreen element advancing does not count as observed playback; code and harness only, no live mint or playback."),
    ("P1", "External routes (Twitch and friends)",
     "External home/search and Twitch are wired code, not live proof (live-proof P0 gate 5): since e6e67a4 the non-Twitch platforms (SoundCloud, Bilibili, Dailymotion, PeerTube, media.ccc, Odysee, Rumble) load home and search through ExternalTarget::Home and screens/external_home.rs ExternalHomeScreen, planned and folded by external_home_requests/external_home_document in rust/crates/opentubex-web/src/data.rs, and since 5abca00 twitch_shell_state in app.rs supplies rewards and the sign-in/sign-out/send/redeem/follow callbacks as Some in the shell (rust/shell/src/twitch_account.rs, token never reaches the renderer; None and honest not-wired states on the plain web), with Twitch live chat reading anonymously over the IRC WebSocket (TwitchChatPanel in screens/external.rs); the SoundCloud/PeerTube/Rumble trending endpoints were fixed in code at 96dd1a3 (formatted at 4c6f27c) after the earlier live check failed on the old endpoints, with no new live or desktop proof claimed, and continuation load-more is wired in code for non-Twitch home/search (f16d4bc) and Twitch live/search at 9ac8078 (data.rs twitch_page_requests, app.rs load_more_external, TwitchScreen props), not yet proven live, so load-more closes none of the five live-proof P0 gates and gate 5 stays open; Rumble browser-check detection from the page head (net rumble_text.rs is_browser_check) and challenge/fetch user-agent alignment landed in code at de4e891, still not proven live; yet no platform has a recorded desktop home/search, open/challenge/play, or Twitch sign-in/send/redeem/follow run and embed/live playback is unproven there; the external recorder verdicts were hardened at 00a70cd and at 7ab1118 rust/bridge/twitch-account-recorder.mjs exists, an offline snapshot-to-verdict recorder for those account outcomes (passed only on complete live evidence, secrets counted never printed; bridge account tests last known 14/14), recorder harness only with no live proof, watching still needs no account, and gate 5 stays open; at 34f7282 twitch_account_validate is wired in the shell (rust/shell/src/twitch_account.rs) and called by the renderer (app.rs), with no live validation run recorded; at 6d04506 the account console chains into the recorder (desktop-session.sh --twitch-account runs it over the console snapshot skeleton), the shell stores a refresh token and refreshes once on a 401, and follows have one source of truth (account when signed in in the shell, local list otherwise), still with no live account run; at 10dd9ed Twitch follows sync with the account and at c5d898f pending follow/unfollow changes are resent (pendingFollows), code only with no live account run; at b9d836b the external harness and Twitch recorder verdicts were hardened further (claim-shaped error vetoes, linked identities counted once, flood pages counted as zero, normalized duplicate sections and conflicting user identity refused), and at 003f2ba the external and Twitch recorders decode encoded label spellings (numeric and separator entities, percent-encoded ASCII, backslash escapes, fullwidth and accented forms) before matching secret labels and failure claims, harness only with no live proof. (SoundCloud permalink, Odysee reference and playlist, and Bilibili series load through external_followup_requests in rust/crates/opentubex-web/src/data.rs; categories are Twitch-only in the original too.)"),
    ("P1", "Mobile (Android/iOS)",
     "CI builds only (live-proof P0 gate 4): Android debug APK from the tracked rust/shell/gen/android project and unsigned iOS simulator app with gen/apple generated in-job on macOS, not yet committed (CI uploads the generated gen/apple project as a review artifact and queues the macOS shell leg and iOS job FIFO per ref with queue: max, .github/workflows/rust.yml; at e6e67a4 android succeeded and iOS and macOS were still pending, and a pending job is not a pass), no emulator/simulator/device run and no signed release; mobile window takes no session proxy, PO webview refuses Android and iOS and po_token_status reports the play-without-po-token fallback and the watch renderer now calls it once on mount and gates minting on it (rust/shell/src/po_token.rs), not yet proven on a device, deep-link delivery unproven, tvOS has no Tauri target. At 003f2ba the workflows that still had no concurrency group gained one (write/publish queue with queue: max and never cancel in progress; CodeQL and the Windows registry tests cancel only superseded pull request runs); CI configuration, not a green run or a device install. Structural at 1ef282db: gen/apple is still generated in CI on macOS and not committed (unlike gen/android), the iOS build is unsigned simulator only with no signed IPA and no isolated mint window, and tvOS has no Tauri target at all, so there is no Rust tvOS build to install and Zan's keep-native-or-drop decision is still open; the Swift ios/ and tvos/ shells stay authoritative."),
    ("P2", "Downloads and yt-dlp",
     "The shell downloads queue is real in code (rust/shell/src/ytdlp.rs: start_download queues past 4 active, drain follows queuePosition, ytdlp_download_move changes start order) with shell log/open/remove-file commands the renderer invokes, and the downloads screen shows queued rank; unfinished jobs persist to yt-dlp-download-queue.json in the app data folder and restore after a restart (a job running at close returns paused as interrupted), and a paused or interrupted job resumes in code (a waiting job rebuilds its launch with yt-dlp --continue so a partial file resumes where that is safe, and a resume validation refuses stays paused), and partial files go to a per-job temporary folder in code (prepare_temporary_folder/add_temporary_paths in rust/shell/src/ytdlp.rs: --paths temp:<folder> beside the finished file, system-temp fallback, owner-marked, reused on restore, stale folders swept, only validated folders removed), and at 4175834 the queue file is size-capped, a symlinked queue file is replaced instead of followed, duplicate queue positions are renumbered, and a job paused before any pid exists pauses, and at b9d836b restore opens only regular files so a planted FIFO queue file or temporary-folder owner mark cannot hang startup, and at 003f2ba the shell snapshot carries the renderer row fields (errorMessage, hasLog, mode, videoId, playlistId, destinationCount) and the renderer merges live yt-dlp-download events plus an initial ytdlp_download_list into its carrier rows (apply_download_snapshot in rust/crates/opentubex-web/src/app.rs), so a restored queue shows current status and unknown jobs get their own row, but no desktop run proves the queue, the restore, the resume, the snapshot merge, or the temporary-folder reuse and cleanup."),
    ("P2", "Datastore and settings data",
     "The custom theme editor edits and deletes customThemes (rust/crates/opentubex-web/src/screens/misc.rs) and apply_theme in rust/crates/opentubex-web/src/app.rs applies the background, accent, and the remaining custom tokens (text, surfaces, border, error, shadow) when present and valid in code, with missing or broken fields keeping the built-in palette value, and no live run proves it."),
    ("P2", "Datastore and settings data",
     "The sync pairing payload codec and transfer exist in core (rust/crates/opentubex-core/src/sync_pairing_payload.rs, sync_pairing_transfer.rs) with renderer caller functions for invite, receiver, seal, and open (rust/crates/opentubex-web/src/screens/misc.rs), the shell HPKE adapter exists (ShellHpke in rust/shell/src/pairing.rs, hpke 0.15 X25519/HKDF-SHA256/AES-GCM-256 PSK mode, interop-vector tested offline), and since 557f4b9 the sync-server exchange client is real code too (PairingClient in rust/shell/src/pairing.rs: capabilities and create/get/claim/approve/consume/cancel on /v1/pairing over ureq, core-validated, no redirects, capped body, normalized HTTPS origins only), and in the batch after 557f4b9 it gained its caller: shell pairing_action/pairing_status commands own the flow state (invite minting, recipient session, poll, consume, HPKE open) and the renderer invokes and polls in the Tauri shell, while plain web still reports pairing unavailable honestly. The approver side landed in code at 98eca78 (entering the other device's QR code to claim and approve with the account token and privacy transfer), at afb8d16 its claim carries encrypted device info, and at 550ec3d a claim is kept for retry of the same code after a failed seal or approve; it is proven only against a fake transport offline, and at 003f2ba cancelling a waiting inviter deletes its registered session best-effort so a cancelled invite cannot still be approved, and a cancel naming another origin restores the flow untouched (rust/shell/src/pairing.rs), and none of it is proven live against a sync server or on a desktop, so pairing is not proven end to end yet."),
    ("P2", "Cast and external playback",
     "The Google Cast mDNS TXT parser in core (rust/crates/opentubex-core/src/cast_mdns_txt.rs) is the single source shell discovery uses, the shell registers remote_cast_discover (rust/shell/src/cast_discovery.rs) for Google Cast/FCast mDNS discovery, and the renderer picker invokes it for discovery and start/stop (rust/crates/opentubex-web/src/screens/extra.rs): receivers are choosable, remote start/status/control/stop commands exist in shell (UI start/stop toggle), the shell caps and cleans LAN answers and returns fixed error categories, and no physical receiver run is recorded, so Google Cast/FCast casting is wired in code but not proven live. DLNA SSDP discovery at 003f2ba accepts only a private or link-local LAN sender (parse_ssdp_location in rust/shell/src/native_media.rs), dropping spoofed loopback, public, unspecified, and CGNAT sources before the description fetch; still no physical receiver run. At d54e7023 the cast FFmpeg mux is wired in code (plan_cast_mux plus the shell muxer in rust/shell/src/native_media.rs), so split video/audio streams are no longer refused for want of a muxer; at 2cbab159 cast mDNS discovery is LAN-only in code, and still no physical receiver run is recorded, so the mux is wired but not proven live."),
    ("P2", "Tray, dock, and taskbar media controls",
     "Media items, new-window item, SET_TRAY_ICON selectable/monochrome icons, dock/thumbnail-toolbar buttons, and quit confirmation absent from rust/shell/src/tray.rs; labels English only."),
    ("P2", "Application menu",
     "Labels English, keyboardShortcuts overrides unread, Trending/Most Popular always shown (menu_item_visible in parity_audit.rs not called by lib.rs build_app_menu), no shortcut-blocked-window set, no macOS app menu."),
    ("P2", "Context menu",
     "Tab-strip items, external search engines, and Invidious copy link absent from context_menu_spec in rust/shell/src/lib.rs; labels English."),
    ("P2", "Session, permissions, proxy, and request hooks",
     "No fixed user agent, CONSENT/SOCS cookies, webRequest header/CORS/error hooks, or spellchecker switch in rust/shell/src; permission mapping has no origin/directory flag."),
    ("P2", "Power save blocker",
     "Cast power-save hold is wired in code for DLNA (lib.rs) and Google Cast/FCast (cast_discovery.rs) but unproven with a real receiver on a real desktop."),
    ("P2", "Tabs and windows",
     "No incognito window, closed-window restore, previews, multi-select, or tab sync in rust/shell/src."),
    ("P3", "Session, permissions, proxy, and request hooks",
     "Two proxy validators disagree on an explicit port: validate_proxy_url in parity_audit.rs requires one, validated_proxy_url in rust/shell/src/lib.rs accepts a known-default port; main_window_proxy_plan has no caller."),
    ("P3", "Tray, dock, and taskbar media controls",
     "Window titles reach the tray menu only at the next refresh (right click/focus/hide/show/open/close); Tauri has no title-changed event (rust/shell/src/tray.rs header)."),
    ("P3", "Context menu",
     "Selection label truncates by chars not graphemes and unavailable edit items are omitted where Electron disables them (context_menu_spec in rust/shell/src/lib.rs)."),
    ("P3", "Custom protocol handlers",
     "downloadmedia:// and imagecache:// unregistered; only needed if the renderer starts requesting those URLs (custom_scheme in parity_audit.rs classifies them)."),
];

/// What a launch or second-instance handoff should do, mirroring the
/// `second-instance` handler in `src/main/index.js`. The quitting/
/// relaunch branch and tray show/hide choice stay with the caller,
/// which owns window state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LaunchAction {
    /// No link: bring the existing window forward.
    FocusExisting,
    /// Open the web link in the existing window.
    OpenInExisting(String),
    /// Open the web link in a new window (`--new-window`, or a deep
    /// link while `openDeepLinksInNewWindow` is on).
    OpenInNewWindow(String),
    /// `--new-window` without a link.
    NewWindow,
}

/// Classifies launch arguments (without the program name, matching
/// what the shell's single-instance handoff forwards). Only http(s)
/// web links survive normalization, so internal routes and flags
/// other than `--new-window` never open anything, as in Electron.
pub fn classify_launch_args(args: &[String], open_deep_links_in_new_window: bool) -> LaunchAction {
    // Core get_link_url skips argv[0] like the JS original.
    let argv: Vec<Option<&str>> = std::iter::once(None)
        .chain(args.iter().map(|arg| Some(arg.as_str())))
        .collect();
    let link = get_link_url(&argv);
    let new_window = args.iter().any(|arg| arg == "--new-window");
    match (new_window, link) {
        (true, Some(url)) => LaunchAction::OpenInNewWindow(url),
        (true, None) => LaunchAction::NewWindow,
        (false, Some(url)) if open_deep_links_in_new_window => LaunchAction::OpenInNewWindow(url),
        (false, Some(url)) => LaunchAction::OpenInExisting(url),
        (false, None) => LaunchAction::FocusExisting,
    }
}

/// Converts a portable shortcut (`ctrl+shift+T`, as stored in the
/// keyboardShortcuts setting) to a Tauri/muda menu accelerator.
/// Returns `None` for empty and range shortcuts (via core's Electron
/// conversion) and for keys muda's parser does not name, so a menu
/// item ends up without an accelerator instead of failing to build.
pub fn tauri_accelerator(shortcut: &str) -> Option<String> {
    let electron = get_electron_accelerator(shortcut)?;
    let mut parts: Vec<&str> = electron.split('+').collect();
    let key = parts.pop()?;
    // Electron spells the plus key "Plus"; muda wants the literal.
    let key = if key == "Plus" { "+" } else { key };
    if !is_muda_key(key) {
        return None;
    }
    let mut accelerator = parts.join("+");
    if !accelerator.is_empty() {
        accelerator.push('+');
    }
    accelerator.push_str(key);
    Some(accelerator)
}

/// Whether muda's accelerator parser names this key: single letters
/// and digits, the punctuation it lists, and the named keys the
/// default shortcuts use. Anything else (for example `?`, which is
/// shift+slash on most layouts) is rejected rather than guessed.
fn is_muda_key(key: &str) -> bool {
    if key.len() == 1 {
        let byte = key.as_bytes()[0];
        return byte.is_ascii_alphanumeric()
            || matches!(
                byte,
                b'+' | b'-' | b',' | b'.' | b'/' | b';' | b'\'' | b'[' | b']' | b'\\' | b'`' | b'='
            );
    }
    matches!(
        key.to_ascii_uppercase().as_str(),
        "TAB"
            | "ENTER"
            | "SPACE"
            | "ESCAPE"
            | "ESC"
            | "BACKSPACE"
            | "DELETE"
            | "HOME"
            | "END"
            | "PAGEUP"
            | "PAGEDOWN"
            | "LEFT"
            | "RIGHT"
            | "UP"
            | "DOWN"
            | "ARROWLEFT"
            | "ARROWRIGHT"
            | "ARROWUP"
            | "ARROWDOWN"
            | "COMMA"
            | "PERIOD"
            | "MINUS"
            | "SLASH"
            | "SEMICOLON"
            | "QUOTE"
            | "BRACKETLEFT"
            | "BRACKETRIGHT"
            | "BACKSLASH"
            | "BACKQUOTE"
            | "EQUAL"
    ) || (key.len() >= 2
        && key.as_bytes()[0].eq_ignore_ascii_case(&b'F')
        && key[1..].parse::<u8>().is_ok_and(|n| (1..=35).contains(&n)))
}

/// One application-menu entry, as data for the wiring batch. `id` is
/// the stable event id, `label_key` the locale key Electron passes to
/// its translator, and `shortcut_path` the keyboardShortcuts setting
/// path whose configured value becomes the accelerator, if any.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MenuItemSpec {
    pub submenu: &'static str,
    pub id: &'static str,
    pub label_key: &'static str,
    pub shortcut_path: Option<&'static str>,
}

/// The Electron application menu (`setMenu` in `src/main/index.js`),
/// flattened. Separators, the macOS app menu, role items
/// (cut/copy/paste/quit and friends), the conditional Trending/Most
/// Popular entries, and hidden duplicate accelerators (reload alt,
/// macOS history alt) are wiring details the builder adds around
/// these entries; every action Electron exposes is listed once.
pub fn menu_spec() -> &'static [MenuItemSpec] {
    use MenuItemSpec as Item;
    &[
        Item {
            submenu: "File",
            id: "new-window",
            label_key: "New Window",
            shortcut_path: Some("APP.GENERAL.NEW_WINDOW"),
        },
        Item {
            submenu: "File",
            id: "reopen-closed-window",
            label_key: "App Menu.Reopen Closed Window",
            shortcut_path: Some("APP.GENERAL.RESTORE_CLOSED_WINDOW"),
        },
        Item {
            submenu: "File",
            id: "preferences",
            label_key: "Preferences",
            shortcut_path: Some("APP.GENERAL.NAVIGATE_TO_SETTINGS"),
        },
        Item {
            submenu: "View",
            id: "toggle-devtools",
            label_key: "Toggle Developer Tools",
            shortcut_path: Some("APP.GENERAL.TOGGLE_DEVTOOLS"),
        },
        Item {
            submenu: "View",
            id: "inspect-element",
            label_key: "App Menu.Enter Inspect Element Mode",
            shortcut_path: None,
        },
        Item {
            submenu: "View",
            id: "gpu-internals",
            label_key: "App Menu.GPU Internals",
            shortcut_path: None,
        },
        Item {
            submenu: "View",
            id: "zoom-reset",
            label_key: "Actual size",
            shortcut_path: Some("APP.GENERAL.RESET_ZOOM"),
        },
        Item {
            submenu: "View",
            id: "zoom-in",
            label_key: "Zoom in",
            shortcut_path: Some("APP.GENERAL.ZOOM_IN"),
        },
        Item {
            submenu: "View",
            id: "zoom-out",
            label_key: "Zoom out",
            shortcut_path: Some("APP.GENERAL.ZOOM_OUT"),
        },
        Item {
            submenu: "View",
            id: "toggle-fullscreen",
            label_key: "Toggle fullscreen",
            shortcut_path: Some("APP.GENERAL.FULLSCREEN"),
        },
        Item {
            submenu: "View",
            id: "history-back",
            label_key: "Back",
            shortcut_path: Some("APP.GENERAL.HISTORY_BACKWARD"),
        },
        Item {
            submenu: "View",
            id: "history-forward",
            label_key: "Forward",
            shortcut_path: Some("APP.GENERAL.HISTORY_FORWARD"),
        },
        Item {
            submenu: "Navigate",
            id: "navigate-home",
            label_key: "Home Page.Home",
            shortcut_path: None,
        },
        Item {
            submenu: "Navigate",
            id: "navigate-subscriptions",
            label_key: "Subscriptions.Subscriptions",
            shortcut_path: None,
        },
        Item {
            submenu: "Navigate",
            id: "navigate-channels",
            label_key: "Channels.Channels",
            shortcut_path: None,
        },
        Item {
            submenu: "Navigate",
            id: "navigate-trending",
            label_key: "Trending.Trending",
            shortcut_path: None,
        },
        Item {
            submenu: "Navigate",
            id: "navigate-popular",
            label_key: "Most Popular",
            shortcut_path: None,
        },
        Item {
            submenu: "Navigate",
            id: "navigate-playlists",
            label_key: "Playlists",
            shortcut_path: None,
        },
        Item {
            submenu: "Navigate",
            id: "navigate-downloads",
            label_key: "Settings.Download Settings.Download Settings",
            shortcut_path: Some("APP.GENERAL.NAVIGATE_TO_DOWNLOADS"),
        },
        Item {
            submenu: "Navigate",
            id: "navigate-history",
            label_key: "History.History",
            shortcut_path: Some("APP.GENERAL.NAVIGATE_TO_HISTORY"),
        },
        Item {
            submenu: "Navigate",
            id: "profile-manager",
            label_key: "Profile.Profile Manager",
            shortcut_path: None,
        },
        Item {
            submenu: "Tabs",
            id: "new-tab",
            label_key: "New Tab",
            shortcut_path: Some("APP.GENERAL.NEW_TAB"),
        },
        Item {
            submenu: "Tabs",
            id: "new-incognito-tab",
            label_key: "New Incognito Tab",
            shortcut_path: Some("APP.GENERAL.NEW_INCOGNITO_TAB"),
        },
        Item {
            submenu: "Tabs",
            id: "close-tab",
            label_key: "Close Tab",
            shortcut_path: Some("APP.GENERAL.CLOSE_TAB"),
        },
        Item {
            submenu: "Tabs",
            id: "reload-tab",
            label_key: "Context Menu.Reload Tab",
            shortcut_path: Some("APP.GENERAL.RELOAD_TAB"),
        },
        Item {
            submenu: "Tabs",
            id: "reopen-closed-tab",
            label_key: "Context Menu.Reopen Closed Tab",
            shortcut_path: Some("APP.GENERAL.RESTORE_CLOSED_TAB"),
        },
        Item {
            submenu: "Tabs",
            id: "next-tab",
            label_key: "App Menu.Next Tab",
            shortcut_path: Some("APP.GENERAL.NEXT_TAB"),
        },
        Item {
            submenu: "Tabs",
            id: "previous-tab",
            label_key: "App Menu.Previous Tab",
            shortcut_path: Some("APP.GENERAL.PREV_TAB"),
        },
        Item {
            submenu: "Window",
            id: "minimize",
            label_key: "Minimize",
            shortcut_path: Some("APP.GENERAL.MINIMIZE_WINDOW"),
        },
        Item {
            submenu: "Window",
            id: "close-window",
            label_key: "Close Window Confirmation.Close Window",
            shortcut_path: Some("APP.GENERAL.CLOSE_WINDOW"),
        },
    ]
}

/// Whether a `menu_spec` entry shows for the stored backend
/// settings, mirroring `setMenu` in `src/main/index.js`:
/// Trending needs the local backend or fallback, Most Popular
/// needs an Invidious-API backend (`invidious`/`yattee`, per
/// `usesInvidiousApi` in `src/apiBackends.js`) or fallback,
/// and every other entry always shows. Unknown ids show too;
/// visibility is not an allowlist (`handle_menu_event` in
/// lib.rs already rejects foreign ids). The shell menu builder
/// does not call this yet, so both entries always show today.
pub fn menu_item_visible(id: &str, backend_preference: &str, backend_fallback: bool) -> bool {
    match id {
        "navigate-trending" => backend_fallback || backend_preference == "local",
        "navigate-popular" => {
            backend_fallback || matches!(backend_preference, "invidious" | "yattee")
        }
        _ => true,
    }
}

/// The tab index a Next/Previous Tab menu action activates, wrapping
/// at both ends like the Electron menu handlers. `None` when there is
/// nothing to switch to (fewer than two tabs, or a stale active index).
pub fn cycled_tab_index(active: usize, tab_count: usize, forward: bool) -> Option<usize> {
    if tab_count < 2 || active >= tab_count {
        return None;
    }
    Some(if forward {
        (active + 1) % tab_count
    } else {
        (active + tab_count - 1) % tab_count
    })
}

/// Which Electron custom scheme a URL belongs to, for the protocol
/// wiring decision. Anything else is not the shell's to serve.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CustomScheme {
    /// `app://bundle/…` renderer files; Tauri asset serving covers it.
    AppBundle,
    /// `downloadmedia://…` streaming downloads.
    DownloadMedia,
    /// `imagecache://…` cached images.
    ImageCache,
}

pub fn custom_scheme(url: &str) -> Option<CustomScheme> {
    let (scheme, _) = url.split_once("://")?;
    match scheme.to_ascii_lowercase().as_str() {
        "app" => Some(CustomScheme::AppBundle),
        "downloadmedia" => Some(CustomScheme::DownloadMedia),
        "imagecache" => Some(CustomScheme::ImageCache),
        _ => None,
    }
}

/// Where the `main` window comes from, which decides whether a
/// startup proxy can reach it at all.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MainWindowOrigin {
    /// Declared in `tauri.conf.json`: Tauri creates it before
    /// `setup`, with at most a static `proxyUrl` from the config
    /// file, never the user's stored setting.
    Config,
    /// Built by `lib.rs` in `setup` with `WebviewWindowBuilder`,
    /// so `proxy_url` can be set from the stored setting.
    Builder,
}

/// What applying the stored proxy setting to `main` at startup
/// should do. `Blocked` is an error to surface, never a silent
/// direct connection: a user who turned a proxy on must not
/// leak traffic around it because the shell could not apply it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MainProxyPlan {
    /// Proxy off: Electron's `disable-proxy` system mode. The
    /// config-created `main` is fine as it is.
    System,
    /// Build `main` in `setup` and pass this normalized URL to
    /// `WebviewWindowBuilder::proxy_url`.
    ApplyAtCreation(String),
    /// The setting cannot be honored for `main`; the reason
    /// names what lib.rs/Cargo.toml must change, or what is
    /// invalid in the setting itself.
    Blocked(String),
}

/// Validates one proxy URL the way Tauri's `proxy_url` accepts
/// it (Context7 `/tauri-apps/tauri`, 2026-12-23): `http://` or
/// `socks5://` only, for all network requests of that webview.
/// Electron also allows `https`/`socks4`; those are refused
/// here, matching `ProxySettings::proxy_url` in tray.rs, which
/// builds this URL from the settings. A host and an explicit
/// port are required (Electron's `buildProxyUrl` always emits
/// both), credentials may ride in the userinfo, and a path,
/// query, or fragment is refused instead of ignored. Returns
/// the URL with scheme and host lowercased and any trailing
/// slash dropped; userinfo case is preserved.
pub fn validate_proxy_url(url: &str) -> Result<String, String> {
    let url = url.trim();
    let (scheme, rest) = url
        .split_once("://")
        .ok_or_else(|| format!("proxy URL needs a scheme: {url:?}"))?;
    let scheme = scheme.to_ascii_lowercase();
    if scheme != "http" && scheme != "socks5" {
        return Err(format!(
            "proxy scheme {scheme:?} is not supported by the shell webview \
             (only http and socks5); the proxy was not applied"
        ));
    }
    let authority = rest.strip_suffix('/').unwrap_or(rest);
    if authority.is_empty()
        || authority
            .chars()
            .any(|c| c.is_whitespace() || matches!(c, '/' | '?' | '#'))
    {
        return Err(format!("invalid proxy URL {url:?}"));
    }
    let (userinfo, host_port) = match authority.rsplit_once('@') {
        Some((userinfo, host_port)) if !userinfo.is_empty() => (Some(userinfo), host_port),
        Some(_) => return Err(format!("invalid proxy URL {url:?}")),
        None => (None, authority),
    };
    let (host, port) = if let Some(rest) = host_port.strip_prefix('[') {
        let (host, port) = rest
            .split_once("]:")
            .ok_or_else(|| format!("proxy URL needs a host and port: {url:?}"))?;
        (format!("[{host}]"), port)
    } else {
        let (host, port) = host_port
            .rsplit_once(':')
            .ok_or_else(|| format!("proxy URL needs a host and port: {url:?}"))?;
        (host.to_string(), port)
    };
    let host_ok = !host.is_empty()
        && host
            .trim_matches(|c| c == '[' || c == ']')
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | ':'));
    let port_ok = !port.is_empty()
        && port.bytes().all(|b| b.is_ascii_digit())
        && port.parse::<u16>().is_ok_and(|port| port > 0);
    if !host_ok || !port_ok {
        return Err(format!("invalid proxy host or port in {url:?}"));
    }
    let credentials = userinfo.map_or(String::new(), |userinfo| format!("{userinfo}@"));
    Ok(format!(
        "{scheme}://{credentials}{}:{port}",
        host.to_ascii_lowercase()
    ))
}

/// Normalizes a proxy bypass list (Chromium `proxyBypassRules`
/// shape): trims, lowercases, drops a trailing dot and
/// duplicates, and refuses entries that are not a host,
/// `*.host`, `host:port`, or `<local>`. Electron never sets
/// bypass rules (`session.setProxy({ proxyRules })` only, no
/// `proxyBypassRules` in src/main) and Tauri's `proxy_url`
/// takes no bypass list, so today this only proves a list is
/// well-formed before `main_window_proxy_plan` refuses to
/// pretend it can honor one.
pub fn normalize_proxy_bypass(entries: &[&str]) -> Result<Vec<String>, String> {
    let mut bypass: Vec<String> = Vec::new();
    for entry in entries {
        let entry = entry.trim().to_ascii_lowercase();
        let entry = entry.strip_suffix('.').unwrap_or(&entry).to_string();
        if entry == "<local>" {
            if !bypass.contains(&entry) {
                bypass.push(entry);
            }
            continue;
        }
        let host = entry.strip_prefix("*.").unwrap_or(&entry);
        let (host, port_ok) = match host.rsplit_once(':') {
            Some((host, port)) => (
                host,
                !port.is_empty()
                    && port.bytes().all(|b| b.is_ascii_digit())
                    && port.parse::<u16>().is_ok_and(|port| port > 0),
            ),
            None => (host, true),
        };
        let host_ok = !host.is_empty()
            && host.split('.').all(|label| {
                !label.is_empty() && label.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
            });
        if !host_ok || !port_ok {
            return Err(format!("invalid proxy bypass entry {entry:?}"));
        }
        if !bypass.contains(&entry) {
            bypass.push(entry);
        }
    }
    Ok(bypass)
}

/// The startup decision for the stored proxy setting and the
/// `main` window. `proxy_url` is what tray.rs builds from the
/// settings (`configure_proxy`/`session_proxy_url`), `None`
/// when `useProxy` is off. Tauri applies a proxy per webview
/// at creation time only (builder or static config); there is
/// no session-wide retarget like Electron's
/// `session.setProxy` + `closeAllConnections`, and no bypass
/// list. So a config-created `main`, a non-empty bypass list,
/// or macOS without the `macos-proxy` feature each block
/// applying the setting to `main`, honestly, instead of the
/// window quietly going direct. Later windows (tab hosts) can
/// still take the same URL at their own creation.
pub fn main_window_proxy_plan(
    proxy_url: Option<&str>,
    bypass: &[&str],
    main_origin: MainWindowOrigin,
    macos_without_proxy_feature: bool,
) -> MainProxyPlan {
    let Some(proxy_url) = proxy_url.map(str::trim).filter(|url| !url.is_empty()) else {
        return MainProxyPlan::System;
    };
    let proxy_url = match validate_proxy_url(proxy_url) {
        Ok(url) => url,
        Err(reason) => return MainProxyPlan::Blocked(reason),
    };
    match normalize_proxy_bypass(bypass) {
        Ok(entries) if entries.is_empty() => {}
        Ok(entries) => {
            return MainProxyPlan::Blocked(format!(
                "proxy bypass list {entries:?} cannot be honored: Tauri's \
                 proxy_url takes one URL and no bypass rules, and Electron \
                 sets none either"
            ));
        }
        Err(reason) => return MainProxyPlan::Blocked(reason),
    }
    if macos_without_proxy_feature {
        return MainProxyPlan::Blocked(
            "proxy on macOS needs Tauri's macos-proxy feature (macOS 14+), \
             which rust/shell/Cargo.toml does not enable"
                .to_string(),
        );
    }
    if main_origin == MainWindowOrigin::Config {
        return MainProxyPlan::Blocked(
            "main window is created from tauri.conf.json before setup, so the \
             stored proxy setting cannot reach it; lib.rs must build main \
             itself with WebviewWindowBuilder::proxy_url"
                .to_string(),
        );
    }
    MainProxyPlan::ApplyAtCreation(proxy_url)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| value.to_string()).collect()
    }

    #[test]
    fn audit_covers_every_briefed_area() {
        for area in [
            "Tabs and windows",
            "Application menu",
            "Global shortcuts",
            "Power save blocker",
            "Custom protocol handlers",
            "Deep links (opentubex://)",
        ] {
            assert!(
                PARITY_AUDIT.iter().any(|item| item.area == area),
                "missing audit area {area}"
            );
        }
        // The honest headline: notifications are wired, the tray is
        // partial, and global shortcuts are absent in Electron too.
        let status = |area: &str| {
            PARITY_AUDIT
                .iter()
                .find(|item| item.area == area)
                .unwrap_or_else(|| panic!("{area} audited"))
                .status
        };
        assert_eq!(status("System notifications"), ParityStatus::Wired);
        assert_eq!(
            status("Tray, dock, and taskbar media controls"),
            ParityStatus::Partial
        );
        let global = PARITY_AUDIT
            .iter()
            .find(|item| item.area == "Global shortcuts")
            .expect("global shortcuts audited");
        assert_eq!(global.status, ParityStatus::NotApplicable);
    }

    #[test]
    fn next_gaps_rank_real_areas_and_closed_work_is_gone() {
        let rank = |priority: &str| match priority {
            "P0" => 0,
            "P1" => 1,
            "P2" => 2,
            "P3" => 3,
            other => panic!("unknown priority {other}"),
        };
        for (priority, area, evidence) in NEXT_GAPS {
            assert!(
                PARITY_AUDIT.iter().any(|item| item.area == *area),
                "NEXT_GAPS area {area} not audited"
            );
            assert!(!evidence.is_empty(), "{area} needs file evidence");
            let _ = rank(priority);
        }
        // Ranked P0 first, never out of order, every level used.
        assert_eq!(NEXT_GAPS[0].0, "P0");
        assert!(
            NEXT_GAPS
                .windows(2)
                .all(|pair| rank(pair[0].0) <= rank(pair[1].0)),
            "NEXT_GAPS must stay in priority order"
        );
        for priority in ["P0", "P1", "P2", "P3"] {
            assert!(
                NEXT_GAPS.iter().any(|gap| gap.0 == priority),
                "no {priority} gap listed"
            );
        }
        // The remaining P0 entry: the missing plain-web
        // UMP host. Attestation wiring landed, so its
        // code entry is gone; live mint proof remains a
        // gate in RUST-MIGRATION.md.
        // The mint dispatch, tray_cancel_closing invoke,
        // bgutilsUrls source, external home/search, and
        // Twitch shell callbacks landed, so none is a P0
        // entry any more; if attestation wiring or a
        // plain-web UMP host lands, this list must shrink
        // with it. The five live-proof P0 gates stay open
        // as the P1 entries named in the NEXT_GAPS doc.
        let p0: Vec<&str> = NEXT_GAPS
            .iter()
            .filter(|gap| gap.0 == "P0")
            .map(|gap| gap.1)
            .collect();
        assert_eq!(p0, ["Innertube and SABR data path"]);
        let needle = "sabrUmpRequest";
        let gap = NEXT_GAPS
            .iter()
            .find(|gap| gap.0 == "P0" && gap.2.contains(needle))
            .unwrap_or_else(|| panic!("{needle} P0 listed"));
        assert!(
            gap.2.contains("no"),
            "{needle} P0 evidence must name what is missing"
        );
        // External, Innertube, and mobile are partial, never
        // wired, until the P0 inputs and device proof land.
        for area in [
            "External routes (Twitch and friends)",
            "Innertube and SABR data path",
            "Mobile (Android/iOS)",
        ] {
            let item = PARITY_AUDIT
                .iter()
                .find(|item| item.area == area)
                .unwrap_or_else(|| panic!("{area} audited"));
            assert_eq!(item.status, ParityStatus::Partial, "{area}");
        }
        // Registration landed at 2a1bb36 and the main-window
        // proxy at ab8ee9d; the audit must not still claim
        // either is missing. Same for the tray background-
        // refresh invoke and the UMP host at 76f5cad.
        for item in PARITY_AUDIT {
            assert!(
                !item.shell_rust.contains("not yet registered")
                    && !item.shell_rust.contains("not yet in lib.rs")
                    && !item.shell_rust.contains("never reaches it")
                    && !item.shell_rust.contains("tray_set_background_refresh and")
                    && !item.shell_rust.contains("no mint is ever")
                    && !item.shell_rust.contains("cancel-closing never fires"),
                "{} still claims closed work is missing",
                item.area
            );
        }
        // Refreshed at fc9a484, 9b29650, 56d21cc, and
        // e6e67a4: bgutilsUrls is injected, so no gap may
        // still claim it reaches no renderer; gen/android
        // is tracked, not generated in-job; the RSS
        // renderer invoke, the SABR live window, the
        // Twitch account identity and shell callbacks,
        // and external home/search have landed; and the
        // Chromium SABR decode proof (currentTime 2.398 s,
        // playbackProven true, status 2) must be named
        // without closing a P0.
        for (_, _, evidence) in NEXT_GAPS {
            assert!(
                !evidence.contains("bgutilsUrls reaches no renderer")
                    && !evidence.contains("gen/ generated in-job")
                    && !evidence.contains("does not claim the renderer invoke")
                    && !evidence.contains("or the browser gate")
                    && !evidence.contains("rejects live manifests")
                    && !evidence.contains("supplies no twitch_account")
                    && !evidence.contains("callbacks are explicit Nones")
                    && !evidence.contains("errors on RELOAD_PLAYER_RESPONSE"),
                "NEXT_GAPS still claims landed work is missing"
            );
        }
        // The external P1 at e6e67a4 names the landed
        // home/search route and keeps the live-proof
        // limit; the audit item must not still send the
        // reader to wire the Twitch callbacks.
        let external_gap = NEXT_GAPS
            .iter()
            .find(|gap| gap.0 == "P1" && gap.1 == "External routes (Twitch and friends)")
            .expect("external gap listed");
        assert!(
            external_gap.2.contains("ExternalHomeScreen")
                && external_gap.2.contains("no platform has a recorded"),
            "external gap must name home/search and its proof limit"
        );
        // Load-more covers non-Twitch home/search
        // (f16d4bc) and Twitch live/search (9ac8078),
        // neither proven live, so the gap must say so
        // and keep P0 gate 5 open.
        assert!(
            external_gap.2.contains("non-Twitch home/search (f16d4bc)")
                && external_gap.2.contains("Twitch live/search")
                && external_gap.2.contains("gate 5 stays open"),
            "external gap must state Twitch load-more wiring without live proof"
        );
        for item in PARITY_AUDIT {
            assert!(
                !item.shell_rust.contains("callbacks stay explicit")
                    && !item.next_step.contains("Wire the remaining Twitch"),
                "{} still claims landed Twitch wiring is missing",
                item.area
            );
        }
        let sabr_p1 = NEXT_GAPS
            .iter()
            .find(|gap| gap.0 == "P1" && gap.2.contains("playbackProven"))
            .expect("SABR decode proof listed");
        assert!(
            sabr_p1.2.contains("2.398") && sabr_p1.2.contains("STREAM_PROTECTION_STATUS stayed 2"),
            "decode proof must keep its attestation limit"
        );
        // Refreshed at 1d00f9f: RSS conditional refresh is
        // wired in the renderer (Partial, not CoreOnly) and
        // Twitch chat/rewards/account are modeled panels
        // awaiting account data, not unmodeled.
        let rss = PARITY_AUDIT
            .iter()
            .find(|item| item.area == "RSS conditional refresh")
            .expect("rss audited");
        assert_eq!(rss.status, ParityStatus::Partial);
        for item in PARITY_AUDIT {
            assert!(
                !item.shell_rust.contains("has no caller outside rss.rs")
                    && !item.shell_rust.contains("unmodeled"),
                "{} still claims refreshed work is missing",
                item.area
            );
        }
        for (_, _, evidence) in NEXT_GAPS {
            assert!(
                !evidence.contains("unmodeled")
                    && !evidence.contains("has no caller in opentubex-web"),
                "NEXT_GAPS still claims refreshed work is missing"
            );
        }
        let session = PARITY_AUDIT
            .iter()
            .find(|item| item.area == "Session, permissions, proxy, and request hooks")
            .expect("session audited");
        assert_eq!(session.status, ParityStatus::Partial);
        // Hardened at 3cfb678: every gap names file evidence,
        // no evidence repeats, and no P1 live-proof entry may
        // drop its unproven limit (that would overclaim a P0
        // gate as closed while it stays open).
        let mut evidences: Vec<&str> = NEXT_GAPS.iter().map(|gap| gap.2).collect();
        evidences.sort_unstable();
        evidences.dedup();
        assert_eq!(
            evidences.len(),
            NEXT_GAPS.len(),
            "duplicate NEXT_GAPS evidence"
        );
        for (priority, area, evidence) in NEXT_GAPS {
            assert!(
                evidence.contains(".rs")
                    || evidence.contains(".mjs")
                    || evidence.contains(".json")
                    || evidence.contains("rust/"),
                "{priority} {area} evidence names no file"
            );
            for overclaim in [
                "P0 is closed",
                "P0 gates are closed",
                "gate 5 is closed",
                "mint is proven",
                "playback is proven live",
                "is proven on a desktop",
                "is proven on a device",
            ] {
                assert!(
                    !evidence.contains(overclaim),
                    "{priority} {area} overclaims: {overclaim}"
                );
            }
            if *priority == "P1" {
                assert!(
                    evidence.contains("unproven")
                        || evidence.contains("not proven")
                        || evidence.contains("not live proof")
                        || evidence.contains("no live")
                        || evidence.contains("no real-Mac proof")
                        || evidence.contains("no emulator")
                        || evidence.contains("neither path is proven live"),
                    "P1 {area} dropped its unproven limit"
                );
            }
        }
        // Downloads temporary folder landed in code at
        // 3cfb678: item and gap must name it, keep the
        // no-desktop-proof limit, and never claim it absent.
        // Same for the cast remote commands, which exist.
        let downloads = PARITY_AUDIT
            .iter()
            .find(|item| item.area == "Downloads and yt-dlp")
            .expect("downloads audited");
        assert_eq!(downloads.status, ParityStatus::Partial);
        assert!(
            downloads.shell_rust.contains("temporary folder")
                && downloads.shell_rust.contains("not proven on a"),
            "downloads item must name the temporary folder and its limit"
        );
        let downloads_gap = NEXT_GAPS
            .iter()
            .find(|gap| gap.1 == "Downloads and yt-dlp")
            .expect("downloads gap listed");
        assert!(
            downloads_gap.2.contains("temporary folder")
                && downloads_gap.2.contains("no desktop run proves"),
            "downloads gap must name the temporary folder without desktop proof"
        );
        for item in PARITY_AUDIT {
            assert!(
                !item.shell_rust.contains("no temporary folder")
                    && !item.next_step.contains("Add remote start/control/stop"),
                "{} still claims landed work is missing",
                item.area
            );
        }
        // Wired is reserved for proven parity; these stay
        // Partial until a desktop/physical/live run exists.
        for area in [
            "Cast and external playback",
            "Datastore and settings data",
            "Deep links (opentubex://)",
            "Power save blocker",
        ] {
            let item = PARITY_AUDIT
                .iter()
                .find(|item| item.area == area)
                .unwrap_or_else(|| panic!("{area} audited"));
            assert_eq!(item.status, ParityStatus::Partial, "{area}");
        }
    }

    #[test]
    fn menu_visibility_mirrors_backend_conditions() {
        // Trending: local backend or fallback (setMenu).
        assert!(menu_item_visible("navigate-trending", "local", false));
        assert!(!menu_item_visible("navigate-trending", "invidious", false));
        assert!(menu_item_visible("navigate-trending", "invidious", true));
        // Most Popular: Invidious-API backend or fallback.
        assert!(menu_item_visible("navigate-popular", "invidious", false));
        assert!(menu_item_visible("navigate-popular", "yattee", false));
        assert!(!menu_item_visible("navigate-popular", "local", false));
        assert!(menu_item_visible("navigate-popular", "local", true));
        // Everything else in the spec always shows, any backend.
        for item in menu_spec() {
            if !matches!(item.id, "navigate-trending" | "navigate-popular") {
                assert!(
                    menu_item_visible(item.id, "local", false),
                    "{} must always show",
                    item.id
                );
            }
        }
    }

    #[test]
    fn launch_args_mirror_second_instance() {
        assert_eq!(
            classify_launch_args(&[], false),
            LaunchAction::FocusExisting
        );
        assert_eq!(
            classify_launch_args(&args(&["--new-window"]), false),
            LaunchAction::NewWindow
        );
        let link = "opentubex://https://www.youtube.com/watch?v=abc";
        assert_eq!(
            classify_launch_args(&args(&[link]), false),
            LaunchAction::OpenInExisting("https://www.youtube.com/watch?v=abc".into())
        );
        assert_eq!(
            classify_launch_args(&args(&[link]), true),
            LaunchAction::OpenInNewWindow("https://www.youtube.com/watch?v=abc".into())
        );
        assert_eq!(
            classify_launch_args(&args(&["--new-window", link]), false),
            LaunchAction::OpenInNewWindow("https://www.youtube.com/watch?v=abc".into())
        );
        // Internal routes and unknown schemes never open, as in Electron.
        assert_eq!(
            classify_launch_args(&args(&["opentubex://watch?v=abc"]), true),
            LaunchAction::FocusExisting
        );
        assert_eq!(
            classify_launch_args(&args(&["file:///etc/passwd"]), false),
            LaunchAction::FocusExisting
        );
        // The last web link wins.
        assert_eq!(
            classify_launch_args(
                &args(&["https://first.example", "freetube://https://second.example"]),
                false
            ),
            LaunchAction::OpenInExisting("https://second.example".into())
        );
    }

    #[test]
    fn accelerators_convert_to_muda_spelling() {
        assert_eq!(tauri_accelerator("ctrl+T").as_deref(), Some("CmdOrCtrl+T"));
        assert_eq!(
            tauri_accelerator("ctrl+shift+T").as_deref(),
            Some("CmdOrCtrl+Shift+T")
        );
        assert_eq!(
            tauri_accelerator("control+tab").as_deref(),
            Some("Ctrl+tab")
        );
        assert_eq!(
            tauri_accelerator("control+shift+tab").as_deref(),
            Some("Ctrl+Shift+tab")
        );
        assert_eq!(
            tauri_accelerator("alt+arrowleft").as_deref(),
            Some("Alt+Left")
        );
        assert_eq!(tauri_accelerator("cmd+[").as_deref(), Some("Cmd+["));
        assert_eq!(tauri_accelerator("ctrl+,").as_deref(), Some("CmdOrCtrl+,"));
        assert_eq!(
            tauri_accelerator("ctrl+plus").as_deref(),
            Some("CmdOrCtrl++")
        );
        assert_eq!(tauri_accelerator("ctrl+-").as_deref(), Some("CmdOrCtrl+-"));
        assert_eq!(tauri_accelerator("f11").as_deref(), Some("f11"));
        assert_eq!(tauri_accelerator("ctrl+0").as_deref(), Some("CmdOrCtrl+0"));
        // Empty, range, and unnameable keys get no accelerator.
        assert_eq!(tauri_accelerator(""), None);
        assert_eq!(tauri_accelerator("ctrl+1-9"), None);
        assert_eq!(tauri_accelerator("shift+?"), None);
    }

    #[test]
    fn menu_spec_matches_electron_template() {
        let spec = menu_spec();
        assert_eq!(spec.len(), 30);
        let mut ids: Vec<&str> = spec.iter().map(|item| item.id).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), spec.len(), "menu ids must be unique");
        for submenu in ["File", "View", "Navigate", "Tabs", "Window"] {
            assert!(spec.iter().any(|item| item.submenu == submenu));
        }
        // Every shortcut path resolves in the default shortcut tree,
        // and every default converts or is a known unnameable key.
        let defaults = opentubex_core::keyboard_shortcuts::default_keyboard_shortcuts();
        for item in spec {
            if let Some(path) = item.shortcut_path {
                let parts: Vec<&str> = path.split('.').collect();
                let value = defaults
                    .get(&parts)
                    .unwrap_or_else(|| panic!("{} shortcut path {path} not in defaults", item.id));
                assert!(
                    tauri_accelerator(value).is_some(),
                    "{} default {value} should convert",
                    item.id
                );
            }
        }
    }

    #[test]
    fn tab_cycling_wraps_like_the_menu() {
        assert_eq!(cycled_tab_index(0, 3, true), Some(1));
        assert_eq!(cycled_tab_index(2, 3, true), Some(0));
        assert_eq!(cycled_tab_index(0, 3, false), Some(2));
        assert_eq!(cycled_tab_index(1, 3, false), Some(0));
        assert_eq!(cycled_tab_index(0, 1, true), None);
        assert_eq!(cycled_tab_index(0, 0, true), None);
        assert_eq!(cycled_tab_index(3, 3, true), None);
    }

    #[test]
    fn custom_schemes_are_allowlisted() {
        assert_eq!(
            custom_scheme("app://bundle/index.html"),
            Some(CustomScheme::AppBundle)
        );
        assert_eq!(
            custom_scheme("downloadmedia://file/1"),
            Some(CustomScheme::DownloadMedia)
        );
        assert_eq!(
            custom_scheme("imagecache://https%3A%2F%2Fexample.com%2Fa.jpg"),
            Some(CustomScheme::ImageCache)
        );
        assert_eq!(custom_scheme("https://example.com"), None);
        assert_eq!(custom_scheme("opentubex://https://example.com"), None);
        assert_eq!(custom_scheme("app:bundle"), None);
    }

    #[test]
    fn proxy_url_validation_matches_tauri() {
        assert_eq!(
            validate_proxy_url("socks5://127.0.0.1:9050").as_deref(),
            Ok("socks5://127.0.0.1:9050")
        );
        // Scheme/host lowercased, trailing slash dropped,
        // credentials keep their case.
        assert_eq!(
            validate_proxy_url(" HTTP://User:Pass@Proxy.Example.COM:8080/ ").as_deref(),
            Ok("http://User:Pass@proxy.example.com:8080")
        );
        assert_eq!(
            validate_proxy_url("socks5://[::1]:9050").as_deref(),
            Ok("socks5://[::1]:9050")
        );
        // Electron allows these; Tauri's proxy_url does not.
        for url in [
            "https://127.0.0.1:8080",
            "socks4://127.0.0.1:1080",
            "127.0.0.1:9050",
            "socks5://127.0.0.1",
            "socks5://127.0.0.1:0",
            "socks5://127.0.0.1:99999",
            "socks5://:9050",
            "socks5://127.0.0.1:9050/path",
            "socks5://127.0.0.1:9050?x=1",
            "socks5://user@:9050",
        ] {
            assert!(validate_proxy_url(url).is_err(), "{url} must be refused");
        }
    }

    #[test]
    fn proxy_bypass_normalizes_and_refuses_garbage() {
        assert_eq!(
            normalize_proxy_bypass(&[" LocalHost ", "*.Example.com.", "localhost", "<local>"]),
            Ok(vec![
                "localhost".to_string(),
                "*.example.com".to_string(),
                "<local>".to_string()
            ])
        );
        assert_eq!(normalize_proxy_bypass(&[]), Ok(vec![]));
        for entry in [
            "",
            "*",
            "*.",
            "https://example.com",
            "exa mple.com",
            "host:0",
        ] {
            assert!(
                normalize_proxy_bypass(&[entry]).is_err(),
                "{entry:?} must be refused"
            );
        }
    }

    #[test]
    fn main_proxy_plan_is_honest_about_tauri_limits() {
        use MainProxyPlan::{ApplyAtCreation, Blocked, System};
        // Off is system mode, whatever the window origin, and a
        // bypass list means nothing without a proxy.
        assert_eq!(
            main_window_proxy_plan(None, &["garbage entry"], MainWindowOrigin::Config, true),
            System
        );
        assert_eq!(
            main_window_proxy_plan(Some("  "), &[], MainWindowOrigin::Builder, false),
            System
        );
        // The one applicable shape: builder-created main.
        assert_eq!(
            main_window_proxy_plan(
                Some("socks5://127.0.0.1:9050"),
                &[],
                MainWindowOrigin::Builder,
                false
            ),
            ApplyAtCreation("socks5://127.0.0.1:9050".to_string())
        );
        // Config-created main can never receive the setting.
        let plan = main_window_proxy_plan(
            Some("socks5://127.0.0.1:9050"),
            &[],
            MainWindowOrigin::Config,
            false,
        );
        assert!(
            matches!(&plan, Blocked(reason) if reason.contains("tauri.conf.json")),
            "{plan:?}"
        );
        // No bypass support, no macOS feature, invalid URL:
        // blocked with the reason, never silently direct.
        for (url, bypass, macos, needle) in [
            (
                "socks5://127.0.0.1:9050",
                &["localhost"][..],
                false,
                "bypass",
            ),
            ("socks5://127.0.0.1:9050", &[][..], true, "macos-proxy"),
            (
                "https://127.0.0.1:8080",
                &[][..],
                false,
                "only http and socks5",
            ),
        ] {
            let plan = main_window_proxy_plan(Some(url), bypass, MainWindowOrigin::Builder, macos);
            assert!(
                matches!(&plan, Blocked(reason) if reason.contains(needle)),
                "{url}: {plan:?}"
            );
        }
    }
}
