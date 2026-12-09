//! The rules of the portal's OAuth server (for agents acting for a person over MCP) that don't
//! touch the database: PKCE, which redirect addresses a client may register and when one matches,
//! and the addresses a redirect goes to.

use base64::Engine as _;
use sha2::{Digest, Sha256};
use url::Url;

/// How long an authorization code works.
pub const CODE_SECS: i64 = 10 * 60;
/// How long an access token works.
pub const ACCESS_SECS: i64 = 60 * 60;
/// How long a refresh token works (each works once and brings a new one).
pub const REFRESH_SECS: i64 = 30 * 86_400;
/// How many redirect addresses one client may register.
pub const MAX_REDIRECTS: usize = 5;

/// Whether `verifier` is a PKCE code verifier (RFC 7636: 43 to 128 unreserved characters) whose
/// S256 transform is `challenge`.
pub fn pkce_ok(verifier: &str, challenge: &str) -> bool {
    let well_formed = (43..=128).contains(&verifier.len()) && verifier.bytes().all(|b| b.is_ascii_alphanumeric() || b"-._~".contains(&b));
    if !well_formed {
        return false;
    }
    let s256 = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
    crate::secret::same(&s256, challenge)
}

/// Whether `challenge` looks like an S256 challenge (43 characters of URL-safe base64).
pub fn challenge_ok(challenge: &str) -> bool {
    challenge.len() == 43 && challenge.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

fn loopback(u: &Url) -> bool {
    matches!(u.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"))
}

/// Whether a client may register `uri` as a redirect address: HTTPS, or HTTP to this computer
/// (a native app, RFC 8252); no fragment, no user name or password.
pub fn redirect_allowed(uri: &str) -> bool {
    let Ok(u) = Url::parse(uri) else { return false };
    if uri.len() > 2000 || u.fragment().is_some() || !u.username().is_empty() || u.password().is_some() || u.host_str().is_none() {
        return false;
    }
    match u.scheme() {
        "https" => true,
        "http" => loopback(&u),
        _ => false,
    }
}

/// Whether `given` is one of `registered`: the same address, except that an HTTP loopback
/// address may name any port (a native app listens where it can, RFC 8252 section 7.3).
pub fn redirect_matches(registered: &[String], given: &str) -> bool {
    let Ok(g) = Url::parse(given) else { return false };
    registered.iter().any(|r| {
        if r == given {
            return true;
        }
        let Ok(mut r) = Url::parse(r) else { return false };
        if r.scheme() != "http" || g.scheme() != "http" || !loopback(&r) || !loopback(&g) {
            return false;
        }
        let mut g = g.clone();
        // Both set to no port: only the port may differ.
        r.set_port(None).is_ok() && g.set_port(None).is_ok() && r == g
    })
}

/// `redirect` with `params` added to its query.
pub fn with_params(redirect: &str, params: &[(&str, &str)]) -> Option<String> {
    let mut u = Url::parse(redirect).ok()?;
    {
        let mut q = u.query_pairs_mut();
        for (k, v) in params {
            q.append_pair(k, v);
        }
    }
    Some(u.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pkce_needs_the_verifier_whose_hash_is_the_challenge() {
        // RFC 7636 appendix B.
        let verifier = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
        let challenge = "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM";
        assert!(challenge_ok(challenge));
        assert!(pkce_ok(verifier, challenge));
        assert!(!pkce_ok("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXl", challenge), "another verifier");
        assert!(!pkce_ok(challenge, challenge), "the challenge itself");
        assert!(!pkce_ok("short", challenge));
    }

    #[test]
    fn redirects_go_over_https_or_to_this_computer() {
        for ok in ["https://claude.ai/api/mcp/auth_callback", "http://localhost:33418/callback", "http://127.0.0.1/cb"] {
            assert!(redirect_allowed(ok), "{ok}");
        }
        for bad in [
            "http://claude.ai/api/mcp/auth_callback",
            "https://claude.ai/cb#frag",
            "https://user:pw@claude.ai/cb",
            "javascript:alert(1)",
            "file:///etc/passwd",
            "cursor://callback",
            "not a url",
        ] {
            assert!(!redirect_allowed(bad), "{bad}");
        }
    }

    #[test]
    fn a_redirect_matches_exactly_or_on_another_loopback_port() {
        let reg = vec!["https://claude.ai/api/mcp/auth_callback".to_string(), "http://localhost:5000/callback".to_string()];
        assert!(redirect_matches(&reg, "https://claude.ai/api/mcp/auth_callback"));
        assert!(redirect_matches(&reg, "http://localhost:61234/callback"));
        assert!(!redirect_matches(&reg, "https://claude.ai/api/mcp/auth_callback/x"));
        assert!(!redirect_matches(&reg, "https://evil.example/api/mcp/auth_callback"));
        assert!(!redirect_matches(&reg, "http://localhost:61234/other"));
        assert!(!redirect_matches(&reg, "https://claude.ai:8443/api/mcp/auth_callback"), "the port counts off loopback");
    }

    #[test]
    fn redirect_parameters_are_encoded() {
        let u = with_params("https://claude.ai/cb?x=1", &[("code", "a b&c"), ("state", "s=1")]).unwrap();
        assert_eq!(u, "https://claude.ai/cb?x=1&code=a+b%26c&state=s%3D1");
    }
}
