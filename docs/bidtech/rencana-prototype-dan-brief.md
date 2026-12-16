# Rencana: link prototipe HTML dan brief desain gabungan

Disetujui operator 2026-12-13. Dokumen ini adalah daftar kerja jangka panjang. Setiap langkah yang selesai dicentang di sini dan di `progres.md` (bagian "Sedang dikerjakan"), dengan catatan apa yang dijalankan dan diukur.

Kebijakan fork (keputusan operator 2026-12-13):
- Fork ini milik Bidtech. Pekerjaan tidak dikirim sebagai PR ke storytold/figcraft.
- Aturan `AGENTS.md` yang bertentangan dengan kebutuhan Bidtech gugur. Setiap pengecualian dicatat di `packaging/bidtech/README.md` › "Pengecualian aturan khusus fork Bidtech".
- Fitur prototipe baru dari upstream dikurasi, lalu dimodifikasi bila perlu.

## Jalur A: link prototipe

### Masalah (diukur di production 2026-12-13)
Link `/e14e0abb/masterkos-dashboard-kos-melati/mastersewa`, Chrome 1400×900:
- Saat diam 127 FPS; saat scroll **2,5 FPS**, satu frame bisa sampai 715 ms.
- Unduhan: wasm editor 30,8 MB (15 MB gzip). Saat memuat muncul dialog editor "Opening as a new file".
- Pindah layar terasa berat. Ini dari membaca kode, belum diukur.

### Penyebab
- `pin_sidebars` (`apps/bidtech-portal/src/prototype.rs`) menandai sidebar sebagai `Fixed`. Akibatnya presenter memakai jalur scroll di dalam frame (`crates/ui-egui/src/present/layout.rs`).
- Di jalur itu setiap langkah scroll membuat dokumen tampilan baru, sehingga seluruh frame dirender ulang di CPU, di thread utama (`present/actions.rs`).
- Layar baru juga dirender sinkron saat pertama dibuka.
- Halaman prototipe menjalankan editor utuh.

### Keputusan operator
- Link publik disajikan dari ekspor HTML prototipe FigCraft (`file.exportPrototypeHtml`), yang disempurnakan dengan:
  - teks bisa diseleksi
  - lapisan tertahan dan menempel
  - overlay
  - video
  - *change to*
  - **smart animate (dikerjakan sekarang)**
  - mode device **dengan bingkai perangkat digambar**
- HTML dibangun di latar belakang selama orang mendesain, bertahap: hanya bagian yang berubah yang dirender ulang. Saat link dibagikan, hasilnya sudah jadi.
- Presenter wasm **juga diperbaiki**. Presenter ini tetap menjadi cadangan untuk prototipe yang memakai sesuatu yang belum bisa diputar HTML.

### Arsitektur
- **Satu generator, dua keluaran:**
  - `SingleFile`: file offline seperti sekarang, gambar sebagai data URI.
  - `Site`: aset ditulis sebagai file bernama hash isi.
- **Layar berlapis:**
  - gambar latar, yang dirender dari salinan dokumen dengan layer terpisah disembunyikan;
  - di atasnya: lapisan tertahan dan menempel, komponen interaktif (satu gambar per varian), `<video>`, baris teks transparan, dan sprite smart animate.
- **Cache per layer:** `same_picture` dipindah dari ui-egui ke `figcraft-render`. Layer yang tidak berubah memakai gambar lamanya. HTML-nya sendiri murah, jadi selalu dibuat ulang utuh.
- **Skrip runtime menjadi file `.js` sungguhan** (`export_html/runtime/*.js`). Isinya dipindah apa adanya dulu, lalu diperluas.
- **Builder di portal:**
  - Pemicu: hook `PortalBackend::changed` di hub (dokumen live, tanpa ikut masuk sebagai pengunjung).
  - Satu thread. Build dijalankan setelah 2 detik tanpa edit, paling lama tiap 10 detik selama orang mengedit.
  - Aset disimpan di blob `protos/<code>/...`. Tabel `proto_builds` lewat migrasi 11. Dua build terakhir disimpan, aset yang tidak terpakai dibersihkan.
  - HTML disajikan bila hasil build tidak memuat fitur yang masih diblokir; selain itu memakai presenter wasm.

