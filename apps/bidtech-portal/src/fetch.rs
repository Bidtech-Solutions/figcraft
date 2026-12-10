//! Fetching a picture from a public address for an agent (`place_image_url`), without letting the
//! address reach the server's own network: HTTPS only, and every address a name resolves to,
//! through every redirect, must be a public one ([`public`]). Small and slow answers are cut off.

use std::net::{IpAddr, Ipv4Addr};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use ureq::unversioned::resolver::{DefaultResolver, ResolvedSocketAddrs, Resolver};
use ureq::unversioned::transport::{DefaultConnector, NextTimeout};

/// How many pictures one call fetches at the same time.
pub const AT_ONCE: usize = 6;

/// Run `job(0..n)` on at most `at_once` threads at a time (the fetches of one call: an agent's
/// pictures arrive together instead of one after another), the answers in order. A job not
/// started within `within` isn't run: its answer is `late`.
pub fn each<T: Send>(
    n: usize,
    at_once: usize,
    within: Duration,
    late: &str,
    job: impl Fn(usize) -> Result<T, String> + Sync,
) -> Vec<Result<T, String>> {
    let next = AtomicUsize::new(0);
    let start = Instant::now();
    let answers: Vec<Mutex<Option<Result<T, String>>>> = (0..n).map(|_| Mutex::new(None)).collect();
    std::thread::scope(|scope| {
        for _ in 0..at_once.clamp(1, n.max(1)) {
            scope.spawn(|| {
                loop {
                    let i = next.fetch_add(1, Ordering::SeqCst);
                    if i >= n {
                        break;
                    }
                    let answer = if start.elapsed() > within { Err(late.to_string()) } else { job(i) };
                    *answers[i].lock().unwrap_or_else(PoisonError::into_inner) = Some(answer);
                }
            });
        }
    });
    answers.into_iter().map(|a| a.into_inner().unwrap_or_else(PoisonError::into_inner).unwrap_or_else(|| Err(late.to_string()))).collect()
}

/// The most a fetched picture may weigh.
pub const MAX_BYTES: u64 = 20 * 1024 * 1024;
/// The whole fetch, redirects included.
const TIMEOUT: Duration = Duration::from_secs(15);
const MAX_REDIRECTS: u32 = 3;

/// Whether `ip` is on the public internet: not this machine, a private or shared network, a
/// link-local, multicast, documentation or reserved range.
pub fn public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => public_v4(v4),
        IpAddr::V6(v6) => {
            if let Some(v4) = v6.to_ipv4_mapped() {
                return public_v4(v4);
            }
            let s = v6.segments();
            !(v6.is_unspecified()
                || v6.is_loopback()
                || v6.is_multicast()
                // Unique local fc00::/7, link-local fe80::/10.
                || (s[0] & 0xfe00) == 0xfc00
                || (s[0] & 0xffc0) == 0xfe80
                // Documentation 2001:db8::/32, NAT64 64:ff9b::/96 (it can reach IPv4 inside), the
                // IPv4-compatible ::/96.
                || (s[0] == 0x2001 && s[1] == 0x0db8)
                || (s[0] == 0x0064 && s[1] == 0xff9b)
                || s[..6].iter().all(|x| *x == 0))
        }
    }
}

fn public_v4(ip: Ipv4Addr) -> bool {
    let [a, b, c, _] = ip.octets();
    !(ip.is_unspecified()
        || ip.is_loopback()
        || ip.is_private()
        || ip.is_link_local()
        || ip.is_multicast()
        || ip.is_broadcast()
        || ip.is_documentation()
        || a == 0
        // Shared address space (carrier-grade NAT) 100.64.0.0/10.
        || (a == 100 && (64..128).contains(&b))
        // IETF protocol assignments 192.0.0.0/24, benchmarking 198.18.0.0/15, reserved 240.0.0.0/4.
        || (a == 192 && b == 0 && c == 0)
        || (a == 198 && (b == 18 || b == 19))
        || a >= 240)
}

