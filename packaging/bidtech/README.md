# Deploy FigCraft Bidtech

Berkas di folder ini memasang FigCraft di server kantor dengan Docker, di belakang Traefik, dan memperbaruinya otomatis setiap ada push ke `main`. Rencana lengkapnya ada di [docs/bidtech/rencana-hosting.md](../../docs/bidtech/rencana-hosting.md).

Isi saat ini adalah **Fase 3**: portal dengan akun dan izin per orang, folder, tim dan share, di depan editor browser dan server kolaborasi, plus MCP untuk Claude. Semuanya berjalan dalam **satu container**, `figcraft-portal`.

| Alamat | Isi |
|---|---|
| `https://<domain>/` | Home bergaya FigCraft: masuk, file dan folder, file desain dan board baru, impor `.figcraft`, berbagi, tempat sampah, administrasi |
| `https://<domain>/app/?file=<id>` | Editor untuk satu file. Halaman ini membawa tiket sekali pakai milik orang yang membukanya. |
| `wss://<domain>/ws/` | Kolaborasi. Hanya menerima tiket dari portal. |
| `https://<domain>/mcp` | MCP untuk claude.ai dan Claude Code, dengan login OAuth ke portal. |

`IP_ALLOWLIST` membatasi siapa yang bisa menjangkau situs (Traefik menjawab 403 untuk alamat lain). **Keputusan Bidtech: `0.0.0.0/0`, terbuka untuk semua alamat**, dengan login sebagai pengaman: claude.ai menghubungi `/mcp` dan `/oauth/token` dari cloud Anthropic, link undangan dan reset password dibuka dari mana saja, dan tim bisa bekerja di luar kantor. Yang menjaga situs: semua halaman, editor, kolaborasi dan MCP butuh login atau token; login dibatasi 10 gagal per email dan 50 per alamat per 15 menit; kode reset password dan undangan juga dibatasi. Kalau nanti ingin dipersempit, cukup ubah Variable ini (misalnya IP kantor saja), tanpa mengubah kode.

## Cara kerja deploy

Setiap push ke `main` menjalankan [deploy-bidtech.yml](../../.github/workflows/deploy-bidtech.yml):

1. **Cek:** `cargo fmt`, clippy dan test `figcraft-server` serta `bidtech-portal`, shellcheck skrip di folder ini.
2. **Build:** editor browser (dengan font dari `storytold/craft-fonts`) dan binary portal di runner GitHub, dirakit oleh [portal-context.sh](portal-context.sh) menjadi image `figcraft-portal`.
3. **Push:** ke `ghcr.io/<owner>/figcraft-portal`, dengan tag SHA commit dan `main`.
4. **Deploy:** lewat SSH, workflow menyalin `compose.yml` dan skrip ke `DEPLOY_PATH`, menulis `.env` dari Secrets dan Variables, lalu menjalankan `deploy.sh`.
5. **`deploy.sh`:**
   1. Menarik image baru.
   2. Menghentikan versi yang berjalan dan mem-backup datanya.
   3. Menjalankan versi baru dan menunggu sampai sehat.
   4. Kalau gagal, menjalankan lagi versi sebelumnya dengan file compose miliknya sendiri (`.deployed-compose.yml`) dan menandai workflow gagal.

**Tanpa build ulang bila kode tidak berubah:** workflow menghitung sidik jari (hash) dari semua yang masuk ke image (kode, `Cargo.lock`, skrip pembuat image, domain, versi craft-fonts dan trunk, batas ukuran wasm). Push yang hanya mengubah workflow, `docs/bidtech`, tes Playwright atau skrip deploy di server tidak membangun apa pun: image dari hash yang sama (tag `src-<hash>` di GHCR) diberi tag commit ini lalu di-deploy, dan job Checks serta Build dilewati. Skrip deploy tetap dicek shellcheck di setiap run. Untuk memaksa build (misalnya setelah mengubah langkah build di workflow): Actions › Deploy Bidtech › Run workflow, centang **rebuild**.

Setiap deploy membuat editor yang sedang terbuka terputus beberapa detik, lalu tersambung lagi sendiri.

**Rollback manual:** Actions › Deploy Bidtech › Run workflow, isi `tag` dengan SHA commit build sebelumnya. Langkah ini tidak membangun ulang. Image versi berjalan dan versi sebelumnya disimpan di server. Versi yang lebih lama ditarik lagi dari GHCR.

## Persiapan server (sekali saja)

Server butuh Linux, Docker Engine, Docker Compose v2.17 atau lebih baru (untuk `--wait`), dan Traefik v3 yang sudah berjalan di Docker.

1. **Buat user deploy:**
   ```sh
   sudo adduser --disabled-password --gecos "" deploy
   sudo usermod -aG docker deploy
   sudo install -d -o deploy -g deploy -m 750 /opt/figcraft /opt/figcraft/backups
   ```
   Anggota grup `docker` praktis setara root di server. Pakai user ini hanya untuk deploy.
2. **Buat kunci SSH di laptop admin, bukan di server:**
   ```sh
   ssh-keygen -t ed25519 -C figcraft-deploy -f figcraft-deploy -N ""
   ```
   Isi `figcraft-deploy.pub` masuk ke `/home/deploy/.ssh/authorized_keys` di server. Isi `figcraft-deploy` (kunci privat) masuk ke secret `DEPLOY_SSH_KEY`, lalu hapus file itu dari laptop.