### Langkah
- [x] **A0 — Presenter wasm diperbaiki:**
  - isi yang ter-scroll dan lapisan tertahan/menempel dirender sekali, lalu digabung dengan geseran tiap frame;
  - layar tujuan link disiapkan saat diam;
  - pemuat khusus prototipe (tanpa dialog editor);
  - `pin_sidebars` tetap dipakai.
  - Target: scroll MasterSewa ≥ 50 FPS.
- [x] **A1 — Restrukturisasi ekspor:** skrip menjadi file, sink keluaran, cache layer, `same_picture` dipindah. Tanpa perubahan perilaku; 36 tes tetap lulus. Selesai: `export_html/runtime/{nav,vars}.js`, `figcraft_engine::{Assets, Inline, ScreenCache, prototype_page}`, `figcraft_render::same_picture`; tes baru: ekspor ulang hanya menggambar layar yang berubah.
- [x] **A2 — Builder dan penyajian di portal:**
  - hook hub, thread builder, migrasi 11, blob, rute aset, cadangan wasm;
  - poster layar pertama saat wasm dimuat.
  - Selesai: `apps/bidtech-portal/src/proto_html.rs` (`Feed` diisi hub di `PortalBackend::changed`, thread `proto-html`, tenang 2 s / paling lama 10 s), migrasi 12 `proto_builds` (migrasi 11 dipakai B4), blob `protos/<code>/<hash>.png`, rute `/p/{code}/a/{name}` (immutable), sapu gambar yang tak dipakai. HTML disajikan hanya untuk tampilan yang ada di `VIEWS` (sekarang `fit`) dan bila `left_out` kosong; selain itu presenter wasm. Fill dan device menyusul di A3. Poster ditunda: layar memuat dari A0 sudah menggantikan dialog editor.
- [x] **A3 — Tampilan dan teks:**
  - mode penuhi lebar, muat layar, dan device dengan bingkai;
  - lapisan tertahan dan menempel;
  - teks bisa diseleksi (span transparan per baris dari `figcraft_text::layout_node`).
  - Selesai 2026-12-13. Bingkai perangkat: geometrinya pindah ke `figcraft_doc::device_body` (bezel, outset, bagian badan, kaca, kamera), dipakai presenter egui (`present/device.rs`) dan ekspor HTML (`Layout::Device`: SVG badan di bawah kotak layar, kaca di atasnya; layar lebih tinggi dari perangkat menggulir di dalamnya; prototipe responsif mengikuti ukuran layar). `file.exportPrototypeHtml {layout: fit|fill|device}`. Portal membangun `?view=device` untuk tiap link; perangkat bernama (`&device=…`) dibangun sejak pertama dibuka.
- [x] **A4 — Overlay:**
  - tumpukan overlay, posisi (termasuk Manual dan relatif ke pemicu), latar gelap, tutup saat klik di luar;
  - transisi terbalik saat ditutup;
  - Back menutup overlay teratas; navigate membersihkan semua overlay.
  - Selesai 2026-12-13: `runtime/overlay.js`. Overlay dibuka, ditukar dan ditutup lewat `go()` yang sama dengan navigasi (`ov:k`, `close`), jadi bekerja dari klik, mouse enter/leave, drag, after delay dan program variabel. Hanya while hovering/pressing yang tetap dilaporkan. Posisi mengikuti `overlay_rect`/`anchored_overlay_rect` presenter, termasuk Manual dan relatif ke pemicu (di dalam/luar). Latar dan overlay dipotong ke layar dasar (layar perangkat di tampilan device). Transisi sama dengan presenter dan dibalik saat ditutup; after delay di overlay dihitung sejak overlay dibuka.
