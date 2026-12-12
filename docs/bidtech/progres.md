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

**Link prototipe HTML dan brief desain gabungan** (disetujui operator 2026-12-13). Rincian, ukuran dan keputusan: [rencana-prototype-dan-brief.md](rencana-prototype-dan-brief.md).
- [x] 0. Rencana dicatat.
- [x] 1. A0: presenter wasm diperbaiki (scroll 2,5 FPS di link MasterSewa, dialog editor saat memuat). Selesai 2026-12-13 (e309c0597): frame dengan layer fixed/sticky digambar sekali sebagai lapisan, scroll hanya menggeser tekstur. Diukur Playwright di production (MasterSewa): scroll 144 FPS, frame terburuk 7 ms (sebelumnya 2,5 FPS, 715 ms); dialog "Opening as a new file" diganti layar memuat dengan nama halaman dan file. Pra-render target link ditunda: tidak cocok dengan tekstur berlapis, dan pindah layar akan dilayani HTML (A2).
- [x] 2. B4: elicitation yang ditolak turun ke cara bertanya berikutnya, ronde tambahan, asal jawaban. Selesai 2026-12-13: decline/cancel memberi `text` untuk chat (bukan autopilot); pilihan "Lewati" dan "Tanyakan lagi" di setiap cara bertanya; `design_brief {more: true}` (maks. 3 ronde tambahan, migrasi 11 kolom `briefs.extra`); tiap field mencatat `via` (elicitation/form/agent). Tes: unit + `mcp_remote` (decline, more, skip).
- [x] 3. A1–A2: restrukturisasi ekspor HTML, builder di latar belakang dan penyajian di portal dengan cadangan wasm. Selesai 2026-12-13: link `?view=fit` tanpa fitur yang belum didukung disajikan sebagai HTML (dibangun di latar belakang dari setiap perubahan, hanya layar yang berubah digambar ulang); tampilan lain tetap presenter sampai A3. Tes: `a_prototype_link_is_built_as_html_while_people_design_and_falls_back_to_the_player`. Diuji di production (a1df2087f): link `?view=fit` prototipe sederhana tersaji sebagai HTML 9 KB (tanpa wasm), termuat 140–215 ms, gambar dari `/p/{code}/a/…` termuat, klik pindah ke layar kedua.
- [x] 4. B1–B2: `design.system` dan `design.components` di engine, namespace `design.` untuk portal, deteksi page `00 · Design System`. Selesai 2026-12-13: generator dari `crates/agent/src/brief.rs` dipindah ke `crates/engine/src/design/system.rs` (agent in-app memanggil `design.system`); `design.components` membuat button/input/card yang terikat ke variabel Theme dan Sizes, sekali saja; portal membuka `design.`, `readiness.designSystem` membaca page, guidelines dan jumlah komponen; frame lama "Design System" diminta dipindah ke page; contoh di guide diganti dua perintah itu. Tes: `base_components_follow_the_design_system_and_are_made_once`, tes brief portal dan `a_design_brief_outlives_its_session_…` (contoh guide dijalankan dua kali tanpa duplikat). Diuji di production lewat konektor (128ca12cf): `design.system` membuat 76 variabel/style dan page `00 · Design System`, `design.components` membuat button, input dan card bertema teal dari spek. Ditemukan: `design.system` memindahkan agen ke page design system (layar berikutnya akan jatuh ke sana); diperbaiki di langkah 5.
- [x] 5. B3, B5, B6: cakupan brief diperluas, cek isi, siklus cek/review, aturan audit baru, `proto.check`. Selesai 2026-12-13: field baru `features` (inti), `components`, `flows`, `rules`, `usability`, `system`, dan tier lifecycle `built`, `review`, `stages`, `decisions`; jawaban pengisi (`-`, `tbd`, `terserah`, `none`) ditolak kecuali "none" untuk logo/referensi/aturan; `version` brief (migrasi 13) menolak perubahan dari versi lama; `next` berjalan build → check → review → done; aturan audit `layout.overlap`, `instance.default-content`, `token.off-system-spacing`, `token.off-system-size`; perintah `proto.check` (link mati, layar tak terjangkau, buntu, overlay tanpa tutup, varian state yang tak pernah berganti); `design.system` kini kembali ke page semula. Tes: `the_design_systems_own_scale_sample_text_and_overlaps_are_checked`, `a_dead_end_an_unreachable_screen_and_an_overlay_nothing_closes_are_found_until_fixed`, tes brief portal dan `a_design_brief_outlives_its_session_…` (versi basi ditolak, frame bernama halaman terhitung, `proto.check` terbuka untuk agen portal). Simpangan: "none" pada logo/referensi/aturan tidak wajib disertai catatan.
- [ ] 6. B7: brief terlihat dan bisa dikoreksi di editor.
- [ ] 7. A3–A7: tampilan dan teks bisa diseleksi, overlay, video, change to, smart animate.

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
