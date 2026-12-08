# Rencana FigCraft Bidtech di figcraft.bidtech.co.id

**Status: draf, masih didiskusikan.** Belum ada implementasi.

## Tujuan

Tim media Bidtech memakai FigCraft langsung dari browser di `figcraft.bidtech.co.id`, di-host di server kantor di belakang Traefik, dengan:

- seluruh proyek tersimpan di server,
- kolaborasi online dan share seperti Figma,
- server MCP yang bisa dihubungkan ke Claude di web (claude.ai) dan Claude Code.

## Keputusan sejauh ini

| Topik | Pilihan |
|---|---|
| Akses | Akun dan izin per user |
| Identity provider | Belum ada |
| MCP | Remote sejak rilis pertama |
| Kelola file | Folder/proyek wajib |
| Cakupan aplikasi | Fokus FigCraft dulu; aplikasi lain dilihat kemudian |
| Penyimpanan | Tanpa object storage (RustFS) dulu; semua di volume `/data` server |
| Container | Docker dan Docker Compose di server untuk semua layanan FigCraft |
| Deploy | Otomatis setiap push ke `main`, tanpa persetujuan manual |

## Bisa atau tidak

Bisa. Sebagian sudah tersedia di FigCraft, sebagian harus dibangun.

| Kebutuhan | Sudah ada | Harus dibangun |
|---|---|---|
| Editor di browser | `apps/figcraft-web` (WASM) | image Docker dan konfigurasi Traefik |
| Simpan di server, kolaborasi real-time, link edit/komentar/lihat | `apps/figcraft-server` (dokumentasinya masih menyebut *preview*) | akun di depannya |
| Login, izin per user, folder, dashboard | tidak ada | portal baru |
| MCP untuk claude.ai dan Claude Code remote | hanya stdio lokal | endpoint HTTPS dan OAuth |

Temuan ini berasal dari membaca kode. Belum ada yang di-build atau dijalankan.

Yang bisa dilakukan tanpa membangun apa pun di MCP: Claude Code di laptop menjalankan `figcraft-cli mcp` secara lokal, lalu bergabung ke file di server lewat link edit (lihat [docs/mcp.md](../mcp.md)).

## Arsitektur

Satu aplikasi baru, `apps/bidtech-portal`, memakai hub kolaborasi dan penyimpanan file upstream sebagai library. Kode upstream hampir tidak diubah, sehingga merge dari upstream tetap murah.

```
Traefik (TLS)  figcraft.bidtech.co.id
  /ws*  -> portal :47900  (hub + PortalBackend + Store)
  /*    -> portal :8080   (login, dashboard, editor di /app, OAuth, /mcp)
```

- Dipakai ulang:
  - `figcraft_collab_net::hub::{Hosting, Backend}` (`crates/collab-net/src/hub/`)
  - `figcraft_server::store::Store` dan `figcraft_server::config::Config` (`apps/figcraft-server`)
  - `figcraft_mcp::Server` dan `Headless` (`crates/mcp`)
  - format `.figcraft` (`crates/format`)
- `PortalBackend` membungkus `Store`: penyimpanan diteruskan ke `Store`, otorisasi diganti seluruhnya.
- Akun dibuat admin. Undangan dan reset password lewat link sekali pakai, tanpa server email. Tanpa Keycloak atau Authentik.
- Pustaka: axum, tokio, maud, argon2, rusqlite. Lisensinya dicek dulu terhadap standar lisensi upstream (cadangan untuk SQLite: `redb`).
- Penyimpangan dari AGENTS.md aturan 9: portal bergantung pada app lain (`figcraft-server`). Diterima, karena memindahkan `Store` membuat merge upstream mahal.

### Penyimpanan proyek

Isi desain disimpan oleh kode penyimpanan upstream (`Store`). Folder dan izin disimpan oleh portal.

```text
/data/
  portal.db                  user, tim, folder, nama file, letak file di folder, izin
  store/files/<id>/
    meta.json                nama, waktu dibuat dan diubah
    snapshot.bin             keadaan file saat pemadatan terakhir
    log.bin                  perubahan sesudahnya, satu catatan per perubahan
  assets/                    aset yang di-upload
  exports/                   hasil export sementara
```