- [x] **A5 — Video:**
  - elemen `<video>` dengan autoplay, loop dan muted sesuai desain;
  - aksi play/pause/mute/skip;
  - pemicu "after video ends" dan "video time".
  - Selesai 2026-12-13: `export_html/video.rs` dan `runtime/video.js`. Layer yang fill teratasnya video (persegi atau frame, tanpa putaran atau cermin) digambar tanpa fill itu, dan di atasnya diletakkan elemen `<video>` (object-fit cover/contain mengikuti mode skala, sudut membulat, opasitas). Autoplay, loop dan muted mengikuti desain; jam video diulang saat layar tiba atau overlay dibuka, dan video berhenti saat overlay ditutup. Aksi play/pause/mute/skip lewat `go()` (`vid:<id>:<op>:<detik>`); pemicu after video ends dan video time dari event `ended`/`timeupdate` (juga saat video berulang). Video butuh file terpisah: ekspor `{folder}` dan halaman portal menyimpannya, file tunggal mandiri melaporkannya sebagai yang ditinggalkan. Portal melayani Range (206) untuk aset agar video bisa diputar dan dilompati.
- [x] **A6 — Change to:**
  - varian yang bisa dicapai dirender per keadaan, termasuk reflow auto layout lewat `normalize`;
  - hotspot dan teks per keadaan;
  - klik, hover (kembali saat kursor pergi), mouse enter/leave, after delay.
  - Selesai 2026-12-13: `export_html/states.rs` dan `runtime/state.js`. Untuk tiap instance yang menjadi target change to di layar, varian yang bisa dicapai lewat change to dikumpulkan (maks. 16). Tiap varian dibuat seperti di presenter (ganti komponen, `normalize`, `play_interactions`) lalu digambar sebagai gambar sendiri di atas ruang kosong pada gambar layar, dengan tautan, teks dan after delay-nya sendiri. Varian yang mengubah ukuran dan memindahkan layer lain menggambar layer terdekat di sekitarnya yang di luarnya tidak ada yang bergeser, sesuai ukuran di varian itu. Klik, mouse enter/leave, while hovering/pressing (kembali saat berakhir), drag dan after delay (dihitung sejak varian tampil) lewat `go('st:…')`; dissolve memudar, smart animate dan transisi lain dimainkan sebagai dissolve dan dilaporkan. Keadaan kembali ke awal saat layar tiba atau overlay dibuka, seperti presenter (Back juga kembali ke awal, sedangkan presenter memulihkan keadaan sebelumnya). Dilaporkan dan tetap cadangan presenter: instance di layer fixed/sticky, di sekitar video, yang mengubah ukuran layar, dua instance yang menata ulang layer yang sama, dan layer lain yang menutupi instance.
- [x] **A7 — Smart animate:**
  - layer dicocokkan dengan `match_layers`;
  - sprite dianimasikan bergaya FLIP (posisi, ukuran, putaran, transparansi, crossfade isi), layer tanpa pasangan memudar;
  - berlaku untuk layar ke layar dan varian ke varian.
  - Bagian 1 selesai 2026-12-13 (layar ke layar): `export_html/smart.rs` dan `runtime/smart.js`. Pasangan layer paling dangkal yang berbeda (posisi, ukuran, putaran, opasitas, fill, stroke, sudut) menjadi sprite: gambar layer di layar asal dan tujuan, digerakkan dari kotak ke kotak dengan easing tautan sambil di-crossfade; sisa layar memudar dari gambar layar tanpa sprite itu. Back memutar animasi terbalik. Layer di layer fixed/sticky, komponen interaktif dan video ikut memudar bersama layarnya. Lebih dari 48 sprite: dissolve, dilaporkan. Putaran dan warna didekati dengan crossfade gambar kotak pembatas. Bagian 2 selesai 2026-12-13 (varian ke varian): change to dengan smart animate dari dalam komponen memakai sprite yang sama di antara dokumen kedua varian, dalam kotak gambar varian (`SV`, diputar `state.js` lewat `SM.flip`); change to smart animate yang dipicu dari luar komponen tetap dissolve dan dilaporkan. Overlay tetap mengikuti aturan presenter (smart animate = dissolve).

