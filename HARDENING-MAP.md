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
| i18n/locale/tema/a11y | antre | 26 Des 2026 | lang/dir RTL, locale system navigator.languages, skip link, tema OS; 106 kunci hilang masuk en-US+id 0 tersisa, AI completions 51 locale terbaca, languagechange reload, forced-colors. Antre: locale lain Inggris untuk kunci baru, fetch berurutan, verifikasi visual |
| Tab/session/deep link/incognito | antre | 26 Des 2026 | incognito pushState netral, restore merge dedupe hanya startup, deep-link cap+ack selalu, loadLandingPage pertahankan tab, cap 200/50, aria roving. Antre: pin/title persist, closed persist, landingPage konsumsi; selesai lagi sesudah CI hijau |
| Home/feed/trending/subscriptions | antre | 26 Des 2026 | error parsial banner, cache region, retry, paginasi 100; dedupe feedTypes, baris cacat dibuang, premiere ms, merge linear, kredensial rss cache ditolak, overflow tanggal, grouping linear. Menunggu CI hijau commit ini |
| Search/channel/playlist | antre | 26 Des 2026 | pagination search lokal by continuation Innertube, playlist hal.2+ normalisasi + fetchedRows, tab releases/shows/podcasts/courses + alias streams/posts, hashtag search tampil, subscribe simpan nama/handle/thumbnail, count negatif difilter, dedupe channel-search. Antre: saran+filter search (keputusan bridge vs Invidious-only), hashtag renderer Innertube |
| Watch page (deskripsi/chapter/download menu) | antre | 26 Des 2026 | dedupe itag global, skor tuple anti-overflow, label/nama file sanitasi bidi+cap+reserved, instance valid http(s) tanpa kredensial, chapter invalid dibuang + fallback past-duration, gerbang consent SponsorBlock/DeArrow tertanam, deskripsi trim. Antre: kategori chapter ke fetch, cap baris format download |
| Player state machine web | antre | 26 Des 2026 | autoplay expiry, hold hitungan bertumpuk + selamat re-arm, seek Ended durasi tak diketahui/live, error bersihkan seeking, cap buffered 1024. Antre: guard relatedTarget fokus overlay misc.rs. Menunggu CI hijau |
| Bridge JS player | selesai | 26 Des 2026 | shakaUrl pin lokal `997b8cdf`, sandbox iframe, PiP/fullscreen event. Antre: trim shakaUrl, embed same-origin, redaksi URL error |
| Playback/caption/quality/live | antre | 26 Des 2026 | cleanup keluar watch + Stop bridge, caption SABR/Invidious/direct hidup, live HLS dulu + mime_type, quality dimensi/fps/HDR, manifest unsupported fallback, mount gagal Error, seek clamp DVR, PiP/fullscreen bridge. Antre: verifikasi browser sungguhan, tombol UI PiP/fullscreen, menu caption live 387 |
| Download web/queue/history | antre | 26 Des 2026 | move via shell, retry guard, renumber `3c722b44`; cap carrier/log/ekstensi, resume terminal jujur, history dedupe terbaru + cap + linear, status bulk milik snapshot shell. Menunggu CI hijau commit ini |
| Comments/community/post | antre | 26 Des 2026 | Route Post, strip_post_html linear + close-tag delimiter, bidi/control dibuang, cap teks/count fallback/authority gambar/token, dedupe+cap 2000 post. Antre: wiring replies UI, sort Top, hideComments di Watch, cap continuation data.rs. Menunggu CI hijau |
| Platform eksternal web | antre | 26 Des 2026 | tanggal delegate, reward image, client_id; href/gambar https tanpa kredensial, HLS Bilibili host publik, dedupe linear, cap pagination/query, sort undated terakhir. Antre: cap body fetch_text + frame chat Twitch, cursor SoundCloud berulang. Menunggu CI hijau |
| Settings/sync/pairing web UI | antre | 26 Des 2026 | panel sync dapat konfigurasi server, skala defaultVolume fraksi, cap impor 4MiB+dedupe, impor 558 kunci dikenal, ekspor tanpa carrier internal, secret pairing dibersihkan+cap 4096, Dismiss kode Created. Antre: status sync UI, deletion-decision, revoke shell, landingPage konsumsi |
| Settings export/sanitizer kredensial | selesai | 26 Des 2026 | protocol-relative, satu sanitizer `945c69b5`, panel kredensial `2be3a754`, generic rows `11241b90` |
| Import/export backup (storage) | selesai | 26 Des 2026 | dedupe linear, Takeout tanggal, OPML body `11241b90`, offset digit + OPML linear `89473ed3`. Antre: wiring UI, implementasi ganda core/storage |
| Storage/persist/quota | antre | 26 Des 2026 | Trim lengket + banner, Failed retry, cap decode, CAS cek ulang+verifikasi, storage terblokir Failed, debounce save 500ms + flush page-hide terpasang app.rs, cap settings/profil, anak yatim/cap anak-meta/busy_timeout storage. Antre: CAS atomik Web Locks, verifikasi browser flush. Menunggu CI hijau |
| Core data/tanggal/normalizer | selesai | 26 Des 2026 | date_timestamp validasi, feed-cache cap, history dedupe. Antre: normalizer ganda, seen marks uncapped |
| Core/net RSS | selesai | 26 Des 2026 | batas parser core `e9b523ac`; batas parser net shell (kedalaman 32, entri 1000, atribut 64/64KiB, teks terbaca 16KiB) + decode_entities linear core/platform. Pola sama di luar wilayah dicatat pekerja: cast_manifest_rewrite, new_upload_notifications, bilibili, dailymotion, opml |
| Proxy/Invidious fetch | selesai | 26 Des 2026 | komponen proxy `29edfd43`, kredensial tidak escape path `5e7ea379`; double-encoded dot-segment `%252e` ditolak semua kedalaman, userinfo stream URL tidak bocor ke `host=`, id api_call di-encode satu segmen |
| Innertube/SABR/PO token core+net | antre | 26 Des 2026 | transport timeout/cap request-respons/header-safe/base-url https-loopback, parser cap formats/caption/thumbnail/search, budget timeline DASH 200k, timeout segmen, host interpreter label sah, error BotGuard tanpa URL/body, caption box try_from. Antre: proxy kosong PO token, header Capacitor SABR |
| Shell gerbang jendela perintah Tauri | antre | 26 Des 2026 | 19 perintah tanpa gerbang + 3 setengah bergerbang kini require_renderer kanonis, inventory test 79 perintah, injeksi renderer + window-state + window_list difilter label renderer. Menunggu CI shell hijau (kompilasi lokal tak bisa) sebelum selesai |
| Shell pairing/single-instance/updater | antre | 26 Des 2026 | AES-GCM crate, pairing proxy fail-closed+socks5h, Busy panic-safe, wipe rata; single-instance thread-per-connection cap 16 deadline 2s antre pra-setup args_os lossy cap arg. Antre keputusan Zan: plugin vs token, updater hapus vs penuh, cancel DELETE, Retry-After |
| Shell download/cast/tray | antre | 26 Des 2026 | cast stop saat Starting membatalkan start antar aksi SOAP, discovery DLNA satu ronde paralel budget 3s, SOAP budget pendek, http_request_timeout budget utuh, decode_xml_text linear window entity. Antre: tray quit cleanup, SSRF download keputusan Zan |
| Shell yt-dlp/context menu | selesai | 26 Des 2026 | deny flag berbahaya, gerbang context menu renderer, cap 32GiB. Antre: simulate/dump family |
| Live chat/Twitch/notes/stats | antre | 26 Des 2026 | Twitch CLEARMSG/CLEARCHAT diterapkan, Live hanya sesudah JOIN ack, login invalid Unavailable, reconnect backoff+generation, chat keyed For; notes URL http(s) aman, timestamp route encode; stats tanggal ketat+saturating. Antre: live chat YouTube, buat notes, catat stats |
| CSS/layout mobile+desktop | selesai | 26 Des 2026 | `cbd42107` + `89473ed3`. Verifikasi visual browser masih perlu |
| CI/build/deploy | antre | 26 Des 2026 | Workflow Rust hijau penuh run 51919034413 commit remote 7415875c (rust/web/tvos/android/shell Ubuntu+Windows/status, iOS skipped). Gerbang: clippy kedua manifest sebelum push; shell clippy lokal tak bisa (rustc pin 1.85, GTK tak ada) jadi CI yang memeriksa shell |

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
