//! Blobs in an S3-compatible bucket (RustFS, MinIO, AWS S3, Cloudflare R2...), set with
//! `PORTAL_S3_*`. Requests are signed with AWS Signature Version 4; the bucket stays private, and
//! every download still goes through the portal, which checks who may have it.

use std::time::Duration;

use hmac::{Hmac, Mac};
use sha2::{Digest, Sha256};

use crate::blobs::{Blobs, valid_key};

/// How long one request to the bucket may take.
const TIMEOUT: Duration = Duration::from_secs(60);

/// Where the bucket is and the key to it (`PORTAL_S3_*`).
#[derive(Clone)]
pub struct S3Config {
    /// `https://s3.example.com` or `http://rustfs:9000`, without a trailing slash.
    pub endpoint: String,
    pub bucket: String,
    pub region: String,
    /// `<endpoint>/<bucket>/<key>` (RustFS, MinIO) rather than `<bucket>.<host>/<key>`.
    pub path_style: bool,
    pub access_key: String,
    pub secret_key: String,
}

/// The secret key never shows in logs.
impl std::fmt::Debug for S3Config {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("S3Config")
            .field("endpoint", &self.endpoint)
            .field("bucket", &self.bucket)
            .field("region", &self.region)
            .field("path_style", &self.path_style)
            .field("access_key", &self.access_key)
            .field("secret_key", &"(set)")
            .finish()
    }
}

impl S3Config {
    /// The settings from `get` (one `PORTAL_S3_*` variable); None without `PORTAL_S3_ENDPOINT`.
    pub fn from_env(get: impl Fn(&str) -> Option<String>) -> Result<Option<S3Config>, String> {
        let Some(endpoint) = get("PORTAL_S3_ENDPOINT") else { return Ok(None) };
        let endpoint = endpoint.trim_end_matches('/').to_string();
        let rest = endpoint
            .strip_prefix("https://")
            .or_else(|| endpoint.strip_prefix("http://"))
            .ok_or("PORTAL_S3_ENDPOINT must start with https:// (or http:// for a bucket on the same machine)")?;
        if rest.is_empty() || rest.contains(['/', '?', '#', '@']) {
            return Err("PORTAL_S3_ENDPOINT must be scheme://host[:port] with no path".into());
        }
        let need = |k: &str| get(k).ok_or_else(|| format!("set {k} with PORTAL_S3_ENDPOINT"));
        let bucket = need("PORTAL_S3_BUCKET")?;
        if !bucket.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'.') || bucket.len() < 3 {
            return Err("PORTAL_S3_BUCKET must be a bucket name (lowercase letters, digits, - and .)".into());
        }
        let path_style = match get("PORTAL_S3_PATH_STYLE").as_deref().unwrap_or("true") {
            "true" | "1" | "yes" => true,
            "false" | "0" | "no" => false,
            _ => return Err("PORTAL_S3_PATH_STYLE must be true or false".into()),
        };
        Ok(Some(S3Config {
            endpoint,
            bucket,
            region: get("PORTAL_S3_REGION").unwrap_or_else(|| "us-east-1".into()),
            path_style,
            access_key: need("PORTAL_S3_ACCESS_KEY")?,
            secret_key: need("PORTAL_S3_SECRET_KEY")?,
        }))
    }
}

/// A bucket as a blob store.
pub struct S3 {
    cfg: S3Config,
    agent: ureq::Agent,
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn sha256_hex(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}

fn hmac(key: &[u8], data: &[u8]) -> Vec<u8> {
    // HMAC takes a key of any length, so this never returns early.
    let Ok(mut m) = <Hmac<Sha256> as Mac>::new_from_slice(key) else { return Vec::new() };
    m.update(data);
    m.finalize().into_bytes().to_vec()
}

/// RFC 3986 encoding as SigV4 wants it: everything but unreserved characters (and `/` in a path).
fn uri_encode(s: &str, keep_slash: bool) -> String {
    s.bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || b"-._~".contains(&b) || (keep_slash && b == b'/') { (b as char).to_string() } else { format!("%{b:02X}") }
        })
        .collect()
}