- [x] **A8 — Scroll di dalam layar** (keputusan operator 2026-12-14, jalan B: tutup celah utama dulu, baru cabut WASM; pemicu: Page 1 Masterkos kembali ke presenter karena dua frame "Content Container" yang menggulir di dalam "Main Area"):
  - frame di dalam layar yang menggulir (overflow horizontal/vertikal/keduanya) digambar sebagai kotak gulir sendiri di tempatnya: gambar layar tanpa isinya, isinya dalam kotak `overflow:auto` seukuran frame;
  - tautan, teks, video, komponen interaktif dan layer fixed/sticky di dalamnya ikut kotak itu;
  - scroll to ke layer di dalamnya menggulir kotak itu (lalu layarnya), seperti presenter.
  - Selesai 2026-12-14 (`export_html/boxes.rs`): kotak `.sb` dengan gambar isi (frame dibesarkan ke seluruh isinya, latar frame tetap di gambar layar), teks dan tautannya (diambil dari frame yang dibesarkan, sehingga tautan di luar pandangan tetap ada); scroll to `sc:x:y:ms:bN:ix:iy`; scrollbar kotak disembunyikan seperti presenter, scrollbar layar tetap. Masih dilaporkan (frame tampil apa adanya): frame menggulir di dalam frame menggulir, di dalam layer fixed/sticky, yang bersinggungan dengan komponen interaktif atau berisi video, yang diputar; layer fixed/sticky di dalam kotak ikut menggulir (dilaporkan). Tes: `a_frame_that_scrolls_inside_a_screen_scrolls_in_a_box_with_its_links_and_text`. Page 1 Masterkos diekspor lokal: hanya peringatan frame tersembunyi tersisa; di Chromium kotak "Content Container" menggulir 408 px tanpa menggeser jendela, tombol "Lihat kamar" yang terlihat setelah digulir pindah ke #s5, tanpa error.
- [x] **Bar sistem perangkat** (permintaan operator 2026-12-14): toggle "safe area" untuk mockup ponsel (status bar jam/sinyal/Wi-Fi/baterai di atas layar dan home bar di bawah) dan tablet (status bar saja); untuk laptop dan desktop toggle "browser preview": jendela browser di atas layar, ditambah menu bar di MacBook dan taskbar gelap di Desktop (dengan logo Windows, keputusan operator). Satu geometri di `crates/doc/src/device_bars.rs` dipakai presenter dan HTML. Bar ponsel/tablet menimpa layar seperti di perangkat. Bar browser memakan bagian atas (dan taskbar bagian bawah) layar: perangkat tetap berukuran sama, dan prototipe tampil di halaman yang lebih pendek di antaranya, yang bisa di-scroll (keputusan operator 2026-12-14). Desktop kini 1920×1080 (16:9), begitu juga preset frame Desktop. `/{kode}` dan `/{kode}/{file}` dialihkan ke alamat lengkap link dengan nama file dan page terbaru. Pengaturan per page `proto.settings {systemBars}` (CLI/MCP), di presenter lewat Options › "Show safe area"/"Show browser preview", di halaman link lewat tombol di pojok kanan bawah (awalnya mengikuti file, `?bars=1` atau `0` di link menimpanya). Warna ikon status mengikuti warna layar yang tampil. Dynamic island diturunkan 12 pt agar sesuai perangkat asli. Tes: `a_devices_system_bars_lie_over_a_phones_screen_and_round_a_desktops_which_a_button_shows`, `every_devices_bars_lie_on_its_screen_and_a_browsers_leave_a_page_between_them`; dicek di Chromium untuk iPhone, Android, iPad, MacBook dan Desktop (tombol menyalakan/mematikan, tanpa error).
- [x] **A9 — Variabel di layar:**
  - teks yang terikat variabel string/number digambar sebagai teks HTML (font, ukuran, warna, perataan sesuai desain) dan diperbarui skrip saat variabelnya berubah;
  - fill/stroke yang terikat variabel warna, dan variabel warna di ekspresi, dihitung skrip;
  - properti lain yang terikat variabel (ukuran, visibilitas): visibilitas dihidupkan, sisanya dilaporkan.
  - Bagian 1 selesai 2026-12-14 (`export_html/live.rs`): teks yang karakternya terikat variabel string/number yang diubah prototipe (set variable, set variable mode pada koleksinya, atau alias darinya) dikeluarkan dari gambar dan digambar sebagai teks HTML (`.vx span`: font, berat, miring, line height, letter spacing, perataan horizontal/vertikal, kapitalisasi, warna solid, opasitas; ukuran font mengikuti lebar layar); `vars.js` mengisinya ulang setelah tiap program dan saat hover/press dibatalkan. Teks multi-gaya, berputar, di path atau berwarna gradien tetap gambar. Catatan "bound to variables" kini hanya muncul untuk properti lain yang terikat variabel yang benar-benar diubah prototipe (sebelumnya muncul untuk setiap set variable, sehingga link jatuh ke presenter). Font mengikuti nama keluarga desain bila terpasang di perangkat penonton, selain itu sans-serif. Tes: `text_bound_to_a_variable_the_prototype_changes_shows_it_as_text_out_of_the_picture`; dicek di Chromium: penghitung 0→3 setelah tiga klik, label berganti saat mode diganti, tanpa error.
  - Bagian 2 selesai 2026-12-14: variabel warna kini dijalankan skrip (nilai hex; set variable warna dan warna di ekspresi berjalan; yang dicampur atau dibuat transparan lewat variabel tetap dilaporkan). Layer yang visibilitas, warna fill/stroke/efek, opasitas atau radiusnya mengikuti satu variabel yang diubah prototipe digambar sekali per nilai yang bisa diambil variabel itu (nilai tiap mode ditambah nilai yang di-set aksi; boolean lewat ekspresi = benar/salah; maks. 8), di luar gambar layar dengan ruangnya tetap; `vars.js` menampilkan gambar yang cocok (`img.vl`). Warna teks hidup mengikuti variabel warna (`data-c`). Masih dilaporkan: visibilitas yang menggeser layer lain di auto layout, ukuran dan properti lain yang mengubah tata letak, layer yang mengikuti lebih dari satu variabel, nilai yang tak bisa ditentukan, layer di dalam layer fixed/sticky, kotak scroll atau komponen interaktif. Tes: `layers_whose_look_follows_a_variable_are_drawn_once_per_value_and_shown_by_it`; dicek di Chromium: badge muncul/hilang tiap klik, swatch merah→biru, teks Hi→Bye ikut biru, tanpa error.
