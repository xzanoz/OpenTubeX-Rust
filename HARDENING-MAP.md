# Hardening Map

Peta wilayah dan buku catatan pengerasan OpenTubeX-Rust. Perintah Zan
26 Des 2026 09.23 MYT: pengerasan tidak boleh mengerjakan tempat yang
sama yang dulu pernah dibuat.

## Aturan

1. Setiap pekerja WAJIB membaca peta ini sebelum mulai.
2. Ambil wilayah berstatus `belum` atau yang paling lama tidak disentuh.
3. Wilayah yang baru selesai (`selesai` dengan tanggal hari ini) tidak
   diambil lagi, kecuali peninjau menemukan regresi di sana.
4. Koordinator memperbarui peta ini setiap wilayah selesai: status,
   tanggal, penemuan utama, commit. Penemuan tanpa perbaikan dicatat
   di kolom catatan supaya tidak diaudit ulang dari nol.
5. Peninjau mengalihkan pekerja yang mengulang wilayah lama tanpa
   alasan baru (regresi, kode berubah sejak audit terakhir, atau
   temuan peninjau yang belum ditutup).
6. Tepat 3 pekerja wilayah berjalan paralel, wilayah tidak tumpang
   tindih. Peninjau dihentikan 26 Des 2026 09.25 MYT atas perintah
   Zan dan dipindahkan ke pengerasan yt asli; Rust tanpa peninjau
   sampai Zan menyuruh lain.
7. Tiap penemuan dilaporkan koordinator ke Zan lewat agen utama,
   tidak menunggu semua pekerja selesai.
8. Berhenti total pada 100% (perintah Zan 26 Des 2026 09.27 MYT):
   bila semua wilayah di peta ini statusnya `selesai` dikeraskan
   100%, pengerasan berhenti total. Jangan buat ronde baru, jangan
   spawn pekerja baru. Laporkan selesai ke agen utama untuk Zan,
   dan jadwal pantau tiap jam dihapus sesudahnya. Berlaku juga
   bila 100% tercapai di tengah ronde: selesaikan commit yang
   sedang jalan, perbarui peta, lalu berhenti.
9. Gerbang CI (perintah Zan 26 Des 2026 09.45 MYT): wilayah
   hanya boleh dihitung `selesai` kalau workflow **Rust** pada
   commit-nya sukses, bukan workflow Conflicts. 100% berarti
   semua wilayah `selesai` DAN workflow Rust hijau pada commit
   terakhir. Bila workflow Rust merah, perbaiki penyebabnya
   dulu sebelum mengambil wilayah baru.

Status: `belum` belum disentuh, `jalan` sedang dikerjakan,
`selesai` sudah dikeraskan (tanggal = audit terakhir),
`antre` sudah diaudit, perbaikan menunggu.

## Peta wilayah