/// The `Authorization` header of a request, signed with SigV4. `headers`: every header signed,
/// lowercase names (`host`, `x-amz-date` and `x-amz-content-sha256` among them).
fn authorization(cfg: &S3Config, method: &str, path: &str, query: &[(String, String)], headers: &[(&str, String)], payload_hash: &str) -> String {
    let mut q: Vec<(String, String)> = query.iter().map(|(k, v)| (uri_encode(k, false), uri_encode(v, false))).collect();
    q.sort();
    let canonical_query = q.iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join("&");
    let mut h: Vec<(&str, String)> = headers.iter().map(|(k, v)| (*k, v.trim().to_string())).collect();
    h.sort();
    let canonical_headers: String = h.iter().map(|(k, v)| format!("{k}:{v}\n")).collect();
    let signed: String = h.iter().map(|(k, _)| *k).collect::<Vec<_>>().join(";");
    let canonical = format!("{method}\n{}\n{canonical_query}\n{canonical_headers}\n{signed}\n{payload_hash}", uri_encode(path, true));
    let amz_date = headers.iter().find(|(k, _)| *k == "x-amz-date").map(|(_, v)| v.as_str()).unwrap_or("");
    let date = amz_date.get(..8).unwrap_or("");
    let scope = format!("{date}/{}/s3/aws4_request", cfg.region);
    let to_sign = format!("AWS4-HMAC-SHA256\n{amz_date}\n{scope}\n{}", sha256_hex(canonical.as_bytes()));
    let key =
        [date, &cfg.region, "s3", "aws4_request"].iter().fold(format!("AWS4{}", cfg.secret_key).into_bytes(), |k, part| hmac(&k, part.as_bytes()));
    format!("AWS4-HMAC-SHA256 Credential={}/{scope}, SignedHeaders={signed}, Signature={}", cfg.access_key, hex(&hmac(&key, to_sign.as_bytes())))
}

/// The text between the first `<tag>` and `</tag>` after `from`, and where it ends.
fn element<'a>(xml: &'a str, tag: &str, from: usize) -> Option<(&'a str, usize)> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let start = xml.get(from..)?.find(&open)? + from + open.len();
    let end = xml.get(start..)?.find(&close)? + start;
    Some((&xml[start..end], end + close.len()))
}

fn unescape(s: &str) -> String {
    s.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&amp;", "&")
}

impl S3 {
    pub fn new(cfg: S3Config) -> S3 {
        let config = ureq::Agent::config_builder().timeout_global(Some(TIMEOUT)).http_status_as_error(false).proxy(None).build();
        S3 { cfg, agent: ureq::Agent::new_with_config(config) }
    }

    /// The host (with any port) and the path of `key` (`""`: the bucket itself).
    fn place(&self, key: &str) -> (String, String, String) {
        let (scheme, host) = self.cfg.endpoint.split_once("://").unwrap_or(("https", &self.cfg.endpoint));
        if self.cfg.path_style {
            let path = if key.is_empty() { format!("/{}", self.cfg.bucket) } else { format!("/{}/{key}", self.cfg.bucket) };
            (scheme.into(), host.into(), path)
        } else {
            (scheme.into(), format!("{}.{host}", self.cfg.bucket), format!("/{key}"))
        }
    }

