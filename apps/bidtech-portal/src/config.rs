//! The portal's settings, from `PORTAL_*` environment variables (packaging/bidtech/.env.example).

use std::path::PathBuf;

#[derive(Clone, Debug)]
pub struct PortalConfig {
    /// Where the database and the store live: `<data>/portal.db`, `<data>/store/`.
    pub data: PathBuf,
    /// The web pages, OAuth and MCP: `0.0.0.0:8080`.
    pub listen: String,
    /// The collaboration hub: `0.0.0.0:47900` (the proxy sends `/ws/` here).
    pub hub_listen: String,
    /// The address people use, without a trailing slash: `https://figcraft.bidtech.co.id`.
    pub public_url: String,
    /// The browser editor's built site (index.html and the wasm).
    pub site: PathBuf,
    pub trusted_proxy: Option<String>,
    pub max_file_mb: u64,
    /// How long a sign-in lasts, in seconds.
    pub session_secs: i64,
    /// The first administrator, made when there are no accounts.
    pub bootstrap_email: Option<String>,
    pub bootstrap_password: Option<String>,
}

impl PortalConfig {
    /// Read the settings; `var` reads one variable (`std::env::var` in the binary).
    pub fn from_env(var: impl Fn(&str) -> Option<String>) -> Result<PortalConfig, String> {
        let get = |k: &str| var(k).map(|v| v.trim().to_string()).filter(|v| !v.is_empty());
        let public_url = get("PORTAL_PUBLIC_URL").ok_or("set PORTAL_PUBLIC_URL (https://figcraft.example.com)")?;
        let public_url = public_url.trim_end_matches('/').to_string();
        let host =
            public_url.strip_prefix("https://").or_else(|| public_url.strip_prefix("http://")).ok_or("PORTAL_PUBLIC_URL must start with https://")?;
        if host.is_empty() || host.contains(['/', '?', '#', '@', ' ']) {
            return Err("PORTAL_PUBLIC_URL must be https://<host> with no path".into());
        }
        let number = |k: &str, default: u64| -> Result<u64, String> {
            get(k).map_or(Ok(default), |v| v.parse().map_err(|_| format!("{k} must be a whole number")))
        };
        let days = number("PORTAL_SESSION_DAYS", 14)?;
        if !(1..=365).contains(&days) {
            return Err("PORTAL_SESSION_DAYS must be 1 to 365".into());
        }
        Ok(PortalConfig {
            data: get("PORTAL_DATA").map_or_else(|| PathBuf::from("/data"), PathBuf::from),
            listen: get("PORTAL_LISTEN").unwrap_or_else(|| "0.0.0.0:8080".into()),
            hub_listen: get("PORTAL_HUB_LISTEN").unwrap_or_else(|| "0.0.0.0:47900".into()),
            public_url,
            site: get("PORTAL_SITE").map_or_else(|| PathBuf::from("/srv/app"), PathBuf::from),
            trusted_proxy: get("PORTAL_TRUSTED_PROXY"),
            max_file_mb: number("PORTAL_MAX_FILE_MB", 64)?,
            session_secs: i64::try_from(days * 86_400).unwrap_or(i64::MAX),
            bootstrap_email: get("PORTAL_BOOTSTRAP_ADMIN_EMAIL"),
            bootstrap_password: get("PORTAL_BOOTSTRAP_ADMIN_PASSWORD"),
        })
    }

    /// The host people reach the portal at (`figcraft.bidtech.co.id`).
    pub fn host(&self) -> &str {
        self.public_url.split_once("://").map_or(&self.public_url, |(_, h)| h)
    }

    /// The collaboration address browsers connect to: `wss://<host>/ws/`.
    pub fn ws_url(&self) -> String {
        let scheme = if self.public_url.starts_with("http://") { "ws" } else { "wss" };
        format!("{scheme}://{}/ws/", self.host())
    }

    pub fn secure(&self) -> bool {
        self.public_url.starts_with("https://")
    }
}