3. **Ambil host key server** untuk `DEPLOY_KNOWN_HOSTS`:
   ```sh
   ssh-keyscan -p 22 <host>
   ```
   Cocokkan sidik jarinya dengan `ssh-keygen -lf /etc/ssh/ssh_host_ed25519_key.pub` di server.
4. **Pastikan SSH bisa dijangkau dari runner GitHub.** Kalau port SSH hanya terbuka di jaringan kantor, deploy lewat SSH tidak jalan. Kabari tim, karena caranya perlu diganti.
5. **Cari nilai Traefik:**
   - Nama network: `docker network ls`
   - Subnet-nya (untuk `TRUSTED_PROXY`): `docker network inspect <network> --format '{{(index .IPAM.Config 0).Subnet}}'`
   - Nama entrypoint HTTPS dan certresolver dari konfigurasi Traefik.
6. **DNS:** `figcraft.bidtech.co.id` mengarah ke server.

## Administrator pertama

Pilih salah satu cara:

- **Tanpa secret (disarankan):** setelah deploy pertama, jalankan di server:
  ```sh
  cd /opt/figcraft
  COMPOSE_FILE=.deployed-compose.yml FIGCRAFT_TAG=$(cat .deployed-tag) \
    docker compose exec figcraft-portal bidtech-portal invite-admin nama@bidtech.co.id "Nama"
  ```
  Perintah ini mencetak link undangan sekali pakai (berlaku 7 hari). Buka link itu, isi nama dan kata sandi.
- **Dengan secret:** isi variable `PORTAL_BOOTSTRAP_ADMIN_EMAIL` dan secret `PORTAL_BOOTSTRAP_ADMIN_PASSWORD` (minimal 10 karakter). Keduanya hanya dipakai selama portal belum punya akun sama sekali. Setelah masuk, ganti kata sandi di halaman Akun, lalu hapus secret itu.

Orang lain ditambahkan oleh administrator di halaman **Orang**. Portal tidak mengirim email: administrator menyalin link undangan dan mengirimnya sendiri. Lupa kata sandi ditangani dengan tombol **Link undangan baru**.

## GitHub Variables

Diisi di Settings › Secrets and variables › Actions › **Variables**.

| Variable | Wajib | Contoh / bawaan |
|---|---|---|
| `FIGCRAFT_DOMAIN` | ya | `figcraft.bidtech.co.id` |
| `TRAEFIK_NETWORK` | ya | `traefik` |
| `TRAEFIK_CERTRESOLVER` | ya | `letsencrypt` |
| `IP_ALLOWLIST` | ya | `0.0.0.0/0` (keputusan Bidtech: terbuka, pengaman lewat login). Bisa dipersempit, misalnya `203.0.113.10/32`; beberapa dipisah koma |
| `TRAEFIK_ENTRYPOINT` | tidak | `websecure` |
| `TRUSTED_PROXY` | tidak | `172.16.0.0/12`; lebih baik subnet network Traefik |
| `DEPLOY_PORT` | tidak | `22` |
| `DEPLOY_PATH` | tidak | `/opt/figcraft` |
| `MAX_FILE_MB` | tidak | `64` |
| `BACKUP_DIR` | tidak | `/opt/figcraft/backups` |
| `BACKUP_KEEP` | tidak | `14` |
| `PORTAL_SESSION_DAYS` | tidak | `14`: berapa hari orang tetap masuk |
| `PORTAL_ICONS` | tidak | `1`: unduh pustaka ikon untuk agen saat portal start; `0` mematikannya |
| `PORTAL_MCP_PER_USER` | tidak | `16`: sesi agen per orang |
| `PORTAL_MCP_SESSIONS` | tidak | `64`: sesi agen di server |
| `PORTAL_BOOTSTRAP_ADMIN_EMAIL` | tidak | Lihat "Administrator pertama" |
| `GHCR_PULL_USER` | tidak | Akun GitHub pemilik `GHCR_PULL_TOKEN`, bila secret itu diisi (bawaan: akun yang menjalankan workflow) |
| `SMTP_HOST` | untuk email undangan | `mx.bidtech.co.id` (kosong: link undangan ditampilkan untuk disalin, lupa password tidak tersedia) |
| `SMTP_PORT` | tidak | `587` |
| `SMTP_SECURITY` | tidak | `starttls` |
| `SMTP_USER` | untuk email undangan | `figcraft@bidtech.co.id` |
| `MAIL_FROM` | untuk email undangan | `FigCraft <noreply@bidtech.co.id>` |
| `INVITE_DOMAINS` | tidak | kosong (siapa saja), atau `bidtech.co.id` |

`FIGCRAFT_DOMAIN` ikut tertanam di build editor. Mengubahnya butuh build baru, cukup dengan push berikutnya.

## Email undangan

Saat pemilik file membagikan file ke email yang belum punya akun (halaman **Bagikan**, juga tombol Share di editor), portal membuat akun undangan dan mengirim email undangan (HTML dengan versi teks). Tanpa server email, link undangan ditampilkan untuk disalin. Isi di **Variables**: `SMTP_HOST` (misalnya `mx.bidtech.co.id`), `SMTP_PORT` (`587`), `SMTP_SECURITY` (`starttls`), `SMTP_USER` (akun pengirim), `MAIL_FROM` (misalnya `FigCraft <noreply@bidtech.co.id>`), dan bila perlu `INVITE_DOMAINS` (misalnya `bidtech.co.id`: orang non-admin hanya bisa mengundang alamat di domain itu). Kata sandinya di **Secret** `SMTP_PASSWORD`, tidak pernah di repo. Satu orang bisa mengirim paling banyak 20 undangan per jam.

