# Panduan design brief untuk manusia

Panduan ini untuk orang yang mendesain bersama agen AI di portal FigCraft Bidtech. Agen punya panduannya sendiri (`bidtech://guide/design-brief` dan `bidtech://guide/design-system`). Isinya sama, tapi panduan ini menjelaskan apa yang Anda lihat di editor dan apa yang bisa Anda ubah.

## Apa itu design brief

Design brief adalah catatan tentang desain di sebuah file: untuk apa aplikasinya, siapa penggunanya, halaman apa saja, warna, font, gaya, dan aturan yang harus diikuti. Portal menyimpannya bersama file. Jadi sesi agen berikutnya, agen lain, dan orang lain di file itu membaca brief yang sama dan tidak perlu bertanya ulang.

Setiap isian mencatat asalnya:

| Tanda (brief berbahasa Indonesia) | Tanda (brief berbahasa Inggris) | Artinya |
|---|---|---|
| _(dikatakan)_ | _(said)_ | Anda yang mengatakannya. |
| _(dipilih)_ | _(chosen)_ | Anda memilih salah satu opsi yang ditawarkan agen. |
| _(diasumsikan)_ | _(assumed)_ | Agen yang memutuskan, karena Anda menyerahkannya atau belum menjawab. Periksa bagian ini. |

Agen bekerja melalui tahap berikut:

1. **Tanya.** Agen mengumpulkan yang dibutuhkan desain.
2. **Design system.** Agen membuat page "00 · Design System".
3. **Bangun.** Agen membuat layar-layarnya.
4. **Check.** Pemeriksaan otomatis: kontras, teks terpotong, spasi, tautan prototype.
5. **Review.** Agen menelusuri setiap halaman dari sudut pandang pengguna.
6. **Selesai.**

Agen tidak menganggap pekerjaannya selesai sebelum check dan review tidak menyisakan temuan berat.

## Tiga cara bekerja

Agen memilih cara bekerja dari cara Anda meminta. Anda juga bisa memintanya langsung.

- **Guided** (bawaan). Untuk permintaan singkat, misalnya "desainkan dashboard aplikasi kos".
  - Agen bertanya dulu: paling banyak 5 pertanyaan sekali jalan, masing-masing dengan 3–4 opsi konkret dan ruang untuk jawaban Anda sendiri.
  - Biasanya ada dua putaran. Kalau ingin ditanya lagi, centang "Tanyakan pertanyaan lain setelah ini" di form atau katakan "tanya lagi".
- **Autopilot**. Katakan "terserah kamu", "langsung saja", atau centang "Lewati, putuskan untuk saya" di form.
  - Agen memutuskan semuanya sendiri dan menandainya _(assumed)_.
  - Menutup form saja tidak dianggap melewati: agen akan menanyakannya di chat.
- **Systematic**. Berikan spesifikasi rinci: halaman, isi, warna, font.
  - Agen hanya menanyakan yang benar-benar kurang.
  - Agen tidak menambah halaman atau fitur.
  - Yang Anda biarkan terbuka diisi pilihan netral yang minimal, ditandai _(assumed)_.

Anda bisa berganti cara di tengah jalan. Misalnya "sudah, sisanya kamu tentukan" berarti autopilot untuk sisanya.

## Layer "Design brief" di editor

Setelah page **00 · Design System** ada, portal menulis brief sebagai layer dokumen bernama **Design brief** di page itu, di kiri, di samping teks "Design guidelines". Layer ini ditulis ulang setiap kali brief berubah.

Bagian-bagiannya:

- **Core**: purpose, audience, platform, features, pages.
- **Identity**: appName, logo, palette, fonts, style, references.
- **Detail**:
  - baris yang bisa diedit: layouts, rules, usability, language;
  - subbagian yang hanya untuk dibaca: pageContents, components, flows.
- **Diputuskan agen**: semua isian yang diputuskan agen.
- **Keputusan**: keputusan kecil yang diambil agen saat membangun.
- **Check dan review**: setiap temuan, dalam bentuk `[tingkat · tahap · status] Halaman: temuan`.

Layer ditulis dalam bahasa brief: isian `language`. Isian ini otomatis terisi dari bahasa pertanyaan agen, atau Anda bisa memintanya ("tulis brief dalam bahasa Inggris"). Dalam bahasa Indonesia, judul bagiannya Inti, Identitas, Detail, Diputuskan agen, Keputusan, serta Check dan review. Nama isian tetap bahasa Inggris karena dibaca oleh portal, dengan label Indonesia di sampingnya, misalnya `- **palette** (Warna): …`. Dalam bahasa Inggris, judulnya Core, Identity, Detail, Assumed by the agent, Decisions, serta Check and review, tanpa label.

### Mengoreksi brief

Ubah teks **sesudah titik dua** pada sebuah baris. Nama isian dan tanda bintangnya biarkan apa adanya. Labelnya dalam kurung boleh diubah atau dihapus, karena portal mengabaikannya. Daftar dipisah dengan titik koma (`;`). Saat agen membaca brief berikutnya, perubahan Anda diambil sebagai jawaban Anda: tandanya menjadi _(dikatakan)_, dan agen diberi tahu isian mana yang Anda ubah.

Contoh. Sebelum:

```
- **palette** (Warna): Teal tenang: #0F766E, aksen #F59E0B _(diasumsikan)_
- **pages** (Halaman): Beranda; Tagihan
- **usability** (Kenyamanan): 
```

Sesudah Anda edit:

```
- **palette** (Warna): Biru laut #1D4ED8, aksen oranye #F97316
- **pages** (Halaman): Beranda; Tagihan; Penyewa
- **usability** (Kenyamanan): Huruf besar, kontras tinggi, untuk pemilik kos usia 50-an
```

Pada giliran berikutnya, agen mendapat tiga perubahan itu. Agen lalu memperbarui design system (warna baru) dan membangun halaman Penyewa.

Hal yang perlu diingat:

- Tanda asal, seperti _(diasumsikan)_ atau _(assumed)_, boleh dihapus atau dibiarkan; portal mengabaikannya.
- Baris yang Anda kosongkan tidak menghapus isinya. Untuk menghapus, minta agen di chat.
- Kalau ada dua agen menyimpan brief bersamaan, perubahan dari versi lama ditolak. Agen yang ditolak membaca ulang lalu menyimpan lagi, jadi tidak ada yang tertimpa diam-diam.

### Yang tidak bisa diedit di layer

Isian berikut ditampilkan, tapi perubahan di layer tidak diambil:

- `pageContents` (isi setiap halaman), `components` (komponen per halaman) dan `flows` (alur langkah demi langkah): bentuknya per halaman atau per alur;
- `built` (frame setiap halaman), `review` (temuan check dan review), `stages` dan `decisions`: catatan kerja agen;
- `system` (spesifikasi design system) dan `designSystem`.

Untuk mengubahnya, katakan di chat, misalnya "alur bayar tagihan: Beranda → Tagihan → Bayar → Berhasil". Agen yang menyimpannya.

## Page "00 · Design System"

Agen membuat page ini sebelum layar apa pun. Isinya:

- **Variabel warna**:
  - `Primitives`: gradasi 50–900 untuk warna utama, aksen dan netral;
  - `Theme`: peran warna seperti Background, Surface, Text, Text muted, Border, Primary, On primary, Danger…, dengan mode terang dan gelap bila diminta. Layar memakai peran ini, bukan kode warna mentah.
- **Variabel ukuran** `Sizes`:
  - spasi `Space/4` … `Space/64`, atau kelipatan 8;
  - sudut `Radius/S`, `M`, `L`, `Full`;
  - garis `Border/…` dan ikon `Icon/…`.
- **Text style**: Display, Heading 1–3, Body large, Body, Body small, Caption, Label, Code. Tidak ada yang di bawah 12 px.
- **Shadow style**: `Shadow/S`, `M`, `L`.
- **Teks "Design guidelines"**: aturan desain dalam kalimat.
- **Frame "Components"**: Button (Primary, Secondary, Ghost × Default, Hover, Disabled), Input (Default, Focus, Error) dan Card. Semua terikat ke variabel.
- **Layer "Design brief"**.

### Mengubah warna, font, atau bentuk

Minta agen. Contohnya:

- "ganti warna utama jadi biru laut #1D4ED8";
- "font judul pakai Poppins";
- "sudutnya lebih bulat";
- "spasi lebih lega".

Agen menjalankan ulang `design.system` dengan spesifikasi yang sudah diubah. Variabel dan style yang sama diperbarui, tidak ada salinan baru, dan layar yang sudah terikat ikut berubah sendiri. Agen juga menyimpan spesifikasi barunya di brief.

File lama yang punya frame bernama "Design System" dipindahkan agen ke page ini, dan warnanya dijadikan variabel.

## Check dan review

**Check** adalah pemeriksaan otomatis atas layar yang dibangun. Temuan yang sering muncul:

| Temuan | Artinya |
|---|---|
| `color.contrast` | Teks kurang kontras dengan latarnya (minimal 4,5:1). |
| `layout.text-overflow`, `layout.clipped` | Teks atau isi terpotong. |
| `layout.overlap` | Layer bertumpuk tanpa sengaja. |
| `instance.default-content` | Komponen masih berisi teks contoh, misalnya "Button" atau "Card title". |
| `token.hardcoded-color` | Warna diisi langsung, bukan dari variabel. |
| `token.off-system-spacing`, `token.off-system-size` | Spasi, sudut atau ukuran huruf di luar design system. |

Pemeriksaan prototype juga mencari masalah berikut:

| Temuan | Artinya |
|---|---|
| `dead-link` | Tautan ke layer yang sudah hilang. |
| `no-flow` | Tidak ada alur awal. |
| `unreachable` | Layar yang tidak bisa dicapai. |
| `dead-end` | Layar tanpa jalan lanjut atau kembali. |
| `overlay-no-close` | Overlay tanpa tombol tutup. |
| `static-states` | Komponen punya keadaan Hover/Pressed yang tidak pernah berpindah. |

**Review** adalah penelusuran oleh agen, seperti senior designer, untuk setiap halaman dan alur. Kasus yang dicek:

- kosong (belum ada data);
- error;
- memuat (loading);
- teks panjang;
- pemakaian pertama;
- tanpa izin;
- jaringan lambat.

Semua dicocokkan dengan tujuan, pengguna, aturan dan kenyamanan di brief.

Setiap temuan tercatat dengan:

- **tingkat**: high, medium, low;
- **tahap**: check atau ux;
- **status**:
  - open: masih terbuka;
  - fixed: sudah diperbaiki;
  - accepted: diterima dengan alasan.

**Selesai** berarti check dan review sudah dijalankan dan tidak ada temuan high yang masih open. Agen lalu merangkum di chat:

- apa yang dibuat;
- apa yang Anda katakan dan pilih;
- apa yang ia putuskan sendiri;
- apa yang ditemukan dan diperbaiki.

Bagian "assumed" adalah yang paling perlu Anda periksa.
