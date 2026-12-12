//! `bidtech-portal`: the portal and its collaboration hub in one process.
//!
//!   bidtech-portal                        serve (settings: PORTAL_* environment variables)
//!   bidtech-portal healthcheck            exit 0 when the portal and the hub answer
//!   bidtech-portal invite-admin EMAIL [NAME]
//!                                         make EMAIL an administrator and print an invite link

use std::io::{Read as _, Write as _};
use std::net::{SocketAddr, TcpStream};
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;

use bidtech_portal::auth;
use bidtech_portal::config::PortalConfig;
use bidtech_portal::db::Db;
use bidtech_portal::hub::{self, HubSettings};
use bidtech_portal::web::{self, App};

fn main() -> ExitCode {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        None | Some("serve") => serve(),
        Some("healthcheck") => healthcheck(),
        Some("invite-admin") => invite_admin(&args[1..]),
        Some("migrate-blobs") => migrate_blobs(),
        Some("create-bucket") => create_bucket(),
        Some(other) => Err(format!("unknown command {other:?}: use serve, healthcheck, invite-admin EMAIL [NAME], migrate-blobs or create-bucket")),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("bidtech-portal: {e}");
            ExitCode::FAILURE
        }
    }
}

fn config() -> Result<PortalConfig, String> {
    PortalConfig::from_env(|k| std::env::var(k).ok())
}

fn open_db(cfg: &PortalConfig) -> Result<Db, String> {
    std::fs::create_dir_all(&cfg.data).map_err(|e| format!("can't make {}: {e}", cfg.data.display()))?;
    Db::open(&cfg.data.join("portal.db"))
}

/// The first administrator, from PORTAL_BOOTSTRAP_ADMIN_*, when there are no accounts yet.
fn bootstrap(cfg: &PortalConfig, db: &Db) -> Result<(), String> {
    if db.user_count()? > 0 {
        return Ok(());
    }
    match (&cfg.bootstrap_email, &cfg.bootstrap_password) {
        (Some(email), Some(password)) => {
            if let Some(p) = auth::password_problem(password) {
                return Err(format!("PORTAL_BOOTSTRAP_ADMIN_PASSWORD: {p}"));
            }
            let id = db.create_user(email, "Administrator", true)?;
            db.set_password(id, &auth::hash_password(password)?)?;
            db.audit(None, "first administrator", email, "")?;
            log::info!("made the first administrator, {email}");
        }
        _ => log::warn!("there are no accounts: run `bidtech-portal invite-admin EMAIL` in the container for an invite link"),
    }
    Ok(())
}

fn serve() -> Result<(), String> {
    let cfg = config()?;
    let db = Arc::new(open_db(&cfg)?);
    bootstrap(&cfg, &db)?;
    let index_path = cfg.site.join("index.html");
    let index = std::fs::read_to_string(&index_path).map_err(|e| format!("can't read the editor at {}: {e}", index_path.display()))?;
    let running = hub::start(
        &HubSettings {
            data: cfg.data.join("store"),
            listen: cfg.hub_listen.clone(),
            max_file_mb: cfg.max_file_mb,
            trusted_proxy: cfg.trusted_proxy.clone(),
        },
        db.clone(),
    )?;
    let listen = cfg.listen.clone();
    bidtech_portal::icons::start(&cfg.data, cfg.icons);
    let app = Arc::new(App::new(cfg, db.clone(), running.client.clone(), index)?);
    bidtech_portal::proto_html::spawn(&app);
    let rt = tokio::runtime::Builder::new_multi_thread().enable_all().build().map_err(|e| format!("can't start: {e}"))?;
    let served = rt.block_on(async move {
        let listener = tokio::net::TcpListener::bind(&listen).await.map_err(|e| format!("can't listen on {listen}: {e}"))?;
        log::info!("portal listening on {listen}; assets, exports and fonts in {}", app.blobs.describe());
        tokio::spawn(housekeeping(app.clone()));
        let service = web::router(app).into_make_service_with_connect_info::<SocketAddr>();
        axum::serve(listener, service).with_graceful_shutdown(stopped()).await.map_err(|e| format!("the portal stopped: {e}"))
    });
    // Stopping the hub saves the open files.
    drop(running);
    log::info!("stopped");
    served
}