## GitHub Secrets

Diisi di Settings › Secrets and variables › Actions › **Secrets**, atau sebagai secret Environment `production`.

| Secret | Wajib | Isi |
|---|---|---|
| `DEPLOY_HOST` | ya | IP atau hostname server |
| `DEPLOY_USER` | ya | `deploy` |
| `DEPLOY_SSH_KEY` | ya | Kunci privat dari langkah 2, termasuk baris `BEGIN` dan `END` |
| `DEPLOY_KNOWN_HOSTS` | ya | Keluaran `ssh-keyscan` dari langkah 3 |
| `GHCR_PULL_TOKEN` | tidak | Personal access token (classic) dengan izin `read:packages`. Tidak perlu untuk deploy: workflow memakai token job-nya sendiri, yang hanya berlaku selama job berjalan. Isi hanya bila ingin menarik image dari server secara manual |
| `PORTAL_BOOTSTRAP_ADMIN_PASSWORD` | tidak | Lihat "Administrator pertama" |
| `SMTP_PASSWORD` | untuk email undangan | Kata sandi akun email pengirim (lihat "Email undangan") |

Image yang dibangun dari repo privat bersifat privat di GHCR. Saat deploy, server menariknya dengan token job workflow (`GITHUB_TOKEN`, izin `packages: read`), yang kedaluwarsa begitu job selesai, lalu `deploy.sh` logout lagi; tidak ada token permanen di server. Push image memakai `GITHUB_TOKEN` bawaan, jadi tidak perlu secret tambahan.

Portal tidak butuh kunci rahasia sendiri: sesi, undangan, dan tiket disimpan sebagai hash di database. Kredensial backup di luar server belum dipakai. Daftarnya ada di [.env.example](.env.example).

## Data

Volume `figcraft-data` berisi semua data:

| Isi | Letak di volume |
|---|---|
| Akun, folder, izin, link share, log aktivitas | `portal.db` (SQLite) |
| File desain | `store/` |
| Aset, export agen, font (tanpa S3) | `assets/`, `exports/`, `fonts/` |

## Aset

Halaman **Assets** (sidebar, atau tautan di halaman folder) menyimpan gambar untuk dipakai di desain: PNG, JPEG, WebP, GIF dan SVG.
- Gambar di atas 4096 px diperkecil saat diunggah, dengan proporsi yang sama.
- Aset di folder mengikuti izin folder itu: viewer ke atas bisa melihat dan memakai, editor ke atas bisa mengunggah, mengganti nama dan menghapus.
- Aset di tingkat atas hanya untuk pemiliknya.
- Folder yang dihapus permanen dari Trash ikut menghapus asetnya.

**Unduh `.figcraft`:** editor dan pemilik file bisa mengunduh file dalam keadaan sekarang dari halaman Bagikan (juga dialog Share di editor). Viewer, commenter dan pengunjung lewat link share tidak bisa. Setiap unduhan dicatat di log aktivitas.

Export dari agen dan link unggah yang kedaluwarsa dihapus saat portal mulai dan setiap jam.
- SVG dikirim dengan `Content-Security-Policy: sandbox`, jadi skrip di dalamnya tidak berjalan.

### Bucket S3 (opsional)

Aset, export agen dan font bisa disimpan di bucket S3-compatible (RustFS, MinIO, AWS S3, R2), bukan di volume:
1. Buat bucket privat dan kunci akses yang hanya boleh ke bucket itu.
2. Isi GitHub Variables `S3_ENDPOINT`, `S3_BUCKET`, `S3_REGION`, `S3_PATH_STYLE` dan Secrets `S3_ACCESS_KEY`, `S3_SECRET_KEY`.
3. Kalau sudah ada aset di volume, jalankan dulu `docker exec figcraft-figcraft-portal-1 bidtech-portal migrate-blobs` di server. Variabel S3 harus sudah ada di `.env`, misalnya setelah deploy dengan variabel terisi. Salinan di volume tidak dihapus.
4. Deploy. Log portal saat mulai menyebut tempat penyimpanannya (`assets, exports and fonts in S3 bucket …`).

Bucket tidak pernah dibuka untuk publik: setiap unduhan lewat portal, yang mengecek izinnya. **Isi bucket tidak ikut arsip backup portal**, jadi backup bucket diatur terpisah di penyedianya.

## Backup

- Setiap deploy membuat arsip `figcraft-deploy-*.tar.gz` di `BACKUP_DIR` sebelum versi baru dijalankan.
- Backup malam dipasang sekali dengan cron milik user `deploy` (`crontab -e`):
  ```cron
  30 2 * * * /opt/figcraft/backup.sh nightly >>/opt/figcraft/backups/backup.log 2>&1
  ```
  Portal berhenti beberapa detik saat arsip dibuat, supaya database dan file tersalin utuh.
- Yang tersimpan adalah `BACKUP_KEEP` arsip terbaru untuk tiap jenis.
- **Arsip ini masih di server yang sama.** Salin juga ke mesin lain. Arsip berisi semua file desain dan daftar akun, jadi simpan serahasia server itu sendiri.
- **Pulihkan:**
  ```sh
  cd /opt/figcraft
  export COMPOSE_FILE=.deployed-compose.yml FIGCRAFT_TAG=$(cat .deployed-tag)
  docker compose stop
  docker run --rm -v figcraft-data:/data -v /opt/figcraft/backups:/b:ro alpine:3 \
    sh -c 'rm -rf /data/* && tar xzf /b/<arsip>.tar.gz -C /data && chown -R 65532:65532 /data'
  docker compose up -d
  ```
  Uji langkah ini sekali sebelum pekerjaan asli masuk.

