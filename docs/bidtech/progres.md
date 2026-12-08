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

Fase 0: menguji berkas deploy secara lokal.

## Selesai

| Langkah | Commit |
|---|---|
| Rencana, berkas deploy Fase 0, catatan progres | (commit pertama) |

## Tersisa

- Fase 0: lingkungan build di Docker, stack lokal (`compose.local.yml`), uji image, `nginx -t`, shellcheck, `deploy.sh` dan `backup.sh` termasuk rollback, uji restore.
- Fase 0: prototipe `PortalBackend` dan OAuth/MCP.
- Fase 1: portal, akun, editor ter-host.
- Fase 2: folder, tim, share.
- Fase 3: MCP remote.

## Hasil tes

Belum ada.

## Belum bisa dites

- Deploy ke server kantor, Traefik kantor, claude.ai sungguhan: dilarang atau butuh domain publik.

## Keputusan yang diambil sendiri

Belum ada.

## Masalah

Belum ada.
