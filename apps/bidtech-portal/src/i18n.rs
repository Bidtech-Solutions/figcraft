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
        // Errors
        "Something went wrong. Try again, or tell an administrator." => "Terjadi kesalahan. Coba lagi, atau beri tahu administrator.",
        "Page not found." => "Halaman tidak ditemukan.",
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