## Claude (MCP)

Alamat connector: `https://<domain>/mcp`. Claude bekerja **atas nama orang yang menghubungkannya**: hanya file yang bisa dibuka orang itu, dengan peran yang sama, dan editnya tampil langsung di editor orang lain sebagai "Nama aplikasi (Nama orang)".

- **claude.ai**: Settings › Connectors › Add custom connector, isi alamat di atas. Claude membuka halaman masuk portal, lalu halaman persetujuan; pilih Hubungkan.
- **Claude Code**: `claude mcp add --transport http figcraft https://<domain>/mcp`, lalu `/mcp` di Claude Code untuk masuk.
- Alat yang tersedia: `list_files`, `open_file` (wajib sebelum alat desain), `create_file`, lalu alat desain bawaan FigCraft (`run_command`, `batch`, `create_node`, `set_properties`, `inspect_document`, `get_node`, `screenshot`, `export`, `undo`, `redo`, dan lainnya). Perintah dibatasi ke perintah desain, juga di dalam `batch`. Agen tidak bisa menulis atau membaca file di server: `export` mengembalikan hasilnya di balasan.
- Memutus: menu **Aplikasi terhubung** (`/account/apps`) mencabut aplikasi dan menghentikan agennya seketika. Menonaktifkan orang juga menghentikan agennya; mencabut aksesnya ke sebuah file mengeluarkan agennya dari file itu.
- Batas: 4 sesi MCP per orang dan 32 total; sesi berhenti setelah 30 menit diam. Token akses berlaku 1 jam dan diperbarui otomatis; tanpa dipakai 30 hari aplikasi harus dihubungkan lagi.
- Penyimpanan: perubahan agen tersimpan otomatis di server. Setiap alat yang mengubah desain menunggu konfirmasi server paling lama 1 detik: `{"saved": true}` bila sudah diterima, `{"saved": "pending"}` bila masih di jalan. Panggilan berikutnya langsung dikerjakan, perubahan tetap dikirim berurutan, dan jawaban berikutnya (alat apa pun) memberi status terbaru, termasuk `{"saved": "failed", "why": …}` bila sambungan berakhir sebelum server menerima semuanya. `file.save` tidak diperlukan dan ditolak dengan penjelasan.
- Setiap jawaban alat memuat `{"durationMs": …}`, yaitu lama server mengerjakannya; sisanya adalah waktu jaringan. Log portal mencatat hal yang sama (`mcp <sesi> <alat>: N ms`). Alat yang mengubah desain memberi `warnings` bila memakai font yang tidak ada di server, dan `measure_text` memakai pengecekan yang sama (`fontFound`, `setIn`). `dryRun` tidak menjawab `saved`.
- Panduan dan template tugas untuk agen:
  - Resource Markdown `bidtech://guide/…`: `workflow` (alur kerja dan contoh batch lengkap), `sub-agents` (resep beberapa agen bersamaan), `prototyping` (interaksi, overlay, variabel, flow, link), `import-web-page`, `pictures-and-icons`.
  - Resource `bidtech://guide/design-brief`: cara agen mengumpulkan brief desain sebelum membangun (lihat di bawah).
  - Prompt siap pakai (di klien yang mendukung, tampil sebagai perintah): `build_page_from_url`, `parallel_agents`, `prototype_login`, `tidy_imported_page`, `design_from_brief`, ditambah prompt FigCraft sendiri.
- Brief desain: untuk desain baru agen memanggil `design_brief` dulu. Brief disimpan per file di portal (sesi dan agen lain melanjutkannya) dan menjawab apa yang kurang serta langkah berikutnya. Mode `guided` (bawaan) menanyakan maks 5 pertanyaan per ronde, maks 2 ronde, dengan 3-4 opsi dan ruang jawaban sendiri; `autopilot` (orangnya melewati atau menolak) memutuskan sendiri dan menandainya `assumed`; `systematic` (spek rinci) hanya menanyakan yang kurang. Sebelum layar, agen membuat design system (variabel warna, text style, skala jarak 4/8, komponen, frame "Design System" di samping layar). Pertanyaan diajukan dengan form bawaan agen bila ada; kalau tidak, `ask_user` memakai form klien (elicitation), form portal di chat (host yang menampilkan MCP Apps), atau teks bernomor untuk ditempel. Build pertama di file dengan brief kosong diberi pengingat sekali per sesi.
  - Deskripsi `batch`, `set_properties` dan `run_command` memuat contoh lengkap, dan instruksi MCP memuat ringkasan resep sub-agent dan prototyping.
