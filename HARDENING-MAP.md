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
10. Aturan 2 ronde (keputusan Zan 27 Des 2026 16.29 MYT):
    wilayah dianggap `selesai` sesudah 2 ronde perbaikan di
    wilayah itu, bukan menunggu tanpa sisa. Sisa temuan kecil
    dicatat saja dan tidak menghalangi selesai. Gerbang CI
    aturan 9 tetap berlaku untuk commit terakhir wilayah.
    Pengecualian (Zan 27 Des 2026 16.31 MYT): penyebab email
    run failed CI tetap diperbaiki sampai workflow hijau;
    itu menghalangi berhenti. Hitung ulang 27 Des 2026:
    semua 27 wilayah sudah 2 ronde perbaikan atau lebih
    (catatan ronde di tabel ini plus ronde awal sebelum
    catatan per ronde ditambahkan, misalnya Watch, Player,
    Playback, Comments, dan Live chat), workflow Rust run
    52080376745 hijau pada remote 5420a511, jadi peta 100%
    dan pengerasan berhenti total. Jangan buat ronde baru.

Status: `belum` belum disentuh, `jalan` sedang dikerjakan,
`selesai` sudah dikeraskan (tanggal = audit terakhir),
`antre` sudah diaudit, perbaikan menunggu.

## Peta wilayah

