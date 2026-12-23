# Progres FigCraft Bidtech

Catatan kerja untuk melanjutkan dari mana saja. Rencana: [rencana-hosting.md](rencana-hosting.md).

**Cara melanjutkan setelah terputus:** baca berkas ini, `git log --oneline`, dan `git status`, lalu lanjutkan dari "Sedang dikerjakan".

## Aturan kerja (dari operator, 2026-12-08)

- Fase 0 sampai 3. Commit langsung ke `main` lokal, **tanpa push**.
- Tidak menyentuh server kantor, secret asli, atau GitHub.
- Tes memakai Docker lokal (domain `figcraft.localhost`).

## Lingkungan

- Windows 11, Docker Desktop 29.9.2 (VM Linux: 12 CPU, sekitar 6 GB RAM).
- **Rust tidak terpasang di Windows.** Semua perintah `cargo` dijalankan di container `rust:1-bookworm` (rustc 1.100.1).

## Sedang dikerjakan

**Rencana aktif:** [rencana-berikutnya.md](rencana-berikutnya.md) (sinkron upstream 0.21 dan evaluasi MCP kedua, disetujui operator 2026-12-22). Checklist di bawah ini adalah rencana sebelumnya yang sudah selesai.

- [x] S1 (2026-12-22): upstream 0.21 sampai sebelum bump craft-libs digabung ke `main` dan dideploy; rincian di rencana.
- [x] S2 (2026-12-23): sisa upstream (bump craft-libs, egui, winit; sampai `f684d94e3`) digabung ke `main`; rincian di rencana.
- [x] F1, F2 (2026-12-22): screenshot transparan, petunjuk saat menulis ke folder, pewarnaan ulang ikon, `anchor` di `node.set`; referensi batch ke `ids` tunggal, bentuk hasil, `dryRun`.
- [x] F3 (2026-12-23): layer lewat nama atau jalur (`node.resolve`), `find_nodes {allPages}`, jawaban perubahan menyebut layer yang diubah.
- [x] F4 (2026-12-23): `design.lint` dan aturan teks terpotong, layer keluar layar, font hilang.
- [x] F6 (2026-12-23): clipboard agen bertahan antar `open_file`; tempel di file lain membawa gambar dan komponen yang ikut disalin.
- [x] F7 (2026-12-23): `mockup.place` menaruh layar di perangkat (iPhone, Android, iPad, MacBook, desktop) sebagai komponen dengan slot layar.
- [x] F8 (2026-12-23): tool `ping`, sesi agen berlanjut setelah portal restart (file terakhir disimpan di database), `Retry-After` saat server penuh.
- [x] F5 (2026-12-23): `export_link {public: true}`: link ekspor yang bisa dibuka siapa pun yang memegangnya selama 24 jam.
- [x] S3 (2026-12-23): dokumentasi sinkron: upstream yang diserap dan pengecualian baru dicatat di `packaging/bidtech/README.md`.
- [x] S4 (2026-12-23): sinkron upstream kedua sampai `8a5c462f8` (105 commit): aturan audit `layout.text-outside`/`layout.text-overlap` dipadukan dengan `design.lint` tanpa temuan ganda, karakter dari font pengganti di `design.lint`.


**Link prototipe HTML dan brief desain gabungan** (disetujui operator 2026-12-13). Rincian, ukuran dan keputusan: arsip di bawah ("Arsip: rencana link prototipe HTML dan brief desain").
- [x] 0. Rencana dicatat.
- [x] 1. A0: presenter wasm diperbaiki (scroll 2,5 FPS di link MasterSewa, dialog editor saat memuat). Selesai 2026-12-13 (e309c0597): frame dengan layer fixed/sticky digambar sekali sebagai lapisan, scroll hanya menggeser tekstur. Diukur Playwright di production (MasterSewa): scroll 144 FPS, frame terburuk 7 ms (sebelumnya 2,5 FPS, 715 ms); dialog "Opening as a new file" diganti layar memuat dengan nama halaman dan file. Pra-render target link ditunda: tidak cocok dengan tekstur berlapis, dan pindah layar akan dilayani HTML (A2).
- [x] 2. B4: elicitation yang ditolak turun ke cara bertanya berikutnya, ronde tambahan, asal jawaban. Selesai 2026-12-13: decline/cancel memberi `text` untuk chat (bukan autopilot); pilihan "Lewati" dan "Tanyakan lagi" di setiap cara bertanya; `design_brief {more: true}` (maks. 3 ronde tambahan, migrasi 11 kolom `briefs.extra`); tiap field mencatat `via` (elicitation/form/agent). Tes: unit + `mcp_remote` (decline, more, skip).
- [x] 3. A1–A2: restrukturisasi ekspor HTML, builder di latar belakang dan penyajian di portal dengan cadangan wasm. Selesai 2026-12-13: link `?view=fit` tanpa fitur yang belum didukung disajikan sebagai HTML (dibangun di latar belakang dari setiap perubahan, hanya layar yang berubah digambar ulang); tampilan lain tetap presenter sampai A3. Tes: `a_prototype_link_is_built_as_html_while_people_design_and_falls_back_to_the_player`. Diuji di production (a1df2087f): link `?view=fit` prototipe sederhana tersaji sebagai HTML 9 KB (tanpa wasm), termuat 140–215 ms, gambar dari `/p/{code}/a/…` termuat, klik pindah ke layar kedua.
- [x] 4. B1–B2: `design.system` dan `design.components` di engine, namespace `design.` untuk portal, deteksi page `00 · Design System`. Selesai 2026-12-13: generator dari `crates/agent/src/brief.rs` dipindah ke `crates/engine/src/design/system.rs` (agent in-app memanggil `design.system`); `design.components` membuat button/input/card yang terikat ke variabel Theme dan Sizes, sekali saja; portal membuka `design.`, `readiness.designSystem` membaca page, guidelines dan jumlah komponen; frame lama "Design System" diminta dipindah ke page; contoh di guide diganti dua perintah itu. Tes: `base_components_follow_the_design_system_and_are_made_once`, tes brief portal dan `a_design_brief_outlives_its_session_…` (contoh guide dijalankan dua kali tanpa duplikat). Diuji di production lewat konektor (128ca12cf): `design.system` membuat 76 variabel/style dan page `00 · Design System`, `design.components` membuat button, input dan card bertema teal dari spek. Ditemukan: `design.system` memindahkan agen ke page design system (layar berikutnya akan jatuh ke sana); diperbaiki di langkah 5.
- [x] 5. B3, B5, B6: cakupan brief diperluas, cek isi, siklus cek/review, aturan audit baru, `proto.check`. Selesai 2026-12-13: field baru `features` (inti), `components`, `flows`, `rules`, `usability`, `system`, dan tier lifecycle `built`, `review`, `stages`, `decisions`; jawaban pengisi (`-`, `tbd`, `terserah`, `none`) ditolak kecuali "none" untuk logo/referensi/aturan; `version` brief (migrasi 13) menolak perubahan dari versi lama; `next` berjalan build → check → review → done; aturan audit `layout.overlap`, `instance.default-content`, `token.off-system-spacing`, `token.off-system-size`; perintah `proto.check` (link mati, layar tak terjangkau, buntu, overlay tanpa tutup, varian state yang tak pernah berganti); `design.system` kini kembali ke page semula. Tes: `the_design_systems_own_scale_sample_text_and_overlaps_are_checked`, `a_dead_end_an_unreachable_screen_and_an_overlay_nothing_closes_are_found_until_fixed`, tes brief portal dan `a_design_brief_outlives_its_session_…` (versi basi ditolak, frame bernama halaman terhitung, `proto.check` terbuka untuk agen portal). Simpangan: "none" pada logo/referensi/aturan tidak wajib disertai catatan. Diuji di production (0f70227f7): `terserah` ditolak, deteksi membaca page/guidelines/3 komponen, `proto.check` menemukan varian Button yang tak pernah berganti, aturan baru menemukan 20 temuan — termasuk komponen starter sendiri (padding 11/14, gap 6) dan teks guidelines 14 px; diperbaiki di langkah 6.
- [x] 6. B7: brief terlihat dan bisa dikoreksi di editor. Selesai 2026-12-13: layer dokumen Markdown "Design brief" di page `00 · Design System` (field dengan sumbernya, asumsi, keputusan, temuan cek/review) ditulis ulang tiap brief berubah; hash yang terakhir ditulis disimpan, sehingga baris yang disunting orang (`- **key**: nilai`) diambil sebagai jawabannya (source user, via editor) saat agen membaca brief berikutnya. Juga: `design.components` menaruh spasi kit di grid file (4 atau 8) dan teks guidelines memakai style Body, jadi design system baru lolos cek skalanya sendiri. Tes: `a_line_a_person_edits_comes_back_and_the_rest_reads_as_unchanged`, `a_new_design_system_passes_its_own_scale_checks`, dan `a_design_brief_outlives_its_session_…` (sunting layer → field usability via editor).
- [x] 7. A3–A7 (A3 bagian 1 selesai 2026-12-13: layer fixed/sticky digambar terpisah di atas konten dan dijaga posisinya oleh `runtime/pin.js`, tautan di dalamnya ikut bergerak; layout fill (lebar jendela, jendela yang menggulir) untuk tampilan default link, sehingga portal kini menyajikan `?view=fill` dan `?view=fit` sebagai HTML; tampilan device masih presenter. Tes: `the_fill_layout_…`, `a_sticky_layer_and_its_links_move_together`, tes sharing portal; perilaku skrip diuji di Chromium. A3 bagian 2: teks layar bisa dipilih/dicari — satu span transparan per baris dari `figcraft_text::layout_node`, diukur oleh `runtime/text.js`; teks berputar atau di path tetap gambar. Tes: `a_screens_text_is_there_to_select_line_by_line_over_its_picture`. Catatan CI: commit A3 bagian 1 gagal lint `cognitive_complexity` (CI memakai `-D`); diperbaiki di bagian 2 dengan memecah `prototype_html`. Diuji di production 2026-12-13 (Playwright, link MasterSewa tanpa `?view`): kini HTML 134 KB, dimuat 649 ms, scroll 120 FPS dengan frame terlama 14 ms (sebelumnya 2,5 FPS), 11 layer fixed tetap di atas setelah menggulir, 1.056 span teks bisa dipilih. Ditemukan: build lama (dari sebelum A3) tetap dipakai sampai file berubah, sehingga link masih menyajikan presenter; diperbaiki (f75462b2e): build dari run portal sebelumnya dibuat ulang saat link dibuka. A3 bagian 3 (selesai 2026-12-13): tampilan device sebagai HTML dengan badan perangkat yang sama dengan presenter (geometri bersama `figcraft_doc::device_body`), layar menggulir di dalamnya; `?view=device` dan `&device=…` kini HTML. Tes: `the_device_layout_draws_the_device_round_a_screen_its_frames_scroll_in`, `every_body_lies_within_its_outset_round_the_screen`, tes sharing portal (device default dan iPad mini); tangkapan Chromium untuk iPhone, lanskap, MacBook, iPad dan Desktop. A4 (selesai 2026-12-13): overlay di halaman HTML (`runtime/overlay.js`) — tumpukan, posisi seperti presenter, latar, tutup saat klik di luar, transisi dibalik saat ditutup, Back menutup overlay teratas, pindah layar menutup semuanya, swap mempertahankan posisi. Tes: `overlays_open_over_the_screen_where_they_say_and_close_as_the_player_closes_them`. Container build tidak punya Node, sehingga tes perilaku di sana dilewati; skenario yang sama dijalankan dengan Node di host, dan overlay dicek di Chromium sungguhan (posisi tepat, tanpa error). A5 (selesai 2026-12-13): video di halaman HTML (`runtime/video.js`) — elemen video di atas gambar layar, autoplay/loop/muted sesuai desain, aksi play/pause/mute/skip, pemicu after video ends dan video time; portal melayani Range untuk aset. Tes: `a_video_fill_plays_in_the_page_with_its_options_actions_and_triggers`, `a_range_asks_for_the_bytes_it_names_inside_the_file`; diuji di Chromium lewat ekspor folder: autoplay, pause bertahan, lanjut, dan setelah selesai pindah ke layar tujuan, tanpa error. A6 (selesai 2026-12-13): change to di halaman HTML (`runtime/state.js`) — tiap varian yang bisa dicapai digambar sendiri dengan tautan, teks dan after delay-nya; varian yang menata ulang auto layout menggambar layer di sekitarnya. Tes: `an_instance_that_changes_variant_shows_each_variant_with_its_own_links`; dicek di Chromium: klik bolak-balik (label bergeser saat varian lebih lebar), while hovering kembali saat kursor pergi, after delay 600 ms memudar 300 ms, Enter dari keyboard, tanpa error. A7 bagian 1 (selesai 2026-12-13): smart animate antarlayar sebagai sprite FLIP (`runtime/smart.js`). Tes: `smart_animate_moves_the_layers_that_change_between_screens_as_sprites`; dicek di Chromium: kartu bergerak dan membesar sambil berganti warna, layer tanpa pasangan memudar, Back terbalik, tanpa error. A7 bagian 2 (selesai 2026-12-13): smart animate antarvarian (sprite di antara dokumen kedua varian). Tes: `smart_animate_between_variants_moves_their_layers_that_change`; dicek di Chromium: track melebar dan label bergeser, arah balik juga, tanpa error. Pengecualian fork dicatat di `packaging/bidtech/README.md`. Diuji di production 2026-12-13 (e406b58b6, Playwright, file uji lewat MCP portal dengan overlay, change to + smart animate antarvarian, dan smart animate antarlayar): pembukaan pertama setelah deploy masih presenter wasm selama build dibuat ulang; 15 detik kemudian link `?view=fit` tersaji sebagai HTML (dimuat 1,9 detik) dengan 2 varian, `SA` dan `SV` berisi sprite; overlay terbuka di tengah dengan latar gelap dan tertutup lewat Close; toggle berganti varian dengan 4 sprite di tengah transisi; klik kartu pindah ke layar Detail dengan 2 sprite di tengah transisi; tanpa error. Video belum diuji di production (butuh unggah video); sudah diuji di Chromium lewat ekspor folder.): tampilan dan teks bisa diseleksi, overlay, video, change to, smart animate.
- [x] 8. Dokumentasi MCP design system dan brief (permintaan operator 2026-12-13; dikerjakan sebelum sisa A3–A7; rincian di rencana). Selesai 2026-12-13.
- [x] 9. Perbaikan dari uji operator di production (2026-12-13, link MasterSewa dan Page 1 Masterkos). (a) Sidebar fixed "ikut bergerak lalu kembali" saat digulir: `runtime/pin.js` menggeser layer dengan JS di tiap event scroll, satu frame di belakang scroll browser. Kini layer fixed/sticky memakai `position: sticky` (kotak `.pw` selebar/setinggi satu layar lebih, layar memotongnya dengan `overflow: clip`); JS hanya menghitung jarak fixed saat ukuran jendela atau layar berubah. Diukur dengan screencast CDP saat gestur scroll asli: production 22 dari 23 frame sidebar bergeser, versi baru 0 dari 24. (b) Page 1 jatuh ke presenter wasm karena tiga hal: dua interaksi klik identik pada 4 tombol "Nav Tagihan" (presenter juga hanya menjalankan yang pertama, kini tidak dilaporkan), aksi scroll to (kini diputar: `sc:x:y:ms`, layar/jendela menggulir ke layer dengan offset-nya), dan 6 tautan ke frame "Masuk" yang disembunyikan (presenter tidak menggambar frame tersembunyi; portal kini tidak menganggapnya alasan memakai presenter, peringatannya tetap ada). (c) Kursor tangan di atas hotspot sudah ada di HTML (semua tautan punya `href`) dan presenter (`present/input.rs`); CSS kini menyatakannya eksplisit. (d) Video diuji di production dengan rekaman layar operator (page "Video" di file uji A4-A7, Edge karena H.264): autoplay, jeda/putar, pemicu video time 3 detik pindah layar, Back memulai ulang video, lompat 5 detik, tanpa error. Tes: `scroll_to_scrolls_the_screen_to_the_layer_leaving_its_offset`, `a_link_to_a_hidden_frame_still_serves_the_page_but_a_feature_it_lacks_does_not`, tes fixed header diperbarui. (e) Page 1 (96 layar, 160 gambar sekitar 280 KB) tidak selesai dimuat dalam 120 detik karena semua gambar diunduh di awal: kini hanya gambar layar awal yang dimuat bersama halaman (`loading="lazy"` untuk yang lain), dan skrip mengambil lebih dulu gambar layar yang ditautkan dari layar yang tampil (termasuk overlay). Tes: `only_the_start_screens_pictures_load_with_the_page`. Diuji di production 2026-12-13 (2dd825247 dan 8835c8136, Playwright): MasterSewa sidebar 0 dari 44 frame bergeser saat gestur scroll; Page 1 kini HTML, dimuat 3,1 detik (2,4 MB), klik "Buat invoice" pindah layar dengan gambar siap 61 ms, Back kembali, "Nav Tagihan" di layar Dashboard pindah ke Halaman Tagihan, sidebar layar Dashboard 0 dari 21 frame bergeser, scroll to di Halaman publik menggulir 140 px, kursor tautan `pointer`, tanpa error.
- [x] 10. A8–A12: celah utama prototipe HTML ditutup, lalu WASM dicabut dari link prototipe (keputusan operator 2026-12-14, jalan B; rincian di arsip rencana di bawah). Pemicu: Page 1 Masterkos kembali ke presenter karena dua frame "Content Container" yang menggulir di dalam layar. A8 selesai 2026-12-14 (d657ffc8a, CI 49213221818 hijau, bersama merge upstream 20 commit): diuji di production dengan Playwright — Page 1 kini HTML (dimuat 1,6 detik), kotak "Content Container" di layar Dashboard menggulir 408 px dan di Main Area 483 px tanpa menggeser jendela, "Lihat kamar" yang terlihat setelah digulir pindah ke #s5. Ditemukan: Cloudflare Email Obfuscation mengganti alamat email di teks yang bisa dipilih dan menyuntik skrip yang diblokir CSP; diperbaiki dengan `Cache-Control: no-cache, no-transform` pada halaman prototipe HTML. Selesai 2026-12-15: A9 (variabel: teks, warna, layer per nilai), A10 (keyboard/gamepad), A11 (jeda, transisi, semua aksi berurutan), A12 (link selalu HTML: catatan bagian yang belum diputar, halaman "sedang disiapkan", pesan page hilang); juga Desktop 16:9 dengan browser preview di dalam layar dan redirect `/{kode}`. Deploy A11 gagal sekali karena SSH ke server (kode 255), terbawa deploy A12 (run 49438995927 hijau). Uji production MasterSewa owner-web: HTML 1,9 detik, 39 layar, tanpa editor, catatan menyebut "overlays that aren't top-level frames on the page", klik Kamar ke #s1, tanpa error.
- [x] 11. Jalur E: perbaikan dari evaluasi pengguna MCP (arsip rencana di bawah, Jalur E). E1 (paket cepat) selesai 2026-12-16; E2–E5 (proto.wire, find_nodes per layar, proto.graph/proto.test, screenshot grid/unclipped, design.tokenize) selesai 2026-12-16. Mockup MacBook: logo Apple dan baterai mendatar (keputusan operator 2026-12-16). Uji production di file Sat Nusa QMS (2026-12-16): proto.graph, proto.test (alur Manager 16/16, langkah gagal dilaporkan), proto.wire dryRun, find_nodes screen/depth, screenshot grid lulus; diperbaiki: screenshot unclipped kini tersedia di portal, dan design.tokenize menamai slate sebagai grey.
  - [x] 8.1 Label dan deskripsi perintah engine: `design.system` (semua field `SystemSpec`, perilaku, hasil, contoh), `design.components`, `proto.check` (arti tiap kind, keparahan, perbaikan), rule baru `design.audit` (kapan aktif, perbaikan); tes bahwa deskripsi `design.system` menyebut setiap field `SystemSpec`. Commit 8cf1be966 (+ f78db2c49: nama variabel Space). Tes `the_command_text_names_every_field_of_the_spec` (serialisasi `SystemSpec::default()`, jadi field baru otomatis ikut dicek). Production: `list_commands` menampilkan teks baru.
  - [x] 8.2 Deskripsi tool portal: `design_brief` (siklus, field per tier dibangkitkan dari `FIELDS` dengan format field khusus, version/refused, layer, via, aturan placeholder, 3–4 contoh), `ask_user`/`brief_answers` (jawaban tersimpan ke field, form ditolak); tes bahwa deskripsi menyebut semua key `FIELDS`. Commit 373987254. `Field::shape()` memberi format tiap field; daftar `field` di `ask_user` juga dari `FIELDS`. Tes di `mcp_remote` (tools/list). Production: deskripsi `ask_user` baru terlihat; deskripsi `design_brief` di klien ini masih versi lama dari cache klien (server mengirim yang baru: diperiksa lewat tes tools/list, bukan dari klien).
  - [x] 8.3 Panduan agen: `bidtech://guide/design-brief` diperluas (peta page, brief → spek, memperbarui tanpa duplikat, mengikat layar, tabel temuan, review UX, kerja bersama manusia); guide baru `bidtech://guide/design-system` (membaca sistem, memindahkan frame lama, komponen di luar kit) terdaftar di resources/list dan instruksi server; prompt `design_from_brief` disinkronkan. Commit 687362729. Production: instruksi server menyebut `design-system`, `resources/read` kedua guide berhasil.
  - [x] 8.4 Contoh yang dijalankan tes (`tests/it/mcp_remote.rs`): KosKu guided lengkap sampai `done`, autopilot, systematic, frame lama → page, dua agen dengan version basi. Enam contoh (ditambah komponen di luar kit) berupa blok JSON `{"example", "calls"}` di guide; `"$path"` = nilai di jawaban sebelumnya agen yang sama. Tes `the_guides_worked_examples_run_as_written` menjalankan semuanya. Contoh ini menemukan dua bug, diperbaiki di commit yang sama: frame lama yang sudah dipindah ke page masih dihitung frame lama; style Caption 10 px gagal cek `type.too-small` sistemnya sendiri (kini minimal 12 px, tes skala diperluas ke compact/large).
  - [x] 8.5 Panduan manusia `docs/bidtech/panduan-design-brief.md` (bahasa Indonesia), dirujuk dari `AGENT-HANDOFF.md`. Commit 6816db3d0.
  - [x] 8.6 Terjemahan: teks portal yang dilihat orang di `i18n.rs`; isi layer "Design brief" mengikuti bahasa brief dengan label Indonesia di samping nama field (diabaikan parser, dites). Commit d137a04cc. Field baru `language` (detail), diisi otomatis dari `lang` pertanyaan bila kosong. Tes `an_indonesian_brief_reads_in_indonesian_and_its_labels_and_badges_are_not_part_of_a_value`.
  - Diuji di production 2026-12-13, contoh KosKu dijalankan di file QA baru "QA 8 contoh KosKu 2026-12-13" (`24202e0810685f36`): sampai `next.step` done. Hasil: 76 token, 3 komponen; audit dua layar 0 temuan; `proto.check` 1 `static-states` (diterima); layer "Design brief" dalam bahasa Indonesia dengan label dan badge Indonesia. Ditemukan: membaca brief saja menaikkan version (versi tertulis di layer, jadi layer berubah tiap tulis), sehingga baca dari agen lain membuat simpanan ditolak; diperbaiki (21f2fe8c7) dengan tes baca dua kali. Dicek ulang di production setelah deploy: dua kali baca berturut-turut tetap version 8. Daftar "Diputuskan agen" tidak lagi memuat field lifecycle.

