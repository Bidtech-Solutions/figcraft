# Rencana berikutnya: sinkron upstream 0.21 dan evaluasi MCP kedua

Disusun 2026-12-22 atas permintaan operator. Dokumen ini adalah daftar kerja aktif. Rencana sebelumnya (link prototipe HTML, brief desain, Jalur E) sudah selesai dan diarsipkan di `progres.md` › "Arsip: rencana link prototipe HTML dan brief desain".

Setiap langkah mengikuti alur di `AGENT-HANDOFF.md`: build, uji lokal (tes Rust, Playwright, MCP), commit ke `main`, push, satu `gh run watch`, uji di production, lalu centang di sini dan di `progres.md` beserta apa yang dijalankan dan diukur.

## Jalur S: sinkron dengan upstream storytold/figcraft 0.21

### Keadaan (diukur 2026-12-22)

- Upstream berada di v0.21.0. Ada **517 commit** (351 tanpa merge) yang belum kita punya, sejak merge terakhir 2026-12-15 (`f44d20d4c`).
- Kita punya 159 commit yang tidak ada di upstream.
- Diff upstream sejak titik cabang: 388 file, +30rb/−5rb baris.
- **44 file diubah di kedua sisi.** Area terberat: `crates/engine/src/cmd/proto.rs`, `crates/doc/src/proto.rs`, `crates/ui-egui/src/present/*`, `crates/engine/src/proto_html_tests.rs`, `crates/format/src/video.rs`, `crates/mcp/src/tools.rs`, `apps/figcraft-web`, dan locale `en.toml`/`id.toml`.

### Keputusan operator (2026-12-22)

- **Merge penuh**, bukan cherry-pick. Plugin contoh `dial-power`/`aod-twin`, terjemahan fi/sv, sticker dan Hugeicons ikut masuk. Keempatnya tidak diprioritaskan saat pengujian.
- Bila konflik, perilaku Bidtech yang dipertahankan: prototipe HTML, presenter berlapis, device bars, lapisan video, `proto.wire`/`graph`/`test`, `design.*`.
- Workflow `.github/workflows/` tetap versi kita. Nightly dan rilis upstream tidak dipakai.

### Yang diambil dan dicek secara khusus

1. **Prototyping:**
   - preview pane mengikuti navigasi;
   - drag flow start ke frame lain;
   - retarget banyak koneksi sekaligus;
   - deskripsi flow berformat.
   - Fitur baru ini harus ikut diputar oleh ekspor HTML atau dilaporkan, dan `proto.graph`/`proto.test` tetap lulus.
2. **Keamanan agen:**
   - tab Agent terkurung di folder agen;
   - event agen terikat ke file asalnya;
   - root dicek sebelum `events.poll`;
   - batas baca dan decode gambar lampiran agen.
3. **Ekspor:**
   - MP4/WebM dari frame animasi, frame rate dan kualitas, batas level H.264. Harus akur dengan lapisan video Bidtech di `format/video.rs`.
   - Kualitas gambar PDF; GIF play-once/loop.
4. **Library dan design system:**
   - preview varian sebelum disisipkan;
   - swap ke komponen terkait;
   - variabel number/boolean memilih varian;
   - copy/paste variabel dan style antar file;
   - proposal design system yang ditolak disimpan per file.
   - Cek bahwa `design.system`/`design.components`/`design.audit` tetap lulus.
5. **Stabilitas:**
   - GPU yang benar di Windows;
   - deteksi siklus komponen linear;
   - perbaikan undo dan clipboard.

### Langkah