| Wilayah | Status | Terakhir | Penemuan / commit |
|---|---|---|---|
| UI/nav/menu/rail/target sentuh | selesai | 26 Des 2026 | menu eksklusif, rail fit, 44px, chip mask; flyout Platform lain fixed + safe-area + fokus `cbd42107`, safe-area atas `89473ed3` |
| i18n/locale/tema/a11y | antre | 26 Des 2026 | fallback regional, katalog kosong dilewati, nama file guard, normalisasi BCP47, RTL script, cap parser YAML. Antre: wiring generasi fetch + fetch paralel app.rs, verifikasi visual. Menunggu CI hijau |
| Tab/session/deep link/incognito | antre | 26 Des 2026 | closed tabs persisten web tanpa incognito, cap terbaru + tab aktif selamat, title kontrol dibuang, landing allowlist persist. Antre: wiring closed+landing app.rs, pin/title renderer, sanitizer shell sama. Menunggu CI hijau |
| Home/feed/trending/subscriptions | antre | 26 Des 2026 | error parsial banner, cache region, retry, paginasi 100; dedupe feedTypes, baris cacat dibuang, premiere ms, merge linear, kredensial rss cache ditolak, overflow tanggal, grouping linear. Menunggu CI hijau commit ini |
| Search/channel/playlist | antre | 26 Des 2026 | cap continuation 16KiB + merge 10000 + halaman 2000, hashtag tile Innertube, thumbnail kredensial ditolak, dedupe halaman pertama. Antre: saran+filter search keputusan bridge vs Invidious. Menunggu CI hijau |
| Watch page (deskripsi/chapter/download menu) | antre | 26 Des 2026 | cap format download, bidi/cap teks, overflow count, URL gate manifest/caption, guard fokus overlay, hideComments + sort Top default + cap Up next 50 terpasang app.rs. Antre: kategori chapter fetch, toggle sort, replies UI. Menunggu CI hijau |
| Player state machine web | antre | 26 Des 2026 | autoplay expiry, hold hitungan bertumpuk + selamat re-arm, seek Ended durasi tak diketahui/live, error bersihkan seeking, cap buffered 1024. Antre: guard relatedTarget fokus overlay misc.rs. Menunggu CI hijau |
| Bridge JS player | selesai | 26 Des 2026 | shakaUrl pin lokal `997b8cdf`, sandbox iframe, PiP/fullscreen event. Antre: trim shakaUrl, embed same-origin, redaksi URL error |
| Playback/caption/quality/live | antre | 26 Des 2026 | stale snapshot dibuang utuh, caption fmt query persis, audio tak menang quality, angka absurd ditolak, live HLS konsisten, cap formats/captions/segments. Antre: verifikasi browser, tombol PiP/fullscreen, menu caption live. Menunggu CI hijau |
| Download web/queue/history | antre | 26 Des 2026 | move via shell, retry guard, renumber `3c722b44`; cap carrier/log/ekstensi, resume terminal jujur, history dedupe terbaru + cap + linear, status bulk milik snapshot shell. Menunggu CI hijau commit ini |
| Comments/community/post | antre | 26 Des 2026 | Route Post, strip_post_html linear + close-tag delimiter, bidi/control dibuang, cap teks/count fallback/authority gambar/token, dedupe+cap 2000 post. Antre: wiring replies UI, sort Top, hideComments di Watch, cap continuation data.rs. Menunggu CI hijau |
| Platform eksternal web | antre | 26 Des 2026 | href/gambar https tanpa kredensial, HLS Bilibili host publik, dedupe linear, cap paginasi; cap body fetch_text 16MiB dua lapis, frame chat Twitch cap 256KiB batas baris, cursor SoundCloud offset nol/duplikat/kepanjangan ditolak. Antre wiring data.rs: cursor sama persis halaman berjalan. Menunggu CI hijau |
| Settings/sync/pairing web UI | antre | 26 Des 2026 | Cancel Pairing revoke sesi server, guard double-fire, cap nama perangkat/kode, status sync tanpa kredensial, prompt deletion-decision, landing route allowlist. Antre: wiring sync_deletion+landing app.rs. Menunggu CI hijau |
| Settings export/sanitizer kredensial | selesai | 26 Des 2026 | protocol-relative, satu sanitizer `945c69b5`, panel kredensial `2be3a754`, generic rows `11241b90` |
| Import/export backup (storage) | selesai | 26 Des 2026 | dedupe linear, Takeout tanggal, OPML body `11241b90`, offset digit + OPML linear `89473ed3`. Antre: wiring UI, implementasi ganda core/storage |
| Storage/persist/quota | antre | 26 Des 2026 | Trim lengket + banner, Failed retry, cap decode, CAS cek ulang+verifikasi, storage terblokir Failed, debounce save 500ms + flush page-hide terpasang app.rs, cap settings/profil, anak yatim/cap anak-meta/busy_timeout storage. Antre: CAS atomik Web Locks, verifikasi browser flush. Menunggu CI hijau |
| Core data/tanggal/normalizer | selesai | 26 Des 2026 | date_timestamp validasi, feed-cache cap, history dedupe. Antre: normalizer ganda, seen marks uncapped |
| Core/net RSS | selesai | 26 Des 2026 | batas parser core `e9b523ac`; batas parser net shell (kedalaman 32, entri 1000, atribut 64/64KiB, teks terbaca 16KiB) + decode_entities linear core/platform. Pola sama di luar wilayah dicatat pekerja: cast_manifest_rewrite, new_upload_notifications, bilibili, dailymotion, opml |
| Proxy/Invidious fetch | selesai | 26 Des 2026 | komponen proxy `29edfd43`, kredensial tidak escape path `5e7ea379`; double-encoded dot-segment `%252e` ditolak semua kedalaman, userinfo stream URL tidak bocor ke `host=`, id api_call di-encode satu segmen |
| Innertube/SABR/PO token core+net | antre | 26 Des 2026 | transport timeout/cap request-respons/header-safe/base-url https-loopback, parser cap formats/caption/thumbnail/search, budget timeline DASH 200k, timeout segmen, host interpreter label sah, error BotGuard tanpa URL/body, caption box try_from; header Capacitor SABR allowlist (Cookie/Authorization/smuggle/CRLF/oversize/duplikat dibuang), PO token kosong/blank/oversize=None, token Innertube cap 16KiB body+URL, attestation timeout 0=default 10dtk clamp 30dtk, proxy kosong terverifikasi Context7 ureq 3. Menunggu CI hijau |
| Shell gerbang jendela perintah Tauri | antre | 26 Des 2026 | 79 perintah bergerbang require_renderer, sanitizer tab shell paritas web: closed terbaru, aktif selamat cap, title kontrol dibuang. Menunggu CI shell hijau |
| Shell pairing/single-instance/updater | antre | 26 Des 2026 | invite approved tanpa akun pengklaim ditolak tanpa consume, cap encoded kredensial approver. Antre keputusan Zan: plugin vs token, updater, cancel DELETE, Retry-After. Menunggu CI hijau |
| Shell download/cast/tray | antre | 26 Des 2026 | race deadline cast power-save, tray Quit cleanup inhibitor, kredensial proxy hanya endpoint sama; RunEvent::Exit cleanup inhibitor idempoten+lock poisoned pulih, error cast_power_save_sync terlog. Antre: SSRF download keputusan Zan, start_inhibitor try_wait dini, cast_stop/start lock, TOCTOU rename, thread spawn panic. Menunggu CI hijau |
| Shell yt-dlp/context menu | selesai | 26 Des 2026 | deny flag berbahaya, gerbang context menu renderer, cap 32GiB. Antre: simulate/dump family |
| Live chat/Twitch/notes/stats | antre | 26 Des 2026 | Twitch CLEARMSG/CLEARCHAT diterapkan, Live hanya sesudah JOIN ack, login invalid Unavailable, reconnect backoff+generation, chat keyed For; notes URL http(s) aman, timestamp route encode; stats tanggal ketat+saturating; helper live chat YouTube (dedupe/cap 150/removal), buat notes, catat stats siap wiring; cap stats channel/video, notes 10k, Twitch frame/field. Antre wiring: fetch continuation+panel live chat, tombol notes, pemanggil stats di app.rs/data.rs. Menunggu CI hijau |
| CSS/layout mobile+desktop | selesai | 26 Des 2026 | `cbd42107` + `89473ed3`. Verifikasi visual browser masih perlu |
| CI/build/deploy | antre | 26 Des 2026 | Workflow Rust hijau penuh run 51919034413, 51925242656, 51928724713, 51932377276, 51936319108, 51940875092, 51946206724. iOS smoke terima watch error state; deadline internal smoke iOS 13mnt/Android 18mnt, pick_device tie deterministik, PNG truncat error bersih+retry, timeout uninstall/log tertangkap, Android session semua file. Gerbang clippy kedua manifest; shell clippy lokal tak bisa, CI memeriksa. Antre: session iOS OSError polling, Android tanpa timeout binary. Menunggu CI hijau |

