# Serah-terima untuk agen (fork Bidtech)

Baca ini dulu bila Anda agen yang melanjutkan pekerjaan di repo ini, sesi apa pun dan alat apa pun. Isinya keputusan operator dan cara kerja yang berlaku. Riwayat dan status rinci ada di `progres.md`.

## Keputusan operator yang berlaku

- **Fork milik Bidtech (2026-12-13).**
  - Tidak ada PR ke storytold/figcraft.
  - Aturan `AGENTS.md` yang bertentangan dengan kebutuhan Bidtech gugur. Catat setiap pengecualian di `packaging/bidtech/README.md` › "Pengecualian aturan khusus fork Bidtech".
  - Aturan soal rahasia, keamanan dan tindakan yang tak bisa dibatalkan tetap berlaku.
- **Fitur prototipe dari upstream** dikurasi, lalu dimodifikasi sesuai kebutuhan Bidtech saat sinkron (`packaging/bidtech/dev/sync-upstream.sh`).
- **Rencana kerja aktif:** [rencana-berikutnya.md](rencana-berikutnya.md) (2026-12-22).
  - Jalur S: sinkron upstream 0.21 lewat merge penuh, dua tahap (sebelum dan sesudah bump craft-libs/egui).
  - Jalur F: evaluasi pengguna MCP kedua (paste, screenshot transparan, bentuk hasil, pemilih, lint, ekspor URL, salin lintas file, mockup, koneksi).
  - Rencana yang sudah selesai (link prototipe HTML, brief, Jalur E) diarsipkan di `progres.md` › "Arsip: …". Jangan membuat file rencana baru di samping yang aktif; arsipkan yang lama ke `progres.md`.
- **Design brief dan design system untuk manusia:** [panduan-design-brief.md](panduan-design-brief.md) (bahasa Indonesia).
  - Panduan untuk agen ada di portal: `bidtech://guide/design-brief` dan `bidtech://guide/design-system` (`apps/bidtech-portal/src/mcp/guide.rs`).
  - Contoh di panduan agen dijalankan tes `the_guides_worked_examples_run_as_written`: ubah contoh dan tes bersama-sama.
- **Bahasa:** laporan ke operator dalam bahasa Indonesia.

## Cara kerja per tahap (otomatis, tanpa menunggu review)

Operator meminta setiap tahap dikerjakan sampai selesai tanpa berhenti. Operator baru mereview setelah semua tahap selesai.

1. Build, lalu uji lokal: tes Rust, Playwright untuk browser, dan MCP (terutama alur agen). Perbaiki ketidaksesuaian, error dan potensi bug sampai uji lokal lulus.
2. Commit di branch `main`, lalu push ke `origin main`. Push ke main men-deploy production lewat `.github/workflows/deploy-bidtech.yml`; ini sudah diizinkan operator.
3. Pantau CI/CD dengan satu `gh run watch <id> --interval 60 --exit-status`. Bila gagal: perbaiki, uji lokal lagi, push, pantau lagi, sampai hijau.
4. Uji di production dengan test case yang sama. Bila ada masalah: perbaiki dan ulangi dari langkah 1.
5. Centang tahapnya di `progres.md` dan di rencana, beserta apa yang dijalankan dan diukur. Lanjut ke tahap berikutnya.

Berhenti dan laporkan bila dua perbaikan berbeda untuk kegagalan yang sama tidak berhasil. Bila kegagalan ada di sisi server atau infrastruktur, laporkan; jangan mengubah infrastruktur.

Commit diakhiri baris `Co-Authored-By` sesuai alat Anda. Jangan meng-commit file scratch, `.claude/` atau rahasia.

## Perintah yang terbukti jalan (Windows + Git Bash + Docker)

- **Cargo** (di container):
  - `MSYS_NO_PATHCONV=1 bash packaging/bidtech/dev/cargo.sh <args>`;
  - tes butuh `CRAFT_FONTS_DIR=/fonts`;
  - contoh: `CRAFT_FONTS_DIR=/fonts MSYS_NO_PATHCONV=1 bash packaging/bidtech/dev/cargo.sh test -p bidtech-portal`.
- **Pemeriksaan per crate:** `cargo fmt`, `cargo clippy -p <crate> --all-targets`, `cargo test -p <crate>`. Tambahan bila berlaku: `cargo xtask layers`, `cargo xtask parity`, dan untuk web `cargo check -p figcraft-web --target wasm32-unknown-unknown`.
- **Stack lokal dan Playwright:** lihat `progres.md` › "Menjalankan stack lokal dan Playwright" (`packaging/bidtech/dev/local.sh`, `tests/e2e-bidtech/run.sh`).
- **GitHub CLI:** `"C:/Program Files/GitHub CLI/gh.exe" -R Bidtech-Solutions/figcraft ...`.
- **Production:** https://figcraft.bidtech.co.id. Agen MCP memakai connector "FigCraft Bidtech" (tool `design_brief`, `batch`, `screenshot`, dan lainnya).

## Hal teknis yang perlu diingat

- **Presenter prototipe** (`crates/ui-egui/src/present/`): frame yang scroll di dalam layarnya digambar berlapis (`present/layers.rs`): latar frame, isi, lapisan menempel, lapisan tertahan. Scroll hanya menggeser tekstur. Jangan kembalikan ke render ulang per langkah scroll.
- **Link prototipe:** `apps/bidtech-portal/src/prototype.rs` dan `web/prototype.rs`. `pin_sidebars` membuat sidebar dashboard tertahan.
- **Gotcha agen MCP saat membangun desain:**
  - `fills: []` bersama `fill` di props membuang isian;
  - teks di auto layout butuh `sizingH: fill` + `textAutoResize: height` agar membungkus;
  - isi instance diubah lewat `node.set` pada teks anaknya.