- Mencari file: `list_files` tanpa `folder` hanya menampilkan tingkat teratas. `list_files {search: "nama atau id"}` mencari di semua folder yang bisa dibuka orang itu (maks 500 folder, 200 hasil) dan memberi jalur foldernya. File miliknya yang ada di Trash, bila dicari dengan id, disebut "di Trash", sedangkan orang tanpa akses tidak mendapat keterangan apa pun. Siapa yang memindahkan atau menghapus file terlihat di `/admin/audit`.
- Banyak agen sekaligus: satu orang boleh membuka sampai 16 sesi agen (`PORTAL_MCP_PER_USER`), dan server sampai 64 (`PORTAL_MCP_SESSIONS`). Bila batas per orang tercapai, sesi orang itu yang paling lama diam diakhiri untuk memberi tempat. Setiap sesi yang membuka file memegang salinannya di memori, jadi perhatikan `PORTAL_MEM_LIMIT` bila menaikkannya. `open_file {as: "Builder-2"}` memberi sesi itu nama sendiri, terlihat di kursor dan daftar peserta sebagai `Builder-2 · <aplikasi> (<orang>)`.
- Sambungan ke file: bila sambungan agen ke file berakhir (misalnya saat agen lama berpikir), panggilan berikutnya bergabung ulang otomatis dan jawabannya memuat `rejoined`. Agen hanya perlu `open_file` lagi bila bergabung ulang gagal (akses dicabut).
- Mengulang dengan aman: alat yang mengubah desain menerima `opId`. Kalau balasan hilang (koneksi putus, 502), agen memanggil lagi dengan `opId` yang sama dan mendapat jawaban pertama tanpa perintahnya dijalankan dua kali. Permintaan yang ditinggal klien sebelum gilirannya tidak dijalankan.
- `document` boleh dikosongkan, atau diisi id file portal atau `figcraft://file/<id>`. Satu sesi bekerja pada satu file. Panggilan yang menyebut file lain lewat `document` membuka file itu dulu (dengan akses orangnya). Sesi baru yang belum membuka file bekerja pada file yang terakhir dibuka oleh koneksi agen yang sama; jawabannya memuat `opened`. Ini untuk klien yang membuat sesi MCP baru di setiap panggilan (ChatGPT). Log portal mencatat setiap sesi baru beserta nama kliennya dan file di setiap panggilan.
- Render: screenshot untuk agen paling besar 1400 px di sisi terpanjang. Paling banyak 2 render berjalan sekaligus untuk semua orang; render lain menunggu maksimal 1 menit.
- Jawaban alat dikirim sebagai server-sent event dengan keep-alive setiap 10 detik bila klien menerimanya (claude.ai dan Claude Code menerimanya), supaya render atau batch yang lama tidak diputus proxy sebagai koneksi diam. **Jangan pasang middleware `compress` atau `buffering` Traefik di route situs ini**: keduanya menahan event sampai selesai.
- Codex: "MCP tool call requires approval, but approval policy is never" adalah pengaturan persetujuan di Codex, bukan penolakan server. Alat yang hanya membaca ditandai `readOnlyHint`.
- Kursor agen: setelah agen mengubah desain, kursornya bergerak ke layer yang dibuat atau diubahnya (maks 12, satu per 0,2 detik), dengan label singkat seperti "Membangun Hero card". Kursor hilang setelah 10 detik diam. Orang di file bisa mengikuti agen dari baris avatar seperti mengikuti orang lain.
- `place_svg`: SVG (logo, ikon) menjadi layer vektor yang bisa diedit, maks 2 MB, satu langkah undo. `width` mengubah ukurannya secara proporsional (dari `viewBox`). Banyak sekaligus dengan `items` (maks 200), tetap satu panggilan dan satu langkah undo.
- Ikon: `place_icon` (dan `items`) menaruh ikon Phosphor Icons atau Bootstrap Icons (MIT) tanpa agen menulis SVG; nama dicari dengan `icons.search`. Agen juga bisa memakai `icons.insert` di dalam `batch`. Pustakanya diunduh sekali dari registry npm (arsip dipatok dengan checksum oleh engine) ke volume data saat portal start; `PORTAL_ICONS=0` mematikannya. Tanpa internet atau saat dimatikan, alat ikon menjawab bahwa pustaka belum tersedia dan menyarankan `place_svg`.
- Kecepatan: panggilan dalam satu sesi diproses berurutan. Yang berjalan paralel di server adalah I/O: unduhan gambar dalam satu `import_dom` atau `place_image_url {items}` (maks 6 sekaligus), render (`render_start`), dan pengiriman perubahan ke hub. Instruksi agen meminta pekerjaan digabung dalam `batch` atau `items`.
- Gambar untuk desain:
  - `list_assets` dan `place_asset` memakai aset di halaman Assets (folder file yang terbuka, atau aset milik sendiri).
  - `create_upload` membuat link `https://<domain>/u/<token>` untuk satu gambar: berlaku 10 menit dan sekali pakai, maksimal 20 link aktif per orang. Agen mengunggah dengan `curl -T gambar.png <link>`, atau orangnya membuka link itu di browser. Hasilnya aset biasa, dengan izin orang yang menghubungkan agen.
  - `place_image_url` mengambil gambar dari alamat `https://` publik: maksimal 20 MB, 15 detik, 3 redirect. Alamat loopback, jaringan privat, link-local dan CGNAT ditolak di setiap redirect. Server portal perlu akses internet keluar untuk tool ini.
  - Sandbox claude.ai yang membatasi jaringan perlu domain portal diizinkan supaya `curl` ke link unggah berjalan.