- [x] **S1 — Merge sampai sebelum bump craft-libs.** Selesai 2026-12-22 (`b44aca578`, deploy run 51070773363 hijau).
  - 360 commit sampai `04a36a36b`. Lima konflik diselesaikan dengan perilaku Bidtech dipertahankan: deskripsi ekspor HTML dan `unclipped` (`file.rs`), device bars di presenter berdampingan dengan outline fokus hotspot upstream (`player.rs`), tes kedua sisi (`present/tests.rs`), `var_create` tetap `pub(crate)`, parity checklist dibuat ulang. Workflow upstream dikeluarkan oleh `sync-upstream.sh <commit>`.
  - Ditemukan dan diperbaiki: build native `figcraft-web` (untuk tesnya) gagal karena pemuat font prototipe portal; kini hanya untuk wasm. Tes Playwright undangan usang sejak 12 Des (dua elemen `status`).
  - Uji lokal: `cargo check --workspace --all-targets`, fmt, clippy server+portal `-D warnings`, clippy figcraft-web native dan wasm, tes doc/format/engine/mcp/ui-egui/server/portal/web (sekitar 8.000 tes; tes waktu template dan `figcraft-format` paralel gagal karena VM Docker 6 GB, lulus saat diulang sendiri/serial), `xtask layers/parity/assets`, wasm 36,0 MB (batas 40 MiB), Playwright 11/11 + 1 setelah restart di stack lokal (setelah data lokal yang usang dihapus).
  - CI: push image ke GHCR gagal sekali (`unknown blob`, gangguan registry); job diulang, lalu deploy hijau.
  - Production: `/healthz` 200, login dan pengalihan editor normal. Link `/e14e0abb` mengalihkan ke page yang sudah dihapus dari file MasterSewa dan menampilkan pesan "page-nya dihapus" (perilaku A12, bukan regresi; link perlu dibuat ulang). **Belum diuji di production:** editor, prototipe link yang hidup dan alur MCP (konektor MCP sesi ini belum diotorisasi, tidak ada kredensial).
  - Merge upstream sampai commit tepat sebelum `deps: craft-libs at storytold/craft-libs#10106 (craft-agent)`, lewat `packaging/bidtech/dev/sync-upstream.sh <commit>` langsung di `main` (keputusan operator 2026-12-22: semua pekerjaan di `main`).
  - Selesaikan konflik, lalu jalankan `cargo fmt`, clippy dan tes untuk engine, doc, format, mcp, ui-egui dan bidtech-portal.
  - Jalankan juga `cargo xtask layers`, `cargo xtask parity`, `cargo check -p figcraft-web --target wasm32-unknown-unknown`, Playwright `tests/e2e-bidtech` dan contoh guide portal.
  - Ukur ukuran wasm sebelum dan sesudah merge (pengecualian ukuran wasm di README).
  - Setelah hijau: push, uji production (link MasterSewa dan Page 1 Masterkos, alur brief KosKu, `proto.test` Sat Nusa).
- [x] **S2 — Bump craft-libs, egui dan winit, lalu merge sisanya.** Selesai 2026-12-23 (215 commit sampai upstream `f684d94e3`).
  - Agen command-line lewat `craft-agent`.
  - Perbaiki perubahan API egui di `ui-egui` dan `apps/*`. Cek ulang performa presenter: scroll ≥ 50 FPS.
  - Sembilan konflik diselesaikan dengan perilaku Bidtech dipertahankan: `file.rs` (ekspor HTML), `edit/props.rs` (anchor F1 di atas mekanisme posisi `explicit` upstream), `node.find` (screen/depth Bidtech dan info page upstream), `live.rs` dan `right.rs` (avatar tamu dan share portal), `brief.rs` (opsi skip upstream lalu jalur `design.system` dan tolak Bidtech), `en.toml`, `Cargo.lock`, parity checklist (dibuat ulang, 218/218). Tidak ada perubahan API egui yang memecah build.
  - Ditemukan dan diperbaiki: dua kunci terjemahan dobel di `en.toml` hasil merge (TOML gagal di-parse); tes preset frame upstream menganggap hanya satu preset 1920×1080, padahal preset Desktop Bidtech juga 16:9 (tes kini memeriksa semua preset ukuran itu).
  - Uji lokal: `cargo check --workspace --all-targets`, fmt, clippy workspace, tes seluruh workspace (59 biner lulus; `figcraft-format` serial 952 lulus), `xtask layers/parity/assets`, wasm check, wasm 37,0 MB (batas 40 MiB), Playwright 11/11 + 1 setelah restart.
  - **Belum diukur:** FPS scroll presenter (butuh jendela GPU; `present/` tidak tersentuh konflik dan lapisannya tetap).
