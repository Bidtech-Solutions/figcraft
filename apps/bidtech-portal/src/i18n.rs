//! The portal's words, keyed by their English (AGENTS.md rule 16). The team reads Indonesian, so
//! the portal carries its own Indonesian table: craft-i18n covers the apps, not this fork's portal
//! (docs/bidtech/progres.md, "Keputusan"). A key missing here shows in English.

/// The language a page is written in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lang {
    En,
    Id,
}

impl Lang {
    /// The first language of `Accept-Language` this portal speaks; Indonesian when none.
    pub fn from_accept(header: Option<&str>) -> Lang {
        for part in header.unwrap_or("").split(',') {
            let tag = part.split(';').next().unwrap_or("").trim().to_ascii_lowercase();
            let primary = tag.split('-').next().unwrap_or("");
            match primary {
                "id" | "in" => return Lang::Id,
                "en" => return Lang::En,
                _ => {}
            }
        }
        Lang::Id
    }

    pub fn code(self) -> &'static str {
        match self {
            Lang::En => "en",
            Lang::Id => "id",
        }
    }

    /// `en` in this language.
    pub fn t(self, en: &'static str) -> &'static str {
        match self {
            Lang::En => en,
            Lang::Id => indonesian(en).unwrap_or(en),
        }
    }

    /// `en` in this language with `{}` replaced by `arg`.
    pub fn f(self, en: &'static str, arg: &str) -> String {
        self.t(en).replacen("{}", arg, 1)
    }
}