**Brief desain lewat agen** (permintaan operator 2026-12-12): agen menanyakan dulu apa yang dibutuhkan desain, atau memutuskan sendiri kalau orangnya tidak mau menjawab, lalu membuat design system sebelum layar.
- [x] Brief per file di portal (migrasi 10: `briefs`, `brief_asks`), tool `design_brief`: field per tingkat (inti: tujuan, pengguna, platform, halaman; identitas: nama, logo, palet, font, gaya, referensi; detail), sumber tiap field (`user`, `chosen`, `assumed`), mode `guided` (bawaan), `autopilot` (dilewati/ditolak), `systematic` (spek rinci, tidak mengarang), `readiness` dan `next` (ask, assume setelah 2 ronde, decide, ask-missing, design-system sampai ada variabel atau frame "Design System", build). Perubahan atomik dan dibatasi ukurannya; pelihat hanya membaca.
- [x] Pengingat sekali per sesi per file pada tool membangun pertama (`batch`, `create_node`, `place_*`, `import_dom`) bila inti brief kosong dan mode bukan systematic; tidak pernah menggagalkan panggilan.
- [x] `ask_user` memilih cara bertanya otomatis: (1a) form tanya bawaan agen, diajarkan di guide dan deskripsi tool (tidak bisa dideteksi server); (1b) elicitation (`elicitation/create` dikirim di stream SSE panggilan tool, jawaban klien diteruskan ke panggilan yang menunggu, maks 4 menit); (2) form `ui://bidtech/ask-form` sebagai MCP App untuk host yang menampilkan app tanpa elicitation (swatch palet, contoh font, jawaban lewat tool `brief_answers` yang hanya dipanggil form, token sekali pakai 30 menit); (3) teks bernomor untuk ditempel ke chat. Jawaban masuk ke brief dengan sumbernya; dilewati/ditolak mengubah brief ke autopilot.
- [x] Guide `bidtech://guide/design-brief` (mode, cara bertanya, opsi, autopilot, design system dengan contoh `batch` yang dijalankan tes, standar anti-generik, ringkasan akhir) dan prompt `design_from_brief`; `batch` dan `create_node` menyebut brief di deskripsinya.
- [x] Tes: unit di `brief.rs` dan `mcp/ask.rs`, integrasi di `tests/it/mcp_remote.rs` (brief antarsesi, akses, pengingat, tiga tingkat pertanyaan termasuk elicitation lewat SSE, contoh design system dari guide).
- [x] Uji produksi 2026-12-13 lewat connector Claude Code (file "Uji brief desain (agen)"): brief kosong menjawab `ask` untuk 4 field inti; build pertama diberi pengingat; `ask_user` lewat elicitation (form dikirim di stream, klien menjawab `decline`) mengubah brief ke autopilot; field `assumed` membuat brief siap dan `next` menjadi `design-system`; contoh batch dari guide membuat 3 variabel, 1 text style dan frame "Design System", lalu `next` menjadi `build`.
- [x] Uji 4 gaya prompt 2026-12-13 di produksi (agen Claude Code, operator menjawab lewat form tanya bawaan agen, tingkat 1a):
  - Pendek ("buatkan app kos", file "Uji gaya 1 — prompt pendek"): 2 ronde, 8 jawaban dipilih (tujuan, pengguna, HP, 4 halaman; nama KosKu, biru profesional, Nunito Sans, bersih); logo dan referensi diasumsikan. Design system (11 variabel, 7 text style, 7 komponen) lalu layar Beranda.
  - Menolak/skip: brief ke autopilot, semua field `assumed` (Kopi Rindang, palet espresso/krem/terakota, Playfair Display + Plus Jakarta Sans); design system dan landing desktop.
  - Spek rinci (mode systematic): hanya pengguna yang ditanyakan; gaya dan referensi dibiarkan kosong, warna netral ditandai asumsi; layar Login persis sesuai spek. Temuan: langkah `build` masih menyuruh menambah state kosong/error/loading, bertentangan dengan "jangan tambah di luar spek"; diperbaiki (systematic: bangun persis spek, tawarkan tambahan di ringkasan).
  - Campuran: 2 ronde (ronde 2 diminta orangnya), 0 field diasumsikan selain design system; design system dan layar Profil GeraKita.
  - Pelajaran untuk agen: `fills: []` bersama `fill` di props membuang isian; teks di auto layout perlu `sizingH: fill` + `textAutoResize: height` agar membungkus; isi instance diubah lewat `node.set` pada teks anaknya.
- [ ] Form MCP App `ui://bidtech/ask-form` di claude.ai sungguhan: perlu operator membuka chat claude.ai dengan connector (sisi server sudah dites otomatis).

**Sistem share baru** (permintaan operator 2026-12-12):
- [x] Satu link share per file (migrasi 9: `share_links.token` disimpan terbaca agar tampil lagi, `disabled`): pemilik memilih Pelihat/Pemberi komentar/Editor atau mematikannya kapan saja; perubahan langsung memutus atau menyambung ulang yang sedang di file. Link lama tetap berlaku sampai dicabut (bagian "Link share lama").
- [x] Tamu tanpa akun (`guests`, `guest_visits`, `guest_tickets`, cookie `bt_guest` 90 hari, maks 60 tamu baru per alamat per jam): nama makanan Indonesia "Rendang (Tamu)" dan seterusnya (`figcraft_collab::guest`), avatar makanan digambar di kode (`ui-egui/src/guest_avatars.rs`), tiket `g-<id>` di hub, ikut `reconcile`.
- [x] Link prototipe per page `/<8 hex>/<nama-file>/<nama-page>` (`proto_links`), tanpa login: halaman editor dengan `bidtech-present` (presenter FigCraft, bukan HTML hasil generate), mode `fill` (lebar layar, scroll ke bawah), `fit`, `device` (+ `device=<nama>`). Salinan file hanya page itu (`prototype.rs`), kolom samping setinggi frame dibuat fixed saat scroll. Editor dan pemilik melihatnya di dialog Share editor untuk page yang sedang dibuka. Font organisasi dimuat lewat `/fonts/<id>?p=<kode>`.
- [x] Tombol Salin link (satu skrip inline, dicatat sebagai pengecualian di `packaging/bidtech/README.md`).

**Video di desain** (permintaan operator 2026-12-11 sampai 2026-12-12):
- [x] Video fill di browser (`web-video`), play/pause/scrub di kanvas, seek dari key frame terakhir.
- [x] Decode di Web Worker (WebCodecs) dan overlay tekstur di kanvas: video 1080p 60 fps OBS sekitar 40 fps, app di atas 100 FPS (dulu 5 sampai 16).
- [x] HEVC (`hevc-decode` craft-video, codec string `hvc1` dari `hvcC`): video iPhone 1080p 30 fps diputar penuh 30 fps, app sekitar 120 FPS.
- [x] Aset video di portal: unggah lewat halaman aset atau link sekali pakai (`create_upload`, 10 menit), `place_asset` menaruhnya sebagai video fill, tool MCP `edit_video` (posisi, ukuran/skala, rotasi, opasitas, sudut, mode isi, autoplay/loop/mute dalam satu langkah undo).
- [x] Dialog pilih file: filter "Supported files" (video di depan format RAW), lalu "Videos" dan "Images" terpisah (desktop lewat rfd, web lewat `showOpenFilePicker` dengan fallback `<input>`).
- [ ] Suara video (AAC/Opus): ditunda.