- [x] **A10 — Pemicu keyboard/gamepad:** key press dan key release (kombinasi tombol, tahan sekian lama) lewat `keydown`/`keyup`; tombol gamepad lewat Gamepad API; aturan presenter (layar yang tampil, overlay teratas).
  - Selesai 2026-12-14 (`runtime/keys.js`): tiap key press/release di layar menjadi tautan tersembunyi `<a hidden data-key="mods:KEY" [data-up] [data-hold=ms]>` (dengan transisinya, atau program bila mengubah variabel). Skrip mengikuti aturan presenter: dicari di layar yang tampil (overlay teratas lebih dulu); press tanpa hold langsung jalan, press dengan hold jalan setelah ditahan selama itu (dilepas lebih cepat = batal); dari release yang syarat holdnya terpenuhi, yang hold-nya paling lama yang jalan; tombol yang dipakai prototipe tidak menggulir halaman. Kombinasi Ctrl/Alt/Shift/Meta harus persis; huruf dan angka dibaca dari posisi tombol (Shift+1 tetap "1"). Gamepad lewat Gamepad API (tata letak standar, dipantau selama ada controller). Masih dilaporkan: pemicu tombol di dalam komponen interaktif. Tes: `key_and_gamepad_presses_and_releases_are_links_the_page_follows`; dicek di Chromium: Panah kanan tanpa Shift diam, Shift+Panah kanan pindah layar, K ditahan 100 ms diam dan 400 ms pindah, Ctrl+Alt+1 dua kali menambah variabel jadi 2, tombol A gamepad tiruan ditahan 300 ms diam dan 1 detik pindah, tanpa error.
