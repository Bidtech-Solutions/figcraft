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

Fase 0 selesai secara lokal. Fase 1: `apps/figcraft-web/src/portal.rs` (ditulis, belum dites), lalu image portal (`Dockerfile.portal` ditulis), compose Fase 1, deploy lokal, Playwright.

## Selesai

| Langkah | Commit |
|---|---|
| Rencana, berkas deploy Fase 0, catatan progres | `999604533` |
| Stack lokal pengganti server kantor | `efd42748f` |
| Portal: peran, database, backend hub | `ceb85aa86` |
| Test hub portal + tes tabel peran, `share_visits`, perbaikan build image di Windows | `80bada013` |
| Portal web: login, sesi, CSRF, undangan, admin, daftar file/folder, file baru, impor, halaman editor dengan tiket | (commit ini) |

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
- [ ] `apps/figcraft-web/src/portal.rs` dan hook kecil di `ui-egui` (Share, Home)
- [ ] Image portal, compose, deploy lokal, Playwright dasar

Fase 2
- [ ] Folder bertingkat, tim, grant, `role()` dengan tes tabel
- [ ] Share link, rename, pindah, trash, cari, audit log, pencabutan live
- [ ] Playwright lengkap

Fase 3
- [ ] OAuth (discovery, registrasi client, PKCE, refresh), `/mcp`, worker per user/file, allowlist perintah
- [ ] Tes OAuth, isolasi user, `batch` terlarang, edit live; Claude Code ke endpoint lokal

## Hasil tes

| Tanggal | Apa | Hasil |
|---|---|---|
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

## Masalah

- Checkout Windows memakai CRLF (`core.autocrlf=true`), sehingga `packaging/env.sh` tidak bisa membaca versi dari `Cargo.toml` di container Linux. Diatasi di `dev/build-images.sh`: versi dibaca di sini dan dikirim sebagai `FIGCRAFT_VERSION`. CI (checkout Linux) tidak terdampak.
- Build wasm release (LTO fat) dengan 6 job membuat VM Docker Desktop (sekitar 6 GB) kehabisan memori; daemon berhenti menjawab (HTTP 500). `dev/build-images.sh` kini membatasi build web ke 3 job (`WEB_CPUS`). Dengan 3 job pun link akhir (LTO fat) dimatikan karena kehabisan memori. Keputusan: image **lokal** membangun wasm dengan LTO thin dan 8 codegen unit (batas ukuran dinaikkan ke 60 MiB khusus lokal); CI dan produksi tetap memakai profil `web-release` asli. `WEB_FULL=1` memakai profil asli bila memori cukup. Alternatif (menaikkan memori VM lewat `.wslconfig`) tidak diambil karena mengubah pengaturan komputer operator.
- Docker Desktop sempat mati sendiri (kemungkinan tertutup semalam) dan sekali macet; dijalankan ulang dengan `docker desktop start/restart`. Container proyek lain di komputer ini tidak disentuh (semuanya sudah berhenti sebelumnya).