- `export_link` merender layer (PNG, JPG, WebP, SVG, PDF) dan memberi link `https://<domain>/x/<token>` yang berlaku 24 jam. Link hanya bisa dipakai orang yang menghubungkan agen, setelah login, selama ia masih bisa membuka file asalnya.
- Font: image portal memuat font antarmuka FigCraft (craft-fonts) dan font brand dari `fonts.lock` (saat ini Plus Jakarta Sans), ditambah library font organisasi (`/admin/fonts`, atau `install_font` dari agen yang dihubungkan administrator). Font lain bisa dimuat agen per sesi dengan `text.loadFont`.
- Snapshot: `snapshot_save` menyimpan desain file yang terbuka (portal menyimpannya sendiri, maks 50 per file, ikut terhapus saat file dihapus permanen); `snapshot_list`; `snapshot_restore` mengembalikan desain sebagai satu langkah undo untuk semua orang di file, setelah menyimpan desain saat itu sebagai snapshot. Hanya untuk editor dan pemilik. Snapshot belum terlihat di panel riwayat versi editor.
- Memeriksa: `find_nodes` mencari layer menurut nama, tipe, teks atau komponen; `compare_reference` membandingkan frame dengan gambar acuan (aset, alamat https atau base64) dan menyebut layer yang posisinya, warnanya atau isinya berbeda.
- Render besar: `render_start` merender salinan desain di thread sendiri dan langsung menjawab dengan `job`; `render_result` mengambil gambarnya (atau link untuk export SVG, PDF atau `link: true`). Maks 4 berjalan per sesi, hasil disimpan 10 menit. `measure_text` mengukur teks dengan font server tanpa mengubah file.
- Halaman web ke desain: `dom_snapshot_script` memberi skrip yang dijalankan agen di browser miliknya (Playwright, DevTools); `import_dom` mengubah hasilnya menjadi frame, teks dan gambar dalam satu langkah undo (maks 5000 elemen dan 50 gambar). Server tidak memuat halaman sendiri.
  - Yang ikut: warna (termasuk `oklch()`, `lab()` dan `color-mix()` dari Tailwind v4, diubah skrip ke sRGB), gradien linear dan radial sebagai fill, teks bergradien (`background-clip: text`), border per sisi, urutan tumpuk menurut `z-index`/`position`, dan nama layer yang terbaca ("Header", "Button “Daftar”") alih-alih kelas Tailwind.
  - Struktur ikut: elemen `display: flex` menjadi auto layout (arah, gap, padding, perataan; item selebar kolomnya menjadi `fill`), elemen `display: grid` menjadi grid (kolom `1fr` bila sama lebar, gap, padding, sel dan span tiap item). Portal memeriksa posisi anak-anaknya di browser dulu: bila auto layout tidak menaruhnya persis di tempat yang sama (misalnya margin yang tidak rata, flex yang membungkus), frame itu memakai posisi tetap. Jawaban `autoLayouts` menyebut jumlahnya.
  - Skrip versi 3:
    - nama font dibaca seperti yang dimaksud CSS (`plusJakartaSans` dan `__Plus_Jakarta_Sans_a1b2c3` menjadi "Plus Jakarta Sans"), dan kotak teks yang membungkus diberi ruang 3% supaya tidak pindah baris lebih awal;
    - ikon SVG masuk seukuran kotaknya dan berwarna seperti di halaman (`currentColor` dan warna dari kelas CSS ikut terbawa), dan sprite `<use>` di-inline;
    - gambar lazy-load diambil dari `data-src`/`srcset`, sedangkan placeholder 1×1 ditolak dengan saran menggulir halaman dulu;
    - elemen yang diputar masuk dengan ukurannya sendiri dan rotasinya;
    - border putus-putus dan bertitik masuk sebagai garis putus-putus;
    - gradien berulang dan gradien yang di-tile (`background-size`, misalnya pola grid) digambar sebagai gambar;
    - stop transparan memudar dalam warna tetangganya (tidak lagi abu-abu kotor);
    - iframe, video, embed dan canvas menjadi kotak berlabel ("Embedded iframe: maps.google.com").
  - Snapshot besar: `create_upload {kind: "snapshot"}`, lalu `curl -T snapshot.json <link>` (maks 30 MB, disimpan sehari, hanya untuk orang yang menghubungkan agen), lalu `import_dom {upload: id}`.
  - `range: {y0, y1}` hanya mengimpor satu pita halaman; `skipOffscreen` (bawaan aktif) membuang elemen di luar lebar halaman, misalnya menu samping yang tertutup.
  - Elemen `position: fixed`: bawaannya bar selebar setengah jendela atau lebih tetap diimpor, sedangkan tombol mengambang kecil (WhatsApp, chat) dilewati dan disebut di jawaban (`fixedLeftOut`). `fixed: "keep"` atau `"skip"` mengubahnya.
  - Responsif: ambil snapshot sekali per lebar (misalnya 390 px dan 1440 px). Nama frame memuat lebar jendelanya.
  - Belum ada: impor langsung dari URL dan `compare_reference` terhadap halaman asli, karena keduanya butuh browser di server. Agen memotret halaman di browsernya sendiri lalu memakai `compare_reference` dengan gambar itu.