- [x] **A11 — Jeda dan transisi yang masih hilang:** jeda pada mouse enter/leave/down/up; transisi pada after delay, while hovering dan while pressing; tautan kedua dan seterusnya dalam satu interaksi.
  - Selesai 2026-12-14: jeda mouse enter/leave (`data-enter-w`/`data-leave-w`) dan mouse down/up (dijalankan sebagai program, `data-down-w`/`data-up-w`) ditunggu skrip dan dibatalkan bila layar berganti; after delay memainkan transisinya; while hovering dan while pressing memainkan transisinya saat mulai dan kebalikannya saat berakhir (smart animate juga lewat sprite). Interaksi dengan lebih dari satu aksi menjadi program yang menjalankan semuanya berurutan seperti presenter (mis. pindah layar lalu membuka overlay di atasnya: overlay tidak ikut ditutup oleh perpindahan layar). Masih dilaporkan: while hovering/pressing hanya menampilkan layar dari navigate pertamanya. Tes: `every_action_of_an_interaction_plays_in_order_and_pointer_triggers_wait_their_delay` dan enam tes lama diperbarui; dicek di Chromium: klik pindah ke Next lalu overlay terbuka dan tetap terbuka, mouse enter berjeda 400 ms belum jalan di 200 ms dan pindah di 600 ms, hover memainkan dissolve masuk dan keluar, tanpa error.
- [x] **A12 — WASM dicabut dari link prototipe:**
  - link prototipe selalu HTML; yang masih belum diputar diberitahukan di halaman (bukan diam-diam);
  - saat build ulang setelah deploy, build sebelumnya tetap disajikan; link baru tanpa build menampilkan halaman "sedang disiapkan" yang memuat ulang sendiri;
  - presenter WASM tetap untuk editor (Present di editor), hanya link publik yang berubah.
  - Selesai 2026-12-15 (`web/prototype.rs`, `proto_html.rs`): link selalu menyajikan build HTML terakhir (build lama tetap tampil selama build ulang); yang belum diputar disebut dalam catatan kecil di pojok kiri bawah yang bisa ditutup. Link tanpa build menampilkan "Prototipe sedang disiapkan…" yang memuat ulang sendiri tiap 3 detik. Page yang dihapus dari file atau tanpa layar tidak lagi jatuh ke presenter: builder menyimpan alasannya dan link menampilkan pesan yang jelas (404). Link yang tak bisa dibuat lagi (pembuat link dan file kehilangan akses edit) atau file di tempat sampah: "Link prototipe ini sudah tidak berlaku." `/p/{kode}/file` tetap ada untuk presenter editor. Tes portal diperbarui: link tidak pernah memuat editor, dan halaman yang belum memutar sesuatu tetap HTML dengan catatannya.

Target: layar pertama HTML < 2 detik, scroll ≥ 55 FPS, scroll cadangan wasm ≥ 50 FPS. Tampilan HTML dibandingkan dengan presenter wasm (tangkapan layar Playwright) memakai file uji dengan satu contoh tiap fitur.

## Jalur B: brief desain digabung dengan design system dan review upstream

### Dasar
Kritik brief desain MCP diterima operator (2026-12-13):
- **Upstream lebih matang** dalam membuat token design system (`crates/agent/src/brief.rs`), memeriksa hasil (`design.audit`/`design.fix`, 26 aturan) dan template komponen starter.
- **Brief portal lebih matang** dalam menggali kebutuhan (3 mode, asal jawaban, bertanya bertingkat), tersimpan antarsesi, dan bisa dipakai di portal.

Keduanya digabung: kematangan upstream dipakai, kekurangannya ditambah sesuai kebutuhan Bidtech.

### Langkah
- [x] **B4 — Perbaikan cara bertanya:**
  - elicitation yang ditolak atau dibatalkan turun ke cara bertanya berikutnya (form `ui://`, lalu teks), bukan ke autopilot;
  - autopilot hanya bila orangnya sendiri memilih "Lewati, putuskan sendiri";
  - pilihan "Tanya lagi" mengizinkan ronde tambahan;
  - asal jawaban dicatat (`via: elicitation|form|agent`).
- [x] **B1 — Satu perintah design system di engine:**
  - generator upstream dipindah ke `figcraft-engine` sebagai `design.system {spec}`;
  - `design.components` membuat Button, Input dan Card dari kit starter, **terikat ke variabel Theme dan Sizes dari spek**, sehingga warnanya mengikuti spek;
  - tool `design_system` agen di dalam app memakai perintah yang sama;
  - namespace `design.` dibuka untuk MCP portal.
