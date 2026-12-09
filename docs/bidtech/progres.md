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

Fase 0, 1 dan 2 selesai secara lokal. Kode dan test Rust Fase 3 selesai (`c07964234`). Berikutnya: image `p3a`, deploy lokal, cek discovery dan `/mcp` lewat Traefik, coba Claude Code ke endpoint lokal, README.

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
- [ ] Image `p3a`, deploy lokal, discovery dan `/mcp` lewat Traefik
- [ ] Claude Code ke endpoint lokal (bila memungkinkan)
- [ ] README (connector, IP allowlist untuk claude.ai)

## Hasil tes

| Tanggal | Apa | Hasil |
|---|---|---|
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

- Deploy ke server kantor, Traefik kantor, claude.ai sungguhan: dilarang atau butuh domain publik.

## Keputusan yang diambil sendiri

- **Satu proses portal**: hub di :47900 dan HTTP di :8080 dalam satu container; Traefik `/ws/` ke hub, sisanya ke portal. Alasan: satu database, pencabutan akses langsung tanpa jaringan antar-container.
- **Satu tiket per join** (link id `t-<id>`); setiap perubahan izin memanggil `reconcile()`, yang memutus sesi yang haknya berubah dan menghapus tiket yang sudah tidak berhak. Alasan: pencabutan berlaku seketika dan tiket bocor tidak bisa dipakai ulang.
- **Manage hub hanya dari loopback** dengan kunci acak per proses. Alasan: jalur admin hub tidak terbuka ke luar walau kunci bocor.
- **Bahasa portal**: teks memakai kunci Inggris (aturan 16) dengan tabel Indonesia di `src/i18n.rs`, dipilih dari `Accept-Language` (default Indonesia). Menyimpang dari aturan 16 (terjemahan di craft-i18n) karena craft-i18n tidak mencakup portal fork ini.
- **Sesi**: cookie `__Host-bt_session` (HttpOnly, Secure, SameSite=Lax), 14 hari (`PORTAL_SESSION_DAYS`); form memakai token CSRF per sesi plus cek `Origin`. Login dibatasi 10 gagal per email dan 50 per alamat per 15 menit.
- **Admin pertama**: `PORTAL_BOOTSTRAP_ADMIN_EMAIL/PASSWORD` hanya dipakai saat belum ada akun; alternatif tanpa secret: `docker compose exec figcraft-portal bidtech-portal invite-admin EMAIL`.
- **`PORTAL_SECRET_KEY` tidak dipakai**: sesi dan tiket disimpan sebagai hash SHA-256 di database, jadi tidak ada kunci tanda tangan. Docs dan `.env.example` disesuaikan di Fase 1.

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
- **Tes Playwright di `tests/e2e-bidtech/` (TypeScript)**: bukan kode aplikasi, jadi aturan 11 (Rust saja) tidak dilanggar untuk aplikasi; dijalankan di image Playwright, tanpa Node di komputer ini. Lisensi paket: Apache-2.0 dan MIT.

## Masalah

- Checkout Windows memakai CRLF (`core.autocrlf=true`), sehingga `packaging/env.sh` tidak bisa membaca versi dari `Cargo.toml` di container Linux. Diatasi di `dev/build-images.sh`: versi dibaca di sini dan dikirim sebagai `FIGCRAFT_VERSION`. CI (checkout Linux) tidak terdampak.
- Build wasm release (LTO fat) dengan 6 job membuat VM Docker Desktop (sekitar 6 GB) kehabisan memori; daemon berhenti menjawab (HTTP 500). `dev/build-images.sh` kini membatasi build web ke 3 job (`WEB_CPUS`). Dengan 3 job pun link akhir (LTO fat) dimatikan karena kehabisan memori. Keputusan: image **lokal** membangun wasm dengan LTO thin dan 8 codegen unit (batas ukuran dinaikkan ke 60 MiB khusus lokal); CI dan produksi tetap memakai profil `web-release` asli. `WEB_FULL=1` memakai profil asli bila memori cukup. Alternatif (menaikkan memori VM lewat `.wslconfig`) tidak diambil karena mengubah pengaturan komputer operator.
- `local.sh host` dulu menjalankan perintah lewat entrypoint image `docker:cli`, yang mengubah `rm ...` menjadi `docker rm ...` (diam-diam tidak menghapus apa pun). Diperbaiki dengan `--entrypoint ""`.
- Docker Desktop sempat mati sendiri (kemungkinan tertutup semalam) dan sekali macet; dijalankan ulang dengan `docker desktop start/restart`. Container proyek lain di komputer ini tidak disentuh (semuanya sudah berhenti sebelumnya).
