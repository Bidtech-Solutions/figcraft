//! Icon libraries for agents (`place_icon`, `icons.search`, `icons.insert`): the engine's openly
//! licensed sets (Phosphor Icons and Bootstrap Icons, both MIT), kept in the portal's data folder
//! and downloaded once when the portal starts, unless `PORTAL_ICONS=0`. The engine downloads the
//! pinned archives and checks their checksums. Downloading is the operator's choice, made in the
//! configuration; agents can't start one (`icons.download` isn't on their allowlist).

use std::path::Path;
use std::sync::OnceLock;

use figcraft_engine::fonts::Download;
use figcraft_engine::icons::{self, LIBRARIES, Library};
use serde_json::json;

/// Whether the portal downloads the libraries (set once at start).
static DOWNLOADS: OnceLock<bool> = OnceLock::new();

/// Keep the icons in `data/icons`, and start downloading the libraries not there yet when
/// `download` is on.
pub fn start(data: &Path, download: bool) {
    icons::use_dir(data.join("icons"));
    let _ = DOWNLOADS.set(download);
    if !download {
        log::info!("icon libraries are turned off (PORTAL_ICONS=0)");
        return;
    }
    if let Err(e) = icons::allow_downloads() {
        log::warn!("icon libraries can't be downloaded: {e}");
        return;
    }
    let mut s = figcraft_engine::Session::new();
    for lib in LIBRARIES.iter().filter(|l| !icons::installed(l)) {
        match s.execute("icons.download", &json!({"library": lib.id})) {
            Ok(_) => log::info!("downloading the icon library {}", lib.name),
            Err(e) => log::warn!("can't download the icon library {}: {e}", lib.name),
        }
    }
}

/// Whether icons of `library` (None: any library) can be placed: Err says why not, in words an
/// agent can act on.
pub fn ready(library: Option<&str>) -> Result<(), String> {
    let libs: Vec<&'static Library> = match library {
        Some(id) => vec![icons::library(id).ok_or_else(|| format!("there is no icon library `{id}`: use phosphor or bootstrap"))?],
        None => LIBRARIES.iter().collect(),
    };
    if libs.iter().any(|l| icons::installed(l)) {
        return Ok(());
    }
    let lib = libs[0];
    let instead = "place icons as SVG markup with place_svg instead";
    Err(match (DOWNLOADS.get(), icons::download_state(lib)) {
        (Some(false), _) => format!("icon libraries are turned off on this server (PORTAL_ICONS=0): {instead}"),
        (_, Some(Download::Running { .. })) => format!("{} is still downloading on this server: try again in a minute", lib.name),
        (_, Some(Download::Failed(why))) => {
            format!(
                "{} isn't available on this server: it couldn't be downloaded ({why}; the server may have no internet access); {instead}",
                lib.name
            )
        }
        _ => format!("{} isn't available on this server yet: {instead}", lib.name),
    })
}