## Buku catatan peninjau

| Ronde | Rentang | Hasil utama |
|---|---|---|
| 1 | awal pengerasan | yt-dlp -n/-xn, sanitizer 4 kunci URL, tanda zona stats |
| 2 | sesudah ronde 1 | gerbang context menu, rssHubInstance sanitizer |
| 3 | sesudah ronde 2 | --force-overwrites prefix, cfg gate, test 6 kunci |
| 4-6 | autoplay/feed/dll | autoplay expiry tertunda, test autoplay 10 lolos |
| 7 | `3f83bc1f..3c722b44` | kredensial generic rows (diperbaiki `11241b90`), RSS net, decode_entities |
| 8 | `3c722b44..997b8cdf` | hold autoplay bool, trim shakaUrl, label chrome |
| 9 | `11241b90`, `cbd42107` | offset Takeout kolon ganda, OPML kuadratik, safe-area atas (diperbaiki `89473ed3`) |
| 10 | titik `cbd42107` | perintah Tauri tanpa gerbang jendela mint, injeksi renderer ke non-renderer |
| 11 | sesudah `89473ed3` | dihentikan 26 Des 2026 09.25 MYT, peninjau pindah ke yt asli |

## Cara memperbarui

Koordinator mengedit tabel ini dalam commit yang sama dengan perbaikan
wilayah itu, atau commit peta tersendiri bila audit selesai tanpa
perbaikan. Jangan hapus baris wilayah; ubah status dan catatannya.
