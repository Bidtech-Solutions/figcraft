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
    /// Download the icon libraries agents place icons from (`PORTAL_ICONS`, default on; `0` off).
    pub icons: bool,
    /// Agent (MCP) sessions one person may have open at once (`PORTAL_MCP_PER_USER`, default 16).
    pub mcp_per_user: usize,
    /// Agent sessions open at once on the server (`PORTAL_MCP_SESSIONS`, default 64).
    pub mcp_sessions: usize,
    /// How long a sign-in lasts, in seconds.
    pub session_secs: i64,
    /// The first administrator, made when there are no accounts.
    pub bootstrap_email: Option<String>,
    pub bootstrap_password: Option<String>,
    /// The mail server for invitations; without it, invite links are shown to copy.
    pub smtp: Option<Smtp>,
    /// The domains people may invite new accounts from (`bidtech.co.id`); empty: any. Administrators
    /// may always.
    pub invite_domains: Vec<String>,
    /// An S3-compatible bucket for assets, exports and fonts; None: the data folder.
    pub s3: Option<crate::s3::S3Config>,
}

/// How the mail server is reached (`PORTAL_SMTP_*`).
#[derive(Clone)]
pub struct Smtp {
    pub host: String,
    pub port: u16,
    pub user: Option<String>,
    pub password: Option<String>,
    pub security: SmtpSecurity,
    /// The sender: `FigCraft <noreply@bidtech.co.id>`.
    pub from: String,
}

/// The password never shows in logs.
impl std::fmt::Debug for Smtp {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Smtp")
            .field("host", &self.host)
            .field("port", &self.port)
            .field("user", &self.user)
            .field("password", &self.password.as_ref().map(|_| "(set)"))
            .field("security", &self.security)
            .field("from", &self.from)
            .finish()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SmtpSecurity {
    /// Plain, then upgraded with STARTTLS (port 587); refused if the server can't.
    StartTls,
    /// TLS from the start (port 465).
    Tls,
    /// No encryption: a test server on this machine only.
    None,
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
            icons: get("PORTAL_ICONS").is_none_or(|v| v != "0"),
            mcp_per_user: usize::try_from(number("PORTAL_MCP_PER_USER", 16)?.clamp(1, 256)).unwrap_or(16),
            mcp_sessions: usize::try_from(number("PORTAL_MCP_SESSIONS", 64)?.clamp(1, 1024)).unwrap_or(64),
            session_secs: i64::try_from(days * 86_400).unwrap_or(i64::MAX),
            bootstrap_email: get("PORTAL_BOOTSTRAP_ADMIN_EMAIL"),
            bootstrap_password: get("PORTAL_BOOTSTRAP_ADMIN_PASSWORD"),
            smtp: match get("PORTAL_SMTP_HOST") {
                None => None,
                Some(host) => {
                    let security = match get("PORTAL_SMTP_SECURITY").as_deref().unwrap_or("starttls") {
                        "starttls" => SmtpSecurity::StartTls,
                        "tls" => SmtpSecurity::Tls,
                        "none" => SmtpSecurity::None,
                        _ => return Err("PORTAL_SMTP_SECURITY must be starttls, tls or none".into()),
                    };
                    let default_port = if security == SmtpSecurity::Tls { 465 } else { 587 };
                    let port = u16::try_from(number("PORTAL_SMTP_PORT", default_port)?).map_err(|_| "PORTAL_SMTP_PORT is not a port")?;
                    let from = get("PORTAL_MAIL_FROM").ok_or("set PORTAL_MAIL_FROM (FigCraft <noreply@example.com>) with PORTAL_SMTP_HOST")?;
                    Some(Smtp { host, port, user: get("PORTAL_SMTP_USER"), password: get("PORTAL_SMTP_PASSWORD"), security, from })
                }
            },
            invite_domains: get("PORTAL_INVITE_DOMAINS")
                .map(|d| d.split(',').map(|s| s.trim().trim_start_matches('@').to_lowercase()).filter(|s| !s.is_empty()).collect())
                .unwrap_or_default(),
            s3: crate::s3::S3Config::from_env(get)?,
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