**Fase 3f dan 4: evaluasi MCP dan Fase 4** (permintaan operator 2026-12-10). Sumber: [evaluation.md](evaluation.md) (uji claude.ai dan Codex di server produksi). Rencana lengkap ada di catatan sesi; urutan commit:
- [x] 1. Stabilitas MCP: font craft-fonts di build portal CI (`text.fonts` kosong di produksi) dan font brand dari `packaging/bidtech/fonts.lock` di image; panic dijawab error JSON-RPC (dulu 202 kosong); jawaban `tools/call` sebagai SSE dengan keep-alive 10 detik; permintaan yang ditinggal klien dilewati; `opId` untuk mengulang tanpa duplikat; `document` menerima id file portal dan `figcraft://file/<id>`; anotasi `readOnlyHint` di tool portal; `{"saved": …}` setelah tool tulis; `file.save` ditolak dengan penjelasan; screenshot maks 1400 px; maks 2 render sekaligus; log durasi per tool; `mem_limit` container
- [x] 2. Kursor agen otomatis (ke tengah layer yang dibuat atau disebut, label "Membangun …", hilang setelah 10 detik), `collab.cursor`/`collab.cursorChat` di allowlist, `place_svg` (impor SVG engine lewat `edit.pasteReplace`)
- [x] 3. Aset: migrasi 5 (tabel `assets`, `upload_links`, `exports`, `fonts`), `blobs.rs` (`Disk`), `assets.rs` (gambar diperiksa dan diperkecil ke 4096 px), halaman `/assets` dengan unggah banyak file, ganti nama, hapus; folder yang dihapus permanen ikut menghapus asetnya. `snapshot.rs` dipindah ke langkah 5 (dipakai unduhan)
- [x] 4. Tool agen gambar: `list_assets`, `place_asset` (SVG lewat jalur `place_svg`), `create_upload` (link `/u/<token>` 10 menit, sekali pakai, maks 20 aktif; `PUT`/`POST` mentah menjawab JSON, form untuk manusia), `place_image_url` (`fetch.rs`: hanya https, resolver ureq yang hanya menerima IP publik di setiap redirect, 15 detik, 20 MB, `save: true` menyimpan sebagai aset)
- [x] 5. Unduh `.figcraft` (`/file/<id>/download`, hanya editor dan pemilik tanpa link share, tautan di halaman Bagikan; belum di kartu file), `snapshot.rs` (join sebentar, dipakai thumbnail dan unduhan, antrean bersama), `export_link` (`/x/<token>`, 24 jam, hanya pembuatnya selama masih punya akses), pembersihan saat mulai dan setiap jam
- [x] 6. `Blobs` S3 (`s3.rs`: SigV4 sendiri dengan `sha2`/`hmac`, HTTP lewat `ureq`, `PORTAL_S3_*`), perintah `migrate-blobs` dan `create-bucket`, RustFS 1.0.7 sebagai profil `s3` di `compose.local.yml` (`local.sh up s3`, `LOCAL_S3=1 local.sh install`), variabel S3 diteruskan workflow deploy
- [x] 7. Library font organisasi: `/admin/fonts` (unggah TTF/OTF/TTC/OTC dengan konfirmasi lisensi, hapus), `/fonts/<id>` untuk editor yang login, font disimpan lewat `Blobs` (disk atau S3) dan dimuat ke database font proses portal saat mulai dan saat ditambah (dipakai worker agen, thumbnail, unduhan), meta `bidtech-fonts` di halaman editor dimuat editor browser lewat `text.loadFont`, tool agen `install_font` (hanya admin, `licenceConfirmed`). Font yang dihapus tetap terpakai di server sampai restart (disebut di halaman). Halaman font kemudian dipercantik: kartu tambah font yang bisa dibuka, kartu per font yang menampilkan font itu sendiri (Aa, pangram, contoh ketebalan untuk font variable), migrasi 6 menyimpan rentang ketebalan dan italic (font lama diisi saat mulai), hapus lewat dialog konfirmasi
- [x] 8. Snapshot: sesi live tidak menyimpan riwayat versi di server (hanya cabang), jadi portal menyimpannya sendiri: migrasi 7 (tabel `snapshots`, desain sebagai `.figcraft` di `Blobs` `snapshots/<id>`, maks 50 per file, ikut terhapus saat file dihapus permanen). `snapshot_save`, `snapshot_list`, `snapshot_restore` (lewat `version.restore` engine: satu langkah undo, sampai ke semua orang di file; desain sebelumnya disimpan dulu sebagai snapshot), hanya untuk editor. `find_nodes` (`node.find` plus nama, tipe dan bounds), `compare_reference` (`inspect.compare` dengan gambar dari aset, URL atau base64, memakai giliran render). Snapshot belum terlihat di panel riwayat versi editor
- [x] 9. `render_start`/`render_result`: salinan dokumen dirender di thread sendiri dengan sesi engine sendiri (screenshot maks 1400 px, export sebagai gambar, atau link untuk export `link: true`/SVG/PDF), maks 4 berjalan per sesi, hasil disimpan 10 menit, tetap memakai batas 2 render bersamaan. `measure_text` di sesi cadangan yang tidak ikut live: lebar, tinggi, jumlah baris, tinggi satu baris, dan `fontFound`. Langkah 8 dan 9 satu commit (keduanya mengubah dispatch tool di `mcp.rs`)
- [x] 10. `import_dom` dan `dom_snapshot_script`: skrip (disimpan sebagai teks di `mcp/dom.rs`) dijalankan agen di browser miliknya dan mengembalikan pohon elemen yang terlihat dengan box di halaman, gaya terhitung, potongan teks dengan box-nya sendiri, gambar dan SVG inline; portal membuat satu `command.batch` (satu langkah undo, gambar diambil dulu lalu ikut di batch): frame untuk elemen yang menggambar sesuatu (latar, border, bayangan, clip, gambar, opacity; elemen tanpa itu dengan satu anak dilewati), teks dengan family pertama yang ada di server, ukuran, tebal, warna, line height, letter spacing, perataan dan huruf besar, gambar lewat `fetch.rs` atau `data:` sebagai image fill, SVG inline lewat `edit.pasteReplace`. Maks 5000 elemen, 50 gambar dalam 90 detik. Alamat halaman saja ditolak (server tidak punya browser)
- [x] 11. `tidy_structure {id, autoLayout?, components?, minRepeats?, dryRun?}` dalam satu `command.batch`: frame bersaudara yang sama strukturnya (jenis, ukuran dibulatkan, fill, stroke, radius, efek, gaya teks; isi teks dan gambar diabaikan) menjadi satu komponen utama (yang pertama, di tempatnya) dan instance di posisi dan urutan yang sama, dengan teks dan gambar masing-masing sebagai override (layer dicocokkan lewat urutan `node.find`); lalu `layout.suggest` dari dalam ke luar untuk frame tanpa auto layout dengan dua layer atau lebih, peringatannya ikut dilaporkan. `dryRun` hanya mengembalikan rencana. Ikut diperbaiki: `measure_text` menghapus layer ukurnya dengan `edit.delete` (sebelumnya `node.delete` yang tidak ada, sehingga layer menumpuk di sesi cadangan)

Fase 0 sampai 3 selesai secara lokal (2026-12-09). Semua commit hanya di `main` lokal; belum ada yang di-push.

**Fase 3c: home lanjutan** (permintaan operator 2026-12-09):
- [x] Sinkron dengan storytold/figcraft: remote `upstream` ditambah (fetch saja), merge 61 commit (`9311531c8`); konflik di `apps/figcraft-web/src/{main,web}.rs` (pintasan tersimpan dan tekanan pena dari upstream di samping mode portal), keduanya dipertahankan. Test portal dan figcraft-web lulus setelah merge. Peringatan wasm `host_file` tidak terpakai di `host_saves.rs` berasal dari upstream.
- [x] Kartu aksi cepat sama tinggi; form folder/impor terbuka di atas isi lain (`c32d505ce`)
- [x] Share jadi ikon, ikon buang (trash) dengan dialog konfirmasi (Popover API, tanpa skrip); juga di tempat sampah untuk hapus permanen
- [x] Thumbnail file: dibuat server (bergabung sebentar ke hub, render CPU `file::thumbnail`), disimpan per `seq`, hanya dibuat ulang saat tidak ada orang di file
- [x] Kartu folder (jumlah isi, pratinjau file di dalamnya) dan kartu file (proyek, thumbnail) berbeda; folder dan file di bagian terpisah
- [x] Recents: file yang terakhir dibuka (tabel baru, migrasi 3, waktu dalam milidetik)
- [x] Connected apps: logo Claude/Codex/Gemini menurut nama aplikasi (default Claude). **Penyimpangan atas keputusan operator** (2026-12-09): clean-room.md 3.2/3.3 (MUST) dan naming.md 2 (SHOULD NOT) melarang aset milik perusahaan lain; operator memutuskan tetap memasukkannya. Dicatat di `ATTRIBUTION.md`; khusus fork Bidtech, jangan dibawa ke upstream
- [x] Autosave yang jelas (permintaan 2026-12-09): titik "belum disimpan" di tab hilang begitu server mengonfirmasi; status Menyimpan/Tersimpan/Offline di header kiri editor; Ctrl+S tidak pernah men-download; peringatan saat keluar dengan perubahan yang belum sampai server (offline); Home tidak meninggalkan halaman selama perubahan belum terkirim
- [x] Dialog Export dari Share lebih tinggi dari layar (bug): isinya kini bisa digulir (`fd71925b9`)
- [x] Saat membuka proyek, home bawaan editor sempat terlihat: layar loading menutupinya sampai file masuk. Gagal bergabung dicoba ulang 3 kali, lalu layar loading menampilkan alasannya dengan Coba lagi dan Kembali ke file (`002fe0d80`). Penyebab gagal bergabung yang dilaporkan operator ("no answer" dari hub) belum bisa direproduksi: tiga kali buka langsung dari home bergabung dalam 2–4 detik
- [x] Playwright untuk semua di atas, build, cek di stack lokal (`p3d`–`p3g`)

**Fase 3d: berbagi dari dalam editor dan undangan email** (permintaan operator 2026-12-09):
- [x] Tombol Share di editor (mode portal) membuka dialog di atas kanvas berisi halaman akses file portal versi ringkas (`?embed=1`), lewat kait `Services::share` di ui-egui
- [x] Tambah orang lewat email dengan peran Viewer/Commenter/Editor; email terdaftar langsung diberi akses; email belum terdaftar dibuatkan akun undangan, diberi akses, dan dikirimi email undangan HTML (CSS inline, ada versi teks)
- [x] SMTP lewat `PORTAL_SMTP_*` (host `mx.bidtech.co.id:587` STARTTLS, pengirim `noreply@bidtech.co.id`); tanpa konfigurasi SMTP, link undangan ditampilkan untuk disalin seperti sekarang. Kata sandi SMTP **tidak pernah** masuk repo: GitHub Secret di produksi, variabel shell saat `local.sh install` di stack lokal
- [x] Tes: integration test dengan transport tiruan; stack lokal dengan Mailpit (server email tiruan). Email sungguhan lewat `mx.bidtech.co.id` **belum** dicoba: menunggu izin operator

**Fase 3e: halaman masuk dan lupa password** (permintaan operator 2026-12-09):
- [x] FigCraft × Bidtech di halaman sebelum masuk (logo Bidtech dari operator, `ATTRIBUTION.md`), judul dan tombol Sign in di tengah
- [x] Lupa password: kode 6 digit lewat email (hash, 10 menit, 5 percobaan), password baru langsung masuk ke home; sesi lain akun itu diakhiri; jawaban sama untuk email terdaftar atau tidak; dibatasi per email dan alamat

**Fase 3b: satu home** (permintaan operator 2026-12-09, setelah mencoba stack lokal). Masalah yang dilaporkan:
1. Ada dua home: portal (`/`, tampilan seadanya) dan home bawaan FigCraft di dalam editor (`/app/?file=`).
2. New design file di home editor membuat dokumen hanya di tab browser; Ctrl+S men-download; daftar file editor tidak ada di portal; file "muncul lalu hilang" (fitur pemulihan browser membuka salinan dari halaman sebelumnya).

Keputusan operator: **portal bergaya FigCraft** (bukan home egui). Langkah:
- [x] Kerangka halaman portal bergaya home FigCraft (bilah atas, sidebar, token warna tema FigCraft terang/gelap, font Inter dari craft-fonts yang sudah tertanam, logo aplikasi), berlaku untuk semua halaman
- [x] Home: kartu New design file, New board, New folder, Import; file dan folder sebagai kartu; Share per kartu
- [x] Endpoint unggah dokumen dari editor (`POST /api/files`, sesi + CSRF + Origin) dan meta tag di halaman editor
- [x] figcraft-web mode portal: Home/tutup tab kembali ke portal; dokumen baru (New, Open, template, tab +) diunggah ke portal lalu dibuka dari sana; Ctrl+S menunggu konfirmasi server (tanpa download); pemulihan browser dimatikan
- [x] Test Rust, Playwright diperbarui dan ditambah, build dan cek di stack lokal (`p3c` sedang jalan di stack lokal untuk dicoba operator)

## Selesai

| Langkah | Commit |
|---|---|
| Rencana, berkas deploy Fase 0, catatan progres | `999604533` |
| Stack lokal pengganti server kantor | `efd42748f` |
| Portal: peran, database, backend hub | `ceb85aa86` |
| Test hub portal + tes tabel peran, `share_visits`, perbaikan build image di Windows | `80bada013` |
| Portal web: login, sesi, CSRF, undangan, admin, daftar file/folder, file baru, impor, halaman editor dengan tiket | `2a9d9dfbe` |
| Fase 0 terverifikasi di stack lokal (build wasm ringan untuk lokal) | `503985f8a` |
| figcraft-web mode portal: halaman langsung join ke file-nya dengan nama akun | `e62602345` |
| Paket Fase 1: satu container portal, deploy dan rollback sadar compose per rilis, backup per label project | `c625367df` |
| Workflow deploy: job `build-portal` | `b8e396eeb` |
| Bit executable skrip packaging | `5ebccb14d` |
| Tes Playwright `tests/e2e-bidtech/` (bukan kode aplikasi) | `8c3d578a9` |
| Catatan hasil Fase 1 | `3e273d0cb` |
| Portal Fase 2: halaman bagikan file/folder, link share, pindah, trash, cari, tim, log audit | `84414da55` |
| Playwright Fase 2 (viewer, pencabutan), README | `7ef34d32c` |
| Catatan hasil Fase 2 | `74a0dfc9e` |
| Portal Fase 3: OAuth, `/mcp`, worker MCP per sesi, allowlist perintah, halaman Aplikasi terhubung | `c07964234` |
| Catatan kode dan hasil test Fase 3 | `1b81eec3a` |
| Test: agen tidak bisa menulis file di server (export dengan path ditolak) | `f518b0678` |
| Playwright MCP lewat Traefik, `run.sh` memetakan `figcraft.localhost` untuk request Node, README bagian Claude | `64bd4d801` |
| Catatan akhir Fase 3 | `650aef583`, `5d56b8d54` |
| Rencana Fase 3b (satu home) | `5696f000e` |
| Portal bergaya FigCraft, board baru, unggahan dari editor (`/api/files`) | `e1d9c7786` |
| figcraft-web: halaman portal hanya memegang file portalnya | `3631ea30f` |
| Playwright editor, sidebar, build lokal dengan craft-fonts, README | `3e568deec` |

## Tersisa (urutan kerja)

Fase 0
- [x] Lingkungan build di Docker (`dev/cargo.sh`), stack lokal (`compose.local.yml`, `dev/local.sh`)
- [x] shellcheck dan `nginx -t`
- [x] Test `figcraft-server` di container (baseline sebelum mengubah apa pun): 143 lulus
- [x] Build image lokal, deploy lokal lewat `deploy.sh`, cek `/app/` dan `/ws/` lewat Traefik
- [x] Skenario gagal: image rusak harus kembali ke versi sebelumnya
- [x] Backup dan uji restore (store belum berisi file desain; diulang dengan file asli di Fase 1)