fn indonesian(en: &str) -> Option<&'static str> {
    Some(match en {
        // Layout
        "Files" => "File",
        "Account" => "Akun",
        "People" => "Orang",
        "Teams" => "Tim",
        "Activity" => "Aktivitas",
        "Sign out" => "Keluar",
        "Skip to content" => "Langsung ke isi",
        // Sign-in
        "Sign in" => "Masuk",
        "Email" => "Email",
        "Password" => "Kata sandi",
        "The email or password is wrong." => "Email atau kata sandi salah.",
        "Too many attempts. Wait 15 minutes and try again." => "Terlalu banyak percobaan. Tunggu 15 menit lalu coba lagi.",
        "Ask an administrator for an invite link to get an account." => "Minta link undangan ke administrator untuk mendapatkan akun.",
        "This form expired. Try again." => "Formulir ini kedaluwarsa. Coba lagi.",
        // Invites and passwords
        "Set up your account" => "Siapkan akun Anda",
        "Your name" => "Nama Anda",
        "Write your name (at most 200 characters)." => "Tulis nama Anda (maksimal 200 karakter).",
        "Write a name (at most 200 characters)." => "Tulis nama (maksimal 200 karakter).",
        "New password" => "Kata sandi baru",
        "Repeat the password" => "Ulangi kata sandi",
        "Save and sign in" => "Simpan dan masuk",
        "The passwords don't match." => "Kata sandi tidak sama.",
        "The password needs at least 10 characters." => "Kata sandi minimal 10 karakter.",
        "The password can have at most 200 characters." => "Kata sandi maksimal 200 karakter.",
        "This invite link isn't valid any more. Ask for a new one." => "Link undangan ini sudah tidak berlaku. Minta yang baru.",
        "Current password" => "Kata sandi sekarang",
        "Change password" => "Ganti kata sandi",
        "The current password is wrong." => "Kata sandi sekarang salah.",
        "Password changed. Other sign-ins were ended." => "Kata sandi diganti. Sesi masuk lainnya diakhiri.",
        "Signed in as {}" => "Masuk sebagai {}",
        // Files and folders
        "My files" => "File saya",
        "Shared with me" => "Dibagikan ke saya",
        "New file" => "File baru",
        "New folder" => "Folder baru",
        "Import a .figcraft file" => "Impor file .figcraft",
        "Import" => "Impor",
        "Create" => "Buat",
        "Name" => "Nama",
        "Folder" => "Folder",
        "File" => "File",
        "Created" => "Dibuat",
        "Your access" => "Akses Anda",
        "Open" => "Buka",
        "Nothing here yet." => "Belum ada apa-apa di sini.",
        "Untitled" => "Tanpa judul",
        "Untitled board" => "Board tanpa judul",
        "Home" => "Beranda",
        "Administration" => "Administrasi",
        "New design file" => "File desain baru",
        "Start from a blank canvas" => "Mulai dari kanvas kosong",
        "New board" => "Board baru",
        "Sticky notes, shapes and connectors" => "Catatan tempel, bentuk, dan konektor",
        "Keep files together" => "Kumpulkan file jadi satu",
        "Folder name" => "Nama folder",
        "Create folder" => "Buat folder",
        "Import file" => "Impor file",
        "A .figcraft file from your computer" => "File .figcraft dari komputer Anda",
        "Choose a .figcraft file" => "Pilih file .figcraft",
        "Folders and files" => "Folder dan file",
        "Recents" => "Terakhir dibuka",
        "Forgot your password?" => "Lupa password?",
        "Back to sign in" => "Kembali ke halaman masuk",
        "Send the code" => "Kirim kode",
        "Send a new code" => "Kirim kode baru",
        "Choose a new password" => "Buat password baru",
        "Code from the email" => "Kode dari email",
        "If {} has an account, a code is on its way there." => "Jika {} punya akun, kode sedang dikirim ke sana.",
        "Write your account's email: we send a code to it, valid for {} minutes." => {
            "Tulis email akun Anda: kami kirim kode ke sana, berlaku {} menit."
        }
        "This portal can't send email. Ask an administrator for a new invite link." => {
            "Portal ini tidak bisa mengirim email. Minta link undangan baru ke administrator."
        }
        "This portal can't send email." => "Portal ini tidak bisa mengirim email.",
        "The code is wrong or has expired. Ask for a new one." => "Kodenya salah atau sudah kedaluwarsa. Minta kode baru.",
        "Your FigCraft code: {}" => "Kode FigCraft Anda: {}",
        "Hello {}," => "Halo {},",
        "Use this code to choose a new password for FigCraft:" => "Pakai kode ini untuk membuat password baru FigCraft:",
        "It works for {} minutes, once. If you didn't ask for it, ignore this email: your password stays as it is." => {
            "Kode ini berlaku {} menit, satu kali. Jika Anda tidak memintanya, abaikan email ini: password Anda tetap."
        }
        "{} invited you to FigCraft" => "{} mengundang Anda ke FigCraft",
        "{name} shared “{item}” with you on FigCraft" => "{name} membagikan “{item}” kepada Anda di FigCraft",
        "You can open it as: {}" => "Anda bisa membukanya sebagai: {}",
        "Accept the invitation" => "Terima undangan",
        "Or open this address:" => "Atau buka alamat ini:",
        "The invitation works for {} days. If you didn't expect it, ignore this email." => {
            "Undangan ini berlaku {} hari. Jika Anda tidak mengharapkannya, abaikan email ini."
        }
        "Invited {}. They got an email to join and open it." => "{} diundang. Mereka menerima email untuk bergabung dan membukanya.",
        "Invited {}. No email could be sent: pass them this link to join (it works once):" => {
            "{} diundang. Email tidak bisa dikirim: berikan link ini untuk bergabung (hanya sekali pakai):"
        }
        "People with that email can't be invited here. An administrator can add them." => {
            "Pemilik email itu tidak bisa diundang di sini. Administrator bisa menambahkannya."
        }
        "You sent many invitations in the last hour. Try again later." => {
            "Anda sudah mengirim banyak undangan dalam satu jam terakhir. Coba lagi nanti."
        }
        "Folders" => "Folder",
        "Empty folder" => "Folder kosong",
        "1 file" => "1 file",
        "{} files" => "{} file",
        "1 folder" => "1 folder",
        "{} folders" => "{} folder",
        "Move {} to the trash?" => "Pindahkan {} ke tempat sampah?",
        "Move {} to trash" => "Pindahkan {} ke tempat sampah",
        "You can restore it from the trash." => "Anda bisa memulihkannya dari tempat sampah.",
        "Restore {}" => "Pulihkan {}",
        "Delete {} forever?" => "Hapus {} selamanya?",
        "Delete {} forever" => "Hapus {} selamanya",
        "This can't be undone; a folder goes with everything inside it." => "Ini tidak bisa dibatalkan; folder terhapus bersama seluruh isinya.",
        "Not found, or you don't have access." => "Tidak ditemukan, atau Anda tidak punya akses.",
        "You can't add files here." => "Anda tidak bisa menambah file di sini.",
        "That isn't a FigCraft file it can read." => "Itu bukan file FigCraft yang bisa dibaca.",
        "The file is larger than {} MB." => "File lebih besar dari {} MB.",
        "Choose a file." => "Pilih file.",
        "Back" => "Kembali",
        // Roles
        "Viewer" => "Pelihat",
        "Commenter" => "Pemberi komentar",
        "Editor" => "Editor",
        "Owner" => "Pemilik",
        // Administration
        "Add a person" => "Tambah orang",
        "Administrator" => "Administrator",
        "Add" => "Tambah",
        "Disabled" => "Nonaktif",
        "Active" => "Aktif",
        "Invite pending" => "Undangan belum dipakai",
        "Disable" => "Nonaktifkan",
        "Enable" => "Aktifkan",
        "New invite link" => "Link undangan baru",
        "Make administrator" => "Jadikan administrator",
        "Remove administrator" => "Cabut administrator",
        "Give this link to {} (it works once, for 7 days):" => "Berikan link ini ke {} (sekali pakai, berlaku 7 hari):",
        "Someone has that email already." => "Email itu sudah dipakai.",
        "That doesn't look like an email address." => "Itu tidak terlihat seperti alamat email.",
        "You can't disable or demote yourself." => "Anda tidak bisa menonaktifkan atau menurunkan diri sendiri.",
        "Only administrators can do that." => "Hanya administrator yang bisa melakukannya.",
        "Status" => "Status",
        "Actions" => "Tindakan",
        // Sharing, moving and the trash
        "Share" => "Bagikan",
        "Share {}" => "Bagikan {}",
        "Share, rename, move or trash this folder" => "Bagikan, ganti nama, pindahkan, atau buang folder ini",
        "Who has access" => "Siapa yang punya akses",
        "Nobody has access granted here." => "Belum ada akses yang diberikan di sini.",
        "Access" => "Akses",
        "Access for {}" => "Akses untuk {}",
        "Person" => "Orang",
        "Team" => "Tim",
        "Your own access" => "Akses Anda sendiri",
        "Save" => "Simpan",
        "Remove" => "Hapus",
        "From folders above" => "Dari folder di atasnya",
        "Add a person by email" => "Tambah orang lewat email",
        "Add a team" => "Tambah tim",
        "No account has that email. An administrator can add it." => "Tidak ada akun dengan email itu. Administrator bisa menambahkannya.",
        "You can't change your own access here." => "Anda tidak bisa mengubah akses Anda sendiri di sini.",
        "Share link" => "Link share",
        "Anyone with the link can open this file as {}, without an account: people who aren't signed in join as guests." => {
            "Siapa pun yang punya link bisa membuka file ini sebagai {}, tanpa akun: yang belum masuk bergabung sebagai tamu."
        }
        "The link is turned off: only people added above can open this file." => {
            "Link dinonaktifkan: hanya orang yang ditambahkan di atas yang bisa membuka file ini."
        }
        "Link to this file" => "Link ke file ini",
        "Anyone with the link" => "Siapa pun yang punya link",
        "Can't open it (link off)" => "Tidak bisa membuka (link nonaktif)",
        "The file's owners haven't shared a link to it yet." => "Pemilik file belum membagikan link-nya.",
        "Older share links" => "Link share lama",
        "Links made before the file had its own still work until you revoke them." => {
            "Link yang dibuat sebelum file punya link sendiri tetap berlaku sampai Anda mencabutnya."
        }
        "Copy link" => "Salin link",
        "Copied" => "Tersalin",
        "Prototype link" => "Link prototipe",
        "Anyone with a page's prototype link sees its prototype full-screen, as the finished product, without signing in. Each page has its own link." => {
            "Siapa pun yang punya link prototipe sebuah page melihat prototipenya layar penuh, seperti produk jadi, tanpa perlu masuk. Setiap page punya link sendiri."
        }
        "Page {}" => "Page {}",
        "Show it" => "Tampilkan",
        "Fill the screen's width (web)" => "Penuhi lebar layar (web)",
        "Fit the whole frame" => "Muat seluruh frame",
        "On a device" => "Di dalam perangkat",
        "Device" => "Perangkat",
        "The page's own, or one that suits it" => "Milik page, atau yang sesuai",
        "Update the link" => "Perbarui link",
        "Prototype link to this page" => "Link prototipe page ini",
        "Open the prototype" => "Buka prototipe",
        "Open the file and use Share on a page to get its prototype link." => {
            "Buka file lalu tekan Share di sebuah page untuk mendapatkan link prototipenya."
        }
        "Other pages" => "Page lain",
        "This prototype link doesn't work any more." => "Link prototipe ini sudah tidak berlaku.",
        "This prototype's page is gone: it was deleted from the file." => "Page prototipe ini sudah tidak ada: page-nya dihapus dari file.",
        "This page has no screens to show yet." => "Page ini belum punya layar untuk ditampilkan.",
        "The prototype is being prepared…" => "Prototipe sedang disiapkan…",
        "This page reloads by itself when it is ready." => "Halaman ini memuat ulang sendiri saat sudah siap.",
        "Some parts of this prototype don't play here yet:" => "Beberapa bagian prototipe ini belum bisa diputar di sini:",
        "Close" => "Tutup",
        "Too many guests came from your network in the last hour. Sign in, or try again later." => {
            "Terlalu banyak tamu dari jaringan Anda dalam satu jam terakhir. Masuk, atau coba lagi nanti."
        }
        "Revoke" => "Cabut",
        "This share link doesn't work any more. Ask for a new one." => "Link share ini sudah tidak berlaku. Minta link baru.",
        "Rename" => "Ganti nama",
        "Move" => "Pindahkan",
        "Move to" => "Pindahkan ke",
        "My files (top level)" => "File saya (tingkat teratas)",
        "Moving changes who has access: the access of the folders it leaves no longer applies." => {
            "Memindahkan mengubah siapa yang punya akses: akses dari folder yang ditinggalkan tidak berlaku lagi."
        }
        "You can't move it there." => "Anda tidak bisa memindahkannya ke sana.",
        "Trash" => "Tempat sampah",
        "Move to trash" => "Pindahkan ke tempat sampah",
        "In the trash nobody can open it; its owners can restore it from the trash page." => {
            "Di tempat sampah tidak ada yang bisa membukanya; pemiliknya bisa memulihkannya dari halaman tempat sampah."
        }
        "What you own and moved to the trash. Deleting forever can't be undone; a folder goes with everything inside it." => {
            "Milik Anda yang dipindahkan ke tempat sampah. Hapus permanen tidak bisa dibatalkan; folder terhapus bersama seluruh isinya."
        }
        "The trash is empty." => "Tempat sampah kosong.",
        "Moved to trash" => "Dibuang",
        "Restore" => "Pulihkan",
        "Delete forever" => "Hapus permanen",
        "Inside a folder that is in the trash: restore that folder too." => {
            "Ada di dalam folder yang juga di tempat sampah: pulihkan folder itu juga."
        }
        // Search
        "Search" => "Cari",
        "Search files and folders" => "Cari file dan folder",
        "Results for \"{}\"" => "Hasil untuk \"{}\"",
        // Teams and the audit log
        "Give a team access to a folder or file from its share page: everyone in the team gets that access." => {
            "Beri tim akses ke folder atau file dari halaman bagikannya: semua anggota tim mendapat akses itu."
        }
        "New team" => "Tim baru",
        "No teams yet." => "Belum ada tim.",
        "Nobody in this team yet." => "Tim ini belum punya anggota.",
        "Add someone to {} by email" => "Tambah anggota ke {} lewat email",
        "Remove {} from the team" => "Keluarkan {} dari tim",
        "Delete team" => "Hapus tim",
        "Delete the team {}" => "Hapus tim {}",
        "A team has that name already." => "Nama tim itu sudah dipakai.",
        "No account has that email. Add the person first." => "Tidak ada akun dengan email itu. Tambahkan orangnya dulu.",
        "Audit log" => "Log audit",
        "The latest 500 changes to people, teams, access and files." => "500 perubahan terakhir pada orang, tim, akses, dan file.",
        "When" => "Kapan",
        "Who" => "Siapa",
        "What" => "Apa",
        "On" => "Pada",
        "Details" => "Rincian",
        // Connected apps (MCP)
        "Connected apps" => "Aplikasi terhubung",
        "Apps such as Claude that you let work on your design files, as you. Disconnecting one stops it at once." => {
            "Aplikasi seperti Claude yang Anda izinkan mengerjakan file desain Anda, atas nama Anda. Memutus salah satunya langsung menghentikannya."
        }
        "No apps connected." => "Belum ada aplikasi yang terhubung.",
        "Connected" => "Terhubung",
        "Last used" => "Terakhir dipakai",
        "Disconnect" => "Putuskan",
        "Disconnect {}" => "Putuskan {}",
        "The address to give an app: {}" => "Alamat untuk diberikan ke aplikasi: {}",
        "Connect {}?" => "Hubungkan {}?",
        "{} will be able to open, change and create the design files you have access to, as you, until you disconnect it on the Connected apps page." => {
            "{} akan bisa membuka, mengubah, dan membuat file desain yang bisa Anda akses, atas nama Anda, sampai Anda memutusnya di halaman Aplikasi terhubung."
        }
        "Only connect apps you started connecting yourself." => "Hubungkan hanya aplikasi yang Anda sendiri mulai hubungkan.",
        "Connect" => "Hubungkan",
        "Cancel" => "Batal",
        "This app isn't registered with the portal. Connect it again from the app." => {
            "Aplikasi ini belum terdaftar di portal. Hubungkan lagi dari aplikasinya."
        }
        "This app asked to return to an address it didn't register." => "Aplikasi ini meminta kembali ke alamat yang tidak didaftarkannya.",
        // Errors
        "Something went wrong. Try again, or tell an administrator." => "Terjadi kesalahan. Coba lagi, atau beri tahu administrator.",
        "Page not found." => "Halaman tidak ditemukan.",
        // Assets
        "Assets" => "Aset",
        "Assets in {}" => "Aset di {}",
        "Pictures for designs in this folder (assets)" => "Gambar untuk desain di folder ini (aset)",
        "Everyone who can open this folder can use these pictures in designs, and so can the AI apps they connect." => {
            "Semua orang yang bisa membuka folder ini bisa memakai gambar ini di desain, begitu juga aplikasi AI yang mereka hubungkan."
        }
        "Your own pictures. Only you, and the AI apps you connect, can use them. Put pictures in a folder to share them." => {
            "Gambar milik Anda sendiri. Hanya Anda dan aplikasi AI yang Anda hubungkan yang bisa memakainya. Taruh gambar di folder untuk membagikannya."
        }
        "Upload pictures" => "Unggah gambar",
        "PNG, JPEG, WebP, GIF, SVG, MP4, MOV or WebM" => "PNG, JPEG, WebP, GIF, SVG, MP4, MOV atau WebM",
        "Choose pictures" => "Pilih gambar",
        "Pictures larger than {} pixels are made smaller." => "Gambar yang lebih besar dari {} piksel diperkecil.",
        "Upload" => "Unggah",
        "No assets here yet." => "Belum ada aset di sini.",
        "Delete" => "Hapus",
        "Delete {}" => "Hapus {}",
        "Delete {}?" => "Hapus {}?",
        "Designs that already use it keep their copy." => "Desain yang sudah memakainya tetap menyimpan salinannya.",
        "You can't change this asset." => "Anda tidak bisa mengubah aset ini.",
        "You can't add assets here." => "Anda tidak bisa menambah aset di sini.",
        "That isn't a picture or video the portal keeps (PNG, JPEG, WebP, GIF, SVG, MP4, MOV or WebM)." => {
            "Itu bukan gambar atau video yang bisa disimpan portal (PNG, JPEG, WebP, GIF, SVG, MP4, MOV atau WebM)."
        }
        "That video can't be played here: MP4 and MOV need H.264 or HEVC video, WebM VP9 or AV1, at most 8192 pixels a side." => {
            "Video itu tidak bisa diputar di sini: MP4 dan MOV perlu video H.264 atau HEVC, WebM perlu VP9 atau AV1, paling besar 8192 piksel per sisi."
        }
        "The picture is too large." => "Gambarnya terlalu besar.",
        // Upload links agents make (create_upload)
        "Too many upload links are open: use or let some run out first." => {
            "Terlalu banyak link unggah yang masih terbuka: pakai dulu atau tunggu sebagian kedaluwarsa."
        }
        "Upload a picture" => "Unggah gambar",
        "An AI app asked for this picture. It is kept as an asset on the portal; this link works once." => {
            "Aplikasi AI meminta gambar ini. Gambar disimpan sebagai aset di portal; link ini hanya bisa dipakai sekali."
        }
        "Choose a picture" => "Pilih gambar",
        "Picture uploaded" => "Gambar terunggah",
        "“{}” is kept as an asset. Tell the AI app it is done." => "“{}” disimpan sebagai aset. Beri tahu aplikasi AI bahwa sudah selesai.",
        "Asset ID" => "ID aset",
        "Upload a page snapshot" => "Unggah snapshot halaman",
        "An AI app asked for this page snapshot (the JSON its page script made). It is kept for a day; this link works once." => {
            "Aplikasi AI meminta snapshot halaman ini (JSON dari skrip halamannya). Disimpan selama sehari; link ini hanya bisa dipakai sekali."
        }
        "Choose the snapshot file" => "Pilih file snapshot",
        "Snapshot uploaded" => "Snapshot terunggah",
        "Tell the AI app it is done. Snapshot ID" => "Beri tahu aplikasi AI bahwa sudah selesai. ID snapshot",
        "The snapshot is larger than 30 MB." => "Snapshot lebih besar dari 30 MB.",
        "This link takes the page snapshot dom_snapshot_script's script returns (JSON with a root)." => {
            "Link ini menerima snapshot halaman dari skrip dom_snapshot_script (JSON yang berisi root)."
        }
        "This upload link was used already or has run out. Ask the AI app for a new one." => {
            "Link unggah ini sudah dipakai atau sudah kedaluwarsa. Minta link baru ke aplikasi AI."
        }
        // Downloads
        "Download" => "Unduh",
        "Download as .figcraft" => "Unduh sebagai .figcraft",
        "Editors and owners can download the file as it is now, to open in FigCraft or keep a copy." => {
            "Editor dan pemilik bisa mengunduh file dalam keadaan sekarang, untuk dibuka di FigCraft atau disimpan sebagai salinan."
        }
        "Only the file's editors and owners can download it." => "Hanya editor dan pemilik file yang bisa mengunduhnya.",
        "The server is busy: try again in a minute." => "Server sedang sibuk: coba lagi sebentar lagi.",
        // The font library
        "Fonts" => "Font",
        "Fonts here are used by everyone's editor, by the AI apps and by the pictures the portal makes, so designs look the same for everyone." => {
            "Font di sini dipakai editor semua orang, aplikasi AI, dan gambar yang dibuat portal, jadi desain terlihat sama untuk semua orang."
        }
        "Add a font" => "Tambah font",
        "Font files (TTF, OTF, TTC or OTC)" => "File font (TTF, OTF, TTC atau OTC)",
        "Our licence lets us use these fonts on this server and share them with everyone in the organisation." => {
            "Lisensi kami mengizinkan font ini dipakai di server ini dan dibagikan ke semua orang di organisasi."
        }
        "No fonts in the library yet." => "Belum ada font di library.",
        "Family" => "Family",
        "Style" => "Gaya",
        "Added" => "Ditambahkan",
        "A deleted font stays in use on the server until it restarts. Text that used it keeps its words and is drawn with another font." => {
            "Font yang dihapus tetap dipakai server sampai server dimulai ulang. Teks yang memakainya tetap utuh dan digambar dengan font lain."
        }
        "The font file is too large." => "File font terlalu besar.",
        "That isn't a font file (TTF, OTF, TTC or OTC)." => "Itu bukan file font (TTF, OTF, TTC atau OTC).",
        "That font file is in the library already." => "File font itu sudah ada di library.",
        "Confirm that your licence allows it." => "Pastikan lisensinya mengizinkan.",
        "Variable · weights {}" => "Variable · ketebalan {}",
        "The quick brown fox jumps over the lazy dog" => "Muharjo seorang xenofobia universal yang takut pada warga jazirah, contohnya Qatar",
        "TTF, OTF, TTC or OTC, up to 50 MB each" => "TTF, OTF, TTC atau OTC, maksimal 50 MB per file",
        "Add the typefaces your designs use, such as the brand font." => "Tambahkan font yang dipakai desain Anda, misalnya font brand.",
        "In the library ({})" => "Di library ({})",
        // An agent's cursor, as people in the file see it
        "Building {}" => "Membangun {}",
        "Adjusting {}" => "Mengatur {}",
        "Working on {}" => "Mengerjakan {}",
        // Questions an agent asks about a design (ask_user)
        "A few questions so the design fits you" => "Beberapa pertanyaan agar desainnya pas untuk Anda",
        "Or write your own answer" => "Atau tulis jawaban sendiri",
        "Other answer" => "Jawaban lain",
        "Pick one or more" => "Pilih satu atau lebih",
        "Reply with the number and letter of each answer, e.g. \"1A, 2C, 3: your own answer\"." => {
            "Balas dengan nomor dan huruf jawaban, misalnya \"1A, 2C, 3: jawaban sendiri\"."
        }
        "Send answers" => "Kirim jawaban",
        "Skip, decide for me" => "Lewati, putuskan untuk saya",
        "Answers sent. The agent carries on." => "Jawaban terkirim. Agen melanjutkan.",
        "Skipped: the agent decides the rest." => "Dilewati: agen memutuskan sisanya.",
        "Waiting for the questions…" => "Menunggu pertanyaan…",
        "Couldn't send: {}" => "Gagal mengirim: {}",
        "My answers:" => "Jawaban saya:",
        "I'd rather not answer these: decide them yourself." => "Saya tidak ingin menjawab ini: putuskan sendiri.",
        "(no answer)" => "(tidak dijawab)",
        "Ask me more questions after these" => "Tanyakan pertanyaan lain setelah ini",
        "Please ask me more questions after these." => "Tolong tanyakan pertanyaan lain setelah ini.",
        "Add \"more\" if you'd like more questions after these, or reply \"skip\" to let the designer decide." => {
            "Tambahkan \"lagi\" bila ingin pertanyaan lain setelah ini, atau balas \"lewati\" agar desainer yang memutuskan."
        }
        // The "Design brief" layer in the editor
        "What this design is for and looks like, as the person said it, chose it, or left it to the agent. Edit the text after a colon and the next agent takes it as yours." => {
            "Untuk apa desain ini dan seperti apa tampilannya, seperti yang dikatakan atau dipilih orangnya, atau diserahkan ke agen. Ubah teks sesudah titik dua, dan agen berikutnya mengambilnya sebagai jawaban Anda."
        }
        "Core" => "Inti",
        "Identity" => "Identitas",
        "Assumed by the agent" => "Diputuskan agen",
        "Decisions" => "Keputusan",
        "Check and review" => "Check dan review",
        "said" => "dikatakan",
        "chosen" => "dipilih",
        "assumed" => "diasumsikan",
        "Purpose" => "Tujuan",
        "Audience" => "Pengguna",
        "Key features" => "Fitur utama",
        "Pages" => "Halaman",
        "App name" => "Nama aplikasi",
        "Colours" => "Warna",
        "References" => "Referensi",
        "Page contents" => "Isi halaman",
        "Layout" => "Tata letak",
        "Components" => "Komponen",
        "Flows" => "Alur",
        "Rules and don'ts" => "Aturan dan larangan",
        "Comfort of use" => "Kenyamanan",
        "Language" => "Bahasa",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_language_the_portal_speaks_wins() {
        assert_eq!(Lang::from_accept(Some("en-US,en;q=0.9,id;q=0.8")), Lang::En);
        assert_eq!(Lang::from_accept(Some("fr-FR, id-ID;q=0.7, en;q=0.5")), Lang::Id);
        assert_eq!(Lang::from_accept(None), Lang::Id);
        assert_eq!(Lang::from_accept(Some("de")), Lang::Id);
    }

    #[test]
    fn a_missing_word_shows_in_english() {
        assert_eq!(Lang::Id.t("no such key in the table"), "no such key in the table");
        assert_ne!(Lang::Id.t("Sign in"), Lang::En.t("Sign in"));
        assert!(Lang::Id.f("Signed in as {}", "Ada").contains("Ada"));
    }
}
