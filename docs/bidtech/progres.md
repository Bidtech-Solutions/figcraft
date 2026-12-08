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

Fase 0: build image lokal (`dev/local.sh build p0a`), lalu deploy lokal. Portal: test hub sudah lulus; berikutnya `config.rs` (belum dikompilasi, belum di-commit) dan login.

## Selesai

| Langkah | Commit |
|---|---|
| Rencana, berkas deploy Fase 0, catatan progres | `999604533` |
| Stack lokal pengganti server kantor | `efd42748f` |
| Portal: peran, database, backend hub | `ceb85aa86` |
| Test hub portal + tes tabel peran, `share_visits`, perbaikan build image di Windows | (commit ini) |

## Tersisa (urutan kerja)

Fase 0
- [x] Lingkungan build di Docker (`dev/cargo.sh`), stack lokal (`compose.local.yml`, `dev/local.sh`)
- [x] shellcheck dan `nginx -t`
- [x] Test `figcraft-server` di container (baseline sebelum mengubah apa pun): 143 lulus
- [ ] Build image lokal, deploy lokal lewat `deploy.sh`, cek `/app/` dan `/ws/` lewat Traefik
- [ ] Skenario gagal: image rusak harus kembali ke versi sebelumnya
- [ ] Backup dan uji restore

Fase 1 (portal `apps/bidtech-portal`)
- [x] Kerangka crate, database SQLite dan migrasi
- [ ] Konfigurasi (`PORTAL_*`)
- [x] `PortalBackend` (membungkus `Store`): tiket, peran, tolak jalur lain, revoke lewat koneksi manage internal
- [x] Integration test hub: tanpa tiket ditolak, viewer tidak bisa edit, revoke memutus, publish/team/manage ditolak
- [ ] Login, sesi, CSRF, undangan, admin pertama
- [ ] Daftar file, file baru, import `.figcraft`, halaman `/app/?file=` dengan meta tag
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
| 2026-12-08 | `cargo test -p figcraft-server` (container) | 143 lulus |
| 2026-12-08 | `bidtech-portal`: fmt, clippy `-D warnings`, test | lulus; 2 unit (tabel peran), 9 integration (hub: tanpa tiket, tiket file lain, viewer lewat klien mentah ditolak `VIEW_ONLY`, cabut akses, naik peran, logout, trash, jalur manage/publish/resolve/team ditolak, admin hanya dari loopback) |

## Belum bisa dites

- Deploy ke server kantor, Traefik kantor, claude.ai sungguhan: dilarang atau butuh domain publik.

## Keputusan yang diambil sendiri

- **Satu proses portal**: hub di :47900 dan HTTP di :8080 dalam satu container; Traefik `/ws/` ke hub, sisanya ke portal. Alasan: satu database, pencabutan akses langsung tanpa jaringan antar-container.
- **Satu tiket per join** (link id `t-<id>`); setiap perubahan izin memanggil `reconcile()`, yang memutus sesi yang haknya berubah dan menghapus tiket yang sudah tidak berhak. Alasan: pencabutan berlaku seketika dan tiket bocor tidak bisa dipakai ulang.
- **Manage hub hanya dari loopback** dengan kunci acak per proses. Alasan: jalur admin hub tidak terbuka ke luar walau kunci bocor.
- **`PORTAL_SECRET_KEY` tidak dipakai**: sesi dan tiket disimpan sebagai hash SHA-256 di database, jadi tidak ada kunci tanda tangan. Docs dan `.env.example` disesuaikan di Fase 1.

## Masalah

- Checkout Windows memakai CRLF (`core.autocrlf=true`), sehingga `packaging/env.sh` tidak bisa membaca versi dari `Cargo.toml` di container Linux. Diatasi di `dev/build-images.sh`: versi dibaca di sini dan dikirim sebagai `FIGCRAFT_VERSION`. CI (checkout Linux) tidak terdampak.