- [x] **S3 — Dokumentasi sinkron.** Selesai 2026-12-23.
  - Catat versi upstream yang sudah diserap di `packaging/bidtech/README.md`.
  - Perbarui baris `docs/*-parity.md` yang berubah.
  - Tambahkan pengecualian baru bila ada.
  - Hasil: README Bidtech mencatat upstream yang diserap (`f684d94e3`, 0.21.0) dan bahwa sinkron dijalankan manual atas permintaan operator. Pengecualian baru: namespace `mockup.` dengan logo bar yang ikut masuk ke desain, dan link ekspor publik 24 jam; namespace `design.` menyebut `design.lint`.
  - `docs/*-parity.md` datang dari upstream dan ikut merge apa adanya; fitur portal Bidtech (F1–F8) tidak punya baris di sana, jadi tidak ada baris yang diubah. `docs/parity-checklist.md` dibuat ulang oleh `cargo xtask parity` (218/218).

- [x] **S4 — Sinkron kedua sampai `8a5c462f8`.** Atas permintaan operator 2026-12-23: 105 commit (78 tanpa merge) setelah `f684d94e3`, semuanya digabung.
  - Isi yang berguna: audit teks yang diukur dari glyph yang tergambar (`layout.text-outside`, `layout.text-overlap`, #3954); laporan karakter yang jatuh ke font pengganti (`file.fontReport.fallbackChars`, #3957); pesan error parameter bertingkat yang menyebut bagian yang salah (#3952); riwayat versi lebih aman (#3927); pola SVG tanpa sambungan dan hemat memori (#3780); posisi teks `.fig` (#3933); publish `figcraft-server` lebih hemat memori; simpan lewat MCP desktop tidak timeout (#3926); link prototipe di import XD; urutan properti komponen diseret; rumus warna di Variables; UI kanan-ke-kiri. Terjemahan baru upstream hanya di bahasa Spanyol; teks baru tampil dalam bahasa Inggris di UI bahasa Indonesia.
  - Konflik: `cmd/file.rs` (hanya akhir baris), `design/audit.rs`, `design/rules.rs`, `design/tests.rs` (aturan Bidtech F4 dan upstream sama-sama ditambahkan).
  - Paduan aturan: `design.lint` kini juga memuat `layout.text-outside` dan `layout.text-overlap`. `layout.text-cut` **tidak** dipensiunkan seperti usulan awal: aturan upstream hanya membandingkan teks dengan frame terdekatnya, sedangkan `text-cut` menangkap frame pemotong di tingkat lebih atas. `text-cut` kini melewati frame terdekat bila `text-outside` diperiksa, dan `layout.overlap` melewati pasangan teks dan teks yang keluar dari frame pemotongnya bila aturan upstream diperiksa, jadi satu masalah disebut sekali. `design.lint` juga mengembalikan `fallbackChars` dan `fallbackCharsComplete` untuk seluruh file.

Sinkron upstream berikutnya **manual**: hanya dijalankan bila operator memintanya (keputusan operator 2026-12-22). Agen tidak menjadwalkannya sendiri.

## Jalur F: evaluasi pengguna MCP kedua (claude.ai, mockup MasterSewa/MoU, 2026-12-22)

Kesan umum: `batch` dengan `onError: continue`, `snapshot_save`, `place_asset` lintas file dan `screenshot` paling membantu. Temuan di bawah berasal dari pemakaian. Penyebab di server diperiksa di tiap langkah.

### Bug

- **F-b1 — Paste kehilangan layer.** `edit.copy` lalu `edit.paste` frame "Beranda" mobile kehilangan teks judul. Buat ulang kasusnya dengan tes (frame dengan teks, instance, auto layout), cari layer yang hilang, perbaiki, dan tambahkan ke sweep.
- **F-b2 — Koneksi putus.** Muncul "connection lost", dan `open_file` baru jalan lagi setelah beberapa detik. Periksa log portal: restart, timeout sesi MCP, proxy atau Cloudflare. Sesi harus bisa dilanjutkan tanpa membuka file ulang.
- **F-b3 — Screenshot transparan.** `screenshot` menggambar pola kotak-kotak di area transparan. Tambahkan `background: "transparent"` (PNG ber-alpha) dan sebut di deskripsi bahwa `export` adalah jalan untuk aset.
- **F-b4 — Ekspor ke disk ditolak di portal.** Portal tidak punya folder tulis, dan itu memang benar. Penggantinya adalah F-s2. Pesan errornya harus menunjuk jalan lain.
- **F-b5 — Bentuk hasil tidak seragam.** `edit.duplicate` mengembalikan `{ids}`, `node.create` mengembalikan `{id}`. Lihat F-s6.

### Saran (urutan kerja)

- [x] **F1 — Paket cepat.** Selesai 2026-12-22.
  - F-b1 (paste kehilangan layer): **tidak bisa direproduksi**. Dicoba di engine (layar dengan header dan judul, instance dengan teks di-override, main component di dalam layar seperti hasil `tidy_structure`, layer absolut di auto layout, teks multi-gaya; dengan dan tanpa seleksi) dan lewat portal (`batch` copy/paste, dicek di dokumen orang lain di file yang sama): judul selalu ikut. Tes dipertahankan sebagai penjaga (`paste_whole_frame_tests`, `a_screen_an_agent_copies_and_pastes_keeps_its_title_for_everyone`). Perlu file/langkah asli dari sesi itu untuk melanjutkan.
  - F-b3: `screenshot {transparent: true}` mengirim PNG ber-alpha tanpa papan catur (juga lewat `render_start`); deskripsi dan guide menyebut `export` untuk aset.
  - F-b4: tool yang ditolak menulis ke folder kini menunjuk `export` dan `export_link`.
  - Ikon: `color` di `place_icon` sudah mewarnai semua layer (dites di engine); deskripsi kini menyebutnya, dan cara mewarnai ulang ikon yang sudah ada (`selection.colors` lalu `selection.setPaint`). Namespace `selection.` (hanya cat) dibuka untuk agen portal.
  - `node.set {anchor: origin|topLeft|center}` (di samping `props` atau di dalamnya): x/y menempatkan kotak yang terlihat dari layer yang diputar; `transform.scale` (pivot kiri atas) disebut di deskripsi `set_properties`.
  - Uji: tes engine 4.202 + 93, mcp, portal 80 + 84 (empat tes baru), clippy `-D warnings` engine dan portal, fmt.
- [x] **F2 — Bentuk hasil dan dry run.** Selesai 2026-12-22.
  - Referensi `$ref`/`$step` tanpa `field` mengambil satu-satunya id dari `{ids: [id]}` (edit.duplicate, edit.paste); bila `ids` berisi lebih dari satu, error menyebut `"ids"` atau `"ids/0"`.
  - Deskripsi `command.batch` dan tool `batch` menyebut bentuk hasil: satu layer `{id}`, mungkin beberapa `{ids}`, edit `{ok}`/`{ok, warnings}`. (Bentuk hasil per perintah untuk seluruh ~800 perintah tidak dikerjakan; yang paling sering dipakai agen disebut di sini.)
  - `batch {dryRun: true}` menjalankan langkah di salinan file (page, seleksi dan clipboard yang sama) dan mengembalikan `{dryRun: true, results}`; file tidak berubah.
  - Uji: engine 4.204 + 93, mcp, portal 80 + 85, clippy `-D warnings`, fmt.
- [x] **F3 — Pemilih yang tidak salah sasaran (F-s5):** Selesai 2026-12-23.
  - `find_nodes {allPages: true}`;
  - pemilih jalur `"Beranda/Header/Judul"` dan nama di semua perintah yang menerima `ids`;
  - setiap hasil perubahan menyebut nama dan jalur layer yang diubah, bukan hanya id, supaya salah sasaran langsung terlihat.
  - Hasil: perintah engine baru `node.resolve {ids: [id | nama | jalur], allPages?}` (nama utuh tanpa beda huruf besar/kecil; jalur dari layar ke bawah, tiap langkah anak langsung atau, bila tidak ada, layer lebih dalam; nama yang berisi `/` seperti varian tetap kena). Nama yang dipakai beberapa layer ditolak dengan daftar id dan jalurnya, tidak ditebak. `node.find {allPages}` mengembalikan `pages` per page.
  - Portal: `ids`, `parent`, `root` (wajib layer) serta `id` dan `target` (dibiarkan bila bukan nama layer) di argumen, di `params` `run_command` dan di tiap langkah `batch` diubah jadi id sebelum diteruskan; skema tool menerima string. Jawaban perubahan menambahkan `layers` (id, nama, jalur, maks. 12). `find_nodes` memberi `path` dan `page` tiap layer, dan `allPages`.
  - Tes: engine `selector_tests` (jalur, nama dengan garis miring, nama ganda ditolak, cari lintas page), portal `an_agent_names_a_layer_by_its_path_and_the_answer_says_which_layer_changed`.
- [x] **F4 — `design.lint` (F-s1):** Selesai 2026-12-23.
  - teks terpotong (isi melebihi kotak saat ukuran tetap, atau terpotong oleh clip induk);
  - layer keluar dari frame;
  - font yang hilang atau diganti.
  - Bergabung dengan aturan `design.audit` yang sudah ada dan tersedia di portal.
  - Hasil: tiga aturan audit baru. `layout.text-cut` (teks keluar dari induk yang memotong isi, di tingkat mana pun). `layout.outside-screen` (layer keluar seluruhnya atau sebagian dari layarnya; hanya layer terluar yang disebut, yang sudah terpotong frame di antaranya tidak). `type.missing-font` (keluarga font gaya atau run yang tidak terpasang, dengan nama font pengganti). Teks yang melebihi kotak berukuran tetap sudah ditangani `layout.text-overflow`.
  - Perintah baru `design.lint {scope?, ids?, limit?}` hanya menjalankan aturan "rusak": text-overflow, text-cut, clipped, overlap, outside-screen, missing-font, color.contrast. Preset Accessibility di `design.audit` ikut memuat text-cut dan missing-font.
  - Portal: font sistem diindeks saat portal start, supaya daftar font lengkap sejak awal dan pemeriksaan font hilang berjalan. Langkah 4 panduan agen dimulai dengan `design.lint`. Contoh sistem desain di panduan memakai Poppins untuk judul (tertanam di binary, jadi ada di produksi maupun di lingkungan tes), bukan Plus Jakarta Sans (hanya ada di image produksi, lewat `fonts.lock`).
  - **Regresi yang sempat lolos ke produksi (deploy F4, 2026-12-23):** versi pertama F4 mematikan indeks font sistem di portal. Akibatnya font merek dari `fonts.lock` (Plus Jakarta Sans dan lainnya), yang dipasang image di `/usr/share/fonts/bidtech`, tidak dipakai lagi: sesi agen dan thumbnail menggambarnya dengan font pengganti. Diperbaiki dengan mengindeks font sistem saat start. Tes `lint_tells_an_agent_what_is_broken_on_its_screen` kini memeriksa bahwa indeks itu berjalan; dengan versi lama, tes ini gagal.
  - Tes: engine `design::broken_tests` (teks terpotong clip dua tingkat di atas, layer keluar layar dan hanya yang terluar, lint hanya aturannya, memindahkan layer memperbaikinya; font hilang), portal `lint_tells_an_agent_what_is_broken_on_its_screen`.
- [x] **F5 — Ekspor ke URL sementara (F-s2):** Selesai 2026-12-23.
  - `export_assets {link: true}` di portal menyimpan hasilnya di blob dan mengembalikan URL acak yang tidak bisa ditebak.
  - **Keputusan operator (2026-12-22):** siapa pun yang memegang link bisa membukanya, tanpa login (agar Google Docs dan layanan lain bisa mengambil gambarnya). Link berlaku **24 jam**, lalu filenya dihapus otomatis.
  - Ada batas ukuran per file dan jumlah per sesi. Header `Cache-Control: private, no-transform` dan `X-Robots-Tag: noindex`. Deskripsi tool menyebut bahwa link bersifat publik selama 24 jam.
  - Hasil: berbeda dari rencana, yang dipakai `export_link {public: true}` (dan `render_start {kind: "export", public: true}`), bukan `export_assets {link: true}`. Alasannya, `export_assets` menulis file ke folder dan tidak mengembalikan isinya, sedangkan `export_link` sudah merender dan menyimpan hasil 24 jam; cukup ditambah mode publik.
  - Link publik berbentuk `/p/<token>` (token acak 256 bit; di database hanya hash-nya), terbuka tanpa login selama 24 jam lalu dihapus oleh sapuan yang sudah ada. Link berhenti lebih awal bila file dihapus atau masuk Sampah. Token link privat (`/x/…`) tidak berlaku di `/p/`.
  - Header: `Content-Disposition: inline`, `Cache-Control: private, no-transform`, `X-Robots-Tag: noindex, nofollow`, `X-Content-Type-Options: nosniff`, `Referrer-Policy: no-referrer`, dan `Content-Security-Policy … sandbox` supaya skrip di SVG/PDF tidak berjalan di domain portal.
  - Batas: 25 MB per file publik, 100 link publik per sesi agen. Deskripsi tool dan instruksi agen menyebut bahwa link itu publik selama 24 jam dan hanya untuk gambar yang boleh dilihat orang lain.
  - Database: migrasi 15, kolom `exports.public`.
  - Tes portal `a_public_export_link_opens_for_anyone_with_it_and_is_shown_not_run`.
- [x] **F6 — Salin lintas file (F-s3):** Selesai 2026-12-23.
  - clipboard layer per sesi agen yang bertahan antar `open_file`, membawa gambar, komponen lokal (jadi salinan atau tetap tertaut ke library) dan style.
  - Perubahan upstream "copy style/variables between files" (Jalur S) dipakai sebagai dasar.
  - Hasil: `open_file` tetap membuat sesi engine baru per file, tapi clipboard sesi lama dibawa ke sesi baru. `edit.paste` di file berikutnya memakai jalur tempel-dari-file-lain milik engine (sama seperti di aplikasi): gambar ikut. Komponen utama yang disalin bersama instance-nya ikut menjadi komponen di file tujuan dan instance tertaut ke situ; komponen dari library yang diterbitkan tetap tertaut ke library. Instance tanpa komponen utamanya menunjukkan komponen hilang (bisa dipulihkan), dan binding variabel yang tidak ada di file tujuan dilepas dengan nilai yang tetap terlihat. Membawa style dan variabel tidak dikerjakan di sini.
  - Panduan agen dan deskripsi `open_file` menyebut clipboard yang bertahan dan saran menyalin komponen utama bersama instance-nya.
  - Tes portal `what_an_agent_copied_in_one_file_pastes_in_the_next` (gagal tanpa perubahan ini).
- [x] **F7 — Komponen mockup bawaan (F-s7):** Selesai 2026-12-23.
  - perintah `mockup.place {device: iphone|android|ipad|macbook|desktop, screen: <frame>, bars?: true}` menaruh perangkat dari geometri `device_body` + `device_bars` yang sudah dipakai presenter dan HTML, sebagai komponen di page design system;
  - layar diisi instance atau gambar frame yang dipilih.
  - Hasil: perintah engine `mockup.place {device, screen, bars?, color?, landscape?}`. `device` menerima iphone, android, ipad, macbook, desktop atau nama perangkat presenter (iPhone 17 Pro, Android Compact…). Badan perangkat dari `device_body` dibuat sekali sebagai komponen `Mockup / <perangkat>` di page `00 · Design System` (page dibuat bila belum ada, komponen dipakai ulang), layarnya slot. Instance ditaruh di samping frame layar.
  - Isi layar: frame yang berupa komponen masuk sebagai instance (ikut berubah); frame biasa masuk sebagai gambar saat itu (tempatkan ulang setelah mengubahnya). Bar sistem dari `device_bars` (status bar, home bar, jendela browser dan taskbar/menu bar) digambar sebagai layer di atas layar, dengan tinta yang terbaca di warna layar; di laptop dan desktop isi halaman mulai di bawah bar browser.
  - Portal: namespace `mockup.` diizinkan untuk agen. Pemilih nama/jalur kini juga berlaku untuk `screen`, `start` dan `component`. Panduan prototipe menambah langkah mockup. Contoh `screenshot` di panduan diperbaiki ke `{"ids": [...]}` (dulu `{"id"}`, yang ditolak).
  - Diperiksa visual: render kelima perangkat (iPhone, Android, iPad, MacBook, desktop) dilihat satu per satu. Catatan: angka jam di status bar Android sedikit terpotong sudut layar; geometrinya sama dengan presenter, tidak diubah di sini.
  - Tes: engine `mockup_tests` (2), portal `an_agent_puts_a_screen_on_a_phone`.
- [x] **F8 — Koneksi (F-s8):** Selesai 2026-12-23.
  - tool `ping`/health yang murah;
  - sesi MCP portal bertahan atas restart dan reconnect (dokumen terbuka diingat per sesi);
  - `Retry-After` yang jelas saat server sibuk.
  - Hasil: tool portal `ping` (tidak mengubah apa pun dan tidak membuka file): `{ok, file, name, saved…}`, atau `{file: null, lastFile}` sebelum file dibuka.
  - File yang terakhir dibuka tiap koneksi agen (grant OAuth) kini disimpan juga di database (migrasi 14, kolom `oauth_grants.last_file`), jadi setelah portal restart sesi menemukannya lagi.
  - Permintaan dengan `Mcp-Session-Id` yang tidak dikenal server (portal restart, atau worker sesinya berhenti) tidak lagi dijawab 404: sesi dimulai lagi dengan id yang sama dan bekerja di file terakhir koneksi itu. Yang tidak dihidupkan lagi: sesi yang ditutup kliennya (DELETE), yang dihentikan karena batas per orang, dan id yang bukan buatan portal.
  - Server penuh (batas sesi) menjawab 503 dengan header `Retry-After: 30` dan pesan yang menyebut waktunya.
  - Panduan agen (langkah 7) menyebut `ping`, sesi yang berlanjut, dan `Retry-After`.
  - CI pertama F8 gagal di tes sesi yang dihidupkan lagi: worker lama yang baru berhenti menghapus sesi baru dengan id yang sama. Diperbaiki: tiap start sesi punya nomor seri, dan worker yang berhenti hanya menghapus entrinya sendiri (tes dijalankan 10 kali, lulus semua).
  - Tes portal: `ping_says_whether_the_session_is_alive_and_what_it_has_open`, `a_session_the_server_lost_goes_on_with_its_file_and_one_closed_on_purpose_does_not`, `a_full_server_says_when_to_try_again`.

## Urutan gabungan

1. S1 (merge tahap 1). Banyak perbaikan upstream menyentuh clipboard dan paste, jadi F-b1 dicek ulang sesudahnya.
2. F1 dan F2 (cepat, langsung terasa oleh agen).
3. S2 (bump craft-libs/egui).
4. F3, F4.
5. F6, F7, F8.
6. F5.
7. S3. Sinkron berikutnya hanya atas permintaan operator.

Perkiraan kasar: 3–5 minggu.

## Perlu keputusan operator

- Belum ada.