- [x] **B2 — Deteksi design system disamakan:**
  - design system = page `00 · Design System`;
  - frame "Design System" lama tetap dihitung, tapi agen diminta memindahkannya;
  - contoh di guide diganti dengan `design.system` + `design.components`.
- [x] **B3 — Cakupan brief diperluas:**
  - tujuan, target dan audiens, fitur unggulan, halaman;
  - isi setiap halaman, komponen per halaman;
  - UX dan alur penggunaan, aturan dan pantangan, kenyamanan penggunaan, tata letak;
  - spek design system;
  - catatan siklus: peta halaman ke frame, temuan review, dan keputusan yang diasumsikan.
- [x] **B5 — "Siap" memeriksa isi:**
  - nilai pengisi (`none`, `-`, `terserah`, dan sejenisnya) tidak dihitung;
  - kalimat mode systematic: "default netral minimal, ditandai asumsi";
  - versi brief untuk mencegah dua agen saling menimpa.
- [x] **B6 — Siklus gather → design system → build → cek → review → selesai:**
  - **Cek UI:** `design.audit` ditambah aturan baru:
    - isi instance masih bawaan;
    - layer saling menimpa atau keluar dari induknya;
    - spasi di luar variabel Sizes;
    - ukuran (radius, huruf, ikon) di luar sistem.
    - Lalu `design.fix` untuk yang aman diperbaiki.
  - **Review UX:** agen menelusuri setiap alur dan setiap kasus halaman (kosong, error, loading, teks panjang, pertama kali, izin) terhadap alur, aturan dan pantangan di brief, mengkurasi, mengkritik dan memperbaiki.
  - Perintah baru `proto.check` mencari link mati, layar tak terjangkau, layar tanpa jalan kembali, overlay tanpa tombol tutup, dan komponen interaktif tanpa keadaan.
  - Konten dan tata letak yang diasumsikan dicatat ke field detail.
- [x] **B7 — Brief terlihat di editor:**
  - layer dokumen Markdown "Design brief" di page `00 · Design System` (field dengan sumbernya, daftar asumsi, temuan review);
  - suntingan orang di layer itu dibaca kembali dan dicatat sebagai jawaban orangnya.

Belum bisa diuji agen: form `ui://` di claude.ai sungguhan (perlu operator).

## Jalur E: evaluasi pengguna MCP (claude.ai, prototipe QMS Sat Nusa, 2026-12-16)

- [x] E1 — paket cepat:
  - [x] #3: error properti teks di frame menyebut id layer teks anaknya;
  - [x] #8: `prototype_link` menyebut frame awal (`start`) dan alasannya;
  - [x] #10: batas tertulis di deskripsi tool (place_icon/place_svg 200, place_image_url 50, import_dom 5000 elemen, 50 gambar, snapshot 30 MB);
  - [x] #5: upload snapshot `import_dom` boleh gzip.
  - [x] #2: referensi langkah batch ternyata sudah ada (`{"$ref"}`/`{"$step": n}`, tertulis di deskripsi `batch`); tidak ada perubahan.