/// The system's resolver, keeping only public addresses: a name that resolves to none fails.
#[derive(Debug, Default)]
struct PublicOnly(DefaultResolver);

impl Resolver for PublicOnly {
    fn resolve(&self, uri: &ureq::http::Uri, config: &ureq::config::Config, timeout: NextTimeout) -> Result<ResolvedSocketAddrs, ureq::Error> {
        let all = self.0.resolve(uri, config, timeout)?;
        let mut kept = self.empty();
        for a in all.iter().filter(|a| public(a.ip())) {
            kept.push(*a);
        }
        if kept.is_empty() {
            return Err(ureq::Error::Other("the address is not on the public internet".into()));
        }
        Ok(kept)
    }
}

/// The bytes at `url`, an https address on the public internet.
pub fn picture(url: &str) -> Result<Vec<u8>, String> {
    let parsed: ureq::http::Uri = url.parse().map_err(|_| "`url` isn't a valid address".to_string())?;
    if parsed.scheme_str() != Some("https") {
        return Err("only https:// addresses can be fetched".into());
    }
    let config = ureq::Agent::config_builder()
        .https_only(true)
        .proxy(None)
        .max_redirects(MAX_REDIRECTS)
        .timeout_global(Some(TIMEOUT))
        .http_status_as_error(false)
        .user_agent("bidtech-portal")
        .build();
    let agent = ureq::Agent::with_parts(config, DefaultConnector::new(), PublicOnly::default());
    let mut r = agent.get(url).call().map_err(|e| format!("couldn't fetch the picture: {e}"))?;
    let status = r.status();
    if !status.is_success() {
        return Err(format!("couldn't fetch the picture: the server answered {status}"));
    }
    r.body_mut()
        .with_config()
        .limit(MAX_BYTES)
        .read_to_vec()
        .map_err(|e| format!("couldn't read the picture (at most {} MB): {e}", MAX_BYTES / (1024 * 1024)))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn jobs_run_together_and_answer_in_order() {
        let started = Instant::now();
        let got = each(12, AT_ONCE, Duration::from_secs(60), "late", |i| {
            std::thread::sleep(Duration::from_millis(100));
            Ok(i * 2)
        });
        let one_by_one = Duration::from_millis(12 * 100);
        assert!(started.elapsed() < one_by_one / 2, "together, not one after another: {:?}", started.elapsed());
        assert_eq!(got.into_iter().map(Result::unwrap).collect::<Vec<_>>(), (0..12).map(|i| i * 2).collect::<Vec<_>>());
        // Past the time allowed, what hasn't started isn't run.
        let late = each(3, 1, Duration::ZERO, "too late", |_| {
            std::thread::sleep(Duration::from_millis(5));
            Ok(())
        });
        assert!(late.iter().skip(1).all(|r| r.as_ref().is_err_and(|e| e == "too late")), "{late:?}");
    }

    #[test]
    fn only_public_addresses_are_fetched_from() {
        let refused = [
            "127.0.0.1",
            "10.1.2.3",
            "172.16.0.1",
            "192.168.1.1",
            "169.254.169.254",
            "100.64.0.1",
            "0.0.0.0",
            "224.0.0.1",
            "255.255.255.255",
            "::1",
            "::",
            "fc00::1",
            "fd12:3456::1",
            "fe80::1",
            "::ffff:127.0.0.1",
            "::ffff:10.0.0.1",
            "64:ff9b::a00:1",
        ];
        for a in refused {
            assert!(!public(a.parse().unwrap()), "{a} is not public");
        }
        for a in ["93.184.215.14", "1.1.1.1", "2606:4700:4700::1111", "::ffff:8.8.8.8"] {
            assert!(public(a.parse().unwrap()), "{a} is public");
        }
    }

    #[test]
    fn plain_http_and_private_hosts_are_refused_before_any_transfer() {
        assert!(picture("http://example.com/a.png").unwrap_err().contains("https"));
        assert!(picture("https://127.0.0.1/a.png").unwrap_err().contains("public"));
        assert!(picture("https://10.0.0.1/a.png").unwrap_err().contains("public"));
    }
}