Fase 1 (portal `apps/bidtech-portal`)
- [x] Kerangka crate, database SQLite dan migrasi
- [x] Konfigurasi (`PORTAL_*`)
- [x] `PortalBackend` (membungkus `Store`): tiket, peran, tolak jalur lain, revoke lewat koneksi manage internal
- [x] Integration test hub: tanpa tiket ditolak, viewer tidak bisa edit, revoke memutus, publish/team/manage ditolak
- [x] Login, sesi, CSRF, undangan, admin pertama (`PORTAL_BOOTSTRAP_ADMIN_*` atau `bidtech-portal invite-admin`)
- [x] Daftar file (dan folder dasar), file baru, import `.figcraft`, halaman `/app/?file=` dengan meta tag
- [x] `apps/figcraft-web/src/portal.rs` (hook Share/Home di `ui-egui` dipindah ke Fase 2)
- [x] Image portal, compose, deploy lokal, Playwright dasar

Fase 2
- [x] `role()` dengan tes tabel (sudah di Fase 1: `roles.rs`)
- [x] Hook Share dan Home di editor: tidak dibuat (lihat Keputusan)
- [x] Folder bertingkat, tim, grant
- [x] Share link, rename, pindah, trash, cari, audit log, pencabutan live
- [x] Playwright lengkap

Fase 3
- [x] OAuth (discovery, registrasi client, PKCE, refresh), `/mcp`, worker per sesi MCP, allowlist perintah
- [x] Tes Rust: OAuth, isolasi user, `batch` terlarang, edit live, putus aplikasi
- [x] Image `p3a`, deploy lokal, discovery dan `/mcp` lewat Traefik
- [x] Claude Code ke endpoint lokal: sampai "Needs authentication"; login interaktif tidak bisa dari sesi ini (lihat Belum bisa dites)
- [x] README (connector, IP allowlist untuk claude.ai)


**Evaluasi Piposmart (2026-12-10, putaran kedua)**: perbaikan dari uji `import_dom` dan tool gambar:
- [x] Gambar dengan `target` mengganti gambar lama layer (`append: true` menumpuk). Screenshot untuk agen menggambar bagian transparan di atas papan catur: WebP/PNG transparan di engine sudah benar (diuji lossless dan lossy+alpha), yang "hitam" adalah cara model melihat PNG transparan
- [x] Noto Color Emoji (CBDT, `fonts.lock`, OFL) di image portal; versi COLRv1 tidak digambar engine. Editor browser belum (tambahkan lewat `/admin/fonts` bila perlu; 10,7 MB)
- [x] `import_dom`: skrip v2 menormalkan semua warna ke rgba lewat canvas (`lab`/`oklab`/`oklch`/`color-mix`), portal juga membaca `lab()`/`oklab()` dari snapshot lama; gradien linear dan radial menjadi fill (lapisan di atas `url()` ditambahkan di atas gambar); teks `background-clip: text` memakai gradien elemennya; border per sisi (`strokeSides`); urutan tumpuk menurut `position`/`z-index`; koordinat relatif ke `root.box` bila root bukan body; `range {y0,y1}`, `skipOffscreen`, `fixed: auto|keep|skip` (tombol mengambang kecil dilewati dan disebut); nama layer dari aria-label/alt/peran tag; nama frame memuat lebar jendela (impor per lebar untuk responsif)
- [x] Snapshot lewat unggahan: migrasi 8 (`upload_links.kind`, tabel `dom_uploads`), `create_upload {kind: "snapshot"}`, `curl -T snapshot.json`, `import_dom {upload}`; disimpan sehari, hanya untuk pengunggahnya
- [x] Sesi agen pulih dari panic (error `-32603` dari Codex di produksi): worker melepas file dan memakai sesi engine baru, poll berkala juga dilindungi, sesi selalu dihapus dari daftar saat thread berakhir, pesan error menyebut tool dan isi panic. Penyebab panic di produksi belum diketahui (perlu log container)
- [x] Struktur seperti halaman web: `import_dom` menjadikan elemen flex auto layout dan elemen grid grid (dicek dari posisi anak di browser; bila tidak sama, posisi tetap), `tidy_structure` memakai grid untuk layer yang tersusun baris × kolom dan `spacingScale` untuk membulatkan jarak (langkah undo kedua), instruksi agen meminta desain dibangun terstruktur (auto layout/grid, fill/hug, skala jarak, komponen)
- [x] Evaluasi Antigravity (kecepatan dan multi-agen), tanpa layanan baru dan tetap satu container:
  - diagnosis lokal: jeda ~30 detik tidak terjadi di portal (lihat Hasil tes), menunggu log produksi;
  - auto-rejoin saat sambungan ke file berakhir;
  - `saved` menunggu paling lama 1 detik, lalu `pending`, dengan status terbaru di jawaban berikutnya (`failed` beserta alasan bila ada yang hilang);
  - `place_svg`/`place_image_url` dengan `items`, `place_icon` serta `icons.search`/`icons.insert` di allowlist (Phosphor dan Bootstrap, MIT, diunduh saat start, `PORTAL_ICONS=0` mematikannya);
  - unduhan gambar `import_dom` dan `place_image_url` paralel (6 sekaligus);
  - 16 sesi agen per orang (sesi paling diam dilepas) dan `open_file {as}`;
  - kursor agen meluncur dalam 4 langkah;
  - `list_files {search}`;
  - workflow meneruskan `PORTAL_ICONS` dan `PORTAL_MCP_*` (commit terpisah)
- [x] Evaluasi duplikasi bidtech.co.id (2026-12-10): perbaikan `import_dom` #1–#4, #8–#12, #22, #23 (nama font dari CSS, ruang teks 3%, ukuran dan warna ikon SVG, gambar lazy-load, rotasi, gradien berulang atau tile sebagai gambar, stop transparan, border putus-putus, kotak embed berlabel), `place_image_url`/`place_asset` SVG dengan `target` (#5), `durationMs` di setiap jawaban, peringatan font di alat tulis dan `measure_text` (#15/#16), `dryRun` tanpa `saved` (#17), `tidy_structure` tidak membuat grid dari ikon kecil dan mencocokkan kartu dengan toleransi 4 px (#18), instruksi tentang rotasi dan `transform.scale` (#13/#14). Sudah beres sebelumnya: #6, #7, #24. Tidak diubah (kode upstream): #19 sizing di `get_node`, #20 handle gradien, #21 pencarian teks yang dipecah per kata
- [x] Merge upstream 74 commit (2026-12-11) dan pin craft-fonts `24784f1` (Figtree) di workflow dan build lokal
- [x] Panduan agen: resource `bidtech://guide/{workflow,sub-agents,prototyping,import-web-page,pictures-and-icons}`, prompt `build_page_from_url`, `parallel_agents`, `prototype_login`, `tidy_imported_page` (di depan prompt FigCraft), contoh di deskripsi `batch`/`set_properties`/`run_command`, instruksi MCP dengan resep sub-agent dan prototyping
- [ ] Tidak dikerjakan: `import_url` dan `compare_reference` terhadap URL halaman asli, karena keduanya butuh browser headless di server (image non-Rust yang besar dan permukaan serangan baru). Alternatif: agen memotret di browsernya lalu `compare_reference {data}`

## Hasil tes