| Wilayah | Status | Terakhir | Penemuan / commit |
|---|---|---|---|
| UI/nav/menu/rail/target sentuh | selesai | 26 Des 2026 | menu eksklusif, rail fit, 44px, chip mask; flyout Platform lain fixed + safe-area + fokus `cbd42107`, safe-area atas `89473ed3` |
| i18n/locale/tema/a11y | selesai | 26 Des 2026 | fallback regional, katalog kosong dilewati, BCP47, RTL, cap YAML; generasi fetch locale + fetch paralel slot. Antre: verifikasi visual. Menunggu CI hijau | 27 Des 2026: kunci banner Tab Session Save/Load/Clear Failed di en-US+id, tes locale diperbarui; antre CI. Sisa: katalog AI locale lain bila patuh AGENTS.md. | 27 Des 2026: 3 kunci Tab Session Failed ke 50 katalog AI locale, cleanup 0 dihapus; antre CI. Sisa: de-DE manusia belum, 107 kunci lain per locale belum tercakup katalog AI (5.351 entri). | 27 Des 2026: 3 kunci Tab Session Failed masuk de-DE; antre CI. Sisa: kunci Global lain belum ada di de-DE, 107 kunci katalog AI. | 27 Des 2026: Global de-DE lengkap 43/43, batch 1 katalog AI 25 kunci x 50 locale; antre CI. Sisa: de-DE luar Global 146 kunci, katalog AI 82 kunci. | 27 Des 2026: Player de-DE 37 kunci, batch 2 katalog AI 25 kunci; antre CI. Sisa: de-DE 109 kunci, katalog AI 57 kunci. | 27 Des 2026: Video+Platforms de-DE 33 kunci, batch 3 katalog AI 25 kunci; antre CI. Sisa: de-DE 73 kunci, katalog AI 32 kunci. | 27 Des 2026: de-DE lengkap 0 kunci hilang, batch terakhir katalog AI 32 kunci validate bersih; antre CI. Sisa: 37 kunci ekstra lama de-DE, mismatch placeholder Backup separate profile data. | | 27 Des 2026: 37 kunci ekstra mati de-DE dihapus, placeholder {count} diperbaiki, de-DE=en-US 4.837 kunci 0 hilang/ekstra/mismatch; antre CI. Sisa: 4 kunci banner shell-action baru di app.rs belum locale. | 27 Des 2026: 4 kunci banner shell-action masuk en-US/id/de-DE + 50 katalog AI, cleanup 0, validate 51 bersih; antre CI. Sisa: kunci Global.Tab Limit Reached baru. | 27 Des 2026: Global.Tab Limit Reached {count} masuk en-US/id/de-DE + 50 katalog AI, cleanup 0, validate 51 bersih, en-US=de-DE 4.842 kunci; antre CI. | 27 Des 2026 app.rs: fetch locale streaming cap 4MiB persis parser, chunk lewat cap ditolak sebelum salin, fallback text() tanpa stream; antre CI. Sisa: fetch_body JSON/RSS materialisasi utuh.
| Tab/session/deep link/incognito | selesai | 26 Des 2026 | closed persisten, landing allowlist, pin/title dipertahankan, toggle pin UI tepi blok pinned. Antre: verifikasi visual startup. Menunggu CI hijau | 27 Des 2026: core history_options saturating (index>length tidak underflow), deep link port 0000 valid paritas URL.parse; antre CI. | 27 Des 2026 app.rs: gagal simpan sesi shell tampil banner, ack deep link tidak membuang link kedua, query header cap 512 byte; antre CI. Sisa: tab_session_load/clear startup diam, string banner locale. | 27 Des 2026 app.rs: invoke load/clear sesi yang reject tampil banner terpisah, Ok(null) bukan error; antre CI. Sisa: API shell tab_session_load masih Option (korup diam), reopen_closed_tab diam, save sesudah load gagal bisa menimpa. | 27 Des 2026: tab_session_load shell Result<Option> (korup/gagal baca Err, tidak ada sesi Ok(None)), reopen_closed_tab Err tampil banner; antre CI. Sisa: save sesudah load gagal keputusan Zan. | 27 Des 2026: core tabs_store overflow indeks ekstrem saturasi (history_options, clamped, next/previous); antre CI. | 27 Des 2026: file sesi window-N dihapus saat Destroyed, save/presentation antre sesudah hancur ditolak; antre CI. Sisa: clear/load antre claim, file yatim lama/tmp. | 27 Des 2026: clear/load antre sesudah Destroyed ditolak tanpa claim; antre CI. Sisa: sync_deletion_resolve dan deliver pending balapan destroy. | | 27 Des 2026 app.rs: tab di cap 200 tampil banner Tab Limit Reached di semua jalur buka/reopen, stack tidak ter-pop; seq per-jenis banner shell-action menolak balasan basi; antre CI. Sisa: reopen stack incognito/unknown-hash pop tidak tersimpan, merge di cap memangkas diam. | 27 Des 2026 app.rs: stack reopen incognito/unknown-hash ter-pop tersimpan, merge reopen/RestoreSession terpangkas cap tampil banner Tab Limit; antre CI. Sisa: merge startup terpangkas tanpa banner keputusan.
| Home/feed/trending/subscriptions | selesai | 27 Des 2026 | dedupe trim ID/author, banner RSS cap/dedupe, feed cap 10000, tab Trending arrow+aria. Menunggu CI hijau | | 27 Des 2026 home.rs: label grup channel dibersihkan+cap, author_id raksasa/kontrol dibuang utuh, banner error shell cap, dedupe RSS HashSet, error rekomendasi tampil di atas kartu lama; antre CI.
| Search/channel/playlist | selesai | 27 Des 2026 | cap continuation/merge, thumbnail digerbang, cover playlist array, hashtag parse, dedupe HashSet. Antre: saran+filter keputusan Zan, gerbang model/library thumbnail. Menunggu CI hijau | | 27 Des 2026 misc/model/extra: daftar instance cap 1.000 dedupe HashSet, teks/ID/angka model dibersihkan+cap, injeksi CSS warna profil dan href commit About ditutup; antre CI. Sisa: teks search/channel/playlist misc, daftar search/playlist, parser profil data.rs.
| Watch page (deskripsi/chapter/download menu) | selesai | 26 Des 2026 | cap format download, bidi/cap teks, URL gate; chapter SponsorBlock fetch wiring app.rs stamp video+setting. Menunggu CI hijau |
| Player state machine web | selesai | 26 Des 2026 | autoplay expiry, hold bertumpuk, seek Ended, error; guard relatedTarget fokus overlay berpasangan hold. Menunggu CI hijau |
| Bridge JS player | selesai | 26 Des 2026 | shakaUrl pin lokal `997b8cdf`, sandbox iframe, PiP/fullscreen event. Antre: trim shakaUrl, embed same-origin, redaksi URL error |
| Playback/caption/quality/live | selesai | 26 Des 2026 | stale snapshot dibuang, trim shaka, guard embed, tombol PiP/fullscreen probe dukungan, menu caption live hanya in-manifest. Antre: verifikasi browser. Menunggu CI hijau |
| Download web/queue/history | selesai | 26 Des 2026 | delegasi core, interrupted paritas, konsumen watchQueue + reorder/clear. Antre: duplikat core/storage keputusan. Menunggu CI hijau | | 27 Des 2026 library.rs: thumbnail channel digerbang https tanpa kredensial, teks/ID/daftar dicap, dedupe trim; antre CI.
| Comments/community/post | selesai | 26 Des 2026 | strip HTML linear, cap teks/count/token, continuation guard, error null bukan error; replies UI+toggle sort Top/Newest wiring app.rs, error-null di semua jalur fetch app.rs. Antre: verifikasi visual replies. Menunggu CI hijau |
| Platform eksternal web | selesai | 27 Des 2026 | SoundCloud plain web lewat relay same-origin `yt-uji-soundcloud-relay` (api-v2 tanpa CORS, laporan Zan 27 Des 18.38 MYT);  href/gambar https, HLS host publik, cap fetch/frame, cursor SoundCloud berulang+sama persis mengakhiri paging. Menunggu CI hijau | | 27 Des 2026 external.rs: teks tampilan dibersihkan kontrol/bidi + cap per field, daftar parser cap 10.000 sebelum sort/mount; antre CI. Sisa: id href tak tercap, fetch_text materialisasi sebelum cap, teks shell mentah. | 27 Des 2026 external.rs: cap platform 64/id 512/URL 8192, teks shell sign-in/akun dibersihkan+cap, emote bidi ditolak, fetch_text streaming cap 16MiB sebelum materialisasi; antre CI.
| Settings/sync/pairing web UI | selesai | 26 Des 2026 | Cancel Pairing revoke, guard double-fire, cap nama/kode; sync_deletion prompt renderer + lawan shell (perintah resolve bergerbang, keputusan persisten, seam deliver). Antre: mesin merge sync shell itu sendiri. Menunggu CI hijau | | 27 Des 2026 app.rs sapu callback diam: banner gagal sync-deletion/tray/download-list, save pending-watch terhubung status, fake-success download non-bool ditolak, promise/channel search/bridge player macet disettle, log kegagalan shell/listener/fetch; antre CI. Sisa keputusan Zan: saran pencarian, enableTimestampNotes, notes incognito, deep link incognito, save sesudah load gagal.
| Settings export/sanitizer kredensial | selesai | 26 Des 2026 | protocol-relative, satu sanitizer `945c69b5`, panel kredensial `2be3a754`, generic rows `11241b90` |
| Import/export backup (storage) | selesai | 26 Des 2026 | dedupe linear, Takeout tanggal, OPML body `11241b90`, offset digit + OPML linear `89473ed3`. Antre: wiring UI, implementasi ganda core/storage |
| Storage/persist/quota | selesai | 27 Des 2026 | Web Locks CAS, load recheck, banner corrupt preserve, cap simpan core. Antre: verifikasi browser dua tab. Menunggu CI hijau | | 27 Des 2026 audit queue_save: antre satu slot di persist.rs web, bukan crate storage; dokumen effect tanpa pending bisa menimpa snapshot pending-watch, notes/stats hilang bila tab ditutup sebelum merge. Perbaikan app.rs: kedua closure read menghasilkan sinyal terbaru+pending. Antre pekerja web. | 27 Des 2026 app.rs: kedua closure queue_save lazy superset sinyal terbaru+pending saat flush, notes/stats tidak lagi tertimpa effect, anti dobel sesudah merge, tes regresi; antre CI.
| Core data/tanggal/normalizer | selesai | 26 Des 2026 | date_timestamp validasi, feed-cache cap, history dedupe. Antre: normalizer ganda, seen marks uncapped |
| Core/net RSS | selesai | 26 Des 2026 | batas parser core `e9b523ac`; batas parser net shell (kedalaman 32, entri 1000, atribut 64/64KiB, teks terbaca 16KiB) + decode_entities linear core/platform. Pola sama di luar wilayah dicatat pekerja: cast_manifest_rewrite, new_upload_notifications, bilibili, dailymotion, opml |
| Proxy/Invidious fetch | selesai | 26 Des 2026 | komponen proxy `29edfd43`, kredensial tidak escape path `5e7ea379`; double-encoded dot-segment `%252e` ditolak semua kedalaman, userinfo stream URL tidak bocor ke `host=`, id api_call di-encode satu segmen | | 27 Des 2026 app.rs fetch_body streaming cap JSON 8MiB/RSS 2MiB sebelum materialisasi; antre CI. Sisa: fetch_post_json Innertube POST tanpa cap. | 27 Des 2026 app.rs fetch_post_json streaming cap 8MiB; antre CI.
| Innertube/SABR/PO token core+net | selesai | 27 Des 2026 | header allowlist, token cap, field string cap 64KiB, base-url ketat, Debug teredaksi, cap manifest/live. Antre catatan sapu ulang. Menunggu CI hijau | | 27 Des 2026 net: PO token hanya ditempel URL https host googlevideo/youtube/nocookie tanpa userinfo/port asing, URL server lain kembali tanpa pot; antre CI. Sisa: Debug belum teredaksi penuh, error transport bisa membocorkan key, field hand-built tak tercap. | 27 Des 2026 net: error transport label tetap tanpa teks ureq/URL key, api_error string cap 64KiB, Debug visitor/continuation/URL/cipher/manifest/caption/http teredaksi; antre CI. Sisa: Debug/Display invidious, scrub key pesan server. | 27 Des 2026 net invidious: Debug/Display teredaksi, Display instance hanya origin tanpa userinfo/path/query, cause tidak dicetak, SearchResults hanya panjang; antre CI. | 27 Des 2026 innertube: validate field hand-built clientVersion/hl/gl/videoId/query/client_name sebelum transport, InvalidRequest tanpa echo nilai; antre CI. Sisa: body() manual post_json langsung. | 27 Des 2026 shell innertube_fetch: validate videoId /player, query /search, hl/gl context sebelum post_json, error tanpa echo nilai; antre CI. Sisa field browseId/params/visitorData/poToken cap total saja. | 27 Des 2026 shell: browseId/params/visitorData/poToken/signatureTimestamp/clientName divalidasi per field; antre CI.
| Shell gerbang jendela perintah Tauri | selesai | 27 Des 2026 | 80 perintah bergerbang, sanitizer tab satu sumber core termasuk restore app.rs, seen marks cap. Menunggu CI hijau | 27 Des 2026: balapan destroy pending deep-link/sync-deletion ditutup penjaga registry di bawah lock; antre CI. Sisa: requeue overwrite prompt baru, hapus sesudah emit gagal. | 27 Des 2026: requeue sync-deletion tidak menimpa prompt baru, hapus pending hanya bila prompt sama; antre CI. | | 27 Des 2026: prompt sync-deletion beridentitas generasi monoton, cleanup emit gagal dan requeue tidak menyentuh prompt identik yang lebih baru/sudah diputuskan; antre CI. | 27 Des 2026: resolve sync-deletion memegang lock pending selama take+tulis+rename (keputusan basi tidak menimpa baru), deliver confirm sesudah emit menolak slot yang dibuang Destroyed; antre CI. Sisa: pending yatim bila listener belum terdaftar/reload, emit label pakai ulang teori. | 27 Des 2026: seam sync_deletion_reemit, renderer minta emit ulang sesudah listener terdaftar, prompt yatim reload tampil, duplikat ditolak, taken tidak dihidupkan; antre CI.
| Shell pairing/single-instance/updater | selesai | 26 Des 2026 | invite approved tanpa akun pengklaim ditolak tanpa consume, cap encoded kredensial approver. Antre keputusan Zan: plugin vs token, updater, cancel DELETE, Retry-After. Menunggu CI hijau | 27 Des 2026 sapu: koneksi handoff melebihi cap dijawab OK (tidak duplikat), accept gagal jeda 100ms, spawn listener/koneksi Builder; manifest verify cap/timeout encrypted-sync; salinan rahasia di-wipe di banyak jalur pairing; antre CI. Sisa: capped_launch_args break/slot, poll recipient tanpa batas expiry, claim yatim, wipe sisa, versi header 0.1.0, handle ke jendela main saja. | 27 Des 2026: capped_launch_args argumen dibuang tidak menghabiskan slot, pemindaian lanjut, deep link kecil sesudah argumen besar tetap terkirim; antre CI. | 27 Des 2026: expiry pairing ditegakkan di status/action dan titik restore (recipient/inviter/approver/receiver-confirm), rahasia flow kedaluwarsa di-wipe, laporan expired jujur; antre CI. Sisa: tanpa timer latar, expiry dipercaya server tanpa cap lokal. | 27 Des 2026: respons approve 2xx divalidasi bentuknya, claim ambigu jadi UncertainClaim (retry claim, 409 dilaporkan yatim jujur), approve ambigu ditandai; antre CI. Sisa: bentuk approve server live belum terkonfirmasi, claim yatim mendarat tidak bisa di-approve. | 27 Des 2026: wipe envelope/dokumen terdekripsi, salinan Busy, URL proxy; body GET/DELETE transport ditolak; antre CI. Sisa wipe pra-begin dan Value manifest/claim. | 27 Des 2026: wipe pra-begin approver/recipient/invite dan Value manifest/claim/consume; handoff single-instance ke renderer tertua bila main hancur; antre CI. Sisa: wipe pasca-begin, deliver_os_deep_link macOS, pending_deep_links basi. | 27 Des 2026: wipe pasca-begin approver/recipient dan Value health/create/get/approve/cancel; deep link OS macOS ke renderer tertua, pending label hancur dibersihkan; antre CI. Sisa wipe: busy encrypted_device_info, code invite sukses, encrypted_payload drop, seal username/verification, encrypt_device_info. | 27 Des 2026: wipe pairing terakhir (busy, code invite, encrypted_payload drop, seal, encrypt_device_info); presentation+claimed dibersihkan saat Destroyed; antre CI. Sisa: file sesi window-N basi di disk, perintah antre sesudah Destroyed. |
| Shell download/cast/tray | selesai | 26 Des 2026 | race cast power-save, RunEvent Exit cleanup, inhibitor polling 200ms, cast lock poisoned pulih+Stop ke host asli, rename TOCTOU klaim atomik, thread spawn gagal jadi error. Antre: SSRF download keputusan Zan. Menunggu CI hijau | 27 Des 2026 sapu: interim 1xx dilewati, body berkoding ditolak, http_request truncated error, cancel sesudah chunk terakhir dihormati, spawn proxy/mux Builder; lock cast poisoned pulih + starting basi dibersihkan; tray hide/show gagal mark dipulihkan, set_visible gagal dicatat; title kontrol DLNA ditolak, mime cap 256; antre CI. Sisa: download 2xx selain 200 keputusan paritas, tray with_inner poisoned, DLNA scope spawn. | 27 Des 2026: tray with_inner poisoned pulih (closure tidak menyentuh inhibitor/power_holders, power-save tetap menolak), tes poison; antre CI. Sisa: lock signature menu tray poisoned. | 27 Des 2026: lock signature menu tray poisoned pulih, menu tidak rebuild tiap refresh selamanya; antre CI. | 27 Des 2026: fetch deskripsi DLNA spawn Builder, gagal spawn error jelas bukan panic scope, wiring lib.rs; antre CI. | | 27 Des 2026: resume saat pausing kini CONT bagian yang sudah di-STOP pause, registrasi pid+STOP worker di bawah lock pids; sebelumnya proses bisa tetap stopped berstatus downloading (tes claimed pause timeout CI).
| Shell yt-dlp/context menu | selesai | 26 Des 2026 | deny flag berbahaya, gerbang context menu renderer, cap 32GiB. Antre: simulate/dump family |
| Live chat/Twitch/notes/stats | selesai | 27 Des 2026 | panel live+replay wiring, allowlist shell, notes/stats. Antre: verifikasi browser/Tauri. Menunggu CI hijau |
| CSS/layout mobile+desktop | selesai | 26 Des 2026 | `cbd42107` + `89473ed3`. Verifikasi visual browser masih perlu |
| CI/build/deploy | selesai | 26 Des 2026 | deadline smoke, PNG truncat, session iOS OSError polling aman, Android fallback timeout python. Menunggu CI hijau | | 27 Des 2026: tes for_each_concurrently settle tetap 50ms bisa panik di runner sibuk lalu scope join menggantung sampai timeout job 15 menit; diganti wait_for_started deadline 30 detik. Shell fmt manifest terpisah wajib dicek sebelum push. | 27 Des 2026 rust.yml: upload artifact hanya bila langkah build jalan (kegagalan asli tidak ditambah kegagalan upload), metrics smoke di-seed, ringkasan status sadar-event iOS manual; antre CI. Sisa pola sama android-tests/e2e/ios/tvos. | 27 Des 2026: pola outcome produser diterapkan android-tests/e2e/ios/tvos, bukti kosong dari produser jalan tetap gagal; antre CI. Sisa: redaksi proxy ios jalan walau tes tidak jalan. | 27 Des 2026 ios.yml: redaksi proxy digerbang outcome simulator-tests, tes tidak jalan tidak jadi kegagalan kedua; antre CI.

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