    /// One signed request: its status and body.
    fn send(&self, method: &str, key: &str, query: &[(String, String)], body: &[u8]) -> Result<(u16, Vec<u8>), String> {
        let (scheme, host, path) = self.place(key);
        let payload = sha256_hex(body);
        let amz_date = chrono::Utc::now().format("%Y%m%dT%H%M%SZ").to_string();
        let headers = [("host", host.clone()), ("x-amz-content-sha256", payload.clone()), ("x-amz-date", amz_date.clone())];
        let auth = authorization(&self.cfg, method, &path, query, &headers, &payload);
        let qs = query.iter().map(|(k, v)| format!("{}={}", uri_encode(k, false), uri_encode(v, false))).collect::<Vec<_>>().join("&");
        let url = format!("{scheme}://{host}{}{}{qs}", uri_encode(&path, true), if qs.is_empty() { "" } else { "?" });
        let req = ureq::http::Request::builder()
            .method(method)
            .uri(&url)
            .header("x-amz-content-sha256", &payload)
            .header("x-amz-date", &amz_date)
            .header("authorization", &auth)
            .body(body.to_vec())
            .map_err(|e| format!("bucket request: {e}"))?;
        let mut r = self.agent.run(req).map_err(|e| format!("bucket {}: {e}", self.cfg.endpoint))?;
        let status = r.status().as_u16();
        let bytes = r.body_mut().with_config().limit(1024 * 1024 * 1024).read_to_vec().map_err(|e| format!("bucket answer: {e}"))?;
        Ok((status, bytes))
    }

    /// Make the bucket if it isn't there (a bucket on this machine, such as RustFS; a production
    /// bucket is made by its operator, with its region).
    pub fn create_bucket(&self) -> Result<(), String> {
        let (status, body) = self.send("PUT", "", &[], &[])?;
        let code = element(&String::from_utf8_lossy(&body), "Code", 0).map(|(c, _)| c.to_string()).unwrap_or_default();
        if (200..300).contains(&status) || code == "BucketAlreadyOwnedByYou" { Ok(()) } else { Err(self.failed("making the bucket", status, &body)) }
    }

    fn failed(&self, what: &str, status: u16, body: &[u8]) -> String {
        let text = String::from_utf8_lossy(body);
        let code = element(&text, "Code", 0).map_or("", |(c, _)| c).to_string();
        format!("bucket {}: {what} answered {status} {code}", self.cfg.bucket)
    }
}

impl Blobs for S3 {
    fn put(&self, key: &str, bytes: &[u8]) -> Result<(), String> {
        if !valid_key(key) {
            return Err(format!("not a blob name: {key:?}"));
        }
        let (status, body) = self.send("PUT", key, &[], bytes)?;
        if (200..300).contains(&status) { Ok(()) } else { Err(self.failed(&format!("keeping {key}"), status, &body)) }
    }

    fn get(&self, key: &str) -> Result<Option<Vec<u8>>, String> {
        if !valid_key(key) {
            return Err(format!("not a blob name: {key:?}"));
        }
        match self.send("GET", key, &[], &[])? {
            (200, body) => Ok(Some(body)),
            (404, _) => Ok(None),
            (status, body) => Err(self.failed(&format!("reading {key}"), status, &body)),
        }
    }

    fn delete(&self, key: &str) -> Result<(), String> {
        if !valid_key(key) {
            return Err(format!("not a blob name: {key:?}"));
        }
        let (status, body) = self.send("DELETE", key, &[], &[])?;
        if (200..300).contains(&status) || status == 404 { Ok(()) } else { Err(self.failed(&format!("deleting {key}"), status, &body)) }
    }

    fn list(&self, prefix: &str) -> Result<Vec<String>, String> {
        let mut out = Vec::new();
        let mut token: Option<String> = None;
        // Each page holds up to 1000 keys; a token goes on to the next.
        for _ in 0..100_000 {
            let mut q = vec![("list-type".to_string(), "2".to_string()), ("prefix".to_string(), prefix.to_string())];
            if let Some(t) = &token {
                q.push(("continuation-token".into(), t.clone()));
            }
            let (status, body) = self.send("GET", "", &q, &[])?;
            if status != 200 {
                return Err(self.failed("listing", status, &body));
            }
            let xml = String::from_utf8_lossy(&body);
            let mut at = 0;
            while let Some((contents, next)) = element(&xml, "Contents", at) {
                if let Some((key, _)) = element(contents, "Key", 0) {
                    let key = unescape(key);
                    if valid_key(&key) {
                        out.push(key);
                    }
                }
                at = next;
            }
            let truncated = element(&xml, "IsTruncated", 0).is_some_and(|(t, _)| t == "true");
            token = element(&xml, "NextContinuationToken", 0).map(|(t, _)| unescape(t));
            if !truncated || token.is_none() {
                out.sort();
                return Ok(out);
            }
        }
        Err("bucket listing never ended".into())
    }

