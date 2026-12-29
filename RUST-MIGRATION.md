# Rust migration plan

This fork is being converted to Rust in phases. This document records the
target, the order of work, and what "full Rust" means here, so each phase can
be reviewed on its own. Phase 1 (this branch) is only the foundation plus the
first ported module; the application still runs the existing JavaScript/Vue
code unchanged.

## Status snapshot (2026-12-30, HEAD `77ac04f8`; history below from 2026-12-25)

This is a phase report, not "full Rust done". As of HEAD `6cdd9359`
(2026-12-25): logic and wiring keep moving, but no P0 below is closed.
YouTube stays in front, the external platforms sit behind the one
"Platform lain" menu, and watching needs no account. yt.nazuaf.com
has not been switched to the Rust build.
SABR decode is proven only as a short headless-Chromium run
(`currentTime` 2.398 s, `playbackProven: true`,
`STREAM_PROTECTION_STATUS` 2); that is not 60 seconds or more, not a
phone, and not the packaged app, and every P0 still waits on its own
live evidence (a mint inside the packaged app, a real phone, real
devices, a fully attested long session). Since `56d21cc`, code gaps
closed include SABR live wiring, `LOGIN_REQUIRED` classification with
retry backoff, Twitch account shell wiring, the "Platform lain" menu
(see below), generic external home/search for the non-Twitch
platforms, mobile `po_token_status` fallback, a CI queue fix,
attestation wiring (shell `attestation_produce` plus renderer merge
into `sabr_mint_request`), and the SoundCloud/PeerTube/Rumble
trending endpoint fixes (`96dd1a3`, formatted at `4c6f27c`);
none of that is live evidence, and the attestation chain is not yet
proven live. External continuation load-more is wired in code for the
non-Twitch platforms' home/search (`f16d4bc`, plus a shell clippy
fix at `86dde2b`) and is not yet proven live; Twitch continuation
load-more is wired in code at `9ac8078` and not yet proven live. At
`de4e891` further code gaps closed in code only: an attestation
failure surface (fixed failure codes, bounded retry, failure cleared
on leaving the video), the watch renderer calling `po_token_status`
once and gating minting on it (the `play-without-po-token` fallback
where minting is unsupported), SABR live-head decode in the net UMP
path, Rumble browser-check detection from the page head with the
challenge window and later fetches sharing the webview user agent,
and honest gate wording (harness manual items split by surface, CI
artifact summaries naming each step outcome). None of that is live
evidence and no P0 status rises. At `908110d` the P0 proof
paths were hardened in code and harness only: mint validation,
a SABR 60-second harness, the phone gate, emulator CI, and an
external desktop recorder; `c8870cf` then fixed a shell test
compile error (`GenerateArgs` has no `Debug`). At `00a70cd`
the P0 verdicts and parsers were hardened further, in code and
harness only: mint input caps in the shell (video-id, generate
payload, and token size), a SABR played-time verdict and a shared
UMP session-metadata byte budget in net, gate and external
recorders whose reports keep `passed: false` on fetch-tier or
incomplete evidence, and CI Apple signing secrets scoped to the
macOS leg only. At `7ab1118` the Twitch account half of that
recording exists (`rust/bridge/twitch-account-recorder.mjs`): an offline
evidence recorder that reduces a desktop-session snapshot of
device-code sign-in, chat send, channel-points redeem, and follow
to a verdict, `passed` only with complete live evidence and
secret-shaped fields counted, never printed. It touches no
network, records no live run here, watching still needs no
account, and no live sign-in, send, redeem, or follow is claimed.
None of that is live evidence and no P0 status rises. At
`de5527f` the last batch landed in code only, with these gaps
still open: the shell downloads queue is real in code
(`start_download` queues past 4 active, drain follows
`queuePosition`, so `ytdlp_download_move` changes start order),
but it is in-memory only and not proven on a desktop; `twitch_account_validate` is wired in the shell and
called by the renderer, but no live validation run is
recorded; the custom theme editor edits and deletes `customThemes`, and
`apply_theme` reads `customThemes` and applies the
background and accent in code, with the remaining custom tokens
still following the built-in palette and no live proof; the
sync pairing payload codec exists in core
(`sync_pairing_payload.rs`), but HPKE key transfer stays with
the caller and is not wired; and the Google Cast mDNS TXT
parser in core (`cast_mdns_txt.rs`) is the single source the
shell discovery uses, but it has no picker UI wiring. At
`6d04506` (clippy fix at `e10b84c`) the next batch landed in
code and harness only: the Twitch account console now chains
into the recorder (`desktop-session.sh --twitch-account`
runs the recorder over the console snapshot skeleton, empty
placeholders keeping `passed: false`), the shell stores and
uses a Twitch refresh token (one refresh on a 401, then the
sign-in ends), follows have one source of truth (the account
when signed in in the shell, the local list otherwise, merged
once per account), downloads gained shell log, open, and
remove-file commands the renderer invokes, the pairing
comparison code derives from an inlined SHA-256 in core
(still no caller, HPKE still unwired), and the Cast TXT
parser is the single core source for shell discovery. No
live Twitch account, downloads, pairing, or cast run is
recorded, watching still needs no account, and no P0 status
rises. At `10dd9ed` and `c5d898f` the next batch landed in code and
harness only: the shell downloads queue persists every
unfinished job to `yt-dlp-download-queue.json` in the app
data folder and restores it (queued jobs queue again, a job
running at close returns paused with an "interrupted"
error), Twitch follows sync with the account and pending
follow/unfollow changes are resent (`pendingFollows`), the
pairing transfer exists in core (`sync_pairing_transfer.rs`)
with renderer caller functions for invite, receiver, seal,
and open, but the shell HPKE adapter and pairing handler do
not exist yet, so the app still reports pairing unavailable,
and custom theme tokens beyond background and accent (text,
surfaces, border, error, shadow) apply when present and
valid, with missing or broken fields keeping the built-in
palette value. At `4fa19d7` the cast picker invoked the shell
`remote_cast_discover` command for Google Cast and FCast
discovery; at `d4671ce` receivers are choosable and the
shell gained `remote_cast_start`/`status`/`control`/`stop`
commands the picker start/stop toggle invokes (a session
belongs to the window that started it, start/control fields
are bounded, and in-band `{error, errorCode}` replies are
failures, not pretend successes), DLNA keeps its own
commands, and no physical receiver run is recorded yet;
the shell discovery boundary caps and cleans LAN answers (at most 64 receivers,
deduplicated, bounded control-free fields, usable unicast
address and port), runs one browse per protocol under a
caller deadline, and returns fixed error categories without
OS detail. The bridge PO-token mint now retries a fresh
BotGuard run, up to 3 attempts in total, when a token is
long (over 120 characters, the untrusted-attestation shape),
discarding that minter and keeping the long token if a retry
fails; the net SABR UMP metadata budget now also charges
MEDIA parts that contribute nothing to the selected segment
and MEDIA_END markers; the gate harness exposes
`window.__bridgeGate` only as a getter returning a fresh
copy, with `passed` still non-writable `false`; and the
build workflow decodes the Android nightly keystore under a
restrictive umask with cleanup on failure, unsets the encoded
key before signing, and fails before publishing unless the
release assets hold 10 APKs and 1 unsigned iOS IPA. All of
that is code, harness, and CI configuration only. No live
downloads, Twitch account, pairing, theme, cast, mint, or
SABR run is recorded, watching still needs no account, and
no P0 status rises. The build workflow's
artifact uploads now set `if-no-files-found: error`, so a
missing artifact fails that upload step instead of passing
silently; that is CI configuration, not a green run. At
`d4671ce` the bridge mint requests refuse redirects and
cookies (`redirect: 'error'`, `credentials: 'omit'`) and
validate the attestation token and client-version headers
before any request, the bridge SABR UMP parser mirrors the
net budget (MEDIA frames contributing no segment bytes,
including bytes after MEDIA_END, charge the metadata budget
and never join the finished segment), the gate harness
fails its clean-load item where `responseStatus` is
unsupported and computes its verdict after that downgrade,
the desktop/external/Twitch recorders also redact
`client_id` values, pairing types redact secrets in
`Debug` output with the source's error-check order, and CI
now triggers on `tvos/**`/`tvos.yml` changes and requires
an available iOS simulator runtime at or above 17.4 before
building. All of that is code, harness, and CI
configuration only; no live cast, mint, SABR, phone,
device, or Twitch account run is recorded, and no P0
status rises. At `f824542` the pairing shell seam landed
in code, cast destroy stops the session, bridge mint streams
are capped, the gate harness gained a reset, the desktop/
external/Twitch recorders redact Basic credentials and
`client_id`-shaped fields, and CI signing secrets are withheld
on pull-request runs; at `8dd408b` cast controls gained a UI
with FCast playback state and sanitized cast replies, a
`desktop-session.sh --cast` checklist session exists
(manual-pending, no receiver run recorded), and CI checkouts
no longer persist credentials. At `3e7efa6` cast sessions
hold power-save while playing or buffering (DLNA and Google
Cast/FCast, resynced after start/stop/control, unproven with a
real receiver), paused or interrupted downloads resume in code
(a waiting job rebuilds its launch with yt-dlp `--continue` so a
partial file resumes where that is safe, and a resume validation
refuses stays paused instead of pretending), and the
external/Twitch bridge recorders and harnesses were
hardened: response bodies are read under caps (8 MiB, the
SoundCloud home page 2 MiB) and refused past them instead of
truncated into a parse, the Rumble harness cookie jar mirrors
the Rust caps and Domain/Path/expiry scoping, kept free text
and error/sample lists are bounded, and the Twitch account
recorder counts `client_id` fields among the secrets it
drops. All of that is code, harness, and CI configuration
only; no live cast, mint, SABR, phone, device, external
desktop, or Twitch account run is recorded, watching still
needs no account, YouTube stays in front with the external
platforms behind the one "Platform lain" menu, and no P0
status rises. At `77b82fd` the P0 proof paths were
hardened in code and harness only: shell mint challenge
validation mirrors the bridge caps (program and
`globalName` bounds, a parseable interpreter URL, the
`clientVersion` header shape), so a challenge the bridge
would refuse deterministically fails before the mint
window opens; net SABR proto singular fields take the
last occurrence (protobuf last-one-wins) and SABR_ERROR
payloads charge the UMP metadata budget before scanning;
the external harness verdict requires the answer to name
the requested target, and gate-measure flags a same-build
comparison (origin plus pathname, redirects included)
instead of a clean verdict; cast and playback power-save
holds are keyed apart so neither release drops the other;
a stored custom-theme `isDark` wins over background
luminance; and CI fails before publishing unless the
release assets also hold 1 unsigned tvOS IPA. All of
that is code, harness, and CI configuration only; no live
cast, mint, SABR, phone, device, or external desktop run
is recorded, watching still needs no account, YouTube
stays in front with the external platforms behind the one
"Platform lain" menu, and no P0 status rises. At `fed41db`
the P0 proof paths were hardened further, in code, harness,
and CI configuration only: shell minting caps mints per
attestation, discards and re-attests inside the refresh
margin, judges the slot token's websafe-base64 shape itself,
refuses an oversized raw reply before parsing, and redacts
schemeless URL and assignment-shaped words from mint errors;
net SABR latches a refused-token status (a later or malformed
status part cannot read it back as accepted), malformed
policy/context parts apply nothing instead of a prefix, the
SABR request budget covers the encoded wire overhead, and
UMP varint writing saturates instead of wrapping; the gate
harness earns its automated-observed verdict only from one
whole run-all, excuses only the exact expected-404 URL,
requires a complete dist stamp and a phone viewport, and
gate-measure accepts only http(s) URLs, refuses duplicate
flags, treats a directory and its index document as the same
build, and tells an exactly-at-cap asset list from a
truncated one; the Twitch account recorder bounds its input
and scans and fails closed past them, lets a contradictory
failure field anywhere in a section veto it, refuses
duplicate section aliases and a follow of only the signed-in
user, and scrubs a whitelisted id or login that equals a
secret value; desktop sessions redact and size-cap app
output before it reaches `app.log`, refuse to launch without
that redacted stream, and delete the session profile on
exit, crash included; cast start replies keep only the
issued id, device name, sanitized status, and fixed errors,
so a receiver error echoing the media proxy URL stays in
the shell, and the Cast TXT capability value clamps on
overflow as the helper's `Atoi` does; History paginates at
100 entries per page with a separate search/filter limit
(the browse limit is screen-local, not session-persisted as
in Vue); and CI fails before publishing unless the release
assets are exactly the expected 38 non-empty files, bounds
every Android emulator smoke `adb` call and requires the
same pid after the deep link, and skips iOS simulators
reporting an availability error. No live cast, mint, SABR,
phone, device, external desktop, or Twitch account run is
recorded, watching still needs no account, YouTube stays in
front with the external platforms behind the one "Platform
lain" menu, and no P0 status rises. At `3cfb678`
the P0 proof paths were hardened further, in code,
harness, and CI configuration only: shell mint challenge
validation matches the bridge on empty `program` and
`globalName` values, mint errors also redact userinfo,
`host:port` endpoints, colon assignments, path-shaped
words, and control characters, and an over-long bridge
error code is dropped instead of forwarded; net SABR
caps contributing MEDIA chunks and the init-index walk,
a known proto field with a foreign wire type malforms
its part whole instead of keeping the earlier value, a
later unusable part replaces neither a decoded live
head nor its raw payload, and an over-long or non-string
`xtags` or a non-positive itag is refused rather than
dropped; the external harness lets an error payload
veto in any shape, checks item id shapes and
owner/channel identity, refuses a PeerTube IP or local
name and a non-digit Bilibili `mid`, and the gate
harness and gate-measure treat an HTML fallback or
empty 200 as no asset, excuse only the exact expected
404, fail clean-load when the resource-timing buffer
overflows, and read the CSP the way browsers do (first
directive wins, `script-src-elem`/`attr` included); the
Twitch account recorder refuses duplicate JSON keys,
lets failure fields veto in any casing, nesting, or
alias shape, taints secret values held in containers,
and refuses conflicting ids and a follow of only the
signed-in user by login as well as by id; downloads run
in a per-job temporary folder beside the finished files
(system temporary folder as fallback), persisted with
the queue and owner-marked so a resume continues the
partial files, stale folders are cleaned up while
queued and paused jobs keep theirs, and only a
validated folder path is ever reused or removed;
pairing types redact secrets in `Debug` output, the
transfer validates origin, account, and BOM edges
before drawing secrets and refuses an unframeable
payload before sealing or decoding, and pairing still
reports unavailable for want of an HPKE adapter; and
CI build jobs drop to `contents: read` only, artifact
uploads gain timeouts and fail when no files are found,
and the iOS simulator smoke picks an iPhone, not an
iPad-only runtime. No live cast, mint, SABR, phone,
device, downloads, pairing, external desktop, or Twitch
account run is recorded, watching still needs no
account, YouTube stays in front with the external
platforms behind the one "Platform lain" menu, and no
P0 status rises. At `4175834` the same proof paths
were hardened further, in code, harness, and CI
configuration only: shell mint caps are judged before
allocation (the generate payload is measured with a
capped serializer and an oversized result slot is
refused by size in the slot script, before parsing);
net SABR/UMP caps cover the whole response size, the
reload latch keeps only a capped reload part, and
truncated or overlapping EBML media values are
refused; the gate harness and gate-measure stamp the
dist they measured (index and wasm SHA-256, per-run
content stamps, and a warning when no `--head` binds
the report to a commit), so stale-dist evidence
cannot pass as evidence for HEAD; the external and
Twitch recorders let contradictory failure claims
veto a section and count distinct item identities
only; downloads queue safety caps the persisted
queue file, replaces a symlinked queue file instead
of following it, renumbers duplicate queue
positions, and pauses a job paused before any pid
exists, on top of the per-job temporary folder from
`3cfb678`; and CI build steps gain per-step
`timeout-minutes` bounds (queue time is not bounded
by them), on top of the `contents: read` scopes
from `3cfb678`. Pairing secret redaction also
landed at `3cfb678` (see above) and pairing still
reports unavailable. No live cast, mint, SABR,
phone, device, downloads, pairing, external desktop,
or Twitch account run is recorded, watching still
needs no account, YouTube stays in front with the
external platforms behind the one "Platform lain"
menu, and no P0 status rises. At `b9d836b` the same
proof paths were hardened further, in code, harness,
and CI configuration only: the shell mint poll script
extracts only the known result-slot fields and caps
each one in the mint window before anything is
serialized or crosses to the shell (extra slot fields
are never copied, an overlong token answers the fixed
oversized sentinel); net SABR/UMP caps bound stored
session metadata across responses by entries and
bytes, media past its declared length is refused as
it arrives, strict UTF-8 keeps invalid `xtags` and
redirect bytes from aliasing a replacement character,
itag 0 and non-positive client names name nothing,
empty cookie and context values erase nothing, and a
live head retains only its framed metadata part, not
a clone of the whole body; the gate verdict is
rechecked against its run-all checks and dist stamp,
same-origin status-0 resources fail clean-load, and
gate-measure caps response bodies and counts
cross-origin assets it does not measure; the external
harness lets claim-shaped errors veto a page and
nested item errors exclude only that item, counts
linked item identities once, counts a flood page as
zero, and refuses hex-IP hosts and oversized targets;
the Twitch recorder refuses normalized duplicate
section aliases and conflicting user ids or logins,
lets wrapper error claims veto, and scrubs
secret-equal ids and logins in any casing or padding;
the pairing private key is an opaque, redacted,
zeroized-on-drop type and the evaluated `hpke` crate
is not added yet, so pairing still reports
unavailable; downloads restore opens only regular
files, so a planted FIFO as the queue file or a
temporary-folder owner mark cannot hang startup; and
CI checks release APK/IPA zip structure (entry CRCs,
manifest and dex, `Info.plist`; structure only, not
signatures or an install), dex magic in every dex
entry, and stale-install removal plus exact app
identity and pid in the emulator/simulator smoke
scripts. No live cast, mint, SABR, phone, device,
downloads, pairing, external desktop, or Twitch
account run is recorded, watching still needs no
account, YouTube stays in front with the external
platforms behind the one "Platform lain" menu, and no
P0 status rises. At `1df54ca` the documentation
labels were refreshed only here (HEAD, test counts,
and CI state); no item was re-audited and no P0
status rises. At `b6270b9` the proof paths were
hardened further, in code, harness, and CI
configuration only: mint worker respawn, SABR
policy parsing, gate and recorder vetoes, pairing
PSK pinning, a downloads claim guard, and CI scope
tightening. No live mint, SABR, phone, device,
downloads, pairing, external desktop, or Twitch
account run is recorded, watching still needs no
account, YouTube stays in front with the external
platforms behind the one "Platform lain" menu, and
all five P0s below stay open; no P0 status rises.
At `21ef57c` the proof paths were hardened further,
in code, harness, and CI configuration only: the
attestation fetch wait is bounded (45 seconds, fixed
error text, the fetch itself not cancelled), SABR
caps are judged before copying (format id, mime
type, manifest scheme and format count, session
metadata entries and bytes, bridge URI and session
base64 length), gate and recorder vetoes tightened
further, pairing plaintext, ciphertext, and
additional-data sizes are pinned to the encrypted
payload cap and scanned codes redact in `Debug`,
downloads output lines and persisted destinations
are capped and restore runs once under concurrency,
and CI steps gain `timeout-minutes` bounds with
emulator and simulator jobs named as not device
runs. Pairing has Tauri commands but no live sync-server
exchange, plain web has a UMP transport whose CORS
path to googlevideo is unproven, and no live mint, SABR,
phone, device, downloads, pairing, external
desktop, or Twitch account run is recorded,
watching still needs no account, YouTube stays in
front with the external platforms behind the one
"Platform lain" menu, and all five P0s below stay
open; no P0 status rises. At `557f4b9` the proof
paths were hardened further, in code, harness, and
CI configuration only: mint attests once, SABR error
precedence is pinned, gate and recorder vetoes
tightened further, downloads caps tightened, and CI
steps gain further timeout bounds. The pairing
sync-server exchange client is now real code
(`PairingClient` in `rust/shell/src/pairing.rs`:
capabilities and create/get/claim/approve/consume/
cancel on `/v1/pairing` over ureq, validated through
core, no redirects, capped body, normalized HTTPS
origins only, stricter than the source's HTTP LAN
allowance), and at `6bce197` it gained its
caller: shell commands `pairing_action` and
`pairing_status` own the flow state (invite minting
from the stored sync origin/account, recipient
session creation from an invite code, poll, consume,
and HPKE open returning the transfer for the renderer
to save as sync settings), and the renderer invokes
them in the Tauri shell and polls while waiting;
plain web still reports pairing unavailable honestly.
The approver side landed in code at `98eca78`
(entering the other device's QR code to claim and
approve with the account token and privacy transfer)
and at `afb8d16` its claim carries real encrypted
device info (the recipient name sealed AES-256-GCM
under the privacy key, proven offline against a
WebCrypto vector); the approver path is proven only
against a fake transport offline, and none of it is
proven live against a sync server or on a desktop.
The same two commits hardened the P0 proof paths
further in code, harness, and CI configuration only
(mint, SABR/UMP, gate-measure, external and Twitch
recorders, downloads); no live mint, SABR, phone,
device, downloads, pairing, external desktop, or
Twitch account run is recorded, watching still needs
no account, YouTube stays in front with the external
platforms behind the one "Platform lain" menu, and
all five P0s below stay open; no P0 status rises.
At `86a6ace` SABR cuepoints are parsed under caps,
kept on the session, and echoed back in segment
requests (SSAP), a pairing approver claim is kept
for retry of the same code after a failed seal or
approve instead of claiming an already-claimed
session again, gate and recorder vetoes tightened
further, and the iOS/tvOS CI jobs assert simulator
tests actually ran and passed instead of trusting
a zero exit. Code, harness, and CI configuration
only; no live mint, SABR, phone, device, downloads,
pairing, external desktop, or Twitch account run is
recorded, watching still needs no account, YouTube
stays in front with the external platforms behind
the one "Platform lain" menu, and all five P0s
below stay open; no P0 status rises. At `8aabf6d`
the proof paths were hardened further in code,
harness, and CI configuration only: mint expiry,
SABR attestation-pending answers returned for a
fresh token instead of re-POSTing the pending one,
a gate phone screen, recorder vetoes, pairing
branchless AES, downloads refusing symlinked
files at open, cast discovery limited to LAN
sources, and CI actions SHA-pinned. No live mint,
SABR, phone, device, downloads, pairing, cast,
external desktop, or Twitch account run is
recorded, watching still needs no account, YouTube
stays in front with the external platforms behind
the one "Platform lain" menu, and all five P0s
below stay open; no P0 status rises. At `550ec3d`
the proof paths were hardened further in code,
harness, and CI configuration only: the pairing
inviter poll, SABR live-segment retargeting, gate
and recorder vetoes, and CI cache-mode scoping.
No live mint, SABR, phone, device, downloads,
pairing, cast, external desktop, or Twitch account
run is recorded, watching still needs no account,
YouTube stays in front with the external platforms
behind the one "Platform lain" menu, and all five
P0s below stay open; no P0 status rises. At `58b3c59`
the proof paths were hardened further in code,
harness, and CI configuration only: the pairing
receiver QR flow, mint host pinning, a SABR segment
made unusable by a duplicate MEDIA_HEADER id, gate
provenance, recorder vetoes, window gates, and CI
emulator asserts naming the qemu flag, SDK level,
and ABI instead of trusting the claimed image. No live
mint, SABR, phone, device, downloads, pairing, cast,
external desktop, or Twitch account run is
recorded, watching still needs no account, YouTube
stays in front with the external platforms behind
the one "Platform lain" menu, and all five P0s
below stay open; no P0 status rises. At `003f2ba`
the proof paths were hardened further in code,
harness, and CI configuration only: the web
renderer validates the SABR UMP request format
shape before the host call, mirroring the net
parse rules (validation is not a plain-web UMP
host; plain web still has none); validated
bgutils URLs are stored in this platform's asset
spelling (`http://tauri.localhost` on
Windows/Android, `tauri://localhost` elsewhere)
so the mint import origin matches what Tauri
serves; cancelling a waiting pairing inviter
deletes its registered session best-effort, so a
cancelled invite cannot still be approved, and a
cancel naming another origin restores the flow
untouched; the bridge live verdict requires the
video element rendered at a watchable size inside
the viewport, so a hidden, 1px, detached, or
offscreen element advancing does not count as
observed playback; the external and Twitch
recorders decode encoded label spellings
(numeric and separator entities, percent-encoded
ASCII, backslash escapes, fullwidth and accented
forms) before matching secret labels and failure
claims; the downloads shell snapshot carries the
renderer row fields and the renderer merges live
`yt-dlp-download` events plus an initial
`ytdlp_download_list` into its carrier rows, so a
restored queue shows current status instead of
stale rows; DLNA SSDP discovery accepts only a
private or link-local LAN sender, dropping
spoofed loopback, public, unspecified, and CGNAT
sources before the description fetch; and the
workflows that still had no concurrency group
gained one (write and publish workflows queue
with `queue: max` and never cancel in progress,
keyed by version, tag, issue, pull request, or
workflow run where that is the unit that must
not race itself, while CodeQL and the Windows
registry tests cancel only superseded pull
request runs; the reusable iOS/tvOS packaging
workflows keep relying on their callers' groups).
That is CI configuration, not a green run. No
live mint, SABR, phone, device, downloads,
pairing, cast, external desktop, or Twitch
account run is recorded, watching still needs no
account, YouTube stays in front with the external
platforms behind the one "Platform lain" menu,
yt.nazuaf.com has not been switched to the Rust
build, and all five P0s below stay open; no P0
status rises. At `d54e7023` the cast FFmpeg
mux is wired in code (`plan_cast_mux` plus the
shell muxer), so split video/audio cast streams
are no longer refused for want of a muxer; that
is code only, with no physical receiver run
recorded, and the documentation labels were
refreshed only here (HEAD and test counts); no
item was re-audited. Watching still
needs no account, YouTube stays in front with
the external platforms behind the one
"Platform lain" menu, yt.nazuaf.com has not
been switched to the Rust build, and all five
P0s below stay open; no P0 status rises. At
`2cbab159` the next batch landed in code,
harness, and CI configuration only: mint remint
remaining-time handling, SABR live-head carry,
a gate seeking veto, recorder leet and reversed
label decoding, pairing busy retry, downloads
camelCase redaction, cast mDNS LAN-only
discovery, and the CodeQL cache mode. No live
mint, SABR, phone, device, pairing, cast,
downloads, or external desktop run is recorded
for it, watching still needs no account, YouTube
stays in front with the external platforms behind
the one "Platform lain" menu, yt.nazuaf.com has
not been switched to the Rust build, the
repository README has not been replaced, and all
five P0s below stay open; no P0 status rises.
The batches after `2cbab159` through local HEAD
`10904353` are P0 hardening in code, harness, and
CI configuration only (mint, SABR, gate, recorder,
pairing, downloads, cast, external, and CI pins
and cache keys);
no live mint, SABR, phone, device, pairing, cast,
downloads, or external desktop run is recorded
for them, and no P0 status rises. Test counts
from the coordinator brief for `1ef282db`, not
recounted for `10904353`: web 476, net 204, and bridge
258/258 in total; storage 91 is last known, not
recounted here. Rising test counts close logic
regressions, not P0s. The remote was still
`c4f0d78` in the coordinator brief for
`1ef282db`, and no CI result for `10904353`
is recorded here, so
nothing at this HEAD is claimed pushed or green. The latest CI
reported before `86a6ace` had Conflicts, rust,
web, and tvos succeeded and the rest still running
or queued when reported; running or queued is not
a pass, and that report is not a result for
`10904353`. The tvos success is the existing Swift
workflow, not a Rust tvOS build.

At `0cdba097` the batch is P0 hardening in code and
harness only: the plain-web UMP transport fallback above
(bridge switch plus Rust caller wiring and session-ending
events), SABR session parts after `MEDIA_END` no longer
dropped in net, pairing deviant consume answers clearing
the flow, an exact-host interpreter pin for mint, cast
proxies refusing non-LAN receivers at the proxy door,
downloads refusing a positional URL after `--geo-bypass`,
gate declarative-shadow-DOM loads counted, and external/
Twitch recorder label decoding widened (percent, homoglyph,
base64, hex). No live mint, SABR, phone, device, pairing,
cast, downloads, or external desktop run is recorded for
it, watching still needs no account, YouTube stays in
front with the external platforms behind the one
"Platform lain" menu, yt.nazuaf.com has not been switched,
and all five P0s below stay open; no P0 status rises.
Local counts for this batch: web 478, net 205, bridge
265/265.

At `6cdd9359` the batch is P0 hardening in code and
harness only: mint carried inputs (context, attestation
data, ytConfig) size-capped plain objects in the bridge,
SABR live-caption `text` requests naming the caption
format in net, gate iframe-srcdoc documents counted,
recorder presentation-letter labels (small caps, squared,
circled, regional) folded before redaction and veto,
recipient pairing poll cancelling and clearing a changed
session, downloads pause reporting signal failure
honestly, cast receiver connects refusing non-LAN
devices before any socket, and CI running the Android
APK packaging tests on every PR. No live mint, SABR,
phone, device, pairing, cast, downloads, or external
desktop run is recorded for it, watching still needs no
account, YouTube stays in front with the external
platforms behind the one "Platform lain" menu,
yt.nazuaf.com has not been switched, and all five P0s
below stay open; no P0 status rises. Local counts:
web 478, net 206, bridge 268/268. CI at HEAD `6cdd9359`: the Rust
workflow failed on a core `bot_guard` test with NaN elapsed,
which is being fixed in this batch; Conflicts succeeded.
That CI failure is a test defect being repaired, not live
evidence, and no P0 status rises.

Since `6cdd9359` through HEAD `77ac04f8` (2026-12-29):
the hardening map closed under its two-round rule
(`624529ed`, 27/27 regions); plain-web external playback
moved from embeds to native where a same-origin relay or
hosting proxy exists (SoundCloud via relay with a custom
player and persistent bottom bar at `8c08d7e9`, Bilibili
MP4 and Dailymotion HLS through the nazuaf.com hosting
proxy, PeerTube playback fixed, Rumble browsing still
shell-only); every platform page got one finished theme;
the green "n." favicon set shipped at the web root; and
the top tab strip reveals the active tab and restores the
last active tab after reload. CI at HEAD `77ac04f8`:
Rust and Conflicts both succeeded. Local counts recounted
2026-12-30: web 603, net 216, storage 94, core 1,913
module files; `cargo fmt --check` and web clippy with
`-D warnings` clean. A local dist screenshot check at
1440x900 and 390x844 (home, SoundCloud landing and home)
showed clean layout; on localhost the SoundCloud home
shows its honest relay-unavailable error, which is the
expected plain-web behavior without the relay. None of
that is packaged-app, phone, or device evidence:
watching still needs no account, YouTube stays in front
with the external platforms behind the one "Platform
lain" menu, yt.nazuaf.com has not been switched, the
README has not been replaced, and all five P0s below
stay open; no P0 status rises. Counts in the dated
paragraphs and phase bullets below are as of their dates
unless this paragraph restates them.

- **Pure logic (phase 2): ported in code, not the shipped
  renderer.** Every `src/` JavaScript, Vue, CSS, and SCSS file has a Rust module in `opentubex-core`: 1,908 modules,
  10,402 tests. Module-for-module presence is not parity proof, and
  the shipped app still runs the JavaScript renderer.
- **Storage (phase 3): started.** `opentubex-storage` mirrors the
  `sqlite.js` schema on rusqlite, with NeDB-style query/update handling,
  legacy NeDB migration, document and child-row operations, the datastore
  catalog, the unified backup format with import conversions, and desktop
  datastore open that imports a legacy NeDB file in place without losing
  documents (91 storage tests).
- **Networking (phase 4): started.** `opentubex-net` holds the HTTP
  transport (ureq, fetch semantics), the Invidious client and parsers,
  the Innertube transport, the subscription RSS parser, SponsorBlock,
  SABR/UMP (including pushing a fresh PO token into the running SABR
  plugin for later segment requests), and the raw attestation producer
  in front of PO-token minting (206 tests, coordinator
  brief count). The local extractor stays
  in the JS bridge
  (phase 7).
- **Web renderer (phase 6): started, not yet the live site.** The Leptos
  screens with parameters (search, channel, playlist, watch) fetch real
  Invidious documents from the configured instance, with loading, error,
  and empty states. Labels read through i18n (195 keys) with locale YAML
  loading, base-language fallback (`es` under `es-AR`), and reload
  when the Settings locale changes. Fetch results are generation-
  stamped so stale route, comments, channel-search, and Load-more
  responses cannot overwrite newer state. Lists paginate
  with "Load more", including comments, hashtag, and channel community
  continuation pages; the channel screen has community and
  channel-search tabs wired in code; Settings fetches the public
  Invidious instance list for its picker with the JavaScript store's
  15-second timeout, CORS filter on plain web, and bundled
  `static/invidious-instances.json` fallback (478 web tests, coordinator brief count).
  Navigation follows Zan's 2026-12-24 decision: YouTube rows stay in
  front and the eight external platforms sit behind one expandable
  "Platform lain" menu after Playlists, instead of filling the phone
  screen. Each non-Twitch platform (SoundCloud, Odysee, Rumble,
  Dailymotion, Bilibili, PeerTube, CCC) lands on a generic external
  home/search screen (`external_home.rs` plus per-platform modules)
  with loading, error, and empty states; Twitch keeps its own
  live/categories/search screen. That wiring is code, not live proof
  per platform (P0 5). A local release `dist` can be rebuilt without Trunk by
  `rust/crates/opentubex-web/build-dist.sh` for the real-browser
  fetch, locale, and phone-layout gate; that gate has not passed yet.
  CI also builds the dist with Trunk and hands it to the shell matrix
  instead of a placeholder frontend.
- **Tauri shell (phase 5): started, desktop CI only so far (at HEAD
  `6cdd9359` CI Rust failed on a core `bot_guard` NaN-elapsed
  test, being fixed in this batch, while Conflicts succeeded;
  a CI result is not a packaged desktop run).** Datastore
  and Invidious commands run over `opentubex-storage` and
  `opentubex-net`, with a strict Invidious route allowlist (including
  community, channel search, comments, and hashtag), native downloads
  over http and https, DLNA discovery, and a local casting media proxy
  (unguessable token path, discovered-device address only, GET/HEAD/
  Range forwarded to the one validated media URL, upstream addresses
  resolved once, checked, and pinned per redirect hop). The shell
  `ytdlp_download_move` command exists, the renderer invokes it, and
  the shell queue drains in `queuePosition` order and
  persists unfinished jobs for restore after a restart, and
  paused or interrupted jobs resume with yt-dlp `--continue`
  where a partial file can safely continue, in a per-job
  temporary folder persisted with the queue (stale folders
  cleaned up, queued and paused jobs keep theirs), in
  code (not proven on a desktop). Cast sessions hold
  power-save while playing or buffering, in code (no physical
  receiver run recorded). CI is configured to run shell
  clippy and tests on Ubuntu, Windows, and macOS with the real Trunk
  dist embedded and the shell lockfile committed; at HEAD `6cdd9359`
  that workflow failed on the core `bot_guard` NaN-elapsed
  test noted above (Conflicts succeeded);
  the Tauri global is exposed so the renderer can reach shell
  commands instead of falling back to web behavior; no physical DLNA device
  run is recorded and the cast FFmpeg mux wired
  in code at `d54e7023` is unproven on a physical
  receiver. First green shell build 2026-12-23 (run 51177968978,
  Ubuntu CI).
- **Thin JS bridge (phase 7): started.** `rust/bridge/player-bridge.js`
  is the one documented bridge (Shaka Player, Innertube/youtubei.js
  extractor, PO-token/BotGuard hook); the Rust player state machine,
  queue, quality, caption, and SponsorBlock logic sits around it. The
  bridge surface is mock-tested (268/268 bridge tests in the coordinator brief count, in
  total across `rust/bridge/*.test.mjs`). bgutils-js 4.0.3 is vendored
  under `rust/bridge/vendor/bgutils-js-4.0.3/` and synced to
  `dist/bgutils/`; minting is vendor-only everywhere (the bridge and
  the shell refuse remote or inline bgutils URLs), plain web defaults
  each missing key to the local `./bgutils/<key>.js` asset, and the
  shell injects the app-local URLs only into its isolated minting
  window, not the renderer, and the renderer fills `bgutilsUrls`
  from those local assets (document, then settings, then host
  injection, then the local `./bgutils/<key>.js` default on plain
  web), so no remote source is needed to build a mint request.
  The bridge exposes a UMP injection point
  (`setSabrUmpRequest` / `window.OpenTubeXHost.sabrUmpRequest`) and the
  shell injects it, and plain web falls back to a bridge fetch
  transport (`createWebSabrUmpRequest`) whose CORS path to
  googlevideo is unproven in a real browser. A
  one-command packaged-desktop session script
  (`rust/bridge/desktop-session.sh`, with `desktop-session-console.js`)
  and a load-measurement script (`rust/bridge/gate-measure.mjs`) exist
  as gate preparation; neither is gate evidence, the measurement
  JSON always carries `passed: false`, and no recorded run of either
  closes a gate below. A browser-gate harness exists but its manual
  items have not been run on a real phone; its `passed` stays `false`
  by design until that manual evidence is recorded. The youtubei.js and PO-token paths have not
  been proven end to end against live YouTube in the packaged app.
- **Not switched over:** yt.nazuaf.com still serves the existing build
  and has not been pointed at the Rust build, and the repository
  README has not been replaced (phase 8 gate below). Telling the
  original creator and starting the periodic upstream update schedule
  (phase 9) also wait until the Rust build runs normally, with no
  disruptive bugs and proven faster. The real-phone browser gate has
  not passed.

### Platform parity (honest status, 2026-12-25, HEAD `6cdd9359`)

| Platform | Proven so far | Not yet proven / not done |
| --- | --- | --- |
| Web | Release WASM (1.2 MB) rendered in Camoucat at 390x844: Home with CSS and bottom navigation, hash routes to History and Subscriptions, no console errors. Parameterized screens fetch real Invidious documents; i18n (195 keys, locale YAML, reload), "Load more" pagination, channel community/search tabs, comments/hashtag/community pagination, and the public-instance picker fetch with timeout and bundled fallback are implemented with 478 web tests (coordinator brief count). Navigation puts YouTube first with the eight external platforms behind one expandable "Platform lain" menu (Zan, 2026-12-24), and each non-Twitch platform has a generic external home/search screen; Twitch keeps its own live/categories/search screen. A public DASH manifest played through the bridge with real shaka-player 5.3.7 in Camoucat. | Live-browser check on a real phone including the player; the browser-gate harness run; SABR past the proven 2.398 s headless-Chromium decode (60 seconds or more, fully attested, long session) and PO-token minting in the packaged app; yt.nazuaf.com switch-over; load measurement against the current build. |
| Desktop | Tauri shell built green in an earlier Ubuntu CI run (first green run 51177968978; at HEAD `6cdd9359` CI Rust failed on a core `bot_guard` NaN-elapsed test, being fixed in this batch, and Conflicts succeeded) with datastore and Invidious commands, a strict Invidious route allowlist, native downloads over http and https, DLNA discovery, and a local casting media proxy. CI is configured to run shell clippy and tests on Ubuntu, Windows, and macOS with the real Trunk dist embedded; at HEAD `6cdd9359` the rust workflow failed as noted above, which is not a packaged desktop run. | A packaged desktop app exercised end to end in a real browser/webview with the Leptos frontend and player; casting on a physical DLNA device; cast FFmpeg mux exercised on a physical receiver (wired in code at `d54e7023`, unproven live). |
| Android | `rust/shell/gen/android` is committed (40 tracked files) and CI is configured to build that project as an unsigned debug artifact (at HEAD `6cdd9359` CI Rust failed on a core `bot_guard` NaN-elapsed test, being fixed in this batch, while Conflicts succeeded; the emulator smoke script added at `908110d` is CI harness, and no device install is recorded here), asserting the `opentubex://` scheme claim; the generated `BuildTask.kt` no longer bakes in the generation machine's Tauri CLI path (`cargo tauri` instead). The existing Java/Capacitor shell remains authoritative. | Installing that artifact on an emulator or device, and parity of downloads, casting, and playback there. |
| iOS | CI is configured to build a Tauri iOS artifact from a project still generated in CI (`rust/shell/gen/apple` is not committed, unlike `gen/android`; generating it needs macOS), as an unsigned simulator build (`--no-sign`, no team or signed IPA), and at HEAD `6cdd9359` CI Rust failed on a core `bot_guard` NaN-elapsed test (being fixed in this batch; Conflicts succeeded), with FIFO queueing (`queue: max`) and evidence artifacts; the simulator smoke script added at `908110d` is CI harness, and no device run is recorded here; there is no isolated PO-token mint window on iOS, so `po_token_status` reports the `play-without-po-token` fallback; the existing Swift shell remains authoritative. | Committing `gen/apple`, signing, any simulator or device run of the Rust build, and parity of downloads, casting, and playback there. Until the generated project is committed and a signed build exists, there is no installable iOS artifact to exercise outside the CI simulator build, and no such run is recorded here. |
| tvOS | Nothing Rust-side yet; the tvos CI success reported before `b6270b9` is the existing Swift workflow, the rust workflow's tvos job builds nothing Rust-side, and the existing Swift tvOS shell (`tvos/`) remains authoritative. | Any Tauri tvOS target or run (Tauri has no tvOS target today, so the Rust shell cannot be built for tvOS at all), and Zan's keep-native-or-drop decision; parity there is not merely unproven, it is structurally absent until that decision picks a route. |

### Remaining gates

Open P0s at HEAD `6cdd9359`, in impact order; all five stay open, none is closed. CI at this HEAD: Rust failed on a core `bot_guard` test with NaN elapsed, being fixed in this batch; Conflicts succeeded. Counts from the coordinator brief: web 478, net 206, bridge 268/268. None of that raises any P0 status:

External trending live check (once, anonymous, 24 Dec 2026,
`rust/bridge/external-trending-live.mjs`): Odysee, Dailymotion,
Bilibili, and media.ccc.de answered 200 with items; SoundCloud
`/charts` answered 404, PeerTube SepiaSearch trending answered
400, and Rumble fetch failed before any HTTP status. The
SoundCloud, PeerTube, and Rumble trending endpoints were then
fixed in code (`96dd1a3`, formatted at `4c6f27c`), which replaces
those failing endpoint choices; no new live check or desktop run
is claimed here, so those three paths are still not proven live.
External continuation load-more is wired in code for the
non-Twitch platforms' home/search (`f16d4bc`) and is not yet
proven live; Twitch continuation load-more is wired in code at `9ac8078`, not yet proven live.


1. **PO-token mint inside the packaged app:** the code chain is wired
   (hidden incognito webview, Rust attestation producer, vendor-only
   bgutils-js with remote URLs refused, a one-command desktop session
   script to run the check), and attestation wiring landed in code
   (shell `attestation_produce` plus renderer merge into
   `sabr_mint_request`), but it is not yet proven live: a live
   mint in the packaged app is unproven, whether the local assets' dynamic
   `import()` and the bridge fetches pass CORS from the data-page
   origin is still a runtime question. `macos-proxy` is not an
   inactive feature: it is default-on in the shell
   (`default = ["macos-proxy"]` in `rust/shell/Cargo.toml`, no opt-in
   build needed); it is inactive only where it cannot run, on
   macOS before 14 (guard fails closed, a proxied mint is refused
   rather than attesting the direct IP), in a
   `--no-default-features` build, and off macOS, and there is still
   no real-Mac proof. Android and iOS have no isolated mint window;
   `po_token_status` now reports that up front with the
   `play-without-po-token` fallback instead of a fabricated token;
   since `de4e891` the watch renderer calls `po_token_status` once
   and gates minting on it, and a failed attestation produce shows
   a fixed-code failure notice with bounded retry instead of
   failing silently. Mint validation was hardened at `908110d`
   and mint input caps (video-id, generate payload, token size)
   landed at `00a70cd`; that is code, not a live mint. At
   `4fa19d7` the bridge mint retries a fresh BotGuard run, up
   to 3 attempts in total, when a token is long (over 120
   characters, the untrusted-attestation shape), discarding
   that minter and keeping the long token if a retry fails;
   still code only, no live packaged mint, so this P0 stays
   open. At `d4671ce` bridge mint requests refuse redirects
   and cookies and validate their headers before sending;
   that guard is code, not a live packaged mint. At
   `3cfb678` shell challenge validation also refuses an
   empty `program` or `globalName` like the bridge, and
   mint error redaction and the bridge error-code cap
   were tightened; still no live packaged mint. At
   `4175834` the mint caps are judged before
   allocation (capped payload measurement, oversized
   result slot refused by size before parsing); at
   `b9d836b` the poll script extracts only the known
   slot fields and caps each before serializing, so
   extra slot fields are never copied; code only,
   still no live packaged mint.
2. **YouTube/SABR playback end to end:** SABR segments, UMP, and
   timeline guards are wired, `LOGIN_REQUIRED` answers are
   classified (bot attestation, age, sign-in) with bounded retry
   backoff in `opentubex-net`, and real decode is now proven in
   headless Chromium (2026-12-24, harness `--browser`): real
   shaka-player through bridge `loadSabr`, real MediaSource,
   `currentTime` advanced 0 to 2.398 s when sampling stopped, 40
   decoded frames, `playbackProven: true`, with
   `STREAM_PROTECTION_STATUS` still 2 (attestation pending). That
   run is not 60 seconds or more, not a phone, and not the packaged
   app; sustained playback past the first UMP responses on a long
   video, a fully attested session, and token refresh over a long
   session are still unproven, so this P0 stays open. Live-head
   payloads now decode in the net UMP path (`de4e891`,
   unit-tested, no live stream played). A SABR 60-second harness
   landed at `908110d` and its played-time verdict plus the net
   UMP session-metadata budget were hardened at `00a70cd`; a
   harness verdict is not a 60-second attested session. At
   `4fa19d7` the net UMP metadata budget also charges MEDIA
   parts that contribute nothing to the selected segment and
   MEDIA_END markers, so stray tiny frames cannot loop
   unbounded inside the media cap; that is parser hardening,
   not playback evidence. At `d4671ce` the bridge UMP
   parser mirrors that budget, including MEDIA bytes after
   MEDIA_END never joining the finished segment; still
   parser hardening, not a 60-second attested session. At
   `3cfb678` net SABR caps contributing MEDIA chunks and
   the init-index walk, malforms a part whose known field
   carries a foreign wire type, keeps a decoded live head
   and its raw payload against later unusable parts, and
   refuses an over-long or non-string `xtags`; parser
   hardening only, no new playback evidence. At
   `4175834` net SABR/UMP caps cover the whole
   response size and the reload latch, and truncated
   or overlapping EBML media values are refused; at
   `b9d836b` stored session metadata is bounded across
   responses, media past its declared length is
   refused as it arrives, and invalid `xtags` or
   redirect bytes cannot alias a replacement
   character; parser hardening only. The earlier
   jsdom run appended 7 real segments (532,943 bytes) into a labeled
   MSE stub that decodes nothing; the Chromium run supersedes it as
   decode evidence, within the limits above.
3. **Real-phone browser gate and yt.nazuaf.com switch-over:** no
   real-phone run is recorded and none of the harness manual items
   has been run: the five plain-web-phone items (tap play, seek,
   quality/captions, fullscreen/rotate, background/foreground, on a
   non-SABR source) and, separately on a shell/host surface, the
   60-second real SABR watch (plain web has no UMP hook, so that
   item cannot be run in a phone browser). The phone gate was
   hardened at `908110d`, harness only, and at `4fa19d7` the
   harness exposes `window.__bridgeGate` only as a getter
   returning a fresh copy, so console edits cannot flip the
   copied output. At `d4671ce` its clean-load item fails
   where `PerformanceResourceTiming.responseStatus` is
   unsupported (4xx/5xx were never watched there) and the
   verdict is computed after that downgrade. At `3cfb678`
   clean-load also fails when the resource-timing buffer
   overflows, only the exact expected 404 is excused, an
   HTML fallback or empty 200 is not a reachable asset,
   and the CSP is read first-directive-wins including
   `script-src-elem`/`attr`; harness only, no phone run.
   At `4175834` the gate stamps the measured dist
   (index and wasm SHA-256) and gate-measure stamps
   each run's content and warns without a `--head`
   commit binding; at `b9d836b` the gate verdict is
   rechecked against its run-all checks and stamp and
   gate-measure caps bodies and counts unmeasured
   cross-origin assets; harness only, no phone run.
   `passed` stays `false`,
   and yt.nazuaf.com has not been redirected.
4. **Mobile and tvOS installable:** CI artifacts only, now built
   from the committed `rust/shell/gen/android` project (iOS still
   generated in CI; CI uploads that generated
   `gen/apple` project as an evidence artifact for review, which is
   not committing it, and macOS/iOS jobs queue FIFO instead of being
   dropped); emulator CI landed at `908110d` (Android emulator
   and iOS simulator smoke scripts), but no emulator or device
   install is recorded, and tvOS has no Tauri target. At
   `4fa19d7` the build workflow hardened the Android nightly
   keystore handling (restrictive-umask decode, cleanup on
   failure, encoded key unset before signing) and fails
   before publishing unless the release assets hold 10 APKs
   and 1 unsigned iOS IPA; CI configuration only, not a
   device run. At `d4671ce` CI also triggers on `tvos/**`
   and `tvos.yml` changes and fails early without an
   available iOS simulator runtime at or above 17.4; still
   CI configuration, not an install. At `3cfb678` CI
   build jobs drop to `contents: read` only, artifact
   uploads gain timeouts and fail when no files are
   found, and the iOS simulator smoke picks an iPhone
   rather than an iPad-only runtime; configuration only.
   At `4175834` CI build steps gain per-step
   `timeout-minutes` bounds; at `b9d836b` CI checks
   release APK/IPA zip structure and every dex
   entry's magic, and the smoke scripts remove stale
   installs first; configuration only, not an install
   recorded here.
5. **External platforms and Twitch rendered:** routes, screens, and
   the Twitch model are wired (including Rumble session cookies,
   Rumble/Odysee/Twitch external paths, the anonymous live Twitch chat
   panel over the IRC WebSocket, the channel-points rewards panel,
   and the Twitch account shell). Per Zan's 2026-12-24 decision the
   eight external platforms sit behind one expandable "Platform lain"
   menu with YouTube in front; since `e6e67a4` every non-Twitch platform
   (SoundCloud, Odysee, Rumble, Dailymotion, Bilibili, PeerTube, CCC)
   has a generic external home/search screen, while Twitch keeps its
   own live/categories/search screen. Live proof per platform in a
   desktop build is still open and live external playback is
   unproven. The Twitch account wiring exists in code (device-code
   sign-in, sending, redeeming, and follow callbacks in the shell
   since `5abca00`; on plain web those controls still name the
   missing shell wiring), but no live sign-in, send, redeem, or
   follow run is recorded. External continuation load-more is wired
   in code for the non-Twitch platforms' home/search (`f16d4bc`)
   and is not yet proven live; Twitch continuation load-more is wired in code at `9ac8078`
   and not yet proven live. Rumble browser-check detection (page
   head as well as the `cf-mitigated` header) and challenge/fetch
   user-agent alignment landed in code at `de4e891`; Rumble is
   still not proven live from this network. An external desktop
   recorder landed at `908110d` and its verdicts were hardened at
   `00a70cd`; at `7ab1118` the Twitch account evidence
   recorder exists (`rust/bridge/twitch-account-recorder.mjs`, offline,
   snapshot in, verdict out, `passed` only on complete live
   evidence; bridge account tests last known 14/14). Recorder
   harness only: no desktop run and no live
   Twitch account run is recorded here, and watching needs no
   account. At `34f7282` `twitch_account_validate` is wired in
   the shell and called by the renderer; no live validation
   run is recorded, so that closes nothing here. At `6d04506`
   the account console chains into that recorder, the shell
   keeps a refresh token and refreshes once on a 401, and
   follows have one source of truth (account when signed in
   in the shell, local list otherwise); all code and harness
   only, no live account run, so this P0 stays open. At
   `10dd9ed` Twitch follows sync with the account and at
   `c5d898f` pending follow/unfollow changes are resent
   (`pendingFollows`); code only, no live account run, so
   this P0 stays open. At `d4671ce` and `f824542` the
   external and Twitch desktop recorders redact `client_id`
   values and Basic credentials; at `3e7efa6` the
   external/Twitch recorder and harness evidence is
   bounded (capped response bodies refused past the cap, a
   Rumble cookie jar mirroring the Rust caps and scoping,
   bounded free text and error/sample lists, `client_id`
   counted among dropped secrets); at `77b82fd` the
   external harness verdict also requires the answer to
   name the requested target, so a clean page for another
   user or conference is not this target's proof; at
   `fed41db` the Twitch account recorder bounds its input
   and scans and fails closed past them, lets a contradictory
   failure field anywhere in a section veto it, and refuses
   duplicate section aliases, a follow of only the signed-in
   user, and echoing an id or login that equals a secret
   value; at `3cfb678` the external harness lets an error
   payload veto in any shape and checks item id shapes and
   owner/channel identity, and the Twitch recorder refuses
   duplicate JSON keys, failure fields in any casing,
   nesting, or alias shape, secret values held in
   containers, conflicting ids, and a follow of only the
   signed-in user by login; at `4175834` contradictory
   failure claims veto a recorder section and only
   distinct item identities count; at `b9d836b`
   claim-shaped errors veto an external page, nested
   item errors exclude only that item, linked
   identities count once, flood pages count as zero,
   and the Twitch recorder refuses normalized
   duplicate sections and conflicting user identity.
   Recorder
   and harness hardening only: no desktop render/playback
   run and no live Twitch account run is recorded, so this
   P0 stays open.

Next code gaps, largest first (label refresh at `6cdd9359`;
code gaps, separate from the live evidence each P0 waits on):

1. Plain web has a UMP fetch transport and, since this
   batch, a one-shot runtime fallback: a fetch rejected
   before any media segment switches to the direct or
   manifest source the Rust load now carries, or fails
   with a classified transport error. Its CORS path to
   googlevideo is still unproven in a real browser.
   Until a real-browser run exists, the 60-second SABR
   item cannot run in a phone browser (P0 2 and 3).
2. Pairing is shell-only: plain web reports it
   unavailable, and the approver/recipient flows are
   proven against a fake transport, not a live sync
   server.
3. External playback has no desktop render/play proof
   and Rumble is still not proven live from this
   network; the Twitch account flow has no live
   sign-in, send, redeem, or follow run (P0 5).
4. Mobile shells: `rust/shell/gen/apple` is generated
   in CI on macOS, not committed (unlike
   `gen/android`), and the iOS build is an unsigned
   simulator build with no signed IPA; Android and
   iOS have no isolated mint window (the
   `play-without-po-token` fallback stands); tvOS
   has no Tauri target at all, so no Rust tvOS build
   exists to test, and Zan's keep-native-or-drop
   decision is open (P0 1 and 4).
5. Cast has no physical-receiver run; the FFmpeg
   mux wired in code at `d54e7023` is unproven on
   a receiver. Downloads, custom themes, and the
   Twitch account wiring have no live desktop run.

- **Live browser, phone plus player:** open and exercise the Leptos/WASM
  build, including the thin JS player bridge, in a real browser on a
  phone (mobile layout included), and run the browser-gate
  harness. Green `cargo` runs and the Camoucat check do not close this.
- **Real extractor libraries:** youtubei.js and the PO-token path
  have run anonymously against the real libraries and live YouTube
  in Node/jsdom, and SABR segments decoded in headless Chromium
  (2.398 s, `playbackProven: true`, status 2); the packaged-app mint
  and playback, a phone, and a fully attested long session are still
  open. Mock tests (268/268 bridge, coordinator brief count) do not close this.
- **yt.nazuaf.com switch-over:** only after the live-browser gate above;
  it has not been pointed at the Rust build yet.
- **README replacement:** only after the port works normally and is
  verified in a real browser (phase 8); it has not been replaced yet.
- **Load measurement and telling the original creator:** measure load
  against the current build first (`rust/bridge/gate-measure.mjs`
  records fetch numbers with `passed: false`; that is preparation, not
  a phone measurement). The original OpenTubeX creator is
  told only if the Rust build runs normally, has no disruptive bugs,
  and is proven faster; not before, and not on unmeasured claims.

## Inventory (measured 2026-12-22, branch `development`)

| Area | Files | Lines |
| --- | ---: | ---: |
| JavaScript (`.js`) | 1,147 | 234,349 |
| Vue components (`.vue`) | 359 | 160,530 |
| CSS (`.css`) | 228 | 51,719 |
| SCSS (`.scss`) | — | 8,983 |
| ESM scripts/tests (`.mjs`) | 1,311 | — |
| Java (Android, `.java`) | 247 | — |
| Swift (iOS/tvOS, `.swift`) | 42 | — |

Roughly 395,000 lines of JavaScript and Vue are the migration surface, plus
the native Android and iOS shells. Nobody ports that in one step; the phases
below keep the app working at every point.

## Target architecture

- **Tauri 2** replaces Electron/Capacitor as the application shell on
  desktop and mobile.
- **Leptos** (Rust compiled to WebAssembly) replaces the Vue renderer.
- **Rust core crates** under `rust/crates/` hold platform-independent logic:
  parsing, data models, storage, networking, and eventually the extractor.
  The core must not depend on Tauri or Leptos, so it stays unit-testable and
  reusable from any shell.
- No external dependencies in the core unless a phase proves one is needed.

## Phases

1. **Foundation + OPML (this branch).** Cargo workspace in `rust/`, the
   `opentubex-core` crate, a port of `src/renderer/helpers/opml.js`
   (`parse_opml_feeds`, `get_opml_youtube_channel_id`, `build_opml`) with the
   six JavaScript unit tests mirrored as Rust parity tests, and path-filtered
   Rust CI. Nothing in the running app changes.
2. **Pure logic modules.** Port self-contained renderer helpers and data
   models (settings, profiles, playlists, history shapes) the same way:
   JavaScript tests first, Rust parity tests, no behavior change.
   Ported in code 2026-12-23: every `src/` JavaScript, Vue, CSS, and SCSS file has a
   Rust module in `opentubex-core` (1,908 modules, 10,402 tests). The app
   still runs the JavaScript renderer; wiring is later phases.
3. **Storage and data layer.** Rust ownership of the local databases and
   import/export formats, reading existing user data in place. Migration of
   user data must be lossless and reversible until proven.
   Started 2026-12-23: `opentubex-storage` mirrors the `sqlite.js` schema
   (docs/children/meta/legacy_base, schema version guard) on rusqlite,
   with NeDB-style query matching and update modifiers, legacy NeDB
   datafile parsing and migration with `legacy_base` change detection,
   document CRUD, child-row member operations, the datastore catalog
   (desktop set and separate-profile files), and the unified backup
   format with its ZIP container and the FreeTube/Invidious/LibreTube/
   NewPipe/Takeout import conversions (91 storage tests at HEAD
   `56d21cc`, with desktop legacy datastore open since).
4. **Networking and API backends.** Invidious/local API clients in Rust,
   behind the same interfaces the renderer already uses.
   Started 2026-12-23: `opentubex-net` holds the HTTP transport
   (ureq, fetch semantics), the Invidious client and parsers, and the
   subscription RSS parser (156 tests at HEAD `56d21cc`, with
   Innertube, SponsorBlock, SABR/UMP including fresh-token push, and
   attestation since). The
   local extractor stays in the JS bridge (phase 7).
5. **Tauri shell.** A Tauri 2 shell that hosts the existing renderer first,
   so packaging, updates, and platform integration are proven before the UI
   is rewritten.
   Started 2026-12-23: `rust/shell` (excluded from the main workspace
   because it needs platform webview libraries) with datastore
   commands over `opentubex-storage` (documents/upsert/remove) and
   `opentubex-net` (Invidious popular/search-suggestions/video-info),
   a strict Invidious route allowlist for search/channel/playlist,
   native downloads over http and https, and DLNA discovery. CI job
   `shell` builds it with the webview libraries and the real Trunk
   dist embedded (stable toolchain because current Tauri deps need
   rustc 1.92); at HEAD `fc9a484` the Ubuntu and Windows shell jobs
   succeeded and macOS was still queued. First green shell build
   2026-12-23 (run 51177968978). Android and iOS Tauri artifacts build
   in CI only (iOS queued at `fc9a484`), no device install is proven,
   and tvOS has no Tauri target; see the platform parity table above.
6. **Leptos renderer.** Screen by screen, starting with simple list views.
   The Vue renderer stays shippable until parity is reached.
   Started 2026-12-23: `opentubex-web` (Leptos 0.7 CSR, the newest
   line that builds on the pinned rustc 1.85) with the app frame,
   video card/list, Home, Subscriptions, History, UserPlaylists,
   SubscribedChannels, Settings, Search, Channel, Playlist, and the
   Watch shell around the phase-7 bridge placeholder. The app frame
   now wires every route (hash routing) to its screen with `AppData`
   state, `styles.css` covers every screen class (mobile bottom nav),
   and `i18n.rs` parses the `static/locales` YAML with fallback and
   interpolation plus built-in en/id navigation labels (111 web tests,
   wasm32 check green). Parameterized screens (search, channel,
   playlist, watch) fetch real Invidious documents from the configured
   instance (watch via the shell command in Tauri), with
   loading/error/empty states. Screen labels read through i18n
   (195 keys) with English fallback, locale YAML loading, and reload
   when the Settings locale changes. Lists paginate with "Load more",
   the channel screen has community and channel-search tabs, and
   Settings has an Invidious instance picker. Browser check re-run
   2026-12-23 in Camoucat at 390x844: release WASM (1.2 MB) renders
   Home with CSS and bottom navigation, hash routes to History and
   Subscriptions render their screens, no console errors. That is not
   the live-browser phone-plus-player gate, which is still open (see
   Remaining gates above), and yt.nazuaf.com has not been switched.
7. **Player and extractor last, behind one thin JS bridge.** Decision by
   Zan, 2026-12-22: the player is not forced into pure Rust. The official
   target is a Rust application with one thin, documented JavaScript bridge
   containing only Shaka Player with DASH/HLS playback, the
   Innertube/youtubei.js extractor, and PO-token/BotGuard handling. All
   logic around them is Rust: queue, history, quality selection, captions,
   SponsorBlock, and controls. This phase is done when that bridge is the
   only first-party JavaScript left, its surface is documented here, and
   everything around it runs from Rust crates. SABR, downloads, and casting
   move with the surrounding logic; only the pieces named above stay in the
   bridge.
   Started 2026-12-23: `rust/bridge/player-bridge.js` is that bridge
   (surface in `rust/bridge/README.md`), `opentubex-web::player` is
   the Rust state machine/queue/quality/caption/SponsorBlock logic
   around it, and the remaining screens plus app data/routing state
   landed. Exercised against real shaka-player 5.3.7 in Camoucat
   (2026-12-23): the compiled build is UMD, so the bridge falls back
   to the `shaka` global; a public DASH manifest then played through
   the bridge (currentTime advancing, 50 variant tracks, full event
   stream, no console errors). The extractor surface (host-global youtubei.js, getBasicInfo with
   deciphered DASH/HLS/format URLs, optional PO-token hook, coded
   BridgeError) is implemented and mock-tested (51 tests) at HEAD `56d21cc` in
   rust/bridge/player-bridge.test.mjs; youtubei.js/PO-token paths
   have since run anonymously against the real libraries and live
   YouTube in Node/jsdom, and SABR decoded for real in headless
   Chromium (`currentTime` 2.398 s, `playbackProven: true`,
   `STREAM_PROTECTION_STATUS` 2; not 60 seconds or more, not a
   phone, not the packaged app). A
   browser-gate harness for the bridge exists but has not been run
   yet, and playback on a real phone in a live browser is still an
   open gate.
8. **README and release docs, last.** Decision by Zan, 2026-12-22: the
   repository README is replaced only after the Rust port is finished and
   working normally, verified in a real browser (see the browser
   verification gate below). Until then the README stays as it is. The new
   README describes this Rust application: the Tauri 2 + Leptos/WASM
   target, the thin JS bridge for the player, extractor, and PO token,
   how to build and run it, the AGPL-3.0-or-later license, and the
   OpenTubeX/FreeTube fork origin, which stays credited.
9. **Periodic upstream update schedule, after the port.** Decision by Zan,
   2026-12-22: once the Rust port is finished and working normally, set up
   a recurring schedule that watches upstream OpenTubeX releases, assesses
   which changes matter, and ports the selected fixes and features to Rust
   batch by batch with parity tests, verified the same way as the port
   itself (cargo fmt/clippy/test, CI, and the browser gate for web-facing
   changes). The schedule is created only after the port is done; no cron
   or other recurring job is created for this during the port.

## Risks

- **Player:** Shaka Player has no Rust equivalent. Per the 2026-12-22
  decision it stays in the documented JS bridge; the risk to manage is the
  bridge surface growing, so new logic goes in Rust by default and bridge
  additions need a reason recorded here.
- **PO token / BotGuard:** attestation currently relies on running Google's
  JavaScript. It stays in the same documented JS bridge; removing it is a
  stretch goal, not a completion requirement.
- **User data:** subscriptions, history, playlists, and settings must
  survive every phase. Each data-touching phase ships with round-trip tests
  against real export formats (OPML first) before it touches live data.
- **Platforms:** Android (Java/Capacitor) and iOS/tvOS (Swift) shells are
  separate codebases. Tauri mobile support must be verified per platform
  before promising parity there.
- **Upstream drift:** see below.

## Upstream policy during the transition

- `development` keeps tracking upstream OpenTubeX as today; the Rust work
  lives on its own branches (`rust-foundation`, then one branch per phase)
  and merges only when a phase is complete and tested.
- Ported modules record the JavaScript file they came from. When upstream
  changes a ported file, the Rust port and its parity tests are updated in
  the same change that merges the upstream commit.
- The JavaScript originals are deleted only when the Rust replacement is
  wired into the running app and covered by the same tests. Until then both
  exist, and the JavaScript one is authoritative.

## What "full Rust" means

Full Rust is reached when: the shell is Tauri, the renderer is Leptos/WASM,
all first-party logic lives in Rust crates, and the JavaScript/Vue sources
are removed, except the one thin documented JS bridge decided on
2026-12-22: Shaka Player with DASH/HLS playback, the Innertube/youtubei.js
extractor, and PO-token/BotGuard handling. Everything around the bridge
(queue, history, quality, captions, SponsorBlock, controls) is Rust. That
bridge is the intended end-state boundary for those three libraries,
not proof the port is finished; anything short of it is a phase, and
phases are reported as phases, not as "full Rust done". That state
has not been reached at `10904353`: all five P0s above stay open,
yt.nazuaf.com has not been switched to the Rust build, and the
repository README has not been replaced.

## Working rules

- Smallest complete change per phase; no drive-by refactors of the
  JavaScript app.
- Every ported module carries parity tests mirroring the JavaScript tests.
- Rust CI (`.github/workflows/rust.yml`) runs `cargo fmt --check`,
  `cargo clippy -- -D warnings`, and `cargo test`, only when `rust/**`
  changes.
- Toolchain is pinned in `rust/rust-toolchain.toml`.

- **Browser verification gate (Zan, 22 Dec 2026):** the renderer/web phase
  is not done on green `cargo` runs or endpoint checks alone. The
  Leptos/WASM web build must be opened and exercised in a real browser,
  including the mobile layout and the thin JS player bridge, before
  yt.nazuaf.com is pointed at the new Rust build on Cloudflare Pages.
- **README gate (Zan, 22 Dec 2026):** do not replace the repository
  README during the port. It is rewritten in the final phase (phase 8),
  only after the Rust build works normally and is verified in a real
  browser, and it must cover the Tauri 2 + Leptos/WASM target, the thin
  JS bridge, build and run instructions, AGPL-3.0-or-later, and the
  OpenTubeX/FreeTube fork origin.
- **Upstream update schedule (Zan, 22 Dec 2026):** after the port is
  finished and working normally, prepare a recurring schedule to watch
  upstream OpenTubeX releases, assess important changes, and port
  selected fixes and features to Rust batch by batch with parity tests.
  Do not create the cron or any recurring job for this before then.