| Tanggal | Apa | Hasil |
|---|---|---|
| 2026-12-10 | Merge 21 commit upstream (`88ab626ae`): konflik di dialog Export (scroll milik fork + baris `.jam` upstream, keduanya dipertahankan) dan `Cargo.lock` (versi upstream, lalu diselesaikan cargo); `cargo check --workspace --all-targets`, `cargo fmt --all --check`, clippy `bidtech-portal` dan `figcraft-web`, test `bidtech-portal` | lulus; 31 unit, 41 integration |
| 2026-12-10 | Issue open upstream dicek lewat GitHub REST API (143 issue): #3447 sudah ditutup dan ikut merge; #1790 dan #2076 diputuskan maintainer tetap begitu/sesuai desain; #2968 sedang diklaim orang lain; #967, #927, #3353, #1205 `needs info` dan bukan jalur portal; #2365 dan #2720 tidak kena fork | tidak ada yang dikerjakan di fork |
| 2026-12-10 | CI `deploy-bidtech.yml` job Checks setelah push | gagal: 4 tes yang memakai font craft-fonts (library font, `install_font`, `measure_text`, `import_dom`) karena job Checks membangun tanpa `CRAFT_FONTS_DIR` (rusak sejak langkah 7; lokal selalu dengan `/fonts`). Diperbaiki di commit workflow tersendiri: job Checks men-checkout craft-fonts `FONTS_REF` yang sama dengan build image dan memberi `CRAFT_FONTS_DIR`/`CRAFT_FONTS_REQUIRED` ke lint dan test. actionlint: tidak ada temuan di baris baru. Hasil CI berikutnya menunggu push |
| 2026-12-10 | Stack lokal `p3m` (langkah 8–11, migrasi 7 di database lama) dengan RustFS; Playwright lengkap (`run.sh`) | lulus; 11 tes plus 1 setelah restart. `mcp.spec.ts` sempat gagal: helper tesnya membaca jawaban `tools/call` sebagai JSON, padahal sejak langkah 1 jawaban dikirim sebagai server-sent event bila klien menerimanya (server benar, tes yang ketinggalan); helper sekarang membaca keduanya. Tes itu kini juga menjalankan skrip `dom_snapshot_script` di Chromium pada halaman contoh, mengimpornya dengan `import_dom` lewat OAuth/MCP sungguhan, dan memastikan editor yang terbuka menampilkannya serta judul berada di dalam header |
| 2026-12-10 | Evaluasi duplikasi bidtech.co.id: fmt, clippy `--all-targets -D warnings`, test `bidtech-portal`; stack lokal `p3q`; Playwright | lulus; 57 unit (3 baru: nama font CSS menjadi family yang dimaksud, stop transparan memakai warna tetangga, pola yang di-tile digambar berulang), 67 integration (4 baru: `durationMs` di jawaban, peringatan font yang tidak ada dan `fontFound` yang sama di `measure_text`, `dryRun` tanpa `saved`; SVG dengan `target` masuk ke dalam frame selebar frame; impor elemen berputar, border putus-putus, pola grid sebagai gambar, iframe berlabel, font gaya Next.js; elemen absolute di grid tetap di tempatnya). `mcp.spec.ts` di Chromium: ikon `currentColor` 16 px masuk 16 × 16 berwarna merah, Plus Jakarta Sans 800 lebih lebar daripada 400 di server. Playwright lengkap: 1 kegagalan sesekali di `mcp.spec.ts` (respons SSE `open_file` 200 dengan isi 0 byte dalam 1 ms menurut Traefik, padahal worker selesai 31 ms; terjadi 2 kali dari ±10 run), lalu 2 run lengkap berikutnya lulus 11 + 1 setelah restart. Perlu diselidiki terpisah, mungkin berkaitan dengan jeda di produksi |
| 2026-12-10 | Diagnosis jeda ~30 detik (evaluasi Antigravity), di lokal tanpa jaringan di antaranya | idle 60 s lalu mutasi: 44 ms, tetap tersambung (keepalive hub bekerja); `open_file` + `list_files` bersamaan: keduanya 42 ms; join file 5000 node dari sesi baru: 197 ms; 13× `place_svg` terpisah: 303–318 ms (produksi 24 s). Kesimpulan: waktu produksi habis di jalur jaringan (Traefik, proxy, klien), bukan di portal; menunggu log produksi (`mcp … ms`) untuk memastikannya. Temuan sampingan: `batch` 1000 node makin lambat saat file membesar (391 → 2555 ms sampai 5000 node) |
| 2026-12-10 | Perbaikan evaluasi Antigravity: fmt, clippy `--all-targets -D warnings`, test `bidtech-portal`; stack lokal `p3p`; Playwright lengkap | lulus; 54 unit, 63 integration. Angka sesudah: A lalu B saat hub ditahan masing-masing ~1 s dengan `pending` (sebelumnya sampai 15 s masing-masing), keduanya tersimpan berurutan setelah hub jalan lagi; 13 SVG lewat satu `items`: 30 ms (13 panggilan: 303 ms); sambungan yang diputus selamanya: panggilan berikutnya bergabung ulang sendiri (`rejoined`). Pengaman SSRF menolak server lokal, jadi unduhan paralel dibuktikan dengan unit test `fetch::each` (12 tugas × 100 ms jauh di bawah separuh waktu berurutan, urutan jawaban tetap), bukan lewat `import_dom` seperti rencana. Playwright 11 + 1 setelah restart; `mcp.spec.ts` kini juga memastikan sesi agen kedua bernama `Builder-2` tampil di editor dan `place_icon` menaruh ikon dari pustaka yang diunduh portal saat start |
| 2026-12-10 | Struktur (flex/grid di `import_dom`, grid dan `spacingScale` di `tidy_structure`, instruksi agen) dan pemulihan panic: fmt, clippy `--all-targets -D warnings`, test `bidtech-portal`; stack lokal `p3o`; Playwright lengkap | lulus; 50 unit (4 baru: baris flex berjarak rata menjadi auto layout di tempat yang sama, kolom flex terbalik mengikuti urutan tampil dan item selebar kolom menjadi `fill`, jarak tidak rata dan flex membungkus tetap berposisi tetap, grid CSS menjadi grid dengan sel, span dan item absolut), 54 integration (3 baru: file baru dari agen bisa dibuka dan diisi; nav flex dan grid kartu hasil impor ditata engine di posisi yang sama dengan browser, selisih paling banyak 1 px; empat kartu 2×2 menjadi grid dengan jarak kelipatan 8). Playwright: run pertama setelah Docker Desktop restart (semua container mati, stack dinyalakan ulang dengan `local.sh up s3`) gagal sekali di `mcp.spec.ts`; pesan errornya tertimpa run berikutnya dan tidak terulang dalam 4 run spec itu dan 2 run lengkap (11 + 1 setelah restart). `mcp.spec.ts` kini juga memastikan grid CSS dan baris flex dari Chromium masuk sebagai grid dan auto layout |
| 2026-12-10 | Evaluasi Piposmart: fmt, clippy `--all-targets -D warnings`, test `bidtech-portal`; stack lokal `p3n` (migrasi 8 di database lama); Playwright lengkap | lulus; 46 unit (9 baru: `lab`/`oklab`, gradien linear termasuk sudut dan stop tanpa posisi, gradien yang tak terbaca dilewati utuh, urutan z-index, elemen fixed kecil dilewati, border satu sisi, teks bergradien, root bukan body, bayangan dengan warna di akhir), 51 integration (2 baru: WebP transparan lossless dan lossy tetap transparan, screenshot agen memakai papan catur, `target` mengganti dan `append` menambah; snapshot lewat link unggah dengan `range`, nav fixed di atas hero, gradien, border bawah saja, tombol WhatsApp dilewati, orang lain tidak bisa memakai unggahan itu). Playwright 11 + 1 setelah restart; `mcp.spec.ts` menjalankan skrip di Chromium pada halaman dengan nav fixed `oklch`, section bergradien, teks `background-clip: text`, border `lab()` satu sisi, emoji dan tombol WhatsApp fixed |
| 2026-12-10 | Fase 3f/10–11 `import_dom`, `tidy_structure`: fmt, clippy `--all-targets -D warnings`, test `bidtech-portal` | lulus; 38 unit (3 baru: warna transparan dilewati, daftar `box-shadow` menjadi efek drop/inner shadow, family pertama yang ada di server dipakai), 49 integration (2 baru: snapshot halaman menjadi frame di posisi yang sama, teks di dalam header dengan family yang ada di server, elemen tanpa gambar sendiri tidak menjadi layer, gambar `data:` terpasang, satu undo menghapus semuanya, alamat halaman saja ditolak; tiga kartu menjadi satu komponen plus dua instance dengan teks masing-masing tetap, frame induk mendapat auto layout, `dryRun` tidak mengubah apa pun, tampilan sesudahnya hanya bergeser paling banyak 2 px (judul diratakan auto layout), satu undo mengembalikan semuanya) |
| 2026-12-10 | Fase 3f/8–9 snapshot, `find_nodes`, `compare_reference`, render asinkron, `measure_text`: fmt, clippy `--all-targets -D warnings`, test `bidtech-portal` | lulus; 35 unit, 47 integration (4 baru: snapshot dipulihkan, undo satu langkah, sesi lain melihat desain yang dipulihkan dan kedua snapshot masih ada, snapshot file lain ditolak; `compare_reference` dengan render frame itu sendiri berbeda lebih sedikit daripada setelah warna diubah dan menyebut layer yang diubah; `render_start` screenshot dan PDF selesai sementara agen tetap bekerja, screenshot dibatasi 1400 px, PDF menjadi link `/x/`; `measure_text` lebih banyak baris dan lebih tinggi dengan `width`, lebih lebar dengan ukuran lebih besar, family yang tidak ada `fontFound: false`) |
| 2026-12-10 | Halaman `/admin/fonts` dipercantik: fmt, clippy `--all-targets -D warnings`, test `bidtech-portal`; stack lokal `p3l` (migrasi 6 di database lama) dengan RustFS; Playwright `fonts.spec.ts` | lulus; 35 unit, 43 integration. Playwright: kartu font tampil dengan font-nya sendiri (`@font-face` dari `/fonts/<id>` berstatus `loaded`), editor memuat Plus Jakarta Sans; screenshot halaman diperiksa (kartu "Tambah font", kartu font dengan "Aa", pangram, contoh ketebalan 300–800, keterangan Variable 200–800) |
| 2026-12-10 | Fase 3f/7 library font: fmt, clippy `--all-targets -D warnings` dan test `bidtech-portal`; clippy `figcraft-web` untuk wasm (tanpa `-D`: dua peringatan lama di `host_saves.rs` dan `ui-egui`, plus `merge_rescan` di `figcraft-text` upstream yang tidak terpakai di wasm, bukan dari perubahan ini); test `figcraft-web portal`; stack lokal `p3k` dengan RustFS; Playwright `fonts.spec.ts` | lulus; 35 unit (1 baru: bukan file font ditolak), 43 integration (2 baru: hanya admin dan dengan konfirmasi lisensi, file sama sekali saja, halaman editor menyebut `/fonts/<id>` dan file bisa diambil orang yang login, tanpa login tidak, hapus menghilangkannya; `install_font` ditolak untuk non-admin dan tanpa `licenceConfirmed`), 8 test unit web portal (1 baru: daftar font hanya dari situs sendiri). Playwright: admin menambah Plus Jakarta Sans lewat halaman, editor di browser memuatnya (`text.fonts`); font itu bukan font bawaan editor. Setelah restart portal memuat font dari bucket RustFS (`font library: Plus Jakarta Sans`) |
| 2026-12-10 | Fase 3f/6 S3: fmt, clippy `--all-targets -D warnings`, test `bidtech-portal`; shellcheck `local.sh`; stack lokal `p3j` dengan RustFS | lulus; 34 unit (3 baru: tanda tangan SigV4 sama dengan contoh resmi AWS "GET Object", membaca listing dan token halaman berikutnya, pengaturan `PORTAL_S3_*` dan secret tidak tampil di log), 41 integration. Stack lokal: `create-bucket` berhasil, `migrate-blobs` menyalin 0 blob (volume kosong), unggah aset lewat halaman Assets masuk ke bucket RustFS dan tidak ke volume, dibaca balik dengan byte sama, hapus aset menghapusnya dari bucket (404 sesudahnya) |
| 2026-12-10 | Fase 3f/5 unduhan dan `export_link`: fmt, clippy `--all-targets -D warnings`, test `bidtech-portal` | lulus; 31 unit, 41 integration (2 baru: unduhan `.figcraft` dari editor terbuka lagi sebagai desain, viewer 403, orang lain 404; `export_link` PNG bisa diunduh pembuatnya, orang lain 404, tanpa login ditolak, 404 setelah file masuk trash) |
| 2026-12-10 | Fase 3f/4 tool agen gambar: fmt, clippy `--all-targets -D warnings`, test `bidtech-portal` | lulus; 31 unit (2 baru: tabel alamat publik/privat IPv4 dan IPv6; http dan host privat ditolak sebelum transfer), 39 integration (1 baru: `create_upload` lalu `PUT` mentah menghasilkan aset, link kedua kali dan yang kedaluwarsa mendapat 410, `list_assets` memuatnya, `place_asset` menjaga proporsi, `place_image_url` ke 127.0.0.1, 10.x dan http ditolak). Pengambilan dari internet sungguhan belum diuji (perlu stack lokal) |
| 2026-12-10 | Fase 3f/3 aset: fmt, clippy `--all-targets -D warnings`, test `bidtech-portal` | lulus; 29 unit (4 baru: `Disk` menyimpan, membaca, menolak kunci di luar folder; gambar 6000×1500 diperkecil ke 4096×1024; bukan gambar ditolak), 38 integration (1 baru: editor mengunggah, gambar lebar diperkecil dengan proporsi tetap, teks ditolak, viewer melihat tapi tidak bisa mengunggah atau menghapus, orang tanpa akses mendapat 404, hapus folder permanen ikut menghapus aset) |
| 2026-12-10 | Fase 3f/2 kursor dan SVG: fmt, clippy, test `bidtech-portal` | lulus; 25 unit (1 baru: urutan layer yang dikunjungi kursor), 37 integration (1 baru: orang di file melihat kursor agen di tengah layer baru dengan label berisi namanya; `place_svg` membuat satu layer bernama, diskalakan proporsional ke `width`, di posisi yang diminta; teks bukan SVG ditolak) |
| 2026-12-10 | Fase 3f/1 stabilitas MCP: `bidtech-portal` fmt, clippy `--all-targets -D warnings`, test; shellcheck `portal-context.sh`; uji kering `portal-context.sh` (font diunduh dan dicek SHA-256) | lulus; 24 unit (2 baru: `document` menamai file yang terbuka, `opId`), 36 integration (1 baru: anotasi, `document` dengan id portal dan link juga setelah buka ulang, `saved: true`, `opId` sama dua kali membuat satu layer, jawaban SSE). Uji mutasi: tanpa cache `opId` tes gagal. Image dan stack lokal belum dibangun ulang |
| 2026-12-09 | Sinkron upstream kedua: 4 commit (`357560d7e`, tanpa konflik, tanpa dependency baru) | lulus: clippy native dan wasm32; portal 22 unit dan 35 integration, figcraft-web 78, ui-egui 2098; Playwright `p3h` 11/11 |
| 2026-12-09 | Fase 3c–3e: `bidtech-portal` fmt, clippy `-D warnings`, test; `figcraft-web` (native dan wasm32) dan `figcraft-ui-egui` clippy dan test | lulus: portal 22 unit dan 35 integration (Recents, thumbnail, undangan email, embed Share, lupa password: kode benar masuk, sesi lain berakhir, 5 salah membuat kode hangus); figcraft-web 78; ui-egui 2087. Uji urutan Recents gagal dua kali karena waktu seri, lalu diperbaiki (urutan selalu naik), lulus 5 kali berturut-turut |
| 2026-12-09 | Playwright `p3g` (11 tes) | lulus 11/11: tambahan home (Recents, gambar file, buang dengan konfirmasi), undangan email sampai di Mailpit dengan link yang berfungsi, lupa password lewat kode dari Mailpit langsung ke home, autosave (Ctrl+S tanpa download, layar loading hilang setelah file masuk) |
| 2026-12-09 | Sinkron upstream 61 commit | merge bersih setelah konflik di `apps/figcraft-web` diselesaikan; semua test di atas memakai hasil merge |
| 2026-12-09 | Fase 3b, `bidtech-portal`: fmt, clippy `--all-targets -D warnings`, test; `cargo xtask layers` | lulus; 22 unit, 29 integration (2 baru di `home.rs`: dokumen dari editor menjadi file di folder yang benar, ditolak tanpa token CSRF, ditolak di folder yang hanya boleh dilihat, isi bukan FigCraft ditolak; New board membuat board) |
| 2026-12-09 | Fase 3b, `figcraft-web`: fmt, clippy native `--all-targets -D warnings`, clippy target wasm32 (tanpa temuan di crate ini), test | lulus; 57 test (4 baru untuk `Guard`: file portal tidak pernah dikirim sebagai file baru walau sesinya berakhir, dokumen baru dikirim satu per satu dan sekali, Home baru setelah file bergabung, alamat home hanya di situs ini) |
| 2026-12-09 | Playwright dengan `p3b` lalu `p3c` | lulus 8/8 dua kali, termasuk `editor.spec.ts` baru: Ctrl+S tidak men-download, `file.new` di editor menjadi file portal lalu halaman membukanya, menutup file kembali ke home portal. Tes lama disesuaikan dengan kartu home baru (nama file diberikan lewat halaman Bagikan) |
| 2026-12-09 | Tampilan (screenshot Playwright, tema gelap dan terang, halaman login) | diperiksa; dua cacat diperbaiki di `p3c` (kolom cari melebar keluar sidebar; Account dan Connected apps terdorong keluar layar) |
| 2026-12-09 | Claude Code 2.1.337 (`claude mcp add --transport http` ke `https://figcraft.localhost/mcp`, scope local di folder scratch, TLS check dimatikan hanya untuk perintah itu karena sertifikat lokal self-signed) | sebagian: `claude mcp list` membaca 401 dan menampilkan "Needs authentication" (perilaku yang benar sebelum login). Login OAuth butuh orang di browser (`/mcp` di sesi interaktif), tidak dijalankan. Registrasi dihapus lagi |
| 2026-12-09 | Playwright dengan image `p3a` | lulus 7/7: tambahan `mcp.spec.ts` lewat Traefik (401 dengan alamat metadata, discovery, registrasi, login dan persetujuan di browser, PKCE, kode hanya sekali, refresh berotasi dan refresh lama 400, sesi MCP, `list_files`/`open_file`, persegi dari agen muncul di editor yang terbuka dengan nama "Claude Code … (Administrator)", batch terlarang ditolak, Putuskan mengeluarkan agen dan token jadi 401). Percobaan pertama gagal karena tes: `page.route` tidak menangkap redirect; diganti `waitForRequest` |
| 2026-12-09 | Lewat Traefik dengan `p3a` (curl) | lulus: kedua dokumen `.well-known` benar; `POST /mcp` tanpa token 401 dengan `WWW-Authenticate` berisi `resource_metadata`; `Origin` situs lain 403 |
| 2026-12-09 | Deploy lokal `p2a` ke `p3a` lewat `deploy.sh` (migrasi database 2 pada data yang ada) | lulus, sehat; database lama dipakai (akun admin dari Fase 1 tetap bisa login) dan tabel OAuth dari migrasi 2 dipakai oleh tes MCP. Isi file Fase 1–2 tidak dicek terpisah |
| 2026-12-09 | Test tambahan: `export` / `file.export` dengan path ditolak | lulus; uji mutasi: dengan `with_roots(None)` tes gagal |
| 2026-12-09 | `bidtech-portal` Fase 3: fmt, clippy `--all-targets -D warnings`, test; `cargo xtask layers` | lulus; 22 unit (5 baru: PKCE, redirect, allowlist), 27 integration (4 baru di `mcp_remote.rs`: discovery + DCR + PKCE + refresh berotasi + refresh lama ditolak; `/mcp` 401 tanpa token dengan `WWW-Authenticate`; agen Ada tidak bisa membuka file Bob; perintah terlarang ditolak langsung dan di dalam `batch`; persegi dari agen muncul live di editor Ada, lalu Putuskan di Aplikasi terhubung mengeluarkan agen dan token jadi 401). Uji mutasi: tanpa cek di dalam batch, tes batch gagal; tanpa `reconcile` dan `end_grant` saat memutus, tes edit-live gagal |
| 2026-12-09 | `bidtech-portal` Fase 2: fmt, clippy `--all-targets -D warnings`, test; `cargo xtask layers` | lulus; 17 unit, 23 integration (6 baru di `sharing.rs`: berbagi dan mencabut dari halaman, link share sampai dicabut, pindah mengubah akses lewat folder, trash/restore/hapus permanen, anggota tim, cari). Uji mutasi: tanpa `reconcile` di halaman bagikan, 4 tes gagal |
| 2026-12-09 | Playwright dengan image `p2a` | lulus 6/6: tambahan "viewer tidak bisa edit, dan mencabut aksesnya memutus editor yang terbuka" (edit viewer ditolak, edit pemilik tetap sampai, setelah Hapus editor viewer tidak lagi live dan halaman file 404) |
| 2026-12-09 | clippy figcraft-web target wasm32 | gagal di crate upstream `figcraft-text` (2 kode mati: `embedded.rs:17`, `fontdb.rs:1291`) tanpa craft-fonts; bukan dari perubahan ini (crate itu tidak disentuh). `cargo xtask wasm` lulus |
| 2026-12-09 | figcraft-web: fmt, clippy `--all-targets -D warnings`, test; `cargo xtask layers`; `cargo xtask wasm` | lulus; 53 test (2 baru: `portal.rs`) |
| 2026-12-09 | Upgrade lokal `p0a` ke `p1a` lewat `deploy.sh` | lulus setelah perbaikan: percobaan pertama gagal sebelum ada yang berhenti (`backup.sh` membaca compose baru). Kini backup menghentikan container per label project, dan install menyimpan compose rilis lama |
| 2026-12-09 | Portal lewat Traefik lokal | lulus: `/` 303 ke `/login`; `/login` dan `/healthz` 200; `/ws/healthz` 200; `/app/` tanpa login 303 ke `/login?next=/app/`; halaman tak dikenal 404; HSTS dan `nosniff`; HTTP 301 ke HTTPS |
| 2026-12-09 | Playwright (`tests/e2e-bidtech/run.sh`, Chromium SwiftShader) | lulus 5/5: login (password salah ditolak), folder dan file baru, editor live sebagai akun dengan hak edit, dua orang melihat edit satu sama lain (persegi dan rename), data tetap ada setelah restart portal |
| 2026-12-09 | Rollback `p1bad` (healthcheck selalu gagal) di atas `p1a` | lulus: kode 1, `p1a` sehat lagi, `.deployed-tag` tetap `p1a` |
| 2026-12-09 | Rollback lintas fase: `p1bad` di atas `p0a` | lulus: kode 1, dua container `p0a` sehat lagi dari compose Fase 0 yang disimpan; `run.sh check` sesudah upgrade lagi ke `p1a`: data utuh |
| 2026-12-09 | Backup malam, hapus isi volume, pulihkan dengan perintah README | lulus dengan file desain asli: `run.sh check` gagal pada data kosong (kontrol negatif), lalu lulus setelah restore |
| 2026-12-09 | shellcheck (semua skrip Bidtech + `run.sh`), actionlint workflow deploy | lulus; actionlint hanya catatan SC2029 lama |
| 2026-12-08 | shellcheck (7 skrip), `nginx -t` | lulus |
| 2026-12-09 | Fase 0 lokal lewat Traefik (`figcraft.localhost`, image `p0a`, wasm profil ringan) | lulus: `/` 302 ke `/app/`; `/app/` 200 dengan meta `figcraft-server` dan `figcraft-workspace`; wasm 200 `application/wasm`, gzip, `immutable`; HSTS dan `nosniff`; HTTP 301 ke HTTPS; `/ws/healthz` 200; upgrade WebSocket `/ws/` 101 |
| 2026-12-09 | IP allowlist | lulus: alamat di luar daftar mendapat 403 di `/app/` dan `/ws/`; di dalam daftar 200 |
| 2026-12-09 | `deploy.sh` dengan image rusak (`p0bad`, server tidak pernah sehat) | lulus: keluar dengan kode 1, log 50 baris, `p0a` jalan lagi dan sehat, `.deployed-tag` tetap `p0a`, backup deploy dibuat, data utuh |
| 2026-12-09 | `backup.sh nightly` lalu hapus data lalu pulihkan dengan perintah README | lulus: berkas kembali dengan pemilik 65532, server sehat. Catatan: store belum berisi file desain |
| 2026-12-08 | `cargo test -p figcraft-server` (container) | 143 lulus |
| 2026-12-08 | `bidtech-portal` setelah halaman web: fmt, clippy `-D warnings`, test | lulus; 17 unit, 17 integration (9 hub + 8 web: login dan batas percobaan, cookie `__Host-` HttpOnly Secure, CSRF dan Origin, halaman editor berisi tiket hanya untuk yang berhak, logout memutus editor, undangan sekali pakai, admin menonaktifkan memutus sesi, impor `.figcraft`, file statis) |
| 2026-12-08 | `bidtech-portal` (awal): fmt, clippy `-D warnings`, test | lulus; 2 unit (tabel peran), 9 integration (hub: tanpa tiket, tiket file lain, viewer lewat klien mentah ditolak `VIEW_ONLY`, cabut akses, naik peran, logout, trash, jalur manage/publish/resolve/team ditolak, admin hanya dari loopback) |