- [x] E2 — `node.find`/`find_nodes` mendapat `screen` (frame teratas per id atau nama) dan `depth`; `find_nodes` mengembalikan `parent` dan `screen` tiap layer. `proto.wire {rules: [{from: {name|text|type|screen|ids}, to: <nama layar> | action, overlay?}], dryRun?}`: banyak link dalam satu langkah undo; menyambung lagi mengganti klik lama, tidak menumpuk (#1, #4).
- [x] E3 — `proto.graph` (semua link: dari layar, lewat layer, trigger, aksi, tujuan) dan `proto.test {start?, steps: [click|key|wait|back|outside|expect]}`: prototipe dimainkan headless pada salinan dokumen (navigate, back, overlay, change to, variabel, conditional); langkah yang gagal dilaporkan dan jalan terus. `proto.check` sudah ada sejak B6 (#7).
- [x] E4 — `screenshot {grid: true}` menyusun tiap layer di selnya sendiri dalam satu gambar (`cells` menyebut letaknya); `screenshot {unclipped: true}` memperlihatkan isi yang digulir di dalam frame utuh (khusus headless: portal dan `figcraft-cli mcp --headless`) (#6).
- [x] E5 — `design.tokenize {ids?, minUses?, collection?, dryRun?}`: warna yang diulang menjadi variabel warna (dinamai menurut hue dan terang: red-600, grey-200) dan semua layer di-bind; warna yang sudah dipegang variabel di-bind ke variabel itu. Panduan impor halaman web kini menutup dengan `design.tokenize` lalu `tidy_structure {components: true}` untuk komponen top bar, bottom nav dan card (#9).

## Urutan gabungan
Setiap langkah melalui fmt, clippy dan tes, lalu commit, push ke main, satu `gh run watch`, dan cek di production.

- [x] 0. Rencana dicatat di dokumen ini dan di `progres.md`.
- [x] 1. A0: presenter wasm diperbaiki (bug production).
- [x] 2. B4: perbaikan cara bertanya.
- [x] 3. A1–A2: restrukturisasi ekspor, builder dan penyajian di portal.
- [x] 4. B1–B2: `design.system` dan `design.components`, allowlist, deteksi lewat page, guide.
- [x] 5. B3, B5, B6: brief diperluas, cek isi, siklus cek/review, aturan audit baru, `proto.check`.
- [x] 6. B7: brief di editor dengan suntingan dua arah.
- [x] 7. A3–A7: tampilan dan teks, overlay, video, change to, smart animate.
- [x] 8. Dokumentasi MCP design system dan brief (permintaan operator 2026-12-13; dikerjakan sebelum sisa A3–A7). Selesai 2026-12-13; catatan dan hasil production di `progres.md`:
  - [x] 8.1 Label dan deskripsi perintah engine: `design.system` (semua field `SystemSpec`, perilaku, hasil, contoh), `design.components`, `proto.check` (arti tiap kind, keparahan, perbaikan), rule baru `design.audit` (kapan aktif, perbaikan); tes bahwa deskripsi `design.system` menyebut setiap field `SystemSpec`.
  - [x] 8.2 Deskripsi tool portal: `design_brief` (siklus, field per tier dibangkitkan dari `FIELDS` dengan format field khusus, version/refused, layer, via, aturan placeholder, 3–4 contoh), `ask_user`/`brief_answers` (jawaban tersimpan ke field, form ditolak); tes bahwa deskripsi menyebut semua key `FIELDS`.
  - [x] 8.3 Panduan agen: `bidtech://guide/design-brief` diperluas (peta page, brief → spek, memperbarui tanpa duplikat, mengikat layar, tabel temuan, review UX, kerja bersama manusia); guide baru `bidtech://guide/design-system` (membaca sistem, memindahkan frame lama, komponen di luar kit) terdaftar di resources/list dan instruksi server; prompt `design_from_brief` disinkronkan.
  - [x] 8.4 Contoh yang dijalankan tes (`tests/it/mcp_remote.rs`): KosKu guided lengkap sampai `done`, autopilot, systematic, frame lama → page, dua agen dengan version basi.
  - [x] 8.5 Panduan manusia `docs/bidtech/panduan-design-brief.md` (bahasa Indonesia), dirujuk dari `AGENT-HANDOFF.md`.
  - [x] 8.6 Terjemahan: teks portal yang dilihat orang di `i18n.rs`; isi layer "Design brief" mengikuti bahasa brief dengan label Indonesia di samping nama field (diabaikan parser, dites).

- [x] 9. A8–A12: celah utama HTML ditutup (scroll di dalam layar, variabel, keyboard/gamepad, jeda dan transisi), lalu WASM dicabut dari link prototipe (keputusan operator 2026-12-14).

Perkiraan kasar: 7–9 minggu.

Pengecualian aturan yang akan dicatat di README:
- skrip runtime `.js` di ekspor;
- brief agen dipindah ke engine;
- namespace `design.` dibuka untuk agen portal.