- Penyimpanan otomatis: setiap perubahan dikirim lewat WebSocket, ditulis ke `log.bin`, dan dipastikan tersimpan di disk sebelum diteruskan ke orang lain. Tidak perlu menekan Simpan.
- Folder bersifat logis: hanya catatan di `portal.db`. Memindah atau mengganti nama folder tidak memindah apa pun di disk.
- File `.figcraft` lama dimasukkan lewat Import di dashboard. Riwayat versi di dalamnya diperkirakan tidak ikut terbawa (belum diuji).
- Unduh kembali sebagai `.figcraft` direncanakan di Fase 4.
- Dokumen yang dibuat lokal di editor belum tersimpan di server sampai Fase 4. Editor harus memberi tahu hal ini dengan jelas.

### Izin

- Peran: viewer, commenter, editor, owner. Diberikan ke user atau tim, pada folder atau file. Peran efektif adalah yang tertinggi di rantai folder.
- Satu fungsi `role()` dipakai oleh hub, dashboard, dan MCP.
- Browser dan MCP masuk ke hub dengan tiket acak (disimpan ter-hash, terikat ke user dan file). Peran dihitung saat bergabung. Server upstream sudah menegakkan hak lihat, komentar, dan edit.
- Publish, daftar tim, kode gabung, dan perintah admin dari luar ditolak.
- Saat akses dicabut, user logout, atau dinonaktifkan, sesi yang sedang aktif diputus.

### Dashboard dan editor

- Dashboard berupa HTML dari server (Rust, tanpa JavaScript): folder bertingkat, cari, rename, pindah, tempat sampah, share, admin user dan tim.
- File dibuka lewat `/app/?file=<id>`. Portal mengecek login dan peran sebelum menyajikan editor.
- Modul baru `apps/figcraft-web/src/portal.rs` mengatur nama user dan bergabung otomatis ke file.
- Perubahan kecil di `crates/ui-egui`: tombol Share membuka halaman akses di portal, dan Home ▸ Online mengarah ke dashboard.
- Keamanan: cookie `HttpOnly; Secure; SameSite=Lax`, perlindungan CSRF, pembatasan percobaan login.

### MCP remote (`/mcp`)

- Streamable HTTP dengan OAuth bawaan portal. User bisa melihat dan mencabut aplikasi yang terhubung.
- Claude bertindak dengan hak user yang login. Editnya muncul langsung di layar orang lain sebagai "Claude (nama)".
- Tool baru: daftar folder dan file, buat file, unduh hasil export, daftar aset, tempatkan aset, upload aset.
- Tool yang menyentuh file di server atau mengendalikan UI dimatikan. Perintah engine dibatasi dengan daftar yang diizinkan.
- Ada batas jumlah sesi, render, ukuran permintaan, dan laju per user.

## Usulan revisi: satu platform untuk banyak aplikasi

**Status: ditunda. Fokus sekarang hanya FigCraft.** Penambahan aplikasi lain (FilmCraft, VectorCraft, dan seterusnya) dilihat kemudian. Bagian ini disimpan sebagai arah jika nanti satu user perlu melihat proyek dari banyak aplikasi dengan satu penyimpanan.

Keputusan penyimpanan untuk saat ini: **tanpa RustFS**. File proyek, aset, dan export ada di volume `/data`. Akses aset dan export di portal dibuat lewat satu modul tersendiri, sehingga backend S3 bisa ditambahkan kemudian. Pertimbangkan RustFS lagi jika aplikasi kedua masuk, disk mulai penuh oleh aset, atau RustFS sudah berjalan untuk layanan lain.

```text
Portal pusat    akun, tim, proyek, folder, izin, daftar file, OAuth, dashboard
  PostgreSQL    data milik portal
  RustFS        aset, media, export, thumbnail, salinan versi file proyek
Layanan FigCraft    editor web, kolaborasi (log aktif di disk lokal), MCP
Layanan aplikasi lain    menyusul, memakai akun, izin, dan penyimpanan yang sama
```