## Belum bisa dites

- **Deploy ke server kantor dan Traefik kantor**: dilarang oleh aturan kerja (tidak SSH, tidak deploy). Yang diuji adalah tiruannya di Docker lokal (`dev/local.sh`). Nama network, certresolver dan perilaku Traefik kantor belum diketahui.
- **Workflow GitHub Actions dan Secrets**: tidak boleh menyentuh GitHub. Workflow hanya dicek dengan actionlint; langkah-langkahnya diuji lewat skrip yang sama di stack lokal.
- **claude.ai**: claude.ai menghubungi connector dari cloud Anthropic, jadi butuh domain publik dengan HTTPS valid. Alur OAuth yang sama (discovery, DCR, PKCE, refresh) diuji dengan Playwright, tetapi belum dengan claude.ai sungguhan.
- **Login Claude Code sampai selesai**: butuh orang di browser. Sampai "Needs authentication" sudah dicek.
- **File asli tim media** (ukuran, memori browser), **WebSocket lebih dari 10 menit lewat Traefik kantor**: butuh file dan server asli (Fase 0 butir 5 rencana).

## Keputusan yang diambil sendiri

- **Satu proses portal**: hub di :47900 dan HTTP di :8080 dalam satu container; Traefik `/ws/` ke hub, sisanya ke portal. Alasan: satu database, pencabutan akses langsung tanpa jaringan antar-container.
- **Satu tiket per join** (link id `t-<id>`); setiap perubahan izin memanggil `reconcile()`, yang memutus sesi yang haknya berubah dan menghapus tiket yang sudah tidak berhak. Alasan: pencabutan berlaku seketika dan tiket bocor tidak bisa dipakai ulang.
- **Manage hub hanya dari loopback** dengan kunci acak per proses. Alasan: jalur admin hub tidak terbuka ke luar walau kunci bocor.
- **Bahasa portal**: teks memakai kunci Inggris (aturan 16) dengan tabel Indonesia di `src/i18n.rs`, dipilih dari `Accept-Language` (default Indonesia). Menyimpang dari aturan 16 (terjemahan di craft-i18n) karena craft-i18n tidak mencakup portal fork ini.
- **Sesi**: cookie `__Host-bt_session` (HttpOnly, Secure, SameSite=Lax), 14 hari (`PORTAL_SESSION_DAYS`); form memakai token CSRF per sesi plus cek `Origin`. Login dibatasi 10 gagal per email dan 50 per alamat per 15 menit.
- **Admin pertama**: `PORTAL_BOOTSTRAP_ADMIN_EMAIL/PASSWORD` hanya dipakai saat belum ada akun; alternatif tanpa secret: `docker compose exec figcraft-portal bidtech-portal invite-admin EMAIL`.
- **`PORTAL_SECRET_KEY` tidak dipakai**: sesi dan tiket disimpan sebagai hash SHA-256 di database, jadi tidak ada kunci tanda tangan. Docs dan `.env.example` disesuaikan di Fase 1.

- **Skrip snapshot halaman di kode Rust** (`apps/bidtech-portal/src/mcp/dom.rs`): JavaScript yang dijalankan agen di browser miliknya, bukan kode aplikasi; menyimpang dari aturan 11 seperti tes Playwright. Alasan: server tidak punya mesin browser, dan skrip harus sama dengan yang dibaca `import_dom`.
- **Deploy sadar compose per rilis**: `deploy.sh` menyimpan `.deployed-compose.yml` saat sukses dan rollback memakainya; sebelum file baru disalin, workflow (dan `local.sh install`) menyimpan `compose.yml` rilis lama bila rilis itu belum punya `.deployed-compose.yml`. Alasan: Fase 0 punya dua service, portal satu; rollback lintas fase butuh compose lama.
- **Backup menghentikan container per label** `com.docker.compose.project=figcraft`, bukan per compose file. Alasan: compose yang ada di folder bisa sudah milik rilis berikutnya.
- **Tidak ada hook Share/Home di `ui-egui`**: dicek bahwa editor tidak menampilkan link berisi tiket ke tamu (popover Share tamu hanya alamat server dan hak akses; link komentar `figcraft://comment/<id>`; daftar Online butuh manage yang ditolak hub portal). Alasan: tidak perlu untuk keamanan, dan menghindari perubahan pada kode upstream. Kembali ke portal lewat tab/Back browser.
- **Pemindah tetap pemilik**: memindahkan file/folder memberi pemindah grant Owner eksplisit bila aksesnya dari folder lama. Akses dari folder yang ditinggalkan hilang (seperti Figma).
- **Link share hanya untuk file**, peran maksimal Editor, token ditampilkan sekali (disimpan hash).
- **Hapus permanen folder** menghapus seluruh isinya, termasuk dari store hub. Isi tempat sampah tidak dihapus otomatis.
- **OAuth hanya dengan registrasi dinamis (DCR)**, bukan Client ID Metadata Document. Alasan: claude.ai dan Claude Code mendukung DCR; CIMD butuh mengambil URL dari luar dan menambah permukaan serangan. Client hanya publik (tanpa secret) dengan PKCE S256; redirect harus HTTPS, atau HTTP ke loopback (port bebas, untuk Claude Code). Registrasi dibatasi 30 per jam per alamat.
- **Refresh token berotasi**; refresh dari client lain mencabut seluruh grant. Token akses 1 jam, refresh 30 hari, kode 10 menit; semua disimpan hash.
- **Satu thread worker per sesi MCP** (bukan per file): sesi engine headless yang join ke hub dengan tiket Mcp 12 jam milik orang itu, jadi agen punya hak orang itu saja dan editnya live sebagai "Nama klien (Nama orang)". Maks 4 sesi per orang, 32 total, mati setelah 30 menit diam.
- **Allowlist perintah** (namespace desain plus beberapa perintah persis), dicek rekursif di setiap langkah `command.batch` (maks 8 tingkat). Tool berbasis path file dan kontrol UI dimatikan; `Roots::none()`.
- **`/mcp` hanya JSON** (Streamable HTTP tanpa SSE): GET 405. Cukup untuk alat request/response; notifikasi server tidak dikirim.
- **Sesi MCP hanya di memori**: setelah portal restart atau deploy, sesi MCP hilang (Claude mendapat 404 dan memulai `initialize` lagi sesuai spesifikasi); token dan aplikasi terhubung tetap ada di database.
- **`export` agen mengembalikan hasil di balasan**, tidak menulis file di server; link unduh export (rencana) belum dibuat.
- **Satu home = portal bergaya FigCraft** (keputusan operator). Warna dari token tema FigCraft; teks galat dan tepi kolom isian memakai warna sendiri yang memenuhi 4.5:1 dan 3:1. Font Inter disajikan dari craft-fonts yang tertanam di binary portal; craft-fonts rev yang dipakai tidak memuat Archivo, jadi wordmark memakai Inter SemiBold seperti aplikasi FigCraft tanpa Archivo.
- **File baru dari home bernama "Untitled"** dan langsung terbuka di editor (seperti FigCraft); nama diganti lewat Bagikan.
- **Editor portal mengirim dokumen baru ke portal** dengan mendeteksi dokumen yang bukan file portalnya dan tidak disinkron sesi live mana pun. File portal halaman itu diingat sejak bergabung dan tidak pernah dikirim, supaya orang yang aksesnya dicabut tidak mendapat salinan sebagai file baru. Save As di mode portal sama dengan Save (menunggu konfirmasi server); unduhan `.figcraft` belum ada.
- **IP allowlist terbuka (`0.0.0.0/0`)**: keputusan operator 2026-12-09. Alasan: claude.ai, link undangan dan reset password, dan kerja di luar kantor. Pengaman: login di semua halaman, token di MCP, batas percobaan login, batas kode reset dan undangan. `IP_ALLOWLIST` tetap wajib di workflow supaya nilainya selalu disengaja; nilai produksi diisi operator di GitHub Variables.
- **Workflow upstream dihapus dari fork** (permintaan operator 2026-12-09): hanya `deploy-bidtech.yml` yang tersisa. Alasan: `release.yml`, `nightly-sign.yml` dan `notify-services.yml` butuh secret storytold; sisanya build multi-OS di setiap push yang di repo privat memakan menit berbayar. Penghapusan dipilih daripada penanda `if:` per job karena konfliknya saat sinkron hanya jenis "dihapus di sini, diubah di upstream", yang dibereskan otomatis oleh `packaging/bidtech/dev/sync-upstream.sh`. Skrip itu diuji di salinan repo dengan upstream tiruan: workflow yang diubah upstream (konflik) dan workflow baru (tanpa konflik) sama-sama terbuang, perubahan lain masuk; uji pertama menemukan `git rm` perlu `-f` untuk workflow baru yang sudah ter-stage, lalu diperbaiki.
- **Tes Playwright di `tests/e2e-bidtech/` (TypeScript)**: bukan kode aplikasi, jadi aturan 11 (Rust saja) tidak dilanggar untuk aplikasi; dijalankan di image Playwright, tanpa Node di komputer ini. Lisensi paket: Apache-2.0 dan MIT.

## Masalah

- Checkout Windows memakai CRLF (`core.autocrlf=true`), sehingga `packaging/env.sh` tidak bisa membaca versi dari `Cargo.toml` di container Linux. Diatasi di `dev/build-images.sh`: versi dibaca di sini dan dikirim sebagai `FIGCRAFT_VERSION`. CI (checkout Linux) tidak terdampak.
- Build wasm release (LTO fat) dengan 6 job membuat VM Docker Desktop (sekitar 6 GB) kehabisan memori; daemon berhenti menjawab (HTTP 500). `dev/build-images.sh` kini membatasi build web ke 3 job (`WEB_CPUS`). Dengan 3 job pun link akhir (LTO fat) dimatikan karena kehabisan memori. Keputusan: image **lokal** membangun wasm dengan LTO thin dan 8 codegen unit (batas ukuran dinaikkan ke 60 MiB khusus lokal); CI dan produksi tetap memakai profil `web-release` asli. `WEB_FULL=1` memakai profil asli bila memori cukup. Alternatif (menaikkan memori VM lewat `.wslconfig`) tidak diambil karena mengubah pengaturan komputer operator.
- `local.sh host` dulu menjalankan perintah lewat entrypoint image `docker:cli`, yang mengubah `rm ...` menjadi `docker rm ...` (diam-diam tidak menghapus apa pun). Diperbaiki dengan `--entrypoint ""`.
- Docker Desktop sempat mati sendiri (kemungkinan tertutup semalam) dan sekali macet; dijalankan ulang dengan `docker desktop start/restart`. Container proyek lain di komputer ini tidak disentuh (semuanya sudah berhenti sebelumnya).

## Pembersihan Docker (2026-12-09)

Dihapus: stack lokal lewat `local.sh clean` (container portal, Traefik dan registry lokal, network, volume `figcraft-data` dan `figcraft-local-registry`, image `localhost:5000/bidtech/*` dan `figcraft-local-host`, isi `/opt/figcraft-local`), volume `figcraft-dev-*` dan `figcraft-e2e-node`, image `figcraft-dev-rust`, Playwright `v1.62.0-noble`, `rhysd/actionlint`, `koalaman/shellcheck-alpine:latest`, `registry:2`, `traefik:v3`, `alpine:3`.
Dibiarkan karena tidak pasti dibuat oleh pekerjaan ini: `rust:1-bookworm`, `koalaman/shellcheck-alpine:stable`, `koalaman/shellcheck:stable`, `nginxinc/nginx-unprivileged:stable-alpine`, dan volume anonim. Container, volume dan image proyek lain tidak disentuh. Stack bisa dibuat ulang dengan perintah di bagian terakhir (build pertama memakan waktu lama karena cache ikut terhapus).

## Langkah berikutnya (untuk operator)

1. Review commit `999604533..HEAD` di `main` lokal, lalu push bila disetujui.
2. Siapkan GitHub Variables dan Secrets sesuai `packaging/bidtech/README.md`, dan server (folder `/opt/figcraft`, user deploy, network Traefik). (Workflow upstream sudah dihapus dari fork; tidak perlu dinonaktifkan.)
3. Deploy pertama ke `figcraft.bidtech.co.id`, buat administrator pertama, lalu cek di server asli: login, dua browser, WebSocket lama lewat Traefik kantor, backup malam dan uji restore.
4. Longgarkan `IP_ALLOWLIST` agar claude.ai bisa menjangkau `/mcp` dan `/oauth/*`, lalu tambahkan connector di claude.ai dan Claude Code (`/mcp` untuk login).
5. Uji dengan file asli tim media (Fase 0 butir 5).
6. Fase 4 sudah dikerjakan lokal (aset, unduhan, export link, S3/RustFS, library font, snapshot, render asinkron, `measure_text`, `import_dom`, `tidy_structure`): ulangi evaluasi MCP dari claude.ai dan Codex di server asli setelah deploy, dengan daftar alat baru di `packaging/bidtech/README.md`.

## Menjalankan stack lokal dan Playwright

Butuh Docker Desktop dan Git Bash. Tidak ada Rust atau Node di Windows: semuanya jalan di container.

```bash
packaging/bidtech/dev/local.sh up          # Traefik dan registry lokal
packaging/bidtech/dev/local.sh build p3a   # build image portal (wasm profil ringan), push ke registry lokal
packaging/bidtech/dev/local.sh install     # salin compose dan skrip ke /opt/figcraft-local, tulis .env
packaging/bidtech/dev/local.sh deploy p3a  # deploy.sh, dengan rollback bila tidak sehat
# buka https://figcraft.localhost/ (terima sertifikat self-signed), masuk sebagai
# admin@example.com / local-test-password (akun tes stack lokal saja)
tests/e2e-bidtech/run.sh                   # semua tes Playwright, restart portal, lalu tes @after-restart
tests/e2e-bidtech/run.sh check             # hanya tes @after-restart (setelah deploy, rollback, restore)
packaging/bidtech/dev/local.sh backup      # backup.sh nightly
packaging/bidtech/dev/local.sh clean       # hapus semua yang dibuat perintah di atas
```

Test Rust: `DEV_CPUS=6 bash packaging/bidtech/dev/cargo.sh --run bash -c 'cargo test -p bidtech-portal'` (container `rust:1-bookworm`; volume cache `figcraft-dev-*`).

## Arsip: rencana link prototipe HTML dan brief desain (2026-12-13 s.d. 2026-12-16, selesai)

Dipindah dari `rencana-prototype-dan-brief.md` pada 2026-12-22 (permintaan operator: rencana lama digabung sebagai arsip). Semua langkah selesai.

Disetujui operator 2026-12-13. Dokumen ini adalah daftar kerja jangka panjang. Setiap langkah yang selesai dicentang di sini dan di `progres.md` (bagian "Sedang dikerjakan"), dengan catatan apa yang dijalankan dan diukur.

