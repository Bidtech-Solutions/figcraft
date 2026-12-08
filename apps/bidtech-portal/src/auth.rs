//! Passwords, the sign-in limiter and the client's address.

use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::Mutex;

use argon2::Argon2;
use argon2::password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use figcraft_collab_net::ProxyRange;

/// Shortest and longest password accepted.
pub const MIN_PASSWORD: usize = 10;
pub const MAX_PASSWORD: usize = 200;

/// Why a new password can't be used, if it can't.
pub fn password_problem(pw: &str) -> Option<&'static str> {
    let n = pw.chars().count();
    if n < MIN_PASSWORD {
        Some("The password needs at least 10 characters.")
    } else if n > MAX_PASSWORD {
        Some("The password can have at most 200 characters.")
    } else {
        None
    }
}

/// The Argon2id hash of `pw`, with a fresh salt, as a PHC string.
pub fn hash_password(pw: &str) -> Result<String, String> {
    let mut salt = [0u8; 16];
    getrandom::fill(&mut salt).map_err(|e| format!("no secure random numbers: {e}"))?;
    let salt = SaltString::encode_b64(&salt).map_err(|e| e.to_string())?;
    Argon2::default().hash_password(pw.as_bytes(), &salt).map(|h| h.to_string()).map_err(|e| e.to_string())
}

/// Whether `pw` matches `hash` (a PHC string from [`hash_password`]).
pub fn verify_password(pw: &str, hash: &str) -> bool {
    PasswordHash::new(hash).is_ok_and(|h| Argon2::default().verify_password(pw.as_bytes(), &h).is_ok())
}

/// Spend about the time a real check takes, for an email nobody has, so the answer's timing
/// doesn't tell which emails have accounts.
pub fn verify_nobody(pw: &str) {
    static DUMMY: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
    if let Some(h) = DUMMY.get_or_init(|| hash_password("not anyone's password").ok()) {
        let _ = verify_password(pw, h);
    }
}

/// Failed sign-ins, counted per email and per address over a window: past the limit, sign-in is
/// refused until the window ends (a correct password included).
pub struct Limiter {
    window: i64,
    per_email: u32,
    per_ip: u32,
    seen: Mutex<HashMap<String, (i64, u32)>>,
}

impl Limiter {
    pub fn new(window_secs: i64, per_email: u32, per_ip: u32) -> Limiter {
        Limiter { window: window_secs, per_email, per_ip, seen: Mutex::new(HashMap::new()) }
    }

    fn keys(email: &str, ip: IpAddr) -> [String; 2] {
        [format!("e:{}", email.trim().to_lowercase()), format!("i:{ip}")]
    }

    /// Whether a sign-in for `email` from `ip` may be tried at `now`.
    pub fn allowed(&self, email: &str, ip: IpAddr, now: i64) -> bool {
        let seen = self.seen.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let [e, i] = Self::keys(email, ip);
        let count = |k: &str| seen.get(k).filter(|(start, _)| now - start < self.window).map_or(0, |(_, n)| *n);
        count(&e) < self.per_email && count(&i) < self.per_ip
    }

    pub fn failed(&self, email: &str, ip: IpAddr, now: i64) {
        let mut seen = self.seen.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        // Old entries go, so the map stays as small as the people trying right now.
        let window = self.window;
        seen.retain(|_, (start, _)| now - *start < window);
        for k in Self::keys(email, ip) {
            let e = seen.entry(k).or_insert((now, 0));
            e.1 = e.1.saturating_add(1);
        }
    }

    /// A correct sign-in clears the email's count (not the address's: one person's success
    /// doesn't excuse another's guesses from the same place).
    pub fn succeeded(&self, email: &str, ip: IpAddr) {
        let mut seen = self.seen.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let [e, _] = Self::keys(email, ip);
        seen.remove(&e);
    }
}

/// The client's address: the connection's, or, when that is the trusted proxy, the last address
/// the proxy added to `X-Forwarded-For` (the one it saw).
pub fn client_ip(peer: IpAddr, forwarded_for: Option<&str>, proxy: Option<&ProxyRange>) -> IpAddr {
    if proxy.is_some_and(|p| p.contains(peer))
        && let Some(ip) = forwarded_for.and_then(|f| f.rsplit(',').next()).and_then(|s| s.trim().parse::<IpAddr>().ok())
    {
        return ip;
    }
    peer
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_password_checks_only_against_its_own_hash() {
        let h = hash_password("correct horse battery").unwrap();
        assert!(verify_password("correct horse battery", &h));
        assert!(!verify_password("correct horse batterY", &h));
        assert!(!verify_password("correct horse battery", "not a hash"));
        // Salted: the same password hashes differently each time.
        assert_ne!(h, hash_password("correct horse battery").unwrap());
    }

    #[test]
    fn too_many_failures_lock_the_email_and_the_address_for_the_window() {
        let l = Limiter::new(100, 3, 5);
        let (a, b): (IpAddr, IpAddr) = ("10.0.0.1".parse().unwrap(), "10.0.0.2".parse().unwrap());
        for _ in 0..3 {
            assert!(l.allowed("ada@x", a, 0));
            l.failed("Ada@x", a, 0);
        }
        assert!(!l.allowed("ada@x", a, 10), "the email is locked");
        assert!(!l.allowed("ada@x", b, 10), "from anywhere");
        assert!(l.allowed("bo@x", a, 10), "others still try from there");
        assert!(l.allowed("ada@x", a, 100), "until the window ends");
        // Many emails from one address.
        for who in ["c@x", "d@x"] {
            l.failed(who, a, 20);
        }
        assert!(!l.allowed("e@x", a, 30), "the address is locked");
        assert!(l.allowed("e@x", b, 30));
    }

    #[test]
    fn a_forwarded_address_counts_only_from_the_proxy() {
        let proxy = ProxyRange::parse("172.31.0.0/16").unwrap();
        let (via, direct): (IpAddr, IpAddr) = ("172.31.0.5".parse().unwrap(), "203.0.113.9".parse().unwrap());
        assert_eq!(client_ip(via, Some("1.1.1.1, 198.51.100.7"), Some(&proxy)), "198.51.100.7".parse::<IpAddr>().unwrap());
        assert_eq!(client_ip(direct, Some("198.51.100.7"), Some(&proxy)), direct, "anyone can send the header");
        assert_eq!(client_ip(via, Some("garbage"), Some(&proxy)), via);
        assert_eq!(client_ip(via, Some("198.51.100.7"), None), via);
    }
}