- Daftar proyek lintas aplikasi berasal dari database portal, bukan dari object storage.
- Layanan FigCraft menanyakan izin ke portal, bukan menyimpan akun sendiri.
- PostgreSQL menggantikan SQLite karena data dipakai beberapa layanan.
- Aplikasi mengakses penyimpanan lewat API S3, sehingga RustFS bisa diganti.
- Salinan berkala file proyek ke RustFS bisa menjadi dasar riwayat versi.
- Tetap perlu satu salinan backup di luar server: database, disk FigCraft, dan RustFS.
- Belum diperiksa: apakah aplikasi lain punya versi web, kolaborasi, dan MCP seperti FigCraft.

## Fase pengerjaan

Ukuran relatif: S=1, M=3, L=5. Ini perbandingan antar fase, bukan perkiraan waktu.

| Fase | Isi | Ukuran |
|---|---|---|
| 0. Pembuktian risiko dan CI/CD | Lihat daftar di bawah, ditambah deploy otomatis dari `main` | S sampai M |
| 1. Akun dan editor ter-host | Portal, database, login dan undangan, daftar file (baru, import), Docker, backup | L |
| 2. Folder, tim, share | Folder bertingkat, izin per tim dan file, share link, rename, pindah, tempat sampah, cari, catatan audit | M sampai L |
| 3. MCP remote | OAuth, endpoint `/mcp`, sesi per user, screenshot dan link export | L |
| 4. Kenyamanan | File baru dan import dari dalam editor, pustaka aset, thumbnail, unduh `.figcraft`, font brand | M |

Folder dikerjakan sebelum MCP karena tool MCP bergantung pada folder dan izin. MCP tetap bagian dari rilis pertama untuk tim.

### Fase 0

1. Pastikan domain bisa diakses dari internet publik dengan HTTPS yang valid. Ini wajib untuk claude.ai, karena koneksinya datang dari server Anthropic.
2. Jalankan versi web dan `figcraft-server` apa adanya di Docker di belakang Traefik, dibatasi IP kantor. Tim sudah bisa mencoba editor.
3. Buat contoh kecil OAuth dan MCP yang diterima claude.ai dan Claude Code, sesuai dokumentasi connector terbaru.
4. Coba `PortalBackend` dengan tiket sederhana: bergabung, hanya lihat, dan pencabutan akses.
5. Uji file asli tim media: ukuran, memori browser, hasil render di server, dan koneksi WebSocket lebih dari 10 menit lewat Traefik.

## Deployment dan CI/CD

**Status: Fase 0 sudah ditulis, belum pernah dijalankan.** Berkasnya ada di `packaging/bidtech/` dan `.github/workflows/deploy-bidtech.yml`. Langkah setup server, serta daftar GitHub Secrets dan Variables, ada di [packaging/bidtech/README.md](../../packaging/bidtech/README.md).

- **Container:** Docker Compose di server, memakai network Traefik yang sudah ada, tanpa port yang dibuka di host. Data di volume Docker `figcraft-data`.
- **Deploy:** otomatis setiap push ke `main`, tanpa persetujuan manual.
  1. Cek: fmt, clippy, test, shellcheck.
  2. Build image di runner GitHub.
  3. Push ke GHCR.
  4. SSH ke server.
  5. Backup data versi yang sedang berjalan.
  6. Jalankan versi baru dan tunggu sampai sehat. Kalau gagal, kembali otomatis ke versi sebelumnya.
- **Rollback manual:** jalankan workflow dengan SHA commit lama.
- **Konfigurasi:** `.env` di server ditulis workflow dari GitHub Secrets dan Variables. `packaging/bidtech/.env.example` berisi daftar namanya.
- **Build web:** memakai font `storytold/craft-fonts` revisi `37827adc41fd165f9a9234ac40f94dbad353aa69` dan trunk 0.21.14, sama dengan rilis upstream. `FIGCRAFT_DEFAULT_SERVER` diisi alamat server Bidtech, karena bawaan upstream menunjuk server publik pihak ketiga.
- **Dampak ke user:** setiap deploy membuat editor terputus beberapa detik lalu tersambung lagi.
- **Backup:** arsip dibuat setiap deploy, ditambah cron malam (`backup.sh nightly`). Salinan ke luar server belum diatur, menunggu tujuan backup diputuskan.
- **Workflow upstream:** dinonaktifkan dari tab Actions, tanpa menghapus filenya.

