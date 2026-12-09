//! Random tokens and how they are kept: only a SHA-256 of each token is stored, so a copy of the
//! database lets nobody sign in or join a file.

use base64::Engine as _;
use sha2::{Digest, Sha256};

/// 256 random bits, URL-safe base64 (43 characters: also a valid collaboration link token).
pub fn token() -> Result<String, String> {
    let mut b = [0u8; 32];
    getrandom::fill(&mut b).map_err(|e| format!("no secure random numbers: {e}"))?;
    Ok(base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(b))
}

/// Six random digits: a one-time code to type in. Every code is as likely as any other.
pub fn code() -> Result<String, String> {
    // The largest multiple of a million that fits: drawing below it keeps every code as likely.
    const BELOW: u32 = u32::MAX - (u32::MAX % 1_000_000);
    loop {
        let mut b = [0u8; 4];
        getrandom::fill(&mut b).map_err(|e| format!("no secure random numbers: {e}"))?;
        let n = u32::from_le_bytes(b);
        if n < BELOW {
            return Ok(format!("{:06}", n % 1_000_000));
        }
    }
}

/// The hex SHA-256 of `token`: what the database keeps.
pub fn hash(token: &str) -> String {
    Sha256::digest(token.as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
}

/// Whether two secrets are equal, in time that doesn't depend on where they differ.
pub fn same(a: &str, b: &str) -> bool {
    let (a, b) = (hash(a), hash(b));
    a.bytes().zip(b.bytes()).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

/// Seconds since 1970 (UTC).
pub fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
}