/// Every minute: tickets that expired disconnect; at start and every hour, old rows go (with the
/// exports and upload links past their time).
async fn housekeeping(app: Arc<App>) {
    let mut tick = tokio::time::interval(Duration::from_secs(60));
    let mut n: u64 = 0;
    loop {
        tick.tick().await;
        n += 1;
        let a = app.clone();
        let sweep = n == 1 || n.is_multiple_of(60);
        let done = tokio::task::spawn_blocking(move || -> Result<(), String> {
            hub::reconcile(&a.db, &a.hub)?;
            if sweep {
                a.db.sweep()?;
                a.db.sweep_oauth()?;
                // Guests not seen for 90 days are forgotten (their cookie then makes a new one).
                a.db.sweep_guests(90 * 86_400)?;
                a.db.sweep_brief_asks()?;
                bidtech_portal::exports::sweep(&a.db, a.blobs.as_ref())?;
                bidtech_portal::proto_html::sweep(&a.db, a.blobs.as_ref())?;
            }
            Ok(())
        })
        .await;
        match done {
            Ok(Err(e)) => log::error!("housekeeping: {e}"),
            Err(e) => log::error!("housekeeping stopped: {e}"),
            Ok(Ok(())) => {}
        }
    }
}

/// Ctrl-C, or the SIGTERM `docker stop` sends.
async fn stopped() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let term = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut s) => {
                s.recv().await;
            }
            Err(_) => std::future::pending::<()>().await,
        }
    };
    #[cfg(not(unix))]
    let term = std::future::pending::<()>();
    tokio::select! { () = ctrl_c => {}, () = term => {} }
    log::info!("stopping");
}

/// `GET /healthz` on `addr` answers 200.
fn answers(addr: &str) -> Result<(), String> {
    let port = addr.rsplit(':').next().and_then(|p| p.parse::<u16>().ok()).ok_or_else(|| format!("no port in {addr}"))?;
    let to = SocketAddr::from(([127, 0, 0, 1], port));
    let fail = |e: std::io::Error| format!("no answer from {to}: {e}");
    let wait = Duration::from_secs(5);
    let mut s = TcpStream::connect_timeout(&to, wait).map_err(fail)?;
    s.set_read_timeout(Some(wait)).map_err(fail)?;
    s.write_all(b"GET /healthz HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n").map_err(fail)?;
    let mut reply = Vec::new();
    s.take(64).read_to_end(&mut reply).map_err(fail)?;
    if reply.starts_with(b"HTTP/1.1 200") { Ok(()) } else { Err(format!("{to} isn't healthy")) }
}

fn healthcheck() -> Result<(), String> {
    let listen = std::env::var("PORTAL_LISTEN").unwrap_or_else(|_| "0.0.0.0:8080".into());
    let hub = std::env::var("PORTAL_HUB_LISTEN").unwrap_or_else(|_| "0.0.0.0:47900".into());
    answers(&listen)?;
    answers(&hub)?;
    println!("ok");
    Ok(())
}

/// Copy the assets, exports and fonts kept in the data folder into the S3 bucket set with
/// `PORTAL_S3_*`, so the portal can switch to it. The copies on disk stay (delete them once the
/// portal runs on the bucket). Blobs already in the bucket are copied again.
fn migrate_blobs() -> Result<(), String> {
    use bidtech_portal::blobs::{Blobs as _, Disk};
    let cfg = config()?;
    let s3 = cfg.s3.clone().ok_or("set PORTAL_S3_ENDPOINT and the other PORTAL_S3_* variables first")?;
    let (disk, bucket) = (Disk::new(&cfg.data), bidtech_portal::s3::S3::new(s3));
    let mut n = 0;
    for prefix in ["assets/", "exports/", "fonts/"] {
        for key in disk.list(prefix)? {
            let bytes = disk.get(&key)?.ok_or_else(|| format!("{key} went away while copying"))?;
            bucket.put(&key, &bytes)?;
            n += 1;
        }
    }
    log::info!("copied {n} blob(s) from {} to {}", disk.describe(), bucket.describe());
    Ok(())
}

/// Make the bucket set with `PORTAL_S3_*` if it isn't there (for a bucket on this machine).
fn create_bucket() -> Result<(), String> {
    let cfg = config()?;
    let s3 = bidtech_portal::s3::S3::new(cfg.s3.ok_or("set PORTAL_S3_ENDPOINT and the other PORTAL_S3_* variables first")?);
    s3.create_bucket()?;
    log::info!("bucket ready: {}", bidtech_portal::blobs::Blobs::describe(&s3));
    Ok(())
}

fn invite_admin(args: &[String]) -> Result<(), String> {
    let email = args.first().ok_or("usage: bidtech-portal invite-admin EMAIL [NAME]")?;
    let name = args.get(1).map_or("Administrator", String::as_str);
    let cfg = config()?;
    let db = open_db(&cfg)?;
    let id = match db.user_by_email(email)? {
        Some(u) => {
            db.set_user_flags(u.id, true, false)?;
            u.id
        }
        None => db.create_user(email, name, true)?,
    };
    let token = db.create_invite(id, 7 * 86_400)?;
    db.audit(None, "administrator invite", email, "from the command line")?;
    println!("{}/invite/{token}", cfg.public_url);
    Ok(())
}