Kebijakan fork (keputusan operator 2026-12-13):
- Fork ini milik Bidtech. Pekerjaan tidak dikirim sebagai PR ke storytold/figcraft.
- Aturan `AGENTS.md` yang bertentangan dengan kebutuhan Bidtech gugur. Setiap pengecualian dicatat di `packaging/bidtech/README.md` › "Pengecualian aturan khusus fork Bidtech".
- Fitur prototipe baru dari upstream dikurasi, lalu dimodifikasi bila perlu.

### Jalur A: link prototipe

#### Masalah (diukur di production 2026-12-13)
Link `/e14e0abb/masterkos-dashboard-kos-melati/mastersewa`, Chrome 1400×900:
- Saat diam 127 FPS; saat scroll **2,5 FPS**, satu frame bisa sampai 715 ms.
- Unduhan: wasm editor 30,8 MB (15 MB gzip). Saat memuat muncul dialog editor "Opening as a new file".
- Pindah layar terasa berat. Ini dari membaca kode, belum diukur.

#### Penyebab
- `pin_sidebars` (`apps/bidtech-portal/src/prototype.rs`) menandai sidebar sebagai `Fixed`. Akibatnya presenter memakai jalur scroll di dalam frame (`crates/ui-egui/src/present/layout.rs`).
- Di jalur itu setiap langkah scroll membuat dokumen tampilan baru, sehingga seluruh frame dirender ulang di CPU, di thread utama (`present/actions.rs`).
- Layar baru juga dirender sinkron saat pertama dibuka.
- Halaman prototipe menjalankan editor utuh.

#### Keputusan operator
- Link publik disajikan dari ekspor HTML prototipe FigCraft (`file.exportPrototypeHtml`), yang disempurnakan dengan:
  - teks bisa diseleksi
  - lapisan tertahan dan menempel
  - overlay
  - video
  - *change to*
  - **smart animate (dikerjakan sekarang)**
  - mode device **dengan bingkai perangkat digambar**
- HTML dibangun di latar belakang selama orang mendesain, bertahap: hanya bagian yang berubah yang dirender ulang. Saat link dibagikan, hasilnya sudah jadi.
- Presenter wasm **juga diperbaiki**. Presenter ini tetap menjadi cadangan untuk prototipe yang memakai sesuatu yang belum bisa diputar HTML.

#### Arsitektur
- **Satu generator, dua keluaran:**
  - `SingleFile`: file offline seperti sekarang, gambar sebagai data URI.
  - `Site`: aset ditulis sebagai file bernama hash isi.
- **Layar berlapis:**
  - gambar latar, yang dirender dari salinan dokumen dengan layer terpisah disembunyikan;
  - di atasnya: lapisan tertahan dan menempel, komponen interaktif (satu gambar per varian), `<video>`, baris teks transparan, dan sprite smart animate.
- **Cache per layer:** `same_picture` dipindah dari ui-egui ke `figcraft-render`. Layer yang tidak berubah memakai gambar lamanya. HTML-nya sendiri murah, jadi selalu dibuat ulang utuh.
- **Skrip runtime menjadi file `.js` sungguhan** (`export_html/runtime/*.js`). Isinya dipindah apa adanya dulu, lalu diperluas.
- **Builder di portal:**
  - Pemicu: hook `PortalBackend::changed` di hub (dokumen live, tanpa ikut masuk sebagai pengunjung).
  - Satu thread. Build dijalankan setelah 2 detik tanpa edit, paling lama tiap 10 detik selama orang mengedit.
  - Aset disimpan di blob `protos/<code>/...`. Tabel `proto_builds` lewat migrasi 11. Dua build terakhir disimpan, aset yang tidak terpakai dibersihkan.
  - HTML disajikan bila hasil build tidak memuat fitur yang masih diblokir; selain itu memakai presenter wasm.

#### Langkah
- [x] **A0 — Presenter wasm diperbaiki:**
  - isi yang ter-scroll dan lapisan tertahan/menempel dirender sekali, lalu digabung dengan geseran tiap frame;
  - layar tujuan link disiapkan saat diam;
  - pemuat khusus prototipe (tanpa dialog editor);
  - `pin_sidebars` tetap dipakai.
  - Target: scroll MasterSewa ≥ 50 FPS.
- [x] **A1 — Restrukturisasi ekspor:** skrip menjadi file, sink keluaran, cache layer, `same_picture` dipindah. Tanpa perubahan perilaku; 36 tes tetap lulus. Selesai: `export_html/runtime/{nav,vars}.js`, `figcraft_engine::{Assets, Inline, ScreenCache, prototype_page}`, `figcraft_render::same_picture`; tes baru: ekspor ulang hanya menggambar layar yang berubah.
- [x] **A2 — Builder dan penyajian di portal:**
  - hook hub, thread builder, migrasi 11, blob, rute aset, cadangan wasm;
  - poster layar pertama saat wasm dimuat.
  - Selesai: `apps/bidtech-portal/src/proto_html.rs` (`Feed` diisi hub di `PortalBackend::changed`, thread `proto-html`, tenang 2 s / paling lama 10 s), migrasi 12 `proto_builds` (migrasi 11 dipakai B4), blob `protos/<code>/<hash>.png`, rute `/p/{code}/a/{name}` (immutable), sapu gambar yang tak dipakai. HTML disajikan hanya untuk tampilan yang ada di `VIEWS` (sekarang `fit`) dan bila `left_out` kosong; selain itu presenter wasm. Fill dan device menyusul di A3. Poster ditunda: layar memuat dari A0 sudah menggantikan dialog editor.
- [x] **A3 — Tampilan dan teks:**
  - mode penuhi lebar, muat layar, dan device dengan bingkai;
  - lapisan tertahan dan menempel;
  - teks bisa diseleksi (span transparan per baris dari `figcraft_text::layout_node`).
  - Selesai 2026-12-13. Bingkai perangkat: geometrinya pindah ke `figcraft_doc::device_body` (bezel, outset, bagian badan, kaca, kamera), dipakai presenter egui (`present/device.rs`) dan ekspor HTML (`Layout::Device`: SVG badan di bawah kotak layar, kaca di atasnya; layar lebih tinggi dari perangkat menggulir di dalamnya; prototipe responsif mengikuti ukuran layar). `file.exportPrototypeHtml {layout: fit|fill|device}`. Portal membangun `?view=device` untuk tiap link; perangkat bernama (`&device=…`) dibangun sejak pertama dibuka.
- [x] **A4 — Overlay:**
  - tumpukan overlay, posisi (termasuk Manual dan relatif ke pemicu), latar gelap, tutup saat klik di luar;
  - transisi terbalik saat ditutup;
  - Back menutup overlay teratas; navigate membersihkan semua overlay.
  - Selesai 2026-12-13: `runtime/overlay.js`. Overlay dibuka, ditukar dan ditutup lewat `go()` yang sama dengan navigasi (`ov:k`, `close`), jadi bekerja dari klik, mouse enter/leave, drag, after delay dan program variabel. Hanya while hovering/pressing yang tetap dilaporkan. Posisi mengikuti `overlay_rect`/`anchored_overlay_rect` presenter, termasuk Manual dan relatif ke pemicu (di dalam/luar). Latar dan overlay dipotong ke layar dasar (layar perangkat di tampilan device). Transisi sama dengan presenter dan dibalik saat ditutup; after delay di overlay dihitung sejak overlay dibuka.
- [x] **A5 — Video:**
  - elemen `<video>` dengan autoplay, loop dan muted sesuai desain;
  - aksi play/pause/mute/skip;
  - pemicu "after video ends" dan "video time".
  - Selesai 2026-12-13: `export_html/video.rs` dan `runtime/video.js`. Layer yang fill teratasnya video (persegi atau frame, tanpa putaran atau cermin) digambar tanpa fill itu, dan di atasnya diletakkan elemen `<video>` (object-fit cover/contain mengikuti mode skala, sudut membulat, opasitas). Autoplay, loop dan muted mengikuti desain; jam video diulang saat layar tiba atau overlay dibuka, dan video berhenti saat overlay ditutup. Aksi play/pause/mute/skip lewat `go()` (`vid:<id>:<op>:<detik>`); pemicu after video ends dan video time dari event `ended`/`timeupdate` (juga saat video berulang). Video butuh file terpisah: ekspor `{folder}` dan halaman portal menyimpannya, file tunggal mandiri melaporkannya sebagai yang ditinggalkan. Portal melayani Range (206) untuk aset agar video bisa diputar dan dilompati.
- [x] **A6 — Change to:**
  - varian yang bisa dicapai dirender per keadaan, termasuk reflow auto layout lewat `normalize`;
  - hotspot dan teks per keadaan;
  - klik, hover (kembali saat kursor pergi), mouse enter/leave, after delay.
  - Selesai 2026-12-13: `export_html/states.rs` dan `runtime/state.js`. Untuk tiap instance yang menjadi target change to di layar, varian yang bisa dicapai lewat change to dikumpulkan (maks. 16). Tiap varian dibuat seperti di presenter (ganti komponen, `normalize`, `play_interactions`) lalu digambar sebagai gambar sendiri di atas ruang kosong pada gambar layar, dengan tautan, teks dan after delay-nya sendiri. Varian yang mengubah ukuran dan memindahkan layer lain menggambar layer terdekat di sekitarnya yang di luarnya tidak ada yang bergeser, sesuai ukuran di varian itu. Klik, mouse enter/leave, while hovering/pressing (kembali saat berakhir), drag dan after delay (dihitung sejak varian tampil) lewat `go('st:…')`; dissolve memudar, smart animate dan transisi lain dimainkan sebagai dissolve dan dilaporkan. Keadaan kembali ke awal saat layar tiba atau overlay dibuka, seperti presenter (Back juga kembali ke awal, sedangkan presenter memulihkan keadaan sebelumnya). Dilaporkan dan tetap cadangan presenter: instance di layer fixed/sticky, di sekitar video, yang mengubah ukuran layar, dua instance yang menata ulang layer yang sama, dan layer lain yang menutupi instance.
- [x] **A7 — Smart animate:**
  - layer dicocokkan dengan `match_layers`;
  - sprite dianimasikan bergaya FLIP (posisi, ukuran, putaran, transparansi, crossfade isi), layer tanpa pasangan memudar;
  - berlaku untuk layar ke layar dan varian ke varian.
  - Bagian 1 selesai 2026-12-13 (layar ke layar): `export_html/smart.rs` dan `runtime/smart.js`. Pasangan layer paling dangkal yang berbeda (posisi, ukuran, putaran, opasitas, fill, stroke, sudut) menjadi sprite: gambar layer di layar asal dan tujuan, digerakkan dari kotak ke kotak dengan easing tautan sambil di-crossfade; sisa layar memudar dari gambar layar tanpa sprite itu. Back memutar animasi terbalik. Layer di layer fixed/sticky, komponen interaktif dan video ikut memudar bersama layarnya. Lebih dari 48 sprite: dissolve, dilaporkan. Putaran dan warna didekati dengan crossfade gambar kotak pembatas. Bagian 2 selesai 2026-12-13 (varian ke varian): change to dengan smart animate dari dalam komponen memakai sprite yang sama di antara dokumen kedua varian, dalam kotak gambar varian (`SV`, diputar `state.js` lewat `SM.flip`); change to smart animate yang dipicu dari luar komponen tetap dissolve dan dilaporkan. Overlay tetap mengikuti aturan presenter (smart animate = dissolve).

- [x] **A8 — Scroll di dalam layar** (keputusan operator 2026-12-14, jalan B: tutup celah utama dulu, baru cabut WASM; pemicu: Page 1 Masterkos kembali ke presenter karena dua frame "Content Container" yang menggulir di dalam "Main Area"):
  - frame di dalam layar yang menggulir (overflow horizontal/vertikal/keduanya) digambar sebagai kotak gulir sendiri di tempatnya: gambar layar tanpa isinya, isinya dalam kotak `overflow:auto` seukuran frame;
  - tautan, teks, video, komponen interaktif dan layer fixed/sticky di dalamnya ikut kotak itu;
  - scroll to ke layer di dalamnya menggulir kotak itu (lalu layarnya), seperti presenter.
  - Selesai 2026-12-14 (`export_html/boxes.rs`): kotak `.sb` dengan gambar isi (frame dibesarkan ke seluruh isinya, latar frame tetap di gambar layar), teks dan tautannya (diambil dari frame yang dibesarkan, sehingga tautan di luar pandangan tetap ada); scroll to `sc:x:y:ms:bN:ix:iy`; scrollbar kotak disembunyikan seperti presenter, scrollbar layar tetap. Masih dilaporkan (frame tampil apa adanya): frame menggulir di dalam frame menggulir, di dalam layer fixed/sticky, yang bersinggungan dengan komponen interaktif atau berisi video, yang diputar; layer fixed/sticky di dalam kotak ikut menggulir (dilaporkan). Tes: `a_frame_that_scrolls_inside_a_screen_scrolls_in_a_box_with_its_links_and_text`. Page 1 Masterkos diekspor lokal: hanya peringatan frame tersembunyi tersisa; di Chromium kotak "Content Container" menggulir 408 px tanpa menggeser jendela, tombol "Lihat kamar" yang terlihat setelah digulir pindah ke #s5, tanpa error.
- [x] **Bar sistem perangkat** (permintaan operator 2026-12-14): toggle "safe area" untuk mockup ponsel (status bar jam/sinyal/Wi-Fi/baterai di atas layar dan home bar di bawah) dan tablet (status bar saja); untuk laptop dan desktop toggle "browser preview": jendela browser di atas layar, ditambah menu bar di MacBook dan taskbar gelap di Desktop (dengan logo Windows, keputusan operator). Satu geometri di `crates/doc/src/device_bars.rs` dipakai presenter dan HTML. Bar ponsel/tablet menimpa layar seperti di perangkat. Bar browser memakan bagian atas (dan taskbar bagian bawah) layar: perangkat tetap berukuran sama, dan prototipe tampil di halaman yang lebih pendek di antaranya, yang bisa di-scroll (keputusan operator 2026-12-14). Desktop kini 1920×1080 (16:9), begitu juga preset frame Desktop. `/{kode}` dan `/{kode}/{file}` dialihkan ke alamat lengkap link dengan nama file dan page terbaru. Pengaturan per page `proto.settings {systemBars}` (CLI/MCP), di presenter lewat Options › "Show safe area"/"Show browser preview", di halaman link lewat tombol di pojok kanan bawah (awalnya mengikuti file, `?bars=1` atau `0` di link menimpanya). Warna ikon status mengikuti warna layar yang tampil. Dynamic island diturunkan 12 pt agar sesuai perangkat asli. Tes: `a_devices_system_bars_lie_over_a_phones_screen_and_round_a_desktops_which_a_button_shows`, `every_devices_bars_lie_on_its_screen_and_a_browsers_leave_a_page_between_them`; dicek di Chromium untuk iPhone, Android, iPad, MacBook dan Desktop (tombol menyalakan/mematikan, tanpa error).
- [x] **A9 — Variabel di layar:**
  - teks yang terikat variabel string/number digambar sebagai teks HTML (font, ukuran, warna, perataan sesuai desain) dan diperbarui skrip saat variabelnya berubah;
  - fill/stroke yang terikat variabel warna, dan variabel warna di ekspresi, dihitung skrip;
  - properti lain yang terikat variabel (ukuran, visibilitas): visibilitas dihidupkan, sisanya dilaporkan.
  - Bagian 1 selesai 2026-12-14 (`export_html/live.rs`): teks yang karakternya terikat variabel string/number yang diubah prototipe (set variable, set variable mode pada koleksinya, atau alias darinya) dikeluarkan dari gambar dan digambar sebagai teks HTML (`.vx span`: font, berat, miring, line height, letter spacing, perataan horizontal/vertikal, kapitalisasi, warna solid, opasitas; ukuran font mengikuti lebar layar); `vars.js` mengisinya ulang setelah tiap program dan saat hover/press dibatalkan. Teks multi-gaya, berputar, di path atau berwarna gradien tetap gambar. Catatan "bound to variables" kini hanya muncul untuk properti lain yang terikat variabel yang benar-benar diubah prototipe (sebelumnya muncul untuk setiap set variable, sehingga link jatuh ke presenter). Font mengikuti nama keluarga desain bila terpasang di perangkat penonton, selain itu sans-serif. Tes: `text_bound_to_a_variable_the_prototype_changes_shows_it_as_text_out_of_the_picture`; dicek di Chromium: penghitung 0→3 setelah tiga klik, label berganti saat mode diganti, tanpa error.
  - Bagian 2 selesai 2026-12-14: variabel warna kini dijalankan skrip (nilai hex; set variable warna dan warna di ekspresi berjalan; yang dicampur atau dibuat transparan lewat variabel tetap dilaporkan). Layer yang visibilitas, warna fill/stroke/efek, opasitas atau radiusnya mengikuti satu variabel yang diubah prototipe digambar sekali per nilai yang bisa diambil variabel itu (nilai tiap mode ditambah nilai yang di-set aksi; boolean lewat ekspresi = benar/salah; maks. 8), di luar gambar layar dengan ruangnya tetap; `vars.js` menampilkan gambar yang cocok (`img.vl`). Warna teks hidup mengikuti variabel warna (`data-c`). Masih dilaporkan: visibilitas yang menggeser layer lain di auto layout, ukuran dan properti lain yang mengubah tata letak, layer yang mengikuti lebih dari satu variabel, nilai yang tak bisa ditentukan, layer di dalam layer fixed/sticky, kotak scroll atau komponen interaktif. Tes: `layers_whose_look_follows_a_variable_are_drawn_once_per_value_and_shown_by_it`; dicek di Chromium: badge muncul/hilang tiap klik, swatch merah→biru, teks Hi→Bye ikut biru, tanpa error.