    fn describe(&self) -> String {
        format!("S3 bucket {} at {}", self.cfg.bucket, self.cfg.endpoint)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn aws_example() -> S3Config {
        S3Config {
            endpoint: "https://s3.amazonaws.com".into(),
            bucket: "examplebucket".into(),
            region: "us-east-1".into(),
            path_style: false,
            access_key: "AKIAIOSFODNN7EXAMPLE".into(),
            secret_key: "wJalrXUtnFEMI/K7MDENG/bPxRfiCYEXAMPLEKEY".into(),
        }
    }

    /// AWS's published example of a signed GET Object request (Signature Version 4 documentation,
    /// "Example: GET Object").
    #[test]
    fn requests_are_signed_as_aws_documents() {
        let empty = sha256_hex(b"");
        let headers = [
            ("host", "examplebucket.s3.amazonaws.com".to_string()),
            ("range", "bytes=0-9".to_string()),
            ("x-amz-content-sha256", empty.clone()),
            ("x-amz-date", "20130524T000000Z".to_string()),
        ];
        let auth = authorization(&aws_example(), "GET", "/test.txt", &[], &headers, &empty);
        assert!(auth.ends_with("Signature=f0e8bdb87c964420e857bd35b5d6ed310bd44f0170aba48dd91039c6036bdb41"), "{auth}");
        assert!(auth.contains("SignedHeaders=host;range;x-amz-content-sha256;x-amz-date"), "{auth}");
    }

    #[test]
    fn a_listing_reads_keys_and_the_next_page() {
        let xml = "<ListBucketResult><IsTruncated>true</IsTruncated><Contents><Key>assets/a</Key></Contents>\
                   <Contents><Key>assets/b&amp;c</Key></Contents><NextContinuationToken>t+1/=</NextContinuationToken></ListBucketResult>";
        assert_eq!(element(xml, "Key", 0).map(|(k, _)| k), Some("assets/a"));
        assert_eq!(element(xml, "NextContinuationToken", 0).map(|(t, _)| unescape(t)), Some("t+1/=".into()));
        assert_eq!(uri_encode("t+1/=", false), "t%2B1%2F%3D");
    }

    #[test]
    fn settings_need_an_endpoint_bucket_and_key() {
        let env = |pairs: &'static [(&'static str, &'static str)]| move |k: &str| pairs.iter().find(|(n, _)| *n == k).map(|(_, v)| (*v).to_string());
        assert!(S3Config::from_env(env(&[])).unwrap().is_none());
        assert!(S3Config::from_env(env(&[("PORTAL_S3_ENDPOINT", "http://rustfs:9000")])).is_err());
        const FULL: &[(&str, &str)] = &[
            ("PORTAL_S3_ENDPOINT", "http://rustfs:9000/"),
            ("PORTAL_S3_BUCKET", "figcraft"),
            ("PORTAL_S3_ACCESS_KEY", "k"),
            ("PORTAL_S3_SECRET_KEY", "s"),
        ];
        let c = S3Config::from_env(env(FULL)).unwrap().unwrap();
        assert_eq!((c.endpoint.as_str(), c.path_style, c.region.as_str()), ("http://rustfs:9000", true, "us-east-1"));
        assert!(!format!("{c:?}").contains("\"s\""), "the secret stays out of logs");
    }
}