### Penyimpangan dari AGENTS.md

- **Aturan 17:** workflow ini memanggil aksi `storytold/craft-common-actions` (toolchain, trunk, font), tapi langkah build image dan deploy ditulis sendiri. Pustaka bersama itu tidak punya alur deploy ke server sendiri.
- **Aturan 33:** workflow hanya mengecek `figcraft-server`. Pengecekan seluruh workspace tetap tugas `ci.yml` upstream, kalau diaktifkan.

### Ditambahkan di fase berikutnya

| Fase | Tambahan |
|---|---|
| 1 | Image dan container portal, router `/` ke portal, Secrets `PORTAL_SECRET_KEY` dan `PORTAL_BOOTSTRAP_ADMIN_PASSWORD`, Variable `PORTAL_BOOTSTRAP_ADMIN_EMAIL`, cek `cargo xtask layers` dan `cargo xtask wasm` |
| 1 | `IP_ALLOWLIST` dilonggarkan setelah login berjalan |
| 3 | Router `/mcp` dan endpoint OAuth, wajib terbuka ke internet untuk claude.ai |
| Saat tujuan diputuskan | Backup ke luar server: Secrets `BACKUP_REPOSITORY`, `BACKUP_PASSWORD`, dan kredensial tujuannya |

## Verifikasi

- Tiap crate yang diubah: `cargo fmt`, `cargo clippy`, `cargo test`. Lalu `cargo xtask layers` dan `cargo xtask wasm`.
- Fase 1: tanpa tiket ditolak, viewer tidak bisa mengedit, pencabutan akses memutus sesi. Uji dengan dua browser dan restart server.
- Fase 2: uji perhitungan peran untuk setiap kombinasi folder, tim, dan file.
- Fase 3: alur claude.ai dan Claude Code dari awal sampai akhir. User A tidak bisa menjangkau file user B.

## Keterbatasan

- Belum ada riwayat versi di server. Pemulihan mengandalkan backup.
- Font yang hanya ada di laptop desainer akan tampil beda di user lain dan di screenshot Claude.
- Team library lintas file belum didukung di versi portal.
- Versi web tidak mendukung import Sketch dan Penpot, camera raw, dan beberapa format gambar.
- File dengan banyak gambar besar membebani memori server dan browser. Besarnya diukur di Fase 0.
- Halaman login terbuka ke internet, sebagai konsekuensi connector claude.ai.

## Yang dibutuhkan sebelum mulai

- [ ] DNS `figcraft.bidtech.co.id` dan akses ke server (Docker, Compose v2.17+, Traefik v3)
- [ ] Nama network, entrypoint, dan certresolver Traefik
- [ ] User `deploy` dan kunci SSH di server
- [ ] GitHub Secrets dan Variables terisi (lihat `packaging/bidtech/README.md`)
- [ ] Workflow upstream yang tidak dipakai dinonaktifkan
- [ ] Spesifikasi server (RAM, disk) dan perkiraan jumlah user
- [ ] Tujuan penyimpanan backup

## Pertanyaan terbuka

| No | Pertanyaan | Jawaban |
|---|---|---|
| 1 | Bolehkah server ini diakses dari internet publik? Jika tidak, claude.ai tidak bisa terhubung. | |
| 2 | Apakah urutan fase (MCP setelah folder) bisa diterima? | |
| 3 | Apakah port SSH server bisa dijangkau dari GitHub, atau perlu self-hosted runner? | |
| 4 | Apakah repo `Bidtech-Solutions/figcraft` publik atau privat? | |
| 5 | Deploy langsung setiap push ke `main`, atau dengan persetujuan / di luar jam kerja? | Langsung setiap push |
| 6 | Traefik versi berapa (v2 atau v3)? Label pembatas IP berbeda nama. | |
| 7 | Apakah Traefik berada di belakang proxy lain (misalnya Cloudflare)? | |
| 8 | | |
