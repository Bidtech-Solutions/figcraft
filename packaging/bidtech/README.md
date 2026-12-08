# Deploy FigCraft Bidtech

Berkas di folder ini memasang FigCraft di server kantor dengan Docker, di belakang Traefik, dan memperbaruinya otomatis setiap ada push ke `main`. Rencana lengkapnya ada di [docs/bidtech/rencana-hosting.md](../../docs/bidtech/rencana-hosting.md).

Isi saat ini adalah **Fase 0**: editor di browser dan server kolaborasi, **tanpa login**. Akses dibatasi dengan `IP_ALLOWLIST`, karena siapa pun yang bisa membuka situs bisa mengedit semua file.

| Alamat | Layanan |
|---|---|
| `https://<domain>/app/` | Editor (`figcraft-web`, nginx) |
| `wss://<domain>/ws/` | Penyimpanan dan kolaborasi (`figcraft-server`) |
| `https://<domain>/` | Diarahkan ke `/app/` |

## Cara kerja deploy

Setiap push ke `main` menjalankan [deploy-bidtech.yml](../../.github/workflows/deploy-bidtech.yml):

1. **Cek:** `cargo fmt`, clippy dan test `figcraft-server`, shellcheck skrip di folder ini.
2. **Build:** image `figcraft-server` dan `figcraft-web` (dengan font dari `storytold/craft-fonts`) di runner GitHub.
3. **Push:** ke `ghcr.io/<owner>/figcraft-server` dan `figcraft-web`, dengan tag SHA commit dan `main`.
4. **Deploy:** lewat SSH, workflow menyalin `compose.yml` dan skrip ke `DEPLOY_PATH`, menulis `.env` dari Secrets dan Variables, lalu menjalankan `deploy.sh`.
5. **`deploy.sh`:**
   1. Menarik image baru.
   2. Menghentikan server dan mem-backup data versi yang sedang berjalan.
   3. Menjalankan versi baru dan menunggu sampai sehat.
   4. Kalau gagal, menjalankan lagi versi sebelumnya dan menandai workflow gagal.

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

## GitHub Variables

Diisi di Settings › Secrets and variables › Actions › **Variables**.

| Variable | Wajib | Contoh / bawaan |
|---|---|---|
| `FIGCRAFT_DOMAIN` | ya | `figcraft.bidtech.co.id` |
| `TRAEFIK_NETWORK` | ya | `traefik` |
| `TRAEFIK_CERTRESOLVER` | ya | `letsencrypt` |
| `IP_ALLOWLIST` | ya | IP publik kantor, misalnya `203.0.113.10/32`; beberapa dipisah koma |
| `TRAEFIK_ENTRYPOINT` | tidak | `websecure` |
| `TRUSTED_PROXY` | tidak | `172.16.0.0/12`; lebih baik subnet network Traefik |
| `DEPLOY_PORT` | tidak | `22` |
| `DEPLOY_PATH` | tidak | `/opt/figcraft` |
| `MAX_FILE_MB` | tidak | `64` |
| `BACKUP_DIR` | tidak | `/opt/figcraft/backups` |
| `BACKUP_KEEP` | tidak | `14` |
| `GHCR_PULL_USER` | jika image privat | Akun GitHub pemilik `GHCR_PULL_TOKEN` |

`FIGCRAFT_DOMAIN` ikut tertanam di build editor. Mengubahnya butuh build baru, cukup dengan push berikutnya.

## GitHub Secrets

Diisi di Settings › Secrets and variables › Actions › **Secrets**, atau sebagai secret Environment `production`.

| Secret | Wajib | Isi |
|---|---|---|
| `DEPLOY_HOST` | ya | IP atau hostname server |
| `DEPLOY_USER` | ya | `deploy` |
| `DEPLOY_SSH_KEY` | ya | Kunci privat dari langkah 2, termasuk baris `BEGIN` dan `END` |
| `DEPLOY_KNOWN_HOSTS` | ya | Keluaran `ssh-keyscan` dari langkah 3 |
| `GHCR_PULL_TOKEN` | jika image privat | Personal access token (classic) dengan izin `read:packages` |

Image yang dibangun dari repo privat bersifat privat di GHCR. Server butuh `GHCR_PULL_TOKEN` dan `GHCR_PULL_USER` untuk menariknya. Push image memakai `GITHUB_TOKEN` bawaan, jadi tidak perlu secret tambahan.

Secret untuk fase berikutnya (`PORTAL_SECRET_KEY`, `PORTAL_BOOTSTRAP_ADMIN_PASSWORD`, kredensial backup di luar server) belum dipakai. Daftarnya ada di [.env.example](.env.example).

## Backup

- Setiap deploy membuat arsip `figcraft-deploy-*.tar.gz` di `BACKUP_DIR` sebelum versi baru dijalankan.
- Backup malam dipasang sekali dengan cron milik user `deploy` (`crontab -e`):
  ```cron
  30 2 * * * /opt/figcraft/backup.sh nightly >>/opt/figcraft/backups/backup.log 2>&1
  ```
  Server berhenti beberapa detik saat arsip dibuat.
- Yang tersimpan adalah `BACKUP_KEEP` arsip terbaru untuk tiap jenis.
- **Arsip ini masih di server yang sama.** Salin juga ke mesin lain. Arsip berisi semua file desain, jadi simpan serahasia server itu sendiri.
- **Pulihkan:**
  ```sh
  cd /opt/figcraft
  FIGCRAFT_TAG=$(cat .deployed-tag) docker compose stop figcraft-server
  docker run --rm -v figcraft-data:/data -v /opt/figcraft/backups:/b:ro alpine:3 \
    sh -c 'rm -rf /data/* && tar xzf /b/<arsip>.tar.gz -C /data && chown -R 65532:65532 /data'
  FIGCRAFT_TAG=$(cat .deployed-tag) docker compose up -d
  ```
  Uji langkah ini sekali sebelum pekerjaan asli masuk.

## Workflow upstream

Fork ini membawa workflow upstream (`ci.yml`, `release.yml`, `nightly*.yml`, `sonarcloud.yml`, dan lainnya). Sebagian butuh secret milik storytold dan akan gagal. Nonaktifkan yang tidak dipakai di tab Actions (pilih workflow › `...` › Disable workflow), tanpa menghapus filenya, supaya merge dari upstream tetap mudah.

## Batasan Fase 0

- Tanpa login dan izin per user. Semua yang lolos `IP_ALLOWLIST` bisa membuka, mengedit, dan menambah file.
- Rename dan hapus file dari browser terbatas. Admin memakai CLI di server:
  ```sh
  docker compose exec figcraft-server figcraft-server --config /etc/figcraft-server/server.toml files
  ```
- File dari Fase 0 tetap ada saat portal datang di Fase 1, tapi perlu dimasukkan ke folder portal (langkah migrasi direncanakan di Fase 1).
- Kalau Traefik berada di belakang proxy lain (misalnya Cloudflare), `IP_ALLOWLIST` melihat IP proxy itu. Pengaturannya perlu disesuaikan.