- [x] **A10 — Pemicu keyboard/gamepad:** key press dan key release (kombinasi tombol, tahan sekian lama) lewat `keydown`/`keyup`; tombol gamepad lewat Gamepad API; aturan presenter (layar yang tampil, overlay teratas).
  - Selesai 2026-12-14 (`runtime/keys.js`): tiap key press/release di layar menjadi tautan tersembunyi `<a hidden data-key="mods:KEY" [data-up] [data-hold=ms]>` (dengan transisinya, atau program bila mengubah variabel). Skrip mengikuti aturan presenter: dicari di layar yang tampil (overlay teratas lebih dulu); press tanpa hold langsung jalan, press dengan hold jalan setelah ditahan selama itu (dilepas lebih cepat = batal); dari release yang syarat holdnya terpenuhi, yang hold-nya paling lama yang jalan; tombol yang dipakai prototipe tidak menggulir halaman. Kombinasi Ctrl/Alt/Shift/Meta harus persis; huruf dan angka dibaca dari posisi tombol (Shift+1 tetap "1"). Gamepad lewat Gamepad API (tata letak standar, dipantau selama ada controller). Masih dilaporkan: pemicu tombol di dalam komponen interaktif. Tes: `key_and_gamepad_presses_and_releases_are_links_the_page_follows`; dicek di Chromium: Panah kanan tanpa Shift diam, Shift+Panah kanan pindah layar, K ditahan 100 ms diam dan 400 ms pindah, Ctrl+Alt+1 dua kali menambah variabel jadi 2, tombol A gamepad tiruan ditahan 300 ms diam dan 1 detik pindah, tanpa error.
- [x] **A11 — Jeda dan transisi yang masih hilang:** jeda pada mouse enter/leave/down/up; transisi pada after delay, while hovering dan while pressing; tautan kedua dan seterusnya dalam satu interaksi.
  - Selesai 2026-12-14: jeda mouse enter/leave (`data-enter-w`/`data-leave-w`) dan mouse down/up (dijalankan sebagai program, `data-down-w`/`data-up-w`) ditunggu skrip dan dibatalkan bila layar berganti; after delay memainkan transisinya; while hovering dan while pressing memainkan transisinya saat mulai dan kebalikannya saat berakhir (smart animate juga lewat sprite). Interaksi dengan lebih dari satu aksi menjadi program yang menjalankan semuanya berurutan seperti presenter (mis. pindah layar lalu membuka overlay di atasnya: overlay tidak ikut ditutup oleh perpindahan layar). Masih dilaporkan: while hovering/pressing hanya menampilkan layar dari navigate pertamanya. Tes: `every_action_of_an_interaction_plays_in_order_and_pointer_triggers_wait_their_delay` dan enam tes lama diperbarui; dicek di Chromium: klik pindah ke Next lalu overlay terbuka dan tetap terbuka, mouse enter berjeda 400 ms belum jalan di 200 ms dan pindah di 600 ms, hover memainkan dissolve masuk dan keluar, tanpa error.
- [x] **A12 — WASM dicabut dari link prototipe:**
  - link prototipe selalu HTML; yang masih belum diputar diberitahukan di halaman (bukan diam-diam);
  - saat build ulang setelah deploy, build sebelumnya tetap disajikan; link baru tanpa build menampilkan halaman "sedang disiapkan" yang memuat ulang sendiri;
  - presenter WASM tetap untuk editor (Present di editor), hanya link publik yang berubah.
  - Selesai 2026-12-15 (`web/prototype.rs`, `proto_html.rs`): link selalu menyajikan build HTML terakhir (build lama tetap tampil selama build ulang); yang belum diputar disebut dalam catatan kecil di pojok kiri bawah yang bisa ditutup. Link tanpa build menampilkan "Prototipe sedang disiapkan…" yang memuat ulang sendiri tiap 3 detik. Page yang dihapus dari file atau tanpa layar tidak lagi jatuh ke presenter: builder menyimpan alasannya dan link menampilkan pesan yang jelas (404). Link yang tak bisa dibuat lagi (pembuat link dan file kehilangan akses edit) atau file di tempat sampah: "Link prototipe ini sudah tidak berlaku." `/p/{kode}/file` tetap ada untuk presenter editor. Tes portal diperbarui: link tidak pernah memuat editor, dan halaman yang belum memutar sesuatu tetap HTML dengan catatannya.

Target: layar pertama HTML < 2 detik, scroll ≥ 55 FPS, scroll cadangan wasm ≥ 50 FPS. Tampilan HTML dibandingkan dengan presenter wasm (tangkapan layar Playwright) memakai file uji dengan satu contoh tiap fitur.

### Jalur B: brief desain digabung dengan design system dan review upstream

#### Dasar
Kritik brief desain MCP diterima operator (2026-12-13):
- **Upstream lebih matang** dalam membuat token design system (`crates/agent/src/brief.rs`), memeriksa hasil (`design.audit`/`design.fix`, 26 aturan) dan template komponen starter.
- **Brief portal lebih matang** dalam menggali kebutuhan (3 mode, asal jawaban, bertanya bertingkat), tersimpan antarsesi, dan bisa dipakai di portal.

Keduanya digabung: kematangan upstream dipakai, kekurangannya ditambah sesuai kebutuhan Bidtech.

#### Langkah
- [x] **B4 — Perbaikan cara bertanya:**
  - elicitation yang ditolak atau dibatalkan turun ke cara bertanya berikutnya (form `ui://`, lalu teks), bukan ke autopilot;
  - autopilot hanya bila orangnya sendiri memilih "Lewati, putuskan sendiri";
  - pilihan "Tanya lagi" mengizinkan ronde tambahan;
  - asal jawaban dicatat (`via: elicitation|form|agent`).
- [x] **B1 — Satu perintah design system di engine:**
  - generator upstream dipindah ke `figcraft-engine` sebagai `design.system {spec}`;
  - `design.components` membuat Button, Input dan Card dari kit starter, **terikat ke variabel Theme dan Sizes dari spek**, sehingga warnanya mengikuti spek;
  - tool `design_system` agen di dalam app memakai perintah yang sama;
  - namespace `design.` dibuka untuk MCP portal.
- [x] **B2 — Deteksi design system disamakan:**
  - design system = page `00 · Design System`;
  - frame "Design System" lama tetap dihitung, tapi agen diminta memindahkannya;
  - contoh di guide diganti dengan `design.system` + `design.components`.
- [x] **B3 — Cakupan brief diperluas:**
  - tujuan, target dan audiens, fitur unggulan, halaman;
  - isi setiap halaman, komponen per halaman;
  - UX dan alur penggunaan, aturan dan pantangan, kenyamanan penggunaan, tata letak;
  - spek design system;
  - catatan siklus: peta halaman ke frame, temuan review, dan keputusan yang diasumsikan.
- [x] **B5 — "Siap" memeriksa isi:**
  - nilai pengisi (`none`, `-`, `terserah`, dan sejenisnya) tidak dihitung;
  - kalimat mode systematic: "default netral minimal, ditandai asumsi";
  - versi brief untuk mencegah dua agen saling menimpa.
- [x] **B6 — Siklus gather → design system → build → cek → review → selesai:**
  - **Cek UI:** `design.audit` ditambah aturan baru:
    - isi instance masih bawaan;
    - layer saling menimpa atau keluar dari induknya;
    - spasi di luar variabel Sizes;
    - ukuran (radius, huruf, ikon) di luar sistem.
    - Lalu `design.fix` untuk yang aman diperbaiki.
  - **Review UX:** agen menelusuri setiap alur dan setiap kasus halaman (kosong, error, loading, teks panjang, pertama kali, izin) terhadap alur, aturan dan pantangan di brief, mengkurasi, mengkritik dan memperbaiki.
  - Perintah baru `proto.check` mencari link mati, layar tak terjangkau, layar tanpa jalan kembali, overlay tanpa tombol tutup, dan komponen interaktif tanpa keadaan.
  - Konten dan tata letak yang diasumsikan dicatat ke field detail.
- [x] **B7 — Brief terlihat di editor:**
  - layer dokumen Markdown "Design brief" di page `00 · Design System` (field dengan sumbernya, daftar asumsi, temuan review);
  - suntingan orang di layer itu dibaca kembali dan dicatat sebagai jawaban orangnya.

Belum bisa diuji agen: form `ui://` di claude.ai sungguhan (perlu operator).

### Jalur E: evaluasi pengguna MCP (claude.ai, prototipe QMS Sat Nusa, 2026-12-16)

- [x] E1 — paket cepat:
  - [x] #3: error properti teks di frame menyebut id layer teks anaknya;
  - [x] #8: `prototype_link` menyebut frame awal (`start`) dan alasannya;
  - [x] #10: batas tertulis di deskripsi tool (place_icon/place_svg 200, place_image_url 50, import_dom 5000 elemen, 50 gambar, snapshot 30 MB);
  - [x] #5: upload snapshot `import_dom` boleh gzip.
  - [x] #2: referensi langkah batch ternyata sudah ada (`{"$ref"}`/`{"$step": n}`, tertulis di deskripsi `batch`); tidak ada perubahan.
- [x] E2 — `node.find`/`find_nodes` mendapat `screen` (frame teratas per id atau nama) dan `depth`; `find_nodes` mengembalikan `parent` dan `screen` tiap layer. `proto.wire {rules: [{from: {name|text|type|screen|ids}, to: <nama layar> | action, overlay?}], dryRun?}`: banyak link dalam satu langkah undo; menyambung lagi mengganti klik lama, tidak menumpuk (#1, #4).
- [x] E3 — `proto.graph` (semua link: dari layar, lewat layer, trigger, aksi, tujuan) dan `proto.test {start?, steps: [click|key|wait|back|outside|expect]}`: prototipe dimainkan headless pada salinan dokumen (navigate, back, overlay, change to, variabel, conditional); langkah yang gagal dilaporkan dan jalan terus. `proto.check` sudah ada sejak B6 (#7).
- [x] E4 — `screenshot {grid: true}` menyusun tiap layer di selnya sendiri dalam satu gambar (`cells` menyebut letaknya); `screenshot {unclipped: true}` memperlihatkan isi yang digulir di dalam frame utuh (khusus headless: portal dan `figcraft-cli mcp --headless`) (#6).
- [x] E5 — `design.tokenize {ids?, minUses?, collection?, dryRun?}`: warna yang diulang menjadi variabel warna (dinamai menurut hue dan terang: red-600, grey-200) dan semua layer di-bind; warna yang sudah dipegang variabel di-bind ke variabel itu. Panduan impor halaman web kini menutup dengan `design.tokenize` lalu `tidy_structure {components: true}` untuk komponen top bar, bottom nav dan card (#9).

### Urutan gabungan
Setiap langkah melalui fmt, clippy dan tes, lalu commit, push ke main, satu `gh run watch`, dan cek di production.

- [x] 0. Rencana dicatat di dokumen ini dan di `progres.md`.
- [x] 1. A0: presenter wasm diperbaiki (bug production).
- [x] 2. B4: perbaikan cara bertanya.
- [x] 3. A1–A2: restrukturisasi ekspor, builder dan penyajian di portal.
- [x] 4. B1–B2: `design.system` dan `design.components`, allowlist, deteksi lewat page, guide.
- [x] 5. B3, B5, B6: brief diperluas, cek isi, siklus cek/review, aturan audit baru, `proto.check`.
- [x] 6. B7: brief di editor dengan suntingan dua arah.
- [x] 7. A3–A7: tampilan dan teks, overlay, video, change to, smart animate.
- [x] 8. Dokumentasi MCP design system dan brief (permintaan operator 2026-12-13; dikerjakan sebelum sisa A3–A7). Selesai 2026-12-13; catatan dan hasil production di `progres.md`:
  - [x] 8.1 Label dan deskripsi perintah engine: `design.system` (semua field `SystemSpec`, perilaku, hasil, contoh), `design.components`, `proto.check` (arti tiap kind, keparahan, perbaikan), rule baru `design.audit` (kapan aktif, perbaikan); tes bahwa deskripsi `design.system` menyebut setiap field `SystemSpec`.
  - [x] 8.2 Deskripsi tool portal: `design_brief` (siklus, field per tier dibangkitkan dari `FIELDS` dengan format field khusus, version/refused, layer, via, aturan placeholder, 3–4 contoh), `ask_user`/`brief_answers` (jawaban tersimpan ke field, form ditolak); tes bahwa deskripsi menyebut semua key `FIELDS`.
  - [x] 8.3 Panduan agen: `bidtech://guide/design-brief` diperluas (peta page, brief → spek, memperbarui tanpa duplikat, mengikat layar, tabel temuan, review UX, kerja bersama manusia); guide baru `bidtech://guide/design-system` (membaca sistem, memindahkan frame lama, komponen di luar kit) terdaftar di resources/list dan instruksi server; prompt `design_from_brief` disinkronkan.
  - [x] 8.4 Contoh yang dijalankan tes (`tests/it/mcp_remote.rs`): KosKu guided lengkap sampai `done`, autopilot, systematic, frame lama → page, dua agen dengan version basi.
  - [x] 8.5 Panduan manusia `docs/bidtech/panduan-design-brief.md` (bahasa Indonesia), dirujuk dari `AGENT-HANDOFF.md`.
  - [x] 8.6 Terjemahan: teks portal yang dilihat orang di `i18n.rs`; isi layer "Design brief" mengikuti bahasa brief dengan label Indonesia di samping nama field (diabaikan parser, dites).

- [x] 9. A8–A12: celah utama HTML ditutup (scroll di dalam layar, variabel, keyboard/gamepad, jeda dan transisi), lalu WASM dicabut dari link prototipe (keputusan operator 2026-12-14).

Perkiraan kasar: 7–9 minggu.

Pengecualian aturan yang akan dicatat di README:
- skrip runtime `.js` di ekspor;
- brief agen dipindah ke engine;
- namespace `design.` dibuka untuk agen portal.