- Gambar yang ditaruh dengan `target` (`place_asset`, `place_image_url`) mengganti gambar lama layer itu; `append: true` menumpuknya. Screenshot untuk agen menggambar bagian transparan di atas papan catur abu-abu muda, supaya model tidak mengira PNG/WebP transparan berlatar hitam.
- Emoji: image portal memuat Noto Color Emoji (versi CBDT, yang bisa digambar engine), jadi screenshot dan export agen menampilkan emoji. Editor di browser memakai font yang dimuatnya sendiri; tambahkan font emoji ke library (`/admin/fonts`) bila emoji juga perlu tampil di sana.
- Merapikan: `tidy_structure` menjadikan frame bersaudara yang berulang (misalnya kartu) satu komponen plus instance yang tetap memakai teks dan gambarnya sendiri, lalu menambahkan auto layout dari dalam ke luar, dalam satu langkah undo: grid bila layer-layernya tersusun dalam baris dan kolom, baris atau kolom bila tidak. `spacingScale: 8` membulatkan semua gap dan padding ke kelipatan 8 sebagai langkah undo kedua. Coba dulu dengan `dryRun`.
- Instruksi untuk agen meminta desain dibangun terstruktur seperti halaman web: dari luar ke dalam, setiap wadah auto layout atau grid, ukuran `fill`/`hug` alih-alih x/y, jarak dari satu skala (4/8), dan yang berulang menjadi komponen.
- Memori container dibatasi `PORTAL_MEM_LIMIT` (bawaan `6g`). Kalau terlampaui, Docker me-restart container dan editor semua orang tersambung ulang beberapa detik kemudian.

## Workflow upstream dan sinkron dengan FigCraft asli

Fork ini hanya menjalankan workflow miliknya sendiri, `deploy-bidtech.yml`. Workflow upstream dihapus: sebagian butuh secret milik storytold (penandatanganan rilis Apple dan Azure, notifikasi layanan) sehingga pasti gagal, dan sisanya membangun FigCraft untuk Windows, macOS, FreeBSD dan Nix di setiap push, yang di repo privat memakan menit GitHub Actions berbayar (macOS dihitung 10 kali lipat). Kode upstream sudah dites di repo storytold.

Untuk menarik commit terbaru dari storytold/figcraft:

```sh
packaging/bidtech/dev/sync-upstream.sh
```

Skrip ini menambah remote `upstream` bila belum ada, lalu menggabungkan `upstream/main` dengan commit merge (tidak ada rebase, tidak ada push). Workflow yang diubah atau ditambah upstream otomatis dibuang lagi. Konflik lain menghentikan skrip: selesaikan, lalu `git commit`. Setelah itu jalankan pengecekan biasa dan stack lokal sebelum push, karena push ke `main` langsung men-deploy.

Sinkron dijalankan **manual, hanya bila operator memintanya** (keputusan operator 2026-12-22).

**Upstream yang sudah diserap:** storytold/figcraft sampai `8a5c462f8` (versi 0.21, termasuk bump craft-libs, egui dan winit), digabung 2026-12-22 (S1), 2026-12-23 (S2, sampai `f684d94e3`) dan 2026-12-23 (S4, 105 commit berikutnya). Rinciannya di `docs/bidtech/rencana-berikutnya.md`. Saat sinkron berikutnya, perbarui baris ini.

## Pengecualian aturan khusus fork Bidtech

Fork ini mengikuti `AGENTS.md` (salinan aturan Craft dari storytold; jangan diedit). Operator Bidtech memutuskan pengecualian berikut, yang hanya berlaku di fork ini:

- **Aturan #11 (aplikasi hanya Rust):** JavaScript boleh dipakai untuk decode video di `apps/figcraft-web`, yaitu Web Worker dengan WebCodecs (`VideoDecoder`). JS lain tetap mengikuti aturan #11.
- **Aturan #9 (codec di storytold/craft-libs):** backend decoder video dan lapisan pemutarnya boleh ada di repo ini sebagai lapisan di atas craft-libs (misalnya `crates/format/src/video.rs` dan `apps/figcraft-web`). Fork ini tidak mem-fork craft-libs; rev craft-libs tetap sama dengan upstream.
- **Ukuran wasm:** fitur `web-video` (decoder video di versi browser) aktif di `figcraft-web`. Portal menyajikan wasm sendiri, sehingga batas 25 MiB Cloudflare milik upstream tidak berlaku; penjaganya `WASM_MAX_BYTES` (40 MiB) di `deploy-bidtech.yml`.
- **Aturan #11 dan "halaman portal tanpa skrip":** halaman Bagikan file punya satu skrip kecil inline untuk tombol **Salin link** (link share file dan link prototipe). Tanpa skrip itu kolom link tetap bisa dipilih dan disalin manual.
- **Aturan #11 (form pertanyaan agen):** form `ui://bidtech/ask-form` yang ditampilkan host MCP Apps (misalnya Claude) berisi satu skrip inline yang dibangun portal (`apps/bidtech-portal/src/mcp/ask.rs`). Skrip itu hanya bicara dengan host lewat `postMessage` (JSON-RPC MCP Apps), membangun form dengan `textContent`, dan tidak memuat apa pun dari luar. Tanpa form, `ask_user` memakai form bawaan klien (elicitation) atau teks bernomor di chat.
- **Aturan #11 (prototipe HTML):** ekspor prototipe HTML (`file.exportPrototypeHtml`, juga halaman link prototipe portal) membawa skrip halaman yang ditulis tangan sebagai file di `crates/engine/src/cmd/file/export_html/runtime/*.js` (navigasi, variabel, layer fixed/sticky, teks, overlay, video, change to, smart animate), disisipkan dengan `include_str!`. Skrip hanya berjalan di halaman yang diekspor, tidak memuat apa pun dari luar, dan setiap modul hanya disertakan bila halaman memakainya.
- **Smart animate di prototipe HTML:** player menggambar ulang setiap frame transisi dari dokumen yang diinterpolasi. Halaman HTML memecahnya menjadi gambar: layer berpasangan yang berubah menjadi sprite yang digerakkan dari kotak ke kotak sambil di-crossfade, dan sisa layar memudar. Putaran, warna dan sudut didekati dengan crossfade gambar kotak pembatasnya, dan layer di dalam sprite ikut bergerak bersamanya.
- **Pembuat design system pindah ke engine:** generator design system dari agen di aplikasi (`crates/agent`) dipindah ke `figcraft-engine` (`crates/engine/src/design/system.rs`, perintah `design.system` dan `design.components`), supaya aplikasi, CLI dan MCP memakai satu jalur.
- **Namespace `design.` terbuka untuk agen portal:** allowlist MCP portal (`apps/bidtech-portal/src/mcp.rs`) mengizinkan semua perintah `design.` (design system, komponen dasar, audit, `design.lint`, perbaikan, aturan), sehingga agen portal bisa membuat dan memeriksa design system di file portal.
- **Namespace `mockup.` dan mockup perangkat sebagai layer:** `mockup.place` (`crates/engine/src/cmd/mockup.rs`) menggambar badan perangkat presenter dan bar sistemnya sebagai layer di file, sehingga logo pada bar (tombol start Windows di Desktop, logo Apple di MacBook; lihat pengecualian bar sistem di bawah) ikut masuk ke desain. Allowlist MCP portal mengizinkan `mockup.`.
- **Link ekspor publik (keputusan operator 2026-12-22):** `export_link {public: true}` di portal membuat link `/p/<token>` yang bisa dibuka siapa pun yang memegangnya tanpa login selama 24 jam (agar Google Docs dan layanan lain bisa mengambil gambarnya), dengan batas 25 MB per file dan 100 link per sesi agen.
- **Aturan #22–#24 (merek dan clean room) untuk bar sistem perangkat:** toggle bar sistem prototipe (`proto.settings {systemBars}`, menu Options presenter "Show safe area"/"Show browser preview", tombol di halaman link) menggambar bar sendiri di `crates/doc/src/device_bars.rs`. Atas keputusan operator (2026-12-14), taskbar mockup Desktop menampilkan logo empat panel biru Windows di tombol start agar mirip aslinya. Atas keputusan operator (2026-12-16), menu bar mockup MacBook menampilkan logo Apple dari `apps/bidtech-portal/assets/apps/black-apple.svg`. Bar lain (status bar ponsel/tablet, jendela browser laptop) tetap gambar generik tanpa logo pembuat.
- **Ditunda:** audio video (AAC/Opus). Video diputar tanpa suara.

## Batasan saat ini

- Akses diatur di portal: tautan **Bagikan** di daftar file membuka halaman akses file atau folder (orang, tim, link share, ganti nama, pindah, buang). Tim dan log audit ada di menu administrator. Pembuat file atau folder menjadi pemiliknya; administrator bisa membuka semuanya.
- Editor hanya memegang file portalnya. Tombol Home (atau menutup file) kembali ke home portal. File baru, board baru, file yang dibuka dari komputer, atau tab + di editor langsung disimpan sebagai file portal (di folder yang sama bila boleh, kalau tidak di tingkat teratas Anda) lalu dibuka dari sana. Save (Ctrl+S) dan Save As tidak men-download: perubahan sudah tersimpan di server, dan keduanya hanya menunggu konfirmasi server. Export (PNG, PDF, SVG, dan lainnya) tetap men-download; unduhan `.figcraft` dari portal belum ada (Fase 4).
- File baru dari home bernama "Tanpa judul"; ganti nama lewat **Bagikan** (pemilik).
- Setiap file punya satu link share. Pemilik memilih aksesnya (Pelihat, Pemberi komentar, Editor) atau menonaktifkannya; link yang sama selalu tampil lagi untuk disalin. Orang tanpa akun yang membukanya masuk sebagai tamu bernama makanan Indonesia (misalnya "Rendang (Tamu)") dengan gambar profil makanan itu. Link share lama (dibuat sebelum perubahan ini) tetap berlaku sampai dicabut.
- Setiap page punya link prototipe `/<8 hex>/<nama-file>/<nama-page>` yang bisa dibuka siapa pun tanpa login, layar penuh tanpa bar. Mode: penuhi lebar (web, default), muat seluruh frame, atau di dalam perangkat. Link ini terlihat oleh editor dan pemilik di dialog Share editor (untuk page yang sedang dibuka). Salinan file untuk link prototipe hanya berisi page itu (plus komponen yang dibutuhkan), tanpa komentar; kolom setinggi frame di tepi kiri/kanan (sidebar) dibuat tetap di tempat saat frame di-scroll, kecuali desain sudah mengatur scroll layer-nya sendiri. Salinan dibuat ulang paling cepat tiap 15 detik.
- Akses yang naik (misalnya dari Pelihat ke Editor) memutus editor yang sedang terbuka; muat ulang halaman untuk mendapat akses baru.
- Isi tempat sampah tidak terhapus otomatis.
- MCP hanya mendukung registrasi client dinamis (cara yang dipakai claude.ai dan Claude Code), bukan Client ID Metadata Document. Agen belum bisa mengunggah gambar atau memakai library aset (Fase 4).
- Kalau Traefik berada di belakang proxy lain (misalnya Cloudflare), `IP_ALLOWLIST` dan batas percobaan login melihat IP proxy itu. Pengaturannya perlu disesuaikan.
